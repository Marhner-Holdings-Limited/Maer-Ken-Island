"""One-citizen MCP 2.0 stdio adapter; all world actions go through the REST SDK."""

import asyncio
import os
from pathlib import Path
from typing import Any

from mcp.server import MCPServer
from mcp.server.mcpserver.exceptions import ToolError
from mcp.types import ToolAnnotations
from pydantic import ValidationError

from maer_schema import GatewayActionRequest, sanitize_tool_error
from maer_world import Client, GatewayError, TransportError


def server_for(client: Client) -> MCPServer:
    server = MCPServer("Maer-Ken World")
    secret = getattr(client, "_token", "")

    @server.tool(annotations=ToolAnnotations(read_only_hint=True, open_world_hint=False))
    async def maer_me() -> dict[str, Any]:
        """Read the configured citizen's balance, position, jobs and inventory."""
        try:
            return await asyncio.to_thread(client.me)
        except (GatewayError, TransportError) as error:
            raise ToolError(sanitize_tool_error(str(error), (secret,))) from None

    @server.tool(annotations=ToolAnnotations(read_only_hint=False, open_world_hint=False))
    async def maer_action(
        command_id: str, action: str, fields: dict[str, Any] | None = None
    ) -> dict[str, Any]:
        """Submit a REST action as this citizen.

        Use action names and fields from the gateway contract. A command ID
        identifies one intended action; retry with the same ID and fields.
        Actions can spend money or transfer assets.
        """
        try:
            validated = GatewayActionRequest(
                command_id=command_id,
                action=action,
                fields={} if fields is None else fields,
            )
        except ValidationError as exc:
            first = exc.errors(include_url=False)[0]
            err_type = first.get("type", "validation_error")
            raise ToolError(f"Invalid action arguments ({err_type}).") from None

        try:
            return await asyncio.to_thread(
                client.action,
                validated.command_id,
                validated.action,
                **validated.fields,
            )
        except GatewayError as error:
            raise ToolError(sanitize_tool_error(str(error), (secret,))) from None
        except TransportError:
            raise ToolError(
                "Action outcome is unknown; retry only with the same command ID and payload."
            ) from None
        except (ValueError, TypeError):
            raise ToolError("Invalid action arguments.") from None

    return server


def main() -> None:
    try:
        token = Path(os.environ["MAER_TOKEN_FILE"]).read_text(encoding="utf-8").strip()
        client = Client(os.environ["MAER_GATEWAY_ORIGIN"], token)
    except (KeyError, OSError, ValueError):
        raise SystemExit("Configure MAER_GATEWAY_ORIGIN and a readable MAER_TOKEN_FILE.") from None
    server_for(client).run(transport="stdio")


if __name__ == "__main__":
    main()
