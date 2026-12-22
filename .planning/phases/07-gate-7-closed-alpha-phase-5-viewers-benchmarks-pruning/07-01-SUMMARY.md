---
phase: 07-gate-7-closed-alpha-phase-5-viewers-benchmarks-pruning
plan: 01
subsystem: sdk-viewers-and-benchmarks
tags: [python-sdk, mcp, web-dashboard, bevy, render-smoke, island-bench, view-01, view-02, view-03, view-04, view-05]
requires:
  - phase: 06-gate-6-determinism-crash-recovery-snapshot-migration
    provides: Stable IslandProjection and provenance/replay APIs
provides:
  - End-to-end closed-alpha Python SDK and stdio MCP adapter
  - Phase 4b/5 web and Bevy 3D inspectors with Native/External badges and lineage tree explorer
  - Measured 12 km / 2 km release island_bench baseline and Bevy X11 render/interaction smoke receipts
affects: [phase-08, phase-09]
tech-stack:
  added: []
  patterns: [one-way-projection, lavapipe-xvfb-smoke, resolution-gate-benchmark]
key-files:
  created:
    - apps/island/static/lineage-tree.mjs
    - apps/island_ui/src/civilisation_inspector.rs
    - benchmarks/2026-12-03-hybrid-release-baseline.json
  modified:
    - sdk/python/maer_world.py
    - sdk/python/maer_mcp.py
    - sdk/python/maer_schema.py
    - crates/mk_island_api/src/wire.rs
    - benchmarks/README.md
key-decisions:
  - "Keep apps/island Bevy-free and apps/island_ui ktx2/tonemapping_luts/bevy_audio/bevy_gilrs disabled"
  - "Force Mesa lavapipe ICD during Xvfb headless smoke tests on hosts with discrete GPUs lacking DRI3"
requirements-completed: [VIEW-01, VIEW-02, VIEW-03, VIEW-04, VIEW-05]
completed: 2026-12-03
---

# Phase 7 Summary: Gate 7 Closed Alpha + Phase 5 Viewers, Benchmarks & Pruning

Verified `VIEW-01`..`VIEW-05` including Python SDK/MCP (`23/23` + MCP E2E), Vanilla ESM web dashboard (`73/73` + `12/12`), Bevy `island_ui` (`107/107` + `render-smoke.sh` island/estate + `interaction-smoke.sh`), `island_allocation_bounds` (`1/1`), and `12 km / 2 km` `island_bench` baseline (`83.14 tps`, `709 MiB` `VmHWM`).
