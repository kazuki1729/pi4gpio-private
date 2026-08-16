/* SPDX-License-Identifier: MIT */
#ifndef _UAPI_LINUX_PI4GPIO_DMA_H
#define _UAPI_LINUX_PI4GPIO_DMA_H

#include <linux/types.h>

#define PI4GPIO_DMA_ABI_VERSION_V1 ((__u16)1)
#define PI4GPIO_DMA_SAMPLE_FORMAT_GPIO_BANK0_U32 ((__u32)1)
#define PI4GPIO_DMA_BUFFER_FLAG_READ_ONLY_MMAP ((__u32)1)

#define PI4GPIO_DMA_STATE_RUNNING ((__u32)1)
#define PI4GPIO_DMA_STATE_FAULTED ((__u32)2)
#define PI4GPIO_DMA_STATE_STOPPED ((__u32)3)

#define PI4GPIO_DMA_FAULT_NONE ((__u32)0)
#define PI4GPIO_DMA_FAULT_RING_OVERRUN ((__u32)1)

#define PI4GPIO_DMA_STOP_REASON_REQUESTED ((__u32)1)
#define PI4GPIO_DMA_STOP_REASON_RING_OVERRUN ((__u32)2)
#define PI4GPIO_DMA_STOP_REASON_FILE_CLOSED ((__u32)3)

/*
 * Version 1 contains no pointers, platform-sized integers, physical
 * addresses, DMA addresses, ioctl numbers, enums, or bitfields.
 * Callers must zero every reserved field and every unsupported flag.
 */
struct pi4gpio_dma_abi_header {
	__u16 abi_version;
	__u16 struct_size;
	__u32 flags;
	__u64 reserved[2];
};

struct pi4gpio_dma_capabilities_request_v1 {
	struct pi4gpio_dma_abi_header header;
	__u64 reserved[4];
};

struct pi4gpio_dma_capabilities_v1 {
	struct pi4gpio_dma_abi_header header;
	__u32 sample_format;
	__u32 minimum_ring_samples;
	__u32 maximum_ring_samples;
	__u32 buffer_flags;
	__u64 supported_periods_mask;
	__u64 reserved[3];
};

struct pi4gpio_dma_start_request_v1 {
	struct pi4gpio_dma_abi_header header;
	__u32 sample_period_us;
	__u32 ring_samples;
	__u32 sample_format;
	__u32 reserved0;
	__u64 client_cookie;
	__u64 reserved[4];
};

struct pi4gpio_dma_start_response_v1 {
	struct pi4gpio_dma_abi_header header;
	__u64 lease_id;
	__u64 mmap_token;
	__u64 ring_bytes;
	__u64 initial_producer_sequence;
	__u32 buffer_flags;
	__u32 reserved0;
	__u64 reserved[3];
};

struct pi4gpio_dma_lease_request_v1 {
	struct pi4gpio_dma_abi_header header;
	__u64 lease_id;
	__u64 reserved[3];
};

struct pi4gpio_dma_acknowledge_request_v1 {
	struct pi4gpio_dma_abi_header header;
	__u64 lease_id;
	__u64 next_consumer_sequence;
	__u64 reserved[3];
};

struct pi4gpio_dma_status_v1 {
	struct pi4gpio_dma_abi_header header;
	__u64 lease_id;
	__u64 producer_sequence;
	__u64 consumer_sequence;
	__u64 client_cookie;
	__u32 state;
	__u32 fault;
	__u64 reserved[3];
};

struct pi4gpio_dma_stop_response_v1 {
	struct pi4gpio_dma_abi_header header;
	__u64 lease_id;
	__u64 final_producer_sequence;
	__u32 reason;
	__u32 already_stopped;
	__u64 reserved[3];
};

#endif /* _UAPI_LINUX_PI4GPIO_DMA_H */
