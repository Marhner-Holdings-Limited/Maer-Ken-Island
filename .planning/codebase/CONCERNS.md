# Codebase Concerns

**Analysis Date:** 2026-12-02

## Tech Debt

**Transitional `mk_civilisation` prototype vs. canonical engine:**
- Issue: `crates/mk_civilisation/` implements a separate 25-parcel settlement grid (`crates/mk_civilisation/src/physical.rs`), synthetic timber/stone pools, and a standalone SQLite command-journal `Store` (`crates/mk_civilisation/src/store.rs`) alongside canonical `IslandLife`, `IslandEconomy`, and `MaterialLedger` in `crates/mk_engine/src/regional/`.
- Why: Built as a closed-alpha gateway/economy prototype prior to the 2026-12-02 owner-approved hybrid civilisation architecture (`docs/agent-world/HYBRID_CIVILISATION.md`).
- Impact: Risk of split-brain state where money, jobs, property, or inventories exist in two ledgers; `mk_civilisation` job settlement only checks employer acceptance rather than physical work (`docs/agent-world/ROADMAP.md`).
- Fix approach: Complete Gate 4 of `docs/agent-world/ROADMAP.md` by reconciling `mk_civilisation` contracts into `IslandEconomy` and `MaterialLedger` with explicit conservation and idempotency checks, removing synthetic resource pools in production.

**Empty-world guard on `agent_construction`:**
- Issue: `IslandLife::build_agent_structure` in `crates/mk_engine/src/regional/agent_construction.rs` rejects any world where `self.scenario.founders_enabled || self.humans.registry.count() != 0`.
- Why: Written for isolated unpopulated agent-world tests before hybrid integration.
- Impact: External agents cannot use this path in the canonical populated island with Gem-D, Gem-K, and native inhabitants (`docs/ISLAND_SYSTEM_STATUS.md`).
- Fix approach: Route all construction through the shared timed action dispatcher in `crates/mk_engine/src/regional/actions.rs` (`Gate 3`) and retire or unify `agent_construction.rs` once Gate 4 economy/property ownership is reconciled.

**Monolithic source files:**
- Issue: Core logic is concentrated in very large files, notably `crates/mk_engine/src/regional/life.rs` (7,209 lines), `crates/mk_core/src/human/schema.rs` (3,954 lines), `crates/mk_engine/src/humans/mod.rs` (3,547 lines), `crates/mk_engine/src/world_integration.rs` (3,187 lines), `apps/island_ui/src/main.rs` (2,689 lines), and `apps/island/src/serve/server.rs` (2,588 lines).
- Why: Rapid feature accretion across Phases 0–5 and hybrid Gates 1–3.
- Impact: High merge-conflict surface across concurrent sessions (currently 67 modified/untracked files in `git status`), slower incremental compilation, and harder code review.
- Fix approach: Split `regional/life.rs` by tick cadence/subsystem (bootstrap, stepping, snapshot/digest, household meals/water) and extract route handlers from `apps/island/src/serve/server.rs`.

**Upstream sync drift (`dylmarriner/Maer-Ken`):**
- Issue: `scripts/upstream_imports.json` pins `mk_core`, `mk_engine`, and `mk_interventions` to upstream `7c05f0d`, while upstream `master` (`3508e61`) has diverged in 10 imported files (`UPSTREAM.md`), and local Phase 0–3 + Gate 2 human/biology changes (`circadian.rs`, `needs`, `neurochemistry`, `reproduction`, `computer_bridge`, `registry`, `step_dialogue`, `surface_current_from_wind`, `EffortFocus::activity`, `step_on_with_decisions`) are not yet upstreamed.
- Why: Island realism fixes and hybrid embodiment hooks were implemented locally first to unblock acceptance gates.
- Impact: Future `scripts/sync_maerken_upstream.py --apply` runs will surface revert conflicts on every local divergence unless upstreamed first.
- Fix approach: Submit upstream PRs to `dylmarriner/Maer-Ken` for pure refactors and biology/behaviour changes per `UPSTREAM.md` and `AGENTS.md` before bumping the `scripts/upstream_imports.json` pin.

