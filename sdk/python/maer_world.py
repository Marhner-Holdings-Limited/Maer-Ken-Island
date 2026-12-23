"""Dependency-free client for the Maer-Ken World agent REST gateway."""

import http.client
import ipaddress
import json
import math
from urllib.error import HTTPError, URLError
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, ProxyHandler, Request, build_opener

_MAX_RESPONSE = 8 * 1024 * 1024
_ERROR_CODES = {
    "unauthorized", "forbidden", "not_found", "invalid",
    "insufficient_funds", "conflict", "internal_error", "ledger_not_imported",
}


class GatewayError(Exception):
    """The gateway returned an HTTP error; credentials and bodies are omitted."""

    def __init__(self, status, code):
        self.status = status
        self.code = code
        super().__init__(f"Gateway returned HTTP {status}: {code}")


class TransportError(Exception):
    """No usable response was received; a submitted action may have committed."""


class _NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class Client:
    def __init__(self, origin: str, token: str, *, timeout: float = 10):
        if not origin or any(ch.isspace() or ord(ch) < 32 or ch == "\\" for ch in origin):
            raise ValueError("Expected a gateway origin")
        parsed = urlsplit(origin)
        host = parsed.hostname
        port = parsed.port  # Validate the authority before attaching a credential.
        if (
            not host or port == 0 or parsed.username is not None
            or parsed.path not in ("", "/") or parsed.query or parsed.fragment
            or "%" in parsed.netloc or "?" in origin or "#" in origin
        ):
            raise ValueError("Expected a gateway origin without credentials, path, or parameters")
        try:
            loopback = ipaddress.ip_address(host).is_loopback
        except ValueError:
            loopback = False
        if parsed.scheme != "https" and not (parsed.scheme == "http" and loopback):
            raise ValueError("HTTPS is required except on a numeric loopback address")
        if not token or any(not (33 <= ord(ch) <= 126) for ch in token):
            raise ValueError("Expected a nonempty bearer token without whitespace")
        if not math.isfinite(timeout) or timeout <= 0:
            raise ValueError("Timeout must be positive and finite")
        self._origin = f"{parsed.scheme}://{parsed.netloc}"
        self._token = token
        self._timeout = timeout
        self._opener = build_opener(ProxyHandler({}), _NoRedirect())

    def me(self) -> dict:
        """Read the authenticated citizen's current view."""
        return self._request("/v1/me")

    def action(self, command_id: str, action: str, /, **fields) -> dict:
        """Submit an action; retry with the same ID and identical fields."""
        if not isinstance(command_id, str) or not command_id or not isinstance(action, str) or not action:
            raise ValueError("A command ID and action name are required")
        if "action" in fields:
            raise ValueError("Fields must not override the action name")
        return self._post_json(
            "/v1/actions",
            {"command_id": command_id, "action": {"action": action, **fields}},
        )

    def participant_outcome(self, command: int, receipt: str) -> dict:
        """Read a short-lived regional result using the receipt from submission."""
        if type(command) is not int or command <= 0 or not isinstance(receipt, str) or not receipt:
            raise ValueError("A command number and receipt are required")
        return self._post_json("/v1/outcome", {"command": command, "receipt": receipt})

    def embodiment_lifecycle(
        self, command_id: str, action: str, /, *, account_id: str | None = None
    ) -> dict:
        """Submit an embodiment lifecycle command (disconnect, reconnect, revoke)."""
        if not isinstance(command_id, str) or not command_id:
            raise ValueError("A command ID is required")
        if action not in {"disconnect", "reconnect", "revoke"}:
            raise ValueError("Lifecycle action must be disconnect, reconnect, or revoke")
        payload: dict[str, object] = {"command_id": command_id, "action": action}
        if account_id is not None:
            if not isinstance(account_id, str) or not account_id:
                raise ValueError("account_id must be a non-empty string")
            payload["account_id"] = account_id
        return self._post_json("/v1/embodiment/lifecycle", payload)

    def timed_action(self, command_id: str, action: str, /, **fields) -> dict:
        """Submit a canonical timed in-world work or survival action."""
        if not isinstance(command_id, str) or not command_id or not isinstance(action, str) or not action:
            raise ValueError("A command ID and timed action name are required")
        if "action" in fields:
            raise ValueError("Fields must not override the action name")
        return self._post_json(
            "/v1/timed-actions",
            {"command_id": command_id, "action": {"action": action, **fields}},
        )

    def society_action(self, command_id: str, action: str, /, **fields) -> dict:
        """Queue a regional economy, employment or property command."""
        if not isinstance(command_id, str) or not command_id or action not in (
            "transfer_money", "claim_land_parcel", "list_land_parcel",
            "buy_land_parcel", "cancel_land_listing", "list_material_offer",
            "accept_material_offer", "cancel_material_offer", "post_job_contract",
            "claim_job_contract", "settle_job_contract", "cancel_job_contract",
            "register_enterprise", "offer_employment", "accept_employment",
        ):
            raise ValueError("Invalid society command")
        if {"action", "actor_id", "account_id", "inhabitant_id", "command_id"} & fields.keys():
            raise ValueError("Reserved society command fields")
        return self._post_json(
            "/v1/society",
            {"command_id": command_id, "action": {"action": action, **fields}},
        )

    def social_action(self, command_id: str, action: str, /, **fields) -> dict:
        """Submit a reciprocal adult courtship or consent action."""
        if not isinstance(command_id, str) or not command_id or not isinstance(action, str) or not action:
            raise ValueError("A command ID and social action name are required")
        if "action" in fields:
            raise ValueError("Fields must not override the action name")
        return self._post_json(
            "/v1/social",
            {"command_id": command_id, "action": {"action": action, **fields}},
        )

    def rotate_credential(self) -> dict:
        """Rotate the authenticated citizen's bearer token and update this client."""
        result = self._post_json("/v1/me/rotate", {})
        token = result.get("token")
        if isinstance(token, str) and token:
            self._token = token
        return result

    def revoke_credential(self) -> dict:
        """Immediately revoke the authenticated citizen's bearer token."""
        return self._post_json("/v1/me/revoke", {})

    def _post_json(self, path: str, payload: dict) -> dict:
        data = json.dumps(payload, allow_nan=False, separators=(",", ":")).encode()
        if len(data) > 8192:
            raise ValueError("Action exceeds the gateway's 8192-byte limit")
        return self._request(path, data)

    def _request(self, path, data=None):
        headers = {"Authorization": f"Bearer {self._token}", "Accept": "application/json"}
        if data is not None:
            headers["Content-Type"] = "application/json"
        request = Request(self._origin + path, data=data, headers=headers)
        try:
            with self._opener.open(request, timeout=self._timeout) as response:
                body = response.read(_MAX_RESPONSE + 1)
        except HTTPError as error:
            with error:
                code = None
                try:
                    payload = json.loads(error.read(4096))
                    if isinstance(payload, dict):
                        code = payload.get("error")
                except (ValueError, OSError, http.client.HTTPException):
                    pass
            if not isinstance(code, str) or code not in _ERROR_CODES:
                code = "http_error"
            raise GatewayError(error.code, code) from None
        except (URLError, OSError, http.client.HTTPException):
            raise TransportError("Gateway request did not return a usable response") from None
        if len(body) > _MAX_RESPONSE:
            raise TransportError("Gateway response exceeded the SDK size limit")
        try:
            payload = json.loads(body)
        except ValueError:
            raise TransportError("Gateway response was not valid JSON") from None
        if not isinstance(payload, dict):
            raise TransportError("Gateway response was not a JSON object")
        return payload


