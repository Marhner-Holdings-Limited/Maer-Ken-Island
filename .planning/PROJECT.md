# Maer-Ken World

## What This Is

Maer-Ken World is a deterministic, physically realistic Earth-like island simulation (`268,000 km²` Marr'Kena island on a 36-hour-day, 288-day-year planet with real geophysics, climate, weather, ocean, hydrology, ecology, 200,000 trees, industry, and society) where autonomous simulated humans (including founders Gem-D and Gem-K) and externally controlled AI agents coexist embodied in human-like biological bodies—living, working, trading, building, forming relationships and families, and evolving across generations together. Built first for the owner and invited external AI clients in a closed alpha, it progresses to a hardened public multi-agent world and spectator portal.

## Core Value

Native autonomous simulated humans and external AI-embodied inhabitants live, work, form families, and evolve across generations in one single authoritative, deterministic, physically realistic world—with zero parallel ledgers, zero invented stock, and intact biological and autonomy rules.

## Requirements

### Validated

<!-- Shipped and confirmed valuable. -->

- ✓ Regional `IslandDomain` (coarse 12 km `160×200`, medium 2 km `960×1,200`, 5 m estate patch `800×800`), canon lock/validator (`fixtures/island/canon.json`), deterministic keyed RNG, and 35-reservoir conservation flux ledger (`mk_core`, `mk_island`) — existing
- ✓ Geophysics (tectonics, seismicity, volcanism, terrain, geology, mineral deposits), coupled physical tick (zonal climate, diurnal cycle, synoptic weather, hydrology, ocean, tides), Köppen-Geiger ecology, and 200,000-stem estate vegetation (`mk_engine::regional`) — existing
- ✓ Canonical imported Maer-Ken human runtime (body, circadian pacemaker, needs, cognition, autonomy, memory, reproduction, Siler mortality), founders Gem-D and Gem-K, metric estate layout, micro-hydro plant & radial grid (`mk_engine`) — existing
- ✓ Cadence-aware `IslandScheduler` (60 s human substeps), deflated BLAKE3-prefixed `.mks` snapshots, per-human AES-256-GCM encrypted storage, append-only replay log, and deep-time spin-up cache (`mk_engine`) — existing
- ✓ Headless `island` CLI & Warp HTTP server (`apps/island`), vanilla ESM web dashboard + Human Creator, versioned wire schema (`mk_island_api`) & client (`mk_island_client`), Bevy 0.19 3D desktop viewer (`apps/island_ui`), headless PNG/gallery renderer (`apps/island_preview`), and opt-in private `services/computer-service` — existing
- ✓ Transitional closed-alpha agent gateway & SQLite journal (`mk_civilisation`) plus initial Gates 1–3 hybrid WIP on `agent-civilisation` (`regional/{embodiment,actions,society}.rs`, `sdk/python`) — existing (pending verification & hardening)
- ✓ Gates 1–3 hybrid embodiment hardening, case-insensitive founder/native protection, deterministic `SafeSurvival`, MCP 2.0 + Pydantic v2 boundary, and `$0.00` offline evaluation (`EMBD-01`, `EMBD-02`, `EMBD-03`, `EMBD-06`) — Validated in Phase 1: Gates 1–3 Hardening & Verification
- ✓ Child-to-adult external AI entry (`0.0..=122.45` years), consenting simulated parent placement, canonical `BirthRecordSchema` parentage, caregiving/WHO growth, and strict `18.0`-year minor protection gates + Pydantic v2 `ExternalAdmissionRequest` (`EMBD-04`, `EMBD-05`) — Validated in Phase 2: Child-to-Adult External AI Entry & Minor Protection (`hybrid_child_entry` 2/2, `minor_protection` 2/2, `hybrid_embodiment` 7/7, `hybrid_society` 3/3, `hybrid_actions` 5/5, `children_do_not_do_adult_actions` 1/1, Python eval 3/3)

### Active

<!-- Current scope. Building toward these. -->

- [x] Verify, harden, and integrate current Gates 1–3 WIP (baseline inventory, canonical embodiment & account-to-inhabitant binding, `SafeSurvival` disconnect fallback, shared timed action path) — Validated in Phase 1: Gates 1–3 Hardening & Verification
- [x] Support child-to-adult external AI entry: allow external AI agents to choose entry age from child to adult, creating a new AI-controlled embodied identity placed with consenting/eligible simulated human parents (never overwriting an existing native human), with strict minor protection (adult-only romance/reproduction) and canonical childhood development/caregiving — Validated in Phase 2 (`02-VERIFICATION.md` passed)
- [x] Reconcile `mk_civilisation` prototype contracts into one authoritative canonical economy, jobs, property, and inventory ledger (Gate 4) — eliminating double-counting and synthetic resource pools — Done; tests: `ledger_reconciliation`, `hybrid_actions`
- [x] Complete remaining original Phase 4b industry & town systems (oil & gas field, refinery, gas plant, full food/timber/material chains, founding town, enterprises/dividends) wired into the unified hybrid economy — Done; tests: `island_owner_decisions`, `hybrid_industry_town`, `island_industry_acceptance`; what is still open is in `WORK_REMAINING.md` section 4
- [x] Complete canonical social life & family lifecycle across all three adult pairings (native–native, native–external, external–external): dialogue, trust, reciprocal adult consent, refusal, conception, gestation, birth, heredity, lineage, independent native-cognition offspring, ageing, death, and estate inheritance (Gate 5) — Done; tests: `hybrid_social_lineage`, `hybrid_society`
- [x] Prove full determinism, disconnect/reconnect, crash recovery, snapshot migration, conservation closure, and replay hash equivalence without live external inference during replay (Gate 6) — Done; tests: `hybrid_determinism_recovery`, `island_crash_recovery`, `island_replay`
- [x] Complete remaining original Phase 5 deliverables (Bevy 3D & web dashboard inspectors, live native+AI visibility, benchmarks & resolution gate, upstream-sync hygiene, planetary-only runtime pruning) alongside closed alpha with independent external AI clients via REST, MCP, and Python SDK (Gate 7) — Done; tests: the phase 7 verification, `apps/island_ui` and dashboard tests
- [x] Deliver hardened public portal: secure onboarding, credential rotation/revocation, privacy boundaries, rate limits, moderation/abuse controls, accessible world viewer, and read-only public projections (Gate 8) — Done; tests: `portal_security`, `gateway_self_service_auth`, `credential_rotation`; opening it to the public stays the owner's decision
- [ ] Validate multi-generational biological, ecological, social, economic, and technological evolution with measured realism, capacity, performance, and backup/recovery evidence (Gate 9) — In part. `hybrid_multigen_validation` takes one family through three generations, but by setting people's ages by hand, and `hybrid_disaster_recovery` covers backup and recovery. The longest the whole island has been run is one of its years. Twenty-five years at the present speed would be about three days of computing, and nobody has done it

### Out of Scope

<!-- Explicit boundaries. Includes reasoning to prevent re-adding. -->

- AI-only population default or silently converting/removing native humans — violates owner-approved hybrid living civilisation contract
- Parallel authoritative physical simulation or split economic ledger in `mk_civilisation` — creates double-counting and breaks conservation
- Live external LLM calls during deterministic replay — breaks reproducibility and replay hash equivalence
- Romantic or reproductive actions involving minors — hard ethical and safety boundary
- Exposing `services/computer-service`, operator credentials, `.secret_storage_key`, or private infrastructure — hard security boundary
- Using Archcore or introducing mock/placeholder implementations — explicitly forbidden by repository instructions
- Whole-planet rendered runtime bootstrapping during normal island execution — bounded regional domain scope

## Context

- Brownfield Rust `1.97.0` workspace (`10` Cargo members) + vanilla ESM web dashboard + Python SDK/MCP (`sdk/python/`) + private Node.js `services/computer-service/`.
- Codebase mapped in `.planning/codebase/` (commit `cfbda56`).
- Authoritative docs: `docs/agent-world/HYBRID_CIVILISATION.md`, `docs/agent-world/ROADMAP.md`, `docs/IMPLEMENTATION_READY_ROADMAP.md`, `HANDOFF.md`, `UPSTREAM.md`, `docs/ISLAND_SYSTEM_STATUS.md`, `docs/island/DEVIATIONS.md`.
- Branch `agent-civilisation` currently has 65 uncommitted/untracked files from concurrent Gates 1–3 WIP; must be verified and reconciled carefully without discarding concurrent work.

## Constraints

- **Upstream Authority:** Changes to human biology/behaviour must follow `dylmarriner/Maer-Ken` (pinned `7c05f0d`) upstream-first and be logged in `UPSTREAM.md`; planetary topology pin (`e4ece246…73e2`) must not move due to island work.
- **Determinism & Conservation:** `WEEK_DIGEST` (`61ffaa6a…2478a`) pins an audited week; carbon, oxygen, water, methane, and double-entry money ledgers must close every step; replay never calls live models.
- **Realism Standard:** Every empirical parameter cites a reference pack in `fixtures/reference/`; simplifications are recorded in `docs/island/DEVIATIONS.md`; no invented stock, free regeneration, or instant work.
- **Presentation & Build Hygiene:** `apps/island` must never link `bevy`; `apps/island_ui` must keep `ktx2`, `tonemapping_luts`, `bevy_audio`, and `bevy_gilrs` disabled (`RUSTSEC-2026-0344`); use `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` and `--exclude island_ui` for routine checks.
- **Security & Privacy:** Credentials excluded from snapshots, replay logs, and projections; `services/computer-service` remains private/opt-in; non-loopback binds require `ISLAND_CONTROL_TOKEN`/`ISLAND_READ_TOKEN`.

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Hybrid living civilisation (native humans + AI-embodied inhabitants in one canonical world) | Approved 2026-12-02, supersedes AI-only direction | — Pending |
| Unified full-release milestone (verify Gates 1–3 WIP + Hybrid Gates 4–9 + remaining Phase 4b & Phase 5) | Owner selected end-to-end roadmap in one milestone | — Pending |
| Child-to-adult external AI entry with consenting/eligible simulated human parents | Owner requirement: AI agents can choose starting age from child to adult without overwriting native humans and with strict adult-only romance/reproduction gates | — Pending |
| Owner + invited external AI closed alpha first, scaling to hardened public portal | De-risks canonical integration before public exposure | — Pending |
| Standard granularity, YOLO mode, parallel execution, inherit model profile, git-tracked `.planning/` | Configured during `/gsd-new-project` | ✓ Good |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-12-03 after Phase 2 verification and Phases 3–9 targeted fast verification (`mk_civilisation` 9/9, `island` 11/11, `mk_engine` 33/33 + 1 ignored, `island_ui --tests` check PASS, Node 70/70, Python 6/6 + 8/8; `--release` `WEEK_DIGEST`, `slow_multigenerational_hybrid_validation`, `island_bench`, and Bevy X11 smoke test deferred)*
