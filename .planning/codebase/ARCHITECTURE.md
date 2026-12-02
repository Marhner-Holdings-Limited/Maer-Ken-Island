# Architecture

**Analysis Date:** 2026-12-02

## Pattern Overview

**Overall:** Deterministic Multi-Crate Rust Simulation Engine with Decoupled HTTP/Web/Bevy Presentation and Transitional Agent Gateway

**Key Characteristics:**
- **Single-threaded deterministic core:** All world state (`IslandWorldState` / `IslandLife`) advances in fixed 60-second human substeps via a cadence-aware scheduler (`IslandScheduler`), with keyed RNG (`mk_core::rng::RngRegistry`) and canonical state hashing (`blake3` over sorted JSON `Value`).
- **One-way presentation boundary:** Simulation state never depends on renderer, browser, or wall-clock state. `apps/island` publishes read-only `IslandProjection` snapshots behind an `RwLock` over HTTP (`mk_island_api`), consumed by the web dashboard (`apps/island/static/`) and Bevy desktop client (`apps/island_ui`).
- **Hybrid living civilisation architecture:** Native autonomous humans (`CognitionProvider::Native`) and externally controlled biological inhabitants (`CognitionProvider::External`) share one canonical world, biology, action pipeline (`regional/actions.rs`), and economy (`regional/society.rs` + `regional/economy/`).
- **Transitional prototype gateway:** `crates/mk_civilisation` implements a SQLite-backed closed-alpha REST gateway (`maer-gateway`) and Python SDK/MCP adapter (`sdk/python/`), which is being reconciled/integrated into the authoritative regional engine.
- **Strict crate dependency layering:** Data contracts (`mk_core`, `mk_island`, `mk_island_api`) are isolated from heavy engine logic (`mk_engine`) and UI/GPU dependencies (`apps/island_ui`).

## Layers

**Core & Determinism Layer (`crates/mk_core`):**
- Purpose: Foundational types, canon lock/validation, deterministic RNG, flux conservation ledgers, math/grid primitives, and canonical human schemas.
- Contains: `canon/` (`CanonLocked`, `validate_canon`), `rng/` (`RngRegistry`, audit logs), `flux/` (`Ledger`, `Reservoir`, `FluxKind`), `hash/`, `time/`, `grid/`, `biomes/`, `human/` (genetics, drives, emotional, hormonal, personality, relational, schema).
- Depends on: Standard library, `serde`, `blake3`, `rand_chacha`, `aes-gcm`, `chrono`.
- Used by: `mk_island`, `mk_engine`, `apps/island`.

**Regional Domain Contract Layer (`crates/mk_island`):**
- Purpose: Data-only regional geometry, profile validation, boundary-forcing definitions, and scenario configuration.
- Contains: `IslandDomain` (3 grid levels: coarse 12 km `160x200`, medium 2 km `960x1200`, estate patch 5 m `800x800`), `IslandProfile`, `IslandScenario`, `RegionalBoundaryState`.
- Depends on: `mk_core` only (never `mk_engine`).
- Used by: `mk_engine`, `apps/island`, `apps/island_preview`.

**Simulation Engine Layer (`crates/mk_engine`):**
- Purpose: Authoritative physical, ecological, biological, industrial, and economic simulation.
- Contains:
  - `humans/` & `agents/`: Canonical Maer-Ken human runtime (body, circadian, cognition, autonomy, memory, reproduction, Siler mortality, computer bridge).
  - `regional/`: Regional island systems — geophysics (`tectonics.rs`, `terrain.rs`, `volcanism.rs`, `seismicity.rs`, `geology.rs`, `deposits.rs`, `shape.rs`), atmosphere/ocean/hydrology (`zonal.rs`, `boundary.rs`, `climate.rs`, `synoptic.rs`, `weather.rs`, `hydrology.rs`, `ocean.rs`, `tides.rs`, `physical.rs`), living world (`ecology.rs`, `local_vegetation.rs`, `property.rs`, `estate_layout.rs`, `life.rs`, `materials.rs`, `labour.rs`, `timber.rs`, `energy.rs`), industry & economy (`industry/`, `economy/`, `town.rs`), and hybrid civilisation (`embodiment.rs`, `actions.rs`, `society.rs`).
  - `world.rs` & `scheduler.rs`: `IslandWorldState` composition and `IslandScheduler` cadence dispatch.
  - `io/`: Deflated `blake3`-prefixed snapshots (`island_snapshot.rs`), encrypted per-human storage (`human_storage.rs`), event database.
