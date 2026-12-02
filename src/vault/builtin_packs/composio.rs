//! Native built-in developer workflow skill pack curated from `ComposioHQ/awesome-claude-skills`.
//!
//! Focuses exclusively on high-signal software engineering workflows not already covered by
//! MiniCode's existing Anthropic/MiniPower/MiniBrowse built-ins: release changelog synthesis,
//! backward root-cause tracing with defense-in-depth, flaky-test condition-based waiting,
//! AWS cloud/CDK architecture, evidence-backed technical writing, and safe workspace organization.

use crate::vault::builtin::BuiltinSkillDef;

pub const COMPOSIO_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "changelog-generator",
        content: r#"---
name: "changelog-generator"
description: "Transform git commit history between tags or date ranges into clean, user-facing Keep-a-Changelog release notes while filtering internal noise (ComposioHQ/awesome-claude-skills)."
category: "docs"
kind: "workflow"
globs: []
triggers: ["changelog-generator", "changelog", "release notes", "what changed", "generate changelog", "git log release", "semver release"]
allowed_tools: ["exec_cmd", "read_file", "write_file", "patch_file"]
always_apply: false
---

# Changelog & Release Notes Generator (`ComposioHQ/awesome-claude-skills`)

## Workflow
1. **Determine Exact Commit Range**: Inspect the latest git tag (`git describe --tags --abbrev=0`) or requested range and pull structured history via `git log <from>..HEAD --pretty=format:"%h|%s|%b" --no-merges`.
2. **Filter & Categorize User-Facing Impact**:
   - Group into standard **Keep a Changelog** sections: `Breaking Changes`, `Added`, `Changed`, `Fixed`, `Performance`, `Security`, `Deprecated`.
   - Omit purely internal churn (formatting, typo fixes in internal comments, test-only tweaks, lockfile bumps) unless they impact end-users or integrators.
