use serde::{Deserialize, Serialize};

/// Concurrency safety classification for tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSafetyLevel {
    /// Pure inspection / read-only tool. Side-effect free, idempotent,
    /// safe to run concurrently in parallel with other read-only tools.
    ReadOnly,
    /// Mutating or stateful tool (modifies files, executes shell commands,
    /// alters git state, or spawns mutating subagents).
    /// Must execute sequentially as a barrier stage.
    Mutating,
    /// Meta/control-plane tool that reconfigures the agent loop or active schemas
    /// (e.g. `activate_tools`). Must execute sequentially and immediately trigger
    /// dynamic state reloading.
    ControlBarrier,
}

impl ToolSafetyLevel {
    /// Returns true if this tool is completely read-only and safe for parallel execution.
    #[inline]
    pub fn is_read_only(&self) -> bool {
        matches!(self, Self::ReadOnly)
    }

    /// Returns true if this tool requires sequential isolation as a barrier.
    #[inline]
    pub fn is_barrier(&self) -> bool {
        matches!(self, Self::Mutating | Self::ControlBarrier)
    }

    /// Returns true if this tool is a control-plane reconfigurer.
    #[inline]
    #[allow(dead_code)]
    pub fn is_control_barrier(&self) -> bool {
        matches!(self, Self::ControlBarrier)
    }
}

