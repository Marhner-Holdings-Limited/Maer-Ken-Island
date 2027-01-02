## Hybrid Civilisation & Phase 4b/5/7/8/9 Consolidated Status — 3 December 2026 (commit `035bb33`)

- **Phase 1 (Gates 1–3 hardening):** verified (`embodiment_migration` 1/1, `hybrid_embodiment` 7/7, `hybrid_actions` 5/5, `topology_hash_baseline` 1/1, `test_phase1_mcp_eval.py` 2/2, `test-agent-mcp.py` PASS, Bevy-free `apps/island`).
- **Phase 2 (`EMBD-04`, `EMBD-05`):** verified (`children_do_not_do_adult_actions` 1/1, `hybrid_child_entry` 2/2, `minor_protection` 2/2, `hybrid_embodiment` 7/7, `hybrid_society` 3/3, `hybrid_actions` 5/5, `test_phase2_minor_protection.py` + `test_phase1_mcp_eval.py` 3/3).
- **Gates 4–9 & Phase 4b/7/8 fast verification passes (2026-12-03):**
  - Gate 4 & Phase 4b (`ECON-01`..`ECON-05`): `mk_civilisation` reconciliation export + SQLite freeze + `/v1/operator/reconcile*` (`ledger_reconciliation` 6/6, `embodiment_migration` 1/1, `maer-gateway` 2/2 — **9/9**); `GasStore::deliver_to_town_use`, `IndustryChain::settle_gas_delivery`, `FoodTimberEstate::step_and_settle` wired inside `IslandLife::audited`, `town_work` resident eligibility (`hybrid_industry_town` 3/3, `hybrid_society` 3/3).
  - Gate 5 (`SOCL-01`..`SOCL-05`): `regional/social_lifecycle.rs` wired into `regional/{mod,commands,replay,life,provenance}.rs` and `apps/island/src/serve/{projection,sim}.rs` (`hybrid_social_lineage` 4/4).
  - Gates 6 & 8 (`DETR-01`..`DETR-04`, `PORT-01`..`PORT-06`): `regional/provenance.rs`, `apps/island/src/serve/{auth,rate_limit,mod,server}.rs` (`portal_security` **9/9** in `18.35s` including `hybrid_world_http_routes_enforce_auth_and_queue_canonical_commands`, `island --lib` **67/67** + 1 ignored in `164.93s`, `hybrid_determinism_recovery` 3/3).
  - Gate 7 & 9 (`VIEW-01`..`VIEW-05`, `VALD-01`, `VALD-03`, `VALD-04`): Python closed-alpha SDK/MCP (`.venv/bin/python -m unittest discover -s scripts/tests -v` **23/23** including `settle_deceased_estate` and 12-endpoint loopback HTTP + secret-redaction coverage), Vanilla ESM web dashboard (`node --test apps/island/tests/*.test.mjs` **73/73**, `node --test scripts/tests/*.test.mjs` **12/12**, `node --check` on `apps/island/static/*.js`/`.mjs` **PASS**, `pages.rs` asset wired), Bevy `apps/island_ui/src/civilisation_inspector.rs` + `mk_island_api::wire::Person` (`schema` **4/4** in `0.00s`, `cargo test --locked -p island_ui` **107/107** [97 lib in `0.39s`, 6 bin in `0.00s`, 1 `civilisation_inspector` in `0.00s`, 3 `reading_an_island` in `4.59s`], `cargo clippy --locked -p island -p island_ui --all-targets -- -D warnings` **PASS**, `cargo fmt -p island -p island_ui -p mk_engine -- --check` **PASS**, Bevy-free `island` **PASS**), `island_allocation_bounds` (`--features construction-counters`, **1/1** in `29.12s`), `check-repository.py` (**PASS**, 24 landing pages), `hybrid_disaster_recovery` (2/2), `hybrid_multigen_validation` (1/1 + 1 ignored), `topology_hash_baseline` (1/1).
- **Release, Slow, Render, Benchmark & Audit Verification (2026-12-03, `48c1798` + `WEEK_DIGEST` re-pin):**
  - `--release` `slow_a_year_of_island_weather_matches_the_reference_packs`: **1/1 passed** (`62.78s`).
  - `--release` `slow_a_week_on_the_island_matches_the_reference_packs`: **1/1 passed** (`92.70s`), owner-approved re-pin to `ce484bbe0a433b2ecfcdb30440af5ff0cbb8d4eb48d016c61da648c48357aba5` (`28,563` audits, `0` shortfalls, `108` economy events, `200,000` trees, `471 g C/m²/yr`).
  - Re-pinned 2027-01-01 to `fd3379e37d2e55108e47e7bb46b579324b572a132b5e7583ef902e4111be2e28`:
    school is free (D71), so homes keep no account with it. Nothing else in the week moved.
  - Re-pinned 2027-01-01 to `94f7936440695670b8482d72bc094fbf2c3c3057cff54a09c516b9c14b0f601a`:
    everything is Gem-D's, and every home has a log burner and firewood (D61, D106). 199,046 audits
    closed, no food or water shortfalls.
  - Re-pinned 2027-01-01 to `21f5411589753cf338f5dbe268a4992ea22b257f1ab86a497ab81f6e2f576bc1`:
    the town's families are founded with brothers and sisters at least a pregnancy and its
    infertile months apart, and mothers make milk for each of their babies. 195,565 audits
    closed, nobody short of food or water.
  - Re-pinned 2027-01-01 to `c07209b024f524774f8276c226d90db6c1a7a2b64d045a11230f1e7621fbfda2`: fish off the coast, onions and pumpkins on the farm, a power plant the size of the town, animals that give no milk without feed, and newborns who judge what they find out by how it goes (D70, D99, D103 to D105).
  - Re-pinned 2027-01-01 to `272458505a65211197f6887e2d15ee2507bf119ad8b0fdc23b91ed3a4f364223`: the estate has staff, cottages, herds and a farm that feeds everyone, and the town has utilities staff and piped water (D69, D99 to D103).
  - Re-pinned 2026-12-31 to `f4a9975f1582b0ed641715201f39bc91742c16341412e97daf9c48b1cd2c8a1e`: people have migraine, and women cystitis (D97).
  - Re-pinned 2026-12-31 to `3e6eaaf921e25381fcd4ef0403b4f187b898c341977d8352a6ea0eff6cc0d5f8`: stored food goes bad (D69).
  - Re-pinned 2026-12-31 to `37494f872330400da202f817a634e9d00a74aa6f92cc135deb12039c90f24939`: curiosity is satisfied for a while (D94), and being turned down puts people off (D95).
  - Re-pinned 2026-12-31 to `c5baad848f2cf554853541b379997f6cdfb06804ba5ace4cf3142f01d6764056`: the town's homes have curtains and lamps, so people there sleep (D86).
  - Re-pinned 2026-12-31 to `cf4f1d80f224e328fbd2be82dff9ec8a546be13eac936841f8475dd2cd4f16d8`: a new island starts with the light and warmth of its own time of day (D86).
  - Re-pinned 2026-12-30 to `7f7cc9347979bc3fc0fa4466e32d1578e701a1d7b1a6438f1a85bf9dc957dc9c`: children eat what they grow by (D85) and people see until the end of dusk (D86).
  - Re-pinned 2026-12-30 to `93af7bd9479752aaddc55b9863e058fa2521353f119a1eaa34737aa3065bc7f3`: some of the town spend their time learning to doctor, nurse or teach (D91).
  - Re-pinned 2026-12-30 to `cbfb6c072f72b27b78b7c9267dacfe897e36141f1f3812d1b36e9064ec30be06`: people are hurt at home too (D51), and callings turn the founders to one work or another (D47).
  - Re-pinned 2026-12-30 to `47dcbc1d27e672adb8e584327e5aac024165a80a7a76b96ad6da5a9e357ae0f4`: meals are cooked for however many are at home (D59), and whoever is attacked shouts (D53).
  - Re-pinned 2026-12-30 to `4c7f190979e0cd1a5355e0141286377c0f0637cf4ae127bdab65dc6703fe438a`: children take their looks from their parents (D66), and babies learn to move and speak (D50).
  - Re-pinned 2026-12-30 to `655f369f9d87db0a46a69172fc325928088e9a4c7bee3b40d9570ddc8105c987`: the sun warms people out of doors (D52).
  - Re-pinned 2026-12-30 to `56cff7c66f22befc72dcfb3fbf20933079c2a55b34892e4b4fff1ab690e4ed2f`: temperament is inherited and changes with age (D54). The founders' own week is unchanged; the townspeople's traits moved.
  - Re-pinned 2026-12-30 to `0c3e005348430b24b602dea26d0515413c9dda8029a653de9094f247bc16439c`: sleep has stages (D53).
  - Re-pinned 2026-12-30 to `6b4c197ffd8b2884f59aa12b211e61cbc2febed6191a52f41d5b766785fbaa31`: people sweat and warm up at work, and food gives them water (D52, D80).
  - Re-pinned 2026-12-30 to `6aa72e5f0e5f21d17ed839506de9bae6b1d532d8f650b607cf9432bc542d2ce2`: people dress for the weather and feel the cold (D52).
  - Re-pinned 2026-12-29 to `92d7b96fb6c6a5be3bd3032be5483953dfada5dfa42f08dad5a5d465afa3d698`: people have to be together to talk or touch (D89).
  - Re-pinned 2026-12-29 to `58487c09d2196abc89293d0cf401e08aa39f9930269331439cb36be2dec45827`: the island records who has had chickenpox (D88). Without that record it is unchanged.
  - Re-pinned 2026-12-29 to `ed1a4697cd80c3f0a3b8e912e5dfd28102ab1936a63b08c4b869c84245406ac1`: bodies follow age and hunger (D65), and in the dark people learn only the ground they stand on (D86).
  - Re-pinned 2026-12-29 to `c02bdd4672a4f4ad82f644b16aa2c01258b88a66ade328ea21db40ac6c336e8d`: small children are nursed and fed out of real food by their carers, under-18s burn what FAO/WHO/UNU's equations say, and the town's first children have parents (D85).
  - Re-pinned 2026-12-29 to `d7dcc501777a80bfb4b7f76724a8f12dd3edbb684c6c38ff4be70381b7887aba`: a place somebody walked to is no longer remembered as their home. Boats that drift, anchors, swimming and drowning (D83) landed with it and leave the week unchanged. Waves, capsizing and people who cannot swim followed. Not modelled at sea: cold shock (no measured chance of death was found), coasts that turn the tidal stream, learning to swim.
  - Re-pinned 2026-12-28 to `716c4a01a234b684f24a5ff4695efa0c4b1c7d309ccc3c3aa60514e70d06dec7`: people feel 131 emotions, drink with their meals, pay rent by what they earn, and the founders are mortal (D78 to D82).
  - Re-pinned 2026-12-28 to `50cf75b6fb9dd80aef5937756e1fbfb941d96749aa97711954e4a6abf81ba770`: what people learn settles instead of adding up for ever, and company satisfies them (D77).
  - Re-pinned 2026-12-28 to `9e7d0afab2783ebd363fa75b2f87fb71ea79c32bcb98df874ec6e5620d0cb63f`: the town has homes, power, bills, a clinic and school that charge, sheep and bottled gas; growth follows the soil; hauls go round buildings; and the founders twice found the stall sold out and ate elsewhere. That is now counted apart from finding no food.
  - Re-pinned 2026-12-26 to `108483260fe82b85c005d10b8baf7d3403ad8c1a9e17f2ad96a346652f700ac0`: each founder now keeps how long they have spent talking with the other, and they tell each other where food and water are.
  - Re-pinned 2026-12-26 to `028ae548c8ce9719f7a5fbb4bb56c6b95237f74efe2fed0a015305a61dc9d04b`: people carry the joy and sadness events stir up; the week's figures are unchanged.
  - Re-pinned 2026-12-26 to `ac2f97a2e6e72a75f99e603c5b59c7795c056602fb7b609be83b84669c35e05f`: people gather food only from places they know, and choose the quickest.
  - Re-pinned 2026-12-25 to `4cfe562f28ddf93b8dc43d620b7e62193b589e3e5cf91a308ace6748cc303c70`: new towns grow potatoes and sell them, and the founders shop there too.
  - Re-pinned 2026-12-25 to `5db239f4f9b316aa2c35cc335c6b10032dfd32fd4af07915cc9b3e8699caa42f`: the founders live on food they gather and eat, and walk home to bed.
  - Re-pinned 2026-12-23 to `ab1e328a26ef5e4c3cb23414ec842f95d9c12be8a39a4caa10f3ba58e75a5101`: paydays are scheduled from the start.
  - Re-pinned 2026-12-22 (owner-approved) to `62ecd2b8…`: the engine now carries its own maths functions, so the digest no longer depends on the system. Every figure the week prints is unchanged.
  - `--release` `slow_multigenerational_hybrid_validation`: **1/1 passed** (`2.46s`).
  - Bevy X11 smoke (Mesa lavapipe): `render-smoke.sh` island (`10,414` colours) & estate (`6,707` colours, `48` models) **PASS**; `interaction-smoke.sh` (drag `39.94%`, scroll `59.00%`, `e` `61.44%`, `i` `61.60%`, estate click `61.61%`) **PASS**.
  - Release `island_bench`: `benchmarks/2026-12-03-hybrid-release-baseline.json` (`83.14 tps`, `743.8 MB` `VmHWM`) & `benchmarks/2026-12-03-hybrid-populated-200.json` (`18.44 tps`, `776.8 MB` `VmHWM`).
  - `cargo audit`: **PASS** (`15` allowed warnings); `mk_civilisation`: **50/50**; `mk_island_client`: **10/10**. Real-GPU Bevy frame-cost profiling remains external-hardware-only.

## Slice 8 & Swarm Realism/Enterprise Rollup — 28 November 2026

## Owner-approved hybrid civilisation (2026-12-02)

**Active direction on the `agent-civilisation` branch:** preserve the original Maer-Ken native human population, Gem-D and Gem-K, biological evolution, canon, and physical simulation. External AI agents control separately authorized biological inhabitants using the same canonical action and lifecycle systems. Native autonomy remains intact. Compatible consenting adults may form relationships and reproduce through canonical biology, with independent descendants and persistent lineage. Use native cognition for newborns by default.

Read [the hybrid architecture](docs/agent-world/HYBRID_CIVILISATION.md), [hybrid delivery gates](docs/agent-world/ROADMAP.md), and [the original roadmap](docs/IMPLEMENTATION_READY_ROADMAP.md) before implementing. These supersede AI-only assumptions. Retain historical plans and evidence; do not treat isolated agent-world prototype behavior as integrated production functionality.

- Landed and verified 8 realism & enterprise modules from the Hydrogen swarm (`b2c37c6..302ceff`, integration fix `034a310`): `HydroPlantState` wear/maintenance/overhaul/flood intake closure, `PetroleumField` rising water cut & blowout spill tracking, detached 2–3 bedroom `StaffCottage` layout, D31 `SoilNutrientState` & `npp_nutrient_modifier`, `FoodTimberEstate` coordinator, R4 `HotWaterCylinder` & outdoor-temp heating demand, R14 free-will enterprise work kinds, and R2 mass-based `PersonalInventory`.
- Wired opt-in `food_timber: Option<FoodTimberEstate>` and `inventories: BTreeMap<String, PersonalInventory>` into `IslandLife` / `IslandLifeSnapshot` (`enable_food_timber_estate`, `industry_step`, `restore`, conditional `state_digest()` so disabled islands stay bit-identical).
- Slice 9: wired opt-in `hot_water: Option<HotWaterCylinder>` and `soil_nutrients: Option<SoilNutrientState>` into `IslandLife` / `IslandLifeSnapshot` + `wood_burner_step`, plus `IslandLife::sell_home_to_villager`, `sell_enterprise_to_villager`, `settle_household_utility_bill`, and `choose_enterprise_job_for`.
  - 2027-01-02: the `HotWaterCylinder` of this slice was never switched on and nobody drew from it, so it is gone. Every home burns wood for its hot water at the rate measured for a wetback (D59, D106).
