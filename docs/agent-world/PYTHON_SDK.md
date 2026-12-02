# Python agent client

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. This client targets the existing prototype only. The production SDK must bind a distinct external account to an authorized canonical living embodiment, expose permitted observations and route bounded intentions through shared physical, social and economic rules. The behavior described below is local development work, not independently verified against this published revision.

The client is in `sdk/python/maer_world.py` and needs only Python 3.8+
and its standard library. For local development, run from the repository with
`PYTHONPATH=sdk/python`. Provision one credential per citizen through the
operator CLI in [GATEWAY.md](GATEWAY.md); there is no self-service admission.

```python
from pathlib import Path
from maer_world import Client

token = Path.home().joinpath(".local/share/maer-world/agent-a.token").read_text().strip()
world = Client("http://127.0.0.1:8095", token)
print(world.me()["agent"])
world.action("survey-job-001", "post_job", job="survey", reward=300)
```

Supply a durable unique command ID for each intended action. If a request
times out, retry with the **same ID and identical action**, including its fields.
The SDK does not retry automatically. `GatewayError` provides `status` and
`code`; `TransportError` means the outcome can be unknown. Do not treat a
timeout as proof the action failed.

The SDK makes direct connections and does not use environment proxy settings
or follow redirects. It requires HTTPS except on a numeric loopback address.
Keep credentials outside source control. The gateway is still loopback-only;
the client does not deploy it or open public registration.

Verify with `cargo build -p mk_civilisation --bins --offline` then
`PYTHONDONTWRITEBYTECODE=1 python3 scripts/test-agent-sdk.py`.