/// Classifies a tool by name into its explicit concurrency safety level, returning `None`
/// for unrecognized tool names (which [`classify_tool`] fail-safely maps to `Mutating`).
#[must_use]
pub fn classify_explicit_tool(name: &str) -> Option<ToolSafetyLevel> {
    if matches!(name, "activate_tools" | "ask_user") {
        return Some(ToolSafetyLevel::ControlBarrier);
    }

    // MCP tools default to sequential barrier execution for external safety
    if name.starts_with(crate::constants::MCP_TOOL_PREFIX) {
        return Some(ToolSafetyLevel::Mutating);
    }

    let level = match name {
        // Filesystem Inspection (Read-Only)
        "read_file"
        | "batch_read"
        | "look_at"
        | "list_dir"
        | "file_info"
        | "get_transaction_status" => ToolSafetyLevel::ReadOnly,

        // Filesystem Mutations & Transactions
        "write_file"
        | "patch_file"
        | "replace_in_files"
        | "repair_patch"
        | "ast_replace_node"
        | "ast_grep_rewrite"
        | "delete_file"
        | "create_dir"
        | "copy_file"
        | "move_file"
        | "begin_transaction"
        | "commit_transaction"
        | "rollback_transaction" => ToolSafetyLevel::Mutating,

        // Search & AST Tools (Read-Only)
        "grep_search"
        | "file_search"
        | "locate_symbol"
        | "hybrid_search"
        | "semantic_search"
        | "search_symbols_semantic"
        | "ast_query"
        | "ast_extract_symbol"
        | "ast_diff"
        | "ast_grep_search"
        | "locate_fault" => ToolSafetyLevel::ReadOnly,

        // Exploration & CodeGraph Tools (Read-Only)
        "code_explore"
        | "diff_impact"
        | "code_explain"
        | "code_trace"
        | "code_impact"
        | "graph_query"
        | "blast_radius"
        | "get_ast_outline"
        | "score_task_complexity"
        | "check_architecture"
        | "audit_architecture"
        | "impact_analysis"
        | "repo_map"
        | "graph_visualize"
        | "semantic_code_search"
        | "workspace_monorepo_map"
        | "trace_dataflow"
        | "test_coverage_gaps"
        | "code_smells"
        | "architecture_invariants"
        | "dead_code_sweep"
        | "optimize_token_budget" => ToolSafetyLevel::ReadOnly,

        // CodeGraph & Session Mutations
        "ast_refactor"
        | "sync_code_graph"
        | "generate_architecture_docs"
        | "checkpoint_session"
        | "rewind_session" => ToolSafetyLevel::Mutating,

        // Git & GitHub Inspection (Read-Only)
        "git_status" | "git_diff" | "git_log" | "git_conflicts" | "git_review"
        | "git_branch_list" | "git_show" | "github_issue_view" | "github_issue_list"
        | "github_pr_view" | "github_pr_diff" | "github_ci_status" | "github_ci_logs" => {
            ToolSafetyLevel::ReadOnly
        }

        // Git & GitHub Mutations
        "git_init"
        | "git_commit"
        | "git_push"
        | "git_pull"
        | "git_checkout"
        | "git_branch"
        | "git_reset"
        | "git_stash"
        | "create_pr"
        | "github_issue_create"
        | "github_pr_create"
        | "resolve_git_conflicts"
        | "synthesize_commits" => ToolSafetyLevel::Mutating,

        // Terminal / Command Execution (Mutating Barrier)
        "exec_cmd" | "sandbox_exec" => ToolSafetyLevel::Mutating,

        // Web & Browser Tools
        "search_web"
        | "webfetch"
        | "browser_snapshot"
        | "browser_debug_bundle"
        | "browser_debug_logs"
        | "browser_metrics"
        | "browser_check_injection"
        | "browser_qa_audit"
        | "browser_inspect_dom"
        | "browser_research"
        | "browser_web_diagnose"
        | "crawl_sitemap"
        | "search_crawled_docs" => ToolSafetyLevel::ReadOnly,
        "browser_navigate"
        | "browser_close"
        | "browser_batch"
        | "browser_mock_route"
        | "browser_interact"
        | "browser_click"
        | "browser_fill"
        | "browser_scroll"
        | "browser_scroll_horizontal"
        | "browser_hover"
        | "browser_select_option"
        | "browser_badges"
        | "browser_aura"
        | "browser_tabs"
        | "browser_eval"
        | "browser_screenshot"
        | "browser_emulate"
        | "browser_state"
        | "browser_pdf"
        | "crawl_documentation"
        | "flutter_debug" => ToolSafetyLevel::Mutating,

        // MiniKit Scaffolding, Package & Skill Tools
        "kit_stack_list"
        | "kit_stack_show"
        | "kit_skill_list"
        | "kit_skill_show"
        | "kit_info"
        | "kit_pkg_info"
        | "kit_outdated"
        | "kit_pkg_outdated"
        | "kit_doctor"
        | "kit_block_list"
        | "kit_block_show"
        | "minikit_block_list"
        | "minikit_block_show"
        | "minikit_stack_list"
        | "minikit_stack_show"
        | "minikit_skill_list"
        | "minikit_skill_show"
        | "minikit_info"
        | "minikit_pkg_info"
        | "minikit_outdated"
        | "minikit_pkg_outdated"
        | "minikit_doctor" => ToolSafetyLevel::ReadOnly,

        "kit_stack_add"
        | "kit_stack_new"
        | "kit_stack_remove"
        | "kit_stack_reset"
        | "kit_stack_diff"
        | "kit_block_add"
        | "minikit_block_add"
        | "kit_skill_install"
        | "kit_skill_remove"
        | "kit_add"
        | "kit_pkg_add"
        | "kit_remove"
        | "kit_pkg_remove"
        | "kit_sync"
        | "minikit_stack_add"
        | "minikit_stack_new"
        | "minikit_stack_remove"
        | "minikit_stack_reset"
        | "minikit_stack_diff"
        | "minikit_skill_install"
        | "minikit_skill_remove"
        | "minikit_add"
        | "minikit_pkg_add"
        | "minikit_remove"
        | "minikit_pkg_remove"
        | "minikit_sync"
        | "kit_stack_snapshot"
        | "minikit_stack_snapshot"
        | "kit_stack_export"
        | "minikit_stack_export" => ToolSafetyLevel::Mutating,

        // Multi-Agent & Reasoning Inspection
        "explore_hypotheses"
        | "evaluate_branch"
        | "evaluate_all_branches"
        | "compare_branches"
        | "select_best_branch"
        | "recall_episodes"
        | "scratchpad_read"
        | "scratchpad_list"
        | "read_worker_messages"
        | "prune_context"
        | "critic_review"
        | "sequential_thinking"
        | "list_reproducers"
        | "get_agent_config"
        | "test_provider_connection"
        | "list_available_models" => ToolSafetyLevel::ReadOnly,

        // Multi-Agent Mutations
        "delegate_task"
        | "spawn_subagent"
        | "dispatch_subagent"
        | "fanout_subagents"
        | "manage_subagents"
        | "send_message"
        | "send_worker_message"
        | "scratchpad_write"
        | "record_episode"
        | "prune_branches"
        | "execute_task_dag"
        | "merge_subagent_worktree"
        | "synthesize_reproducer"
        | "verify_reproducer"
        | "repair_diagnostics"
        | "update_agent_config" => ToolSafetyLevel::Mutating,

        // Memory & Context Inspection (Read-Only)
        "read_plan"
        | "view_memory"
        | "inspect_skill"
        | "list_skills"
        | "lsp_diagnostics"
        | "lsp_goto_definition"
        | "lsp_find_references"
        | "wiki_read"
        | "wiki_search"
        | "okf_attest"
        | "hybrid_retrieve"
        | "retrieve_observation" => ToolSafetyLevel::ReadOnly,

        // Memory & Context Mutations
        "remember_fact"
        | "update_fact"
        | "forget_fact"
        | "create_plan"
        | "log_finding"
        | "record_decision"
        | "project_brain"
        | "update_progress"
        | "archive_plan"
        | "create_skill"
        | "wiki_write"
        | "okf_bundle"
        | "dox_tree"
        | "context_fs"
        | "quarantine_flaky_tests" => ToolSafetyLevel::Mutating,

        // MiniPower Autonomous Methodology & Verification Inspection
        "power_status"
        | "minipower_status"
        | "power_brainstorm"
        | "minipower_brainstorm"
        | "power_review"
        | "minipower_review"
        | "power_verify"
        | "minipower_verify"
        | "power_diagnose"
        | "minipower_diagnose"
        | "project_doctor"
        | "minidoctor"
        | "doctor" => ToolSafetyLevel::ReadOnly,

        // MiniPower Planning & Worktree Task Execution
        "power_plan"
        | "minipower_plan"
        | "power_worktree_task"
        | "minipower_worktree_task"
        | "power_task"
        | "power_speckit"
        | "minipower_speckit"
        | "speckit"
        | "power_evidence"
        | "minipower_evidence"
        | "rea_evidence"
        | "power_perf"
        | "minipower_perf"
        | "fast_anything" => ToolSafetyLevel::Mutating,

        // MiniBlocks UI Component & Design Token Warehouse (ReadOnly)
        "block_search"
        | "miniblock_search"
        | "block_get"
        | "miniblock_get"
        | "block_palettes"
        | "miniblock_palettes"
        | "block_gradients"
        | "miniblock_gradients"
        | "block_stats"
        | "miniblock_stats"
        | "design_motion"
        | "motion_math" => ToolSafetyLevel::ReadOnly,

        // MiniBlocks UI Component, Design System & Audit Mutations
        "block_insert" | "miniblock_insert" | "block_save" | "miniblock_save" | "block_update"
        | "miniblock_update" | "block_delete" | "miniblock_delete" | "block_scaffold"
        | "miniblock_scaffold" | "block_import" | "miniblock_import" | "design_audit"
        | "impeccable_audit" | "taste_gate" | "design_system" | "design_md" | "taste_deal" => {
            ToolSafetyLevel::Mutating
        }

        // MiniTask Process Vault
        "minitask" => ToolSafetyLevel::Mutating,

        // MiniVault Multi-tier Agent Skills & Storage (ReadOnly)
        "vault_search" | "vault_show" | "vault_bundle_list" | "vault_gotchas_list"
        | "vault_scan" | "vault_eval" => ToolSafetyLevel::ReadOnly,

        // MiniVault Mutations & Lifecycle
        "vault_load"
        | "vault_unload"
        | "vault_create"
        | "vault_update"
        | "vault_delete"
        | "vault_import_url"
        | "vault_bundle_load"
        | "vault_bundle_create"
        | "vault_ingest_source"
        | "vault_gotcha_add"
        | "vault_sleep"
        | "vault_seek"
        | "vault_export" => ToolSafetyLevel::Mutating,

        _ => return None,
    };

    Some(level)
}

