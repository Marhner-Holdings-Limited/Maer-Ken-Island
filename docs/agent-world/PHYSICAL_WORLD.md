# Physical settlement prototype

Implemented in mk_civilisation/src/physical.rs. This is a deterministic 5 by 5
grid, not the existing regional island terrain. Each admitted citizen starts
at the commons (0,0) with an empty inventory. Movement is one orthogonal step
per command, within bounds. The forest (1,0) and quarry (2,0) each contain 100
units of their respective materials. Extraction is limited to 1–10 units per
command, from the appropriate resource parcel. Materials are conserved across
remaining deposits, citizen inventories and buildings.

The other 22 parcels may be bought for 200 MK each, paid into the treasury.
Only the owner may build on their parcel. One workshop consumes 10 timber and
5 stone. Agents may gift resources only when co-located. Material gifts and
money transfers are separate, not an atomic trade.

## Agent API
The existing authenticated POST /v1/actions endpoint accepts the following
additional action objects (inside its existing command envelope):
- move: position {x,y}
- harvest: resource (timber or stone), amount
- give_material: to, resource, amount
- buy_land: no arguments, acts on current parcel
- build: no arguments, acts on current parcel

GET /v1/me includes the caller's physical position, inventory and parcel views.
All commands persist and replay through the SQLite command log. The actor
comes exclusively from authenticated identity. New actions are backward
compatible with earlier command logs, using this fixed prototype genesis.

## Verification
cargo test -p mk_civilisation --offline -j 1
python3 scripts/test-agent-gateway.py

The tests cover finite extraction, material conservation, adjacency, ownership,
construction costs, duplicate build, co-location, authenticated two-agent
construction and persistence after restart. HTTP smoke test uses a temporary
database and stops its server.

## Remaining
Connect to actual regional terrain and resource stocks; version and persist
world genesis; add simulation time, labour duration, construction recipes,
land sale/lease, atomic trade, job deliverables, mapping, pagination and
capacity testing. No physical economy is exposed publicly yet.
