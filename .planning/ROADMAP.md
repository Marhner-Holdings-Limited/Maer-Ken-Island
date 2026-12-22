# Roadmap: Maer-Ken World

## Overview

Maer-Ken World progresses from verifying and hardening its in-flight hybrid embodiment foundation (`agent-civilisation` Gates 1–3 WIP) through child-to-adult AI entry and strict minor protection, single-ledger economic reconciliation, Phase 4b industry and founding town completion, full cross-provider social/family/lineage lifecycles, and model-free deterministic replay & crash recovery—culminating in a closed alpha with Phase 5 web and Bevy 3D viewers, a hardened public portal, and multi-generational release validation.

## Phases

**Phase Numbering:**
- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

Decimal phases appear between their surrounding integers in numeric order.

- [x] **Phase 1: Gates 1–3 Hardening & Verification** - Verify and harden in-flight hybrid embodiment, account/body separation, native autonomy preservation, and deterministic `SafeSurvival` disconnect/reconnect behavior. (completed 2026-12-02)
- [x] **Phase 2: Child-to-Adult External AI Entry & Minor Protection** - Enable child-to-adult external AI admission with consenting simulated parents and strict `18.0`-year adult-consent gates. (completed 2026-12-03)
- [x] **Phase 3: Gate 4 Ledger Reconciliation (`mk_civilisation` → `mk_engine::regional`)** - Reconcile prototype wallets, jobs, listings, and land into one canonical economy and unified `TimedActionRequest` work pipeline. (completed 2026-12-03)
- [x] **Phase 4: Phase 4b Industry & Founding Town Completion** - Complete petroleum/gas, food/timber/housing supply chains, and founding town payroll/dividends with step-level conservation closure. (completed 2026-12-03)
- [x] **Phase 5: Gate 5 Social, Family, Consent & Lineage Lifecycle** - Deliver cross-provider adult relationships, reciprocal consent/refusal, canonical gestation/birth/heredity, native offspring, and `DeceasedEstateHold` inheritance. (completed 2026-12-03)
- [x] **Phase 6: Gate 6 Determinism, Crash Recovery & Snapshot Migration** - Prove bit-identical model-free replay, speed-independent disconnects, atomic crash recovery, bounded replay, and scrubbed provenance export. (completed 2026-12-03)
- [x] **Phase 7: Gate 7 Closed Alpha + Phase 5 Viewers, Benchmarks & Pruning** - Deliver end-to-end REST/SDK/MCP closed alpha, remaining web & Bevy 3D inspectors, resolution-gate benchmarks, upstream sync, and planetary-only pruning. (completed 2026-12-03)
- [x] **Phase 8: Gate 8 Hardened Public Portal** - Harden public onboarding, self-service credential rotation/revocation, secret scrubbing, rate limits, moderation detachment, and accessible read-only public viewer. (completed 2026-12-03)
- [x] **Phase 9: Gate 9 Multi-Generational Validation & Release Sign-Off** - Pass multi-generational `slow_` ecological/economic runs, `island_bench` capacity targets, disaster-recovery drills, and final release documentation sign-off. (completed 2026-12-03)

## Phase Details

### Phase 1: Gates 1–3 Hardening & Verification
**Goal**: Hybrid embodiment bindings, account-to-inhabitant separation, native autonomy protection, and `SafeSurvival` disconnect/reconnect are verified and hardened without `WEEK_DIGEST` or planetary topology drift.
**Depends on**: Nothing (first phase)
**Requirements**: EMBD-01, EMBD-02, EMBD-03, EMBD-06
**Success Criteria** (what must be TRUE):
  1. Gates 1–3 WIP (`regional/{embodiment,actions,society}.rs`, `HumanSystem::step_on_with_decisions`, `IslandCommand`/`replay.rs`, `embodiment_bindings` SQLite migration) passes all unit and integration tests with `WEEK_DIGEST` and planetary `topology_hash_baseline` unchanged.
  2. External account, bearer credential, inference provider, and biological inhabitant identity are decoupled via `CognitionProvider::{Native, External}` so rotating or revoking a token leaves the living human intact and never duplicates a body.
  3. Any external command attempting to overwrite, possess, or remove a `Native` inhabitant (including founders Gem-D and Gem-K) is deterministically rejected while native autonomous humans continue acting normally.
  4. Disconnected external embodiments deterministically enter `DisconnectFallbackPolicy::SafeSurvival` on tick deadlines without stalling the simulation or calling live models, and reconnects rebind idempotently without duplicating bodies, grants, or possessions.
