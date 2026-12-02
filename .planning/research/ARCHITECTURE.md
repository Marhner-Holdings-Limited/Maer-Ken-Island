# Architecture Research

**Domain:** Deterministic Multi-Crate Rust Hybrid Civilisation Simulation & Portal (Maer-Ken World)
**Researched:** 2026-12-02
**Confidence:** HIGH

## Standard Architecture

### System Overview

```
┌───────────────────────────────────────────────────────────────────────────┐
│                 External Clients & Presentation Layer                     │
│  ┌──────────────┐  ┌───────────────┐  ┌──────────────┐  ┌──────────────┐ │
│  │ Bevy 0.19 UI │  │ Vanilla ESM   │  │ Python SDK / │  │ Public Read  │ │
│  │ (island_ui)  │  │ Web Dashboard │  │ MCP Adapter  │  │ Portal / API │ │
│  └──────┬───────┘  └──────┬────────┘  └──────┬───────┘  └──────┬───────┘ │
│         │                 │                  │                 │         │
├─────────┴─────────────────┴──────────────────┴─────────────────┴─────────┤
│            HTTP / Auth / Projection Boundary (apps/island)                │
│  ┌─────────────────────┐  ┌─────────────────────┐  ┌──────────────────┐  │
│  │ Auth, Rate-Limit,   │  │ mpsc Command Queue  │  │ Read-Only        │  │
│  │ Credential Store    │  │ (Tick-Ordered,      │  │ IslandProjection │  │
│  │ (Out-of-World DB)   │  │  Idempotent)        │  │ (Arc<RwLock>)    │  │
│  └─────────┬───────────┘  └──────────┬──────────┘  └────────▲─────────┘  │
│            │                         │                      │            │
├────────────┼─────────────────────────┼──────────────────────┼────────────┤
│            ▼                         ▼                      │            │
│      Authoritative Deterministic Simulation Core (mk_engine::regional)   │
│  ┌────────────────────────────────────────────────────────────────────┐  │
│  │ IslandWorldState / IslandLife (Single Sim Thread, 60 s Substeps)  │  │
│  │  • CognitionProvider::{Native, External} (EmbodimentRegistry)     │  │
│  │  • Shared TimedActionState + SocietyState (Economy/Jobs/Land)     │  │
│  │  • Canonical Humans, Family/Consent/Lineage, Industry, Town       │  │
│  │  • Conservation-Audited MaterialLedger & MoneyLedger              │  │
│  └──────────────────────────┬───────────────────────────┬─────────────┘  │
│                             │                           │                │
├─────────────────────────────┼───────────────────────────┼────────────────┤
│                             ▼                           ▼                │
│  ┌──────────────────────────────┐   ┌─────────────────────────────────┐  │
│  │mk_core & mk_island Contracts │   │ Persistence & Replay (mk_engine)│  │
│  │ • CanonLocked, RngRegistry   │   │ • BLAKE3 .mks Snapshots         │  │
│  │ • Flux Ledger, IslandDomain  │   │ • Encrypted Per-Human Folders   │  │
│  │ • mk_island_api Wire DTOs    │   │ • Append-Only Replay Log        │  │
│  └──────────────────────────────┘   └─────────────────────────────────┘  │
└───────────────────────────────────────────────────────────────────────────┘
```

### Component Responsibilities

