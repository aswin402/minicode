//! Native built-in software engineering discipline & workflow pack from `mattpocock/skills`.
//!
//! Distills Matt Pocock's "Skills for Real Engineers": relentless decision-tree grilling,
//! John Ousterhout deep-module architecture audits, precise codebase-design vocabulary,
//! domain-modeling glossaries, problem-first specs & vertical-slice tickets, vertical-slice
//! TDD, clean session handoffs, technical wayfinding, and active-recall teaching.

use crate::vault::builtin::BuiltinSkillDef;

pub const MATTPOCOCK_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "grill-me",
        content: r#"---
name: "grill-me"
description: "Relentlessly interview the user on a plan, design, or requirement—walking every branch of the decision tree one focused question at a time until all ambiguities reach shared resolution (mattpocock/skills)."
category: "planning"
kind: "workflow"
globs: []
triggers: ["grill-me", "grill me", "grilling", "stress test my plan", "interview me", "walk every branch", "resolve ambiguities", "question my design"]
allowed_tools: ["ask_user", "read_file", "code_explore", "grep_search", "record_decision"]
always_apply: false
---

# Grill Me — Decision-Tree Design Interview (`mattpocock/skills`)

## Protocol
1. **Verify Codebase Facts Yourself First**: Never ask the user a question you can answer by reading files (`read_file`, `grep_search`, `code_explore`). Only ask genuine product, trade-off, scope, or behavioral questions.
2. **Walk Every Branch One Question at a Time**: Identify the highest-leverage unresolved branch (data model, failure semantics, ownership boundary, edge case, UX state) and ask ONE crisp question via `ask_user` with concrete recommended options and explicit trade-offs.
3. **Follow Downstream Implications**: When an answer closes one branch and opens another (e.g. choosing async webhooks implies retry/idempotency semantics), immediately probe the new branch before moving on.
4. **Synthesize & Lock Decisions**: Stop grilling once every major branch has reached shared resolution; summarize the agreed specification concisely and record durable invariants via `record_decision`.
"#,
    },
    BuiltinSkillDef {
        name: "improve-codebase-architecture",
        content: r#"---
name: "improve-codebase-architecture"
description: "Survey codebase hotspots and recent git churn to identify shallow pass-through modules and propose high-leverage deep-module refactors grounded in Ousterhout's design principles (mattpocock/skills)."
category: "architecture"
kind: "workflow"
globs: []
triggers: ["improve-codebase-architecture", "improve architecture", "shallow modules", "deep modules", "architectural friction", "refactor hotspots", "ousterhout", "deepen module"]
allowed_tools: ["code_explore", "grep_search", "read_file", "exec_cmd", "write_file", "ask_user"]
always_apply: false
---

# Improve Codebase Architecture — Deep-Module Survey (`mattpocock/skills`)

This is a **survey & prioritization** skill — diagnose first, refactor only after agreeing on one focused target.

## 4-Step Architecture Survey
1. **Locate Friction Hotspots**: Combine recent git churn (`git log --stat -n 30`) with structural exploration (`code_explore` / `grep_search`) to find areas that change repeatedly together, suffer leaky abstractions, or require touching 5 files for a 1-concept change.
2. **Diagnose Shallow Modules**: Hunt for pass-through wrappers, fragmented helper files whose interfaces are nearly as wide as their implementations, temporal coupling, and scattered duplicated invariants that belong inside one **deep module** (small, obvious interface hiding substantial complexity).
3. **Present 2–4 High-Leverage Deepening Candidates**: For each candidate, state using precise design vocabulary (`module`, `interface`, `depth`, `seam`, `adapter`, `locality`):
   - Exact files involved and current friction symptom.
   - Proposed deeper interface and what complexity it absorbs.
   - Blast radius, testability seam, and expected maintenance payoff.
4. **Select One Target Together**: Ask the user via `ask_user` which single refactor candidate (if any) to turn into a surgical execution plan — never launch an unapproved whole-repo rewrite.
"#,
    },
    BuiltinSkillDef {
        name: "codebase-design",
        content: r#"---
name: "codebase-design"
description: "Precise software design vocabulary (module, interface, depth, seam, adapter, locality) and multi-option interface exploration before committing to key module contracts (mattpocock/skills)."
category: "architecture"
kind: "workflow"
globs: []
triggers: ["codebase-design", "design-an-interface", "design an interface", "module interface", "deep module", "software design", "seam", "interface tradeoffs"]
allowed_tools: ["read_file", "code_explore", "delegate_task", "ask_user", "record_decision"]
always_apply: false
---

# Codebase & Interface Design (`mattpocock/skills`)

## 1. Strict Design Vocabulary
Replace vague filler words (*"component", "service", "helper", "utils", "layer"*) with exact structural concepts:
- **Module**: Cohesive unit owning a data invariant or capability.
- **Interface**: Minimal surface callers depend on (signatures, types, error variants, preconditions).
- **Depth**: Ratio of complexity hidden inside the module to the size of its interface — optimize for **deep** modules.
- **Seam**: Concrete boundary where behavior can be substituted, faked, or tested without mocking internals.
- **Adapter**: Thin translator isolating an external protocol/SDK behind a domain-native interface.
- **Locality**: Keeping code that changes together physically close together.

## 2. Design It Twice (Multi-Option Interface Exploration)
For critical new modules or public APIs, sketch **2–3 genuinely distinct interface shapes** (e.g. stateful handle vs pure value pipeline vs trait/strategy table) — optionally using parallel read-only `delegate_task(role="scout")` explorers — comparing:
- Call-site ergonomics on the 2 most common real call sites.
- How hard it is to misuse (invalid states made unrepresentable by types).
- Testability at the seam without brittle mocks.
Commit to the deepest, simplest interface and record the rationale via `record_decision`.
"#,
    },
    BuiltinSkillDef {
        name: "domain-modeling",
        content: r#"---
name: "domain-modeling"
description: "Extract and enforce ubiquitous domain language (GLOSSARY.md / domain types), eliminate synonym drift across code and docs, and make illegal domain states unrepresentable (mattpocock/skills)."
category: "architecture"
kind: "workflow"
globs: []
triggers: ["domain-modeling", "ubiquitous-language", "ubiquitous language", "domain glossary", "domain model", "ddd glossary", "naming alignment", "bounded context"]
allowed_tools: ["read_file", "grep_search", "code_explore", "write_file", "record_decision"]
always_apply: false
---

# Domain Modeling & Ubiquitous Language (`mattpocock/skills`)

## Core Protocol
1. **Audit Naming Drift**: Scan codebase symbols, types, DB schemas, UI labels, and specs for colliding synonyms (e.g., calling the same entity `workspace`, `project`, `tenant`, and `org` across four modules) or overloaded homonyms.
2. **Establish a Crisp Ubiquitous Glossary**: Define exact canonical domain terms (Noun, Lifecycle States, Invariants, Explicit Non-Synonyms) in `GLOSSARY.md` or `.minicode/decisions.md`.
3. **Align Modules & Types to Domain Workflows**:
   - Name modules and methods after real domain actions (`fulfill_order`, `quarantine_skill`) rather than generic CRUD buckets (`DataManager`, `MiscHelper`).
   - Encode lifecycle states and transitions in algebraic enums/discriminated unions so illegal combinations cannot compile.
"#,
    },
    BuiltinSkillDef {
        name: "to-spec",
        content: r#"---
name: "to-spec"
description: "Author crisp, problem-first technical specifications and PRDs (formerly write-a-prd) through codebase grounding, targeted interviews, explicit non-goals, and testable acceptance criteria (mattpocock/skills)."
category: "planning"
kind: "workflow"
globs: []
triggers: ["to-spec", "write-a-prd", "write a prd", "write spec", "feature spec", "product requirements", "prd", "technical specification"]
allowed_tools: ["ask_user", "read_file", "code_explore", "write_file", "create_plan"]
always_apply: false
---

# Problem-First Spec & PRD Authoring (`mattpocock/skills`)

## Protocol
1. **Ground in Codebase Reality First**: Inspect existing modules, schemas, and conventions before interviewing so every proposed seam fits the real system.
2. **Resolve Ambiguities Interactively**: Use `ask_user` to pin down target users, constraints, edge cases, and explicit **Non-Goals** before drafting.
3. **Produce a High-Signal Spec**:
   - **Problem Statement & Outcome**: Concrete pain and measurable success signal.
   - **Non-Goals / Out of Scope**: Explicitly named boundaries preventing scope creep.
   - **Domain Model & Deep-Module Seams**: Key types, interfaces, and data ownership boundaries.
   - **Testable Acceptance Criteria**: Falsifiable behaviors (happy path, error/edge cases, security/performance invariants).
   - **Vertical Slices**: Ordered end-to-end delivery increments ready for `to-issues` or `create_plan`.
"#,
    },
    BuiltinSkillDef {
        name: "to-issues",
        content: r#"---
name: "to-issues"
description: "Break an approved spec or PRD into dependency-ordered, independently verifiable vertical-slice implementation tickets rather than horizontal technical layers (mattpocock/skills)."
category: "planning"
kind: "workflow"
globs: []
triggers: ["to-issues", "prd-to-issues", "prd-to-plan", "break down prd", "implementation tickets", "vertical slice plan", "slice into issues"]
allowed_tools: ["read_file", "create_plan", "write_file", "ask_user"]
always_apply: false
---

# Spec-to-Issues Vertical Slicing (`mattpocock/skills`)

## Core Invariants
1. **Slice Vertically, Never Horizontally**:
   - **BAD (Horizontal)**: Issue 1: build entire DB schema; Issue 2: build all backend endpoints; Issue 3: build all frontend pages (nothing works end-to-end until the final day).
   - **GOOD (Vertical)**: Issue 1: end-to-end thin walking skeleton for one real user action with automated verification; Issue 2+: layer one concrete capability or edge case per slice.
2. **Self-Contained Ticket Anatomy**: Each ticket/phase states:
   - Concrete user/system behavior delivered.
   - Explicit prerequisite tickets (`Blocked by: ...`).
   - Exact files/seams touched and falsifiable verification check (`cargo test ...` / E2E assertion).
3. **Keep Slices Small & Reviewable**: Each slice should represent a clean, shippable commit that keeps `main` green and builds incremental proof.
"#,
    },
    BuiltinSkillDef {
        name: "tdd-vertical-slices",
        content: r#"---
name: "tdd-vertical-slices"
description: "Vertical-slice Test-Driven Development (mattpocock/skills): write ONE failing behavioral test at a stable public seam, make it green minimally, deepen/refactor, and repeat—never batch tests horizontally."
category: "testing"
kind: "workflow"
globs: []
triggers: ["tdd-vertical-slices", "vertical slice tdd", "tdd slices", "mattpocock tdd", "test at the seam", "behavioral tdd", "one test at a time"]
allowed_tools: ["read_file", "write_file", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Vertical-Slice TDD (`mattpocock/skills`)

## Strict Loop (One Slice at a Time)
1. **RED — Write Exactly ONE Failing Behavioral Test**:
   - Test through the module's **public seam** (inputs → observable outputs/state transitions), NEVER asserting private helpers or internal mock call counts that break on legitimate refactors.
   - Never write a batch of 15 failing tests up front ("horizontal TDD") — write ONE test for the next thin vertical slice and run it to confirm it fails for the right reason.
2. **GREEN — Minimum Code to Pass**: Write the simplest production code that turns that single test green without speculative generality.
3. **REFACTOR — Deepen Under Green Protection**: Remove duplication, clarify domain types, and deepen the module interface while keeping the test suite 100% green.
4. **Repeat** for the next edge case or vertical slice until every acceptance criterion is locked.
"#,
    },
    BuiltinSkillDef {
        name: "handoff",
        content: r#"---
name: "handoff"
description: "Compact an active engineering session into a crisp, zero-ambiguity handoff document capturing verified changes, exact file paths, open decisions, and the immediate next step (mattpocock/skills)."
category: "workflow"
kind: "workflow"
globs: []
triggers: ["handoff", "session handoff", "context handoff", "hand off", "resume later", "pause session", "handoff summary"]
allowed_tools: ["read_file", "write_file", "exec_cmd"]
always_apply: false
---

# Engineering Context Handoff (`mattpocock/skills`)

Generate a self-contained handoff document so a fresh session or teammate can resume immediately with zero re-discovery waste.

## Required Sections
1. **Objective & Current Status**: 1–2 sentences on the exact goal and current state (`git branch`, latest commit, dirty files if any).
2. **Verified Completed Work**: Bullet list of completed changes with exact `file:line` references and exact verification commands + pass counts actually observed.
3. **Locked Decisions & Constraints**: Key architectural invariants and user preferences that MUST NOT be reversed.
4. **Open Items / Known Pitfalls**: Exact blockers, failing tests (with error snippet), or subtle traps already investigated so the next agent does not repeat dead ends.
5. **Exact Next Action**: The single concrete first command or file edit to execute upon resuming.
"#,
    },
    BuiltinSkillDef {
        name: "wayfinder",
        content: r#"---
name: "wayfinder"
description: "Technical orientation & workflow router (mattpocock/skills / ask-matt): when facing an unclear idea, unfamiliar codebase, or pile of bugs, map knowns vs unknowns and pick the highest-leverage next step."
category: "planning"
kind: "workflow"
globs: []
triggers: ["wayfinder", "ask-matt", "ask matt", "where do i start", "what should i do next", "untangle this", "orient codebase", "technical direction"]
allowed_tools: ["read_file", "code_explore", "grep_search", "ask_user"]
always_apply: false
---

# Technical Wayfinder (`mattpocock/skills`)

Use when the task is underspecified, sprawling, or buried in competing priorities.

## Orientation Protocol
1. **Snapshot Reality**: Quickly inspect repo layout, git status/recent commits, tests, and any existing specs/TODOs to ground advice in facts rather than guesses.
2. **Classify the Situation & Route Cleanly**:
   - *Vague idea / unresolved design trade-offs* → run `grill-me`, then `to-spec` → `to-issues`.
   - *Unfamiliar brownfield codebase* → run `common-ground` + `improve-codebase-architecture`.
   - *Deep stack bug or mystery regression* → run `root-cause-tracing` + `systematic-debugging`.
   - *Clear feature ready to build* → slice vertically with `tdd-vertical-slices` + `karpathy-guidelines`.
   - *Risky architectural bet* → stress-test first with `the-fool` (Pre-Mortem / Red Team).
3. **Recommend One Concrete Next Step**: Present a short situational map (Knowns / Unknowns / Highest-Leverage Next Move) and confirm direction before editing code.
"#,
    },
    BuiltinSkillDef {
        name: "teach",
        content: r#"---
name: "teach"
description: "Interactive active-recall technical teaching (mattpocock/skills): build durable mental models using codebase-grounded examples and brief retrieval checks instead of passive prose walls."
category: "docs"
kind: "workflow"
globs: []
triggers: ["teach", "teach me", "help me understand", "explain interactively", "learn this codebase", "mental model", "walk me through"]
allowed_tools: ["read_file", "code_explore", "ask_user"]
always_apply: false
---

# Interactive Active-Recall Teaching (`mattpocock/skills`)

## Teaching Protocol
1. **Anchor in Real Code**: Teach concepts through exact files, types, and control flow in the user's actual workspace rather than abstract textbook toy examples.
2. **Chunk Into Small Mental Models**: Explain ONE core invariant at a time (4–8 lines + a crisp minimal diagram or code slice) before moving to edge cases.
3. **Effortful Retrieval Over Passive Reading**: After introducing a concept, offer a quick 1-question prediction or diagnostic prompt (*"What happens here if X is empty?"*) when the user is learning interactively, then build on their answer directly without condescension or filler.
"#,
    },
];
