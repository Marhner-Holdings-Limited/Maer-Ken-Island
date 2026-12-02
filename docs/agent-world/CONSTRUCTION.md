# Construction terrain checks

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. Native humans and external embodiments must use one authoritative regional construction and timed work path, with canonical land rights, labour, material processing, equipment and physical costs. Any unpopulated scenario below is a test fixture, never the hybrid default. A terrain check or isolated engine entry point does not establish end-to-end integration. The behavior described below is local development work, not independently verified against this published revision.

Terrain-bound agent construction applies the same ordinary-footing gradient
rule as the original regional engine. A cell is refused if the rise or drop
to any orthogonal **land** neighbour exceeds one metre per three metres of
horizontal distance. Ocean neighbours do not count as cliffs. Ownership and
material costs are still enforced; buying steep land does not make it buildable.

The gateway evaluates the canonical MKIE elevations, which are stored as
single-precision metres. The original engine uses its full-precision source
grid, so cells exactly at the threshold may round differently. This is a
medium-grid screen, not a plot-level foundation survey.

This check does not add an authoritative materials source or create structures
in the original engine. The legacy unbound test world keeps its existing rules.

## Native engine entry point

A trusted reducer can call `IslandLife::build_agent_structure` on an
unpopulated scenario. It takes the citizen's staged native carrying state
and a medium-grid `(row, col)`. It rejects sea, steep or occupied cells,
unknown-to-the-baseline recipes, and insufficient materials. A workshop
uses the original recipe: 12 planks, 8 masonry and 4 iron ingots. On success
the engine consumes the recipe inputs and stores the structure and citizen
attribution in its own snapshot.

The reducer still needs to authorize the citizen and parcel, source the
native materials, and commit the inventory and engine state together.
The HTTP gateway does **not** call this entry point yet.
