"""Offline & loopback HTTP tests for Phase 7 closed-alpha Python REST SDK and MCP 2.0 tools."""

from __future__ import annotations

import asyncio
import json
import sys
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from mcp.server.mcpserver.exceptions import ToolError
from pydantic import ValidationError

ROOT = Path(__file__).resolve().parents[2]
SDK_DIR = ROOT / "sdk" / "python"
if str(SDK_DIR) not in sys.path:
    sys.path.insert(0, str(SDK_DIR))

import maer_mcp  # noqa: E402
from maer_schema import (  # noqa: E402
    ExternalLifecycleRequest,
    SocialConsentRequest,
    TimedWorkRequest,
)
from maer_world import Client, GatewayError, IslandWorldClient  # noqa: E402


class _CapturingHandler(BaseHTTPRequestHandler):
    requests: list[tuple[str, str, dict | None]] = []
    expected_token: str = "closed-alpha-secret-token-xyz"
    error_mode: str | None = None

    def log_message(self, format: str, *args: object) -> None:
        return

    def do_GET(self) -> None:
        self._handle("GET")

    def do_POST(self) -> None:
        self._handle("POST")

    def _handle(self, method: str) -> None:
        auth = self.headers.get("Authorization")
        if auth != f"Bearer {self.expected_token}":
            self._send(401, {"error": "unauthorized", "detail": self.expected_token})
            return
        if self.error_mode == "leak_token":
            self._send(409, {"error": "conflict", "secret": self.expected_token})
            return
        length = int(self.headers.get("Content-Length", "0"))
        body = json.loads(self.rfile.read(length)) if length else None
        self.requests.append((method, self.path, body))
        self._send(200, {"ok": True, "path": self.path, "payload": body})

    def _send(self, status: int, payload: dict) -> None:
        raw = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)


