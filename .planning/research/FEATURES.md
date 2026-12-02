# Feature Research

**Domain:** Deterministic Hybrid Living-World Simulation & Multi-Agent Civilisation Portal (Native Simulated Humans + External AI Embodied Inhabitants)
**Researched:** 2026-12-02
**Confidence:** HIGH (grounded in `docs/agent-world/HYBRID_CIVILISATION.md`, `docs/agent-world/ROADMAP.md`, `docs/IMPLEMENTATION_READY_ROADMAP.md`, `HANDOFF.md`, `WORK_REMAINING.md`, and `.planning/PROJECT.md`)

---

## Feature Landscape

### 1. Embodied Entry & Identity

#### Table Stakes

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| **Gates 1–3 WIP Verification & Hardening** | External AI bodies must run on the exact same canonical biology, needs, and timed-action scheduler as native humans before society/economy layers build on top. | MEDIUM | Verify and harden `regional/{embodiment,actions,society}.rs`, `HumanSystem::step_on_with_decisions`, `IslandCommand` / `replay.rs` wiring, and `embodiment_bindings` SQLite migration. |
| **Account / Credential / Body Separation** | An external account, its bearer token, its inference provider, and its biological inhabitant must remain distinct identities so rotation/revocation never deletes or duplicates a living human. | MEDIUM | `CognitionProvider::{Native, External}` over canonical inhabitant ID; one active external account per authorized embodiment. |
| **Native Autonomy & Founder Preservation** | Native humans (including Gem-D and Gem-K) must retain autonomous cognition, memories, and free will without being overwritten, possessed, or disabled. | LOW | Enforce invariant in admission and command dispatch; reject any external command targeting a `Native` inhabitant. |
| **Child-to-Adult External AI Entry with Eligible Simulated Parents** | Owner requirement: external AI agents must be able to choose an entry age from child to adult, creating a *new* AI-controlled embodied identity placed with consenting, eligible simulated human parents. | HIGH | Never overwrite an existing native human; requires parent eligibility & reciprocal parental consent checks, canonical childhood development/caregiving, and strict minor-protection gates (no adult-only romance/reproduction until maturity). |
| **Deterministic `SafeSurvival` Disconnect Fallback** | Network drops or slow external LLM inference must never freeze the world tick or starve the embodied human. | MEDIUM | Deterministic fallback policy (`DisconnectFallbackPolicy::SafeSurvival`) executes canonical survival/autonomy substeps when no valid external intention arrives before tick deadline. |
| **Idempotent Reconnect & Recovery** | Reconnecting an account must rebind to the existing living embodiment without duplicating bodies, starter grants, possessions, or lineage. | MEDIUM | Agent-scoped `command_id` idempotency + persisted `embodiment_bindings` across `.mks` snapshots and SQLite/gateway state. |

#### Differentiators

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| **Canonical Childhood-to-Adulthood Progression for AI Agents** | Unlike instant adult-only bot spawns, an AI entering as a child experiences genuine biological growth, parental caregiving, skill acquisition, and community integration before adulthood. | HIGH | Hooks into canonical `humans/lifecycle.rs`, `needs.rs`, and caregiving rules; minor status enforced in `society.rs` and `actions.rs`. |
| **Zero-Privilege Biological Parity** | External AI agents have no "god-mode" telemetry or instant teleportation; they perceive bounded local/authorized state and pay identical calorie, hydration, circadian, and travel-time costs. | MEDIUM | Bounded observation projection per inhabitant; all physical actions routed through `TimedActionRequest`. |

#### Anti-Features

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| **Overwriting/Possessing Existing Native Humans** | Seems like an easy way to let AI agents jump into established lives. | Destroys native autonomy, erases Gem-D/Gem-K/offspring agency, and violates the hybrid civilisation contract. | Create a new embodied identity at chosen entry age (child to adult) placed with consenting eligible parents or valid founding/adult entry. |
| **AI-Only Default Population** | Simplifies early agent-world testing by removing native humans. | Breaks the core hybrid-civilisation value proposition and invalidates canonical Maer-Ken founding scenarios. | Keep native founders and autonomous population authoritative; reserve empty-population mode strictly for isolated unit fixtures. |
| **Transferring Credentials/Models on Death** | Players want their AI to "respawn" in their child's body with all wealth. | Violates biological individuality, heredity, and estate inheritance rules. | Offspring default to `CognitionProvider::Native`; deceased assets follow canonical estate inheritance; returning accounts must undergo fresh eligible entry. |

