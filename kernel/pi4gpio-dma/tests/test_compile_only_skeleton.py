"""Fail closed if the kernel skeleton accidentally becomes operational."""

from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]
DRIVER = ROOT / "pi4gpio_dma.c"
UAPI = ROOT / "include" / "uapi" / "linux" / "pi4gpio_dma.h"


class CompileOnlySkeletonTest(unittest.TestCase):
    def test_module_initialization_is_unconditionally_refused(self):
        source = DRIVER.read_text(encoding="utf-8")
        init = re.search(
            r"static int __init pi4gpio_dma_init\(void\)\s*\{(?P<body>.*?)\n\}",
            source,
            flags=re.DOTALL,
        )
        self.assertIsNotNone(init)
        self.assertIn("return -EOPNOTSUPP;", init.group("body"))
        self.assertNotIn("platform_driver_register", init.group("body"))
        self.assertNotIn("module_platform_driver", source)

    def test_privileged_runtime_apis_are_absent(self):
        source = DRIVER.read_text(encoding="utf-8")
        for forbidden in (
            "dma_alloc_coherent(",
            "dma_request_chan(",
            "ioremap(",
            "misc_register(",
            ".unlocked_ioctl",
            ".mmap",
        ):
            self.assertNotIn(forbidden, source)

    def test_uapi_does_not_expose_addresses_or_ioctl_numbers(self):
        source = UAPI.read_text(encoding="utf-8")
        for forbidden in (
            "dma_addr_t",
            "phys_addr_t",
            "uintptr_t",
            "size_t",
            "_IO(",
            "_IOR(",
            "_IOW(",
            "_IOWR(",
        ):
            self.assertNotIn(forbidden, source)


if __name__ == "__main__":
    unittest.main()