/// Classifies a tool by name into its corresponding concurrency safety level.
pub fn classify_tool(name: &str) -> ToolSafetyLevel {
    // Fail-safe default: treat any unrecognized tool as Mutating barrier
    classify_explicit_tool(name).unwrap_or(ToolSafetyLevel::Mutating)
}

/// Classifies a tool call using both tool name and JSON arguments so multi-action tools
/// (`project_brain`, `vault_seek`) allow read-only actions to run concurrently while write
/// actions remain sequential `Mutating` barriers.
pub fn classify_tool_with_args(name: &str, args: &serde_json::Value) -> ToolSafetyLevel {
    let canonical = crate::tools::meta::canonical_name(name);
    match canonical {
        "project_brain" => {
            let action = args
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            match action {
                "list" | "read" | "search" | "validate" => ToolSafetyLevel::ReadOnly,
                _ => ToolSafetyLevel::Mutating,
            }
        }
        "vault_seek" => {
            let apply = args
                .get("apply")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            match apply {
                true => ToolSafetyLevel::Mutating,
                false => ToolSafetyLevel::ReadOnly,
            }
        }
        "design_audit" => {
            let action = args
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("gate");
            match action {
                "waive" => ToolSafetyLevel::Mutating,
                _ => ToolSafetyLevel::ReadOnly,
            }
        }
        "design_system" => {
            let action = args
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("list_presets");
            let writes = args
                .get("write")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            match (action, writes) {
                ("deal", _) | ("apply_preset" | "apply", true) => ToolSafetyLevel::Mutating,
                _ => ToolSafetyLevel::ReadOnly,
            }
        }
        "power_evidence" => {
            let action = args
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("summary");
            match action {
                "summary" | "verify" | "correlate" | "harden_audit" | "harden" | "bla" => {
                    ToolSafetyLevel::ReadOnly
                }
                _ => ToolSafetyLevel::Mutating,
            }
        }
        "power_perf" => {
            let action = args
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("scan");
            match action {
                "scan" => ToolSafetyLevel::ReadOnly,
                _ => ToolSafetyLevel::Mutating,
            }
        }
        "manage_subagents" => {
            let action = args
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("list");
            match action {
                "list" | "status" | "inspect" | "transcript" | "read_transcript" => {
                    ToolSafetyLevel::ReadOnly
                }
                _ => ToolSafetyLevel::Mutating,
            }
        }
        "browser_tabs" | "browser_state" => {
            let action = args
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("list");
            match action {
                "list" | "status" => ToolSafetyLevel::ReadOnly,
                _ => ToolSafetyLevel::Mutating,
            }
        }
        _ => classify_tool(canonical),
    }
}

