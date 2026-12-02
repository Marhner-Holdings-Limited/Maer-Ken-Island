# Technology Stack

**Analysis Date:** 2026-12-02

## Languages

**Primary:**
- Rust (Edition 2021, pinned toolchain `1.97.0` in `rust-toolchain.toml`, `mk_core` MSRV `1.75`) - Core simulation engine (`crates/mk_core`, `crates/mk_engine`, `crates/mk_island`, `crates/mk_interventions`), wire schema/client (`crates/mk_island_api`, `crates/mk_island_client`), closed-alpha agent gateway (`crates/mk_civilisation`), HTTP backend/CLI (`apps/island`), headless renderer (`apps/island_preview`), and 3D desktop client (`apps/island_ui`).

**Secondary:**
- JavaScript (ES Modules, Node.js `>=18.17`, CI runs Node `22`) - Web dashboard UI (`apps/island/static/*.js`, `apps/island/static/*.mjs`) and external computer-access bridge (`services/computer-service/src/*.js`).
- Python 3 - External agent REST client and MCP stdio adapter (`sdk/python/maer_world.py`, `sdk/python/maer_mcp.py`), plus upstream sync/smoke scripts (`scripts/sync_maerken_upstream.py`, `scripts/tests/*.py`).
- HTML5 / CSS3 - Static web dashboard pages embedded/served by `apps/island` (`apps/island/static/*.html`, `apps/island/static/style.css`).
- POSIX Shell (`sh`) - Release packaging and smoke test scripts (`deploy/build-release.sh`, `scripts/render-smoke.sh`, `scripts/interaction-smoke.sh`).

## Runtime

**Environment:**
- Rust `1.97.0` native binaries (`island`, `island_humans`, `island_bench`, `island-ui`, `island_preview`, `maer-gateway`) via `rust-toolchain.toml`.
- Node.js `>=18.17` (tested on Node `22` in `.github/workflows/ci.yml`) for `services/computer-service` and web module syntax/regression tests.
- Python 3 (standard library for `sdk/python/maer_world.py`; `mcp==1.30.0` for `sdk/python/maer_mcp.py`).
- Browser (vanilla ES modules, no bundler) for the `apps/island` web dashboard.

**Package Manager:**
- Cargo (workspace resolver `2` in `Cargo.toml`) - Rust workspace of 10 member crates (`crates/*`, `apps/*`).
  - Lockfile: `Cargo.lock` present.
- npm - `services/computer-service/package.json`.
  - Lockfile: `services/computer-service/package-lock.json` present.
- pip (`sdk/python/requirements-mcp.txt`) - `mcp==1.30.0` for the Python MCP server.

## Frameworks

**Core:**
- `tokio` `1.0` (`features = ["full"]`) and `warp` `0.4` (`features = ["server"]`) - Async HTTP servers for `apps/island` and `crates/mk_civilisation` (`maer-gateway`).
- `bevy` `0.19` (`default-features = false`, minimal X11/PBR/glTF/gizmos features) and `bevy_egui` `0.42` (`default-features = false`, `render` + `default_fonts`) - 3D desktop client in `apps/island_ui`.
- `express` `^4.21.0` - HTTP service framework for `services/computer-service`.
- `mcp` (`mcp.server.fastmcp.FastMCP`, `mcp==1.30.0`) - Stdio MCP adapter in `sdk/python/maer_mcp.py`.

**Testing:**
- Rust built-in `cargo test` (`tempfile` `3`, `warp` `test` feature) - Unit, integration, and `#[ignore]` slow reference-pack tests (`crates/mk_engine/tests/`, `apps/island/`, `apps/island_ui/`).
- Node.js built-in test runner (`node --test`) and `node --check` - Used for `services/computer-service/test/service.test.js`, `apps/island/tests/*.test.mjs`, and `scripts/tests/*.test.mjs`.
- Python `unittest` (`python3 -m unittest discover -s scripts/tests -v`) - Upstream sync and repository script tests.
- Headless X11 smoke harness (`xvfb`, `xdotool`, `imagemagick`, `mesa-vulkan-drivers`) - Automated render and input verification for `island-ui` in `.github/workflows/ci.yml`.

**Build/Dev:**
- `rustfmt` and `clippy` (pinned in `rust-toolchain.toml`, enforced with `-D warnings` in CI).
- `cargo-audit` (`0.22.2` in CI, configured via `.cargo/audit.toml`).
- `deploy/build-release.sh` and `deploy/Dockerfile` (`rust:1.97.0-bookworm` multi-stage build onto `debian:bookworm-20261005-slim`).

## Key Dependencies

