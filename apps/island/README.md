# Island backend

[Maer-Ken World](../../README.md) · [Workspace map](../../docs/architecture/repository.md) · [Agent instructions](../../AGENTS.md)

Drives the regional engine and serves the browser dashboard and typed HTTP clients.

| Find | Source |
| --- | --- |
| Build targets and dependencies | [Cargo.toml](Cargo.toml) |
| Entry point | [src/main.rs](src/main.rs) |
| Engineering guide | [Owning reference](../../docs/island/DEPLOYMENT.md) |

## Change and verify

Change route handling in the server, not in the browser. Keep snapshot and replay compatibility when changing runtime state.

From the repository root:

```bash
cargo test --locked -p island
```

## Runtime and HTTP

The [serve module](src/serve/) owns routes and projection. The dashboard is served with the backend; installed binaries can also serve or export the frontend separately. See [deployment](../../docs/island/DEPLOYMENT.md) for supported topology and token configuration.

The first readiness check is `GET /api/world`; verify the response contains the clock. For people, start at [population.rs](src/population.rs). Back up the human storage key alongside encrypted state; the snapshot and command log alone are not sufficient for data recovery.
