---
name: "planning-with-files"
description: "Core Manus-style persistent disk working-memory superpower (OthmanAdi/planning-with-files): task_plan.md + findings.md + progress.md on disk, 2-Action Rule, 3-Strike Error Protocol, and automated 5-Question Reboot verification via power_diagnose."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["planning-with-files", "planning with files", "task_plan.md", "findings.md", "progress.md", "2-action rule", "3-strike", "5-question reboot", "working memory on disk", "manus planning"]
allowed_tools: ["create_plan", "log_finding", "update_progress", "read_plan", "archive_plan", "power_diagnose"]
always_apply: false
---

# Persistent Disk Working-Memory Planning (`OthmanAdi/planning-with-files`)

Context windows are volatile RAM; the filesystem (`.minicode/plan/task_plan.md`, `findings.md`, `progress.md`) is durable disk memory verified natively by `power_diagnose`.

## Core Operating Protocols
1. **3-File Working Memory Discipline**:
   - **`task_plan.md`** (`create_plan` / `update_progress`): Authoritative Goal, ordered phases/steps, and strictly one active `[>]` step.
   - **`findings.md`** (`log_finding`): Persistent store for codebase facts, browser/search discoveries, API contracts, and settled constraints.
   - **`progress.md`**: Timestamped execution log of verified test runs, fixes, and milestones.
2. **The 2-Action Rule**: After every **2** view, search, or browser-inspection actions, immediately persist key discoveries via `log_finding` so multimodal/search findings never vanish after compaction.
3. **The 3-Strike Error Protocol**:
   - **Strike 1 (Diagnose & Fix)**: Inspect exact error output and apply a targeted root-cause fix.
   - **Strike 2 (Change Approach)**: If the same error persists, switch method, algorithm, or tool — never repeat the identical failing action.
   - **Strike 3 (Architectural Rethink)**: Re-read `task_plan.md` + `findings.md`, question core assumptions, and update the plan.
   - **After 3 Failures**: Stop looping and escalate cleanly with tried approaches and exact logs.
4. **The 5-Question Reboot Test (`power_diagnose`)**: At any resume or post-compaction point, `task_plan.md` + `findings.md` + `progress.md` must immediately answer: (1) Where am I? (2) Where am I going? (3) What's the goal? (4) What have I learned? (5) What have I done?
