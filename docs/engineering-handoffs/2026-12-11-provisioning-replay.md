# Provisioning replay boundary — 2026-12-11
Provisioning now checkpoints at the same 64-command boundary as other writers and checks conservation before commit.
Verified: cargo test --locked --offline -p mk_civilisation --test bounded_replay -j 2 (4 passed); git diff --check.
Remaining: full canonical engine replay/hash, dependency advisories, hybrid integration and upstream CI. This is transitional store coverage only.
