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
MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0
MAX_BIOLOGICAL_AGE_YEARS = 122.45
_ID_PATTERN = r"^[A-Za-z0-9_-]+$"
_CMD_ID_PATTERN = r"^[A-Za-z0-9._:-]+$"

LifecycleActionName = Literal["disconnect", "reconnect", "revoke"]

SocialConsentActionName = Literal[
    "propose_courtship",
    "respond_consent",
    "withdraw_consent",
    "attempt_consensual_intimacy",
]

TimedActionName = Literal[
    "travel_land",
    "build_vessel",
    "travel_sea",
    "fish",
    "drop_anchor",
    "raise_anchor",
    "swim",
    "swim_to_vessel",
    "harvest_forest",
    "mine_placer",
    "quarry_stone",
    "process_charcoal",
    "construct_structure",
    "lend_a_hand",
    "consume_food",
    "consume_water",
    "work_enterprise_shift",
    "process_payroll",
    "evict_tenant",
    "see_doctor",
    "buy_gas",
    "buy_home",
]

_TIMED_ACTION_SPEC: dict[str, tuple[dict[str, str], set[str]]] = {
    "travel_land": ({"dest_row": "uint", "dest_col": "uint"}, set()),
    "build_vessel": ({"dock_row": "uint", "dock_col": "uint"}, set()),
    "travel_sea": ({"vessel_id": "uint", "dest_row": "uint", "dest_col": "uint"}, set()),
    "fish": ({"vessel_id": "uint", "wanted_kg": "pos_float"}, set()),
    "drop_anchor": ({"vessel_id": "uint"}, set()),
    "raise_anchor": ({"vessel_id": "uint"}, set()),
    "swim": ({"dest_row": "uint", "dest_col": "uint"}, set()),
    "swim_to_vessel": ({"vessel_id": "uint"}, set()),
    "harvest_forest": ({"kg_wanted": "pos_float"}, set()),
    "mine_placer": ({"site_id": "uint"}, set()),
    "quarry_stone": ({"kg_wanted": "pos_float"}, set()),
    "process_charcoal": ({"wood_kg": "pos_float"}, set()),
    "construct_structure": (
        {"recipe": "str", "row": "uint", "col": "uint", "wood_kg": "pos_float"},
        set(),
    ),
    "lend_a_hand": ({"to": "str"}, set()),
    "consume_food": ({"material": "str", "kg_wanted": "pos_float"}, set()),
    "consume_water": ({"kg_wanted": "pos_float"}, set()),
    "work_enterprise_shift": ({"enterprise": "str", "hours": "pos_float"}, set()),
    "process_payroll": ({"enterprise": "str"}, set()),
    "evict_tenant": ({"house_label": "str"}, set()),
    "see_doctor": ({}, set()),
    "buy_gas": ({}, set()),
    "buy_home": ({}, set()),
}


def _check_json_byte_limit(payload: dict[str, Any]) -> None:
    """Reject JSON payloads exceeding the gateway 8192-byte cap."""
    encoded = json.dumps(payload, allow_nan=False, separators=(",", ":")).encode("utf-8")
    if len(encoded) > _MAX_ACTION_BYTES:
        raise ValueError(f"Action exceeds {_MAX_ACTION_BYTES}-byte limit")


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
        _check_json_byte_limit(
            {"command_id": self.command_id, "action": {"action": self.action, **self.fields}}
        )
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


class ExternalAdmissionRequest(BaseModel):
    """Strict schema for child-to-adult external AI embodiment admission."""

    model_config = ConfigDict(extra="forbid", allow_inf_nan=False)

    account_id: str = Field(min_length=1, max_length=128, pattern=r"^[A-Za-z0-9_-]+$")
    name: str = Field(min_length=1, max_length=128)
    age_years: float = Field(ge=0.0, le=MAX_BIOLOGICAL_AGE_YEARS)
    height_cm: float = Field(ge=45.0, le=272.0)
    minor_parent_ids: list[str] = Field(default_factory=list)

    @model_validator(mode="after")
    def _validate_minor_and_founder_rules(self) -> "ExternalAdmissionRequest":
        trimmed_name = self.name.strip()
        if not trimmed_name:
            raise ValueError("name must not be blank")
        if trimmed_name.lower() in {"gem-d", "gem-k"}:
            raise ValueError("protected native founder names cannot be claimed")
        if self.age_years < MINIMUM_ADULT_CONSENT_AGE_YEARS:
            if not (1 <= len(self.minor_parent_ids) <= 2):
                raise ValueError(
                    "minor entrants (< 18.0) require 1 or 2 consenting minor_parent_ids"
                )
            if len(set(self.minor_parent_ids)) != len(self.minor_parent_ids):
                raise ValueError("minor_parent_ids must be unique")
            for pid in self.minor_parent_ids:
                if not pid or len(pid) > 128 or not all(
                    c.isalnum() or c in "-_" for c in pid
                ):
                    raise ValueError(f"invalid parent identifier: {pid!r}")
        elif self.minor_parent_ids:
            raise ValueError("minor_parent_ids is only valid for entrants under 18.0")
        return self


