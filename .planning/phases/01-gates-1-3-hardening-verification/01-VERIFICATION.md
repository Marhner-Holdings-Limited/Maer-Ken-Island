---
phase: 01-gates-1-3-hardening-verification
status: passed
requirements: [EMBD-01, EMBD-02, EMBD-03, EMBD-06]
verified: 2026-12-03
---

# Phase 1 Verification Report: Gates 1–3 Hardening & Verification

## Goal Assessment
Phase 1 goal — verifying and hardening hybrid embodiment bindings, account-to-inhabitant separation, native autonomy protection, deterministic `SafeSurvival` disconnect/reconnect behavior, and the MCP 2.0 + Pydantic v2 boundary — is **verified** for all targeted Phase 1 components.

## Requirement Coverage

| Requirement | Status | Evidence |
|-------------|--------|----------|
| **EMBD-01** | Verified (debug + MCP) | `crates/mk_engine/src/regional/embodiment.rs` (`validate_against_humans` L375–470), `crates/mk_engine/tests/hybrid_embodiment.rs` (`native_only_island_digest_is_unchanged_when_no_embodiments_exist`, `corrupt_embodiment_snapshots_and_secret_free_logs_are_enforced`), `topology_hash_baseline` (1/1 passed), `hybrid_actions` (5/5 passed), `embodiment_migration` (1/1 passed), `test_phase1_mcp_eval.py` (2/2 passed), `test-agent-mcp.py` (PASS). |
| **EMBD-02** | Verified | `CognitionProvider::{Native, External}` in `crates/mk_engine/src/regional/embodiment.rs`; `Store::rotate_credential` & `Store::revoke` in `crates/mk_civilisation/src/store.rs` verified by `embodiment_migration` (`existing_database_migrates_and_binds_identities_safely` 1/1 passed) and `hybrid_embodiment` (`revocation_mortality_and_independent_native_offspring`). |
| **EMBD-03** | Verified | `is_protected_founder` (L198–201) & `IslandLife::admit_external_account` (L623–638) in `crates/mk_engine/src/regional/embodiment.rs`; `Store::bind_embodiment` (L789–794) in `crates/mk_civilisation/src/store.rs`; verified by `case_insensitive_founder_and_native_name_protection_rejects_external_takeover` and `embodiment_migration`. |
| **EMBD-06** | Verified | `DisconnectFallbackPolicy::SafeSurvival` in `crates/mk_engine/src/regional/embodiment.rs`; verified by `safe_survival_is_speed_independent_and_keeps_revoked_body_alive` and `external_intentions_and_disconnect_reconnect_preserve_identity_and_determinism` in `hybrid_embodiment` (7/7 passed). |

## Observed Checks
- `cargo fmt --all -- --check`: **PASS** (exit 0)
- `! cargo tree -p island | grep -qi bevy`: **PASS** (`PASS: island is Bevy-free`)
- `embodiment_migration` (precompiled debug binary): **1/1 passed** (`0.07s`)
- `hybrid_embodiment` (precompiled debug binary): **7/7 passed** (`4.28s`)
- `hybrid_actions` (precompiled debug binary): **5/5 passed** (`8.78s`)
- `topology_hash_baseline` (precompiled debug binary): **1/1 passed** (`0.36s`)
- `.venv/bin/python -m unittest scripts/tests/test_phase1_mcp_eval.py -v`: **2/2 passed** (`0.010s`, 15 offline dataset cases + tool allowlist + secret redaction)
- `.venv/bin/python scripts/test-agent-mcp.py`: **PASS** (`PASS: MCP stdio discovery, authenticated read, exactly-once transfer, safe errors`)
- `.venv/bin/python -m unittest discover -s scripts/tests -v`: **15/17 passed**; 2 pre-existing unrelated CI workflow string assertions (`test_ci_disk_budget.py`, `test_ci_rust_profile.py`) failed because uncommitted `.github/workflows/ci.yml` includes `--locked`.

## Deferred Heavy Checks (Per User Minimal-Build/Test Instruction)
- `cargo test --release -p mk_engine --test island_life_acceptance -- --ignored slow_a_week_on_the_island_matches_the_reference_packs` — deferred (`target/release/` not built).
- `cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings` — deferred.
- `cargo test --workspace --exclude island_ui` — deferred in favor of targeted Phase 1 test binaries.
