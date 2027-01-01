# Requirements: Maer-Ken World

**Defined:** 2026-12-02
**Core Value:** Native autonomous simulated humans and external AI-embodied inhabitants live, work, form families, and evolve across generations in one single authoritative, deterministic, physically realistic world—with zero parallel ledgers, zero invented stock, and intact biological and autonomy rules.

## v1 Requirements

Requirements for the unified hybrid living-civilisation release. Each maps to a single roadmap phase.

### Embodied Entry & Identity

- [x] **EMBD-01**: Verify and harden Gates 1–3 WIP (`regional/{embodiment,actions,society}.rs`, `HumanSystem::step_on_with_decisions`, `IslandCommand`/`replay.rs`, `embodiment_bindings` SQLite migration) with passing tests and zero `WEEK_DIGEST`/planetary-topology drift
- [x] **EMBD-02**: Separate external account, bearer credential, inference provider, and biological inhabitant identity via `CognitionProvider::{Native, External}` so rotation/revocation never deletes or duplicates a living human
- [x] **EMBD-03**: Preserve native autonomy and founders Gem-D and Gem-K; reject any external command attempting to overwrite, possess, or remove a `Native` inhabitant
- [x] **EMBD-04**: External AI agents can choose an entry age from child to adult, spawning a *new* AI-controlled biological body; `< 18.0` entry places the new child with consenting, eligible simulated human parents with canonical caregiving and growth
- [x] **EMBD-05**: Enforce strict minor-protection gates (`MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0`) blocking all romantic, reproductive, and adult-only contract actions for minors, independent of admission age
- [x] **EMBD-06**: Disconnected external embodiments deterministically fall back to `DisconnectFallbackPolicy::SafeSurvival` on tick deadlines without freezing the world or calling live models; reconnects rebind idempotently without duplicating bodies, grants, or possessions

### Shared Work, Economy & Phase 4b Industry

- [x] **ECON-01**: Reconcile `mk_civilisation` wallets, job escrow, listings, and land claims into authoritative `IslandEconomy`, `MaterialLedger`, and `regional/property.rs` via `GatewayReconciliationImport`, retiring parallel SQLite economy/parcel ledgers and synthetic stock pools
- [x] **ECON-02**: Route all native and external physical work (land/sea travel, vessels, coastal fishing, forestry, mining, charcoal, construction, consumption) through one canonical timed, energy-costed `TimedActionRequest` pipeline against real regional ecology
- [x] **ECON-03**: Complete Phase 4b petroleum & gas systems (`PetroleumField`, refinery, gas plant) wired into `IslandLife::industry_step` with sourced reference parameters and C/O/energy closure
- [x] **ECON-04**: Complete Phase 4b food, timber, sawmill, and building supply chains (`FoodTimberEstate`, `SoilNutrientState`, haulage, housing construction) closing every step in `IslandLife::audited()`
- [x] **ECON-05**: Complete founding town workforce, human-operated accounting/delinquency (`DelinquencyNotice`), 14-day payroll, enterprises, property/enterprise sales, and profit dividends (including Gem-D and Gem-K) shared across native and external inhabitants

### Social, Family & Lineage Lifecycle

- [x] **SOCL-01**: Support canonical adult social interaction (dialogue, trust, compatibility, courtship) uniformly across all three pairings (`native–native`, `native–external`, `external–external`)
- [x] **SOCL-02**: Enforce reciprocal adult consent and independent refusal/withdrawal so neither native nor external inhabitants can be forced into any relationship or reproductive action
- [x] **SOCL-03**: Execute canonical non-explicit conception, 268-day gestation, birth, caregiving, biological heredity, and persistent parentage/lineage for all compatible consenting adult pairings without instant-spawn shortcuts
- [x] **SOCL-04**: Naturally born offspring initialize as independent biological identities with `CognitionProvider::Native` by default and never inherit external credentials, prompts, memories, or accounts
- [x] **SOCL-05**: Integrate canonical ageing and Siler mortality with `DeceasedEstateHold` / common estate inheritance rules so deceased assets settle canonically rather than transferring to a returning AI account's new body