- Depends on: `mk_core`, `mk_island`, `mk_interventions`, `rayon`, `rusqlite`, `flate2`.
- Used by: `apps/island`, `apps/island_preview`.

**Shared Wire & Client Layer (`crates/mk_island_api`, `crates/mk_island_client`, `crates/mk_interventions`):**
- Purpose: Zero-engine network schema (`#![forbid(unsafe_code)]`), blocking HTTP client, and typed operator intervention provenance.
- Contains: `World`, `Person`, `Terrain`, `Cover`, `MarineBiomass`, `ControlRequest`, `CreateHumanRequest`, `Outcome`, `ServerVersion` (`mk_island_api`); `IslandClient` (`mk_island_client`); `Intervention`, `InterventionAction` (`mk_interventions`).
- Depends on: `serde`, `ureq` (client only).
- Used by: `apps/island` (server), `apps/island_ui` (desktop client).

**Application & Presentation Layer (`apps/island`, `apps/island_ui`, `apps/island_preview`):**
- Purpose: Headless simulation runner/HTTP server (`apps/island`), Bevy 0.19 3D desktop viewer & inspector (`apps/island_ui`), and headless PNG/gallery renderer (`apps/island_preview`).
- Contains: Warp HTTP server, bearer-token auth (`auth.rs`), projection builder (`projection.rs`), single-threaded sim loop (`sim.rs`), static web dashboard (`apps/island/static/`), Bevy camera/terrain/estate/human/industry renderers (`apps/island_ui/src/`).
- Depends on: `mk_engine`, `mk_island_api`, `mk_island_client`, `warp`/`tokio` (`apps/island`), `bevy`/`bevy_egui` (`apps/island_ui`).

**Transitional Prototype Gateway & External Tooling (`crates/mk_civilisation`, `sdk/python`, `services/computer-service`):**
- Purpose: Closed-alpha agent citizenship/economy gateway (`maer-gateway`), Python REST/MCP client (`maer_world.py`, `maer_mcp.py`), and opt-in real-internet computer bridge (`services/computer-service`).
- Contains: In-memory/SQLite `mk_civilisation::World`, `Physical`, `TerrainGenesis`, `store.rs`; Express.js Gmail/WebSearch bridge (`services/computer-service/src/app.js`).
- Depends on: `mk_island_api`, `rusqlite`, `warp` (`mk_civilisation`); `mcp`/`fastmcp` (`sdk/python`); `express` (`services/computer-service`).

## Data Flow

**Simulation Step Lifecycle (`apps/island/src/serve/sim.rs` & `crates/mk_engine/src/regional/life.rs`):**

1. External writes (HTTP `POST /api/world/commands`, Human Creator, or `ExternalIntention` / `ExternalTimedActionCommand`) enter an `mpsc` command queue; HTTP handlers never mutate `IslandLife` directly.
2. On the dedicated simulation thread, `IslandScheduler::take_substeps(dt)` slices time into fixed 60-second human substeps (carrying any remainder in `SchedulerAccumulators`).
3. At the start of each substep, queued commands and `ExternalIntention`s are drained and validated in deterministic tick order; disconnected external embodiments fall back to `DisconnectFallbackPolicy::SafeSurvival`.
4. Every 60 s: `step_regional_humans` runs native cognition (`HumanBeing::decide`), timed actions (`regional/actions.rs`), household checks, and `SocietyAction` ledger updates.
5. At 1-hour cadence (`weather_ocean_seconds`): `RegionalPhysicalState::step` advances insolation, climate, synoptic weather, hydrology, ocean, tides, plus estate energy and founder respiration.
6. At 6-hour cadence (`hydrology_ecology_resource_seconds`): ecology, local vegetation (`LocalVegetationPatch`), coastal fishery, and household food/water flows run.
7. Every step is audited: `audited()` verifies net `Ledger` flows equal changes in `MaterialCarbon`, `HumanCarbon`, and `MaterialWater`.
8. After stepping, `sim.rs` builds a read-only `IslandProjection` and swaps it into an `Arc<RwLock<IslandProjection>>` for HTTP `/api/world` and `apps/island_ui` polling.

