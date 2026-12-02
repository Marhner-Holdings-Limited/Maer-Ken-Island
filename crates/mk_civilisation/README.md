# Transitional agent gateway

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Contains gateway and world binaries, SQLite storage and adapters. It is not a substitute for the canonical engine.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/bin/maer-gateway.rs](src/bin/maer-gateway.rs) |
| Engineering guide | [Owning reference](../../docs/agent-world/README.md) |

## Change and verify

Test authorized and rejected requests. For storage changes, test upgrades and restore on copied data before claiming compatibility.

From the repository root:

```bash
cargo test --locked -p mk_civilisation
```
