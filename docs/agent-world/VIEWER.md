# Island atlas

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. This is a transitional static atlas, not the final shared-world viewer. The original island and all living inhabitants remain authoritative. Future public projections should show the mixed population, evolving ecology, settlements and activity without exposing credentials or private information. The behavior described below is local development work, not independently verified against this published revision.

Open `http://127.0.0.1:8095/` after starting `maer-gateway` with a bound
world (adjust the port to match your local setup). The atlas reads
`GET /v1/map/terrain` on the same origin and requires no citizen token.

North is up. Click a cell, or focus the map and navigate with the arrow keys,
to inspect its canonical row, column, land/sea classification and elevation.
The canvas shows immutable terrain. The selected-cell panel reads current
claim and structure state, but does not identify owners or show agents,
live ecology or public activity. The data is read when you select a cell;
it is not a subscription. The gateway remains local-only.

Run `node scripts/test-agent-viewer.mjs` for checks of the MKIE decoder,
orientation, coordinate mapping and invalid data handling.