**External Agent Control Flow (Target Hybrid Architecture vs. Prototype):**

1. **Canonical Hybrid Path (`crates/mk_engine/src/regional/{embodiment.rs,actions.rs,society.rs}`):** External account binds to an eligible living biological body (`CognitionProvider::External`), observes bounded world state, and submits `ExternalActionIntent` / `ExternalTimedActionCommand` / `SocietyAction` with an idempotent `command_id` executed on the canonical scheduler.
2. **Prototype Gateway Path (`crates/mk_civilisation/` & `sdk/python/`):** External AI client calls `maer_mcp.py` -> `maer_world.py` -> `maer-gateway` HTTP REST API -> SQLite-persisted `mk_civilisation::World`.

**State Management:**
- **Canonical World State:** `IslandWorldState` wraps `IslandLife` in memory; persisted to deflated, `blake3`-digest-prefixed `.mks` snapshots (`crates/mk_engine/src/io/island_snapshot.rs`) and per-human encrypted folders (`human_store.rs`).
- **Command & Replay Logs:** Commands are logged for deterministic replay via `island replay --scenario <path> --log <path>` without invoking live external models.
- **Deep-Time Spin-Up Cache:** 1,000 local years of pre-human ecology/soil spin-up cached under `<save_root>/spinup/`.

## Key Abstractions

**`IslandLife` / `IslandWorldState`:**
- Purpose: Single authoritative container composing domain, geophysics, physical atmosphere/ocean/hydrology, ecology, estate layout, local vegetation, materials ledger, economy, society, and human registry.
- Examples: `crates/mk_engine/src/regional/life.rs`, `crates/mk_engine/src/regional/world.rs`.
- Pattern: Composition root with step-level conservation auditing (`audited()`).

**`CognitionProvider`:**
- Purpose: Separates biological inhabitant identity from decision source (`Native` autonomous cognition vs. `External` authenticated account with `EmbodimentState` and `DisconnectFallbackPolicy`).
- Examples: `crates/mk_engine/src/regional/embodiment.rs`.
- Pattern: Tagged enum strategy pattern; replay uses recorded commands without live model calls.

**`TimedActionRequest` & `SocietyAction`:**
- Purpose: Unified, time- and energy-costed action pipelines shared by both native and external inhabitants (land/sea travel, vessel building, fishing, forest harvesting, placer mining, charcoal processing, construction, consumption, money/land/material/job contracts).
- Examples: `crates/mk_engine/src/regional/actions.rs`, `crates/mk_engine/src/regional/society.rs`.
- Pattern: Command/enum dispatch against authoritative `MaterialLedger` and `IslandEconomy`.

**`Ledger` (`mk_core::flux`) & `MaterialLedger` (`regional/materials.rs`):**
- Purpose: Closed-conservation accounting for carbon, oxygen, water, and double-entry NZD cents (`MoneyLedger`).
- Examples: `crates/mk_core/src/flux/mod.rs`, `crates/mk_engine/src/regional/economy/money.rs`.
- Pattern: Double-entry / flux-reservoir ledger enforced every step.

**`IslandProjection` (`apps/island/src/serve/projection.rs`) & `World` (`mk_island_api::wire`):**
- Purpose: Read-only, versioned wire DTOs decoupling simulation internals from web and Bevy clients.
- Examples: `crates/mk_island_api/src/wire.rs`, `crates/mk_island_client/src/lib.rs`.
- Pattern: Data Transfer Object (DTO) snapshot with explicit `API_VERSION` handshake (`/api/version`).

## Entry Points

**`island` CLI & Server (`apps/island/src/main.rs`):**
- Location: `apps/island/src/main.rs`
- Triggers: CLI subcommands `serve`, `run`, `replay`, `inspect`, `export`, `survey-resources`.
- Responsibilities: Parses flags, enforces `ISLAND_CONTROL_TOKEN` / `ISLAND_READ_TOKEN` auth posture, starts Warp HTTP server + simulation thread (`serve`), or executes headless deterministic simulation/replay/inspection.

