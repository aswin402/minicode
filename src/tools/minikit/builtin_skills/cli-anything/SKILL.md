---
name: "cli-anything"
description: "Agent-native CLI & stateful REPL harness builder (HKUDS/CLI-Anything): wraps real GUI/desktop software or libraries via 7-phase + Phase 6.5 SOP (Analyze, Design, Implement real-backend CLI+REPL+--json, TEST.md, unit+E2E subprocess tests with magic-byte artifact checks, auto-SKILL.md generation, install & validate)."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["cli-anything", "cli anything", "agent-native cli", "wrap gui as cli", "build cli harness", "cli harness", "stateful repl harness", "make software agent-native"]
allowed_tools: ["power_plan", "read_file", "write_file", "patch_file", "grep_search", "exec_cmd", "power_verify", "power_review", "vault_create"]
always_apply: false
---

# Agent-Native CLI Harness SOP (`HKUDS/CLI-Anything`)

Turn real desktop software, GUI apps, or complex libraries into deterministic, scriptable, **agent-native CLIs** (`cli-anything-<software>`) that drive the **real underlying backend engine** — never brittle coordinate clicking and never toy/mock reimplementations.

## 7-Phase + Phase 6.5 Pipeline
1. **Phase 1 — Analyze Real Backend**:
   - Inspect the target repository/installation, map GUI actions to real backend APIs/engines (e.g., Blender `bpy`, GEGL, MLT, headless CLI subcommands, native libraries), and catalog internal project/document state models.
2. **Phase 2 — Design Command & Session Contract**:
   - Define logical command groups, subcommands, typed parameters, deterministic `--json` output envelopes, non-zero exit codes on errors (zero ANSI escape codes on `stdout` when `--json` is active), and undo/redo session state.
3. **Phase 3 — Implement Dual One-Shot + Stateful REPL Harness**:
   - Build a clean CLI (Rust `clap` + `serde_json` or Python 3.10+ `click` + `prompt-toolkit` in a PEP 420 namespace package `cli_anything/<software>/` with no root `cli_anything/__init__.py`).
   - Support **both** one-shot subcommands (`cli-anything-<app> export --json ...`) and an interactive stateful REPL when invoked with no subcommand.
   - **Zero-Fallback Rule**: Always invoke the real backend engine; fail loudly with actionable setup diagnostics if the backend binary is missing rather than silently substituting a toy implementation.
4. **Phase 4 — Plan Tests First (`TEST.md`)**:
   - Write `TEST.md` *before* writing test code, covering unit tests, edge cases, stateful undo/redo, error handling, and multi-step realistic workflows.
5. **Phase 5 — Multi-Layer Unit + Subprocess E2E Tests**:
   - Write fast unit tests (`test_core`) runnable without the heavy GUI binary, plus full E2E subprocess tests executing the **installed CLI binary** (`_resolve_cli` / `PATH`).
   - **Exit-0 Is Never Enough**: Programmatically verify emitted artifacts — check non-zero byte size, **magic bytes/file signatures** (`%PDF-`, `\x89PNG`, `PK\x03\x04`), internal XML/JSON structure, image dimensions/pixels, or audio duration/RMS.
6. **Phase 6 & 6.5 — Document & Generate Companion `SKILL.md`**:
   - Record exact test counts and architecture notes in `TEST.md` and `<SOFTWARE>.md`.
   - **Phase 6.5**: Introspect the CLI command tree (`--help` / subcommand metadata) and emit a concise YAML-frontmatter `SKILL.md` (installable into MiniVault via `vault_create`) so future agent sessions immediately know every command group, flag, and `--json` contract.
7. **Phase 7 — Install, Validate & Refine**:
   - Install onto `PATH`, verify `power_verify` passes against the installed executable, and support incremental `refine` (expand command coverage) and `validate` (audit compliance against this SOP) passes.