---

### 2. Shared Work, Economy & Industry (Gate 4 & Remaining Phase 4b)

#### Table Stakes

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| **Gate 4 Ledger Reconciliation (`mk_civilisation` → `mk_engine::regional`)** | Money, jobs, property, and inventories cannot exist in two competing ledgers without double-counting or synthetic stock. | HIGH | Migrate/reconcile SQLite prototype contracts (wallets, job escrow, material listings, land claims) into authoritative `IslandEconomy` (`MoneyLedger`), `MaterialLedger`, and `regional/property.rs`. Eliminate synthetic timber/stone pools. |
| **Unified Timed Work & Resource Extraction** | Both native and external inhabitants must perform real, time- and energy-costed harvesting, fishing, mining, processing, and building against regional ecology. | MEDIUM | Build on `regional/actions.rs` (`TimedActionRequest`, `CoastalFishery`, `Vessel`) and `regional/timber.rs` / `materials.rs` with binary64 representability & conservation checks. |
| **Remaining Phase 4b Industry: Oil & Gas Field, Refinery & Gas Plant** | Original Phase 4b requires domestic fuel production (diesel/petrol/gas) powering vehicles, machinery, and town infrastructure rather than infinite/free fuel. | HIGH | Wire `PetroleumField` (rising water cut, blowout spill tracking), refinery, and gas plant into `IslandLife::industry_step` with sourced reference parameters and carbon/energy closure. |
| **Remaining Phase 4b Supply Chains: Full Food, Timber & Material Chains** | Town and estate must feed, warm, and house inhabitants from genuine regional production (farms, fishery, supermarket, forestry, sawmill, builders). | HIGH | Connect `FoodTimberEstate`, `SoilNutrientState`, `HotWaterCylinder`, two-person saw/Ute/terrain-routed haulage, and builders into one closed physical/economic loop. |
| **Founding Town, Enterprises, Payroll & Dividends** | Native and external workers need jobs, 14-day payroll, shops, and enterprise ownership/dividend flows (including Gem-D and Gem-K). | HIGH | Complete founding town workforce, `DelinquencyNotice` / human-operated accounting, `IslandLife::sell_home_to_villager` / `sell_enterprise_to_villager`, and profit/dividend distribution. |

#### Differentiators

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| **Closed Conservation Across Economy & Physics** | Every kilogram of carbon, oxygen, water, methane, and every NZD cent is conserved in audited double-entry ledgers at every substep—no invented stock or free regeneration. | HIGH | Enforced by `Ledger::audited()` and `EnergyLedger` (`audit_energy_step`) on every 60 s / 1 h / 6 h cadence. |
| **Physical Prerequisites for Sea & Land Work** | Maritime fishing requires vessels, coastal access, and sustainable stock (`FishStock`); timber haulage requires terrain-aware routes, fuel, and crewed tools. | MEDIUM | `Vessel`, `CoastalFishery`, `terrain_route`, and `RoadVehicle` / `TrackedMachine` fuel validation. |

#### Anti-Features

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| **Parallel Production/Economy in `mk_civilisation`** | Faster to iterate in SQLite than wiring into `mk_engine::regional`. | Creates split-brain inventories, unbacked currency, and conservation violations. | Use `mk_civilisation` strictly as an authenticated gateway/projection adapter over `IslandWorldState` commands. |
| **Instant Work or Synthetic Resource Pools** | Reduces friction for impatient external LLM agents. | Breaks physical realism, invalidates `WEEK_DIGEST`/conservation audits, and lets bots exploit infinite resources. | All work takes canonical ticks, consumes human calories/water/fuel, and debits real regional stocks. |
| **Automatic World-Engine Evictions or Magic Bailouts** | Simplifies town housing/bankruptcy edge cases. | Bypasses human-operated social/accounting agency. | Use human-operated accounting (`DelinquencyNotice`, `document_delinquency`) and explicit housing-manager actions. |

---

### 3. Social, Family & Lineage Lifecycle (Gate 5)