**`island-ui` Desktop App (`apps/island_ui/src/main.rs`):**
- Location: `apps/island_ui/src/main.rs`
- Triggers: Desktop launch with `--server <url>` or local `--scenario <path>` / `--snapshot <path>`.
- Responsibilities: Connects via `mk_island_client::IslandClient` (spawning an in-process loopback backend if `--scenario`/`--snapshot` is passed), renders terrain, ocean, estate, trees, humans, and inspectors in Bevy 0.19 + `bevy_egui`.

**`island_preview` Headless Renderer (`apps/island_preview/src/main.rs`):**
- Location: `apps/island_preview/src/main.rs`
- Triggers: CLI subcommands `geophysics`, `gallery`, `physical`, `life`.
- Responsibilities: Generates seed galleries, hydro-site surveys, and diagnostic PNG maps without a GPU.

**`maer-gateway` / `maer-world` (`crates/mk_civilisation/src/bin/`):**
- Location: `crates/mk_civilisation/src/bin/maer-gateway.rs`, `maer-world.rs`, `maer-terrain-overlay.rs`
- Triggers: Closed-alpha prototype server and CLI binaries.
- Responsibilities: Serves REST endpoints for external AI citizens backed by SQLite (`store.rs`).

**`computer-service` (`services/computer-service/src/index.js`):**
- Location: `services/computer-service/src/index.js`
- Triggers: Node.js HTTP server (`COMPUTER_SERVICE_TOKEN` protected).
- Responsibilities: Opt-in real-internet bridge for Gmail and web search when an inhabitant has powered computer-room access.

**Python MCP Adapter (`sdk/python/maer_mcp.py`):**
- Location: `sdk/python/maer_mcp.py`
- Triggers: `stdio` MCP server launch with `MAER_GATEWAY_ORIGIN` and `MAER_TOKEN_FILE`.
- Responsibilities: Exposes `maer_me` and `maer_action` tools delegating to `sdk/python/maer_world.py`.

## Error Handling

**Strategy:** Fail-closed typed errors at boundaries; no silent state normalization or swallowed conservation/schema mismatches.

**Patterns:**
- **Domain/Engine Errors:** Typed enums (`IslandWorldError`, `IslandLifeError`, `EmbodimentError`, `MaterialError`, `IslandEconomyError`) propagated via `Result` up to CLI/HTTP boundaries.
- **API & Auth Refusals:** `apps/island/src/serve/auth.rs` refuses writes without `ISLAND_CONTROL_TOKEN` on non-loopback binds; `ControlRequest` returns structured `Outcome::Refused(Refusal)`.
- **Client Size & Version Guards:** `mk_island_client` checks `/api/version` (`API_VERSION`) on connect and enforces bounded reads (`MAX_JSON_BYTES = 16 MiB`, `MAX_BINARY_BYTES = 64 MiB`).
- **Snapshot & Canon Rejection:** Incompatible canon digests, profile versions, or schema versions fail load rather than silently migrating.

## Cross-Cutting Concerns

**Logging & Telemetry:**
- `tracing` and `tracing-subscriber` (`env-filter`) across Rust workspace; `ISLAND_ACCESS_LOG=off` toggles HTTP access logging in `apps/island`.
- `SubsystemTimings` in `regional/life.rs` tracks wall-clock durations per subsystem (never hashed or persisted).

**Validation & Realism:**
- `mk_core::canon::validate_canon` validates planetary/island physics constants at startup.
- `mk_engine::validation::ReferenceLibrary` loads cited empirical JSON packs from `fixtures/reference/` and validates parameters against real-world data.
- `crates/mk_core/tests/deviation_register.rs` and `apps/island/tests/notes_cite_live_deviations.rs` enforce documentation of realism deviations (`docs/island/DEVIATIONS.md`).

**Authentication & Security:**
- `apps/island`: Dual-token bearer auth (`ISLAND_CONTROL_TOKEN` for mutations, `ISLAND_READ_TOKEN` for reads) with CORS origin allowlisting (`--allow-origin`, `--allow-backend`).
- `services/computer-service`: Constant-time `timingSafeEqual` bearer token check (`COMPUTER_SERVICE_TOKEN`).
- `mk_civilisation` / `sdk/python`: Bearer token from `MAER_TOKEN_FILE`; credentials are strictly excluded from engine snapshots, replay logs, and world projections.

---

*Architecture analysis: 2026-12-02*
*Update when major patterns change*
