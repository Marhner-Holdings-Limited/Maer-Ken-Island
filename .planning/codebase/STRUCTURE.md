# Codebase Structure

**Analysis Date:** 2026-12-02

## Directory Layout

```
Maer-Ken-World/
├── apps/                       # Executable applications (headless server, Bevy UI, preview)
│   ├── island/                 # Primary CLI, HTTP dashboard server, replay & runner
│   ├── island_preview/         # Headless PNG map/gallery/hydro-site preview generator
│   └── island_ui/              # Bevy 0.19 + egui 3D desktop viewer & inspectors
├── assets/                     # 3D GLB models, portraits, and terrain asset manifest
├── benchmarks/                 # Recorded performance baselines and benchmark reports
├── crates/                     # Rust workspace libraries and prototype gateway
│   ├── mk_core/                # Canon, RNG, flux ledgers, math, grid, human schemas
│   ├── mk_island/              # Data-only regional domain, profile, boundary & scenario
│   ├── mk_engine/              # Full physical, ecological, human, industry & regional engine
│   ├── mk_interventions/       # Typed operator intervention records & validation
│   ├── mk_island_api/          # Shared serde wire DTOs & API versioning (no engine dep)
│   ├── mk_island_client/       # Blocking ureq HTTP client for mk_island_api
│   └── mk_civilisation/        # Transitional SQLite agent gateway & economy prototype
├── deploy/                     # Dockerfile, systemd unit, env template, release build script
├── docs/                       # Architecture, canon, island plans, realism & handoff docs
├── fixtures/                   # Canon, island profiles/scenarios, human & reference data packs
├── scripts/                    # Upstream sync, smoke tests, CI & gateway test scripts
├── sdk/                        # External agent SDKs
│   └── python/                 # Python REST client (maer_world.py) & MCP stdio server (maer_mcp.py)
├── services/                   # Auxiliary external services
│   └── computer-service/       # Opt-in Node.js Express service for Gmail & web search
├── tools/                      # Asset & Blender generation scripts
├── .cargo/                     # Cargo config & audit rules
├── .github/                    # GitHub Actions CI workflow
├── AGENTS.md                   # Repository development & hybrid-civilisation rules
└── Cargo.toml                  # Workspace manifest, shared dependencies & dev/release profiles
```

## Directory Purposes

**`apps/island/`:**
- Purpose: Main server, headless simulation runner, replay verifier, and static web dashboard host.
- Contains: Rust binary/library (`src/`), static HTML/JS/CSS dashboard (`static/`), Rust & Node `.mjs` integration tests (`tests/`).
- Key files: `apps/island/src/main.rs` (CLI dispatch), `apps/island/src/run.rs` (headless `run`/`replay`/`inspect`), `apps/island/src/serve/server.rs` (Warp routes), `apps/island/src/serve/sim.rs` (simulation thread & pacing), `apps/island/src/serve/projection.rs` (world-to-wire DTO), `apps/island/src/serve/auth.rs` (token auth).
- Subdirectories: `src/bin/` (`island_bench.rs`, `island_humans.rs`), `src/serve/`, `static/`, `tests/`.

**`apps/island_ui/`:**
- Purpose: Bevy 0.19 desktop 3D visualization and inspection client.
- Contains: Rust Bevy systems, camera orbit, terrain/forest/estate/property/human rendering, egui inspector panels.
- Key files: `apps/island_ui/src/main.rs` (window & Bevy app), `apps/island_ui/src/source.rs` (HTTP polling & local loopback backend), `apps/island_ui/src/terrain.rs`, `apps/island_ui/src/estate.rs`, `apps/island_ui/src/human_inspector.rs`, `apps/island_ui/src/inspectors.rs`.

**`apps/island_preview/`:**
- Purpose: Headless diagnostic renderer for geophysics, seed galleries, physical runs, and life snapshots.
- Contains: PNG/font rendering helpers and CLI subcommands.
- Key files: `apps/island_preview/src/main.rs`, `apps/island_preview/src/lib.rs`, `apps/island_preview/src/life.rs`.

**`crates/mk_core/`:**
- Purpose: Lowest-level simulation primitives, canon validation, determinism, and human data schemas.
- Contains: `canon/`, `rng/`, `flux/`, `hash/`, `time/`, `math/`, `grid/`, `biomes/`, `ids/`, `human/`.
- Key files: `crates/mk_core/src/lib.rs`, `crates/mk_core/src/canon/validator.rs`, `crates/mk_core/src/flux/mod.rs`, `crates/mk_core/src/rng/mod.rs`.

**`crates/mk_island/`:**
- Purpose: Regional domain contract (`IslandDomain`), island profile (`IslandProfile`), boundary forcing (`RegionalBoundaryState`), and scenario config (`IslandScenario`).
- Contains: Pure data structures and geometry/validation logic (depends only on `mk_core`).
- Key files: `crates/mk_island/src/domain.rs`, `crates/mk_island/src/profile.rs`, `crates/mk_island/src/scenario.rs`, `crates/mk_island/src/boundary.rs`.

