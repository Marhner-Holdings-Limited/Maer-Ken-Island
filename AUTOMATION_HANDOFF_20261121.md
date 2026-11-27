# Maer-Ken Island engineering handoff (2026-11-21)
Branch: automation/snapshot-input-hardening-20261121
Code commit: db5fb9f
Scope: Linux snapshot reader opens with O_NONBLOCK|O_NOFOLLOW, rejects nonregular files, and adds FIFO regression. Preserve deterministic simulation logic.
Evidence: cargo fmt --all -- --check and git diff --check passed before commit. Targeted cargo test compilation was terminated by SIGTERM (signal 15), so runtime regression remains UNVERIFIED.
Remaining: run `cargo test -p mk_engine --test island_snapshot island_snapshot_refuses_fifo_without_waiting_for_writer --no-default-features`; run full snapshot and replay hash suites; review Linux platform support; inspect PRs/CI and canon locks. Do not merge without green tests.
Blocker: amd offline; this is a separate clean checkout from upstream HEAD 19a2d36, not the offline amd worktree.

## Latest iteration
Commit 88e4ca2 adds Linux symlink snapshot regression; cargo fmt and git diff --check passed. Cargo runtime job 6afe9ce1ef873f5ef6729a5449e8d51d leased at handoff, not yet passed. Next: collect result, FIFO and replay suites, reconcile amd and PR/CI. No push.

## 2026-11-22 relative symlink regression
Commit a7ea942 adds relative-target symlink refusal regression; cargo fmt --all -- --check and git diff --check passed. Targeted offline Cargo test submitted; result pending at handoff. Existing handoff edits preserved. Next: retrieve Cargo result, run FIFO/symlink/snapshot and deterministic replay suites, reconcile upstream PRs/CI and canonical roadmap. No push or merge.

## 2026-11-22 unix socket input regression
Commit e33fc42 adds Linux Unix socket snapshot rejection test; cargo fmt --all -- --check and git diff --check passed. Targeted offline Cargo test job 695ef02908e9e26345f2c132e72905bf pending; runtime success unverified. Next: collect Cargo output, full snapshot and replay hash tests, reconcile canon and upstream CI. No push.

## 2026-11-22 follow-up
Maer-Ken Island: 9ff5b93 fixes temporary snapshot cleanup on failed rename. Regression and Cargo validation submitted as job c2a0b3c2b244e2d2f0637bec3098118c; verify result and commit before claiming. No push. Next full snapshot/replay-hash tests, upstream CI and canon reconciliation.

## 2026-11-22 concurrent snapshot save hardening
Changed snapshot temp-file creation to atomic create_new with per-process unique sequence; write/sync failures clean temporary files. Regression for failed rename updated for unique temp naming. Rust format and whitespace checks submitted; targeted Cargo job 103d1f6884fd024d6de1d88c0afe23a5 pending until confirmed. No push/PR. Next: collect Cargo result, add concurrent writer regression, run snapshot/replay hash suite, reconcile upstream canon and CI.

## 2026-11-22 snapshot digest tampering regression
Added payload corruption regression verifying HashError and no mutation of rejected file. Rust fmt and whitespace checks submitted; Cargo targeted test job 362d0c692cacd0eccc9d09dcfd925a22 still pending verification. Confirm commit and Cargo before claiming pass. No push/PR. Remaining: full snapshot and deterministic replay suites, canonical architecture/CI/PR reconciliation, offline amd. Next: collect Cargo job and resolve failures.

## 2026-11-22 engineering iteration
2c0cd96: reject tampered digest prefix without modifying snapshot; cargo fmt and git diff --check passed. Targeted offline Cargo job fb0839637c0dfa43c44835139f35b1f9 pending. Remaining: Cargo runtime, replay-hash, upstream PR/CI and canonical roadmap. Next: retrieve Cargo result and address build pressure.

## 2026-11-22 truncated snapshot regression
Commit a26dcd3 adds digest-prefix and payload truncation rejection coverage, including non-mutation checks. cargo fmt and git diff --check passed. Targeted offline Cargo job 0589ff704269fde611c1e3eaa69e1092 pending; previous job fb0839637c0dfa43c44835139f35b1f9 timed out compiling mk_engine. No push/PR. Remaining: Rust runtime verification under memory constraints, replay hash equality, upstream CI/PRs, canonical roadmap and production invariants. Next: resolve Cargo compilation resources and execute snapshot/replay suites.

## 2026-11-22 snapshot input hardening
Commits 7063cf6 and follow-up Linux cfg commit reject symlink and nonregular snapshot inputs via Linux O_NOFOLLOW/O_NONBLOCK and metadata check; regression covers symlink refusal and target preservation. Rust fmt and whitespace passed. Cargo targeted job def4308257256da12895d09b07b637c9 pending; previous targeted job 0589ff704269fde611c1e3eaa69e1092 timed out compiling mk_engine with exhausted swap. No push/PR. Remaining: runtime tests, deterministic replay hashes, canon roadmap and upstream CI/PR review. Next: resolve Cargo memory pressure and run targeted suite.
