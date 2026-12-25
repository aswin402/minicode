use crate::agent::provider::ToolSchema;
use crate::tools::registry;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::{OnceLock, RwLock};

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

    /// Returns a cached `'static` slice of all built-in schemas in this category,
    /// avoiding repeated per-turn `serde_json::Value` heap allocations.
    pub fn cached_schemas(&self) -> &'static [ToolSchema] {
        static CACHE: OnceLock<[Vec<ToolSchema>; 13]> = OnceLock::new();
        let all = CACHE.get_or_init(|| {
            [
                registry::fs_tools::get_schemas(),
                registry::exec_tools::get_schemas(),
                registry::search_tools::get_schemas(),
                registry::git_tools::get_schemas(),
                registry::web_tools::get_schemas(),
                registry::minikit_tools::get_schemas(),
                registry::explore_tools::get_schemas(),
                registry::agent_tools::get_schemas(),
                registry::context_tools::get_schemas(),
                registry::minipower_tools::get_schemas(),
                {
                    let mut schemas = registry::block_tools::get_schemas();
                    schemas.extend(registry::design_tools::get_schemas());
                    schemas
                },
                registry::dev_tools::get_schemas(),
                registry::vault_tools::get_schemas(),
            ]
        });
        let idx = match self {
            Self::Files => 0,
            Self::Exec => 1,
            Self::Search => 2,
            Self::Git => 3,
            Self::Web => 4,
            Self::MiniKit => 5,
            Self::Codegraph => 6,
            Self::Agent => 7,
            Self::Memory => 8,
            Self::MiniPower => 9,
            Self::Blocks => 10,
            Self::Dev => 11,
            Self::Vault => 12,
        };
        &all[idx]
    }

    /// Returns the complete list of tool schemas belonging to this category.
    pub fn get_schemas(&self) -> Vec<ToolSchema> {
        self.cached_schemas().to_vec()
    }
}

/// Returns the cached, deterministically sorted & `CacheAligner`-normalized catalog of all
/// built-in domain tool schemas (computed once per process via `OnceLock`).
#[must_use]
pub fn cached_all_builtin_schemas() -> &'static [ToolSchema] {
    static ALL_BUILTIN: OnceLock<Vec<ToolSchema>> = OnceLock::new();
    ALL_BUILTIN.get_or_init(|| {
        let mut schemas = Vec::with_capacity(crate::constants::TOTAL_TOOL_COUNT);
        for cat in ToolCategory::ALL {
            schemas.extend(cat.cached_schemas().iter().cloned());
        }
        crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(&mut schemas);
        schemas
    })
}

/// Single-source-of-truth parsed directive for `activate_tools`, shared by both
/// `ToolRegistry::dispatch_tool` and `AgentLoop::finalize_executed_tool` so activation
/// messages and runtime state mutations can never diverge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivateToolsDirective {
    All,
    AllMcp,
    SingleCategory(ToolCategory),
    McpServer(String),
    Selective {
        categories: Vec<ToolCategory>,
        tool_names: Vec<String>,
        mcp_selector: Option<String>,
    },
}

