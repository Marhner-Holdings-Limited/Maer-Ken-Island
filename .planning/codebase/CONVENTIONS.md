# Coding Conventions

**Analysis Date:** 2026-12-02

## Naming Patterns

**Files:**
- Rust modules and integration tests use `snake_case.rs` (e.g., `crates/mk_engine/src/io/encryption.rs`, `crates/mk_engine/tests/island_life_acceptance.rs`, `apps/island/src/serve/projection.rs`).
- Multi-file Rust modules use `mod.rs` inside a `snake_case` directory (e.g., `crates/mk_core/src/flux/mod.rs`, `apps/island/src/serve/mod.rs`).
- Rust crates and apps use `mk_*` prefix for core/domain libraries (`mk_core`, `mk_engine`, `mk_interventions`, `mk_island`, `mk_civilisation`, `mk_island_api`, `mk_island_client`) and descriptive `snake_case` names for apps (`island`, `island_ui`, `island_preview`); binaries use either `snake_case` (`island_humans`, `island_bench`) or `kebab-case` (`island-ui`, `maer-gateway`).
- Web dashboard JS/ESM modules and tests use `kebab-case` (`apps/island/static/cell-details.mjs`, `apps/island/tests/backend-auth.test.mjs`) or `snake_case` (`scripts/tests/town_compat.test.mjs`).
- Node service (`services/computer-service/`) uses `PascalCase.js` for service classes (`src/GmailService.js`, `src/WebSearchService.js`) and `kebab-case` or `camelCase` for routes/tests (`src/routes/computer.js`, `test/service.test.js`).
- Python scripts and tests use `snake_case.py` for library/unittest modules (`scripts/sync_maerken_upstream.py`, `scripts/tests/test_sync_maerken_upstream.py`) and `kebab-case.py` for standalone integration scripts (`scripts/test-agent-gateway.py`).

**Functions:**
- Rust functions and methods use `snake_case` (`build_spawned_human`, `step_climate_on`, `parse_storage_key`).
- Rust slow/deep test functions use mandatory prefixes `slow_` and `deep_` to match `libtest` substring filters (`slow_a_week_on_the_island_matches_the_reference_packs`, `deep_test_verification_horizon_1kyr_benchmark`).
- JavaScript functions use `camelCase` (`rememberToken`, `readIfAvailable`, `buildRawMessage`).
- Python functions use `snake_case` (`coastal_route`, `move_upstream_on`).

**Variables:**
- Rust local variables use `snake_case`; constants and static items use `UPPER_SNAKE_CASE` (`WEEK_DIGEST`, `SPAWN_HUMAN_EPOCH`, `O2_PER_CARBON`).
- JavaScript variables use `camelCase` and module-level constants use `UPPER_SNAKE_CASE` (`TOKEN_ORIGIN_KEY`).
- Python variables use `snake_case` and module-level constants use `UPPER_SNAKE_CASE` (`ROOT`, `BIN`, `WORKFLOW`).

**Types:**
- Rust structs, enums, and traits use `PascalCase` (`EncryptionManager`, `IslandLife`, `VolcanismGeometry`, `GridTopology`).
- Rust enum variants use `PascalCase` (`EncryptionError::InvalidKey`, `Error::Insufficient`).

## Code Style

**Formatting:**
- **Rust:** `rustfmt` pinned via `rust-toolchain.toml` (`channel = "1.97.0"`, components `rustfmt`, `clippy`). Enforced in CI via `cargo fmt --all -- --check` in `.github/workflows/ci.yml`. No custom `rustfmt.toml` overrides default `rustfmt` style.
- **JavaScript / Python:** Standard 2-space indentation in JS (`apps/island/static/*.js`, `services/computer-service/`), 4-space indentation in Python (`scripts/`). No Prettier/Black config files at repo root.

**Linting:**
- **Rust:** `clippy` enforced with `-D warnings` in CI (`cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings` and `cargo clippy -p island_ui --all-targets --locked -- -D warnings`).
- Workspace lints in `Cargo.toml` (`[workspace.lints.cargo]`): `non_kebab_case_bins = "allow"`, `missing_lints_inheritance = "allow"`, `unused_dependencies = "allow"`. Most crates inherit `[lints] workspace = true` (note: `crates/mk_civilisation/Cargo.toml` currently omits `[lints] workspace = true`).
- Safety-critical/boundary crates (`crates/mk_island_api/src/lib.rs`, `crates/mk_island_client/src/lib.rs`, `apps/island_ui/src/lib.rs`) enforce `#![forbid(unsafe_code)]`.
- **JavaScript:** Syntax-checked in CI (`node --check` on `apps/island/static/*.js` copied as `.mjs` and `apps/island/static/cell-details.mjs`, `apps/island/static/app.js`).

## Import Organization

**Rust:**
- Group `use` statements cleanly; `rustfmt` normalizes ordering. Typically standard library (`std::*`), workspace/external crates (`mk_core::*`, `serde::*`, `tokio::*`), and crate-local modules (`crate::*` or `super::*`).
- Workspace dependencies are centralized in root `Cargo.toml` under `[workspace.dependencies]` and referenced with `<dep>.workspace = true` in crate manifests.

