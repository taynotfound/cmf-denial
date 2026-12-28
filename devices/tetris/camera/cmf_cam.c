// SPDX-License-Identifier: GPL-2.0
/*
 * CMF Phone 1 raw camera capture: sensor -> SENINF -> CAMSV A -> memory.
 *
 * The media graph has the shape braun (Denial's camera service) routes for
 * MediaTek ISP 6s ("mtk-seninf"): one subdev per sensor, linked to "seninf",
 * then "camsv" and a video node that gives frames in V4L2_PIX_FMT_SRGGB16:
 * CAMSV FORMAT_TAG 0xf writes each 10-bit sample in bits 15..6 of a 16-bit
 * word (seen with the IMX882 solid-colour test pattern). ISP 6s CAMSV puts
 * it in bits 13..4 (SRGGB14); this one cannot.
 * Both sensors' frames are RGGB: with BGGR (tetris-0019) a blue screen and a
 * blue LED came out orange and red. (0019's evidence, grey ratios under a
 * warm lamp, was misread.)
 * Only one sensor streams at a time: the one whose link to seninf was enabled
 * last.
 *
 * Sensor register tables come from Nothing's GPL sensor drivers as firmware
 * files (cmf-cam/NAME.bin, 3-byte records addr_hi addr_lo value; see sensor.py).
 */
#include <linux/arm-smccc.h>
#include <linux/version.h>
#include <linux/clk.h>
#include <linux/debugfs.h>
#include <linux/delay.h>
#include <linux/dma-mapping.h>
#include <linux/firmware.h>
#include <linux/gpio/consumer.h>
#include <linux/i2c.h>
#include <linux/interrupt.h>
#include <linux/io.h>
#include <linux/iopoll.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/of_clk.h>
#include <linux/platform_device.h>
#include <linux/pm_domain.h>
#include <linux/pm_runtime.h>
#include <linux/seq_file.h>
#include <media/media-device.h>
#include <media/v4l2-ctrls.h>
#include <media/v4l2-device.h>
#include <media/v4l2-ioctl.h>
#include <media/v4l2-subdev.h>
#include <media/videobuf2-dma-contig.h>

#include "mtk_cam-seninf.h"
#include "mtk_cam-seninf-hw.h"
#include "mtk_cam-seninf-regs.h"
#include "mtk_csi_phy_3_1/mtk_cam-seninf-seninf1.h"

extern struct mtk_cam_seninf_ops mtk_csi_phy_3_1;
int mux2mux_vr(struct seninf_ctx *ctx, int mux, int cammux, int vc_idx);

/* CAMSV A (camsv-id 0, cammux 0, larb14 ports 0/1) */
#define SV_CENTRAL	0x1a100000
#define SV_INNER	0x1a108000
#define SV_DMA		0x1a110000
#define SV_DMA_INNER	0x1a118000
#define LARB14		0x1a002000
#define SENINF_TOP	0x1a00e000
#define SENINF_ANA	0x11c80000
#define CAMSYS_CG	0x1a000000
#define CAM_VCORE	0x1b204000
#define DISP_IOMMU	0x1e802000
#define GPIO_MODE0	0x10005300	/* 8 pins per register, 4 bits each */
/* topckgen MCLK muxes (dt-bindings mediatek,mt6878-clock.h; the vendor headers reuse the names) */
#define TOP_CAMTG2_SEL	8
#define TOP_CAMTG5_SEL	11

#define SV_FMT_UNPACKED	0xf		/* FORMAT_TAG: 16-bit words, sample << 6 */
#define SV_DONE		BIT(16)		/* DONE_STATUS: SW_GP_PASS1_DONE_0 */
#define PIXMODE		3		/* 8 pixels per clock; 1-pixel mode overruns */
#define DT_RAW10	0x2b

/* Power steps: GPIO number and level, 10 ms apart; the reset GPIO goes high last. */
struct cmf_step {
	u8 pin, val;
};

struct cmf_sensor_desc {
	const char *name;
	int bus;
	u16 addr;
	enum CSI_PORT port;
	bool cphy;
	u8 lanes;
	u64 mipi_rate;		/* SENINF CSI setup (vendor mipi_pixel_rate) */
	u64 pclk;		/* line time = line_length / pclk */
	u32 width, height, line_length, frame_length;
	bool set_frame_length;	/* the mode table runs faster than frame_length */
	u32 exp_min, exp_margin, exp_def;
	u32 gain_min, gain_max, gain_def;
	u32 orientation;
	unsigned int mclk_pin, mclk_id;
	const char *fw[2];
	const struct cmf_step *power;
	u8 reset;
	u16 vcm;		/* focus motor on the same bus (DW9800W), 0: none */
	u16 eeprom;		/* the module's calibration EEPROM, 0: none */
};

/*
 * Pins, orders and timings from the stock device tree and Nothing's sensor
 * drivers. Gain codes as the sensors take them: IMX882 16384 / (16384 - code),
 * GC16B3C code / 1024.
 */
static const struct cmf_step imx882_power[] = {
	{ 25, 0 }, { 1, 1 }, { 22, 1 }, { 21, 1 }, { 23, 1 }, { }
};

static const struct cmf_step gc16b3c_power[] = {
	{ 24, 0 }, { 23, 1 }, { 20, 1 }, { 19, 1 }, { }
};

static const struct cmf_sensor_desc sensors[] = {
	{
		.name = "imx882", .bus = 8, .addr = 0x1a,
		.port = CSI_PORT_1, .cphy = true, .lanes = 3,
		.mipi_rate = 741940000, .pclk = 878400000,
		/* slim_video mode, 120 fps in the table; held at 30 fps */
		.width = 2048, .height = 1152, .line_length = 4024, .frame_length = 7264,
		.set_frame_length = true,
		.exp_min = 8, .exp_margin = 64, .exp_def = 3600,
		.gain_min = 0, .gain_max = 0x3c00, .gain_def = 0x2000,
		.orientation = V4L2_CAMERA_ORIENTATION_BACK,
		.mclk_pin = 93, .mclk_id = TOP_CAMTG2_SEL,
		.fw = { "cmf-cam/imx882_init.bin", "cmf-cam/imx882_slim.bin" },
		.power = imx882_power, .reset = 25,
		.vcm = 0x0c, .eeprom = 0x50,
	}, {
		.name = "gc16b3c", .bus = 4, .addr = 0x10,
		.port = CSI_PORT_0, .cphy = false, .lanes = 4,
		.mipi_rate = 280320000, .pclk = 612000000,
		.width = 2304, .height = 1296, .line_length = 5508, .frame_length = 3664,
		.exp_min = 4, .exp_margin = 16, .exp_def = 1800,
		.gain_min = 0x400, .gain_max = 0x4000, .gain_def = 0x800,
		.orientation = V4L2_CAMERA_ORIENTATION_FRONT,
		.mclk_pin = 96, .mclk_id = TOP_CAMTG5_SEL,
		.fw = { "cmf-cam/gc16b3_init.bin", "cmf-cam/gc16b3_2304.bin" },
		.power = gc16b3c_power, .reset = 24,
	},
};

/* GPIOs in the order of the node's "gpios" property. */
static const u8 gpio_pins[] = { 1, 19, 20, 21, 22, 23, 24, 25 };

static unsigned int rotation[ARRAY_SIZE(sensors)];
module_param_array(rotation, uint, NULL, 0444);
MODULE_PARM_DESC(rotation, "camera_sensor_rotation per sensor (rear, front)");

