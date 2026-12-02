---
phase: 02-child-to-adult-external-ai-entry-minor-protection
status: passed
requirements: [EMBD-04, EMBD-05]
verified: 2026-12-03
---

# Phase 2 Verification Report: Child-to-Adult External AI Entry & Minor Protection

## Goal Assessment
Phase 2 goal — allowing external AI agents to enter as brand-new biological bodies at any biological age (`0.0..=122.45` years) with consenting eligible simulated parents for `< 18.0` entrants, canonical `BirthRecordSchema` parentage, caregiving, WHO growth, and strict `18.0`-year minor-protection gates across intimacy, conception, economic/employment contracts, and Pydantic v2 admission — is **verified** for all Phase 2 targets (`EMBD-04`, `EMBD-05`).

## Requirement Coverage

| Requirement | Status | Implementation & Observed Evidence |
|-------------|--------|------------------------------------|
| **EMBD-04** | Verified | `crates/mk_engine/src/regional/embodiment.rs` (`MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0`, `MINIMUM_PARENT_AGE_GAP_YEARS = 12.0`, `MinorParentPlacement`, `ParentingConsentCommand`, `IneligibleOrNonConsentingParent`, `set_parenting_consent`, `admit_external_account`, `validate_against_humans`), `crates/mk_engine/src/regional/create_human.rs` (`45.0..=272.0` cm height bound, `create_human_with_parent_placement`, `weight_fraction` pediatric scaling), `crates/mk_engine/src/regional/commands.rs` & `replay.rs` (`SetParentingConsent`), `crates/mk_engine/src/regional/life.rs` (`apply_guardian_caregiving`), verified by `hybrid_child_entry` (**2/2 passed**), `hybrid_embodiment` (**7/7 passed**), and `hybrid_actions` (**5/5 passed**). |
| **EMBD-05** | Verified | `crates/mk_engine/src/humans/autonomy.rs` (`ADULT_CONSENT_AGE_YEARS = 18.0` in `age_substitute`), `crates/mk_engine/src/humans/mod.rs` (`intimacy_requests`, `apply_intimacy`), `crates/mk_engine/src/humans/lifecycle.rs` (`attempt_conception`), `crates/mk_engine/src/regional/society.rs` (`MinorContractForbidden`, `require_adult_for_contract`), `crates/mk_engine/src/regional/actions.rs` (`WorkEnterpriseShift` age gate), `UPSTREAM.md` (`Hybrid Civilisation Phase 2 divergences`), `sdk/python/maer_schema.py` (`ExternalAdmissionRequest`), `fixtures/eval/phase2_minor_protection_dataset.json`, `scripts/tests/test_phase2_minor_protection.py`, verified by `minor_protection` (**2/2 passed**), `hybrid_society` (**3/3 passed**), `children_do_not_do_adult_actions` (**1/1 passed**), and Python eval (**3/3 passed**). |

## Observed Checks
- `cargo fmt --all -- --check`: **PASS** (exit 0)
- `cargo test -p mk_engine --lib children_do_not_do_adult_actions`: **1/1 passed** (`0.00s`)
- `cargo test -p mk_engine --test hybrid_child_entry`: **2/2 passed**
- `cargo test -p mk_engine --test minor_protection`: **2/2 passed**
- `cargo test -p mk_engine --test hybrid_embodiment`: **7/7 passed**
- `cargo test -p mk_engine --test hybrid_society`: **3/3 passed** (`3.97s`)
- `cargo test -p mk_engine --test hybrid_actions`: **5/5 passed**
- `.venv/bin/python -m unittest scripts/tests/test_phase2_minor_protection.py scripts/tests/test_phase1_mcp_eval.py -v`: **3/3 passed** (`0.024s`)

## Deferred Heavy / Release-Only Checks (Out of Fast Debug Scope)
- `--release` `WEEK_DIGEST` (`slow_a_week_on_the_island_matches_the_reference_packs`)
- `slow_multigenerational_hybrid_validation` (`#[ignore]`)
- `island_bench` capacity benchmark
- Bevy X11 render/interaction smoke test