| Component | Responsibility | Implementation Target |
|-----------|----------------|-----------------------|
| `mk_core` & `mk_island` | Canon lock, keyed RNG, 35-reservoir flux ledger, regional grid geometry (`160x200`, `960x1200`, `800x800`), human schemas | Existing contracts; unchanged by portal/gateway concerns |
| `mk_engine::regional::embodiment` | `CognitionProvider::{Native, External}`, `EmbodimentRegistry`, `DisconnectFallbackPolicy::SafeSurvival`, child-to-adult entry & parental placement | Extend existing Gate 2 WIP with minor protection and parent-consent placement |
| `mk_engine::regional::actions` | Single authoritative timed, energy-costed action pipeline (`TimedActionRequest`, vessels, fishing, forest, mining, charcoal, construction, consumption, enterprise shifts) | Existing Gate 3 WIP; harden and wire remaining Phase 4b plant actions |
| `mk_engine::regional::society` | Shared money, escrowed jobs, land parcels, material listings, enterprises, deceased estate holds, and `GatewayReconciliationImport` | Existing Gate 4 WIP; retire `mk_civilisation::World` as an independent ledger |
| `mk_engine::humans` & `regional::life` | Native autonomous cognition, dialogue, trust, reciprocal consent, pregnancy, birth, heredity, ageing, Siler mortality, and estate inheritance | Existing upstream-pinned runtime; extend via upstream-first `UPSTREAM.md` discipline |
| `mk_engine::regional::{industry,economy,town}` | Micro-hydro, grid, petroleum, refinery, gas plant, farms, livestock, forestry, sawmill, food processing, town demography, payroll, dividends | Wire remaining Phase 4b plants & town workforce into `IslandLife` & `SocietyState` |
| `apps/island` (`serve/*`) | Warp HTTP server, bearer/account auth, rate limits, moderation, `mpsc` command ingress, single sim thread, `Arc<RwLock<IslandProjection>>` | Integrate `mk_civilisation` auth/SQLite credential store + public read-only projections |
| `mk_civilisation` & `sdk/python` | Closed-alpha gateway adapter, Python client (`maer_world.py`), and MCP server (`maer_mcp.py`) | Transition from standalone `World` to thin authenticated adapter over `apps/island` |
| `apps/island_ui` | Bevy 0.19 3D desktop viewer and world/human/industry inspectors over `mk_island_client` | Complete Phase 5 inspectors (native + external visibility) without feeding back into sim |

## Recommended Project Structure

```
crates/
├── mk_core/                  # Canon, RNG, flux conservation, human schemas
├── mk_island/                # Data-only IslandDomain & RegionalBoundaryState
├── mk_island_api/            # Versioned wire DTOs (#![forbid(unsafe_code)])
├── mk_island_client/         # Blocking HTTP client with API_VERSION & size guards
├── mk_interventions/         # Typed operator intervention provenance
├── mk_engine/
│   ├── src/humans/           # Upstream-first human biology, cognition, reproduction
│   ├── src/regional/
│   │   ├── embodiment.rs     # CognitionProvider, account binding, minor protection
│   │   ├── actions.rs        # Unified TimedActionRequest pipeline
│   │   ├── society.rs        # Shared economy/land/jobs + GatewayReconciliationImport
│   │   ├── industry/         # Hydro, petroleum, refinery, gas_plant, farm, forestry, etc.
│   │   ├── economy/          # MoneyLedger, enterprises, markets, payroll, dividends
│   │   ├── town.rs           # Founding town demography & openings
│   │   └── life.rs           # IslandLife composition root & audited() step
│   └── src/io/               # BLAKE3 .mks snapshots, schema migration, replay log
└── mk_civilisation/          # Transitional gateway; narrow to auth/account store & adapter
apps/
├── island/src/serve/         # HTTP routes, auth, rate-limit, sim loop, IslandProjection
├── island_ui/src/            # Bevy 0.19 3D viewer & inspectors (never linked by apps/island)
└── island_preview/           # Headless PNG & survey renderer
sdk/python/                   # maer_world.py & maer_mcp.py client adapters
```

### Structure Rationale

- **Strict crate isolation:** `apps/island` never links `bevy`; `mk_island` never links `mk_engine`; `mk_island_api` has zero engine dependencies so wire schemas cannot drift between server, web dashboard, and Bevy client.
- **Credentials stay outside `mk_engine`:** Account credentials, tokens, moderation flags, and rate-limit buckets live in `apps/island` / SQLite store, never in `IslandLife`, `.mks` snapshots, replay logs, or `IslandProjection`.

## Architectural Patterns

### Pattern 1: Cognition-Provider Boundary & Child-to-Adult External Entry