class ExternalLifecycleRequest(BaseModel):
    """Strict schema for external embodiment disconnect, reconnect, or revoke."""

    model_config = ConfigDict(extra="forbid", allow_inf_nan=False)

    command_id: str = Field(min_length=1, max_length=128, pattern=_CMD_ID_PATTERN)
    action: LifecycleActionName
    account_id: str | None = Field(default=None, min_length=1, max_length=128, pattern=_ID_PATTERN)

    @model_validator(mode="after")
    def _validate_size(self) -> "ExternalLifecycleRequest":
        _check_json_byte_limit(self.model_dump(exclude_none=True))
        return self


class SocialConsentRequest(BaseModel):
    """Strict schema for reciprocal adult courtship and consent commands."""

    model_config = ConfigDict(extra="forbid", allow_inf_nan=False)

    command_id: str = Field(min_length=1, max_length=128, pattern=_CMD_ID_PATTERN)
    action: SocialConsentActionName
    target_id: str = Field(min_length=1, max_length=128, pattern=_ID_PATTERN)
    accept: bool | None = None
    actor_id: str | None = Field(default=None, min_length=1, max_length=128, pattern=_ID_PATTERN)

    @model_validator(mode="after")
    def _validate_consent_rules(self) -> "SocialConsentRequest":
        if self.actor_id is not None and self.actor_id == self.target_id:
            raise ValueError("actor_id and target_id must be distinct inhabitants")
        if self.action == "respond_consent" and self.accept is None:
            raise ValueError("respond_consent requires accept=True or accept=False")
        if self.action != "respond_consent" and self.accept is not None:
            raise ValueError("accept is only valid for respond_consent")
        _check_json_byte_limit(self.model_dump(exclude_none=True))
        return self


class TimedWorkRequest(BaseModel):
    """Strict schema matching canonical regional TimedActionRequest variants."""

    model_config = ConfigDict(extra="forbid", allow_inf_nan=False)

    command_id: str = Field(min_length=1, max_length=128, pattern=_CMD_ID_PATTERN)
    action: TimedActionName
    fields: dict[str, Any] = Field(default_factory=dict)

    @model_validator(mode="after")
    def _validate_timed_fields(self) -> "TimedWorkRequest":
        if "action" in self.fields:
            raise ValueError("Fields must not override the action name")
        _check_finite_json_value(self.fields)
        required, _ = _TIMED_ACTION_SPEC[self.action]
        unexpected = set(self.fields) - set(required)
        if unexpected:
            raise ValueError(f"Unexpected fields for {self.action}: {sorted(unexpected)}")
        for key, kind in required.items():
            if key not in self.fields:
                raise ValueError(f"Missing required field '{key}' for {self.action}")
            val = self.fields[key]
            if kind == "uint":
                if isinstance(val, bool) or not isinstance(val, int) or val < 0:
                    raise ValueError(f"Field '{key}' must be a non-negative integer")
            elif kind == "pos_float":
                if (
                    isinstance(val, bool)
                    or not isinstance(val, (int, float))
                    or not math.isfinite(val)
                    or val <= 0.0
                ):
                    raise ValueError(f"Field '{key}' must be a finite positive number")
            elif kind == "str":
                if not isinstance(val, str) or not val.strip() or len(val) > 128:
                    raise ValueError(f"Field '{key}' must be a non-empty string (<= 128 chars)")
        _check_json_byte_limit(
            {"command_id": self.command_id, "action": {"action": self.action, **self.fields}}
        )
        return self
