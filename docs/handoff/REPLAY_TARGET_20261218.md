# 2026-12-18 replay integration verification
Correct low-memory runner to execute the island_replay integration target, which contains replay equality assertions, rather than a library name filter.
Passed: shell syntax, runner contract (stub Cargo), git diff --check.
Pending: real offline Rust integration run, escrow regression, exact-head CI, release digest, multigenerational validation, capacity and rendering checks. No simulation changes.