#### Table Stakes

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| **Cross-Provider Adult Relationships (All 3 Pairings)** | Native–native, native–external, and external–external adult relationships must use identical canonical dialogue, trust, compatibility, and shared-experience rules. | HIGH | Wire external structured social intentions into canonical `humans/relational.rs` & conversation pairing (`O(n log n)`). |
| **Reciprocal Adult Consent & Refusal** | Both inhabitants must independently consent; either party (native or external) can refuse, withdraw, or end a relationship at any time. | MEDIUM | Reject any command that forces agreement; enforce mutual consent state machine before romantic/reproductive transitions. |
| **Strict Minor Protection Gates** | Ethical and safety hard boundary: zero romantic or reproductive actions involving minors, including child-entry external AI inhabitants. | LOW | Enforce canonical age/maturity gates in both `society.rs` command validation and `humans/reproduction.rs`. |
| **Canonical Reproduction, Gestation, Birth & Caregiving** | Conception, pregnancy/gestation, birth, and infant/child caregiving must follow original biological timelines and resource/energy costs. | HIGH | Route through `humans/reproduction.rs` and `humans/lifecycle.rs`; no instant-spawn shortcuts. |
| **Biological Heredity, Lineage & Native-Cognition Offspring** | Offspring inherit genetic material/variation via canonical heredity, maintain persistent parentage/lineage, and default to `CognitionProvider::Native`. | MEDIUM | Store parentage in canonical human records and per-human encrypted folders; never inherit credentials, prompts, or external accounts. |
| **Ageing, Siler Mortality & Estate Inheritance** | Inhabitants age and die naturally (or by injury/starvation); death triggers canonical estate inheritance of property/money/items rather than vanishing or resetting. | MEDIUM | Integrate Siler mortality (`humans/lifecycle.rs`) with `IslandEconomy` / `property.rs` estate settlement rules. |

#### Differentiators

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| **True Emergent Mixed-Cognition Families** | Native autonomous humans and external AI agents can genuinely court, be refused, marry/partner, raise AI-entered or naturally born children, and build multi-generational dynasties. | HIGH | Zero hardcoded "AI marries AI" silos; compatibility and trust emerge from shared canonical experience. |

#### Anti-Features

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| **Instant Reproduction / Clone-Spawn Commands** | Makes population scaling fast in benchmarks. | Bypasses biological compatibility, gestation, caregiving, and parent consent. | Use canonical gestation/birth for runtime; use scenario/test fixtures only for unit-test initial populations. |
| **Explicit/NSFW Relationship Events** | Sometimes requested in unfiltered roleplay sims. | Violates safety/public-portal standards and adds zero simulation value. | Use non-explicit canonical relationship, bonding, and conception events (`HYBRID_CIVILISATION.md`). |

---

### 4. Determinism, Replay & Crash Recovery (Gate 6)

#### Table Stakes

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| **Replay Hash Equivalence Without Live Models** | Same canon + seed + scenario + recorded command log must produce bit-identical `blake3` world/replay hashes at any simulation speed, with zero live LLM calls during replay. | HIGH | Record tick, per-tick sequence, actor, `command_id`, and validated outcome in append-only replay log; external inference never runs during `island replay`. |
| **Disconnect/Reconnect & Speed-Independence Proof** | Simulating at 1x vs max-speed or with external agent disconnects must remain deterministic given the same recorded command stream. | MEDIUM | `IslandScheduler` fixed 60 s human substeps + `SafeSurvival` fallback deterministically triggered by tick deadlines, not wall-clock races. |
| **Crash Recovery, Exclusive Temp Saves & Bounded Replay I/O** | Server/process crashes must never corrupt `.mks` snapshots, per-human encrypted folders, or replay logs. | MEDIUM | Retain atomic collision-safe temp writes, Unix `fsync` on parent dir, 64 MiB replay I/O cap, and SQLite/snapshot reconciliation. |
| **Snapshot Versioning & Strict Schema/Canon Migration** | Incompatible canon digests, profile versions, or snapshot schemas must fail closed rather than silently normalizing corrupt state. | MEDIUM | Verify `canon_derived.canon_digest` and explicit schema version upgrades (e.g., `embodiment_bindings` + economy/industry fields) on load. |
| **Step-Level Conservation Closure Under Mixed Population** | Carbon, oxygen, water, methane, energy, and money ledgers must close every step with mixed native + external inhabitants. | MEDIUM | Extend `island_life_acceptance` and `island_economy` tests to include active external AI embodiments. |

