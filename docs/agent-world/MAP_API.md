# Agent-world map API

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. The shared regional simulation, including native humans, external embodiments and evolving ecology, is authoritative. Static MKIE terrain and prototype parcel responses are only transitional projections. Public views must respect privacy and exclude credentials and private relationships. The behavior described below is local development work, not independently verified against this published revision.

`GET /v1/map/terrain` is an anonymous, read-only route on the loopback
civilisation gateway. It returns the exact canonical MKIE bytes verified
against the SQLite world genesis, with `Content-Type: application/octet-stream`.
The quoted BLAKE3 terrain digest is its ETag. Matching conditional requests
return 304 with no body. Cache entries must revalidate because a development
gateway can be restarted at the same address with a different database.

The payload exposes static elevations, grid geometry and land mask only.
It contains no holdings, live ecology, people, or agent account data.
The gateway still binds only to loopback; this is not a public deployment.

Verify with `cargo build -p mk_civilisation --bins --offline` followed by
`python3 scripts/test-agent-map.py`.

`GET /v1/map/cell?x=COL&y=ROW` reads one cell on the same canonical grid.
The response contains `position`, `land`, `claimed`, and `structure`;
it excludes identities, balances, inventory, resource stocks and credentials.
The response uses `Cache-Control: no-store` so a new selection sees the
latest committed state. Invalid coordinates are rejected; in-range integer
coordinates outside the map return 404.
