# Repository modernization · evidence and remaining work

Baseline: `4b69551` on `agent-civilisation`. After fetching, it was nine commits ahead and none behind its remote tracking branch. The checkout contained 33 modified tracked paths and numerous untracked engine, gateway and SDK files. Those paths were not folded into this change. This was a workspace-level reconnaissance and bounded implementation, not a full production-readiness audit.

| Surface | Outcome |
| --- | --- |
| Cargo application/library split | Keep it; enforce allowed direct local dependency edges. Verify Bevy stays out of the headless binary. |
| Runtime and persistence | No Rust logic, wire DTOs, simulated data, snapshots or SQLite schemas changed in this slice. Hybrid integration is still governed by the approved acceptance gates. |
| Presentation and engineering docs | Flagship README, original SVG, docs portal, ten package landing pages and guides for tooling, release and the computer service. |
| Agent workflow | Scope-specific instructions for backend, engine and gateway; source-of-truth table and handoff protocol. |
| CI | Add repository contract gate. Enforce locked backend lint/tests. Require Cargo dependency-tree commands to succeed before checking forbidden features or packages. Preserve existing checks. |

## Validation

- Baseline formatting and Cargo workspace metadata passed. Baseline `cargo test --locked -p mk_island_api` passed six tests.
- Post-change repository contract gate passed for 24 pages; focused Python regression tests passed; JavaScript test discovery passed 77 tests. Formatting and diff whitespace checks passed.
- Full local Python discovery failed before and after the change: the concurrent MCP evaluation test cannot import `MCPServer` from the installed `mcp.server`. No test was skipped to hide this result.
- The locked offline headless dependency tree resolved with no Bevy package. CI YAML parsed locally. The follow-up locked backend build and API/client run waited on the existing Cargo build-directory lock; no result is claimed.
- The banner was rendered locally for visual inspection. GitHub's Markdown and Mermaid rendering and narrow-viewport pages still need review.

## Next gates, in order

1. Reproduce the Python import against the intended environment with the SDK owner. Do not modify their in-flight files without coordination.
2. Obtain a clean reviewed revision and complete backend, desktop, installed smoke and replay/reference acceptance. Use real snapshots and separate prototype results from canonical evidence.
3. Review GitHub previews on desktop and mobile. Expand automated documentation coverage beyond the landing pages after characterizing historical references; add anchor/diagram validation separately.
4. Continue the full production audit, including state migrations, integration and deployment evidence, before scheduling invasive code or architecture work.