impl ActivateToolsDirective {
    /// Parses `activate_tools` arguments consistently against both built-in tools and
    /// connected/configured MCP servers.
    pub fn parse(
        args: &serde_json::Value,
        mcp_tools_by_server: &HashMap<String, Vec<ToolSchema>>,
        configured_mcp_servers: &HashSet<String>,
    ) -> std::result::Result<(Self, String, String), String> {
        let cat_str = crate::tools::param::get_str_with_aliases(
            args,
            &["category", "query", "search", "tools", "tool"],
        )
        .ok_or_else(|| "Missing required argument 'category' or 'query'".to_string())?;
        let extra_query = crate::tools::param::opt_str(args, "query");
        let reason = args
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("Dynamic on-demand activation")
            .to_string();

        if cat_str == "all" {
            return Ok((Self::All, cat_str.to_string(), reason));
        }
        if cat_str == "mcp" {
            return Ok((Self::AllMcp, cat_str.to_string(), reason));
        }

        let has_explicit_query = extra_query.is_some_and(|q| !q.trim().is_empty());
        let search_target = extra_query.filter(|q| !q.is_empty()).unwrap_or(cat_str);

        if !has_explicit_query {
            if let Ok(cat) = cat_str.parse::<ToolCategory>() {
                return Ok((Self::SingleCategory(cat), cat_str.to_string(), reason));
            }
            if let Some(server_name) = cat_str.strip_prefix("mcp:") {
                return Ok((
                    Self::McpServer(server_name.to_string()),
                    cat_str.to_string(),
                    reason,
                ));
            }
            if mcp_tools_by_server.contains_key(cat_str) || configured_mcp_servers.contains(cat_str)
            {
                return Ok((
                    Self::McpServer(cat_str.to_string()),
                    cat_str.to_string(),
                    reason,
                ));
            }
        }

        let mut categories = Vec::new();
        let mut all_parts_are_categories = !has_explicit_query;
        for part in cat_str
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            if let Ok(cat) = part.parse::<ToolCategory>() {
                if !categories.contains(&cat) {
                    categories.push(cat);
                }
            } else {
                all_parts_are_categories = false;
            }
        }
        if all_parts_are_categories && !categories.is_empty() {
            return Ok((
                Self::Selective {
                    categories,
                    tool_names: Vec::new(),
                    mcp_selector: None,
                },
                cat_str.to_string(),
                reason,
            ));
        }

        let matched_tools = search_individual_tools(search_target, mcp_tools_by_server);
        if has_explicit_query && !matched_tools.is_empty() {
            categories.clear();
        }
        let tool_names: Vec<String> = matched_tools.into_iter().map(|s| s.name).collect();
        let mcp_selector = if search_target.to_ascii_lowercase().contains("mcp_") {
            Some(search_target.to_string())
        } else {
            None
        };

        if !categories.is_empty() || !tool_names.is_empty() || mcp_selector.is_some() {
            return Ok((
                Self::Selective {
                    categories,
                    tool_names,
                    mcp_selector,
                },
                cat_str.to_string(),
                reason,
            ));
        }

        Err(format!(
            "Unknown tool category, tool name, or MCP server '{}'. Available categories: files, exec, search, git, web, kit, codegraph, agent, memory, power, blocks, dev, vault, all, mcp, mcp:<server>, or pass `select:<tool_name>` / a keyword search query.",
            cat_str
        ))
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

/// O(1) lookup from any built-in tool name to its owning [`ToolCategory`] (cached via `OnceLock`).
#[must_use]
pub fn category_for_builtin_tool(tool_name: &str) -> Option<ToolCategory> {
    static MAP: OnceLock<HashMap<String, ToolCategory>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(crate::constants::TOTAL_TOOL_COUNT);
        for cat in ToolCategory::ALL {
            for s in cat.cached_schemas() {
                m.entry(s.name.clone()).or_insert(cat);
            }
        }
        m
    });
    map.get(tool_name).copied()
}

/// O(1) raw built-in schema lookup table (built once without cloning or compacting schemas).
fn cached_raw_builtin_map() -> &'static HashMap<&'static str, &'static ToolSchema> {
    static RAW: OnceLock<HashMap<&'static str, &'static ToolSchema>> = OnceLock::new();
    RAW.get_or_init(|| {
        let all = cached_all_builtin_schemas();
        let mut map = HashMap::with_capacity(all.len());
        for s in all {
            map.insert(s.name.as_str(), s);
        }
        map
    })
}

/// Lazily compacts `(260, 120)` and `CacheAligner`-normalizes a single built-in tool schema on
/// first demand, caching it process-wide in a read-heavy `RwLock`.
///
/// Compared to eagerly compacting all 219 schemas on Turn 1, lazy per-tool compaction eliminates
/// the cold-start spike (~300x faster first Dynamic turn) while guaranteeing 100% byte-identical
/// compacted schemas across Steps `1b`/`1c`/`3`/`4` (preserving 4/4 KV-cache prefix hits).
#[must_use]
pub fn cached_compacted_builtin_schema(name: &str) -> Option<ToolSchema> {
    static COMPACTED: OnceLock<RwLock<HashMap<String, ToolSchema>>> = OnceLock::new();
    let cache = COMPACTED.get_or_init(|| RwLock::new(HashMap::with_capacity(48)));
    if let Ok(guard) = cache.read() {
        if let Some(hit) = guard.get(name) {
            return Some(hit.clone());
        }
    }
    let raw = cached_raw_builtin_map().get(name).copied()?;
    let mut compacted =
        crate::tools::schema_compactor::ToolSchemaCompactor::compact_schema(raw, 260, 120);
    crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(std::slice::from_mut(
        &mut compacted,
    ));
    if let Ok(mut guard) = cache.write() {
        guard.insert(compacted.name.clone(), compacted.clone());
    }
    Some(compacted)
}

