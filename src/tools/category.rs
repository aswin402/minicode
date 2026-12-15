use crate::agent::provider::ToolSchema;
use crate::tools::registry;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::str::FromStr;

/// Use-case domain bundles for minicode tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCategory {
    Files,
    Exec,
    Search,
    Git,
    Web,
    MiniKit,
    Codegraph,
    Agent,
    Memory,
    #[serde(alias = "power")]
    MiniPower,
    #[serde(alias = "miniblocks")]
    Blocks,
    #[serde(alias = "minidev")]
    Dev,
    #[serde(alias = "minivault")]
    Vault,
}

/// Target ceiling for default agent-facing schemas assembled automatically on Turn 1 in
/// `ToolFilterMode::Dynamic` (10 core tools + ranked primary tools from detected categories),
/// keeping prompt dilution minimal while preserving all 219 internal engines behind `activate_tools`.
pub const DEFAULT_DYNAMIC_TOOL_BUDGET: usize = 25;

impl ToolCategory {
    #[allow(non_upper_case_globals, dead_code)]
    pub const Power: ToolCategory = ToolCategory::MiniPower;

    pub const ALL: [ToolCategory; 13] = [
        ToolCategory::Files,
        ToolCategory::Exec,
        ToolCategory::Search,
        ToolCategory::Git,
        ToolCategory::Web,
        ToolCategory::MiniKit,
        ToolCategory::Codegraph,
        ToolCategory::Agent,
        ToolCategory::Memory,
        ToolCategory::MiniPower,
        ToolCategory::Blocks,
        ToolCategory::Dev,
        ToolCategory::Vault,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Exec => "exec",
            Self::Search => "search",
            Self::Git => "git",
            Self::Web => "web",
            Self::MiniKit => "minikit",
            Self::Codegraph => "codegraph",
            Self::Agent => "agent",
            Self::Memory => "memory",
            Self::MiniPower => "minipower",
            Self::Blocks => "blocks",
            Self::Dev => "dev",
            Self::Vault => "vault",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::Files => "Filesystem manipulation (read_file, patch_file, write_file, replace_in_files)",
            Self::Exec => "Terminal command execution (exec_cmd)",
            Self::Search => "Codebase search & AST patterns (grep_search, file_search, locate_symbol, hybrid_search, ast_query)",
            Self::Git => "Git version control (git_status, git_diff, git_commit, git_push, git_log, git_review)",
            Self::Web => "Web search & browser automation (webfetch, search_web, browser_navigate, browser_screenshot, browser_qa_audit)",
            Self::MiniKit => "MiniKit stack scaffolding for new apps, landing pages, packages & skills (kit_stack_add, kit_add, kit_sync)",
            Self::Codegraph => "CodeGraph architecture, graph analytics, AST refactoring & blast radius (code_explore, diff_impact, code_impact, code_trace, graph_query, ast_refactor, repo_map)",
            Self::Agent => "Multi-agent coordination & hypotheses (delegate_task, fanout_subagents, execute_task_dag, explore_hypotheses)",
            Self::Memory => "Progressive memory, two-tier planning, Git-tracked Project Brain (BRAIN.md), architecture governance & wiki (create_plan, update_progress, archive_plan, record_decision, project_brain, wiki_write)",
            Self::MiniPower => "MiniPower methodology, verification barrier, SpecKit, REA evidence & Counter-REA hardening, Fast-Anything hotspot/benchmark proof, MiniDoctor health scanner & worktree tasks (power_brainstorm, power_plan, power_review, power_verify, power_worktree_task, power_diagnose, power_speckit, power_evidence, power_perf, project_doctor)",
            Self::Blocks => "MiniBlocks UI warehouse + Core Design, Taste Dials, DESIGN.md, Impeccable Audit, Front-End Checklist, Unslop 24-pt Doctor, Prose Humanizer & Motion Physics tools (block_search, block_get, block_insert, block_save, block_update, block_delete, block_palettes, block_gradients, block_scaffold, block_stats, design_audit, design_system, design_motion)",
            Self::Dev => "Unified task manager, process vault, development servers & daemons (minitask)",
            Self::Vault => "MiniVault multi-tier agent skills warehouse, SkillSpector security scanner, SkillEvaluator quality/overlap/lift auditor, SkillOpt-Sleep consolidator, Skill Seeker & cross-agent exporter, bundles & lifecycle (vault_search, vault_show, vault_scan, vault_eval, vault_sleep, vault_seek, vault_export, vault_load, vault_unload, vault_create, vault_update, vault_delete, vault_import_url, vault_bundle_list, vault_bundle_load, vault_bundle_create)",
        }
    }

    /// Returns the curated, high-signal primary tools exposed automatically when this category
    /// is intent-detected in `ToolFilterMode::Dynamic`. All remaining tools in the category
    /// remain registered in `ToolRegistry` and can be activated via `activate_tools` or called directly.
    #[must_use]
    pub fn primary_tool_names(&self) -> &'static [&'static str] {
        match self {
            Self::Files => &[
                "read_file",
                "patch_file",
                "write_file",
                "replace_in_files",
                "batch_read",
            ],
            Self::Exec => &["exec_cmd", "sandbox_exec"],
            Self::Search => &[
                "grep_search",
                "locate_symbol",
                "file_search",
                "hybrid_search",
                "ast_query",
            ],
            Self::Git => &["git_status", "git_diff", "git_commit", "git_log"],
            Self::Web => &[
                "search_web",
                "webfetch",
                "browser_navigate",
                "browser_interact",
                "browser_screenshot",
            ],
            Self::MiniKit => &["kit_stack_add", "kit_stack_list", "kit_add", "kit_sync"],
            Self::Codegraph => &["code_explore", "graph_query", "code_impact", "diff_impact"],
            Self::Agent => &[
                "delegate_task",
                "execute_task_dag",
                "manage_subagents",
                "fanout_subagents",
            ],
            Self::Memory => &[
                "create_plan",
                "update_progress",
                "archive_plan",
                "record_decision",
                "project_brain",
                "context_fs",
            ],
            Self::MiniPower => &[
                "power_verify",
                "power_review",
                "project_doctor",
                "power_plan",
                "power_diagnose",
            ],
            Self::Blocks => &[
                "block_search",
                "block_palettes",
                "design_system",
                "design_audit",
                "design_motion",
            ],
            Self::Dev => &["minitask"],
            Self::Vault => &["vault_search", "vault_show", "vault_load", "vault_eval"],
        }
    }

    /// Returns `true` if `tool_name` is part of this category's consolidated primary tool surface.
    #[must_use]
    pub fn is_primary_tool(&self, tool_name: &str) -> bool {
        self.primary_tool_names().contains(&tool_name)
    }

    /// Returns the complete list of tool schemas belonging to this category.
    pub fn get_schemas(&self) -> Vec<ToolSchema> {
        match self {
            Self::Files => registry::fs_tools::get_schemas(),
            Self::Exec => registry::exec_tools::get_schemas(),
            Self::Search => registry::search_tools::get_schemas(),
            Self::Git => registry::git_tools::get_schemas(),
            Self::Web => registry::web_tools::get_schemas(),
            Self::MiniKit => registry::minikit_tools::get_schemas(),
            Self::Codegraph => registry::explore_tools::get_schemas(),
            Self::Agent => registry::agent_tools::get_schemas(),
            Self::Memory => registry::context_tools::get_schemas(),
            Self::MiniPower => registry::minipower_tools::get_schemas(),
            Self::Blocks => {
                let mut schemas = registry::block_tools::get_schemas();
                schemas.extend(registry::design_tools::get_schemas());
                schemas
            }
            Self::Dev => registry::dev_tools::get_schemas(),
            Self::Vault => registry::vault_tools::get_schemas(),
        }
    }
}

