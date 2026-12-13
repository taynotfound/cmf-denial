// SPDX-License-Identifier: GPL-2.0
/*
 * Bring-up test: SENINF test pattern -> CAMSV A tag 0 -> one DMA buffer.
 * Binds the camera test node, powers cam-main and csi-rx, routes the
 * SENINF_1 test model through mux 0 / cammux 0 and lets CAMSV write one
 * frame. debugfs cmf-cam/status shows the engine registers, cmf-cam/frame
 * the buffer. Unbind to stop.
 */
#include <linux/arm-smccc.h>
#include <linux/clk.h>
#include <linux/debugfs.h>
#include <linux/delay.h>
#include <linux/dma-mapping.h>
#include <linux/io.h>
#include <linux/iopoll.h>
#include <linux/module.h>
#include <linux/platform_device.h>
#include <linux/pm_domain.h>
#include <linux/pm_runtime.h>
#include <linux/seq_file.h>

#include "mtk_cam-seninf.h"
#include "mtk_cam-seninf-hw.h"
#include "mtk_cam-seninf-regs.h"
#include "mtk_csi_phy_3_1/mtk_cam-seninf-seninf1.h"

extern struct mtk_cam_seninf_ops mtk_csi_phy_3_1;

/* The test model only makes line ends in 4- or 8-pixel mode (2, 3); 1-pixel mode overruns. */
static unsigned int width = 640, height = 480, fmt = 1, pixmode = 3, dt = 0x2b;
module_param(width, uint, 0444);
module_param(height, uint, 0444);
module_param(fmt, uint, 0444);
module_param(pixmode, uint, 0444);
module_param(dt, uint, 0444);
static unsigned int filter = 1, tmw = 640, tmh = 480;
module_param(filter, uint, 0444);
/*
 * 1: own the disp M4U with an identity table over the buffer; 2: also larb14
 * port 1 MMU_EN; 3: as 1, then sync the range with the hypervisor that shadows
 * the M4U (SMC IDs from MediaTek's mtk_iommu.c).
 */
static unsigned int m4u = 3;
module_param(m4u, uint, 0444);
module_param(tmw, uint, 0444);	/* test model size, 0 = vendor default */
module_param(tmh, uint, 0444);
/*
 * 1: take a sensor instead of the test model. Front GC16B3C: port 0, 4-lane
 * D-PHY (defaults). Rear IMX882: port=1 cphy=1 lanes=3.
 */
static unsigned int csi, port, cphy, lanes = 4;
module_param(csi, uint, 0444);
module_param(port, uint, 0444);	/* enum CSI_PORT */
module_param(cphy, uint, 0444);
module_param(lanes, uint, 0444);
static unsigned long pixrate = 280320000;
module_param(pixrate, ulong, 0444);

int mux2mux_vr(struct seninf_ctx *ctx, int mux, int cammux, int vc_idx);

/* CAMSV A (camsv-id 0, cammux 0, larb14 ports 0/1) */
#define SV_CENTRAL	0x1a100000
#define SV_INNER	0x1a108000
#define SV_DMA		0x1a110000
#define SV_DMA_INNER	0x1a118000
#define LARB14		0x1a002000
#define SENINF_TOP	0x1a00e000
#define SENINF_ANA	0x11c80000

struct cmf_tm {
	struct device *dev;
	void __iomem *sv, *sv_in, *dma, *dma_in, *larb, *top, *ana;
	struct seninf_core core;
	struct seninf_ctx ctx;
	void *buf;
	dma_addr_t buf_dma;
	size_t size;
	unsigned int stride;
	struct dentry *dbg;
	struct debugfs_blob_wrapper blob;
};

static void sv_w(struct cmf_tm *t, void __iomem *b, u32 off, u32 val)
{
	writel(val, b + off);
}

static int sv_reset(struct cmf_tm *t)
{
	u32 v;
	int ret;

	writel(0, t->dma + 0x20);
	writel(1, t->dma + 0x20);
	ret = readl_poll_timeout(t->dma + 0x20, v, v & 0x2, 1, 100000);
	writel(0, t->sv + 0x7c);	/* DCM_DIS */
	writel(0, t->sv + 0x1d0);	/* SW_CTL */
	writel(1, t->sv + 0x1d0);
	writel(0, t->dma + 0x20);
	writel(0, t->sv + 0x1d0);
	return ret;
}

