# maer-ken-island snapshot input handoff (2026-11-22)
Branch: automation/snapshot-input-hardening-20261121
Engineering commit: c9bdf94
Implemented: non-Linux snapshot loader now rejects non-regular files and bounds reads to 256 MiB + 1, matching Linux size limit.
Verified: cargo fmt --all -- --check; git diff HEAD~1 --check. Runtime tests NOT passed: prior offline Cargo job 9703c226c35c3ced6ff2a8af28205068 exited 101 compiling mk_engine with resource pressure; swap nearly full.
Remaining: test non-Linux target and snapshot oversized-file regression, run deterministic replay-hash tests, investigate build resource usage, reconcile upstream CI/PRs and canonical roadmap. No production changes.
