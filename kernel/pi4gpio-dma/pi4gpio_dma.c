// SPDX-License-Identifier: GPL-2.0-only OR MIT
/*
 * Pi4gpio BCM2711 DMA helper compile-only skeleton.
 *
 * This translation unit intentionally refuses module initialization.  It
 * contains no DMA allocation, MMIO mapping, device node, registered file
 * operations, mmap, or hardware access.  The unregistered ioctl transport
 * below compiles the command, user-copy, and errno boundary only.  Enabling
 * runtime behavior requires a separate review.
 */

#include <linux/errno.h>
#include <linux/init.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/platform_device.h>
#include <linux/uaccess.h>

#include <uapi/linux/pi4gpio_dma.h>

union pi4gpio_dma_ioctl_payload_v1 {
	struct pi4gpio_dma_capabilities_ioctl_v1 capabilities;
	struct pi4gpio_dma_start_ioctl_v1 start;
	struct pi4gpio_dma_status_ioctl_v1 status;
	struct pi4gpio_dma_acknowledge_ioctl_v1 acknowledge;
	struct pi4gpio_dma_stop_ioctl_v1 stop;
};

struct pi4gpio_dma_ioctl_layout {
	size_t request_size;
	size_t total_size;
};

typedef long (*pi4gpio_dma_ioctl_dispatch_fn)(unsigned int command,
					      void *payload,
					      size_t payload_size);

static bool pi4gpio_dma_ioctl_layout(unsigned int command,
				     struct pi4gpio_dma_ioctl_layout *layout)
{
	switch (command) {
	case PI4GPIO_DMA_IOC_CAPABILITIES_V1:
		layout->request_size =
			sizeof(struct pi4gpio_dma_capabilities_request_v1);
		layout->total_size =
			sizeof(struct pi4gpio_dma_capabilities_ioctl_v1);
		return true;
	case PI4GPIO_DMA_IOC_START_V1:
		layout->request_size = sizeof(struct pi4gpio_dma_start_request_v1);
		layout->total_size = sizeof(struct pi4gpio_dma_start_ioctl_v1);
		return true;
	case PI4GPIO_DMA_IOC_STATUS_V1:
		layout->request_size = sizeof(struct pi4gpio_dma_lease_request_v1);
		layout->total_size = sizeof(struct pi4gpio_dma_status_ioctl_v1);
		return true;
	case PI4GPIO_DMA_IOC_ACKNOWLEDGE_V1:
		layout->request_size =
			sizeof(struct pi4gpio_dma_acknowledge_request_v1);
		layout->total_size =
			sizeof(struct pi4gpio_dma_acknowledge_ioctl_v1);
		return true;
	case PI4GPIO_DMA_IOC_STOP_V1:
		layout->request_size = sizeof(struct pi4gpio_dma_lease_request_v1);
		layout->total_size = sizeof(struct pi4gpio_dma_stop_ioctl_v1);
		return true;
	default:
		return false;
	}
}

/*
 * Hardware-free transport boundary for a future unlocked_ioctl callback.
 *
 * Only the request prefix is copied in.  The zero-initialized response cannot
 * contain caller-controlled padding or stale kernel data.  A backend must
 * return zero on success or a negative Linux errno; positive returns fail
 * closed as EIO.  This function is intentionally not installed in file_ops.
 */
static long __maybe_unused
pi4gpio_dma_ioctl_transport(unsigned int command, unsigned long argument,
			    pi4gpio_dma_ioctl_dispatch_fn dispatch)
{
	union pi4gpio_dma_ioctl_payload_v1 payload = { };
	struct pi4gpio_dma_ioctl_layout layout;
	void __user *argument_pointer = (void __user *)argument;
	long result;

	if (!pi4gpio_dma_ioctl_layout(command, &layout))
		return -ENOTTY;

	if (copy_from_user(&payload, argument_pointer, layout.request_size))
		return -EFAULT;

	if (!dispatch)
		return -EOPNOTSUPP;

	result = dispatch(command, &payload, layout.total_size);
	if (result > 0)
		return -EIO;
	if (result < 0)
		return result;

	if (copy_to_user(argument_pointer, &payload, layout.total_size))
		return -EFAULT;

	return 0;
}

static int pi4gpio_dma_probe(struct platform_device *pdev)
{
	return dev_err_probe(&pdev->dev, -EOPNOTSUPP,
			     "compile-only skeleton cannot bind\n");
}

static const struct of_device_id pi4gpio_dma_of_match[] = {
	{ .compatible = "pi4gpio,bcm2711-dma-helper-v1" },
	{ }
};
MODULE_DEVICE_TABLE(of, pi4gpio_dma_of_match);

static struct platform_driver pi4gpio_dma_driver __maybe_unused = {
	.probe = pi4gpio_dma_probe,
	.driver = {
		.name = "pi4gpio-bcm2711-dma",
		.of_match_table = pi4gpio_dma_of_match,
	},
};

static int __init pi4gpio_dma_init(void)
{
	/* Keep the platform-driver shape compiled without registering it. */
	(void)pi4gpio_dma_driver;
	pr_info("pi4gpio DMA helper is compile-only; refusing module load\n");
	return -EOPNOTSUPP;
}
module_init(pi4gpio_dma_init);

MODULE_DESCRIPTION("Pi4gpio BCM2711 DMA helper compile-only skeleton");
MODULE_AUTHOR("kazuki1729");
MODULE_LICENSE("Dual MIT/GPL");
