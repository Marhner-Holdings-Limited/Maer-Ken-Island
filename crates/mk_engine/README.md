# Regional simulation engine

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Runs regional physics, resources and the native human runtime. Uses core types, scenario inputs and intervention contracts.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/lib.rs](src/lib.rs) |
| Engineering guide | [Owning reference](../../docs/TESTING.md) |

## Change and verify

For behavioral changes, preserve tick ordering and audit conservation, replay and reference acceptance independently.

From the repository root:

```bash
cargo test --locked -p mk_engine
```
