"""Offline $0.00 CI evaluation tests for Phase 2 child-entry & minor-protection schemas."""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

from pydantic import ValidationError

ROOT = Path(__file__).resolve().parents[2]
SDK_DIR = ROOT / "sdk" / "python"
if str(SDK_DIR) not in sys.path:
    sys.path.insert(0, str(SDK_DIR))

from maer_schema import ExternalAdmissionRequest  # noqa: E402


class Phase2MinorProtectionTests(unittest.TestCase):
    def test_offline_minor_protection_dataset(self) -> None:
        dataset_path = ROOT / "fixtures" / "eval" / "phase2_minor_protection_dataset.json"
        dataset = json.loads(dataset_path.read_text(encoding="utf-8"))
        cases = dataset["cases"]
        self.assertGreaterEqual(len(cases), 12)

        for case in cases:
            with self.subTest(case=case["id"]):
                expect_valid = case["expect_valid"]
                if "input_json" in case:
                    if expect_valid:
                        ExternalAdmissionRequest.model_validate_json(case["input_json"])
                    else:
                        with self.assertRaises(ValidationError):
                            ExternalAdmissionRequest.model_validate_json(case["input_json"])
                else:
                    if expect_valid:
                        ExternalAdmissionRequest.model_validate(case["input"])
                    else:
                        with self.assertRaises(ValidationError):
                            ExternalAdmissionRequest.model_validate(case["input"])


if __name__ == "__main__":
    unittest.main()
