# Maer-Ken Island engineering handoff (2026-11-21)
Branch: automation/snapshot-input-hardening-20261121
Code commit: db5fb9f
Scope: Linux snapshot reader opens with O_NONBLOCK|O_NOFOLLOW, rejects nonregular files, and adds FIFO regression. Preserve deterministic simulation logic.
Evidence: cargo fmt --all -- --check and git diff --check passed before commit. Targeted cargo test compilation was terminated by SIGTERM (signal 15), so runtime regression remains UNVERIFIED.
Remaining: run `cargo test -p mk_engine --test island_snapshot island_snapshot_refuses_fifo_without_waiting_for_writer --no-default-features`; run full snapshot and replay hash suites; review Linux platform support; inspect PRs/CI and canon locks. Do not merge without green tests.
Blocker: amd offline; this is a separate clean checkout from upstream HEAD 19a2d36, not the offline amd worktree.
