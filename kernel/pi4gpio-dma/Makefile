# SPDX-License-Identifier: GPL-2.0-only OR MIT

ifneq ($(KERNELRELEASE),)
obj-m += pi4gpio_dma.o
ccflags-y += -I$(src)/include
else
CC ?= cc
BUILD_DIR := build
UAPI_TEST := $(BUILD_DIR)/uapi_layout_test

.PHONY: uapi-test uapi-test-32 clean

uapi-test: $(UAPI_TEST)
	$(UAPI_TEST)

uapi-test-32: tests/uapi_layout_test.c include/uapi/linux/pi4gpio_dma.h
	$(CC) -m32 -std=c11 -Wall -Wextra -Werror -Iinclude/uapi -fsyntax-only $<

$(UAPI_TEST): tests/uapi_layout_test.c include/uapi/linux/pi4gpio_dma.h
	mkdir -p $(BUILD_DIR)
	$(CC) -std=c11 -Wall -Wextra -Werror -Iinclude/uapi $< -o $@

clean:
	rm -rf $(BUILD_DIR)
endif