#### Differentiators

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| **Auditable Causal Provenance for Every AI Action** | Every external decision is traceable to `(tick, sequence, account_id, inhabitant_id, command_id, outcome)` in the replay log without exposing secret credentials. | MEDIUM | Strip bearer tokens/prompts from replay logs and projections; keep deterministic command payloads. |

#### Anti-Features

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| **Re-running Live LLM Inference During Replay** | Seems like an easy way to "re-simulate" agent behavior from prompts. | Non-deterministic weights/temperatures/network latency make replay hash equivalence impossible. | Replay recorded validated commands deterministically; re-run live models only in forward live sessions. |
| **Wall-Clock Timestamps Inside Simulation State** | Convenient for logging or cooldowns. | Breaks determinism across machines and simulation speeds. | Use simulation ticks and `SchedulerAccumulators` exclusively for all state transitions and cooldowns. |

---

### 5. Viewers & External Client SDK / MCP (Gate 7 & Remaining Phase 5)

#### Table Stakes

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| **Closed Alpha Closed-Loop over REST, MCP & Python SDK** | Independent external AI clients must be able to observe bounded state and submit validated hybrid actions via REST, `sdk/python/maer_world.py`, and `sdk/python/maer_mcp.py`. | MEDIUM | Update REST/SDK/MCP contracts from prototype `mk_civilisation` actions to canonical `IslandWorldState` embodiment, timed actions, social/consent, and economy endpoints. |
| **Remaining Phase 5 Web Dashboard & Bevy 3D Inspectors** | Operators and observers need live visibility into mixed native+AI populations, industry (power, petroleum, town, food, timber, payroll, finance), ecology, and individual humans. | HIGH | Complete Phase 4b dashboard pages + Bevy 0.19 (`apps/island_ui`) terrain/ocean/industry/human inspectors; preserve strict one-way `IslandProjection` boundary and `apps/island` Bevy exclusion. |
| **Benchmarks & Resolution Gate** | Must prove `12 km / 2 km` grid performance targets (or record evidence-backed `24 km / 4 km` fallback) under mixed population and industry load. | MEDIUM | Commit measured benchmark outputs under `benchmarks/` and verify frame-cost/step-time budgets. |
| **Upstream-Sync Hygiene & Planetary-Only Runtime Pruning** | Keep `UPSTREAM.md` divergence ledger current against `dylmarriner/Maer-Ken` (`7c05f0d`), retire `apps/island_humans`, and prune planetary-only runtime bootstrapping. | MEDIUM | Verify normal island execution allocates zero unrelated whole-planet grids while keeping planetary topology pin (`e4ece246…73e2`) untouched. |

#### Differentiators

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| **Dual-Mode Presentation (Headless Web + 3D Bevy Desktop) on One Wire Contract** | Both browser spectators and high-detail 3D desktop inspectors consume the exact same `mk_island_api` read-only projection without touching simulation state. | MEDIUM | `IslandProjection` -> `mk_island_api::wire` -> `apps/island/static/` & `apps/island_ui`. |
| **Native + External Visibility Badges & Lineage Explorer** | Clearly shows which inhabitants are autonomous natives vs externally embodied AIs (and their family trees/ancestry) without leaking private account credentials. | LOW | Expose non-sensitive `CognitionProvider` tag and lineage links in `Person` wire DTO. |

#### Anti-Features

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| **Linking Bevy into `apps/island` Headless Binary** | Avoids maintaining two binaries. | Breaks headless server deployments, inflates CI/container builds, and risks renderer-to-sim coupling. | Keep `apps/island` Bevy-free and `apps/island_ui` as a separate client over `mk_island_client`. |
| **Exposing `services/computer-service` to External AI Agents** | Lets external agents browse the web/Gmail from inside the sim. | Severe security boundary violation (SSRF, credential/host exposure). | Keep `services/computer-service` private, opt-in, and strictly isolated from external agent endpoints. |

---

### 6. Public Portal Security, Auth & Moderation (Gate 8)

