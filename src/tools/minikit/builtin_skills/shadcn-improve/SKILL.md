---
name: "shadcn-improve"
description: "Core Advisor/Executor repository improvement superpower (shadcn/improve): read-only senior audit (quick, security, performance, ui, full) -> prioritized findings table -> self-contained target-scoped plans -> isolated worktree execution -> diff review & verification gate."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["shadcn-improve", "shadcn improve", "improve repo", "improve codebase", "audit and improve", "advisor executor", "review-plan", "codebase improvement plan"]
allowed_tools: ["project_doctor", "design_audit", "repo_map", "code_explore", "power_plan", "power_worktree_task", "power_review", "power_verify"]
always_apply: false
---

# Advisor / Executor Codebase Improvement Protocol (`shadcn/improve`)

Separate read-only architectural diagnosis from isolated execution so improvements stay surgical, reviewable, and zero-regression.

## 4-Phase Advisor → Executor Workflow
1. **Read-Only Advisor Audit (Zero Edits First)**:
   - Map hotspots via `repo_map`, `project_doctor`, and (for UI code) `design_audit(action="gate"|"unslop"|"checklist")`.
   - Tailor scope cleanly to user intent: **quick** (top 3–5 hotspots), **security** (auth/injection/secrets/hardening), **ui** (design tokens, a11y, open-code shadcn components), or **full** (end-to-end health).
   - Output a crisp prioritized table (`Severity | Area | File:Line | Concrete Defect | Expected Impact`).
2. **Self-Contained Plan Drafting & Plan Critique (`review-plan`)**:
   - Materialize concrete, bounded tasks via `power_plan` with explicit `target_files`, `consumes`/`produces` interfaces, `review_focus` failure modes, and exact `test_command`.
   - Critically tighten the plan before touching code: cut speculative refactors, verify every file boundary, and confirm zero hidden dependencies.
3. **Isolated Worktree Execution**:
   - Execute bounded plan items cleanly inside isolated worktrees via `power_worktree_task` (passing exact `target_files`, `acceptance_criteria`, and `test_command`) so broken experiments never dirty the main working tree.
4. **Adversarial Diff Review & Merge Gate**:
   - Run `power_review` (two-stage Spec + Quality + Karpathy surgical diff scope) and `power_verify` before accepting or merging improvements.