struct cmf_cam;

struct cmf_sensor {
	const struct cmf_sensor_desc *d;
	struct cmf_cam *cam;
	struct v4l2_subdev sd;
	struct media_pad pad;
	struct v4l2_ctrl_handler ctrls;
	struct i2c_adapter *adap;
	struct clk *mclk;
	bool on;
	struct v4l2_subdev lens;
	struct v4l2_ctrl_handler lens_ctrls;
	struct v4l2_ctrl *focus;
	bool lens_on;
};

struct cmf_buf {
	struct vb2_v4l2_buffer vb;
	struct list_head list;
};

struct cmf_cam {
	struct device *dev;
	void __iomem *sv, *sv_in, *dma, *dma_in, *larb, *top, *ana, *mmu;
	struct clk_bulk_data *clks;
	int nclks;
	struct gpio_descs *gpios;
	u32 *pt;
	dma_addr_t pt_dma;
	struct seninf_core core;
	struct seninf_ctx ctx;

	struct media_device mdev;
	struct v4l2_device v4l2;
	struct cmf_sensor sensor[ARRAY_SIZE(sensors)];
	struct cmf_sensor *active;
	struct v4l2_subdev seninf, camsv;
	struct media_pad seninf_pads[2], camsv_pads[2], vpad;
	struct video_device vdev;
	struct vb2_queue q;
	struct mutex lock;

	spinlock_t slock;	/* queued, armed, sequence */
	struct list_head queued;
	struct cmf_buf *armed;
	u32 sequence;
	bool streaming;
	struct dentry *dbg;
};

/* ---- sensor i2c ---- */

static int sensor_wr(struct cmf_sensor *s, u16 reg, u8 val)
{
	u8 b[3] = { reg >> 8, reg & 0xff, val };
	struct i2c_msg m = { .addr = s->d->addr, .len = 3, .buf = b };
	int ret = i2c_transfer(s->adap, &m, 1);

	return ret == 1 ? 0 : ret < 0 ? ret : -EIO;
}

static int sensor_rd(struct cmf_sensor *s, u16 reg, u8 *val)
{
	u8 b[2] = { reg >> 8, reg & 0xff };
	struct i2c_msg m[2] = {
		{ .addr = s->d->addr, .len = 2, .buf = b },
		{ .addr = s->d->addr, .flags = I2C_M_RD, .len = 1, .buf = val },
	};
	int ret = i2c_transfer(s->adap, m, 2);

	return ret == 2 ? 0 : ret < 0 ? ret : -EIO;
}

static int sensor_wr16(struct cmf_sensor *s, u16 reg, u16 val)
{
	return sensor_wr(s, reg, val >> 8) ?: sensor_wr(s, reg + 1, val & 0xff);
}

static int sensor_table(struct cmf_sensor *s, const char *name)
{
	const struct firmware *fw;
	size_t i;
	int ret;

	ret = request_firmware(&fw, name, s->cam->dev);
	if (ret)
		return ret;
	for (i = 0, ret = 0; i + 3 <= fw->size && !ret; i += 3)
		ret = sensor_wr(s, fw->data[i] << 8 | fw->data[i + 1], fw->data[i + 2]);
	release_firmware(fw);
	return ret;
}

static void set_gpio(struct cmf_cam *cam, u8 pin, int val)
{
	int i;

	for (i = 0; i < ARRAY_SIZE(gpio_pins); i++)
		if (gpio_pins[i] == pin)
			gpiod_set_value_cansleep(cam->gpios->desc[i], val);
}

static void mclk_pin(const struct cmf_sensor_desc *d, u32 func)
{
	unsigned int sh = (d->mclk_pin % 8) * 4;
	void __iomem *r = ioremap(GPIO_MODE0 + (d->mclk_pin / 8) * 0x10, 4);

	if (!r)
		return;
	writel((readl(r) & ~(0xf << sh)) | func << sh, r);
	iounmap(r);
}

static void vcm_release(struct cmf_sensor *s);

static void sensor_power_off(struct cmf_sensor *s)
{
	const struct cmf_step *st;
	int n;

	if (!s->on)
		return;
	vcm_release(s);
	set_gpio(s->cam, s->d->reset, 0);
	for (n = 0; s->d->power[n].pin; n++)
		;
	for (st = s->d->power + n - 1; st >= s->d->power; st--)
		set_gpio(s->cam, st->pin, 0);
	mclk_pin(s->d, 0);
	clk_disable_unprepare(s->mclk);
	s->on = false;
}

static int sensor_power_on(struct cmf_sensor *s)
{
	const struct cmf_step *st;
	u8 id;
	int ret;

	ret = clk_prepare_enable(s->mclk);
	if (ret)
		return ret;
	mclk_pin(s->d, 1);
	s->on = true;
	for (st = s->d->power; st->pin; st++) {
		set_gpio(s->cam, st->pin, st->val);
		usleep_range(10000, 11000);
	}
	set_gpio(s->cam, s->d->reset, 1);
	msleep(20);
	ret = sensor_rd(s, s->d->name[0] == 'i' ? 0x0016 : 0x03f0, &id);
	if (ret) {
		dev_err(s->cam->dev, "%s: no answer on i2c-%d: %d\n", s->d->name, s->d->bus, ret);
		sensor_power_off(s);
	}
	return ret;
}

/*
 * DW9800W at 0x0c, powered with the sensor. Init as Nothing's dw9800w.c:
 * reset, then SAC mode (0x06 = 0x40) and its timing (0x07 = 0x60). Position
 * 0..1023 in 0x03/0x04; seen: 400 sharp at ~50 cm, 0 and 1023 blurred.
 */
static int vcm_wr(struct cmf_sensor *s, u8 reg, u8 val)
{
	u8 b[2] = { reg, val };
	struct i2c_msg m = { .addr = s->d->vcm, .len = 2, .buf = b };

	return i2c_transfer(s->adap, &m, 1) == 1 ? 0 : -EIO;
}

static int vcm_start(struct cmf_sensor *s)
{
	int ret = vcm_wr(s, 0x02, 0x01) ?: vcm_wr(s, 0x02, 0x00);

	usleep_range(100, 200);
	ret = ret ?: vcm_wr(s, 0x02, 0x02) ?: vcm_wr(s, 0x06, 0x40) ?: vcm_wr(s, 0x07, 0x60);
	s->lens_on = !ret;
	return ret ?: v4l2_ctrl_handler_setup(&s->lens_ctrls);
}

static int vcm_move(struct cmf_sensor *s, int at)
{
	return vcm_wr(s, 0x03, at >> 8) ?: vcm_wr(s, 0x04, at & 0xff);
}

/*
 * The lens rests at 512 without current (it moves both ways: the factory
 * codes below are 419 for infinity, 758 for macro). Lowered there in steps
 * and put to standby, as Nothing's driver does, it does not knock.
 */
#define VCM_REST 512

static void vcm_release(struct cmf_sensor *s)
{
	int at = s->focus->cur.val;

	if (!s->lens_on)
		return;
	while (abs(at - VCM_REST) > 100) {
		at += at > VCM_REST ? -100 : 100;
		vcm_move(s, at);
		usleep_range(5000, 6000);
	}
	vcm_move(s, VCM_REST);
	usleep_range(5000, 6000);
	vcm_wr(s, 0x02, 0x20);
	s->lens_on = false;
}