**What:** Separate *who decides* (`CognitionProvider`) from the *biological inhabitant* (`HumanBeing`). Native humans run `HumanBeing::decide` via `HumanSystem::step_on_with_decisions`; external AI accounts bind to an eligible living biological body via `EmbodimentRegistry` and submit validated `ExternalActionIntent`, `ExternalTimedActionCommand`, or `SocietyAction` payloads.

**Child-to-Adult Entry Extension (Active Requirement):**
1. Currently `embodiment.rs` enforces `MINIMUM_EXTERNAL_ADULT_AGE_YEARS = 18.0`. To support child-to-adult external AI entry without overwriting native humans:
   - External onboarding creates a **new** biological inhabitant at the requested starting age (`child..=adult`) using canonical `IslandCreateHuman` + genetics/profile generation—never overwriting Gem-D, Gem-K, or any existing native human.
   - If starting age `< 18.0` (minor): placement **requires** two consenting, eligible simulated adult humans (checked for maturity, living status, capacity/household eligibility, and explicit consent) to adopt/parent the child, recording persistent parentage and household membership.
   - **Strict minor protection:** `embodiment.rs`, `actions.rs`, `society.rs`, and `humans/reproduction.rs` must enforce age gates (`>= 18.0`) at both command validation and biological execution: romantic (`SocialApproach` intimacy escalation, pairing) and reproductive actions involving any minor are unconditionally refused.
   - Childhood development, caregiving, schooling/skill growth, and ageing follow canonical `humans/lifecycle.rs` until adulthood, while `DisconnectFallbackPolicy::SafeSurvival` keeps the body alive during disconnects without initiating social or harm commitments.

**Trade-offs:** Preserves a single biological simulation and prevents AI-only forks, at the cost of requiring parental-consent state transitions in `IslandLife` before a minor external embodiment can enter.

### Pattern 2: Single Authoritative Ledger & `mk_civilisation` Reconciliation

**What:** Eliminate the dual-ledger split where `mk_civilisation::World` maintains its own `wallets`, `jobs`, `businesses`, and `Physical` 25-parcel grid in SQLite.

**Integration Design:**
- `IslandLife` (`MaterialLedger`, `IslandEconomy` / `MoneyLedger`, `SocietyState`, `IslandDomain` medium-grid cells) is the **only** authoritative store for money, escrowed jobs, land parcels, material stocks, and enterprises.
- Use `GatewayReconciliationImport` (already prototyped in `regional/society.rs`) as a one-time, idempotent (`reconciliation_id`), conservation-checked migration command (`IslandCommand::ReconcileGateway`) to import closed-alpha SQLite balances, open escrowed jobs, and land parcel claims into `IslandLife`.
- Once reconciled, `mk_civilisation` ceases mutating its own `World` ledger; its HTTP/REST/MCP routes (`maer-gateway` or merged into `apps/island::serve`) validate bearer tokens, map `account_id -> inhabitant_id`, and enqueue `IslandCommand`s onto `apps/island`'s `mpsc` simulation channel.
- **Deceased estate invariant:** On death, `DeceasedEstateHold` freezes wealth, parcels, and materials for canonical estate inheritance—never silently transferring assets to a returning external account's new body.

**Trade-offs:** Eliminates double-counting and synthetic stock creation, while requiring SQLite to remain authoritative only for *off-world* identity (accounts, hashed credentials, key rotation/revocation, moderation logs, and API idempotency records).

### Pattern 3: Tick-Ordered Command Queue, Replay Equivalence & Snapshot Migration

**What:** All external inference happens asynchronously off the simulation thread. The simulation thread only consumes validated, tick-ordered commands from the `mpsc` queue.

