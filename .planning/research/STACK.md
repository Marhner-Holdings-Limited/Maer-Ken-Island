# Stack Research

**Domain:** Deterministic hybrid living-world simulation, authenticated agent gateway, MCP/REST SDK, and Bevy/ESM viewers (subsequent milestone on existing Rust `1.97.0` workspace)
**Researched:** 2026-12-02
**Confidence:** HIGH

## Recommended Stack

The core simulation stack (`mk_core`, `mk_engine`, `mk_island`, `mk_interventions`, `bincode` `1.3`, `flate2` `1`, `aes-gcm` `0.10`, `rand_chacha` `0.3`, `rayon` `1`) is already established and validated. This research covers only the stack additions, consolidations, and hardening patterns required to deliver Gates 1–9 and remaining Phase 4b/5 work.

### Core Technologies

| Technology | Version | Purpose | Why Recommended |
|------------|---------|---------|-----------------|
| Rust + Cargo workspace | `1.97.0` (pinned in `rust-toolchain.toml`, resolver `2`) | Unified simulation, gateway, and CLI binaries | Keeps `mk_engine::regional`, `mk_civilisation`, and `apps/island` in one strongly typed, deterministic binary surface with zero FFI overhead. |
| `warp` + `tokio` | `0.4` / `1.0` (`full` in `apps/island`, `current_thread` in `maer-gateway`) | HTTP API & static ESM dashboard serving | Already powers both `apps/island` and `maer-gateway`; consolidating onto `apps/island`'s `warp` router avoids introducing a second web framework (`axum`/`actix-web`) mid-milestone. |
| `rusqlite` (`bundled`) | `0.41` | Transactional command journal, credential store, and human/telemetry persistence | Already used by both `mk_engine` and `mk_civilisation::Store`; supports single-writer ACID transactions, schema migrations, and offline backup without external DB ops. |
| `mk_island_api` (`serde` + `serde_json`) | `1.0` (`float_roundtrip`) | Single canonical wire schema | Shared across `apps/island`, `mk_island_client`, `apps/island_ui`, and ESM projections; prevents schema drift between backend, desktop, and web clients. |
| `blake3` | `1.5` | State digests, terrain `ETag`s, and bearer token hashing | Already in workspace; provides fast deterministic hashing for replay equivalence (Gate 6) and constant-time-verified credential digests (Gate 8). |
| Python `3` + `mcp` (`FastMCP`) | Python `>=3.10` / `mcp==1.30.0` | External AI REST SDK (`maer_world.py`) & stdio MCP adapter (`maer_mcp.py`) | Zero-dependency `urllib` core client enforces HTTPS, disables redirects/proxies, and caps payloads; `FastMCP` provides standard `ToolAnnotations` for external AI clients. |
| `bevy` + `bevy_egui` | `0.19` / `0.42` (`default-features = false`) | 3D desktop client & inspector panels (`apps/island_ui`) | Existing desktop renderer; `bevy_egui` (`render`, `default_fonts`) already renders side panels without pulling audio/gamepad/KTX2 dependencies. |
| Vanilla JavaScript (ESM) | ES2022+ (tested on Node `22`) | Web dashboard, Human Creator, and public read-only viewer (`apps/island/static/`) | Zero-bundler architecture embedded/exported directly by `apps/island`, verified via `node --check` and `node --test` in CI. |

### Supporting Libraries & Patterns