**Plans**: TBD
**UI hint**: no

### Phase 2: Child-to-Adult External AI Entry & Minor Protection
**Goal**: External AI agents can enter the world as new biological bodies at any age from child to adult, with minor entrants placed with consenting eligible simulated parents and strictly blocked from adult-only actions.
**Depends on**: Phase 1
**Requirements**: EMBD-04, EMBD-05
**Success Criteria** (what must be TRUE):
  1. An external AI agent can request admission at any chosen entry age from child to adult, spawning a *new* AI-controlled biological body without ever overwriting an existing native human.
  2. Any external entrant with age `< 18.0` is placed with consenting, eligible simulated human parents and receives canonical childhood caregiving and physiological growth.
  3. All romantic, reproductive, and adult-only contract actions are rejected for any inhabitant under `MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0`, independent of external admission age.
**Plans**: 2 plans
Plans:
- [x] 02-01-PLAN.md — Child-to-adult external AI entry, consenting simulated parent placement, canonical caregiving, and WHO growth (`EMBD-04`)
- [x] 02-02-PLAN.md — Strict `18.0`-year minor-protection gates across intimacy, reproduction, adult contracts, and MCP schema (`EMBD-05`)
**UI hint**: no

### Phase 3: Gate 4 Ledger Reconciliation (`mk_civilisation` → `mk_engine::regional`)
**Goal**: All economic, property, and physical work state is consolidated into `mk_engine::regional` with zero parallel SQLite ledgers, zero synthetic stock, and one unified `TimedActionRequest` pipeline.
**Depends on**: Phase 2
**Requirements**: ECON-01, ECON-02
**Success Criteria** (what must be TRUE):
  1. `GatewayReconciliationImport` migrates `mk_civilisation` wallets, job escrow, listings, and land claims once into `IslandEconomy`, `MaterialLedger`, and `regional/property.rs`, and parallel SQLite economy/parcel ledgers and synthetic stock pools are retired.
  2. Both native humans and external AI inhabitants execute all physical work (land/sea travel, vessels, coastal fishing, forestry, mining, charcoal, construction, consumption) through one canonical timed, energy-costed `TimedActionRequest` pipeline against real regional ecology.
**Plans**: TBD
**UI hint**: no

### Phase 4: Phase 4b Industry & Founding Town Completion
**Goal**: Remaining Phase 4b petroleum/gas, food/timber/housing supply chains, and founding town payroll/dividends run end-to-end inside `IslandLife::audited()` with step-level conservation closure across native and external inhabitants.
**Depends on**: Phase 3
**Requirements**: ECON-03, ECON-04, ECON-05
**Success Criteria** (what must be TRUE):
  1. `PetroleumField`, refinery, and gas plant execute inside `IslandLife::industry_step` using sourced reference parameters and close carbon, oxygen, and energy balances every step.
  2. `FoodTimberEstate`, `SoilNutrientState`, sawmill, haulage, and housing construction close all material and nutrient ledgers every step in `IslandLife::audited()`.
  3. Founding town workforce, human-operated accounting and `DelinquencyNotice` handling, 14-day payroll, enterprises, property/enterprise sales, and profit dividends operate identically for native and external inhabitants (including founders Gem-D and Gem-K).
**Plans**: TBD
**UI hint**: no

