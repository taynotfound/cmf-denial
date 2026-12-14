// SPDX-License-Identifier: GPL-2.0-only
/*
 * Goodix optical fingerprint sensor of the CMF Phone 1, for its stock HAL.
 *
 * The sensor sits on SPI1, which only the TEE drives (stock DT: tee-only).
 * Linux powers the sensor, toggles its reset, keeps the SPI1 clocks running
 * while the HAL asks for them, and passes the sensor's interrupt to the HAL.
 * It keeps the interface of Nothing's gf_spi_tee.c, which libgf_hal.so talks
 * to: /dev/goodix_fp ioctls (magic 'g') and netlink protocol 29.
 *
 * Stock got finger down/up from the touch driver and "UI ready" from the
 * display driver. Here userspace writes them to the "event" sysfs file:
 *   down X Y | up X Y | ui_ready | ui_gone | screen_on | screen_off
 */
#include <linux/clk.h>
#include <linux/delay.h>
#include <linux/fs.h>
#include <linux/interrupt.h>
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/netlink.h>
#include <linux/of.h>
#include <linux/pinctrl/consumer.h>
#include <linux/platform_device.h>
#include <linux/regulator/consumer.h>
#include <linux/skbuff.h>
#include <linux/uaccess.h>
#include <net/net_namespace.h>
#include <net/sock.h>

#define GF_IOC_MAGIC		'g'
#define GF_IOC_INIT		_IOR(GF_IOC_MAGIC, 0, u8)
#define GF_IOC_EXIT		_IO(GF_IOC_MAGIC, 1)
#define GF_IOC_RESET		_IO(GF_IOC_MAGIC, 2)
#define GF_IOC_ENABLE_IRQ	_IO(GF_IOC_MAGIC, 3)
#define GF_IOC_DISABLE_IRQ	_IO(GF_IOC_MAGIC, 4)
#define GF_IOC_ENABLE_SPI_CLK	_IOW(GF_IOC_MAGIC, 5, u32)
#define GF_IOC_DISABLE_SPI_CLK	_IO(GF_IOC_MAGIC, 6)
#define GF_IOC_ENABLE_POWER	_IO(GF_IOC_MAGIC, 7)
#define GF_IOC_DISABLE_POWER	_IO(GF_IOC_MAGIC, 8)
#define GF_IOC_INPUT_KEY_EVENT	_IOW(GF_IOC_MAGIC, 9, struct gf_key)
#define GF_IOC_ENTER_SLEEP_MODE	_IO(GF_IOC_MAGIC, 10)
#define GF_IOC_GET_FW_INFO	_IOR(GF_IOC_MAGIC, 11, u8)
#define GF_IOC_REMOVE		_IO(GF_IOC_MAGIC, 12)
#define GF_IOC_CHIP_INFO	_IOW(GF_IOC_MAGIC, 13, struct gf_ioc_chip_info)
#define GF_IOC_NAV_EVENT	_IOW(GF_IOC_MAGIC, 14, int)

/* Not in uapi netlink.h: stock takes it as its own. */
#define GF_NETLINK_ROUTE	29
#define GF_NL_MSG_LEN		16

enum {
	GF_NETLINK_IRQ = 1,
	GF_NETLINK_SCREEN_OFF = 2,
	GF_NETLINK_SCREEN_ON = 3,
	GF_NETLINK_FINGER_DOWN = 7,
	GF_NETLINK_FINGER_UP = 8,
	GF_NETLINK_UI_READY = 9,
	GF_NETLINK_UI_DISAPPEAR = 10,
};

struct gf_key {
	u32 key;
	u32 value;
};

struct gf_ioc_chip_info {
	u8 vendor_id;
	u8 mode;
	u8 operation;
	u8 reserved[5];
};

struct gf_dev {
	struct device *dev;
	struct miscdevice misc;
	struct regulator *vfp;
	struct pinctrl *pinctrl;
	struct pinctrl_state *rst_low, *rst_high, *spi_pins, *irq_pin;
	struct clk *clk_sel, *clk_parent, *clk_spi;
	struct sock *nl;
	u32 nl_pid;		/* the HAL's netlink port, from its first message */
	int irq;
	bool irq_requested, irq_on, powered, clk_on;
	struct mutex lock;
};

static struct gf_dev *gf;

/* data: x, y for finger events; hbm, ui status for UI events */
static void gf_netlink_send(u8 cmd, const s32 *data, int n)
{
	struct sk_buff *skb;
	struct nlmsghdr *nlh;
	u8 *msg;
	u32 pid = READ_ONCE(gf->nl_pid);

	if (!gf->nl || !pid)
		return;
	skb = alloc_skb(NLMSG_SPACE(GF_NL_MSG_LEN + 8), GFP_ATOMIC);
	if (!skb)
		return;
	nlh = nlmsg_put(skb, 0, 0, 0, GF_NL_MSG_LEN + 8, 0);
	if (!nlh) {
		kfree_skb(skb);
		return;
	}
	msg = nlmsg_data(nlh);
	memset(msg, 0, GF_NL_MSG_LEN + 8);
	msg[0] = cmd;
	if (n)
		memcpy(msg + 1, data, n * sizeof(*data));
	netlink_unicast(gf->nl, skb, pid, MSG_DONTWAIT);
}

