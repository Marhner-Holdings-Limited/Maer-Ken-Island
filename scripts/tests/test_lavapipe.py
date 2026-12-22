"""Exercise the Vulkan manifest selection used by both desktop smoke tests."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


CHECK = Path(__file__).resolve().parents[1] / "check-lavapipe.sh"


class LavapipeTests(unittest.TestCase):
    def test_explicit_driver_precedence_and_search_list(self):
        with tempfile.TemporaryDirectory() as directory:
            driver = Path(directory) / "software driver.json"
            driver.write_text(json.dumps({"ICD": {"library_path": "libvulkan_lvp.so"}}))
            other = Path(directory) / "other.json"
            other.write_text(json.dumps({"ICD": {"library_path": "libother.so"}}))
            for override, expected in [
                ("", 0),
                (str(other), 1),
                (f"{other}:{driver}", 0),
                (str(driver) + ".missing", 1),
            ]:
                with self.subTest(override=override):
                    result = subprocess.run(
                        ["sh", "-ec", '. "$1"; has_lavapipe', "sh", str(CHECK)],
                        env=dict(os.environ, VK_ICD_FILENAMES=str(driver),
                                 VK_DRIVER_FILES=override),
                        check=False,
                    )
                    self.assertEqual(result.returncode, expected)
