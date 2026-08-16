// SPDX-License-Identifier: GPL-2.0-only OR MIT
/*
 * Pi4gpio BCM2711 DMA helper compile-only skeleton.
 *
 * This translation unit intentionally refuses module initialization.  It
 * contains no DMA allocation, MMIO mapping, device node, ioctl, mmap, or
 * hardware access.  Enabling runtime behavior requires a separate review.
 */

#include <linux/errno.h>
#include <linux/init.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/platform_device.h>

#include <uapi/linux/pi4gpio_dma.h>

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
