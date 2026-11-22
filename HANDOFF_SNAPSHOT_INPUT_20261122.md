# Snapshot input validation handoff (2026-11-22)
- Branch: automation/snapshot-size-20261122; commit 4236751.
- Reject non-regular and over-256 MiB snapshot inputs before read; added sparse-file oversized-input regression.
- Verified: git diff --check passed. Rust formatter unavailable because rustup has no configured default; Cargo test attempted but status pending at handoff.
- Next: configure an existing local Rust toolchain without downloading; run cargo fmt and targeted test, then replay-hash suite. Review TOCTOU protection for concurrent path swaps before merge.
- No push, deployment or destructive migration.
