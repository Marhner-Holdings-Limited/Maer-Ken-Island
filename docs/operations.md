# Build, operate, recover

[Docs](README.md) · [Full deployment guide](island/DEPLOYMENT.md)

| Task | Procedure |
| --- | --- |
| Package the backend | Run [`deploy/build-release.sh`](../deploy/build-release.sh); it stages the binary and reference packs in `dist/`. Test an installed copy outside the checkout as [CI](../.github/workflows/ci.yml) does. |
| Diagnose startup | Check startup logs and fixture paths. Verify that `/api/world` returns a clock. Set `ISLAND_REFERENCE_DIR` to the installed reference packs for an installed copy. |
| Preserve state before upgrades | Preserve the snapshot, command log, scenario and producing version. Validate restore on a disposable copy. Do not downgrade against the only copy of newer state. |
| Recover gateway state | Use the [SQLite recovery procedure](agent-world/RECOVERY.md), not the island snapshot procedure. |
| Review runtime configuration | Check [systemd](../deploy/island.service), [environment template](../deploy/island.env) and [Dockerfile](../deploy/Dockerfile). Keep development instances loopback-bound. |

## Non-loopback authentication & TLS proxy

When binding `island serve` to a non-loopback address (such as `ISLAND_BIND=0.0.0.0:8080` in [Dockerfile](../deploy/Dockerfile) and [island.env](../deploy/island.env)), `validate_public_bind_auth` fails closed (`PermissionDenied`) unless all three are set:

- `ISLAND_READ_TOKEN`: non-empty bearer token for read routes (`ReadAuth::Open` and `ReadAuth::LoopbackOnly` are forbidden off-host).
- `ISLAND_CONTROL_TOKEN`: non-empty bearer token for mutating routes.
- `ISLAND_BEHIND_TLS_PROXY=1` (or `true`, case-insensitive): explicit confirmation that the backend sits behind a TLS-terminating reverse proxy.

## Health watchdog (`/api/health`)

`GET /api/health` (and `/healthz`) requires no bearer token so container/service watchdogs (such as the `HEALTHCHECK` in [Dockerfile](../deploy/Dockerfile)) can probe liveness without embedding secrets. It acquires the population lock and checks `SimHandle::is_running()`:

- `200 OK`: server is responsive and the simulation thread is running (`"island": "running"` when a scenario is attached).
- `503 Service Unavailable`: a simulation step failed and stopped the simulation thread (`"status": "island stopped"`, `"island": "stopped: a step failed; the reason is in the server log"`), so an external monitor can restart it and resume from `latest.mks` via `--resume`. The process itself stays up: systemd's `Restart=on-failure` does not see this, and Docker only marks the container unhealthy.
- `200 OK` with `"status": "degraded"`: the island runs, but its last save or command log write failed. Fix the disk before restarting; see [Keeping the island across restarts](island/DEPLOYMENT.md#keeping-the-island-across-restarts).

## Public spectator, provenance & hybrid `/api/world/*` endpoints

- **Public spectator view & caching:** `GET /spectate` and `GET /public` serve the read-only public spectator UI (`id="spectate-map"`, `id="viewer-mode-banner"`, `Cache-Control: no-cache`, zero mutation controls). `GET /api/public/world` returns a read-only projection (`running`, `clock`, `land`, `estate`, `stocks`, `people`, `records_at_tick`, `read_only: true`) with `Cache-Control: public, max-age=1, stale-while-revalidate=5`.
- **God's UI & operator observatory:** `GET /god` serves the owner/operator observatory console (`id="god-intervene-form"`). `GET /api/world/operator` is gated by `ControlAuth` (returns `401` for missing or read-only tokens) and exposes pacing state, snapshot/bridge capabilities, external embodiment bindings, and deceased estate IDs.
- **Scrubbed causal provenance:** `GET /api/world/provenance` returns `{ entries, tick, secret_free: true }` (`404` if no island is running), scrubbing `ISLAND_CONTROL_TOKEN` and `ISLAND_READ_TOKEN` from timeline entries via `mk_engine::regional::provenance::scrub_secrets`.
- **Hybrid `/api/world/*` command routes:** All mutating hybrid endpoints require control-token authorization, queue a deterministic `IslandCommand` onto the simulation thread, and return `202 Accepted` with `{ command, poll: "/api/world/commands/{id}", audit }` (or `409 Conflict` if the island has stopped):
  - `POST /api/world/fishery` — enable coastal Schaefer fishery (`EnableCoastalFishery`)
  - `POST /api/world/payroll` — call payday now (`RunEnterprisePayroll`); it comes every 14 days without it. The pay then has to be processed by the business's administration team, or its owners until it has one; `pay_waiting` and `pay_processed_by` on `/api/industry` show where that stands
  - `POST /api/world/enterprises/admin` — offer an administrator's job at a business Gem-D owns to townspeople without one (`HireAdministrator`, `{ enterprise }`); refused if nobody free wants it
  - `POST /api/world/enterprises/manager` — the same for a manager (`HireManager`, `{ enterprise }`), who then goes through its staff's attendance and leave in Gem-D's place; refused while it has one
  - `POST /api/world/enterprises/fund` — approve Gem-D's money for a business of theirs (`FundEnterprise`, `{ enterprise, cents }`). Gem-D covers what a business is short of a payday unasked; if they cannot, it owes the rest; `wages_owed_cents` on `/api/industry` shows it
  - `POST /api/world/embodiments/admit` — admit external account (`AdmitExternalAccount`)
  - `POST /api/world/embodiments/lifecycle` — update embodiment lifecycle (`ExternalAccountLifecycle`)
  - `POST /api/world/embodiments/intentions` — submit external embodiment intention (`ExternalIntention`)
  - `POST /api/world/embodiments/parenting-consent` — update parenting consent (`SetParentingConsent`)
  - `POST /api/world/timed-actions` — submit external timed action (`ExternalTimedAction`)
  - `POST /api/world/society` — submit external society action (`ExternalSocietyAction`)
  - `POST /api/world/social` — submit external social lifecycle action (`ExternalSocialLifecycle`)
  - `POST /api/world/reconcile` — reconcile gateway ledger (`ReconcileGatewayLedger`)
  - `POST /api/world/estates/settle` — settle deceased estate (`SettleDeceasedEstate`)