3. **Translate Into User Outcomes**: Rewrite raw commit jargon (`fix(worker): clamp live_max_turns`) into clear impact statements (*"Bounded read-only reviewer turns to prevent runaway token usage during long audits"*).
4. **Verify Against Diff**: Cross-check breaking changes, CLI flags, config keys, and migration steps against the actual diff before updating `CHANGELOG.md` or emitting release notes.
"#,
    },
    BuiltinSkillDef {
        name: "root-cause-tracing",
        content: r#"---
name: "root-cause-tracing"
description: "Backward call-chain forensic tracing and multi-layer defense-in-depth validation when bugs surface deep inside the execution stack (ComposioHQ/awesome-claude-skills)."
category: "debugging"
kind: "workflow"
globs: []
triggers: ["root-cause-tracing", "root cause tracing", "trace backwards", "call chain", "defense in depth", "deep stack trace", "where did this value come from", "corrupt state"]
allowed_tools: ["read_file", "grep_search", "locate_symbol", "exec_cmd", "patch_file"]
always_apply: false
---

# Backward Root-Cause Tracing & Defense-in-Depth (`ComposioHQ/awesome-claude-skills`)

When an error or corrupted value appears deep in the call stack, never merely patch the crash site with a defensive `if (x == null) return;` band-aid.

## 5-Step Backward Trace Protocol
1. **Observe the Deep Symptom**: Capture the exact failing line, invalid value, and call stack.
2. **Find the Immediate Caller**: Inspect what directly passed the bad argument or mutated the shared state.
3. **Trace Upward Until Origin**: Keep climbing callers (`locate_symbol` / `grep_search`) asking *"Who supplied this value, and why wasn't it validated there?"* until you locate the true source (missing default, uninitialized path, race, wrong config key).
4. **Fix at the Origin First**: Repair the originating bug cleanly with minimal diff.
5. **Add Defense-in-Depth Across Boundaries**:
   - **Layer 1 (Entry Point)**: Reject invalid inputs immediately with clear, typed errors.
   - **Layer 2 (Domain Invariant)**: Enforce preconditions via algebraic types (`NonEmpty`, `enum`, validated newtypes).
   - **Layer 3 (Environment / Test Guard)**: Prevent dangerous fallbacks (e.g. writing to CWD when temp path is empty) inside test/dev contexts.
   - **Layer 4 (Regression Test)**: Lock the exact reproduction path so the defect class stays impossible.
"#,
    },
    BuiltinSkillDef {
        name: "condition-based-waiting",
        content: r#"---
name: "condition-based-waiting"
description: "Eliminate flaky async tests by replacing arbitrary sleep/setTimeout delays with bounded condition-polling predicates and diagnostic timeouts (ComposioHQ/awesome-claude-skills)."
category: "testing"
kind: "workflow"
globs: []
triggers: ["condition-based-waiting", "flaky test", "race condition test", "waitFor", "replace sleep", "arbitrary timeout", "setTimeout test", "polling predicate"]
allowed_tools: ["read_file", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Condition-Based Waiting for Deterministic Async Tests (`ComposioHQ/awesome-claude-skills`)

Arbitrary `sleep(500)` / `setTimeout` calls in tests either pass slowly on fast machines or flake randomly under CI load.

## Core Invariants
1. **Wait for State, Never Wall-Clock Time**: Replace every fixed sleep with a bounded polling predicate (`waitFor(() => predicate(), { timeoutMs, intervalMs, label })`) or event/channel notification (`oneshot`, `Notify`, `expect.poll`).
2. **Diagnostic Timeout Messages**: When a wait times out, include the expected condition name AND the last observed actual state so failures explain themselves immediately.
3. **Tight Poll Intervals + Generous Deadlines**: Poll every `10–25ms` with a `2–5s` upper ceiling — fast tests complete in milliseconds while slow CI runners still succeed reliably.
4. **Only Permitted Delay**: A fixed delay is justified solely when explicitly testing a real debounce, throttle, or TTL expiration behavior — and even then, prefer fake/mocked clocks (`tokio::time::pause()`, `vi.useFakeTimers()`) whenever possible.
"#,
    },
    BuiltinSkillDef {
        name: "aws-cloud",
        content: r#"---
name: "aws-cloud"
description: "AWS cloud, CDK, and serverless event-driven architecture: least-privilege IAM, idempotent SQS/EventBridge consumers with DLQs, Secrets Manager, and cost hygiene (ComposioHQ/awesome-claude-skills)."
category: "infrastructure"
kind: "reference"
globs: ["cdk.json", "samconfig.toml", "serverless.yml", "serverless.yaml"]
triggers: ["aws-cloud", "aws", "aws cdk", "lambda", "dynamodb", "sqs", "eventbridge", "iam policy", "s3 bucket", "serverless"]
always_apply: false
---

# AWS Cloud, CDK & Serverless Engineering Standards (`ComposioHQ/awesome-claude-skills`)

## Invariants
1. **Least-Privilege IAM**: Never grant `*` actions on `*` resources. Scope IAM policies to explicit resource ARNs and minimal actions (prefer CDK `bucket.grantRead(fn)` / `table.grantReadWriteData(fn)` helpers).
2. **Event-Driven Reliability**:
   - Pair every asynchronous SQS/SNS/EventBridge consumer with a Dead-Letter Queue (DLQ), explicit `maxReceiveCount`, partial batch failure reporting (`ReportBatchItemFailures`), and idempotency keys.
   - Set explicit Lambda `timeout` (shorter than SQS `visibilityTimeout` by at least 6x), `memorySize`, and reserved/provisioned concurrency boundaries.
3. **Data & Secret Security**: Enable S3 Block Public Access + SSE encryption by default, store credentials in Secrets Manager / SSM Parameter Store (never plaintext environment variables or committed config), and use VPC endpoints where private access is required.
4. **Cost & Lifecycle Hygiene**: Attach S3 lifecycle rules, CloudWatch Logs retention policies (e.g. 14–90 days instead of `Never Expire`), and DynamoDB on-demand/TTL policies so orphaned resources never silently accrue spend.
"#,
    },
    BuiltinSkillDef {
        name: "content-research-writer",
        content: r#"---
name: "content-research-writer"
description: "Evidence-backed technical writing workflow for RFCs, architecture articles, engineering blogs, and design docs: structured outline, live source citations, and section-by-section refinement (ComposioHQ/awesome-claude-skills)."
category: "docs"
kind: "workflow"
globs: []
triggers: ["content-research-writer", "technical blog", "write rfc", "engineering post", "design article", "research article", "whitepaper", "citations"]
allowed_tools: ["read_file", "search_web", "webfetch", "write_file", "patch_file"]
always_apply: false
---

# Evidence-Backed Technical Research & Writing (`ComposioHQ/awesome-claude-skills`)

## 4-Stage Collaborative Writing Protocol
1. **Audience, Thesis & Outline First**: Define target reader, core claim, concrete takeaways, and a crisp H2/H3 outline with `[evidence needed]` markers before drafting full prose.
2. **Ground Every Technical Claim**: Verify every API signature, benchmark, file path, and external fact against live code (`read_file`) or primary documentation (`search_web`/`webfetch`); attach inline links/citations for non-obvious claims.
3. **Lead With Concrete Examples**: Prefer minimal real code snippets, before/after diffs, and quantified trade-off tables over abstract adjectives or filler intros.
4. **Tighten & De-Slop**: Cut hedging adverbs, redundant transitions, and marketing buzzwords; ensure every paragraph advances one clear technical point.
"#,
    },
    BuiltinSkillDef {
        name: "file-organizer",
        content: r#"---
name: "file-organizer"
description: "Safe workspace and repository file organization: audit directory entropy, present an explicit move/archive plan before mutating, update imports atomically, and verify builds (ComposioHQ/awesome-claude-skills)."
category: "workflow"
kind: "workflow"
globs: []
triggers: ["file-organizer", "organize files", "clean up directory", "reorganize repo", "folder structure", "declutter workspace", "move files safely"]
allowed_tools: ["code_explore", "file_search", "grep_search", "read_file", "ask_user", "exec_cmd"]
always_apply: false
---

# Safe Workspace & Repository File Organization (`ComposioHQ/awesome-claude-skills`)

## Invariants
1. **Audit Before Moving**: Inventory directory structure, duplicate artifacts, stale build outputs, and import fan-in (`grep_search` / `code_explore`) before touching a single file.
2. **Confirm Destructive or Wide Restructures**: Present a concise `Before → After` move table and ask via `ask_user` before deleting files or reorganizing shared directories outside a requested refactor.
3. **Atomic Reference Updates**: Prefer `git mv` so file history stays intact, update every affected import/config/doc path in the same change, and never touch `.git/`, lockfiles, or credentials.
4. **Verify Zero Regressions**: Run the workspace build, linter, and test suite (`power_verify`) after moving files to prove zero broken imports or missing assets.
"#,
    },
    // =========================================================================
    // Additional ComposioHQ/awesome-claude-skills Workflows (Embedded .md via include_str!)
    // =========================================================================
    BuiltinSkillDef {
        name: "d3-visualization",
        content: include_str!("../../tools/minikit/builtin_skills/d3-visualization/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "meeting-insights-analyzer",
        content: include_str!(
            "../../tools/minikit/builtin_skills/meeting-insights-analyzer/SKILL.md"
        ),
    },
    BuiltinSkillDef {
        name: "markdown-to-epub",
        content: include_str!("../../tools/minikit/builtin_skills/markdown-to-epub/SKILL.md"),
    },
];