| Library / Pattern | Version | Purpose | When to Use |
|-------------------|---------|---------|-------------|
| Reverse-proxy TLS (`caddy` or `nginx`) | OS / container edge | HTTPS termination & connection-level DDoS protection | Required before Gate 8 public portal exposure; `sdk/python/maer_world.py` already rejects non-loopback `http://` origins. |
| In-process token-bucket rate limiter | In-crate (`tokio::sync::Mutex` / `Instant`) or `governor` `0.8` | Per-token and per-IP request throttling (`429` + `Retry-After`) | Gate 8 public portal & `POST /v1/actions` abuse control; an in-crate token bucket keeps `cargo-audit` surface minimal while enforcing per-agent action cadences. |
| `ureq` | `2` (`json`, `gzip`) | Blocking HTTP client (`mk_island_client`, `computer_bridge`) | Used by `apps/island_ui` and opt-in `services/computer-service`; keep `computer_bridge` `#[serde(skip)]` so replay never performs network I/O. |
| `rand` (`OsRng`) | `0.8` | Cryptographic token generation for onboarding & rotation | Gate 8 credential provisioning, rotation, and revocation in `Store` (never use `OsRng` inside deterministic simulation ticks). |
| `tempfile` | `3` | Atomic snapshot/backup testing & crash-recovery harnesses | Gates 6 & 9: test temp-file write + rename atomicity, snapshot migration, and SQLite backup/restore round-trips. |
| Python `unittest` | Stdlib | SDK, MCP tool, and upstream-sync regression tests | Matches `scripts/tests/` CI pattern (`python3 -m unittest discover`) without adding `pytest` or external test runners. |

### Development & Benchmarking Tools

| Tool | Purpose | Notes |
|------|---------|-------|
| `apps/island/src/bin/island_bench.rs` | Repeatable regional performance & memory baseline | Measures bootstrap, stepping, subsystem split, snapshot save/load hash equivalence, human-folder sync, `rayon` thread scaling (`--compare-threads`), and Linux `VmHWM` peak RSS (`--json`). |
| `cargo-audit` + `.cargo/audit.toml` | Supply-chain vulnerability scanning | Runs in CI (`0.22.2`); any new crate for rate limiting or auth must pass cleanly without widening `audit.toml` ignores. |
| `xvfb` + `xdotool` + `imagemagick` + `mesa-vulkan-drivers` | Headless Bevy render & input smoke harness | Already wired in `.github/workflows/ci.yml` (`scripts/render-smoke.sh`, `scripts/interaction-smoke.sh`) for Gate 7 desktop inspector verification. |

## Installation & Build Hygiene

```bash
# Routine workspace checks (excludes Bevy desktop crate per workspace constraints)
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 \
  cargo test --workspace --exclude island_ui

# Deterministic week/year & slow multi-generational acceptance tests
cargo test --release -p mk_engine --test island_life_acceptance -- --ignored
cargo test --workspace --exclude island_ui --release -- --ignored slow_

# Python MCP server dependencies (isolated venv recommended)
pip install -r sdk/python/requirements-mcp.txt

# Web ESM syntax & regression checks (Node 22 in CI)
node --check apps/island/static/*.js apps/island/static/*.mjs
node --test apps/island/tests/*.test.mjs
```

## Alternatives Considered

| Recommended | Alternative | When to Use Alternative |
|-------------|-------------|-------------------------|
| Reconcile `mk_civilisation` `Store` + `warp` routes into `apps/island` + `mk_engine::regional` | Keep `maer-gateway` as a separate daemon talking to `apps/island` over HTTP | Only if process isolation between public HTTP and simulation loop is required later; a separate daemon currently risks split ledgers and dual-writer races. |
| In-crate token-bucket rate limiter on `warp` filters | `governor` crate (`0.8`) or external API gateway (Envoy/Kong) | Use `governor` if complex GCRA burst/sustained quotas are needed across many routes; use Envoy/Kong only if horizontally scaling stateless frontends. |
| Vanilla ESM + `node --test` for web dashboard & public viewer | React/TypeScript + Vite bundler | Only if the web UI grows complex client-side routing/state; currently adds an npm build pipeline and supply-chain surface to `apps/island` with no runtime benefit. |
| `rusqlite` `0.41` (`bundled`) single-writer SQLite | PostgreSQL (`sqlx` / `tokio-postgres`) | Only if multi-node concurrent writers are introduced post-milestone; single-node deterministic simulation serializes commands cleanly through SQLite. |

## What NOT to Use

