---
name: "interface-review"
description: "Read-only change-scoped UI/UX diff review (jakubkrehel/skills): resolves branch/PR/uncommitted scope without mutating git checkout, expands blast radius 1-2 hops to affected consumers, inspects removed (-) lines for regressions, classifies Introduced vs Regression vs Pre-existing via git blame, and hands off to better-interface."
category: "quality"
kind: "workflow"
globs: []
triggers: ["interface-review", "interface review", "ui diff review", "pr ui review", "branch ui regression", "review frontend diff", "did my diff regress ui"]
allowed_tools: ["git_status", "git_diff", "git_log", "read_file", "grep_search", "code_explore", "vault_show", "design_audit", "browser_screenshot", "ask_user"]
always_apply: false
---

# Change-Scoped Interface Regression Review (`jakubkrehel/skills`)

Review **what a branch, PR, or uncommitted change introduced or regressed** across accessibility, layout, writing, typography, color, UI polish, and motion — without mutating the working tree or burying the author under unrelated pre-existing debt.

## 1. Resolve Scope Strictly (Never Mutate Checkout)
- Resolve in order: (1) `git merge-base origin/<default> HEAD..HEAD` plus uncommitted edits, (2) uncommitted working-tree changes, (3) if clean with zero commits ahead, do NOT guess `HEAD~1` — present options (open PR, last commit SHA, named target, or whole-repo `better-interface` audit) and wait.
- Exclude lockfiles, snapshots, generated output, and vendored assets (name what was excluded). Never run `git checkout`, `git switch`, `git stash`, or `gh pr checkout` — read refs in place via `git show` or inspect in an isolated temporary worktree when rendered verification is requested.

## 2. Expand Blast Radius & Audit Removed Lines
- **Blast Radius**: A changed file is evidence, not the full surface. Expand 1 hop to direct importers/callers (2 hops for design tokens/theme primitives), capping at `<= 5` consumers and stating how many were not expanded.
- **Read Every `-` Hunk**: Inspect removed lines for deleted `aria-label`, `:focus-visible`/outline rules, `prefers-reduced-motion`, keyboard handlers, or i18n keys. Confirm whether an equivalent replacement exists elsewhere in the diff before flagging a `Regression`.
- **Check Stated Intent for Missing States**: Compare PR/commit claims against actual states — catch new variants/components missing `hover`, `focus`, `disabled`, `loading`, `empty`, `error`, narrow-width (`320px`), or translation keys.

## 3. Classify Cause & Hand Off to `better-interface`
- Classify every finding by **cause** (verified via `git blame` against `$BASE..HEAD` or uncommitted markers), not merely file location:
  - **`Introduced`**: Created by this change (including in untouched consumers of a changed token).
  - **`Regression`**: Weakened previously working behavior/a11y/layout.
  - **`Pre-existing`**: Present before this change and not worsened — list at most 3 separately as non-blocking context (a change with only `Pre-existing` findings is an `Approve`).
- Delegate domain severity, escalation triggers, and verdict formatting to `better-interface`, opening with a crisp **Scope Block** (`Target`, `Base ref`, `Head ref`, `Commits`, `Files in scope`, `Excluded`, `Surfaces expanded`) and a `Severity | Domain | Status | Location | Before | After | Why` table.
