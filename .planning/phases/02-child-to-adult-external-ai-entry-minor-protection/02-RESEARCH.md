---
phase: 02-child-to-adult-external-ai-entry-minor-protection
researched: 2026-12-03
requirements: [EMBD-04, EMBD-05]
---

# Phase 2 Research: Child-to-Adult External AI Entry & Minor Protection

## 1. Current State & Codebase Findings

### External Admission & Age Gate (`crates/mk_engine/src/regional/embodiment.rs`)
- Currently defines `pub const MINIMUM_EXTERNAL_ADULT_AGE_YEARS: f64 = 18.0` (L20).
- `IslandLife::admit_external_account` (L639–646) unconditionally rejects `request.human.age_years < MINIMUM_EXTERNAL_ADULT_AGE_YEARS` with `EmbodimentError::UnderageExternalEmbodiment`.
- Existing regression test `crates/mk_engine/tests/hybrid_embodiment.rs:132–145` asserts that admitting a 17-year-old without consenting parent placement fails with `EmbodimentError::UnderageExternalEmbodiment`. Adding `#[serde(default)] pub minor_parent_placement: Option<MinorParentPlacement>` to `AdmitExternalAccountRequest` preserves this invariant: `< 18.0` with `None` continues to return `UnderageExternalEmbodiment`.

### Human Creation, WHO Growth & Household Placement
- `crates/mk_engine/src/regional/create_human.rs:212` enforces `height_cm` in `50.0..=272.0`, which rejects WHO 2006 newborn medians (`49.1 cm` girls, `49.9 cm` boys in `crates/mk_engine/src/humans/growth.rs:21–36`). Lowering the minimum bound to `45.0` cm covers term newborns without weakening upper bounds.
- `crates/mk_engine/src/regional/create_human.rs:266` blocks outsiders from spawning inside the founders' house (`is_house_space`). For a `< 18.0` minor placed with consenting parents who reside inside the estate house (e.g., founders Gem-D & Gem-K), placement must co-locate the child with their consenting parents' `GridPosition` and `EstatePosition` while keeping the outsider house ban intact for non-child admissions.
- `crates/mk_engine/src/humans/lifecycle.rs:295–306` already steps `development.age_years` and scales `body.height_cm` / `body.weight_kg` monotonically via `growth::growth_ratio(sex, age_before, age_after)` toward `ADULT_AGE_YEARS = 18.0` (leaving adults untouched).

### Canonical Parentage & Lineage (`crates/mk_engine/src/humans/mod.rs`, `lifecycle.rs`)
- `parent_agent_ids(human)` (`humans/mod.rs:288–298`) reads `schema.reproductive_systems.genetics_system.birth_records` matching `r.agent_id == human.agent_id()`.
- `relationship_between` (`humans/mod.rs:302–322`) derives `ConversationRelationship::ParentChild` and `Siblings` from `parent_agent_ids`. Writing a `BirthRecordSchema` for a child-admitted external inhabitant integrates them natively into family, dialogue, and lineage machinery.

### Minor Protection Gaps (`EMBD-05`)
- `crates/mk_engine/src/humans/autonomy.rs:43`: `MATURE_ACTION_AGE_YEARS = 16.0` currently gates `ActionKind::Intimacy` at `16.0` instead of `18.0`.
- `crates/mk_engine/src/humans/mod.rs:1225–1288` and `1520–1554`: `intimacy_requests` and `apply_intimacy` do not enforce `age_years >= 18.0` on initiator or target.
- `crates/mk_engine/src/humans/lifecycle.rs:1116–1155`: `attempt_conception` checks biological `is_reproductively_eligible` (pubertal fecundity) without enforcing `>= 18.0`. Enforcing `>= 18.0` directly in `attempt_conception` and `apply_intimacy` preserves existing biological fecundity unit tests while guaranteeing the hard consent gate (and must be logged in `UPSTREAM.md`).
- `crates/mk_engine/src/regional/society.rs:830–1330`: `apply_society_action` only calls `require_living_inhabitant`; all 15 `SocietyAction` variants lack an `>= 18.0` adult-contract check.
- `crates/mk_engine/src/regional/actions.rs`: `TimedActionRequest::WorkEnterpriseShift` lacks an `>= 18.0` adult-contract check.
- `sdk/python/maer_schema.py`: does not yet expose `ExternalAdmissionRequest` enforcing entry age `0.0..=122.45` and `minor_parent_ids` rules.

## 2. Determinism & `WEEK_DIGEST` Invariance
- Founders Gem-D and Gem-K are adults (`> 18.0`). Caregiving passes and minor-consent gates are strictly no-ops when all inhabitants are `>= 18.0` and `embodiments` is empty, preserving `WEEK_DIGEST` (`61ffaa6a…2478a`) and planetary topology (`e4ece246…73e2`) bit-identically.