| Avoid | Why | Use Instead |
|-------|-----|-------------|
| Linking `bevy` into `apps/island` | Breaks headless server builds and fails CI's `cargo tree -p island` check. | Keep `mk_island_api` + `mk_island_client` as the strict boundary between `apps/island` and `apps/island_ui`. |
| Enabling Bevy `ktx2`, `tonemapping_luts`, `bevy_audio`, or `bevy_gilrs` | Pulls in `ruzstd` `0.8` (`RUSTSEC-2026-0344` decompression bomb) and OS `alsa`/`libudev` C dependencies. | Keep `default-features = false` in `apps/island_ui/Cargo.toml` with the existing minimal feature list. |
| Separate economic/physical state in `mk_civilisation` | Creates double-counting, synthetic stock, and conservation violations (Gate 4). | Route all movement, harvesting, jobs, property, and money through `mk_engine::regional` and `IslandScheduler`. |
| Live LLM/HTTP calls during deterministic replay or `WorldState` serialization | Breaks `WEEK_DIGEST`, `blake3` replay hash equivalence, and offline reproducibility (Gate 6). | Record validated `IslandCommand` intentions with `command_id` and tick ordering; keep `computer_bridge` `#[serde(skip)]`. |
| Exposing `services/computer-service` or `.secret_storage_key` on public binds | Leaks OAuth/contact credentials and host capabilities. | Keep `computer-service` private/opt-in on `127.0.0.1:8002` (`COMPUTER_ACTIONS_ENABLED=1` only for owner-authorized local runs). |

## Stack Patterns by Variant

**If running closed alpha (Gate 7):**
- Bind `apps/island` and/or reconciled gateway to loopback (`127.0.0.1`), authenticate agents via per-citizen bearer tokens from `MAER_TOKEN_FILE`, and run external AI clients over `sdk/python/maer_mcp.py` (`stdio`) or `maer_world.Client`.

**If exposing the hardened public portal (Gate 8):**
- Terminate TLS at a reverse proxy (`https://`), require `ISLAND_CONTROL_TOKEN` and `ISLAND_READ_TOKEN` (or scoped per-agent tokens) on non-loopback binds, enable rate limiting (`429`) and read-only public projections, and keep `services/computer-service` disabled or isolated.

**If running multi-generational benchmarks & capacity validation (Gate 9):**
- Run `cargo run --release -p island --bin island_bench -- --ticks <N> --people <M> --tmp <disk_dir> --json` on real disk (never RAM-backed `/tmp`) to measure step latency, snapshot round-trip hash equivalence, and `VmHWM`.

## Version Compatibility

| Package A | Compatible With | Notes |
|-----------|-----------------|-------|
| `bevy` `0.19` | `bevy_egui` `0.42` | Requires `default-features = false` + `features = ["render", "default_fonts"]` on `bevy_egui` to render text without clipboard/browser deps. |
| `warp` `0.4` | `tokio` `1.0` | `apps/island` uses `tokio` `full`; `maer-gateway` uses `current_thread`. Reconciled server should standardize on `apps/island`'s runtime. |
| `rusqlite` `0.41` (`bundled`) | `Cargo.toml` Rust `1.97.0` | Compiles bundled SQLite from source; no system `libsqlite3-dev` required. |
| `mcp` `1.30.0` | `sdk/python/maer_world.py` | Python `>=3.10` required by `FastMCP` type annotations and `asyncio.to_thread`. |

## Sources

- `Cargo.toml`, `apps/island/Cargo.toml`, `apps/island_ui/Cargo.toml`, `crates/mk_civilisation/Cargo.toml`, `crates/mk_engine/Cargo.toml` — verified exact crate versions, feature flags, and Rust `1.97.0` workspace layout (HIGH confidence).
- `sdk/python/requirements-mcp.txt`, `sdk/python/maer_world.py`, `sdk/python/maer_mcp.py` — verified `mcp==1.30.0` and zero-dependency `urllib` security constraints (HIGH confidence).
- `apps/island/src/serve/auth.rs`, `apps/island/src/bin/island_bench.rs`, `crates/mk_civilisation/src/bin/maer-gateway.rs` — verified existing auth, rate/size limits, and benchmarking primitives (HIGH confidence).
- `docs/agent-world/HYBRID_CIVILISATION.md`, `docs/agent-world/ROADMAP.md`, `.planning/codebase/STACK.md`, `.planning/codebase/INTEGRATIONS.md` — verified architectural constraints and CI gates (HIGH confidence).

---
*Stack research for: Maer-Ken World Hybrid Living Civilisation*
*Researched: 2026-12-02*
