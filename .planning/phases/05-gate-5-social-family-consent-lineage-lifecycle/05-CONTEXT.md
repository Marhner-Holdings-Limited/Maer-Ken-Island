# Phase 5: Gate 5 Social, Family, Consent & Lineage Lifecycle - Context

**Gathered:** 2026-12-03
**Status:** Complete
**Mode:** Autonomous audit & verification over committed implementation (`e1fabe2..48c1798`)

<domain>
## Phase Boundary

Deliver cross-provider adult social interaction (`SOCL-01`), reciprocal adult consent & refusal/withdrawal (`SOCL-02`), canonical non-explicit conception, 268-day gestation, birth, heredity & lineage (`SOCL-03`), default `CognitionProvider::Native` offspring (`SOCL-04`), and `DeceasedEstateHold` estate settlement (`SOCL-05`).

</domain>

<decisions>
## Implementation Decisions

### Cross-Provider Social & Consent Parity
- `crates/mk_engine/src/regional/social_lifecycle.rs` handles dialogue, trust, compatibility, courtship, reciprocal consent, refusal/withdrawal, and `DeceasedEstateHold` uniformly across `native–native`, `native–external`, and `external–external` adult pairings.
- Underage participants (`< 18.0`) and corrupted social snapshots fail closed.
- Naturally born offspring initialize as independent biological identities with `CognitionProvider::Native` by default and never inherit external credentials, prompts, memories, or accounts.
- Deceased inhabitants settle assets through `DeceasedEstateHold` and common estate inheritance rules (or bank/common estate if heirless).

</decisions>

<specifics>
## Specific Ideas

None.

</specifics>

<deferred>
## Deferred Ideas

None.

</deferred>
