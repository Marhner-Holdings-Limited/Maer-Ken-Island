# Architecture and sources of truth

[Documentation](../README.md) · [Workspace dependency decision](decisions/0001-workspace-boundaries.md)

The island backend drives the regional engine and produces read models for the browser and desktop. The desktop can also launch the backend for local operation. The gateway remains transitional: shared data and types do not prove that every action uses the canonical scheduler.

| Concern | Implementation authority | Contract or evidence |
| --- | --- | --- |
| Ticks, physics and resources | [Regional engine](../../crates/mk_engine/src/regional/) | [Reference data](../../fixtures/reference/) and [deviations](../island/DEVIATIONS.md) |
| Native humans and founders | [Core types](../../crates/mk_core/src/human/) and [runtime](../../crates/mk_engine/src/humans/) | [Upstream rules](../../UPSTREAM.md) and [schema ownership](../canon/SCHEMA_TO_ENGINE_OWNERSHIP_MAP.md) |
| Scenarios | [Scenario types](../../crates/mk_island/src/scenario.rs) | [Default scenario](../../fixtures/island/default_scenario.json) |
| CLI, HTTP and snapshots | [CLI](../../apps/island/src/main.rs), [server](../../apps/island/src/serve/), [wire contract](../../crates/mk_island_api/src/wire.rs) | [Deployment and persistence](../island/DEPLOYMENT.md) |
| Gateway identity and SQLite | [Gateway entry point](../../crates/mk_civilisation/src/bin/maer-gateway.rs), [store](../../crates/mk_civilisation/src/store.rs) | [Gateway contract](../agent-world/GATEWAY.md), [credentials](../agent-world/CREDENTIALS.md) |
| Toolchain and packages | [Workspace](../../Cargo.toml), [lockfile](../../Cargo.lock), [Rust pin](../../rust-toolchain.toml) | [Dependency policy](../../scripts/check-repository.py) |
| Release and validation | [CI](../../.github/workflows/ci.yml), [deployment files](../../deploy/) | [Test tiers](../TESTING.md), [operations](../operations.md) |

Approved canon and roadmaps establish **required behavior**. Tests and implementation establish **observed behavior**. Record discrepancies; do not silently rewrite one to match the other. Treat tick order, snapshot formats, serialized fields and authorization as compatibility boundaries.