**Unresolved realism deviations (`DEVIATIONS.md`):**
- Issue: 37 rows in `docs/island/DEVIATIONS.md` remain `Open`, including D3 (diurnal sea/land breezes and evaporation feedback), D4 (synoptic front interactions), D9 (actions other than felling/panning/hauling still execute in one tick), D25 (SST annual phase lag 0.281 vs. 0.179–0.205), D29 (regional climate/ocean heat and atmospheric water excluded from conservation ledger), D38 (quarter of land under 460 mm/yr rain), D44–D54 (imported human perception, pain, skill curve, memory-driven choice, emotion appraisal, relationship depth, childhood development, injury/illness, thermoregulation, sleep stages, personality drift), and D55 (uncalibrated non-plant/grazer guild densities).
- Why: Sourced reference data or upstream human-model changes are not yet implemented.
- Impact: Long-run multi-generational realism and human behavioural fidelity remain bounded by these documented gaps.
- Fix approach: Address in priority order under the realism programme (`R5`–`R14`) and upstream human-model PRs.

## Known Bugs

**Sea-surface temperature annual phase lag (D25):**
- Symptoms: Island ocean SST peaks at `0.281` of the year after summer solstice (~1 month late compared to ERSSTv5 `0.179–0.205`).
- Trigger: Year-long regional physical coupling run (`crates/mk_engine/tests/regional_physical_coupling.rs`).
- Workaround: Slow radiative restoring (~3 W/m²/K) is retained to keep annual SST amplitude realistic (4.8 K).
- Root cause: Upstream 50 m mixed layer relaxes toward radiative equilibrium without a prognostic marine boundary layer or seasonally varying mixed-layer depth (`docs/island/DEVIATIONS.md`).

**Binary64 floating-point conservation edge cases:**
- Symptoms: Positive mass/water transfers can round away against large reservoirs (`~2^53`) or underflow when converted to cell depth (mm), breaking strict ledger equality.
- Trigger: Repeated additions/subtractions at extreme stock scales in `crates/mk_engine/src/regional/materials.rs` or `crates/mk_engine/src/regional/industry/fishery.rs`.
- Workaround: Explicit preflight checks (`checked_source_debit_result`, batch compensation in `season_stored_logs`, and `from_soil > 0 && removed_mm == 0` rejection in `receive_felled_log`) guard against silent drift.
- Root cause: IEEE-754 `f64` representation limits in cumulative stock fields (`WORK_REMAINING.md`).

## Security Considerations

**Unauthenticated loopback & open-read defaults in `island serve`:**
- Risk: In `apps/island/src/serve/auth.rs`, `ControlAuth::LoopbackOnly` permits all writes without a token when bound to loopback, and `ReadAuth::Open` permits all reads without a token whenever `ISLAND_READ_TOKEN` is unset. No HTTP rate limiting, credential rotation, or account revocation exists on `apps/island/src/serve/server.rs` yet.
- Current mitigation: Binding off-host without `ISLAND_CONTROL_TOKEN` sets `ControlAuth::Disabled` (refusing writes), bearer tokens use `constant_time_eq`, and CORS origins require explicit `--allow-origin` configuration.
- Recommendations: Implement Gate 7/8 security controls (rate limits, abuse controls, credential rotation/revocation, and mandatory auth before public exposure).

**Prototype gateway (`mk_civilisation`) not hardened for public exposure:**
- Risk: `crates/mk_civilisation/src/bin/maer-gateway.rs` and `crates/mk_civilisation/src/store.rs` are documented as a loopback-only trusted local domain API (`docs/agent-world/ROADMAP.md`).
- Current mitigation: Kept local-only; `HYBRID_CIVILISATION.md` gates public deployment on Gates 1–8.
- Recommendations: Do not bind `maer-gateway` to public interfaces until replay bounds, rate limits, and canonical engine integration are complete.