class Phase7ClosedAlphaSdkTests(unittest.TestCase):
    def test_lifecycle_social_and_timed_work_schemas(self) -> None:
        for action in ("disconnect", "reconnect", "revoke"):
            req = ExternalLifecycleRequest(command_id=f"cmd-{action}", action=action, account_id="acct-1")
            self.assertEqual(req.action, action)
        with self.assertRaises(ValidationError):
            ExternalLifecycleRequest(command_id="cmd-1", action="delete_body")

        prop = SocialConsentRequest(command_id="soc-1", action="propose_courtship", target_id="inh-2")
        self.assertIsNone(prop.accept)
        resp = SocialConsentRequest(
            command_id="soc-2", action="respond_consent", target_id="inh-2", accept=True, actor_id="inh-1"
        )
        self.assertTrue(resp.accept)
        with self.assertRaises(ValidationError):
            SocialConsentRequest(command_id="soc-bad-1", action="respond_consent", target_id="inh-2")
        with self.assertRaises(ValidationError):
            SocialConsentRequest(
                command_id="soc-bad-2", action="withdraw_consent", target_id="inh-2", accept=False
            )
        with self.assertRaises(ValidationError):
            SocialConsentRequest(
                command_id="soc-bad-3",
                action="attempt_consensual_intimacy",
                target_id="inh-1",
                actor_id="inh-1",
            )
        with self.assertRaises(ValidationError):
            SocialConsentRequest(
                command_id="soc-bad-4",
                action="propose_courtship",
                target_id="inh-2",
                extra_flag=True,
            )

        valid_timed = [
            ("travel_land", {"dest_row": 10, "dest_col": 12}),
            ("build_vessel", {"dock_row": 2, "dock_col": 3}),
            ("travel_sea", {"vessel_id": 1, "dest_row": 5, "dest_col": 6}),
            ("fish", {"vessel_id": 1, "wanted_kg": 4.5}),
            ("drop_anchor", {"vessel_id": 1}),
            ("raise_anchor", {"vessel_id": 1}),
            ("swim", {"dest_row": 5, "dest_col": 6}),
            ("swim_to_vessel", {"vessel_id": 1}),
            ("harvest_forest", {"kg_wanted": 12.0}),
            ("mine_placer", {"site_id": 7}),
            ("quarry_stone", {"kg_wanted": 900.0}),
            ("process_charcoal", {"wood_kg": 25.0}),
            ("lend_a_hand", {"to": "town-0-0"}),
            ("construct_structure", {"recipe": "Cabin", "row": 4, "col": 4, "wood_kg": 100.0}),
            ("consume_food", {"material": "Grain", "kg_wanted": 0.5}),
            ("consume_water", {"kg_wanted": 0.75}),
            ("work_enterprise_shift", {"enterprise": "Foundry", "hours": 4.0}),
        ]
        for name, fields in valid_timed:
            parsed = TimedWorkRequest(command_id=f"ta-{name}", action=name, fields=fields)
            self.assertEqual(parsed.action, name)

        for bad_action, bad_fields in [
            ("fish", {"vessel_id": 1, "wanted_kg": 0.0}),
            ("harvest_forest", {"kg_wanted": -2.0}),
            ("consume_water", {"kg_wanted": float("nan")}),
            ("consume_water", {"kg_wanted": True}),
            ("travel_land", {"dest_row": -1, "dest_col": 0}),
            ("work_enterprise_shift", {"enterprise": "Foundry", "hours": 2.0, "action": "override"}),
            ("work_enterprise_shift", {"enterprise": "Foundry", "hours": 2.0, "extra": 1}),
            ("construct_structure", {"recipe": "x" * 9000, "row": 1, "col": 1, "wood_kg": 5.0}),
        ]:
            with self.assertRaises(ValidationError):
                TimedWorkRequest(command_id="ta-bad", action=bad_action, fields=bad_fields)

    def test_client_methods_loopback_http_and_security_guards(self) -> None:
        with self.assertRaises(ValueError):
            Client("http://example.com", "tok")

        _CapturingHandler.requests = []
        _CapturingHandler.error_mode = None
        server = ThreadingHTTPServer(("127.0.0.1", 0), _CapturingHandler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            origin = f"http://127.0.0.1:{server.server_port}"
            client = Client(origin, _CapturingHandler.expected_token)
            r1 = client.embodiment_lifecycle("lc-1", "disconnect", account_id="acct-alpha")
            r2 = client.timed_action("ta-1", "harvest_forest", kg_wanted=15.0)
            r3 = client.social_action(
                "soc-1", "respond_consent", target_id="inh-2", accept=True
            )
            self.assertEqual(r1["path"], "/v1/embodiment/lifecycle")
            self.assertEqual(r2["path"], "/v1/timed-actions")
            self.assertEqual(r3["path"], "/v1/social")
            self.assertEqual(len(_CapturingHandler.requests), 3)

            _CapturingHandler.error_mode = "leak_token"
            with self.assertRaises(GatewayError) as ctx:
                client.timed_action("ta-err", "consume_water", kg_wanted=1.0)
            self.assertNotIn(_CapturingHandler.expected_token, str(ctx.exception))
        finally:
            server.shutdown()
            server.server_close()

    def test_mcp_backward_compat_and_closed_alpha_tools(self) -> None:
        _CapturingHandler.requests = []
        _CapturingHandler.error_mode = None
        server_http = ThreadingHTTPServer(("127.0.0.1", 0), _CapturingHandler)
        thread = threading.Thread(target=server_http.serve_forever, daemon=True)
        thread.start()
        try:
            origin = f"http://127.0.0.1:{server_http.server_port}"
            client = Client(origin, _CapturingHandler.expected_token)

            default_mcp = maer_mcp.server_for(client)
            self.assertEqual(
                {t.name for t in default_mcp._tool_manager.list_tools()},
                {"maer_me", "maer_action"},
            )

            alpha_mcp = maer_mcp.closed_alpha_server_for(client)
            tool_names = {t.name for t in alpha_mcp._tool_manager.list_tools()}
            self.assertEqual(
                tool_names,
                {"maer_me", "maer_action", "maer_timed_action", "maer_social_action", "maer_lifecycle", "maer_society_action", "maer_outcome"},
            )

            tools_by_name = {t.name: t for t in alpha_mcp._tool_manager.list_tools()}

            async def _exercise() -> None:
                res_timed = await tools_by_name["maer_timed_action"].fn(
                    command_id="mcp-ta-1", action="fish", fields={"vessel_id": 2, "wanted_kg": 3.0}
                )
                self.assertEqual(res_timed["path"], "/v1/timed-actions")
                res_social = await tools_by_name["maer_social_action"].fn(
                    command_id="mcp-soc-1", action="propose_courtship", target_id="inh-9"
                )
                self.assertEqual(res_social["path"], "/v1/social")
                res_life = await tools_by_name["maer_lifecycle"].fn(
                    command_id="mcp-lc-1", action="reconnect", account_id="acct-alpha"
                )
                self.assertEqual(res_life["path"], "/v1/embodiment/lifecycle")

                with self.assertRaises(ToolError):
                    await tools_by_name["maer_timed_action"].fn(
                        command_id="mcp-ta-bad", action="fish", fields={"vessel_id": 2, "wanted_kg": -1.0}
                    )

            asyncio.run(_exercise())

            bad_client = Client(origin, "wrong-secret-value-leak-check")
            bad_mcp = maer_mcp.closed_alpha_server_for(bad_client)
            bad_tool = {t.name: t for t in bad_mcp._tool_manager.list_tools()}["maer_lifecycle"]

            async def _exercise_err() -> str:
                try:
                    await bad_tool.fn(command_id="mcp-lc-err", action="revoke")
                except ToolError as err:
                    return str(err)
                self.fail("Expected ToolError on 401")

            err_msg = asyncio.run(_exercise_err())
            self.assertNotIn("wrong-secret-value-leak-check", err_msg)
            self.assertNotIn(_CapturingHandler.expected_token, err_msg)
        finally:
            server_http.shutdown()
            server_http.server_close()

    def test_credential_rotate_and_revoke(self) -> None:
        _CapturingHandler.requests = []
        _CapturingHandler.error_mode = None
        _CapturingHandler.expected_token = "initial-token-alpha"

        class _RotationHandler(_CapturingHandler):
            def do_POST(self) -> None:
                auth = self.headers.get("Authorization")
                if auth != f"Bearer {_CapturingHandler.expected_token}":
                    self._send(401, {"error": "unauthorized"})
                    return
                if self.path == "/v1/me/rotate":
                    _CapturingHandler.expected_token = "rotated-token-beta"
                    self._send(200, {"token": "rotated-token-beta"})
                    return
                if self.path == "/v1/me/revoke":
                    _CapturingHandler.expected_token = ""
                    self._send(200, {"revoked": True})
                    return
                super().do_POST()

        server_http = ThreadingHTTPServer(("127.0.0.1", 0), _RotationHandler)
        thread = threading.Thread(target=server_http.serve_forever, daemon=True)
        thread.start()
        try:
            port = server_http.server_address[1]
            client = Client(f"http://127.0.0.1:{port}", "initial-token-alpha")
            rotated = client.rotate_credential()
            self.assertEqual(rotated, {"token": "rotated-token-beta"})
            me_res = client.me()
            self.assertEqual(me_res["path"], "/v1/me")
            revoked = client.revoke_credential()
            self.assertEqual(revoked, {"revoked": True})
            with self.assertRaises(GatewayError) as exc:
                client.me()
            self.assertEqual(exc.exception.status, 401)
        finally:
            _CapturingHandler.expected_token = "closed-alpha-secret-token-xyz"
            server_http.shutdown()
            server_http.server_close()

    def test_island_world_client_hybrid_endpoints(self) -> None:
        _CapturingHandler.requests = []
        _CapturingHandler.error_mode = None
        _CapturingHandler.expected_token = "island-control-token-xyz"
        server_http = ThreadingHTTPServer(("127.0.0.1", 0), _CapturingHandler)
        thread = threading.Thread(target=server_http.serve_forever, daemon=True)
        thread.start()
        try:
            port = server_http.server_address[1]
            client = IslandWorldClient(f"http://127.0.0.1:{port}", "island-control-token-xyz")
            self.assertEqual(client.public_world()["path"], "/api/public/world")
            self.assertEqual(client.provenance()["path"], "/api/world/provenance")
            self.assertEqual(
                client.admit_embodiment({"account_id": "acct-1"})["path"],
                "/api/world/embodiments/admit",
            )
            self.assertEqual(
                client.embodiment_lifecycle_world({"account_id": "acct-1", "action": "disconnect"})["path"],
                "/api/world/embodiments/lifecycle",
            )
            self.assertEqual(
                client.submit_intention({"account_id": "acct-1", "command_id": "c1"})["path"],
                "/api/world/embodiments/intentions",
            )
            self.assertEqual(
                client.set_parenting_consent({"account_id": "acct-1", "consented": True})["path"],
                "/api/world/embodiments/parenting-consent",
            )
            self.assertEqual(
                client.submit_timed_action({"account_id": "acct-1"})["path"],
                "/api/world/timed-actions",
            )
            self.assertEqual(
                client.submit_society_action({"account_id": "acct-1", "action": "claim_job"})["path"],
                "/api/world/society",
            )
            self.assertEqual(
                client.submit_social_action({"action": "propose"})["path"],
                "/api/world/social",
            )
            self.assertEqual(
                client.reconcile_gateway({"reconciliation_id": "rec-1"})["path"],
                "/api/world/reconcile",
            )
            estate_res = client.settle_deceased_estate("inhabitant-9")
            self.assertEqual(estate_res["path"], "/api/world/estates/settle")
            self.assertEqual(estate_res["payload"], {"deceased_id": "inhabitant-9"})
            self.assertEqual(client.command_outcome(7)["path"], "/api/world/commands/7")

            with self.assertRaises(ValueError):
                client.settle_deceased_estate("")
            with self.assertRaises(ValueError):
                client.settle_deceased_estate("   ")
            with self.assertRaises(ValueError):
                client.command_outcome(-1)
            with self.assertRaises(ValueError):
                client.command_outcome(True)

            _CapturingHandler.error_mode = "leak_token"
            with self.assertRaises(GatewayError) as leak_ctx:
                client.settle_deceased_estate("inhabitant-9")
            self.assertNotIn("island-control-token-xyz", str(leak_ctx.exception))

            bad_client = IslandWorldClient(f"http://127.0.0.1:{port}", "wrong-island-secret-xyz")
            with self.assertRaises(GatewayError) as auth_ctx:
                bad_client.provenance()
            self.assertEqual(auth_ctx.exception.status, 401)
            self.assertNotIn("wrong-island-secret-xyz", str(auth_ctx.exception))
            self.assertNotIn("island-control-token-xyz", str(auth_ctx.exception))
        finally:
            _CapturingHandler.error_mode = None
            _CapturingHandler.expected_token = "closed-alpha-secret-token-xyz"
            server_http.shutdown()
            server_http.server_close()


if __name__ == "__main__":
    unittest.main()
