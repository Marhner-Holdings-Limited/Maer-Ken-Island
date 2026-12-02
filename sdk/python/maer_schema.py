"""Strict Pydantic v2 schemas and error sanitization for Maer-Ken World MCP 2.0."""

from __future__ import annotations

import json
import math
from typing import Any, Iterable, Literal

from pydantic import BaseModel, ConfigDict, Field, model_validator

SafeIntent = Literal[
    "Idle",
    "Rest",
    "SeekWater",
    "SeekFood",
    "SeekShelter",
    "SocialApproach",
    "Explore",
    "Gather",
    "Mine",
    "Move",
    "Build",
    "Craft",
    "Transfer",
    "Code",
    "Work",
    "Buy",
]

GatewayActionName = Literal[
    "propose_transfer_tax",
    "vote_transfer_tax",
    "register_business",
    "invite_business_member",
    "join_business",
    "fund_business",
    "pay_business_member",
    "transfer",
    "post_job",
    "claim_job",
    "settle_job",
    "move",
    "harvest",
    "give_material",
    "buy_land",
    "build",
    "list_material",
    "buy_offer",
    "cancel_offer",
]

_MAX_ACTION_BYTES = 8192
_MAX_ERROR_LEN = 256


def _check_finite_json_value(value: Any) -> None:
    """Reject NaN/Infinity anywhere inside nested JSON-like structures."""
    if isinstance(value, float):
        if not math.isfinite(value):
            raise ValueError("Non-finite float values are not permitted")
    elif isinstance(value, dict):
        for k, v in value.items():
            if not isinstance(k, str):
                raise ValueError("Field keys must be strings")
            _check_finite_json_value(v)
    elif isinstance(value, (list, tuple)):
        for item in value:
            _check_finite_json_value(item)


class ExternalIntentCommand(BaseModel):
    """Validated external AI intention matching Rust ExternalActionIntent."""

    model_config = ConfigDict(extra="forbid", allow_inf_nan=False)

    command_id: str = Field(
        min_length=1,
        max_length=128,
        pattern=r"^[A-Za-z0-9_-]+$",
    )
    intent: SafeIntent
    intensity: float = Field(default=0.8, ge=0.0, le=1.0)


class GatewayActionRequest(BaseModel):
    """Validated MCP maer_action request matching mk_civilisation::AgentAction."""

    model_config = ConfigDict(extra="forbid", allow_inf_nan=False)

    command_id: str = Field(
        min_length=1,
        max_length=128,
        pattern=r"^[A-Za-z0-9._:-]+$",
    )
    action: GatewayActionName
    fields: dict[str, Any] = Field(default_factory=dict)

    @model_validator(mode="after")
    def _validate_payload_and_size(self) -> "GatewayActionRequest":
        if "action" in self.fields:
            raise ValueError("Fields must not override the action name")
        _check_finite_json_value(self.fields)
        encoded = json.dumps(
            {"command_id": self.command_id, "action": {"action": self.action, **self.fields}},
            allow_nan=False,
            separators=(",", ":"),
        ).encode("utf-8")
        if len(encoded) > _MAX_ACTION_BYTES:
            raise ValueError(f"Action exceeds {_MAX_ACTION_BYTES}-byte limit")
        return self


def sanitize_tool_error(message: str, secrets: Iterable[str] = ()) -> str:
    """Redact secret tokens and bound MCP ToolError text."""
    cleaned = message
    for secret in secrets:
        if secret:
            cleaned = cleaned.replace(secret, "[REDACTED]")
    cleaned = " ".join(cleaned.splitlines()).strip()
    if len(cleaned) > _MAX_ERROR_LEN:
        cleaned = cleaned[: _MAX_ERROR_LEN - 3] + "..."
    return cleaned
