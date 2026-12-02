# Island backend · local instructions

Read [root instructions](../../AGENTS.md) first. Use the [local entry map](README.md).

Change route handling in the server, not in the browser. Keep snapshot and replay compatibility when changing runtime state. Run `cargo test --locked -p island` and the relevant higher-tier checks in the [validation guide](../../docs/development.md). Do not claim cross-component acceptance from package tests alone.
