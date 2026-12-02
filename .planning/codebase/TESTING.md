# Testing Patterns

**Analysis Date:** 2026-12-02

## Test Framework

**Runners:**
- **Rust:** Built-in `cargo test` (`libtest`) with `rust-toolchain.toml` pinned to Rust `1.97.0`.
- **Node.js (Web dashboard & computer-service):** Built-in `node:test` runner with `node:assert/strict` (Node 22 in CI).
- **Python (CI/scripts & local HTTP contract tests):** Built-in `unittest` (`python3 -m unittest discover -s scripts/tests -v`) and standalone `argparse`/`subprocess` test scripts (`scripts/test-*.py`).

**Run Commands:**
```bash
# Rust Fast Tier (all workspace crates except Bevy desktop UI)
cargo test --workspace --exclude island_ui

# Rust Desktop UI Tier (non-windowed library & unit tests)
cargo test -p island_ui --locked

# Rust Slow Tier (release mode, ~16 tests including week/year reference packs)
cargo test --workspace --exclude island_ui --release -- --ignored slow_

# Rust Single Slow Reference Acceptance Tests
cargo test --locked --release -p mk_engine --test island_life_acceptance -- --ignored slow_a_week_on_the_island_matches_the_reference_packs
cargo test --locked --release -p mk_engine --test regional_physical_coupling -- --ignored slow_a_year_of_island_weather_matches_the_reference_packs

# Rust Deep Tier (manual only, 100 kyr / 1 kyr verification)
cargo test --release -p mk_engine --test phase6_verification -- --ignored deep_

# Web Dashboard JS/ESM Tests & Syntax Checks
node --test apps/island/tests/*.test.mjs
node --test scripts/tests/town_compat.test.mjs scripts/tests/town_map.test.mjs scripts/tests/marine_cell_inspector.test.mjs scripts/tests/town_workers.test.mjs

# Computer Service Tests
npm test --prefix services/computer-service

# Python Script Tests
python3 -m unittest discover -s scripts/tests -v
```

## Test File Organization

**Location & Naming:**
- **Rust Unit Tests:** Inline `#[cfg(test)] mod tests` inside source files (e.g., `crates/mk_core/src/flux/mod.rs`, `crates/mk_core/src/human/*.rs`, `apps/island_ui/src/lib.rs`).
- **Rust Integration Tests:** Dedicated `tests/*.rs` binaries per crate/app:
  - `crates/mk_core/tests/` (determinism, deviation register, human schemas, island canon, ledger)
  - `crates/mk_engine/tests/` (80+ integration suites covering physics, ecology, hydrology, human realism, conservation, snapshots, replay, island life)
  - `crates/mk_civilisation/tests/` (`discovery.rs`, `economy.rs`, `gateway.rs`, `market.rs`, `persistence.rs`, `physical.rs`, `terrain_binding.rs`, `terrain_bridge.rs`)
  - `crates/mk_island/tests/` (`domain_contract.rs`, `scenario.rs`)
  - `crates/mk_island_api/tests/` (`version_skew.rs`)
  - `apps/island/tests/` (`serve.rs`, `client.rs`, `creator.rs`, `schema.rs`, `common/mod.rs`, etc.)
  - `apps/island_preview/tests/` (`life_determinism.rs`, `physical_determinism.rs`, `preview_determinism.rs`)
  - `apps/island_ui/tests/` (`reading_an_island.rs`)
- **JavaScript Tests:** `apps/island/tests/*.test.mjs`, `scripts/tests/*.test.mjs`, `services/computer-service/test/service.test.js`.
- **Python Tests:** `scripts/tests/test_*.py` (`unittest`) and `scripts/test-agent-*.py` (end-to-end binary contract scripts).

## Test Tiers & CI Gates