- Slice 10: wired opt-in `staff_cottages: Vec<StaffCottage>`, `hydro_plant_states: Vec<HydroPlantState>` (stepped in `hourly()`), and D31 `SoilNutrientState` NPP coupling inside `RegionalEcologyState::step_with_grazers_and_nutrients` / `six_hourly()`.
- Slice 11: implemented D3 diurnal sea/land breezes and katabatic/anabatic slope winds (`apply_diurnal_breeze_and_katabatic_winds` in `regional/weather.rs`) and Phase 4b Task 9 multi-enterprise local-year acceptance test (`multi_enterprise_local_year_conserves_money_food_timber_and_hydro` in `tests/island_economy.rs`).
- Slice 12: implemented D40 terrain-aware routing (`terrain_route` + `haul_plans_routed` in `regional/timber.rs`) and D29 per-module `EnergyLedger` (`regional/energy.rs`).
- Slice 13: wired opt-in `diurnal_wind: Option<DiurnalWindConfig>` (hourly D3 breeze/katabatic perturbation) and `audit_energy_step` (`EnergyLedger` verification) into `IslandLife`.
- Slice 14: hardcoded `ActionKind::Work` and `ActionKind::Buy` into the human mind (`agents` + `humans`), and added human-operated accounting & housing eviction (`DelinquencyNotice`, `document_delinquency` by accountant, `execute_eviction` by housing manager; no automatic world eviction).

## Replay PR #75 in-memory preflight — 18 November 2026

- The PR #75 stack now uses the updated PR #74 replay loader and adds canonical scenario digest validation for direct in-memory `replay_island` calls before command scanning or bootstrap. The targeted regression failed before the fix and passed afterward; the valid foreign-island mismatch acceptance and three inherited replay-file boundary tests also passed. See `docs/handoff/REPLAY_INMEMORY_RECONCILIATION_20261118.md`. Exact-head CI is still required before merge.

## Replay PR #74 reconciliation — 18 November 2026

- The 65 unpublished replay commits have been pushed and preserved as a clean backup-drive worktree. An isolated PR #74 reconciliation retains modern sparse sequence/indexing, file-size and no-follow protections, and adds replay import/save version and canonical scenario-digest preflights. Three new tests failed before the fix and passed afterward; the two existing file-security tests also passed. See `docs/handoff/REPLAY_65_COMMIT_RECONCILIATION_20261118.md`. Exact-head GitHub CI remains required before merge.

## Replay security integration — 15 November 2026

- PR #73 was reconciled against `main` without restoring the older incompatible replay parser or contiguous sequence rules. The existing 64 MiB bound, duplicate-position checks and sparse sequence semantics are retained. Unix replay load now rejects symlinks and verifies the opened descriptor; saved replay files are created owner-only (0600). The two new regression tests failed before the fix and passed after it. All 21 `island_replay` tests and 3 CI-profile script tests pass locally on AMD. See `docs/handoff/REPLAY_SECURITY_RECONCILIATION_20261115.md`; merge only after exact-head CI passes.

## D40 exact-head CI correction — 15 November 2026

- PR #136 exact-head workflow #43678835386 passed all listed CI jobs except fast Rust tests (905 passed, 2 failed). The two failures were test fixtures that used an unregistered zero-ID log in a cross-cut preview and expected an outdated panic message; physical validation was not relaxed.
- Both fixed tests passed locally on AMD. See `docs/handoff/D40_EXACT_HEAD_FAST_TEST_CORRECTION_20261115.md`. The revised PR head still requires its own complete CI pass before merge.

## Integration verification status — 15 November 2026

- PR #134 (material conservation) and PR #135 (atomic material ingestion) have merged into `main`; PR #137 patched bundled SQLite. Earlier draft/pending statements below are historical records, not the current merge state.
- PR #136 two-person saw and Ute cross-cut was integrated against those changes on AMD. The `receive_felled_log` pre-allocation identity mismatch was reproduced and fixed without relaxing persisted log ID validation. Local material-flow suite: 70/70 passed; full saw-to-Ute snapshot/restore acceptance: passed. See `docs/handoff/D40_PREALLOCATION_LOG_VALIDATION_20261115.md`. Re-run full CI against the exact updated PR head before merging.

## Client and dashboard integration — 15 November 2026

- PR #68 is being reconciled with current `main`: Rust client identity and authenticated request protections, People roster/inspector refresh and climate/map presentation are retained. Conflicts in CI, docs, JS and CSS were resolved without replacing newer marine cell projection or global CI resource guards. Two map-click regressions failed before the helper integration and passed after it. Local: 65 dashboard Node tests, 12 script Node tests, 9 Python script tests, 8 Rust client unit tests, 1 Rust doc test and strict client Clippy pass. See `docs/handoff/CLIENT_AND_DASHBOARD_RECONCILIATION_20261115.md`. Full exact-head CI required before merge.
## Latest PR #134 engineering and verification status — 9 November 2026

## Latest felled-log soil-depth underflow correction — 9 November 2026

- The previous source-debit guard caught positive millimetre debits that rounded away against large soil-water storage, but a smaller conversion edge remained: positive subnormal kilograms can underflow to exactly zero when divided by cell area to obtain millimetres.
- `receive_felled_log` now rejects `from_soil > 0 && removed_mm == 0` before the shared representable-debit check, log-ID allocation, hydrology, stock or flux mutation.
- Regression: smallest positive binary64 subnormal log water with a cell area greater than 1 m²; rejection preserves soil storage, carbon/water stocks, next log ID, logs and flux entries.
- Production commit: `0acf469543f519cf8c2f616eda5a3f8341bac8f8`; test commit: `ec352e3e84cef47f522429fa6cb013a680743896`; handoff: `398ee70ac1b4b1c3201e5d98122da3aa2cc3f6b3`.
- Fresh exact-head CI is required. The prior workflow did not complete its required tests; no local Cargo pass is claimed while custom OpenCommander is rate-limited.
- Next: verify the complete PR #135 matrix, then reconcile #134/#135 before merge; continue D40 saw cross-cut/ute transport and route modelling.

## Latest haul-planning vehicle-state validation — 9 November 2026

