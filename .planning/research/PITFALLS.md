# Pitfalls Research

**Domain:** Deterministic hybrid-civilisation planetary/island simulation (Rust + Bevy + ESM + Python SDK/MCP)
**Researched:** 2026-12-02
**Confidence:** HIGH

## Critical Pitfalls

### Pitfall 1: Dual-Ledger Drift & Synthetic Stock Creation (`mk_civilisation` vs. `mk_engine::regional`)

**What goes wrong:**
Money, jobs, land parcels, and materials exist in two separate authoritative ledgers: `crates/mk_civilisation` (25-parcel settlement grid in `physical.rs`, synthetic timber/stone pools, and SQLite command-journal `Store` in `store.rs`) and `crates/mk_engine::regional` (`IslandLife`, `IslandEconomy`, `MaterialLedger`, `regional::society`). A worker gets paid in `mk_civilisation` on employer acceptance without physical work or material conservation occurring in `mk_engine`, or an external AI builds/trades against synthetic stock that has no carbon/water backing in `mk_core::flux`.

**Why it happens:**
`mk_civilisation` was built as a standalone closed-alpha gateway prototype before the 2026-12-02 owner-approved hybrid civilisation architecture (`docs/agent-world/HYBRID_CIVILISATION.md`). Its `JobContract` settlement originally checked employer acceptance rather than physical completion, and `IslandLife::build_agent_structure` (`crates/mk_engine/src/regional/agent_construction.rs`) rejects any world with `self.scenario.founders_enabled || self.humans.registry.count() != 0`, tempting developers to route around the populated island rather than reconciling into `regional::society` and `regional::actions`.

**How to avoid:**
- Treat `mk_engine::regional::{economy, materials, society, actions}` as the single authoritative ledger for all money (`Cents` / `MoneyLedger`), materials (`MaterialLedger`), land parcels (`LandParcel`), and timed work (`TimedActionState`).
- Reconcile `mk_civilisation::Store` as an authenticated gateway/idempotency adapter that translates external requests into `IslandCommand`s rather than mutating parallel balances or parcel maps.
- Retire or unify `agent_construction.rs`'s empty-world guard so all construction routes through `TimedActionRequest::ConstructStructure` in `regional/actions.rs`.
- Assert carbon, oxygen, water, methane, and double-entry money ledger closure on every reconciliation test.

**Warning signs:**
- Any test or endpoint that mints timber, stone, fish, or currency without debiting `MaterialLedger`, `BiomassCarbon`/`CrustCarbon`, or `Holder::Bank`.
- `mk_civilisation` tests passing while `IslandLife::state_digest()` or `MaterialLedger` stocks remain unchanged.
- `build_agent_structure` returning empty-world errors during hybrid runs.

**Phase to address:**
Gate 1–3 Verification & Gate 4 Ledger Reconciliation (`mk_civilisation` -> `mk_engine::regional`).

---

### Pitfall 2: Upstream-First Divergences & Breaking `WEEK_DIGEST` or Planetary Topology Hash

**What goes wrong:**
Adding hybrid embodiment, child-to-adult AI entry, or social/family hooks directly into imported `mk_core`/`mk_engine` human or climate code silently shifts `WEEK_DIGEST` (`61ffaa6a…2478a` in `crates/mk_engine/tests/island_life_acceptance.rs`) or the 10-step planetary `topology_hash_baseline` (`66d0b560…` / `e4ece246…73e2`), or creates un-mergeable conflicts against `dylmarriner/Maer-Ken` (pinned at `7c05f0d` in `scripts/upstream_imports.json`).

**Why it happens:**
`mk_engine::humans`, `mk_engine::climate`, and `mk_engine::ocean` are shared between the planetary simulation and the regional island. Even subtle changes—like unconditionally serializing new fields on `HumanBeing`, changing `HumanSystem::step_on` iteration order, or modifying `step_dialogue` pairing—break bit-identical planetary determinism. Furthermore, `week_digest_documentation.rs` asserts that `WEEK_DIGEST` matches across `WORK_REMAINING.md`, `docs/TESTING.md`, `docs/handoff/STATE_OF_THE_ISLAND.md`, and `HANDOFF.md`.