static int lens_s_ctrl(struct v4l2_ctrl *c)
{
	struct cmf_sensor *s = container_of(c->handler, struct cmf_sensor, lens_ctrls);

	if (!s->lens_on || c->id != V4L2_CID_FOCUS_ABSOLUTE)
		return 0;	/* applied by vcm_start() */
	return vcm_move(s, c->val);
}

static const struct v4l2_ctrl_ops lens_ctrl_ops = {
	.s_ctrl = lens_s_ctrl,
};

static const struct v4l2_subdev_ops lens_ops = { };

static int sensor_s_ctrl(struct v4l2_ctrl *c)
{
	struct cmf_sensor *s = container_of(c->handler, struct cmf_sensor, ctrls);

	if (!s->on)
		return 0;	/* applied by v4l2_ctrl_handler_setup() at stream on */
	switch (c->id) {
	case V4L2_CID_EXPOSURE:
		return sensor_wr16(s, 0x0202, c->val);
	case V4L2_CID_ANALOGUE_GAIN:
		return sensor_wr16(s, 0x0204, c->val);
	}
	return 0;
}

static const struct v4l2_ctrl_ops sensor_ctrl_ops = {
	.s_ctrl = sensor_s_ctrl,
};

static int sensor_start(struct cmf_sensor *s)
{
	const struct cmf_sensor_desc *d = s->d;
	int ret;

	ret = sensor_power_on(s);
	if (ret)
		return ret;
	ret = sensor_table(s, d->fw[0]) ?: sensor_table(s, d->fw[1]);
	if (!ret && d->set_frame_length)
		ret = sensor_wr16(s, 0x0340, d->frame_length);
	if (!ret)
		ret = v4l2_ctrl_handler_setup(&s->ctrls);
	if (!ret && d->vcm)
		ret = vcm_start(s);
	if (ret) {
		dev_err(s->cam->dev, "%s: setup failed: %d\n", d->name, ret);
		sensor_power_off(s);
	}
	return ret;
}

/* ---- formats ---- */

static void fill_mbus(const struct cmf_sensor_desc *d, struct v4l2_mbus_framefmt *f)
{
	*f = (struct v4l2_mbus_framefmt){
		.width = d->width, .height = d->height,
		.code = MEDIA_BUS_FMT_SRGGB10_1X10,
		.field = V4L2_FIELD_NONE, .colorspace = V4L2_COLORSPACE_RAW,
	};
}

static int sensor_get_fmt(struct v4l2_subdev *sd, struct v4l2_subdev_state *st,
			  struct v4l2_subdev_format *f)
{
	fill_mbus(container_of(sd, struct cmf_sensor, sd)->d, &f->format);
	return 0;
}

static int sensor_enum_code(struct v4l2_subdev *sd, struct v4l2_subdev_state *st,
			    struct v4l2_subdev_mbus_code_enum *c)
{
	if (c->index)
		return -EINVAL;
	c->code = MEDIA_BUS_FMT_SRGGB10_1X10;
	return 0;
}

/* set_fmt takes the client's info since 7.4; the format is fixed, so it reads back. */
#if LINUX_VERSION_CODE >= KERNEL_VERSION(7, 4, 0)
static int sensor_set_fmt(struct v4l2_subdev *sd, const struct v4l2_subdev_client_info *ci,
		      struct v4l2_subdev_state *st, struct v4l2_subdev_format *f)
#else
static int sensor_set_fmt(struct v4l2_subdev *sd, struct v4l2_subdev_state *st,
		      struct v4l2_subdev_format *f)
#endif
{
	return sensor_get_fmt(sd, st, f);
}

static const struct v4l2_subdev_pad_ops sensor_pad_ops = {
	.get_fmt = sensor_get_fmt,
	.set_fmt = sensor_set_fmt,
	.enum_mbus_code = sensor_enum_code,
};

static const struct v4l2_subdev_ops sensor_ops = {
	.pad = &sensor_pad_ops,
};

/* seninf and camsv pass on whatever the active sensor sends. */
static int pass_get_fmt(struct v4l2_subdev *sd, struct v4l2_subdev_state *st,
			struct v4l2_subdev_format *f)
{
	struct cmf_cam *cam = v4l2_get_subdevdata(sd);

	fill_mbus(cam->active->d, &f->format);
	return 0;
}

/* set_fmt takes the client's info since 7.4; the format is fixed, so it reads back. */
#if LINUX_VERSION_CODE >= KERNEL_VERSION(7, 4, 0)
static int pass_set_fmt(struct v4l2_subdev *sd, const struct v4l2_subdev_client_info *ci,
		      struct v4l2_subdev_state *st, struct v4l2_subdev_format *f)
#else
static int pass_set_fmt(struct v4l2_subdev *sd, struct v4l2_subdev_state *st,
		      struct v4l2_subdev_format *f)
#endif
{
	return pass_get_fmt(sd, st, f);
}

static const struct v4l2_subdev_pad_ops pass_pad_ops = {
	.get_fmt = pass_get_fmt,
	.set_fmt = pass_set_fmt,
	.enum_mbus_code = sensor_enum_code,
};

static const struct v4l2_subdev_ops pass_ops = {
	.pad = &pass_pad_ops,
};

static int seninf_link_setup(struct media_entity *e, const struct media_pad *local,
			     const struct media_pad *remote, u32 flags)
{
	struct cmf_cam *cam = v4l2_get_subdevdata(media_entity_to_v4l2_subdev(e));
	int i;

	if (local->index != 0 || !(flags & MEDIA_LNK_FL_ENABLED))
		return 0;
	if (vb2_is_busy(&cam->q))
		return -EBUSY;
	for (i = 0; i < ARRAY_SIZE(sensors); i++)
		if (remote->entity == &cam->sensor[i].sd.entity)
			cam->active = &cam->sensor[i];
	return 0;
}

static const struct media_entity_operations seninf_entity_ops = {
	.link_setup = seninf_link_setup,
};

/* ---- SENINF ---- */

static void seninf_init(struct cmf_cam *cam)
{
	struct seninf_ctx *ctx = &cam->ctx;
	struct seninf_core *core = &cam->core;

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
	core->dev = cam->dev;
	ctx->core = core;
	ctx->dev = cam->dev;

	mtk_csi_phy_3_1.seninf_num = 12;
	mtk_csi_phy_3_1.mux_num = 13;
	mtk_csi_phy_3_1.cam_mux_num = 0x2b;
	mtk_csi_phy_3_1._init_iomem(ctx, cam->top, cam->ana);
}

/* Route the sensor's CSI port through its SENINF, mux 0 and cammux 0. */
static int seninf_route(struct cmf_cam *cam, const struct cmf_sensor_desc *d)
{
	struct seninf_ctx *ctx = &cam->ctx;
	int ret;

	ret = mtk_csi_phy_3_1._init_port(ctx, d->port);
	if (ret)
		return ret;
	ctx->is_cphy = d->cphy;
	ctx->num_data_lanes = d->lanes;
	ctx->mipi_pixel_rate = d->mipi_rate;
	mtk_csi_phy_3_1._reset(ctx, ctx->seninfIdx);
	ret = mtk_csi_phy_3_1._set_csi_mipi(ctx);
	if (ret)
		return ret;
	mtk_csi_phy_3_1._mux(ctx, 0);
	mtk_csi_phy_3_1._set_mux_ctrl(ctx, 0, 0, 0, MIPI_SENSOR, PIXMODE);
	mtk_csi_phy_3_1._set_top_mux_ctrl(ctx, 0, ctx->seninfIdx);
	mtk_csi_phy_3_1._set_cammux_vc(ctx, 0, 0, DT_RAW10, 1, 1);
	mtk_csi_phy_3_1._set_cammux_tag(ctx, 0, 0, DT_RAW10, 0, 1);
	mtk_csi_phy_3_1._set_cammux_src(ctx, mux2mux_vr(ctx, 0, 0, 0), 0, 0, 0, 0);
	mtk_csi_phy_3_1._set_cammux_chk_pixel_mode(ctx, 0, PIXMODE);
	mtk_csi_phy_3_1._cammux(ctx, 0);
	return 0;
}

