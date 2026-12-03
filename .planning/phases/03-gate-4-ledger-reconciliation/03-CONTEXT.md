# Phase 3: Gate 4 Ledger Reconciliation (`mk_civilisation` → `mk_engine::regional`) - Context

**Gathered:** 2026-12-03
**Status:** Complete
**Mode:** Autonomous audit & verification over committed implementation (`2d026cc..48c1798`)

<domain>
## Phase Boundary

Consolidate all economic, property, and physical work state into `mk_engine::regional` with zero parallel SQLite ledgers, zero synthetic stock, and one unified `TimedActionRequest` pipeline (`ECON-01`, `ECON-02`).

</domain>

<decisions>
## Implementation Decisions

### Single Authoritative Ledger & One-Time Gateway Import
- `GatewayReconciliationSnapshot::to_import` in `crates/mk_civilisation/src/store.rs` exports wire-exact `GatewayReconciliationImport` payloads consumed by `IslandLife::reconcile_gateway_ledger` in `crates/mk_engine/src/regional/society.rs`.
- Once reconciled, `mk_civilisation` records a `ReconciliationMarker` and returns HTTP `409 Conflict` on parallel ledger mutations while keeping identity and credential endpoints active.

### Unified Timed Action Pipeline
- Both `CognitionProvider::Native` and `CognitionProvider::External` route physical work (`TravelLand`, `BuildVessel`, `TravelSea`, `Fish`, `HarvestForest`, `MinePlacer`, `ProcessCharcoal`, `ConstructStructure`, `ConsumeFood`, `ConsumeWater`, `WorkEnterpriseShift`) through `crates/mk_engine/src/regional/actions.rs::TimedActionRequest`.

</decisions>

<specifics>
## Specific Ideas

None — existing implementation audited directly against `ECON-01` and `ECON-02`.

</specifics>

<deferred>
## Deferred Ideas

None.

</deferred>