impl FromStr for ToolCategory {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_ascii_lowercase().trim() {
            "files" | "file" | "fs" => Ok(Self::Files),
            "exec" | "cmd" | "terminal" | "shell" => Ok(Self::Exec),
            "search" | "find" | "ast" | "symbol" => Ok(Self::Search),
            "git" | "vcs" | "diff" => Ok(Self::Git),
            "web" | "browser" | "crawl" | "internet" => Ok(Self::Web),
            "kit" | "minikit" | "stack" | "pkg" | "package" | "dep" | "dependencies" => Ok(Self::MiniKit),
            "codegraph" | "graph" | "explore" | "architecture" => Ok(Self::Codegraph),
            "agent" | "agents" | "swarm" | "subagent" => Ok(Self::Agent),
            "memory" | "plan" | "wiki" | "okf" | "attest" | "catalog" | "dox" | "brain" => Ok(Self::Memory),
            "power" | "minipower" | "superpower" | "superpowers" | "verify" | "verification" | "review" | "brainstorm" | "worktree" | "tdd" | "doctor" | "minidoctor" | "health" | "neededfix" | "evidence" | "rea" | "karpathy" | "focus" | "perf" | "benchmark" | "harden" | "bla" | "improve" | "planning" => Ok(Self::MiniPower),
            "blocks" | "block" | "miniblocks" | "component" | "components" | "palette" | "palettes" | "design" | "taste" | "impeccable" | "motion" | "design-md" | "wcag" | "checklist" | "frontend-checklist" | "unslop" | "humanize" | "humanizer" => Ok(Self::Blocks),
            "dev" | "minidev" | "server" | "servers" | "daemon" | "orchestrator" => Ok(Self::Dev),
            "vault" | "minivault" | "skill" | "skills" | "bundle" | "bundles" => Ok(Self::Vault),
            other => Err(format!(
                "Unknown tool category '{}'. Available: files, exec, search, git, web, kit, codegraph, agent, memory, power, blocks, dev, vault, all",
                other
            )),
        }
    }
}

/// JSON Schema for the `activate_tools` dynamic meta-tool.
pub fn activate_tools_schema() -> ToolSchema {
    activate_tools_schema_with_mcp(&[])
}