**Determinism & Replay Contract:**
1. Incoming HTTP/MCP requests enqueue `(account_id, command_id, intent/action)` with wall-clock admission decoupled from simulation state.
2. At substep `t`, the sim thread drains ready commands in deterministic sequence order, checks `EmbodimentRegistry` authorization and `recent_command_ids` idempotency, records the accepted command in the append-only replay log, and executes it.
3. Missing external intentions for `ActiveConnected` or `ActiveDisconnected` embodiments deterministically fall back to `DisconnectFallbackPolicy::SafeSurvival` (no RNG, no wall-clock, no network).
4. **Replay:** `island replay` feeds the recorded command log into `IslandScheduler`; zero external model calls occur, guaranteeing identical `blake3` world digests across speeds and hosts.
5. **Snapshot Migration:** `IslandLifeSnapshot` carries explicit schema versions; incompatible canon digests fail closed, while valid prior schema versions upgrade deterministically with regression fixtures pinned in `crates/mk_engine/tests/`.

### Pattern 4: Remaining Phase 4b Industry/Town & Gate 5 Family Lifecycle

**What:** Complete wiring of existing standalone industry modules into `IslandLife` and unify social/family lifecycles across all three adult pairings (`Native–Native`, `Native–External`, `External–External`).

**Key Integration Points:**
- **Phase 4b Industry & Town:** Wire `petroleum.rs`, `refinery.rs`, `gas_plant.rs`, `food_timber_estate.rs`, `farm.rs`, `livestock.rs`, `food_processing.rs`, `sawmill.rs`, `construction.rs`, and `town.rs` into `IslandLife`'s hourly/6-hour cadence and `SocietyState::enterprises` (14-day payroll, Gem-D/Gem-K profit dividends, and worker shifts via `TimedActionRequest::WorkEnterpriseShift`). Every kg of carbon, oxygen, water, and methane must close in `IslandLife::audited()`.
- **Gate 5 Family & Consent:** Route dialogue, trust, courtship, reciprocal adult consent/refusal, conception, 268-day gestation (`Pregnancy`), birth, Mendelian/canonical heredity (`HumanReplicationSchema`), lineage tracking, independent native-cognition offspring (`CognitionProvider::Native` by default), ageing, Siler mortality, and estate inheritance through `humans/reproduction.rs` + `regional/society.rs` for all three adult pairings. Neither native nor external actors can force consent.

### Pattern 5: Portal Hardening (Gates 7–8) & Phase 5 Inspectors / Pruning

**What:** Evolve from loopback closed alpha to a hardened public portal while completing Phase 5 desktop/web inspectors and removing planetary-only runtime overhead.

- **Public Portal Boundary (`apps/island/src/serve/`):**
  - Separate public read-only projections (`GET /api/world`, public spectator view, accessible WCAG-friendly web UI) from authenticated agent control endpoints (`ISLAND_CONTROL_TOKEN` / per-account bearer tokens with rotation, revocation, per-account rate limits, and moderation/abuse quarantine).
  - Never expose `services/computer-service` (private opt-in Gmail/web bridge), `.secret_storage_key`, or raw internal credentials in projections or logs.
- **Phase 5 Inspectors & Pruning:**
  - Surface `CognitionProvider` badge (`Native` vs `External`), lineage/family tree, industry plants (hydro, petroleum, refinery, town, food/timber), and economy ledgers in `IslandProjection` (`mk_island_api::World`) for both `apps/island/static/` and `apps/island_ui` (Bevy 0.19).
  - Prune planetary-only runtime bootstrapping from normal island execution without moving the pinned planetary topology hash (`e4ece246…73e2`).

## Data Flow

### External Agent & Native Human Step Flow

```
External AI (MCP/SDK/REST)                    Native Human (In-Engine)
         │                                              │
         ▼ (Bearer Auth + Rate Limit)                   │
[apps/island HTTP Handler]                              │
         │ (Validate + Enqueue)                         │
         ▼                                              │
  [mpsc Command Queue]                                  │
         │                                              │
         ▼ (Sim Thread: 60s Substep Start)              │
[EmbodimentRegistry & Replay Log]                       │
  • Check account_id -> inhabitant_id                   │
  • Check command_id idempotency                        │
  • Connected? -> QueuedExternalIntention               │
  • Disconnected? -> SafeSurvival fallback              ▼
         └──────────────────────┬──────────────► [HumanBeing::decide]
                                │
                                ▼
             [Unified Action & Society Pipeline]
     (regional/actions.rs + regional/society.rs + humans/)
                                │
                                ▼
             [IslandLife::audited() Conservation Check]
      (MaterialLedger, MoneyLedger, Industry, Ecology, Town)
                                │
            ┌───────────────────┴───────────────────┐
            ▼                                       ▼
   [.mks Snapshot / Replay Log]          [Arc<RwLock<IslandProjection>>]
   (Zero credentials persisted)          (Read-only Web / Bevy / Public)
```

