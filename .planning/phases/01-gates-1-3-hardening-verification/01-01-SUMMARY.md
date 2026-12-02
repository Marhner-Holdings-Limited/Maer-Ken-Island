---
phase: 01-gates-1-3-hardening-verification
plan: 01
subsystem: embodiment-and-store
tags: [rust, embodiment, sqlite, determinism, security]
requires: []
provides:
  - Case-insensitive founder protection (Gem-D / Gem-K) and native inhabitant collision guard in IslandLife::admit_external_account
  - Snapshot validation bounds for MAX_RECENT_COMMAND_IDS, duplicate command IDs, and inactive pending intentions
  - Store::bind_embodiment founder protection (StoreError::Domain(Error::Forbidden))
  - Regression tests for hybrid embodiment, SafeSurvival speed independence, and SQLite credential rotation/founder guards
affects:
  - crates/mk_engine/src/regional/embodiment.rs
  - crates/mk_engine/tests/hybrid_embodiment.rs
  - crates/mk_civilisation/src/store.rs
  - crates/mk_civilisation/tests/embodiment_migration.rs
requirements-completed: [EMBD-01, EMBD-02, EMBD-03, EMBD-06]
status: complete
completed: 2026-12-03
---

# Plan 01-01 Summary: Rust Embodiment, Store & Determinism Hardening

## What Was Hardened
- **`crates/mk_engine/src/regional/embodiment.rs`**:
  - `is_protected_founder` (L198–201) performs case-insensitive trimmed matching against `"gem-d"` and `"gem-k"`.
  - `IslandLife::admit_external_account` (L623–638) rejects both founder name variants and case-insensitive collisions against existing `CognitionProvider::Native` inhabitants with `EmbodimentError::ProtectedNativeInhabitant`.
  - `EmbodimentRegistry::validate_against_humans` (L402–431) enforces `recent_command_ids.len() <= MAX_RECENT_COMMAND_IDS`, rejects duplicate or malformed `recent_command_ids`, and rejects `pending_intention.is_some()` when `binding.state` is not `EmbodimentState::ActiveConnected`.
- **`crates/mk_civilisation/src/store.rs`**:
  - `Store::bind_embodiment` (L789–794) rejects `"gem-d"` / `"gem-k"` (case-insensitive, trimmed) with `StoreError::Domain(Error::Forbidden)`.
- **`crates/mk_engine/tests/hybrid_embodiment.rs`**:
  - Added regression coverage for case-insensitive founder/native protection (`case_insensitive_founder_and_native_name_protection_rejects_external_takeover`), tick-driven speed-independent `SafeSurvival` and revoked living-body survival (`safe_survival_is_speed_independent_and_keeps_revoked_body_alive`), and corrupt snapshot / secret-free log invariants (`corrupt_embodiment_snapshots_and_secret_free_logs_are_enforced`).
- **`crates/mk_civilisation/tests/embodiment_migration.rs`**:
  - Added `rotate_credential` non-duplication check and `bind_embodiment` founder rejection (`"Gem-D"`, `"gem-k"`).

## Verification Results (Observed)
Ran against precompiled debug test binaries (timestamps newer than source edits) to minimize build time per user instruction:
- `cargo fmt --all -- --check`: **PASS** (exit 0)
- `embodiment_migration`: **1/1 passed** (`0.07s`)
- `hybrid_embodiment`: **7/7 passed** (`4.28s`, includes `native_only_island_digest_is_unchanged_when_no_embodiments_exist`)
- `hybrid_actions`: **5/5 passed** (`8.78s`)
- `topology_hash_baseline`: **1/1 passed** (`0.36s`)

## Deferred Checks (Per User Minimal-Build/Test Instruction)
- `cargo test --release -p mk_engine --test island_life_acceptance -- --ignored slow_a_week_on_the_island_matches_the_reference_packs` (`target/release/` not built)
- `cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings`
