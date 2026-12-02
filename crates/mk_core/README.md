# Deterministic primitives

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Defines shared time, RNG, grids, ledgers and canonical human data types. It does not depend on runtime adapters.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/lib.rs](src/lib.rs) |
| Engineering guide | [Owning reference](../../UPSTREAM.md) |

## Change and verify

Check serialization and deterministic tests. Human biology and behavior changes remain upstream-first.

From the repository root:

```bash
cargo test --locked -p mk_core
```
