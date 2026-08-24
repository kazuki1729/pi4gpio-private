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
            ".compat_ioctl",
            ".mmap",
        ):
            self.assertNotIn(forbidden, source)

    def test_ioctl_transport_is_complete_but_not_registered(self):
        source = DRIVER.read_text(encoding="utf-8")
        transport = re.search(
            r"pi4gpio_dma_ioctl_transport\(.*?\n\}",
            source,
            flags=re.DOTALL,
        )
        self.assertIsNotNone(transport)
        body = transport.group(0)

        for command in (
            "PI4GPIO_DMA_IOC_CAPABILITIES_V1",
            "PI4GPIO_DMA_IOC_START_V1",
            "PI4GPIO_DMA_IOC_STATUS_V1",
            "PI4GPIO_DMA_IOC_ACKNOWLEDGE_V1",
            "PI4GPIO_DMA_IOC_STOP_V1",
        ):
            self.assertIn(f"case {command}:", source)

        self.assertIn("payload = { }", body)
        self.assertIn(
            "copy_from_user(&payload, argument_pointer, layout.request_size)", body
        )
        self.assertIn(
            "copy_to_user(argument_pointer, &payload, layout.total_size)", body
        )
        self.assertIn("if (!dispatch)", body)
        self.assertIn("if (result > 0)", body)
        self.assertEqual(body.count("copy_from_user("), 1)
        self.assertEqual(body.count("copy_to_user("), 1)
        for failure in ("-ENOTTY", "-EFAULT", "-EOPNOTSUPP", "-EIO"):
            self.assertIn(failure, body)

        self.assertNotIn("struct file_operations", source)
        self.assertNotIn(".unlocked_ioctl", source)

    def test_uapi_exposes_only_fixed_width_addresses_free_ioctl_contract(self):
        source = UAPI.read_text(encoding="utf-8")
        for forbidden in (
            "dma_addr_t",
            "phys_addr_t",
            "uintptr_t",
            "size_t",
        ):
            self.assertNotIn(forbidden, source)

        for forbidden_macro in ("_IO", "_IOR", "_IOW"):
            self.assertIsNone(
                re.search(rf"(?<![A-Z]){forbidden_macro}\s*\(", source),
                f"{forbidden_macro} commands are not allowed",
            )

        expected = {
            "PI4GPIO_DMA_IOC_CAPABILITIES_V1",
            "PI4GPIO_DMA_IOC_START_V1",
            "PI4GPIO_DMA_IOC_STATUS_V1",
            "PI4GPIO_DMA_IOC_ACKNOWLEDGE_V1",
            "PI4GPIO_DMA_IOC_STOP_V1",
        }
        actual = set(
            re.findall(
                r"#define\s+(PI4GPIO_DMA_IOC_[A-Z]+_V1)\s+\\\s*\n\s*_IOWR\(",
                source,
            )
        )
        self.assertEqual(actual, expected)
        self.assertEqual(source.count("_IOWR("), len(expected))
        self.assertIn("#define PI4GPIO_DMA_IOC_MAGIC '4'", source)
        self.assertIn("#define PI4GPIO_DMA_IOC_MAX_NR 0x1f", source)


if __name__ == "__main__":
    unittest.main()
