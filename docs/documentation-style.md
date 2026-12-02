# Documentation style

[Documentation portal](README.md)

Lead with purpose, ownership and the first useful command or destination. Keep tables narrow and diagrams directional; prefer Mermaid and place repository-owned artwork in [docs assets](assets/). Use meaningful alternative text; distinguish illustrations from actual runtime screenshots. Preview both themes and a narrow viewport. Add badges only for verified signals.

Use repository-relative links and document prerequisites next to commands. Each package landing page links to its manifest, entry point and validation. Run `python3 scripts/check-repository.py`; it checks local destinations on maintained pages, not anchors, remote URLs, Mermaid syntax or visual layout.