static void sv_toggle_db(struct cmf_tm *t)
{
	u32 v = readl(t->sv + 0x1b4);	/* MODULE_DB, CAM_DB_EN bit 30 */

	writel(v & ~BIT(30), t->sv + 0x1b4);
	writel(v | BIT(30), t->sv + 0x1b4);
	v = readl(t->sv + 0x14c);	/* PATH_CFG, SYNC_VF_EN_DB_LOAD_DIS bit 8 */
	writel(v | BIT(8), t->sv + 0x14c);
	writel(v & ~BIT(8), t->sv + 0x14c);
}

#define FIFO_TH(size, hi, lo) ((((size) * (hi) / 10) & 0xfff) << 16 | (((size) * (lo) / 10) & 0xfff))

/* WDMA FIFO thresholds for CAMSV_0, from downstream get_sv_dma_th_setting(). */
static void sv_dma_thresholds(struct cmf_tm *t)
{
	static const struct { u16 off, size, lb; } wdma[] = {
		{ 0x00, 3412, 682 },	/* IMG */
		{ 0x10, 128, 26 },	/* LEN */
		{ 0xe0, 0, 682 },	/* IMG2 */
		{ 0xf0, 0, 26 },	/* LEN2 */
	};
	int i;

	for (i = 0; i < ARRAY_SIZE(wdma); i++) {
		void __iomem *r = t->dma + wdma[i].off;
		unsigned int sz = wdma[i].size;

		writel(BIT(28) | FIFO_TH(sz, 2, 1), r + 0x0);	/* CON1: pre-ultra */
		writel(BIT(28) | FIFO_TH(sz, 2, 1), r + 0x4);	/* CON2: ultra */
		writel(BIT(31) | FIFO_TH(max(sz, (unsigned int)wdma[i].lb), 4, 3),
		       r + 0x8);				/* CON3: urgent */
		writel(BIT(31) | FIFO_TH(sz, 1, 0), r + 0xc);	/* CON4: dvfs */
	}
	writel(0xfff, t->dma + 0xc00);	/* STG1_EN_CTRL */
	writel(0xfff, t->dma + 0xc04);	/* STG1_INIT_MODE_CTRL */
	writel(0xfff, t->dma + 0xc80);
	writel(0xfff, t->dma + 0xc84);
}

/* Tag 0 setup, in the order the stock CAMSV firmware writes it. */
static void sv_config(struct cmf_tm *t)
{
	void __iomem *c = t->sv, *d = t->dma;

	sv_w(t, c, 0x548, width << 16);			/* GRAB_PXL_TAG1 */
	sv_w(t, c, 0x54c, height << 16);		/* GRAB_LIN_TAG1 */
	sv_w(t, c, 0x554, fmt);				/* FORMAT_TAG1 */
	sv_w(t, c, 0x55c, 1);				/* CONFIG_TAG1 */
	sv_w(t, c, 0x540, 0x8000);			/* FBC0: enable */
	sv_w(t, d, 0x210, (t->stride << 16) | 0x10);	/* WDMA_BASIC_IMG1 */
	sv_w(t, d, 0xa10, 0x10);
	sv_w(t, d, 0x200, lower_32_bits(t->buf_dma));
	sv_w(t, d, 0x204, upper_32_bits(t->buf_dma));
	sv_w(t, d, 0x218, 0);
	sv_w(t, d, 0x21c, 0);
	sv_w(t, d, 0x220, 0);
	sv_w(t, d, 0x224, 0);
	sv_w(t, c, 0x540, 0x8080);			/* FBC0: one buffer */
	sv_w(t, c, 0x140, 1);				/* SEN_MODE: CMOS_EN */
	sv_w(t, c, 0x18c, 3);
	sv_w(t, c, 0x170, 0x20);
	sv_w(t, c, 0x144, 0);
	sv_w(t, c, 0x40, 1);				/* DMA_EN_IMG */
	sv_w(t, c, 0x44, 1);
	sv_w(t, d, 0xf30, 0x101);
	sv_w(t, c, 0x344, 0xf0000);			/* DONE_STATUS_EN */
	sv_w(t, c, 0x34c, 0x700);			/* ERR_STATUS_EN */
	sv_w(t, c, 0x35c, 0x4);				/* SOF_STATUS_EN */
	sv_w(t, c, 0x36c, 0x11111111);
	sv_w(t, c, 0x1d4, 0);
	sv_w(t, c, 0x1d8, 0);
	sv_w(t, c, 0x1b8, 1);				/* GROUP_TAG0 */
	sv_w(t, c, 0x1bc, 0);
	sv_w(t, c, 0x1c0, 0);
	sv_w(t, c, 0x1c4, 0);
	sv_w(t, c, 0x1c8, 1);				/* LAST_TAG */
	sv_w(t, c, 0x1cc, 1);				/* FIRST_TAG */
	sv_w(t, c, 0x57c, 1);				/* frame sequence, tag 0 */
	sv_toggle_db(t);
	sv_w(t, c, 0x148, readl(c + 0x148) | 1);	/* VF_CON: VFDATA_EN */
	sv_toggle_db(t);
}

