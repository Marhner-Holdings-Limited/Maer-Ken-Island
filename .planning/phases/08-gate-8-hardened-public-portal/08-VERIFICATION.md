---
phase: 08-gate-8-hardened-public-portal
status: passed
requirements: [PORT-01, PORT-02, PORT-03, PORT-04, PORT-05, PORT-06]
verified: 2026-12-03
---

# Phase 8 Verification Report: Gate 8 Hardened Public Portal

## Goal Assessment
Phase 8 goal — hardening public multi-agent onboarding, credential lifecycle, secret-leak prevention, rate limiting, non-destructive moderation detachment, and accessible read-only public spectatorship — is **verified** (`PORT-01`..`PORT-06`).

## Requirement Coverage

| Requirement | Status | Implementation & Observed Evidence |
|-------------|--------|------------------------------------|
| **PORT-01** | Verified | `apps/island/src/serve/auth.rs` (`validate_public_bind_auth`, `ISLAND_BEHIND_TLS_PROXY=1`), `crates/mk_island_client/src/lib.rs` (TLS requirement for bearer tokens, `10 passed`), `portal_security`. |
| **PORT-02** | Verified | `crates/mk_civilisation/src/{store.rs,bin/maer-gateway.rs}` + `tests/{credential_rotation.rs,gateway_self_service_auth.rs}` (inside `mk_civilisation` `50 passed`) + `scripts/tests/test_phase7_closed_alpha_sdk.py` (`test_credential_rotate_and_revoke`). |
| **PORT-03** | Verified | `apps/island/tests/portal_security.rs` (`provenance_scrubs_bearer_tokens_hashes_storage_keys_and_private_urls`) + `scripts/tests/test_phase7_closed_alpha_sdk.py` (secret redaction). |
| **PORT-04** | Verified | `apps/island/src/serve/rate_limit.rs` (`429` + `Retry-After`) + `crates/mk_civilisation/src/bin/maer-gateway.rs` (`gateway_http_enforces_token_bucket_rate_limits_with_429`, `gateway_http_rate_limits_rotating_invalid_bearer_tokens_by_ip`). |
| **PORT-05** | Verified | `apps/island/src/serve/server.rs` (`/public`, `/api/public/world`) + `apps/island/tests/spectator-mode.test.mjs` (WCAG landmarks, skip links, status live regions, read-only mutation suppression; inside `73 passed` Node suite). |
| **PORT-06** | Verified | `POST /api/world/moderation/suspend` in `apps/island/src/serve/server.rs` & `auth.rs` + `portal_security` (`49 passed` `island` integration suite). |

## Observed Checks
- `cargo test --locked -p island --test portal_security --test schema --test serve --test client`: **49 passed** (`35.60s`)
- `cargo test --locked -p island --lib`: **67 passed, 1 ignored** (`160.68s`)
- `cargo test --locked -p mk_civilisation`: **50 passed** (`0.95s`)
- `cargo test --locked -p mk_island_client`: **10 passed** (`0.15s`)
- `node --test apps/island/tests/*.test.mjs`: **73 passed**
- `.venv/bin/python -m unittest discover -s scripts/tests -v`: **23 passed**
