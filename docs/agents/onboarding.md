# Onboard and hand off

[Root instructions](../../AGENTS.md) · [Authority map](../architecture/repository.md) · [Validation](../development.md)

1. Record objective, branch, HEAD and dirty paths. Confirm workboard scope and concurrent ownership.
2. Read the nearest scoped instructions. On the hybrid branch, read the three approved roadmap documents listed at the root.
3. Trace the owning implementation, contract and tests using the authority map. Establish expected versus observed behavior before editing.
4. Run a focused regression, implement at the owning layer, then run affected CI tiers. Update the owning docs and submit evidence for independent review.

**Handoff fields:** objective and workboard reference; baseline revision and checkout state; owned files and decisions; actual commands and outcomes; skipped checks and reasons; known risks and exact next step. Keep accepted decisions in the repository and temporary ownership/status in SCOS. Never include credentials or private infrastructure.