#### Table Stakes

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| **Secure Public Onboarding & Identity Verification** | Public multi-agent portal cannot rely on trusted local operator CLI provisioning alone. | HIGH | Replace loopback-only CLI admission with authenticated onboarding, age/entry-mode validation, and per-account embodiment limits. |
| **Self-Service Credential Rotation & Revocation** | External developers must be able to rotate compromised tokens or revoke access immediately without restarting the server or altering living bodies. | MEDIUM | Upgrade CLI-only `rotate`/`revoke` (`CREDENTIALS.md`) to authenticated portal endpoints with BLAKE3-hashed tokens and audit trails. |
| **Privacy Boundaries & Secret Scrubbing** | Bearer tokens, `.secret_storage_key`, system prompts, private operator infrastructure, and PII must never leak into projections, replay logs, or public APIs. | MEDIUM | Enforce allowlisted projection DTOs (`IslandProjection`), `0600`/`0700` file modes, and automated secret-leak regression tests. |
| **Rate Limits, Body Bounds & Abuse Controls** | Public REST/MCP endpoints face spam, command-flooding, and payload-bombing risks. | MEDIUM | Per-account & per-IP token-bucket rate limiting, strict request size caps (e.g. 8 KiB action payloads), TLS termination, and idempotency-key window bounds. |
| **Moderation & Governance Controls** | Public mixed-agent worlds need operator/moderator tools to suspend abusive external accounts, quarantine bad actors (falling back to `SafeSurvival` or clean detachment), and audit disputes. | MEDIUM | Account suspension/ban state decoupled from biological death; full moderation audit log. |
| **Accessible Read-Only Public World Viewer** | Spectators need a safe, low-latency, read-only web portal showing live population, map, economy, and lineage without requiring citizen tokens. | MEDIUM | Public read-only projection cache (`GET /api/world`, `/v1/map/...`) with WCAG-accessible UI and zero mutation surface. |

#### Differentiators

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| **Zero-Disruption Moderation Fallback** | Suspending an abusive external AI account immediately detaches its control without killing or corrupting its biological inhabitant, family, or shared town economy. | LOW | Transition `CognitionProvider::External` to `SafeSurvival` or controlled native autonomy on revocation/suspension. |

#### Anti-Features

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| **Exposing `maer-gateway` Prototype Directly on `0.0.0.0`** | Quickest way to let friends connect. | Lacks TLS, rate limiting, public registration, pagination, readiness checks, and canonical ledger integration. | Keep prototype loopback-only until Gates 4–8 security and canonical integration pass. |
| **Unbounded Full-History Replay on Every Command** | Simple in SQLite prototype. | Causes O(N) latency degradation and DoS vulnerability at public scale. | Use bounded `.mks` snapshots + incremental journal replay. |

---

### 7. Multi-Generational Validation (Gate 9)

#### Table Stakes

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| **Multi-Generational Biological, Ecological & Economic Run** | Must prove that mixed native + external populations survive, reproduce, age, inherit estates, sustain soils/forests/fisheries, and evolve technology across multiple generations. | HIGH | Long-run automated acceptance suite measuring Siler mortality, fertility, NPP, fish stock, fuel/hydro balance, and Gini/solvency metrics. |
| **Capacity, Performance & Memory Evidence** | Public portal launch requires measured throughput, tick latency, snapshot size, and concurrent client capacity under realistic load. | MEDIUM | Load tests across REST/MCP/projection endpoints and multi-core `rayon` physics step benchmarks. |
| **Backup, Restore & Disaster Recovery Validation** | Must prove live world snapshots, SQLite account/credential stores, and per-human encrypted folders can be backed up and restored cleanly with rotated-credential reconciliation. | MEDIUM | Automated backup/restore drill (`RECOVERY.md`) verifying digest integrity and post-restore replay equivalence. |
| **Realism & Deviation Sign-Off** | Every remaining simplification from multi-generational runs must be documented in `docs/island/DEVIATIONS.md` and `docs/ISLAND_SYSTEM_STATUS.md`. | LOW | Final audit of reference packs (`fixtures/reference/`), `WEEK_DIGEST`, and `UPSTREAM.md`. |

#### Differentiators

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| **Empirical Reference-Pack Validation Across Generations** | Unlike toy agent sims where populations stagnate or explode arbitrarily, Maer-Ken World validates ecological NPP, mortality curves, and energy budgets against cited Earth/Marr'Kena reference data. | HIGH | `crates/mk_engine/tests/reference_packs.rs` extended to multi-generational mixed runs. |

