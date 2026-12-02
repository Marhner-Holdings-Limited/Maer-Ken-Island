# Project Research Summary

**Project:** Maer-Ken World
**Domain:** Deterministic Hybrid Living-World Simulation, Authenticated Agent Gateway, & Dual Viewers
**Researched:** 2026-12-02
**Confidence:** HIGH

## Executive Summary

Maer-Ken World is a deterministic, Earth-like regional living-world simulation (Rust `1.97.0` workspace) evolving into a hybrid civilisation where autonomous native humans (including founders Gem-D and Gem-K) and externally controlled AI inhabitants share one biological, ecological, and economic reality. External AI agents connect over authenticated REST, Python SDK, and stdio MCP interfaces, while spectators and operators observe the world through a zero-bundler Vanilla ESM web dashboard and a decoupled Bevy `0.19` 3D desktop client (`apps/island_ui`).

The recommended architecture consolidates all physical, economic, and social state into `mk_engine::regional` (`IslandLife`, `IslandScheduler`, `MaterialLedger`, `MoneyLedger`, `SocietyState`) and routes external commands through `apps/island`'s `warp` server and `mpsc` command queue. Rather than maintaining `crates/mk_civilisation` as a parallel SQLite economy and 25-parcel grid, `GatewayReconciliationImport` migrates closed-alpha state once into `IslandLife`, narrowing `mk_civilisation` to an off-world auth/account/idempotency adapter. External cognition sits strictly behind `CognitionProvider::{Native, External}` with deterministic `SafeSurvival` disconnect fallbacks, child-to-adult new-body entry placed with consenting eligible simulated parents, and zero live model calls during `island replay`.

Key risks center on dual-ledger drift and synthetic stock creation, accidental `WEEK_DIGEST` or planetary `topology_hash_baseline` regressions when modifying shared `mk_core`/`mk_engine` human code, minor-protection or native-overwrite bugs in child-to-adult AI entry, non-determinism leaks during disconnects/replay, public portal credential/host-bridge exposure (`.secret_storage_key`, `services/computer-service`), and CI/memory limits (`RUSTSEC-2026-0344` in Bevy `ktx2`, `27 s` full-island snapshot stalls). Mitigating these requires gating hybrid state cleanly in `regional::*` (upstream-first via `UPSTREAM.md`), splitting admission age from adult-consent age (`18.0`), enforcing strict secret scrubbing and rate limits before Gate 8, and following a strict dependency-ordered build sequence across Gates 1–9.

## Key Findings

### Recommended Stack

The core simulation (`mk_core`, `mk_engine`, `mk_island`, `mk_interventions`) and persistence (`bincode` `1.3`, `flate2` `1`, `aes-gcm` `0.10`, `rand_chacha` `0.3`, `rayon` `1`) are already established. The milestone should standardize on `apps/island`'s `warp` + `tokio` server and `rusqlite` `0.41` (`bundled`) for off-world auth/journal persistence rather than introducing a second web framework or external database. See [STACK.md](STACK.md).

**Core technologies:**
- **Rust `1.97.0` + Cargo workspace (resolver `2`):** Unified deterministic simulation, gateway, and CLI binaries with zero FFI overhead.
- **`warp` `0.4` + `tokio` `1.0` & `rusqlite` `0.41` (`bundled`):** Consolidates HTTP routing, static ESM serving, and single-writer ACID off-world credential/idempotency storage.
- **`mk_island_api` (`serde` + `serde_json` `float_roundtrip`) & `blake3` `1.5`:** Canonical wire DTOs shared across server, web, and Bevy clients, plus deterministic state/replay digests and hashed bearer tokens.
- **Python `>=3.10` + `mcp` (`FastMCP` `1.30.0`):** Zero-dependency `urllib` REST client (`maer_world.py`) with HTTPS/payload guards and `stdio` MCP adapter (`maer_mcp.py`).
- **`bevy` `0.19` + `bevy_egui` `0.42` (`default-features = false`) & Vanilla ESM (Node `22`):** Decoupled 3D desktop inspector (`apps/island_ui`, never linked by `apps/island` and without `ktx2`/`ruzstd`) alongside a zero-bundler web dashboard.
- **Hardening & Benchmarking:** Reverse-proxy TLS (`caddy`/`nginx`), in-crate token-bucket rate limiter (`429`), `rand` `OsRng` for token rotation, `cargo-audit`, and `apps/island/src/bin/island_bench.rs`.

