# Typed Rust client

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Reads the island HTTP API and decodes shared wire types without compiling a simulation.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/lib.rs](src/lib.rs) |
| Engineering guide | [Owning reference](../../apps/island/README.md) |

## Change and verify

Keep transport behavior here and shared shapes in the API crate. Test older backend responses before tightening contracts.

From the repository root:

```bash
cargo test --locked -p mk_island_client
```