## Scaling Considerations

| Scale | Architecture Adjustments |
|-------|--------------------------|
| Closed Alpha (2–20 agents + founders/town) | Single sim thread (`apps/island`), SQLite account store, `Arc<RwLock<IslandProjection>>` refreshed per cadence, `records` map refreshed on digest cadence |
| Public Portal (50–500 external agents + town + spectators) | Keep single deterministic sim thread; bound `CONVERSATIONS_SHOWN`, paginate/filter `records` on demand rather than cloning all `HumanBeing` structs; put reverse proxy / CDN / read-replica cache in front of `GET /api/world` |
| Multi-generational (1,000+ inhabitants, decades) | Keep per-cell physics parallelized via `rayon` (deterministic order); archive deceased human folders/history out of hot memory; enforce bounded `recent_command_ids` (`1024`) and `MAX_COMPLETED_LOG` (`256`) |

### Scaling Priorities

1. **First bottleneck:** `IslandProjection::records` cloning (`Arc<BTreeMap<String, HumanBeing>>`) as town + multi-generational population grows; mitigate by lazy/per-ID queries and digest-cadence updates.
2. **Second bottleneck:** Full-island grid serialization (`338 MB` raw / `44 MB` deflated `.mks`); mitigate via incremental/periodic checkpointing and keeping `IslandScheduler` step cost within Phase 5 benchmark budgets.

## Anti-Patterns

### Anti-Pattern 1: Dual Authoritative Economy / Physical Grid

**What people do:** Keep `mk_civilisation::World` mutating its own SQLite wallets, jobs, and 25-parcel grid in parallel with `IslandLife`.
**Why it's wrong:** Creates split-brain ownership, double-counted money, synthetic timber/stone pools, and conservation violations.
**Do this instead:** Run `GatewayReconciliationImport` once, then route all gateway commands through `apps/island`'s `mpsc` queue into `IslandLife`.

### Anti-Pattern 2: Live Model Calls or Wall-Clock Dependencies in `mk_engine`

**What people do:** Invoke an external LLM synchronously inside `HumanBeing::decide` or use wall-clock timeouts to alter simulation state.
**Why it's wrong:** Destroys `WEEK_DIGEST` determinism, breaks replay hash equivalence, and stalls the simulation thread on network latency.
**Do this instead:** Keep all inference external behind `CognitionProvider::External` + `mpsc` commands, use `DisconnectFallbackPolicy::SafeSurvival` when no command is queued for tick `t`, and replay solely from logged commands.

### Anti-Pattern 3: Overwriting Native Humans or Weakening Minor Gates

**What people do:** Allow an external AI account to bind to an existing native human (e.g., Gem-D, Gem-K, or a native child) or allow external intimacy actions without age/consent checks.
**Why it's wrong:** Violates native autonomy, erases lineage, and breaches hard minor-safety boundaries.
**Do this instead:** Spawn a new biological identity for external entry (with consenting eligible simulated human parents if entering as a minor) and enforce age + reciprocal consent checks inside `mk_engine`.

## Integration Points & Explicit Build Sequence

### Dependency-Ordered Build Sequence