/// O(1) raw built-in schema lookup table in TRUE original JSON Schema declaration order
/// (reads directly from `cat.cached_schemas()` BEFORE `CacheAligner` alphabetical property sorting,
/// so structural projection sees exact declaration indices before canonicalizing the projected output).
fn cached_raw_declaration_order_builtin_map() -> &'static HashMap<&'static str, &'static ToolSchema>
{
    static RAW_DECL: OnceLock<HashMap<&'static str, &'static ToolSchema>> = OnceLock::new();
    RAW_DECL.get_or_init(|| {
        let mut map = HashMap::with_capacity(crate::constants::TOTAL_TOOL_COUNT);
        for cat in ToolCategory::ALL {
            for s in cat.cached_schemas() {
                map.entry(s.name.as_str()).or_insert(s);
            }
        }
        map
    })
}

/// Projects and caches a single built-in tool schema to a deterministic quantized token budget
/// (`per_tool_budget_tokens`) using pure JSON Schema Information-Gain Projection (zero hardcoded
/// tool or parameter tables), projecting from true declaration order and normalizing via
/// `CacheAligner` afterwards for 100% KV-cache prefix stability.
#[must_use]
pub fn cached_projected_builtin_schema(
    name: &str,
    per_tool_budget_tokens: usize,
) -> Option<ToolSchema> {
    if per_tool_budget_tokens >= 224 {
        return cached_compacted_builtin_schema(name);
    }
    let bucket = ((per_tool_budget_tokens / 32) * 32).max(64);
    static PROJECTED: OnceLock<RwLock<HashMap<(String, usize), ToolSchema>>> = OnceLock::new();
    let cache = PROJECTED.get_or_init(|| RwLock::new(HashMap::with_capacity(64)));
    if let Ok(guard) = cache.read() {
        if let Some(hit) = guard.get(&(name.to_string(), bucket)) {
            return Some(hit.clone());
        }
    }
    let raw = cached_raw_declaration_order_builtin_map()
        .get(name)
        .copied()?;
    let mut projected =
        crate::tools::schema_compactor::ToolSchemaCompactor::project_schema_for_budget(raw, bucket);
    crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(std::slice::from_mut(
        &mut projected,
    ));
    if let Ok(mut guard) = cache.write() {
        guard.insert((projected.name.clone(), bucket), projected.clone());
    }
    Some(projected)
}