**How to avoid:**
- Keep all Gate 2–5 hybrid state conditional on `embodiments.is_empty()` / `actions.is_empty()` or stored in `regional::*` side-tables/registries so native-only and planetary runs remain bit-identical.
- Follow the `step_on_with_decisions` pattern (`UPSTREAM.md` item 8): extract pure-refactor hooks where `step_on` delegates with `|_, _, _| None`.
- Make any required human biology/behaviour changes upstream-first in `dylmarriner/Maer-Ken` and log every local divergence in `UPSTREAM.md` before touching `scripts/upstream_imports.json`.
- Never re-pin `WEEK_DIGEST` without full audit + reference-pack verification and updating all 4 markdown docs simultaneously.

**Warning signs:**
- `topology_hash_baseline` or `island_life_acceptance` failing after adding fields to `HumanBeing` or `WorldState`.
- `week_digest_documentation` failing due to partial doc updates.
- `scripts/sync_maerken_upstream.py --check` reporting new unlogged diffs in imported directories.

**Phase to address:**
Gates 1–3 Hardening, Gate 5 Family Lifecycle, and Gate 7 Upstream-Sync Hygiene.

---

### Pitfall 3: Child-to-Adult External AI Entry Safety (Overwriting Natives & Minor-Protection Bypasses)

**What goes wrong:**
Implementing the owner-approved requirement for external AI agents to enter at any age from child to adult (`PROJECT.md`) introduces three catastrophic failure modes:
1. Binding an external account to an existing native human (possessing/overwriting Gem-D, Gem-K, or a native child).
2. Relaxing `MINIMUM_EXTERNAL_ADULT_AGE_YEARS` (`18.0` in `crates/mk_engine/src/regional/embodiment.rs`) for admission without separating it from adult-only romance, reproduction, and autonomous legal/economic gates—allowing minor embodiments to trigger `Intimacy`, marriage, or conception.
3. Placing an external AI child into a household without verifying parental eligibility and reciprocal consent from both simulated human parents, or failing when no eligible adult couple exists.

**Why it happens:**
Gate 2 WIP (`embodiment.rs`) currently uses a single constant `MINIMUM_EXTERNAL_ADULT_AGE_YEARS = 18.0` as both the admission age gate and the implicit adult-capability assumption. Meanwhile, `ExternalActionIntent` omits `Intimacy`/`Harm` today, but Gate 5 will add social/family intents across all three adult pairings (`native–native`, `native–external`, `external–external`).

**How to avoid:**
- Enforce an immutable invariant: external AI entry ALWAYS constructs a **new** biological identity (`IslandCreateHuman` / `build_spawned_human`), never rebinding an existing `CognitionProvider::Native` inhabitant.
- Split age constants explicitly: `MINIMUM_EXTERNAL_ENTRY_AGE_YEARS` (child-to-adult admission window) vs. `MINIMUM_ADULT_CONSENT_AGE_YEARS` (`18.0`) enforced on all romantic, reproductive, and adult-contract paths in `regional/embodiment.rs`, `regional/society.rs`, and `humans/reproduction.rs`.
- Require explicit eligibility + reciprocal consent from consenting simulated human parents before placing a child-age external embodiment, with deterministic refusal if no eligible consenting parents exist.
- Route minor embodiments through canonical childhood caregiving, nutrition, and education/development rather than adult-only labour or estate ownership.

**Warning signs:**
- Any `bind_account` or `admit_external_agent` path accepting an existing native `inhabitant_id`.
- A single `age >= 18.0` check removed during child-entry work without adding `is_adult()` guards at `Intimacy`, `Conception`, `EmploymentOffer`, and `LandListing` boundaries.
- Child embodiments executing `SafeSurvival` or `TimedActionRequest` without caregiver/household support.

