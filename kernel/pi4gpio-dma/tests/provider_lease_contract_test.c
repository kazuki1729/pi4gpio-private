/* SPDX-License-Identifier: GPL-2.0-only OR MIT */
#include <assert.h>
#include <stdint.h>
#include <string.h>

#include "../provider_lease_contract.h"

static struct pi4gpio_dma_provider_config valid_config(void)
{
	return (struct pi4gpio_dma_provider_config) {
		.channel_mask = UINT32_C(0x07f5),
		.channel_start = 0,
		.channel_end = 11,
		.irq_present = true,
		.exposed_to_generic_dmaengine = false,
	};
}

int main(void)
{
	struct pi4gpio_dma_provider_config config = valid_config();
	struct pi4gpio_dma_provider_lease lease = { 0 };

	assert(strlen(PI4GPIO_DMA_PINNED_KERNEL_COMMIT) == 40);
	assert(PI4GPIO_DMA_PROVIDER_CHANNEL == 6);
	assert(PI4GPIO_DMA_PROVIDER_CHANNEL_MASK == UINT32_C(0x40));
	assert(PI4GPIO_DMA_PROVIDER_REGISTER_OFFSET == UINT32_C(0x600));
	assert(PI4GPIO_DMA_PROVIDER_REGISTER_SIZE == UINT32_C(0x100));
	assert(PI4GPIO_DMA_PROVIDER_IRQ_SPECIFIER == 86);
	assert(pi4gpio_dma_provider_validate_config(&config) == 0);

	config.channel_mask &= ~PI4GPIO_DMA_PROVIDER_CHANNEL_MASK;
	assert(pi4gpio_dma_provider_validate_config(&config) == -ENODEV);
	config = valid_config();
	config.channel_start = 7;
	assert(pi4gpio_dma_provider_validate_config(&config) == -ERANGE);
	config = valid_config();
	config.irq_present = false;
	assert(pi4gpio_dma_provider_validate_config(&config) == -ENXIO);
	config = valid_config();
	config.exposed_to_generic_dmaengine = true;
	assert(pi4gpio_dma_provider_validate_config(&config) == -EBUSY);

	config = valid_config();
	assert(pi4gpio_dma_provider_acquire(&lease, &config, 1) == 0);
	assert(lease.phase == PI4GPIO_DMA_PROVIDER_LEASED);
	assert(lease.generation == 1);
	assert(pi4gpio_dma_provider_acquire(&lease, &config, 2) == -EBUSY);
	assert(pi4gpio_dma_provider_begin_quiesce(&lease, 2) == -ESTALE);
	assert(pi4gpio_dma_provider_complete_release(&lease, 1, true) == -EAGAIN);
	assert(pi4gpio_dma_provider_begin_quiesce(&lease, 1) == 0);
	assert(pi4gpio_dma_provider_begin_quiesce(&lease, 1) == 0);
	assert(pi4gpio_dma_provider_complete_release(&lease, 1, false) == -EAGAIN);
	assert(lease.phase == PI4GPIO_DMA_PROVIDER_QUIESCING);
	assert(pi4gpio_dma_provider_complete_release(&lease, 1, true) == 0);
	assert(lease.phase == PI4GPIO_DMA_PROVIDER_AVAILABLE);
	assert(lease.owner == 0);
	assert(pi4gpio_dma_provider_complete_release(&lease, 1, true) == -ENOENT);

	lease.generation = UINT64_MAX;
	assert(pi4gpio_dma_provider_acquire(&lease, &config, 1) == -EOVERFLOW);
	assert(pi4gpio_dma_provider_acquire(&lease, &config, 0) == -EINVAL);

	return 0;
}