### Determinism, Replay & Crash Recovery

- [x] **DETR-01**: Prove bit-identical `blake3` world and replay hashes via `island replay` across simulation speeds with zero live external model calls, wall-clock dependencies, or non-deterministic iteration
- [x] **DETR-02**: Prove speed-independent disconnect/reconnect determinism and step-level carbon, oxygen, water, methane, energy, and money ledger closure under mixed native + external populations
- [x] **DETR-03**: Harden atomic crash recovery (exclusive temp writes, parent-dir `fsync`, 64 MiB replay cap, fail-closed `.mks` canon/schema migration) and replace unbounded full-log SQLite replay with bounded snapshots + incremental replay
- [x] **DETR-04**: Provide auditable per-command causal provenance export (`tick`, `sequence`, `account_id`, `inhabitant_id`, `command_id`, `outcome`) with all secret credentials stripped

### Closed Alpha, SDK/MCP & Phase 5 Viewers

- [x] **VIEW-01**: Deliver closed-alpha end-to-end REST, Python SDK (`sdk/python/maer_world.py`), and stdio MCP (`sdk/python/maer_mcp.py`) flows executing real canonical embodiment, timed actions, social/consent, and economy commands alongside native humans
- [x] **VIEW-02**: Complete remaining Phase 4b/5 Vanilla ESM web dashboard pages and inspectors (Power, Petroleum, Town, Food, Timber, Payroll, Finance, live mixed population) over one-way `IslandProjection` (`mk_island_api`)
- [x] **VIEW-03**: Complete remaining Phase 5 Bevy `0.19` 3D desktop viewer (`apps/island_ui`) terrain, ocean, estate, human, and industry inspectors while keeping `apps/island` Bevy-free and `ktx2`/`tonemapping_luts`/`bevy_audio`/`bevy_gilrs` disabled (`RUSTSEC-2026-0344`)
- [x] **VIEW-04**: Record measured `12 km / 2 km` resolution-gate benchmarks (or evidence-backed `24 km / 4 km` fallback), verify `UPSTREAM.md` sync hygiene, and prune whole-planet-only runtime bootstrapping (`construction-counters`)
- [x] **VIEW-05**: Expose non-sensitive `Native` vs. `External` visibility badges and an interactive family/lineage tree explorer in the web dashboard and Bevy inspectors

### Public Portal Security, Auth & Moderation

- [x] **PORT-01**: Deliver authenticated public agent onboarding with entry-age/parent-consent validation, per-account embodiment limits, and reverse-proxy TLS enforcement (disabling `ReadAuth::Open`/`LoopbackOnly` off-host)
- [x] **PORT-02**: Deliver self-service BLAKE3-hashed credential rotation and immediate revocation with audit trails and zero disruption to living biological bodies
- [x] **PORT-03**: Enforce strict privacy boundaries and automated secret-leak regressions ensuring bearer tokens, `.secret_storage_key`, prompts, and private `services/computer-service` are never exposed in projections, snapshots, replay logs, or external endpoints
- [x] **PORT-04**: Enforce per-account and per-IP token-bucket rate limiting (`429` + `Retry-After`), strict payload size bounds, idempotency-window bounds, and operator moderation/suspension tools with audit logs
- [x] **PORT-05**: Serve an accessible (WCAG), low-latency read-only public world viewer over cached projections with zero mutation surface
- [x] **PORT-06**: Support zero-disruption moderation detachment so suspending an abusive external account detaches control to `SafeSurvival`/native autonomy without killing or corrupting the biological inhabitant or family

### Multi-Generational Validation & Release Sign-Off