/* ---- CAMSV ---- */

static int sv_reset(struct cmf_cam *cam)
{
	u32 v;
	int ret;

	writel(0, cam->dma + 0x20);
	writel(1, cam->dma + 0x20);
	ret = readl_poll_timeout(cam->dma + 0x20, v, v & 0x2, 1, 100000);
	writel(0, cam->sv + 0x7c);	/* DCM_DIS */
	writel(0, cam->sv + 0x1d0);	/* SW_CTL */
	writel(1, cam->sv + 0x1d0);
	writel(0, cam->dma + 0x20);
	writel(0, cam->sv + 0x1d0);
	return ret;
}

static void sv_toggle_db(struct cmf_cam *cam)
{
	u32 v = readl(cam->sv + 0x1b4);	/* MODULE_DB, CAM_DB_EN bit 30 */

	writel(v & ~BIT(30), cam->sv + 0x1b4);
	writel(v | BIT(30), cam->sv + 0x1b4);
	v = readl(cam->sv + 0x14c);	/* PATH_CFG, SYNC_VF_EN_DB_LOAD_DIS bit 8 */
	writel(v | BIT(8), cam->sv + 0x14c);
	writel(v & ~BIT(8), cam->sv + 0x14c);
}

#define FIFO_TH(size, hi, lo) ((((size) * (hi) / 10) & 0xfff) << 16 | (((size) * (lo) / 10) & 0xfff))

/* WDMA FIFO thresholds for CAMSV_0, from downstream get_sv_dma_th_setting(). */
static void sv_dma_thresholds(struct cmf_cam *cam)
{
	static const struct { u16 off, size, lb; } wdma[] = {
		{ 0x00, 3412, 682 },	/* IMG */
		{ 0x10, 128, 26 },	/* LEN */
		{ 0xe0, 0, 682 },	/* IMG2 */
		{ 0xf0, 0, 26 },	/* LEN2 */
	};
	int i;

	for (i = 0; i < ARRAY_SIZE(wdma); i++) {
		void __iomem *r = cam->dma + wdma[i].off;
		unsigned int sz = wdma[i].size;

		writel(BIT(28) | FIFO_TH(sz, 2, 1), r + 0x0);	/* CON1: pre-ultra */
		writel(BIT(28) | FIFO_TH(sz, 2, 1), r + 0x4);	/* CON2: ultra */
		writel(BIT(31) | FIFO_TH(max(sz, (unsigned int)wdma[i].lb), 4, 3),
		       r + 0x8);				/* CON3: urgent */
		writel(BIT(31) | FIFO_TH(sz, 1, 0), r + 0xc);	/* CON4: dvfs */
	}
	writel(0xfff, cam->dma + 0xc00);	/* STG1_EN_CTRL */
	writel(0xfff, cam->dma + 0xc04);	/* STG1_INIT_MODE_CTRL */
	writel(0xfff, cam->dma + 0xc80);
	writel(0xfff, cam->dma + 0xc84);
}

/* Give CAMSV the next buffer: image address, then one more FBC slot. */
static void sv_arm(struct cmf_cam *cam, struct cmf_buf *b)
{
	dma_addr_t a = vb2_dma_contig_plane_dma_addr(&b->vb.vb2_buf, 0);

	writel(lower_32_bits(a), cam->dma + 0x200);
	writel(upper_32_bits(a), cam->dma + 0x204);
	writel(0x8080, cam->sv + 0x540);	/* FBC0: enable, RCNT_INC */
	cam->armed = b;
}

/* Tag 0 setup, in the order the stock CAMSV firmware writes it. */
static void sv_start(struct cmf_cam *cam, const struct cmf_sensor_desc *d)
{
	void __iomem *c = cam->sv, *dm = cam->dma;

	writel(d->width << 16, c + 0x548);		/* GRAB_PXL_TAG1 */
	writel(d->height << 16, c + 0x54c);		/* GRAB_LIN_TAG1 */
	writel(SV_FMT_UNPACKED, c + 0x554);		/* FORMAT_TAG1 */
	writel(1, c + 0x55c);				/* CONFIG_TAG1 */
	writel(0x8000, c + 0x540);			/* FBC0: enable */
	writel((d->width * 2) << 16 | 0x10, dm + 0x210);	/* WDMA_BASIC_IMG1: stride */
	writel(0x10, dm + 0xa10);
	writel(0, dm + 0x218);
	writel(0, dm + 0x21c);
	writel(0, dm + 0x220);
	writel(0, dm + 0x224);
	writel(1, c + 0x140);				/* SEN_MODE: CMOS_EN */
	writel(3, c + 0x18c);
	writel(0x20, c + 0x170);
	writel(0, c + 0x144);
	writel(1, c + 0x40);				/* DMA_EN_IMG */
	writel(1, c + 0x44);
	writel(0x101, dm + 0xf30);
	writel(0xf0000, c + 0x344);			/* DONE_STATUS_EN */
	writel(0x700, c + 0x34c);			/* ERR_STATUS_EN */
	writel(0x4, c + 0x35c);				/* SOF_STATUS_EN */
	writel(0x11111111, c + 0x36c);
	writel(0, c + 0x1d4);
	writel(0, c + 0x1d8);
	writel(1, c + 0x1b8);				/* GROUP_TAG0 */
	writel(0, c + 0x1bc);
	writel(0, c + 0x1c0);
	writel(0, c + 0x1c4);
	writel(1, c + 0x1c8);				/* LAST_TAG */
	writel(1, c + 0x1cc);				/* FIRST_TAG */
	writel(1, c + 0x57c);				/* frame sequence, tag 0 */
	sv_toggle_db(cam);
	writel(readl(c + 0x148) | 1, c + 0x148);	/* VF_CON: VFDATA_EN */
	sv_toggle_db(cam);
}

static void sv_stop(struct cmf_cam *cam)
{
	writel(readl(cam->sv + 0x148) & ~1, cam->sv + 0x148);
	sv_toggle_db(cam);
	writel(0, cam->sv + 0x40);
	writel(0, cam->sv + 0x344);
	writel(0, cam->sv + 0x34c);
	writel(0, cam->sv + 0x35c);
}

static irqreturn_t sv_irq(int irq, void *data)
{
	struct cmf_cam *cam = data;
	struct cmf_buf *done = NULL, *next;
	u32 st = readl(cam->sv + 0x348);	/* DONE_STATUS, read-clear */
	u32 err = readl(cam->sv_in + 0x350);

	readl(cam->sv + 0x360);			/* SOF_STATUS */
	if (err)
		dev_dbg_ratelimited(cam->dev, "camsv err %#x\n", err);
	if (!(st & SV_DONE))
		return IRQ_HANDLED;

	spin_lock(&cam->slock);
	if (cam->streaming && cam->armed) {
		done = cam->armed;
		cam->armed = NULL;
		next = list_first_entry_or_null(&cam->queued, struct cmf_buf, list);
		if (next) {
			list_del(&next->list);
			sv_arm(cam, next);
		}
		done->vb.sequence = cam->sequence++;
	}
	spin_unlock(&cam->slock);
	if (done) {
		done->vb.vb2_buf.timestamp = ktime_get_ns();
		done->vb.field = V4L2_FIELD_NONE;
		vb2_buffer_done(&done->vb.vb2_buf, VB2_BUF_STATE_DONE);
	}
	return IRQ_HANDLED;
}