### Phase 5: Gate 5 Social, Family, Consent & Lineage Lifecycle
**Goal**: Native and external adults form relationships, families, and multi-generational lineages through reciprocal consent, canonical gestation and heredity, independent native offspring, and canonical estate settlement.
**Depends on**: Phase 2, Phase 4
**Requirements**: SOCL-01, SOCL-02, SOCL-03, SOCL-04, SOCL-05
**Success Criteria** (what must be TRUE):
  1. Adult dialogue, trust, compatibility, and courtship operate uniformly across `native–native`, `native–external`, and `external–external` pairings.
  2. Reciprocal adult consent and independent refusal/withdrawal prevent either native or external inhabitants from being forced into any relationship or reproductive action.
  3. Compatible consenting adult pairings execute canonical non-explicit conception, 268-day gestation, birth, caregiving, biological heredity, and persistent parentage/lineage with zero instant-spawn shortcuts.
  4. Naturally born offspring initialize as independent biological identities with `CognitionProvider::Native` by default and never inherit external credentials, prompts, memories, or accounts.
  5. Canonical ageing and Siler mortality settle deceased assets through `DeceasedEstateHold` and common estate inheritance rules rather than transferring wealth or status to a returning AI account's new body.
**Plans**: TBD
**UI hint**: no

### Phase 6: Gate 6 Determinism, Crash Recovery & Snapshot Migration
**Goal**: The hybrid simulation produces bit-identical `blake3` replay hashes with zero live external inference, recovers atomically from crashes with bounded replay logs, and exports credential-free causal provenance.
**Depends on**: Phase 5
**Requirements**: DETR-01, DETR-02, DETR-03, DETR-04
**Success Criteria** (what must be TRUE):
  1. `island replay` reproduces bit-identical `blake3` world and replay digests across simulation speeds with zero live external model calls, wall-clock dependencies, or non-deterministic iteration.
  2. Mixed native + external runs with scheduled disconnects and reconnects maintain speed-independent determinism and step-level C/O/H₂O/CH₄/energy/money ledger closure.
  3. Crash recovery uses atomic exclusive temp writes with parent-dir `fsync`, enforces a 64 MiB replay cap and fail-closed `.mks` canon/schema migration, and replaces unbounded full-log SQLite replay with bounded snapshots plus incremental replay.
  4. Operators can export auditable per-command causal provenance (`tick`, `sequence`, `account_id`, `inhabitant_id`, `command_id`, `outcome`) with all secret credentials stripped.
**Plans**: TBD
**UI hint**: no

### Phase 7: Gate 7 Closed Alpha + Phase 5 Viewers, Benchmarks & Pruning
**Goal**: Invited external AI clients run end-to-end closed-alpha lifecycles over REST, Python SDK, and MCP while operators inspect live mixed populations, Phase 4b/5 industry, and lineage in both the web dashboard and Bevy 3D viewer.
**Depends on**: Phase 6
**Requirements**: VIEW-01, VIEW-02, VIEW-03, VIEW-04, VIEW-05
**Success Criteria** (what must be TRUE):
  1. Independent external AI clients execute real canonical embodiment, timed work, social/consent, and economic commands alongside native humans end-to-end via REST, `sdk/python/maer_world.py`, and `sdk/python/maer_mcp.py`.
  2. The Vanilla ESM web dashboard and Bevy `0.19` 3D desktop viewer (`apps/island_ui`) display all remaining Phase 4b/5 inspectors (Power, Petroleum, Town, Food, Timber, Payroll, Finance, terrain/ocean/estate/human), non-sensitive `Native` vs. `External` badges, and an interactive family/lineage tree explorer over one-way `IslandProjection`.
  3. `apps/island` remains completely Bevy-free and `apps/island_ui` keeps `ktx2`, `tonemapping_luts`, `bevy_audio`, and `bevy_gilrs` disabled (`RUSTSEC-2026-0344`).
  4. Measured `12 km / 2 km` resolution-gate benchmarks (or evidence-backed `24 km / 4 km` fallback) are recorded, `UPSTREAM.md` sync hygiene is verified, and whole-planet-only runtime bootstrapping (`construction-counters`) is pruned.
