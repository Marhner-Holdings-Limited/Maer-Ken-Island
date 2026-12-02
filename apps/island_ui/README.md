# Desktop island viewer

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Bevy desktop application. In remote operation it consumes the same wire types and typed HTTP client as other consumers.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/main.rs](src/main.rs) |
| Engineering guide | [Owning reference](../../docs/island/RENDER_STACK.md) |

## Change and verify

Check both island and estate frames and synthetic input. Compile success is not rendering evidence.

From the repository root:

```bash
cargo test --locked -p island_ui
```
