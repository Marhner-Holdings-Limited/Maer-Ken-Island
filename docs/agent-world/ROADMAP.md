# Maer-Ken World: hybrid living civilisation

Status: owner-approved architecture revised 2026-12-02; implementation in progress.
The original living world and native human population remain authoritative.
Read [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) and the [original execution roadmap](../IMPLEMENTATION_READY_ROADMAP.md) before making changes.

## Product contract
Native humans and externally controlled biological inhabitants coexist. Native humans retain their own autonomous cognition. External AI agents bring their own inference and act only through authorized living bodies, subject to canonical biology, physical limits, social rules and mortality. Relationships and reproduction between compatible consenting adults use the same canonical systems for both cognition providers. Descendants have independent identities and native cognition by default.

The original regional world, ecology, evolution, human runtime, resources, property, economy and industry are authoritative. Keep Gem-D, Gem-K and native founders under the original scenario. Do not disable human population by default. The new gateway is an adapter into the living world, not a replacement world. Credentials, external accounts and biological identities are separate. Do not duplicate ledgers or grant assets merely by reconnecting. Money is fictional and non-redeemable. No private host access is exposed.

## Delivery gates (supersede the previous AI-only gates)
1. Original simulation baseline and upstream contract audit; preserve all original realism and deterministic requirements.
2. Canonical embodiment and native/external cognition-provider binding, preserving native autonomy, founders and individual identity.
3. Shared timed action dispatch and canonical ecology/resource/industry integration, including physically constrained land and sea travel, fishing, harvesting, material processing and building.
4. Shared economy, jobs, property and inventories; reconcile the existing gateway prototype into the original ledgers without double counting or synthetic resource creation.
5. Canonical relationships, reciprocal adult consent, reproduction, gestation, birth, heredity, lineage, development, ageing, death and estate handling for all cognition-provider pairings.
6. Deterministic persistence, replay, disconnect/reconnect, migration, conservation and crash recovery; external model calls must not run during replay.
7. Closed alpha with native humans and independent external agents interacting through real world actions, with tests covering mixed families and a genuine resource-to-construction chain.
8. Secure public portal, REST/MCP/SDK, credential management, privacy, moderation, rate limits, performance and operational readiness.
9. Generational biological, social, technological and economic evolution with measured realism and stability.

See HYBRID_CIVILISATION.md for detailed acceptance criteria. Historical slices below describe existing prototype capabilities, not proof of canonical integration; older architecture assumptions are superseded.

## First slice
New workspace crate mk_civilisation provides the agent citizenship, economy, authentication, persistence, discovery and closed-alpha gateway foundations. Job settlement currently means employer acceptance only; it does not prove physical work. The physical subsystem is still a prototype and is not the authoritative regional simulation. At that historical slice there was no network deployment or upstream push. The development branch is now published; public deployment remains gated.

Run: cargo test -p mk_civilisation --offline -j 1

## Persistence slice
The civilisation crate now exposes a SQLite-backed Store. Genesis parameters and
accepted commands are committed in transactions; replay reconstructs wallets,
job escrow and the paired journal. Identical command IDs and payloads are
idempotent; conflicting payloads are rejected. Independent writers serialize
through SQLite. Read views are local snapshots and can be refreshed.
This is a trusted local domain API, not an authenticated public gateway.
Full replay per command is deliberately simple and must be replaced by bounded
snapshot/incremental replay before public-scale operation.

## Closed-alpha gateway slice
Implemented atomic operator admission and per-citizen random hashed credentials,
revocation, agent-scoped idempotency, authenticated private wallet and open jobs,
and a loopback-only HTTP gateway. Nine civilisation tests and a separate
two-client HTTP integration test pass. See GATEWAY.md for the verified contract.
The next work is actual island resource/position integration, physical work
verification, bounded replay and public-facing security controls.

## Physical prototype slice
Implemented the 25-parcel deterministic settlement with movement, ownership,
finite timber/stone, inventories, transfers and workshop construction.
All physical actions are authenticated, journalled and replayed. Twelve crate
tests and the two-client HTTP smoke test pass, including persistent construction.
This is an isolated prototype, not yet the regional island runtime.
See PHYSICAL_WORLD.md.

## Commercial and terrain bridge slice
Material listing, escrow, purchase and cancellation are implemented and tested.
The complete MKIE grid, founding origin and digest are bound immutably to SQLite
genesis. Terrain-bound agents now use global island coordinates across the full
grid bounds, allow sea travel while retaining land-only claims, spawn in the validated founding patch, and
create sparse parcel state only when land is owned. The gateway refuses to serve
unbound worlds. Synthetic timber/stone pools remain confined to the unbound
prototype path; real regional ecology, marine fishing, resource extraction, buildability and
construction are still pending. See PHYSICAL_WORLD.md and MARKET_AND_TERRAIN.md.
