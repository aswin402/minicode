---
name: "shrink-anything"
description: "Provably behavior-preserving codebase shrinking workflow (EL4CTEO/shrink-anything): baseline test-count lock, conservative dead code/file/dep/asset/duplicate scan, binary-search batch cut isolation, fixed-point pruning, agent judgment pass on duplicates/risky exports, and strict passed_after >= passed_before anti-cheating gate."
category: "quality"
kind: "workflow"
globs: []
triggers: ["shrink-anything", "shrink anything", "shrink codebase", "remove dead code", "prune unused dependencies", "reduce bundle size", "reduce token footprint", "delete unused files", "codebase diet"]
allowed_tools: ["project_doctor", "grep_search", "file_search", "locate_symbol", "read_file", "patch_file", "dead_code_sweep", "exec_cmd", "power_verify", "checkpoint_session"]
always_apply: false
---

# Provably Behavior-Preserving Codebase Shrinking (`EL4CTEO/shrink-anything`)

Make a repository smaller, leaner, and cheaper in context tokens **without changing behavior** — keeping a deletion **only** when the project's own verification suite proves zero regressions and zero lost test coverage.

## 6-Step Test-Gated Shrinking Loop
1. **Lock Baseline Check & Test Count First**:
   - Identify the authoritative check command (e.g., `cargo test`, `bun run build && bun test`, `pytest`, `go test ./...`) and run it cleanly via `power_verify` / `exec_cmd`.
   - Record **baseline exit 0**, **baseline passing test count**, and initial file/line/bundle size. Never start cutting on a red baseline; create a safety checkpoint (`checkpoint_session`).
2. **Conservative Scan (`Safe` vs `Risky`)**:
   - Run `project_doctor` (dead code / unused exports) + cross-repo symbol/reference checks (`grep_search` across source, HTML, Vue/Svelte templates, YAML, SQL, and configs) — or `shrink_scan` if the external `shrink-anything` MCP/CLI is installed.
   - Classify candidates into **Safe** (unreferenced private symbols, dead files, unused dependencies, unreferenced assets) vs **Risky** (public library exports, dynamic imports, reflection/framework hooks, string-referenced routes). Preserve public API exports on libraries unless explicitly authorized.
3. **Batch Cut + Binary-Search Isolation + Fixed-Point Repeat**:
   - Delete **Safe** candidates in small logical batches and re-run the verification command after each batch (staying within a bounded test-run budget).
   - If a batch breaks build/tests, **bisect the batch** (restore half, re-verify) to isolate and keep valid deletions while restoring *only* the exact breaking item.
   - **Repeat to Fixed Point**: deleting dead callers often orphans additional helpers, files, and dependencies.
4. **Judgment Pass (Duplicates & Risky Candidates)**:
   - For duplicated blocks: merge into one clean shared helper and update callers with the smallest diff.
   - For risky/probably-dead items: inspect for framework conventions (DI, file-based routing, serde/reflection, CLI subcommands) before touching; leave intact and document why if uncertain.
5. **Verify Against Hard Anti-Cheating Invariant**:
   - Re-run `power_verify` / the baseline check after every edit group.
   - **FAIL immediately** if exit code != 0 **OR `passed_tests_now < baseline_passed_tests`**.
6. **Weigh & Report**:
   - Report concrete before/after metrics: removed lines, files, dependencies, bundle bytes (if applicable), and verified test counts (`passed_before -> passed_after`).

## Hard Guardrails (Never Violate)
- **Never edit, delete, or skip tests** to make a deletion pass.
- **No style rewrites** during a shrink pass — smallest diff preserving identical behavior.
- **Never blindly delete** from modules with zero test/build coverage; flag them as manual review candidates instead.
- **Respect external edits on rollback**: ask the user for approval before overwriting any file that changed externally since the cut.