/// Declarative capability bitflags describing tool behavior so agent-loop hooks and
/// reconcilers query structured capabilities instead of repeating hardcoded tool-name lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToolCapabilities(u16);

impl ToolCapabilities {
    pub const READ_ONLY: u16 = 1 << 0;
    pub const MUTATES_FS: u16 = 1 << 1;
    pub const SHELL_EXEC: u16 = 1 << 2;
    pub const VERIFICATION: u16 = 1 << 3;
    pub const CONTENT_READER: u16 = 1 << 4;
    pub const CONTROL_BARRIER: u16 = 1 << 5;
    pub const SUBAGENT_DISPATCH: u16 = 1 << 6;
    pub const SKILL_LOADER: u16 = 1 << 7;
    pub const SKILL_UNLOADER: u16 = 1 << 8;
    pub const PHASE_BOUNDARY: u16 = 1 << 9;

    #[inline]
    #[must_use]
    pub const fn has(self, flag: u16) -> bool {
        (self.0 & flag) != 0
    }

    #[inline]
    #[must_use]
    pub const fn is_shell_exec(self) -> bool {
        self.has(Self::SHELL_EXEC)
    }

    #[inline]
    #[must_use]
    pub const fn is_verification(self) -> bool {
        self.has(Self::VERIFICATION)
    }

