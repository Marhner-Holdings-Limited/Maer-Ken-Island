# Snapshot journal boundary — 2026-12-15

Ported from `fix/gateway-bounded-replay-20261208` (`f07a263`, `cbadd11`, `0f73070`) onto
`agent-civilisation` at `1f5ef89`, rather than merging: `85fe358` had already centralised
command journalling in `record_command`, so the branch's per-writer checkpoint edits were
redundant and conflicted.

- `replay` now rejects a snapshot whose `seq` is neither 0 nor an existing `commands.seq`
  (`StoreError::Corrupt`); previously such a snapshot was trusted and replay skipped commands.
- `provision` now checks monetary and material conservation before commit, matching the other
  journal writers.
- Tests carried over unchanged: `gateway_commands_checkpoint_and_replay_without_duplicate_transfers`
  and `provisioning_alone_checkpoints_at_the_replay_boundary` (both already passed on the base),
  and `snapshot_cannot_skip_beyond_the_journal` (failed on the base, passes with the fix).

Verified: `cargo test --locked -p mk_civilisation` (all pass, `bounded_replay` 7/7);
`cargo clippy --locked -p mk_civilisation --all-targets -- -D warnings`; `cargo fmt --all -- --check`.
Not run: full workspace suite (exceeded the session's 30-minute limit). Transitional store
coverage only; no canonical-engine integration is claimed.
