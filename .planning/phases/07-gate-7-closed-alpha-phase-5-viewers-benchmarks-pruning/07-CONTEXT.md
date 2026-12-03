# Phase 7: Gate 7 Closed Alpha + Phase 5 Viewers, Benchmarks & Pruning - Context

**Gathered:** 2026-12-03
**Status:** Complete
**Mode:** Autonomous audit & verification over committed implementation (`430dbef..48c1798`)

<domain>
## Phase Boundary

Deliver end-to-end REST/Python SDK/MCP closed-alpha flows (`VIEW-01`), remaining Phase 4b/5 Vanilla ESM web dashboard inspectors (`VIEW-02`), Bevy `0.19` 3D desktop viewer inspectors with `apps/island` Bevy-free and `RUSTSEC-2026-0344` features disabled (`VIEW-03`), `12 km / 2 km` resolution-gate benchmarks, `UPSTREAM.md` sync hygiene, and `construction-counters` pruning verification (`VIEW-04`), plus non-sensitive `Native` vs. `External` badges and lineage tree explorer (`VIEW-05`).

</domain>

<decisions>
## Implementation Decisions

### Closed Alpha SDK/MCP & One-Way Viewers
- `sdk/python/maer_world.py`, `sdk/python/maer_mcp.py`, and `sdk/python/maer_schema.py` expose 12 hybrid endpoints and `settle_deceased_estate` with Pydantic v2 validation.
- `apps/island/static/{lineage-tree.mjs,island.*,people.*,style.css}` and `apps/island_ui/src/civilisation_inspector.rs` consume read-only `IslandProjection` (`crates/mk_island_api/src/wire.rs`) with zero mutation back-edges.
- `apps/island_ui/Cargo.toml` keeps `ktx2`, `tonemapping_luts`, `bevy_audio`, and `bevy_gilrs` disabled.

</decisions>

<specifics>
## Specific Ideas

None.

</specifics>

<deferred>
## Deferred Ideas

None.

</deferred>