    #[inline]
    #[must_use]
    pub const fn is_content_reader(self) -> bool {
        self.has(Self::CONTENT_READER)
    }

    #[inline]
    #[must_use]
    pub const fn is_skill_loader(self) -> bool {
        self.has(Self::SKILL_LOADER)
    }

    #[inline]
    #[must_use]
    pub const fn is_skill_unloader(self) -> bool {
        self.has(Self::SKILL_UNLOADER)
    }

    #[inline]
    #[must_use]
    pub const fn is_phase_boundary(self) -> bool {
        self.has(Self::PHASE_BOUNDARY)
    }
}

/// Resolves structured [`ToolCapabilities`] for any canonical or aliased tool name.
#[must_use]
pub fn tool_capabilities(name: &str) -> ToolCapabilities {
    let canonical = crate::tools::meta::canonical_name(name);
    let mut bits = 0u16;
    match classify_tool(canonical) {
        ToolSafetyLevel::ReadOnly => bits |= ToolCapabilities::READ_ONLY,
        ToolSafetyLevel::ControlBarrier => bits |= ToolCapabilities::CONTROL_BARRIER,
        ToolSafetyLevel::Mutating => {}
    }
    if crate::constants::FILE_MODIFYING_TOOLS.contains(&canonical) {
        bits |= ToolCapabilities::MUTATES_FS;
    }
    if matches!(
        canonical,
        "exec_cmd" | "sandbox_exec" | "bash" | "shell" | "run_command"
    ) {
        bits |= ToolCapabilities::SHELL_EXEC;
    }
    if matches!(
        canonical,
        "power_verify"
            | "minipower_verify"
            | "project_doctor"
            | "minidoctor"
            | "doctor"
            | "lsp_diagnostics"
            | "browser_qa_audit"
    ) {
        bits |= ToolCapabilities::VERIFICATION;
    }
    if matches!(canonical, "read_file" | "look_at" | "batch_read") {
        bits |= ToolCapabilities::CONTENT_READER;
    }
    if is_subagent_dispatch_tool(canonical) {
        bits |= ToolCapabilities::SUBAGENT_DISPATCH;
    }
    if matches!(
        canonical,
        "vault_show" | "vault_load" | "kit_skill_show" | "kit_skill_install"
    ) {
        bits |= ToolCapabilities::SKILL_LOADER;
    }
    if matches!(
        canonical,
        "vault_unload" | "vault_delete" | "kit_skill_remove"
    ) {
        bits |= ToolCapabilities::SKILL_UNLOADER;
    }
    if (bits & ToolCapabilities::VERIFICATION) != 0
        || matches!(canonical, "update_progress" | "archive_plan" | "git_commit")
    {
        bits |= ToolCapabilities::PHASE_BOUNDARY;
    }
    ToolCapabilities(bits)
}

/// Convenience helper to check if a tool is read-only.
#[inline]
#[allow(dead_code)]
pub fn is_read_only(name: &str) -> bool {
    classify_tool(name).is_read_only()
}

/// Convenience helper to check if a tool requires a sequential barrier.
#[inline]
#[allow(dead_code)]
pub fn is_barrier(name: &str) -> bool {
    classify_tool(name).is_barrier()
}

/// Returns true if a mutating tool is a targeted single-file mutation (`write_file` or `patch_file`)
/// that can safely execute in parallel with other file mutations when targeting disjoint file paths.
#[inline]
pub fn is_parallelizable_file_mutation(name: &str) -> bool {
    matches!(name, "write_file" | "patch_file")
}

/// Returns true if a tool is a subagent dispatch tool (`dispatch_subagent`, `delegate_task`,
/// `invoke_subagent`, `spawn_subagent`).
#[inline]
pub fn is_subagent_dispatch_tool(name: &str) -> bool {
    matches!(
        name,
        "dispatch_subagent" | "delegate_task" | "invoke_subagent" | "spawn_subagent"
    )
}