**Opt-in live internet bridge (`services/computer-service/`):**
- Risk: When `COMPUTER_ACTIONS_ENABLED=1`, simulated humans can trigger real web searches and Gmail sends via `services/computer-service/`, introducing non-determinism and external side effects.
- Current mitigation: Disabled by default (`COMPUTER_ACTIONS_ENABLED` must equal `"1"`), excluded from `island run`, `island replay`, and `island inspect`, and `SendEmail` is never retried on timeout (`UPSTREAM.md`).
- Recommendations: Keep disabled in deterministic/public multi-agent deployments and never store operator credentials in replay logs or projections.

**Symlink & oversized replay file attacks:**
- Risk: Malicious or corrupted replay files could cause OOM or follow symlinks outside the save directory.
- Current mitigation: `crates/mk_engine/src/regional/replay.rs` bounds replay file I/O to 64 MiB, rejects symlinks on Unix, creates files with `0600` permissions, and enforces `600,000`-tick default replay horizons (`docs/ISLAND_SYSTEM_STATUS.md`).
- Recommendations: Maintain descriptor-level checks and bounded horizons as external agent command volume grows.

## Performance Bottlenecks

**Full-island snapshot save stalls simulation thread:**
- Problem: Saving a complete island snapshot (two 1,152,000-cell grids, ~200,000 stems, humans, RNG streams) blocks the simulation thread for ~27 s (`43.5 MB` compressed, `338 MB` uncompressed).
- Measurement: `27 s` save stall, `3.7 s` load time (`crates/mk_engine/tests/island_phase4_cost.rs`, `docs/ISLAND_SYSTEM_STATUS.md`).
- Cause: `main`'s snapshot writer deflates into memory before writing rather than streaming (`docs/ISLAND_SYSTEM_STATUS.md`).
- Improvement path: Stream deflate output or snapshot asynchronously off the simulation thread.

**Canonical `state_digest()` cost:**
- Problem: Computing the BLAKE3 world digest is ~186x slower than a simulation step.
- Measurement: `~800 ms` per digest vs. `4.3 ms` per real-island step (199,997 stems) (`apps/island/src/serve/sim.rs`, `docs/ISLAND_SYSTEM_STATUS.md`).
- Cause: Hashes the full 1,152,000-cell grids and serialized human JSON.
- Improvement path: Keep digest frequency bounded (`DIGEST_EVERY`) and use `IslandProfile::test_small` (240x192, 25x fewer cells) in fast integration tests.

**Desktop UI (`island_ui`) CPU rasterisation & triangle count:**
- Problem: Island view renders 285 terrain chunks (~2.3M triangles), which is drawing-bound on CPU software rasterisers (`lavapipe`) and unmeasured on real GPUs.
- Measurement: `0.5–0.6 FPS` (island view) and `8.9–10.8 FPS` (estate view) at 1600x1000 under `Xvfb` + `lavapipe` in CI (`.github/workflows/ci.yml`).
- Cause: High mesh triangle count without LOD/culling tuning and lack of real-GPU CI runner.
- Improvement path: Profile on hardware GPU and add terrain LOD/frustum-culling refinements if needed.

**CI build disk & link-time pressure:**
- Problem: `cargo test --workspace` links 88+ test binaries and `island_ui` pulls 392 Bevy crates (~9 min cold build); debug info + incremental compilation previously exhausted GitHub runner disk (93 MiB remaining on 2026-11-04).
- Measurement: Backend fast suite exceeded 45 min on PR #67; timeout raised to 90 min in `.github/workflows/ci.yml`.
- Cause: Large dependency graph (Bevy) + many `mk_engine` integration test binaries.
- Improvement path: CI enforces `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_BUILD_JOBS=2`, and splits `island_ui` into a separate job.

