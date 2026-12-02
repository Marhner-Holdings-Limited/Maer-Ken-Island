---
phase: 02-child-to-adult-external-ai-entry-minor-protection
plan: 02
subsystem: minor-protection-and-schema
tags: [rust, minor-protection, autonomy, society, pydantic-v2, eval]
requires: [02-01]
provides:
  - Strict 18.0-year consent gate across autonomy, intimacy_requests, apply_intimacy, and attempt_conception
  - SocietyError::MinorContractForbidden and require_adult_for_contract (>= 18.0) on adult-only SocietyAction variants and OfferEmployment candidates
  - TimedActionError::MinorContractForbidden on TimedActionRequest::WorkEnterpriseShift
  - UPSTREAM.md Phase 2 divergence entry for ADULT_CONSENT_AGE_YEARS = 18.0
  - Pydantic v2 ExternalAdmissionRequest schema and $0.00 offline Phase 2 eval dataset/unittest
affects:
  - crates/mk_engine/src/humans/autonomy.rs
  - crates/mk_engine/src/humans/mod.rs
  - crates/mk_engine/src/humans/lifecycle.rs
  - crates/mk_engine/src/regional/society.rs
  - crates/mk_engine/src/regional/actions.rs
  - crates/mk_engine/tests/minor_protection.rs
  - UPSTREAM.md
  - sdk/python/maer_schema.py
  - fixtures/eval/phase2_minor_protection_dataset.json
  - scripts/tests/test_phase2_minor_protection.py
requirements-completed: [EMBD-05]
status: complete
completed: 2026-12-03
---

# Plan 02-02 Summary: Strict 18.0-Year Minor Protection Gates & Schema Evaluation

## What Was Built
- **`crates/mk_engine/src/humans/autonomy.rs`**:
  - Defined `pub const ADULT_CONSENT_AGE_YEARS: f64 = 18.0;` (L45) and updated `age_substitute` (L66) to substitute `ActionKind::Intimacy` with `ActionKind::SocialApproach` whenever `age_years < ADULT_CONSENT_AGE_YEARS` (preserving `MATURE_ACTION_AGE_YEARS = 16.0` for `ActionKind::Harm`).
- **`crates/mk_engine/src/humans/mod.rs`**:
  - Updated `intimacy_requests` (L1229, L1247) to skip initiators and exclude targets under `ADULT_CONSENT_AGE_YEARS`.
  - Updated `apply_intimacy` (L1530–1531) to fail closed when either initiator or target has `age_years < ADULT_CONSENT_AGE_YEARS`.
- **`crates/mk_engine/src/humans/lifecycle.rs`**:
  - Updated `attempt_conception` (L1123–1124) to return `false` immediately whenever either mother or father has `age_years < ADULT_CONSENT_AGE_YEARS`.
- **`crates/mk_engine/src/regional/society.rs`**:
  - Added `SocietyError::MinorContractForbidden` (L265) and `require_adult_for_contract` (L847–861+) enforcing `MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0` on actor contracts (L875) and `OfferEmployment` `candidate_id` (L1290), while permitting adult-to-minor allowance `TransferMoney`.
- **`crates/mk_engine/src/regional/actions.rs`**:
  - Added `TimedActionError::MinorContractForbidden` (L447) and gated `TimedActionRequest::WorkEnterpriseShift` on `age_years >= MINIMUM_ADULT_CONSENT_AGE_YEARS` (L1322–1326).
- **`UPSTREAM.md`**:
  - Logged `## Hybrid Civilisation Phase 2 divergences (2026-12-03)` (L458–460).
- **`sdk/python/maer_schema.py`, `fixtures/eval/phase2_minor_protection_dataset.json`, `scripts/tests/test_phase2_minor_protection.py`**:
  - Added `ExternalAdmissionRequest` (`ConfigDict(extra="forbid", allow_inf_nan=False)`, `age_years` in `0.0..=122.45`, `height_cm` in `45.0..=272.0`, `minor_parent_ids` required 1–2 unique IDs for `< 18.0` and forbidden for `>= 18.0`, founder name guard).
  - Created `$0.00` offline eval dataset (`phase2-v1`) and `Phase2MinorProtectionTests.test_offline_minor_protection_dataset`.
- **`crates/mk_engine/tests/minor_protection.rs`**:
  - Added `intimacy_and_conception_are_blocked_under_18_for_native_and_external` and `adult_only_society_contracts_and_enterprise_shifts_reject_native_and_external_minors`.

## Verification Results (Observed)
- `cargo fmt --all -- --check`: **PASS** (exit 0)
- `cargo test -p mk_engine --lib children_do_not_do_adult_actions`: **1/1 passed** (`0.00s`)
- `cargo test -p mk_engine --test minor_protection`: **2/2 passed**
- `cargo test -p mk_engine --test hybrid_child_entry`: **2/2 passed**
- `cargo test -p mk_engine --test hybrid_embodiment`: **7/7 passed**
- `cargo test -p mk_engine --test hybrid_society`: **3/3 passed** (`3.97s`)
- `cargo test -p mk_engine --test hybrid_actions`: **5/5 passed**
- `.venv/bin/python -m unittest scripts/tests/test_phase2_minor_protection.py scripts/tests/test_phase1_mcp_eval.py -v`: **3/3 passed** (`0.024s`)
