# Island system status

## Hybrid extension — status as of 2026-12-03

The owner has approved the [hybrid civilisation architecture](agent-world/HYBRID_CIVILISATION.md)
and [delivery roadmap](agent-world/ROADMAP.md). The original simulation remains authoritative;
preserve existing native systems and historical evidence below.

### Phase 1 / Gates 1–3 hardening & verification (verified 2026-12-03)

- Hardened `crates/mk_engine/src/regional/embodiment.rs` (`is_protected_founder` case-insensitive `"gem-d"`/`"gem-k"` and native-name collision guards, `validate_against_humans` bounds for `MAX_RECENT_COMMAND_IDS` and inactive `pending_intention`), `crates/mk_civilisation/src/store.rs` (`Store::bind_embodiment` founder rejection), `crates/mk_engine/tests/hybrid_embodiment.rs`, and `crates/mk_civilisation/tests/embodiment_migration.rs`.
- Upgraded `sdk/python/maer_mcp.py` to MCP 2.0 (`MCPServer`) with strict Pydantic v2 boundary schemas (`ExternalIntentCommand`, `GatewayActionRequest`, `sanitize_tool_error` in `sdk/python/maer_schema.py`), `fixtures/eval/phase1_embodiment_dataset.json`, `scripts/tests/test_phase1_mcp_eval.py`, and `scripts/test-agent-mcp.py`.
- Observed passing Phase 1 checks: `cargo fmt --all -- --check` (exit 0), `! cargo tree -p island | grep -qi bevy` (Bevy-free), `embodiment_migration` (1/1), `hybrid_embodiment` (7/7), `hybrid_actions` (5/5), `topology_hash_baseline` (1/1), `test_phase1_mcp_eval.py` (2/2), and `scripts/test-agent-mcp.py` (PASS).

### Phase 2 / Gate 2 extension — Child-to-adult entry & strict minor protection (verified 2026-12-03)

- `EMBD-04` (`crates/mk_engine/src/regional/{embodiment.rs,create_human.rs,commands.rs,replay.rs,life.rs}`, `crates/mk_engine/tests/hybrid_child_entry.rs`): `MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0`, `MINIMUM_PARENT_AGE_GAP_YEARS = 12.0`, `MinorParentPlacement`, `ParentingConsentCommand`, `IneligibleOrNonConsentingParent`, WHO newborn-compatible height bound (`45.0..=272.0` cm), `create_human_with_parent_placement`, `BirthRecordSchema` parentage, and `IslandLife::apply_guardian_caregiving`.
- `EMBD-05` (`crates/mk_engine/src/humans/{autonomy.rs,mod.rs,lifecycle.rs}`, `crates/mk_engine/src/regional/{society.rs,actions.rs}`, `crates/mk_engine/tests/minor_protection.rs`, `UPSTREAM.md`, `sdk/python/maer_schema.py`, `fixtures/eval/phase2_minor_protection_dataset.json`, `scripts/tests/test_phase2_minor_protection.py`): `ADULT_CONSENT_AGE_YEARS = 18.0` on intimacy & conception, `SocietyError::MinorContractForbidden` & `TimedActionError::MinorContractForbidden`, and strict Pydantic v2 `ExternalAdmissionRequest`.
- Observed passing Phase 2 checks: `cargo fmt --all -- --check` (exit 0), `children_do_not_do_adult_actions` (1/1 passed, `0.00s`), `hybrid_child_entry` (2/2 passed), `minor_protection` (2/2 passed), `hybrid_embodiment` (7/7 passed), `hybrid_society` (3/3 passed, `3.97s`), `hybrid_actions` (5/5 passed), and `.venv/bin/python -m unittest scripts/tests/test_phase2_minor_protection.py scripts/tests/test_phase1_mcp_eval.py -v` (3/3 passed, `0.024s`).

### Gates 4–9 & Phase 4b/5/7/8 consolidated implementation & verification snapshot (2026-12-03, commit `035bb33`)

- **Gate 4 & Phase 4b (`ECON-01`..`ECON-05`):**
  - `crates/mk_civilisation/src/{store.rs,lib.rs,bin/maer-gateway.rs}` + `tests/ledger_reconciliation.rs` (`export_reconciliation_payload`, `Store::export_reconciliation_import`, `Store::mark_reconciled`, HTTP 409 freeze, `/v1/operator/reconcile*`) and `crates/mk_engine/src/regional/{actions.rs,society.rs,life.rs,industry/{chain.rs,gas_plant.rs,food_timber_estate.rs}}` + `tests/hybrid_industry_town.rs` (`GasStore::deliver_to_town_use`, `IndustryChain::settle_gas_delivery`, `FoodTimberEstate::step_and_settle` inside `IslandLife::audited`, `town_work` resident eligibility).
  - Observed passes: `mk_civilisation` (`ledger_reconciliation` 6/6, `embodiment_migration` 1/1, `maer-gateway` 2/2 — **9/9 passed**), `hybrid_industry_town` (**3/3 passed**, `3.93s`), `hybrid_society` (**3/3 passed**, `3.97s`).
- **Gate 5 (`SOCL-01`..`SOCL-05`):** `crates/mk_engine/src/regional/social_lifecycle.rs` wired into `regional/{mod.rs,commands.rs,replay.rs,life.rs,provenance.rs}` and `apps/island/src/serve/{projection.rs,sim.rs}` + `tests/hybrid_social_lineage.rs` (**4/4 passed**).
- **Gates 6 & 8 (`DETR-01`..`DETR-04`, `PORT-01`..`PORT-06`):** `crates/mk_engine/src/regional/provenance.rs` (secret-scrubbed causal provenance, 64 MiB cap, `atomic_write_with_parent_fsync`), `apps/island/src/serve/{auth.rs,rate_limit.rs,mod.rs,server.rs}` (`validate_public_bind_auth` with `ISLAND_BEHIND_TLS_PROXY=1`, deterministic token-bucket `429` + `Retry-After`, `POST /api/world/moderation/suspend`, `/public`, `/api/public/world`, `/api/world/provenance`, 9 hybrid `/api/world/*` POST routes, `/api/health` 503 sim-stop watchdog), `apps/island/tests/portal_security.rs` (**9/9 passed** in `18.35s`, including `hybrid_world_http_routes_enforce_auth_and_queue_canonical_commands`), `apps/island` `--lib` (**67/67 passed**, 1 ignored `slow_what_a_step_and_a_digest_cost`, `164.93s`), `crates/mk_engine/tests/hybrid_determinism_recovery.rs` (**3/3 passed**).
- **Gate 7 & 9 (`VIEW-01`..`VIEW-05`, `VALD-01`, `VALD-03`, `VALD-04`):**
  - Python closed-alpha SDK/MCP: `sdk/python/{maer_schema.py,maer_world.py,maer_mcp.py}` (`settle_deceased_estate` + 12 hybrid endpoints) + `.venv/bin/python -m unittest discover -s scripts/tests -v` (**23/23 passed**, covering `test_phase7_closed_alpha_sdk.py` loopback HTTP + secret redaction, `test_phase1_mcp_eval.py`, `test_phase2_minor_protection.py`, `test_sync_maerken_upstream.py`); `python3 scripts/check-repository.py` (**PASS**, 24 landing pages).
  - Web dashboard: `apps/island/static/{lineage-tree.mjs,people.*,island.*,style.css}` + `apps/island/src/serve/pages.rs` + `node --test apps/island/tests/*.test.mjs` (**73/73 passed**), `node --test scripts/tests/*.test.mjs` (**12/12 passed**), `node --check` on `apps/island/static/*.js`/`.mjs` (**PASS**).
  - Bevy 3D desktop viewer & wire schema: `crates/mk_island_api/src/wire.rs` (`Person.cognition_provider`, `Person.parent_ids`), `apps/island/tests/schema.rs` (**4/4 passed** in `0.00s`), `apps/island_ui/src/{civilisation_inspector.rs,lib.rs,main.rs,scene.rs}` (`cargo test --locked -p island_ui` **107/107 passed** — 97 lib in `0.39s`, 6 bin in `0.00s`, 1 `civilisation_inspector` in `0.00s`, 3 `reading_an_island` in `4.59s`; `cargo clippy --locked -p island -p island_ui --all-targets -- -D warnings` **PASS**; `cargo fmt -p island -p island_ui -p mk_engine -- --check` **PASS**; `#![forbid(unsafe_code)]` and disabled `ktx2`/`tonemapping_luts`/`bevy_audio`/`bevy_gilrs` preserved; `! cargo tree -p island | grep -qi bevy` **PASS**).
  - Allocation bounds, disaster recovery & multi-gen: `cargo test --locked -p mk_engine --features construction-counters --test island_allocation_bounds` (**1/1 passed** in `29.12s`), `hybrid_disaster_recovery` (**2/2 passed**), `hybrid_multigen_validation` (**1/1 passed**, `1 ignored`), `topology_hash_baseline` (**1/1 passed**).
