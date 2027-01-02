# Upstream provenance

**Since 2026-12-26 this repository stands alone (owner).** Nothing is sent to or synced from
`dylmarriner/Maer-Ken`. This file records where the imported code came from and what has changed
since; every "needs an upstream PR" and "before the next resync" below is history.

Source repository: `dylmarriner/Maer-Ken`
Source commit: `7c05f0dcf254387ffd7322dbb525fe4807228602`
Extraction date: 2026-10-01

Imported directly from that commit:

- `crates/mk_core`
- `crates/mk_engine`
- `crates/mk_interventions`
- `fixtures/human`
- canonical human schema documents under `docs/canon`
- `tools/blender/generate_human_model.py`
- Gem-D and Gem-K GLB assets

Intentional island divergence at extraction:

1. `mk_engine::humans` is public in this repository so the island application can use the human runtime directly.
2. `apps/island_humans` was new and owned island population bootstrapping; on 2026-10-14 (Phase 5 Task 7) it moved into `apps/island` as `island::population` and the `island_humans` binary, and the crate was retired.
3. A small amount of rustfmt-only normalization occurred in copied source files.

## Sync procedure (Phase 5 Task 7, 2026-10-14)

`scripts/upstream_imports.json` is the import set, file by file: each group names the upstream
commit it is pinned to, the directories imported whole (`crates/mk_core`, `crates/mk_engine`,
`crates/mk_interventions`, pinned at `7c05f0d`) and single files with their upstream and local
paths (the human fixtures, the canonical schema documents, the founders' GLBs and the Blender
generator at `7c05f0d`; the Phase 5 assets, asset generators and computer service at
`3508e61`). It was built by matching every local file's git blob against both upstream trees:
143 of 147 matched byte for byte; `docs/canon/HUMAN_SYSTEM_STATUS.md` and the computer
service's `package.json` and `package-lock.json` are mapped by path because the island has
changed them, and `assets/CREDITS.md` is the island's own.

```bash
# What changed upstream in what we imported (never writes):
python3 scripts/sync_maerken_upstream.py --check <Maer-Ken checkout> [--to <rev>]
# Bring it across at an explicit commit, on a clean worktree:
python3 scripts/sync_maerken_upstream.py --apply <Maer-Ken checkout> --commit <sha>
git diff   # island divergences (this file) show as reverted lines; put them back by hand
```

`--apply` refuses a dirty worktree and a commit the checkout does not have, never touches files
the island added inside an imported directory, and moves every pin to the new commit. Its tests
(`scripts/tests/`, CI job `repository scripts`) run both modes on throwaway repositories.

**Drift on 2026-10-14.** Upstream `master` is `3508e61`. Against it, the Phase 5 group is
unchanged, and these imported runtime files have changed upstream since the `7c05f0d` pin (the
divergences the owner kept the pin for are on this side, not those):

- `crates/mk_core/src/flux/mod.rs`
- `crates/mk_core/src/human/profile.rs`
- `crates/mk_engine/src/biosphere/marine.rs`
- `crates/mk_engine/src/biosphere/mod.rs`
- `crates/mk_engine/src/conservation.rs`
- `crates/mk_engine/src/humans/brain_regions.rs`
- `crates/mk_engine/src/humans/mesoscale_brain.rs`
- `crates/mk_engine/src/world_integration.rs`
- `crates/mk_engine/tests/benchmark_verification.rs`
- `crates/mk_engine/tests/conservation_audit.rs`

## Phase 0 divergences (2026-10-02)

Each of these changes imported code. None has been proposed upstream yet; per the roadmap, human behaviour and biology changes should be made upstream first and synced, so items 4-7 need an upstream PR before the next resync.

1. `mk_core::flux` — the `reservoir_all` test now checks every `Reservoir` variant exactly once through an exhaustive `match` (the old hard-coded count of 31 was stale; there are 32).
2. `mk_engine::world_integration::step_ledger_clear` no longer clears `audit_trail.entries`. `step_world` already clears them on entry, so the trail stays bounded to one tick and is observable after `step_world` returns. Snapshots now carry one tick of audit entries.
3. `mk_engine::io::encryption` — `parse_storage_key` validates length and ASCII hex instead of panicking; the key file is created atomically with mode `0600` (temp file plus hard link, falling back to exclusive direct creation on filesystems without hard links); `EncryptionError` implements `Display`/`Error`. `HumanStorage::try_new`/`try_with_key_hex` propagate key errors, and `HumanStorage::new` logs instead of silently downgrading. `World::enable_persistent_humans` uses `try_new`.
4. `mk_engine::humans::computer_bridge` — retries go through `retry_with` and `RetryPolicy`. `SendEmail` is never retried on a timeout, and the final attempt's real error is returned (it used to be reported as `RateLimitError`).
5. `mk_engine::humans::registry` — who exists no longer depends on the disk. `add_human`, `create_human` and `create_named_human` reject duplicate ids (`HumanStorageError::DuplicateAgent`) before inserting, otherwise insert first and then write the folder. `create_human`/`create_named_human` now return `Result<(), _>`. `seed_founders`, `deliver_due_births`, `spawn_human` and `enable_persistent_humans` keep humans when a folder write fails; `sync_to_storage`, `sync_human_to_storage` and `record_event` return their errors.
6. `mk_engine::humans::registry` — an agent-id index (derived, never serialized) makes id lookups O(1); iteration order is unchanged; `get_all_humans_mut` returns a slice.
7. `mk_engine::humans::HumanSystem::step_dialogue` — pairing is O(n log n) and realistic: each human is in at most one conversation per step, partners are chosen by relationship, mutual approach and distance. Behaviour change: pairing is one greedy matching in which family pairs (founders, child–parent at any distance, adjacent siblings) outrank neighbour pairs and rotate by a per-tick hash, so a child talks to one parent per step rather than both, and the founders still talk to each other and to their children over time. Conversations still last one step; multi-step conversations are not modelled.
8. Clippy cleanups: removed the unused `HYDROLOGY_SPIN_UP_STEPS`/`HYDROLOGY_SPIN_UP_STEP_SECONDS` constants and `BrainRegionsSnapshot::resting_mean_activation`, and used `RangeBounds::contains` in `orbit`.

## Phase 0b divergences (2026-10-02)

1. `mk_engine::humans::spawn` (new) — the human-building core of `interventions::spawn_human` is extracted into `build_spawned_human`, `build_authored_human` and `agent_id_for_name` (now taking a `HumanRegistry` instead of a `WorldState`), with `SPAWN_HUMAN_EPOCH` moved alongside. `spawn_human` calls them, so intervention spawns are unchanged (all intervention tests pass unmodified); the island population uses the same functions to create people without a planetary world. Suitable for upstreaming as a pure refactor.

## Phase 0c divergences (2026-10-07)

Human biology changes made here to pass `crates/mk_engine/tests/human_realism.rs` against `fixtures/reference/humans/`. Like Phase 0 items 4-7, each needs an upstream PR before the next resync; cognition and behaviour code is unchanged.

1. `mk_engine::humans::circadian` (new) — the Forger–Jewett–Kronauer (1999) light-driven circadian pacemaker with a per-human intrinsic period (mean 24.15 h observed, SD 0.2 h), light-suppressed melatonin, and a two-process (Borbély) sleep gate. `HumanBeing` gains `circadian` (`#[serde(default)]`); `step_lifecycle` steps it before `needs`.
2. `mk_engine::humans::needs` — `fatigue` is now the homeostatic sleep pressure, owned by the clock (rises with an 18.2 h time constant awake, falls with 4.2 h asleep, slower in poor shelter). Rates are per day instead of per year: water is lost at 0.2 of the reserve per day plus sweating above 25 °C (death in 4-5 days without water), glycogen lasts a day, and the new `energy_reserve` (fat and protein, `#[serde(default)]` = full) carries a fasting human for ~60 days. Eating capacity is ~3x a day's expenditure, so food access above ~0.35 sustains a person (before, under 0.77 was a slow death). Drinking capacity is now ~10x the resting loss (about 1 L/h), so water access above ~0.1 keeps a person hydrated; before, anywhere under 0.77 was a slow death.
3. `mk_engine::humans::neurochemistry` — melatonin is no longer a two-year relaxation toward darkness; `apply_circadian` takes it and the sleep state from the clock, and an asleep human is in `BrainState::Fatigued` (which `autonomy` already treats as sleep). New `asleep` field, `#[serde(default)]`.
4. `mk_engine::humans::reproduction::GESTATION_YEARS` — 268 days from conception (Jukic et al. 2013) instead of 280 (40 weeks counts from the last menstrual period, not conception).
5. `mk_engine::humans::lifecycle` — the Gompertz constants are `pub` so the realism suite can check them.