static int seninf_tm(struct cmf_tm *t)
{
	struct seninf_ctx *ctx = &t->ctx;
	struct seninf_core *core = &t->core;
	int ret;

	/* Ranges from the stock DT (seninf-top@1a00e000). */
	core->mux_range[TYPE_CAMSV_SAT] = (struct seninf_struct_pair){ 0, 2 };
	core->mux_range[TYPE_CAMSV_NORMAL] = (struct seninf_struct_pair){ 4, 4 };
	core->mux_range[TYPE_RAW] = (struct seninf_struct_pair){ 6, 8 };
	core->mux_range[TYPE_PDP] = (struct seninf_struct_pair){ 10, 10 };
	core->muxvr_range[TYPE_CAMSV_SAT] = (struct seninf_struct_pair){ 0, 0x17 };
	core->muxvr_range[TYPE_CAMSV_NORMAL] = (struct seninf_struct_pair){ 0x20, 0x20 };
	core->muxvr_range[TYPE_RAW] = (struct seninf_struct_pair){ 0x22, 0x2d };
	core->muxvr_range[TYPE_PDP] = (struct seninf_struct_pair){ 0x32, 0x32 };
	core->cammux_range[TYPE_CAMSV_SAT] = (struct seninf_struct_pair){ 0, 0xf };
	core->cammux_range[TYPE_CAMSV_NORMAL] = (struct seninf_struct_pair){ 0x20, 0x20 };
	core->cammux_range[TYPE_RAW] = (struct seninf_struct_pair){ 0x22, 0x25 };
	core->cammux_range[TYPE_PDP] = (struct seninf_struct_pair){ 0x28, 0x28 };
	core->is_porting_muxvr_range = true;
	core->dev = t->dev;
	ctx->core = core;
	ctx->dev = t->dev;

	mtk_csi_phy_3_1.seninf_num = 12;
	mtk_csi_phy_3_1.mux_num = 13;
	mtk_csi_phy_3_1.cam_mux_num = 0x2b;
	mtk_csi_phy_3_1._init_iomem(ctx, t->top, t->ana);
	ret = mtk_csi_phy_3_1._init_port(ctx, csi ? port : CSI_PORT_0);
	if (ret)
		return ret;
	if (csi) {
		ctx->is_cphy = cphy;
		ctx->num_data_lanes = lanes;
		ctx->mipi_pixel_rate = pixrate;
		mtk_csi_phy_3_1._reset(ctx, ctx->seninfIdx);
		ret = mtk_csi_phy_3_1._set_csi_mipi(ctx);
		if (ret)
			return ret;
		/* Same mux and cammux route as the test model, fed by the port's SENINF. */
		mtk_csi_phy_3_1._mux(ctx, 0);
		mtk_csi_phy_3_1._set_mux_ctrl(ctx, 0, 0, 0, MIPI_SENSOR, pixmode);
		mtk_csi_phy_3_1._set_top_mux_ctrl(ctx, 0, ctx->seninfIdx);
		mtk_csi_phy_3_1._set_cammux_vc(ctx, 0, 0, dt, filter, filter);
		mtk_csi_phy_3_1._set_cammux_tag(ctx, 0, 0, dt, 0, 1);
		mtk_csi_phy_3_1._set_cammux_src(ctx, mux2mux_vr(ctx, 0, 0, 0), 0, 0, 0, 0);
		mtk_csi_phy_3_1._set_cammux_chk_pixel_mode(ctx, 0, pixmode);
		mtk_csi_phy_3_1._cammux(ctx, 0);
		return 0;
	}
	ret = mtk_csi_phy_3_1._set_test_model(ctx, 0, 0, pixmode, filter, 0, 0, dt, 0);
	if (ret)
		return ret;
	if (tmw)
		SENINF_BITS(ctx->reg_if_tg[ctx->seninfIdx], TM_SIZE, TM_PXL, tmw);
	if (tmh)
		SENINF_BITS(ctx->reg_if_tg[ctx->seninfIdx], TM_SIZE, TM_LINE, tmh);
	return 0;
}

