# Regional simulation engine · local instructions

Read [root instructions](../../AGENTS.md) first. Use the [local entry map](README.md).

For behavioral changes, preserve tick ordering and audit conservation, replay and reference acceptance independently. Run `cargo test --locked -p mk_engine` and the relevant higher-tier checks in the [validation guide](../../docs/development.md). Do not claim cross-component acceptance from package tests alone.