/* ---- IOMMU ---- */

/*
 * shortcut: the disp M4U (0x1e802000) is shadowed by the hypervisor and has no
 * kernel driver for mt6878. Our table maps DRAM below 4 GiB 1:1 in 1 MiB
 * sections, synced once by SMC (IDs from MediaTek's mtk_iommu.c): the
 * hypervisor takes only the first range synced, so per-buffer syncs fail.
 * Camera DMA can reach all low DRAM, as without an IOMMU; replace with a real
 * mt6878 IOMMU driver.
 */
#define M4U_BASE	0x40000000	/* DRAM start */
#define M4U_SIZE	0xc0000000
static void m4u_map(struct cmf_cam *cam, dma_addr_t a, size_t size)
{
	struct arm_smccc_res r;
	u64 end = a + size - 1;
	u32 mb;

	for (mb = a >> 20; mb <= end >> 20; mb++)
		cam->pt[mb] = (mb << 20) | BIT(19) | BIT(17) | BIT(16) | BIT(11) | BIT(10) | 0x2;
	wmb();
	writel(3, cam->mmu + 0x2c);	/* INV_SEL_GEN2: both MMUs */
	writel(2, cam->mmu + 0x20);	/* invalidate all */
	arm_smccc_smc(0xbb00ffa7, (lower_32_bits(a) & GENMASK(31, 12)) | upper_32_bits(a),
		      (lower_32_bits(end) & GENMASK(31, 12)) | upper_32_bits(end),
		      0 /* MM_TABLE */, 0, 0, 0, 0, &r);
	arm_smccc_smc(0xbb00ffa6, lower_32_bits(a), upper_32_bits(a), 0, 0, 0, 0, 0, &r);
	dev_info(cam->dev, "m4u: %pad +%#zx, IOVA %pad -> %#lx\n", &a, size, &a, r.a0);
}

static int m4u_init(struct cmf_cam *cam)
{
	struct arm_smccc_res r;

	cam->mmu = devm_ioremap(cam->dev, DISP_IOMMU, 0x1000);
	cam->pt = dmam_alloc_coherent(cam->dev, SZ_16K, &cam->pt_dma, GFP_KERNEL);
	if (!cam->mmu || !cam->pt || (cam->pt_dma & (SZ_16K - 1)))
		return -ENOMEM;
	writel(lower_32_bits(cam->pt_dma), cam->mmu);
	arm_smccc_smc(0xbb00ffa4, 0, 0, 0, 0, 0, 0, 0, &r);	/* hypervisor M4U on? */
	dev_info(cam->dev, "m4u: table at %pad, hyp type2 %lu\n", &cam->pt_dma, r.a0);
	m4u_map(cam, M4U_BASE, M4U_SIZE);
	return 0;
}

/* ---- vb2 ---- */

static struct cmf_buf *to_buf(struct vb2_buffer *vb)
{
	return container_of(to_vb2_v4l2_buffer(vb), struct cmf_buf, vb);
}

static u32 frame_size(const struct cmf_sensor_desc *d)
{
	return d->width * 2 * d->height;
}

static int q_setup(struct vb2_queue *q, unsigned int *nbufs, unsigned int *nplanes,
		   unsigned int sizes[], struct device *alloc[])
{
	struct cmf_cam *cam = vb2_get_drv_priv(q);
	u32 size = frame_size(cam->active->d);

	if (*nplanes)
		return *nplanes == 1 && sizes[0] >= size ? 0 : -EINVAL;
	*nplanes = 1;
	sizes[0] = size;
	return 0;
}

static int buf_init(struct vb2_buffer *vb)
{
	dma_addr_t a = vb2_dma_contig_plane_dma_addr(vb, 0);

	if (a < M4U_BASE || upper_32_bits(a + vb2_plane_size(vb, 0) - 1))
		return -EINVAL;		/* outside the M4U table */
	return 0;
}

static int buf_prepare(struct vb2_buffer *vb)
{
	struct cmf_cam *cam = vb2_get_drv_priv(vb->vb2_queue);
	u32 size = frame_size(cam->active->d);

	if (vb2_plane_size(vb, 0) < size)
		return -EINVAL;
	vb2_set_plane_payload(vb, 0, size);
	return 0;
}

static void buf_queue(struct vb2_buffer *vb)
{
	struct cmf_cam *cam = vb2_get_drv_priv(vb->vb2_queue);
	struct cmf_buf *b = to_buf(vb);
	unsigned long flags;

	spin_lock_irqsave(&cam->slock, flags);
	if (cam->streaming && !cam->armed)
		sv_arm(cam, b);
	else
		list_add_tail(&b->list, &cam->queued);
	spin_unlock_irqrestore(&cam->slock, flags);
}

static void return_all(struct cmf_cam *cam, enum vb2_buffer_state state)
{
	struct cmf_buf *b, *tmp;
	unsigned long flags;

	spin_lock_irqsave(&cam->slock, flags);
	if (cam->armed)
		list_add(&cam->armed->list, &cam->queued);
	cam->armed = NULL;
	list_for_each_entry_safe(b, tmp, &cam->queued, list) {
		list_del(&b->list);
		vb2_buffer_done(&b->vb.vb2_buf, state);
	}
	spin_unlock_irqrestore(&cam->slock, flags);
}

/* Camera power and the gates the stock DT names on the SMI sub-commons. */
static int cam_power_on(struct cmf_cam *cam)
{
	void __iomem *cg, *vc;
	int ret;

	ret = pm_runtime_resume_and_get(cam->dev);
	if (ret)
		return ret;
	ret = clk_bulk_prepare_enable(cam->nclks, cam->clks);
	if (ret) {
		pm_runtime_put(cam->dev);
		return ret;
	}
	/*
	 * shortcut: the camera SMI sub-commons also want larb13, larb29, mraw
	 * and the c2mm0 DCM gate (stock DT); opened by hand until the DT names them.
	 */
	cg = ioremap(CAMSYS_CG, 0x60);
	vc = ioremap(CAM_VCORE, 0x30);
	if (cg && vc) {
		writel(BIT(0) | BIT(3) | BIT(8), cg + 0x8);
		writel(readl(vc + 0x2c) | 1, vc + 0x2c);
		/* camsys-top reset of CAMSV A, as sv_reset_by_camsys_top() does */
		writel(0, cg + 0x58);
		writel(3, cg + 0x58);
		writel(0, cg + 0x58);
	}
	/* larb14 cqi/imgo out of physical mode, as the bring-up had it */
	writel(readl(cam->larb + 0x380) & ~1, cam->larb + 0x380);
	writel(readl(cam->larb + 0x384) & ~1, cam->larb + 0x384);
	if (cg)
		iounmap(cg);
	if (vc)
		iounmap(vc);
	return 0;
}

static void cam_power_off(struct cmf_cam *cam)
{
	clk_bulk_disable_unprepare(cam->nclks, cam->clks);
	pm_runtime_put(cam->dev);
}

