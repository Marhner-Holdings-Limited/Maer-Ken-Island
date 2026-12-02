#!/usr/bin/env python3
"""Negotiate MCP over stdio and exercise the real Rust gateway."""
import asyncio
from pathlib import Path
import runpy
import sys
import tempfile

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

ROOT = Path(__file__).resolve().parent.parent
# Run the SDK checks too and reuse their disposable gateway fixture.
world = runpy.run_path(str(ROOT / "scripts/test-agent-sdk.py"))["world"]


async def verify(origin, token_file):
    params = StdioServerParameters(
        command=sys.executable,
        args=["-B", str(ROOT / "sdk/python/maer_mcp.py")],
        env={
            "MAER_GATEWAY_ORIGIN": origin,
            "MAER_TOKEN_FILE": str(token_file),
        },
    )
    async with asyncio.timeout(15):
        async with stdio_client(params) as (read, write):
            async with ClientSession(read, write) as client:
                await client.initialize()
                tools = {tool.name: tool for tool in (await client.list_tools()).tools}
                assert set(tools) == {"maer_me", "maer_action"}
                assert tools["maer_me"].annotations.read_only_hint is True
                result = await client.call_tool("maer_me")
                assert not result.is_error and result.structured_content["agent"] == "alice"
                request = {
                    "command_id": "mcp-transfer",
                    "action": "transfer",
                    "fields": {"to": "bob", "amount": 20},
                }
                for _ in range(2):
                    result = await client.call_tool("maer_action", request)
                    assert not result.is_error and result.structured_content["accepted"]
                request["fields"]["amount"] = 21
                failure = await client.call_tool("maer_action", request)
                assert failure.is_error
                assert "HTTP 409: conflict" in failure.content[0].text
                assert token_file.read_text() not in failure.content[0].text

                for disallowed in ("web_search", "send_email"):
                    blocked = await client.call_tool(
                        "maer_action",
                        {
                            "command_id": f"blocked-{disallowed}",
                            "action": disallowed,
                            "fields": {},
                        },
                    )
                    assert blocked.is_error
                    assert token_file.read_text() not in blocked.content[0].text


with world() as (origin, (alice, bob)), tempfile.TemporaryDirectory() as tmp:
    token = Path(tmp) / "token"
    token.touch(mode=0o600)
    token.write_text(alice._token)
    asyncio.run(verify(origin, token))
    assert (alice.me()["balance"], bob.me()["balance"]) == (980, 1020)

print("PASS: MCP stdio discovery, authenticated read, exactly-once transfer, safe errors")
