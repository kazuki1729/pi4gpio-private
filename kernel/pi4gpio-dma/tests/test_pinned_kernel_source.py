"""Validate the immutable source pin and provider-lease candidate contract."""

import json
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "pinned-kernel-source.json"
CONTRACT = ROOT / "provider_lease_contract.h"


class PinnedKernelSourceTest(unittest.TestCase):
    def setUp(self):
        self.manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
        self.contract = CONTRACT.read_text(encoding="utf-8")

    def test_package_changelog_and_official_source_pin_the_same_commit(self):
        target = self.manifest["target"]
        source = self.manifest["source"]
        self.assertRegex(source["commit"], r"^[0-9a-f]{40}$")
        self.assertEqual(target["package_changelog_linux_commit"], source["commit"])
        self.assertEqual(source["repository"], "https://github.com/raspberrypi/linux")
        self.assertIn(source["commit"], self.contract)
        for source_file in source["files"]:
            self.assertRegex(source_file["git_blob"], r"^[0-9a-f]{40}$")
            self.assertGreater(source_file["size"], 0)

    def test_channel_six_address_and_mask_are_arithmetically_consistent(self):
        candidate = self.manifest["provider_lease_candidate"]
        channel = candidate["channel"]
        controller = 0x7E007000
        offset = int(candidate["register_offset"], 16)
        address = int(candidate["register_bus_address"], 16)
        mask = int(candidate["legacy_channel_mask"], 16)

        self.assertEqual(channel, 6)
        self.assertEqual(offset, channel * 0x100)
        self.assertEqual(address, controller + offset)
        self.assertEqual(int(candidate["register_size"], 16), 0x100)
        self.assertNotEqual(mask & (1 << channel), 0)
        self.assertEqual(candidate["interrupt_name"], f"dma{channel}")

        for name, expected in (
            ("PI4GPIO_DMA_PROVIDER_CHANNEL", channel),
            ("PI4GPIO_DMA_PROVIDER_IRQ_SPECIFIER", candidate["interrupt_specifier"]),
        ):
            match = re.search(rf"#define {name} (\d+)U", self.contract)
            self.assertIsNotNone(match)
            self.assertEqual(int(match.group(1)), expected)

    def test_observation_is_not_promoted_to_a_reservation(self):
        candidate = self.manifest["provider_lease_candidate"]
        boundary = self.manifest["runtime_boundary"]
        self.assertIsNone(candidate["observed_generic_client"])
        self.assertFalse(candidate["reservation_proven"])
        self.assertTrue(boundary["provider_owns_mmio"])
        self.assertFalse(boundary["helper_maps_channel_subrange"])
        self.assertTrue(boundary["device_tree_opt_in_required"])
        self.assertFalse(boundary["module_load_authorized"])
        self.assertFalse(boundary["hardware_acceptance_complete"])

    def test_provider_contract_has_no_privileged_runtime_operations(self):
        driver = (ROOT / "pi4gpio_dma.c").read_text(encoding="utf-8")
        self.assertNotIn('#include "provider_lease_contract.h"', driver)
        for forbidden in (
            "ioremap(",
            "readl(",
            "writel(",
            "request_irq(",
            "dma_alloc_coherent(",
            "dma_request_chan(",
            "of_property_read",
            "platform_driver_register(",
        ):
            self.assertNotIn(forbidden, self.contract)


if __name__ == "__main__":
    unittest.main()