### Expected Features

Feature delivery spans three milestone stages: Stage 1 (Closed Alpha Core, Gates 1–7 + Phase 4b/5), Stage 2 (Hardened Public Portal, Gate 8), and Stage 3 (Multi-Generational Release Sign-Off, Gate 9). See [FEATURES.md](FEATURES.md).

**Must have (table stakes):**
- **Embodied Entry & Identity (Gates 1–3):** Verified `regional/{embodiment,actions,society}.rs`, account/credential/body separation, native autonomy preservation, deterministic `SafeSurvival` disconnect fallback, idempotent reconnect, and child-to-adult new-body AI entry with consenting eligible simulated parents.
- **Shared Work, Economy & Phase 4b Industry (Gate 4):** Single reconciled ledger (`mk_civilisation` → `mk_engine::regional`), unified timed/energy-costed work, oil/gas/refinery/gas plant, full food/timber supply chains, and founding town payroll/dividends.
- **Social, Family & Lineage Lifecycle (Gate 5):** Cross-provider adult relationships across all 3 pairings (`native–native`, `native–external`, `external–external`), reciprocal consent/refusal, strict minor protection (`< 18.0`), canonical gestation/birth/heredity, native-cognition offspring, and Siler mortality + `DeceasedEstateHold` inheritance.
- **Determinism, Replay & Recovery (Gate 6):** Bit-identical `blake3` replay with zero live LLM calls, speed-independent disconnect/reconnect, atomic crash recovery, fail-closed `.mks` migration, and step-level conservation closure.
- **Closed Alpha & Phase 5 Viewers (Gate 7):** End-to-end REST/MCP/Python SDK loop, Phase 5 web + Bevy 3D inspectors, `12 km / 2 km` benchmarks (or evidence-backed `24 km / 4 km` fallback), upstream-sync hygiene, and planetary-only pruning.
- **Public Portal & Multi-Generational Validation (Gates 8–9):** Public onboarding, self-service token rotation/revocation, secret scrubbing, rate limits/moderation, accessible read-only viewer, multi-generational ecological/economic validation, and backup/restore proof.

**Should have (competitive differentiators):**
- Canonical childhood-to-adulthood progression for AI agents, zero-privilege biological parity, closed C/O/H₂O/CH₄/NZD conservation, emergent mixed-cognition families, and `Native` vs. `External` visibility badges + lineage explorer (`P2`).

**Defer / Anti-Features (explicitly excluded):**
- Overwriting/possessing existing native humans, AI-only default populations, transferring credentials/models on death, parallel SQLite production/economy, live LLM calls during replay, linking Bevy into `apps/island`, and exposing `services/computer-service` to external AI agents.

### Architecture Approach

The architecture enforces a strict one-way boundary between off-world HTTP/auth/presentation (`apps/island/src/serve/*`, `mk_civilisation`, `sdk/python`, `apps/island_ui`) and the single deterministic simulation thread (`mk_engine::regional::IslandLife`). HTTP handlers validate bearer tokens, enforce rate limits/payload bounds, and push tick-ordered, `command_id`-idempotent commands onto an `mpsc` channel; the simulation thread drains them at 60 s substeps, logs accepted commands to `replay.rs`, executes `IslandLife::audited()`, and publishes read-only snapshots to `Arc<RwLock<IslandProjection>>`. See [ARCHITECTURE.md](ARCHITECTURE.md).

**Major components:**
1. **`mk_core` & `mk_island`:** Locked canon, keyed RNG, 35-reservoir flux conservation, and regional grid geometry.
2. **`mk_engine::regional::{embodiment, actions, society}`:** `CognitionProvider` boundary, child-to-adult entry + minor protection, unified `TimedActionRequest` pipeline, and reconciled economy/land/jobs (`GatewayReconciliationImport`).
3. **`mk_engine::{humans, regional::{industry, economy, town}}`:** Upstream-pinned human biology/reproduction/lineage, Phase 4b energy/food/timber/petroleum plants, and founding town payroll/dividends.
4. **`apps/island` & `mk_civilisation` / `sdk/python`:** Warp HTTP server, SQLite off-world credential/moderation store, Python SDK, and `FastMCP` stdio adapter.
5. **`apps/island_ui` & `apps/island/static/`:** Bevy `0.19` 3D viewer and Vanilla ESM dashboard consuming `mk_island_api` read-only projections.

