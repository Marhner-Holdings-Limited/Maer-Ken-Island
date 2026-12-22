---
phase: 08-gate-8-hardened-public-portal
plan: 01
subsystem: portal-security
tags: [auth, tls, rotation, rate-limit, wcag, spectator, moderation, port-01, port-02, port-03, port-04, port-05, port-06]
requires:
  - phase: 07-gate-7-closed-alpha-phase-5-viewers-benchmarks-pruning
    provides: Web dashboard, Python SDK, and IslandProjection HTTP routes
provides:
  - Reverse-proxy TLS and non-loopback ReadAuth/ControlAuth enforcement
  - Self-service BLAKE3 credential rotation/revocation and per-IP/per-account 429 rate limiting
  - WCAG-accessible read-only /public spectator viewer and zero-disruption moderation detachment
affects: [phase-09]
tech-stack:
  added: []
  patterns: [token-bucket-rate-limiter, safe-survival-moderation-detach, read-only-public-spectator]
key-files:
  created:
    - apps/island/src/serve/auth.rs
    - apps/island/src/serve/rate_limit.rs
    - apps/island/tests/portal_security.rs
    - apps/island/tests/spectator-mode.test.mjs
    - crates/mk_civilisation/tests/credential_rotation.rs
    - crates/mk_civilisation/tests/gateway_self_service_auth.rs
  modified:
    - apps/island/src/serve/server.rs
    - crates/mk_civilisation/src/bin/maer-gateway.rs
    - crates/mk_island_client/src/lib.rs
key-decisions:
  - "Require TLS (or explicit reverse-proxy TLS flag) for non-loopback bearer tokens and disable ReadAuth::Open/LoopbackOnly off-host"
  - "Moderation suspension detaches external control to SafeSurvival without killing or corrupting the living biological body"
requirements-completed: [PORT-01, PORT-02, PORT-03, PORT-04, PORT-05, PORT-06]
completed: 2026-12-03
---

# Phase 8 Summary: Gate 8 Hardened Public Portal

Verified `PORT-01`..`PORT-06` across `apps/island/tests/portal_security.rs`, `apps/island` `--lib` (`67 passed`), `mk_civilisation` (`50 passed` including `credential_rotation` & `gateway_self_service_auth`), `mk_island_client` (`10 passed`), `apps/island/tests/spectator-mode.test.mjs` (`73 passed` total Node tests), and Python `scripts/tests` (`23 passed`).