**Critical:**
- `serde` `1.0` (`derive`, `rc`), `serde_json` `1.0` (`float_roundtrip`), `bincode` `1.3` - Deterministic JSON/binary serialization for world snapshots (`.mks`), wire API (`crates/mk_island_api`), and fixtures.
- `rusqlite` `0.41` (`bundled`) - Embedded SQLite persistence for human records/telemetry (`crates/mk_engine`) and the `crates/mk_civilisation` command journal (`store.rs`).
- `blake3` `1.5` - Cryptographic hashing for state digests, terrain verification (`maer-gateway.rs`), and determinism checks.
- `aes-gcm` `0.10` / `aead` `0.5` - AES-256-GCM encryption at rest for human records (`crates/mk_engine/src/io/encryption.rs`).
- `rand` `0.8` / `rand_chacha` `0.3` / `rand_core` `0.6` - Seeded deterministic PRNG streams (`mk_core`, `mk_engine`) and OS entropy (`OsRng` in `mk_civilisation`).

**Infrastructure:**
- `ureq` `2` (`json`, default `gzip`) - Blocking HTTP client used by `crates/mk_island_client` and `crates/mk_engine/src/humans/computer_bridge.rs`.
- `flate2` `1` - Gzip compression for 5.8 MB terrain grids and island snapshots (`apps/island`, `crates/mk_engine`).
- `rayon` `1` - Data-parallelism in `crates/mk_engine` and `apps/island` (`island_bench`).
- `googleapis` `^176.0.0` and `dotenv` `^16.4.5` - Gmail API client and `.env` loader in `services/computer-service`.
- `tracing` `0.1` / `tracing-subscriber` `0.3`, `chrono` `0.4`, `uuid` `1.0`, `thiserror` `1.0`, `png` `0.17` - Logging, timekeeping, identifiers, error types, and headless map image export (`apps/island_preview`).

## Configuration

**Environment:**
- Workspace Cargo env in `.cargo/config.toml` sets `MK_SPINUP_CACHE = "target/spinup-cache"` to share deep-time island spin-up caches across test binaries.
- Backend (`apps/island`) configured via CLI flags and environment variables: `ISLAND_BIND`, `ISLAND_CONTROL_TOKEN`, `ISLAND_READ_TOKEN`, `ISLAND_ACCESS_LOG`, `ISLAND_REFERENCE_DIR`, `MK_STORAGE_KEY`, `COMPUTER_ACTIONS_ENABLED`, `COMPUTER_SERVICE_URL`, `COMPUTER_SERVICE_TOKEN` (documented in `deploy/island.env`).
- `services/computer-service` configured via `.env` (template at `services/computer-service/.env.example`): `PORT`, `HOST`, `COMPUTER_SERVICE_TOKEN`, `GEM_D_*`, `GEM_K_*`, `CONTACT_*`.
- `sdk/python/maer_mcp.py` configured via `MAER_GATEWAY_ORIGIN` and `MAER_TOKEN_FILE`.

**Build:**
- `Cargo.toml` defines `[profile.release]` (`opt-level = 3`, `lto = true`, `codegen-units = 1`, `panic = "abort"`), `[profile.bench]` (`lto = false`, `codegen-units = 16`), and per-package `opt-level = 2` overrides in `[profile.dev.package.*]` for `mk_core`, `mk_engine`, `mk_island`, and serialization/compression crates.
- `apps/island_ui/Cargo.toml` explicitly disables Bevy `default-features`, `alsa`, `libudev`, `ktx2`, and `tonemapping_luts` (avoiding `ruzstd` 0.8 `RUSTSEC-2026-0344`, ignored in `.cargo/audit.toml`).
- Workspace lints in `Cargo.toml` allow `non_kebab_case_bins`, `missing_lints_inheritance`, and `unused_dependencies`.

## Platform Requirements

**Development:**
- Linux/POSIX environment with Rust `1.97.0` (`rustfmt`, `clippy`).
- Running `island-ui` headlessly requires X11/Vulkan (`xvfb`, `mesa-vulkan-drivers`, `libxkbcommon-x11-0`, `xdotool`, `imagemagick` as in `.github/workflows/ci.yml`); building `island` or `island_ui` requires no system C dev packages for audio/gamepads (`alsa`/`libudev` disabled).
- Node.js `>=18.17` (CI uses `22`) for `services/computer-service` and dashboard tests; Python 3 for `sdk/python` and `scripts/tests`.

**Production:**
- Backend (`apps/island`): Linux container (`deploy/Dockerfile` on `debian:bookworm-20261005-slim`, exposing port `8080`, volume `/var/lib/island`) or `systemd` service (`deploy/island.service`, `MemoryMax=2G`, `TimeoutStopSec=300`).
- Ships with `fixtures/island/` and `fixtures/reference/` (located via `ISLAND_REFERENCE_DIR`).
- `services/computer-service`: Optional standalone Node.js `>=18.17` process bound to `127.0.0.1:8002` by default.

---

*Stack analysis: 2026-12-02*
