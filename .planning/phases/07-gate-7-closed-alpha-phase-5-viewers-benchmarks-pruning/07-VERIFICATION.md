---
phase: 07-gate-7-closed-alpha-phase-5-viewers-benchmarks-pruning
status: passed
requirements: [VIEW-01, VIEW-02, VIEW-03, VIEW-04, VIEW-05]
verified: 2026-12-03
---

# Phase 7 Verification Report: Gate 7 Closed Alpha + Phase 5 Viewers, Benchmarks & Pruning

## Goal Assessment
Phase 7 goal — end-to-end closed-alpha REST/SDK/MCP execution, Phase 4b/5 web & Bevy 3D inspectors with `Native`/`External` badges and lineage tree explorer, Bevy-free backend, `12 km / 2 km` benchmarks, `UPSTREAM.md` sync hygiene, and `construction-counters` verification — is **verified** (`VIEW-01`..`VIEW-05`).

## Requirement Coverage

| Requirement | Status | Implementation & Observed Evidence |
|-------------|--------|------------------------------------|
| **VIEW-01** | Verified | `sdk/python/{maer_world.py,maer_mcp.py,maer_schema.py}` verified by `.venv/bin/python -m unittest discover -s scripts/tests -v` (**23 passed**) and `.venv/bin/python scripts/test-agent-mcp.py` (**PASS**). |
| **VIEW-02** | Verified | `apps/island/static/{lineage-tree.mjs,island.*,people.*,style.css}` verified by `node --test apps/island/tests/*.test.mjs` (**73 passed**), `node --test scripts/tests/*.test.mjs` (**12 passed**), and `node --check` (**PASS**). |
| **VIEW-03** | Verified | `apps/island_ui/src/{civilisation_inspector.rs,inspectors.rs,main.rs,scene.rs}` (`cargo test --locked -p island_ui`: **107 passed** in `3.71s`), `! cargo tree -p island | grep -qi bevy` (**PASS**), `apps/island_ui/Cargo.toml` (`ktx2`/`tonemapping_luts`/`bevy_audio`/`bevy_gilrs` disabled), `render-smoke.sh` (island: `10414` colours; estate: `6707` colours, `48` models), and `interaction-smoke.sh` (drag `39.94%`, scroll `59.00%`, `e` `61.44%`, `i` `61.60%`, estate click `61.61%`). |
| **VIEW-04** | Verified | `benchmarks/2026-12-03-hybrid-release-baseline.json` (`12 km / 2 km`, `83.14 tps`, `12.03 ms/tick`, `709 MiB` `VmHWM`, `speedup 1.008x`), `test_sync_maerken_upstream.py` (in `23/23` Python suite), `island_allocation_bounds` (`--features construction-counters`, **1 passed** in `27.38s`). |
| **VIEW-05** | Verified | `Native`/`External` badges and interactive lineage tree verified in `apps/island/tests/lineage-and-badges.test.mjs`, `apps/island_ui/tests/civilisation_inspector.rs`, and `apps/island/tests/schema.rs` (**4 passed**). |