As documented in `docs/TESTING.md` and enforced in `.github/workflows/ci.yml`:
- **Fast Tier:** No `#[ignore]` attribute. Runs on every PR/push to `main` via `cargo test --workspace --exclude island_ui` (`CARGO_BUILD_JOBS=2`, `CARGO_PROFILE_TEST_DEBUG=0` to stay within runner disk/time budgets).
- **Desktop Tier:** `cargo test -p island_ui --locked`, plus release headless Xvfb smoke scripts (`scripts/render-smoke.sh`, `scripts/interaction-smoke.sh`) verifying actual island/estate rendering and synthetic X11 mouse/keyboard input.
- **Slow Tier:** Marked with `#[ignore = "slow: <reason>"]` AND a `slow_` function name prefix (16 tests across `mk_engine` and `apps/island`). Runs nightly in CI (`--release -- --ignored slow_`). On PRs touching `crates/*/src|tests`, `fixtures/reference|island`, `UPSTREAM.md`, or `docs/island/DEVIATIONS.md`, the `reference-acceptance` job runs both the week and year reference-pack tests independently.
- **Deep Tier:** Marked with `#[ignore = "deep: <reason>"]` AND a `deep_` function name prefix (10 tests: `benchmark_verification`, `phase6_verification`, `phase7_artifacts_emit`). Manual only, never scheduled in CI.
- **Installed Smoke Job:** `deploy/build-release.sh` followed by running `dist/bin/island serve` outside the repository tree (with `fixtures/` hidden) and polling `/api/world`.
- **Dependency Audit:** `cargo-audit audit` and `npm audit` in `services/computer-service`.

## Test Structure & Common Patterns

**Rust:**
- **Real Server / Real Client Testing:** `apps/island/tests/serve.rs` and `apps/island/tests/common/mod.rs` bind a real `tokio::net::TcpListener` on `127.0.0.1:0` (OS-assigned ephemeral port) and spawn `warp::serve(routes)` against a `tempfile::tempdir()` and a real `IslandProfile::test_small()` simulation (`SimSpeed::Times(600)`). Clients are tested against the real server rather than mocks.
- **Pinned Digests:** Critical determinism tests pin cryptographic hashes (`WEEK_DIGEST` in `crates/mk_engine/tests/island_life_acceptance.rs`, planetary topology hash in `crates/mk_engine/tests/topology_hash_baseline.rs`). Digests are only updated deliberately when behaviour intentionally changes and all realism/conservation audits pass.
- **Build Profile Optimization:** `Cargo.toml` sets `opt-level = 2` for `mk_core`, `mk_engine`, `mk_island`, and serialization/hashing crates (`serde`, `serde_json`, `bincode`, `blake3`, `flate2`, `rand_chacha`, etc.) in `[profile.dev]` so fast-tier tests stay fast without slowing Bevy builds; `[profile.bench]` disables LTO (`lto = false`, `codegen-units = 16`) for fast `--release` test linking.
- **Feature-Gated Architectural Proofs:** `mk_engine` has `construction-counters` feature to prove island runs never construct planetary `WorldState`.

**Node.js:**
- Dashboard tests (`apps/island/tests/backend-auth.test.mjs`, `scripts/tests/town_compat.test.mjs`) dynamically import the shipped ES modules (`apps/island/static/app.js`) with lightweight `globalThis` stubs (`location`, `window`, `localStorage`, `sessionStorage`, `fetch`) using cache-busting query params (`?isolation-test=N`) or `data:text/javascript` URLs.
- `services/computer-service/test/service.test.js` uses `node:test` with an ephemeral Express HTTP server (`listen(0)`) and injected mock `gmail`/`search` service objects to test route status codes, MIME encoding, and token auth without external network calls.

**Python:**
- `scripts/tests/test_sync_maerken_upstream.py` creates isolated throwaway `git` repositories in `tempfile.TemporaryDirectory()` to test `--check` and `--apply` modes of `scripts/sync_maerken_upstream.py`.
- `scripts/tests/test_ci_disk_budget.py` and `test_ci_rust_profile.py` parse `.github/workflows/ci.yml` directly to guard CI resource/disk-budget invariants.

## Mocking & Fixtures

**What is Mocked vs Real:**
- **Rust:** Prefer real subsystems, `tempfile::tempdir()`, and small deterministic profiles (`IslandProfile::test_small()`) over mocks. External HTTP services (`computer-service`) are tested via local loopback/mock servers in `crates/mk_engine/tests/island_computer_service.rs`.
- **Node.js:** Browser globals (`localStorage`, `fetch`) and external Google/DuckDuckGo APIs (`gmail`, `search` in `services/computer-service/test/service.test.js`) are stubbed in-memory; HTTP routing and MIME formatting run through real code.
- **Shared Fixtures:** `fixtures/human/`, `fixtures/island/` (`default_scenario.json`, `canon.json`), and `fixtures/reference/` (climate, ecology, human realism reference packs).

## Coverage

- No automated line-coverage threshold or coverage tool is enforced in `.github/workflows/ci.yml`. Quality gates rely on conservation/balance audits, pinned canonical digests, reference-pack acceptance tests, and end-to-end smoke scripts.

---

*Testing analysis: 2026-12-02*
*Update when patterns change*
