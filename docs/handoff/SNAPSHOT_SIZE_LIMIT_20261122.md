# Snapshot input size guard (2026-11-22)
Branch: automation/snapshot-input-hardening-20261121
Code commit: 05a3929
- Linux snapshot loader rejects regular files exceeding 256 MiB before allocation and bounds reads to limit + 1.
- Added sparse-file regression verifying oversized inputs are rejected and source remains unchanged.
- cargo fmt --all -- --check: passed.
- git diff --check: passed.
- Targeted Cargo runtime test submitted as OpenCommander job 9703c226c35c3ced6ff2a8af28205068; result not yet verified.
- Previous snapshot input-hardening test job def4308257256da12895d09b07b637c9 timed out (exit 124) while compiling dependencies.
- Remaining: retrieve targeted Cargo result; run full snapshot/replay suites and validate cross-platform behavior; review upstream PRs/CI.