static void gf_netlink_recv(struct sk_buff *skb)
{
	if (skb->len >= NLMSG_HDRLEN)
		WRITE_ONCE(gf->nl_pid, nlmsg_hdr(skb)->nlmsg_pid);
}

static irqreturn_t gf_irq(int irq, void *data)
{
	gf_netlink_send(GF_NETLINK_IRQ, NULL, 0);
	return IRQ_HANDLED;
}

static void gf_irq_enable(bool on)
{
	if (!gf->irq_requested || gf->irq_on == on)
		return;
	if (on)
		enable_irq(gf->irq);
	else
		disable_irq(gf->irq);
	gf->irq_on = on;
}

static void gf_reset(unsigned int settle_ms)
{
	pinctrl_select_state(gf->pinctrl, gf->rst_low);
	mdelay(5);
	pinctrl_select_state(gf->pinctrl, gf->rst_high);
	if (settle_ms)
		mdelay(settle_ms);
}

static int gf_power(bool on)
{
	int ret;

	if (gf->powered == on)
		return 0;
	if (on) {
		pinctrl_select_state(gf->pinctrl, gf->rst_low);
		ret = regulator_enable(gf->vfp);
		if (ret)
			return ret;
		mdelay(15);
		pinctrl_select_state(gf->pinctrl, gf->rst_high);
		pinctrl_select_state(gf->pinctrl, gf->spi_pins);
	} else {
		pinctrl_select_state(gf->pinctrl, gf->rst_low);
		ret = regulator_disable(gf->vfp);
		if (ret)
			return ret;
	}
	gf->powered = on;
	return 0;
}

static int gf_spi_clk(bool on)
{
	int ret;

	if (gf->clk_on == on)
		return 0;
	if (on) {
		ret = clk_set_parent(gf->clk_sel, gf->clk_parent);
		if (!ret)
			ret = clk_prepare_enable(gf->clk_sel);
		if (ret)
			return ret;
		ret = clk_prepare_enable(gf->clk_spi);
		if (ret) {
			clk_disable_unprepare(gf->clk_sel);
			return ret;
		}
	} else {
		clk_disable_unprepare(gf->clk_spi);
		clk_disable_unprepare(gf->clk_sel);
	}
	gf->clk_on = on;
	return 0;
}

static long gf_ioctl(struct file *file, unsigned int cmd, unsigned long arg)
{
	void __user *up = (void __user *)arg;
	u8 route = GF_NETLINK_ROUTE, zero = 0;
	long ret = 0;

	if (_IOC_TYPE(cmd) != GF_IOC_MAGIC)
		return -ENOTTY;

	mutex_lock(&gf->lock);
	switch (cmd) {
	case GF_IOC_INIT:
		if (copy_to_user(up, &route, 1)) {
			ret = -EFAULT;
			break;
		}
		if (gf->irq_requested)
			break;
		pinctrl_select_state(gf->pinctrl, gf->irq_pin);
		ret = request_threaded_irq(gf->irq, NULL, gf_irq, IRQF_TRIGGER_RISING | IRQF_ONESHOT,
					   "goodix_fp", gf);
		if (ret)
			break;
		gf->irq_requested = true;
		gf->irq_on = true;
		gf_irq_enable(false);
		break;
	case GF_IOC_EXIT:
		if (gf->irq_requested) {
			gf_irq_enable(false);
			free_irq(gf->irq, gf);
			gf->irq_requested = false;
		}
		break;
	case GF_IOC_RESET:
		gf_reset(60);
		break;
	case GF_IOC_ENABLE_IRQ:
		gf_irq_enable(true);
		break;
	case GF_IOC_DISABLE_IRQ:
		gf_irq_enable(false);
		break;
	case GF_IOC_ENABLE_SPI_CLK:
		ret = gf_spi_clk(true);
		break;
	case GF_IOC_DISABLE_SPI_CLK:
		ret = gf_spi_clk(false);
		break;
	case GF_IOC_ENABLE_POWER:
		ret = gf_power(true);
		break;
	case GF_IOC_DISABLE_POWER:
		ret = gf_power(false);
		break;
	case GF_IOC_GET_FW_INFO:
		if (copy_to_user(up, &zero, 1))
			ret = -EFAULT;
		break;
	/* No keys or navigation from an in-display sensor; sleep is the TEE's. */
	case GF_IOC_INPUT_KEY_EVENT:
	case GF_IOC_NAV_EVENT:
	case GF_IOC_ENTER_SLEEP_MODE:
	case GF_IOC_CHIP_INFO:
	case GF_IOC_REMOVE:
		break;
	default:
		ret = -ENOTTY;
	}
	mutex_unlock(&gf->lock);
	return ret;
}

static const struct file_operations gf_fops = {
	.owner = THIS_MODULE,
	.unlocked_ioctl = gf_ioctl,
	.compat_ioctl = compat_ptr_ioctl,
	.open = nonseekable_open,
};

