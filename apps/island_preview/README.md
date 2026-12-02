# Offline island previews

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Headless preview renderer for geophysics and seed galleries. Depends on core, engine and scenario crates, not the desktop renderer.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/main.rs](src/main.rs) |
| Engineering guide | [Owning reference](../../docs/ISLAND_SYSTEM_STATUS.md) |

## Change and verify

Check preview output against the intended scenario and seed; keep preview-only logic out of runtime tick code.

From the repository root:

```bash
cargo test --locked -p island_preview
```