## Phase 1 divergences (2026-10-07)

Phase 1 adds the regional island domain and its geophysics. Almost all of it is new code; only item 2 changes imported code, and that change is a refactor that keeps behaviour the same.

1. `crates/mk_island` (new) — the regional domain contract: `IslandProfile` (version, size, target land area, ocean buffer, shape requirements, basement, optional seed), `IslandDomain` (flat metre grids at coarse/medium/fine levels; row 0 is south, col 0 is west, and edges never wrap), regional boundaries and `ShapeMetrics`. It depends only on `mk_core`; `mk_engine` depends on it (`mk_engine → mk_island → mk_core`). `mk_engine` also gains `rayon` for deterministic multi-core cell maps (`regional::par`).
2. `mk_engine::volcanism` — `step_volcanism` now delegates to `step_volcanism_on` over a `VolcanismGeometry` trait (cell height/width and neighbours). `SphericalVolcanismGeometry` gives the same cell sizes and `rem_euclid` longitude wrapping as before, so the global path is unchanged and the upstream volcanism tests pass unmodified. Suitable for upstreaming as a pure refactor.
3. `mk_engine::regional` (new) — island-scale geophysics built on the imported models without changing them: tectonics (`regional_plates`, `step_regional_tectonics` on a flat, non-wrapping domain), seismicity from regional fault stress, volcanism through the item-2 geometry, terrain (a continental plateau, forearc and main range, trench and outer rise, arc and rift volcanoes, domain-warped noise, a stand-in for erosion), sea-level fitting to the target land area, with an edge ceiling relative to sea level that keeps coasts off the ocean buffer, then lithology and primary mineral deposits. Upstream has no rock-type map and places resources by biome. Here deposits form only where their geology allows, and petroleum only under water no deeper than 500 m.
4. `apps/island_preview` (new) — renders the geophysics maps and a seed gallery to PNG/JSON.

## Phase 2 divergences (2026-10-07)