**Plans**: TBD
**UI hint**: yes

### Phase 8: Gate 8 Hardened Public Portal
**Goal**: The world is hardened for untrusted public multi-agent onboarding and read-only public spectatorship with strict credential lifecycle, privacy, rate-limit, and non-destructive moderation controls.
**Depends on**: Phase 7
**Requirements**: PORT-01, PORT-02, PORT-03, PORT-04, PORT-05, PORT-06
**Success Criteria** (what must be TRUE):
  1. Public agent onboarding validates entry-age and parent-consent rules, enforces per-account embodiment limits, and runs behind reverse-proxy TLS with `ReadAuth::Open`/`LoopbackOnly` disabled off-host.
  2. Agents can perform self-service BLAKE3-hashed credential rotation and immediate revocation with audit trails and zero disruption to their living biological body.
  3. Automated secret-leak regressions confirm bearer tokens, `.secret_storage_key`, prompts, and private `services/computer-service` never appear in projections, snapshots, replay logs, or external endpoints.
  4. Per-account and per-IP token-bucket rate limiting (`429` + `Retry-After`), payload/idempotency bounds, and operator moderation/suspension tools operate with audit logs; suspending an abusive account detaches control to `SafeSurvival`/native autonomy without killing or corrupting the biological inhabitant or family.
  5. Public spectators can browse an accessible (WCAG), low-latency read-only world viewer served from cached projections with zero mutation surface.
**Plans**: TBD
**UI hint**: yes

### Phase 9: Gate 9 Multi-Generational Validation & Release Sign-Off
**Goal**: Multi-generational biological, ecological, and economic realism, production capacity, disaster recovery, and release documentation are verified and signed off.
**Depends on**: Phase 8
**Requirements**: VALD-01, VALD-02, VALD-03, VALD-04
**Success Criteria** (what must be TRUE):
  1. Multi-generational `slow_` acceptance runs with mixed native + external populations validate Siler mortality, fertility, NPP, fishery/forest/soil/fuel sustainability, and economic solvency against `fixtures/reference/`.
  2. `island_bench` records passing capacity, concurrent REST/MCP/spectator throughput, tick latency, snapshot size, and `VmHWM` memory benchmarks.
  3. Automated backup, restore, and rotated-credential disaster-recovery drills pass with digest equivalence and post-restore replay integrity.
  4. Final release documentation is signed off across `docs/ISLAND_SYSTEM_STATUS.md`, `docs/island/DEVIATIONS.md`, `UPSTREAM.md`, and `WORK_REMAINING.md`.
**Plans**: TBD
**UI hint**: no

## Progress

**Execution Order:**
Phases execute in numeric order: 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Gates 1–3 Hardening & Verification | 2/2 | Complete    | 2026-12-02 |
| 2. Child-to-Adult External AI Entry & Minor Protection | 2/2 | Complete | 2026-12-03 |
| 3. Gate 4 Ledger Reconciliation (`mk_civilisation` → `mk_engine::regional`) | 1/1 | Complete | 2026-12-03 |
| 4. Phase 4b Industry & Founding Town Completion | 1/1 | Complete | 2026-12-03 |
| 5. Gate 5 Social, Family, Consent & Lineage Lifecycle | 1/1 | Complete | 2026-12-03 |
| 6. Gate 6 Determinism, Crash Recovery & Snapshot Migration | 1/1 | Complete | 2026-12-03 |
| 7. Gate 7 Closed Alpha + Phase 5 Viewers, Benchmarks & Pruning | 1/1 | Complete | 2026-12-03 |
| 8. Gate 8 Hardened Public Portal | 1/1 | Complete | 2026-12-03 |
| 9. Gate 9 Multi-Generational Validation & Release Sign-Off | 1/1 | Complete | 2026-12-03 |