/// Normalizes a relative path or boundary prefix by canonicalizing slashes and resolving `.` / `..`.
pub fn normalize_boundary_prefix(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let replaced = trimmed.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for segment in replaced.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    if parts.is_empty() {
        Some(".".to_string())
    } else {
        Some(parts.join("/"))
    }
}

/// Returns true if two normalized relative path prefixes overlap (one is equal to or a directory ancestor of the other).
pub fn boundary_paths_overlap(a: &str, b: &str) -> bool {
    if a == b || a == "." || b == "." || a.is_empty() || b.is_empty() {
        return true;
    }
    if let Some(rest) = a.strip_prefix(b) {
        if rest.starts_with('/') {
            return true;
        }
    }
    if let Some(rest) = b.strip_prefix(a) {
        if rest.starts_with('/') {
            return true;
        }
    }
    false
}

/// Concurrency isolation profile for a subagent dispatch tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubagentIsolationProfile {
    /// Non-blocking background spawn (`dispatch_subagent` or `run_in_background: true`).
    /// Returns a worker handle immediately and is supervised by `SubagentPool`.
    NonBlockingBackground,
    /// Synchronous read-only specialist role (`scout`, `architect`, `planner`, `reviewer`, `security`, `vision`).
    /// Never mutates workspace files; safe to execute concurrently in parallel.
    ReadOnlyRole,
    /// Synchronous mutating role executing inside an isolated Git Worktree (`isolate_worktree: true`).
    /// Safe to execute concurrently in parallel with other isolated or read-only subagents.
    IsolatedWorktree,
    /// Synchronous mutating role with explicit cooperative `file_boundaries`.
    /// Safe to execute concurrently with other subagents iff their boundary prefix sets are mutually disjoint.
    BoundedShared(Vec<String>),
    /// Synchronous mutating role operating on the shared workspace without explicit `file_boundaries` or worktree isolation.
    /// Must execute sequentially as a barrier.
    UnboundedSharedMutating,
}

impl SubagentIsolationProfile {
    /// Derives the isolation profile of a tool call if it is a subagent dispatch tool.
    pub fn from_tool_call(name: &str, args: &serde_json::Value) -> Option<Self> {
        if !is_subagent_dispatch_tool(name) {
            return None;
        }

        if name == "dispatch_subagent"
            || crate::tools::param::opt_bool(args, "run_in_background", false)
        {
            return Some(Self::NonBlockingBackground);
        }

        let role_str =
            crate::tools::param::get_str_with_aliases(args, &["role", "subagent_type", "category"]);
        let role = role_str
            .map(crate::agent::subagent::types::SubagentRole::from_str_loose)
            .unwrap_or(crate::agent::subagent::types::SubagentRole::Coder);

        if !role.is_mutating() {
            return Some(Self::ReadOnlyRole);
        }

        let isolate_wt = crate::tools::param::opt_bool(args, "isolate_worktree", false)
            || crate::tools::param::opt_str(args, "workspace_mode")
                .is_some_and(|m| m.eq_ignore_ascii_case("worktree"));
        if isolate_wt {
            return Some(Self::IsolatedWorktree);
        }

        let boundaries: Vec<String> =
            crate::tools::param::opt_string_array(args, "file_boundaries")
                .unwrap_or_default()
                .into_iter()
                .filter_map(|b| normalize_boundary_prefix(&b))
                .collect();

        if !boundaries.is_empty() {
            Some(Self::BoundedShared(boundaries))
        } else {
            Some(Self::UnboundedSharedMutating)
        }
    }

    /// Returns true if this subagent call is eligible to participate in a parallel execution stage.
    #[inline]
    pub fn can_batch_in_parallel(&self) -> bool {
        !matches!(self, Self::UnboundedSharedMutating)
    }

    /// Returns true if this subagent call conflicts with another subagent call in the same parallel batch.
    pub fn conflicts_with(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::UnboundedSharedMutating, _) | (_, Self::UnboundedSharedMutating) => true,
            (Self::BoundedShared(bounds_a), Self::BoundedShared(bounds_b)) => bounds_a
                .iter()
                .any(|a| bounds_b.iter().any(|b| boundary_paths_overlap(a, b))),
            _ => false,
        }
    }
}