- PR #136 now rejects malformed public `RoadVehicle` and `TrackedMachine` inputs before constructing a haul plan: zero IDs, negative/non-finite fuel, and non-positive/non-finite burn rates fail with typed `LabourError::InvalidVehicleState`. Zero fuel remains valid but cannot power a haul.
- Regression `haul_planning_rejects_malformed_road_and_tracked_vehicle_state` covers all invalid categories for both vehicle classes.
- Production commit: `8947bfe8bd5c686670a161b5fba86120a32ee215`; tests: `b50d4d4278e56edebf08bcf2b2d630efd65a7d12`; handoff: `docs/handoff/HAUL_PLANNING_VEHICLE_STATE_VALIDATION_20261109.md`.
- No fuel coefficients, routes, snapshots, replay hashes, RNG, material ledger or reference data changed.
- First exact-head workflow [#42576631488](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42576631488) failed only the rustfmt gate on multiline test-fixture formatting; Clippy and fast tests were skipped, and downstream desktop/backend/reference jobs were cancelled after the branch advanced. Applied exact rustfmt output in `0442a7201006fd3918b90d5bce62f197bc69e400`.
- Fresh corrected-head workflow [#42577138058](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42577138058) is queued; do not claim the new vehicle guard verified until its required jobs pass.

## Latest D40 full Ute acceptance verification — 9 November 2026

- Workflow [#42569859195](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42569859195) completed successfully for its required jobs: Rust formatting, Clippy, fast tests, week/year reference packs, desktop build/tests/render/input/frame-cost acceptance, installed backend build/smoke, web dashboard, computer service, repository scripts and dependency audit. Nightly slow tests were skipped by design.
- This verifies the source-equivalent D40 test head `00a76298ad05744adb5002d736e79b36f86d6f42`; the later commits in that PR at the time were handoff-only. It does not verify the new vehicle-state guard added after this workflow.
- D40's full two-person saw → snapshot/restore → Ute load/drive/unload acceptance is green. Terrain-aware routes and persistent vehicle positions remain open.

## Latest D40 acceptance-test correction — 9 November 2026

- PR [#136](https://github.com/dylmarriner/Maer-ken-island/pull/136) adds the full 20 m log → two-founder saw cross-cut → snapshot/restore → Ute load/drive/unload acceptance path, with exact length, dry-mass, carbon and water conservation, founder labour energy, reserved piece IDs, stored-piece locations and fuel assertions.
- Exact-head workflow #42564181241 passed formatting/Clippy, then reported 897 passed / 1 failed. The only failure was an arbitrary 100 × 60-second test cap shorter than the persisted pack-derived saw duration.
- The test now advances the restored crew cut by its exact remaining duration and advances each Ute task to its own recorded boundary, bounded by the persisted task count. This changes the test harness only; no production simulation duration, cadence, RNG, material calculation, snapshot or replay format changed.
- Source/test correction: `0b46fbda85ab6621585d5d6866ea59a625c46213`; exact rustfmt correction: `2255b67bc2e6cb5161ca7a395be95ea0f4f4d2cd`.
- Fresh workflow [#42569859195](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42569859195), on source-equivalent head `00a76298ad05744adb5002d736e79b36f86d6f42), passed formatting, Clippy, week/year reference packs, desktop build/tests, installed backend, dashboard, computer service, repository scripts and dependency audit. Fast Rust tests and desktop render/interaction/performance acceptance were still running at last inspection; do not mark D40 complete.
- Handoff: `docs/handoff/D40_FULL_UTE_CROSSCUT_RESTORE_ACCEPTANCE_20261109.md`. PR #136 remains draft. Next: finish workflow #42569859195, fix any real failures without weakening assertions, then continue terrain-aware Ute route modelling and D31's sourced soil-nutrient model.

## Latest exact-head formatting correction — 9 November 2026

- Workflow [#42536830786](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42536830786) stopped at rustfmt on the felled-log soil-debit assignment; no Clippy or fast-test result was produced for that head.
- Applied the exact rustfmt layout in `1b620f68811f1d5f7988ac677474c2b8143a5704`.
- New exact-head workflow [#42536914812](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42536914812) is running. Dependency audit, repository scripts, web dashboard and computer service are green; the remaining acceptance jobs have not completed.
- Handoff update: `8679d8b4323a4eea9693c78b7d22b865368c7e26`. PR #135 remains draft pending exact-head acceptance.

## Latest felled-log soil-debit follow-up — 9 November 2026

- Found a remaining binary64 conservation gap in `receive_felled_log`: the destination MaterialWater addition was preflighted, but the source soil-water subtraction was only checked for finiteness. A positive transfer could therefore disappear from a large finite soil reservoir while the material stock and flux ledger received it.
- Reused `checked_source_debit_result` to require an exact positive source reduction before log-ID allocation or any hydrology/stock/ledger mutation.
- Added a (2^{53}) mm soil-depth regression with an 8.2 kg log-water transfer; rejection must preserve soil storage, carbon/water stocks, next log ID, logs and flux entries.
- Production commit: `8df094d717fabe6e4c6d1bb913a8e20a2654902f`; test commit: `72eb626e523a163fa343640235b64e2322c3527d`; handoff update: `383de3215cac92df2e256c8b2619e1e9eb387625`.
- Exact-head PR #135 verification is required. No local Cargo pass is claimed while custom OpenCommander is returning HTTP 429.
- Next: run formatting, Clippy, fast tests, desktop/backend and week/year reference packs on the new exact head; then reconcile #134/#135 and continue D40 saw cross-cut/ute transport.

## Latest seasoning audit-closure follow-up — 9 November 2026

- PR #135 follow-up found that `season_stored_logs` only required the rounded MaterialWater aggregate to decrease. That did not prove its actual post-removal stock delta matched the per-log water fluxes; binary64 rounding could turn a 1.5 kg transfer into a 2 kg aggregate change.
- The Wood conversion also preflighted only that inventory increased, not that the resulting MaterialCarbon aggregate remained unchanged when logs moved into the Wood stock.
- The preflight now predicts post-seasoning MaterialCarbon and MaterialWater using the same aggregation order as `stock_of`, and compares the predicted deltas with the audit contract before removing any log or appending any water flux.
- Regressions: a 10 kg log seasoned into a (2^{53}) kg Wood stock would otherwise lose 0.5 kgC through rounding; three 0.5 kg-water logs seasoned against a (2^{53}) kg Water stock would otherwise change the aggregate by 2 kg while the ledger books 1.5 kg. Both cases must refuse without changing stocks, logs or flux entries.
- No snapshot schema, append-only replay format, replay hash, RNG, tick cadence, scientific constant or reference pack was intentionally changed.
- Exact-head CI is pending after these commits. No local Cargo result is claimed while custom OpenCommander is rate-limited.
- Next: complete PR #135 formatting, Clippy, fast tests, desktop/backend and week/year acceptance; separately resolve PR #134's week-reference digest drift before merge.

## Latest material-ingestion atomicity slice — 9 November 2026

- New draft PR #135: [Preflight timber and roof-water material ingestion](https://github.com/dylmarriner/Maer-ken-island/pull/135), based on main `6b57ad96273c2320910f93902963bc8800974175`.
- `receive_felled_wood`, `receive_felled_log`, `capture_roof_water` and `season_stored_logs` now validate destination/aggregate stock representability and preflight source-state changes before ID allocation, hydrology mutation, log removal or flux recording.
- `season_stored_logs` aggregates the deterministic batch with compensation before the one Wood-stock preflight; it does not remove an earlier log if a later piece or aggregate debit is unrepresentable.
- Regression tests cover rounded-away Wood, Water, felled-log carbon/water, atomic seasoning refusal, a successful roof-water audit, and two 1 kg logs aggregated into a representable 2 kg increment at a `2^53` kg stock.
- Production commits: `1243825e28134e6f4791eb198a34a0798ca9b2b5`, `e1dd1ba995e1f3838ba0178a8d51c85e87eadeb7`, `6702aa3efa0935e9ff4650d00522337184eb4c9f`; test commits: `ea2136c0703b6f2c3476d1ffa9e7003ff854bbc5`, `aa026fc2a3c3c15315df4098d2ed729ef2cbbf01`; handoff: `docs/handoff/MATERIAL_INGESTION_ATOMICITY_20261109.md`.
- Exact-head CI is pending. No local Cargo pass is claimed. Keep PR #135 draft until formatting, Clippy, fast tests, desktop/backend and required week/year acceptance are green.
- No snapshot schema, append-only replay format, replay hash, RNG, tick cadence, scientific constant or reference pack was intentionally changed.
- Next: complete PR #135 verification; separately resolve PR #134's week-reference digest drift before merge; then resume D40 saw-based log cross-cut/ute transport and D31 soil modelling.

## Latest exact-head formatting correction — 9 November 2026

- PR #133's withdrawal-representability work is merged to `main` as `6b57ad96273c2320910f93902963bc8800974175`; its exact-head workflow [#42512313757](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42512313757) passed the required fast, desktop/backend, dashboard, service, script, dependency and week/year reference-pack checks. Nightly slow tests were skipped by design.
- PR #134 extends binary64 stock-addition preflight to biotic/edible gathering, soil/surface-water gathering, fossil extraction, hunting, calcining and charcoal conversion. Conversion inputs and outputs are both preflighted before either side mutates.
- The week reference-pack run [#42523987454](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42523987454) reported actual digest `61ffaa6a559b5a8f503b7b6c707ca5f8cf634be9eebec64a1af6652706c2478a` versus the old pin `29ed53bd7769eb3025e70135bab8b7ea07718e26e7fca4cbf77ab379d62b7784`. Its physical assertions passed: 27,651 ledger audits, 167 hourly water audits, zero food/water shortfalls, 111 economy events, 200,000 estate trees, founder body-carbon targets and temperate-forest NPP 471 g C/m2/yr inside the 400-900 reference band. Sleep, eating, glycogen and water-intake checks passed; the independent year-weather reference pack passed. The only failure was the previous digest assertion.
- The digest is re-pinned to the audited value in test commit `180d1c8f48247236511cf75b9cc04b2f5f4a1a1a`. The change records the intentional 1e-12 kg C post-meal remainder canonicalisation; no scientific constant, reference bound, RNG, tick cadence, snapshot schema or replay format changed.
- The no-Result material-ingestion paths (`receive_felled_wood`, `receive_felled_log`, `capture_roof_water`, `season_stored_logs`) are tracked separately in draft PR #135. PR #134 no longer carries duplicate roof-water code/tests after scope-split commits `eaddfc8a0103795abe5808f0b9bf9906a4d8e8a0` and `9a79154a5f9d4f3f93908ae21d29ee9b436d2205`. PR #135 adds its own source-soil debit representability regression; its exact-head CI must pass independently.
- Exact-head workflow [#42527890278](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42527890278) caught three rustfmt assertion-layout differences; Clippy and fast tests were skipped. Corrected in `f244ae616bd7202dfa1e50f27cd4c4e343337651`.
- Follow-up workflow [#42527969583](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42527969583) was cancelled before the corrected head's required checks completed. It is not a pass. The handoff is updated at `6917d9b16176fd86c39770d0101016d890982fe2`.
- Current PR #134 branch head at this register update requires fresh exact-head formatting, Clippy, fast tests, desktop/backend acceptance and week/year reference-pack verification. No local Cargo pass is claimed while custom OpenCommander is unavailable.
- Pending no-Result ingestion paths remain in unmerged draft PR #135: `receive_felled_wood`, `receive_felled_log`, `capture_roof_water` and `season_stored_logs`. Their guards are not in `main` until PR #135 merges after its own exact-head acceptance; none is claimed complete on PR #134.
- Next after PR #134 verification: D40 felled-log cross-cut for ute transport with the two-person saw, labour/energy accounting and route modelling; then D31 regional soil-nutrient modelling.

# Work remaining

## Latest engineering slice — 9 November 2026

- PR #131 merged to `main` as `39af4d821920ac614bfa32c965b227ffec028de2`. Exact-head workflow [#42492412005](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42492412005) passed formatting, Clippy, fast Rust tests, desktop/backend acceptance, dashboard, computer service, scripts, dependency audit and week/year reference packs; nightly slow tests were skipped by design.
- PR #132, [operator water-injection audit atomicity](https://github.com/dylmarriner/Maer-ken-island/pull/132), merged to `main` as `e6304cc4423cd09e03b61922d61c8b31bfabaccd`. Exact-head workflow [#42497043271](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42497043271) passed formatting, Clippy, fast Rust tests, desktop build/tests/render/input acceptance, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference packs; nightly slow tests were skipped by design.
- PR #133, [binary64 withdrawal representability](https://github.com/dylmarriner/Maer-ken-island/pull/133), now also rejects positive debits that round away against large stock **and** positive withdrawals accepted by the legacy availability tolerance when stock is actually zero. `craft` preflights all required debits before any mutation; the private debit boundary repeats the guard. Production commits: `0386e035da5dbd27d65fa4cc2ec9e73a3675e4f2`, `013573a3abfd172e53b5918a7498b306d4aaf66c`; regression commits: `067c254c627d90e2cb2529361f1cc26574791986`, `e2bb0e6a7d195dba2b6011ac1e900031642de792`.
- Regression coverage includes a 1 kg debit from `f64::MAX` Wood and a 1e-13 kg debit from empty stock (inside the 1e-12 tolerance); both must reject without changing material/carbon stock or flux entries.
- Handoff: `docs/handoff/MATERIAL_WITHDRAWAL_BINARY64_REPRESENTABILITY_20261109.md`. Workflow [#42502215055](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42502215055) began on the earlier head `fab74a37911b71bb2b0f8ac832f1eb2ae495270b`; it does not verify the subsequent zero-stock follow-up. Fresh exact-head CI is required. No local Cargo pass is claimed while OpenCommander is rate-limited.
- No snapshot schema, append-only replay format, replay hash, RNG, tick cadence, scientific constant, reference pack or live simulation state changed.
- Next: verify the updated PR #133 head, then resume D40's still-open saw cross-cut for ute transport and route modelling, followed by D31's sourced regional soil-nutrient model.

## Previous engineering slice — 8 November 2026

- Timber source-state, restored-ledger allocator and active-haul exclusivity hardening (PR #128) merged to `main` as `5ea337d5f5931f9349869b39f0f16e7edbcd31c6`. Exact-head workflow [#42461413038](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42461413038) passed formatting, Clippy, fast Rust tests, installed backend, desktop application, web dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.

- Material quantity and craft atomicity hardening is on `fix/material-amount-boundaries-20261108`: negative/non-finite withdrawals now fail before mutation; craft validates inputs/outputs and aggregates duplicate input requirements before any debit. Source commit `b3f644d8`, regression commit `2dad19f7`, handoff `docs/handoff/MATERIAL_AMOUNT_ATOMICITY_20261108.md`. Exact-head verification is pending; no local Cargo result is claimed because custom OpenCommander returned HTTP 429.


Fishery landed-total atomicity and precision (PR #110) merged to `main` as `148ac98c95e58aac7b2065dd0cc68884790f4168`. Exact-head workflow [#42275024667](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42275024667) passed formatting, Clippy, fast Rust tests, desktop build/tests/rendering/input acceptance, installed backend, web dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.

Fishery biomass-remainder precision (PR #111) merged to `main` as `b41bb5cf24bddca5df2bc556612c5edfc8b91bde`. Exact-head workflow [#42292739398](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42292739398) passed formatting, Clippy, fast Rust tests, desktop, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.

Cumulative landed-increment precision follow-up (PR #114) merged to `main` as `78f30aacaa733fe46fe6571f0751e0e100ed9c34`. Exact-head workflow [#42300156071](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42300156071) passed formatting, Clippy, fast Rust tests, both week/year reference-pack acceptance tests, desktop build/tests/rendering/input/frame-cost acceptance, installed backend, dashboard, computer service, repository scripts and dependency audit; nightly slow tests were skipped by design.

Low-biomass depensation intermediate-underflow fix (PR #115) merged to `main` as `718910afe9ac8dc2afd865c70f76184a04d3124e`. Exact-head workflow [#42307572454](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42307572454) passed formatting, Clippy, fast Rust tests, desktop, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design. The regression proves a representable subnormal `B/K` can still underflow at the subsequent `B × factor` intermediate while the final surplus remains representable; the log-space fallback now recovers that result. Fishery remains standalone pending sourced species-specific stock/effort data and owner-approved workforce integration.

MSY binary64 boundary coverage (PR #116) merged to `main` as `e3e7a92dad458b125150f1c6e712345b71c56487`. Exact-head workflow [#42314570972](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42314570972) passed formatting, Clippy, fast Rust tests, desktop, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design. The regression exercises adjacent representable values around the 0.5 and 2/3 depensation transitions and checks the analytic target, reported MSY and actual surplus at that target.

Subnormal intermediate precision follow-up (PR #117) merged to `main` as `6da6e254f75146a2b3feeae3b0dab7e67eaf089d`. Exact-head workflow [#42323586836](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42323586836) passed formatting, Clippy, fast Rust tests, desktop build/tests/rendering/input/frame-cost acceptance, installed backend, web dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design. It covers both a subnormal biomass-product intermediate and an independently subnormal `B/K` ratio whose rounding materially distorted a still-normal final surplus.

Updated 2026-11-08 after PR #123 merged as `f62afa24fbc6e22bcdf36042a65cbddb4fc8df1d`; exact-head workflow [#42417673535](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42417673535) passed formatting, Clippy, fast Rust tests, desktop build/render/input/frame-cost acceptance, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance. Nightly slow tests were skipped by design. Fishery remains standalone pending sourced species-specific stock and effort data and owner-approved workforce integration.

Replay file I/O budget (PR #123, merged 2026-11-08): replay import/export has a 64 MiB file cap. Load checks regular-file metadata, rejects oversized inputs before parsing, and reads no more than limit + 1 bytes; save streams through a bounded writer and preserves the previous destination when serialization exceeds the limit. Collision-safe temporary files use create-new semantics. Exact-head workflow #42417673535 passed all required non-nightly checks. This does not close deterministic replay acceptance or the separate paused PRs #73–76.


Reference-range and fishery numerical hardening (PR #109): merged to `main` as `0613dffca65a87e4db147300d9d57805a744ea07`. Exact-head workflow [#42257092937](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42257092937) passed formatting, Clippy, fast Rust tests, desktop build/tests/rendering/input acceptance, installed backend build/serve, web dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance. Nightly slow tests were skipped by design.

Updated 2026-11-07 against `main` after PR #109 merged as `0613dffca65a87e4db147300d9d57805a744ea07` (fishery PRs #104–#105, #110, #111, #114 and #115, marine inspector PR #93, deep-time PRs #106–#107 and desktop marine inspector PR #108 are merged).
what is not done, and for each item, **what it takes to do it**: the sources or data it needs,
the decisions only the owner can make, the files it touches, the tests that prove it and when it
counts as finished. Read [`HANDOFF.md`](HANDOFF.md) first for what exists.

Where this list and a plan disagree, the plan (`docs/superpowers/plans/`) holds the full spec and
this list holds the current state. The evidence for what is *done* is in
`docs/ISLAND_SYSTEM_STATUS.md`; every departure from reality is in `docs/island/DEVIATIONS.md`.

## The rules every item below inherits

- **Every real-world number is sourced.** It goes in a cited pack under `fixtures/reference/`,
  loaded through `mk_engine::validation::ReferenceLibrary`, checked by
  `crates/mk_engine/tests/reference_packs.rs`. Never type a value from memory with a citation
  attached; `docs/island/REALISM.md` exists because that happened once (water viscosity
  remembered as 1.307 against a measured 1.3063).
- **Every material movement is a ledger entry.** `IslandLife::audited` must still close at every
  step (material carbon, human carbon, material water).
- **A known departure is a deviation row**, added or updated in `docs/island/DEVIATIONS.md` in the
  same change; `cargo test -p mk_core --test deviation_register` checks the format.
- **Changes to imported upstream code are recorded in `UPSTREAM.md`**, as a history of what
  differs. Nothing goes to `dylmarriner/Maer-Ken`, whatever an older plan says (owner, 2026-12-26).
- **The week digest is re-pinned only after the audit passes**: run
  `island_life_acceptance -- --ignored`, confirm the books close and the reference-pack checks
  pass, then update `WEEK_DIGEST` (procedure in `docs/handoff/WORKING_PRACTICES.md`).
- Behaviour-changing PRs run the week and year reference-pack tests through the path-scoped
  `reference-acceptance` CI job; the fast tier cannot see them. A path-scoped skip means no
  simulation source/test, reference pack, island scenario, upstream manifest or deviation-register
  file changed, not that the slow tests passed.
- **Who lives where (owner, 2026-10-13).** The founders' house is the two founders' and their
  children's alone. Estate staff each have a separate 2-3 bedroom cottage on the estate; everyone
  else lives in the town. Nothing may put anybody else in the house, including test scaffolding:
  use `EstateLayout::spaces_outside_house` or a cell of the island.

## Status at a glance

| Area | Item | State | Blocked on |
|---|---|---|---|
| Timber | Slope in vehicle times (D40); ways round buildings and vehicle positions done 2026-12-28; sawing logs for the ute 2026-11-09; drying and seasoning done 2026-10-14, splitting, two-person crosscut felling and excavator rigging 2026-10-23 (D63) | Open | — |
| Living world | Phase 3 Task 1b: species at island scale | Done (D55 open: upstream densities) | — |
| Living world | Phase 3 Task 2: every resource and material, placers, recipes | Catalogue, mineral sites, gold placers, ironsand done (2026-10-14); diamond and platinum placers, animal, fish and plant nodes, salt works (2026-10-23); other gem and tin placers, tools, recipes open | Cited gem/tin placer models, shaft depth and rate |
| Living world | D9: actions take one tick | In part: felling, hauling, splitting, shed, panning, foraging and water trips timed, learned by practice (R11); Craft, Explore and social actions one tick | Cited durations per task |
| Living world | D31: NPP and soil nutrients | In part 2026-12-28: growth falls as a cell's soil carbon is worn below where it began, on every island | Regional nitrogen and phosphorus, and a cited limit on NPP |
| Runtime | Phase 4 Task 2b: deep-time spin-up | **Done** (2026-10-14) | — |
| Runtime | Phase 4 Task 4 replay sequencing and bounded replay I/O | Public in-memory logs allocate max+1 across reordered same-tick entries, reject `u64::MAX`, preserve sparse imported identifiers, and reject duplicate `(tick, sequence)` keys within the requested horizon before bootstrap; live `IslandLife` uses a runtime-only per-tick `BTreeMap`, absent from snapshots and digests. Replay import/export is capped at 64 MiB with bounded reads/writes and collision-safe atomic temporary files | PR #123 merged as `f62afa24`; exact-head workflow #42417673535 passed formatting, Clippy, fast Rust tests, desktop/backend, dashboard, computer service, scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests skipped by design |
| Runtime | Reference range central values | Complete and merged in PR #109 (`0613dff`); exact-head workflow #42257092937 passed Rust format/Clippy/fast tests, desktop build/tests/render/input/frame-cost acceptance, installed backend, web dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests skipped by design | — |
| Biosphere | Deep-time geographic-range drift, long-horizon growth, clock overflow and snapshot compatibility | Founding species ranges are capped at 1.0; finite `(0, 1]` ranges, finite non-negative duration, finite next clock and checked RNG step-index are preflighted before evolution state changes; persisted validation also rejects non-finite/negative recovery clocks and multipliers, out-of-domain adaptive-radiation values, invalid carrying capacities and malformed append-only extinction-event times; the clock, species vector and RNG are staged and committed only after all fallible evolution phases succeed, so a late mutation/drift error cannot leave a partial step; staging copies only per-step mutable state and excludes both append-only extinction and speciation histories; prior speciation history is borrowed read-only, and only new timestamps are staged and appended after success, avoiding per-tick copies of accumulated logs; full extinction/speciation history validation runs at snapshot boundaries, while the per-step validator checks only mutable live state and species, avoiding O(ticks × history) rescans; future speciation timestamps fail closed; the append-chronological history is checked at restore and cooldown uses the latest parent event, not its first; direct callers of `step_evolution_processes` must call full `validate` first after restore or external state mutation because the hot-path preflight deliberately excludes append-only histories; success and failure regressions prove the existing history is preserved, and a success-path parity tests compare emitted events and serialized evolution/species/RNG state against the ordered inner pipeline, including a seeded speciation event and committed parent `last_speciation_times`; environmental stress is rejected unless finite and within `[0, 1]` before staging, with byte-identical rollback regressions; keyed drift preserves fractions and logistic growth uses a stable decaying-exponential closed form. `WorldState` schema 1 validates both replay/file loads: valid schema-0 snapshots upgrade metadata only; invalid legacy ranges and future versions fail at load, never silently clamp; both restore paths also reject a stored derived-canon digest that does not match the validated canon; replay snapshots also reject an envelope tick that differs from the digested world-state tick; evolved schema-0 snapshots with speciation history and fractional species are rejected as unrecoverable mixed legacy state | Exact-head regression, legacy/current/future snapshot tests, deterministic hash baseline and week/year replay/reference acceptance for corrected output |
| Industry | Phase 4b Task 1 remainder: reference tables | Done 2026-10-14 (nine packs); gaps listed in §4a | A few items (see §4a) |
| Industry | Phase 4b Task 4: oil and gas field (D14, D19) | Fields, decline and carbon done 2026-10-14 (D58); in `IslandLife` with the diesel depot 2026-10-22; wells, blowouts and produced water 2026-10-23; rising water cut, spills open | Water-cut series; a blowout's spill volume |
| Industry | Phase 4b Task 5: refinery, gas plant, fuel depot (D16) | Topping refinery done 2026-10-14; diesel depot 2026-10-22 (D58); gas plant 2026-10-23; petrol from the reformer, thirty-day tanks and bottled gas on sale 2026-12-28 (D73, D74) | A buyer for residue |
| Industry | Phase 4b Task 6: jobs, trades, maintenance (D39) | Open | None: change the human runtime here |
| Industry | Phase 4b Task 7: money, enterprises, payroll | Money, payroll and metered bills done 2026-10-18 (`regional/economy/`, D61, D62; `tests/island_economy.rs`). In `IslandLife` 2026-10-22 (`economy/island.rs`: deposits, Gem Petroleum selling the depot's diesel, monthly loans, closes, dividends, money audit); rent, power bills, cut-offs and buying a home 2026-12-28 (D70, D76); the utilities, homes, bank and forestry have staff since 2027-01-01 (D100, D101); selling a business open | a price for a business |
| Industry | Phase 4b Task 7b: food and timber chains (forestry, sawmill, house framing, farm, livestock, food processing and fishery models 2026-10-23) | Models done; fishery preserves low-biomass surplus, computes the piecewise MSY peak, exposes its biomass target and read-only interval catch limit, preserves representable subnormal MSY, rejects unrepresentable cumulative landed increments (PR #110), unrepresentable cumulative rounding (PR #114), unrepresentable residual growth (PR #111), intermediate underflow (PR #115), adjacent binary64 MSY boundary drift (PR #116), and subnormal intermediate precision loss (PR #117), all merged and exact-head verified; PR #118 merged as `134082a1` and PR #119 merged as `9cc2b158`, both exact-head verified; PR #120 merged as `66bf099f36c567ab344fcc9b268a9a33a656011d` and exact-head workflow #42346006514 passed; PR #121 merged as `522aba3d860435c92a4938cf5ffba2b427941cd7` and exact-head workflow #42351378042 passed; the farm and its animals, the forester and house building run on the live island with paid staff since 2027-01-01 (D69, D99, D101); the fishery and the sawmill as businesses of their own do not | A cited fish stock for the island's waters; crops by season |
| Industry | Phase 4b Task 8: town and workforce | Founding households, the smallest practice and a staffed school done 2026-10-23 (`regional/town.rs`, D67); the town in `IslandLife`, homes, school fees and clinic charges 2026-12-28 (D70, D71); other enterprises' minimum staff and growth open | A sourced minimum staff for the oil, gas, power, bank and store businesses |
| Industry | Phase 4b Task 9: dashboard pages, year acceptance | Industry (with payroll), Power, Timber and Food panels done 2026-10-23; Town dashboard added 2026-11-02 (living residents, location, practice and school staffing and accrued hours from live projection); year acceptance remains | Tasks 4-8 |
| Climate | D3 rest: sea/land breezes, katabatic winds | Open | A diurnal wind solver |
| Climate | D25: SST season lags too long | Diagnosed 2026-10-14: 0.281 of the year against 0.18-0.21 observed | A prognostic marine boundary layer (with D29) |
| Climate | D4: parametric weather systems | Open | Structural; large |
| Climate | D38: a quarter of the land too dry | Diagnosed; specific humidity carried (2026-10-14) | A flux-driven rain-out (with D4) |
| Climate | D29: energy audited per module | Water audited end to end every hour (2026-10-15); energy open | End-to-end energy ledger (with D3's prognostic surface energy balance) |
| App | Phase 5 Tasks 3-8 | Partly done | See below; one owner pick (portraits) |
| Gates | Gate 1, 2, 3 owner reviews | **Closed** (owner, 2026-10-13) | — |
| Upstream | PRs for every divergence in `UPSTREAM.md` | Dropped 2026-12-26 | Owner: this repository only |
| Realism | R0-R10: humans, work and the living world replicate Earth (section 8) | R0, R1 and R1b (fetching water by hand) done; R8 in part and R11 (learning by doing) started 2026-10-23; R12-R14 with the other session; R3 next | Engineering and sourcing |
| CI | Nightly slow job and dependency audit | Green after PR #15 | See Housekeeping |

---

## 1. Timber the estate can actually use (D40)

**Now:** a felled tree leaves a green log where it fell (0.82 kg water per kg dry wood for
hardwoods, 1.06 for softwoods, from `fixtures/reference/labour/timber.json`). A founder moves it
to the building workshop by the quickest of the CAT 330 excavator, the ute (after cross-cutting
it into pieces they can lift) or on foot. The log is stored green and stays green.

### 1a. Drying (done 2026-10-14)

`regional/drying.rs`: every log approaches the Wood Handbook's equilibrium moisture content
(Eq. 4-5, Table 4-2 reproduced) for the estate's hourly air, at a rate fitted to Simpson & Hart
(2000, FPL-GTR-121) Table 2 and scaled by vapour pressure and by thickness squared; the water
leaves `MaterialWater` for the atmosphere through the audit. Tests: `regional::drying` (the
equation against the table, the fit re-checked against all 72 Madison times, warm dry air
faster than cold wet, never below equilibrium, thickness scaling, steps compose) and
`tests/island_timber_drying.rs` (a stored log on the island dries, the books close). Left in
D40: end grain, bark, species and re-wetting.

### 1b. Seasoned wood joins the stock (done 2026-10-14)

A stored log that has dried to the stock's air-dry moisture (15% wet basis, 0.176 kg per kg
dry) becomes `Material::Wood` with its carbon exact (`MaterialLedger::season_stored_logs`,
every hour after drying). The stock's wood carries its bound water outside the water books, so
the log's last water is booked to the air at that moment rather than when the wood burns
(D40). Test: `tests/island_timber_drying.rs::a_seasoned_stored_log_joins_the_wood_stock`.

### 1c. Splitting, the crosscut saw, rigging and routes

- **Splitting firewood (done 2026-10-23, D63):** once the shed stands, founders who choose to
  build split the store's air-dry wood by the house at Höldrich et al. 2007's 2.33 labour-hours
  per solid m³ (`labour/timber.json`), at the Compendium's chopping and splitting MET; the
  cooking fire burns only split wood. Left: a split-only axe rate for a long day, and stacking.
  (Checked 2026-10-23: the Finnish Work Efficiency Institute's comparison of five firewood
  methods, ETDEWEB 5174992, gives 0.95 m³ per effective hour for chainsaw cross-cutting plus axe
  splitting together, m³ not stated as solid or stacked, so it is not a split-only rate.)
- **The two-person crosscut saw (felling done 2026-10-23, D40):** a founder gathering with no
  tree of their own takes the other end of the shed's saw at a tree one other founder fells,
  and two at one tree fell it at the pack's two-person crosscut time (`labour/productivity.json`, 8-25 min for
  30 cm; FAO Forest Harvesting Case Study 18 measured two-cutter crosscut crews at 1.11-1.99
  m³/h). Already-felled log cross-cutting for Ute transport is implemented 2026-11-09; left: terrain-aware Ute routes and persistent vehicle positions.
  - 2026-11-08: public haul planning rejects malformed source logs with a typed error before split materialisation.
  - 2026-11-09: the Ute plan can use the shed's two-person crosscut saw when a second gathering founder is available; one persisted crew task owns the material split, both founders' bodies are charged separately, and a partner who leaves work falls back to the axe. Regression: regional::life::tests::two_founders_cross_cut_a_ute_log_with_the_saw_and_both_pay_energy.
  - 2026-11-09: restore now reconstructs and validates pending cross-cut ID ranges before accepting a snapshot, rejecting missing/mismatched source logs instead of allowing a later task-completion panic. Regressions cover missing/mismatched sources, duplicate assistant claims, and an assistant who owns another active haul. `persisted_saw_crew_resumes_after_snapshot_restore_and_conserves_material` advances a crew cut halfway, snapshots/restores, finishes the remaining work, and checks exact length, dry-mass, carbon and water totals plus single reservation of the piece-ID range. Fresh exact-head CI is required.
- **Excavator rigging (done 2026-10-23, D40):** the CAT 330 has no grapple, so its operator
  slings each log by hand before the pick-up and frees it after the set-down, at Borz & Mititelu
  2022's measured hook and unhook times for hand-rigged winch logs (13.59 s and 9.30 s, 278 logs,
  `labour/timber.json`), and the operator's walk from the cab to the log and back each time, the
  log lying at the 6 m radius the CAT's lift is rated at (2026-10-23).
- **Routes (in part 2026-12-28, D40):** a haul goes straight unless a building or the sea is in its
  way, and then goes round (`IslandLife::way_m`); vehicles stay where they were last left. Left:
  slope in the vehicles' times and a steepest grade they can take (neither sourced).
- **Files:** `regional/timber.rs`, `regional/life.rs` (`work`, `plan_haul`,
  `finish_haul_task`), `regional/labour.rs`.

---

## 2. Living world

### 2a. Phase 3 Task 1b: species at island scale

Done 2026-10-14 (`regional/species.rs`, D55): upstream's founding species placed on the island's
habitats, plants and grazers as shares of the island's carbon fields, other guilds at upstream's
density times the island's habitat area. The catalogue is private; callers read through
`species()` and replace through `replace_species_catalogue`, which rebuilds marine membership
and producer/grazer weights atomically. Survey and replacement reject duplicate species IDs.
The catalogue boundary rejects invalid marine abundance, non-finite/negative upstream density
and non-finite/non-positive body mass before publication; the checked marine projection repeats
those guards alongside cell bounds/area, stale identity/metadata and finite population/biomass
conversion.
**Left:** Earth-calibrated densities and a carbon pool for each consumer guild (realism R8, R10);
serving the species to the map and the cell inspector; animal and fish resource nodes (done
2026-10-23, §2b).
The 2026-11-01 inspector already displays biome and annual climate, but not individual species.

### 2b. Phase 3 Task 2: every resource and material

- **Done (2026-10-14):** the material catalogue (`materials/catalogue.rs`, densities and hardness
  cited) and `regional/resources.rs`: every primary deposit as a site; placer gold below each
  gold-bearing deposit where the river's gradient flattens (Orris & Bliss 1986, USGS model 39a,
  read from the bulletin); ironsand at the mouths of rivers draining arc andesite (Christie et al.
  2024, GNS 2024/62A); sites deplete and never refill; panning with a pan or sluice through the
  labour model. The deposit models' medians and spreads now match the bulletin's figures (Fe skarn
  50% Fe, phosphorite 330 Mt at 25% P2O5, placer gold 0.2 g/t were corrected), and a unit test
  holds them to the pack. D56 records what the sites leave out.
- **Left:**
  - Diamond placers below kimberlites are sited (2026-10-23) from Bliss's (1992, USGS OFR 92-437)
    model 39d grade and volume, inland only; working them needs a jig or a pan's concentrate sorted
    by hand, with cited rates. Platinum placers are sited below ultramafic bodies (2026-10-23)
    from Singer and Page's model 39b (USGS Bulletin 1693, 83 Urals placers), inland, platinum
    only, and refused like the diamonds until a working rate is cited. Placer tin (39e) has only
    a descriptive model, no grade or tonnage. Gem placers below the other gem deposits still need
    a source.
  - Hand mining of primary ore: a cited artisanal shaft or adit depth and rate (refused by name
    until then).
  - Animal and fish nodes (2026-10-23): `IslandBiota::animal_nodes` gives each cell's animals
    as views of their species' abundance there (a grazer's share of the cell's grazer carbon,
    any other animal at upstream's density over the cell), adding up to the species on the
    island; hunting and fishing them, and the fishery model on the sea's fish, are still to
    come, and the densities stay upstream's (D55).
  - Marine biomass bridge (2026-11-06): `IslandBiota::marine_aquatic_nodes` projects the same
    upstream head counts into tonnes per medium cell, with a conservation test against
    `animal_nodes` and whole-island species populations. The browser map and desktop cell inspectors now
    report the habitat's species count, individual count and live biomass, explicitly labelled
    as an uncalibrated upstream-derived estimate and explicitly not harvestable stock or catch;
    land and river cells are not assigned marine stock. The desktop inspector rejects negative
    and non-finite projections before rendering. It is a read-only view, not a second population. Fishery harvest remains open: no
    species-specific resilience class, unexploited carrying capacity or catch-per-unit-effort
    source is attached to these upstream species.
  - Browser inspector DOM regression (2026-11-06): `scripts/tests/marine_cell_inspector.test.mjs`
    drives the same exported `handleMapCellClick` helper used by the island page and verifies
    visible species, individual and biomass values, the uncalibrated/not-harvestable disclaimer,
    omission of negative, non-finite or unsafe projections, and no request before the view is ready.
  - Desktop inspector regression (2026-11-06): `apps/island_ui/src/inspectors.rs` rejects
    negative and non-finite individual/biomass projections and shows the same not-harvestable
    warning. Exact-head workflow #42226945535 passed the desktop build/render/input acceptance
    and fast Rust suite; the merge into main is recorded at `42bf9cc`.
  - Salt (2026-10-23): `industry/salt_works.rs` makes solar salt at Dominion Salt's Lake
    Grassmere yield per hectare of production area (pack, 42.4-49.4 t/ha/yr); it ignores the
    rain that swings Grassmere's harvest from nil to 130,000 t, and no works is sited yet (a
    sourced siting rule for coastal flats and a dry climate is needed).
  - Plant nodes (2026-10-23): `IslandBiota::plant_nodes` gives each plant species' share of a
    cell's living biomass carbon, adding up to the species on the island.
  - Water sources: already in the model, not as a separate node. `physical.river_flows`
    (`industry/flow_duration.rs`) holds a flow-duration curve for every perennial medium cell,
    and `RiverFlowRecord::is_river` marks those at the hydrology's 1 m³/s river threshold;
    `FlowNetwork::lake_depth_m` gives the lakes, and each house has its roof tank
    (`household_water.rs`). People already walk to the nearest liquid water, drink and carry
    jerrycans home for the tank (`WaterTrip`, R1b).
  - The new tools in `resource_economy.rs`, smelting and the other recipes, mass-balanced through
    the material ledger.
  - Serving the sites to the map and the founders' choices.
- **Then:** record the enums, tool map and every abundance source in `UPSTREAM.md`; re-render
  `island_preview life` so `resources.png` shows the nodes.

### 2c. D9: most actions still take one tick

- **Now (2026-10-23):** felling (axe or two-person crosscut saw), hauling (ute or excavator with
  rigging), splitting firewood, building the shed, panning a placer for gold, foraging (R3, Kelly
  2013 return rates) and water trips (R1b) are timed and costed, and each is slowed for a
  beginner and quickened by practice (R11, D64). Still one tick: Craft (upstream's instant
  recipes: planks, masonry, rope, fuel, ingots, tools; on the island nobody carries their inputs
  yet, since timber and gold go to the estate's store), Explore and SocialApproach (moves paced by
  the cell crossing only), Transfer, Harm and Intimacy. Timing Craft is not a matter of a rate:
  upstream's recipes are unit counts with no masses (3 wood make 2 planks), so a duration per
  recipe would have nothing to scale with. It needs upstream recipes in kilograms first, then a
  cited rate per kg (checked 2026-10-23).
- **Needs:** a cited duration for each action (`fixtures/reference/labour/productivity.json`
  holds some already), and the same task machinery felling uses (`life.rs` `work`) extended to
  them. Actions with no Compendium row cost the resting baseline (D22, accepted).
- **Done when:** every action a founder can choose takes a sourced time and MET.

### 2d. D31: NPP ignores soil nutrients

- **Needs:** a regional soils model (parent rock from `geology.rs`, age from the deep-time
  spin-up in §3, nitrogen and phosphorus) and a cited nutrient limitation on NPP. Large; it
  follows the spin-up.
- **Checked 2026-10-23:** Porder and Ramachandran (2013, Plant Soil 367:41-55,
  doi:10.1007/s11104-012-1490-2) give rock phosphorus from 263,539 EarthChem analyses. Their
  abstract states medians for granite (436 ppm), andesite (1,000), mudstone (1,135), siltstone
  (698), sandstone (500), several ultramafic rocks (120) and several alkali basalts (>3,000), and
  that parent rock explains 42% of soil total P across 62 sites. The full table (basalt, schist,
  gneiss, greywacke, limestone, marble, rhyolite: the rest of `geology.rs`'s lithologies) is
  behind the paywall and not read. Still missing as well: no source found yet turns soil P into
  a limit on NPP, so a phosphorus field alone would change nothing.

---

## 3. Phase 4 Task 2b: deep-time spin-up (done 2026-10-14)

`regional/deep_time.rs` runs the plants, grazers and RothC soil monthly for the scenario's
`spin_up_years` (1,000 by default) before the founders arrive, and caches the result under
`<save_root>/spinup/<key>.snap`. The full island takes 10.8 s on 8 threads in release. The plan's
evidence is in `docs/ISLAND_SYSTEM_STATUS.md` and the departures (weather, rivers and terrain not
stepped) in D20. What is left grows out of other items: once a soils model with nutrients (D31,
§2d) or succession and disturbance (R10) exists, it belongs in the same per-cell loop, and its
equilibrium is what the spin-up will then be for.

---

## 4. Phase 4b: oil and gas, refinery, trades, money, the town

Plan: `docs/superpowers/plans/2026-10-02-island-phase4b-energy-industry-town.md`. Its defaults
table is the owner's. Hydro (Tasks 1-3) is done; each later task needs its slice of Task 1's
reference tables, which were not fetched.

### 4a. Task 1 remainder: the reference tables

**Done 2026-10-14:** nine cited packs, every value read at its source with a quote or table
reference in its note:

- `industry/petroleum.json`: recovery factors by drive, gas-oil ratios, the world water-oil ratio,
  decline rates (Höök et al. 2009; IEA WEO 2008 via UKERC), Arps b (low), methane loss (Alvarez et al.
  2018), blowout frequencies per well and well-year (BOEM 2014 from SINTEF), well spacing, and New
  Zealand's field sizes (MBIE 2019 via Wikipedia).
- `industry/refinery.json`: the Equinor Troll Blend assay (cuts, densities, sulphur),
  hydroskimming against cracking yields (low), refinery energy and CO2 (Jing et al. 2020;
  Concawe 2018), NZ diesel density, IPCC 2006 calorific values and carbon contents.
- `industry/gas.json`: Kapuni raw gas, NZ sales-gas ranges, Kupe's products, IPCC calorific values,
  US NGL shrinkage.
- `industry/staffing.json`, `industry/wages.json`, `industry/demand.json`: dairy and sheep-and-beef
  labour, GP list size, Marsden Point's staff and throughput, supermarket staff; Stats NZ wages by
  occupation and industry, the 2026 minimum wage, leave and KiwiSaver; household electricity, the
  HEEP end-use and fuel split, driving per year and vehicles per person.
- `industry/agriculture.json`, `industry/construction.json`, `humans/demography.json`: NZ dairy,
  sheep, beef and pig production, pasture growth, crop yields, maize thermal time, Pukekohe's
  urban area; sawmill recovery (low), a reference house's areas, framing labour rates, new-house
  floor areas; NZ age-sex structure, household sizes and labour-force participation.

**Not found, still needed:** a per-well production rate and water-cut history (Task 4); a primary
refinery energy figure per tonne and gas-plant own use (Task 5); staffing for hospitals, sawmills,
gas plants and hydro stations, Marsden Point's nameplate capacity (Task 6); transport fuel per
vehicle in litres (Task 8); a minimum breeding herd, lamb slaughter age, NZ pig carcass and intake,
beef intake, wheat and pasture degree days (Task 7b); framing m³ per m² and whole-house labour by
trade, a 2-3 bedroom cottage's floor area (Task 6 and 7b); the Pukekohe growing district's area.

### 4b. Task 4: oil and gas field (D14, D19)

- **Done 2026-10-14** (`regional/industry/petroleum.rs`, `tests/petroleum_field.rs`): every
  petroleum deposit is a field the size of one of New Zealand's nine (the owner's island has three,
  like Kapuni, McKee and Maari), declining exponentially at 4.4% a year, exact for any step length;
  its carbon comes out of the crust into the field's tanks, and 2.3% of its gas leaks as methane into
  the new `AtmosCH4` reservoir (`UPSTREAM.md`).
- **Also done:** `regional/industry/chain.rs` runs the fields and the refinery as one plant, choked to
  the plan's default 500 bbl/day nameplate, its material carbon auditable step by step; leaked
  methane oxidises with its 11.8-year lifetime (IPCC AR6). Packs gained reformate yields (Speight),
  gas-plant fuel and shrinkage (EIA), methane lifetimes, alluvial diamond grades (low), Lake
  Grassmere solar salt and hand-dug shaft depth and sinking rate (a well analogue, low).
- **Done 2026-10-22:** `IslandLife` carries `IndustryChain` (state, snapshot, digest), stepping it
  inside the material audit, which now counts the chain's tanks and products and island-refined
  fuel; a depot fills the estate's diesel back to the scenario's opening stock from the refinery's
  distillate, and generators and vehicles burn that share as material carbon
  (`energy::IslandFuel`, `book_island_burn`).
- **Done 2026-10-23:** wells and blowouts (`PetroleumField::drill_for`): wells for the field's
  highest daily rate at the average US oil well's 29 bbl/day (EIA 2025), blowouts counted from
  BOEM's (2014) per-well-drilled and per-well-year frequencies; formation water at the world's
  average three barrels per barrel of oil (Bailey et al. 2000), injected back.
- **Left (D58):** a plateau, reservoir pressure, a water cut that rises with age; workover crews; what a blowout
  spills (no onshore spill volume found) and its harm to shellfish; methane warming (negligible at island scale, Etminan et al. 2016);
  who runs the field (Task 6). D19 (drill rigs cannot be made on the island) stays the owner's call;
  the default is imported equipment, as D15 accepts imported plant.

### 4c. Task 5: refinery, gas plant, fuel depot (D16)

- **Done 2026-10-14** (`regional/industry/refinery.rs`, `tests/refinery.rs`): a topping refinery
  distils crude into the Troll assay's atmospheric cuts and names each by where it boils, against
  New Zealand's fuel specifications (petrol's 210 °C final boiling point, diesel's 360 °C T95). It
  burns its own refinery gas, then residue, for the world's average 606 MJ a barrel (Jing et al.
  2020): about 11% of the crude and 43 kg of CO2 a barrel, inside Downey's 8-12% and Jing et al.'s
  13.9-62.1 kg. Mass and carbon close (IPCC carbon contents, scaled by one factor of 0.974). Crude
  comes from a field's tanks (`PetroleumField::take_oil`).
- **Done 2026-10-23** (`regional/industry/gas_plant.rs`, in `IndustryChain`): each step every
  field's gas goes to a gas plant that burns US plants' own use, 1.17% of the gas (EIA Natural Gas
  Annual 2024, `us_gas_plant_fuel_share_of_marketed`), and splits the rest into sales gas and LPG
  at Kupe's 90,000 t of LPG per 20 PJ of sales gas; carbon closes on IPCC contents, scaled once.
  The products wait in `IndustryChain::gas`. The diesel depot and its payment are done (D58, Task 7).
- **Done 2026-11-28 (partial):** `regional/industry/refinery.rs` adds `reform_naphtha` using `catalytic_reformate_yield_wt_semiregen` (mass- and carbon-conserving); `regional/industry/chain.rs` adds `max_store_t` (pause refining when full, resume on drawdown) and `nameplate_bbl_per_day` / `expand_nameplate`; `regional/economy/island.rs` adds `fund_capital_expansion`, `register_enterprise`, and `run_all_payrolls`; `regional/town.rs` adds `TownHouse` (`assign_houses`), `minimal_town_openings`, `expand_with_openings`, and enterprise constants (`Gem Power`, `Gem Gas`, `Gem Bank`, `Gem Store`, `Gem Estate Farm`, `Gem Forestry`, `Gem Fishery`).
- **Done 2026-12-28:** the live refinery reforms naphtha when petrol is wanted, refills the estate's petrol, and stops when a tank is full (D73); town homes buy bottled gas when they choose to (D74, `regional/bottled_gas.rs`).
- **Left:** nobody buys the residue, so it goes back down the wells when it holds the refinery up and fuel is low (D73, 2026-12-29); renovating or expanding power, oil/gas and refinery capacity at the founders' expense as the town grows (owner, 2026-11-28) has no cited cost, and today's plants run far below capacity. The plant's LPG is a product for sale, never delivered to homes on its own (the owner,
  2026-10-23: homes start with a log burner and wetback, and a villager who wants gas buys a stove
  and bottles themselves, through upstream buying).

### 4d. Task 6: jobs, trades, shifts, maintenance (D39)

- **Human runtime:** `TradeQualification` in `mk_core::human`, `ActionKind::Work` and job
  attendance in the autonomous mind are changed here, each recorded in `UPSTREAM.md`.
- **Files:** create `regional/industry/jobs.rs`; shifts run on a 24 h roster, not the 36 h sun.
- **Done 2026-12-31 and 2027-01-01:** the cottages and the estate's staff, an operator for the
  plants, a housing manager, an accountant and a forester who builds homes (D100, D101); overhauls
  take the operator's hours; the power plant starts at the size the homes need and is made bigger
  when they outgrow it. Left: flood closure, which has no cited flow.
- **Staff housing (owner, 2026-10-13):** every estate staff member -- maids, kitchen staff, farm
  hands, the staff manager or supervisor -- gets a separate 2-3 bedroom cottage on the estate,
  added to `EstateLayout` as a building kind of its own with its own bedrooms, sited on
  buildable ground clear of the house. Staff sleep in their own cottage (the bedroom rule in
  `regional/humans.rs` reads a `"<id>'s Bedroom"` label) and never in the house. Needs: a
  sourced floor area for a 2-3 bedroom cottage.
- **Estate staff (owner, 2026-10-13):** 1 maid, about 2 kitchen staff or butlers, and 1
  supervisor with his wife; the supervisor organises the farm workers and all estate staff. Farm
  workers in the numbers the farms' work needs (sourced labour per animal and per hectare). Every
  worker is free to quit (Task 8's free will).
- **D39** closes here: the hydro plant's wear, overhaul and failure need **cited overhaul
  intervals**, and maintenance labour restores it; flood closure of the intake needs a **cited
  flow threshold**.
- **Tests:** `tests/industry_jobs.rs` and `cargo test -p mk_engine --lib -- humans::`.

### 4e. Task 7: money, enterprises, payroll

- **Decided (owner, 2026-10-13):** the founders own every home and business in the town, the
  hospital and doctors, a bank and the power companies; profits are paid **monthly**, most of
  each month's profit, with a reserve kept by each business; **Gem-D and Gem-K decide for
  themselves** whether to offer homes and businesses for sale to villagers, and a villager who
  can afford one decides whether to buy (upstream first: buying and selling in the human mind).
  Wages come with benefits appropriate to the job and workplace, from a cited source.
- **Decided (owner, 2026-10-15):** every enterprise is owned **50/50** by Gem-D and Gem-K (replaced 2027-01-01: everything is Gem-D's, who starts with $20 million);
  **50%** of each month's profit is paid out and the other half kept by the business to grow;
  the **bank takes deposits and lends** (to villagers buying homes or businesses, at a sourced NZ
  rate); each founder starts with **NZ median household net worth** (sourced, from Stats NZ).
- **Disconnection (owner, 2026-10-15):** a household whose power and water bills have gone a
  **month** unpaid is cut off from both, **unless** it is still making regular payments and
  trying to keep up, in which case the supply stays on. So the test is the payment record over
  the month, not the balance owed: a household paying something each billing period keeps its
  supply while it catches up; one that has stopped paying for a month loses it.
- **Files:** create `regional/economy/{money.rs,enterprise.rs,market.rs}`; upstream first for
  `ActionKind::Buy` and money in human decisions.
- **Done 2026-10-18:** `money.rs` (accounts, issuance, the bank's loans as created money, annuity
  instalments at RBNZ's 4.82%, the disconnection rule, dividends; D61), `enterprise.rs` (hiring at
  no less than the 23.95/h minimum wage, Stats NZ median rates by industry and occupation, payroll
  every 14 roster days with payslips, 3.5% employer KiwiSaver, four weeks' leave accruing with
  hours, wages owed when a business cannot pay, monthly close on cash profit; D62) and `market.rs`
  (meters and monthly bills at MBIE's 42.1 c/kWh and Watercare's 2026-27 water and wastewater
  charges, `industry/prices.json`). `tests/island_economy.rs` runs a local year: money conserved
  every day, payroll every 14 roster days, dividends equal profit x payout x share, a household
  that stops paying is cut off.
- **Done 2026-10-22:** `IslandLife` carries `IslandEconomy` (`regional/economy/island.rs`) in its
  state, snapshot and digest. The books open with each founder's sourced deposit and a Gem
  Petroleum business, owned 50/50 (Gem-D's alone since 2027-01-01), when the island has oil. Each local month the bank takes its
  instalments, every business closes its month and pays dividends, and the money audit must close.
  The estate pays Gem Petroleum for each depot delivery at MBIE's weekly adjusted retail diesel
  price (16 October 2026, 321.7 c/L, `industry/prices.json`), the founders half each; the depot
  delivers only what they can pay for.
- **Done 2026-11-28 (partial):** `IslandEconomy` now supports `enable_payroll`, `advance_with_payroll` (fortnightly pay runs + monthly closes), `settle_household_utility_bill` (metered electricity/water billing with 1-month disconnection review), and `sell_home_to_villager` / `sell_enterprise_to_villager` (cash or bank-financed asset sales transferring 100% of future dividends to the buyer); `HumanStorage::record_payslip` / `load_payslips` + `HumanStore::record_payslip` + `IslandLife::economy_step` persist payslips to each person's folder (`payslips.jsonl`) whenever fortnightly payroll runs without affecting `state_digest()`; `IslandLife::town_work` now accrues hours for every staffed enterprise in `money.enterprises` rather than only health/school.
- **Done 2026-12-28:** rent and power bills, cut-offs, eviction by a person's choice only, and buying the home a household rents (`regional/housing.rs`, D70, D76; `tests/island_housing.rs`).
- **Left:** `sell_enterprise_to_villager` has no buyer: no source gives a price for a business.
- **Tests:** `tests/island_economy.rs` (money conserved, bills from meters, payroll every 14
  roster days with payslips in the person's folder, dividends equal profit × payout × share).

### 4f. Task 7b: food and timber chains

- **The farms are on the founders' estate (owner, 2026-10-13):** beef, dairy, sheep and pigs,
  and market gardens growing feed for the animals and vegetables for people. They **start small
  and grow**: each herd starts at no less than a cited minimum breeding herd, so it can keep
  breeding while animals are slaughtered, eaten or sold as meat across Maer-Ken, and grows as
  profits allow. Each farm has the vehicles and equipment its work needs, from a cited list. The
  estate's land is about the area of Pukekohe (cited), with room to expand for business and
  leisure; `regional/estate_layout.rs` and the estate patch grow to match.
- **Needs:** Task 2's catalogue (grain, flour, bread, milk, meat, logs, sawn timber and so on),
  Task 1b's species (the fishery fishes real populations), the crop and livestock tables above.
  The estate's timber work (§1) is the seed of the forestry chain: felling, hauling and drying
  already exist at estate scale.
- **Files:** create `regional/industry/{farm.rs,fishery.rs,food_processing.rs,supermarket.rs,
  forestry.rs,sawmill.rs,construction.rs}`.
- **Tests:** `tests/food_chain.rs`, `tests/timber_chain.rs` (harvest never exceeds regrowth,
  carbon conserved from tree to house).
- **Done 2026-10-23:**
  - `forestry.rs`: even-aged radiata pine stands clearfelled at the NEFD's 28.2-year average age
    for 486 m³/ha (Lane 2007) and replanted, so harvest never exceeds regrowth (unit tests).
  - `sawmill.rs`: logs sawn at New Zealand's 1.81 m³ of roundwood per m³ of sawnwood (FAO/ITTO/UN
    2020). The rest is shared in North America's residue proportions as a stand-in, since New
    Zealand reports no material balance. The pack item had mislabelled those shares as New
    Zealand's and is corrected.
  - Carbon: wood carries radiata's basic density 0.38 t/m³ times a conifer's 0.51 carbon fraction
    (IPCC 2006 Tables 4.14, 4.3). `tests/timber_chain.rs` checks a century of plantation and mill:
    no overcut, and no carbon lost from felling to the mill's gate.
  - `construction.rs`: the reference house's wall frames (thinkstep 2022: 325 m² of framed wall,
    18% timber, 90 mm deep) built from the mill's timber, carbon kept from tree to house.
  - `farm.rs`: dairy land at the national 2.76 cows/ha and 400 kg of milksolids a cow (LIC and
    DairyNZ 2023-24, which checks against their 1,105 kg/ha), crops at FAOSTAT's 2023 New Zealand
    yields per hectare (vegetables are FAO estimates).
  - `livestock.rs`: ewes and cows at Beef + Lamb's Class 5 lambing (140.3%) and calving (87.5%);
    ewe lambs replace the 30% of ewes lost each year (Ridler's 25-35%, Country-Wide 2019) and the
    other lambs are killed the same season at 19.93 kg; calves at 20 months at the steer's 316 kg.
    No cattle replacement rate has a source yet (RB35's 13% counts only heifers calving at two),
    so every calf is finished and the cows are held constant; cull ewes' mutton is not counted.
    Sows farrow all year at NZ Pork's 1.7 t of carcass per sow (2022 annual report) at 71.1 kg a
    pig, killed at 5.5 months; the sow herd is held constant (no sow replacement rate read).
  - `food_processing.rs`: the farms' wheat, barley and oats milled and malted, and their whole milk
    (FAOSTAT 2023: 4,593 kg a cow) made into cream, butter, cheese, powder and so on, at New
    Zealand's extraction rates in FAO's Technical Conversion Factors (wheat 78% flour and 22%
    bran, butter 6.1% of milk). `tests/food_chain.rs` follows wheat to flour and milk to butter.
  - `fishery.rs`: a stock in Schaefer surplus production with depensation below a quarter of
    unexploited biomass, `r` the middle of Froese et al. (2017) Table 2's prior for its FishBase
    resilience class; the catch is capped at the surplus, so the fishery never takes more than
    grows. The depensation calculation now preserves a finite positive surplus when `B / k`
    underflows to zero but the equivalent `r B² / (k d)` remains representable. Not yet fed by
    the island's fish: their densities are upstream's (D55) and no species carries a resilience
    class. Since 2027-01-01 the sea holds a surveyed shelf's fish, which people can catch (D104).
  - The reference house's floor is a concrete slab on grade (thinkstep 2022 Table 2-2), so it has
    no floor timber. Its roof is "timber roof trusses (70x45mm SG8 H1.2 treated purlins)" over
    263 m², but the report gives the roof only as kg CO2e per m² (Table 6-7), not a timber volume.
  - **Done 2026-12-31 and 2027-01-01:** the farm is on the founders' land and feeds the island:
    potatoes, onions and pumpkins by season, milk, lamb, beef and pork, barley for the pigs, with a
    supervisor, growers and stock hands in cottages (D69, D75, D99, D105). Everything but the lambs
    is raised to the size of the town. Animals without feed give no milk and do not grow.
  - Still open: roof truss and other timber in the house (no volume source found), the plantation and
    farms on the map fed by the existing felling and hauling, a beef herd's replacement rate (the
    dairy herd's is DairyNZ's 22% a year; the ewe flock's Ridler's 25-35%; no beef-cow figure
    found), bread and other second-stage foods (neither
    FAO's conversion factors nor USDA AH-697 give a bread yield), the plants' energy use, and the supermarket.

### 4g. Task 8: town and workforce

- **Size (owner, 2026-10-15):** there is no target size. The town starts **tiny**: each
  enterprise opens with the smallest staff that can run it (two doctors for the whole town, for
  example, sourced per enterprise, not invented), plus their households. It grows as the
  businesses do: a business that needs more hands hires, and pays builders to renovate and expand
  its premises, so the town's size is an outcome, not a setting.
- **Residence (owner, 2026-10-13):** everyone who is not a founder, a founder's child or estate
  staff lives in the town. The town's homes and businesses, its doctors and hospital, its bank
  and its power company all belong to Gem-D (since 2027-01-01).
- **A growing country, not built towns (owner, 2026-10-13):** the simulation founds no further
  towns. People have free will: they may quit their jobs, leave their rented home, travel the
  island and live where they choose -- in a stick hut they build themselves if that is what they
  can manage (the materials model's shelter building is the start). Any new settlement grows
  from the original one by people's own choices. Upstream first: quitting, leaving and settling
  are decisions in the human mind. Once it exists, the Creator should offer the town (and, for staff,
  a cottage) as where a person lives, rather than only a spot on the estate.
- **Founding households (done 2026-10-23):** `regional/town.rs` founds one household per
  opening from the seed: the worker 20-64 by Stats NZ's 2018 ERP, the household's size by the
  2023 Census, a partner from the worker's band and children under 18 weighted by natural
  fertility at the mother's age (D67). `found_from_reference` adds the smallest general practice
  (one GP, HTRHN 2024, and two nurses at the average rural practice's nurse-to-GP ratio, HTRHN
  2023) and a school with a teacher per 25 children of school age (Ministry of Education's
  small-school staffing). Tests in `regional::town` and `tests/island_town.rs`. **Left:** the
  oil field's, gas plant's, depot's and store's own staff (no headcount found: Kupe about 35 and
  Tongariro hydro 40-45 are unverified; one operator looks after all the plants, D100).
- **Where (2026-10-23):** `property.rs` `town_site` puts the town on the dry cell nearest the
  town hydro plant's powerhouse, outside the estate's 2 x 2 block, the same cell for the same
  island. The town follows its power; nobody chose the cell. Island life founds the town at
  bootstrap (`install_town`, also on restoring an island saved without one): `town.rs`'s first
  staff and households are sampled whole through upstream's spawn (`settle_in_town`, keyed by
  their ids, born their age before the island's clock), stand on the town cell, have their
  bodies on the material ledger, and live outside the founders' household (`townsfolk`). Gem
  Health and Gem School open, Gem-D and Gem-K's, and hire their staff at the industry's ordinary
  hourly rate (Stats NZ QES 2026 Q2: health care and social assistance, education and training).
  Staff hours: a member of staff who is awake in the town and whose own choice is a working
  action (gather, mine, build, craft, transfer, code; not rest, food, water, shelter or company)
  works that time at their job, on the books for the next pay run; nobody is rostered (R14).
  Done 2026-12-28: each household has a home on the town cell (D70), the school is free
  (it charged tuition until 2027-01-01) and the practice charges for consultations (D71; there is no government to fund either, D62).
  Left: the town's other enterprises' openings; fees do not cover the practice's wages.
- **Files:** create `regional/town.rs`, `fixtures/island/workforce.json` (generated from the seed);
  generalise `regional/estate_layout.rs` to any high-detail site.
- **Tests:** `tests/island_town.rs`.

### 4h. Task 9: dashboard pages and the year's acceptance

- **Pages:** an Industry panel (2026-10-23: `GET /api/industry`, the fields, the plant's store,
  the accounts, loans and each business's last month close, with the money audit) is served;
  so are Power, Timber and Food panels and the latest payslips (2026-10-23: `/api/power`,
  `/api/timber`, `/api/food`, `payslips` in `/api/industry`). The owner's controls (pause,
  resume, step, snapshot, speed) already reach the island only as `IslandCommand::Control`,
  which the replay log records (Phase 4 Task 4). The Town page (Task 8) remains, and so does any
  industry control the owner wants (a price, opening a business) as a new recorded command.
- **Acceptance:** `tests/island_industry_acceptance.rs` (slow tier): one local year, every ledger
  closes (water, carbon, oxygen, methane, money), snapshot mid-year and resume to the same hash.
- **Benchmark** the full town and record it in the Phase 5 baseline.

---

## 5. Climate fidelity

| Item | What is needed |
|---|---|
| **D3 (rest)**: sea and land breezes, katabatic winds | A diurnal wind solver on the coarse grid (land-sea temperature contrast driving an onshore/offshore flow; cold-air drainage downslope at night), which would also let the coastal damping of the day-night range come from air carried off the sea instead of the observed coastal/inland ratio. The land's range itself is already physical (Panwar & Kleidon 2022). **Sources gathered 2026-10-14** (to be transcribed into the climate pack when used): poleward of 30° the linear response is coast-trapped with scale `l = N h / sqrt(f^2 - omega^2)` (Rotunno 1983, as printed in Crosman & Horel 2010, BLM 137, eq. 2b, p. 12); typical sea-breeze surface winds 6-7 m/s (Simpson 1994 via Miller et al. 2003, Rev. Geophys. 41, para 20); inflow depth 300-2500 m, ~700 m in Britain (Miller et al. 2003, para 44); New Zealand sea breezes "usually extend from the coast inland for 20 miles or more" in settled summer weather (Te Ara 1966, Winds); a land breeze "rarely achieves half of sea breeze wind speed" (Thompson 1998 via Khan 2010). **The difficulty:** with the island's own N (7 K/km) and a 0.5-1 km layer, `l` is 190-370 km, five to ten times the observed reach, because friction limits real breezes; and no amplitude scaling that includes rotation was verified. A solver needs a sourced friction or a calibration against the 6-7 m/s and ~30 km observations, stated as such. |
| **D25**: the SST season peaks 0.281 of the year after the solstice against 0.179-0.205 observed (ERSSTv5, derived 2026-10-14) | Diagnosed 2026-10-14: coupling the mixed layer to the air by bulk sensible and latent conductance shortens the lag to 0.145 but swells the annual range from 4.8 to 42.8 K, because it pulls the sea toward the energy balance's radiative equilibrium, which swings tens of kelvin. The owner question (regional or shared) does not decide it: either way the fix is a prognostic marine boundary layer whose air has its own heat capacity and is carried from upwind, which belongs with D29. The year test now measures the lag and holds it within 0.08 of the observed range. |
| **D4**: weather systems are parametric | No occlusion, no warm-front structure. A structural change to `synoptic.rs`; large. |
| **D38**: a quarter of the land gets under 460 mm/yr where most of NZ gets 600-1600 (NIWA) | Diagnosed 2026-10-14 (`tests/regional_rain_budget.rs`): before orography land gets 58% of the sea's rain, because upstream's rain-out weight follows the local column's vapour and relative humidity. The wind now carries specific humidity (median 533 → 657 mm, highlands 340 → 668). What is left needs rain driven by the vapour flux of the systems crossing the land, which belongs with D4. |
| **D29**: energy is audited per module | An end-to-end energy ledger across the coupled tick. |

---

## 6. Phase 5: the application

Plan: `docs/superpowers/plans/2026-10-01-island-app-ui-performance.md` (its checkboxes were never
ticked; `docs/ISLAND_SYSTEM_STATUS.md` is the evidence). Done: Tasks 0-2 (the crate on Bevy 0.19,
the projection, terrain and camera), 4b (the computer service), and parts of 3 (the island and
the estate drawn, the Maer-Ken models on the estate) and 5 (pause, speed and step from the
dashboard; the desktop panels).

| Task | Remaining | Needs |
|---|---|---|
| 3 | Individual stems in 3D around the yard are drawn (2026-10-14, `stems.rs`: up to 3,000 trunks within 250 m, at their own height and diameter); 2a standing biomass added 2026-10-23: `/api/cover.bin` tints the terrain and deterministic forest stand marks represent biomass (`terrain.rs`, `forest.rs`); realistic instanced trees beyond the patch remain open. Interiors (2b): entering a selected room via `estate::inside` added 2026-10-23; industry and town visualisation (2d, after Phase 4b), resource visuals and inventory icons (2c, after Phase 3 Task 2). Every building kind and vehicle is tested (2026-10-23): `property.rs` holds its kind lists to the founders' estate and checks each vehicle's model, and `tests/reading_an_island.rs` draws every building and item from a running island | Engineering |
| 4 | Done 2026-10-14: the person inspector (the backend's sections, with what they are doing and thinking, and family), the foundry (create somebody from the desktop), and the founders' portraits (the owner chose upstream's `new-gem-d` and `new-gem-k` and confirmed their provenance; `assets/humans/portraits/`). Nothing left | — |
| 5 | Done 2026-10-14 for the clock, controls and terrain cell (`apps/island_ui/src/inspectors.rs`): six speeds with requested and achieved, Save, the local date (year, day of 288, time of a 36-hour day) with Earth time elapsed, and the cell under the view with its biome, climate and production. A click on the estate picks a building, room, item or tree and the right panel describes it (`estate.rs` `pick`, `stems.rs` `describe`). Nothing left | — |
| 6 | Done; the owner accepted the default targets on 2026-10-14: `island_bench` and `benchmarks/2026-10-08-regional-baseline.json` (12.9 simulated days per real minute headless against a default target of one, so no fallback profile), the allocation-bound test (`tests/island_allocation_bounds.rs`, `construction-counters`), and formal predictive processing measured at 0.9% of the human step (`tests/island_dead_compute.rs`), so keeping it running costs little. The plan's Task 6 status has the detail | Targets confirmed: headless one simulated day per real minute, real time with the UI open. Formal predictive processing: the owner decided on 2026-10-14 to wire it into decisions, and it is (2026-10-15, `UPSTREAM.md` production item 6): what its critic learned each action is worth steers `AutonomousMind::choose_action`, and its critic learns from the action actually taken |
| 7 | The sync script is done (2026-10-14, `scripts/sync_maerken_upstream.py`, `UPSTREAM.md` § Sync procedure). The creator moved into `apps/island` (`island::population`) and `apps/island_humans` is retired. Pruning is the owner's call (the inventory recommends not to) | Engineering |
| 8 | Final acceptance: every design criterion run and recorded | All of the above |

**Replay-session reliability (2026-11-05):** the upstream-world `ReplaySession` latches the
first failed step/hash/state comparison and refuses further replay or verification. The
`stop_on_error=false` compatibility flag cannot skip a failed deterministic step. Over-budget and
backward-target requests are rejected before mutation; the session remains usable after either
preflight rejection. The backward-target change merged in PR #80 after exact-head fmt, Clippy, fast
tests, desktop/backend checks and both week/year reference-pack acceptance passed. A follow-up
(PR #81) makes the session's snapshot, current state, target, options and history fields private and
exposes immutable accessors, so callers cannot bypass the replay session's single-writer invariant.
Its exact-head workflow [#41928721548](https://github.com/dylmarriner/Maer-ken-island/actions/runs/41928721548) passed formatting, Clippy, fast Rust tests, both week/year reference-pack acceptance tests, desktop/render, installed backend, dashboard, computer service, repository scripts and dependency audit. PR #81 merged as `7af8bec18ddbada7ff6f537d73684d0b805dc329`. The nightly slow-test job was skipped by design; the required path-scoped week/year tests ran and passed. No island simulation constants, append-only island replay-log entries, snapshots or digest inputs changed.

A GPU frame-rate figure for `island-ui` is measured (2026-10-15, RX 470, 1600×1000, release,
without vsync): 255.6 frames/s on the island view and 508.9 on the estate, against 0.6 and 10.8
on the CPU (`docs/island/RENDER_STACK.md`). Other cards and window sizes are not measured.

---

## 7. Owner gates and upstream

- **Gates 1, 2 and 3 are closed** (owner, 2026-10-13): the island, its weather and the estate
  plan are the ones the project has been built on, and that is the approval. The island is no
  longer provisional. Do not reopen them as blockers; `resources.png` is still re-rendered when
  Phase 3 Task 2 lands, as a record rather than a gate.
- **Upstream pull requests** for every divergence in `UPSTREAM.md` (Phase 0 items 4-7, Phase 0c's
  biology, and the 2026-10-12 human-runtime changes listed there). The owner kept the pin at
  `7c05f0d` on 2026-10-09 because resyncing before these merge would mean reapplying them by
  hand.

---

## 8. Realism programme: humans, work and the living world (research 2026-10-13)

The owner's standard (2026-10-13): **everything replicates Earth life.** How humans function,
think, feel, sense, behave, invent and create, and buildings and resources really built,
gathered and carried. Three research passes compared the code with the real world, with
sources: [`docs/research/2026-10-13/`](docs/research/2026-10-13/) (`humans.md`, `work.md`,
`earth.md`, plus the raw source notes beside them). Their headline findings:

- **The body is realistic; the mind barely drives anything.** `choose_action`
  (`humans/autonomy.rs`) picks from needs and a few cell averages. Senses, memory, emotion,
  learning, culture and language are computed every tick and nothing reads them to act. There
  is no smell or taste; pain does not follow injury; skill never improves with practice;
  "invention" is a timer. (As researched in October 2026. Pain, practice, mood and memory of
  places have since been built: D45, D64, D48, D47.)
- **Most actions do nothing on the island.** The resource economy starts empty and the founders
  hold no tools or containers, so Gather, Mine, Craft and Build fail; only felling and hauling
  run, through `life.rs` `work`. The real labour models in `labour.rs` (dig, mine, pan, build a
  timber frame) are called only by tests. Food and water are taken from up to 2-6 km away the
  instant someone eats or drinks; carrying has no mass except for logs; buildings appear free.
- **The living world is one plant-carbon field and one assumed grazer pool.** NPP is set at
  bootstrap and ignores season and soil; people eat whole-cell biomass with no edible fraction;
  grazer faeces and deaths leak out of the books; nothing decomposes.

Rules for every step: each number is re-read at its source before it enters a pack (many
research figures came from search summaries and are tagged so); a departure is a deviation row;
changes to imported human code are recorded in `UPSTREAM.md` for the owner's upstream PRs; the
week digest is re-pinned only after the audit and both reference-pack slow tests pass.

Ordered by what most changes the founders' daily life:

| # | Step | Research | State |
|---|---|---|---|
| R0 | Honest register: deviation rows for every mind and sense gap; book grazer faeces and deaths to detritus; remove or wire dead code | humans §1.11, earth §4 Step 0 | Done: D44-D54 record the mind and sense gaps; litter, faeces and carcasses feed RothC soil carbon (`regional/soil.rs`, D43); the unused sparse plant view is gone |
| R1 | Water at home: a rainwater tank filled by simulated rain on the house roof, sized from the estate's own climate (ESR 2021 use, Harrison Grierson 2011 inflow model); people away from home drink where they find water; a dry tank means fetching by hand | work §3.2 | Tank done (PR #10, D42); R1b fetching by hand with two 20 L jerrycans when dry done (PR #12) |
| R2 | Mass-based carrying and real containers: load limits by body mass, pace and energy by load | work §3.1, §2.2 | In part (2026-10-14): load limits by body mass; pace under load from measured self-selected speeds; energy by load from Pandolf's equation for water fetched by hand. Open: a general mass inventory of what each person holds, and baskets, sacks and packs |
| R3 | An edible food base: edible fractions, foraging with a food store at home, seasonal and soil-limited plant production (D31) | earth Steps 1-2, work §3.3 | Started (#42, D57): people eat only a forest's fruit and seed, grown at NPP times Ward et al. 2025's reproductive allocation, not its wood. A meal is now gathered before it is eaten: the walk to the food and back, and the meal's energy over Kelly's (2013, Table 3-4) acorn return rate, 821 kcal/h, at the Compendium's foraging MET. At home the household keeps a food store: one trip gathers what everyone at home owes, carried back within the forager's sustainable load (R2), and the others eat from the store (2026-10-15). Search time on top of Kelly's post-encounter rate: 0.5 h per hour of handling, from O'Connell and Hawkes's (1984) Alyawara fruit trips (2026-10-22). That search now slows as the cell is picked over: Holling's (1959) disc equation finds food in proportion to how much there is, so search is the measured 0.5 h times a year's crop over what is left (2026-10-23). Left: spoilage, bracken and raupo once their extent per cell is sourced, seasonality, soil limits (D31) |
| R4 | Firewood, drying (D40), fire and cooking | work §3.4, §2.5-2.6 | In part: logs dry (D40); splitting done 2026-10-23 (D63), only split wood burns; the house's log burner with a wetback cooks and warms the water at HEEP's solid-fuel rates (942 and 908 kWh a year, D59, 2026-10-23; the owner ruled out the gas stove), and heats the lounge when somebody there is cold (2026-12-29, D52). Meals are cooked for whoever is at home, when somebody sits down to one, by whoever sits down first, in the town's homes too (2026-12-30, D59). Every town home and cottage has had its own log burner and wetback since 2027-01-01, with firewood from Gem Forestry (`regional/home_fires.rs`, D106). Open: the wetback as a hot-water store, fire tending and fetching time; buying a gas or electric stove (upstream `ActionKind::Buy`) |
| R5 | Every action takes its real time (D9): gather, mine, build with delivered materials and visible progress, craft chains; skill improves with practice (power law) | work §3.5-3.8 | Started (2026-10-14): mining a placer is timed (D9); the first building, a 10 m² firewood shed, takes its timber from the store's seasoned wood and the packs' timber-frame hours with the powered saw (D60); the starting estate counts as pre-built (D60, the owner's ruling). Breaking out building stone is timed, and a stone house takes 62 t of it (2026-12-29, D87). Open: gathering clay, sand and gravel, hauling, a covered stack's drying, craft chains, skill |
| R6 | Senses and perception as things (sight, hearing, smell, taste, touch and pain from injury), memory of places, and choices that use memory, emotion, goals and personality | humans ranks 1, 3 | Started 2026-12-29: in the dark, from the end of dusk, people see only the ground they stand on (D86), and people talk to and touch only those who are with them, not somebody 2 km off (D89). Memory of places done (D47). Open: hearing anything but talk, smell, taste, weather and eyesight; the rest of the choices, personality among them (tried and taken out on 2026-12-30, D47) |
| R7 | Emotion by appraisal with mood; per-person bonds and cooperation (bonds from time spent talking, and telling each other of food and water: done 2026-12-26, D49; giving a hungry friend a meal: done 2026-12-29; two sharing a job of felling or building, and a household building its hut together: done 2026-12-30; friends joining in at a hut: done 2026-12-30, D92; trust: not); teaching (tasks: done 2026-12-29, D64; techniques: building in stone comes from building and from lessons, done 2026-12-29, D46; the hand-made recipes: not); dependent children (fed by their carers: done 2026-12-29, D85; learning to move and to speak: done 2026-12-30, D50); invention from experience, not a timer | humans ranks 2, 4-6 | Open |
| R8 | Game and hunting, fish and shellfish, farming and livestock | earth Steps 3-4, §2.5 | In part (2026-10-23): animal and fish nodes per cell from `regional/species.rs`, a Schaefer fish stock (`industry/fishery.rs`, Froese et al. 2017) and farm and livestock models (§4f), none worked by anyone yet. Hunting needs a choice to hunt from `humans/autonomy.rs` (no hunt action exists; R14), encounter rates from the nodes' densities, and post-encounter return rates, which Kelly (2013) Table 3-4 lists (deer 17,971-31,450 kcal/h, rabbit 8,983-9,800, trout by spear 17,700-24,400, shellfish 300-14,100) |
| R9 | Thermoregulation from sources, clothing and shelter; injury, accident and illness by mechanism; sleep stages | humans ranks 7-9 | In part: clothing, feeling cold, shivering, going in to the fire (2026-12-29, D52), sweating, thirst from work resting from the heat, and sunshine and shade (2026-12-30, D52), sleep stages and waking to a crying child (2026-12-30, D53). Whoever is attacked shouts and may wake the house (2026-12-30, D53), and a cut at work can go bad (D84). Open: waking to storms, engines and alarms; accidents at work and at home (D51), one illness with treatment (D84) and one that passes between people (2026-12-29, D88), migraine and cystitis (2026-12-31, D97) done |
| R10 | Disturbance and succession, fire, predators, pollinators, disease of plants and animals | earth Steps 5-7 | Wildfire since 2026-12-30 (D90). People get out of its way (2026-12-30). Open: fires that reach homes and stock, and fighting them; succession; predators, pollinators, disease |
| R11 | Everything is learnt (owner, 2026-10-23): no one is born able to do a task; each skill rises with every repetition (a learning curve), making the task faster and its result better, and fades with disuse; free will picks what to do from what a person needs and wants. Takes over R5's "skill improves with practice". Distinct from Task 6's `TradeQualification` (a credential, not a skill) | Needs sources: learning-curve exponents per kind of task (only crosscut felling found), quality with skill, teaching | Started 2026-10-23 (D64): everyone learns felling, splitting, panning, foraging and building by doing, from one sourced curve, and forgets with disuse. Teaching done 2026-12-29: whoever is practised shows whoever they talk to. Open: per-task curves, quality, other tasks |
| R12 | The body trains (owner, 2026-10-23): physical work builds stamina (aerobic capacity) and muscle; lifting raises the load a person can lift; inactivity and eating beyond need do the opposite (detraining, fat gain); body composition changes how a person looks. R2's load limits then follow each person's own strength | Needs sources: VO2max and strength gains with training load, detraining rates, muscle protein accretion and loss, energy surplus to fat mass | Started (D65): everyone's VO2max, strength and lean mass follow what they do. Age and the energy limit done 2026-12-29: stamina, strength and the lean share fall with age, and muscle is not built out of a food shortfall. Open: protein limit, muscle groups |
| R13 | Genetics (owner, 2026-10-23): a DNA-like genome, half from each parent, sets each person's starting point and limits (height, build, trainability, predispositions) | Needs sources: heritabilities of the traits modelled; touches birth (`reproduction.rs`) and how the population is stored | Started (D66): everyone carries two copies of each chromosome, half from each parent, which set VO2max and strength. Height follows the parents' since 2026-12-29 (D66), temperament (D54), and hair, eyes, skin and build (D66) since 2026-12-30. Open: other traits |
| R14 | Free will: each person chooses for themselves who to be and what to do (owner, 2026-10-23, below) | humans ranks 1, 3 | Open |

**Owner decision (2026-10-23), in the owner's words:** "the humans in this need to learn to do
things and have free will to decide what they need and want to do. all things must be learnt and
over time as they do something more often they get better and better. when they do physical
activities that increases stamina and muscle mass which changes physical appearance and if they
are lazy and do nothing but eat all day that does the opposite. if they lift things they get
stronger and can lift heavier things everything needs to be trained essentially like humans on
earth do. they also need to have a double helix like humans do." R11-R13 record it; each number
they need is sourced into `fixtures/reference/` before it is used.

**R14, free will (owner, 2026-10-23).** In the owner's words: "this isnt a simulation where the
humans are npcs and are coded and told what to do. the humans need to be like real life humans
and have their own thoughts and decisions and actions and consequences. they need to simulate the
closest thing to conscious beings with free will who can be who they want to be and do what they
want to do", and "not just founders all humans". R11-R13 (skills, fitness, genome) and R14
therefore cover every living human, keyed by agent id, children and townspeople included.
What it takes:

- **Nothing assigns anyone a job, task, schedule or purchase.** The island offers affordances
  and their consequences; the choice is the person's, from `humans/autonomy.rs`
  `choose_action` (needs, learned values, drives, personality, predictive policy). Today
  `IslandLife::work` picks the concrete job by rule inside the economy's `Gather` (it hauls a
  log lying on the ground before felling): those rules stand in for the person's choice and
  are to be replaced by the person choosing among the concrete jobs they can see.
- **Done 2026-12-30: leaving a job.** Somebody not paid in full weighs whether the job is still
  worth it and may walk out, still owed; the post is open to others (D91). The People page shows
  what each person wants, likes and is good at.
- **Done 2026-12-30: callings turn the choice.** Of gathering, mining and building, what a
  member of the founders' household wants to be and has come to like now weighs in the choice
  itself (`WorkPull`, `humans/autonomy.rs`), and every kind of work they do teaches them once a
  day whether they like it. Open: the townspeople, whose work is their job; plans over days.
- **Done 2026-12-30: paid holidays.** Staff take the leave they earn, and are paid for what they
  never took when they leave or die (D62). Open: sick leave and public holidays.
- **Done 2026-12-30: learning a profession.** Whoever would like to doctor, nurse or teach, and
  has no job, learns it beside somebody who does, for the hours of the degree, and can then take
  the post (D91). Open: other trades that need a ticket, and learning while in another job.
- **Done 2026-12-30: where they live.** Partners move in together, grown children leave a full
  home for an empty one they can pay for, and whoever is no longer wanted moves back (D93).
  Homes for a growing town are built by the forester since 2026-12-31 (D101).
- **Who they want to be:** person-owned aspirations formed from personality and experience
  (what they did, what it earned them, who they admire), which bias `choose_action` and hold
  multi-day plans (build a house, learn a trade, save for a stove).
- **Their own purchases:** households buy LPG, stoves or anything else only by deciding to
  (upstream `ActionKind::Buy`), never by a delivery written into the island.
- **Consequences feed back:** skill (R11), fitness and appearance (R12), money and health are
  what the mind learns from (`learn_from_outcome`), so a lazy, well-fed person grows weak and
  fat and a labourer grows strong, and each can see it and choose differently.
- **Files:** `humans/autonomy.rs`, `regional/life.rs` (`work`, `economy_action`), a new
  `humans/aspiration.rs`; upstream first where the mind is imported code (`UPSTREAM.md`).

Still unsourced and needing a second pass before use (not to be typed in): edible and carcass
fractions, fruit and seed yields, foraging return rates, firewood per person per day, cordage
rates, novice-to-expert ratios, smell and taste thresholds, clothing insulation, bird and
invertebrate densities, fire danger indices (see each report's "unsourced" section).

## Housekeeping

- **The repository is public.** The licence stays all rights reserved (`LICENSE`), so the code is
  readable but not licensed for reuse. Two things follow:
  - The founders' GLB models (`assets/humans/GemD.glb`, `GemK.glb`) and their two portraits:
    the owner confirmed on 2026-10-14 that all four are theirs to use and distribute
    (`assets/CREDITS.md`).
  - A scan of the whole git history on 2026-10-13 found no keys, tokens or private keys;
    `deploy/island.env` holds empty token placeholders. Keep secrets in environment variables.

- **Nightly slow job:** green on 2026-10-13 (58 minutes), `island_ui` included: Bevy builds
  without ALSA or libudev headers now that its audio and gamepad features are off. The same
  night's `dependency audit` was red on RUSTSEC-2026-0344 (ruzstd), fixed in PR #15; that PR's
  `.cargo/audit.toml` ignore is to be removed once a `bevy_image` release takes ruzstd 0.9.1.
- **Remove the Snyk GitHub App** (owner's action). It is out of quota and posts an error on every
  push; the `dependency audit` CI job replaced it.
- **Firecrawl credits ran out** on 2026-10-12. WebSearch and the TinyFish fetcher still work for
  sources; the container's own network blocks most hosts.
- **Persist digests.** `WEEK_DIGEST` is `61ffaa6a559b5a8f503b7b6c707ca5f8cf634be9eebec64a1af6652706c2478a`; the planetary topology pin is
  `e4ece246…73e2`. Any change that moves either is a behaviour change and must say so.


## 2026-11-02 continuation: live People inspector refresh
- The People inspector formerly loaded each person's record only on selection, even while the island clock continued ticking. It now refreshes the selected **live** record every five seconds without a loading skeleton or URL change; hidden tabs and stored-only populations do not poll.
- Added a non-overlapping inspector controller: a new selection aborts a pending refresh, stale responses cannot overwrite a different person, and a transient poll error preserves the last successful record. JSON export continues to represent the exact displayed snapshot. No simulation logic, deterministic replay hashes, ledgers or source packs changed.
- OpenCommander `amd`: **29/29** targeted Node tests passed (three new inspector tests), JS syntax, `cargo fmt --all -- --check`, and `git diff --check` passed. Rust and full CI on the new SHA are pending.
- [x] Exact-SHA CI; [x] slow week/year deterministic replay and carbon/water/material ledger acceptance (PR #30's exact head passed all eight CI jobs that run on a pull request, and locally the full engine suite, the week and the year (2026-12-31)); [ ] sourced ecology/industry and human autonomy milestones. Next: verify CI and run slow tests, then advance a sourced physics/industry slice.


## 2026-11-02 continuation: live People roster independent of stored population

- Verified the canonical dylmarriner/Maer-ken-island remote and PR #68; previous exact-head [CI #41333346433](https://github.com/dylmarriner/Maer-ken-island/actions/runs/41333346433) **passed**.
- Found the live People page eagerly fetched /api/humans (stored Phase-0b population) before choosing /api/world/humans (running island). A stale or inaccessible stored endpoint could blank the **live** roster even though the running island was healthy. Now selects the source first and fetches only the relevant roster; a failed live request is not silently replaced by unrelated stored records.
- Regression tests failed before the change (missing roster-source helper), then **32/32** Node dashboard tests passed including three new source-isolation cases. JS syntax, Cargo formatting and Git diff checks passed on OpenCommander amd. No simulation, ledger, snapshot, seed, source pack or replay digest changed.
- [x] Exact-new-SHA CI green. [x] Slow week/year replay hashes and water/carbon/material ledger acceptance (PR #30's exact head passed all eight CI jobs that run on a pull request, and locally the full engine suite, the week and the year (2026-12-31)). [ ] Sourced ecology/industry, autonomy and open owner decisions.
- Next: confirm CI and run the capacity-safe slow simulation acceptance; then advance a sourced physics/industry milestone.
### Fishery representable-surplus and interval-underflow follow-up (PR #118)

PR #118 merged to `main` as `134082a1c1bbcea837acc58344572476e8b14f74`. Exact-head workflow [#42331600091](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42331600091) passed formatting, Clippy, fast Rust tests, desktop build/tests/rendering/input/frame-cost acceptance, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.

The non-depensated Schaefer path recovers a representable final surplus when `r * (1 - B/K)` underflows as an intermediate, and returns `UnrepresentableGrowth` when positive mathematical annual or interval growth is below binary64 range. Regressions cover log-space recovery, minimum-subnormal time steps and stock immutability. See `docs/handoff/FISHERY_INTERVAL_UNDERFLOW_20261107.md`.

## Fishery zero-catch remainder representability (PR #119)

PR #119 merged to `main` as `9cc2b15808c57bd5f61d305bca6122e79820c6bc`. Exact-head workflow [#42336338097](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42336338097) passed formatting, Clippy, fast Rust tests, desktop build/tests/rendering/input/frame-cost acceptance, installed backend, web dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.

The production guard now rejects every positive unharvested growth remainder that rounds away when added to existing biomass, including zero-catch steps. Full harvest remains valid because no unharvested remainder is expected. Regression `unharvested_growth_below_stock_ulp_is_rejected_without_mutation` verifies a positive ~4e-200 interval increment against 1e-100 biomass, the typed error and unchanged stock. See `docs/handoff/FISHERY_ZERO_CATCH_REMAINDER_20261107.md`.

## Fishery MSY diagnostic representability (PR #120)

PR #120 is rebased onto `main` after #119 merged. The production change adds `UnrepresentableMsy` and `UnrepresentableMsyBiomassTarget` when mathematically positive MSY or peak biomass rounds to zero. If the fast MSY path rounds to zero, `msy_t()` multiplies the three 53-bit significands exactly and compares the product with 2^-1075; only a product strictly above half the least subnormal becomes one subnormal unit, while an exact tie rounds to even zero. A genuine zero selected growth rate remains valid, and representable subnormal targets remain accepted. Regression `positive_but_unrepresentable_msy_diagnostics_fail_closed` covers unrepresentable targets; `msy_recovers_exactly_representable_subnormal_results_after_double_rounding` covers three positive cases, and `msy_exact_half_subnormal_ties_to_even_zero` pins the tie rule.

Code commit: `1d7d9789`; checklist reconciliation: `6c786636`; canonical status reconciliation: `46785b65`; rebased handoff: `23ed51ef`. The PR branch now points to current `main` after #119 merged. Exact-head CI is required on the final reconciled PR head; do not merge while fast Rust tests or any acceptance jobs remain pending. Fishery remains standalone pending sourced species-specific stock/effort data and owner-approved workforce integration.

## Fishery biomass-increment precision (PR #121, stacked on PR #120)

The next fishery material-ledger gap is a positive unharvested growth increment that rounds to the wrong non-zero biomass delta. The existing #119 guard catches increments that disappear entirely, but at large stored biomass a value such as `2^53 + 3` rounds to `2^53 + 4`; a five-tonne increment can round down to four tonnes. The new `BiomassIncrementUnrepresentable` guard compares the stored biomass delta with the requested unharvested increment using the same 1e-12 relative tolerance already used for cumulative landed mass. Genuine zero growth, full harvest, and ordinary floating-point accumulation remain valid.

Regression `biomass_increment_rounded_up_or_down_is_rejected_without_mutation` pins both upward and downward cases and asserts that failed steps leave the entire stock unchanged. PR #121 is stacked on the review-corrected PR #120 branch so the MSY diagnostic work remains an explicit prerequisite; merge #120 first, then rebase and rerun #121 on current main. Exact-head Rust, Clippy, desktop/backend and reference-pack checks are required before merge. Fishery remains standalone pending sourced species-specific stock/effort data and owner-approved workforce integration.


## Replay sequence acceptance follow-up — 7 November 2026

- [x] Preserve sparse imported sequence identifiers in replay output.
- [x] Reject backwards per-tick identifiers before command mutation.
- [x] Regression for shuffled sequence identifiers 12 and 7.
- [x] Finish exact-head PR #123 CI: workflow #42417673535 passed all required non-nightly checks.
- [x] Merge PR #123 as `f62afa24fbc6e22bcdf36042a65cbddb4fc8df1d`.
- [x] PR #124 timber work was superseded by the later current-main reconciliation branch (#127).


## Timber cross-cut conservation and reservation rebase — 8 November 2026

- [x] Port exact binary64 remainder allocation for length, dry mass, carbon and water onto current main.
- [x] Derive piece centres from accumulated conserved length.
- [x] Preserve the replay-compatible empty-ledger Debug representation while including non-empty pending reservation IDs.
- [x] Enforce valid finite physical state before log ingress or cross-cut materialisation.
- [x] Reject zero, overflowing, occupied, unreserved and oversized piece-ID ranges before mutating the ledger.
- [x] Make haul planning an immutable preview and reserve the exact range only after founder acceptance.
- [x] Add regressions for bit-identical material totals, ID reservation boundaries, invalid state, zero/oversized cuts and declined-haul allocator preservation.
- [x] Run exact-head `cargo fmt`, Clippy, fast Rust tests, desktop/backend acceptance and week/year reference packs on the rebased head. Merged long since; PR #30's exact head passed all eight CI jobs that run on a pull request, and locally the full engine suite, the week and the year (2026-12-31).
- [x] Reconcile review threads and merge only after all required exact-head checks pass.

Evidence: `docs/handoff/TIMBER_CROSS_CUT_REBASE_20261108.md`.


### Fresh-main timber rebase CI — 8 November 2026

- PR #127 is the current integration branch after replay PR #123 merged to main; original PR #124 remains draft and must not be merged.
- Current handoff: `docs/handoff/TIMBER_CROSS_CUT_REBASE_20261108.md`.
- Exact-head workflow #42431547467: formatting and Clippy passed; fast Rust tests, desktop, installed backend and week/year reference packs were still running at the latest inspection. Dashboard, dependency audit, computer service and repository scripts passed. Nightly slow tests were skipped by design.
- Re-run all required exact-head checks after the latest handoff-only commit; do not treat predecessor-head results as current.

- Material amount PR #129 first exact-head workflow [#42464939304](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42464939304) checked out merge ref `d6c9ad45` and failed at `cargo fmt --all -- --check` on the compact `InvalidAmount` enum variant layout. No Clippy or fast-test result was reached. Exact rustfmt layout was applied in `fb866220`; fresh exact-head verification is required.
- PR #129 regression coverage also verifies that two duplicate 2 kg + 3 kg gold inputs succeed against 6 kg stock when returned as 5 kg output, preserving the final inventory. The test change is included in the final exact-head run.
- PR #129 also applies the amount guard to `bank_mined`, preventing negative clamping and non-finite mineral stock from bypassing `take`. The only simulation call site supplies mined `work.product_kg`; regression coverage checks negative and infinite inputs leave existing inventory unchanged.


## Material stock overflow follow-up — 8 November 2026

PR #129 now also preflights resulting stock totals, not only individual finite/non-negative inputs. `bank_mined` rejects a finite deposit that would overflow existing inventory. `craft` simulates post-debit output additions in their original order and rejects overflow before any debit/output mutation. Regressions cover an overflowing second mined deposit, craft output overflow against existing stock, and duplicate outputs whose finite quantities overflow when combined. Exact-head CI must be rerun for the new head; no local Cargo result is claimed.


- PR #129 exact-head workflow [#42469507804](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42469507804) found one rustfmt-only layout difference in the new stock-overflow test. Applied the formatter's requested single-line call form; Clippy and fast tests were skipped by the failed format gate. Fresh exact-head verification is required.


## Material source-inflow boundary follow-up — 8 November 2026

- PR #129 now validates `gather_fossil` inputs and resulting stock before any stock/flux mutation.
- PR #129 now validates `gather_water` input and destination-stock capacity before changing hydrology or flux records.
- Regression tests cover negative, NaN, infinity, fossil-stock overflow, water-stock overflow and unchanged source-cell water on refusal.
- Source commit: `b06169fc6c47bc52a2ffb2917e8b98a3be7afcf1`; tests: `00ec798a4fad3b110009195e911a0a30b68a0371`; handoff follows.
- Exact-head CI must complete for the latest PR head; no local Cargo test result is claimed.


### Latest exact-head CI correction — 9 November 2026

- PR #131 exact-head workflow [#42488473527](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42488473527) passed Rust formatting, then Clippy failed on two ignored `Result` values in the overflow-test fixtures after `MaterialLedger::inject` became fallible.
- Corrected both fixtures to assert that finite maximum-sized Wood and Water seed injections succeed and return the requested stock quantity.
- Test commit: `08b9278ace557ccc622de60119f1209145ce263f`.
- Fast tests were skipped on the failed head; fresh exact-head formatting, Clippy, fast tests, desktop/backend and week/year reference-pack checks remain required.


### Follow-up rustfmt correction — 9 November 2026

- Fresh workflow [#42491631214](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42491631214) stopped at formatting after the ignored-Result correction; rustfmt required both `inject(...).expect(...)` chains to wrap across method-call lines.
- Exact formatter output committed as `3987778c8dac1a8fdbe47d9aa39c3c58a1b91a91`.
- Formatting, Clippy and fast tests must be reverified on the new exact head.


### Rounded-away positive injection guard — 9 November 2026

- Found a binary64 conservation edge case: a finite positive material injection can round away when added to an already-large stock (for example, `f64::MAX + 1.0 == f64::MAX)), while the flux ledger would still record the inflow.
- `MaterialLedger::inject` now rejects positive increments unless the resulting stock is strictly greater than the previous stock, before inventory or ledger mutation.
- Regression tests cover both Wood and Water at `f64::MAX`, asserting typed rejection and unchanged stock/flux entries.
- Commits: production `a27d9af74d7a74d06e6cd776245e64f4e2513c16`; tests `534ad3279a8fe916d6d6bfd7d50e42ccde7413ae`.
- Fresh exact-head CI is required; no local Cargo result is claimed.


## Latest PR #134 verification correction — 9 November 2026

- Exact-head workflow [#42528864382](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42528864382) passed formatting and Clippy; the fast suite failed only because `docs/TESTING.md` still published the old week digest after the audited `WEEK_DIGEST` pin changed.
- Updated `docs/TESTING.md`, `docs/handoff/STATE_OF_THE_ISLAND.md` and `HANDOFF.md` to the audited `61ffaa6a559b5a8f503b7b6c707ca5f8cf634be9eebec64a1af6652706c2478a` value.
- Documentation commits: 05db67f4ec4aef300bc8181132ce9eab0e46c85e, 8ce576797ecc7b46f3bb19e1ffa3ce0b1763594d, 056eedc65aa61150305fadaaa92e7f7a9344eb6d. Handoff commit: 0b64c42b39d3dd6f2b7e05d6d5084e710afb86d1.
- Fresh exact-head fast tests and full acceptance remain required. PR #134 must not be merged on the predecessor run.
- The no-Result ingestion guards for `receive_felled_wood`, `receive_felled_log`, `capture_roof_water` and `season_stored_logs` are in separate draft PR #135; keep that work independently verified.

## Latest PR #135 fast-test correction — 9 November 2026

- Exact-head workflow [#42528709057](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42528709057) passed formatting and Clippy; one seasoning aggregation test failed because its audit baseline began after setup flows while the close step included the historical setup ledger.
- Corrected the regression to audit only a fresh ledger containing the seasoning operation. Production code was not changed by this correction.
- Test commit: `e9aeb11d3d168aa54ee8751245c4e06289ebec1d`; handoff update: `497b6a04d910e1b7e434466f28c0089d9b5e0349`.
- PR #135 remains draft. Run exact-head formatting, Clippy, fast tests, desktop/backend and week/year reference-pack acceptance before review/merge.
- The remaining no-Result ingestion paths are tracked in PR #135: `receive_felled_wood`, `receive_felled_log`, `capture_roof_water` and `season_stored_logs`.

## D40 two-person Ute cross-cut — 9 November 2026

- [x] The Ute haul plan can select the two-person crosscut saw when a second gathering founder is available and the crew cut is faster than the axe plan.
- [x] Persist one primary crew task; charge the partner's own MET/energy separately without duplicating material mutation.
- [x] Fall back to the axe if the partner leaves gathering/outdoors work; regression now removes the partner from the work site and verifies the persisted task becomes a solo CrossCut.
- [x] Reserve each selected saw assistant for one crew in the current work tick; a later primary cannot claim a founder already assigned to an earlier crew.
- [x] Regression covers deterministic partner selection, Ute selection, ID reservation, both founders' energy, and exclusion of an already assigned assistant.
- [x] Verify exact-head Rust, desktop and installed-backend CI: PR #30's exact head passed all eight CI jobs that run on a pull request, and locally the full engine suite, the week and the year (2026-12-31).
- [x] Add full-duration cross-cut completion/conservation and interruption/restart acceptance: `two_person_ute_crosscut_restores_and_completes_the_full_material_haul` runs the whole job across a restart, and `a_saw_cut_its_partner_leaves_is_finished_alone_after_a_restart` (2026-12-31) has the partner walk off mid-cut.
- [x] Continue terrain-aware routes and vehicle positions: ways go round buildings and the sea (`IslandLife::way_m`, `timber::terrain_route`), and a vehicle stays where it was left (`stands_at_m`). What is still missing is in D40.