### Critical Pitfalls

1. **Dual-Ledger Drift & Synthetic Stock (`mk_civilisation` vs. `mk_engine::regional`):** Mutating SQLite wallets/parcels or using `agent_construction.rs`'s empty-world guard breaks conservation. Avoid by running `GatewayReconciliationImport` once, routing all work through `TimedActionRequest`, and asserting `MaterialLedger` + `MoneyLedger` closure. See [PITFALLS.md](PITFALLS.md).
2. **Upstream Divergence & `WEEK_DIGEST` / Planetary Hash Drift:** Unconditional edits to `mk_engine/{humans,climate,ocean}` break `WEEK_DIGEST` (`61ffaa6a…2478a`) and `topology_hash_baseline` (`e4ece246…73e2`). Avoid by keeping hybrid state in `regional::*` or gated behind `embodiments.is_empty()`, following `step_on_with_decisions` upstream-first discipline (`UPSTREAM.md`).
3. **Child-to-Adult Entry & Minor-Protection Bypasses:** Relaxing `MINIMUM_EXTERNAL_ADULT_AGE_YEARS` without separating adult consent risks minor `Intimacy`/`Conception` or native overwrites. Avoid by always spawning a *new* body, requiring eligible consenting simulated parents for `< 18.0` entry, and enforcing `MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0` at every social/reproductive/contract gate.
4. **Non-Determinism in Disconnects, Replay & Snapshots:** Wall-clock timestamps, `HashMap` order, or live LLM calls during replay break `blake3` equivalence. Avoid by recording tick-ordered `IslandCommand`s, running RNG-free `SafeSurvival` on tick deadlines, using `BTreeMap`, and replacing full-log SQLite replay with `.mks` snapshots + incremental replay.
5. **Public Portal Secret Leaks & CI/Bevy OOM (`RUSTSEC-2026-0344`):** Exposing `ReadAuth::Open`, `LoopbackOnly` behind proxies, `.secret_storage_key`, or `services/computer-service` compromises host security; enabling Bevy `ktx2` pulls vulnerable `ruzstd` `0.8.3` and full `cargo test --workspace` exhausts CI disk/RAM. Avoid by enforcing explicit tokens/rate limits, auditing `Serialize` DTOs, keeping `apps/island` Bevy-free, and running routine tests with `--exclude island_ui` and `IslandProfile::test_small`.

## Implications for Roadmap

Based on `ARCHITECTURE.md` and `FEATURES.md`, the milestone maps cleanly to 9 dependency-ordered phases aligned with Gates 1–9 and remaining Phase 4b/5 work:

### Phase 1: Gates 1–3 Hardening & Verification
**Rationale:** `regional/{embodiment,actions,society}.rs` WIP must be verified end-to-end before child entry or economic reconciliation attaches to `CognitionProvider` and `TimedActionRequest`.
**Delivers:** Verified `SafeSurvival` disconnect fallback, `HumanSystem::step_on_with_decisions` wiring, `IslandCommand`/`replay.rs` integration, and clean fast test suite.
**Addresses:** Gates 1–3 WIP verification, native autonomy preservation, idempotent reconnect.
**Avoids:** Upstream/`WEEK_DIGEST` drift (Pitfall 2) and multi-session monolith collisions (Pitfall 8).

### Phase 2: Child-to-Adult External AI Entry & Minor Protection
**Rationale:** Owner requirement for child-to-adult AI admission must establish strict minor-protection and parental-consent invariants before Gate 5 social/family mechanics are wired.
**Delivers:** New biological body creation from child to adult (`IslandCreateHuman`), eligible consenting simulated parent placement, split entry vs. adult-consent (`18.0`) age constants, and canonical childhood caregiving/growth.
**Addresses:** Child-to-adult external AI entry, minor protection gates.
**Avoids:** Native human overwrite and minor-protection bypasses (Pitfall 3).

