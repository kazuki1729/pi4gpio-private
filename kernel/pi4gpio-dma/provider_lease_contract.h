/* SPDX-License-Identifier: GPL-2.0-only OR MIT */
#ifndef PI4GPIO_DMA_PROVIDER_LEASE_CONTRACT_H
#define PI4GPIO_DMA_PROVIDER_LEASE_CONTRACT_H

/*
 * Hardware-free contract for a future bcm2835-dma provider extension.
 *
 * This header performs no MMIO, IRQ, DMA, or Device Tree operation.  It fixes
 * the fail-closed ownership rules that the target-kernel patch must preserve.
 */

#include <errno.h>
#include <stdbool.h>
#include <stdint.h>

#define PI4GPIO_DMA_PINNED_KERNEL_COMMIT \
	"89050b1059997d38d55462b323b099a6436dc10d"
#define PI4GPIO_DMA_PROVIDER_CHANNEL 6U
#define PI4GPIO_DMA_PROVIDER_CHANNEL_MASK (UINT32_C(1) << PI4GPIO_DMA_PROVIDER_CHANNEL)
#define PI4GPIO_DMA_PROVIDER_REGISTER_OFFSET UINT32_C(0x600)
#define PI4GPIO_DMA_PROVIDER_REGISTER_SIZE UINT32_C(0x100)
#define PI4GPIO_DMA_PROVIDER_IRQ_SPECIFIER 86U

enum pi4gpio_dma_provider_lease_phase {
	PI4GPIO_DMA_PROVIDER_AVAILABLE = 0,
	PI4GPIO_DMA_PROVIDER_LEASED,
	PI4GPIO_DMA_PROVIDER_QUIESCING,
};

struct pi4gpio_dma_provider_config {
	uint32_t channel_mask;
	uint32_t channel_start;
	uint32_t channel_end;
	bool irq_present;
	bool exposed_to_generic_dmaengine;
};

struct pi4gpio_dma_provider_lease {
	enum pi4gpio_dma_provider_lease_phase phase;
	uint64_t generation;
	uint64_t owner;
};

static inline int pi4gpio_dma_provider_validate_config(
	const struct pi4gpio_dma_provider_config *config)
{
	if (!config)
		return -EINVAL;
	if (PI4GPIO_DMA_PROVIDER_CHANNEL < config->channel_start ||
	    PI4GPIO_DMA_PROVIDER_CHANNEL >= config->channel_end)
		return -ERANGE;
	if (!(config->channel_mask & PI4GPIO_DMA_PROVIDER_CHANNEL_MASK))
		return -ENODEV;
	if (!config->irq_present)
		return -ENXIO;
	if (config->exposed_to_generic_dmaengine)
		return -EBUSY;
	return 0;
}

static inline int pi4gpio_dma_provider_acquire(
	struct pi4gpio_dma_provider_lease *lease,
	const struct pi4gpio_dma_provider_config *config,
	uint64_t owner)
{
	int result;

	if (!lease || !owner)
		return -EINVAL;
	result = pi4gpio_dma_provider_validate_config(config);
	if (result)
		return result;
	if (lease->phase != PI4GPIO_DMA_PROVIDER_AVAILABLE)
		return -EBUSY;
	if (lease->generation == UINT64_MAX)
		return -EOVERFLOW;

	lease->generation++;
	lease->owner = owner;
	lease->phase = PI4GPIO_DMA_PROVIDER_LEASED;
	return 0;
}

static inline int pi4gpio_dma_provider_begin_quiesce(
	struct pi4gpio_dma_provider_lease *lease, uint64_t owner)
{
	if (!lease || !owner)
		return -EINVAL;
	if (lease->phase == PI4GPIO_DMA_PROVIDER_AVAILABLE)
		return -ENOENT;
	if (lease->owner != owner)
		return -ESTALE;
	if (lease->phase == PI4GPIO_DMA_PROVIDER_QUIESCING)
		return 0;

	lease->phase = PI4GPIO_DMA_PROVIDER_QUIESCING;
	return 0;
}

static inline int pi4gpio_dma_provider_complete_release(
	struct pi4gpio_dma_provider_lease *lease, uint64_t owner,
	bool callbacks_synchronized)
{
	if (!lease || !owner)
		return -EINVAL;
	if (lease->phase == PI4GPIO_DMA_PROVIDER_AVAILABLE)
		return -ENOENT;
	if (lease->owner != owner)
		return -ESTALE;
	if (lease->phase != PI4GPIO_DMA_PROVIDER_QUIESCING ||
	    !callbacks_synchronized)
		return -EAGAIN;

	lease->owner = 0;
	lease->phase = PI4GPIO_DMA_PROVIDER_AVAILABLE;
	return 0;
}

#endif /* PI4GPIO_DMA_PROVIDER_LEASE_CONTRACT_H */
