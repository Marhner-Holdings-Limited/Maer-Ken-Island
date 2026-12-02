# External Integrations

**Analysis Date:** 2026-12-02

## APIs & External Services

**Email (Gmail API):**
- Google Gmail API v1 - Allows designated autonomous agents (`Gem-D`, `Gem-K`) to send plain-text emails to allowlisted contacts and read live inbox unread counts (`services/computer-service/src/GmailService.js`).
  - SDK/Client: `googleapis` (`^176.0.0`) in `services/computer-service/package.json`.
  - Auth: Per-agent Google OAuth2 client ID, client secret, and refresh token (`GEM_D_CLIENT_ID`, `GEM_D_CLIENT_SECRET`, `GEM_D_REFRESH_TOKEN`, `GEM_K_*`) with `gmail.send` and `gmail.labels` scopes.
  - Guardrails: `crates/mk_engine/src/humans/computer_bridge.rs` only passes short contact identifiers (`KNOWN_CONTACTS`: `["dylan", "kirsty"]`), while `services/computer-service/src/config.js` resolves `CONTACT_<ID>` env vars to real email addresses; CR/LF header injection is rejected.

**Web Search:**
- DuckDuckGo Instant Answer API (`https://api.duckduckgo.com/`) - Provides web search results (`ActionKind::WebSearch`) for simulated humans via `services/computer-service/src/WebSearchService.js`.
  - Integration method: Native Node `fetch` with a 5,000 ms `AbortSignal.timeout`.
  - Auth: None (public Instant Answer JSON endpoint, `no_html=1`, `skip_disambig=1`).
  - Behavior: Returns up to 5 results and a heuristic satisfaction score (`0.0`, `0.5`, or `1.0`).

**Internal Service Bridge (`computer-service`):**
- `crates/mk_engine/src/humans/computer_bridge.rs` (`HttpComputerBridge`) communicates over HTTP (`ureq`) with `services/computer-service` (`POST /api/computer/:agentId/search`, `POST /api/computer/:agentId/email`, `GET /api/computer/:agentId/state`, `GET /api/health`).
  - Opt-in only: Active solely when `COMPUTER_ACTIONS_ENABLED=1` during `serve` (`WorldState::computer_bridge` is `#[serde(skip)]` so replay/audit/verify paths remain deterministic and offline).
  - Auth: Optional `Authorization: Bearer <token>` via `COMPUTER_SERVICE_TOKEN` (validated with `timingSafeEqual` in `services/computer-service/src/app.js`).

**External AI Agent Gateway & SDK:**
- `crates/mk_civilisation/src/bin/maer-gateway.rs` - Loopback-oriented closed-alpha HTTP gateway (`warp`) exposing `/health`, `/v1/map/terrain` (with `ETag` / `If-None-Match`), `/v1/map/cell`, `/v1/me`, and `/v1/actions` (8,192-byte JSON body limit, idempotent `command_id`).
- `sdk/python/maer_world.py` - Zero-dependency Python `urllib` client enforcing HTTPS (or numeric loopback HTTP), disabling redirects and proxies, and capping responses at 8 MiB.
- `sdk/python/maer_mcp.py` - `FastMCP` stdio MCP server exposing `maer_me` and `maer_action` tools backed by `maer_world.Client`.

## Data Storage

**Databases:**
- SQLite (via `rusqlite` `0.41` bundled) - Used in `crates/mk_civilisation/src/store.rs` as a transactional command journal (`commands`, `terrain_binding`, `ledger_reconciliations`, credentials, and world state replay) and in `crates/mk_engine` for human/telemetry persistence.
- Binary / JSON Snapshots & Reference Packs:
  - Island snapshots (`latest.mks`) saved atomically via temp-file write + rename (`deploy/island.service`) with `flate2` compression and `bincode`/`serde_json` encoding.
  - Static JSON fixtures in `fixtures/island/` (`default_scenario.json`, `canon.json`) and `fixtures/reference/` (climate, ecology, geology, humans, hydrology, industry, labour), plus `fixtures/human/` (`body_gem_*.json`, `core_systems_gem_*.json`, `gem_*_gemini_identity.json`).

**File Storage:**
- Local filesystem only (`/var/lib/island/people`, `/var/lib/island/snapshots`, `/var/lib/island/commands.jsonl` in `deploy/island.service` and `deploy/Dockerfile`). No cloud object storage (S3/GCS) is used.
- Encrypted human records: `crates/mk_engine/src/io/encryption.rs` encrypts/decrypts human data at rest using AES-256-GCM (`aes-gcm`) with a 32-byte key from `MK_STORAGE_KEY` or an auto-generated `.secret_storage_key` file.

**Caching:**
- In-memory gzipped terrain cache in `apps/island` (5.8 MB terrain grid deflated once via `flate2`).
- Deep-time spin-up disk cache in `target/spinup-cache` (`MK_SPINUP_CACHE` in `.cargo/config.toml`) for fast test runs.
- HTTP `ETag` (`blake3` terrain digest) and `Cache-Control` headers on `maer-gateway` `/v1/map/terrain`.