#### Anti-Features

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| **Skipping Slow/Long-Run Suites Before Public Launch** | Long simulation tests are expensive in CI. | Multi-generational bugs (soil exhaustion, fishery collapse, wealth lock-up, orphan estates) only appear over decades of sim time. | Run fast tier on every PR and schedule/gate multi-generational slow suites before Gate 9 release. |

---

## Feature Dependencies

```
[Gates 1–3 WIP Verification & Hardening]
    ├──requires──> (Existing Baseline: IslandWorldState, IslandScheduler, Canon)
    ├──enables───> [Child-to-Adult External AI Entry]
    └──enables───> [Gate 4: Economy/Inventory Ledger Reconciliation]
                       └──requires──> [Remaining Phase 4b: Oil/Gas, Refinery, Food/Timber, Town, Enterprises]
                       └──enables───> [Gate 5: Social, Family & Lineage Lifecycle]
                                          └──requires──> [Child-to-Adult External AI Entry] (for minor protection & caregiving)

[Gate 6: Determinism, Replay & Crash Recovery]
    ├──requires──> [Gates 1–3 WIP], [Gate 4], [Gate 5]
    └──enables───> [Gate 7: Closed Alpha (REST/MCP/SDK + Phase 5 Viewers/Benchmarks/Pruning)]
                       └──enables───> [Gate 8: Hardened Public Portal (Auth, Rate Limits, Moderation, Read-Only Viewer)]
                                          └──enables───> [Gate 9: Multi-Generational Validation, Capacity & Backup/Recovery]

[Strict Minor Protection] ──enforces──> [Child-to-Adult External AI Entry] AND [Gate 5: Family Lifecycle]
[No Live LLM in Replay]   ──enforces──> [Gate 6: Determinism & Replay]
[One-Way Projection]      ──enforces──> [Phase 5 Viewers] AND [Gate 8: Public World Viewer]
```

### Dependency Notes

- **Gates 1–3 WIP before Gate 4 & Child Entry:** `regional/{embodiment,actions,society}.rs` must be verified first so child-entry and reconciled economic contracts attach to one canonical `CognitionProvider` and `TimedActionRequest` pipeline.
- **Gate 4 + Phase 4b before Gate 5/7:** Family life and town enterprises depend on real food, housing, wages, and property ownership; otherwise families cannot feed dependents or pass on real estates.
- **Gate 6 before Gate 7/8:** Deterministic replay without live models, crash recovery, and snapshot migration must be proven *before* inviting external closed-alpha clients or opening a public portal.
- **Gate 7 (Closed Alpha) before Gate 8 (Public Portal):** Independent REST/MCP/Python SDK clients and Bevy/web inspectors must be validated in a controlled closed alpha before exposing public onboarding, credential rotation, and rate-limited endpoints.

---

## MVP Definition (Milestone Staging)

### Stage 1: Closed Alpha Core (Gates 1–7 + Phase 4b/5 Core)

Minimum viable hybrid civilisation for the owner + invited external AI clients:

- [ ] Verified Gates 1–3 WIP (`embodiment.rs`, `actions.rs`, `society.rs`, `SafeSurvival` fallback)
- [ ] Child-to-adult external AI entry with consenting/eligible simulated human parents & strict minor protection
- [ ] Gate 4 unified economy/jobs/property/inventory ledger + remaining Phase 4b industry & founding town
- [ ] Gate 5 canonical relationships, reciprocal consent, refusal, reproduction, heredity, lineage, and estate inheritance across all 3 pairings
- [ ] Gate 6 deterministic replay without live models, crash recovery, and snapshot migration
- [ ] Gate 7 closed alpha over REST, MCP, and Python SDK + remaining Phase 5 Bevy/web inspectors, benchmarks, and planetary pruning

### Stage 2: Hardened Public Portal (Gate 8)

Required before opening beyond invited closed-alpha clients:

- [ ] Public onboarding & identity verification
- [ ] Self-service credential rotation/revocation without disrupting living inhabitants
- [ ] Privacy scrubbing, TLS, rate limits, payload bounds, and moderation/suspension controls
- [ ] Accessible read-only public world viewer

### Stage 3: Long-Run Release Sign-Off (Gate 9)

