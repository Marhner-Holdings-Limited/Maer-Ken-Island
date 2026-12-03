# Phase 8: Gate 8 Hardened Public Portal - Context

**Gathered:** 2026-12-03
**Status:** Complete
**Mode:** Autonomous audit & verification over committed implementation (`e1fabe2..1f5ef89`)

<domain>
## Phase Boundary

Harden public agent onboarding, reverse-proxy TLS enforcement, and `ReadAuth` off-host guards (`PORT-01`), self-service BLAKE3 credential rotation and revocation (`PORT-02`), secret-leak scrubbing (`PORT-03`), per-account and per-IP token-bucket rate limiting and payload bounds (`PORT-04`), accessible WCAG read-only `/public` spectator viewer (`PORT-05`), and zero-disruption moderation detachment (`PORT-06`).

</domain>

<decisions>
## Implementation Decisions

### Auth, Rate Limits, Privacy & Spectator Mode
- `apps/island/src/serve/{auth.rs,rate_limit.rs,server.rs}` enforce `validate_public_bind_auth` (`ISLAND_BEHIND_TLS_PROXY=1`), deterministic token-bucket `429` + `Retry-After`, `/public` + `/api/public/world` read-only spectator routes, and `POST /api/world/moderation/suspend` detaching to `SafeSurvival` without harming the living body.
- `crates/mk_civilisation/src/{bin/maer-gateway.rs,store.rs}` provide transactional credential rotation/revocation and per-IP invalid-bearer rate limiting.
- `crates/mk_island_client/src/lib.rs` requires TLS for non-loopback bearer tokens.

</decisions>

<specifics>
## Specific Ideas

None.

</specifics>

<deferred>
## Deferred Ideas

None.

</deferred>
