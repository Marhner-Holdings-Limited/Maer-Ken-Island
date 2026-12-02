# Island scenario domain

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Defines regional scenarios and validation using deterministic core primitives.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/scenario.rs](src/scenario.rs) |
| Engineering guide | [Owning reference](../../docs/IMPLEMENTATION_READY_ROADMAP.md) |

## Change and verify

Exercise default and invalid input when changing validation. Do not silently change existing scenario semantics.

From the repository root:

```bash
cargo test --locked -p mk_island
```
