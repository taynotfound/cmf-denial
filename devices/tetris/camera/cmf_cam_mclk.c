// SPDX-License-Identifier: GPL-2.0
/* Bring-up test: front camera MCLK (camtg5, 24 MHz) on pin 96. Load = on, unload = off. */
#include <linux/clk.h>
#include <linux/io.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/of_clk.h>
#include <dt-bindings/clock/mediatek,mt6878-clock.h>

#define PIN96_MODE 0x100053c0	/* GPIO_MODE12: pins 96-103, 4 bits each */

static struct clk *mclk;

static void pin96_mode(u32 func)
{
	void __iomem *r = ioremap(PIN96_MODE, 4);

	writel((readl(r) & ~0xf) | func, r);
	iounmap(r);
}

static int __init cam_mclk_init(void)
{
	struct of_phandle_args a = { .args_count = 1, .args = { CLK_TOP_CAMTG5_SEL } };
	int ret;

	a.np = of_find_compatible_node(NULL, NULL, "mediatek,mt6878-topckgen");
	if (!a.np)
		return -ENODEV;
	mclk = of_clk_get_from_provider(&a);
	of_node_put(a.np);
	if (IS_ERR(mclk))
		return PTR_ERR(mclk);
	ret = clk_prepare_enable(mclk);
	if (ret) {
		clk_put(mclk);
		return ret;
	}
	pin96_mode(1);
	pr_info("cmf_cam_mclk: on, %lu Hz\n", clk_get_rate(mclk));
	return 0;
}

static void __exit cam_mclk_exit(void)
{
	pin96_mode(0);
	clk_disable_unprepare(mclk);
	clk_put(mclk);
}

module_init(cam_mclk_init);
module_exit(cam_mclk_exit);
MODULE_LICENSE("GPL");
