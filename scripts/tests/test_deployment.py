"""Check that the packaged backend retains the island across restarts."""

import json
from pathlib import Path
import shlex
import unittest

DEPLOY = Path(__file__).resolve().parents[2] / "deploy"


class DeploymentTests(unittest.TestCase):
    def test_container_preserves_service_state(self):
        dockerfile = (DEPLOY / "Dockerfile").read_text().replace("\\\n", "")
        unit = (DEPLOY / "island.service").read_text().replace("\\\n", "")
        service = shlex.split(unit.split("ExecStart=")[1].splitlines()[0])
        entry = json.loads(dockerfile.split("ENTRYPOINT ")[1].splitlines()[0])
        self.assertEqual(entry[:2], ["/bin/sh", "-c"])
        command = shlex.split(entry[2])
        self.assertEqual(command[:3], ["exec", "island", "serve"])
        self.assertIn("VOLUME /var/lib/island", dockerfile)
        for flag in ("--snapshot-dir", "--data-dir", "--autosave", "--log"):
            self.assertIn(flag, command)
            self.assertEqual(command[command.index(flag) + 1],
                             service[service.index(flag) + 1])
        self.assertIn("--resume", command)