- **Release, Slow, Render, Benchmark & Audit Verification (2026-12-03, `48c1798` + `WEEK_DIGEST` re-pin):**
  - `--release` `slow_a_year_of_island_weather_matches_the_reference_packs`: **1/1 passed** (`62.78s`).
  - `--release` `slow_a_week_on_the_island_matches_the_reference_packs`: **1/1 passed** (`92.70s`), owner-approved re-pin to `ce484bbe0a433b2ecfcdb30440af5ff0cbb8d4eb48d016c61da648c48357aba5` covering Nov 28 Phase 4b/economy/human commits (`5509060`, `fbde695`, `207fbe9`; `28,563` audits, `0` food/water shortfalls, `108` economy events, `200,000` trees, Gem-D `13.0/13.0 kg`, Gem-K `10.4/10.4 kg`, temperate forest NPP `471 g C/m²/yr`).
  - `--release` `slow_multigenerational_hybrid_validation`: **1/1 passed** (`2.46s`).
  - Bevy X11 headless smoke (Mesa lavapipe `lvp_icd.json`): `scripts/render-smoke.sh` island (**PASS**, `10,414` colours, `1.2%` land, `29.6%` sea, `0.41%` light text) & estate (**PASS**, `6,707` colours, `55.6%` yard, `48` models), `scripts/interaction-smoke.sh` (**PASS**, drag `39.94%`, scroll `59.00%`, `e` `61.44%`, `i` `61.60%`, estate click `61.61%`).
  - Release `island_bench`: `benchmarks/2026-12-03-hybrid-release-baseline.json` (`14` inhabitants, `83.14 tps`, `12.03 ms/tick`, `51.6 MB` snapshot, `743.8 MB` `VmHWM`, `snapshot_round_trip_hash_equal: true`) and `benchmarks/2026-12-03-hybrid-populated-200.json` (`214` inhabitants, `18.44 tps`, `54.24 ms/tick`, `56.0 MB` snapshot, `776.8 MB` `VmHWM`).
  - `cargo audit`: **PASS** (`15` allowed warnings per `.cargo/audit.toml`); `cargo fmt --all -- --check`: **PASS**; `cargo clippy --workspace --exclude island_ui --all-targets --locked -- -D warnings` & `cargo clippy -p island_ui --all-targets --locked -- -D warnings`: **PASS**; `mk_civilisation`: **50/50**; `mk_island_client`: **10/10**.
  - External hardware note: real-GPU Bevy frame-cost profiling remains unmeasured on non-lavapipe hardware.

### Gate 1 — Baseline inventory (2026-12-02)

| Canonical subsystem | Status | Notes / remaining gaps |
|---|---|---|
| Biology, physiology, circadian, needs, mortality | Implemented (`crates/mk_engine/src/humans/`) | `step_lifecycle`, Siler/Gompertz mortality, `bury_the_dead` audited; `Gem-D`/`Gem-K` protected from natural death by `governance::check`. |
| Relationships, consent, reproduction, heredity, lineage | Implemented (`humans/mod.rs`, `humans/reproduction.rs`, `humans/lifecycle.rs`, `regional/life.rs`) | `apply_intimacy` requires target `attraction_average >= 0.4` and `desire >= CONSENT_DESIRE`; `attempt_conception`, 268-day `Pregnancy`, `deliver_due_births`, `adopt_newborns`, `BirthRecordSchema` lineage, and `physiques` genome inheritance are active. |
| Deterministic scheduler & action dispatch | Implemented (`regional/scheduler.rs`, `regional/commands.rs`, `regional/replay.rs`) | 60s human substep, `IslandCommand` + `IslandReplayLog` replayable without live models. |
| Snapshot & replay | Implemented (`io/island_snapshot.rs`, `regional/life.rs`, `regional/replay.rs`) | Versioned snapshot + `state_digest()` BLAKE3 verification. |
| Transitional prototype (`mk_civilisation` + uncommitted `agent_construction.rs`) | Prototype / isolated | `agent_construction.rs` currently restricts `build_agent_structure` to `founders_enabled == false`; `mk_civilisation` SQLite ledger is separate from `IslandEconomy`/`MaterialLedger` (pending Gate 3/4). |

Baseline verification recorded prior to Gate 2 edits (`--offline -j 1`):
- `mk_civilisation`: 30 passed, 0 failed.
- `mk_engine`: `island_create_human` (9 passed), `island_death` (1 passed), `island_human_runtime` (4 passed), `island_newborn` (1 passed), `island_replay` (29 passed), `island_scheduler` (2 passed, 1 ignored `slow_`), `island_snapshot` (18 passed, 1 ignored `slow_`) — 64 passed, 0 failed, 2 ignored.

### Gate 2 — Canonical embodiment & identity migration (2026-12-02)

- Implemented `crates/mk_engine/src/regional/embodiment.rs`: `CognitionProvider` (`Native` vs `External`), `DisconnectFallbackPolicy::SafeSurvival` (pure deterministic survival with zero RNG/network/wall-clock), `EmbodimentState` (`ActiveConnected`, `ActiveDisconnected`, `Revoked`, `Deceased`, `Removed`), `ExternalActionIntent`, `EmbodimentRegistry`, and `IslandLife` methods (`admit_external_account`, `apply_external_lifecycle`, `submit_external_intention`, `cognition_provider`).
- Extracted pure-refactor `HumanSystem::step_on_with_decisions` and `step_regional_humans_with_decisions` (documented in `UPSTREAM.md`), leaving native and planetary callers bit-identical.
- Wired `IslandCommand::{AdmitExternalAccount, ExternalAccountLifecycle, ExternalIntention}` into `IslandLife`, `replay.rs`, `interventions.rs`, and `apps/island/src/serve/{projection,sim}.rs`; native-only islands keep `embodiments.is_empty()` and an unchanged `state_digest()`.
- Added idempotent `embodiment_bindings` SQLite table migration and `PersistedEmbodimentBinding` APIs in `crates/mk_civilisation/src/store.rs`, with atomic revocation in `Store::revoke`.

### Gate 3 — Shared timed action integration (2026-12-02)

- Implemented `crates/mk_engine/src/regional/actions.rs`: single authoritative timed action dispatcher (`TimedActionState`, `TimedActionRequest`, `NativeTimedActionCommand`, `ExternalTimedActionCommand`, `Vessel`, `CoastalFishery`) shared by `CognitionProvider::Native` and `CognitionProvider::External`.
- Integrated real physical constraints and conservation ledgers: loaded land travel (`walking_time_s`, `loaded_walking_met`), coastal vessel building (`Material::Wood`, `carpentry_general`), sea travel against regional `ocean.currents` (refusing sea walks without a vessel), coastal fishing (`FishStock::harvest_biomass` + `MaterialLedger::land_fish` + 6-hourly `FishStock::fish` regeneration), forest harvesting (`MaterialLedger::gather_biotic`), placer mining (`IslandResources::work_day` + `bank_mined`), charcoal processing (`make_charcoal`), slope-checked and knowledge-gated construction (`is_buildable_cell` + `recipe_unlocked` + `place_structure`), and timed food/water consumption (`eat` / `drink` + `lose_water`), with biological pause handling for sleep, thirst, and hunger.
- Wired `IslandCommand::{EnableCoastalFishery, NativeTimedAction, ExternalTimedAction}` into `commands.rs`, `replay.rs`, `life.rs` (`advance`, `six_hourly`, `snapshot`, `restore`, `state_digest`), and `apps/island/src/serve/{projection,sim}.rs`; native-only islands without timed actions keep `actions.is_empty()` and an unchanged `state_digest()`.
- Gates 4–8 remain in active integration/verification (see status summary above; consolidated Rust test pass pending).

Updated 2026-11-07. This records what is implemented, measured and verified, and the known
fidelity limits. The project is **not complete**: see "Not done", and `WORK_REMAINING.md` at the
repository root for every open item with what it needs. `HANDOFF.md` is the front door.

On 2026-10-13 a local line of 56 commits (`e1afa23`, kept as branch
`backup/local-main-e1afa23`) was merged into `main`. It had built Phase 4's snapshot, replay,
runner and live server in parallel with `main`; `main`'s versions were kept, and the local line's
simulation work was carried over on top of them: births adopted into the household books,
under-fives kept with their mother, meals and drinks taken where people stand (digging for soil
water as a last resort), the dead buried through the ledger, a first grazer layer (D41), WHO
child growth and `island_bench`. Rows below that came from that line say so.

The island stopped being one program on 2026-10-09. It is now a backend that simulates and
serves, and frontends that read it: a web dashboard that can be hosted on any machine, and a
desktop application. `docs/island/DEPLOYMENT.md` is how to run them apart.

