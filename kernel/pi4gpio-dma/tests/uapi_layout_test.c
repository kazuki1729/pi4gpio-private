/* SPDX-License-Identifier: MIT */
#include <stddef.h>

#include <linux/pi4gpio_dma.h>

#define ASSERT_SIZE(type, expected) \
	_Static_assert(sizeof(struct type) == (expected), #type " size mismatch")

ASSERT_SIZE(pi4gpio_dma_abi_header, 24);
ASSERT_SIZE(pi4gpio_dma_capabilities_request_v1, 56);
ASSERT_SIZE(pi4gpio_dma_capabilities_v1, 72);
ASSERT_SIZE(pi4gpio_dma_start_request_v1, 80);
ASSERT_SIZE(pi4gpio_dma_start_response_v1, 88);
ASSERT_SIZE(pi4gpio_dma_lease_request_v1, 56);
ASSERT_SIZE(pi4gpio_dma_acknowledge_request_v1, 64);
ASSERT_SIZE(pi4gpio_dma_status_v1, 88);
ASSERT_SIZE(pi4gpio_dma_stop_response_v1, 72);

_Static_assert(offsetof(struct pi4gpio_dma_start_request_v1, client_cookie) == 40,
	       "start request client_cookie offset mismatch");
_Static_assert(offsetof(struct pi4gpio_dma_status_v1, state) == 56,
	       "status state offset mismatch");

int main(void)
{
	return 0;
}