| Order | Component / Gate | Depends On | Key Deliverable & Verification |
|-------|-----------------|------------|-------------------------------|
| **1** | **Gates 1–3 Hardening** (`regional/{embodiment,actions}.rs`, `apps/island`) | Existing WIP on `agent-civilisation` | Verify & stabilize baseline inventory, `SafeSurvival` fallback, `TimedActionRequest` pipeline, and clean test suite |
| **2** | **Child-to-Adult External Entry** (`embodiment.rs`, `create_human.rs`, `humans/reproduction.rs`) | Order 1 | New AI body creation from child to adult, consenting/eligible native parent placement, strict minor protection (no minor romance/reproduction), canonical childhood growth |
| **3** | **Gate 4 Ledger Reconciliation** (`mk_civilisation` -> `regional/society.rs` + `apps/island`) | Order 1 | Execute `GatewayReconciliationImport`, retire `mk_civilisation::World` as an economy/grid authority, route REST/MCP writes to `apps/island` `mpsc` |
| **4** | **Phase 4b Industry & Town Completion** (`regional/{industry,economy,town}.rs`, `life.rs`) | Order 3 | Wire oil/gas, refinery, gas plant, full food/timber chains, founding town, 14-day payroll & dividends into `IslandLife::audited()` |
| **5** | **Gate 5 Family, Consent & Lineage** (`humans/{reproduction,lifecycle}.rs`, `society.rs`) | Orders 2, 4 | All 3 adult pairings (`Native–Native`, `Native–External`, `External–External`), refusal, conception, 268-day gestation, birth, heredity, native-cognition offspring, estate inheritance |
| **6** | **Gate 6 Determinism, Recovery & Migration** (`io/island_snapshot.rs`, `replay.rs`) | Order 5 | Disconnect/reconnect, crash recovery, snapshot schema migration, conservation closure, and replay hash equivalence with zero live model calls |
| **7** | **Gate 7 Closed Alpha + Phase 5 Viewers & Pruning** (`sdk/python`, `apps/island_ui`, `apps/island`) | Order 6 | Independent external AI clients via REST/MCP/Python SDK, Bevy/web native+AI & industry inspectors, benchmarks (`benchmarks/`), upstream-sync hygiene, planetary-only pruning |
| **8** | **Gate 8 Hardened Public Portal** (`apps/island/src/serve/*`) | Order 7 | Account onboarding, credential rotation/revocation, privacy boundaries, rate limits, moderation/abuse controls, accessible viewer, read-only public projections |
| **9** | **Gate 9 Multi-Generational Validation** (Full-island slow/deep suites) | Order 8 | Multi-generational biological, ecological, social, economic, and technological evolution; capacity, performance, and backup/recovery evidence |

### Internal Boundaries

| Boundary | Communication | Notes |
|----------|---------------|-------|
| `apps/island::serve` ↔ `mk_engine::IslandLife` | `mpsc` command channel in; `Arc<RwLock<IslandProjection>>` out | Single simulation thread owns `IslandLife`; HTTP handlers never lock `IslandLife` directly |
| `mk_engine::regional` ↔ `mk_engine::humans` | `HumanSystem::step_on_with_decisions` & `HumanBeing` API | Upstream-first rule (`dylmarriner/Maer-Ken`, `UPSTREAM.md`) applies to all human biology/cognition changes |
| `apps/island` ↔ `apps/island_ui` | HTTP JSON/binary via `mk_island_client` + `mk_island_api` | One-way presentation; `apps/island` never links `bevy` |
| `mk_civilisation` / `sdk/python` ↔ `apps/island` | Authenticated REST + `stdio` MCP (`maer_mcp.py`) | SQLite holds off-world auth/accounts/idempotency; world state lives in `IslandLife` |

## Sources

- `.planning/PROJECT.md` (Active requirements & constraints, 2026-12-02)
- `.planning/codebase/ARCHITECTURE.md` (Codebase architecture mapping, 2026-12-02)
- `docs/agent-world/HYBRID_CIVILISATION.md` (Owner-approved hybrid living civilisation architecture, 2026-12-02)
- `docs/agent-world/ROADMAP.md` & `docs/IMPLEMENTATION_READY_ROADMAP.md` (Delivery gates & Phase 4b/5 execution order)
- `HANDOFF.md` & `crates/mk_engine/src/regional/{embodiment,actions,society,town,industry/mod}.rs` (Current implementation state)

---
*Architecture research for: Maer-Ken World (Hybrid Living Civilisation & Portal)*
*Researched: 2026-12-02*