/// Projects any candidate tool set (built-in and/or MCP) into a unified continuous token budget
/// [`crate::context::budget::ContextCapacityModel`] using greedy utility-density knapsack selection
/// over `tool-lattice` Goldilocks promotions and structural capability centrality.
///
/// Works identically for every model (350M local SLM through 1M-context frontier LLM):
/// - Preserves high-centrality workspace primitives (`Files` / `Exec` / `Search`) and active
///   `tool-lattice` semantic winners (e.g. `git_status`, `power_verify`, MCP tools).
/// - Admits remaining candidates in descending utility density until `tool_schema_budget_tokens`
///   and `max_active_tools` are satisfied.
/// - Projects every selected schema smoothly to `per_tool_budget_tokens` and sorts by tool name
///   for deterministic Zone-0 KV-cache prefix hashing.
#[must_use]
pub fn project_tools_for_capacity(
    candidates: Vec<ToolSchema>,
    capacity: crate::context::budget::ContextCapacityModel,
    priority_promoted: &[String],
    explicit_active: &HashSet<String>,
) -> Vec<ToolSchema> {
    let budget_tokens = capacity.tool_schema_budget_tokens;
    let max_tools = capacity.max_active_tools.max(6);
    let per_tool_budget = capacity.per_tool_budget_tokens;

    // Fast path: ample frontier capacity (e.g. 128K+ cloud models) — keep candidate set intact
    // so explicit category/MCP activations and DEFAULT_DYNAMIC_TOOL_BUDGET apply seamlessly.
    if capacity.capacity_factor >= 0.85 {
        return candidates;
    }

    // Preserve Goldilocks semantic rank ordering (Reciprocal Rank Decay) so top-1 domain hits
    // (e.g. `git_status` on git queries) win admission at every scale while lower-rank companion
    // tools smoothly enter as working-memory capacity rises.
    let priority_ranks: HashMap<&str, usize> = priority_promoted
        .iter()
        .enumerate()
        .map(|(idx, name)| (name.as_str(), idx))
        .collect();
    let is_builtin = |name: &str| cached_raw_builtin_map().contains_key(name);

    // Project each candidate to `per_tool_budget` and score by structural + semantic utility
    let mut scored: Vec<(ToolSchema, f64, usize, bool)> = Vec::with_capacity(candidates.len());
    for raw_schema in candidates {
        let projected = if is_builtin(&raw_schema.name) {
            cached_projected_builtin_schema(&raw_schema.name, per_tool_budget).unwrap_or(raw_schema)
        } else {
            let mut s =
                crate::tools::schema_compactor::ToolSchemaCompactor::project_schema_for_budget(
                    &raw_schema,
                    per_tool_budget,
                );
            crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(
                std::slice::from_mut(&mut s),
            );
            s
        };

        let est_tokens = (projected.name.len()
            + projected.description.len()
            + serde_json::to_string(&projected.parameters)
                .map(|s| s.len())
                .unwrap_or(0)
            + 32)
            .div_ceil(4)
            .max(1);

        let cat = category_for_builtin_tool(&projected.name);
        let is_core = crate::constants::CORE_ACTIVE_TOOL_NAMES.contains(&projected.name.as_str());
        let is_workspace_primitive = is_core
            && matches!(
                cat,
                Some(ToolCategory::Files | ToolCategory::Exec | ToolCategory::Search)
            );
        let is_explicit = explicit_active.contains(&projected.name);

        let mandatory = is_workspace_primitive;
        let utility = if is_explicit {
            16.0
        } else if let Some(&rank) = priority_ranks.get(projected.name.as_str()) {
            14.0 / (1.0 + (rank as f64))
        } else if is_workspace_primitive {
            11.0
        } else if is_core {
            5.5
        } else {
            3.5
        };

        scored.push((projected, utility, est_tokens, mandatory));
    }

    let mut selected: Vec<ToolSchema> = Vec::with_capacity(max_tools);
    let mut deferred: Vec<(ToolSchema, f64, usize)> = Vec::new();
    let mut used_tokens: usize = 0;

    // 1. Admit workspace primitives first (Files / Exec / Search)
    for (schema, utility, toks, mandatory) in scored {
        if mandatory {
            used_tokens = used_tokens.saturating_add(toks);
            selected.push(schema);
        } else {
            deferred.push((schema, utility, toks));
        }
    }

    // 2. Greedily admit highest utility-per-token candidates (`tool-lattice` hits, explicit activations, core meta)
    //    subject to the continuous VOI shadow price `capacity.tool_min_utility_density()` so low-relevance
    //    unmatched tools do not stuff spare schema budget on smaller working-memory capacities.
    let min_density = capacity.tool_min_utility_density();
    deferred.sort_by(|a, b| {
        let da = a.1 / (a.2 as f64);
        let db = b.1 / (b.2 as f64);
        db.partial_cmp(&da)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.name.cmp(&b.0.name))
    });

    for (schema, utility, toks) in deferred {
        if selected.len() >= max_tools {
            break;
        }
        let density = utility / (toks as f64).max(1.0);
        if density < min_density {
            break;
        }
        if used_tokens.saturating_add(toks) <= budget_tokens {
            used_tokens = used_tokens.saturating_add(toks);
            selected.push(schema);
        }
    }

    selected.sort_by(|a, b| a.name.cmp(&b.name));
    selected
}

