# `minicode` Tool System & `ToolLattice` Management Architecture (`v0.7.5`)

> **Canonical Reference for `minicode` Tool Management, Embedded Zero-Dep `crates/tool-lattice`, Goldilocks Dynamic Selection, Wave-Based Execution, IFC Security, Argument-Pinned Approvals, and Write-Epoch Prefetching.**

---

## 1. Executive Summary & Design Philosophy

`minicode` combines its **219 native coding tools** and external **MCP (`mcp_<server>_<tool>`)** tools with an embedded, zero-dependency mathematical tool-management kernel ([`crates/tool-lattice`](../crates/tool-lattice/src/lib.rs)) wired via [`src/tools/lattice.rs`](../src/tools/lattice.rs):

- **Total Native Tool Inventory:** **`219` built-in domain tools** (`TOTAL_TOOL_COUNT = 219` in [`src/constants.rs`](../src/constants.rs)) across **`13` categories** + **`1` meta-tool (`activate_tools`)** + unlimited external **MCP** tools.
- **Zero-Reallocation Cached Catalog:** All 219 `ToolSchema`s and their normalized `ToolDescriptor`s + 256-D `HybridToolIndex` are built **once per process** via `OnceLock` (`cached_all_builtin_schemas()` in [`src/tools/category.rs`](../src/tools/category.rs), `cached_builtin_descriptors()` in [`src/tools/lattice.rs`](../src/tools/lattice.rs)).
- **10-Tool Core Baseline + ≤25-Tool Dynamic Ceiling:** Every Turn 1 in `Dynamic` mode starts with **10 core tools** (`CORE_ACTIVE_TOOL_NAMES`) and promotes high-signal domain tools via **BM25F category ranking + `GoldilocksOptimizer` (256-D `SemanticConceptEmbedder` + `OnlineToolAligner` + `ToolTransitionGraph` + Horn-clause `ReadyFrontier`)**, strictly bounded by `DEFAULT_DYNAMIC_TOOL_BUDGET = 25`.
- **100% Explicit Concurrency Coverage:** Every registered tool schema is asserted at test time to have an explicit entry in [`classify_explicit_tool`](../src/tools/concurrency.rs) (no silent fallthrough into `_ => Mutating`).

---

## 2. End-to-End Tool Execution Architecture

```mermaid
flowchart TD
    UserPrompt["User Prompt / Task"] --> Selector["1. Hybrid Selector (category.rs + lattice.rs)<br/>10 Core + BM25F + Goldilocks 256-D + ReadyFrontier + Circuit Breaker Filter"]
    Selector --> Prefix["2. KV-Cache Stabilization (prefix_cache.rs + WireCommitment)<br/>Append-Only Tail Merge + Schema Compactor"]
    Prefix --> LLM["3. LLM Stream & Tool Call Parser"]
    LLM --> Planner["4. ExecutionPlanner::plan (speculative.rs)<br/>Plan-Lifecycle Sort + Parallel Read/Disjoint-Write Waves vs Sequential Barriers"]

    Planner -->|Parallel| ParExec["5a. Pre-checked Parallel Wave (Semaphore + Per-File Mutex)"]
    Planner -->|Sequential| SeqGate["5b. Sequential Gate:<br/>Cryptographic SHA-256 ApprovalStore -> IFC Lethal Trifecta -> Write-Epoch Prefetch Cache -> PreToolUse Hooks"]

    ParExec --> Dispatch["6. ToolRegistry::dispatch_prechecked (single run_before, alias resolution, truncated write recovery)"]
    SeqGate --> Dispatch
    Dispatch --> Pipeline["7. ToolPipeline Middleware (middleware.rs)<br/>Timing -> Checkpoint -> Diff -> SecretRedactor -> Spillover -> PostToolUse Hooks"]
    Pipeline --> Finalize["8. finalize_executed_tool (tool_finalize.rs)<br/>DonutTruncator -> StuckDetector -> ToolLattice Learning (Markov, Circuit Breaker, OnlineToolAligner, WorldState, write_epoch, SHA-256 AuditLog)"]
```

---

## 3. Core Subsystems & Source Map