static int status_show(struct seq_file *s, void *unused)
{
	struct cmf_tm *t = s->private;
	static const u16 c_regs[] = { 0x140, 0x148, 0x14c, 0x1b4, 0x344, 0x348, 0x34c,
				      0x350, 0x35c, 0x360, 0x540, 0x544, 0x548, 0x54c,
				      0x554, 0x55c };
	static const u16 d_regs[] = { 0x200, 0x204, 0x210, 0x20 };
	int i;

	for (i = 0; i < ARRAY_SIZE(c_regs); i++)
		seq_printf(s, "sv %03x out %08x in %08x\n", c_regs[i],
			   readl(t->sv + c_regs[i]), readl(t->sv_in + c_regs[i]));
	for (i = 0; i < ARRAY_SIZE(d_regs); i++)
		seq_printf(s, "dma %03x out %08x in %08x\n", d_regs[i],
			   readl(t->dma + d_regs[i]), readl(t->dma_in + d_regs[i]));
	seq_printf(s, "larb14 port0 %08x port1 %08x\n",
		   readl(t->larb + 0x380), readl(t->larb + 0x384));
	for (i = 0; i < 0x40; i += 4)
		seq_printf(s, "cammux0 %02x %08x\n", i, readl(t->top + 0x17000 + i));
	seq_printf(s, "buf %*ph\n", 32, t->buf);
	return 0;
}
DEFINE_SHOW_ATTRIBUTE(status);

static int cmf_tm_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct dev_pm_domain_list *pds;
	struct clk_bulk_data *clks;
	struct cmf_tm *t;
	int ret, n;

	t = devm_kzalloc(dev, sizeof(*t), GFP_KERNEL);
	if (!t)
		return -ENOMEM;
	t->dev = dev;
	platform_set_drvdata(pdev, t);

	ret = devm_pm_domain_attach_list(dev, NULL, &pds);
	if (ret < 0)
		return dev_err_probe(dev, ret, "power domains\n");
	pm_runtime_enable(dev);
	ret = pm_runtime_resume_and_get(dev);
	if (ret)
		goto err_rpm;
	n = devm_clk_bulk_get_all_enabled(dev, &clks);
	if (n < 0) {
		ret = n;
		goto err_put;
	}

	t->sv = devm_ioremap(dev, SV_CENTRAL, 0x1000);
	t->sv_in = devm_ioremap(dev, SV_INNER, 0x1000);
	t->dma = devm_ioremap(dev, SV_DMA, 0x1000);
	t->dma_in = devm_ioremap(dev, SV_DMA_INNER, 0x1000);
	t->larb = devm_ioremap(dev, LARB14, 0x1000);
	t->top = devm_ioremap(dev, SENINF_TOP, 0x18000);
	t->ana = devm_ioremap(dev, SENINF_ANA, 0x30000);
	if (!t->sv || !t->sv_in || !t->dma || !t->dma_in || !t->larb || !t->top || !t->ana) {
		ret = -ENOMEM;
		goto err_put;
	}

	/*
	 * shortcut: the camera SMI sub-commons also want larb13, larb29, mraw
	 * and the c2mm0 DCM gate (stock DT); opened by hand until the DT names them.
	 */
	{
		void __iomem *cg = ioremap(0x1a000000, 0x60), *vc = ioremap(0x1b204000, 0x30);

		writel(BIT(0) | BIT(3) | BIT(8), cg + 0x8);
		writel(readl(vc + 0x2c) | 1, vc + 0x2c);
		/* camsys-top reset of CAMSV A, as sv_reset_by_camsys_top() does */
		writel(0, cg + 0x58);
		writel(3, cg + 0x58);
		writel(0, cg + 0x58);
		iounmap(cg);
		iounmap(vc);
	}

	/* No IOMMU in our DT: let larb14 cqi/imgo pass physical addresses. */
	writel(readl(t->larb + 0x380) & ~1, t->larb + 0x380);
	writel(readl(t->larb + 0x384) & ~1, t->larb + 0x384);

	t->stride = ALIGN(DIV_ROUND_UP(width * (fmt == 0 ? 8 : 10), 8), 16);
	t->size = t->stride * height;
	/* Larb in physical-address mode: keep the buffer below 4 GiB. */
	dma_set_mask_and_coherent(dev, DMA_BIT_MASK(32));
	t->buf = dmam_alloc_coherent(dev, t->size, &t->buf_dma, GFP_KERNEL);
	if (!t->buf) {
		ret = -ENOMEM;
		goto err_put;
	}
	memset(t->buf, 0x5a, t->size);

	if (m4u) {
		/*
		 * shortcut: LK leaves disp_iommu (0x1e802000) with a page table
		 * outside DRAM; map only the capture buffer, 1:1 in 1 MiB sections,
		 * until an IOMMU driver covers mt6878.
		 */
		void __iomem *mm = devm_ioremap(dev, 0x1e802000, 0x1000);
		dma_addr_t pt_dma;
		u32 *pt = dmam_alloc_coherent(dev, SZ_16K, &pt_dma, GFP_KERNEL);
		u32 mb;

		if (!mm || !pt || (pt_dma & (SZ_16K - 1))) {
			ret = -ENOMEM;
			goto err_put;
		}
		for (mb = t->buf_dma >> 20; mb <= (t->buf_dma + t->size - 1) >> 20; mb++)
			pt[mb] = (mb << 20) | BIT(19) | BIT(17) | BIT(16) | BIT(11) | BIT(10) | 0x2;
		wmb();
		dev_info(dev, "m4u: pt base %#x -> %pad\n", readl(mm), &pt_dma);
		writel(lower_32_bits(pt_dma), mm);
		writel(3, mm + 0x2c);	/* INV_SEL_GEN2: both MMUs */
		writel(2, mm + 0x20);	/* invalidate all */
		if (m4u == 2)
			writel(readl(t->larb + 0x384) | 1, t->larb + 0x384);
		if (m4u == 3) {
			struct arm_smccc_res r;
			u64 end = t->buf_dma + t->size - 1;

			arm_smccc_smc(0xbb00ffa4, 0, 0, 0, 0, 0, 0, 0, &r);	/* TYPE2_EN? */
			dev_info(dev, "m4u: hyp type2 %lu\n", r.a0);
			arm_smccc_smc(0xbb00ffa7, (lower_32_bits(t->buf_dma) & GENMASK(31, 12)) |
				      upper_32_bits(t->buf_dma),
				      (lower_32_bits(end) & GENMASK(31, 12)) | upper_32_bits(end),
				      0 /* MM_TABLE */, 0, 0, 0, 0, &r);
			dev_info(dev, "m4u: type2 inv %lu\n", r.a0);
			arm_smccc_smc(0xbb00ffa6, lower_32_bits(t->buf_dma), upper_32_bits(t->buf_dma),
				      0, 0, 0, 0, 0, &r);
			dev_info(dev, "m4u: iova %pad -> %#lx, pt now %#x\n", &t->buf_dma, r.a0, readl(mm));
		}
	}

	ret = sv_reset(t);
	if (ret)
		dev_warn(dev, "camsv dma reset timeout\n");
	sv_dma_thresholds(t);
	ret = seninf_tm(t);
	if (ret) {
		dev_err(dev, "seninf test model failed: %d\n", ret);
		goto err_put;
	}
	sv_config(t);

	t->blob.data = t->buf;
	t->blob.size = t->size;
	t->dbg = debugfs_create_dir("cmf-cam", NULL);
	debugfs_create_file("status", 0400, t->dbg, t, &status_fops);
	debugfs_create_blob("frame", 0400, t->dbg, &t->blob);
	dev_info(dev, "test pattern %ux%u fmt %u stride %u at %pad, %d clocks\n",
		 width, height, fmt, t->stride, &t->buf_dma, n);
	return 0;