/// Returns the minimal, highly-optimized Core tool schemas (`CORE_ACTIVE_TOOL_NAMES`: 10 tools)
/// always exposed upfront in `Dynamic`, `Goldilocks`, and `CoreOnly` modes (compacted, cached &
/// `CacheAligner`-normalized via `OnceLock`).
pub fn get_core_schemas() -> Vec<ToolSchema> {
    static CORE_CACHE: OnceLock<Vec<ToolSchema>> = OnceLock::new();
    CORE_CACHE
        .get_or_init(|| {
            let all = cached_all_builtin_schemas();
            let activate = activate_tools_schema();
            let mut core = Vec::with_capacity(crate::constants::CORE_ACTIVE_TOOL_NAMES.len());
            for &core_name in crate::constants::CORE_ACTIVE_TOOL_NAMES {
                if core_name == "activate_tools" {
                    core.push(
                        crate::tools::schema_compactor::ToolSchemaCompactor::compact_schema(
                            &activate, 360, 140,
                        ),
                    );
                } else if let Some(s) = all.iter().find(|s| s.name == core_name) {
                    core.push(
                        crate::tools::schema_compactor::ToolSchemaCompactor::compact_schema(
                            s, 260, 120,
                        ),
                    );
                }
            }
            crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(&mut core);
            core
        })
        .clone()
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
    let builtin = cached_all_builtin_schemas();
    let mcp_extra: usize = mcp_tools_by_server.values().map(|v| v.len()).sum();
    let mut all = Vec::with_capacity(builtin.len() + mcp_extra + 1);
    all.extend(builtin.iter().cloned());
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
    let mut final_results: Vec<ToolSchema> = scored.into_iter().take(6).map(|(_, s)| s).collect();

    // Semantic 256-D fallback via `tool-lattice` for multi-word natural-language paraphrases
    // (avoiding false positives on unknown single-token category slugs like `non_existent_category`)
    if final_results.len() < 3
        && raw.contains(char::is_whitespace)
        && !raw.to_ascii_lowercase().starts_with("mcp_")
    {
        let mut seen_names: HashSet<String> =
            final_results.iter().map(|s| s.name.clone()).collect();
        for sem_schema in crate::tools::lattice::semantic_search_builtin_tools(raw, 6) {
            if final_results.len() >= 6 {
                break;
            }
            if seen_names.insert(sem_schema.name.clone()) {
                final_results.push(sem_schema);
            }
        }
    }

    final_results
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
            if !mcp_server_info.is_empty() {
                if let Some(pos) = core.iter().position(|s| s.name == "activate_tools") {
                    core[pos] = activate_tools_schema_with_mcp(&mcp_server_info);
                }
            }
            core
        }
        crate::config::ToolFilterMode::Dynamic | crate::config::ToolFilterMode::Goldilocks => {
            let is_goldilocks_only = mode == crate::config::ToolFilterMode::Goldilocks;
            let mut schemas = get_core_schemas();
            if !mcp_server_info.is_empty() {
                if let Some(pos) = schemas.iter().position(|s| s.name == "activate_tools") {
                    schemas[pos] = activate_tools_schema_with_mcp(&mcp_server_info);
                }
            }
            let mut included_names: HashSet<String> =
                schemas.iter().map(|s| s.name.clone()).collect();

            // 1. Detect native categories from prompt intent in descending BM25F confidence order
            //    (skipped in `ToolFilterMode::Goldilocks` which trusts precision Goldilocks promotions only)
            let mut detected_ranked = if is_goldilocks_only {
                Vec::new()
            } else {
                crate::context::search::intent_filter::IntentClassifier::detect_ranked(user_prompt)
            };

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
                for schema in cat.cached_schemas() {
                    if *cat == ToolCategory::Web
                        && registry::web_tools::is_deferred_auxiliary_web_tool(&schema.name)
                        && !dynamic_tool_names.contains(&schema.name)
                    {
                        continue;
                    }
                    if included_names.insert(schema.name.clone()) {
                        let out_schema = if *cat == ToolCategory::Web {
                            cached_compacted_builtin_schema(&schema.name)
                                .unwrap_or_else(|| schema.clone())
                        } else {
                            schema.clone()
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

            // Helper to look up a lazily compacted built-in schema in O(1) or MCP schema without cloning all 219 tools.
            let lookup_compacted = |name: &str| -> Option<ToolSchema> {
                if let Some(s) = cached_compacted_builtin_schema(name) {
                    return Some(s);
                }
                for tools in mcp_tools_by_server.values() {
                    if let Some(s) = tools.iter().find(|t| t.name == name) {
                        return Some(s.clone());
                    }
                }
                None
            };

            // 1b. High-priority workspace/plan-lifecycle/Goldilocks auto-promotions (first up to 5 slots)
            let (priority_auto, tail_auto) = if auto_promoted_tools.len() > 5 {
                auto_promoted_tools.split_at(5)
            } else {
                (auto_promoted_tools, &[][..])
            };
            for &swarm_tool in &swarm_worker_tools {
                if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                    break;
                }
                if included_names.contains(swarm_tool) {
                    continue;
                }
                if let Some(schema) = lookup_compacted(swarm_tool) {
                    included_names.insert(schema.name.clone());
                    schemas.push(schema);
                }
            }
            for auto_name in priority_auto {
                if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                    break;
                }
                if included_names.contains(auto_name) {
                    continue;
                }
                if let Some(schema) = lookup_compacted(auto_name) {
                    included_names.insert(schema.name.clone());
                    schemas.push(schema);
                }
            }

            // 1c. Auto-detected intent categories: primary tools only, ordered by confidence,
            //     strictly bounded by `DEFAULT_DYNAMIC_TOOL_BUDGET` (~12–25 tools).
            //     When precision Goldilocks/skill promotions are provided (`!auto_promoted_tools.is_empty()`),
            //     apply Dual-Consensus Gating: only expand a category's primary bundle when BOTH
            //     BM25F category intent AND precision tool selection agree on that domain (eliminating
            //     secondary-category tool leakage and cutting schema tokens by ~25-40%).
            let promoted_cats: HashSet<ToolCategory> = auto_promoted_tools
                .iter()
                .filter_map(|name| category_for_builtin_tool(name))
                .collect();
            let dual_consensus_active = !promoted_cats.is_empty();
            for cat in detected_ranked {
                if explicit_cats.contains(&cat) {
                    continue;
                }
                if dual_consensus_active && !promoted_cats.contains(&cat) {
                    continue;
                }
                if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                    break;
                }
                for &primary_name in cat.primary_tool_names() {
                    if schemas.len() >= DEFAULT_DYNAMIC_TOOL_BUDGET {
                        break;
                    }
                    if included_names.contains(primary_name) {
                        continue;
                    }
                    if let Some(schema) = lookup_compacted(primary_name) {
                        included_names.insert(schema.name.clone());
                        schemas.push(schema);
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

            // 3. Individually activated tools (via `select:<tool>`, keyword search, or sticky session accrual).
            //    Uses the identical cached compacted representation as Steps 1b/1c so Turn-N schemas remain
            //    100% byte-identical to Turn-1 schemas, preserving provider KV-cache prefixes across topic shifts!
            if !dynamic_tool_names.is_empty() {
                let mut sorted_dyn: Vec<&String> = dynamic_tool_names.iter().collect();
                sorted_dyn.sort_unstable();
                for name in sorted_dyn {
                    if included_names.contains(name) {
                        continue;
                    }
                    if let Some(schema) = lookup_compacted(name) {
                        included_names.insert(schema.name.clone());
                        schemas.push(schema);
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
                if let Some(schema) = lookup_compacted(auto_name) {
                    included_names.insert(schema.name.clone());
                    schemas.push(schema);
                }
            }

            schemas
        }
    };

    if mcp_tools_by_server.is_empty()
        && matches!(
            mode,
            crate::config::ToolFilterMode::Dynamic
                | crate::config::ToolFilterMode::Goldilocks
                | crate::config::ToolFilterMode::CoreOnly
        )
    {
        // All built-in core + compacted schemas are already `CacheAligner`-normalized in `OnceLock`;
        // sorting by tool name preserves byte-identical canonical determinism without cloning JSON maps.
        assembled.sort_by(|a, b| a.name.cmp(&b.name));
    } else {
        crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(&mut assembled);
    }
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
