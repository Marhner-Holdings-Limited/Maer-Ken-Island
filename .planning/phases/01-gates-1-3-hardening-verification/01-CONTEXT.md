# Phase 1: Gates 1–3 Hardening & Verification - Context

**Gathered:** 2026-12-03
**Status:** Ready for planning
**AI Design Contract:** `.planning/phases/01-gates-1-3-hardening-verification/01-AI-SPEC.md`

<domain>
## Phase Boundary

Verify and harden the in-flight hybrid embodiment foundation (`agent-civilisation` Gates 1–3 WIP) covering `EMBD-01`, `EMBD-02`, `EMBD-03`, and `EMBD-06`:
- `CognitionProvider::{Native, External}` account-to-inhabitant decoupling and `embodiment_bindings` SQLite migration.
- Native autonomy preservation (including founders Gem-D and Gem-K).
- Deterministic `DisconnectFallbackPolicy::SafeSurvival` on tick deadlines and idempotent reconnects.
- External MCP Python SDK 2.0 (`MCPServer`) + Pydantic v2 boundary and `$0.00` offline reference dataset CI evaluation.
- Zero `WEEK_DIGEST` (`61ffaa6a…2478a`) or planetary topology (`e4ece246…73e2`) drift.

</domain>

<decisions>
## Implementation Decisions

### Working Tree & WIP Reconciliation
- Verify and harden Gates 1–3 WIP in place; stage and commit only Phase 1-scoped files cleanly after all verification checks pass. Never overwrite or discard concurrent uncommitted work.
- Leave untracked tool/graph directories (`.claude/`, `.omg/`, `graphify-out/`, `.planning/graphs/`) completely untouched and unstaged.
- Keep early Gate 4/5 WIP already in the working tree (`crates/mk_engine/src/regional/society.rs`, `crates/mk_engine/tests/hybrid_society.rs`, `crates/mk_civilisation/tests/ledger_reconciliation.rs`) compiling and passing without expanding Phase 1 scope into Gate 4/5 feature changes.

### Embodiment Hardening, Native Protection & `SafeSurvival`
- Token rotation preserves `embodiment_bindings` and `ActiveConnected`/`ActiveDisconnected` state with zero duplication; revocation transitions binding to `EmbodimentState::Revoked` while keeping the living biological human alive under deterministic `SafeSurvival` (never deleting or killing the body).
- External commands targeting any `Native` inhabitant (including founders Gem-D and Gem-K, case-insensitive) or submitting disallowed intents (`WebSearch`, `SendEmail`, `Intimacy`, `Harm`) fail closed deterministically without mutating world state, leaving native autonomy untouched.
- `DisconnectFallbackPolicy::SafeSurvival` is strictly tick-driven with zero wall-clock dependencies (`Instant`/`SystemTime`) inside engine state so fallback is speed-independent and replay-identical.
- Reconnects are idempotent (rebinding existing living inhabitant with `starter_grant_issued = true` preserved); conflicting `inhabitant_id` or re-admitting a revoked/deceased account fails closed.

### External SDK / MCP 2.0 Scope & Verification Gates
- Upgrade `sdk/python/maer_mcp.py` and `sdk/python/requirements-mcp.txt` to MCP Python SDK 2.0 (`mcp>=2.0,<3.0`, `MCPServer`) + Pydantic v2 (`pydantic>=2.10,<3.0`) strict validation per `01-AI-SPEC.md`.
- Ship a `$0.00` deterministic offline reference dataset fixture (`>= 10` golden + adversarial cases) tested in CI with zero live LLM calls; keep Arize Phoenix optional/dev-only.
- Run the full local verification tier (`cargo fmt --all -- --check`, `cargo clippy --workspace --exclude island_ui --all-targets -- -D warnings`, `cargo test --workspace --exclude island_ui`, `WEEK_DIGEST` `island_life_acceptance`, `topology_hash_baseline`, `cargo tree -p island` Bevy-free check, and Python SDK/MCP/eval tests) with `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`.

### the agent's Discretion
All internal implementation details within the locked boundaries above (helper structure, error messages, test fixture organization) are at the agent's discretion.

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/mk_engine/src/regional/embodiment.rs`: `CognitionProvider`, `DisconnectFallbackPolicy::SafeSurvival`, `EmbodimentRegistry`, `ExternalActionIntent`, `MAX_RECENT_COMMAND_IDS = 1024`.
- `crates/mk_civilisation/src/store.rs`: `Store`, `embodiment_bindings` migration, `rotate_credential`, `revoke`, `bind_embodiment`.
- `sdk/python/maer_world.py` & `sdk/python/maer_mcp.py`: dependency-free REST client and stdio MCP adapter.

### Established Patterns
- Deterministic keyed RNG (`mk_core::rng::RngRegistry`), `BTreeMap`/`BTreeSet` for canonical state hashing, `blake3` replay/snapshot digests.
- Fail-closed snapshot validation and idempotent `command_id` deduplication.

### Integration Points
- `crates/mk_engine/src/regional/commands.rs`, `life.rs`, `replay.rs`, `actions.rs`
- `apps/island/src/serve/{projection,sim}.rs`
- `scripts/test-agent-mcp.py` and `scripts/tests/`

</code_context>

<specifics>
## Specific Ideas

- Follow `.planning/phases/01-gates-1-3-hardening-verification/01-AI-SPEC.md` for MCP 2.0 `MCPServer`, Pydantic v2 `ConfigDict(extra="forbid", allow_inf_nan=False)`, sanitized `ToolError`, and `$0.00` offline evaluation dataset.

</specifics>

<deferred>
## Deferred Ideas

- Child-to-adult external AI admission (`< 18.0` with consenting simulated parents) — Phase 2 (`EMBD-04`, `EMBD-05`).
- Full Gate 4 ledger reconciliation & Gate 5 social/family/consent/lineage — Phases 3–5.

</deferred>