/// JSON Schema for the `activate_tools` dynamic meta-tool with connected MCP servers advertised.
pub fn activate_tools_schema_with_mcp(mcp_servers: &[(&str, usize)]) -> ToolSchema {
    let mut desc = "Dynamically activate a specialized tool category, specific individual tool(s) (`select:<tool_name>` or keyword search), or an MCP server into your active toolset for this turn. Available native categories: 'git', 'web', 'codegraph', 'kit' (MiniKit stacks & packages), 'power' (MiniPower methodology & verification), 'blocks' (MiniBlocks UI warehouse), 'dev' (MiniDev runtime & servers), 'vault' (MiniVault skills & bundles), 'agent', 'search', 'memory', 'files', 'exec', or 'all'.".to_string();

    if !mcp_servers.is_empty() {
        desc.push_str(" Connected MCP servers: ");
        let entries: Vec<String> = mcp_servers
            .iter()
            .map(|(name, count)| format!("'{}' ({} tools)", name, count))
            .collect();
        desc.push_str(&entries.join(", "));
        desc.push('.');
    }

    ToolSchema {
        name: "activate_tools".to_string(),
        description: desc,
        parameters: serde_json::json!({
            "type": "object",
            "properties": {
                "category": {
                    "type": "string",
                    "description": "Category name or comma-separated list (e.g. 'blocks,dev,web' in a single call; options: 'git', 'web', 'codegraph', 'minikit', 'power', 'blocks', 'dev', 'vault', 'agent', 'search', 'memory', 'files', 'exec', 'all', 'mcp'), MCP server ('mcp:<name>'), specific tool ('select:<tool_a>,<tool_b>'), or keyword search query"
                },
                "query": {
                    "type": "string",
                    "description": "Optional keyword query or comma-separated tool names to selectively activate only matching individual tool schemas without loading an entire category"
                },
                "reason": {
                    "type": "string",
                    "description": "Brief explanation of why these tools are needed for the current task"
                }
            },
            "required": ["category"]
        }),
    }
}

/// Returns the minimal, highly-optimized Core tool schemas (`CORE_ACTIVE_TOOL_NAMES`: 10 tools)
/// always exposed upfront in `Dynamic` and `CoreOnly` modes.
pub fn get_core_schemas() -> Vec<ToolSchema> {
    let mut all = collect_all_schemas(&std::collections::HashMap::new());
    all.push(activate_tools_schema());
    let mut core = Vec::with_capacity(crate::constants::CORE_ACTIVE_TOOL_NAMES.len());
    for &core_name in crate::constants::CORE_ACTIVE_TOOL_NAMES {
        if let Some(pos) = all.iter().position(|s| s.name == core_name) {
            core.push(all.swap_remove(pos));
        }
    }
    core
}

/// Formats a deterministic `<tool_registry_telemetry>` and `<available_deferred_tools>` block
/// modeled after Claude Code (`ToolSearch`) and Prime Agent (Compact Summary Pool).
/// Provides exact active, deferred, and total tool counts alongside per-category tool names
/// so the LLM never manually counts schemas or hallucinates unregistered tool names.
#[must_use]
pub fn format_tool_registry_telemetry_block(
    active_tools: &[ToolSchema],
    mcp_tools_by_server: &std::collections::HashMap<String, Vec<ToolSchema>>,
) -> String {
    format_tool_registry_telemetry_block_with_detail(active_tools, mcp_tools_by_server, true)
}

/// Formats `<tool_registry_telemetry>` with optional expansion of `<available_deferred_tools>`.
/// On zero-energy conversational prompts (where `include_deferred_catalog == false`), the
/// top-level Registry Summary and Active Tools list are preserved while the 212 deferred tool
/// names are omitted to conserve input tokens.
#[must_use]
pub fn format_tool_registry_telemetry_block_with_detail(
    active_tools: &[ToolSchema],
    mcp_tools_by_server: &std::collections::HashMap<String, Vec<ToolSchema>>,
    include_deferred_catalog: bool,
) -> String {
    let active_names_set: HashSet<&str> = active_tools.iter().map(|s| s.name.as_str()).collect();
    let mut sorted_active: Vec<&str> = active_tools.iter().map(|s| s.name.as_str()).collect();
    sorted_active.sort_unstable();

    let builtin_domain_total = crate::constants::TOTAL_TOOL_COUNT;
    let mcp_total: usize = mcp_tools_by_server.values().map(|v| v.len()).sum();
    let has_meta = active_names_set.contains("activate_tools");
    let meta_count = usize::from(has_meta);
    let total_registered_with_meta = builtin_domain_total + meta_count + mcp_total;
    let active_count = active_tools.len();
    let deferred_count = total_registered_with_meta.saturating_sub(active_count);

    let mut out = String::from("  <tool_registry_telemetry>\n");
    out.push_str(&format!(
        "    Registry Summary: {} Active Tool Schemas in Context | {} Deferred Tools (On-Demand via `activate_tools`) | {} Built-in Domain Tools + {} Meta-Tool (`activate_tools`){} = {} Total Tools\n",
        active_count,
        deferred_count,
        builtin_domain_total,
        meta_count,
        if mcp_total > 0 {
            format!(" + {} MCP Tools", mcp_total)
        } else {
            String::new()
        },
        total_registered_with_meta
    ));
    let active_formatted: Vec<String> = sorted_active.iter().map(|n| format!("`{}`", n)).collect();
    out.push_str(&format!(
        "    Active Tools ({}): {}\n",
        active_count,
        active_formatted.join(", ")
    ));
    if !include_deferred_catalog {
        out.push_str("  </tool_registry_telemetry>");
        return out;
    }
    out.push_str(
        "    <available_deferred_tools hint=\"Deferred tools are NOT sent as full JSON schemas until needed. Activate one or multiple comma-separated categories in a SINGLE call (`activate_tools(category=\\\"blocks,dev,web\\\")`) or specific tools (`activate_tools(category=\\\"select:tool_a,tool_b\\\")`), or invoke directly by name\">\n",
    );

    for cat in &ToolCategory::ALL {
        let schemas = cat.get_schemas();
        let cat_total = schemas.len();
        let mut active_in_cat: Vec<String> = Vec::new();
        let mut deferred_names: Vec<String> = Vec::new();
        for s in &schemas {
            if active_names_set.contains(s.name.as_str()) {
                active_in_cat.push(format!("`{}`", s.name));
            } else {
                deferred_names.push(format!("`{}`", s.name));
            }
        }
        active_in_cat.sort_unstable();
        deferred_names.sort_unstable();
        let active_summary = if active_in_cat.is_empty() {
            "0 active".to_string()
        } else {
            format!(
                "{} active [{}]",
                active_in_cat.len(),
                active_in_cat.join(", ")
            )
        };
        if deferred_names.is_empty() {
            out.push_str(&format!(
                "      • {} ({} total, {}, 0 deferred): all active\n",
                cat.name(),
                cat_total,
                active_summary
            ));
        } else {
            out.push_str(&format!(
                "      • {} ({} total, {}, {} deferred): {}\n",
                cat.name(),
                cat_total,
                active_summary,
                deferred_names.len(),
                deferred_names.join(", ")
            ));
        }
    }

    if !mcp_tools_by_server.is_empty() {
        let mut server_names: Vec<&String> = mcp_tools_by_server.keys().collect();
        server_names.sort_unstable();
        for srv in server_names {
            if let Some(tools) = mcp_tools_by_server.get(srv) {
                let mut srv_active = 0usize;
                let mut srv_deferred: Vec<String> = Vec::new();
                for s in tools {
                    if active_names_set.contains(s.name.as_str()) {
                        srv_active += 1;
                    } else {
                        srv_deferred.push(format!("`{}`", s.name));
                    }
                }
                srv_deferred.sort_unstable();
                out.push_str(&format!(
                    "      • mcp:{} ({} total, {} active, {} deferred): {}\n",
                    srv,
                    tools.len(),
                    srv_active,
                    srv_deferred.len(),
                    if srv_deferred.is_empty() {
                        "all active".to_string()
                    } else {
                        srv_deferred.join(", ")
                    }
                ));
            }
        }
    }

    out.push_str("    </available_deferred_tools>\n");
    out.push_str("  </tool_registry_telemetry>");
    out
}

