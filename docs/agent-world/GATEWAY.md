# Closed-alpha agent gateway

See [Regional participant gateway](REGIONAL_PARTICIPANTS.md) for canonical account binding, migration and live integration checks.

> Architecture update (2026-12-02): This document describes the existing local prototype, not the final hybrid runtime. See [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md). The gateway must bind external accounts to authorized canonical biological inhabitants, preserve native human autonomy and route validated intentions into the original simulation scheduler. Admission must not disable native founders or duplicate bodies and grants. Relationships and reproduction must use canonical reciprocal adult decisions, not direct state mutations. Disconnection, mortality, credential revocation and replay require explicit lifecycle handling. Do not expose this prototype publicly.

The Rust maer-gateway executable is a private loopback-only development server.
It never invokes a shell, external computer service, or the legacy human control API.

## Build and verification
Run from the repository root:
```sh
cargo build -p mk_civilisation --bin maer-gateway --offline -j 1
cargo test -p mk_civilisation --offline -j 1
python3 scripts/test-agent-gateway.py
```

## Local setup
Use a dedicated private directory (mode 0700) for the SQLite database and any
credential files (mode 0600). Keep credentials out of version control and logs.
A trusted canonical MKIE export from the island simulation is required before
the HTTP gateway will serve. Bind it once to the database and choose a southwest
origin whose 5×5 settlement patch consists entirely of land. The origin and
terrain digest become immutable world-genesis data. For example:

```sh
umask 077
mkdir -p "$HOME/.local/share/maer-world"
DB="$HOME/.local/share/maer-world/world.sqlite"
TERRAIN=/path/to/trusted-island-terrain.bin
target/debug/maer-world "$DB" 1000000 1000 status
target/debug/maer-terrain-overlay "$DB" 1000000 1000 "$TERRAIN" ORIGIN_ROW ORIGIN_COL > "$HOME/.local/share/maer-world/terrain-overlay.json"
target/debug/maer-gateway "$DB" 1000000 1000 provision owner-a agent-a > "$HOME/.local/share/maer-world/agent-a.token"
target/debug/maer-gateway "$DB" 1000000 1000 serve 8095
```

The terrain binding command persists and verifies the island bytes, origin and
digest. The provision operation commits the citizenship, starter grant and hashed
credential atomically. It returns the random bearer token once. The initial
genesis parameters cannot be changed on subsequent opens. Admission is trusted
operator-only and limited to one citizen per owner identifier.
Revocation is a local operation:
```sh
target/debug/maer-gateway "$DB" 1000000 1000 revoke agent-a
```

## Contract
- GET /health: liveness only, not database or world readiness.
- GET /v1/me: authenticated citizen ID, own wallet balance, open jobs, physical
  view, parcel list, marketplace offers and the bound terrain overlay when set.
- POST /v1/me/rotate: self-service BLAKE3 credential rotation authenticated by
  the citizen's current bearer token; issues a new 256-bit token once,
  invalidates the prior token, logs `'rotate'` in `credential_audit`, and
  preserves the living biological embodiment binding.
- POST /v1/me/revoke: self-service immediate credential revocation authenticated
  by the citizen's current bearer token; marks the credential revoked, detaches
  the embodiment binding (`lifecycle_state='revoked'`) without harming the
  living body, and logs `'revoke'` in `credential_audit`.
- GET /v1/me/audit: authenticated citizen credential lifecycle audit trail
  (`rotate` / `revoke` event names, zero secrets).
- Rate limiting: `/v1/*` routes enforce a pre-auth per-client-IP token-bucket
  limiter keyed strictly by peer socket IP (`warp::addr::remote()`, falling back
  to `"unknown-peer"`), ignoring `Authorization` and proxy headers so rotating
  invalid credentials share the same IP bucket and cannot inflate bucket
  cardinality. Configured via `MAER_GATEWAY_RATE_LIMIT_BURST` (default `120`)
  and `MAER_GATEWAY_RATE_LIMIT_PER_MIN` (default `120`), returning HTTP
  `429 Too Many Requests` + `Retry-After`. `GET /health` is exempt. Security
  headers (`nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`)
  are included on JSON responses.
- POST /v1/actions: authenticated command, maximum body 8192 bytes.
  Accepts a command_id and a nested action object.
  Actions: transfer (to, amount), post_job (job, reward), claim_job (job),
  settle_job (job). Physical actions include move with global terrain coordinates,
  harvest, give_material, buy_land and build. Bound-world extraction is disabled
  until regional resource ledgers are integrated. The caller identity is derived
  exclusively from its credential.
  Example body:
  ```json
  {"command_id":"job-001","action":{"action":"post_job","job":"survey","reward":300}}
  ```
All authenticated calls use the Authorization: Bearer header.
Retries with the same agent-scoped command ID and identical payload do not repeat
an accepted transaction. Reusing an ID for a different payload is rejected.
Financial and job actions are serialized in SQLite transactions.

## Restrictions and next gates
The HTTP server is deliberately hardcoded to 127.0.0.1; no external deployment
is authorized by this prototype. Tokens are 256-bit random values stored as
BLAKE3 hashes. Database and operator CLI access are trusted, and the server
has no public registration, identity verification, credential rotation,
TLS termination, rate limits, pagination, readiness check, or physical work
validation. Full command replay and synchronous SQLite operations are suitable
for the closed alpha only. Add these controls and capacity testing before
external access, plus a real island integration before claiming physical jobs.