/*
 * The factory focus codes in the module's EEPROM (16-bit addresses),
 * big-endian: macro at 0x1e, infinity at 0x20 (Nothing's cam_cal, imx882
 * layout). Seen on this phone: 758 and 419. Nothing in focus lies outside
 * them but for posture and temperature (facing down, 40 cm came into focus
 * at 448), so the lens control spans them and a margin, and a focus sweep
 * covers about half the travel.
 */
#define AF_MARGIN 100

static void lens_range(struct cmf_cam *cam, struct cmf_sensor *s)
{
	/* not v4l2_ctrl_find(): seninf_stubs.c replaces it in this module */
	struct v4l2_ctrl *c = s->focus;
	u8 a[2] = { 0x00, 0x1e }, v[4];
	struct i2c_msg m[2] = {
		{ .addr = s->d->eeprom, .len = 2, .buf = a },
		{ .addr = s->d->eeprom, .flags = I2C_M_RD, .len = 4, .buf = v },
	};
	int ret, macro, inf;

	if (!s->d->eeprom)
		return;
	ret = cam_power_on(cam);
	if (ret)
		goto out;
	ret = sensor_power_on(s);
	if (!ret) {
		ret = i2c_transfer(s->adap, m, 2) == 2 ? 0 : -EIO;
		sensor_power_off(s);
	}
	cam_power_off(cam);
	if (ret)
		goto out;
	macro = v[0] << 8 | v[1];
	inf = v[2] << 8 | v[3];
	if (inf < 1 || macro > 1022 || macro - inf < 100) {
		ret = -EINVAL;
		goto out;
	}
	dev_info(cam->dev, "%s: focus calibration: infinity %d, macro %d\n", s->d->name, inf, macro);
	v4l2_ctrl_modify_range(c, max(0, inf - AF_MARGIN), min(1023, macro + AF_MARGIN), 1, inf);
	return;
out:
	dev_warn(cam->dev, "%s: no focus calibration (%d): full travel\n", s->d->name, ret);
}

static int start_streaming(struct vb2_queue *q, unsigned int count)
{
	struct cmf_cam *cam = vb2_get_drv_priv(q);
	struct cmf_sensor *s = cam->active;
	struct cmf_buf *b;
	unsigned long flags;
	int ret;

	ret = cam_power_on(cam);
	if (ret)
		goto err;
	ret = sensor_start(s);
	if (ret)
		goto err_power;
	if (sv_reset(cam))
		dev_warn(cam->dev, "camsv dma reset timeout\n");
	sv_dma_thresholds(cam);
	ret = seninf_route(cam, s->d);
	if (ret)
		goto err_sensor;

	spin_lock_irqsave(&cam->slock, flags);
	cam->sequence = 0;
	cam->streaming = true;
	b = list_first_entry(&cam->queued, struct cmf_buf, list);
	list_del(&b->list);
	sv_start(cam, s->d);
	sv_arm(cam, b);
	spin_unlock_irqrestore(&cam->slock, flags);

	ret = sensor_wr(s, 0x0100, 1);
	if (ret)
		goto err_sv;
	return 0;

err_sv:
	spin_lock_irqsave(&cam->slock, flags);
	cam->streaming = false;
	spin_unlock_irqrestore(&cam->slock, flags);
	sv_stop(cam);
err_sensor:
	sensor_power_off(s);
err_power:
	cam_power_off(cam);
err:
	return_all(cam, VB2_BUF_STATE_QUEUED);
	return ret;
}

static void stop_streaming(struct vb2_queue *q)
{
	struct cmf_cam *cam = vb2_get_drv_priv(q);
	unsigned long flags;

	sensor_wr(cam->active, 0x0100, 0);
	spin_lock_irqsave(&cam->slock, flags);
	cam->streaming = false;
	spin_unlock_irqrestore(&cam->slock, flags);
	sv_stop(cam);
	sensor_power_off(cam->active);
	cam_power_off(cam);
	return_all(cam, VB2_BUF_STATE_ERROR);
}

static const struct vb2_ops q_ops = {
	.queue_setup = q_setup,
	.buf_init = buf_init,
	.buf_prepare = buf_prepare,
	.buf_queue = buf_queue,
	.start_streaming = start_streaming,
	.stop_streaming = stop_streaming,
};

/* ---- video node ---- */

static int vid_querycap(struct file *f, void *fh, struct v4l2_capability *cap)
{
	strscpy(cap->driver, "cmf-camera", sizeof(cap->driver));
	strscpy(cap->card, "CMF Phone 1 CAMSV", sizeof(cap->card));
	return 0;
}

static int vid_enum_fmt(struct file *f, void *fh, struct v4l2_fmtdesc *d)
{
	if (d->index)
		return -EINVAL;
	d->pixelformat = V4L2_PIX_FMT_SRGGB16;
	return 0;
}

static int vid_fmt(struct file *f, void *fh, struct v4l2_format *fmt)
{
	struct cmf_cam *cam = video_drvdata(f);
	const struct cmf_sensor_desc *d = cam->active->d;
	struct v4l2_pix_format_mplane *p = &fmt->fmt.pix_mp;

	memset(p, 0, sizeof(*p));
	p->width = d->width;
	p->height = d->height;
	p->pixelformat = V4L2_PIX_FMT_SRGGB16;
	p->field = V4L2_FIELD_NONE;
	p->colorspace = V4L2_COLORSPACE_RAW;
	p->num_planes = 1;
	p->plane_fmt[0].bytesperline = d->width * 2;
	p->plane_fmt[0].sizeimage = frame_size(d);
	return 0;
}

static int vid_s_fmt(struct file *f, void *fh, struct v4l2_format *fmt)
{
	struct cmf_cam *cam = video_drvdata(f);

	if (vb2_is_busy(&cam->q))
		return -EBUSY;
	return vid_fmt(f, fh, fmt);
}

static const struct v4l2_ioctl_ops vid_ioctl_ops = {
	.vidioc_querycap = vid_querycap,
	.vidioc_enum_fmt_vid_cap = vid_enum_fmt,
	.vidioc_g_fmt_vid_cap_mplane = vid_fmt,
	.vidioc_try_fmt_vid_cap_mplane = vid_fmt,
	.vidioc_s_fmt_vid_cap_mplane = vid_s_fmt,
	.vidioc_reqbufs = vb2_ioctl_reqbufs,
	.vidioc_create_bufs = vb2_ioctl_create_bufs,
	.vidioc_prepare_buf = vb2_ioctl_prepare_buf,
	.vidioc_querybuf = vb2_ioctl_querybuf,
	.vidioc_qbuf = vb2_ioctl_qbuf,
	.vidioc_dqbuf = vb2_ioctl_dqbuf,
	.vidioc_expbuf = vb2_ioctl_expbuf,
	.vidioc_streamon = vb2_ioctl_streamon,
	.vidioc_streamoff = vb2_ioctl_streamoff,
};

static const struct v4l2_file_operations vid_fops = {
	.owner = THIS_MODULE,
	.open = v4l2_fh_open,
	.release = vb2_fop_release,
	.poll = vb2_fop_poll,
	.mmap = vb2_fop_mmap,
	.unlocked_ioctl = video_ioctl2,
};

/* ---- debugfs ---- */

