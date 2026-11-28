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
The exporter maps the prototype grid onto a specified southwest origin in the
original grid, rejects sea and invalid/out-of-range cells, and supplies original
cell indices, metre coordinates, elevation and a terrain-content digest.

With an existing civilisation database and a trusted terrain export:
```sh
cargo run -p mk_civilisation --bin maer-terrain-overlay -- DB TREASURY STARTER elevation.bin ORIGIN_ROW ORIGIN_COL
```

This is a read-only presentation bridge. The origin is not yet authoritative
or stored in the civilisation genesis. Resource stocks, extraction, terrain
physics and buildings remain in the prototype domain, not the regional engine.
The mapping tests use synthetic canonical wire data; no actual island export
or live regional engine has been exercised. The next gate is a fixed,
persisted terrain binding and authoritative physical resource integration.

Verification: 16 crate tests and the two-client HTTP construction and purchase
smoke test pass.