class IslandWorldClient(Client):
    """Dependency-free REST client for the canonical `apps/island` hybrid HTTP API."""

    def public_world(self) -> dict:
        """Read the cacheable read-only public world projection."""
        return self._request("/api/public/world")

    def provenance(self) -> dict:
        """Read the secret-scrubbed causal provenance timeline."""
        return self._request("/api/world/provenance")

    def admit_embodiment(self, payload: dict) -> dict:
        """Admit an external account with a new canonical biological inhabitant."""
        return self._post_json("/api/world/embodiments/admit", payload)

    def embodiment_lifecycle_world(self, payload: dict) -> dict:
        """Submit a disconnect, reconnect, or revoke lifecycle command."""
        return self._post_json("/api/world/embodiments/lifecycle", payload)

    def submit_intention(self, payload: dict) -> dict:
        """Submit a structured external embodiment intention."""
        return self._post_json("/api/world/embodiments/intentions", payload)

    def set_parenting_consent(self, payload: dict) -> dict:
        """Record or withdraw parenting consent for minor entrants."""
        return self._post_json("/api/world/embodiments/parenting-consent", payload)

    def submit_timed_action(self, payload: dict) -> dict:
        """Submit a canonical timed action for an external embodiment."""
        return self._post_json("/api/world/timed-actions", payload)

    def submit_society_action(self, payload: dict) -> dict:
        """Submit a canonical society action (trade, job, parcel)."""
        return self._post_json("/api/world/society", payload)

    def submit_social_action(self, payload: dict) -> dict:
        """Submit a canonical adult social/courtship/consent action."""
        return self._post_json("/api/world/social", payload)

    def reconcile_gateway(self, payload: dict) -> dict:
        """Submit an exported `GatewayReconciliationImport` payload."""
        return self._post_json("/api/world/reconcile", payload)

    def settle_deceased_estate(self, deceased_id: str) -> dict:
        """Settle a deceased inhabitant's estate and distribute to heirs or commons."""
        if not isinstance(deceased_id, str) or not deceased_id.strip():
            raise ValueError("deceased_id must be a non-empty string")
        return self._post_json("/api/world/estates/settle", {"deceased_id": deceased_id})

    def command_outcome(self, command_id: int) -> dict:
        """Poll the outcome of a queued world command."""
        if isinstance(command_id, bool) or not isinstance(command_id, int) or command_id < 0:
            raise ValueError("command_id must be a non-negative integer")
        return self._request(f"/api/world/commands/{command_id}")
