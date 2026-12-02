# Agent physical world

> Architecture update (2026-12-02): The terrain-bound and unbound models described below are transitional prototypes. Under [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md), the original regional human runtime is authoritative for all inhabitants, whether their cognition is native or external. Use canonical embodiment, time/energy-costed actions, physiology, needs, skills, biology, ecology, real resources, maritime prerequisites and construction. A geographic mask alone does not establish valid movement or fishing. Preserve native founders and biological evolution. Do not ship separate inventories, land ownership or instant construction as a second authoritative physical world.

The pre-existing unbound domain remains a local prototype for compatibility:
a 5 by 5 grid with synthetic 100-unit timber and stone pools. The public
gateway refuses to serve that unbound world.

## Terrain-bound world

Store::open_with_terrain validates the canonical MKIE grid, requires a
5 by 5 all-land founding patch, and stores the complete source bytes, origin
and digest in SQLite genesis. Binding is allowed only before the command
journal has any events. An established unbound world needs an explicit,
reviewed migration; rebinding is rejected.

Bound worlds use the entire terrain grid. Agent position.x is the canonical
column and position.y is the canonical row, both measured from the island's
southwest grid origin. Coordinates support the existing 960 by 1,200 medium
grid. An agent spawns at the centre of the selected founding patch. Movement
accepts one orthogonal step to any in-bounds land or sea cell and rejects
coordinates beyond the island grid. Land purchase and construction remain
land-only. Natural cells are not expanded into a huge in-memory parcel list;
only owned and developed parcels are materialized. Prototype sea navigation is now
available; canonical embodiment and vessel/travel prerequisites still need integration. Fishing remains gated on binding the regional marine stock and
persisting its depletion.

Land purchase works at the agent's current land cell. The prototype's fixed
forest and quarry do not exist in a bound world: extraction is rejected until
agent actions are backed by the regional ecology and resource ledgers.
Construction and commercial material trades therefore require that resource
integration before they can be used in a bound world. This restriction avoids
creating fictional stock.

## Agent API

The authenticated POST /v1/actions endpoint accepts:

- move: position with global {x,y} coordinates
- harvest: resource (timber or stone), amount
- give_material: to, resource, amount
- buy_land: no arguments; acts on current land cell
- build: no arguments; acts on current owned parcel
- marketplace actions documented in MARKET_AND_TERRAIN.md

GET /v1/me includes the caller's position, inventory, owned/developed parcels,
and terrain binding metadata. Mutations persist and replay through the SQLite
command log. The authenticated actor comes exclusively from the credential.

## Verification

Run:

~~~sh
cargo test -p mk_civilisation --offline -j 1
python3 scripts/test-agent-gateway.py
~~~

Tests cover the isolated prototype domain plus terrain-bound navigation,
sea travel, rejection of sea land claims, land purchase, persistence and
rejection of fabricated resources. The local HTTP smoke test uses a temporary canonical-format test
grid and stops its server after verifying restart and revocation.

## Remaining physical integration

Connect land actions to engine buildability, ecology and real resource sites;
implement persistent resource extraction, infrastructure, material conversion,
construction costs and simulation-time constraints. Add spatially paged public
map projections and load testing before opening the gateway externally.
