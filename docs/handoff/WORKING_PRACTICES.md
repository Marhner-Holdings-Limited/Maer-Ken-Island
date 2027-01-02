# Working practices

## The realism standard

`docs/island/REALISM.md` is the rule; in short:

- **Every real-world number is sourced** and lives in a reference pack under
  `fixtures/reference/<domain>/`, with its citation and licence. Code reads it from the pack
  (`ReferenceLibrary`, `LabourTable`) or holds a constant that a test compares against the pack
  (for example `tests/hydro_grid.rs::the_plant_and_line_use_the_reference_pack_values`).
- **No invented values, no mocks, stubs or placeholders.** A value nobody could fetch is not
  guessed: the gap is recorded as a deviation and the work waits.
- **Departures from reality are registered** in `docs/island/DEVIATIONS.md`: reality, model,
  expected error, why, owning phase, status (Open / Accepted / Resolved).
  `crates/mk_core/tests/deviation_register.rs` enforces the table's format.
- **Derivations are allowed and said out loud**: for example, a Turgo takes the Pelton's curve
  shape at its own best efficiency, and a cross-cut costs the felling pack's cut time for the same
  section. Each such step is written in the code's doc comment and in the deviation row.
- **When a source is ambiguous, test against a worked example.** The RETScreen Pelton speed
  formula came through PDF extraction in two readings; ESHA's worked example (400 m, 0.42 m³/s,
  about 1,000 rpm) settled it, and a test pins it.

## The audited ledger

Every material movement in `IslandLife` happens inside `IslandLife::audited`, which fails the
step if the ledger's net flows do not equal the change in material carbon, human carbon and
material water. New matter (logs, say) must be counted in `MaterialLedger::stock_of` and booked
with `FluxEntry`s from where it came (logs: `BiomassCarbon → MaterialCarbon`,
`SoilWater → MaterialWater`).

## Digests: when and how to re-pin

The week test (`island_life_acceptance.rs::slow_a_week_on_the_island_matches_the_reference_packs`)
checks the founders' week against the reference packs, **then** compares the final state digest
with `WEEK_DIGEST`. Any change to physics, life or serialized state moves the digest.

