---
phase: 02-child-to-adult-external-ai-entry-minor-protection
plan: 01
subsystem: embodiment-and-caregiving
tags: [rust, embodiment, child-entry, parenting-consent, who-growth, determinism]
requires: [01-01]
provides:
  - Child-to-adult external AI admission (0.0..=122.45 years) with brand-new biological body creation and founder/native name protection
  - ParentingConsentCommand, MinorParentPlacement, guardian_parent_ids on EmbodimentBinding, and IneligibleOrNonConsentingParent validation
  - WHO newborn-compatible height bound (45.0..=272.0 cm), pediatric weight scaling, and create_human_with_parent_placement
  - Canonical BirthRecordSchema parentage and deterministic IslandLife::apply_guardian_caregiving loop
affects:
  - crates/mk_engine/src/regional/embodiment.rs
  - crates/mk_engine/src/regional/create_human.rs
  - crates/mk_engine/src/regional/commands.rs
  - crates/mk_engine/src/regional/replay.rs
  - crates/mk_engine/src/regional/life.rs
  - crates/mk_engine/tests/hybrid_child_entry.rs
requirements-completed: [EMBD-04]
status: complete
completed: 2026-12-03
---

# Plan 02-01 Summary: Child-to-Adult External AI Entry & Consenting Parent Placement

## What Was Built
- **`crates/mk_engine/src/regional/embodiment.rs`**:
  - Exported `MINIMUM_ADULT_CONSENT_AGE_YEARS = 18.0` (aliased by `MINIMUM_EXTERNAL_ADULT_AGE_YEARS`) and `MINIMUM_PARENT_AGE_GAP_YEARS = 12.0` (L20–24).
  - Added `MinorParentPlacement`, `ParentingConsentCommand`, `AdmitExternalAccountRequest.minor_parent_placement`, `EmbodimentBinding.guardian_parent_ids`, `EmbodimentRegistry.parenting_consents`, and `EmbodimentError::IneligibleOrNonConsentingParent`.
  - Updated `EmbodimentRegistry::validate_against_humans` (L442–448+) to enforce `guardian_parent_ids.len() <= 2` and valid identifiers.
  - Added `IslandLife::set_parenting_consent` (L658–682+) and updated `IslandLife::admit_external_account` (L734–873) so `< 18.0` entrants require 1–2 unique living adult (`>= 18.0`) consenting parents at least `12.0` years older, spawn co-located with the primary parent, and receive canonical `BirthRecordSchema` parentage.
- **`crates/mk_engine/src/regional/create_human.rs`**:
  - Lowered `check_profile_fields` `height_cm` minimum from `50.0` to `45.0` cm (covering WHO newborns up to `272.0` cm).
  - Added `create_human_with_parent_placement` and `place_with_parent` to co-locate placed minors with their primary parent's grid and estate position without weakening outsider house checks.
  - Updated `finish_creating_human` to initialize `DevelopmentSnapshot::new(request.age_years)` and scale `body.weight_kg` via `growth::weight_fraction` for `< ADULT_AGE_YEARS` entrants.
- **`crates/mk_engine/src/regional/commands.rs` & `replay.rs`**:
  - Added `IslandCommand::SetParentingConsent(ParentingConsentCommand)` and replay dispatch in `replay.rs` (L598+).
- **`crates/mk_engine/src/regional/life.rs`**:
  - Added `IslandLife::apply_guardian_caregiving` (L4722–4792), invoked from `IslandLife::advance` (L4848), early-returning when `self.embodiments.is_empty()`, keeping dependents co-located with living guardians, and bounding hydration/nutrition needs when co-located with an able guardian.
- **`crates/mk_engine/tests/hybrid_child_entry.rs`**:
  - Added `child_to_adult_external_entry_requires_consenting_eligible_parents_for_minors` and `child_entrant_receives_caregiving_grows_and_replays_bit_identically`.

## Verification Results (Observed)
- `cargo fmt --all -- --check`: **PASS** (exit 0)
- `cargo test -p mk_engine --lib children_do_not_do_adult_actions`: **1/1 passed** (`0.00s`)
- `cargo test -p mk_engine --test hybrid_child_entry`: **2/2 passed**
- `cargo test -p mk_engine --test hybrid_embodiment`: **7/7 passed**
- `.venv/bin/python -m unittest scripts/tests/test_phase2_minor_protection.py scripts/tests/test_phase1_mcp_eval.py -v`: **3/3 passed** (`0.024s`)
