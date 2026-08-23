/* SPDX-License-Identifier: MIT */
#include <stddef.h>

#include <linux/pi4gpio_dma.h>

#define ASSERT_SIZE(type, expected) \
	_Static_assert(sizeof(struct type) == (expected), #type " size mismatch")
#define ASSERT_IOCTL(command, number, type) \
	_Static_assert(_IOC_TYPE(command) == PI4GPIO_DMA_IOC_MAGIC, \
		       #command " magic mismatch"); \
	_Static_assert(_IOC_NR(command) == (number), #command " number mismatch"); \
	_Static_assert(_IOC_DIR(command) == (_IOC_READ | _IOC_WRITE), \
		       #command " direction mismatch"); \
	_Static_assert(_IOC_SIZE(command) == sizeof(struct type), \
		       #command " size mismatch")

ASSERT_SIZE(pi4gpio_dma_abi_header, 24);
ASSERT_SIZE(pi4gpio_dma_capabilities_request_v1, 56);
ASSERT_SIZE(pi4gpio_dma_capabilities_v1, 72);
ASSERT_SIZE(pi4gpio_dma_start_request_v1, 80);
ASSERT_SIZE(pi4gpio_dma_start_response_v1, 88);
ASSERT_SIZE(pi4gpio_dma_lease_request_v1, 56);
ASSERT_SIZE(pi4gpio_dma_acknowledge_request_v1, 64);
ASSERT_SIZE(pi4gpio_dma_status_v1, 88);
ASSERT_SIZE(pi4gpio_dma_stop_response_v1, 72);
ASSERT_SIZE(pi4gpio_dma_capabilities_ioctl_v1, 128);
ASSERT_SIZE(pi4gpio_dma_start_ioctl_v1, 168);
ASSERT_SIZE(pi4gpio_dma_status_ioctl_v1, 144);
ASSERT_SIZE(pi4gpio_dma_acknowledge_ioctl_v1, 152);
ASSERT_SIZE(pi4gpio_dma_stop_ioctl_v1, 128);

_Static_assert(offsetof(struct pi4gpio_dma_start_request_v1, client_cookie) == 40,
	       "start request client_cookie offset mismatch");
_Static_assert(offsetof(struct pi4gpio_dma_status_v1, state) == 56,
	       "status state offset mismatch");
_Static_assert(PI4GPIO_DMA_IOC_MAX_NR == 0x1f, "ioctl block size mismatch");

ASSERT_IOCTL(PI4GPIO_DMA_IOC_CAPABILITIES_V1,
	     PI4GPIO_DMA_IOC_CAPABILITIES_V1_NR,
	     pi4gpio_dma_capabilities_ioctl_v1);
ASSERT_IOCTL(PI4GPIO_DMA_IOC_START_V1, PI4GPIO_DMA_IOC_START_V1_NR,
	     pi4gpio_dma_start_ioctl_v1);
ASSERT_IOCTL(PI4GPIO_DMA_IOC_STATUS_V1, PI4GPIO_DMA_IOC_STATUS_V1_NR,
	     pi4gpio_dma_status_ioctl_v1);
ASSERT_IOCTL(PI4GPIO_DMA_IOC_ACKNOWLEDGE_V1,
	     PI4GPIO_DMA_IOC_ACKNOWLEDGE_V1_NR,
	     pi4gpio_dma_acknowledge_ioctl_v1);
ASSERT_IOCTL(PI4GPIO_DMA_IOC_STOP_V1, PI4GPIO_DMA_IOC_STOP_V1_NR,
	     pi4gpio_dma_stop_ioctl_v1);

int main(void)
{
	return 0;
}