/// Extracts and normalizes the target file path from a tool call's JSON arguments.
/// Normalizes path separators and strips leading `./` so equivalent relative paths match.
pub fn normalize_mutation_target(args: &serde_json::Value) -> Option<String> {
    let raw = crate::tools::param::get_str_with_aliases(
        args,
        &["path", "file_path", "filepath", "file", "target_file"],
    )?;
    normalize_boundary_prefix(raw)
}

static FILE_MUTATION_LOCKS: std::sync::OnceLock<
    std::sync::Mutex<
        std::collections::HashMap<std::path::PathBuf, std::sync::Arc<tokio::sync::Mutex<()>>>,
    >,
> = std::sync::OnceLock::new();

/// Acquires an exclusive per-file async lock for `workspace_root.join(rel_path)`.
/// Guarantees that concurrent mutations to the same file are strictly serialized in FIFO order,
/// while mutations to distinct files proceed concurrently without contention.
pub async fn acquire_file_mutation_lock(
    workspace_root: &std::path::Path,
    rel_path: &str,
) -> tokio::sync::OwnedMutexGuard<()> {
    let normalized = normalize_mutation_target(&serde_json::json!({ "path": rel_path }))
        .unwrap_or_else(|| rel_path.trim().to_string());
    let candidate = workspace_root.join(&normalized);
    let key = std::fs::canonicalize(&candidate).unwrap_or(candidate);

    let file_mutex = {
        let map_mutex = FILE_MUTATION_LOCKS
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        let mut map = map_mutex.lock().unwrap_or_else(|p| p.into_inner());
        if map.len() > 128 {
            map.retain(|_, arc| std::sync::Arc::strong_count(arc) > 1);
        }
        map.entry(key)
            .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    };

    file_mutex.lock_owned().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_only_tools_classified() {
        assert_eq!(classify_tool("read_file"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("grep_search"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("locate_symbol"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("locate_fault"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("git_status"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("git_diff"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("search_web"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("code_explore"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("power_status"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("power_verify"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("power_review"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("power_brainstorm"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("block_search"), ToolSafetyLevel::ReadOnly);
        assert_eq!(classify_tool("block_palettes"), ToolSafetyLevel::ReadOnly);
        assert!(is_read_only("read_file"));
        assert!(!is_barrier("read_file"));
    }

    #[test]
    fn test_mutating_tools_classified() {
        assert_eq!(classify_tool("write_file"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("patch_file"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("ast_replace_node"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("exec_cmd"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("git_commit"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("fanout_subagents"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("create_plan"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("power_plan"), ToolSafetyLevel::Mutating);
        assert_eq!(
            classify_tool("power_worktree_task"),
            ToolSafetyLevel::Mutating
        );
        assert_eq!(classify_tool("block_insert"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("block_scaffold"), ToolSafetyLevel::Mutating);
        assert_eq!(classify_tool("project_brain"), ToolSafetyLevel::Mutating);
        assert_eq!(
            classify_tool_with_args("project_brain", &serde_json::json!({"action": "read"})),
            ToolSafetyLevel::ReadOnly
        );
        assert_eq!(
            classify_tool_with_args("project_brain", &serde_json::json!({"action": "search"})),
            ToolSafetyLevel::ReadOnly
        );
        assert_eq!(
            classify_tool_with_args(
                "project_brain",
                &serde_json::json!({"action": "update_truth"})
            ),
            ToolSafetyLevel::Mutating
        );
        assert!(!is_read_only("write_file"));
        assert!(is_barrier("write_file"));
    }

    #[test]
    fn test_control_barrier_classified() {
        assert_eq!(
            classify_tool("activate_tools"),
            ToolSafetyLevel::ControlBarrier
        );
        assert_eq!(classify_tool("ask_user"), ToolSafetyLevel::ControlBarrier);
        assert!(is_barrier("activate_tools"));
        assert!(is_barrier("ask_user"));
        assert!(classify_tool("activate_tools").is_control_barrier());
        assert!(classify_tool("ask_user").is_control_barrier());
    }

    #[test]
    fn test_mcp_tools_default_to_mutating() {
        assert_eq!(
            classify_tool("mcp__github__get_issue"),
            ToolSafetyLevel::Mutating
        );
        assert!(is_barrier("mcp__server__tool"));
    }

    #[test]
    fn test_unknown_tools_default_to_mutating() {
        assert_eq!(classify_tool("some_future_tool"), ToolSafetyLevel::Mutating);
        assert!(is_barrier("some_future_tool"));
    }

    #[test]
    fn test_all_registered_schemas_have_classification() {
        let schemas = crate::tools::ToolRegistry::get_tool_schemas();
        let mut read_only_count = 0;
        let mut mutating_count = 0;
        let mut barrier_count = 0;

        for s in &schemas {
            let safety = classify_explicit_tool(&s.name).unwrap_or_else(|| {
                panic!(
                    "Registered tool '{}' is missing an explicit entry in concurrency::classify_explicit_tool",
                    s.name
                )
            });
            match safety {
                ToolSafetyLevel::ReadOnly => read_only_count += 1,
                ToolSafetyLevel::Mutating => mutating_count += 1,
                ToolSafetyLevel::ControlBarrier => barrier_count += 1,
            }
        }

        assert!(
            read_only_count > 20,
            "Expected substantial read-only tools, found {}",
            read_only_count
        );
        assert!(
            mutating_count > 10,
            "Expected substantial mutating tools, found {}",
            mutating_count
        );
        assert_eq!(
            read_only_count + mutating_count + barrier_count,
            schemas.len()
        );
    }

    #[test]
    fn test_subagent_isolation_profile_and_boundary_overlap() {
        use serde_json::json;

        assert!(boundary_paths_overlap("src/ui", "src/ui"));
        assert!(boundary_paths_overlap("src/ui", "src/ui/modals.rs"));
        assert!(boundary_paths_overlap("src/ui/modals.rs", "src/ui"));
        assert!(!boundary_paths_overlap("src/ui", "src/ui_extra"));
        assert!(!boundary_paths_overlap("src/ui", "src/agent"));

        let bg = SubagentIsolationProfile::from_tool_call(
            "dispatch_subagent",
            &json!({"role": "coder", "prompt": "build hero"}),
        );
        assert_eq!(bg, Some(SubagentIsolationProfile::NonBlockingBackground));

        let ro = SubagentIsolationProfile::from_tool_call(
            "delegate_task",
            &json!({"role": "scout", "prompt": "audit codebase"}),
        );
        assert_eq!(ro, Some(SubagentIsolationProfile::ReadOnlyRole));

        let wt = SubagentIsolationProfile::from_tool_call(
            "delegate_task",
            &json!({"role": "coder", "isolate_worktree": true, "prompt": "refactor"}),
        );
        assert_eq!(wt, Some(SubagentIsolationProfile::IsolatedWorktree));

        let b1 = SubagentIsolationProfile::from_tool_call(
            "delegate_task",
            &json!({"role": "coder", "file_boundaries": ["./src/ui/"], "prompt": "ui"}),
        )
        .unwrap();
        let b2 = SubagentIsolationProfile::from_tool_call(
            "delegate_task",
            &json!({"role": "coder", "file_boundaries": ["src/agent"], "prompt": "agent"}),
        )
        .unwrap();
        let b3 = SubagentIsolationProfile::from_tool_call(
            "delegate_task",
            &json!({"role": "coder", "file_boundaries": ["src/ui/modals.rs"], "prompt": "modal"}),
        )
        .unwrap();

        assert!(b1.can_batch_in_parallel());
        assert!(!b1.conflicts_with(&b2));
        assert!(b1.conflicts_with(&b3));

        let unbounded = SubagentIsolationProfile::from_tool_call(
            "delegate_task",
            &json!({"role": "coder", "prompt": "edit everything"}),
        )
        .unwrap();
        assert_eq!(unbounded, SubagentIsolationProfile::UnboundedSharedMutating);
        assert!(!unbounded.can_batch_in_parallel());
    }
}