## Fragile Areas

**Pinned deterministic digests (`WEEK_DIGEST` and `EXPECTED`):**
- Why fragile: `crates/mk_engine/tests/island_life_acceptance.rs` pins `WEEK_DIGEST` (`61ffaa6a...`), which `crates/mk_engine/tests/week_digest_documentation.rs` asserts is identically published in `WORK_REMAINING.md`, `docs/TESTING.md`, `docs/handoff/STATE_OF_THE_ISLAND.md`, and `HANDOFF.md`. `crates/mk_engine/tests/topology_hash_baseline.rs` pins the 10-step planetary hash (`66d0b560...`).
- Common failures: Any change to world state fields, iteration order, or floating-point arithmetic breaks the digest; updating the code without updating all 4 markdown docs fails `week_digest_documentation.rs`.
- Safe modification: Ensure Gate 2/3/4 hybrid fields remain conditional (`embodiments.is_empty()`, `actions.is_empty()`) so native-only islands stay bit-identical, and audit any intentional digest change against all reference-pack assertions.
- Test coverage: Guarded by `reference-acceptance` CI job and `week_digest_documentation.rs`.

**Multi-session dirty working tree:**
- Why fragile: `git status` currently shows 67 modified/untracked files on `agent-civilisation`, including `Cargo.lock`, `apps/island/src/run.rs`, `apps/island/src/serve/{projection,sim}.rs`, `HANDOFF.md`, and `UPSTREAM.md`.
- Common failures: Uncoordinated edits or formatting runs overwriting another session's in-progress work (`AGENTS.md`).
- Safe modification: Inspect `git status` and `git diff` before editing; scope changes narrowly and coordinate in the single canonical workspace.

**Wire schema & client parity:**
- Why fragile: Adding a field to `apps/island/src/serve/projection.rs` without updating `crates/mk_island_api/` silently drops data from frontends.
- Common failures: Frontend/backend field-name mismatches.
- Safe modification: Update `crates/mk_island_api/` first and run `apps/island/tests/schema.rs` and `apps/island/tests/client.rs`.

## Scaling Limits

**Human population memory & step latency:**
- Current capacity: ~2–7 MB RAM per human steady state; ~1,000 people on 8 GB RAM and ~2,000+ on 16 GB RAM (`docs/ISLAND_SYSTEM_STATUS.md`, `benchmarks/island_population.md`).
- Limit: 5,002 people hit 1,017 MB peak RAM and 511 ms/step in short runs; 5,002-person snapshot was 923 MB uncompressed (1.7 GB peak, OOM-killed at 3.6 GB before streaming in the pre-merge line).
- Symptoms at limit: Step latency degrades past real-time and snapshot saves risk OOM.
- Scaling path: Implement streaming snapshots and profile per-human record size (currently ~1.7 MB/person).

**`mk_civilisation::Store` full-log replay:**
- Current capacity: Acceptable for local closed-alpha command counts.
- Limit: Replays the entire SQLite command history on every command (`docs/agent-world/ROADMAP.md`).
- Symptoms at limit: Linearly increasing command latency as journal grows.
- Scaling path: Replace with bounded snapshot + incremental replay (Gate 6) before public-scale operation.

## Dependencies at Risk

**`ruzstd 0.8.3` (`RUSTSEC-2026-0344`):**
- Risk: Denial-of-service decompression bomb advisory ignored in `.cargo/audit.toml`, pulled in transitively by `bevy_image` via `bevy_egui 0.42` (`apps/island_ui`).
- Impact: If `bevy_image/ktx2` or `tonemapping_luts` is ever enabled, vulnerable `ruzstd` decoding becomes reachable.
- Migration plan: CI job `desktop` explicitly fails if `cargo tree -p island_ui --locked -e features -i bevy_image` shows `feature "ktx2"`. Remove the ignore in `.cargo/audit.toml` once `bevy_image`/`bevy_egui` upgrades to `ruzstd >= 0.9.1`.