**`crates/mk_engine/`:**
- Purpose: Core planetary and regional simulation engine.
- Contains:
  - `src/regional/`: Island-specific geophysics, climate, ocean, hydrology, ecology, `life.rs`, `world.rs`, `scheduler.rs`, `embodiment.rs`, `actions.rs`, `society.rs`, `industry/`, `economy/`, `town.rs`.
  - `src/humans/` & `src/agents/`: Canonical imported Maer-Ken human cognition, biology, autonomy, reproduction, and mortality.
  - `src/io/`: Snapshots (`island_snapshot.rs`), encrypted human storage (`human_storage.rs`), event DB.
  - `src/validation/`: `ReferenceLibrary` loader for `fixtures/reference/`.
  - `tests/`: Extensive unit, acceptance, and digest-pinning tests (`island_life_acceptance.rs`, `island_industry_acceptance.rs`, `topology_hash_baseline.rs`, etc.).

**`crates/mk_island_api/` & `crates/mk_island_client/`:**
- Purpose: Shared HTTP wire schema (`#![forbid(unsafe_code)]`) and blocking `ureq` client.
- Key files: `crates/mk_island_api/src/wire.rs`, `crates/mk_island_api/src/request.rs`, `crates/mk_island_api/src/terrain.rs`, `crates/mk_island_api/src/version.rs`, `crates/mk_island_client/src/lib.rs`.

**`crates/mk_interventions/`:**
- Purpose: Typed operator intervention definitions, validation, and provenance tracking.
- Key files: `crates/mk_interventions/src/lib.rs`, `crates/mk_interventions/src/operator.rs`.

**`crates/mk_civilisation/`:**
- Purpose: Transitional closed-alpha REST gateway, SQLite persistence, and prototype economy/terrain bridge.
- Key files: `crates/mk_civilisation/src/lib.rs`, `crates/mk_civilisation/src/store.rs`, `crates/mk_civilisation/src/physical.rs`, `crates/mk_civilisation/src/terrain_bridge.rs`, `crates/mk_civilisation/src/bin/maer-gateway.rs`.

**`fixtures/`:**
- Purpose: Canonical world definitions, island profiles/scenarios, founder data, and cited empirical reference packs.
- Subdirectories:
  - `fixtures/island/`: `canon.json`, `canon.md`, `default_profile.json`, `default_scenario.json`, `test_small_profile.json`.
  - `fixtures/human/`: `body_gem_d.json`, `body_gem_k.json`, `core_systems_gem_d.json`, `core_systems_gem_k.json`, `gem_d_gemini_identity.json`, `gem_k_gemini_identity.json`.
  - `fixtures/reference/`: Domain packs (`climate/`, `ecology/`, `geology/`, `humans/`, `hydrology/`, `industry/`, `labour/`).

**`sdk/python/` & `services/computer-service/`:**
- Purpose: Python agent SDK + MCP stdio adapter (`sdk/python/maer_world.py`, `sdk/python/maer_mcp.py`) and opt-in Node.js Express computer service (`services/computer-service/src/app.js`, `src/routes/computer.js`).

**`scripts/`, `deploy/`, `assets/`, `tools/`, `docs/`:**
- Purpose: Upstream sync (`scripts/sync_maerken_upstream.py`), smoke/CI scripts (`scripts/`), container & systemd deployment (`deploy/`), 3D `.glb` & portrait assets (`assets/`), asset generators (`tools/`), and architecture/roadmap/status docs (`docs/`).

## Key File Locations

**Entry Points:**
- `apps/island/src/main.rs`: Primary `island` CLI (`serve`, `run`, `replay`, `inspect`, `export`, `survey-resources`).
- `apps/island_ui/src/main.rs`: Bevy desktop application (`island-ui`).
- `apps/island_preview/src/main.rs`: Headless preview/gallery CLI (`island_preview`).
- `crates/mk_civilisation/src/bin/maer-gateway.rs`: Prototype agent gateway server.
- `services/computer-service/src/index.js`: Opt-in Express computer service.
- `sdk/python/maer_mcp.py`: Python MCP stdio adapter.

**Configuration:**
- `Cargo.toml`: Workspace members, shared dependency versions, optimization overrides for `mk_engine`/`mk_core`/`mk_island`.
- `fixtures/island/canon.json`: Authoritative Marr'Kena / Maer-Ken island canon.
- `fixtures/island/default_profile.json` & `default_scenario.json`: Default regional island profile and founding scenario.
- `deploy/island.env` & `deploy/island.service`: Production service environment and systemd unit.

