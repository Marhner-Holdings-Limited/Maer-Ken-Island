---
phase: 06-gate-6-determinism-crash-recovery-snapshot-migration
status: passed
requirements: [DETR-01, DETR-02, DETR-03, DETR-04]
verified: 2026-12-03
---

# Phase 6 Verification Report: Gate 6 Determinism, Crash Recovery & Snapshot Migration

## Goal Assessment
Phase 6 goal — bit-identical `blake3` replay hashes with zero live external inference, speed-independent disconnect/reconnect determinism, atomic crash recovery with bounded replay/snapshots, and credential-free causal provenance export — is **verified** (`DETR-01`..`DETR-04`).

## Requirement Coverage

| Requirement | Status | Implementation & Observed Evidence |
|-------------|--------|------------------------------------|
| **DETR-01** | Verified | `crates/mk_engine/tests/hybrid_determinism_recovery.rs` (`speed_independent_mixed_native_external_digests_and_replay_match_across_chunk_sizes`) + `--release` `WEEK_DIGEST` (`1 passed`, `92.70s`). |
| **DETR-02** | Verified | `mixed_native_external_step_conservation_audits_close_every_step` + `speed_independent_mixed_native_external_digests_and_replay_match_across_chunk_sizes`. |
| **DETR-03** | Verified | `crates/mk_engine/src/regional/provenance.rs` (`atomic_write_with_parent_fsync`, 64 MiB cap), `crates/mk_engine/tests/hybrid_determinism_recovery.rs` (`atomic_snapshot_recovery_replay_cap_and_secret_free_provenance`), `apps/island/tests/portal_security.rs` (`replay_cap_enforces_64_mib_limit_and_writes_nothing_when_exceeded`), `crates/mk_civilisation/tests/bounded_replay.rs` (4/4). |
| **DETR-04** | Verified | `export_causal_provenance_json_bounded` in `crates/mk_engine/src/regional/provenance.rs`, `GET /api/world/provenance` in `apps/island/src/serve/server.rs`, verified by `provenance_scrubs_bearer_tokens_hashes_storage_keys_and_private_urls`. |

## Observed Checks
- `cargo test --locked -p mk_engine` (11 hybrid/topology suites including `hybrid_determinism_recovery` 3/3): **33 passed, 1 ignored** (`102.68s`)
- `cargo test --locked -p mk_civilisation`: **50 passed** (`0.95s`)
- `cargo test --locked -p island --test portal_security --test schema --test serve --test client`: **49 passed** (`35.60s`)
- `cargo test --release --locked -p mk_engine --test island_life_acceptance slow_a_week_on_the_island_matches_the_reference_packs -- --ignored --nocapture`: **1 passed** (`92.70s`)
