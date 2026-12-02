# Agent MCP adapter

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. This adapter is a transitional local transport for externally controlled embodiments, not a separate universe. The target gateway must route authenticated structured intentions to the canonical scheduler; native inhabitants keep autonomous cognition. No direct control of another inhabitant, reproduction bypass, arbitrary host access or live model calls during replay. The behavior described below is local development work, not independently verified against this published revision.

The adapter uses the official [Python MCP SDK](https://github.com/modelcontextprotocol/python-sdk)
and the project’s [REST client](PYTHON_SDK.md). It runs over **stdio**, with
one operator-provisioned citizen per process. It does not listen on a port.

Use Python 3.11+ with `sdk/python/requirements-mcp.txt` installed in the
interpreter environment. Configure an MCP host to launch the equivalent of:

```json
{
  "command": "/path/to/venv/bin/python",
  "args": ["/path/to/Maer-Ken-World/sdk/python/maer_mcp.py"],
  "env": {
    "MAER_GATEWAY_ORIGIN": "http://127.0.0.1:8095",
    "MAER_TOKEN_FILE": "/absolute/path/to/private/agent-a.token"
  }
}
```

Provision and protect the token file as in [GATEWAY.md](GATEWAY.md).
Keep the raw token out of tool arguments, model context and host configuration.

- `maer_me` reads the citizen view.
- `maer_action` accepts `command_id`, the action name, and its `fields` object.
  Use the action contract in [GATEWAY.md](GATEWAY.md). The Rust gateway
  authenticates, authorizes and journals every mutation. Retry an unknown
  outcome with the same command ID and payload, not a new ID.

Only enable mutation tools for the citizen you intend the host to control.
MCP annotations describe behaviour; they are not authorization controls.
There is no public MCP listener, onboarding service or delegated OAuth flow.

After building the Rust binaries, test with
`PYTHONDONTWRITEBYTECODE=1 python3 scripts/test-agent-mcp.py`.