**Unmaintained Rust crates (`bincode` 1.x, `paste`, `ttf-parser`):**
- Risk: Flagged as unmaintained warnings by `cargo-audit` in CI (`.github/workflows/ci.yml`), though not currently failing the build.
- Impact: `bincode` 1.3 is pinned by legacy binary snapshot compatibility (`FishStock` 28-byte fixture in `HANDOFF.md`); `paste` and `ttf-parser` come through Bevy.
- Migration plan: Retain `bincode` 1.3 only behind compatibility fixtures or migrate snapshot serialization with explicit versioned decoders.

## Missing Critical Features

**Hybrid Civilisation Gates 4–8 (`docs/agent-world/ROADMAP.md`):**
- Problem:
  - **Gate 4 (Shared economy, jobs, property, inventories):** `mk_civilisation` SQLite ledger is still separate from `IslandEconomy` and `MaterialLedger`; no unified native/external trade or employment reconciliation.
  - **Gate 5 (Mixed family lifecycle):** Reciprocal adult consent, conception, gestation, birth, heredity, and estate inheritance across all three adult pairings (native-native, native-external, external-external) are not yet wired end-to-end for external embodiments.
  - **Gate 6 (Deterministic crash/reconnect/replay):** Long-run disconnect/reconnect, crash recovery, and migration hash-equivalence tests across hybrid runs are pending.
  - **Gate 7–8 (Public product & generational validation):** Credential rotation/revocation, rate limiting, abuse controls, MCP/REST/SDK hardening, and multi-generational validation remain unbuilt.
- Current workaround: Gateway remains local-only closed-alpha prototype.
- Blocks: Public launch of the hybrid civilisation.

**Coastal fishery ecological calibration & Phase 4b industry staffing:**
- Problem: `crates/mk_engine/src/regional/industry/fishery.rs` is calibrated generically without sourced marine species stock/CPUE data (`docs/ISLAND_SYSTEM_STATUS.md`); oil/gas/refinery plants run without employed workers (`D58`), and the refinery lacks a reformer for petrol (`D16`).
- Current workaround: Coastal fishery uses conservative `FishStock` parameters in `actions.rs`; diesel depot refills estate tanks directly.
- Blocks: Realistic maritime economy and full industrial labour chains.

## Test Coverage Gaps

**Hybrid Gates 4–8 end-to-end coverage:**
- What's not tested: Unified economy/inventory reconciliation, mixed native/external family reproduction & inheritance, and public-scale gateway rate-limiting/auth rotation.
- Risk: Double-counting assets, broken lineage, or auth bypasses when Gates 4–8 are implemented.
- Priority: High.
- Difficulty to test: Medium–High (requires multi-client + multi-generation simulation harnesses).

**Desktop UI (`island_ui`) on real GPU & interactive feel:**
- What's not tested: Hardware GPU frame pacing, shader behaviour on non-`lavapipe` drivers, and subjective camera/UI responsiveness.
- Risk: GPU-specific rendering regressions or poor frame times on user hardware go undetected in CI.
- Priority: Medium.
- Difficulty to test: High (CI runners lack GPUs).

**Nightly `slow_` reference suite on routine commits:**
- What's not tested: The 12+ `slow_` tests (including 10,000-year seismicity, 5,000-human scaling, full-island file roundtrip, and week/year reference packs) only run on schedule/dispatch or when `reference-acceptance` detects simulation/fixture diffs on a PR.
- Risk: Indirect regressions from dependency or build-profile changes may only be caught nightly.
- Priority: Medium.
- Difficulty to test: Low (already automated, limited by 45–120 min CI runtime cost).

---

*Concerns audit: 2026-12-02*
*Update as issues are fixed or new ones discovered*