| Subsystem | Source | Responsibility |
| :--- | :--- | :--- |
| **Core Math Kernel** | [`crates/tool-lattice/`](../crates/tool-lattice/src/lib.rs) | Zero-dependency pure-Rust `GoldilocksOptimizer`, 256-D `SemanticConceptEmbedder`, `LogicEngine`, `OnlineToolAligner`, `ToolTransitionGraph`, `IfcRuntime`, `ApprovalStore`, `SpeculativePrefetchCache`, `AuditLog`, `WireCommitment`, `CodeModeVm`. |
| **Native Bridge** | [`src/tools/lattice.rs`](../src/tools/lattice.rs) | `OnceLock` 219-tool `ToolDescriptor` + 256-D index cache, `MinicodeToolLattice` session manager, `.minicode/tool_lattice_state.json` persistence, `.minicode/audit/tools.jsonl` SHA-256 hash-chained sink, `MiniScope` `P ⊓ R` subagent derivation, offline `SiblingCollision` auditor. |
| **Categories & Activation** | [`src/tools/category.rs`](../src/tools/category.rs) | 13 `ToolCategory` domains, `OnceLock` schema caching, unified `ActivateToolsDirective::parse`, `search_individual_tools` with 256-D semantic fallback, `DEFAULT_DYNAMIC_TOOL_BUDGET = 25` dynamic assembly. |
| **Concurrency & Locks** | [`src/tools/concurrency.rs`](../src/tools/concurrency.rs) | 100% explicit `classify_explicit_tool` + action-aware `classify_tool_with_args`, `ToolCapabilities`, `SubagentIsolationProfile`, per-file async mutation mutexes. |
| **Dispatch & Resilience** | [`src/tools/mod.rs`](../src/tools/mod.rs), [`src/tools/param.rs`](../src/tools/param.rs) | `dispatch` (direct callers) & `dispatch_prechecked` (`AgentLoop` — single `run_before`), `TOOL_ALIASES` resolution, permissive parameter aliasing, truncated `write_file` block-boundary recovery. |
| **Middleware Pipeline** | [`src/tools/middleware.rs`](../src/tools/middleware.rs) | `ReadAdmissionMiddleware` (closed-form economic shell-dump shunting), `Timing`, `Checkpoint`, `Diff`, `Redact` (`SecretRedactor`), `Spillover` (20-file redacted ring buffer), declarative `[[hooks]]`. |
| **Mandatory Approvals** | [`src/agent/loop_impl/approval.rs`](../src/agent/loop_impl/approval.rs) | Workspace-aware mandatory confirmation for destructive/remote commands (`git push/pull`, `git reset --hard`, `cargo`/`forge`/`npm` `publish`, unconfined `rm -rf`, `sudo`, browser secrets/cookies), cryptographically argument-pinned via `ApprovalStore`. |
| **MCP Runtime Shield** | [`src/mcp/shield.rs`](../src/mcp/shield.rs) | Config SSRF/shell-pipe audit, `SkillSpector` schema poisoning quarantine, canonical FNV-1a rug-pull pinning, untrusted output isolation. |

---

## 4. Security & Reliability Invariants

1. **Cryptographic Single-Use Approvals (`ApprovalStore`):** Interactive confirmations commit to `sha256(tool_id | canonical_args)`, blocking parameter-swap TOCTOU and token replay, and append `ApprovalRequested` / `ApprovalGranted` / `ApprovalConsumed` into `.minicode/audit/tools.jsonl`.
2. **IFC Lethal Trifecta Protection (`IfcRuntime`):** Secret values registered behind opaque `$ref_N` handles cannot flow into external egress tools (`webfetch`, `git_push`, `github_pr_create`, `browser_navigate`, `mcp_*`).
3. **Integrity-Gated Online Learning:** Fetching untrusted web/MCP content lowers the turn integrity watermark to `Integrity::Untrusted`, preventing prompt-injected web pages from poisoning `OnlineToolAligner` routing weights.
4. **Write-Epoch Coherent Prefetch Cache:** Every mutating (`!read_only`) tool call increments `write_epoch` in O(1), invalidating cached reads and rejecting stale in-flight stores; secret paths (`.env`, `*.pem`, `*.key`) are never cached.
5. **Monotonic `MiniScope` Subagent Delegation (`P ⊓ R`):** `SubagentRole::miniscope_capabilities(&parent_scopes)` computes exact hierarchical capability meet with `"none:none"` bottom sentinel so disjoint scopes never escalate to wildcard authority.

---

## 5. Adding a New Built-In Tool Checklist

1. Define the `ToolSchema` and `dispatch` handler in `src/tools/registry/<domain>.rs` using `param::*` alias helpers.
2. Add an explicit classification entry in [`classify_explicit_tool`](../src/tools/concurrency.rs) (and action-aware arms in `classify_tool_with_args` if multiplexed).
3. Update `TOTAL_TOOL_COUNT` in [`src/constants.rs`](../src/constants.rs).
4. Add unit/integration tests and run `nice -n 19 forge test -j 1 --test integration_tool_lattice --test integration_dynamic_tool_gating --test integration_speculative_tools` and `nice -n 19 forge clippy -j 1 --workspace -- -D warnings`.