1. Run it: `cargo test --release -p mk_engine --test island_life_acceptance -- --ignored --nocapture`.
2. Read every printed audit against the assertions in the current test; do not reuse the
   2026-10-14 measurements above as acceptance thresholds. On exact-head run #41861164760:
   27,597 ledger audits closed (167 hourly water audits), no food or water shortfalls,
   Gem-D body carbon 13.0/13.0 kg and Gem-K 10.4/10.4 kg, eating 44 and 39 min/day
   (inside the test's 0.5-2.0x American Time Use Survey band), drinking 2.49 and 1.72 L/day
   (inside the test's 0.5-1.5x IOM adequate-intake band after food water), and temperate-forest
   NPP 471 g C/m2/yr against the reference range 400-900. The independent year-weather
   reference-pack test passed in the same run. The only failure was the stale week digest pin.
3. Only if every deferred assertion passed and the movement is explained by your change, copy the
   new digest into `WEEK_DIGEST`.

   On the petroleum offtake-cap correction, exact-head run [#41990556526](https://github.com/dylmarriner/Maer-ken-island/actions/runs/41990556526)
   produced `29ed53bd7769eb3025e70135bab8b7ea07718e26e7fca4cbf77ab379d62b7784`. Every week assertion before the final digest comparison passed,
   and the independent year-weather reference-pack test passed. The movement from
   `bc8706aca29525e6bd75d27d94678a56cbd97a717aa4553ac8a15a2a64c7a076` is explained by the corrected finite-cap calculation in
   `regional/industry/petroleum.rs`: it changes the exact floating-point production state.
   This is an intentional behavior change, not a reference-pack or snapshot-format edit.

`topology_hash_baseline.rs` pins the planetary engine. Island work should never move it.

## CI (`.github/workflows/ci.yml`)

- **fmt, clippy, fast tests**: `cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings`,
  then `cargo test --workspace --exclude island_ui`. About 28 minutes; limit 45.
- **island_ui**: Bevy clippy, build, headless render and interaction smoke tests.
- **dependency audit**: `cargo-audit` on `Cargo.lock`, `npm audit` on the computer service.
- **nightly slow tier**: `cargo test --workspace --release -- --ignored slow_`.

The fast tier stays inside its limit because island test files bootstrap once
(`OnceLock`) and restore a copy per test, the serialization crates build at opt-level 2 in
dev (`Cargo.toml`), and the deep-time spin-up is shared: `.cargo/config.toml` sets
`MK_SPINUP_CACHE` to `target/spinup-cache`, so `IslandLife::bootstrap` spins the default island
up once and every later test binary loads it (without it the fast tier took 40 minutes against
24). The cache key covers the canon, scenario, settings, the starting ecology and the spin-up
model's own source, so a stale file is never loaded; deleting the directory is always safe.
Keep all three when adding tests.

## Environment traps (cloud container)

- **ALSA headers are missing**, so anything that builds `island_ui` (or `--all-features`) fails.
  Use `--exclude island_ui` locally.
- **Release artifacts can go stale.** On 2026-10-12, `mk_island_api` kept an old `Person` without
  `height_m` in `target/release` and `island` failed to compile in release only. The fix was
  `cargo clean --release -p mk_island_api`.
- **Do not run two cargo builds at once and then trust the result**, and do not edit sources
  under a running build.
- **Filter test output for failures, not for a summary**: `grep -E "FAILED|panicked"`. A
  `sort | uniq | head` summary hid the run's tail once.
- **The network**: the container's proxy blocks most hosts (403 on CONNECT). WebSearch works, and
  the TinyFish fetcher reads PDFs and pages. Firecrawl worked until its credits ran out.
- **JSON packs**: insert rows textually; a Python `json.dump` round trip reformats a whole pack.

## Git and PRs

- Work on a feature branch; PRs go to `main`. A PR is merged only when CI is green.
- Commit messages end with the co-author and session lines the session's instructions give.
- Every GitHub comment ends with the Claude Code footer.

## Owner decisions on record

| Date | Decision |
|---|---|
| 2026-09-11 | Realignment: wall-clock ticks, real RNG and floating point allowed; no intelligence ceiling for humans (`docs/decisions.md` in the parent project). |
| 2026-10-02 | Phase 4b: hydro by the estate, oil refinery and gas plant, a town of about 200, Gem-D and Gem-K own the enterprises (plan defaults table). |
| 2026-10-12 | D33 accepted as is. The estate gets a felling axe, a crosscut saw and a gold pan. The listed hosts are allowed. Phase 4b Tasks 1-3 to start. |
| 2026-10-12 | Felled wood must fall as a damp log and be moved by machine or piece by piece by hand to storage (built: D40). Merge PR #6 to `main`. |
| 2026-10-13 | Who lives where. The founders' house is the two founders' and the children they have, nobody else's. Estate staff -- maids, kitchen staff, farm hands, the staff manager or supervisor -- each have a separate 2-3 bedroom cottage on the estate. Everyone else lives in the town. Enforced so far: `create_human` refuses every room of the house (`EstateLayout::is_house_space`), the creator is offered only spaces outside it, and `--import-0b` lands outside it. The town was built on 2026-10-23 and the cottages on 2026-12-31 (`tests/island_owner_decisions.rs` checks both on a fresh island). |
| 2026-10-13 | The estate and the country. **Estate staff:** 1 maid, about 2 kitchen staff or butlers, and 1 supervisor with his wife; the supervisor organises the farm workers and all estate staff. **Estate farms:** beef, dairy, sheep and pigs, and market gardens growing feed for the animals and vegetables for people, with enough workers, and the right vehicles and equipment for each; every herd large enough to keep breeding while animals are slaughtered, eaten or sold as meat to others on Maer-Ken. The farms **start small and grow**; the estate's land is about the size of Pukekohe (area to be taken from a cited source), leaving room to expand the business and for leisure. **Pay:** every worker is paid an appropriate wage with the benefits appropriate to their job and workplace. **The town around the estate:** Gem-D and Gem-K own all its homes and businesses -- the doctors and hospital, the banks and the power companies included -- and receive rent and monthly profits; each business pays out **most** of its monthly profit and keeps a reserve. **The founders decide for themselves** whether and when to offer assets for sale to villagers. **A growing country, not built towns:** no new towns are built by the simulation. People have free will: they may quit their jobs, leave, travel the island and live where they choose -- in a stick hut if that is what they can make -- so any new settlement grows from the original one by people's own choices. Build order: the Phase 4b plan's order, with these folded into its tasks. |
| 2026-10-13 | **No Docker:** the backend runs as a binary or systemd unit; frontends run on other devices over HTTP. **Gates 1-3 closed:** the work built on the island, its weather and the estate plan is the approval. **Don't ask for approvals:** pick a sensible default, record it where it can be overturned, carry on. **Everything replicates Earth:** humans function, think, feel, sense, behave, invent and create as people do; every action takes its real time; buildings and resources are really built, gathered and carried (`WORK_REMAINING.md` section 8). |
| 2026-11-28 | **Minimal starting utilities/industry & founder-funded growth:** Power, oil & gas, and refinery facilities start tiny — just big enough for the town to survive, not giant factories — and are renovated, expanded, and upgraded later at the founders' expense as the town grows, matching real life. |
| 2026-11-28 | **Unconditional autonomy & human-operated consequences:** Everybody is free to do whatever they please without anything forcing them to work or have a house (`ActionKind::Work` and `ActionKind::Buy` hardcoded into humans); without food or money people starve and die, and eviction is never triggered automatically by the world—an accountant documents unpaid bills (`DelinquencyNotice`) and a housing manager executes the eviction. |
| 2026-11-28 | **Blank-slate embodied discovery brain (`docs/architecture/EMBODIED_DISCOVERY_BRAIN.md`):** Target human brain design has no pre-baked high-level concepts (`Work`, `Buy`, `Craft`, `Build`, `Mine`, `Code`) or scripted `drive_for` rules—only raw body/sensory primitives (`MotorPrimitive`, `SensoryStream`) and emergent learning from trial-and-error, physiology, and social observation. |
| 2026-12-24 | **Pay has to be processed by somebody:** each company's administration team processes its pay, or its owner or boss until an administrator is hired. For this one duty it narrows the 2026-11-28 rule that nothing forces anybody to work: whoever is responsible takes it up when awake and not eating, drinking, sheltering or resting. External agents still decide for themselves. |
| 2026-12-24 | **No work, no pay; no food, no life:** whoever chooses not to work is not paid, even if they are at work, and without a way to provide food they starve and die. Working stays a choice. Gathering wild food is their own labour and still open to them. |
| 2026-12-24 | **They feel their bodies dying:** people sense starvation, thirst, cold, heat and wounds killing them as real people do, with pain, fear and weakness, and act to stay alive. |
| 2026-12-26 | **This repository only:** work stays in `Marhner-Holdings-Limited/Maer-Ken-Island`. Human behaviour and biology are changed here; nothing goes to or comes from `dylmarriner/Maer-Ken`. This ends the upstream-first rule. |
| 2026-12-31 | **Founders pay the staff:** Gem-D (until 2027-01-01, Gem-D and Gem-K) covers wages their businesses cannot meet, the farm's included, out of their own money or by putting money into the business. |
| 2026-12-31 | **The farm feeds the island:** it must produce enough food for everybody on it to survive. |
| 2026-12-31 | **Where the farm is:** on the founders' own land, which is thousands of acres; the town starts at the edge of it. |
| 2026-12-31 | **Farm staff live on the estate**, in houses Gem-D provides. |
| 2026-12-31 | **There is no current world:** the island is still being built, so nothing has to keep an old layout or an old save working. A new world must still save and restore. |
| 2027-01-01 | **Town homes sell for three years of the middle household's pay** (a default, not yet confirmed by the owner). At the national price nobody could buy, and in one simulated year the founders' wages bill took them from $529,000 each to $193,000 while the town saved $502,000. |
| 2027-01-01 | **Everything is Gem-D's, and they start with $20 million.** Every business and every town home belongs to Gem-D alone. This replaces the 50/50 split of 2026-10-15 and the $529,000 each. Gem-K has no money of their own and lives from Gem-D's purse (a default, not yet confirmed by the owner). |
| 2027-01-01 | **School is free, and Gem-D pays for it** (a default, not yet confirmed by the owner). It charged $14,200 a child a year, and after one simulated year six estate households owed it $8,000 to $36,000 they could not clear. Gem-D already made up the staff's wages. |
| 2027-01-02 | **Gem-D pays the power and water of the estate's cottages** (a default, not yet confirmed by the owner). The homes come with the job and were already rent-free. When the farm planted only the potatoes it needed, its hands were paid for fewer hours, and after one simulated year three families with one wage owed $144 to $276 for power and one was cut off. |