## Authentication & Identity

**Island Backend (`apps/island/src/serve/auth.rs`):**
- `ControlAuth` (`ISLAND_CONTROL_TOKEN`): Protects write/mutation endpoints. Accepts `Authorization: Bearer <token>` (constant-time byte comparison). Without a token, writes are permitted only on loopback binds (`LoopbackOnly`) and refused on non-loopback binds (`Disabled`).
- `ReadAuth` (`ISLAND_READ_TOKEN`): Protects read endpoints. Defaults to `Open` when unset; when set, requires `Authorization: Bearer <token>` (matching either `ISLAND_READ_TOKEN` or `ISLAND_CONTROL_TOKEN`).

**Agent Gateway (`crates/mk_civilisation/src/bin/maer-gateway.rs`):**
- Per-agent bearer tokens provisioned, rotated, and revoked via local operator CLI subcommands (`provision`, `rotate`, `revoke`), never via public HTTP endpoints.
- `sdk/python/maer_mcp.py` reads the agent token from `MAER_TOKEN_FILE` and targets `MAER_GATEWAY_ORIGIN`.

**Computer Service (`services/computer-service/src/app.js`):**
- `COMPUTER_SERVICE_TOKEN` bearer auth on `/api/computer/*` (`/api/health` is unauthenticated).

## Monitoring & Observability

**Error Tracking:**
- None (no Sentry or external crash reporting SDK).

**Analytics:**
- None.

**Logs & Health:**
- `tracing` / `tracing-subscriber` (`env-filter`) in Rust crates and stdout access logging in `apps/island/src/serve/server.rs` (toggled via `ISLAND_ACCESS_LOG=off`).
- `console.error` in `services/computer-service/src/routes/computer.js`.
- Health endpoints: `GET /api/health` on `apps/island` (used by `deploy/Dockerfile` `HEALTHCHECK`) and `services/computer-service`; `GET /health` on `maer-gateway`.

## CI/CD & Deployment

**Hosting:**
- Self-hosted Docker container (`deploy/Dockerfile`, `island` backend only on port `8080`) or Linux `systemd` unit (`deploy/island.service`).
- Static web dashboard export via `island export --to dist/web` (`deploy/build-release.sh`) generating `config.js` with `window.ISLAND_BACKEND`.

**CI Pipeline:**
- GitHub Actions (`.github/workflows/ci.yml`):
  - `check`: `cargo fmt --all -- --check`, `cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings`, `cargo test --workspace --exclude island_ui`.
  - `desktop`: `cargo clippy/build/test -p island_ui --locked`, `bevy_image/ktx2` check, headless Xvfb render/interaction smoke tests (`scripts/render-smoke.sh`, `scripts/interaction-smoke.sh`), FPS measurement, artifact upload (`island-ui-frame`), and `cargo tree -p island` Bevy-exclusion check.
  - `computer-service`: `npm ci && npm test` on Node `22`.
  - `web`: `node --check` on `apps/island/static/*.js` and `.mjs`, plus `node --test` regressions.
  - `scripts`: `python3 -m unittest discover -s scripts/tests -v`.
  - `audit`: `cargo-audit audit` (with `.cargo/audit.toml`) and `npm audit` (runs on PRs, `main` pushes, and nightly schedule).
  - `installed`: Builds `dist/` via `deploy/build-release.sh` and verifies `island serve` starts outside the repo tree.
  - `reference-acceptance` (PRs) and `slow` (nightly 03:17 UTC): `cargo test --workspace --release -- --ignored slow_` / week+year reference packs.

## Environment Configuration

**Development:**
- `MK_SPINUP_CACHE=target/spinup-cache` (`.cargo/config.toml`).
- `services/computer-service/.env` (gitignored, copied from `services/computer-service/.env.example`): `PORT`, `HOST`, `COMPUTER_SERVICE_TOKEN`, `GEM_D_*`, `GEM_K_*`, `CONTACT_DYLAN`, `CONTACT_KIRSTY`.
- `apps/island` generates `.secret_storage_key` on first run if `MK_STORAGE_KEY` is unset.

**Production:**
- `/etc/island/island.env` (mode `0600`, template at `deploy/island.env`): `ISLAND_BIND`, `ISLAND_CONTROL_TOKEN`, `ISLAND_READ_TOKEN`, `ISLAND_ACCESS_LOG`, `MK_STORAGE_KEY`, `COMPUTER_ACTIONS_ENABLED`, `COMPUTER_SERVICE_URL`, `COMPUTER_SERVICE_TOKEN`.
- `ISLAND_REFERENCE_DIR=/usr/local/share/island/fixtures/reference` set in `deploy/Dockerfile` and `deploy/island.service`.

## Webhooks & Callbacks

**Incoming:**
- None.

**Outgoing:**
- None (all external calls are synchronous/request-response HTTP calls from `computer-bridge` -> `computer-service` -> Gmail/DuckDuckGo, or inbound client requests to `apps/island` / `maer-gateway`).

---

*Integration audit: 2026-12-02*