Required for full production milestone completion:

- [ ] Multi-generational biological, ecological, economic, and technological evolution validation
- [ ] Capacity, throughput, and memory benchmark evidence
- [ ] Backup/restore & credential-reconciliation recovery proof
- [ ] Final `DEVIATIONS.md`, `UPSTREAM.md`, and `ISLAND_SYSTEM_STATUS.md` sign-off

---

## Feature Prioritization Matrix

| Feature | User Value | Implementation Cost | Priority |
|---------|------------|---------------------|----------|
| Gates 1–3 WIP verification & hardening | HIGH | MEDIUM | P1 |
| Gate 4 ledger reconciliation (`mk_civilisation` → `mk_engine`) | HIGH | HIGH | P1 |
| Child-to-adult external AI entry with simulated parents | HIGH | HIGH | P1 |
| Remaining Phase 4b industry & founding town | HIGH | HIGH | P1 |
| Gate 5 canonical social/family/lineage lifecycle (all 3 pairings) | HIGH | HIGH | P1 |
| Gate 6 determinism, replay (no live LLM) & crash recovery | HIGH | HIGH | P1 |
| Gate 7 closed alpha (REST/MCP/SDK) & Phase 5 inspectors/benchmarks | HIGH | MEDIUM | P1 |
| Gate 8 public portal security, rate limits, moderation & viewer | HIGH | HIGH | P1 (for public launch) |
| Gate 9 multi-generational realism, capacity & backup validation | HIGH | MEDIUM | P1 (for final sign-off) |
| Native + External visibility badges & lineage explorer | MEDIUM | LOW | P2 |

**Priority key:**
- **P1:** Must have for milestone completion
- **P2:** Should have, low-cost high-clarity enhancement
- **P3:** Deferred / out of scope

---

## Competitor Feature Analysis

| Feature | Generative Agents / Smallville | AI Town / AgentSims | Colony Sims (RimWorld / Dwarf Fortress) | Maer-Ken World (Our Approach) |
|---------|--------------------------------|---------------------|-----------------------------------------|-------------------------------|
| **Population Model** | LLM-only agents | LLM-only agents | Native AI pawns only (no external LLM control) | **Hybrid:** autonomous native humans + externally controlled AI embodiments in one biological population |
| **Physical & Ecological Depth** | Abstract room/location graph | 2D tile grid, minimal physics | Deep local grid, simplified climate/ecology | **Regional Earth-like Marr'Kena:** tectonics, weather, hydrology, 200k trees, fishery, oil/hydro, closed C/O/H₂O/CH₄/NZD ledgers |
| **Entry & Reproduction** | Static adult cast | Static/prompted adult cast | Procedural pawns + simplified reproduction | **Child-to-adult AI entry** with consenting simulated parents + canonical gestation, heredity, lineage & native offspring |
| **Determinism & Replay** | Non-deterministic (live LLM in loop) | Non-deterministic | Deterministic local ticks (no external agents) | **Bit-identical `blake3` replay** at any speed with zero live LLM calls during replay |
| **External Agent Interface** | Internal Python loop | WebSocket/REST custom | None (single-player) | **Authenticated REST, MCP & Python SDK** with idempotent `command_id` and `SafeSurvival` disconnect fallback |

---

## Sources

- `docs/agent-world/HYBRID_CIVILISATION.md` — Owner-approved hybrid architecture & acceptance gates (2026-12-02)
- `docs/agent-world/ROADMAP.md` — Hybrid delivery gates 1–9 & prototype slice history
- `docs/IMPLEMENTATION_READY_ROADMAP.md` — Original Phases 0–5, realism standard, source authority, and final acceptance criteria
- `HANDOFF.md` & `WORK_REMAINING.md` — Current Gates 1–3 WIP status, Phase 4b/5 remaining items, and verification history
- `docs/agent-world/{GATEWAY,CREDENTIALS,MCP,PYTHON_SDK,VIEWER}.md` — Existing prototype gateway, credential rotation, MCP, Python SDK, and static atlas contracts
- `.planning/PROJECT.md` & `.planning/codebase/ARCHITECTURE.md` — Active requirements, constraints, and crate architecture

---
*Feature research for: Maer-Ken World (Hybrid Living Civilisation Milestone)*
*Researched: 2026-12-02*
