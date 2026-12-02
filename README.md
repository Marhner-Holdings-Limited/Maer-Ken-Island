# Maer-Ken World

![Maer-Ken World banner with an abstract island contour study](docs/assets/branding/maer-ken.svg)

**A deterministic regional simulation of an island, its physical systems, and the people who live there.** Run the headless world, inspect it in your browser, or connect the Bevy desktop application.

[Quick start](#quick-start) · [Documentation](docs/README.md) · [Architecture](docs/architecture/repository.md) · [Contributing](CONTRIBUTING.md) · [Agent onboarding](docs/agents/onboarding.md)

| Explore | Start here |
| --- | --- |
| **The world** | [Regional engine](crates/mk_engine/README.md): weather, hydrology, ecology, materials and human runtime |
| **The interfaces** | [Headless backend](apps/island/README.md), [desktop](apps/island_ui/README.md), [offline previews](apps/island_preview/README.md) |
| **The evidence** | [System status](docs/ISLAND_SYSTEM_STATUS.md), [test tiers](docs/TESTING.md), [model deviations](docs/island/DEVIATIONS.md) |

> **Development branch:** The [approved hybrid architecture](docs/agent-world/HYBRID_CIVILISATION.md) preserves native autonomy and allows external agents to control only authorized inhabitants. The [gateway](crates/mk_civilisation/README.md) is transitional; isolated prototype behavior is not evidence of canonical integration.

## Quick start

Run from the repository root using the [pinned Rust toolchain](rust-toolchain.toml).

```bash
cargo build --locked -p island
cargo run --locked -p island --bin island -- serve --scenario fixtures/island/default_scenario.json --bind 127.0.0.1:8080
```

Open <http://127.0.0.1:8080/>. In another terminal:

```bash
curl --fail http://127.0.0.1:8080/api/world
cargo test --locked -p mk_island_api
python3 scripts/check-repository.py
```

## How it fits together

```mermaid
flowchart LR
    Scenario["Scenario and reference packs"] --> Engine["Regional engine"]
    Engine --> Backend["island: CLI and HTTP"]
    Backend --> Browser["Browser dashboard"]
    Backend --> Client["Typed Rust client"]
    Client --> Desktop["Bevy desktop"]
    Engine --> Preview["Offline preview renderer"]
    Wire["Shared wire types"] -.-> Backend
    Wire -.-> Client
```

| Directory | Responsibility |
| --- | --- |
| [apps](apps/) | Backend, desktop and offline preview entry points |
| [crates](crates/) | Simulation, wire contracts, client and transitional gateway |
| [fixtures](fixtures/) · [assets](assets/) | Scenarios, evidence packs and runtime assets |
| [services](services/computer-service/README.md) | Optional private Node bridge |
| [deploy](deploy/README.md) · [scripts](scripts/README.md) | Packaging and verification |

See [Development](docs/development.md) for validation, [Operations](docs/operations.md) for builds and recovery, [Security](SECURITY.md) for private reporting, and [Handoff](HANDOFF.md) for ongoing work.

[License: all rights reserved](LICENSE). No open-source license grant is declared.
