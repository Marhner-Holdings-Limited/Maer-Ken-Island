# Maer-Ken development instructions

On the agent-civilisation branch, read docs/agent-world/HYBRID_CIVILISATION.md,
docs/agent-world/ROADMAP.md, and docs/IMPLEMENTATION_READY_ROADMAP.md before implementation.

- Owner-approved hybrid civilisation: native humans remain autonomous; external AI
  agents control authorized biological inhabitants in the same canonical world.
- Preserve original founders, evolution, physiology, reproduction, lineage, ecology,
  canon and upstream-first human behavior/biology rules. No AI-only default.
- One authoritative action scheduler, resource ledger, inventory, property and
  economy. No parallel production simulation, invented stock or instant work.
- External decisions are validated, tick-ordered commands; replay never calls live
  models. Protect native autonomy, reciprocal adult consent and independent offspring.
- Treat existing mk_civilisation code as a transitional prototype. Do not claim
  integration until real canonical behavior and acceptance tests pass.
- Coordinate with other sessions. Inspect git status and current branch before
  editing; use isolated worktrees for concurrent work. Never overwrite another
  session's uncommitted changes. Fetch and reconcile the current remote branch.
- No mock implementations, placeholder screens or untested completion claims.
  Use failing regression tests, verify behavior, record evidence and update handoff.
- Do not expose local computer-service, operator credentials or private infrastructure.
- Do not use Archcore.
