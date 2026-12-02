# Island wire contract

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Defines shared Serde shapes for HTTP consumers without pulling in the runtime.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/wire.rs](src/wire.rs) |
| Engineering guide | [Owning reference](../../docs/architecture/repository.md) |

## Change and verify

Test deserialization of older responses. Avoid dependencies on engine types, server internals or rendering.

From the repository root:

```bash
cargo test --locked -p mk_island_api
```
