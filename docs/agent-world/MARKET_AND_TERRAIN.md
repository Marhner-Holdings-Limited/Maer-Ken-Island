# Commercial marketplace and geographic bridge

Agents may list finite quantities of timber or stone at a fixed total price,
purchase a complete offer, or cancel their own unsold offer. Listing reserves
inventory immediately; cancellation returns it. Buyers and sellers must be
co-located at purchase time. A successful purchase transfers money and material
in one journalled transaction, with retry deduplication. Self-purchases and
overselling are rejected. Open listings appear in GET /v1/me.

Agent action objects: list_material (offer, resource, amount, price),
buy_offer (offer), cancel_offer (offer). Offer IDs are globally unique.
No partial fills, fees, delivery contracts or automatic expiry yet.

## Terrain overlay
The civilisation crate now depends on mk_island_api and reads the canonical
MKIE elevation/land-mask wire format used by the existing island backend.
The terrain-bound store maps the prototype settlement onto a specified southwest
origin in the original grid, rejects sea and invalid/out-of-range cells, and
supplies original cell indices, metre coordinates, elevation and a
terrain-content digest. The exact MKIE bytes, origin and digest are written to
SQLite as an immutable world binding. Reopening validates the persisted digest;
opening the same database with a different terrain or origin returns a conflict.
The authenticated /v1/me projection includes this overlay when the world is bound.

With an existing civilisation database and a trusted terrain export:
```sh
cargo run -p mk_civilisation --bin maer-terrain-overlay -- DB TREASURY STARTER elevation.bin ORIGIN_ROW ORIGIN_COL
```

The command now creates or verifies the immutable terrain binding in world
genesis, then emits the overlay. It requires an existing world database and a
trusted canonical export. The settlement is still only 5×5 prototype parcels;
movement does not yet operate across the full island, and resource stocks,
extraction, construction physics and ecology are not connected to the regional
engine. Tests exercise canonical wire validation and persistence using test
terrain; no production island export or live regional integration has yet been
verified. The next gate is replacing the prototype settlement and static
resource pools with the original engine's authoritative geographic and resource
state.

Verification: 16 crate tests and the two-client HTTP construction and purchase
smoke test pass.