### Phase 3: Gate 4 Ledger Reconciliation (`mk_civilisation` → `mk_engine::regional`)
**Rationale:** Eliminates dual-ledger split-brain before industry plants, town payroll, or family property inheritance build on `SocietyState`.
**Delivers:** Executed `GatewayReconciliationImport`, retirement of `mk_civilisation::World` as an independent economy/parcel ledger, unified construction via `TimedActionRequest::ConstructStructure`, and REST/MCP writes routed to `apps/island` `mpsc`.
**Addresses:** Gate 4 ledger reconciliation, unified timed work & resource extraction.
**Avoids:** Dual-ledger drift and synthetic stock creation (Pitfall 1).

### Phase 4: Remaining Phase 4b Industry & Founding Town Completion
**Rationale:** Family life and closed-alpha economies require real staffed production (fuel, food, timber, housing, 14-day payroll, dividends) before Gate 5 social/estate lifecycles.
**Delivers:** Oil & gas field, refinery, gas plant, full food/timber/sawmill/builder chains, and founding town workforce/payroll/dividends wired into `IslandLife::audited()` with C/O/H₂O/CH₄/NZD conservation closure.
**Uses:** `mk_engine::regional::{industry, economy, town}` and `TimedActionState`.
**Avoids:** Unstaffed facilities (`D58`) and binary64 conservation precision errors (Pitfall 7).

### Phase 5: Gate 5 Social, Family, Consent & Lineage Lifecycle
**Rationale:** Builds directly on child-entry minor gates (Phase 2) and real economy/property (Phase 4) across all three adult pairings.
**Delivers:** Canonical dialogue, trust, courtship, reciprocal adult consent/refusal, conception, 268-day gestation, birth, heredity, native-cognition offspring, Siler mortality, and `DeceasedEstateHold` inheritance across `native–native`, `native–external`, and `external–external` pairings.
**Implements:** `humans/{reproduction,lifecycle}.rs` + `regional/society.rs` integration.
**Avoids:** Forced consent, minor romance, and credential/wealth transfer on death (Pitfalls 2 & 3).

### Phase 6: Gate 6 Determinism, Crash Recovery & Snapshot Migration
**Rationale:** Bit-identical replay without live models, atomic crash recovery, and bounded snapshot/replay I/O must be proven before inviting external closed-alpha clients.
**Delivers:** `island replay` hash equivalence with live inference disabled, speed-independent disconnect/reconnect proofs, streaming/atomic `.mks` saves, fail-closed schema migration, and replacement of full-log SQLite replay.
**Avoids:** Replay non-determinism leaks and `~27 s` snapshot thread stalls (Pitfalls 4 & 6).

### Phase 7: Gate 7 Closed Alpha + Phase 5 Viewers, Benchmarks & Pruning
**Rationale:** Validates independent external AI clients and operator visibility in a controlled loopback alpha before public internet exposure.
**Delivers:** End-to-end REST, `sdk/python/maer_world.py`, and `maer_mcp.py` closed-alpha loop; remaining Phase 5 web + Bevy `0.19` inspectors (`CognitionProvider` badges, industry, lineage); `12 km / 2 km` (or `24 km / 4 km` fallback) benchmarks; `UPSTREAM.md` sync hygiene; and planetary-only runtime pruning.
**Avoids:** `apps/island` linking `bevy`, `RUSTSEC-2026-0344`, and `mk_island_api` schema drift (Pitfalls 6 & 8).

### Phase 8: Gate 8 Hardened Public Portal
**Rationale:** Public onboarding, self-service credential rotation, rate limiting, and moderation harden the validated closed-alpha surface for untrusted traffic.
**Delivers:** Authenticated public onboarding, self-service token rotation/revocation, secret scrubbing across projections/snapshots/logs, TLS reverse-proxy deployment, per-account/IP token-bucket rate limiting (`429`), moderation/quarantine fallback, and accessible read-only public viewer.
**Avoids:** Unauthenticated proxy bypasses, `.secret_storage_key` leaks, and `computer-service` exposure (Pitfall 5).

### Phase 9: Gate 9 Multi-Generational Validation & Release Sign-Off
**Rationale:** Long-run biological, ecological, economic, and disaster-recovery evidence must pass before declaring production milestone completion.
**Delivers:** Multi-generational `slow_` acceptance runs (Siler mortality, NPP, fish/fuel/soil sustainability, Gini/solvency), capacity/throughput/`VmHWM` benchmarks, automated backup/restore + rotated-credential recovery drill, and final `DEVIATIONS.md` / `ISLAND_SYSTEM_STATUS.md` sign-off.
**Avoids:** Multi-generational resource collapse, memory OOM at >1,000 humans, and unverified disaster recovery (Pitfalls 6 & 7).

