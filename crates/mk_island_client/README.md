# Typed Rust client

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Reads the island HTTP API and decodes shared wire types without compiling a simulation.

When a bearer token is configured, the client requires HTTPS unless the HTTP
origin uses a literal loopback IP address. For local servers use
`http://127.0.0.1:8080` or `http://[::1]:8080`, not `http://localhost:8080`;
use a TLS-terminating proxy for remote authenticated access. Anonymous remote
HTTP remains supported.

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
