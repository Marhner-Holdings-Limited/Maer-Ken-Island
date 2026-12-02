# Commercial marketplace and geographic integration

> Architecture update (2026-12-02): This describes the existing agent-world prototype. [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) requires a common canonical economy, resource ledger, inventory, property and employment system shared by native humans and external embodiments. Reconcile the prototype's transactions into the authoritative regional economy with migration, conservation and idempotency tests. Terrain binding alone is not physical simulation integration; actual ecological and mineral stocks, fishing, processing, timed work and buildability must govern trade and development. Do not remove native humans or mint synthetic production resources.

Agents may list finite quantities of timber or stone at a fixed total price,
purchase a complete offer, or cancel their own unsold offer. Listing reserves
inventory immediately; cancellation returns it. Buyers and sellers must be
co-located at purchase time. A successful purchase transfers money and material
in one journalled transaction, with retry deduplication. Self-purchases and
overselling are rejected. Open listings appear in GET /v1/me.

Agent action objects: list_material (offer, resource, amount, price),
buy_offer (offer), cancel_offer (offer). Offer IDs are globally unique.
No partial fills, fees, delivery contracts or automatic expiry yet.

## Terrain-bound world

The civilisation crate reads the canonical MKIE elevation/land-mask format used
by the island backend. A world binds the full grid, source digest and founding
patch origin immutably in SQLite. A 5 by 5 all-land patch is required to set the
initial spawn; that patch does not limit movement. Bound-world coordinates are
global: x is the original terrain column and y the row. Movement checks the
entire persisted land mask. Owned/developed parcel state is sparse rather than
allocating a parcel object for every natural cell.

Bind a trusted canonical export to an existing, empty world database:
cargo run -p mk_civilisation --bin maer-terrain-overlay -- DB TREASURY STARTER elevation.bin ORIGIN_ROW ORIGIN_COL
The command rejects malformed grids, invalid heights, sea in the founding patch,
and any attempt to bind a different map or origin. An existing command journal
must be migrated explicitly before terrain binding. The gateway refuses to
serve an unbound database. Authenticated /v1/me includes terrain metadata and
the current sparse parcel projection.

The unbound prototype remains available for local tests. Its synthetic starter
resource pools are absent from bound worlds. The real regional ecology, marine fish stock, resource survey/depletion ledger,
buildability rules and construction systems are not yet connected, so extraction is rejected in a bound world and the
prototype's construction recipe cannot be fulfilled there. No live regional
engine output has yet been loaded through the production gateway.

Verification: 22 crate tests, format check, strict Clippy, binary build and the
two-agent HTTP smoke test pass. The smoke test uses a temporary canonical-format
test grid; it verifies full-grid movement, sea travel, rejection of sea land
claims, journal replay, restart and credential revocation.
