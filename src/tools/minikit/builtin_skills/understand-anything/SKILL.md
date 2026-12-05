---
name: "understand-anything"
description: "Knowledge-graph codebase comprehension, business-domain mapping & onboarding tour workflow (Egonex-AI/Understand-Anything): combines deterministic AST/CodeGraph + non-code infra mapping, 2-pass tested_by linking, layered architecture & domain->flow->step narratives, dependency-ordered onboarding tours, and PR blast-radius diff impact."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["understand-anything", "understand anything", "understand codebase", "codebase knowledge graph", "onboarding tour", "business domain map", "diff blast radius", "map architecture layers", "onboard to repo"]
allowed_tools: ["graph_query", "locate_symbol", "grep_search", "file_search", "read_file", "batch_read", "git_diff", "delegate_task", "write_file"]
always_apply: false
---

# Codebase Knowledge Graph & Guided Onboarding (`Egonex-AI/Understand-Anything`)

Turn unfamiliar repositories into clear, layered, queryable mental models by pairing **`minicode`'s deterministic Tree-sitter AST `CodeGraph`** (`graph_query`, `locate_symbol`) with structured semantic analysis — never dumping raw hairball dependency lists or reading 200k LOC blindly.

## 5-Phase Comprehension & Onboarding Pipeline
1. **Phase 1 — Deterministic Skeleton First (`graph_query` + Manifests)**:
   - Inspect root manifest (`Cargo.toml`, `package.json`, `pyproject.toml`, `go.mod`), `README.md`, entrypoints, and `graph_query` centrality/communities before opening individual files.
   - Index **non-code & infra artifacts** alongside source files: Dockerfiles, CI workflows, SQL migrations, OpenAPI/GraphQL/Protobuf schemas, configs, and docs (`configures`, `deploys`, `defines_schema`, `documents`, `triggers`).
2. **Phase 2 — Batched Semantic Analysis & Thin Orchestrator Context**:
   - Group related modules into coherent batches (respecting import neighborhoods); delegate independent directory/subsystem sweeps to `delegate_task(role="scout")` workers so raw code stays out of main context and only structured summaries + exported symbols return.
   - Link tests cleanly via **2-pass `tested_by` mapping** (production module -> test file/suite) so every core module is labeled `tested` or `untested`.
3. **Phase 3 — Architectural Layers & Business Domain Flows**:
   - Group modules into clear **architectural layers** (Entry/CLI/API -> Orchestration/Domain -> Persistence/Infra -> Shared Primitives).
   - When mapping business workflows (`/understand-domain`), model **`domain -> flow -> step`** chains explicitly with entry type (`http` | `cli` | `event` | `cron` | `manual`), core entities, invariants/business rules, and cross-domain handoffs.
4. **Phase 4 — Dependency-Ordered Onboarding Tour**:
   - Generate a progressive reading tour starting from the real entrypoint (`main.rs`, `App.tsx`, `index.ts`) through core data flows -> state/persistence -> verification/tests, citing exact `file:line` anchors for every stop.
5. **Phase 5 — Diff Blast-Radius Mode (`/understand-diff`)**:
   - On PRs or working-tree changes (`git_diff`), map modified symbols to direct callers, transitive dependents (`graph_query`), affected business flows, and missing `tested_by` coverage — flagging high-centrality chokepoints first.
