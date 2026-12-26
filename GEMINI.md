<!-- GSD:project-start source:PROJECT.md -->
## Project

**Maer-Ken World**

Maer-Ken World is a deterministic, physically realistic Earth-like island simulation (`268,000 km²` Marr'Kena island on a 36-hour-day, 288-day-year planet with real geophysics, climate, weather, ocean, hydrology, ecology, 200,000 trees, industry, and society) where autonomous simulated humans (including founders Gem-D and Gem-K) and externally controlled AI agents coexist embodied in human-like biological bodies—living, working, trading, building, forming relationships and families, and evolving across generations together. Built first for the owner and invited external AI clients in a closed alpha, it progresses to a hardened public multi-agent world and spectator portal.

**Core Value:** Native autonomous simulated humans and external AI-embodied inhabitants live, work, form families, and evolve across generations in one single authoritative, deterministic, physically realistic world—with zero parallel ledgers, zero invented stock, and intact biological and autonomy rules.

### Constraints

- **Human model:** Changes to human biology/behaviour are made here and logged in `UPSTREAM.md`; nothing is sent to or synced from `dylmarriner/Maer-Ken` (owner, 2026-12-26); planetary topology pin (`e4ece246…73e2`) must not move due to island work.
- **Determinism & Conservation:** `WEEK_DIGEST` (`028ae548…9d04b`) pins an audited week; carbon, oxygen, water, methane, and double-entry money ledgers must close every step; replay never calls live models.
- **Realism Standard:** Every empirical parameter cites a reference pack in `fixtures/reference/`; simplifications are recorded in `docs/island/DEVIATIONS.md`; no invented stock, free regeneration, or instant work.
- **Presentation & Build Hygiene:** `apps/island` must never link `bevy`; `apps/island_ui` must keep `ktx2`, `tonemapping_luts`, `bevy_audio`, and `bevy_gilrs` disabled (`RUSTSEC-2026-0344`); use `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` and `--exclude island_ui` for routine checks.
- **Security & Privacy:** Credentials excluded from snapshots, replay logs, and projections; `services/computer-service` remains private/opt-in; non-loopback binds require `ISLAND_CONTROL_TOKEN`/`ISLAND_READ_TOKEN`.
<!-- GSD:project-end -->

<!-- GSD:stack-start source:codebase/STACK.md -->
## Technology Stack

## Languages
- Rust (Edition 2021, pinned toolchain `1.97.0` in `rust-toolchain.toml`, `mk_core` MSRV `1.75`) - Core simulation engine (`crates/mk_core`, `crates/mk_engine`, `crates/mk_island`, `crates/mk_interventions`), wire schema/client (`crates/mk_island_api`, `crates/mk_island_client`), closed-alpha agent gateway (`crates/mk_civilisation`), HTTP backend/CLI (`apps/island`), headless renderer (`apps/island_preview`), and 3D desktop client (`apps/island_ui`).
- JavaScript (ES Modules, Node.js `>=18.17`, CI runs Node `22`) - Web dashboard UI (`apps/island/static/*.js`, `apps/island/static/*.mjs`) and external computer-access bridge (`services/computer-service/src/*.js`).
- Python 3 - External agent REST client and MCP stdio adapter (`sdk/python/maer_world.py`, `sdk/python/maer_mcp.py`), plus upstream sync/smoke scripts (`scripts/sync_maerken_upstream.py`, `scripts/tests/*.py`).
- HTML5 / CSS3 - Static web dashboard pages embedded/served by `apps/island` (`apps/island/static/*.html`, `apps/island/static/style.css`).
- POSIX Shell (`sh`) - Release packaging and smoke test scripts (`deploy/build-release.sh`, `scripts/render-smoke.sh`, `scripts/interaction-smoke.sh`).
## Runtime
- Rust `1.97.0` native binaries (`island`, `island_humans`, `island_bench`, `island-ui`, `island_preview`, `maer-gateway`) via `rust-toolchain.toml`.
- Node.js `>=18.17` (tested on Node `22` in `.github/workflows/ci.yml`) for `services/computer-service` and web module syntax/regression tests.
- Python 3 (standard library for `sdk/python/maer_world.py`; `mcp==1.30.0` for `sdk/python/maer_mcp.py`).
- Browser (vanilla ES modules, no bundler) for the `apps/island` web dashboard.
- Cargo (workspace resolver `2` in `Cargo.toml`) - Rust workspace of 10 member crates (`crates/*`, `apps/*`).
- npm - `services/computer-service/package.json`.
- pip (`sdk/python/requirements-mcp.txt`) - `mcp==1.30.0` for the Python MCP server.
## Frameworks
- `tokio` `1.0` (`features = ["full"]`) and `warp` `0.4` (`features = ["server"]`) - Async HTTP servers for `apps/island` and `crates/mk_civilisation` (`maer-gateway`).
- `bevy` `0.19` (`default-features = false`, minimal X11/PBR/glTF/gizmos features) and `bevy_egui` `0.42` (`default-features = false`, `render` + `default_fonts`) - 3D desktop client in `apps/island_ui`.
- `express` `^4.21.0` - HTTP service framework for `services/computer-service`.
- `mcp` (`mcp.server.fastmcp.FastMCP`, `mcp==1.30.0`) - Stdio MCP adapter in `sdk/python/maer_mcp.py`.
- Rust built-in `cargo test` (`tempfile` `3`, `warp` `test` feature) - Unit, integration, and `#[ignore]` slow reference-pack tests (`crates/mk_engine/tests/`, `apps/island/`, `apps/island_ui/`).
- Node.js built-in test runner (`node --test`) and `node --check` - Used for `services/computer-service/test/service.test.js`, `apps/island/tests/*.test.mjs`, and `scripts/tests/*.test.mjs`.
- Python `unittest` (`python3 -m unittest discover -s scripts/tests -v`) - Upstream sync and repository script tests.
- Headless X11 smoke harness (`xvfb`, `xdotool`, `imagemagick`, `mesa-vulkan-drivers`) - Automated render and input verification for `island-ui` in `.github/workflows/ci.yml`.
- `rustfmt` and `clippy` (pinned in `rust-toolchain.toml`, enforced with `-D warnings` in CI).
- `cargo-audit` (`0.22.2` in CI, configured via `.cargo/audit.toml`).
- `deploy/build-release.sh` and `deploy/Dockerfile` (`rust:1.97.0-bookworm` multi-stage build onto `debian:bookworm-20261005-slim`).
## Key Dependencies
- `serde` `1.0` (`derive`, `rc`), `serde_json` `1.0` (`float_roundtrip`), `bincode` `1.3` - Deterministic JSON/binary serialization for world snapshots (`.mks`), wire API (`crates/mk_island_api`), and fixtures.
- `rusqlite` `0.41` (`bundled`) - Embedded SQLite persistence for human records/telemetry (`crates/mk_engine`) and the `crates/mk_civilisation` command journal (`store.rs`).
- `blake3` `1.5` - Cryptographic hashing for state digests, terrain verification (`maer-gateway.rs`), and determinism checks.
- `aes-gcm` `0.10` / `aead` `0.5` - AES-256-GCM encryption at rest for human records (`crates/mk_engine/src/io/encryption.rs`).
- `rand` `0.8` / `rand_chacha` `0.3` / `rand_core` `0.6` - Seeded deterministic PRNG streams (`mk_core`, `mk_engine`) and OS entropy (`OsRng` in `mk_civilisation`).
- `ureq` `2` (`json`, default `gzip`) - Blocking HTTP client used by `crates/mk_island_client` and `crates/mk_engine/src/humans/computer_bridge.rs`.
- `flate2` `1` - Gzip compression for 5.8 MB terrain grids and island snapshots (`apps/island`, `crates/mk_engine`).
- `rayon` `1` - Data-parallelism in `crates/mk_engine` and `apps/island` (`island_bench`).
- `googleapis` `^176.0.0` and `dotenv` `^16.4.5` - Gmail API client and `.env` loader in `services/computer-service`.
- `tracing` `0.1` / `tracing-subscriber` `0.3`, `chrono` `0.4`, `uuid` `1.0`, `thiserror` `1.0`, `png` `0.17` - Logging, timekeeping, identifiers, error types, and headless map image export (`apps/island_preview`).
## Configuration
- Workspace Cargo env in `.cargo/config.toml` sets `MK_SPINUP_CACHE = "target/spinup-cache"` to share deep-time island spin-up caches across test binaries.
- Backend (`apps/island`) configured via CLI flags and environment variables: `ISLAND_BIND`, `ISLAND_CONTROL_TOKEN`, `ISLAND_READ_TOKEN`, `ISLAND_ACCESS_LOG`, `ISLAND_REFERENCE_DIR`, `MK_STORAGE_KEY`, `COMPUTER_ACTIONS_ENABLED`, `COMPUTER_SERVICE_URL`, `COMPUTER_SERVICE_TOKEN` (documented in `deploy/island.env`).
- `services/computer-service` configured via `.env` (template at `services/computer-service/.env.example`): `PORT`, `HOST`, `COMPUTER_SERVICE_TOKEN`, `GEM_D_*`, `GEM_K_*`, `CONTACT_*`.
- `sdk/python/maer_mcp.py` configured via `MAER_GATEWAY_ORIGIN` and `MAER_TOKEN_FILE`.
- `Cargo.toml` defines `[profile.release]` (`opt-level = 3`, `lto = true`, `codegen-units = 1`, `panic = "abort"`), `[profile.bench]` (`lto = false`, `codegen-units = 16`), and per-package `opt-level = 2` overrides in `[profile.dev.package.*]` for `mk_core`, `mk_engine`, `mk_island`, and serialization/compression crates.
- `apps/island_ui/Cargo.toml` explicitly disables Bevy `default-features`, `alsa`, `libudev`, `ktx2`, and `tonemapping_luts` (avoiding `ruzstd` 0.8 `RUSTSEC-2026-0344`, ignored in `.cargo/audit.toml`).
- Workspace lints in `Cargo.toml` allow `non_kebab_case_bins`, `missing_lints_inheritance`, and `unused_dependencies`.
## Platform Requirements
- Linux/POSIX environment with Rust `1.97.0` (`rustfmt`, `clippy`).
- Running `island-ui` headlessly requires X11/Vulkan (`xvfb`, `mesa-vulkan-drivers`, `libxkbcommon-x11-0`, `xdotool`, `imagemagick` as in `.github/workflows/ci.yml`); building `island` or `island_ui` requires no system C dev packages for audio/gamepads (`alsa`/`libudev` disabled).
- Node.js `>=18.17` (CI uses `22`) for `services/computer-service` and dashboard tests; Python 3 for `sdk/python` and `scripts/tests`.
- Backend (`apps/island`): Linux container (`deploy/Dockerfile` on `debian:bookworm-20261005-slim`, exposing port `8080`, volume `/var/lib/island`) or `systemd` service (`deploy/island.service`, `MemoryMax=2G`, `TimeoutStopSec=300`).
- Ships with `fixtures/island/` and `fixtures/reference/` (located via `ISLAND_REFERENCE_DIR`).
- `services/computer-service`: Optional standalone Node.js `>=18.17` process bound to `127.0.0.1:8002` by default.
<!-- GSD:stack-end -->

<!-- GSD:conventions-start source:CONVENTIONS.md -->
## Conventions

## Naming Patterns
- Rust modules and integration tests use `snake_case.rs` (e.g., `crates/mk_engine/src/io/encryption.rs`, `crates/mk_engine/tests/island_life_acceptance.rs`, `apps/island/src/serve/projection.rs`).
- Multi-file Rust modules use `mod.rs` inside a `snake_case` directory (e.g., `crates/mk_core/src/flux/mod.rs`, `apps/island/src/serve/mod.rs`).
- Rust crates and apps use `mk_*` prefix for core/domain libraries (`mk_core`, `mk_engine`, `mk_interventions`, `mk_island`, `mk_civilisation`, `mk_island_api`, `mk_island_client`) and descriptive `snake_case` names for apps (`island`, `island_ui`, `island_preview`); binaries use either `snake_case` (`island_humans`, `island_bench`) or `kebab-case` (`island-ui`, `maer-gateway`).
- Web dashboard JS/ESM modules and tests use `kebab-case` (`apps/island/static/cell-details.mjs`, `apps/island/tests/backend-auth.test.mjs`) or `snake_case` (`scripts/tests/town_compat.test.mjs`).
- Node service (`services/computer-service/`) uses `PascalCase.js` for service classes (`src/GmailService.js`, `src/WebSearchService.js`) and `kebab-case` or `camelCase` for routes/tests (`src/routes/computer.js`, `test/service.test.js`).
- Python scripts and tests use `snake_case.py` for library/unittest modules (`scripts/sync_maerken_upstream.py`, `scripts/tests/test_sync_maerken_upstream.py`) and `kebab-case.py` for standalone integration scripts (`scripts/test-agent-gateway.py`).
- Rust functions and methods use `snake_case` (`build_spawned_human`, `step_climate_on`, `parse_storage_key`).
- Rust slow/deep test functions use mandatory prefixes `slow_` and `deep_` to match `libtest` substring filters (`slow_a_week_on_the_island_matches_the_reference_packs`, `deep_test_verification_horizon_1kyr_benchmark`).
- JavaScript functions use `camelCase` (`rememberToken`, `readIfAvailable`, `buildRawMessage`).
- Python functions use `snake_case` (`coastal_route`, `move_upstream_on`).
- Rust local variables use `snake_case`; constants and static items use `UPPER_SNAKE_CASE` (`WEEK_DIGEST`, `SPAWN_HUMAN_EPOCH`, `O2_PER_CARBON`).
- JavaScript variables use `camelCase` and module-level constants use `UPPER_SNAKE_CASE` (`TOKEN_ORIGIN_KEY`).
- Python variables use `snake_case` and module-level constants use `UPPER_SNAKE_CASE` (`ROOT`, `BIN`, `WORKFLOW`).
- Rust structs, enums, and traits use `PascalCase` (`EncryptionManager`, `IslandLife`, `VolcanismGeometry`, `GridTopology`).
- Rust enum variants use `PascalCase` (`EncryptionError::InvalidKey`, `Error::Insufficient`).
## Code Style
- **Rust:** `rustfmt` pinned via `rust-toolchain.toml` (`channel = "1.97.0"`, components `rustfmt`, `clippy`). Enforced in CI via `cargo fmt --all -- --check` in `.github/workflows/ci.yml`. No custom `rustfmt.toml` overrides default `rustfmt` style.
- **JavaScript / Python:** Standard 2-space indentation in JS (`apps/island/static/*.js`, `services/computer-service/`), 4-space indentation in Python (`scripts/`). No Prettier/Black config files at repo root.
- **Rust:** `clippy` enforced with `-D warnings` in CI (`cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings` and `cargo clippy -p island_ui --all-targets --locked -- -D warnings`).
- Workspace lints in `Cargo.toml` (`[workspace.lints.cargo]`): `non_kebab_case_bins = "allow"`, `missing_lints_inheritance = "allow"`, `unused_dependencies = "allow"`. Most crates inherit `[lints] workspace = true` (note: `crates/mk_civilisation/Cargo.toml` currently omits `[lints] workspace = true`).
- Safety-critical/boundary crates (`crates/mk_island_api/src/lib.rs`, `crates/mk_island_client/src/lib.rs`, `apps/island_ui/src/lib.rs`) enforce `#![forbid(unsafe_code)]`.
- **JavaScript:** Syntax-checked in CI (`node --check` on `apps/island/static/*.js` copied as `.mjs` and `apps/island/static/cell-details.mjs`, `apps/island/static/app.js`).
## Import Organization
- Group `use` statements cleanly; `rustfmt` normalizes ordering. Typically standard library (`std::*`), workspace/external crates (`mk_core::*`, `serde::*`, `tokio::*`), and crate-local modules (`crate::*` or `super::*`).
- Workspace dependencies are centralized in root `Cargo.toml` under `[workspace.dependencies]` and referenced with `<dep>.workspace = true` in crate manifests.
- `"type": "module"` in `services/computer-service/package.json` and `.mjs` extensions for ES module helpers/tests in `apps/island/`.
- Node built-in imports use the `node:` prefix (`import test from 'node:test'`, `import assert from 'node:assert/strict'`, `import { readFile } from 'node:fs/promises'`).
- Uses `from __future__ import annotations` in test modules (`scripts/tests/test_sync_maerken_upstream.py`), standard library imports grouped alphabetically, followed by local script imports (with `sys.path.insert` when importing from `scripts/`).
## Error Handling
- Domain and I/O errors return `Result<T, E>` using typed error enums rather than panicking in library/server code.
- `thiserror::Error` is used for structured error types in `crates/mk_engine` and `crates/mk_interventions` (e.g., `crates/mk_engine/src/regional/inventory.rs`, `crates/mk_engine/src/humans/computer_bridge.rs`, `crates/mk_engine/src/world_integration.rs`).
- Manual `std::fmt::Display` + `std::error::Error` + `From<std::io::Error>` implementations are also used where lightweight error enums are preferred (`crates/mk_engine/src/io/encryption.rs`).
- `crates/mk_civilisation/src/lib.rs` uses a compact domain `Error` enum (`Invalid`, `Duplicate`, `Unknown`, `Insufficient`, `Forbidden`, `State`) with checked arithmetic (`checked_mul`, `checked_add`) and `Result<_, Error>` returns.
- Persistence and storage operations validate inputs and fail closed rather than silently degrading (e.g., `HumanStorage::try_new` refuses to write plaintext when a storage key is missing; `save_island_snapshot` writes atomically via temp file + `fsync` + rename).
- Custom error subclasses extend `Error` (e.g., `MessageFormatError` in `services/computer-service/src/GmailService.js`).
- Browser/dashboard fetch helpers (`apps/island/static/app.js`) explicitly reject redirects (`redirect: 'error'`), validate origin-bound paths before `fetch`, and distinguish `404` optional-endpoint absence from `401`/`500`/network failures (`readIfAvailable`).
## Logging
- Uses `tracing` (`tracing::{info, warn, error, debug}`) and `tracing-subscriber` (with `env-filter`) across `crates/mk_engine` (`src/main.rs`, `src/world_integration.rs`, `src/humans/mod.rs`, `src/regional/life.rs`, `src/regional/human_store.rs`, `src/io/human_storage.rs`).
- Structured fields are preferred in `tracing` calls (e.g., `tracing::warn!(agent = %agent_id, error = %e, "...")`).
## Comments
- **File/Module Headers:** Core modules (`crates/mk_core/src/lib.rs`, `crates/mk_core/tests/determinism.rs`) use structured `Purpose / Invariants / Failure Modes / Debug Notes` block comments; newer modules (`apps/island_ui/src/lib.rs`, `apps/island/src/serve/mod.rs`, `crates/mk_civilisation/src/lib.rs`) use `//!` module doc comments explaining architectural boundaries and invariants.
- **Why over What:** Comments explain design rationale, physical units, upstream provenance (`UPSTREAM.md`), or historical failure modes (e.g., `apps/island/tests/common/mod.rs` documenting why `SimSpeed::Times(600)` is used, `crates/mk_engine/tests/island_life_acceptance.rs` documenting every `WEEK_DIGEST` re-pin).
- **No Unrelated Edits:** Existing docstrings and comments are preserved; upstream-imported files under `crates/mk_core`, `crates/mk_engine`, and `crates/mk_interventions` track divergences in `UPSTREAM.md` and `docs/island/DEVIATIONS.md`.
## Function & Module Design
- Simulation state and RNG streams must be deterministic across runs and processes: use `mk_core::rng` (`RngRegistry`, `RngKey`, `rand_chacha`) and `BTreeMap`/`BTreeSet` rather than non-deterministic `HashMap` iteration when state is hashed or serialized (see `crates/mk_civilisation/src/lib.rs`, `crates/mk_engine/src/regional/life.rs`).
- Physical and cognitive quantities use `f64`/`f32` (with `serde_json` `float_roundtrip` enabled in root `Cargo.toml`).
- **Headless / Renderer Split:** `apps/island` must never depend on `bevy` (enforced in CI via `cargo tree -p island`), and `apps/island_ui/src/lib.rs` keeps all non-window logic independent of GPU adapter detection (tested by `adapter_independence::nothing_that_builds_a_frame_asks_what_it_is_drawn_on`).
- **Single Authoritative Wire Schema:** `crates/mk_island_api` defines shared HTTP/JSON DTOs used by both `apps/island` and `crates/mk_island_client` / `apps/island_ui`.
<!-- GSD:conventions-end -->

<!-- GSD:architecture-start source:ARCHITECTURE.md -->
## Architecture

## Pattern Overview
- **Single-threaded deterministic core:** All world state (`IslandWorldState` / `IslandLife`) advances in fixed 60-second human substeps via a cadence-aware scheduler (`IslandScheduler`), with keyed RNG (`mk_core::rng::RngRegistry`) and canonical state hashing (`blake3` over sorted JSON `Value`).
- **One-way presentation boundary:** Simulation state never depends on renderer, browser, or wall-clock state. `apps/island` publishes read-only `IslandProjection` snapshots behind an `RwLock` over HTTP (`mk_island_api`), consumed by the web dashboard (`apps/island/static/`) and Bevy desktop client (`apps/island_ui`).
- **Hybrid living civilisation architecture:** Native autonomous humans (`CognitionProvider::Native`) and externally controlled biological inhabitants (`CognitionProvider::External`) share one canonical world, biology, action pipeline (`regional/actions.rs`), and economy (`regional/society.rs` + `regional/economy/`).
- **Transitional prototype gateway:** `crates/mk_civilisation` implements a SQLite-backed closed-alpha REST gateway (`maer-gateway`) and Python SDK/MCP adapter (`sdk/python/`), which is being reconciled/integrated into the authoritative regional engine.
- **Strict crate dependency layering:** Data contracts (`mk_core`, `mk_island`, `mk_island_api`) are isolated from heavy engine logic (`mk_engine`) and UI/GPU dependencies (`apps/island_ui`).
## Layers
- Purpose: Foundational types, canon lock/validation, deterministic RNG, flux conservation ledgers, math/grid primitives, and canonical human schemas.
- Contains: `canon/` (`CanonLocked`, `validate_canon`), `rng/` (`RngRegistry`, audit logs), `flux/` (`Ledger`, `Reservoir`, `FluxKind`), `hash/`, `time/`, `grid/`, `biomes/`, `human/` (genetics, drives, emotional, hormonal, personality, relational, schema).
- Depends on: Standard library, `serde`, `blake3`, `rand_chacha`, `aes-gcm`, `chrono`.
- Used by: `mk_island`, `mk_engine`, `apps/island`.
- Purpose: Data-only regional geometry, profile validation, boundary-forcing definitions, and scenario configuration.
- Contains: `IslandDomain` (3 grid levels: coarse 12 km `160x200`, medium 2 km `960x1200`, estate patch 5 m `800x800`), `IslandProfile`, `IslandScenario`, `RegionalBoundaryState`.
- Depends on: `mk_core` only (never `mk_engine`).
- Used by: `mk_engine`, `apps/island`, `apps/island_preview`.
- Purpose: Authoritative physical, ecological, biological, industrial, and economic simulation.
- Contains:
- Depends on: `mk_core`, `mk_island`, `mk_interventions`, `rayon`, `rusqlite`, `flate2`.
- Used by: `apps/island`, `apps/island_preview`.
- Purpose: Zero-engine network schema (`#![forbid(unsafe_code)]`), blocking HTTP client, and typed operator intervention provenance.
- Contains: `World`, `Person`, `Terrain`, `Cover`, `MarineBiomass`, `ControlRequest`, `CreateHumanRequest`, `Outcome`, `ServerVersion` (`mk_island_api`); `IslandClient` (`mk_island_client`); `Intervention`, `InterventionAction` (`mk_interventions`).
- Depends on: `serde`, `ureq` (client only).
- Used by: `apps/island` (server), `apps/island_ui` (desktop client).
- Purpose: Headless simulation runner/HTTP server (`apps/island`), Bevy 0.19 3D desktop viewer & inspector (`apps/island_ui`), and headless PNG/gallery renderer (`apps/island_preview`).
- Contains: Warp HTTP server, bearer-token auth (`auth.rs`), projection builder (`projection.rs`), single-threaded sim loop (`sim.rs`), static web dashboard (`apps/island/static/`), Bevy camera/terrain/estate/human/industry renderers (`apps/island_ui/src/`).
- Depends on: `mk_engine`, `mk_island_api`, `mk_island_client`, `warp`/`tokio` (`apps/island`), `bevy`/`bevy_egui` (`apps/island_ui`).
- Purpose: Closed-alpha agent citizenship/economy gateway (`maer-gateway`), Python REST/MCP client (`maer_world.py`, `maer_mcp.py`), and opt-in real-internet computer bridge (`services/computer-service`).
- Contains: In-memory/SQLite `mk_civilisation::World`, `Physical`, `TerrainGenesis`, `store.rs`; Express.js Gmail/WebSearch bridge (`services/computer-service/src/app.js`).
- Depends on: `mk_island_api`, `rusqlite`, `warp` (`mk_civilisation`); `mcp`/`fastmcp` (`sdk/python`); `express` (`services/computer-service`).
## Data Flow
- **Canonical World State:** `IslandWorldState` wraps `IslandLife` in memory; persisted to deflated, `blake3`-digest-prefixed `.mks` snapshots (`crates/mk_engine/src/io/island_snapshot.rs`) and per-human encrypted folders (`human_store.rs`).
- **Command & Replay Logs:** Commands are logged for deterministic replay via `island replay --scenario <path> --log <path>` without invoking live external models.
- **Deep-Time Spin-Up Cache:** 1,000 local years of pre-human ecology/soil spin-up cached under `<save_root>/spinup/`.
## Key Abstractions
- Purpose: Single authoritative container composing domain, geophysics, physical atmosphere/ocean/hydrology, ecology, estate layout, local vegetation, materials ledger, economy, society, and human registry.
- Examples: `crates/mk_engine/src/regional/life.rs`, `crates/mk_engine/src/regional/world.rs`.
- Pattern: Composition root with step-level conservation auditing (`audited()`).
- Purpose: Separates biological inhabitant identity from decision source (`Native` autonomous cognition vs. `External` authenticated account with `EmbodimentState` and `DisconnectFallbackPolicy`).
- Examples: `crates/mk_engine/src/regional/embodiment.rs`.
- Pattern: Tagged enum strategy pattern; replay uses recorded commands without live model calls.
- Purpose: Unified, time- and energy-costed action pipelines shared by both native and external inhabitants (land/sea travel, vessel building, fishing, forest harvesting, placer mining, charcoal processing, construction, consumption, money/land/material/job contracts).
- Examples: `crates/mk_engine/src/regional/actions.rs`, `crates/mk_engine/src/regional/society.rs`.
- Pattern: Command/enum dispatch against authoritative `MaterialLedger` and `IslandEconomy`.
- Purpose: Closed-conservation accounting for carbon, oxygen, water, and double-entry NZD cents (`MoneyLedger`).
- Examples: `crates/mk_core/src/flux/mod.rs`, `crates/mk_engine/src/regional/economy/money.rs`.
- Pattern: Double-entry / flux-reservoir ledger enforced every step.
- Purpose: Read-only, versioned wire DTOs decoupling simulation internals from web and Bevy clients.
- Examples: `crates/mk_island_api/src/wire.rs`, `crates/mk_island_client/src/lib.rs`.
- Pattern: Data Transfer Object (DTO) snapshot with explicit `API_VERSION` handshake (`/api/version`).
## Entry Points
- Location: `apps/island/src/main.rs`
- Triggers: CLI subcommands `serve`, `run`, `replay`, `inspect`, `export`, `survey-resources`.
- Responsibilities: Parses flags, enforces `ISLAND_CONTROL_TOKEN` / `ISLAND_READ_TOKEN` auth posture, starts Warp HTTP server + simulation thread (`serve`), or executes headless deterministic simulation/replay/inspection.
- Location: `apps/island_ui/src/main.rs`
- Triggers: Desktop launch with `--server <url>` or local `--scenario <path>` / `--snapshot <path>`.
- Responsibilities: Connects via `mk_island_client::IslandClient` (spawning an in-process loopback backend if `--scenario`/`--snapshot` is passed), renders terrain, ocean, estate, trees, humans, and inspectors in Bevy 0.19 + `bevy_egui`.
- Location: `apps/island_preview/src/main.rs`
- Triggers: CLI subcommands `geophysics`, `gallery`, `physical`, `life`.
- Responsibilities: Generates seed galleries, hydro-site surveys, and diagnostic PNG maps without a GPU.
- Location: `crates/mk_civilisation/src/bin/maer-gateway.rs`, `maer-world.rs`, `maer-terrain-overlay.rs`
- Triggers: Closed-alpha prototype server and CLI binaries.
- Responsibilities: Serves REST endpoints for external AI citizens backed by SQLite (`store.rs`).
- Location: `services/computer-service/src/index.js`
- Triggers: Node.js HTTP server (`COMPUTER_SERVICE_TOKEN` protected).
- Responsibilities: Opt-in real-internet bridge for Gmail and web search when an inhabitant has powered computer-room access.
- Location: `sdk/python/maer_mcp.py`
- Triggers: `stdio` MCP server launch with `MAER_GATEWAY_ORIGIN` and `MAER_TOKEN_FILE`.
- Responsibilities: Exposes `maer_me` and `maer_action` tools delegating to `sdk/python/maer_world.py`.
## Error Handling
- **Domain/Engine Errors:** Typed enums (`IslandWorldError`, `IslandLifeError`, `EmbodimentError`, `MaterialError`, `IslandEconomyError`) propagated via `Result` up to CLI/HTTP boundaries.
- **API & Auth Refusals:** `apps/island/src/serve/auth.rs` refuses writes without `ISLAND_CONTROL_TOKEN` on non-loopback binds; `ControlRequest` returns structured `Outcome::Refused(Refusal)`.
- **Client Size & Version Guards:** `mk_island_client` checks `/api/version` (`API_VERSION`) on connect and enforces bounded reads (`MAX_JSON_BYTES = 16 MiB`, `MAX_BINARY_BYTES = 64 MiB`).
- **Snapshot & Canon Rejection:** Incompatible canon digests, profile versions, or schema versions fail load rather than silently migrating.
## Cross-Cutting Concerns
- `tracing` and `tracing-subscriber` (`env-filter`) across Rust workspace; `ISLAND_ACCESS_LOG=off` toggles HTTP access logging in `apps/island`.
- `SubsystemTimings` in `regional/life.rs` tracks wall-clock durations per subsystem (never hashed or persisted).
- `mk_core::canon::validate_canon` validates planetary/island physics constants at startup.
- `mk_engine::validation::ReferenceLibrary` loads cited empirical JSON packs from `fixtures/reference/` and validates parameters against real-world data.
- `crates/mk_core/tests/deviation_register.rs` and `apps/island/tests/notes_cite_live_deviations.rs` enforce documentation of realism deviations (`docs/island/DEVIATIONS.md`).
- `apps/island`: Dual-token bearer auth (`ISLAND_CONTROL_TOKEN` for mutations, `ISLAND_READ_TOKEN` for reads) with CORS origin allowlisting (`--allow-origin`, `--allow-backend`).
- `services/computer-service`: Constant-time `timingSafeEqual` bearer token check (`COMPUTER_SERVICE_TOKEN`).
- `mk_civilisation` / `sdk/python`: Bearer token from `MAER_TOKEN_FILE`; credentials are strictly excluded from engine snapshots, replay logs, and world projections.
<!-- GSD:architecture-end -->

<!-- GSD:skills-start source:skills/ -->
## Project Skills

No project skills found. Add skills to any of: `.claude/skills/`, `.agents/skills/`, `.cursor/skills/`, `.github/skills/`, or `.codex/skills/` with a `SKILL.md` index file.
<!-- GSD:skills-end -->

<!-- GSD:workflow-start source:GSD defaults -->
## GSD Workflow Enforcement

Before using Edit, Write, or other file-changing tools, start work through a GSD command so planning artifacts and execution context stay in sync.

Use these entry points:
- `/gsd-quick` for small fixes, doc updates, and ad-hoc tasks
- `/gsd-debug` for investigation and bug fixing
- `/gsd-execute-phase` for planned phase work

Do not make direct repo edits outside a GSD workflow unless the user explicitly asks to bypass it.
<!-- GSD:workflow-end -->



<!-- GSD:profile-start -->
## Developer Profile

> Profile not yet configured. Run `/gsd-profile-user` to generate your developer profile.
> This section is managed by `generate-claude-profile` -- do not edit manually.
<!-- GSD:profile-end -->