static int status_show(struct seq_file *s, void *unused)
{
	struct cmf_cam *cam = s->private;
	static const u16 c_regs[] = { 0x140, 0x148, 0x14c, 0x1b4, 0x344, 0x34c,
				      0x350, 0x35c, 0x540, 0x544, 0x548, 0x54c,
				      0x554, 0x55c };
	static const u16 d_regs[] = { 0x200, 0x204, 0x210, 0x20 };
	int i;

	seq_printf(s, "active %s, sequence %u\n", cam->active->d->name, cam->sequence);
	/* camsys registers hang the bus while cam-main is off */
	if (pm_runtime_get_if_active(cam->dev) <= 0)
		return 0;
	for (i = 0; i < ARRAY_SIZE(c_regs); i++)
		seq_printf(s, "sv %03x out %08x in %08x\n", c_regs[i],
			   readl(cam->sv + c_regs[i]), readl(cam->sv_in + c_regs[i]));
	for (i = 0; i < ARRAY_SIZE(d_regs); i++)
		seq_printf(s, "dma %03x out %08x in %08x\n", d_regs[i],
			   readl(cam->dma + d_regs[i]), readl(cam->dma_in + d_regs[i]));
	seq_printf(s, "seninf mux0 size %08x\n", readl(cam->top + 0xd30));
	pm_runtime_put(cam->dev);
	return 0;
}
DEFINE_SHOW_ATTRIBUTE(status);

/* ---- probe ---- */

static int sensor_init(struct cmf_cam *cam, int i)
{
	struct cmf_sensor *s = &cam->sensor[i];
	const struct cmf_sensor_desc *d = &sensors[i];
	struct of_phandle_args a = { .args_count = 1, .args = { d->mclk_id } };
	struct v4l2_ctrl_handler *h = &s->ctrls;
	struct v4l2_ctrl *c;
	int ret;

	s->d = d;
	s->cam = cam;
	s->adap = i2c_get_adapter(d->bus);
	if (!s->adap)
		return -EPROBE_DEFER;
	a.np = of_find_compatible_node(NULL, NULL, "mediatek,mt6878-topckgen");
	s->mclk = a.np ? of_clk_get_from_provider(&a) : ERR_PTR(-ENODEV);
	of_node_put(a.np);
	if (IS_ERR(s->mclk))
		return PTR_ERR(s->mclk);

	v4l2_ctrl_handler_init(h, 6);
	v4l2_ctrl_new_std(h, &sensor_ctrl_ops, V4L2_CID_EXPOSURE, d->exp_min,
			  d->frame_length - d->exp_margin, 1, d->exp_def);
	v4l2_ctrl_new_std(h, &sensor_ctrl_ops, V4L2_CID_ANALOGUE_GAIN, d->gain_min,
			  d->gain_max, 1, d->gain_def);
	c = v4l2_ctrl_new_std(h, NULL, V4L2_CID_HBLANK, d->line_length - d->width,
			      d->line_length - d->width, 1, d->line_length - d->width);
	if (c)
		c->flags |= V4L2_CTRL_FLAG_READ_ONLY;
	c = v4l2_ctrl_new_std(h, NULL, V4L2_CID_VBLANK, d->frame_length - d->height,
			      d->frame_length - d->height, 1, d->frame_length - d->height);
	if (c)
		c->flags |= V4L2_CTRL_FLAG_READ_ONLY;
	v4l2_ctrl_new_std(h, NULL, V4L2_CID_PIXEL_RATE, d->pclk, d->pclk, 1, d->pclk);
	v4l2_ctrl_new_std_menu(h, NULL, V4L2_CID_CAMERA_ORIENTATION,
			       V4L2_CAMERA_ORIENTATION_EXTERNAL, 0, d->orientation);
	v4l2_ctrl_new_std(h, NULL, V4L2_CID_CAMERA_SENSOR_ROTATION, rotation[i],
			  rotation[i], 1, rotation[i]);
	if (h->error)
		return h->error;

	v4l2_subdev_init(&s->sd, &sensor_ops);
	s->sd.ctrl_handler = h;
	s->sd.flags |= V4L2_SUBDEV_FL_HAS_DEVNODE;
	s->sd.entity.function = MEDIA_ENT_F_CAM_SENSOR;
	snprintf(s->sd.name, sizeof(s->sd.name), "%s %d-%04x", d->name, d->bus, d->addr);
	s->pad.flags = MEDIA_PAD_FL_SOURCE;
	ret = media_entity_pads_init(&s->sd.entity, 1, &s->pad);
	ret = ret ?: v4l2_device_register_subdev(&cam->v4l2, &s->sd);
	if (ret || !d->vcm)
		return ret;

	v4l2_ctrl_handler_init(&s->lens_ctrls, 1);
	s->focus = v4l2_ctrl_new_std(&s->lens_ctrls, &lens_ctrl_ops, V4L2_CID_FOCUS_ABSOLUTE,
				     0, 1023, 1, VCM_REST);
	if (s->lens_ctrls.error)
		return s->lens_ctrls.error;
	v4l2_subdev_init(&s->lens, &lens_ops);
	s->lens.ctrl_handler = &s->lens_ctrls;
	s->lens.flags |= V4L2_SUBDEV_FL_HAS_DEVNODE;
	s->lens.entity.function = MEDIA_ENT_F_LENS;
	snprintf(s->lens.name, sizeof(s->lens.name), "dw9800w %d-%04x", d->bus, d->vcm);
	ret = media_entity_pads_init(&s->lens.entity, 0, NULL);
	return ret ?: v4l2_device_register_subdev(&cam->v4l2, &s->lens);
}

static int pass_init(struct cmf_cam *cam, struct v4l2_subdev *sd, struct media_pad *pads,
		     const char *name, u32 function)
{
	v4l2_subdev_init(sd, &pass_ops);
	v4l2_set_subdevdata(sd, cam);
	sd->flags |= V4L2_SUBDEV_FL_HAS_DEVNODE;
	sd->entity.function = function;
	strscpy(sd->name, name, sizeof(sd->name));
	pads[0].flags = MEDIA_PAD_FL_SINK;
	pads[1].flags = MEDIA_PAD_FL_SOURCE;
	return media_entity_pads_init(&sd->entity, 2, pads) ?:
	       v4l2_device_register_subdev(&cam->v4l2, sd);
}

