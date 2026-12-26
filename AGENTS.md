# Maer-Ken development instructions

On the agent-civilisation branch, read docs/agent-world/HYBRID_CIVILISATION.md,
docs/agent-world/ROADMAP.md, and docs/IMPLEMENTATION_READY_ROADMAP.md before implementation.

- Owner-approved hybrid civilisation: native humans remain autonomous; external AI
  agents control authorized biological inhabitants in the same canonical world.
- Preserve original founders, evolution, physiology, reproduction, lineage, ecology,
  canon and the one shared human model. No AI-only default. Human behavior and biology
  are changed here; nothing goes to `dylmarriner/Maer-Ken` (owner, 2026-12-26).
- One authoritative action scheduler, resource ledger, inventory, property and
  economy. No parallel production simulation, invented stock or instant work.
- External decisions are validated, tick-ordered commands; replay never calls live
  models. Protect native autonomy, reciprocal adult consent and independent offspring.
- Treat existing mk_civilisation code as a transitional prototype. Do not claim
  integration until real canonical behavior and acceptance tests pass.
- Coordinate with other sessions. Inspect git status and current branch before
  editing; coordinate concurrent changes in the single canonical project folder.
  Do not create separate project folders or worktrees without owner approval.
  Never overwrite another session's uncommitted code. Fetch and reconcile the
  current remote branch. The owner-approved hybrid architecture supersedes old
  AI-only plans, session handoffs and prototype assumptions.
- No mock implementations, placeholder screens or untested completion claims.
  Use failing regression tests, verify behavior, record evidence and update handoff.
- Do not expose local computer-service, operator credentials or private infrastructure.
- Do not use Archcore.

## Find the owner, validate and hand off

- Use the [source-of-truth map](docs/architecture/repository.md) and the nearest
  scoped instructions. Cargo members have local entry pages.
- Follow the [onboarding and handoff checklist](docs/agents/onboarding.md).
  Preserve the distinction between approved requirements and observed behavior.
- Select validation from [Development](docs/development.md). Run
  `python3 scripts/check-repository.py` for workspace or landing-page changes.