err_put:
	pm_runtime_put_sync(dev);
err_rpm:
	pm_runtime_disable(dev);
	return ret;
}

static void cmf_tm_remove(struct platform_device *pdev)
{
	struct cmf_tm *t = platform_get_drvdata(pdev);

	debugfs_remove_recursive(t->dbg);
	writel(readl(t->sv + 0x148) & ~1, t->sv + 0x148);
	sv_toggle_db(t);
	writel(0, t->sv + 0x140);
	writel(0, t->sv + 0x40);
	sv_reset(t);
	mtk_csi_phy_3_1._set_idle(&t->ctx);
	pm_runtime_put_sync(&pdev->dev);
	pm_runtime_disable(&pdev->dev);
}

static const struct of_device_id cmf_tm_of_match[] = {
	{ .compatible = "nothing,tetris-camera-power-test" },
	{}
};
MODULE_DEVICE_TABLE(of, cmf_tm_of_match);

static struct platform_driver cmf_tm_driver = {
	.probe = cmf_tm_probe,
	.remove = cmf_tm_remove,
	.driver = {
		.name = "cmf-cam-tm",
		.of_match_table = cmf_tm_of_match,
	},
};
module_platform_driver(cmf_tm_driver);

MODULE_DESCRIPTION("CMF Phone 1 SENINF test pattern to CAMSV bring-up");
MODULE_LICENSE("GPL");
