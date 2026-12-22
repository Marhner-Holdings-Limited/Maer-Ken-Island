# Phase 6: Gate 6 Determinism, Crash Recovery & Snapshot Migration - Context

**Gathered:** 2026-12-03
**Status:** Complete
**Mode:** Autonomous audit & verification over committed implementation (`e1fabe2..48c1798`)

<domain>
## Phase Boundary

Prove bit-identical `blake3` replay hashes across simulation speeds with zero live external inference (`DETR-01`), speed-independent disconnect/reconnect determinism and step-level conservation (`DETR-02`), atomic crash recovery, 64 MiB replay cap, fail-closed `.mks` migration, and bounded SQLite snapshots (`DETR-03`), and secret-scrubbed causal provenance export (`DETR-04`).

</domain>

<decisions>
## Implementation Decisions

### Replay, Atomic Recovery & Causal Provenance
- `crates/mk_engine/src/regional/provenance.rs` implements `export_causal_provenance_json_bounded`, `atomic_write_with_parent_fsync`, and the `64 MiB` cap (`MAX_REPLAY_BYTES`) with bearer/storage-key/prompt redaction.
- `crates/mk_civilisation/src/store.rs` replaces unbounded full-log SQLite replay with bounded snapshots + incremental replay (`bounded_replay.rs`).
- `GET /api/world/provenance` in `apps/island/src/serve/server.rs` exposes scrubbed causal provenance behind token auth.

</decisions>

<specifics>
## Specific Ideas

None.

</specifics>

<deferred>
## Deferred Ideas

None.

</deferred>
