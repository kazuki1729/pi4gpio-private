# SPDX-License-Identifier: GPL-2.0-only OR MIT

ifneq ($(KERNELRELEASE),)
obj-m += pi4gpio_dma.o
ccflags-y += -I$(src)/include
else
CC ?= cc
BUILD_DIR := build
UAPI_TEST := $(BUILD_DIR)/uapi_layout_test
PROVIDER_LEASE_TEST := $(BUILD_DIR)/provider_lease_contract_test

.PHONY: uapi-test uapi-test-32 provider-lease-test clean

uapi-test: $(UAPI_TEST)
	$(UAPI_TEST)

uapi-test-32: tests/uapi_layout_test.c include/uapi/linux/pi4gpio_dma.h
	$(CC) -m32 -std=c11 -Wall -Wextra -Werror -Iinclude/uapi -fsyntax-only $<

provider-lease-test: $(PROVIDER_LEASE_TEST)
	$(PROVIDER_LEASE_TEST)

$(UAPI_TEST): tests/uapi_layout_test.c include/uapi/linux/pi4gpio_dma.h
	mkdir -p $(BUILD_DIR)
	$(CC) -std=c11 -Wall -Wextra -Werror -Iinclude/uapi $< -o $@

$(PROVIDER_LEASE_TEST): tests/provider_lease_contract_test.c provider_lease_contract.h
	mkdir -p $(BUILD_DIR)
	$(CC) -std=c11 -Wall -Wextra -Werror $< -o $@

clean:
	rm -rf $(BUILD_DIR)
endif