**Core Logic:**
- `crates/mk_engine/src/regional/life.rs`: Integrated `IslandLife` living world step & conservation audit.
- `crates/mk_engine/src/regional/world.rs`: `IslandWorldState` wrapper.
- `crates/mk_engine/src/regional/scheduler.rs`: `IslandScheduler` deterministic cadence dispatch.
- `crates/mk_engine/src/regional/embodiment.rs`: `CognitionProvider`, `EmbodimentState`, `DisconnectFallbackPolicy`.
- `crates/mk_engine/src/regional/actions.rs`: Shared `TimedActionRequest` pipeline (land/sea travel, vessels, fishing, forestry, mining, construction, consumption).
- `crates/mk_engine/src/regional/society.rs`: Shared `SocietyAction` ledger (money, land parcels, material offers, job contracts, employment).

**Testing:**
- `crates/mk_engine/tests/`: Engine, regional physics, human realism, industry, and digest-pinning acceptance tests.
- `crates/mk_core/tests/`: Determinism, canon, ledger, human schema, and deviation register tests.
- `apps/island/tests/`: Server HTTP, auth, schema, client, creator, and `.mjs` frontend tests.
- `scripts/`: `interaction-smoke.sh`, `render-smoke.sh`, `test-agent-gateway.py`, `test-replay-runner-contract.sh`, `tests/`.

**Documentation:**
- `AGENTS.md`: Mandatory branch & hybrid-civilisation rules.
- `docs/agent-world/HYBRID_CIVILISATION.md`: Approved hybrid living civilisation architecture.
- `docs/IMPLEMENTATION_READY_ROADMAP.md`: Phased island execution roadmap and constraints.
- `docs/handoff/STATE_OF_THE_ISLAND.md`: Concise map of implemented regional layers and pinned digests.
- `docs/ISLAND_SYSTEM_STATUS.md` & `docs/island/DEVIATIONS.md`: Verification evidence and realism deviation register.

## Naming Conventions

**Files:**
- `snake_case.rs`: Standard Rust modules and integration tests (`estate_layout.rs`, `island_life_acceptance.rs`).
- `kebab-case.mjs` / `kebab-case.test.mjs`: Dashboard ES modules and Node tests (`cell-details.mjs`, `people-selection.test.mjs`).
- `kebab-case.sh` / `test-*.py`: Smoke and integration scripts in `scripts/`.

**Directories:**
- `snake_case`: Rust crates (`mk_engine`, `mk_island_api`), apps (`island_ui`, `island_preview`), and asset/fixture categories.
- `kebab-case`: Auxiliary services and doc folders (`services/computer-service/`, `docs/agent-world/`).

**Special Patterns:**
- `mod.rs` / `lib.rs`: Module and crate roots.
- `regional/*.rs`: Island-scoped systems that sit on `mk_island::IslandDomain` without planetary wraparound.

## Where to Add New Code

**New Regional Simulation System:**
- Primary code: `crates/mk_engine/src/regional/<system>.rs` (exported via `crates/mk_engine/src/regional/mod.rs` and wired into `IslandLife` / `IslandScheduler`).
- Reference constants: `fixtures/reference/<domain>/<pack>.json` (loaded via `crates/mk_engine/src/validation/reference.rs`).
- Tests: `crates/mk_engine/tests/<system>.rs`.

**New Shared Wire Type or HTTP Endpoint:**
- Wire DTOs: `crates/mk_island_api/src/wire.rs` or `request.rs`.
- Client methods: `crates/mk_island_client/src/lib.rs`.
- Server projection & route: `apps/island/src/serve/projection.rs` and `apps/island/src/serve/server.rs`.
- Tests: `apps/island/tests/schema.rs`, `apps/island/tests/serve.rs`, `apps/island/tests/client.rs`.

**New Canonical Human Behaviour or Biology:**
- Upstream authority first (`dylmarriner/Maer-Ken`), synced via `scripts/sync_maerken_upstream.py` into `crates/mk_core/src/human/` and `crates/mk_engine/src/humans/`.

**New Desktop UI Inspector or Renderer:**
- Primary code: `apps/island_ui/src/<feature>.rs` (wired into `apps/island_ui/src/main.rs`).
- Headless-testable logic: Keep GPU-free state transforms in `apps/island_ui/src/lib.rs` modules and test in `apps/island_ui/tests/`.

## Special Directories

**`target/`:**
- Purpose: Cargo build artifacts (not committed; in `.gitignore`).

**`island-data/` (runtime default):**
- Purpose: Runtime `--data-dir` for Phase-0b human storage and local server state (not committed).

**`docs/superpowers/` & `.planning/`:**
- Purpose: Execution plans (`docs/superpowers/plans/`) and GSD codebase mapping/planning artifacts (`.planning/`).

---

*Structure analysis: 2026-12-02*
*Update when directory structure changes*