**JavaScript (ESM):**
- `"type": "module"` in `services/computer-service/package.json` and `.mjs` extensions for ES module helpers/tests in `apps/island/`.
- Node built-in imports use the `node:` prefix (`import test from 'node:test'`, `import assert from 'node:assert/strict'`, `import { readFile } from 'node:fs/promises'`).

**Python:**
- Uses `from __future__ import annotations` in test modules (`scripts/tests/test_sync_maerken_upstream.py`), standard library imports grouped alphabetically, followed by local script imports (with `sys.path.insert` when importing from `scripts/`).

## Error Handling

**Rust Patterns:**
- Domain and I/O errors return `Result<T, E>` using typed error enums rather than panicking in library/server code.
- `thiserror::Error` is used for structured error types in `crates/mk_engine` and `crates/mk_interventions` (e.g., `crates/mk_engine/src/regional/inventory.rs`, `crates/mk_engine/src/humans/computer_bridge.rs`, `crates/mk_engine/src/world_integration.rs`).
- Manual `std::fmt::Display` + `std::error::Error` + `From<std::io::Error>` implementations are also used where lightweight error enums are preferred (`crates/mk_engine/src/io/encryption.rs`).
- `crates/mk_civilisation/src/lib.rs` uses a compact domain `Error` enum (`Invalid`, `Duplicate`, `Unknown`, `Insufficient`, `Forbidden`, `State`) with checked arithmetic (`checked_mul`, `checked_add`) and `Result<_, Error>` returns.
- Persistence and storage operations validate inputs and fail closed rather than silently degrading (e.g., `HumanStorage::try_new` refuses to write plaintext when a storage key is missing; `save_island_snapshot` writes atomically via temp file + `fsync` + rename).

**JavaScript / Node:**
- Custom error subclasses extend `Error` (e.g., `MessageFormatError` in `services/computer-service/src/GmailService.js`).
- Browser/dashboard fetch helpers (`apps/island/static/app.js`) explicitly reject redirects (`redirect: 'error'`), validate origin-bound paths before `fetch`, and distinguish `404` optional-endpoint absence from `401`/`500`/network failures (`readIfAvailable`).

## Logging

**Rust:**
- Uses `tracing` (`tracing::{info, warn, error, debug}`) and `tracing-subscriber` (with `env-filter`) across `crates/mk_engine` (`src/main.rs`, `src/world_integration.rs`, `src/humans/mod.rs`, `src/regional/life.rs`, `src/regional/human_store.rs`, `src/io/human_storage.rs`).
- Structured fields are preferred in `tracing` calls (e.g., `tracing::warn!(agent = %agent_id, error = %e, "...")`).

## Comments

**When to Comment:**
- **File/Module Headers:** Core modules (`crates/mk_core/src/lib.rs`, `crates/mk_core/tests/determinism.rs`) use structured `Purpose / Invariants / Failure Modes / Debug Notes` block comments; newer modules (`apps/island_ui/src/lib.rs`, `apps/island/src/serve/mod.rs`, `crates/mk_civilisation/src/lib.rs`) use `//!` module doc comments explaining architectural boundaries and invariants.
- **Why over What:** Comments explain design rationale, physical units, upstream provenance (`UPSTREAM.md`), or historical failure modes (e.g., `apps/island/tests/common/mod.rs` documenting why `SimSpeed::Times(600)` is used, `crates/mk_engine/tests/island_life_acceptance.rs` documenting every `WEEK_DIGEST` re-pin).
- **No Unrelated Edits:** Existing docstrings and comments are preserved; upstream-imported files under `crates/mk_core`, `crates/mk_engine`, and `crates/mk_interventions` track divergences in `UPSTREAM.md` and `docs/island/DEVIATIONS.md`.

## Function & Module Design

**Determinism & Domain Discipline:**
- Simulation state and RNG streams must be deterministic across runs and processes: use `mk_core::rng` (`RngRegistry`, `RngKey`, `rand_chacha`) and `BTreeMap`/`BTreeSet` rather than non-deterministic `HashMap` iteration when state is hashed or serialized (see `crates/mk_civilisation/src/lib.rs`, `crates/mk_engine/src/regional/life.rs`).
- Physical and cognitive quantities use `f64`/`f32` (with `serde_json` `float_roundtrip` enabled in root `Cargo.toml`).
- **Headless / Renderer Split:** `apps/island` must never depend on `bevy` (enforced in CI via `cargo tree -p island`), and `apps/island_ui/src/lib.rs` keeps all non-window logic independent of GPU adapter detection (tested by `adapter_independence::nothing_that_builds_a_frame_asks_what_it_is_drawn_on`).
- **Single Authoritative Wire Schema:** `crates/mk_island_api` defines shared HTTP/JSON DTOs used by both `apps/island` and `crates/mk_island_client` / `apps/island_ui`.

---

*Convention analysis: 2026-12-02*
*Update when patterns change*
