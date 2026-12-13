// SPDX-License-Identifier: GPL-2.0
/*
 * Bring-up test: camera MCLK at 24 MHz. Front: camtg5 on pin 96 (default).
 * rear=1: camtg2 on pin 93 (IMX882). Load = on, unload = off.
 */
#include <linux/clk.h>
#include <linux/io.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/of_clk.h>
#include <dt-bindings/clock/mediatek,mt6878-clock.h>

#define GPIO_MODE0 0x10005300	/* 8 pins per register, 4 bits each */

static bool rear;
module_param(rear, bool, 0444);
static struct clk *mclk;

static void pin_mode(u32 func)
{
	unsigned int pin = rear ? 93 : 96, sh = (pin % 8) * 4;
	void __iomem *r = ioremap(GPIO_MODE0 + (pin / 8) * 0x10, 4);

	writel((readl(r) & ~(0xf << sh)) | func << sh, r);
	iounmap(r);
}

static int __init cam_mclk_init(void)
{
	struct of_phandle_args a = { .args_count = 1, .args = { CLK_TOP_CAMTG5_SEL } };

	if (rear)
		a.args[0] = CLK_TOP_CAMTG2_SEL;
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
	pin_mode(1);
	pr_info("cmf_cam_mclk: on, %lu Hz\n", clk_get_rate(mclk));
	return 0;
}

static void __exit cam_mclk_exit(void)
{
	pin_mode(0);
	clk_disable_unprepare(mclk);
	clk_put(mclk);
}

module_init(cam_mclk_init);
module_exit(cam_mclk_exit);
MODULE_LICENSE("GPL");