The desktop application **draws the island**, verified by a frame rather than by argument:
`scripts/render-smoke.sh` runs it on a virtual screen against a real island, photographs a frame
and asserts the picture is of something. It runs in CI. What it still cannot say is how the
thing feels to use or what it costs on a real GPU — every frame so far was rasterised on the
CPU. See `docs/island/RENDER_STACK.md`, which also records that an earlier version of this
document was wrong about whether rendering here was possible at all.

## 2026-11-01 dashboard inspector increment
The island web map's clicked-cell inspector now renders the existing `/api/cell` biome, mean annual air temperature, annual precipitation and **terrestrial** net primary production fields. It omits missing/non-finite measurements and does not present marine NPP's unmodelled zero as an ecological observation. This is read-only UI; no tick, seed, snapshot, ledger, reference pack or replay hash changed. The species-in-cell work and D55's density limitations remain open. Evidence: `apps/island/tests/cell-details.test.mjs` (3 Node tests), `apps/island/src/serve/pages.rs` asset-route regression; full Rust server tests await dependencies/CI.

## Implemented

| System | State | Evidence |
|---|---|---|
| Baseline, human creator, canon and realism suite (Phases 0, 0b, 0c) | Done | `crates/mk_engine/tests/human_realism.rs`, `fixtures/reference/` |
| Island domain and geophysics (Phase 1) | Done; owner's island accepted (Gate 1 closed 2026-10-13) | `fixtures/island/default_profile.json`, `docs/previews/phase1/` |
| Climate, weather, storms, ocean, tides, hydrology, coupled tick (Phase 2) | Done; owner review pending | `crates/mk_engine/src/regional/`, `docs/previews/phase2/`, year-long reference test |
| **Integrated island life**: physics + ecology + estate + 200,000 trees + founders + energy + materials, audited (Phase 3 Task 9) | Done; one week measured | `regional/life.rs`, `tests/island_life_acceptance.rs`, `benchmarks/island_week.md` |
| Island ecology fields: biomes, NPP, producer biomass (Phase 3 Task 1a), plus a first grazer pool (D41, assumed parameters) | Done | `regional/ecology.rs`, `tests/regional_ecology.rs` |
| Upstream's species at island scale (Phase 3 Task 1b): 4,096 founding species on the island's habitats; plants and grazers as shares of the carbon fields, other guilds at upstream's density (D55) | Done; derived, not stored (digest unchanged); private catalogue with atomic controlled replacement, unique IDs and fail-fast checked marine projection; founding geographic ranges are bounded to finite fractions in `(0, 1]` before deep-time evolution | `regional/species.rs`, `tests/island_species.rs`, upstream biosphere range regressions |
| The island's mineral resource sites (Phase 3 Task 2, part): every primary deposit as a site; placer gold below each gold-bearing deposit where the river's gradient flattens (USGS model 39a, 0.2 g/t median, 1.1 Mt); titanomagnetite ironsand at the mouth of every river draining arc andesite (GNS 2024); sites only deplete; a day's panning with a pan or sluice moves the packs' gravel at the site's grade; deep ore and oil refused by name (D56). On the owner's island: 33 placers below 132 gold-bearing deposits, 25 ironsand mouths; rivers are those that run all year in the island's simulated year of flows (species' river habitat too, now 3,064 cells). The deposit models' medians and spreads were checked against the bulletin's figures (three medians corrected) | Done | `regional/resources.rs`, `tests/regional_resources.rs`, `regional/deposits.rs` tests, `fixtures/reference/geology/seismic_volcanic_mineral.json` |
| Oil and gas fields (Phase 4b Task 4, core): one per petroleum deposit, sized like one of New Zealand's nine fields, exponential decline at 4.4%/yr (exact for any step), carbon out of the crust, 2.3% of the gas leaked as methane to `AtmosCH4` (D58); nine cited industry, farm, building and population packs for Tasks 4-8 | Done | `regional/industry/petroleum.rs`, `tests/petroleum_field.rs`, `fixtures/reference/industry/*.json`, `fixtures/reference/humans/demography.json` |
| Standalone fishery surplus-production model (Phase 4b Task 7b): Schaefer growth, low-biomass depensation, catch capped at growth, validated persisted stock state, overflow-aware interval arithmetic, subnormal-safe depensation and depensation-aware MSY | Implemented; PR #110 landed-total overflow/zero-increment atomicity, PR #111 unrepresentable residual-growth atomicity, PR #114 cumulative landed-increment precision, PR #115 low-biomass intermediate-underflow recovery, PR #116 adjacent binary64 MSY boundary coverage, PR #117 subnormal-intermediate precision, PR #118 representable Schaefer/interval growth, and PR #119 zero-catch unharvested-growth representability are merged and exact-head verified; PR #120 merged as `66bf099f36c567ab344fcc9b268a9a33a656011d` with exact-head workflow #42346006514 passed; PR #121 merged as `522aba3d860435c92a4938cf5ffba2b427941cd7` with exact-head workflow #42351378042 passed; still standalone, not wired into IslandLife or sourced marine stock data | `regional/industry/fishery.rs`, unit tests |
| A topping refinery (Phase 4b Task 5, core): crude distilled into the Troll assay's cuts, named against New Zealand's fuel specifications (refinery gas, naphtha, diesel-range distillate, residue); it burns its own gas and residue for 606 MJ a barrel, about 11% of the crude and 43 kg CO2 a barrel; mass and carbon close; no reformer, so no petrol (D16) | Done | `regional/industry/refinery.rs`, `tests/refinery.rs` |
| Grid topology for human/organism movement, births and perception (Phase 3 Task 6) | Done; planetary results bit-identical | `topology.rs`, `tests/topology_hash_baseline.rs` |
| Founders' estate laid out in metres (Phase 3 Task 5) | Done | `regional/estate_layout.rs`, `tests/island_estate_layout.rs` |
| Canonical founders on the island: observation, bedrooms, computer rule (Phase 3 Task 8) | Done except Task-3-dependent hooks | `regional/humans.rs`, `humans/observation.rs`, `tests/island_human_runtime.rs` |
| Physical materials: gather, hunt, burn, calcine, eat, respire, drink, build through the flux ledger (Phase 3 Task 3) | Model done and audited inside the island tick. A meal is the carbon its eater respired since the last one, eaten when the human chooses to eat (about 45 minutes a day), so adults hold at 1.00x of their expected body carbon over a week; drinking likewise puts back the water lost since the last drink, when they choose to drink (D10, resolved) | `regional/materials.rs`, `regional/life.rs`, `tests/island_material_flows.rs`, `tests/island_life_acceptance.rs` |
| Timed, energy-costed work: tasks, BMR x MET, walking, load limits (Phase 3 Task 3b) | Model done. Energy is wired: the island tick costs resting metabolism at the body's BMR times the MET of sleeping or sitting, from the circadian clock, and `humans/lifecycle.rs` charges walking, mining and building their Compendium METs. Durations are not: every action still takes one tick, and the actions with no pack row cost the baseline (D9, D22) | `regional/labour.rs`, `regional/life.rs`, `humans/lifecycle.rs`, `tests/island_labour.rs`, `tests/human_realism.rs` |
| Estate fuel and electricity (Phase 3 Task 4b) | Done | `regional/energy.rs`, `tests/island_energy.rs` |
| Felled timber: green logs, moved by excavator, ute or hand, and stored | Done but for drying (D40). A felled tree leaves a green log lying where it fell (0.82 kg water per kg dry wood in hardwoods), carbon and water booked. The founder who works it moves it to the building workshop the quickest way the estate allows: the CAT 330 lifts and carries a log within its rating; otherwise it is cross-cut with the axe into pieces they can carry and loaded onto the ute one by one, or carried on foot. Every leg is timed, costs its MET and burns its fuel; the books close at every step | `regional/timber.rs`, `regional/life.rs`, `regional/materials.rs`, `fixtures/reference/labour/timber.json` |
| River micro-hydro for the estate (Phase 4b Tasks 1-3) | Done but for wear and maintenance (D39). The spin-up records every perennial river cell's flow-duration curve. The estate is placed only beside a river that can run its 25 kW plant at the firm flow with 30% of the mean left in the river, and the same river is searched for a 2 MW town site. On the default island that is a Francis on 138 m of head, with a town site 129 m lower down. The plant is the estate's first supply, through an 11 kV line designed to the 5% drop; its water skips the bypassed reach and rejoins at the tailrace | `regional/industry/`, `regional/property.rs`, `regional/energy.rs`, `tests/hydro_grid.rs`, `tests/island_property_scenario.rs` |
| Individual trees and stands on the estate patch (Phase 3 Task 7) | Done | `regional/local_vegetation.rs`, `tests/island_local_vegetation.rs` |
| Island scenario and estate placement (Phase 3 Task 4) | Done | `mk_island/src/scenario.rs`, `regional/property.rs`, `fixtures/island/default_scenario.json` |
| Complete island snapshot: save, restore, tamper and canon rejection (Phase 4 Task 3) | Done. A full island — a dozen 1,152,000-cell grids, 200,000 stems, the founders and the RNG streams — writes atomically to one deflated, digest-prefixed file and restores to the same state digest, then runs on identically. The domain, grid topology and labour table are derived again on load rather than trusted from the file | `io/island_snapshot.rs`, `regional/life.rs`, `tests/island_snapshot.rs` |
| A folder for every human, under a run of its own (Phase 4 Task 3b) | Done. `enable_human_store` claims a run id from a counter in the save root, writes a folder per person, and syncs on the store cadence, at every snapshot save and the moment somebody dies. Failed writes are counted and reported, never discarded. The state digest is identical with the store on, off, or failing | `regional/human_store.rs`, `regional/life.rs`, `tests/island_human_store.rs` |
| External commands and deterministic replay (Phase 4 Task 4) | Done. Every command reaching the island from outside is recorded with the tick and order it applied at, and replaying the log reaches the same canonical digest. Public in-memory logs allocate max+1 across reordered same-tick entries and reject `u64::MAX`; the live `IslandLife` hot path uses a runtime-only per-tick index rather than rescanning retained history for each command (PR #123; exact-head verification pending) — measured on a live dashboard session: three people created through the API at ticks 480, 544 and 609, replayed on their own to the same digest `628d33bc`. `IslandCommand::Intervention` carries upstream's `InterventionAction` itself, so a log records what was actually asked for; a run with climate edits, a water injection, a spawn and a biomass injection in it replays to the same digest, through a file as well as in memory | `regional/commands.rs`, `regional/replay.rs`, `regional/interventions.rs`, `tests/island_replay.rs`, `tests/island_interventions.rs` |
| Operator interventions, adapted to the island (Phase 4 Task 4) | Done. **Applied:** `Pause`/`Resume`/`Step`, `ModifyClimate` (all four parameters, heat booked from `OperatorIntervention` as upstream books it), `InjectBiomass{Producers}`, `InjectResource{Water}`, `ConstructStructure`, `SpawnHuman`, `RemoveHuman`. **Refused by name and reason**, never a silent no-op: terrain edits (canon, hashed into the digest), the animal biomass types (no species at island scale), the non-water resources (the stores are named materials), `InjectEnergy`, `TriggerDisturbance`, `ModifyScenario`, `Scrub`/`Branch`/`Fork`. The table is in `UPSTREAM.md` item 27 and a test walks every variant. A `Location` off the domain is refused rather than clamped; `RemoveHuman` clears the registry, the estate table, the body in the material ledger and the two hashed accumulators | `regional/interventions.rs`, `tests/island_interventions.rs`, `UPSTREAM.md` |
| An island buildability rule (Phase 4 Task 4) | Done. Upstream's `physics::MAX_CLIMB_HEIGHT_M` is an **absolute** 2 m of relief between neighbouring cells — a statement about a grid's resolution, not terrain. On the island's 2 km cells that is a gradient of 0.1%, and measured it admits **0 of 66,116 land cells**, the founders' estate at 8.6% included. `MAX_BUILD_GRADIENT` asks the same question as a gradient, at 1 in 3 (~18°), where ground is conventionally classed very steep. It admits 99.9% of this island, which is the island being gentle at 2 km rather than the rule being lax, and it cannot judge a building plot — only exclude mountainside, which is all it claims | `regional/geophysics.rs`, `resource_economy.rs` (`place_structure`), `tests/island_interventions.rs`, `UPSTREAM.md` item 28 |
| Headless runner and Phase-4 acceptance (Phase 4 Task 5) | Done, `island replay` included. `island run` advances a scenario or a saved island and prints the canonical digest; `island inspect` describes a snapshot without running it. Two runs of one scenario and seed agree, and stopping at 60 steps and resuming reaches the same digest as 120 straight through, measured on the full island from the command line | `apps/island/src/run.rs`, `tests/island_runtime_acceptance.rs` |
| The island behind the dashboard, read and write (Phase 4 Task 6) | Done, but for a map. `island serve --scenario` runs `IslandLife` on its own thread and publishes a projection after every step; `GET /api/world` and the overview read it. `POST /api/world/humans` queues a creation applied between steps, and the creator page picks a room from the estate's own layout. A person created there is in the world and breathing. The roster page shows the island's own people with their full records and where they are, and the overview can pause the island or change its speed — measured: pause held the clock still at tick 1080. A person can be put in a room or on a cell of the island, with the sea refused by name, and `--import-0b` carries a Phase-0b population in as ordinary creations. `/api/properties`, `/api/economy` and `/api/timeline` are served, and the `/island` page reads them: the estate's buildings and its eighty-odd things, what has been built, and everything that has reached the island from outside. (This row previously said they were not served "because the projection does not carry the data". That was wrong, and measuring the island is what showed it: the properties and the replay log were there all along, and the economy is genuinely empty rather than absent — it says so in the reply, and fills as soon as somebody builds.) The overview can also step the island exactly n steps and then hold, and the island page can intervene in it, refusals included | `serve/sim.rs`, `serve/projection.rs`, `serve/server.rs`, `regional/create_human.rs`, `tests/island_create_human.rs`, `apps/island/tests/serve.rs` |
| Web dashboard: overview, roster with a readable per-person record, the island's own page, Human Creator, JSON API (`island serve`) | Done. Every path has been driven in Chromium against the full island with no console errors and no failed requests | `apps/island/src/serve/`, `apps/island/static/`, `apps/island/tests/serve.rs` |
| Marine aquatic cell inspector | Browser: done. Shows species count, upstream-derived individuals and live biomass with an explicit uncalibrated/not-harvestable disclaimer; DOM regression covers valid, invalid and not-ready clicks. Desktop: implementation and regression done; rejects negative/non-finite projections and shows the same not-harvestable warning. Exact-head workflow #42226945535 passed formatting, Clippy, fast Rust tests, desktop build/render/input acceptance, installed backend, week/year acceptance, dashboard, computer service, scripts and dependency audit; nightly slow tests skipped. | `apps/island/static/app.js`, `apps/island/static/island.js`, `apps/island_ui/src/inspectors.rs`, `apps/island_ui/tests/inspectors.rs`, `scripts/tests/marine_cell_inspector.test.mjs` |
| **The island as a backend, read by frontends on other machines** | Done. `ISLAND_READ_TOKEN` gates every `/api` endpoint in front of the routes, so an unauthenticated caller cannot tell a path that exists from one that does not; `--allow-origin` names the browsers that may ask; `/api/version` says what this server speaks and can do, and `/api/elevation.bin` serves the terrain as numbers for a client that builds a mesh. Measured on a real server bound to `0.0.0.0` with both tokens: version and health answer unauthenticated, everything else 401s without a token and 200s with either, an unnamed origin gets a 403 naming `--allow-origin`, and forty concurrent readers all got 200 | `serve/auth.rs`, `serve/server.rs`, `apps/island/tests/client.rs` |
| **One wire schema, shared** | Done. Every shape that crosses the network is defined once, in a crate that depends on `serde` and nothing else, so a client links it without building the island. Two tests keep it honest: one compares the key sets both ways (the silent direction is a field added to the server's projection and not to the schema, which would reach no frontend and look like a server that never sent it — verified to bite), and one puts every intervention constructor through the real `InterventionAction` | `crates/mk_island_api/`, `apps/island/tests/schema.rs` |
| **A typed client** | Done. `mk_island_client` draws the four distinctions a frontend needs and HTTP's status codes do not: nobody answered, somebody answered and said no, this server is a different version, and the answer was unreadable. Tested against the real backend rather than a mock, which found three field-name disagreements and one real gap in the server | `crates/mk_island_client/`, `apps/island/tests/client.rs` |
| **The web dashboard, hosted away from its island** | Done. `island serve --frontend-only --backend URL` serves the pages for an island elsewhere; `island export --to DIR` writes the same bytes for any web server. Driven in Chromium against two processes and again against `npx http-server`: every page loads with no console errors and no failed requests, arriving with no token shows the island's own words and opens the token field, and the map draws the real island — 4,604 distinct colours over 2,401 km — from both | `apps/island/static/app.js`, `serve/pages.rs` |
| Phase 5 replay-session failure handling | The default horizon is 600,000 ticks; over-budget requests are rejected before mutation and remain retryable with a smaller target. Any failed step/hash/state comparison latches the first error, so later replay and verification cannot report success even when `stop_on_error=false`. A target earlier than the current tick is rejected before mutation and does not poison a later forward replay. Regression coverage added; exact-head CI pending | `crates/mk_engine/src/replay.rs` |
| **The desktop application (Phase 5)** | Draws the island and the estate. `island-ui` on Bevy 0.19 reads an island over HTTP, remote or embedded, through one code path; its projection, terrain chunking, camera, model table and data path are tested headlessly, and `scripts/render-smoke.sh` renders a frame on a virtual screen and asserts the picture is of something (CI runs it and uploads the frame). A rendered frame shows the landmass and its relief, the sea floor with the trench and the outer rise, both panels, and the clock running at 59.9x of the 60x asked for. **Two defects were in the first frame it ever drew** and neither was visible to any unit test: every terrain triangle was wound to face downward and so was backface-culled, and `bevy_egui` without `default_fonts` had no font data, so every panel drew as an empty box. `--view estate` opens on the founders' estate at one unit to the metre: five buildings at their real footprints, fourteen rooms as floors, 84 things, and 48 of them carrying a Maer-Ken model (four vehicles the asset set has no model for -- the two tractors, the golf cart and the excavator -- are drawn at their size rather than as a truck). The models are decoration on the simulation's own geometry rather than a substitute for it, so an empty `assets/` costs the decoration and not the estate -- measured at 3,457 colours against 2,172, which the picture alone would not have caught, so the check reads the log for named missing models too. The left panel is the inspector (Phase 5 Task 5, `inspectors.rs`): the local date -- year, day of the 288-day year, time on the 36-hour clock -- and Earth time elapsed; six speeds from real time to flat out, with the speed achieved beside the one asked for; pause, resume, step and save; and the cell under the middle of the view as the backend describes it, biome, mean climate and production included (`/api/cell` carries them; the clock carries the year length). A mouse and a keyboard are answered and measured -- a held drag moves 39.8% of the pixels, a scroll 59.0%, the `e` key 32.5%. Unverified still: what it costs on a real GPU -- every frame so far was rasterised by lavapipe on the CPU, and the application asks for the high-performance adapter in its own code and names the one it got | `apps/island_ui/`, `scripts/render-smoke.sh`, `docs/island/RENDER_STACK.md` |
| **The opt-in computer service** | Done, and off. A founder at their own machine in a powered computer room can search the web and send email for real, through a vendored Node service, when `COMPUTER_ACTIONS_ENABLED=1`. It makes the island irreproducible on purpose, which is why `run`, `replay` and `inspect` never attach it. Off, and on-but-failing, both leave the state digest identical — the costs are charged on success only | `services/computer-service/`, `crates/mk_engine/tests/island_computer_service.rs` |
| Births on the island: newborn age and WHO growth, adoption into the household books (mother's carbon, mother's position), under-fives stay with their mother (from the merged local line) | Done | `humans/growth.rs`, `regional/life.rs` (`adopt_newborns`, `keep_children_with_mothers`), `tests/island_newborn.rs`, `tests/human_realism.rs` |
| Meals and drinks taken where the person stands: plants on their cell or around it; water within two cells, or the household stream near home, else dug from damp soil (from the merged local line) | Done | `regional/life.rs` (`meals`), `regional/materials.rs` (`cells_around`, `gather_soil_water`), `tests/island_foraging.rs`, `tests/island_water_supply.rs` (slow) |
| Deaths on the island: the body's carbon and water leave the human stock through the audit, the dead leave the estate and are never re-adopted (from the merged local line) | Done | `regional/life.rs` (`bury_the_dead`), `tests/island_death.rs` |
| A first grazer layer, every parameter an assumption (D41, from the merged local line) | Done as a placeholder | `regional/fauna.rs`, `regional/ecology.rs` (`step_with_grazers`), `tests/island_fauna.rs` |
| Water at home: roof rainwater tank and fetching by hand when it is dry (realism R1, R1b, D42) | Done | `regional/household_water.rs`, `fixtures/reference/hydrology/household_water.json`, `crates/mk_engine/tests/island_household_water.rs` (188 m² roof, one 30,000 L tank; a day: 278 L used, 2.5 L of it drunk, books closed; tank dry: a 40-minute walk from the house and back, 30.4 L carried home in the IFRC jerrycans, capped by the founder's load limit) |

## Measured (release build, development machine)

| Quantity | Result | File |
|---|---|---|
| Island physics, one simulated year | 22 s, 213 MB peak | `benchmarks/phase2_physical.md` |
| Human runtime, 5,000 people | 23 us/human-step, 153 MB peak | `benchmarks/humans_population.md` |
| **Combined island, one simulated week** (physics, ecology, estate, 200,000 trees, 2 founders, energy, materials) | 49 s, **307 MB peak** | `benchmarks/island_week.md` |
| Complete island snapshot, one day in | **44 MB** on disk (338 MB before deflate) | `tests/island_snapshot.rs::slow_a_full_island_survives_a_trip_through_a_file` |
| One island step, and what the dashboard publishes after it | On a **50-tree** test island: step 1.2 ms, projection **3.6 ms**, every human's full record **336 us** (two people), canonical digest **800 ms**. The digest is the two 1,152,000-cell grids and the humans' JSON rather than the stems, so it carries over; **the step does not**. This row previously gave 1.2 ms as the island's step and called the digest "650x" it | `serve/sim.rs::slow_what_a_step_and_a_digest_cost` |
| One step of the **real** island (199,997 stems) | **4.3 ms**, so a digest is about **186x** a step, not 650x. A folder per human adds **+732 us (+17%)** for two people; a command an hour adds 251 us; a snapshot save **stalls the simulation thread for 27 s** for 43.5 MB, and loads in 3.7 s. Every one of those leaves the canonical digest identical | `tests/island_phase4_cost.rs::slow_what_phase_4_costs`, `benchmarks/phase4_cost.md` |

| Island with 1,002 / 5,002 people (360 / 120 minute-steps; pre-merge local line) | 594 MB / 1,017 MB peak; 115 / 511 ms per step. **Short-run figures only**: a person's memory settles at about 2-7 MB after the first simulated month (once an unbounded log was fixed; their record is 1.7 MB and flat for at least a year), so the long-run capacity is roughly 1,000 people on 8 GB and 2,000 or more on 16 GB | `benchmarks/island_population.md` (correction section) |
| Snapshot of 5,002 people (pre-merge local line, its own snapshot format) | 923 MB file before compression, 30 s save, 10 s load, 1.7 GB peak (was OOM-killed at 3.6 GB before a streaming fix that `main`'s format, kept by the merge, does not have: it deflates into memory before writing) | `benchmarks/island_population.md` |
| **Regional baseline** (`island_bench`, two founders, 1,000 steps; pre-merge local line, to re-run) | 12.9 simulated days per real minute, 3.2 ms per step, 466 MB peak, snapshot 49 MB (save 1.9 s, load 2.2 s); no speedup from more cores (0.96x) | `benchmarks/2026-10-08-regional-baseline.json`, `benchmarks/README.md` |
| Two founders, one simulated year (pre-merge local line) | about 32 min wall clock, 397 MB peak including the final snapshot; a birth occurred | `benchmarks/island_week.md` |
| **Two founders, five simulated years** (pre-merge local line) | about 164 min wall clock, **321 MB peak, no growth trend** (sampled every minute); 5 people alive at the end (the founders and three children born on the WHO curves); 0 food and 0 water shortfalls | `benchmarks/island_week.md` |

Limits of this evidence: populated runs are short (six hours or less) and add no births, deaths or
growth; the year run has only the founders and its household outcomes were not inspected in
detail; the refinery and town (Phase 4b) are not built. The development machine is shared and
often under heavy memory pressure, so peak memory is the reliable column and wall-clock figures
are pessimistic.

## Verification commands

    cargo fmt --all -- --check
    cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings
    cargo test --workspace --exclude island_ui --no-fail-fast
    cargo test --workspace --exclude island_ui --release --no-fail-fast -- --ignored slow_

    cd services/computer-service && npm ci && npm test
    for f in apps/island/static/*.js; do cp "$f" /tmp/x.mjs && node --check /tmp/x.mjs; done

`--workspace` now includes `island_ui`, which pulls in Bevy: 392 crates and about nine minutes
from cold on four cores. For a run that only needs the island, `--exclude island_ui` skips it,
and that is what CI's fast job does — a formatting mistake should be reported in two minutes
rather than after a Bevy build. `island_ui` has its own CI job, with its own clippy, build and
tests.

`cargo test --workspace` in debug builds a large target directory (tens of GB with debug info and
incremental compilation on). On a machine with a small disk, `CARGO_INCREMENTAL=0` and
`CARGO_PROFILE_DEV_DEBUG=0` keep it to a fraction of that. With Bevy in the tree that matters
more than it did: a debug build of this workspace filled this container's disk once.

The last full-workspace run recorded here was **1,226 passing, 0 failing, 22 ignored, across 88
binaries** (2026-10-08, commit `94b97b1`). Since then CI runs the fast tier on every push: on
2026-10-12 every job (fmt, clippy, fast tests, the desktop application, the computer service,
the web dashboard, the dependency audit) passed on `7324356`, the head merged to `main` as
`05fd6e5`. The week digest was re-pinned on that work after the week's audit passed locally.

Run it with `--no-fail-fast`. Without it cargo stops at the first failing binary, and the run
before this one reported "50 passed" across four binaries — a partial result that reads exactly
like a whole-workspace one.

The **slow tier passes** — `cargo test --workspace --release --no-fail-fast -- --ignored slow_`,
**12 tests, 0 failures**, on `8564846`: a simulated week on the island against the reference
packs, a simulated year of weather against them too, ten thousand years of seismicity, a
full-size island through a file, a day in one step against 1,440 minute steps, the human runtime
to five thousand people, Phase 4's cost and its long-horizon evolution, the share of a human step
that predictive processing takes, the cost of a crowded cell, and what publishing conversations
costs.

The two reference-pack tests are the ones that matter most when reading a diff like this one:
they compare a simulated week and a simulated year against recorded values, so they are what
would catch a change to simulation behaviour that the fast suite cannot see.

`a_new_person_can_be_read_the_moment_they_exist` in `apps/island/tests/serve.rs` **used to fail
between one run in three and every run**, depending on load. It is fixed, and the fix is worth
describing because three attempts before it were not.

The cause was never that test. Every test in that file bootstraps its own island on its own sim
thread, and this container has **four cores**. The dominant cost was not the stepping but the
grids: two 1,152,000-cell grids built on every bootstrap and hashed on every `DIGEST_EVERY`,
which `tree_cap` does not shrink. A dozen of those starves the runtime answering the HTTP polls
the tests make, and a sixty-second deadline goes by.

The fix is `IslandProfile::test_small` — 240 x 192 medium cells, **25x fewer** — which seven other
test files already use. It needs its own seed: `IslandLife` validates the coastline it generates
against the profile's shape rules, and the default scenario's seed makes a small island with
"0 major headlands, need 3". Seed 16 is the first that passes, found by trying 0, 1, 2 ... through
`RegionalPhysicalState::bootstrap`, which runs that check before the expensive spin-up so bad
seeds cost nothing: **17 tries, 1.3 seconds**. Two tests also had `-41.03, 173.56` written into
them, which is land on the default island and sea on this one; they now read the estate's position
from `/api/world` instead of pinning themselves to one geography.

**Measured: five consecutive runs, 19 passed, 0 failed, about 18 seconds each**, against roughly
130 seconds and a one-in-three failure before.

Three things were tried first and are recorded so nobody repeats them. Pacing the dashboards at
`Times(600)` instead of `AsFastAsPossible` thinned the digests and did not fix it. Turning the
digest off in the tests did not fix it either, and left behind an unreachable knob that review
caught. Blaming the test count was wrong: removing the test this branch added left the same
failure. Each of those was a guess that looked right; the profile swap was the first thing that
was measured before it was believed, and it is also the only one that worked.

**The refactor this paragraph used to leave for later is done.** The seven tests in that file
that only *read* an island now share one, built once on a thread of its own and served for the
life of the process; the eleven that create a person, pause the clock or intervene keep an
island each, because the next test to read a shared one would see what they did. That is seven
fewer islands and seven fewer simulation threads.

Measured, median of three: **22.0 s to 20.2 s idle, and 57.4 s to 44.1 s under three times
oversubscription** (eight busy loops on four cores). The gain is where it should be — 23% where
the threads compete, 8% where they do not.

**It is not established that this fixes the flake, and the honest reason is that the flake did
not reproduce.** On the old fixture, under those same eight busy loops, the suite passed 25 of
25 twice. The failure seen on 2026-10-09 was under a Bevy build, which is memory and I/O as well
as CPU, and synthetic load did not stand in for it. So: the cause named above is gone and the
suite is faster and less contended, and whether that was sufficient is still a question. A
failure of this one test alone, with the others passing, remains the thing to re-run before
believing.

`slow_the_human_runtime_stays_small_and_roughly_linear_to_five_thousand_people` used to fail on
a bad draw, and no longer does. It asserts `cost(5000) <= 4 x cost(200)` — a ratio against the
smallest and noisiest sample. Two hundred humans fit in cache and five thousand do not, so
per-head cost genuinely grows and the 4x is the tolerance for that. On a container where the
200-human run came in at 17 us instead of its usual 23-25, the bar dropped to 68.6 us and a
perfectly ordinary 77 us failed it.

**The fix is a median of nine runs per population**, and it corrects something this page used to
say. The earlier text claimed that averaging several runs "is a change to what the test claims,
not a tidy-up, so it is left for whoever decides what the budget should be." That was wrong. A
median changes nothing about what is compared: each run is still the same four steps on the same
population, so `HumanSystem::step`'s fixed per-call cost still lands on every population equally.
It only stops a single unlucky sample from setting the bar. Measured over three consecutive runs
the ratio came out at **1.69, 1.86 and 1.71** against a bar of 4, where single samples had
produced 3.2 and a failure. A warm-up step before the clock starts was a real but partial
improvement on the way here, and is still in place.

Printing every run rather than only the median turned up something a single figure hid: **the
runs climb, monotonically, every time.** A typical 200-human row reads 17, 25, 35, 41, 49, 65,
69, 71, 79. That is a trend, not jitter, and the likeliest reason is that these humans accumulate
state as they live — conversation history, memory, relationships — so a later step genuinely
costs more than an early one. It is why the medians rose when the repeat count went from five to
nine, and it means the absolute microsecond figures here are only comparable at a fixed
`REPEATS`. The ratio is unharmed, because every population is measured over the same history.
Whether that growth is acceptable at a lifetime's scale is a real question about the human
runtime, and nothing here answers it.

One thing not to try: scaling the step count inversely with population so each size does equal
total work. It was tried here and is wrong. `HumanSystem::step` has per-call cost that does not
depend on how many humans it holds, so giving 200 humans 100 steps while 5,000 get 4 amortises
that fixed cost over 25x fewer people — measured, it put the 200-human figure at 84 us against
its usual 17-25 and made the test compare two different things.

CI runs again. Between 2026-10-06 and 2026-10-09 every job completed in 1-4 seconds with no
runner assigned (the signature of an exhausted Actions allowance on a private repository). That
has cleared: the repository is now public, the jobs run, and they passed on 2026-10-12 as above. The nightly slow job runs `--workspace` without `--exclude island_ui`
and without the desktop job's ALSA packages, so if it fails at build time, that is the first
thing to check (`WORK_REMAINING.md`, Housekeeping).

## Memory pressure on a shared machine (observed)

The simulation itself is small (250-550 MB with up to 32 people; 1 GB at 5,000), but on the 16 GB
development machine, which also runs an IDE (`rust-analyzer` alone was 5-5.6 GB) and a Rust compile
(`rustc` up to 4.3 GB), the system's early-OOM killer (`earlyoom`) took out processes of mine three
times in one evening: a compile (leaving a stale binary behind, which briefly produced a misleading
result), and once a 470 MB simulation server mid-run. So "runs smoothly on 8-16 GB" holds for
running the island; compiling it next to an IDE on 8 GB would not be comfortable, and a long run
there should be given a quiet machine. Build with `-j 1` and check the binary's timestamp against the
commit before launching a long run.

## Deaths

- **The founders Gem-D and Gem-K cannot die of natural causes.** Upstream's governance veto
  (`crate::governance::check`, the "Reverence Veto") returns early from the lifecycle's death check
  for protected entities, so a founders-only run can never show an old-age death, however long it
  runs (the 17-year founders run has had none, and never will). Only settlers and the founders'
  descendants can die. Violent death through the harm action is a separate path.
- **A death is now handled on the island** (found 2026-10-09: no one had ever died in any run, and the
  island never called `MaterialLedger::on_death`). Each step the dead are buried inside the audit
  (the body's carbon to detritus, its water to the soil, the estate position removed), the household
  skips them, and they are never re-adopted as newcomers. `tests/island_death.rs` kills a settler
  through the real natural-age path and checks the ledger, the folder's `died` event and a
  snapshot round trip. Runs started before this fix would have left a dead person's carbon in the
  ledger as human carbon forever.

## Known fidelity limits

Every known departure from reality is in `docs/island/DEVIATIONS.md` (D1-D40). The largest open
ones: a quarter of the island's land gets under 460 mm of rain a year where most of New Zealand
gets 600-1600 (the median land cell, 657 mm, is in range; D38, diagnosed 2026-10-14); no sea/land breezes, and the coastal damping of the day-night range is observed rather than carried (D3); storm structure is parametric (D4); river channels have no
in-channel storage (D28); the regional tick audits tidal heat only (D29); production ignores soil
nutrients (D31); every human action but felling and hauling
timber still takes exactly one tick (D9); felled wood never dries (D40); the hydro plant never
wears (D39); the actions with no Compendium row
cost the resting baseline (D22).

### Deep-time persisted state invariants

`DeepTimeEvolution::validate` is used by both current-schema and legacy snapshot restore validation. It rejects non-finite or negative recovery clocks/multipliers, invalid adaptive-radiation values, carrying capacities outside the finite population domain, and malformed append-only extinction/speciation history, including invalid, future or out-of-order timestamps. The per-step preflight validates mutable live state and recovery-clock overflow but deliberately does not rescan or reject append-only history. Direct callers that restore or externally mutate `DeepTimeEvolution` must call full `validate` before stepping; the hot-path preflight alone does not validate history. Regression coverage asserts rejected boundary states leave evolution, species and keyed RNG byte-identical.

## Not done

`WORK_REMAINING.md` is the full list with what each item needs; this section is the summary.

- Phase 3: Task 2's remainder (the catalogue and the mineral sites with placers and ironsand
  exist; left: biotic, animal, salt and water nodes, diamond and gem placers, the new tools and
  recipes, smelting, and serving the sites to the map and the founders' choices),
  Task 9 Step 6 (Gate 3, closed 2026-10-13). Durations: felling and hauling are timed; every other action still
  takes one tick (D9).
- Felled timber dries in the air and, once air-dry in the store, joins the wood stock for building and burning (2026-10-14, `regional/drying.rs`, D40). Splitting, the two-person crosscut and rigging are still untimed (§1c).
- **Phase 4 Task 2b, the deep-time spin-up, is done** (2026-10-14): before the founders
  arrive, `regional/deep_time.rs` runs the plants, grazers and RothC soil monthly for the
  scenario's 1,000 local years on each cell's climatology, cached under
  `<save_root>/spinup/`. Evidence: `tests/island_deep_time.rs` -- equilibrium on the small
  island (every trend under 1% per century), determinism at 1 and 4 threads, the physical state
  untouched, the cache key moving with canon, scenario, seed and settings, cache-then-run equal
  to spin-up-then-run, a damaged cache replaced, and a refusal once humans exist. The full
  island: 1,000 years in 10.8 s on 8 threads (release); plants settle 5.0% below the
  bootstrap's NPP x residence, soil 2.3% lower, grazers 2.0% higher, all under 0.01% per
  century at the end. Weather, rivers and terrain are not stepped (D20).
- The rest of Phase 4 is **done**: world composition, the cadence scheduler, the island snapshot, a folder
  per human, external commands and replay, operator interventions, the headless runner, and the
  dashboard with a world behind it. **The map it lacked is drawn, and it is clickable**:
  `/api/map.png` serves the elevation render `island_preview` already made for the headless
  galleries, `/api/cell/<row>/<col>` answers for one cell, and `/island` shows the picture and
  reads the cell you click. A click names the cell, its coordinates, whether it is land or sea,
  its elevation and whether anything could be built there, and offers it to the intervention
  form — which until now could target **only the estate**, leaving the rest of the island
  unreachable from the page. Verified in Chromium against the real island: clicking the top of
  the picture gives row 941 at 38.2° S and the bottom row 20 at 43.8° S, and an intervention
  aimed at a clicked cell came back "put 100 kg of water into the island's stores, asked for at
  cell (624, 575)".

  **It now zooms, and it draws what is on it.** The `<img>` is a canvas holding the view in
  domain metres, and zooming in improves the picture in place rather than magnifying one render:

  | Zoom | What is actually drawn | Where it comes from |
  | --- | --- | --- |
  | Whole island | elevation, or standing vegetation, at one pixel per 2 km cell | `/api/map.png`, `/api/vegetation.png` |
  | The estate's 4 km patch | stand cover at one pixel per 5 m cell, 400× finer | `/api/patch.png` |
  | Within 807 m of the estate | ~200,000 individual stems, each at its own trunk diameter | `/api/trees?x0..` |
  | Any zoom | the founders at their own metres, structures and the estate at their cells | `/api/world`, `/api/economy` |

  Verified in Chromium against the real island: the whole island at 2,401 km across, the patch
  at 4 km with 3,904 of 186,718 stems drawn, and 40 m across with 100 stems, "which is every one
  of them".

  What it still does not show, and does not pretend to:

  - **Species.** `TreeInstance` carries `PlantKind` — Tree, Shrub or Grass — and nothing else.
    The engine's species system in `organisms/runtime.rs` is not wired into the island's
    vegetation; that is Phase 3 Task 1b, above, and still open. The page's key says so in those
    words rather than colouring three kinds and calling them species.
  - **Crowns.** A stem is a position, a height and a trunk diameter. Each is drawn at its own
    diameter with a floor so a narrow one stays visible, and the key says that is what the dot
    size is.
  - **Individual trees anywhere but the wood.** Beyond `individual_radius_m` — which is 807 m on
    the default scenario, not the scenario's requested 1,000, because the engine shrinks it to
    stay under `tree_cap` — vegetation is stand cover per cell. The viewer draws the circle, and
    the key says an empty box is not bare ground.

  Two things the viewer had to be told about the island rather than guess, both found by
  looking at what it drew: the estate's yard is cleared, so the middle of the wood is a hole
  and "to the trees" aims at a stem rather than at the centre; and inside the circle the stand
  cover is drawn paler because the stems' carbon has been taken out of it and put into the
  trees — the same carbon, counted once.

  The Creator page uses it too (2026-10-14): choosing "somewhere else on the island" shows the
  island's elevation picture, and a click fills the row and column and says what the island
  has there (land and its height, or sea and its depth, refused before it is sent).
- Phase 4b: energy, industry, town, economy. **Hydro is built (Tasks 1-3); the rest is not.**
  The sources the 2026-10-08 entry here could not reach were fetched on 2026-10-12 through the
  Firecrawl connector and are in `fixtures/reference/industry/hydro.json`: ESHA 2004's turbine
  head ranges and best efficiencies, RETScreen 2004's part-load efficiency curves, Tennant 1976's
  environmental flow, Moody's pipe roughness with Swamee-Jain friction, BS 215 conductor
  resistances, AS/NZS 3000's 5% voltage drop and IEC 60038's voltages. Still to do: Task 1's
  petroleum, refinery, gas, staffing, wage and household-demand tables (with Tasks 4-8, which use
  them), the plant's wear and maintenance (Task 6, D39), and Tasks 4-9 (oil and gas, the
  refinery and depot, jobs and trades, money and enterprises, food and timber chains, the town,
  their dashboard pages and the year's acceptance). None of those is started.
- Phase 5, partly. `island-ui` exists, builds on Bevy 0.19 with no system graphics packages
  (9 min 19 s from cold, 392 crates), reads an island remotely or embedded through one code
  path, and **draws it** -- verified by a photographed frame in CI rather than by argument.

  A mouse and a keyboard are answered, and measured: `scripts/interaction-smoke.sh` drives the
  running application with xdotool and compares frames. A held drag moves 39.8% of the pixels,
  a scroll 59.0%, the `e` key 32.5% and clicking the estate row 59.5%. CI runs it and uploads
  the frames.

  On a GPU it is measured on one card (2026-10-15, AMD Radeon RX 470, release build,
  1600×1000, without vsync): 255.6 frames per second on the island view and 508.9 on the
  estate, against 0.6 and 10.8 under lavapipe on the CPU. Other cards and window sizes are
  untested.

  The estate is drawn too, from `EstateLayout` rather than from the model table:
  `/api/world/estate/layout` serves the patch, every building footprint, every room and zone
  and every item at the metres it stands on, and `--view estate` opens on it. The Maer-Ken
  models hang on that geometry rather than standing in for it, so a missing `assets/` costs
  the decoration and not the estate. CI photographs that frame as well as the island's, and
  reads the log for models the asset server could not find -- measured, an empty `assets/`
  takes the frame from 3,457 colours to 2,172 and names thirteen missing files, and only the
  log half of the check fails it.

  Vegetation now includes estate stems within 250 m of the yard as trunks at
  their own height and diameter (up to 3,000, re-read every 30 s). Beyond the
  estate patch, the ground is tinted by standing biomass from `/api/cover.bin`
  and carries deterministic tree marks proportional to that cover, refreshed
  every 30 s.

  Still open from that phase's plan: realistic instanced 3D trees and the
  remaining vegetation detail, the human inspector's full detail sections,
  the foundry panel, the resolution gate and its benchmark. None of those
  outstanding items is blocked or complete. `island_bench` and the
  allocation-bound test came in with
  the merged local line, and the planetary-only pruning is analysed rather than outstanding:
  `docs/island/PRUNING_INVENTORY.md` shows 9 of 35 modules (8.5% of lines, all tooling) are
  unreachable from the apps, with no runtime or memory benefit, and recommends not pruning (an
  owner decision).
- **ReplaySession reliability:** failed steps/hash/state comparisons poison the session; over-budget and backward targets are rejected before mutation. The current state, initial snapshot, target tick, options and replay history are exposed through immutable accessors only, keeping the replay session as their sole writer. Backward-target rejection passed exact-head CI and week/year reference acceptance in PR #80. Read-only state ownership passed exact-head workflow [#41928721548](https://github.com/dylmarriner/Maer-ken-island/actions/runs/41928721548), including fmt, Clippy, fast tests, both week/year reference packs, desktop/backend, dashboard, computer service, scripts and dependency audit; PR #81 merged as `7af8bec18ddbada7ff6f537d73684d0b805dc329`.
- Owner reviews: Gates 1, 2 and 3 closed by the owner on 2026-10-13.
- **Fauna is a first grazer layer only** (`regional/fauna.rs`, deviation D41): one herbivore carbon pool per land cell that eats a capped 5% of the cell's plant production, with every kilogram of carbon it moves accounted for (tested on the real island: about 402,000 t C, stable over a year, plants 0.5% below a no-grazer run). **Every parameter is an assumption, not a sourced value.** There are no predators, fish or birds, no dispersal (a cell emptied of grazers stays empty), nobody hunts them, and they are not in the ledger audit. Hunting and meat (`MaterialLedger::hunt`) remain a tested model nothing uses.
- **Water books and needs model, once people disperse:** in the 26-person stress run (first half simulated year, before the fix below) about a quarter of drink attempts failed from day 80 (about 3,500 water shortfalls by day 274; food shortfalls stayed at zero), because settlers who wandered more than two cells from any stream or lake could not draw liquid water, while the needs model counted them hydrated from rain and soil moisture at their own cell. The ledger now also lets a person dig for water in damp soil (at least 20% of field capacity, an assumption) at their own cell when nothing wet is in reach (`MaterialLedger::gather_soil_water`, booked from the `SoilWater` reservoir), so the books and the needs model agree on what counts as water. Verified on a second 26-person run from a freshly built binary: zero water shortfalls through day 120, where the unfixed run had 826 to 1,297 (`target/longrun/stress3.log`; an earlier "verification" run had used a stale binary and showed nothing, so it was discarded).
- The five-year run was made before meals and drinks were booked where people stand; it has not been repeated on the new bookkeeping, so its end state describes the earlier one. It also predates the merge with `main`.
- Children: they are small, grow on the WHO curves, eat what their own respiration burned, and under five years old stay with their mother. Older children choose their own actions, but not an adult's: under 12 they do not mine, build, craft, code or use email and search, and under 16 they take no part in harm or intimacy (`humans/autonomy.rs` `age_substitute`; the thresholds are round numbers, not sourced); a child whose mother has died is not cared for; schooling and play are not modelled.
- Upstream pull requests for every divergence in `UPSTREAM.md`.


## 2026-11-02 continuation: live People inspector refresh
- The People inspector formerly loaded each person's record only on selection, even while the island clock continued ticking. It now refreshes the selected **live** record every five seconds without a loading skeleton or URL change; hidden tabs and stored-only populations do not poll.
- Added a non-overlapping inspector controller: a new selection aborts a pending refresh, stale responses cannot overwrite a different person, and a transient poll error preserves the last successful record. JSON export continues to represent the exact displayed snapshot. No simulation logic, deterministic replay hashes, ledgers or source packs changed.
- OpenCommander `amd`: **29/29** targeted Node tests passed (three new inspector tests), JS syntax, `cargo fmt --all -- --check`, and `git diff --check` passed. Rust and full CI on the new SHA are pending.
- [ ] Exact-SHA CI; [ ] slow week/year deterministic replay and carbon/water/material ledger acceptance; [ ] sourced ecology/industry and human autonomy milestones. Next: verify CI and run slow tests, then advance a sourced physics/industry slice.


## 2026-11-02 continuation: live People roster independent of stored population

- Verified the canonical dylmarriner/Maer-ken-island remote and PR #68; previous exact-head [CI #41333346433](https://github.com/dylmarriner/Maer-ken-island/actions/runs/41333346433) **passed**.
- Found the live People page eagerly fetched /api/humans (stored Phase-0b population) before choosing /api/world/humans (running island). A stale or inaccessible stored endpoint could blank the **live** roster even though the running island was healthy. Now selects the source first and fetches only the relevant roster; a failed live request is not silently replaced by unrelated stored records.
- Regression tests failed before the change (missing roster-source helper), then **32/32** Node dashboard tests passed including three new source-isolation cases. JS syntax, Cargo formatting and Git diff checks passed on OpenCommander amd. No simulation, ledger, snapshot, seed, source pack or replay digest changed.
- [ ] Exact-new-SHA CI green. [ ] Slow week/year replay hashes and water/carbon/material ledger acceptance. [ ] Sourced ecology/industry, autonomy and open owner decisions.
- Next: confirm CI and run the capacity-safe slow simulation acceptance; then advance a sourced physics/industry milestone.
## Reference library numerical safety — 6 November 2026

`ReferenceItem::central()` computes correctly rounded implicit midpoints for finite ordered ranges without overflow or the double-rounding error caused by halving a rounded endpoint difference. When both endpoints are within half the finite range, it sums before halving to preserve subnormal ties; otherwise it halves both endpoints before addition. Explicit published `typical` values remain authoritative.

Evidence: `crates/mk_engine/tests/reference_packs.rs` covers extreme bounds, equal and adjacent subnormals, a cross-zero half-ulp tie, explicit `typical`, and a wide-exponent-gap case where the previous difference-based calculation returned a result one ULP too low. The exact regression uses `min=3×2^969`, `max=2^1023`, and expects bit pattern `0x7fd0000000000001`. Follow-up commits: `1f1ec455`, `6e1632ec`, `2471472c`, `f07a3d29`. Exact-head workflow #42205227479 on code/test head `f07a3d29` was cancelled after subsequent documentation-only pushes superseded the in-progress run: dashboard, computer service, dependency audit and repository scripts passed, but the fast Rust tests, week reference acceptance, desktop and installed backend were cancelled. No Rust test or week/year pass is claimed for the new algorithm. The current PR head is documentation-only after the code/test commit; a fresh exact-head run is still required. Nightly slow tests are skipped by design.

This is a numerical utility correction only. No reference-pack value, citation, physical parameter, deviation, simulation state, snapshot schema or replay hash changed.


## Fishery zero-catch remainder follow-up — 7 November 2026

PR #119 merged to `main` as `9cc2b15808c57bd5f61d305bca6122e79820c6bc`. Exact-head workflow [#42336338097](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42336338097) passed formatting, Clippy, fast Rust tests, desktop build/tests/rendering/input/frame-cost acceptance, installed backend, dashboard, computer service, repository scripts, dependency audit and week/year reference-pack acceptance; nightly slow tests were skipped by design.

The zero-catch ledger guard rejects positive unharvested interval growth that rounds away when added to current biomass. The regression proves the positive diagnostic, typed failure and stock immutability. No reference packs, snapshot layouts, append-only logs, replay hashes, RNG or IslandLife state changed.

## Fishery MSY diagnostic representability — 7 November 2026

PR #120 merged to `main` as `66bf099f36c567ab344fcc9b268a9a33a656011d`. Exact-head workflow [#42346006514](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42346006514) passed the required Rust, desktop, installed backend, dashboard, computer service, dependency and week/year reference-pack checks; nightly slow tests were skipped by design. It adds typed errors when a mathematically positive maximum sustainable yield or its analytic peak-biomass target rounds to zero in binary64. If the fast product rounds to zero, `msy_t()` compares the exact three-factor significand product with 2^-1075; only a value strictly above half the least subnormal is recovered as one subnormal unit, while an exact tie rounds to even zero. A genuine zero selected growth rate remains valid, and representable subnormal biomass targets remain accepted.

The regressions cover smallest, two-unit and three-unit subnormal capacities, the upper depensation branch, and three double-rounding cases that recover a one-unit subnormal MSY and an exact half-subnormal tie that correctly rounds to zero. All required exact-head checks passed before merge. No reference values, species parameters, snapshot layouts, append-only logs, replay hashes, RNG or IslandLife state changed.

## Fishery material biomass-increment precision — 7 November 2026

PR #121 merged to `main` as `522aba3d860435c92a4938cf5ffba2b427941cd7`. Exact-head workflow [#42351378042](https://github.com/dylmarriner/Maer-ken-island/actions/runs/42351378042) passed the required checks; nightly slow tests were skipped by design. The change rejects materially rounded non-zero biomass increments before stock mutation, in addition to the existing zero-remainder guard. It also caps an overflowing pre-cap intermediate at finite carrying capacity, preserves partial catch at the binary64 capacity ceiling, and uses a stable near-capacity headroom ratio. Regression coverage includes both 3→4 and 5→4 tonne rounding at (2^{53}), finite-(K) overflow, partial catch, and adjacent representable near-capacity values.

No reference packs, snapshot layouts, append-only histories, replay hashes, RNG, material ledger schema or IslandLife state changed by the fishery precision work.