**Phase to address:**
Gates 1–3 WIP Verification (child-to-adult entry) & Gate 5 Social/Family Lifecycle.

---

### Pitfall 4: Non-Determinism Leaks During External AI Inference, Disconnects, Replay & Snapshot Migration

**What goes wrong:**
External LLM latency, timeouts, wall-clock timestamps, or `HashMap` iteration order leak into `IslandLife` state, causing two runs with the same seed and recorded commands—or a replay after crash recovery—to produce different canonical `state_digest()` hashes. Alternatively, reconnecting an account duplicates bodies, starter grants, or lineage, or `mk_civilisation::Store` replays the entire SQLite log on every command until latency explodes.

**Why it happens:**
External AI agents operate asynchronously over HTTP/MCP/Python SDK with real-world network jitter. If the scheduler waits on network I/O, executes unrecorded fallback decisions, or allows live model calls during `island replay`, determinism breaks. Additionally, `regional::life` snapshots (`.mks`) carry `canon_digest` and schema versions; silent normalization on load masks incompatible state.

**How to avoid:**
- Keep the cognition-provider boundary strictly tick-ordered: external intentions are validated, assigned a deterministic `submitted_tick` and `command_id`, and logged in `replay.rs` before execution.
- During `island replay`, disable all external network/inference hooks; replay consumes only the recorded `IslandCommand` stream and deterministic `DisconnectFallbackPolicy::SafeSurvival` (which uses zero RNG, zero wall-clock, and zero network).
- Use `BTreeMap`/`BTreeSet` (never `HashMap`/`HashSet`) for all state affecting iteration order or serialization.
- Enforce idempotent reconnect (`EmbodimentBinding::recent_command_ids`, `starter_grant_issued`) and `DeceasedEstateHold` so death/reconnect never transfers wealth or duplicates bodies.
- Replace `mk_civilisation::Store`'s full-log replay with bounded `.mks` snapshots + incremental replay, and fail closed on `canon_digest` or schema version mismatches.

**Warning signs:**
- `SafeSurvival` or `QueuedExternalIntention` reading `SystemTime::now()` or thread-local RNG.
- `island replay` differing from live run `state_digest()` when external agents disconnect mid-run.
- Reconnect endpoints issuing a second starter grant or spawning a second human for the same `account_id`.

**Phase to address:**
Gates 1–3 Hardening & Gate 6 Determinism, Crash Recovery & Replay.

---

### Pitfall 5: Public Portal Security & Credential Leakage (`.secret_storage_key`, `computer-service`, Projections)

**What goes wrong:**
Moving from loopback closed alpha to a hardened public portal (Gate 8) exposes:
- `ReadAuth::Open` or `ControlAuth::LoopbackOnly` defaults in `apps/island/src/serve/auth.rs` if bound off-host or behind a reverse proxy that forwards traffic as loopback.
- `.secret_storage_key`, bearer tokens, or operator credentials serialized into `.mks` snapshots, `replay.rs` logs, or `projection.rs` JSON responses.
- `services/computer-service/` (`COMPUTER_ACTIONS_ENABLED=1`) reachable by external AI agents, allowing arbitrary web searches or Gmail sends from untrusted prompts.
- Unbounded HTTP/MCP/SDK request rates or missing credential rotation/revocation exhausting server memory or enabling account takeover.

**Why it happens:**
`apps/island/src/serve/auth.rs` was designed for local operator dashboards (`LoopbackOnly` allows writes without a token on loopback; `ReadAuth::Open` allows reads when `ISLAND_READ_TOKEN` is unset). `crates/mk_civilisation/src/bin/maer-gateway.rs` is explicitly documented as loopback-only with no rate limiting, rotation, or revocation yet.

