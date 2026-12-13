// SPDX-License-Identifier: GPL-2.0
/*
 * Bring-up test: cam-main (with cam-vcore and mm-infra above it) is on while
 * this driver is bound. Unbind through sysfs to power it off again.
 */
#include <linux/io.h>
#include <linux/module.h>
#include <linux/platform_device.h>
#include <linux/pm_runtime.h>

static int cmf_cam_power_probe(struct platform_device *pdev)
{
	void __iomem *camsys;
	int ret;

	camsys = devm_platform_ioremap_resource(pdev, 0);
	if (IS_ERR(camsys))
		return PTR_ERR(camsys);

	pm_runtime_enable(&pdev->dev);
	ret = pm_runtime_resume_and_get(&pdev->dev);
	if (ret) {
		pm_runtime_disable(&pdev->dev);
		return dev_err_probe(&pdev->dev, ret, "cam-main power on failed\n");
	}
	dev_info(&pdev->dev, "cam-main on; camsys CG_CON 0x%08x\n", readl(camsys));
	return 0;
}

static void cmf_cam_power_remove(struct platform_device *pdev)
{
	pm_runtime_put_sync(&pdev->dev);
	pm_runtime_disable(&pdev->dev);
	dev_info(&pdev->dev, "cam-main released\n");
}

static const struct of_device_id cmf_cam_power_of_match[] = {
	{ .compatible = "nothing,tetris-camera-power-test" },
	{}
};
MODULE_DEVICE_TABLE(of, cmf_cam_power_of_match);

static struct platform_driver cmf_cam_power_driver = {
	.probe = cmf_cam_power_probe,
	.remove = cmf_cam_power_remove,
	.driver = {
		.name = "cmf-cam-power-test",
		.of_match_table = cmf_cam_power_of_match,
	},
};
module_platform_driver(cmf_cam_power_driver);

MODULE_DESCRIPTION("CMF Phone 1 camera power bring-up test");
MODULE_LICENSE("GPL");