1. `mk_engine::world_integration::spin_up_climate` is `pub(crate)` (was private) so the zonal background reuses the world's own two-orbit spin-up instead of copying it. No behaviour change.
2. `mk_engine::regional::zonal` (new) — the zonal background: upstream `step_climate` and `step_weather` unchanged on a 64-band × 64-column grid, where each band's land columns match upstream tectonics' land fraction at that latitude. Calibrated against the upstream 32 × 64 world (±1.5 K per band, ±0.5 K global mean).
3. `mk_engine::climate` — `step_climate` now delegates to `step_climate_on`, which takes row latitudes and optional `RegionalClimateTerms` (CO₂, planetary mean radiative temperature and absorbed flux from the zonal background, a per-cell equilibrium offset for the lapse rate); the radiative field is `radiative_field`, shared with `planetary_radiative_terms`. With `None` and the grid's own latitudes it is exactly the old function (all upstream climate, weather, ocean and hydrology tests pass unmodified). `weather::{zonal_wind, meridional_wind_from_gradient, rainout_weight, VAPOUR_COLUMN_FRACTION}` are `pub(crate)` for the regional weather. Suitable for upstreaming as a pure refactor.
4. `mk_engine::regional::{levels, edge, climate, weather}` (new) — coarse↔medium resampling (bilinear / area mean, exactly conservative), edge-cell relaxation toward boundary forcing, regional Coriolis, a 6.5 K/km lapse rate, a diurnal cycle, regional weather with per-row rain normalised to the background, and orographic rain. Upstream has none of the lapse rate, diurnal cycle or orographic rain (D3, D26).
5. `mk_engine::regional::synoptic` (new) — travelling cyclones, anticyclones and fronts from the Eady growth rate, deformation radius and thermal-wind steering; modulates the regional weather and conserves its long-run mean. No upstream equivalent (D4).
6. `mk_engine::ocean::step_ocean` delegates to `step_ocean_on` (row latitudes as a parameter) and `mk_engine::tides::step_tides` to `step_tides_on` (row latitudes, column longitudes and a `power_share` of the planet's tidal heating); with the grid's own geometry and `1.0` they are exactly the old functions (upstream ocean and tides tests pass unmodified). `ocean::ocean_density` is `pub(crate)`. Suitable for upstreaming as a pure refactor.
7. `mk_engine::regional::{ocean, tides}` (new) — the regional ocean (upstream equations on domain latitudes, then edge relaxation of salinity and normal inflow, clamped to 0-45 PSU and ±5 m/s) and tides (analytic phase; degree-2 potential at the domain's latitudes/longitudes; dissipation booked as the ocean's share of the planet's surface). The tide field is on the coarse grid, not the medium one the plan named: it varies over thousands of km, and a medium grid would spend ~46 MB per snapshot on near-constant fields; consumers resample with `levels::resample_coarse_to_medium`.
8. `mk_engine::hydrology` — `infiltration_capacity`, `potential_evaporation` and the bucket constants are `pub(crate)`; nothing else changes (upstream hydrology is untouched).
9. `mk_engine::regional::hydrology` (new) — upstream's bucket equations on the medium grid with flat area, `cell_size_m` slopes, domain latitudes and no wrap, over a once-per-terrain `FlowNetwork` (priority-flood depression filling, steepest-descent receivers): channel water is delivered downstream within the step (upstream moves it one cell per step, ~75 days for a 150 km river on 2 km cells), depressions deeper than 0.5 m are lakes that fill to their spill level, only land cells are iterated, and the coarse climate and weather are sampled at each land cell instead of being resampled to medium grids. Water leaving into the sea or off an edge is `surface_to_ocean_kg`; river losses (evaporation, transmission) and the within-step channel delay are not modelled (D28).
10. `mk_engine::insolation::step_insolation` delegates to `step_insolation_on` (row latitudes, column longitudes, per-row cell area); with the grid's own geometry it is exactly the old function. Suitable for upstreaming as a pure refactor.
11. `mk_engine::regional::physical` (new) — `RegionalPhysicalState`: the coupled tick (background → boundaries → insolation → tides → climate + diurnal → synoptic → weather + orographic → hydrology → river water → ocean). The regional systems book only the tidal-heat ledger entry; the planetary world's climate-step energy bookkeeping (`conservation::book_climate_step`) has no regional counterpart yet and belongs with Phase 4's audit (D29). River water enters the ocean as extra precipitation on the coarse cell containing each outlet, which may be a land cell where the coast is narrower than 12 km; that water is then not counted by the ocean.
12. `mk_engine::ocean::surface_current_from_wind` — **behaviour change, needs an upstream PR.** Upstream gave `0.008·|w|·w·cos 45°/100`: 0.28 cm/s for a 7 m/s wind (50-100x below observed), with no Ekman turning and the Coriolis parameter ignored. It is now wind drift at 3% of the wind speed (Wright & Thompson 1983) turned 45° right of the wind where `f > 0` and left where `f < 0`, capped at 5 m/s. It changes the global ocean's currents (nothing else in the repository reads their magnitude).
13. `mk_engine::regional::ecology` (new) — island biomes (`classify_biome`), NPP (`miami_npp_kgc_m2_yr`) and standing biomass on the medium grid from the physical state's annual climatology, hydrology and geophysics, with a sparse `VegetationSystem` view; no upstream code changes (both functions were already pure). Species populations are not yet seeded at island scale.
14. `mk_engine::topology` (new) and its threading — `GridTopology::{planetary, regional}` holds the geometry the human and organism runtimes use (cell area and width, east/west wrap, neighbours, shortest column step, lat/lon and cell lookup). `HumanSystem::step_on`, `OrganismRuntime::step_on`, `Occupancy::new_on` and `seed_runtime_position_from_birthplace_on` are the cores; `step`, `Occupancy::new` and `seed_runtime_position_from_birthplace` keep their signatures as planetary wrappers. `step_toward`, `step_by`, `someone_within_reach`, `step_toward_nearest`, `cell_crossing_probability`, `apply_movement`, `directed_seek_step`, `deliver_birth`, `deliver_due_births` and `grid_position_to_birthplace` take `&GridTopology` instead of `&GridSpec`. The planetary topology reproduces the old behaviour exactly (a pinned 10-step `WorldState` hash and every humans/perception/organisms test are unchanged), including the old birthplace mapping (row 0 at 90° N, mirrored against `GridSpec::lat_rad`; kept on the planet, correct on the island). Geometry only; suitable for upstreaming.
15. `mk_engine::regional::estate_layout` (new) — the founders' estate in metres on the 4 km patch (5 m cells): deterministic site (nearest the patch centre where all five footprints fit on dry, non-lake, non-river ground at most 2 m per 5 m steep), House with hall, rooms and the computer room inside it (its only door into the hall), Shed zones by tool category, single-space Workshop/Armoury/Garage, doors, a lattice position for every `PropertyItem`, and `route` over the door graph. Reads `StarterProperty` and defines no items; upstream property code is untouched. Building sizes (5 × 5 m rooms, 2.5 m hall, floor area per item) are the layout's own plausible dimensions, not upstream data.
16. `mk_island::scenario` (new) and `mk_engine::regional::property` (new) — the island scenario (`IslandScenario`: seed, canon path, profile, cadences 60 s / 1 h / 6 h / 1 d / 1 h, 4 km × 5 m estate patch, estate energy defaults, founders/estate switches; `fixtures/island/default_scenario.json`) and estate placement: upstream's year-round-climate scoring (temperature, seasonal swing from the canon obliquity, rain, height penalty) over 2 × 2 medium-cell blocks that are dry, non-volcanic, not lake/river/wetland/alpine/ice, with a river of at least 1 m³/s within 1 km (Phase 4b sizes the micro-hydro plant against the real flow). The inventory is upstream's `PropertySystem::new(Some(location))`, unchanged. The best-scoring site is tried first; the layout must also fit its patch, else the next site is tried.
17. `mk_engine::regional::energy` (new) — estate fuel and electricity: loads (computers 0.2 kW, power tools 1.5 kW) run only while in use and only if supplied (solar from insolation and cloud, then battery at 95% each way, then a diesel generator at 0.30 efficiency on 9.97 kWh/L); vehicles have tanks (road: reference 4WD L/100 km by surface; tractors and excavator: 0.27 L/kWh over rated power × load) and do not move when empty; every burn books carbon (crust → atmosphere, kg C) and the bound free oxygen (`O2_PER_CARBON`) from the fuel's stoichiometry. Upstream property and vehicles are untouched. The hydrogen's water, and the carbon/oxygen of materials, wait for Task 3's material ledger; no refinery exists (D16).
18. `mk_engine::regional::local_vegetation` (new) — individual stems (>= 10 cm, within 1 km of the estate, at most `tree_cap`) and 5 m stand cover on the estate patch, carrying exactly the four estate cells' biomass over the ground outside the yard. Carbon follows Chave et al. (2014) pantropical allometry (a temperate/boreal wood density of 0.55 g/cm³ is assumed, not the model's own species data); stems are placed by thinned jittered-lattice sampling with a reverse-J size distribution; the cap shrinks the radius (halving the excess area per pass) and the displaced carbon stays in stands; the patch follows the ecology field (growth) with a 1/150 per year background mortality that moves dead carbon into stands; felling debits the cell field. Felled carbon is booked `BiomassCarbon -> DetritusCarbon` until Task 3's `MaterialCarbon` exists, and wood is returned as a `WoodYield` (not yet an economy item). `VegetationSystem` upstream is untouched.
19. `mk_engine::humans::observation` (new, extracted) and `mk_engine::regional::humans` (new) — the observation's pure parts (biome shelter `canopy*0.6+0.2`, biome hazard, the computer gate, `build_observation`) moved out of `WorldState::step_humans_period` unchanged (the planetary world is bit-identical: pinned ten-step hash, 7 world-integration tests, 302 humans/perception/world lib tests). The island adapter builds Gem-D and Gem-K from upstream's constructors in their own bedrooms, runs upstream `HumanSystem::step_on` over the medium topology with an island observation (coarse climate plus diurnal cycle, medium hydrology, ecology NPP through the same saturating forage curve, estate building shelter), and keeps a serialized side-table of metric positions for humans inside the patch (entries drop when a human leaves the 2 × 2 block). **Computer access (island divergence)** = upstream's gate AND standing in the House's computer room AND the estate able to supply power (battery charge, generator fuel, or sun). Within the estate, movement between spaces follows `EstateLayout::route` (instantaneous until Task 3b). Not yet done: felling and eating hooks through Task 3's material ledger (felling exists in `local_vegetation`; eating's respired CO₂ needs Task 3).
20. `mk_engine::regional::labour` (new) and `humans::needs::EffortFocus::activity` — **a needs-model change, needs an upstream PR.** `EffortFocus` gains `activity` (serde default 0, treated as the 1.0 baseline): the energy expenditure of the current activity as a multiple of the baseline the drain rates are calibrated for (light daily activity, 1.5 MET). `NeedsSnapshot::step` multiplies the glucose drain by it (clamped 1-8) and the water loss by `1 + 0.5 (activity - 1)` (breathing and sweat; the 0.5 is an assumption, low confidence). Every existing caller uses the baseline, so planetary behaviour is unchanged (pinned hash, realism suite, 282 humans tests). The labour module builds timed tasks from the reference packs: felling by tool (time scaled by trunk cross-section from the 30 cm figures), digging, hand mining, panning (yield = grade × throughput × recovery), timber-frame building, Mifflin-St Jeor BMR from the packs' terms, energy `BMR × MET × hours`, walking (1.4 m/s, Naismith ascent, slowdown past the sustainable load, refusal above the maximum), and `ActiveTask` progress. **Not done:** routing the economy's actions (`resource_economy.rs`) through timed tasks, and `lifecycle` setting `activity` from the action: both change planetary human behaviour and belong with the integration (Task 9) after an upstream decision.
21. `mk_core::flux` — new reservoirs `MaterialCarbon`, `MaterialWater`, `HumanCarbon` (appended last, so every earlier index and any serialized ledger is unchanged; the exhaustive `reservoir_all` test now covers 35; all three are interior reservoirs). `mk_engine::regional::materials` (new) — `MaterialLedger`: gathering biotic material debits the cell's biomass (`BiomassCarbon → MaterialCarbon`) and cannot exceed it (regrowth is the ecology's NPP); coal and limestone come from `CrustCarbon`; hunting kills whole animals through a fractional accumulator (meat carbon to material, carcass to detritus); burning and charcoal-making release carbon to `AtmosCO2` binding 2.664 kg O₂ per kg C; calcination's CO₂ carries the carbonate's own oxygen; eating moves carbon into the body, respiration returns it at a respiratory quotient of 0.85 (≈0.35 g CO₂/kcal) binding oxygen, death sends the body's carbon to detritus; water comes from standing water or 1% of river flow (`SurfaceWater`/`Rivers → MaterialWater`) and returns to the air and soil; structures hold carbon until demolition or decay (since 2027-01-02 wood halves in 35 years, D107). Every composition value carries its source in code (Lamlom & Savidge 2003 for wood, FAO 1987 for charcoal, USDA for food and meat, CaCO₃ stoichiometry for limestone, Heymsfield et al. 2007 for body carbon). **Not done:** species populations are not debited when biomass is gathered (needs Task 1b's island species), `conservation.rs`'s stock audit does not yet read `MaterialLedger::stock_of` (the tests audit each reservoir's stock against the ledger directly), and `resource_economy.rs`/`humans::lifecycle` do not call the hooks yet (planetary behaviour is unchanged); embedded water in foods and metabolic water's oxygen are not booked. Wiring is Task 9.
22. `mk_engine::regional::life` (new) — `IslandLife` bundles every Phase 1-3 system and advances them at the plan's cadences (60 s humans, hourly physics, 6-hourly ecology and households), calling the step functions directly until Phase 4's scheduler exists. The founders' household routine is scripted, not autonomous: each hour they respire at 1.3 MET and the estate steps its electricity; every 6 h each takes 0.6 kg of plant food from the estate block's richest cell and 0.65 kg of water from the nearest river cell, eaten and drunk through the material ledger; each such step is audited (the ledger's net flow into `MaterialCarbon`, `HumanCarbon` and `MaterialWater` must equal the change in each stock). The patch trees' height now uses the reference pack's own Chave et al. (2014) height-diameter relation. The canonical state digest (JSON `Value`, sorted maps, hashed) of a simulated week is pinned and identical across processes. **Still open:** autonomous economy actions through the material and labour hooks, species-carbon debiting (Task 1b), Task 2's catalogue.
23. `mk_engine::regional::ecology` island corrections (D32) and `island_preview life` — **a fidelity fix found by reviewing the preview:** upstream `classify_biome` labels ground under 283 K and 1 mm/day an ice sheet; on the island that was 34,000 of 66,000 land cells at 270-280 K (-3 to +7 °C). The island keeps `IceSheet` only below 260 K (upstream's own hard limit) and otherwise calls cold dry ground tundra (< 278 K) or shrubland; and a cell is `River` only when the river's width (Leopold & Maddock, 3 Q^0.5 m) fills half of it (previously every 1 m³/s stream made a 2 km-wide River cell, 10% of land with no vegetation). The estate moved as a result (best site now medium cell (474, 544) on the wet west coast, 200,000 trees). **Superseded (2026-10-10):** the 260/278 K annual-mean rule is replaced by Köppen-Geiger (Peel et al. 2007) on the climatology's twelve monthly bins, which needed `Climatology::month_temperature_k` / `month_precipitation_mm_day` (bins were private): warmest month < 0 °C ice, < 10 °C tundra; upstream-polar ground with a warmer summer is desert/steppe by Köppen's seasonal aridity threshold, else hemiboreal or boreal forest by months ≥ 10 °C. Residence times are now Whittaker & Likens (1975) biomass/NPP per row. Upstream's `classify_biome` has the same annual-mean flaw on the planetary grid and would take the same fix. `island_preview life` writes `biomes.png`, `resources.png` (Phase 1 deposits and water; the full catalogue needs Task 2), `estate_plan.png` (8 px/m: footprints, spaces, doors, items, founders) and `estate_trees.png`; the default is committed under `docs/previews/phase3/`.
24. `mk_engine::regional::boundary` — `sample_regional_boundaries_with_background` (`provisional: false`) takes ocean and atmosphere edges from the background's bands; the Phase 1 sampler is kept for geophysics and now shares its loop.

## Phase 4 divergences (2026-10-07)

25. `mk_engine::io::island_snapshot` (new) — `save_island_snapshot`/`load_island_snapshot` write and
    read a whole island as `magic ‖ blake3(rest) ‖ canon digest ‖ deflated JSON`, atomically
    (temp file, fsync, rename, fsync the directory). The canon is supplied by the caller and
    checked against the file's digest rather than read from it, and `IslandLife::restore`
    validates the snapshot's scenario as if it had come off disk and then derives the domain,
    grid topology and labour table again instead of trusting the file. `mk_engine` gains
    `flate2` for this (already in the tree through `ureq`): a full island is a dozen grids of
    1,152,000 cells and comes to 338 MB written plainly. Island-only: upstream's own
    `io::snapshot` for `WorldState` is untouched, and the new serde derives are all on island
    types (`regional::{physical, ecology, property, local_vegetation, estate_layout, materials}`),
    not on imported ones.

26. `mk_engine::humans::HumanSystem::set_auto_sync` — **an upstream behaviour switch, needs an
    upstream PR.** (Merged 2026-10-13 from a parallel line: `HumanSystem` also gains
    `sync_store`, `sync_store_shard` — one rotating share of the population per call, so a large
    population never costs one long pause — and `canonical_chunks`, which feeds the state digest
    one human at a time instead of building the whole system as one `serde_json::Value`. With
    `auto_sync` off, `step` still writes the humans who died that step.) `HumanSystem::step` rewrites every human's full-state files on every call
    (`humans/mod.rs`). `auto_sync` defaults to `true`, so the planetary `WorldState` is unchanged,
    and it is `#[serde(skip)]` so no serialized world and no state digest moves. The island sets
    it `false`: at a 60-second human step that is 1,440 full rewrites per simulated day. Births,
    deaths and events are still written when they happen either way.
    `mk_engine::regional::human_store` (new) — one run's folder tree:
    `<save root>/<run id>/humans/`, `run id = blake3(scenario digest ‖ seed ‖ counter)[..12]` with
    the counter in `<save root>/runs.json`, opened through `HumanStorage::try_new` so a missing
    storage key refuses rather than writing records in plaintext. Island-only; upstream
    `HumanStorage` and `HumanRegistry` are used as they are.

27. `mk_engine::regional::interventions` (new) — upstream's `InterventionAction` executor adapted
    to `IslandLife`. `IslandLife::intervene` validates with upstream's own
    `validate_intervention` and then applies, or refuses with
    `IslandInterventionError::NotSupportedOnIsland { action, reason }`; `IslandCommand::Intervention`
    carries it into the replay log, so an intervened-in run replays to the same canonical digest
    (`a_run_somebody_intervened_in_replays_to_the_same_island`). Island-only: upstream's
    `interventions::InterventionExecutor` against `WorldState` is untouched, and `mk_interventions`
    is unchanged — the island speaks upstream's action vocabulary rather than a translation of it,
    so a log records what was actually asked for.

    **Applied on the island:** `Pause`, `Resume`, `Step` (directives, as upstream);
    `ModifyClimate` (all four parameters, against the island's own coarse climate and weather
    grids, with the heat booked from `Reservoir::OperatorIntervention` exactly as upstream books
    it); `InjectBiomass { Producers }`; `InjectResource { Water }`; `ConstructStructure` (the island's
    economy is upstream's `ResourceEconomyState` and the recipes are the same, through the island's
    own buildability rule — item 28); `SpawnHuman`; `RemoveHuman`.

    **`NotSupportedOnIsland`,** with the reason each refusal gives. The list is
    `regional::interventions::refusal` and `every_action_is_supported_or_refused_by_name` holds
    the two together by walking every variant:

    | Action | Why the island has no meaning for it |
    |---|---|
    | `SculptTerrain`, `SmoothTerrain` | The island's terrain is generated from its canon-locked scenario and hashed into the state digest. An edited coastline would put an island out of agreement with its own canon, and every snapshot and replay of it is checked against that. |
    | `InjectBiomass` — `Consumers`, `Apex`, `Decomposers` | The island has no animal populations. `regional::ecology` carries standing producer carbon and NPP; species are not seeded at island scale (item 13). `Producers` is applied, against the biomass field. |
    | `InjectResource` — `Minerals`, `Nutrients`, `Energy`, `Organic` | The island's stores are nine named materials (wood, charcoal, coal, limestone, quicklime, plant food, meat, fibre, water). Only water names the same thing in both vocabularies; the rest would have to be guessed at. |
    | `InjectEnergy` | The island's energy is the estate's own plant — fuel stores, generators, solar arrays, batteries — not an energy field over the ground, so there is nowhere a quantity of energy at a coordinate would land. |
    | `TriggerDisturbance` | The island runs no disturbance system; `crate::disturbance` is planetary state its physical step does not carry. |
    | `ModifyScenario` | The island's scenario is an `IslandScenario`, whose digest every snapshot and replay is checked against. Upstream's three settable parameters are planetary and name nothing in it. |
    | `Scrub`, `Branch`, `Fork` | The island can be saved and loaded (`io::island_snapshot`), but its runner keeps no branch registry for a fork to be rooted in. |

    Two island differences inside the actions that *are* applied. A `Location` off the domain is
    **refused** rather than clamped: upstream's planet has a cell for every coordinate, and
    clamping here would quietly move an intervention aimed at the open sea onto the nearest coast.
    And `RemoveHuman` touches four places where upstream touches one — the registry, the estate
    position table, the body in the material ledger (out through the boundary, not to detritus:
    a removal is not a death) and the two per-person accumulators, which are hashed, so a ghost
    left in any of them would make two islands that agree about who is alive disagree about their
    digest.

    `mk_engine::regional::materials` gains `inject` and `remove_body` for the two crossings above,
    both booked against `Reservoir::OperatorIntervention`, and `RegionalPhysicalState` gains an
    `elevation_coarse_m()` accessor. **Note on the energy booking:** the island's physical state
    rebuilds its ledger at the start of every physical step — it is a record of that step's fluxes,
    not a running total — and the island keeps no cumulative energy ledger. So a climate
    intervention's joules are readable on the step the intervention lands on and gone after the
    next one. The material injections are different: `MaterialWater` and `MaterialCarbon` are
    audited against the ledger on every household step, so those go through `IslandLife::audited`
    and the audit closes on the tick they land.


28. `mk_engine::regional::geophysics::{MAX_BUILD_GRADIENT, is_buildable_cell}` (new) and
    `mk_engine::resource_economy::ResourceEconomyState::place_structure` (new) — **the island's
    buildability rule, and the seam it needed.**

    Upstream's `physics::is_buildable` gates on `MAX_CLIMB_HEIGHT_M`: an **absolute** 2 m of
    relief between a cell and each of its four neighbours, ported from a game with small cells
    and carrying its own note that it "may need tuning against Maer-Ken's actual elevation
    scale". That is a statement about a grid's resolution, not about terrain — the same hillside
    is 2 m per cell on one grid and 200 m per cell on another. On the island's 2 km medium cells
    it is a gradient of 0.1%, and measured across the default island it admits **0 of 66,116 land
    cells**. Not almost none: none, the founders' estate at 8.6% included, where the house
    already stands.

    So the island asks the same question as a gradient. `MAX_BUILD_GRADIENT` is 1 in 3 (about
    18°), where ground is conventionally classed very steep and building stops being a footing on
    a slope and becomes engineered terracing. It is a planning threshold, not a physical one —
    dry soil stands far steeper, its angle of repose nearer 30–35° (a gradient of 0.58–0.70) — so
    it is about what can be built on cheaply rather than what stands up. Sea neighbours are
    skipped rather than counted as a drop to the sea floor, which would refuse every coast, and
    the coast is where people build.

    Measured gradient distribution over the default island's land, which is what the threshold
    was chosen against rather than guessed at:

    | at or under | share of land |
    |---|---|
    | 0.1% (upstream's gate here) | **0.0%** |
    | 2% | 22.9% |
    | 5% | 79.6% |
    | 10% | 95.0% |
    | 20% | 99.4% |
    | 30% | 99.9% |
    | steepest land on the island | 42.5% (849 m over 2 km) |

    **What it cannot do, stated rather than left to be discovered.** At 2 km per cell this is a
    mean gradient across kilometres, so it cannot judge a building plot: a 15% cell holds flat
    benches and steep faces and this sees neither. It excludes mountainside, and that is all it
    claims. It admits 99.9% of this island's land — which is the island being gentle at this
    scale, not the rule being lax. A gate tightened to look strict would turn down ordinary
    ground, which is the failure mode it exists to end.

    `place_structure` is `construct_for_operator` with the terrain gate lifted out in front of
    it: upstream's path is unchanged and still gates, and the island calls the inner one after
    making its own judgement. The recipe check and the event-log record are shared, so a
    structure placed by the island is as visible in the economy's books as any agent-built one;
    the only thing a caller takes on is the terrain judgement. Suitable for upstreaming as a pure
    refactor, and the gradient rule is a candidate for replacing `MAX_CLIMB_HEIGHT_M` upstream
    too — the same resolution argument applies to any grid.


29. `mk_engine::humans::{growth (new), lifecycle::deliver_birth, lifecycle::step_lifecycle}` — **upstream defect: every newborn was a 25-year-old adult.** `DevelopmentSnapshot::from_profile` treats a schema age of exactly 0 as unset and falls back to 25.0, and `conceive_embryo` builds the child from `HumanBeing::new`, so a child was born at age 25 with the adult sampled body (a 97-day-old at 59 kg and 165 cm, already fertile). Found by inspecting the child in a one-year island run. Fixed: `deliver_birth` sets development age 0 (stage Infant) and scales the body to WHO birth size; `step_lifecycle` grows height and weight toward the sampled adult body along the WHO 2006/2007 medians from `fixtures/reference/humans/life_history.json` (`humans/growth.rs`; a ratio from the previous to the current age, so no new state; exactly 1.0 for anyone 18 or older, so adults and the planetary `WorldState` hash are unchanged). Tests: `growth.rs` unit tests, `lifecycle.rs` `a_newborn_is_a_newborn_and_grows_along_the_who_curve`, `human_realism.rs` `child_growth_follows_the_who_reference_tables`. Medians only; weight beyond 5 years is a fitted power law of height (the pack's weight table ends at 5 years). Worth proposing upstream as-is.
30. `mk_engine::humans::autonomy::age_substitute` and its call in `HumanSystem::step_on` — upstream's action chooser has no notion of age, so a toddler could mine, build, code, send email, harm or take part in intimacy. A chosen action that is not for the person's age is swapped for a child's one (the same pattern as upstream's Intimacy-with-nobody-near swap, keeping the learner's last action in step): under 12, mining, building, crafting, coding, email and web search become exploring; under 16, harm and intimacy become approaching someone. Adults and the planetary hash baseline are unaffected; planetary children are restricted the same way. A first cut: thresholds are round numbers, not sourced, and children still choose all their other actions themselves. Worth proposing upstream.
31. `mk_engine::humans::lifecycle::record_sexual_activity` — **upstream memory leak: `reproduction_system.sexual_activities` grew without bound.** Every reproductive attempt (about 37 a day per person at the engine's rate) was appended to the person's own schema and never trimmed: 15,451 entries (5.7 MB of a 7 MB record) after 413 simulated days, about 5 MB per person per simulated year, forever. Nothing reads the list during a run (the live count is the separate `reproduction.sexual_activity_count`; the list's length is only used when a person is first built). Found by sizing one settler's full record in a long stress run. Fixed by keeping the most recent `MAX_SEXUAL_ACTIVITY_LOG` (128) entries; a settler's record now plateaus at about 1.7 MB (the rest is the already-capped conversation history and learning state). This affects planetary runs identically. Worth proposing upstream.

## Drift check (2026-10-02)

Upstream `dylmarriner/Maer-Ken` default-branch HEAD is `7c05f0dcf254387ffd7322dbb525fe4807228602`, equal to the pin: no upstream commits since the extraction, so upstream has not fixed the Phase 0 defects either. Re-check immediately before Phase 1.

Decided 2026-12-26: the pin stays, and there is no resync.

Island-only rules belong in `apps/island/src/population.rs` unless the underlying human model itself is intentionally being changed.

## Phase 5 imports (2026-10-09)

A second import from `dylmarriner/Maer-Ken`, at
`3508e61710749d35a22c0f0dac27a61350639ad2` — the upstream default branch
has moved since the pin at `7c05f0d`. **Nothing of the human runtime was
re-imported**: this is assets and one Node service, and the pin for
`crates/mk_core` / `crates/mk_engine` is unchanged at `7c05f0d`.

### What came across

| From | To | What it is |
|---|---|---|
| `apps/mk_ui/assets/generated/gem_property/buildings/` | `assets/property/buildings/` | Five of the six `PropertyBuildingKind` variants. |
| `.../gem_property/computers/` | `assets/computers/` | The four `PropertyItemKind::Computer` machines in the computer room. |
| `.../gem_property/building_equipment/` | `assets/tools/` | Seven workshop models. |
| `.../gem_property/armoury/`, `.../household/` | `assets/property/armoury/`, `.../household/` | Three each. |
| `.../gem_property/vehicles/` | `assets/vehicles/` | The four named vehicles. |
| `.../maerken_terrain_materials/` | `assets/terrain/` | 52 PNG textures across 13 material families, 21 biome preview GLBs. |
| `tools/assets/generate_gem_property_assets.py`, `generate_maerken_terrain_materials.py` | `tools/assets/` | The generators, so the above can be rebuilt rather than only trusted. |
| `apps/computer-service/` | `services/computer-service/` | The Node bridge for `ActionKind::WebSearch`/`SendEmail`, unchanged. |

1.5 MB of assets in total. `assets/CREDITS.md` carries upstream's own
description of them, which is the honest one: deterministic low-poly
reconstructions built by a Blender script from primitives, not exports
from the Gemini Universe source the property manifest describes — that
repository is unavailable. The terrain files are material previews and are
not claimed to be source-authored art. The founders' GLBs keep upstream's
caveat that their origin was never independently re-verified.

Three kinds of thing have no model upstream either — `Garage`, `ShedTool`
and `VehicleAttachment` — and the renderer draws a placeholder and says so
rather than substituting the shed for the garage.

`services/computer-service` is imported unchanged and its own six tests
pass here (`npm ci && npm test`). Its licence is upstream's, which is this
repository's: all rights reserved.

### Phase 5 divergences

New code, not changed imports, except where noted.

1. `crates/mk_island_api` (new) — the wire schema: every shape that
   crosses the network, defined once, depending on `serde` and nothing
   else. Upstream has no equivalent because upstream's UI is in-process.
2. `crates/mk_island_client` (new) — a typed, blocking HTTP client for an
   island backend.
3. `apps/island_ui` (new) — the desktop application, on Bevy 0.19.
   Upstream's `mk_ui`/`mk_desktop`/`mk_studio` target Bevy 0.13 and a
   sphere; this is a flat regional frame on 0.19, so the upstream render
   code was a behavioural reference rather than code to copy. Nothing was
   copied from it.
4. `mk_engine::regional::humans` — `RegionalHumanContext` gains
   `computer_bridge`, `observe` reports `computer_bridge_available` from
   it instead of hard-coding `0.0`, and `step_regional_humans` passes it
   to upstream's `HumanSystem::step_on`, which has always taken one and
   had been handed `None`. **This changes imported code**, and it is the
   smallest change that could: upstream's gating, costs and cooldowns are
   untouched, and `IslandLife::attach_computer_bridge` is the island's own
   equivalent of upstream's `WorldState::with_computer_bridge`. Suitable
   for upstreaming as the island half of an interface upstream already
   has.
5. `apps/island/src/serve` — `ServeConfig` (read token, allowed origins,
   backend, access log), `/api/version`, `/api/elevation.bin`,
   `--frontend-only` and `island export`. Upstream's `mk serve` has none
   of this; it serves its own pages to its own machine.

### Drift check (2026-10-09)

Upstream default-branch HEAD is now `3508e617`, against the pin at
`7c05f0d`. The human runtime was **not** resynced: Phase 0's defects
(`UPSTREAM.md` items 4–7) and Phase 0c's biology changes are still
divergences awaiting an upstream pull request, and resyncing while they
are unmerged would mean reapplying them by hand. The owner's decision from
2026-10-02 — keep the pin — stands, and the assets imported here do not
touch it.

## Phase 3 and 4b divergences (2026-10-12, PR #6)

Imported code changed by the work merged in PR #6. Each **changes upstream behaviour** unless it
says otherwise, and each needs an upstream pull request before the next resync, like Phase 0's
items 4-7. The island's own modules (`regional/*`, `regional/industry/*`) are not listed; they
have no upstream counterpart.

1. `mk_engine::humans::needs` and `humans::lifecycle` — **eating and drinking are chosen** (D10).
   A meal or a drink happens only on a step whose chosen action is eating or drinking
   (`lifecycle::meals_for`, `drinks_for`, `is_eating`, `is_drinking`, and the `Meals` and
   `Drinks` enums), at a sourced rate (`EATING_MINUTES_PER_DAY` from the American Time Use
   Survey, `DRINKING_ML_PER_SECOND`, and `HYDRATION_RESERVE_L` from Adolph 1947), instead of a
   continuous intake. `FASTING_GLUCOSE_FLOOR` is the glycogen level gluconeogenesis defends while
   stores last, so a fasting human is hungry and weak but functional. Seeking food or water where it is at hand is
   using it, not a day of walking.
2. `mk_engine::humans::lifecycle` — **Siler mortality fitted to the SSA 2019 period life table**
   (D21): `SILER_INFANT_HAZARD_PER_YEAR`, `SILER_INFANT_DECAY_PER_YEAR` and
   `SILER_BACKGROUND_HAZARD_PER_YEAR` join the senescent term, and
   `mortality_cumulative_hazard` integrates all three over a step, so infants, children and young
   adults die at real rates and a death is attributed to the term that dominated.
   `activity_met_for` charges the chosen action's Compendium MET, and `labour_met` (below)
   overrides it for timed work; `SEXUAL_ACTIVITY_MET` is the Compendium's.
3. `mk_engine::humans::HumanRuntimeState` — `labour_met: Option<f64>` (serde default `None`), set
   by the island while a human works a timed task such as felling or hauling; and `decide`, which
   gathers the mind's learn-then-choose sequence that `HumanSystem::step_on` used to inline, so
   the island can call it for a human it steps itself. Behaviour of `step_on` is unchanged by
   the extraction.
4. `mk_engine::humans::autonomy` — **what was learned counts as much as the body's state lets
   it** (alliesthesia; Cabanac 1971): `incentive` scales the learned value of eating and drinking
   by the hunger or thirst they would relieve, and of intimacy by how far satiety has worn off,
   so a learned taste for eating does not outbid a full stomach; every other action keeps its
   learned value whole. A steady drain on a need no longer teaches one action to be worse than
   another.
5. `mk_engine::humans::reproduction` and `humans::mod` — **desire is mutual and has satiety**:
   consent asks for the partner's own desire (libido less what their last act still satisfies,
   against `CONSENT_DESIRE`) rather than only the initiator's; an act satisfies both partners
   fully, and satisfaction wears off with `SEXUAL_SATIETY_TIME_CONSTANT_DAYS`, set so desire
   returns at the General Social Survey's mean interval for couples
   (`MEAN_INTERVAL_BETWEEN_ACTS_DAYS`, Twenge, Sherman & Wells 2017).
6. `mk_engine::humans::circadian` — `Light` (outdoor daylight, the room's daylight factor
   indoors, lamp lux, and whether the human is indoors to draw curtains), `eye_lux`, `is_bedtime`
   and `wants_lamp` (D23): a house keeps its own night, and a lamp extends the light at the eyes,
   rather than everyone seeing the sky.
7. `mk_engine::climate` — the climatology keeps **monthly bins** (`warmest_month_k`,
   `month_temperature_k`, `month_precipitation_mm_day`) so the island can classify Köppen-Geiger
   biomes (D32); and the surface energy balance takes an optional regional
   `boundary_air_k`/`sensible_conductance_w_m2_k` pair (D37, D3), relaxing the surface toward the
   air it sits in. **With no regional input the planetary path is bit-identical**: the topology
   digest `766d5cd8…d497` did not move.
8. `mk_engine::resource_economy::node_kind_for_resource` — the `_ => None` wildcard is replaced by
   the eleven resource kinds that have no node yet, each with its reason, so a kind added
   upstream fails to compile instead of silently yielding nothing. **No behaviour change.**
9. `mk_engine::validation::ReferenceDomain` — gains `Industry` (`fixtures/reference/industry/`)
   for the hydro pack. **No behaviour change** for the existing domains.
10. `mk_core::flux` — unchanged in this round. The material ledger's logs
    (`regional/materials.rs`) and the hydrology `Diversion`s (`regional/hydrology.rs`) are island
    code and book through the reservoirs item 21 of the Phase 4 list added.

## Production and realism divergences (2026-10-13)

1. `mk_engine::validation::default_reference_dir` — reads `ISLAND_REFERENCE_DIR` first, then
   the source tree it was built from, then `./fixtures/reference` (PR #8), so an installed
   binary finds its packs. **No behaviour change** where the source tree is present.
2. `mk_engine::organisms::property` — the founders' shed gains two 20 L water jerrycans
   (`WATER_JERRYCAN`, IFRC's family size), what a founder carries water home in when the
   rainwater tank is dry (realism programme R1b). **Changes upstream data**: two more items in
   the estate's inventory and layout.
3. `crates/mk_interventions/Cargo.toml` — the optional `bevy = "0.13"` dependency and its `bevy`
   feature are removed (2026-10-14). Nothing in the crate used them and nothing enabled the
   feature, but the lockfile still carried the whole Bevy 0.13 tree, including `ruzstd` 0.5
   (RUSTSEC-2026-0344). **No behaviour change.** Upstream would take the same removal.
4. `mk_engine::biosphere::BiosphereSystem::founding_species` — a public wrapper around the
   private `generate_founding_species`, so the island can place upstream's species on its own
   ground (`regional::species`, Phase 3 Task 1b) without `initialize` installing them in a
   planetary system or logging 4,096 creation events. **No behaviour change**: nothing upstream
   calls it.
5. `mk_core::flux` — a new reservoir `AtmosCH4` (carbon in atmospheric methane), appended
   last so every earlier index and any serialized ledger is unchanged; the exhaustive
   `reservoir_all` test now covers 36, and it is an interior reservoir. The island's oil and gas
   fields (`regional::industry::petroleum`, Phase 4b Task 4) book leaked methane into it.
   **No behaviour change** upstream: nothing upstream writes to it.
6. `mk_engine::humans::autonomy::AutonomousMind::choose_action` and
   `mk_engine::humans::formal_predictive_processing` — formal predictive processing now steers
   decisions (the owner's call, 2026-10-14; before this its `selected_action` was read by
   nothing). `choose_action` takes the human's `FormalPredictiveProcessingSnapshot` and adds
   `decision_bias` to each of the five repertoire actions' scores: `decision_weight` times what
   the critic and actor have learned the action is worth (`learned_value + preference`) less the
   mean over the five. Not the selection probabilities, which are mostly immediate utility built
   from the needs the drives already score, so counted every need twice (tried first: the
   founders slept 7 hours a night, half away from home). `HumanBeing::decide` passes no policy
   while the human is asleep or at bedtime. `step` takes the action really executed
   (`FormalAction::from_action_kind(economy_action.kind)`, at `humans::lifecycle`'s call) and
   credits the critic and actor with it instead of with the last sample; an action outside the
   repertoire credits nothing and decays the traces. `decision_weight` (0.5) is an engine
   assumption, not canon or a source. **Changes upstream behaviour** (every human's choices, so
   the island's week digest moves); needs an upstream PR.

7. `mk_engine::biosphere::DeepTimeEvolution::step_evolution_processes`, `apply_drift` and
   logistic population growth — preserve fractional planetary geographic ranges instead of
   forcing every positive range to 1.0; prevalidate range drift before mutation; use the
   equivalent decaying-exponential logistic form so finite deep-time horizons do not overflow
   `exp(+r·dt)`; and preflight the finite non-negative evolution clock, its next value and the
   checked RNG step index before advancing state. The range/logistic corrections intentionally
   change biosphere outputs for the corrected model; the clock guard changes only invalid or
   overflowing state transitions. RNG keys, stream derivation, normal step ordering, snapshot
   formats and append-only logs are unchanged. Exact-head week/year reference acceptance and
8. `mk_engine::humans::HumanSystem::step_on_with_decisions` (2026-12-02) — pure-refactor
   cognition-provider hook extracted from `HumanSystem::step_on`. `step_on` delegates with
   `|_, _, _| None` so planetary and native-only callers remain bit-identical. When an
   external decision is supplied, involuntary circadian sleep still enforces `ActionKind::Rest`
   and action intensities are clamped to `[0.0, 1.0]`; all downstream biology, lifecycle,
   physical execution, intimacy consent, reproduction, and dialogue run unchanged.


## Hybrid Civilisation Phase 2 divergences (2026-12-03)

1. `mk_engine::humans::{autonomy, mod, lifecycle}` — added `ADULT_CONSENT_AGE_YEARS = 18.0` (`EMBD-05` minor protection): `autonomy::age_substitute` substitutes `ActionKind::Intimacy` under `18.0` (while keeping `MATURE_ACTION_AGE_YEARS = 16.0` for `ActionKind::Harm`); `HumanSystem` `intimacy_requests` candidate selection, `apply_intimacy`, and `lifecycle::attempt_conception` all fail closed whenever either participant has `age_years < 18.0`.
1. `services/computer-service/src/{app,index,routes/computer}.js` — hardened enterprise defaults: fail-closed non-loopback bind without `COMPUTER_SERVICE_TOKEN`, `PORT` validation, `SIGTERM`/`SIGINT` graceful shutdown, `X-Content-Type-Options`/`X-Frame-Options`/`Referrer-Policy`/`Cache-Control` headers, `x-powered-by` disabled, JSON parse/size error responses, and input length bounds (`query <= 512`, `subject <= 256`, `body <= 32768`).

## Portable maths divergence (2026-12-22)

1. `mk_core::portable_math` — new module. It supplies `exp`, `sin`, `pow` and the rest at link time from `libm`, pinned to an exact version, in place of the system maths library. No imported source line changed, but the imported human, climate and biosphere code now computes with these functions, so its results differ from upstream's in the last digits. This moved `WEEK_DIGEST` and the planetary hash in `topology_hash_baseline`. Owner-approved.

## Feelings that follow events (2026-12-26)

Human behaviour.

1. `mk_engine::humans::emotion` — `EmotionSnapshot::feel` and `let_feelings_fade`: joy and sadness an event stirs up at once and that fade over 35 and 120 hours (`fixtures/reference/humans/emotion.json`), in two new fields, zero in older saves; `mood_points` reads them as a mood.
2. `mk_engine::humans::autonomy` — `choose_in_mood` tilts each action's score by `mood_odds`. `choose_action` keeps its signature and, in the usual mood, nothing changes.
3. `mk_engine::humans::{mod, lifecycle}` — parents are glad of a birth, and a bereaved partner now grieves as a parent or child does; feelings fade in `step_lifecycle`.

## The founders are mortal (2026-12-28)

Human biology and behaviour (D81), on the owner's decision.

1. `mk_engine::humans::lifecycle` — `step_lifecycle` no longer returns before the death check for the founders.
2. `mk_engine::humans` — `who_is_attacked` and `notice_who_is_about` no longer leave them out.
3. `mk_engine::governance` — the Reverence Veto now covers only deleting them by command (`HumanRegistry::remove_human`).

## A hundred and thirty-one emotions, moved by real life (2026-12-28)

Human behaviour (D78).

1. `mk_engine::humans::feelings` — new module: what each event stirs up, and the grudges people hold against whoever wronged them (`HumanBeing::grudges`, absent from older saves).
2. `mk_engine::humans::emotion` — `Feeling` names all 31 everyday emotions, each with its cited length (`fixtures/reference/humans/emotion.json`). `EmotionSnapshot` gains `stirred` and `mourning`, both absent from older saves. The settled levels follow their causes at those lengths; they used to take months.
3. `mk_engine::humans::comprehensive_emotion` — the 85 named emotions are now a fixed list everybody has, each with a cause. The old `categories` field, empty for nearly everyone, is ignored in older saves.
4. `mk_engine::humans::dark_triad` — all 15 facets, sampled for new people from published norms and inherited by children. Founders and older saves keep theirs.
5. `mk_engine::humans::{mod, autonomy, lifecycle}` — attacks, killings, gifts, love, refusal and jilting are felt and remembered. Attackers go for whoever they hold most against. Revenge needs its object in reach.
6. `mk_engine::humans` — `who_is_wanted` picks the partner first, then whoever they are closest to among those who would have them (D79). It used to take the nearest or first on the register, so couples broke up at random and everybody was jilted. `make_partners` records couples who arrive together.
7. `mk_engine::humans::{needs, emotion, immune}` — `NeedsSnapshot::strain` (D80). Ordinary tiredness used to count as deprivation, which kept everyone ill and miserable.
8. `mk_engine::humans::lifecycle` — where the island counts every meal, a drink reaches the body only from water really drawn, through `take_drink` (D80). The planetary world drinks as before.
9. `mk_engine::humans::comprehensive_emotion` — the sexual feelings are always zero under 18.

## Learning that settles, and company that satisfies (2026-12-28)

Human behaviour.

1. `mk_engine::humans::autonomy` — `learn_from_outcome` measures each surprise from what the action was already thought to be worth, as Rescorla & Wagner's rule does. It used to add up every surprise, so over months everything people did sank to -1 and the one thing nobody had tried, `Harm`, came out on top: from about day 137 the island's townspeople beat each other to death.
2. `mk_engine::humans` — `who_is_attacked` draws among those equally near instead of taking the first on the register. The Reverence Veto is unchanged.
3. `mk_engine::humans::needs` — new `company`, absent from older saves and always zero in steps longer than a day, so the planetary world is unaffected by it. It weighs on `SocialApproach` in `drive_for` and `incentive`.

## Bonds between people (2026-12-26)

Human behaviour.

1. `mk_engine::humans::bonds` — new module: how close two people are after the hours they have spent talking (`fixtures/reference/humans/relationships.json`).
2. `mk_engine::humans::HumanBeing` — new `time_together`, absent from older saves. It grows only where the owner of the system calls `HumanSystem::spend_time_together`, as the island does; in the planetary world everybody stays a stranger.
3. `mk_engine::humans` — `step_toward_nearest` is now `step_toward_company` and goes to the closest friend in sight first; `step_dialogue` ranks neighbours with a draw that favours friends, and always considers friends within reach; `propagate_grief` includes close friends. With nobody close, people still go to the nearest person.

## Accidents, and lying up hurt (2026-12-29)

Human behaviour and biology.

1. `mk_engine::humans::body` — new `injure`, which adds injury directly; `wound` now goes through it and does what it did.
2. `mk_engine::humans::dying` — `Dying::weigh` takes the person's needs. Someone badly hurt used to want only rest, so they lay still with their fuel at its floor, and since a body heals only as fast as it is fed they hardly healed. Food and drink now count too, by how much they lack them.
3. `mk_engine::humans::feelings` — new `HAD_AN_ACCIDENT`.

The accidents themselves are the island's (`regional::accidents`); the planetary world has none.

## Being ill (2026-12-29)

Human behaviour and biology.

1. `mk_engine::humans::body` — new `infection`, how ill an infection makes someone, absent from older saves. Whoever runs the infection sets it; it is always zero in the planetary world.
2. `mk_engine::humans::dying` — new `Cause::Infection`, felt, rested and fed like a wound.
3. `mk_engine::humans::sensory` — an infection hurts as much as it is bad.
4. `mk_engine::humans::feelings` — new `FELL_ILL`.

The island also sets `immune.inflammation`, which nothing used to, so the ill run a fever.

## Feeding small children (2026-12-29)

Human behaviour and biology.

1. `mk_engine::humans::lifecycle` — where meals are counted, children under five no longer fill up by wanting food: somebody has to give it to them (`regional::feeding`). Worlds that do not count meals are unchanged.
2. `mk_engine::humans::needs` — new `spend`, what a nursing mother gives away.
3. `mk_engine::humans::spawn` — somebody spawned under 18 gets a child's body and development for their age. They used to get the body of the adult they would become, and then grow.
4. `mk_engine::humans::autonomy` — a brain in the `Fatigued` state no longer settles the choice for somebody who is awake and dying: they can still go for water or food. Asleep, or in no danger, they rest as before.

## Taking after their parents, and giving to friends (2026-12-29)

Human behaviour and biology.

1. `mk_core::human::individual` — new `adult_height_cm`, the means and spreads that were already used, so that others can read them.
2. `mk_engine::humans::growth` — new `inherited_height_cm`: a child's adult height from both parents' and what is their own.
3. `mk_engine::humans::lifecycle` — `conceive_embryo` uses it. The child's height used to be drawn with no regard to the parents. Weight keeps the child's own build.
4. `mk_engine::humans` — `Transfer` gives to the closest friend within reach, and to the nearest person only among equals. New `has_given`, what giving does to both, taken out of the step so the island's gifts of food can use it.
5. `mk_engine::humans::autonomy` — a friend's hunger, `AgentWorldObservation::friend_hunger`, moves people to give, as far as they feel for others. It is always zero in the planetary world.

## The fever of chickenpox (2026-12-29)

1. `mk_engine::humans::body` — new `inflammation_for`, the inflammation whose fever brings the body to a given temperature. It changes nothing by itself; `regional::chickenpox` uses it.

## Who is near enough (2026-12-29)

Human behaviour.

1. `mk_engine::humans` — new `Whereabouts` and `HumanBeing::whereabouts`: people are together in the same cell, or both at home in one house (`house_ground`, set by the island each step and never saved). Talking, giving, making love, hitting, seeing somebody hit, and finding company all use it. They used to reach the next cell, and the founders talked at any distance.
2. `mk_engine::humans` — somebody looking for company who is already with somebody no longer wanders off to the next cell.

## Keeping warm (2026-12-29)

Human behaviour and biology. All of it applies only where the world says what air is on somebody (`AgentWorldObservation::air`, set by the island); the planetary world gives none and keeps the inherited constants.

1. `mk_engine::humans::warmth` — new: clothing, feeling cold, shivering and losing core heat, by ISO 11079.
2. `mk_engine::humans::body` — `BodySnapshot::warmth`; with it, cold no longer pulls the core toward a set point. The core falls by the heat the body loses.
3. `mk_engine::humans::needs` — `NeedsSnapshot::cold`. `autonomy` seeks shelter by it, and `thought` and `dialogue` can think and speak of it.
4. `mk_engine::humans::lifecycle` — shivering burns energy and keeps people awake.
5. `mk_engine::humans::heat` (2026-12-30) — new: sweating and warming up at work and in the heat, by ISO 7933. `BodySnapshot::heat` and `NeedsSnapshot::hot`; `EffortFocus::sweated` replaces the inherited loss of water by temperature and activity, and the inherited heat load on the core goes with it. `autonomy` rests by it, and `thought` and `dialogue` can think and speak of it.
6. `mk_engine::humans::warmth` — humidity comes from the weather, and people dress for the heat still in them.
7. `mk_engine::humans::sleep` (2026-12-30) — new: the stages of sleep and what wakes a sleeper. `CircadianClock::slumber`, stepped by `lifecycle` only where meals are counted (the island), and `CircadianClock::wake`. `apply_harm` wakes whoever is hit, in every world.
8. `mk_engine::humans::sunshine` (2026-12-30) — new: the heat of sunshine on somebody out of doors. `Air::sun_w_m2` and `Air::shade_near` carry it, `warmth` and `heat` count it, and `lifecycle` puts whoever is hot and resting in the shade.

## How people take after their parents, and change (2026-12-30)

Human biology, in every world.

1. `mk_engine::humans::character` — new: how temperament is inherited and how it changes with age. `HumanBeing::character` holds the passing part of somebody's traits.
2. `mk_engine::humans` — `HumanBeing::sampled` moves people to what they would be like at their age.
3. `mk_engine::humans::lifecycle` — temperament is no longer the average of the parents', and `step_lifecycle` moves it on at each birthday.
4. `mk_engine::humans::attractor_control` — new `settle`, which takes the basins' places from the traits as they are now.
5. `mk_engine::humans::growth` (2026-12-30) — new `inherited` and `inherited_bmi`: build follows the parents'.
6. `mk_core::human::individual` — `ADULT_BMI` and `build_of_bmi` are public, so that a child's build is named as an adult's is.
7. `mk_engine::humans::lifecycle` — newborns take build and skin from their parents instead of a fresh draw.
8. `mk_engine::humans::milestones` (2026-12-30) — new: the ages at which each child learns to move about and to speak. `HumanSystem::step_on` swaps what a baby cannot do yet, and `dialogue` gives small children the words they have.
9. `mk_engine::agents::AgentWorldObservation::laden_walking_met` — what walking costs somebody with a child in their arms; `lifecycle` charges it. Only the island sets it.
10. `mk_engine::humans::HumanSystem::take_attacked` (2026-12-30) — who was attacked and lived in the step just taken, and `sleep::shout_db`, how loud their shout is. Only the island asks.
11. `mk_engine::agents::AgentWorldObservation::work_pull` and `humans::autonomy::calling_score` (2026-12-30) — which of gathering, mining and building draws somebody. `None`, and so no change, for anybody who is not told.
12. `mk_engine::humans::feelings` (2026-12-30) — what being rehoused, going on holiday and being taken in by a friend stir (`HOME_AGAIN`, `HOLIDAY`, `TAKEN_IN`, `SET_UP_HOME`), as does a wildfire round them (`A_FIRE_NEAR`), and `KEEPS_AWAY` readable inside the crate. Only the island uses them.
13. `mk_engine::humans::needs` (2026-12-31) — `NeedsSnapshot::outings` and `pass_time_out`: an adult's pull to explore is satisfied for about a day, and `autonomy` weighs `Explore` by it. In a step longer than a day it has all come back, so a world stepped by the week is unchanged.
14. `mk_engine::humans::reproduction` (2026-12-31) — `put_off`: whoever is turned down, or finds nobody to ask, leaves it for about a day. It has all worn off after a step as long as the mean interval between acts. Consent does not read it.
15. `mk_engine::humans::stepping_in` (2026-12-31) — new: who steps in when somebody is hit in front of them, and `feelings::STOOD_UP_FOR` and `STEPPED_IN`. In every world. Nobody is kept from hitting anybody.
16. `mk_engine::humans::body` (2026-12-31) — `BodySnapshot::ache`: pain from what will not kill them. `sensory` feels it, and `dying` does not count it. Only the island sets it.
17. `mk_engine::humans::feelings` (2026-12-31) — `A_DIRTY_HOUSE`: what living with a week's undone housework stirs. Only the island uses it.
18. `mk_engine::humans::discovery` (2026-12-31) — new, in place of the unused `embodied_discovery`: what somebody born here does not know can be done (`AutonomousMind::not_yet_known`), and how they find out. `lifecycle::deliver_birth` gives newborns that mind. In every world with births; anybody who was created grown, or loaded from an older save, knows it all.
19. `mk_engine::humans::discovery` (2027-01-01) — `AutonomousMind::found_out`: how a thing went when they tried it decides how much it pulls at somebody born there. Empty, and so no change, for anybody who knew it all from the start.
20. `mk_engine::humans::blows` (2027-01-01) — new: how badly an attack hurts, by how often unarmed attacks were counted to injure and to kill, in place of every blow doing two fifths of a fatal injury. `BodySnapshot::is_fatally_injured` no longer counts being out of energy as an injury. In every world. Nobody is kept from hitting anybody.
21. `mk_engine::humans::autonomy` (2027-01-01) — `AutonomousMind::temper`: somebody who wants to hit more than anything else does so in one episode of anger in ten, settled once for each episode. It was settled every minute. In every world.
