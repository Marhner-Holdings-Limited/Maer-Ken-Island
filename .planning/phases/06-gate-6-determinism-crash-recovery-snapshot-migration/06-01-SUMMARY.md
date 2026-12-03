---
phase: 06-gate-6-determinism-crash-recovery-snapshot-migration
plan: 01
subsystem: determinism-and-recovery
tags: [determinism, blake3, replay, atomic-write, bounded-snapshots, provenance, detr-01, detr-02, detr-03, detr-04]
requires:
  - phase: 05-gate-5-social-family-consent-lineage-lifecycle
    provides: Full hybrid social, work, and economy command streams
provides:
  - Speed-independent mixed native+external blake3 replay determinism
  - Atomic temp+parent-fsync persistence, 64 MiB replay cap, fail-closed .mks checks, bounded SQLite snapshots
  - Secret-scrubbed causal provenance export API
affects: [phase-07, phase-08, phase-09]
tech-stack:
  added: []
  patterns: [atomic-fsync-write, bounded-sqlite-checkpoint, secret-scrubbed-provenance]
key-files:
  created:
    - crates/mk_engine/src/regional/provenance.rs
    - crates/mk_engine/tests/hybrid_determinism_recovery.rs
    - crates/mk_civilisation/tests/bounded_replay.rs
  modified:
    - crates/mk_engine/src/regional/replay.rs
    - crates/mk_engine/src/regional/life.rs
    - crates/mk_civilisation/src/store.rs
    - apps/island/src/serve/server.rs
key-decisions:
  - "Enforce 64 MiB hard cap on offline replay/provenance serialization and use atomic exclusive temp writes + parent-dir fsync"
requirements-completed: [DETR-01, DETR-02, DETR-03, DETR-04]
completed: 2026-12-03
---

# Phase 6 Summary: Gate 6 Determinism, Crash Recovery & Snapshot Migration

Verified `DETR-01`..`DETR-04` across `crates/mk_engine/src/regional/provenance.rs`, `crates/mk_engine/tests/hybrid_determinism_recovery.rs`, `crates/mk_civilisation/tests/bounded_replay.rs`, `apps/island/tests/portal_security.rs`, and `--release` `WEEK_DIGEST`.

## Verification Results
- `cargo test --locked -p mk_engine --test hybrid_determinism_recovery`: **passed** (3/3 inside the 33-test hybrid suite)
- `cargo test --locked -p mk_civilisation`: **50 passed** (including `bounded_replay` 4/4)
- `cargo test --locked -p island --test portal_security`: **passed** (part of 49 passed `island` integration tests)
- `cargo test --release --locked -p mk_engine --test island_life_acceptance slow_a_week_on_the_island_matches_the_reference_packs -- --ignored --nocapture`: **1 passed** (`92.70s`)