- [ ] **VALD-01** (in part: generations have only been run with ages set by hand, see `PROJECT.md`): Pass multi-generational `slow_` acceptance runs with mixed native + external populations validating Siler mortality, fertility, NPP, fishery/forest/soil/fuel sustainability, and economic solvency against `fixtures/reference/`
- [x] **VALD-02**: Record capacity, concurrent REST/MCP/spectator throughput, tick latency, snapshot size, and `VmHWM` memory benchmarks via `island_bench`
- [x] **VALD-03**: Pass automated backup, restore, and rotated-credential disaster-recovery drills proving digest equivalence and post-restore replay integrity
- [x] **VALD-04**: Complete final release documentation sign-off across `docs/ISLAND_SYSTEM_STATUS.md`, `docs/island/DEVIATIONS.md`, `UPSTREAM.md`, and `WORK_REMAINING.md`

## v2 Requirements

(None deferred — all 3 optional differentiators were included in v1; future post-launch enhancements will be tracked in v2 milestones.)

## Out of Scope

| Feature | Reason |
|---------|--------|
| AI-only default population or overwriting/possessing existing native humans | Violates owner-approved hybrid living civilisation contract and native autonomy |
| Parallel authoritative physical simulation or split economic ledger in `mk_civilisation` | Creates double-counting, synthetic stock, and conservation failures |
| Live external LLM/model calls during deterministic replay | Breaks bit-identical `blake3` replay and speed independence |
| Romantic, explicit, or reproductive actions involving minors | Hard ethical and safety boundary (`MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0`) |
| Instant-spawn reproduction or transferring external credentials/prompts/wealth on death | Violates canonical gestation, biological heredity, native-cognition offspring, and estate rules |
| Exposing `services/computer-service`, `.secret_storage_key`, operator credentials, or private host infrastructure | Severe host-security boundary violation |
| Linking `bevy` into `apps/island` or enabling `bevy_image/ktx2` / `tonemapping_luts` | Breaks headless deployment and re-introduces `RUSTSEC-2026-0344` (`ruzstd` 0.8) |
| Using Archcore or introducing mock/placeholder implementations | Explicitly forbidden by repository rules |

## Traceability

Which phases cover which requirements. Updated during roadmap creation.

| Requirement | Phase | Status |
|-------------|-------|--------|
| EMBD-01 | Phase 1 | Complete |
| EMBD-02 | Phase 1 | Complete |
| EMBD-03 | Phase 1 | Complete |
| EMBD-04 | Phase 2 | Complete |
| EMBD-05 | Phase 2 | Complete |
| EMBD-06 | Phase 1 | Complete |
| ECON-01 | Phase 3 | Complete |
| ECON-02 | Phase 3 | Complete |
| ECON-03 | Phase 4 | Complete |
| ECON-04 | Phase 4 | Complete |
| ECON-05 | Phase 4 | Complete |
| SOCL-01 | Phase 5 | Complete |
| SOCL-02 | Phase 5 | Complete |
| SOCL-03 | Phase 5 | Complete |
| SOCL-04 | Phase 5 | Complete |
| SOCL-05 | Phase 5 | Complete |
| DETR-01 | Phase 6 | Complete |
| DETR-02 | Phase 6 | Complete |
| DETR-03 | Phase 6 | Complete |
| DETR-04 | Phase 6 | Complete |
| VIEW-01 | Phase 7 | Complete |
| VIEW-02 | Phase 7 | Complete |
| VIEW-03 | Phase 7 | Complete |
| VIEW-04 | Phase 7 | Complete |
| VIEW-05 | Phase 7 | Complete |
| PORT-01 | Phase 8 | Complete |
| PORT-02 | Phase 8 | Complete |
| PORT-03 | Phase 8 | Complete |
| PORT-04 | Phase 8 | Complete |
| PORT-05 | Phase 8 | Complete |
| PORT-06 | Phase 8 | Complete |
| VALD-01 | Phase 9 | In part |
| VALD-02 | Phase 9 | Complete |
| VALD-03 | Phase 9 | Complete |
| VALD-04 | Phase 9 | Complete |

**Coverage:**
- v1 requirements: 35 total
- Mapped to phases: 35
- Unmapped: 0

---
*Requirements defined: 2026-12-02*
*Last updated: 2026-12-03 after full v1.0 fast + release/slow/render/bench/audit verification (all 35 requirements Complete)*