static int cmf_cam_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct dev_pm_domain_list *pds;
	struct video_device *vdev;
	struct cmf_cam *cam;
	struct vb2_queue *q;
	int ret, i, irq;

	cam = devm_kzalloc(dev, sizeof(*cam), GFP_KERNEL);
	if (!cam)
		return -ENOMEM;
	cam->dev = dev;
	mutex_init(&cam->lock);
	spin_lock_init(&cam->slock);
	INIT_LIST_HEAD(&cam->queued);
	platform_set_drvdata(pdev, cam);

	ret = devm_pm_domain_attach_list(dev, NULL, &pds);
	if (ret < 0)
		return dev_err_probe(dev, ret, "power domains\n");
	cam->nclks = devm_clk_bulk_get_all(dev, &cam->clks);
	if (cam->nclks < 0)
		return dev_err_probe(dev, cam->nclks, "clocks\n");
	cam->gpios = devm_gpiod_get_array(dev, NULL, GPIOD_OUT_LOW);
	if (IS_ERR(cam->gpios))
		return dev_err_probe(dev, PTR_ERR(cam->gpios), "gpios\n");
	if (cam->gpios->ndescs != ARRAY_SIZE(gpio_pins))
		return dev_err_probe(dev, -EINVAL, "want %zu gpios\n", ARRAY_SIZE(gpio_pins));
	irq = platform_get_irq(pdev, 0);
	if (irq < 0)
		return irq;

	cam->sv = devm_ioremap(dev, SV_CENTRAL, 0x1000);
	cam->sv_in = devm_ioremap(dev, SV_INNER, 0x1000);
	cam->dma = devm_ioremap(dev, SV_DMA, 0x1000);
	cam->dma_in = devm_ioremap(dev, SV_DMA_INNER, 0x1000);
	cam->larb = devm_ioremap(dev, LARB14, 0x1000);
	cam->top = devm_ioremap(dev, SENINF_TOP, 0x18000);
	cam->ana = devm_ioremap(dev, SENINF_ANA, 0x30000);
	if (!cam->sv || !cam->sv_in || !cam->dma || !cam->dma_in || !cam->larb ||
	    !cam->top || !cam->ana)
		return -ENOMEM;
	/* The M4U table only maps the low 4 GiB. */
	ret = dma_set_mask_and_coherent(dev, DMA_BIT_MASK(32));
	if (ret)
		return ret;
	ret = m4u_init(cam);
	if (ret)
		return ret;
	seninf_init(cam);
	pm_runtime_enable(dev);

	ret = devm_request_irq(dev, irq, sv_irq, 0, dev_name(dev), cam);
	if (ret)
		goto err_rpm;

	cam->mdev.dev = dev;
	strscpy(cam->mdev.model, "CMF Phone 1 camera", sizeof(cam->mdev.model));
	/* braun picks its MediaTek path by this name */
	strscpy(cam->mdev.driver_name, "mtk-seninf", sizeof(cam->mdev.driver_name));
	media_device_init(&cam->mdev);
	cam->v4l2.mdev = &cam->mdev;
	ret = v4l2_device_register(dev, &cam->v4l2);
	if (ret)
		goto err_mdev;

	for (i = 0; i < ARRAY_SIZE(sensors); i++) {
		ret = sensor_init(cam, i);
		if (ret)
			goto err_v4l2;
		if (sensors[i].vcm)
			lens_range(cam, &cam->sensor[i]);
	}
	cam->active = &cam->sensor[0];
	ret = pass_init(cam, &cam->seninf, cam->seninf_pads, "seninf",
			MEDIA_ENT_F_VID_IF_BRIDGE) ?:
	      pass_init(cam, &cam->camsv, cam->camsv_pads, "camsv",
			MEDIA_ENT_F_PROC_VIDEO_PIXEL_FORMATTER);
	if (ret)
		goto err_v4l2;
	cam->seninf.entity.ops = &seninf_entity_ops;

	q = &cam->q;
	q->type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
	q->io_modes = VB2_MMAP | VB2_DMABUF;
	q->drv_priv = cam;
	q->buf_struct_size = sizeof(struct cmf_buf);
	q->ops = &q_ops;
	q->mem_ops = &vb2_dma_contig_memops;
	q->timestamp_flags = V4L2_BUF_FLAG_TIMESTAMP_MONOTONIC;
	q->min_queued_buffers = 1;
	q->allow_cache_hints = 1;
	q->lock = &cam->lock;
	q->dev = dev;
	ret = vb2_queue_init(q);
	if (ret)
		goto err_v4l2;

	vdev = &cam->vdev;
	strscpy(vdev->name, "camsv video", sizeof(vdev->name));
	vdev->fops = &vid_fops;
	vdev->ioctl_ops = &vid_ioctl_ops;
	vdev->v4l2_dev = &cam->v4l2;
	vdev->queue = q;
	vdev->lock = &cam->lock;
	vdev->release = video_device_release_empty;
	vdev->device_caps = V4L2_CAP_VIDEO_CAPTURE_MPLANE | V4L2_CAP_STREAMING;
	cam->vpad.flags = MEDIA_PAD_FL_SINK;
	video_set_drvdata(vdev, cam);
	ret = media_entity_pads_init(&vdev->entity, 1, &cam->vpad);
	if (ret)
		goto err_v4l2;
	ret = video_register_device(vdev, VFL_TYPE_VIDEO, -1);
	if (ret)
		goto err_v4l2;

	for (i = 0; i < ARRAY_SIZE(sensors) && !ret; i++) {
		ret = media_create_pad_link(&cam->sensor[i].sd.entity, 0, &cam->seninf.entity, 0,
					    i == 0 ? MEDIA_LNK_FL_ENABLED : 0);
		if (!ret && sensors[i].vcm)
			ret = PTR_ERR_OR_ZERO(media_create_ancillary_link(&cam->sensor[i].sd.entity,
									  &cam->sensor[i].lens.entity));
	}
	ret = ret ?: media_create_pad_link(&cam->seninf.entity, 1, &cam->camsv.entity, 0,
					   MEDIA_LNK_FL_ENABLED);
	ret = ret ?: media_create_pad_link(&cam->camsv.entity, 1, &vdev->entity, 0,
					   MEDIA_LNK_FL_ENABLED);
	ret = ret ?: v4l2_device_register_subdev_nodes(&cam->v4l2);
	ret = ret ?: media_device_register(&cam->mdev);
	if (ret)
		goto err_vdev;

	cam->dbg = debugfs_create_dir("cmf-cam", NULL);
	debugfs_create_file("status", 0400, cam->dbg, cam, &status_fops);
	dev_info(dev, "camera ready: %s, %s\n", sensors[0].name, sensors[1].name);
	return 0;

err_vdev:
	video_unregister_device(vdev);
err_v4l2:
	v4l2_device_unregister(&cam->v4l2);
	for (i = 0; i < ARRAY_SIZE(sensors); i++) {
		v4l2_ctrl_handler_free(&cam->sensor[i].ctrls);
		v4l2_ctrl_handler_free(&cam->sensor[i].lens_ctrls);
		if (!IS_ERR_OR_NULL(cam->sensor[i].mclk))
			clk_put(cam->sensor[i].mclk);
		if (cam->sensor[i].adap)
			i2c_put_adapter(cam->sensor[i].adap);
	}
err_mdev:
	media_device_cleanup(&cam->mdev);
err_rpm:
	pm_runtime_disable(dev);
	return ret;
}

static void cmf_cam_remove(struct platform_device *pdev)
{
	struct cmf_cam *cam = platform_get_drvdata(pdev);
	int i;

	debugfs_remove_recursive(cam->dbg);
	media_device_unregister(&cam->mdev);
	video_unregister_device(&cam->vdev);
	v4l2_device_unregister(&cam->v4l2);
	for (i = 0; i < ARRAY_SIZE(sensors); i++) {
		v4l2_ctrl_handler_free(&cam->sensor[i].ctrls);
		v4l2_ctrl_handler_free(&cam->sensor[i].lens_ctrls);
		clk_put(cam->sensor[i].mclk);
		i2c_put_adapter(cam->sensor[i].adap);
	}
	media_device_cleanup(&cam->mdev);
	pm_runtime_disable(&pdev->dev);
}

static const struct of_device_id cmf_cam_of_match[] = {
	{ .compatible = "nothing,tetris-camera-power-test" },
	{ }
};
MODULE_DEVICE_TABLE(of, cmf_cam_of_match);

static struct platform_driver cmf_cam_driver = {
	.probe = cmf_cam_probe,
	.remove = cmf_cam_remove,
	.driver = {
		.name = "cmf-cam",
		.of_match_table = cmf_cam_of_match,
	},
};
module_platform_driver(cmf_cam_driver);

MODULE_DESCRIPTION("CMF Phone 1 raw camera capture (SENINF + CAMSV)");
MODULE_LICENSE("GPL");