### Phase Ordering Rationale

- **Core invariants before scale:** Phases 1–3 lock down cognition boundaries, minor safety, and single-ledger conservation before adding industry (Phase 4) or family/inheritance (Phase 5).
- **Determinism before external exposure:** Phase 6 proves crash recovery and model-free replay before external closed-alpha clients (Phase 7) or untrusted public traffic (Phase 8).
- **Closed alpha before public hardening:** Phase 7 validates SDK/MCP ergonomics and Phase 5 inspectors on loopback before Phase 8 introduces public onboarding, rotation, and rate limits.

### Research Flags

Phases likely needing deeper research during planning:
- **Phase 2 (Child-to-Adult Entry):** Needs exact household/parental-eligibility and caregiving rules in `humans/lifecycle.rs` and `regional/embodiment.rs` to handle edge cases where few eligible adult couples exist.
- **Phase 4 (Phase 4b Industry & Town):** Needs verification of `D16` (refinery petrol reformer) and `D58` (worker staffing across all plants) against `docs/IMPLEMENTATION_READY_ROADMAP.md` reference parameters.
- **Phase 8 (Public Portal Hardening):** Needs concrete reverse-proxy header/TLS deployment specs and rate-limit tuning for concurrent REST/MCP/spectator traffic.

Phases with standard, well-documented patterns (skip research-phase):
- **Phase 1 (Gates 1–3 Hardening):** Existing WIP and test harnesses in `regional/*` and `apps/island`.
- **Phase 3 (Gate 4 Reconciliation):** `GatewayReconciliationImport` contract already exists in `regional/society.rs`.
- **Phase 6 (Gate 6 Replay & Migration):** Existing `replay.rs`, `blake3` digests, and `island_snapshot.rs` patterns.

## Confidence Assessment

| Area | Confidence | Notes |
|------|------------|-------|
| Stack | HIGH | Directly verified from `Cargo.toml`, `rust-toolchain.toml`, `sdk/python/requirements-mcp.txt`, and `apps/island`. |
| Features | HIGH | Grounded in owner-approved `HYBRID_CIVILISATION.md`, `ROADMAP.md`, `IMPLEMENTATION_READY_ROADMAP.md`, and `PROJECT.md`. |
| Architecture | HIGH | Verified against current `crates/mk_engine/src/regional/*`, `apps/island/src/serve/*`, and `mk_civilisation` source modules. |
| Pitfalls | HIGH | Backed by concrete codebase symbols, `UPSTREAM.md`, `HANDOFF.md`, `CONCERNS.md`, and CI guardrails (`RUSTSEC-2026-0344`, `WEEK_DIGEST`). |

**Overall confidence:** HIGH

### Gaps to Address

- **In-flight `agent-civilisation` working tree (67 modified files):** Phase 1 planning must inspect `git status` and reconcile uncommitted Gates 1–3 WIP before layering new submodules onto `life.rs` or `server.rs`.
- **Per-human memory & snapshot scaling ceiling:** Exact RAM/latency curves for 1,000–5,000+ humans with streaming deflate and lazy `IslandProjection::records` need empirical measurement via `island_bench` during Phases 6–9.

## Sources

### Primary (HIGH confidence)
- [STACK.md](STACK.md) — Workspace crate versions, feature constraints, Python SDK/MCP, and Bevy/ESM stack.
- [FEATURES.md](FEATURES.md) — Gates 1–9 feature landscape, child-to-adult entry, Phase 4b/5 scope, and competitor analysis.
- [ARCHITECTURE.md](ARCHITECTURE.md) — System boundaries, cognition-provider & ledger patterns, scaling, and build sequence.
- [PITFALLS.md](PITFALLS.md) — Dual-ledger, `WEEK_DIGEST`/upstream, minor-protection, replay, security, and CI/Bevy pitfalls.
- `docs/agent-world/HYBRID_CIVILISATION.md`, `docs/agent-world/ROADMAP.md`, `docs/IMPLEMENTATION_READY_ROADMAP.md`, `UPSTREAM.md`, `HANDOFF.md`, `.planning/PROJECT.md` — Canonical project contracts and constraints.

---
*Research completed: 2026-12-02*
*Ready for roadmap: yes*
