"""One-citizen MCP 2.0 stdio adapter; all world actions go through the REST SDK."""

import asyncio
import os
from pathlib import Path
from typing import Any

from mcp.server import MCPServer
from mcp.server.mcpserver.exceptions import ToolError
from mcp.types import ToolAnnotations
from pydantic import ValidationError

from maer_schema import (
    ExternalLifecycleRequest,
    GatewayActionRequest,
    SocialConsentRequest,
    TimedWorkRequest,
    sanitize_tool_error,
)
from maer_world import Client, GatewayError, TransportError


async def _run_client_call(secret: str, fn: Any, *args: Any, **kwargs: Any) -> dict[str, Any]:
    """Execute a blocking SDK call off the event loop with sanitized ToolError handling."""
    try:
        return await asyncio.to_thread(fn, *args, **kwargs)
    except GatewayError as error:
        raise ToolError(sanitize_tool_error(str(error), (secret,))) from None
    except TransportError:
        raise ToolError(
            "Action outcome is unknown; retry only with the same command ID and payload."
        ) from None
    except (ValueError, TypeError):
        raise ToolError("Invalid action arguments.") from None


def _raise_validation_tool_error(exc: ValidationError) -> None:
    first = exc.errors(include_url=False)[0]
    err_type = first.get("type", "validation_error")
    raise ToolError(f"Invalid action arguments ({err_type}).") from None


def server_for(client: Client, *, enable_closed_alpha_tools: bool = False) -> MCPServer:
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
            _raise_validation_tool_error(exc)

        return await _run_client_call(
            secret,
            client.action,
            validated.command_id,
            validated.action,
            **validated.fields,
        )

    if enable_closed_alpha_tools:
        @server.tool(annotations=ToolAnnotations(read_only_hint=True, open_world_hint=False))
        async def maer_outcome(command: int, receipt: str) -> dict[str, Any]:
            """Check a recent regional submission for this participant."""
            return await _run_client_call(secret, client.participant_outcome, command, receipt)

        @server.tool(annotations=ToolAnnotations(read_only_hint=False, open_world_hint=False))
        async def maer_society_action(
            command_id: str, action: str, fields: dict[str, Any] | None = None
        ) -> dict[str, Any]:
            """Submit a regional trade, employment or property action for this participant."""
            return await _run_client_call(
                secret, client.society_action, command_id, action, **(fields or {})
            )


        @server.tool(annotations=ToolAnnotations(read_only_hint=False, open_world_hint=False))
        async def maer_timed_action(
            command_id: str, action: str, fields: dict[str, Any] | None = None
        ) -> dict[str, Any]:
            """Submit a canonical timed in-world work or survival action."""
            try:
                validated = TimedWorkRequest(
                    command_id=command_id,
                    action=action,
                    fields={} if fields is None else fields,
                )
            except ValidationError as exc:
                _raise_validation_tool_error(exc)

            return await _run_client_call(
                secret,
                client.timed_action,
                validated.command_id,
                validated.action,
                **validated.fields,
            )

        @server.tool(annotations=ToolAnnotations(read_only_hint=False, open_world_hint=False))
        async def maer_social_action(
            command_id: str,
            action: str,
            target_id: str,
            accept: bool | None = None,
            actor_id: str | None = None,
        ) -> dict[str, Any]:
            """Submit a reciprocal adult courtship or consent action."""
            try:
                validated = SocialConsentRequest(
                    command_id=command_id,
                    action=action,
                    target_id=target_id,
                    accept=accept,
                    actor_id=actor_id,
                )
            except ValidationError as exc:
                _raise_validation_tool_error(exc)

            kwargs: dict[str, Any] = {"target_id": validated.target_id}
            if validated.accept is not None:
                kwargs["accept"] = validated.accept
            if validated.actor_id is not None:
                kwargs["actor_id"] = validated.actor_id
            return await _run_client_call(
                secret,
                client.social_action,
                validated.command_id,
                validated.action,
                **kwargs,
            )

        @server.tool(annotations=ToolAnnotations(read_only_hint=False, open_world_hint=False))
        async def maer_lifecycle(
            command_id: str, action: str, account_id: str | None = None
        ) -> dict[str, Any]:
            """Disconnect, reconnect, or revoke an external embodiment cleanly."""
            try:
                validated = ExternalLifecycleRequest(
                    command_id=command_id,
                    action=action,
                    account_id=account_id,
                )
            except ValidationError as exc:
                _raise_validation_tool_error(exc)

            return await _run_client_call(
                secret,
                client.embodiment_lifecycle,
                validated.command_id,
                validated.action,
                account_id=validated.account_id,
            )

    return server


def closed_alpha_server_for(client: Client) -> MCPServer:
    """Create an MCP 2.0 server exposing both core gateway and closed-alpha lifecycle tools."""
    return server_for(client, enable_closed_alpha_tools=True)


def main() -> None:
    try:
        token = Path(os.environ["MAER_TOKEN_FILE"]).read_text(encoding="utf-8").strip()
        client = Client(os.environ["MAER_GATEWAY_ORIGIN"], token)
    except (KeyError, OSError, ValueError):
        raise SystemExit("Configure MAER_GATEWAY_ORIGIN and a readable MAER_TOKEN_FILE.") from None
    server = server_for(client, enable_closed_alpha_tools=os.environ.get("MAER_CLOSED_ALPHA") == "1")
    server.run(transport="stdio")


if __name__ == "__main__":
    main()