static ssize_t event_store(struct device *dev, struct device_attribute *attr,
			   const char *buf, size_t count)
{
	s32 v[2] = { 0, 0 };

	if (sscanf(buf, "down %d %d", &v[0], &v[1]) == 2)
		gf_netlink_send(GF_NETLINK_FINGER_DOWN, v, 2);
	else if (sscanf(buf, "up %d %d", &v[0], &v[1]) == 2)
		gf_netlink_send(GF_NETLINK_FINGER_UP, v, 2);
	else if (sysfs_streq(buf, "ui_ready")) {
		v[0] = v[1] = 1;	/* HBM on, UI shown */
		gf_netlink_send(GF_NETLINK_UI_READY, v, 2);
	} else if (sysfs_streq(buf, "ui_gone"))
		gf_netlink_send(GF_NETLINK_UI_DISAPPEAR, v, 2);
	else if (sysfs_streq(buf, "screen_on"))
		gf_netlink_send(GF_NETLINK_SCREEN_ON, NULL, 0);
	else if (sysfs_streq(buf, "screen_off"))
		gf_netlink_send(GF_NETLINK_SCREEN_OFF, NULL, 0);
	else
		return -EINVAL;
	return count;
}
static DEVICE_ATTR_WO(event);

static struct attribute *gf_attrs[] = {
	&dev_attr_event.attr,
	NULL,
};
ATTRIBUTE_GROUPS(gf);

static struct pinctrl_state *gf_pins(const char *name)
{
	return pinctrl_lookup_state(gf->pinctrl, name);
}

static int gf_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct netlink_kernel_cfg cfg = { .input = gf_netlink_recv };
	int ret;

	gf = devm_kzalloc(dev, sizeof(*gf), GFP_KERNEL);
	if (!gf)
		return -ENOMEM;
	gf->dev = dev;
	mutex_init(&gf->lock);

	gf->vfp = devm_regulator_get(dev, "VFP");
	if (IS_ERR(gf->vfp))
		return dev_err_probe(dev, PTR_ERR(gf->vfp), "no VFP supply\n");
	gf->clk_sel = devm_clk_get(dev, "sel");
	gf->clk_parent = devm_clk_get(dev, "parent");
	gf->clk_spi = devm_clk_get(dev, "spi");
	if (IS_ERR(gf->clk_sel) || IS_ERR(gf->clk_parent) || IS_ERR(gf->clk_spi))
		return dev_err_probe(dev, -ENOENT, "SPI1 clocks missing\n");
	gf->pinctrl = devm_pinctrl_get(dev);
	if (IS_ERR(gf->pinctrl))
		return dev_err_probe(dev, PTR_ERR(gf->pinctrl), "no pinctrl\n");
	gf->rst_low = gf_pins("fp_reset_low");
	gf->rst_high = gf_pins("fp_reset_high");
	gf->spi_pins = gf_pins("miso_spi");
	gf->irq_pin = gf_pins("fingerprint_irq");
	if (IS_ERR(gf->rst_low) || IS_ERR(gf->rst_high) || IS_ERR(gf->spi_pins) ||
	    IS_ERR(gf->irq_pin))
		return dev_err_probe(dev, -ENOENT, "pinctrl states missing\n");
	gf->irq = platform_get_irq(pdev, 0);
	if (gf->irq < 0)
		return gf->irq;
	ret = regulator_set_voltage(gf->vfp, 3300000, 3300000);
	if (ret)
		return dev_err_probe(dev, ret, "VFP 3.3 V\n");

	gf->nl = netlink_kernel_create(&init_net, GF_NETLINK_ROUTE, &cfg);
	if (!gf->nl)
		return dev_err_probe(dev, -ENOMEM, "netlink %d taken\n", GF_NETLINK_ROUTE);

	gf->misc.minor = MISC_DYNAMIC_MINOR;
	gf->misc.name = "goodix_fp";
	gf->misc.fops = &gf_fops;
	gf->misc.mode = 0660;
	gf->misc.groups = gf_groups;
	ret = misc_register(&gf->misc);
	if (ret) {
		netlink_kernel_release(gf->nl);
		return ret;
	}
	platform_set_drvdata(pdev, gf);
	return 0;
}

static void gf_remove(struct platform_device *pdev)
{
	misc_deregister(&gf->misc);
	if (gf->irq_requested)
		free_irq(gf->irq, gf);
	gf_spi_clk(false);
	gf_power(false);
	netlink_kernel_release(gf->nl);
}

static const struct of_device_id gf_of_match[] = {
	{ .compatible = "mediatek,goodix-fp" },
	{ }
};
MODULE_DEVICE_TABLE(of, gf_of_match);

static struct platform_driver gf_driver = {
	.probe = gf_probe,
	.remove = gf_remove,
	.driver = {
		/* libfprint finds TEE-only sensors by this driver name */
		.name = "tee-fp",
		.of_match_table = gf_of_match,
	},
};
module_platform_driver(gf_driver);

MODULE_DESCRIPTION("Goodix TEE fingerprint sensor, CMF Phone 1");
MODULE_LICENSE("GPL");
