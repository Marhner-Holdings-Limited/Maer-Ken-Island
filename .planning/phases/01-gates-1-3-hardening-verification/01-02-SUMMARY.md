---
phase: 01-gates-1-3-hardening-verification
plan: 02
subsystem: mcp-and-eval
tags: [python, mcp-2.0, pydantic-v2, eval, security]
requires: []
provides:
  - MCP Python SDK 2.0 (MCPServer) + Pydantic v2 strict boundary in sdk/python/maer_mcp.py and sdk/python/maer_schema.py
  - $0.00 deterministic offline reference dataset (fixtures/eval/phase1_embodiment_dataset.json, 15 cases)
  - Offline CI evaluation unittest suite (scripts/tests/test_phase1_mcp_eval.py)
  - End-to-end stdio MCP integration verification (scripts/test-agent-mcp.py)
affects:
  - sdk/python/requirements-mcp.txt
  - sdk/python/maer_schema.py
  - sdk/python/maer_mcp.py
  - scripts/test-agent-mcp.py
  - fixtures/eval/phase1_embodiment_dataset.json
  - scripts/tests/test_phase1_mcp_eval.py
requirements-completed: [EMBD-01, EMBD-02, EMBD-03, EMBD-06]
status: complete
completed: 2026-12-03
---

# Plan 01-02 Summary: MCP 2.0 + Pydantic v2 Boundary & Offline Eval Dataset

## What Was Built
- **`sdk/python/requirements-mcp.txt`**: Pinned `mcp>=2.0,<3.0` and `pydantic>=2.10,<3.0`.
- **`sdk/python/maer_schema.py`**:
  - `ExternalIntentCommand`: strict Pydantic v2 model (`extra="forbid"`, `allow_inf_nan=False`), 16 `SafeIntent` variants, `intensity` in `0.0..=1.0`, `command_id` 1..=128 chars.
  - `GatewayActionRequest`: strict Pydantic v2 model (`extra="forbid"`, `allow_inf_nan=False`), 19 `GatewayActionName` variants matching `mk_civilisation::AgentAction`, recursive finite-float validation, 8192-byte JSON payload cap, and action-override protection.
  - `sanitize_tool_error`: strips bearer/secret tokens and bounds error messages to 256 chars single-line.
- **`sdk/python/maer_mcp.py`**: Upgraded from `FastMCP` to MCP 2.0 `MCPServer` with `async def` handlers using `await asyncio.to_thread(...)`, `ToolAnnotations`, `GatewayActionRequest` validation, and sanitized `ToolError`.
- **`fixtures/eval/phase1_embodiment_dataset.json`**: 15-case `$0.00` deterministic offline reference dataset (golden + adversarial cases for disallowed intents, NaN, extra fields, oversized payloads, action overrides).
- **`scripts/tests/test_phase1_mcp_eval.py`** & **`scripts/test-agent-mcp.py`**: Offline dataset validation, tool allowlist (`{"maer_me", "maer_action"}`), secret redaction, and live stdio MCP gateway verification.

## Verification Results (Observed)
- `.venv/bin/python -m unittest scripts/tests/test_phase1_mcp_eval.py -v`: **2/2 passed** (`0.010s`)
- `.venv/bin/python scripts/test-agent-mcp.py`: **PASS** (`PASS: MCP stdio discovery, authenticated read, exactly-once transfer, safe errors`)
- `.venv/bin/python -m unittest discover -s scripts/tests -v`: **15/17 passed**; 2 pre-existing unrelated CI workflow string checks (`test_ci_disk_budget.py`, `test_ci_rust_profile.py`) failed due to uncommitted `--locked` flag in `.github/workflows/ci.yml` (out of Phase 1 scope).