**How to avoid:**
- Never enable `COMPUTER_ACTIONS_ENABLED=1` in public or deterministic multi-agent deployments, and keep `WebSearch`/`SendEmail` permanently excluded from `ExternalActionIntent`.
- Require explicit `ISLAND_CONTROL_TOKEN` / `ISLAND_READ_TOKEN` (and per-agent hashed credentials with rotation/revocation) whenever serving non-loopback or behind a proxy; never trust `X-Forwarded-For` for `LoopbackOnly` bypasses.
- Audit all `Serialize` structs in `regional::embodiment`, `mk_island_api`, `replay.rs`, and `projection.rs` to guarantee zero secrets, tokens, or private prompts are persisted or projected.
- Enforce strict per-account rate limits, payload size bounds (matching `replay.rs`'s 64 MiB cap and `MAX_IDENTIFIER_LEN = 128`), and read-only public projection DTOs before Gate 8 launch.

**Warning signs:**
- `island serve` starting on `0.0.0.0` or behind nginx/Caddy with `ControlAuth::LoopbackOnly` or `ReadAuth::Open`.
- Any test or projection exposing `account_id` credentials, `.secret_storage_key` paths, or `computer_bridge` endpoints to external clients.
- Missing negative auth/rate-limit/revocation tests in `apps/island/tests/`.

**Phase to address:**
Gate 7 Closed Alpha & Gate 8 Hardened Public Portal.

---

### Pitfall 6: Disk/RAM OOM on CI/Builds & Bevy Feature Regressions (`RUSTSEC-2026-0344`)

**What goes wrong:**
1. Running `cargo test --workspace` without `--exclude island_ui` or debug-stripping env vars compiles 392 Bevy crates and 88+ test binaries, exhausting runner disk (previously down to 93 MiB) or hitting the 45–90 minute CI timeout.
2. Enabling `ktx2`, `tonemapping_luts`, `bevy_audio`, or `bevy_gilrs` on `apps/island_ui` (or pulling Bevy into `apps/island`) activates `ruzstd 0.8.3` (`RUSTSEC-2026-0344` DoS decompression bomb), failing the `desktop` security audit.
3. Full-island snapshots (`338 MB` uncompressed, `43.5 MB` deflated) stall the simulation thread for `~27 s` during in-memory deflation, and 5,000+ human populations hit `1.7–3.6 GB` peak RAM / OOM.

**Why it happens:**
Bevy's dependency graph is massive, `main`'s snapshot writer deflates the entire 1,152,000-cell grid payload in memory before writing, and `state_digest()` hashes all cells and human JSON (`~800 ms` vs. `4.3 ms` per simulation step).

**How to avoid:**
- Always run routine local/CI checks with `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` and `--exclude island_ui`, reserving `island_ui` for its dedicated job.
- Enforce the CI guard `cargo tree -p island_ui --locked -e features -i bevy_image` (no `ktx2`, `tonemapping_luts`) and never add `bevy` to `apps/island/Cargo.toml`.
- Use `IslandProfile::test_small` (`240×192`, 25x fewer cells) for all functional/integration tests, reserving full `960×1,200` grids for `slow_` gate tests.
- Implement streaming deflate / off-thread snapshotting and keep `DIGEST_EVERY` bounded before scaling population past ~1,000 humans.

**Warning signs:**
- `apps/island/Cargo.toml` or `mk_interventions/Cargo.toml` gaining a `bevy` dependency.
- `cargo audit` failing on `ruzstd` or `island_ui` feature tree showing `ktx2`.
- Integration tests timing out because they instantiate full-scale `IslandProfile` instead of `test_small`, or calling `state_digest()` every tick.

**Phase to address:**
Gates 1–3 Verification, Gate 7 Phase 5 Deliverables & Benchmarks, and Gate 9 Capacity/Performance Validation.

---

### Pitfall 7: Binary64 Conservation Edge Cases & Unwired Phase 4b Industry Chains

**What goes wrong:**
Cumulative stock additions/subtractions in `MaterialLedger` or `FishStock` round away to zero or underflow when transferring small amounts against large reservoirs (`~2^53`), silently breaking carbon/water conservation. Meanwhile, Phase 4b industry modules (coastal fishery, oil & gas, refinery, gas plant) can appear complete in unit tests while remaining unstaffed (`D58`: running without employed workers) or missing key product chains (`D16`: refinery lacking petrol reformer).

**Why it happens:**
IEEE-754 `f64` loses unit-level precision at `2^53`, and `from_soil > 0 && removed_mm == 0` can occur when converting mass to grid cell depth. Separately, standalone Phase 4b modules were built incrementally with conservative constants before Gate 4 employment/payroll wiring.

**How to avoid:**
- Preserve and extend `checked_source_debit_result`, batch compensation (`season_stored_logs`), and exact remainder subtraction (`FishStock::fish` subtracting catch from growth before adding to biomass) across all new Phase 4b resource chains.
- Wire every Phase 4b facility (hydro, oil/gas field, refinery, gas plant, sawmill, farm, fishery) to `TimedActionState` and `regional::society` worker shifts/payroll before claiming Gate 4 / Phase 4b completion.

**Warning signs:**
- Stock/mass transfers returning `Ok(())` when `delta > 0` produced zero reservoir change.
- Industrial plants producing output with `0` assigned workers or `0` energy/fuel debits.

**Phase to address:**
Gate 4 Economy/Industry Integration & Gate 9 Multi-Generational Realism.

---

### Pitfall 8: Concurrent Multi-Session Collisions on Monolithic Files & Wire Schema Drift

**What goes wrong:**
Editing monolithic files (`regional/life.rs` at 7,209 lines, `apps/island/src/serve/server.rs` at 2,588 lines, `mk_core/src/human/schema.rs` at 3,954 lines) while 65+ files are already modified on `agent-civilisation` causes destructive merge conflicts or overwrites another session's uncommitted work. Separately, adding fields to `apps/island/src/serve/projection.rs` without updating `crates/mk_island_api/` silently drops data from the web dashboard and Bevy UI.

**Why it happens:**
Rapid parallel development across Phases 0–5 and Hybrid Gates 1–3 concentrated orchestration and HTTP routing in a few huge files, and `projection.rs` / `mk_island_api` must stay manually synchronized.

**How to avoid:**
- Always run `git status` and `git diff` before editing; coordinate changes in the single canonical workspace and never create separate worktrees/folders without owner approval (`AGENTS.md`).
- Extract focused submodules when extending `life.rs` or `server.rs` rather than appending to monoliths.
- Update `crates/mk_island_api/` first whenever changing projection payloads, and run `apps/island/tests/schema.rs` and `apps/island/tests/client.rs` immediately.

**Warning signs:**
- Unexplained `git diff` hunks in `HANDOFF.md`, `UPSTREAM.md`, `apps/island/src/run.rs`, or `Cargo.lock`.
- Web dashboard or `island_ui` silently rendering `null`/default values for newly added backend fields.

**Phase to address:**
All Phases (especially Gates 1–3 WIP reconciliation and Gate 7 Phase 5 UI/API work).

---

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|----------|-------------------|----------------|-----------------|
| Keeping `mk_civilisation::Store` full-log SQLite replay | Simple transaction model for local alpha | Linear latency growth per command; OOM/timeout at scale | Closed alpha only; must replace with bounded snapshot + incremental replay in Gate 6 |
| Bypassing `TimedActionState` with 1-tick instant actions (`D9`) | Faster prototyping of new jobs | Breaks realism standard, energy/MET accounting, and labour balance | Never in production; only while scaffolding unit tests |
| Skipping `crates/mk_island_api` updates when hacking `projection.rs` | Quick UI debug iteration | Silent field drops in `mk_island_client` and Bevy `island_ui` | Never; schema/client tests must stay green |
| Leaving `agent_construction.rs` empty-world guard in place | Keeps legacy isolated agent tests passing | Blocks external AI construction in populated hybrid island | Only until Gate 4 unifies construction through `actions.rs` |
| Appending new systems directly into `regional/life.rs` (7.2k LOC) | Avoids module plumbing | High merge-conflict surface across sessions; slow incremental builds | Never; extract cohesive submodules under `regional/` |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|-------------|----------------|------------------|
| `dylmarriner/Maer-Ken` upstream | Editing `mk_core`/`mk_engine` human/climate behavior locally without logging or upstreaming | Keep pure-refactor hooks (`step_on_with_decisions`), log in `UPSTREAM.md`, upstream PR before bumping `scripts/upstream_imports.json` |
| `services/computer-service` | Enabling `COMPUTER_ACTIONS_ENABLED=1` in shared/public runs or retrying `SendEmail` on timeout | Keep disabled by default (`!= "1"`), exclude from `island run`/`replay`/`inspect`, never retry `SendEmail` on timeout |
| `apps/island` <-> `apps/island_ui` | Importing `bevy` into `apps/island` or enabling `ktx2` in `island_ui` | Communicate strictly via `mk_island_api` / `mk_island_client` HTTP/JSON projections; keep `ktx2` disabled |
| Python SDK / MCP (`sdk/python/`) | Sending raw `ActionKind` strings or expecting synchronous LLM-speed ticks | Submit structured `ExternalActionIntent` with `command_id` + `submitted_tick`; handle `SafeSurvival` fallback on timeout |
| `IslandLife` <-> `HumanSystem` | Calling `HumanSystem::step_on` with `auto_sync = true` at 60 s cadence | Keep `auto_sync = false` on island (avoids 1,440 full-population disk rewrites/day); use `sync_store_shard` |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|------|----------|------------|----------------|
| In-memory full-island snapshot deflation | `~27 s` simulation thread stall on save (`43.5 MB` compressed / `338 MB` raw) | Stream deflate output or snapshot off the simulation thread | Any live multi-client session with periodic autosaves |
| Calling `state_digest()` on hot path | `~800 ms` per digest vs. `4.3 ms` per step (186x slower) | Bound `DIGEST_EVERY` in `sim.rs`; use `IslandProfile::test_small` in fast tests | Real-time interactive serving or high-speed simulation |
| Unbounded human population growth | `2–7 MB` RAM per human; `511 ms/step` and `1.7–3.6 GB` peak RAM at 5,002 people | Profile per-human record size, shard store syncs, use streaming snapshots | >1,000 humans on 8 GB RAM or >2,000 on 16 GB RAM |
| `mk_civilisation::Store` full SQLite replay | Command latency climbs linearly with total historical commands | Snapshot + bounded incremental replay tail (Gate 6) | Long-running multi-agent alpha/public worlds |
| CPU software rasterisation (`lavapipe`) on 2.3M terrain triangles | `0.5–0.6 FPS` island view in headless CI | Keep `island_ui` decoupled from `island` server; profile GPU LOD/culling | Interactive desktop use on low-end GPUs |

## Security Mistakes

| Mistake | Risk | Prevention |
|---------|------|------------|
| Binding `island serve` off-host with `ISLAND_READ_TOKEN` unset or `LoopbackOnly` behind a proxy | Unauthenticated world reads or spoofed localhost writes | Require `ISLAND_CONTROL_TOKEN` + `ISLAND_READ_TOKEN` + per-agent hashed tokens; never trust unverified proxy headers for loopback bypass |
| Persisting bearer tokens, account secrets, or `.secret_storage_key` in `.mks` or `replay.rs` | Credential exposure via shared snapshots, replay logs, or public projections | Exclude all secrets from `IslandLife`, `EmbodimentBinding`, `replay.rs`, and `mk_island_api`; use `0600` file permissions |
| Exposing `maer-gateway` (`mk_civilisation`) directly to the public internet | No rate limiting, no credential rotation/revocation, DoS via full-log replay | Keep loopback-only until Gate 8 rate limits, rotation/revocation, and bounded replay are verified |
| Allowing symlinks or unbounded replay files in save directory | Arbitrary file read/overwrite or OOM DoS | Maintain `replay.rs` 64 MiB cap, Unix symlink rejection, and `600,000`-tick default replay horizon |
| Allowing minor external embodiments to access adult `Intimacy` or `Conception` intents | Severe ethical/safety violation of minor-protection contract | Enforce `age >= 18.0` (`MINIMUM_ADULT_CONSENT_AGE_YEARS`) independently of `MINIMUM_EXTERNAL_ENTRY_AGE_YEARS` at every romance/reproduction/contract gate |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---------|-------------|-----------------|
| Silent refusal on child-entry or adult romance | External AI agents or spectators cannot tell why an admission, romance, or job action failed | Return structured, deterministic refusal reasons (e.g., `NoEligibleConsentingParents`, `MinorProtectionGate`, `ReciprocalConsentDeclined`) |
| Conflating native autonomy with external control in viewer | Spectators or owners cannot distinguish native humans (Gem-D, Gem-K, offspring) from AI-embodied inhabitants | Surface `CognitionProvider` badge (`Native` vs. `External (Disconnected/SafeSurvival)`) in read-only projections and UI inspectors |
| Freezing a body when an external client disconnects | Body starves/dies of thirst due to network hiccup, or blocks world ticks | Run deterministic `DisconnectFallbackPolicy::SafeSurvival` immediately on missing intention without stalling the scheduler |
| Resetting or overwriting native founders on alpha launch | Loses Gem-D, Gem-K, and canonical estate progression | Preserve founding scenario by default; never silently convert or remove native inhabitants |

## "Looks Done But Isn't" Checklist

- [ ] **Gates 1–3 WIP:** `embodiment.rs`, `actions.rs`, and `society.rs` compile — verify `apps/island/src/serve/{projection,sim}.rs`, `mk_civilisation::Store`, and `sdk/python` are wired end-to-end with passing integration tests, not just unit tests.
- [ ] **Child-to-adult external AI entry:** Age parameter accepted at admission — verify it creates a *new* body (never overwrites a native human), requires consenting eligible simulated human parents, and blocks all romance/reproduction/adult-contract paths while `< 18.0`.
- [ ] **Gate 4 Economy Reconciliation:** `mk_civilisation` endpoints return 200 OK — verify zero parallel balances or synthetic timber/stone pools remain and `MaterialLedger` + `MoneyLedger` close every step.
- [ ] **Phase 4b Industry:** Refinery/oil/gas/fishery modules exist — verify workers are employed/paid via `regional::society` (`D58`), fuel/electricity/carbon/methane close, and `WEEK_DIGEST` / reference packs remain valid.
- [ ] **Gate 5 Mixed Family Lifecycle:** Native–external marriage/birth works in unit tests — verify all 3 pairings (`native–native`, `native–external`, `external–external`), refusal, gestation, birth, heredity, native-cognition offspring, and `DeceasedEstateHold` inheritance.
- [ ] **Gate 6 Determinism & Replay:** Live run succeeds — verify `island replay` produces identical `state_digest()` *with external inference disabled* and after simulated disconnect/crash/snapshot restore.
- [ ] **Gate 8 Public Portal:** Auth tokens work on localhost — verify non-loopback bind refuses unauthenticated writes/reads, rate limits trigger, credential rotation/revocation invalidates old tokens immediately, and `computer-service` is unreachable.

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---------|---------------|----------------|
| Accidental `WEEK_DIGEST` or planetary hash drift | MEDIUM | Run `git diff` on `mk_engine/{humans,climate,ocean}` to isolate unconditional state changes; move hybrid state into `regional::*` or gate behind `embodiments.is_empty()` |
| Dual-ledger balance/stock divergence | HIGH | Freeze `mk_civilisation` writes; audit `MoneyLedger` + `MaterialLedger` against `mk_civilisation::Store` journal; migrate authoritative state into `IslandLife` and replay from clean snapshot |
| Dirty multi-session merge conflict in `life.rs` / `server.rs` | MEDIUM | Inspect `git status` and `git diff` without resetting; extract new feature into a dedicated submodule and merge hunks carefully |
| Snapshot `.mks` schema or `canon_digest` mismatch | LOW | Reject load (fail closed); re-run from last compatible snapshot + append-only `replay.rs` log, or write explicit versioned migration test |
| CI disk/OOM or `RUSTSEC-2026-0344` failure | LOW | Check `cargo tree -p island_ui -e features -i bevy_image` for `ktx2`; restore `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0` and `--exclude island_ui` |

## Pitfall-to-Phase Mapping

| Pitfall | Prevention Phase | Verification |
|---------|------------------|--------------|
| Dual-ledger drift (`mk_civilisation` vs. `mk_engine`) | Gate 4 Ledger Reconciliation | `MaterialLedger` + `MoneyLedger` closure assertions; zero synthetic stock pools |
| Upstream divergence & `WEEK_DIGEST` / planetary hash drift | Gates 1–3, Gate 5, Gate 7 | `topology_hash_baseline`, `island_life_acceptance`, `week_digest_documentation`, `sync_maerken_upstream.py --check` |
| Child-to-adult entry safety & minor protection | Gates 1–3 + Gate 5 | Negative tests: native overwrite rejected, `< 18` romance/reproduction rejected, unconsented placement rejected |
| Non-determinism, disconnect & replay divergence | Gate 6 Determinism & Replay | `island replay` hash equivalence with live inference off + disconnect/crash/snapshot restore tests |
| Public portal auth, rate limits & secret leaks | Gate 7 Alpha & Gate 8 Portal | Auth/rotation/revocation/rate-limit negative tests; projection & replay secret-scrubbing audit |
| CI disk/OOM & Bevy `ruzstd` (`RUSTSEC-2026-0344`) | Gate 7 Phase 5 & Gate 9 | `cargo audit`, `cargo tree` `ktx2` check, streaming snapshot + `slow_` capacity benchmarks |
| Binary64 conservation & Phase 4b staffing | Gate 4 & Gate 9 | Precision boundary tests (`2^53`), multi-generational conservation & labour-chain closure tests |

## Sources

- `.planning/PROJECT.md` (Active requirements, Out of Scope, Constraints — `2026-12-02`)
- `.planning/codebase/CONCERNS.md` (Tech debt, known bugs, security, performance bottlenecks, fragile areas, `RUSTSEC-2026-0344`)
- `UPSTREAM.md` (Pinned `7c05f0d`, `scripts/upstream_imports.json`, Phase 0–5 & Gate 2 divergences)
- `HANDOFF.md` (Gates 1–3 progress, `WEEK_DIGEST`, `topology_hash_baseline`, CI disk/timeout constraints)
- `docs/agent-world/HYBRID_CIVILISATION.md` & `docs/agent-world/ROADMAP.md` (Owner-approved hybrid architecture & Gates 1–9)
- `docs/IMPLEMENTATION_READY_ROADMAP.md` (Source authority, realism standard, regional constraints)
- `crates/mk_engine/src/regional/{embodiment.rs, actions.rs, society.rs}` & `apps/island/src/serve/auth.rs` (Verified code symbols, constants, and auth modes)

---
*Pitfalls research for: Maer-Ken World (hybrid-civilisation subsequent milestone)*
*Researched: 2026-12-02*
