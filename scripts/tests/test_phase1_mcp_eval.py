"""Offline $0.00 CI evaluation tests for Phase 1 MCP 2.0 + Pydantic v2 boundary."""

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

import maer_mcp  # noqa: E402
from maer_schema import (  # noqa: E402
    ExternalIntentCommand,
    GatewayActionRequest,
    sanitize_tool_error,
)


class _DummyClient:
    _token = "super-secret-bearer-token-value-1234"

    def me(self) -> dict:
        return {"agent": "alice", "balance": 1000}

    def action(self, command_id: str, action: str, /, **fields) -> dict:
        return {"accepted": True, "command_id": command_id, "action": action, "fields": fields}


class Phase1McpEvalTests(unittest.TestCase):
    def test_offline_reference_dataset(self) -> None:
        dataset_path = ROOT / "fixtures" / "eval" / "phase1_embodiment_dataset.json"
        dataset = json.loads(dataset_path.read_text(encoding="utf-8"))
        cases = dataset["cases"]
        self.assertGreaterEqual(len(cases), 12)

        for case in cases:
            with self.subTest(case=case["id"]):
                kind = case["kind"]
                expect_valid = case["expect_valid"]
                if kind == "external_intent":
                    if "input_json" in case:
                        if expect_valid:
                            ExternalIntentCommand.model_validate_json(case["input_json"])
                        else:
                            with self.assertRaises(ValidationError):
                                ExternalIntentCommand.model_validate_json(case["input_json"])
                    else:
                        if expect_valid:
                            ExternalIntentCommand.model_validate(case["input"])
                        else:
                            with self.assertRaises(ValidationError):
                                ExternalIntentCommand.model_validate(case["input"])
                elif kind == "gateway_action":
                    if expect_valid:
                        GatewayActionRequest.model_validate(case["input"])
                    else:
                        with self.assertRaises(ValidationError):
                            GatewayActionRequest.model_validate(case["input"])
                elif kind == "gateway_action_oversized":
                    payload = dict(case["input"])
                    fields = dict(payload["fields"])
                    pad_len = fields.pop("pad_len")
                    fields["note"] = "x" * pad_len
                    payload["fields"] = fields
                    with self.assertRaises(ValidationError):
                        GatewayActionRequest.model_validate(payload)
                else:
                    self.fail(f"Unknown dataset case kind: {kind}")

    def test_mcp_server_tool_allowlist_and_secret_redaction(self) -> None:
        server = maer_mcp.server_for(_DummyClient())
        tools = server._tool_manager.list_tools()
        self.assertEqual({t.name for t in tools}, {"maer_me", "maer_action"})

        secret = _DummyClient._token
        sanitized = sanitize_tool_error(
            f"Gateway error leaking Bearer {secret}\nwith multiline trace",
            (secret,),
        )
        self.assertNotIn(secret, sanitized)
        self.assertIn("[REDACTED]", sanitized)
        self.assertNotIn("\n", sanitized)


if __name__ == "__main__":
    unittest.main()
