# Intervention contracts

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Defines explicit intervention actions and their metadata without a dependency on the live engine or server.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/lib.rs](src/lib.rs) |
| Engineering guide | [Owning reference](../../docs/architecture/repository.md) |

## Change and verify

Review serialized compatibility, then test the engine consumer as well as this crate when changing contracts.

From the repository root:

```bash
cargo test --locked -p mk_interventions
```