/// Backward-compatible wrapper assembling active tools without external MCP servers.
#[allow(dead_code)]
pub fn assemble_active_tools(
    mode: crate::config::ToolFilterMode,
    user_prompt: &str,
    dynamic_categories: &HashSet<ToolCategory>,
) -> Vec<ToolSchema> {
    assemble_active_tools_with_mcp(
        mode,
        user_prompt,
        dynamic_categories,
        &std::collections::HashMap::new(),
        &HashSet::new(),
    )
}

fn collect_all_schemas(
    mcp_tools_by_server: &std::collections::HashMap<String, Vec<ToolSchema>>,
) -> Vec<ToolSchema> {
    let mut all = Vec::with_capacity(crate::constants::TOTAL_TOOL_COUNT + 1);
    for cat in &ToolCategory::ALL {
        all.extend(cat.get_schemas());
    }
    for tools in mcp_tools_by_server.values() {
        all.extend(tools.iter().cloned());
    }
    all
}

/// Searches all built-in and MCP tool schemas by exact tool name (`select:tool_a,tool_b`)
/// or keyword query, returning up to 6 best-matching individual tool schemas.
pub fn search_individual_tools(
    query: &str,
    mcp_tools_by_server: &std::collections::HashMap<String, Vec<ToolSchema>>,
) -> Vec<ToolSchema> {
    let raw = query
        .trim()
        .strip_prefix("select:")
        .or_else(|| query.trim().strip_prefix("tool:"))
        .unwrap_or_else(|| query.trim());
    if raw.is_empty() {
        return Vec::new();
    }

    let all_schemas = collect_all_schemas(mcp_tools_by_server);
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    // 1. Check comma-separated exact tool names first
    for part in raw.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let clean_part = part
            .strip_prefix("select:")
            .or_else(|| part.strip_prefix("tool:"))
            .unwrap_or(part)
            .trim();
        let lower_part = clean_part.to_ascii_lowercase();
        if let Some(exact) = all_schemas
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&lower_part))
        {
            if seen.insert(exact.name.clone()) {
                results.push(exact.clone());
            }
        }
    }
    if !results.is_empty() {
        return results;
    }

    let mut all_schemas = all_schemas;
    if raw.to_ascii_lowercase().starts_with("mcp_") {
        all_schemas.retain(|s| s.name.starts_with(crate::constants::MCP_TOOL_PREFIX));
    }

    // 2. Keyword & underscore-segment scoring across tool names and descriptions
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| {
            t.len() >= 2
                && !matches!(
                    t.as_str(),
                    "tool" | "tools" | "the" | "and" | "for" | "with" | "from" | "into"
                )
        })
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }

    let mut scored: Vec<(usize, ToolSchema)> = Vec::new();
    for schema in all_schemas {
        let name_lower = schema.name.to_ascii_lowercase();
        let desc_lower = schema.description.to_ascii_lowercase();
        let mut score = 0usize;
        for tok in &tokens {
            if name_lower == *tok {
                score += 100;
            } else if name_lower.split('_').any(|seg| seg == tok) {
                score += 50;
            } else if name_lower.contains(tok.as_str()) {
                score += 30;
            }
            if desc_lower.contains(tok.as_str()) {
                score += 10;
            }
        }
        if score >= 20 || (tokens.len() == 1 && score >= 10) {
            scored.push((score, schema));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.into_iter().take(6).map(|(_, s)| s).collect()
}

/// Assembles active schemas for an agent turn based on configuration mode, prompt intent,
/// dynamically activated categories, and connected MCP servers.
pub fn assemble_active_tools_with_mcp(
    mode: crate::config::ToolFilterMode,
    user_prompt: &str,
    dynamic_categories: &HashSet<ToolCategory>,
    mcp_tools_by_server: &std::collections::HashMap<String, Vec<ToolSchema>>,
    dynamic_mcp_servers: &HashSet<String>,
) -> Vec<ToolSchema> {
    assemble_active_tools_full(
        mode,
        user_prompt,
        dynamic_categories,
        mcp_tools_by_server,
        dynamic_mcp_servers,
        &HashSet::new(),
    )
}

/// Assembles active schemas for an agent turn including individually selected/searched tools.
pub fn assemble_active_tools_full(
    mode: crate::config::ToolFilterMode,
    user_prompt: &str,
    dynamic_categories: &HashSet<ToolCategory>,
    mcp_tools_by_server: &std::collections::HashMap<String, Vec<ToolSchema>>,
    dynamic_mcp_servers: &HashSet<String>,
    dynamic_tool_names: &HashSet<String>,
) -> Vec<ToolSchema> {
    assemble_active_tools_budgeted(
        mode,
        user_prompt,
        dynamic_categories,
        mcp_tools_by_server,
        dynamic_mcp_servers,
        dynamic_tool_names,
        &[],
    )
}

/// Assembles active schemas with strict distinction between:
/// - `dynamic_tool_names`: explicitly selected tools (`activate_tools(select:...)`) that are ALWAYS exposed, and
/// - `auto_promoted_tools`: opportunistic skill/liveness tool promotions bounded inside
///   `DEFAULT_DYNAMIC_TOOL_BUDGET` (~18–25 active tools) in `ToolFilterMode::Dynamic`.
pub fn assemble_active_tools_budgeted(
    mode: crate::config::ToolFilterMode,
    user_prompt: &str,
    dynamic_categories: &HashSet<ToolCategory>,
    mcp_tools_by_server: &std::collections::HashMap<String, Vec<ToolSchema>>,
    dynamic_mcp_servers: &HashSet<String>,
    dynamic_tool_names: &HashSet<String>,
    auto_promoted_tools: &[String],
) -> Vec<ToolSchema> {
    let mcp_server_info: Vec<(&str, usize)> = mcp_tools_by_server
        .iter()
        .map(|(k, v)| (k.as_str(), v.len()))
        .collect();

    let mut assembled = match mode {
        crate::config::ToolFilterMode::Full => {
            let mut all = collect_all_schemas(mcp_tools_by_server);
            all.push(activate_tools_schema_with_mcp(&mcp_server_info));
            all
        }
        crate::config::ToolFilterMode::ReadOnly => {
            let mut all = collect_all_schemas(mcp_tools_by_server);
            all.retain(|s| crate::tools::is_read_only(&s.name));
            all
        }
        crate::config::ToolFilterMode::Standard => {
            let mut all = collect_all_schemas(mcp_tools_by_server);
            all.retain(|s| s.name != "spawn_subagent" && s.name != "activate_tools");
            all
        }
        crate::config::ToolFilterMode::CoreOnly => {
            let mut core = get_core_schemas();
            if let Some(pos) = core.iter().position(|s| s.name == "activate_tools") {
                core[pos] = activate_tools_schema_with_mcp(&mcp_server_info);
            }
            core
        }
        crate::config::ToolFilterMode::Dynamic => {
            let mut schemas = get_core_schemas();
            if let Some(pos) = schemas.iter().position(|s| s.name == "activate_tools") {
                schemas[pos] = activate_tools_schema_with_mcp(&mcp_server_info);
            }
            let mut included_names: HashSet<String> =
                schemas.iter().map(|s| s.name.clone()).collect();

            // 1. Detect native categories from prompt intent in descending BM25F confidence order
            let mut detected_ranked =
                crate::context::search::intent_filter::IntentClassifier::detect_ranked(user_prompt);

            // Explicit categories activated via `activate_tools` or swarm mode unlock the
            // category's full standard schema set; auto-detected intent categories and runtime
            // liveness promotions expose ONLY their consolidated primary tool surface within
            // `DEFAULT_DYNAMIC_TOOL_BUDGET` (~18–25 razor-sharp tools) to eliminate prompt dilution.
            let explicit_cats = dynamic_categories.clone();

            // Automatic Liveness Promotion:
            // If background tasks or a live browser session are running (and the user is not asking a
            // conversational meta-introspection question), promote Dev/Web cleanly within budget.
            let is_meta =
                crate::context::search::intent_filter::IntentClassifier::is_meta_introspection_query(
                    user_prompt,
                );
            let (active_task_count, _, _) =
                crate::dev::registry::get_global_dev_registry().get_telemetry_snapshot();
            let browser_active =
                crate::tools::browser::BrowserManager::is_live_engine_running_sync();
            if !is_meta && (active_task_count > 0 || browser_active) {
                if !explicit_cats.contains(&ToolCategory::Dev)
                    && !detected_ranked.contains(&ToolCategory::Dev)
                {
                    detected_ranked.push(ToolCategory::Dev);
                }
                if browser_active
                    && !explicit_cats.contains(&ToolCategory::Web)
                    && !detected_ranked.contains(&ToolCategory::Web)
                {
                    detected_ranked.push(ToolCategory::Web);
                }
            }

            // Swarm Worker Promotion:
            // If running inside a swarm worker process, promote inter-worker messaging tools
            // (`send_worker_message`, `read_worker_messages`) cleanly within budget instead of
            // dumping all 17 `Agent` schemas into the worker's prompt.
            let mut swarm_worker_tools: Vec<&'static str> = Vec::new();
            if std::env::var("MINICODE_SWARM_DIR")
                .map(|s| !s.trim().is_empty() && std::path::Path::new(s.trim()).is_dir())
                .unwrap_or(false)
            {
                swarm_worker_tools.push("send_worker_message");
                swarm_worker_tools.push("read_worker_messages");
            }

            // 1a. Explicitly activated categories (full standard surface; Web still defers auxiliary wrappers)
            for cat in &explicit_cats {
                for schema in cat.get_schemas() {
                    if *cat == ToolCategory::Web
                        && registry::web_tools::is_deferred_auxiliary_web_tool(&schema.name)
                        && !dynamic_tool_names.contains(&schema.name)
                    {
                        continue;
                    }
                    if included_names.insert(schema.name.clone()) {
                        let out_schema = if *cat == ToolCategory::Web {
                            crate::tools::schema_compactor::ToolSchemaCompactor::compact_schema(
                                &schema, 260, 120,
                            )
                        } else {
                            schema
                        };
                        schemas.push(out_schema);
                    }
                }
            }
            if explicit_cats.contains(&ToolCategory::Codegraph) {
                for schema in registry::context_tools::graph::get_schemas() {
                    if included_names.insert(schema.name.clone()) {
                        schemas.push(schema);
                    }
                }
            }

            // 1b. High-priority workspace/plan-lifecycle auto-promotions (first up to 5 slots, e.g.
            //     `archive_plan`, `power_verify`, `power_review`, `kit_stack_add`, `project_brain`)
            //     so active-plan closeout tools are never crowded out by lower-ranked categories.
            let mut all_catalog_cache: Option<Vec<ToolSchema>> = None;
            let (priority_auto, tail_auto) = if auto_promoted_tools.len() > 5 {
                auto_promoted_tools.split_at(5)
            } else {
                (auto_promoted_tools, &[][..])
            };
            if !priority_auto.is_empty() || !swarm_worker_tools.is_empty() {
                let catalog = all_catalog_cache
                    .get_or_insert_with(|| collect_all_schemas(mcp_tools_by_server));
                for &swarm_tool in &swarm_worker_tools {
                    if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                        break;
                    }
                    if included_names.contains(swarm_tool) {
                        continue;
                    }
                    if let Some(schema) = catalog.iter().find(|s| s.name == swarm_tool) {
                        included_names.insert(schema.name.clone());
                        schemas.push(
                            crate::tools::schema_compactor::ToolSchemaCompactor::compact_schema(
                                schema, 260, 120,
                            ),
                        );
                    }
                }
                for auto_name in priority_auto {
                    if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                        break;
                    }
                    if included_names.contains(auto_name) {
                        continue;
                    }
                    if let Some(schema) = catalog.iter().find(|s| &s.name == auto_name) {
                        included_names.insert(schema.name.clone());
                        schemas.push(
                            crate::tools::schema_compactor::ToolSchemaCompactor::compact_schema(
                                schema, 260, 120,
                            ),
                        );
                    }
                }
            }

            // 1c. Auto-detected intent categories: primary tools only, ordered by confidence,
            //     strictly bounded by `DEFAULT_DYNAMIC_TOOL_BUDGET` (~18–25 tools).
            for cat in detected_ranked {
                if explicit_cats.contains(&cat) {
                    continue;
                }
                if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                    break;
                }
                let cat_schemas = cat.get_schemas();
                for &primary_name in cat.primary_tool_names() {
                    if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                        break;
                    }
                    if included_names.contains(primary_name) {
                        continue;
                    }
                    if let Some(schema) = cat_schemas.iter().find(|s| s.name == primary_name) {
                        included_names.insert(schema.name.clone());
                        schemas.push(
                            crate::tools::schema_compactor::ToolSchemaCompactor::compact_schema(
                                schema, 260, 120,
                            ),
                        );
                    }
                }
            }

            // 2. Dynamic MCP Server Gating
            let total_mcp_tools: usize = mcp_tools_by_server.values().map(|v| v.len()).sum();
            let activate_all_mcp = dynamic_mcp_servers.contains("all")
                || dynamic_mcp_servers.contains("mcp")
                || (total_mcp_tools > 0 && total_mcp_tools <= 4);

            if activate_all_mcp {
                for tools in mcp_tools_by_server.values() {
                    for schema in tools {
                        if included_names.insert(schema.name.clone()) {
                            schemas.push(schema.clone());
                        }
                    }
                }
            } else {
                let detected_servers =
                    crate::context::search::intent_filter::IntentClassifier::detect_mcp_servers_with_schemas(
                        user_prompt,
                        mcp_tools_by_server,
                    );

                for (server_name, tools) in mcp_tools_by_server {
                    let is_active = dynamic_mcp_servers.contains(server_name)
                        || dynamic_mcp_servers.contains(&format!("mcp:{}", server_name))
                        || detected_servers.contains(server_name);

                    if is_active {
                        for schema in tools {
                            if included_names.insert(schema.name.clone()) {
                                schemas.push(schema.clone());
                            }
                        }
                    }
                }
            }

            // 3. Individually activated tools (via `select:<tool>` or keyword search in `activate_tools`)
            if !dynamic_tool_names.is_empty() || !tail_auto.is_empty() {
                let all_catalog = all_catalog_cache
                    .get_or_insert_with(|| collect_all_schemas(mcp_tools_by_server));
                if !dynamic_tool_names.is_empty() {
                    for schema in all_catalog.iter() {
                        if dynamic_tool_names.contains(&schema.name)
                            && included_names.insert(schema.name.clone())
                        {
                            schemas.push(schema.clone());
                        }
                    }
                }
                // 4. Remaining opportunistic skill auto-promotions strictly bounded within
                //    `DEFAULT_DYNAMIC_TOOL_BUDGET` (25 tools) so turn-1 prompt surface stays sharp.
                for auto_name in tail_auto {
                    if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                        break;
                    }
                    if included_names.contains(auto_name) {
                        continue;
                    }
                    if let Some(schema) = all_catalog.iter().find(|s| &s.name == auto_name) {
                        included_names.insert(schema.name.clone());
                        schemas.push(
                            crate::tools::schema_compactor::ToolSchemaCompactor::compact_schema(
                                schema, 260, 120,
                            ),
                        );
                    }
                }
            }

            schemas
        }
    };

    crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(&mut assembled);
    assembled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_core_schemas_count() {
        let core = get_core_schemas();
        assert_eq!(core.len(), crate::constants::CORE_ACTIVE_TOOL_NAMES.len());
        let names: Vec<&str> = core.iter().map(|s| s.name.as_str()).collect();
        for &expected in crate::constants::CORE_ACTIVE_TOOL_NAMES {
            assert!(
                names.contains(&expected),
                "Missing expected core tool '{}'",
                expected
            );
        }
    }

    #[test]
    fn test_format_tool_registry_telemetry_block() {
        let core = get_core_schemas();
        let empty_mcp = std::collections::HashMap::new();
        let block = format_tool_registry_telemetry_block(&core, &empty_mcp);
        assert!(block.contains("<tool_registry_telemetry>"));
        assert!(block.contains("10 Active Tool Schemas in Context"));
        assert!(block.contains(&format!(
            "{} Built-in Domain Tools",
            crate::constants::TOTAL_TOOL_COUNT
        )));
        assert!(block.contains("<available_deferred_tools"));
        assert!(block.contains("`code_explore`"));
        assert!(block.contains("`ast_grep_search`"));
        assert!(block.contains("`power_speckit`"));
    }

    #[test]
    fn test_category_parsing() {
        assert_eq!("git".parse::<ToolCategory>().unwrap(), ToolCategory::Git);
        assert_eq!("web".parse::<ToolCategory>().unwrap(), ToolCategory::Web);
        assert_eq!(
            "codegraph".parse::<ToolCategory>().unwrap(),
            ToolCategory::Codegraph
        );
        assert_eq!(
            "kit".parse::<ToolCategory>().unwrap(),
            ToolCategory::MiniKit
        );
        assert_eq!(
            "minikit".parse::<ToolCategory>().unwrap(),
            ToolCategory::MiniKit
        );
        assert_eq!(
            "agent".parse::<ToolCategory>().unwrap(),
            ToolCategory::Agent
        );
        assert_eq!(
            "blocks".parse::<ToolCategory>().unwrap(),
            ToolCategory::Blocks
        );
        assert_eq!(
            "miniblocks".parse::<ToolCategory>().unwrap(),
            ToolCategory::Blocks
        );
    }

    #[test]
    fn test_search_individual_tools_and_selective_activation() {
        let empty_mcp = std::collections::HashMap::new();
        let exact = search_individual_tools("select:git_diff,ast_replace_node", &empty_mcp);
        let exact_names: Vec<&str> = exact.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(exact_names, vec!["git_diff", "ast_replace_node"]);

        let keyword = search_individual_tools("blast radius impact", &empty_mcp);
        assert!(!keyword.is_empty());
        assert!(keyword
            .iter()
            .any(|s| s.name == "code_impact" || s.name == "impact_analysis"));

        let mut dyn_tools = HashSet::new();
        dyn_tools.insert("code_impact".to_string());
        let assembled = assemble_active_tools_full(
            crate::config::ToolFilterMode::Dynamic,
            "say hello",
            &HashSet::new(),
            &empty_mcp,
            &HashSet::new(),
            &dyn_tools,
        );
        assert!(assembled.iter().any(|s| s.name == "code_impact"));
        // Did not load the entire Codegraph category (e.g. code_trace remains unloaded)
        assert!(!assembled.iter().any(|s| s.name == "code_trace"));
    }

    #[test]
    fn test_zero_phantom_tools_in_features_and_builtin_skills() {
        let mut valid_tools: HashSet<String> = crate::tools::ToolRegistry::get_tool_schemas()
            .into_iter()
            .map(|s| s.name)
            .collect();
        valid_tools.insert("activate_tools".to_string());

        for feature in crate::agent::features::AgentFeature::ALL {
            for &tool_name in feature.tools() {
                assert!(
                    valid_tools.contains(tool_name),
                    "AgentFeature::{:?} references unregistered phantom tool '{}'",
                    feature,
                    tool_name
                );
            }
        }

        for skill in crate::vault::builtin::get_all_builtin_skills() {
            for tool_name in &skill.frontmatter.allowed_tools {
                assert!(
                    valid_tools.contains(tool_name.as_str()),
                    "Builtin skill '{}' references unregistered phantom tool '{}' in allowed_tools",
                    skill.name,
                    tool_name
                );
            }
        }

        for cat in ToolCategory::ALL {
            for &primary in cat.primary_tool_names() {
                assert!(
                    valid_tools.contains(primary),
                    "ToolCategory::{:?} primary_tool_names() references unregistered tool '{}'",
                    cat,
                    primary
                );
            }
            let desc = cat.description();
            if let (Some(open), Some(close)) = (desc.rfind('('), desc.rfind(')')) {
                for raw in desc[open + 1..close].split(',') {
                    let tool = raw.trim();
                    let canonical = crate::tools::meta::canonical_name(tool);
                    assert!(
                        valid_tools.contains(canonical),
                        "ToolCategory::{:?} description advertises phantom tool '{}'",
                        cat,
                        tool
                    );
                }
            }
        }
    }

    #[test]
    fn test_dynamic_web_schema_compaction_and_deferred_auxiliary_tools() {
        // TOTAL_TOOL_COUNT invariant remains 100% preserved in full ToolRegistry
        assert_eq!(
            crate::tools::ToolRegistry::get_tool_schemas().len(),
            crate::constants::TOTAL_TOOL_COUNT
        );

        let empty_mcp = std::collections::HashMap::new();
        let mut active_cats = HashSet::new();
        active_cats.insert(ToolCategory::Web);

        let dynamic_web = assemble_active_tools_full(
            crate::config::ToolFilterMode::Dynamic,
            "open https://example.com in browser",
            &active_cats,
            &empty_mcp,
            &HashSet::new(),
            &HashSet::new(),
        );

        // Primary Web tools are present and compacted
        assert!(dynamic_web.iter().any(|s| s.name == "browser_navigate"));
        assert!(dynamic_web.iter().any(|s| s.name == "browser_click"));
        assert!(dynamic_web.iter().any(|s| s.name == "browser_interact"));

        // Auxiliary redundant wrappers are deferred unless explicitly selected
        assert!(!dynamic_web.iter().any(|s| s.name == "browser_badges"));
        assert!(!dynamic_web.iter().any(|s| s.name == "browser_aura"));

        // Explicit `select:` still activates deferred auxiliary Web tools on demand
        let mut selected = HashSet::new();
        selected.insert("browser_aura".to_string());
        let with_selected = assemble_active_tools_full(
            crate::config::ToolFilterMode::Dynamic,
            "open https://example.com in browser",
            &active_cats,
            &empty_mcp,
            &HashSet::new(),
            &selected,
        );
        assert!(with_selected.iter().any(|s| s.name == "browser_aura"));

        // Verify token/byte footprint reduction vs uncompacted full Web schemas
        let raw_web_bytes: usize = ToolCategory::Web
            .get_schemas()
            .iter()
            .map(|s| serde_json::to_string(s).unwrap().len())
            .sum();
        let dyn_web_only_bytes: usize = dynamic_web
            .iter()
            .filter(|s| {
                ToolCategory::Web
                    .get_schemas()
                    .iter()
                    .any(|w| w.name == s.name)
            })
            .map(|s| serde_json::to_string(s).unwrap().len())
            .sum();
        assert!(
            dyn_web_only_bytes * 100 < raw_web_bytes * 72,
            "Expected >=28% Web schema byte reduction in Dynamic mode (got {dyn_web_only_bytes} vs {raw_web_bytes})"
        );
    }

    #[test]
    fn test_default_dynamic_tool_surface_consolidation_stays_within_budget() {
        let empty_cats = HashSet::new();
        let full_tools = assemble_active_tools(
            crate::config::ToolFilterMode::Full,
            "implement user authentication feature with tests",
            &empty_cats,
        );
        let full_bytes: usize = full_tools
            .iter()
            .map(|s| serde_json::to_string(s).unwrap().len())
            .sum();

        for (prompt, must_contain) in [
            (
                "create a modern landing page with a pricing table in dark mode",
                vec!["read_file", "block_search", "kit_stack_add"],
            ),
            (
                "implement user authentication feature with tests",
                vec!["read_file", "exec_cmd", "power_verify", "context_fs"],
            ),
            (
                "analyze the blast radius of changing this function",
                vec!["read_file", "code_impact", "graph_query"],
            ),
            (
                "commit changes to git main branch",
                vec!["read_file", "git_commit", "git_status"],
            ),
        ] {
            let active =
                assemble_active_tools(crate::config::ToolFilterMode::Dynamic, prompt, &empty_cats);
            assert!(
                active.len() <= DEFAULT_DYNAMIC_TOOL_BUDGET,
                "Prompt {:?} exceeded consolidated tool surface budget ({} > {})",
                prompt,
                active.len(),
                DEFAULT_DYNAMIC_TOOL_BUDGET
            );
            let names: Vec<&str> = active.iter().map(|s| s.name.as_str()).collect();
            for req in must_contain {
                assert!(
                    names.contains(&req),
                    "Consolidated dynamic surface for {:?} missing primary tool '{}'; got {:?}",
                    prompt,
                    req,
                    names
                );
            }
            let active_bytes: usize = active
                .iter()
                .map(|s| serde_json::to_string(s).unwrap().len())
                .sum();
            assert!(
                active_bytes * 100 < full_bytes * 25,
                "Expected >=75% schema byte reduction for {:?} (got {} vs {})",
                prompt,
                active_bytes,
                full_bytes
            );
        }
    }
}
