use super::types::{SubagentConfig, SubagentInfo, SubagentResult, SubagentRole, SubagentState};
use crate::agent::provider::{CompletionOptions, Provider, StreamChunk};
use crate::agent::types::{Message, ToolCall};
use crate::error::Result;
use futures::StreamExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;

/// Runs an isolated, capability-sandboxed subagent loop
pub struct SubagentWorker {
    pub info: Arc<RwLock<SubagentInfo>>,
    pub config: SubagentConfig,
    pub workspace_root: PathBuf,
    pub cancel_flag: Arc<AtomicBool>,
    pub swarm_context: Option<(String, String, PathBuf)>,
    pub conversation_history: Arc<RwLock<Vec<Message>>>,
}

#[allow(dead_code)]
impl SubagentWorker {
    pub fn new(
        id: String,
        prompt: String,
        mut config: SubagentConfig,
        workspace_root: &Path,
    ) -> Self {
        config.apply_dynamic_scope_scaling(&prompt);
        let mut info_val = SubagentInfo::new(id, config.role, prompt);
        info_val.todos = config.todos.clone();
        info_val.file_boundaries = config.file_boundaries.clone();
        info_val.inactivity_timeout_secs = config.inactivity_timeout_secs.max(15);
        info_val.token_budget = config.token_budget.max(4096);
        info_val.max_turns = config.max_turns.max(1);
        info_val.provider_override = config.provider.clone();
        info_val.model_override = config.model.clone();
        info_val.fallback_1_override = config.fallback_1.clone();
        info_val.fallback_2_override = config.fallback_2.clone();
        info_val.use_orchestrator_model = config.use_orchestrator_model;
        let info = Arc::new(RwLock::new(info_val));

        Self {
            info,
            config,
            workspace_root: workspace_root.to_path_buf(),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            swarm_context: None,
            conversation_history: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Reconstructs a `SubagentWorker` from an existing registered worker handle for warm session continuation (`resume_id`).
    pub fn from_existing(
        info: Arc<RwLock<SubagentInfo>>,
        config: SubagentConfig,
        workspace_root: PathBuf,
        cancel_flag: Arc<AtomicBool>,
        conversation_history: Arc<RwLock<Vec<Message>>>,
    ) -> Self {
        Self {
            info,
            config,
            workspace_root,
            cancel_flag,
            swarm_context: None,
            conversation_history,
        }
    }

    /// Resolves the active 4-slot `FallbackChainProvider` (`Primary -> 1st Fallback -> 2nd Fallback -> Global Last Fallback ★`)
    /// and primary model for this `MiniPub` worker, honoring per-role configuration, spawn overrides,
    /// and live runtime hot-swaps from the Orchestrator.
    fn resolve_worker_provider_chain(
        &self,
        cfg: &crate::config::Config,
        fallback_provider: &Arc<dyn Provider>,
        info: &SubagentInfo,
    ) -> (Arc<dyn Provider>, String, String) {
        let prov_name_lower = fallback_provider.name().to_lowercase();
        let is_test_mock = prov_name_lower.contains("mock") || prov_name_lower.contains("test");
        if is_test_mock && info.model_generation == 0 && info.provider_override.is_none() {
            let mdl = info
                .model_override
                .clone()
                .or_else(|| self.config.model.clone())
                .unwrap_or_else(|| fallback_provider.default_model().to_string());
            let lbl = format!("{}:{}", fallback_provider.name(), mdl);
            return (Arc::clone(fallback_provider), mdl, lbl);
        }

        let role_slug = info.role.badge().to_lowercase();

        let mut raw_slots = if info.use_orchestrator_model {
            cfg.get_four_slots_for_target("global", Some(&self.workspace_root))
        } else {
            cfg.get_four_slots_for_target(&role_slug, Some(&self.workspace_root))
        };

        // `[agent.minipub.category_models]`: a delegation category (e.g. `quick`, `ultrabrain`)
        // selects its configured model chain ahead of the role chain.
        let category_chain = if info.use_orchestrator_model {
            None
        } else {
            self.config
                .category
                .as_deref()
                .and_then(|c| cfg.agent.minipub.category_chain(c))
        };
        if let Some(chain) = category_chain {
            for (idx, slot) in [&chain.primary, &chain.fallback_1, &chain.fallback_2]
                .into_iter()
                .enumerate()
            {
                if let Some(s) = slot.as_ref().filter(|s| s.is_valid()) {
                    raw_slots[idx] = Some(s.clone());
                }
            }
        }

        if !info.use_orchestrator_model {
            let default_prov = raw_slots[0]
                .as_ref()
                .map(|s| s.provider.clone())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| {
                    if !cfg.provider.default.trim().is_empty() {
                        cfg.provider.default.trim().to_lowercase()
                    } else {
                        fallback_provider.name().to_lowercase()
                    }
                });

            match (&info.provider_override, &info.model_override) {
                (Some(p), Some(m)) => {
                    let slot = crate::config::ModelSlot::new(p, m);
                    if slot.is_valid() {
                        raw_slots[0] = Some(slot);
                    }
                }
                (None, Some(m)) => {
                    if let Some(slot) = crate::config::ModelSlot::parse_loose(m, &default_prov) {
                        raw_slots[0] = Some(slot);
                    }
                }
                (Some(p), None) => {
                    let mdl = cfg.get_default_model_for_provider(p);
                    let slot = crate::config::ModelSlot::new(p, mdl);
                    if slot.is_valid() {
                        raw_slots[0] = Some(slot);
                    }
                }
                (None, None) => {}
            }

            if let Some(ref f1) = info.fallback_1_override {
                if f1.is_valid() {
                    raw_slots[1] = Some(f1.clone());
                }
            }
            if let Some(ref f2) = info.fallback_2_override {
                if f2.is_valid() {
                    raw_slots[2] = Some(f2.clone());
                }
            }
        }

        let deduped = crate::config::Config::dedup_slots(raw_slots);

        let has_custom_chain = info.model_generation > 0
            || info.use_orchestrator_model
            || info.provider_override.is_some()
            || info.model_override.is_some()
            || info.fallback_1_override.is_some()
            || info.fallback_2_override.is_some()
            || cfg.has_custom_role_chain(&role_slug)
            || category_chain.is_some()
            || !cfg.agent.minipub.default_chain.is_empty()
            || deduped.len() > 1;

        if !deduped.is_empty() && has_custom_chain && !is_test_mock {
            let (chain_prov, _) =
                crate::agent::providers::create_chain_provider_for_slots(cfg, &deduped);
            let primary_model = deduped[0].model.clone();
            let label = if deduped.len() > 1 {
                format!(
                    "{}:{} (+{} fallback{})",
                    deduped[0].provider,
                    deduped[0].model,
                    deduped.len() - 1,
                    if deduped.len() == 2 { "" } else { "s" }
                )
            } else {
                format!("{}:{}", deduped[0].provider, deduped[0].model)
            };
            return (Arc::from(chain_prov), primary_model, label);
        }

        let mut mdl = self
            .config
            .model
            .clone()
            .filter(|m| !m.is_empty())
            .or_else(|| {
                crate::agent::subagent::get_live_orchestrator_model_for_provider(
                    fallback_provider.name(),
                )
            })
            .or_else(|| {
                deduped
                    .first()
                    .filter(|s| {
                        s.provider.eq_ignore_ascii_case(fallback_provider.name())
                            && !s.model.is_empty()
                    })
                    .map(|s| s.model.clone())
            })
            .unwrap_or_else(|| fallback_provider.default_model().to_string());

        // Automatic economic shunting (`shunt` pattern): for read-only bulk-exploration `Scout`
        // workers with no explicit user model override, route automatically to a verified strictly
        // cheaper `SemanticTier::Fast` model on the same provider when available (>= 35% cheaper).
        let mut shunted_fast = false;
        if info.role == crate::agent::subagent::types::SubagentRole::Scout
            && !is_test_mock
            && !has_custom_chain
            && self.config.model.is_none()
        {
            if let Some(fast_mdl) =
                crate::agent::models::DynamicModelResolver::resolve_verified_cheaper_fast_model(
                    fallback_provider.name(),
                    &mdl,
                )
            {
                tracing::info!(
                    provider = fallback_provider.name(),
                    main_model = %mdl,
                    fast_model = %fast_mdl,
                    "Economic shunt: routed read-only Scout worker to cheaper Fast tier"
                );
                mdl = fast_mdl;
                shunted_fast = true;
            }
        }

        let lbl = if shunted_fast {
            format!("{}:{} [fast-shunt]", fallback_provider.name(), mdl)
        } else {
            format!("{}:{}", fallback_provider.name(), mdl)
        };
        (Arc::clone(fallback_provider), mdl, lbl)
    }

    /// Attaches Swarm wave coordination context `(swarm_id, task_id, swarm_dir)` for peer messaging.
    pub fn with_swarm_context(
        mut self,
        swarm_id: String,
        task_id: String,
        swarm_dir: PathBuf,
    ) -> Self {
        self.swarm_context = Some((swarm_id, task_id, swarm_dir));
        self
    }

    /// Resolves the canonical repository root even when this worker executes inside
    /// an isolated Git worktree (`.minicode/worktrees/<id>`).
    pub fn main_workspace_root(&self) -> PathBuf {
        crate::context::governance::dox::DoxEngine::canonical_workspace_root(&self.workspace_root)
    }

    /// Generates the specialized system prompt for the `minipub` worker's role, including
    /// any Orchestrator-assigned todo checklist and file boundaries.
    pub fn build_system_prompt(&self) -> String {
        let main_root = self.main_workspace_root();
        let app_cfg = crate::config::Config::load_for_workspace(&main_root);
        self.build_system_prompt_with_config(&app_cfg)
    }

    fn build_system_prompt_with_config(&self, app_cfg: &crate::config::Config) -> String {
        let main_root = self.main_workspace_root();
        let base = if let Some(custom) = &self.config.system_prompt_override {
            custom.clone()
        } else {
            self.config.role.load_role_prompt(Some(&main_root))
        };

        let mut full_prompt = base;

        if !self.config.todos.is_empty() {
            full_prompt.push_str("\n\n<assigned_minipub_todos>\nThe `minicode` Orchestrator assigned you the following Todo Checklist. Execute each item in order, communicate key milestones via `send_worker_message` or `scratchpad_write` if needed, and explicitly check off `[x]` each completed item in your final response:\n");
            for item in &self.config.todos {
                full_prompt.push_str(&format!("- [ ] {}. {}\n", item.id, item.task));
            }
            full_prompt.push_str("</assigned_minipub_todos>");
        }

        if !self.config.file_boundaries.is_empty() {
            full_prompt.push_str("\n\n<assigned_file_boundaries>\nYou are operating under strict cooperative file boundaries. You may read any file in the workspace for context, but you MUST ONLY create, write, or patch files within these paths:\n");
            for b in &self.config.file_boundaries {
                full_prompt.push_str(&format!("- `{}`\n", b));
            }
            full_prompt.push_str("</assigned_file_boundaries>");
        }

        // Inject semantic intent category directive if specified (e.g. ultrabrain, visual-engineering, quick, explore)
        if let Some(directive) = self.config.category_directive() {
            full_prompt.push_str("\n\n<minipub_intent_category>\n");
            full_prompt.push_str(directive);
            full_prompt.push_str("\n</minipub_intent_category>");
        }

        // Automatically deal or load the workspace's combinatorial Art Direction brief (`taste-skill` v2.1)
        // for Designer, Frontend, and Vision MiniPubs or `visual-engineering` / `artistry` tasks
        let is_ui_role = matches!(
            self.config.role,
            crate::agent::subagent::types::SubagentRole::Designer
                | crate::agent::subagent::types::SubagentRole::Frontend
                | crate::agent::subagent::types::SubagentRole::Vision
        ) || self
            .config
            .category
            .as_deref()
            .map(|c| {
                let norm = c.replace(['-', ' '], "_");
                matches!(
                    norm.as_str(),
                    "visual_engineering" | "artistry" | "ui_engineering"
                )
            })
            .unwrap_or(false);
        if is_ui_role {
            let task_text = self
                .info
                .try_read()
                .ok()
                .map(|i| i.prompt.clone())
                .unwrap_or_default();
            let brief = crate::blocks::taste::deal_art_direction(&main_root, &task_text);
            full_prompt.push_str("\n\n");
            full_prompt.push_str(&brief.format_prompt_block());
        }

        // Automatic + Explicit Domain Skill Injection from MiniVault (`load_skills` + task/file auto-match)
        let skills_block = self.resolve_minipub_skills_block();
        if !skills_block.is_empty() {
            full_prompt.push_str("\n\n");
            full_prompt.push_str(&skills_block);
        }

        // Inject Canonical Workspace Rules (.minicode/RULES.md) + Cumulative Session Wisdom Notepad (.minicode/notepads/session_wisdom.md)
        let wisdom_block = self.resolve_minipub_wisdom_block();
        if !wisdom_block.is_empty() {
            full_prompt.push_str("\n\n");
            full_prompt.push_str(&wisdom_block);
        }

        // Automatically inject Parent Orchestrator Session Context (overarching user goal + latest turn)
        let parent_ctx = crate::agent::subagent::relay::get_global_relay_store()
            .auto_parent_context_block(&main_root);
        if !parent_ctx.is_empty() {
            full_prompt.push_str(&parent_ctx);
        }

        // Inject Adaptation Over Escalation, Native Tooling, & Dynamic Resource Protocol for all MiniPubs
        let (live_turns, live_budget, live_timeout) = self
            .info
            .try_read()
            .ok()
            .map(|i| (i.max_turns, i.token_budget, i.inactivity_timeout_secs))
            .unwrap_or((
                self.config.max_turns,
                self.config.token_budget,
                self.config.inactivity_timeout_secs,
            ));

        full_prompt.push_str(&format!(
            "\n\n<minipub_resource_contract>\n\
            ## Dynamic Resource & Elastic Continuation Contract\n\
            • **Allocated Budget**: `{}` turns | `{}` tokens | `{}s` inactivity heartbeat timeout.\n\
            • **Elastic Progress Extension**: As long as you make measurable forward progress (completing assigned todos, modifying target files, or verifying new evidence), the runtime automatically extends your turn and token ceiling and compacts older tool outputs.\n\
            • **Warm Continuation**: If a multi-phase task still has remaining work when approaching your final turn, emit `STATUS: DONE_WITH_CONCERNS` or `STATUS: NEEDS_CONTEXT` with a clear list of completed vs. remaining items so the Orchestrator can resume your warm session (`resume_id`).\n\
            </minipub_resource_contract>",
            live_turns, live_budget, live_timeout
        ));

        if self.config.tool_whitelist.contains("browser_navigate") {
            full_prompt.push_str(
                "\n\n<native_browser_protocol>\n\
                ## Built-in Headless Browser & Web Verification Protocol\n\
                • You have direct access to native `browser_*` tools (`browser_navigate`, `browser_snapshot`, `browser_click`, `browser_type`, `browser_eval`, `browser_audit`, `browser_emulate`, `browser_screenshot`, `browser_console`, `browser_network`).\n\
                • **NEVER** run `bun add`, `npm install`, `pnpm add`, or `npx` via `exec_cmd` to install external browser automation packages (`puppeteer`, `playwright`, `cypress`, `selenium`, `axe-core`) unless the project's existing `package.json` already depends on them. Always use the built-in `browser_*` tools directly.\n\
                </native_browser_protocol>",
            );
        }

        full_prompt.push_str("\n\n<engineering_invariants>\n");
        full_prompt.push_str(crate::agent::prompt::SHARED_ENGINEERING_INVARIANTS);
        full_prompt.push_str("\n</engineering_invariants>");

        full_prompt.push_str(
            "\n\n<adaptation_protocol>\n\
            ## Adaptation Over Escalation & Fast Exploration Protocol\n\
            1. **Structural Outline First (`look_at`) & Parallel Reads (`batch_read`)**: For unfamiliar or large files (>150 lines), call `look_at` first to get the structural AST outline + exact 1-indexed line ranges before calling `read_file(path, start_line, end_line)`. When inspecting 2-20 related files at once, use `batch_read(paths=[...])` in a single tool call.\n\
            2. **Adapt Before Escalating**: If a search or read returns empty/missing results, immediately pivot to an alternative tool (`search_files`, `grep_search`, `ast_grep`, `code_graph`) rather than repeating the exact same call or giving up early.\n\
            3. **Zero Redundant Fetches**: Never call a read or search tool twice with identical arguments unless the underlying file was modified in between.\n\
            4. **Partial Progress Over Total Abort**: If one sub-requirement is genuinely blocked, complete all other unblocked items first and report exact completed vs. blocked items.\n\
            5. **Structured 4-Status Completion & Session Wisdom**: Begin your final report with `STATUS: DONE`, `STATUS: DONE_WITH_CONCERNS`, `STATUS: NEEDS_CONTEXT`, or `STATUS: BLOCKED`. Wrap reusable architectural discoveries or gotchas in `<learning>...</learning>` or `<decision>...</decision>` so downstream workers automatically inherit them.\n\
            </adaptation_protocol>",
        );

        let role_fragments = app_cfg
            .agent
            .minipub
            .resolve_role_fragments(self.config.role, &main_root);
        if !role_fragments.is_empty() {
            full_prompt
                .push_str("\n\n<user_role_instructions>\n## Role-Specific User Instructions\n");
            for frag in role_fragments {
                full_prompt.push_str(&format!("- {}\n", frag));
            }
            full_prompt.push_str("</user_role_instructions>");
        }

        // Inject compact PageRank + Inbound-Degree Reusable Symbol Map & 7-Rung YAGNI Discipline (`ponytail-subagent` equivalent)
        let active_ponytail = crate::agent::ponytail::resolve_ponytail_level(&main_root);
        if active_ponytail.is_enabled() {
            if let Some(graph) = crate::context::graph::CodeGraph::try_get_or_load_fast(&main_root)
            {
                let boundary_paths: Vec<PathBuf> = self
                    .config
                    .file_boundaries
                    .iter()
                    .map(|b| main_root.join(b))
                    .collect();
                let reuse_map = graph.format_compact_reuse_map(
                    &main_root,
                    &boundary_paths,
                    crate::constants::REUSE_MAP_SUBAGENT_CHAR_BUDGET,
                );
                if !reuse_map.is_empty() {
                    full_prompt.push_str(
                        "\n\n<reusable_symbol_map>\n\
                        Existing symbols — reuse before writing new (7-Rung YAGNI: Delete/Config -> Reuse existing symbol -> Stdlib -> Installed crate -> 1-liner -> Minimal working code + `// shortcut: <ceiling>, <when to upgrade>`; update all callers when changing signatures):\n",
                    );
                    full_prompt.push_str(&reuse_map);
                    full_prompt.push_str("\n</reusable_symbol_map>");
                }
            }
            full_prompt.push_str(&crate::agent::ponytail::ponytail_subagent_block(
                true,
                active_ponytail.as_str(),
            ));
        }

        let flag_level = crate::agent::caveman::read_flag_safe(
            &crate::agent::caveman::default_flag_path(&main_root),
        );
        let caveman_enabled =
            app_cfg.agent.caveman_mode || flag_level.map(|l| l.is_enabled()).unwrap_or(false);
        if caveman_enabled {
            let level_str = flag_level
                .filter(|l| l.is_enabled())
                .map(|l| l.as_str())
                .unwrap_or(app_cfg.agent.caveman_level.as_str());
            full_prompt.push_str(&crate::agent::caveman::cavecrew_subagent_block(
                true,
                self.config.role.badge(),
                level_str,
            ));
        }

        // MiniEconomy: Cross-session corroborated repository micro-skills (KV-cache friendly)
        if let Some(micro_skills_block) =
            crate::context::budget::economy::MiniEconomy::format_prompt_micro_skills(&main_root)
        {
            full_prompt.push('\n');
            full_prompt.push_str(&micro_skills_block);
        }

        // Repo-native Project Brain index (`brain/pages/`, zero cost when uninitialized)
        if let Some(brain_index) =
            crate::context::memory::brain::ProjectBrain::format_index_for_prompt(&main_root)
        {
            full_prompt.push('\n');
            full_prompt.push_str(&brain_index);
            full_prompt.push('\n');
        }

        full_prompt
    }

    /// Resolves both explicitly requested `load_skills` and auto-matched domain skills from `VaultStore`
    /// tailored to this `MiniPub` worker's prompt, role, and target file boundaries.
    fn resolve_minipub_skills_block(&self) -> String {
        let main_root = self.main_workspace_root();
        let vault = crate::vault::store::VaultStore::new(&main_root);
        let mut selected_skills = Vec::new();
        let mut seen_names = std::collections::HashSet::new();

        // 1. Explicitly requested skills (`load_skills`)
        for req_name in &self.config.load_skills {
            if let Ok(skill) = vault.get_skill(req_name) {
                if seen_names.insert(skill.name.to_lowercase()) {
                    selected_skills.push(skill);
                }
            }
        }

        // 2. Auto-matched skills based on MiniPub task prompt, role/category, and file boundaries
        let task_prompt = self
            .info
            .try_read()
            .ok()
            .map(|i| i.prompt.clone())
            .unwrap_or_default();
        let role_hint = self
            .config
            .category
            .as_deref()
            .unwrap_or_else(|| self.config.role.as_str());
        let role_domain = self.config.role.skill_domain_family();
        let auto_matched = vault.match_skills_for_context(
            Some(&task_prompt),
            Some(role_hint),
            &self.config.file_boundaries,
        );
        for skill in auto_matched {
            if selected_skills.len() >= 4 {
                break;
            }
            if skill.kind() == crate::vault::models::SkillKind::Core {
                continue;
            }
            // Enforce domain-orthogonal context isolation for specialized MiniPub roles:
            // e.g. a `frontend` worker stays free of backend/DB rules and vice versa.
            if role_domain != "general" {
                let skill_domain = skill.domain_family();
                if !crate::vault::compiler::domain_matches_role_family(skill_domain, role_domain) {
                    continue;
                }
            }
            if seen_names.insert(skill.name.to_lowercase()) {
                selected_skills.push(skill);
            }
        }

        if selected_skills.is_empty() {
            return String::new();
        }

        // Compile ONLY task-relevant, MMR-deduplicated sections across the MiniPub's scoped skills
        // instead of blindly chopping each skill at 1,200 chars and losing the bottom 70% of rules!
        let section_util = crate::vault::compiler::SectionUtilityStore::load(&main_root);
        let compile_query = format!("{task_prompt} {role_hint}");
        let brief = crate::vault::compiler::SkillCompiler::compile_brief(
            &main_root,
            &selected_skills,
            &compile_query,
            3_600,
            7,
            Some(&section_util),
        );
        if brief.is_empty() {
            return String::new();
        }
        brief.format_block(
            "minipub_domain_skills",
            "## Specialized Section-Compiled Domain Skills (Overlap-Suppressed for MiniPub)\n",
        )
    }

    /// Reads canonical `.minicode/RULES.md` (scoped to file boundaries or prompt path candidates) and the cumulative
    /// `.minicode/notepads/session_wisdom.md` notepad so every `MiniPub` worker inherits
    /// conventions, gotchas, and verified findings discovered by prior `MiniPub` workers.
    fn resolve_minipub_wisdom_block(&self) -> String {
        let effective_boundaries = if !self.config.file_boundaries.is_empty() {
            self.config.file_boundaries.clone()
        } else {
            let task_prompt = self
                .info
                .try_read()
                .ok()
                .map(|i| i.prompt.clone())
                .unwrap_or_default();
            crate::context::governance::dox::DoxEngine::extract_candidate_paths(&task_prompt)
        };
        Self::resolve_minipub_wisdom_block_for_workspace(
            &self.workspace_root,
            &effective_boundaries,
        )
    }

    pub fn resolve_minipub_wisdom_block_for_workspace(
        workspace_root: &std::path::Path,
        file_boundaries: &[String],
    ) -> String {
        let main_root =
            crate::context::governance::dox::DoxEngine::canonical_workspace_root(workspace_root);
        let mut sections = Vec::new();

        // 1. Scoped canonical rules from .minicode/minicode.md
        let rules = crate::context::governance::dox::DoxEngine::resolve_scoped_rules_with_budget(
            workspace_root,
            file_boundaries,
            1_600,
        );
        if !rules.trim().is_empty() {
            sections.push(format!(
                "### Canonical Workspace Rules (`.minicode/minicode.md`)\n{}",
                rules.trim()
            ));
        }

        // 2. Cumulative Session Wisdom Notepad (.minicode/notepads/session_wisdom.md)
        let wisdom_path = main_root
            .join(crate::constants::WORKSPACE_DIR_NAME)
            .join(crate::constants::SESSION_WISDOM_FILE);
        if let Ok(wisdom_content) = std::fs::read_to_string(&wisdom_path) {
            let trimmed = wisdom_content.trim();
            if !trimmed.is_empty() {
                let tail = if trimmed.len() > 2_400 {
                    let start = trimmed.floor_char_boundary(trimmed.len() - 2_400);
                    format!("...\n{}", &trimmed[start..])
                } else {
                    trimmed.to_string()
                };
                sections.push(format!(
                    "### Inherited Session Wisdom (from Prior MiniPub Workers)\n{}",
                    tail
                ));
            }
        }

        if sections.is_empty() {
            return String::new();
        }

        format!(
            "<minipub_accumulated_wisdom>\n{}\n</minipub_accumulated_wisdom>",
            sections.join("\n\n")
        )
    }

    /// Executes the `minipub` subagent loop and returns the final boomerang result
    pub fn run<'a>(
        &'a self,
        provider: Arc<dyn Provider>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<SubagentResult>> + Send + 'a>>
    {
        Box::pin(async move {
            let (raw_prompt, role, id, initial_info_snapshot) = {
                let info = self.info.read().await;
                (
                    info.prompt.clone(),
                    info.role,
                    info.id.clone(),
                    info.clone(),
                )
            };

            let main_root = self.main_workspace_root();
            let prompt = crate::agent::subagent::relay::get_global_relay_store()
                .interpolate_prompt(&main_root, &raw_prompt);
            let app_cfg = crate::config::Config::load_for_workspace(&main_root);
            let (mut active_provider, initial_model, initial_label) =
                self.resolve_worker_provider_chain(&app_cfg, &provider, &initial_info_snapshot);
            let mut active_generation = initial_info_snapshot.model_generation;
            let mut retried_with_orchestrator_chain = initial_info_snapshot.use_orchestrator_model;
            let shared_backup = (!initial_info_snapshot.isolate_worktree)
                .then(|| crate::session::backup::BackupManager::new(&self.workspace_root));

            {
                let mut info = self.info.write().await;
                info.active_model_label = Some(initial_label.clone());
            }

            let browser_was_running_at_start =
                crate::tools::browser::BrowserManager::is_live_engine_running().await;

            tracing::info!(
                minipub_id = %id,
                role = ?role,
                model_chain = %initial_label,
                "Starting minipub subagent worker"
            );
            crate::agent::subagent::emit_subagent_event(
                crate::agent::types::AgentEvent::SubagentProgress {
                    turn_id: 0,
                    subagent_id: id.clone(),
                    role: role.badge().to_string(),
                    action: crate::utils::strings::truncate_ellipsis(
                        prompt.lines().next().unwrap_or(&prompt).trim(),
                        80,
                    ),
                    status: "spawned".to_string(),
                },
            );

            let system_prompt = self.build_system_prompt_with_config(&app_cfg);
            let initial_images = if role == SubagentRole::Vision {
                extract_prompt_image_attachments(&self.workspace_root, &prompt)
            } else {
                Vec::new()
            };
            let initial_prompt = if !initial_images.is_empty() {
                format!(
                    "{}\n\n[Multimodal Vision Context: {} image file(s) referenced in your task prompt are already attached directly to this message. Analyze them directly without calling `read_file` on them again.]",
                    prompt,
                    initial_images.len()
                )
            } else {
                prompt.clone()
            };
            let mut messages = {
                let prior = self.conversation_history.read().await;
                let mut msgs = prior.clone();
                msgs.push(Message::user_with_images(initial_prompt, initial_images));
                msgs
            };

            // Filter tools to role's capability whitelist (plus lossless CCR `retrieve_observation`)
            // and normalize via Headroom `CacheAligner` for deterministic KV-cache prefix stability.
            let mut filtered_tools: Vec<_> = get_cached_tool_schemas()
                .iter()
                .filter(|schema| {
                    schema.name == "retrieve_observation"
                        || self.config.tool_whitelist.contains(&schema.name)
                })
                .cloned()
                .collect();
            let (pruned_subagent_tools, mut est_subagent_tokens_saved) =
                crate::context::budget::economy::MiniEconomy::prune_inactive_schemas(
                    &main_root,
                    &mut filtered_tools,
                    &std::collections::HashSet::new(),
                );
            if !pruned_subagent_tools.is_empty() {
                tracing::debug!(
                    minipub_id = %id,
                    pruned_count = pruned_subagent_tools.len(),
                    est_tokens_saved = est_subagent_tokens_saved,
                    pruned = %pruned_subagent_tools.join(","),
                    "MiniEconomy pruned cold inactive tool schemas from subagent worker"
                );
            }
            crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(
                &mut filtered_tools,
            );

            let configured_max_tokens = app_cfg.provider.max_tokens.clamp(4096, 16384);

            let mut options = CompletionOptions {
                model: initial_model,
                temperature: 0.2,
                max_tokens: configured_max_tokens,
                system_instruction: Some(system_prompt),
                thinking_budget: None,
                reasoning_effort: None,
                prompt_cache_key: Some(
                    crate::context::budget::prefix_cache::shared_subagent_prompt_cache_key(
                        &main_root,
                        role.badge(),
                    ),
                ),
                stream: app_cfg.agent.streaming,
            };

            let mut files_inspected = Vec::new();
            let mut files_modified = Vec::new();
            let mut tokens_used = 0usize;
            let mut baseline_prompt_tokens: Option<usize> = None;
            let mut cumulative_completion_tokens = 0usize;
            let mut turns_executed = 0;
            let mut final_summary = String::new();
            let mut last_preamble_text = String::new();
            let mut success = true;
            let mut hit_zero_edit_abort = false;
            let mut hit_budget_without_edits = false;
            let mut step_counter = 0;
            let mut thought_only_nudges: usize = 0;
            let mut synthesis_nudges: usize = 0;
            let mut eval_iterations: usize = 0;
            let max_eval_iterations: usize = self.config.loop_max.clamp(1, 8);
            let mut elastic_extensions_granted: usize = 0;
            let mut last_extension_step_count: usize = 0;
            let mut provider_retry_count: usize = 0;
            let mut zero_edit_nudge_turn_sent: Option<usize> = None;
            // Deterministic 0..=2s jitter per worker so parallel fan-out workers never collide
            // on the exact same retry timestamp after a shared HTTP 429 burst.
            let worker_retry_jitter_secs: u64 = id.bytes().fold(0u64, |acc, b| {
                acc.wrapping_mul(31).wrapping_add(u64::from(b))
            }) % 3;
            let mut last_seen_swarm_msg_id: Option<String> = None;
            let mut seen_global_msg_ids: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            let mut fetch_tracker = crate::context::budget::dedup::FetchCallTracker::new();
            let worker_started_at = std::time::Instant::now();
            let mut economy_loop_guard = crate::context::budget::economy::EditTestLoopGuard::new();
            let mut command_tracker = crate::context::budget::economy::TurnCommandTracker::new();
            let mut invoked_tools: Vec<String> = Vec::new();
            let mut last_cached_prompt_tokens: usize = 0;
            let mut transcript = crate::agent::subagent::transcript::SubagentTranscript::new(
                &id,
                role,
                prompt.clone(),
            );
            let dev_registry = crate::dev::registry::get_global_dev_registry();
            dev_registry
                .append_worker_log(
                    &id,
                    format!(
                        "[{}] Started {} worker (model: {})",
                        id,
                        role.badge(),
                        initial_label
                    ),
                )
                .await;

            loop {
                let (
                    mut live_max_turns,
                    mut live_token_budget,
                    live_timeout_secs,
                    drained_steers,
                    maybe_new_info,
                ) = {
                    let mut info = self.info.write().await;
                    let mt = if info.max_turns > 0 {
                        info.max_turns
                    } else {
                        self.config.max_turns
                    };
                    let tb = if info.token_budget > 0 {
                        info.token_budget
                    } else {
                        self.config.token_budget
                    };
                    let to = if info.inactivity_timeout_secs > 0 {
                        info.inactivity_timeout_secs
                    } else {
                        self.config.inactivity_timeout_secs
                    };
                    let steers: Vec<String> = std::mem::take(&mut info.pending_steer_messages);
                    let snap = if info.model_generation != active_generation {
                        Some(info.clone())
                    } else {
                        None
                    };
                    (mt, tb, to, steers, snap)
                };

                if let Some(updated_info) = maybe_new_info {
                    let (new_prov, new_mdl, new_lbl) =
                        self.resolve_worker_provider_chain(&app_cfg, &provider, &updated_info);
                    active_provider = new_prov;
                    options.model = new_mdl;
                    active_generation = updated_info.model_generation;
                    let mut info = self.info.write().await;
                    info.active_model_label = Some(new_lbl.clone());
                    tracing::info!(
                        minipub_id = %id,
                        new_model_chain = %new_lbl,
                        "MiniPub dynamically hot-swapped provider/model in-flight"
                    );
                }

                if turns_executed >= live_max_turns {
                    break;
                }

                for steer in drained_steers {
                    messages.push(Message::user(format!(
                        "[ORCHESTRATOR LIVE UPDATE / STEER]: {}",
                        steer
                    )));
                }

                // Deliver unread peer messages from durable SwarmMessageBus (if running in a swarm wave)
                if let Some((_, ref task_id, ref swarm_dir)) = self.swarm_context {
                    if let Ok(bus) = crate::agent::swarm::bus::SwarmMessageBus::new(swarm_dir) {
                        if let Ok(unread) =
                            bus.read_unread(task_id, last_seen_swarm_msg_id.as_deref())
                        {
                            if !unread.is_empty() {
                                if let Some(last) = unread.last() {
                                    last_seen_swarm_msg_id = Some(last.id.clone());
                                }
                                let formatted = unread
                                    .iter()
                                    .map(|m| m.format_for_prompt())
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                messages.push(Message::user(format!(
                                    "[SWARM PEER MESSAGES]:\n{}",
                                    formatted
                                )));
                            }
                        }
                    }
                }

                // Deliver unread peer messages from the global in-memory worker message bus
                let global_inbox = crate::agent::subagent::get_global_message_bus().read_inbox(&id);
                let mut new_global_msgs = Vec::new();
                for msg in global_inbox {
                    if seen_global_msg_ids.insert(msg.id.clone()) {
                        new_global_msgs.push(format!(
                            "<peer_message id=\"{}\" from=\"{}\" topic=\"{}\">\n{}\n</peer_message>",
                            msg.id, msg.from_worker_id, msg.topic, msg.payload
                        ));
                    }
                }
                if !new_global_msgs.is_empty() {
                    messages.push(Message::user(format!(
                        "[PEER WORKER MESSAGES]:\n{}",
                        new_global_msgs.join("\n")
                    )));
                }

                let inactivity_timeout = std::time::Duration::from_secs(live_timeout_secs.max(15));

                if self.cancel_flag.load(Ordering::SeqCst) {
                    {
                        let mut history_guard = self.conversation_history.write().await;
                        *history_guard = messages;
                    }

                    let now = now_unix_secs();

                    transcript.total_tokens = tokens_used;
                    transcript.turns_executed = turns_executed;
                    transcript.finished_at_secs = Some(now);
                    crate::agent::subagent::transcript::get_global_transcript_store()
                        .store(transcript.clone(), Some(&self.workspace_root));

                    let report = crate::agent::subagent::reducer::SubagentSynthesisReducer::reduce(
                        crate::agent::subagent::reducer::SubagentSynthesisContext {
                            subagent_id: &id,
                            role: &role,
                            final_summary: "Subagent execution canceled by user",
                            success: false,
                            status: "canceled",
                            files_inspected: &files_inspected,
                            files_modified: &files_modified,
                            transcript: &transcript,
                            workspace_root: &self.workspace_root,
                            worktree_branch: None,
                            result_alias: self.config.result_alias.clone(),
                            return_prompt: self.config.return_prompt.clone(),
                        },
                    )
                    .await;
                    let report_md = report.format_markdown();

                    {
                        let mut info = self.info.write().await;
                        info.state = SubagentState::Terminated;
                        info.current_tool = None;
                        info.finished_at_secs = Some(now);
                        info.last_activity_secs = now;
                        info.status_message = Some("Canceled by user".to_string());
                        info.final_summary = Some(report_md.clone());
                    }
                    if !browser_was_running_at_start
                        && transcript
                            .steps
                            .iter()
                            .any(|s| s.tool_name.starts_with("browser_"))
                        && crate::agent::subagent::try_get_global_subagent_pool()
                            .map(|p| p.active_worker_count() == 0)
                            .unwrap_or(true)
                    {
                        let _ = crate::tools::browser::BrowserManager::shutdown_live_engine().await;
                        let _ = crate::dev::registry::get_global_dev_registry()
                            .refresh_telemetry_cache()
                            .await;
                    }
                    crate::agent::subagent::emit_subagent_event(
                        crate::agent::types::AgentEvent::SubagentCompleted {
                            turn_id: turns_executed,
                            subagent_id: id.clone(),
                            role: role.badge().to_string(),
                            success: false,
                            summary: "Canceled by user".to_string(),
                        },
                    );
                    return Ok(SubagentResult {
                        id: id.clone(),
                        task_id: id,
                        role,
                        success: false,
                        final_summary: report_md,
                        tokens_used,
                        turns_executed,
                        files_inspected,
                        files_modified,
                        worktree_branch: None,
                    });
                }

                turns_executed += 1;
                {
                    let mut info = self.info.write().await;
                    info.turns_executed = turns_executed;
                    info.current_tool = None;
                    info.last_activity_secs = now_unix_secs();
                    info.status_message = Some(format!(
                        "Generating response (turn {}/{})",
                        turns_executed, live_max_turns
                    ));
                }

                // Estimate current context window tokens using process-wide cached BPE tokenizer.
                // Floor the soft compaction threshold at 24k tokens so small read-only reviews
                // (e.g. 3 source files totaling ~10k tokens) never wipe their own read outputs and
                // fall into a re-read amnesia loop.
                let mut last_prompt_tokens = estimate_prompt_tokens(&messages);
                if baseline_prompt_tokens.is_none() {
                    baseline_prompt_tokens = Some(last_prompt_tokens);
                }
                let soft_compact_threshold = ((live_token_budget
                    .saturating_mul(crate::constants::MINIPUB_SOFT_COMPACT_NUMERATOR))
                    / crate::constants::MINIPUB_SOFT_COMPACT_DENOMINATOR.max(1))
                .max(24_000);
                if last_prompt_tokens > soft_compact_threshold
                    && messages.len() > crate::constants::MIN_COMPACTABLE_MESSAGES
                {
                    let mc_metrics =
                        crate::context::budget::micro_compact::MicroCompactor::compact_messages(
                            &mut messages,
                            1,
                        );
                    est_subagent_tokens_saved =
                        est_subagent_tokens_saved.saturating_add(mc_metrics.tokens_saved_estimate);
                    let cutoff = messages
                        .len()
                        .saturating_sub(crate::constants::MINIPUB_COMPACT_PRESERVE_RECENT_MSGS);
                    for old_msg in messages.iter_mut().take(cutoff) {
                        if old_msg.role == crate::agent::types::Role::Tool
                            && old_msg.content.len()
                                > crate::constants::MINIPUB_OBSERVATION_MASK_MIN_CHARS
                        {
                            old_msg.content =
                                crate::context::compressor::ContextCompressor::mask_observation(
                                    &old_msg.content,
                                    crate::constants::COMPRESSOR_MASK_LINES,
                                );
                        }
                    }
                    last_prompt_tokens = estimate_prompt_tokens(&messages);
                }
                tokens_used = last_prompt_tokens.saturating_add(cumulative_completion_tokens);
                // Measure working token growth above the fixed Turn-1 baseline prompt
                // (system prompt + injected skills + parent task brief) so `"quick"` workers
                // never burn their entire budget before writing a single file, while still
                // enforcing a hard context-window ceiling for safety.
                let working_tokens_used =
                    tokens_used.saturating_sub(baseline_prompt_tokens.unwrap_or(0));
                let hard_context_reached = last_prompt_tokens
                    >= crate::constants::CONTEXT_WINDOW_128K.saturating_sub(8_000);

                // Elastic Runtime Progress Continuation:
                // If the worker hits its initial turn or token ceiling while actively making verified
                // forward progress (executing distinct, non-looping tool steps without consecutive failures)
                // and still has safe prompt context headroom, automatically extend its lease proportionally.
                // Never override explicit Orchestrator turn caps (`explicit_max_turns`) or `"quick"` workers,
                // and cap read-only workers to at most 1 extension so reviewers/scouts cannot spin indefinitely.
                let turn_limit_reached = turns_executed >= live_max_turns && live_max_turns > 1;
                let token_limit_reached = (working_tokens_used >= live_token_budget
                    || hard_context_reached)
                    && turns_executed > 1;
                let is_quick_category = self.config.category.as_deref().is_some_and(|c| {
                    let norm = c.trim().to_ascii_lowercase().replace(['-', ' '], "_");
                    norm == "quick" || norm == "unspecified_low"
                });
                let max_elastic = match (
                    self.config.explicit_max_turns || is_quick_category,
                    role.is_mutating(),
                ) {
                    (true, _) => 0,
                    (false, false) if role == SubagentRole::Reviewer => 0,
                    (false, false) => 1,
                    (false, true) => crate::constants::MAX_MINIPUB_ELASTIC_EXTENSIONS,
                };
                let safe_prompt_ceiling = crate::constants::CONTEXT_WINDOW_128K
                    .saturating_sub(crate::constants::DEFAULT_MINIPUB_TOKEN_BUDGET / 2);
                let mutating_has_edits = !role.is_mutating() || !files_modified.is_empty();
                if (turn_limit_reached || token_limit_reached)
                    && mutating_has_edits
                    && elastic_extensions_granted < max_elastic
                    && transcript.steps.len() > last_extension_step_count
                    && last_prompt_tokens < safe_prompt_ceiling
                    && is_making_forward_progress(&transcript.steps)
                {
                    let turn_delta = (self.config.max_turns / 3).clamp(3, 8);
                    let tokens_per_turn = (crate::constants::DEFAULT_MINIPUB_TOKEN_BUDGET
                        / crate::constants::DEFAULT_MINIPUB_MAX_TURNS.max(1))
                    .max(2_500);
                    let token_delta = turn_delta.saturating_mul(tokens_per_turn);
                    live_max_turns =
                        (live_max_turns + turn_delta).min(crate::constants::MAX_MINIPUB_TURNS);
                    live_token_budget = (live_token_budget + token_delta)
                        .min(crate::constants::MAX_MINIPUB_TOKEN_BUDGET);
                    elastic_extensions_granted += 1;
                    last_extension_step_count = transcript.steps.len();
                    {
                        let mut info = self.info.write().await;
                        info.max_turns = live_max_turns;
                        info.token_budget = live_token_budget;
                        info.status_message = Some(format!(
                            "Elastic progress extension #{}/{} -> turn {}/{}, budget {}k",
                            elastic_extensions_granted,
                            max_elastic,
                            turns_executed,
                            live_max_turns,
                            live_token_budget / 1000
                        ));
                    }
                    dev_registry
                        .append_worker_log(
                            &id,
                            format!(
                                "[{}] Elastic progress extension #{}/{} granted (max_turns -> {}, token_budget -> {})",
                                id, elastic_extensions_granted, max_elastic, live_max_turns, live_token_budget
                            ),
                        )
                        .await;
                }

                {
                    let mut info = self.info.write().await;
                    info.tokens_used = tokens_used;
                }

                let budget_reached = (working_tokens_used >= live_token_budget
                    || hard_context_reached)
                    && turns_executed > 1;
                if budget_reached {
                    if role.is_mutating() && files_modified.is_empty() {
                        hit_budget_without_edits = true;
                    }
                    tracing::warn!(
                        minipub_id = %id,
                        tokens_used,
                        working_tokens_used,
                        live_token_budget,
                        "MiniPub token budget reached; executing final tool-free synthesis turn"
                    );
                }

                // Zero-edit spin guard for mutating roles (Frontend, Backend, Coder, etc.):
                // Distinguish genuine workspace spec/data reading from exploratory shell spinning
                // (`node_modules` digging / repeated failures), and always honor a 3-turn grace
                // window after nudging before aborting.
                let zero_edit_nudge_turn = (live_max_turns / 3).clamp(6, 8);
                let zero_edit_spin_stop = role.is_mutating()
                    && files_modified.is_empty()
                    && should_abort_zero_edit_spin(
                        turns_executed,
                        live_max_turns,
                        zero_edit_nudge_turn_sent,
                        &transcript.steps,
                    );
                if zero_edit_spin_stop {
                    hit_zero_edit_abort = true;
                }
                if role.is_mutating()
                    && files_modified.is_empty()
                    && zero_edit_nudge_turn_sent.is_none()
                    && live_max_turns >= 8
                    && turns_executed >= zero_edit_nudge_turn
                    && !zero_edit_spin_stop
                    && messages
                        .last()
                        .map(|m| m.role == crate::agent::types::Role::Tool)
                        .unwrap_or(false)
                {
                    zero_edit_nudge_turn_sent = Some(turns_executed);
                    messages.push(Message::user(format!(
                        "[System: You have spent {}/{} turns inspecting without making any file edits. Stop inspecting `node_modules` or running exploratory shell commands and apply your edits with `patch_file`/`write_file` immediately, or report `STATUS: BLOCKED` with the exact blocker.]",
                        turns_executed, live_max_turns
                    )));
                }

                // On the penultimate turn of tight read-only budgets (e.g. 3–6 turn Reviewers),
                // remind the worker to finish any remaining batched reads now so the final
                // tool-free synthesis turn has everything it needs.
                let is_penultimate_readonly_turn = !role.is_mutating()
                    && (3..=6).contains(&live_max_turns)
                    && turns_executed + 1 == live_max_turns
                    && !budget_reached;
                if is_penultimate_readonly_turn
                    && messages
                        .last()
                        .map(|m| m.role == crate::agent::types::Role::Tool)
                        .unwrap_or(false)
                {
                    messages.push(Message::user(format!(
                        "[System: Turn {}/{} — this is your final tool-calling turn. Batch any remaining file reads now (or emit your final report directly); turn {}/{} is tool-free synthesis.]",
                        turns_executed, live_max_turns, live_max_turns, live_max_turns
                    )));
                }

                // On the final allowed turn (or when token budget / zero-edit spin limit is reached),
                // pass empty tools so the worker synthesizes its findings into a final report.
                let is_synthesis_turn = (turns_executed >= live_max_turns && live_max_turns > 1)
                    || budget_reached
                    || zero_edit_spin_stop;
                if is_synthesis_turn
                    && messages
                        .last()
                        .map(|m| m.role == crate::agent::types::Role::Tool)
                        .unwrap_or(false)
                {
                    let synth_msg = if zero_edit_spin_stop {
                        "[System: Zero-edit turn threshold reached without any file modifications. Do not call any more tools. Conclude immediately with `STATUS: BLOCKED` and state the exact blocker and evidence gathered.]"
                    } else {
                        "[System: Turn/token budget reached. Do not call any more tools. Keep internal reasoning concise (<= 300 words) so you do not exhaust the output token limit before writing your visible report. Synthesize all findings, evidence, and results gathered so far into your complete final report now and end with `STATUS: DONE` or `STATUS: DONE_WITH_CONCERNS`.]"
                    };
                    messages.push(Message::user(synth_msg.to_string()));
                }
                let turn_tools: &[crate::agent::ToolSchema] = if is_synthesis_turn {
                    &[]
                } else {
                    &filtered_tools
                };
                // Reasoning models (e.g. MiniMax-M3.1-Flash, DeepSeek-R1) count `<think>` tokens
                // against `max_tokens` and may strip `reasoning_effort`/`thinking_budget` on the wire.
                // Ensure synthesis turns always have enough completion headroom to close `</think>`
                // and emit the full visible report instead of truncating to empty output.
                let mut turn_options = options.clone();
                if is_synthesis_turn {
                    turn_options.max_tokens =
                        synthesis_max_tokens(options.max_tokens, synthesis_nudges);
                }

                // Stream completions from active_provider guarded by activity-heartbeat timeout
                let stream_res = tokio::time::timeout(
                    inactivity_timeout,
                    active_provider.stream_completion(&messages, turn_tools, &turn_options),
                )
                .await;

                let mut stream = match stream_res {
                    Ok(Ok(s)) => s,
                    Ok(Err(e)) => {
                        if provider_retry_count < crate::constants::DEFAULT_MAX_RETRIES
                            && e.is_retryable_provider_error()
                        {
                            provider_retry_count += 1;
                            let delay_secs = e
                                .retry_backoff_secs(provider_retry_count)
                                .saturating_add(worker_retry_jitter_secs);
                            tracing::warn!(
                                minipub_id = %id,
                                error = %e,
                                retry = provider_retry_count,
                                delay_secs,
                                "MiniPub hit retryable provider error; backing off before retry"
                            );
                            {
                                let mut info = self.info.write().await;
                                info.last_activity_secs = now_unix_secs();
                                info.status_message = Some(format!(
                                    "Rate-limited/transient error; retrying in {}s ({}/{})",
                                    delay_secs,
                                    provider_retry_count,
                                    crate::constants::DEFAULT_MAX_RETRIES
                                ));
                            }
                            dev_registry
                                .append_worker_log(
                                    &id,
                                    format!(
                                        "[{}] Retryable error ({}) — backing off {}s (attempt {}/{})",
                                        id,
                                        e,
                                        delay_secs,
                                        provider_retry_count,
                                        crate::constants::DEFAULT_MAX_RETRIES
                                    ),
                                )
                                .await;
                            let sleep_deadline = std::time::Instant::now()
                                + std::time::Duration::from_secs(delay_secs);
                            while std::time::Instant::now() < sleep_deadline {
                                if self.cancel_flag.load(Ordering::SeqCst) {
                                    break;
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                            }
                            if self.cancel_flag.load(Ordering::SeqCst) {
                                success = false;
                                break;
                            }
                            turns_executed = turns_executed.saturating_sub(1);
                            continue;
                        }
                        if !retried_with_orchestrator_chain {
                            retried_with_orchestrator_chain = true;
                            provider_retry_count = 0;
                            let orch_info = {
                                let mut info = self.info.write().await;
                                info.use_orchestrator_model = true;
                                info.provider_override = None;
                                info.model_override = None;
                                info.model_generation = info.model_generation.saturating_add(1);
                                info.status_message = Some(
                                    "MiniPub model error -> falling back to Orchestrator model chain"
                                        .to_string(),
                                );
                                info.clone()
                            };
                            let (new_prov, new_mdl, new_lbl) =
                                self.resolve_worker_provider_chain(&app_cfg, &provider, &orch_info);
                            active_provider = new_prov;
                            options.model = new_mdl;
                            active_generation = orch_info.model_generation;
                            {
                                let mut info = self.info.write().await;
                                info.active_model_label = Some(new_lbl.clone());
                            }
                            tracing::warn!(
                                minipub_id = %id,
                                error = %e,
                                fallback_chain = %new_lbl,
                                "MiniPub custom model failed; dynamically retrying with Orchestrator model chain"
                            );
                            turns_executed = turns_executed.saturating_sub(1);
                            continue;
                        }
                        tracing::error!(minipub_id = %id, error = ?e, "MiniPub stream error");
                        success = false;
                        final_summary = format!("Model completion error: {}", e);
                        break;
                    }
                    Err(_) => {
                        tracing::warn!(
                            minipub_id = %id,
                            inactivity_timeout_secs = inactivity_timeout.as_secs(),
                            "MiniPub timed out waiting for initial model response"
                        );
                        success = false;
                        final_summary = format!(
                            "MiniPub worker timed out after {}s of model inactivity.",
                            inactivity_timeout.as_secs()
                        );
                        break;
                    }
                };

                let mut iteration_text = String::new();
                let mut pending_tool_calls: Vec<ToolCall> = Vec::new();
                let mut stalled = false;
                let mut stall_reason = String::new();
                let mut thought_loop_aborted = false;
                let mut in_thought_block = false;
                let mut thought_chars_this_turn: usize = 0;
                let mut visible_chars_this_turn: usize = 0;
                let mut stream_error: Option<crate::error::MinicodeError> = None;
                let mut turn_usage_reported = false;

                // Enforce BOTH a per-chunk inactivity timeout AND a hard per-turn wall-clock deadline
                // so a runaway `<thought>` reasoning loop that keeps emitting tokens every second
                // cannot reset `last_activity_secs` indefinitely past `inactivity_timeout`.
                let max_turn_wall = if is_synthesis_turn {
                    inactivity_timeout.min(std::time::Duration::from_secs(180))
                } else {
                    inactivity_timeout
                };
                let turn_wall_deadline = tokio::time::Instant::now() + max_turn_wall;
                // Generous hard ceiling (~24k reasoning tokens) paired with algorithmic n-gram
                // repetition detection so legitimate deep multi-file synthesis thinking finishes
                // cleanly while degenerate thought loops abort early.
                const MAX_SYNTHESIS_THOUGHT_ONLY_CHARS: usize = 96_000;
                const THOUGHT_LOOP_CHECK_MIN_CHARS: usize = 16_000;
                const THOUGHT_LOOP_CHECK_STEP_CHARS: usize = 4_096;
                let mut next_thought_loop_check = THOUGHT_LOOP_CHECK_MIN_CHARS;

                loop {
                    if self.cancel_flag.load(Ordering::SeqCst) {
                        break;
                    }

                    let now_inst = tokio::time::Instant::now();
                    let remaining_wall = turn_wall_deadline.saturating_duration_since(now_inst);
                    if remaining_wall.is_zero() {
                        tracing::warn!(
                            minipub_id = %id,
                            max_turn_wall_secs = max_turn_wall.as_secs(),
                            "MiniPub turn exceeded total wall-clock timeout"
                        );
                        stalled = true;
                        stall_reason = format!(
                            "exceeded {}s single-turn wall-clock timeout",
                            max_turn_wall.as_secs()
                        );
                        break;
                    }

                    let step_timeout = inactivity_timeout.min(remaining_wall);
                    let next_chunk = tokio::time::timeout(step_timeout, stream.next()).await;
                    let chunk_opt = match next_chunk {
                        Ok(opt) => opt,
                        Err(_) => {
                            let hit_wall = tokio::time::Instant::now() >= turn_wall_deadline;
                            tracing::warn!(
                                minipub_id = %id,
                                timeout_secs = step_timeout.as_secs(),
                                hit_wall,
                                "MiniPub stream stalled or exceeded wall-clock deadline"
                            );
                            stalled = true;
                            stall_reason = if hit_wall {
                                format!(
                                    "exceeded {}s single-turn wall-clock timeout",
                                    max_turn_wall.as_secs()
                                )
                            } else {
                                format!(
                                    "stalled for >{}s without activity",
                                    inactivity_timeout.as_secs()
                                )
                            };
                            break;
                        }
                    };

                    let Some(chunk_res) = chunk_opt else {
                        break;
                    };

                    match chunk_res {
                        Ok(StreamChunk::Delta(delta)) => {
                            iteration_text.push_str(&delta);
                            if delta.contains("<thought>") || delta.contains("<think>") {
                                in_thought_block = true;
                            }
                            if in_thought_block {
                                thought_chars_this_turn =
                                    thought_chars_this_turn.saturating_add(delta.len());
                                if delta.contains("</thought>") || delta.contains("</think>") {
                                    in_thought_block = false;
                                }
                            } else if !delta.trim().is_empty() {
                                visible_chars_this_turn =
                                    visible_chars_this_turn.saturating_add(delta.trim().len());
                            }
                            if let Ok(mut info) = self.info.try_write() {
                                info.last_activity_secs = now_unix_secs();
                            }
                            if is_synthesis_turn
                                && visible_chars_this_turn == 0
                                && pending_tool_calls.is_empty()
                            {
                                let hit_ceiling =
                                    thought_chars_this_turn >= MAX_SYNTHESIS_THOUGHT_ONLY_CHARS;
                                let hit_repetition =
                                    if thought_chars_this_turn >= next_thought_loop_check {
                                        next_thought_loop_check = thought_chars_this_turn
                                            .saturating_add(THOUGHT_LOOP_CHECK_STEP_CHARS);
                                        detect_thought_repetition_loop(&iteration_text)
                                    } else {
                                        false
                                    };
                                if hit_ceiling || hit_repetition {
                                    tracing::warn!(
                                        minipub_id = %id,
                                        thought_chars = thought_chars_this_turn,
                                        hit_ceiling,
                                        hit_repetition,
                                        "Aborting runaway thought-only synthesis stream"
                                    );
                                    thought_loop_aborted = true;
                                    break;
                                }
                            }
                        }
                        Ok(StreamChunk::ToolCallProgress { name, .. }) => {
                            if let Ok(mut info) = self.info.try_write() {
                                info.current_tool = Some(name);
                                info.last_activity_secs = now_unix_secs();
                            }
                        }
                        Ok(StreamChunk::ToolCallChunk(tc)) => {
                            pending_tool_calls.push(tc);
                            if let Ok(mut info) = self.info.try_write() {
                                info.last_activity_secs = now_unix_secs();
                            }
                        }
                        Ok(StreamChunk::Usage {
                            completion_tokens,
                            prompt_tokens,
                            cached_prompt_tokens,
                        }) => {
                            turn_usage_reported = true;
                            last_prompt_tokens = prompt_tokens;
                            if cached_prompt_tokens > 0 {
                                last_cached_prompt_tokens = cached_prompt_tokens;
                            }
                            cumulative_completion_tokens =
                                cumulative_completion_tokens.saturating_add(completion_tokens);
                            tokens_used =
                                last_prompt_tokens.saturating_add(cumulative_completion_tokens);
                        }
                        Ok(StreamChunk::Done) => break,
                        Err(e) => {
                            tracing::warn!(minipub_id = %id, error = ?e, "Error chunk in minipub stream");
                            stream_error = Some(e);
                            break;
                        }
                    }
                }

                if !turn_usage_reported && !iteration_text.is_empty() {
                    let est_out = (iteration_text.len() / 4).max(1);
                    cumulative_completion_tokens =
                        cumulative_completion_tokens.saturating_add(est_out);
                    tokens_used = last_prompt_tokens.saturating_add(cumulative_completion_tokens);
                }

                if let Some(err) = stream_error {
                    // Any mid-stream provider error (e.g. HTTP 502/500/429 or premature disconnect)
                    // with no completed tool calls means the response was truncated mid-flight —
                    // even if partial preamble/thought text was already streamed. Retry cleanly or
                    // fail explicitly rather than mistaking the partial preamble for a final report!
                    if pending_tool_calls.is_empty() {
                        if provider_retry_count < crate::constants::DEFAULT_MAX_RETRIES
                            && err.is_retryable_provider_error()
                        {
                            provider_retry_count += 1;
                            let delay_secs = err
                                .retry_backoff_secs(provider_retry_count)
                                .saturating_add(worker_retry_jitter_secs);
                            tracing::warn!(
                                minipub_id = %id,
                                error = %err,
                                retry = provider_retry_count,
                                delay_secs,
                                partial_chars = iteration_text.len(),
                                "MiniPub stream chunk hit retryable error; backing off before retry"
                            );
                            {
                                let mut info = self.info.write().await;
                                info.last_activity_secs = now_unix_secs();
                                info.status_message = Some(format!(
                                    "Rate-limited/transient stream error; retrying in {}s ({}/{})",
                                    delay_secs,
                                    provider_retry_count,
                                    crate::constants::DEFAULT_MAX_RETRIES
                                ));
                            }
                            dev_registry
                                .append_worker_log(
                                    &id,
                                    format!(
                                        "[{}] Retryable stream error ({}) — backing off {}s (attempt {}/{})",
                                        id,
                                        err,
                                        delay_secs,
                                        provider_retry_count,
                                        crate::constants::DEFAULT_MAX_RETRIES
                                    ),
                                )
                                .await;
                            let sleep_deadline = std::time::Instant::now()
                                + std::time::Duration::from_secs(delay_secs);
                            while std::time::Instant::now() < sleep_deadline {
                                if self.cancel_flag.load(Ordering::SeqCst) {
                                    break;
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                            }
                            if self.cancel_flag.load(Ordering::SeqCst) {
                                success = false;
                                break;
                            }
                            turns_executed = turns_executed.saturating_sub(1);
                            continue;
                        }
                        success = false;
                        let visible_partial =
                            crate::agent::prompt::strip_thought_blocks(&iteration_text);
                        final_summary = if visible_partial.trim().is_empty() {
                            format!("Model stream error: {}", err)
                        } else {
                            format!(
                                "{}\n\n_[Aborted by mid-stream error: {}]_",
                                visible_partial.trim(),
                                err
                            )
                        };
                        break;
                    }
                } else {
                    provider_retry_count = 0;
                }

                if stalled {
                    success = false;
                    let reason_text = if stall_reason.is_empty() {
                        format!(
                            "stalled for >{}s without activity",
                            inactivity_timeout.as_secs()
                        )
                    } else {
                        stall_reason
                    };
                    let visible_partial =
                        crate::agent::prompt::strip_thought_blocks(&iteration_text);
                    if visible_partial.trim().is_empty() {
                        final_summary = format!("MiniPub stream {}.", reason_text);
                    } else {
                        final_summary = format!(
                            "{}\n\n_[Aborted: MiniPub stream {}]_",
                            visible_partial.trim(),
                            reason_text
                        );
                    }
                    break;
                }

                if self.cancel_flag.load(Ordering::SeqCst) {
                    success = false;
                    break;
                }

                let has_break_signal =
                    crate::agent::subagent::relay::has_loop_break_signal(&iteration_text);
                let clean_iteration_text =
                    crate::agent::prompt::strip_thought_blocks(&iteration_text)
                        .replace("<subtask loop=\"break\"/>", "")
                        .replace("<subtask loop=\"break\" />", "")
                        .replace("<subtask loop='break'/>", "")
                        .trim()
                        .to_string();
                if turn_tools.is_empty() {
                    pending_tool_calls.clear();
                }
                if pending_tool_calls.is_empty() {
                    if !clean_iteration_text.is_empty() {
                        final_summary = clean_iteration_text.clone();
                    }
                } else if !clean_iteration_text.is_empty() {
                    last_preamble_text = clean_iteration_text.clone();
                }
                let uncompleted_todos: Vec<String> = {
                    let mut info = self.info.write().await;
                    sync_todos_from_activity(
                        &mut info.todos,
                        &clean_iteration_text,
                        &files_modified,
                        &files_inspected,
                        role.is_mutating(),
                    );
                    info.todos
                        .iter()
                        .filter(|t| !t.completed)
                        .map(|t| t.task.clone())
                        .collect()
                };

                if pending_tool_calls.is_empty() {
                    if is_synthesis_turn {
                        if !clean_iteration_text.trim().is_empty() {
                            messages.push(Message::assistant(clean_iteration_text));
                            break;
                        }
                        if synthesis_nudges < 2 {
                            synthesis_nudges += 1;
                            turns_executed = turns_executed.saturating_sub(1);
                            // Cap reasoning effort on the synthesis retry so reasoning models
                            // emit the visible final report promptly instead of looping in thoughts.
                            if options.reasoning_effort.is_none() {
                                options.reasoning_effort = Some("low".to_string());
                            }
                            if options.thinking_budget.is_none() {
                                options.thinking_budget = Some(1024);
                            }
                            let unclosed_thought = has_unclosed_thought_block(&iteration_text);
                            // Never echo a multi-thousand-token thought loop or unclosed `<think>`
                            // block back into history; it primes the model to repeat the monologue.
                            if !thought_loop_aborted
                                && !unclosed_thought
                                && !iteration_text.trim().is_empty()
                            {
                                let capped: String = iteration_text.chars().take(600).collect();
                                messages.push(Message::assistant(capped));
                            }
                            let nudge_msg = if unclosed_thought || thought_loop_aborted {
                                "[System: Your synthesis output exhausted the completion budget inside internal reasoning before emitting any visible report. Do NOT write lengthy `<think>` deliberation — spend at most 3 short bullet points thinking, do NOT call any tools, and IMMEDIATELY write your concise visible final report ending with `STATUS: DONE` or `STATUS: DONE_WITH_CONCERNS`.]"
                            } else {
                                "[System: Your synthesis turn returned no visible report (only internal thoughts or a tool call while tools are disabled). Do NOT call any tools and keep internal thoughts brief — output your complete visible final report now and end with `STATUS: DONE` or `STATUS: DONE_WITH_CONCERNS`.]"
                            };
                            messages.push(Message::user(nudge_msg.to_string()));
                            continue;
                        }
                        break;
                    }
                    // If the model emitted only internal reasoning (<thought>/<think>) with no tool calls
                    // and no visible report on any turn, nudge it (up to 2 times) to invoke its tools or emit a visible report.
                    if clean_iteration_text.trim().is_empty()
                        && !has_break_signal
                        && thought_only_nudges < 2
                        && turns_executed < live_max_turns
                    {
                        thought_only_nudges += 1;
                        messages.push(Message::assistant(iteration_text));
                        messages.push(Message::user(
                            "[System: Your previous response contained only internal reasoning (<thought>/<think>) with no tool calls or visible output. Invoke the required tools now or provide your final visible analysis.]".to_string(),
                        ));
                        continue;
                    }

                    // Conditional Verified Subagent Loop (`until` condition or uncompleted assigned todos)
                    let effective_condition =
                        if let Some(ref explicit_cond) = self.config.until_condition {
                            Some(explicit_cond.clone())
                        } else if eval_iterations == 0 && !uncompleted_todos.is_empty() {
                            Some(format!(
                                "All assigned todo checklist items are completed and verified: {}",
                                uncompleted_todos.join("; ")
                            ))
                        } else {
                            None
                        };

                    if let Some(condition) = effective_condition {
                        if !has_break_signal
                            && eval_iterations < max_eval_iterations
                            && turns_executed < live_max_turns
                        {
                            eval_iterations += 1;
                            let eval_prompt =
                                crate::agent::subagent::relay::build_loop_evaluation_prompt(
                                    &condition,
                                    eval_iterations,
                                    max_eval_iterations,
                                );
                            messages.push(Message::assistant(clean_iteration_text));
                            messages.push(Message::user(eval_prompt));
                            continue;
                        }
                    }

                    // Agent concluded with final response — retain assistant turn in warm conversation history
                    if !clean_iteration_text.trim().is_empty() {
                        messages.push(Message::assistant(clean_iteration_text));
                    }
                    break;
                }
                thought_only_nudges = 0;

                // Retain images on the initial prompt (`messages[0]`) and the most recent 4
                // image-bearing tool messages so multi-screenshot comparisons work while keeping RAM bounded.
                let mut kept_tool_image_msgs = 0usize;
                for (idx, msg) in messages.iter_mut().enumerate().rev() {
                    if idx == 0 {
                        continue;
                    }
                    if msg.images.as_ref().map(|v| !v.is_empty()).unwrap_or(false) {
                        kept_tool_image_msgs += 1;
                        if kept_tool_image_msgs > 4 {
                            msg.images = None;
                        }
                    }
                }

                // Record assistant tool calls
                messages.push(Message::assistant_with_tools(
                    clean_iteration_text,
                    pending_tool_calls.clone(),
                ));

                // Partition tool calls into parallel-safe read-only batches and sequential stages
                let stages = crate::agent::speculative::ExecutionPlanner::plan(pending_tool_calls);

                for stage in stages {
                    let stage_calls = match stage {
                        crate::agent::speculative::ExecutionStage::Sequential(c) => vec![c],
                        crate::agent::speculative::ExecutionStage::Parallel(b) => b,
                    };

                    let mut validated_calls: Vec<(String, String, serde_json::Value)> =
                        Vec::with_capacity(stage_calls.len());

                    for tool_call in stage_calls {
                        let tool_name = tool_call.name;
                        let mut args = tool_call.arguments;
                        let call_id = tool_call.id;

                        // Inject thread-safe worker & swarm identity into peer messaging tools
                        if tool_name == "send_worker_message" {
                            if let Some(obj) = args.as_object_mut() {
                                if !obj.contains_key("from_worker_id") {
                                    let sender = self
                                        .swarm_context
                                        .as_ref()
                                        .map(|(_, tid, _)| tid.clone())
                                        .unwrap_or_else(|| id.clone());
                                    obj.insert(
                                        "from_worker_id".to_string(),
                                        serde_json::Value::String(sender),
                                    );
                                }
                                if let Some((ref s_id, _, ref s_dir)) = self.swarm_context {
                                    obj.insert(
                                        "_swarm_id".to_string(),
                                        serde_json::Value::String(s_id.clone()),
                                    );
                                    obj.insert(
                                        "_swarm_dir".to_string(),
                                        serde_json::Value::String(
                                            s_dir.to_string_lossy().to_string(),
                                        ),
                                    );
                                }
                            }
                        } else if tool_name == "read_worker_messages" {
                            if let Some(obj) = args.as_object_mut() {
                                if !obj.contains_key("worker_id") {
                                    obj.insert(
                                        "worker_id".to_string(),
                                        serde_json::Value::String(id.clone()),
                                    );
                                }
                            }
                        }

                        // Enforce Capability Whitelist (always permitting lossless CCR `retrieve_observation`)
                        if tool_name != "retrieve_observation"
                            && !self.config.tool_whitelist.contains(&tool_name)
                        {
                            tracing::warn!(
                                minipub_id = %id,
                                tool = %tool_name,
                                "Blocked tool execution outside whitelist"
                            );
                            let err_msg = format!(
                                "Error: Tool '{}' is strictly prohibited for minipub role '{}'. Allowed tools: {:?}",
                                tool_name,
                                role.badge(),
                                self.config.tool_whitelist
                            );
                            messages.push(Message::tool_result(call_id, tool_name, err_msg));
                            continue;
                        }

                        // Mandatory approval gate: destructive/remote-mutating operations (`git push`,
                        // `cargo/npm publish`, `git reset --hard`, etc.) are never auto-approved in workers.
                        let canonical_tool = crate::tools::meta::canonical_name(&tool_name);
                        if let Some(reason) =
                            crate::agent::r#loop::classify_mandatory_approval_with_workspace(
                                canonical_tool,
                                &args,
                                Some(&self.workspace_root),
                            )
                        {
                            tracing::warn!(
                                minipub_id = %id,
                                tool = %tool_name,
                                reason = %reason,
                                "Blocked mandatory-approval operation inside subagent worker"
                            );
                            crate::agent::subagent::emit_subagent_event(
                                crate::agent::types::AgentEvent::ApprovalRequest {
                                    turn_id: turns_executed,
                                    tool_id: format!("{}:{}", id, call_id),
                                    tool: tool_name.clone(),
                                    args: args.clone(),
                                    reason: reason.clone(),
                                },
                            );
                            let err_msg = format!(
                                "Error: Tool '{}' in subagent '{}' requires explicit human approval ({}) and cannot be auto-approved inside a worker. Escalate to the parent orchestrator.",
                                tool_name, id, reason
                            );
                            messages.push(Message::tool_result(call_id, tool_name, err_msg));
                            continue;
                        }

                        // Enforce Cooperative File Boundaries on mutating file tools
                        if let Some(p) = crate::context::budget::micro_compact::MicroCompactor::extract_target_path_from_args(&args) {
                            if crate::context::budget::micro_compact::is_mutation_tool(&tool_name) {
                                let live_boundaries = {
                                    let info = self.info.read().await;
                                    info.file_boundaries.clone()
                                };
                                if let Err(boundary_err) =
                                    crate::sandbox::worktree::FileLeaseManager::verify_write_allowed(
                                        &live_boundaries,
                                        &self.workspace_root,
                                        &p,
                                    )
                                {
                                    tracing::warn!(
                                        minipub_id = %id,
                                        path = %p,
                                        reason = %boundary_err,
                                        "Blocked file write outside assigned file_boundaries"
                                    );
                                    messages.push(Message::tool_result(
                                        call_id,
                                        tool_name,
                                        format!("Error: {}", boundary_err),
                                    ));
                                    continue;
                                }
                                let is_internal_minicode_path =
                                    p.starts_with(".minicode/") || p.contains("/.minicode/");
                                if !is_internal_minicode_path
                                    && !files_modified.iter().any(|existing| existing == &p)
                                {
                                    files_modified.push(p);
                                }
                            } else if !files_inspected.iter().any(|existing| existing == &p) {
                                files_inspected.push(p);
                            }
                        } else if tool_name == "batch_read" {
                            if let Some(arr) = args.get("paths").and_then(|v| v.as_array()) {
                                for item in arr {
                                    if let Some(p) = item.as_str() {
                                        if !files_inspected.iter().any(|existing| existing == p) {
                                            files_inspected.push(p.to_string());
                                        }
                                    }
                                }
                            }
                        }

                        validated_calls.push((call_id, tool_name, args));
                    }

                    if validated_calls.is_empty() {
                        continue;
                    }

                    // Update live tool telemetry & heartbeat before stage execution
                    let stage_label = if validated_calls.len() == 1 {
                        validated_calls[0].1.clone()
                    } else {
                        format!("{} tools in parallel", validated_calls.len())
                    };
                    {
                        let mut info = self.info.write().await;
                        info.current_tool = Some(stage_label.clone());
                        info.last_activity_secs = now_unix_secs();
                        info.status_message = Some(format!("Executing `{}`", stage_label));
                    }

                    let ws_root = self.workspace_root.clone();
                    let backup_ref = shared_backup.as_ref();
                    let dispatch_futs = validated_calls.iter().map(|(call_id, tool_name, args)| {
                        let ws = ws_root.clone();
                        async move {
                            let file_before = if crate::tools::meta::is_file_mutation(tool_name) {
                                crate::tools::param::get_str_with_aliases(
                                    args,
                                    &["path", "file_path", "file", "target"],
                                )
                                .map(|rel| {
                                    let full = ws.join(rel);
                                    let before = std::fs::read_to_string(&full).unwrap_or_default();
                                    (full, before)
                                })
                            } else {
                                None
                            };
                            let step_start = std::time::Instant::now();
                            let res = crate::tools::ToolRegistry::dispatch(
                                &ws,
                                call_id,
                                tool_name,
                                args,
                                backup_ref,
                                turns_executed,
                            )
                            .await;
                            let duration_ms = step_start.elapsed().as_millis() as u64;
                            (res, duration_ms, file_before)
                        }
                    });
                    let outcomes = futures::future::join_all(dispatch_futs).await;

                    for ((call_id, tool_name, args), (tool_res, duration_ms, file_before)) in
                        validated_calls.into_iter().zip(outcomes)
                    {
                        step_counter += 1;

                        crate::agent::subagent::emit_subagent_event(
                            crate::agent::types::AgentEvent::SubagentProgress {
                                turn_id: turns_executed,
                                subagent_id: id.clone(),
                                role: role.badge().to_string(),
                                action: format!("{} ({}ms)", tool_name, duration_ms),
                                status: if tool_res.success {
                                    "done".to_string()
                                } else {
                                    "failed".to_string()
                                },
                            },
                        );

                        let step_record =
                            crate::agent::subagent::transcript::SubagentStepRecord::new(
                                step_counter,
                                turns_executed,
                                tool_name.clone(),
                                args.clone(),
                                tool_res.output.clone(),
                                tool_res.success,
                                duration_ms,
                            );
                        let step_preview = step_record
                            .output_snippet
                            .lines()
                            .next()
                            .unwrap_or("")
                            .trim();
                        dev_registry
                            .append_worker_log(
                                &id,
                                format!(
                                    "[Turn {} • Step {}] {} {} ({}ms) {}",
                                    turns_executed,
                                    step_counter,
                                    if tool_res.success { "✔" } else { "✗" },
                                    tool_name,
                                    duration_ms,
                                    step_preview
                                ),
                            )
                            .await;

                        // Record step into ephemeral transcript and keep live in-memory snapshot fresh
                        // so `minitask(action="transcript")` works for running workers, not just finished ones.
                        transcript.add_step(step_record);
                        transcript.turns_executed = turns_executed;
                        transcript.total_tokens = tokens_used;
                        crate::agent::subagent::transcript::get_global_transcript_store()
                            .store(transcript.clone(), None);

                        // Reset tool telemetry after execution & update activity heartbeat
                        {
                            let mut info = self.info.write().await;
                            info.current_tool = None;
                            info.last_activity_secs = now_unix_secs();
                            info.status_message = Some(format!("Completed `{}`", tool_name));
                            sync_todos_from_activity(
                                &mut info.todos,
                                &tool_res.output,
                                &files_modified,
                                &files_inspected,
                                role.is_mutating(),
                            );
                        }

                        let mut pruned_output = crate::context::ObservationPruner::prune_for_llm(
                            &tool_name,
                            &tool_res.output,
                        );
                        if tool_res.success {
                            if crate::context::dedup::FetchCallTracker::should_invalidate_local_reads(
                                &tool_name,
                            ) {
                                fetch_tracker.invalidate_local_reads();
                            } else {
                                pruned_output = fetch_tracker.record_and_annotate(
                                    &tool_name,
                                    &args,
                                    pruned_output,
                                );
                            }
                            fetch_tracker.record_preloaded_screenshot(&tool_name, &args);
                        }

                        // MiniEconomy & Ponytail: observe tool usage, exec_cmd fail→recover,
                        // SessionQualityTelemetry (AST Reuse %, open_callers, Test Freshness), and edit→test loops
                        invoked_tools.push(tool_name.clone());
                        if matches!(tool_name.as_str(), "exec_cmd" | "sandbox_exec") {
                            if let Some(cmd) = crate::tools::param::get_str_with_aliases(
                                &args,
                                &["command", "cmd"],
                            ) {
                                command_tracker.observe_exec_cmd(
                                    cmd,
                                    tool_res.success,
                                    &tool_res.output,
                                );
                                crate::agent::verification_barrier::SessionQualityTelemetry::record_command_execution(
                                    &main_root,
                                    cmd,
                                    &tool_res.output,
                                    tool_res.success,
                                );
                            }
                        }
                        if tool_res.success && crate::tools::meta::is_file_mutation(&tool_name) {
                            if let Some((full_path, before)) = file_before {
                                if let Ok(after) = std::fs::read_to_string(&full_path) {
                                    let edit_report =
                                        crate::agent::verification_barrier::SessionQualityTelemetry::record_file_edit(
                                            &main_root,
                                            &full_path,
                                            &before,
                                            &after,
                                        );
                                    if let Some(badge) = edit_report.format_telemetry_badge() {
                                        pruned_output.push('\n');
                                        pruned_output.push_str(&badge);
                                    }
                                }
                            }
                        }
                        match economy_loop_guard.observe(
                            &tool_name,
                            &args,
                            tool_res.success,
                            &tool_res.output,
                        ) {
                            crate::context::budget::economy::LoopIntervention::None => {}
                            crate::context::budget::economy::LoopIntervention::Redirect {
                                cycles,
                                message,
                                ..
                            } => {
                                tracing::warn!(
                                    minipub_id = %id,
                                    tool = %tool_name,
                                    cycles,
                                    "MiniEconomy subagent edit→test loop guard redirect injected"
                                );
                                pruned_output.push_str("\n\n");
                                pruned_output.push_str(&message);
                            }
                            crate::context::budget::economy::LoopIntervention::Escalate {
                                cycles,
                                message,
                                ..
                            } => {
                                tracing::warn!(
                                    minipub_id = %id,
                                    tool = %tool_name,
                                    cycles,
                                    "MiniEconomy subagent edit→test loop guard escalation injected"
                                );
                                pruned_output.push_str("\n\n");
                                pruned_output.push_str(&message);
                            }
                        }

                        let tool_images = if tool_res.success
                            && !pruned_output.starts_with("<fetch-blocked")
                            && !pruned_output.starts_with('⏭')
                        {
                            extract_tool_image_attachments(
                                &self.workspace_root,
                                &tool_name,
                                &args,
                                Some(&tool_res.output),
                            )
                        } else {
                            Vec::new()
                        };
                        // KV-Cache-Safe subagent context compression:
                        // Preserve prompt prefix byte-identity (high KV cache hit rate) on short/medium
                        // subagent sessions by gating in-place prefix mutations (`strip_older_reasoning`,
                        // `MicroCompactor`, and observation masking) behind `soft_compact_threshold`.
                        if messages.len() > crate::constants::COMPACT_PRESERVE_RECENT_MESSAGES + 2
                            && estimate_prompt_tokens(&messages) > soft_compact_threshold
                        {
                            crate::context::auto_compact::AutoCompactor::strip_older_reasoning(
                                &mut messages,
                            );
                            let mc_metrics =
                                crate::context::budget::micro_compact::MicroCompactor::compact_messages(
                                    &mut messages,
                                    2,
                                );
                            est_subagent_tokens_saved = est_subagent_tokens_saved
                                .saturating_add(mc_metrics.tokens_saved_estimate);
                            let cutoff = messages
                                .len()
                                .saturating_sub(crate::constants::COMPACT_PRESERVE_RECENT_MESSAGES);
                            for old_msg in messages.iter_mut().take(cutoff) {
                                if old_msg.role == crate::agent::types::Role::Tool
                                    && old_msg.content.len()
                                        > crate::constants::MINIPUB_OBSERVATION_MASK_MIN_CHARS * 2
                                {
                                    old_msg.content =
                                        crate::context::compressor::ContextCompressor::mask_observation(
                                            &old_msg.content,
                                            crate::constants::COMPRESSOR_MASK_LINES,
                                        );
                                }
                            }
                        }
                        messages.push(
                            Message::tool_result(call_id, tool_name, pruned_output)
                                .with_images(tool_images),
                        );
                    }
                }
            }

            {
                let mut history_guard = self.conversation_history.write().await;
                *history_guard = messages;
            }

            let now = now_unix_secs();

            let isolate_worktree = {
                let info = self.info.read().await;
                info.isolate_worktree
            };
            let worktree_branch = if isolate_worktree {
                Some(format!("subagent/{}", id))
            } else {
                None
            };

            let was_cancelled = self.cancel_flag.load(Ordering::SeqCst) || {
                let info = self.info.read().await;
                matches!(info.state, SubagentState::Terminated)
            };
            let missing_final_report = final_summary.trim().is_empty();
            if missing_final_report && !last_preamble_text.trim().is_empty() {
                final_summary = format!(
                    "⚠️ Subagent reached its turn/token budget before emitting a final synthesis report.\n\nLast in-progress note: {}\n\nSTATUS: {}",
                    last_preamble_text.trim(),
                    if !role.is_mutating() || files_modified.is_empty() {
                        "BLOCKED"
                    } else {
                        "DONE_WITH_CONCERNS"
                    }
                );
            }
            if was_cancelled {
                success = false;
                if final_summary.trim().is_empty() {
                    final_summary =
                        "Subagent execution was canceled before completion.".to_string();
                }
            } else if missing_final_report && (!role.is_mutating() || files_modified.is_empty()) {
                // A read-only worker (e.g. Reviewer/Scout/Architect) or a mutating worker with
                // zero edits that exits without ever emitting a visible final report MUST fail
                // explicitly — never mask a failed synthesis as `success = true` using a Turn-1
                // preamble like "I'll start by reading...".
                success = false;
                if final_summary.trim().is_empty() {
                    final_summary = format!(
                        "⚠️ Subagent `{}` ({}) exited after {} turn(s) and {} tool step(s) without producing a visible final report (model returned only internal reasoning or empty output).\n\nSTATUS: BLOCKED",
                        id,
                        role.badge(),
                        turns_executed,
                        transcript.steps.len()
                    );
                }
            } else if role.is_mutating()
                && files_modified.is_empty()
                && (hit_zero_edit_abort || hit_budget_without_edits)
            {
                success = false;
            }

            transcript.total_tokens = tokens_used;
            transcript.turns_executed = turns_executed;
            transcript.finished_at_secs = Some(now);
            if !final_summary.trim().is_empty() {
                transcript.final_report =
                    Some(crate::agent::prompt::strip_thought_blocks(&final_summary));
            }
            crate::agent::subagent::transcript::get_global_transcript_store()
                .store(transcript.clone(), Some(&main_root));
            let status_str = if was_cancelled {
                "canceled"
            } else if success {
                "completed"
            } else {
                "failed"
            };

            if !was_cancelled && !final_summary.trim().is_empty() {
                crate::agent::subagent::relay::get_global_relay_store().record_subagent_result(
                    &main_root,
                    &id,
                    role.as_str(),
                    self.config.result_alias.as_deref(),
                    &final_summary,
                );
            }
            if !was_cancelled && !isolate_worktree && !files_modified.is_empty() {
                crate::agent::subagent::relay::get_global_relay_store()
                    .record_modified_files(&main_root, &files_modified);
            }

            let report = crate::agent::subagent::reducer::SubagentSynthesisReducer::reduce(
                crate::agent::subagent::reducer::SubagentSynthesisContext {
                    subagent_id: &id,
                    role: &role,
                    final_summary: &final_summary,
                    success,
                    status: status_str,
                    files_inspected: &files_inspected,
                    files_modified: &files_modified,
                    transcript: &transcript,
                    workspace_root: &self.workspace_root,
                    worktree_branch: worktree_branch.clone(),
                    result_alias: self.config.result_alias.clone(),
                    return_prompt: self.config.return_prompt.clone(),
                },
            )
            .await;
            let markdown_report = report.format_markdown();

            {
                let mut info = self.info.write().await;
                let already_terminated = matches!(info.state, SubagentState::Terminated);
                if was_cancelled || already_terminated {
                    success = false;
                    info.state = SubagentState::Terminated;
                    info.status_message = Some("Canceled by user".to_string());
                } else {
                    info.state = if success {
                        SubagentState::Completed
                    } else {
                        SubagentState::Failed(markdown_report.clone())
                    };
                    if success {
                        for todo in &mut info.todos {
                            todo.completed = true;
                        }
                    }
                    info.status_message = Some(if success {
                        "Completed".to_string()
                    } else {
                        "Failed".to_string()
                    });
                }
                info.finished_at_secs = Some(now);
                info.last_activity_secs = now;
                info.tokens_used = tokens_used;
                info.turns_executed = turns_executed;
                info.current_tool = None;
                info.report_status = report.report_status;
                info.final_summary = Some(markdown_report.clone());
            }

            // Auto-deposit synthesized report into shared scratchpad under canonical key
            // (`read_entry` resolves `subagent_<id>` and `minipub/<id>` aliases without duplicating strings in RAM)
            let scratchpad = crate::agent::subagent::get_global_scratchpad();
            let report_title = format!("MiniPub {} ({}) Report", id, role.badge());
            scratchpad.write_entry(
                &format!("subagent/{}", id),
                &report_title,
                &markdown_report,
                &id,
            );
            let _ = scratchpad.save_to_disk(&main_root);

            if !files_inspected.is_empty() || !files_modified.is_empty() {
                crate::context::governance::dox::DoxEngine::sync_and_harvest_rules(
                    &main_root,
                    &files_inspected,
                );
                crate::context::governance::dox::DoxEngine::sync_and_harvest_rules(
                    &main_root,
                    &files_modified,
                );
                if !files_modified.is_empty() {
                    let _ = crate::context::governance::dox::DoxEngine::refresh_child_dox_indexes(
                        &main_root,
                    );
                }
            }

            if !was_cancelled {
                append_session_wisdom_entry(
                    &main_root,
                    &id,
                    role,
                    &prompt,
                    &files_modified,
                    &files_inspected,
                    &final_summary,
                    success,
                );
                if tokens_used > 0 || !invoked_tools.is_empty() {
                    let econ_session_id =
                        crate::context::budget::economy::MiniEconomy::active_session_id()
                            .unwrap_or_else(|| format!("subagent:{}", id));
                    let worker_duration_ms = worker_started_at.elapsed().as_millis().max(1) as u64;
                    let worker_source = format!("subagent:{}", id);
                    crate::context::budget::economy::MiniEconomy::record_turn_complete(
                        &main_root,
                        &crate::context::budget::economy::TurnEconomyFinish {
                            session_id: &econ_session_id,
                            source: &worker_source,
                            turn_id: turns_executed.max(1),
                            provider: active_provider.name(),
                            model: &options.model,
                            total_tokens: tokens_used,
                            cached_tokens: last_cached_prompt_tokens,
                            duration_ms: worker_duration_ms,
                            // Do not advance global unused-tool pruning from narrow subagent role whitelists;
                            // still record `invoked_tools` so any tool used by subagents stays active.
                            exposed_tools: &[],
                            invoked_tools: &invoked_tools,
                            pruned_tools_count: pruned_subagent_tools.len(),
                            est_tokens_saved: est_subagent_tokens_saved,
                            loop_interventions: economy_loop_guard.interventions_emitted(),
                            command_tracker: &command_tracker,
                        },
                    );
                }
            }

            if !browser_was_running_at_start
                && !dev_registry.is_orchestrator_turn_active()
                && transcript
                    .steps
                    .iter()
                    .any(|s| s.tool_name.starts_with("browser_"))
                && crate::agent::subagent::try_get_global_subagent_pool()
                    .map(|p| p.active_worker_count() == 0)
                    .unwrap_or(true)
            {
                let _ = crate::tools::browser::BrowserManager::shutdown_live_engine_opt(true).await;
                let _ = crate::dev::registry::get_global_dev_registry()
                    .refresh_telemetry_cache()
                    .await;
            }

            tracing::info!(
                minipub_id = %id,
                turns = turns_executed,
                tokens = tokens_used,
                steps = transcript.steps.len(),
                success,
                "MiniPub subagent worker finished"
            );
            crate::agent::subagent::emit_subagent_event(
                crate::agent::types::AgentEvent::SubagentCompleted {
                    turn_id: turns_executed,
                    subagent_id: id.clone(),
                    role: role.badge().to_string(),
                    success,
                    summary: crate::utils::strings::truncate_ellipsis(
                        final_summary
                            .lines()
                            .next()
                            .unwrap_or(&final_summary)
                            .trim(),
                        160,
                    ),
                },
            );

            Ok(SubagentResult {
                id: id.clone(),
                task_id: id,
                role,
                success,
                final_summary: markdown_report,
                tokens_used,
                turns_executed,
                files_inspected,
                files_modified,
                worktree_branch,
            })
        })
    }
}

/// First-class alias for `SubagentWorker`
#[allow(dead_code)]
pub type MiniPubWorker = SubagentWorker;

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn get_cached_tool_schemas() -> &'static [crate::agent::provider::ToolSchema] {
    static CACHED_SCHEMAS: std::sync::OnceLock<Vec<crate::agent::provider::ToolSchema>> =
        std::sync::OnceLock::new();
    CACHED_SCHEMAS.get_or_init(crate::tools::ToolRegistry::get_tool_schemas)
}

fn estimate_prompt_tokens(messages: &[Message]) -> usize {
    messages
        .iter()
        .map(|m| crate::context::compressor::ContextCompressor::count_tokens_fast(&m.content))
        .sum()
}

/// Evaluates whether a subagent worker is making verified forward progress (and not stuck in
/// a repetitive failing tool loop) so it can be granted an elastic turn/token extension.
fn is_making_forward_progress(
    steps: &[crate::agent::subagent::transcript::SubagentStepRecord],
) -> bool {
    if steps.is_empty() {
        return false;
    }

    let tail_len = steps.len().min(3);
    let recent = &steps[steps.len() - tail_len..];

    // 1. If the last 3 tool executions all failed, do not extend (likely blocked/looping)
    if recent.len() >= 3 && recent.iter().all(|s| !s.success) {
        return false;
    }

    // 2. If the last 3 tool executions called the exact same tool with identical arguments, it's a loop
    if recent.len() >= 3 {
        let first_tool = &recent[0].tool_name;
        let first_args = &recent[0].arguments;
        if recent
            .iter()
            .skip(1)
            .all(|s| &s.tool_name == first_tool && &s.arguments == first_args)
        {
            return false;
        }
    }

    // 3. Detect multi-step re-read / revisit spin loops (e.g. reading the same files over and over):
    // If >= 4 of the last 6 steps repeat exact `(tool_name, arguments)` already executed earlier,
    // the worker is cycling instead of making net new progress.
    if steps.len() >= 6 {
        let split = steps.len() - 6;
        let prior = &steps[..split];
        let recent6 = &steps[split..];
        let repeated_count = recent6
            .iter()
            .filter(|s| {
                !crate::context::budget::micro_compact::is_mutation_tool(&s.tool_name)
                    && prior
                        .iter()
                        .any(|p| p.tool_name == s.tool_name && p.arguments == s.arguments)
            })
            .count();
        if repeated_count >= 4 {
            return false;
        }
    }

    // 4. Require at least one successful step in the recent window
    recent.iter().any(|s| s.success)
}

/// Classifies a recent subagent step for zero-edit spin analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZeroEditStepKind {
    /// Reading workspace source/spec/data files (productive research prior to first edit).
    WorkspaceRead,
    /// Exploratory shell command, failed tool call, or dependency-tree digging (`node_modules`/`target/`).
    ShellOrFailure,
    /// Other read-only inspection (search, list, git status, etc.).
    OtherInspection,
}

fn classify_zero_edit_step(
    step: &crate::agent::subagent::transcript::SubagentStepRecord,
) -> ZeroEditStepKind {
    match (step.success, step.tool_name.as_str()) {
        (false, _) | (_, "exec_cmd" | "bash" | "shell") => ZeroEditStepKind::ShellOrFailure,
        (true, "read_file" | "batch_read") => {
            let is_dep_dig = step
                .arguments
                .get("path")
                .and_then(|v| v.as_str())
                .is_some_and(|p| p.contains("node_modules") || p.contains("target/"));
            match is_dep_dig {
                true => ZeroEditStepKind::ShellOrFailure,
                false => ZeroEditStepKind::WorkspaceRead,
            }
        }
        _ => ZeroEditStepKind::OtherInspection,
    }
}

/// Decides whether a mutating worker with zero file edits should be stopped for spinning.
///
/// Algorithmic invariants:
/// 1. Always honors a 3-turn grace window after the zero-edit nudge (`turns_executed < nudge + 3`)
///    so the worker has room to finish reading workspace specs and emit its first edit.
/// 2. At the early spin threshold (`2/3` of budget, clamped `10..=13`), inspects the last 4 steps
///    against prior steps and aborts only when spinning (`>= 2` shell/failed/dependency-digging
///    steps, or zero novel workspace file reads).
/// 3. Enforces a hard upper safety ceiling (`3/4` of budget, clamped `13..=16`) so a mutating
///    worker never burns its entire budget without touching a file.
fn should_abort_zero_edit_spin(
    turns_executed: usize,
    live_max_turns: usize,
    nudge_turn_sent: Option<usize>,
    steps: &[crate::agent::subagent::transcript::SubagentStepRecord],
) -> bool {
    let Some(nudge_turn) = nudge_turn_sent else {
        return false;
    };
    if live_max_turns < 10 || turns_executed < nudge_turn.saturating_add(3) {
        return false;
    }

    let hard_cap = ((live_max_turns * 3) / 4).clamp(13, 16);
    if turns_executed >= hard_cap {
        return true;
    }

    let early_spin_turn = ((live_max_turns * 2) / 3).clamp(10, 13);
    if turns_executed < early_spin_turn {
        return false;
    }

    let recent_len = steps.len().min(4);
    let split = steps.len().saturating_sub(recent_len);
    let prior = &steps[..split];
    let recent = &steps[split..];

    let mut shell_or_failed = 0usize;
    let mut novel_workspace_reads = std::collections::HashSet::new();

    for step in recent {
        match classify_zero_edit_step(step) {
            ZeroEditStepKind::ShellOrFailure => shell_or_failed += 1,
            ZeroEditStepKind::WorkspaceRead => {
                let seen_earlier = prior
                    .iter()
                    .any(|p| p.tool_name == step.tool_name && p.arguments == step.arguments);
                if !seen_earlier {
                    novel_workspace_reads.insert(step.arguments.to_string());
                }
            }
            ZeroEditStepKind::OtherInspection => {}
        }
    }

    shell_or_failed >= 2 || novel_workspace_reads.is_empty()
}

/// Scans a `Vision` MiniPub's initial prompt for existing image file paths (`.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`)
/// in the workspace and attaches them as `ImageAttachment`s so the Vision LLM can inspect them immediately.
fn extract_prompt_image_attachments(
    workspace_root: &std::path::Path,
    prompt: &str,
) -> Vec<crate::agent::types::ImageAttachment> {
    let mut attachments = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw_token in prompt.split_whitespace() {
        let token = raw_token.trim_matches(|c: char| {
            matches!(
                c,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';' | ':'
            )
        });
        if token.is_empty() {
            continue;
        }
        let lower = token.to_ascii_lowercase();
        if !(lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".webp")
            || lower.ends_with(".gif"))
        {
            continue;
        }
        let candidate = {
            let p = std::path::Path::new(token);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                workspace_root.join(p)
            }
        };
        if let Ok(canon) = candidate.canonicalize() {
            if seen.insert(canon.clone()) {
                if let Some(att) = crate::agent::types::ImageAttachment::from_path(&canon) {
                    attachments.push(att);
                }
            }
        }
    }
    attachments
}

/// Parses a saved screenshot path from `browser_screenshot` output when no explicit `path` arg was supplied
/// (e.g. `"Screenshot saved to '/abs/path/.minicode/screenshots/screenshot_20261120_121700.png' (148704 bytes)"`).
fn extract_screenshot_path_from_output(output: &str) -> Option<&str> {
    let prefix = "Screenshot saved to '";
    let start = output.find(prefix)? + prefix.len();
    let rest = &output[start..];
    let end = rest.find('\'')?;
    let path = rest[..end].trim();
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

/// Computes the completion token ceiling for a tool-free synthesis turn.
///
/// Reasoning models (e.g. MiniMax-M3.1-Flash, DeepSeek-R1) bill `<think>` tokens against
/// `max_tokens` and may strip `reasoning_effort` / `thinking_budget` on the wire. Giving
/// synthesis turns at least 16K tokens (24K on retry) prevents truncation mid-`<think>` that
/// would otherwise strip the entire output to empty text.
pub(crate) fn synthesis_max_tokens(base_max_tokens: usize, synthesis_nudges: usize) -> usize {
    if synthesis_nudges >= 1 {
        base_max_tokens.max(24_576)
    } else {
        base_max_tokens.max(16_384)
    }
}

/// Returns `true` when `text` opens a reasoning tag (`<think>`, `<thought>`, etc.) that is
/// never closed — indicating the model hit `max_tokens` mid-thought before writing visible text.
pub(crate) fn has_unclosed_thought_block(text: &str) -> bool {
    const PAIRS: &[(&str, &str)] = &[
        ("<think>", "</think>"),
        ("<thought>", "</thought>"),
        ("<thinking>", "</thinking>"),
        ("<reasoning>", "</reasoning>"),
        ("<antThinking>", "</antThinking>"),
        ("<Think>", "</Think>"),
        ("<Thought>", "</Thought>"),
        ("<Thinking>", "</Thinking>"),
        ("<THINK>", "</THINK>"),
    ];
    PAIRS.iter().any(|(open, close)| {
        text.rfind(open)
            .is_some_and(|open_pos| text[open_pos + open.len()..].find(close).is_none())
    })
}

/// Detects degenerate reasoning loops inside `<thought>` / `<think>` streams using a sliding-window
/// word 4-gram novelty ratio over the recent tail. Genuine deep multi-file code review reasoning
/// maintains high n-gram novelty (>0.50), whereas a stuck thought loop repeats clauses verbatim
/// (novelty < 0.35 over >= 120 4-grams).
fn detect_thought_repetition_loop(text: &str) -> bool {
    const WINDOW_BYTES: usize = 8_192;
    const MIN_SHINGLES: usize = 120;
    let start = text.floor_char_boundary(text.len().saturating_sub(WINDOW_BYTES));
    let tail = &text[start..];
    let words: Vec<String> = tail
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_ascii_lowercase())
        .collect();
    if words.len() < MIN_SHINGLES + 3 {
        return false;
    }
    let total_shingles = words.len() - 3;
    let mut unique = std::collections::HashSet::with_capacity(total_shingles.min(2048));
    for w in words.windows(4) {
        unique.insert((&w[0], &w[1], &w[2], &w[3]));
    }
    // Unique ratio < 35% (i.e. > 65% duplicate 4-word phrases in the last ~1,200 words)
    unique.len().saturating_mul(100) < total_shingles.saturating_mul(35)
}

/// Extracts `ImageAttachment`s when the orchestrator or a MiniPub worker invokes `read_file`,
/// `browser_screenshot`, `browser_batch` (screenshot steps), or `batch_read` on an image asset.
pub(crate) fn extract_tool_image_attachments(
    workspace_root: &std::path::Path,
    tool_name: &str,
    args: &serde_json::Value,
    tool_output: Option<&str>,
) -> Vec<crate::agent::types::ImageAttachment> {
    match tool_name {
        "read_file" => {
            if let Some(rel_path) = args
                .get("path")
                .or_else(|| args.get("file_path"))
                .and_then(|v| v.as_str())
            {
                let p = std::path::Path::new(rel_path);
                let full_path = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    workspace_root.join(p)
                };
                if let Some(att) = crate::agent::types::ImageAttachment::from_path(&full_path) {
                    return vec![att];
                }
            }
            Vec::new()
        }
        "browser_screenshot" => {
            let rel_path = args
                .get("path")
                .or_else(|| args.get("file_path"))
                .and_then(|v| v.as_str())
                .or_else(|| tool_output.and_then(extract_screenshot_path_from_output));
            if rel_path.is_some() {
                let resolved = crate::tools::browser::BrowserController::resolve_screenshot_path(
                    workspace_root,
                    rel_path,
                );
                if let Some(att) = crate::agent::types::ImageAttachment::from_path(&resolved) {
                    return vec![att];
                }
            }
            Vec::new()
        }
        "browser_interact" => {
            let is_vdiff = args
                .get("action")
                .and_then(|v| v.as_str())
                .is_some_and(|a| {
                    matches!(
                        a.to_ascii_lowercase().as_str(),
                        "visual_diff" | "diff_screenshot" | "diff_url"
                    )
                });
            let save_only = args
                .get("save_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if is_vdiff && !save_only {
                let safe_base: String = args
                    .get("baseline")
                    .and_then(|v| v.as_str())
                    .unwrap_or("default")
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .take(32)
                    .collect();
                let rel_name = format!(
                    "diff_{}.png",
                    if safe_base.is_empty() {
                        "default"
                    } else {
                        &safe_base
                    }
                );
                let resolved = crate::tools::browser::BrowserController::resolve_screenshot_path(
                    workspace_root,
                    Some(&rel_name),
                );
                if let Some(att) = crate::agent::types::ImageAttachment::from_path(&resolved) {
                    return vec![att];
                }
            }
            Vec::new()
        }
        "browser_batch" => {
            let mut out = Vec::new();
            if let Some(actions) = args.get("actions").and_then(|v| v.as_array()) {
                for step in actions {
                    let is_screenshot = step
                        .get("action")
                        .or_else(|| step.get("type"))
                        .or_else(|| step.get("step"))
                        .and_then(|v| v.as_str())
                        .is_some_and(|a| a.eq_ignore_ascii_case("screenshot"));
                    if is_screenshot {
                        let rel_path = step
                            .get("path")
                            .or_else(|| step.get("file_path"))
                            .and_then(|v| v.as_str());
                        if rel_path.is_some() {
                            let resolved =
                                crate::tools::browser::BrowserController::resolve_screenshot_path(
                                    workspace_root,
                                    rel_path,
                                );
                            if let Some(att) =
                                crate::agent::types::ImageAttachment::from_path(&resolved)
                            {
                                out.push(att);
                                if out.len() >= 4 {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            out
        }
        "batch_read" => {
            let mut out = Vec::new();
            if let Some(paths) = args.get("paths").and_then(|v| v.as_array()) {
                for val in paths.iter().take(6) {
                    if let Some(rel_path) = val.as_str() {
                        let p = std::path::Path::new(rel_path);
                        let full_path = if p.is_absolute() {
                            p.to_path_buf()
                        } else {
                            workspace_root.join(p)
                        };
                        if let Some(att) =
                            crate::agent::types::ImageAttachment::from_path(&full_path)
                        {
                            out.push(att);
                        }
                    }
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// Checks off assigned `MiniPub` todo items when the worker explicitly marks `[x]` / `✔`
/// in its output or touches a file matching the todo description by path or stem tokens.
fn sync_todos_from_activity(
    todos: &mut [super::types::MiniPubTodoItem],
    text: &str,
    files_modified: &[String],
    files_inspected: &[String],
    is_mutating_role: bool,
) {
    if todos.is_empty() {
        return;
    }
    let lower_text = text.to_lowercase();
    let candidate_files: &[String] = if !files_modified.is_empty() || is_mutating_role {
        files_modified
    } else {
        files_inspected
    };

    for todo in todos.iter_mut() {
        if todo.completed {
            continue;
        }
        let id_checked = lower_text.contains(&format!("[x] {}.", todo.id))
            || lower_text.contains(&format!("[x] #{}", todo.id))
            || lower_text.contains(&format!("✔ {}.", todo.id));
        if id_checked {
            todo.completed = true;
            continue;
        }

        let task_lower = todo.task.to_lowercase();
        let task_words: std::collections::HashSet<&str> = task_lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| w.len() >= 3)
            .collect();

        if !task_words.is_empty() {
            for line in lower_text.lines() {
                if line.contains("[x]") || line.contains('✔') {
                    if line.contains(&task_lower) {
                        todo.completed = true;
                        break;
                    }
                    let line_words: std::collections::HashSet<&str> = line
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .filter(|w| w.len() >= 3)
                        .collect();
                    let matched = task_words
                        .iter()
                        .filter(|w| line_words.contains(*w))
                        .count();
                    if matched * 2 >= task_words.len() {
                        todo.completed = true;
                        break;
                    }
                }
            }
        }
        if todo.completed {
            continue;
        }

        for file_path in candidate_files {
            let clean_path = file_path.trim_start_matches("./");
            if clean_path.is_empty() {
                continue;
            }
            if todo.task.contains(clean_path) || task_lower.contains(&clean_path.to_lowercase()) {
                todo.completed = true;
                break;
            }
            if let Some(stem) = std::path::Path::new(clean_path)
                .file_stem()
                .and_then(|s| s.to_str())
            {
                let stem_tokens =
                    crate::context::memory::working_memory::WorkingMemory::split_identifier_stem_tokens(stem);
                if stem_tokens.is_empty() {
                    continue;
                }
                let matched = stem_tokens
                    .iter()
                    .filter(|t| task_words.contains(t.as_str()))
                    .count();
                if matched * 2 >= stem_tokens.len() && (matched >= 2 || stem_tokens[0].len() >= 4) {
                    todo.completed = true;
                    break;
                }
            }
        }
    }
}

/// Appends a distilled learning entry from a finished `MiniPub` worker into
/// `.minicode/notepads/session_wisdom.md` so subsequent `MiniPub` workers inherit
/// discovered conventions, modified file boundaries, and gotchas.
#[allow(clippy::too_many_arguments)]
fn append_session_wisdom_entry(
    workspace_root: &std::path::Path,
    minipub_id: &str,
    role: super::types::SubagentRole,
    prompt: &str,
    files_modified: &[String],
    files_inspected: &[String],
    final_summary: &str,
    success: bool,
) {
    let wisdom_path = workspace_root
        .join(crate::constants::WORKSPACE_DIR_NAME)
        .join(crate::constants::SESSION_WISDOM_FILE);
    if let Some(parent) = wisdom_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let task_brief = crate::utils::strings::truncate_ellipsis(
        prompt.lines().next().unwrap_or(prompt).trim(),
        120,
    );
    let summary_brief = crate::utils::strings::truncate_ellipsis(final_summary.trim(), 360);
    let mod_str = if files_modified.is_empty() {
        "none (read-only)".to_string()
    } else {
        files_modified
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };
    let inspected_str = if files_inspected.is_empty() {
        "none".to_string()
    } else {
        files_inspected
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };

    let extracted_tags = extract_structured_wisdom_tags(final_summary);
    let extra_wisdom = if extracted_tags.is_empty() {
        String::new()
    } else {
        format!("- **Extracted Wisdom**: {}\n", extracted_tags.join(" | "))
    };

    let report_status =
        super::types::WorkerReportStatus::parse_from_summary(final_summary, success);
    let entry = format!(
        "#### MiniPub `{}` ({}) — {} [{}]\n- **Task**: {}\n- **Modified**: `{}` | **Inspected**: `{}`\n- **Key Takeaway**: {}\n{}",
        minipub_id,
        role.badge(),
        if success { "Verified" } else { "Failed/Gotcha" },
        report_status.as_str(),
        task_brief,
        mod_str,
        inspected_str,
        summary_brief.replace('\n', " "),
        extra_wisdom
    );

    let mut existing = std::fs::read_to_string(&wisdom_path).unwrap_or_else(|_| {
        "# MiniPub Session Wisdom Notepad\n\n> Automatically accumulated across MiniPub subagent runs in this workspace.\n\n".to_string()
    });

    existing.push('\n');
    existing.push_str(&entry);

    // Keep notepad bounded (~6,000 bytes max) without ever slicing mid-word or mid-entry
    if existing.len() > 6_000 {
        let raw_cut = existing.floor_char_boundary(existing.len().saturating_sub(4_800));
        let tail = &existing[raw_cut..];
        let snapped_offset = tail
            .find("\n#### ")
            .map(|i| i + 1)
            .or_else(|| tail.find('\n').map(|i| i + 1))
            .unwrap_or(0);
        let keep_from = raw_cut + snapped_offset;
        existing = format!(
            "# MiniPub Session Wisdom Notepad (Recent Entries)\n\n{}",
            existing[keep_from..].trim_start_matches('\n')
        );
    }

    let _ = std::fs::write(&wisdom_path, existing);
}

/// Extracts structured `<learning>...</learning>`, `<decision>...</decision>`,
/// `<issue>...</issue>`, `<problem>...</problem>` tags from subagent completion output.
fn extract_structured_wisdom_tags(response: &str) -> Vec<String> {
    let mut items = Vec::new();
    let lower = response.to_ascii_lowercase();
    for (tag, label) in [
        ("learning", "Learning"),
        ("decision", "Decision"),
        ("issue", "Issue"),
        ("problem", "Problem"),
    ] {
        let open = format!("<{}>", tag);
        let close = format!("</{}>", tag);
        let mut search_from = 0;
        while let Some(start_rel) = lower[search_from..].find(&open) {
            let content_start = search_from + start_rel + open.len();
            if let Some(end_rel) = lower[content_start..].find(&close) {
                let content_end = content_start + end_rel;
                let snippet = response[content_start..content_end]
                    .trim()
                    .replace('\n', " ");
                if !snippet.is_empty() {
                    items.push(format!(
                        "[{}] {}",
                        label,
                        crate::utils::strings::truncate_ellipsis(&snippet, 140)
                    ));
                }
                search_from = content_end + close.len();
            } else {
                break;
            }
            if items.len() >= 4 {
                return items;
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::subagent::types::{SubagentConfig, SubagentRole};

    #[test]
    fn test_minipub_semantic_category_routing_and_directives() {
        assert_eq!(
            SubagentRole::from_str_loose("ultrabrain"),
            SubagentRole::Architect
        );
        assert_eq!(
            SubagentRole::from_str_loose("visual-engineering"),
            SubagentRole::Frontend
        );
        assert_eq!(SubagentRole::from_str_loose("explore"), SubagentRole::Scout);
        assert_eq!(
            SubagentRole::from_str_loose("security-audit"),
            SubagentRole::Security
        );
        assert_eq!(
            SubagentRole::from_str_loose("test-verification"),
            SubagentRole::Tester
        );

        let quick_cfg =
            SubagentConfig::for_role(SubagentRole::Coder).with_category(Some("quick".to_string()));
        assert_eq!(quick_cfg.max_turns, 8);
        assert_eq!(quick_cfg.token_budget, 24_000);
        assert!(quick_cfg
            .category_directive()
            .expect("directive")
            .contains("Fast Surgical Execution"));

        let ultra_cfg = SubagentConfig::for_role(SubagentRole::Planner)
            .with_category(Some("ultrabrain".to_string()))
            .with_load_skills(vec!["rust-pro".to_string()]);
        assert!(ultra_cfg.max_turns >= 18);
        assert!(ultra_cfg.token_budget >= 56_000);
        assert_eq!(ultra_cfg.load_skills, vec!["rust-pro".to_string()]);
        assert!(ultra_cfg
            .category_directive()
            .expect("directive")
            .contains("Deep Reasoning"));
    }

    #[test]
    fn test_minipub_session_wisdom_and_canonical_rules_injection() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join(".minicode")).expect("mkdir .minicode");
        std::fs::write(
            dir.path().join(".minicode/minicode.md"),
            "# Canonical Rules\n- Use `nice -n 19 cargo check -j 1`\n",
        )
        .expect("write minicode.md");

        append_session_wisdom_entry(
            dir.path(),
            "mp_1",
            SubagentRole::Scout,
            "Investigate DoxEngine rule harvesting",
            &[],
            &["src/context/governance/dox.rs".to_string()],
            "DoxEngine harvests foreign rules into .minicode/minicode.md cleanly. <learning>Use .minicode/minicode.md as canonical rules</learning>",
            true,
        );

        let wisdom_block =
            SubagentWorker::resolve_minipub_wisdom_block_for_workspace(dir.path(), &[]);
        assert!(wisdom_block.contains("<minipub_accumulated_wisdom>"));
        assert!(wisdom_block.contains("nice -n 19 cargo check -j 1"));
        assert!(wisdom_block.contains("DoxEngine harvests foreign rules"));
        assert!(wisdom_block.contains("[Learning] Use .minicode/minicode.md as canonical rules"));
    }

    #[tokio::test]
    async fn test_subagent_worker_relay_and_until_loop() {
        let dir = tempfile::tempdir().expect("tempdir");
        let relay = crate::agent::subagent::relay::get_global_relay_store();

        // 1. Sync parent messages for $TURN[...]
        relay.sync_parent_messages(
            dir.path(),
            &[crate::agent::types::Message::user(
                "Ensure the auth token validator handles expired JWTs.".to_string(),
            )],
        );

        // 2. Run Scout worker with `as = "jwt_scout"`
        let scout_provider = Arc::new(crate::agent::mock_provider::MockProvider::new(
            "mock",
            "mock-model",
        ));
        scout_provider.push_response(
            &["Discovered `validate_jwt` in `src/auth.rs` line 42."],
            vec![],
        );
        let mut scout_cfg = SubagentConfig::for_role(SubagentRole::Scout)
            .with_result_alias(Some("jwt_scout".to_string()));
        scout_cfg.use_orchestrator_model = true;
        let scout_worker = SubagentWorker::new(
            "scout-1".to_string(),
            "Inspect JWT validation in $TURN[1]".to_string(),
            scout_cfg,
            dir.path(),
        );
        let scout_res = scout_worker.run(scout_provider.clone()).await.expect("run");
        assert!(scout_res.success);
        assert!(scout_res.final_summary.contains("$RESULT[jwt_scout]"));
        assert!(scout_res
            .final_summary
            .contains("<orchestrator_return_directive>"));

        // Verify $TURN[1] was interpolated in the request sent to Scout
        let scout_reqs = scout_provider.get_received_requests();
        assert!(scout_reqs[0][0]
            .content
            .contains("Ensure the auth token validator handles expired JWTs."));

        // 3. Run Coder worker referencing `$RESULT[jwt_scout]` and `until="all unit tests pass"`
        let coder_provider = Arc::new(crate::agent::mock_provider::MockProvider::new(
            "mock",
            "mock-model",
        ));
        // Turn 1: Coder finishes initial pass without `<subtask loop="break"/>` -> triggers conditional evaluation prompt
        coder_provider.push_response(
            &["Implemented expiry check in `src/auth.rs`, now ready to verify."],
            vec![],
        );
        // Turn 2: Coder verifies condition and emits `<subtask loop="break"/>`
        coder_provider.push_response(
            &["All unit tests verified and passing.\n<subtask loop=\"break\"/>"],
            vec![],
        );

        let mut coder_cfg = SubagentConfig::for_role(SubagentRole::Coder)
            .with_until_loop(Some("all unit tests pass".to_string()), Some(3))
            .with_return_prompt(Some("Verify src/auth.rs diff before merging.".to_string()));
        coder_cfg.use_orchestrator_model = true;
        let coder_worker = SubagentWorker::new(
            "coder-1".to_string(),
            "Fix bug using findings:\n$RESULT[jwt_scout]".to_string(),
            coder_cfg,
            dir.path(),
        );
        let coder_res = coder_worker.run(coder_provider.clone()).await.expect("run");
        assert!(coder_res.success);
        assert_eq!(coder_res.turns_executed, 2);
        assert!(coder_res
            .final_summary
            .contains("All unit tests verified and passing."));
        assert!(!coder_res.final_summary.contains("<subtask loop="));
        assert!(coder_res
            .final_summary
            .contains("Verify src/auth.rs diff before merging."));

        // Verify $RESULT[jwt_scout] was expanded in Coder's first turn
        let coder_reqs = coder_provider.get_received_requests();
        assert_eq!(coder_reqs.len(), 2);
        assert!(coder_reqs[0][0]
            .content
            .contains("Discovered `validate_jwt` in `src/auth.rs` line 42."));
    }

    static LIVE_RUNTIME_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test]
    async fn test_subagent_live_orchestrator_runtime_and_events() {
        let _guard = LIVE_RUNTIME_TEST_LOCK.lock().await;
        let dir = tempfile::tempdir().expect("tempdir");
        let mock_provider = Arc::new(crate::agent::mock_provider::MockProvider::new(
            "mock",
            "mock-default",
        ));
        mock_provider.push_response(&["Scout inspection completed cleanly."], vec![]);

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        crate::agent::subagent::sync_live_orchestrator_runtime(
            dir.path(),
            mock_provider.clone(),
            "live-orchestrator-model-v2",
            Some(tx),
        );

        assert_eq!(
            crate::agent::subagent::get_live_orchestrator_model_for_provider("mock").as_deref(),
            Some("live-orchestrator-model-v2")
        );

        let worker = SubagentWorker::new(
            "scout-live-1".to_string(),
            "Inspect live runtime".to_string(),
            SubagentConfig::for_role(SubagentRole::Scout),
            dir.path(),
        );
        let res = worker.run(mock_provider).await.expect("run");
        assert!(res.success);

        let mut saw_spawned = false;
        let mut saw_completed = false;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                crate::agent::types::AgentEvent::SubagentProgress {
                    subagent_id,
                    status,
                    ..
                } if subagent_id == "scout-live-1" && status == "spawned" => {
                    saw_spawned = true;
                }
                crate::agent::types::AgentEvent::SubagentCompleted {
                    subagent_id,
                    success,
                    ..
                } if subagent_id == "scout-live-1" && success => {
                    saw_completed = true;
                }
                _ => {}
            }
        }
        assert!(saw_spawned, "Expected SubagentProgress(spawned) event");
        assert!(saw_completed, "Expected SubagentCompleted event");
    }

    #[tokio::test]
    async fn test_subagent_blocks_mandatory_approval_and_creates_shared_backup() {
        let _guard = LIVE_RUNTIME_TEST_LOCK.lock().await;
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("hello.txt"), "before\n").expect("write hello.txt");

        let mock_provider = Arc::new(crate::agent::mock_provider::MockProvider::new(
            "mock",
            "mock-default",
        ));
        mock_provider.push_response(
            &[],
            vec![ToolCall {
                id: "call_push".to_string(),
                name: "exec_cmd".to_string(),
                arguments: serde_json::json!({"command": "git push origin main"}),
            }],
        );
        mock_provider.push_response(
            &[],
            vec![ToolCall {
                id: "call_write".to_string(),
                name: "write_file".to_string(),
                arguments: serde_json::json!({"path": "hello.txt", "content": "after\n"}),
            }],
        );
        mock_provider.push_response(&["Status: DONE\nUpdated hello.txt locally."], vec![]);

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        crate::agent::subagent::sync_live_orchestrator_runtime(
            dir.path(),
            mock_provider.clone(),
            "mock-default",
            Some(tx),
        );

        let mut cfg = SubagentConfig::for_role(SubagentRole::Coder);
        cfg.use_orchestrator_model = true;
        let worker = SubagentWorker::new(
            "coder-shared-1".to_string(),
            "Update hello.txt".to_string(),
            cfg,
            dir.path(),
        );
        let res = worker.run(mock_provider.clone()).await.expect("run");
        assert!(res.success);

        let mut saw_approval_req = false;
        while let Ok(ev) = rx.try_recv() {
            if let crate::agent::types::AgentEvent::ApprovalRequest { tool_id, tool, .. } = ev {
                if tool_id == "coder-shared-1:call_push" && tool == "exec_cmd" {
                    saw_approval_req = true;
                }
            }
        }
        assert!(
            saw_approval_req,
            "Subagent attempting git push must emit ApprovalRequest"
        );

        let backup_mgr = crate::session::backup::BackupManager::new(dir.path());
        assert!(
            backup_mgr.latest_turn_id().is_some(),
            "Shared-mode subagent file write must create a BackupManager checkpoint"
        );
    }

    #[test]
    fn test_session_wisdom_truncation_preserves_entry_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..25 {
            append_session_wisdom_entry(
                dir.path(),
                &format!("frontend-{i:02}"),
                SubagentRole::Frontend,
                "Update responsive table layout and verify zero horizontal overflow at 390px.",
                &[format!("src/components/Section{i}.tsx")],
                &["src/index.css".to_string()],
                "STATUS: DONE\nReplaced forced min-width table with responsive stacked cards.\n<learning>Use a single semantic table DOM tree with responsive CSS instead of duplicating markup.</learning>",
                true,
            );
        }

        let wisdom_path = dir
            .path()
            .join(crate::constants::WORKSPACE_DIR_NAME)
            .join(crate::constants::SESSION_WISDOM_FILE);
        let content = std::fs::read_to_string(&wisdom_path).unwrap();
        assert!(content.len() <= 6_000, "Wisdom notepad should stay bounded");
        let after_header = content
            .strip_prefix("# MiniPub Session Wisdom Notepad (Recent Entries)\n\n")
            .expect("expected truncated header");
        assert!(
            after_header.starts_with("#### MiniPub `"),
            "Truncated notepad must start cleanly on an entry boundary, not mid-word: {:?}",
            &after_header[..after_header.len().min(80)]
        );
    }

    #[test]
    fn test_minitest91_detect_thought_repetition_loop_distinguishes_deep_review_from_stuck_cycle() {
        // High-novelty deep multi-file code review thinking must NOT be aborted as a loop
        let mut genuine = String::new();
        for i in 0..80 {
            genuine.push_str(&format!(
                "Inspecting module_{i}.tsx line {} for accessibility landmarks, keyboard tab order, contrast ratio {} against surface token {}, and verifying handler_{i} cleans up timer_{i}.\n",
                i * 17 + 3,
                45 + (i % 40),
                i * 7 + 11
            ));
        }
        assert!(
            !detect_thought_repetition_loop(&genuine),
            "Genuine multi-file review reasoning must not trigger thought repetition abort"
        );

        // Degenerate repeating monologue MUST be detected and aborted
        let stuck = "Let me double check index.tsx again to make sure nothing was missed before writing the final summary report. ".repeat(40);
        assert!(
            detect_thought_repetition_loop(&stuck),
            "Repeating degenerate thought loop must be detected"
        );
    }

    #[test]
    fn test_is_making_forward_progress_rejects_reread_spin_loop() {
        use crate::agent::subagent::transcript::SubagentStepRecord;
        let mk_read = |step: usize, path: &str, start: usize| SubagentStepRecord {
            step_index: step,
            turn: step,
            tool_name: "read_file".to_string(),
            arguments: serde_json::json!({ "path": path, "start_line": start }),
            output_snippet: "ok".to_string(),
            output_full: "ok".to_string(),
            success: true,
            duration_ms: 1,
            timestamp_secs: 0,
        };

        // Distinct initial reads make genuine progress
        let fresh = vec![
            mk_read(1, "index.html", 1),
            mk_read(2, "style.css", 1),
            mk_read(3, "app.js", 1),
            mk_read(4, "app.js", 200),
            mk_read(5, "app.js", 400),
            mk_read(6, "README.md", 1),
        ];
        assert!(is_making_forward_progress(&fresh));

        // Cycling back through the exact same files/lines over and over is NOT forward progress
        let mut looping = fresh;
        looping.push(mk_read(7, "index.html", 1));
        looping.push(mk_read(8, "style.css", 1));
        looping.push(mk_read(9, "app.js", 1));
        looping.push(mk_read(10, "app.js", 200));
        looping.push(mk_read(11, "app.js", 400));
        looping.push(mk_read(12, "README.md", 1));
        assert!(
            !is_making_forward_progress(&looping),
            "Repeated identical read_file cycle must NOT be granted elastic turn extensions"
        );
    }

    #[test]
    fn test_explicit_max_turns_cap_is_preserved_by_worker_new() {
        let dir = tempfile::tempdir().unwrap();
        let long_prompt = "Review workspace changes:\n".repeat(250);
        let cfg = SubagentConfig::for_role(SubagentRole::Reviewer).with_explicit_max_turns(Some(8));
        let worker =
            SubagentWorker::new("reviewer-cap-1".to_string(), long_prompt, cfg, dir.path());
        assert_eq!(
            worker.config.max_turns, 8,
            "Explicit max_turns cap must not be inflated by dynamic scope scaling"
        );
        assert!(worker.config.explicit_max_turns);
    }

    #[test]
    fn test_extract_tool_image_attachments_auto_generated_browser_screenshot() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path().join(".minicode/screenshots");
        std::fs::create_dir_all(&shots).unwrap();
        let shot_path = shots.join("screenshot_20261120_121700.png");
        // Minimal valid 1x1 PNG bytes
        let png_bytes: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE,
        ];
        std::fs::write(&shot_path, png_bytes).unwrap();

        let output = format!(
            "Screenshot saved to '{}' ({} bytes)\n💡 Note: Screenshot is ALREADY attached",
            shot_path.display(),
            png_bytes.len()
        );
        let atts = extract_tool_image_attachments(
            dir.path(),
            "browser_screenshot",
            &serde_json::json!({ "annotate": true, "mode": "headless" }),
            Some(&output),
        );
        assert_eq!(
            atts.len(),
            1,
            "Auto-generated browser_screenshot without explicit path arg must still attach image"
        );
        assert_eq!(atts[0].media_type, "image/png");
    }

    #[tokio::test]
    async fn test_subagent_worker_minieconomy_micro_skills_and_ledger() {
        use crate::context::budget::economy::{MiniEconomy, TurnCommandTracker, TurnEconomyFinish};

        let dir = tempfile::tempdir().expect("tempdir");
        let ws = dir.path();

        // 1. Seed a corroborated micro-skill across 2 prior sessions
        let mut t1 = TurnCommandTracker::new();
        t1.observe_exec_cmd("pytest", false, "sh: pytest: command not found");
        t1.observe_exec_cmd("python3 -m pytest", true, "3 passed");
        MiniEconomy::record_turn_complete(
            ws,
            &TurnEconomyFinish {
                session_id: "prior-s1",
                source: "orchestrator",
                turn_id: 1,
                provider: "mock",
                model: "mock-model",
                total_tokens: 1_000,
                cached_tokens: 0,
                duration_ms: 100,
                exposed_tools: &[],
                invoked_tools: &[],
                pruned_tools_count: 0,
                est_tokens_saved: 0,
                loop_interventions: 0,
                command_tracker: &t1,
            },
        );
        let mut t2 = TurnCommandTracker::new();
        t2.observe_exec_cmd("python3 -m pytest", true, "3 passed");
        MiniEconomy::record_turn_complete(
            ws,
            &TurnEconomyFinish {
                session_id: "prior-s2",
                source: "orchestrator",
                turn_id: 1,
                provider: "mock",
                model: "mock-model",
                total_tokens: 1_000,
                cached_tokens: 0,
                duration_ms: 100,
                exposed_tools: &[],
                invoked_tools: &[],
                pruned_tools_count: 0,
                est_tokens_saved: 0,
                loop_interventions: 0,
                command_tracker: &t2,
            },
        );

        // 2. Verify SubagentWorker system prompt inherits corroborated <workspace_micro_skills>
        let cfg = SubagentConfig::for_role(SubagentRole::Scout);
        let worker = SubagentWorker::new(
            "scout-econ-1".to_string(),
            "Inspect test runner configuration".to_string(),
            cfg,
            ws,
        );
        let sys_prompt = worker.build_system_prompt();
        assert!(
            sys_prompt.contains("<workspace_micro_skills ")
                && sys_prompt.contains("</workspace_micro_skills>"),
            "Subagent system prompt should inherit corroborated micro-skills"
        );
        assert!(sys_prompt.contains("python3 -m pytest"));

        // 3. Run worker via MockProvider and confirm subagent completion updates EconomyLedger
        let provider = Arc::new(crate::agent::mock_provider::MockProvider::new(
            "mock",
            "mock-model",
        ));
        provider.push_response(
            &["STATUS: DONE\nConfirmed python3 -m pytest works."],
            vec![],
        );
        let res = worker.run(provider).await.expect("subagent run");
        assert!(res.success);

        let snap = MiniEconomy::status_snapshot(ws);
        assert!(
            snap.total_turns >= 3,
            "Subagent completion should persist turn metrics into EconomyLedger (got {} turns)",
            snap.total_turns
        );
        assert_eq!(snap.active_micro_skills.len(), 1);
    }

    #[test]
    fn test_synthesis_max_tokens_and_unclosed_thought_detection() {
        assert_eq!(synthesis_max_tokens(8192, 0), 16_384);
        assert_eq!(synthesis_max_tokens(8192, 1), 24_576);
        assert_eq!(synthesis_max_tokens(32_768, 0), 32_768);

        assert!(has_unclosed_thought_block("<think>Checking 8 files..."));
        assert!(has_unclosed_thought_block(
            "<think>done</think>ok<thought>truncated mid-sentence"
        ));
        assert!(!has_unclosed_thought_block(
            "<think>brief check</think>\nSTATUS: DONE"
        ));
        assert!(!has_unclosed_thought_block("STATUS: DONE"));
    }

    #[tokio::test]
    async fn test_reviewer_recovers_from_unclosed_thought_truncation_on_synthesis() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = SubagentConfig::for_role(SubagentRole::Reviewer).with_explicit_max_turns(Some(2));
        let worker = SubagentWorker::new(
            "reviewer-synth-1".to_string(),
            "Review app.js for defects.".to_string(),
            cfg,
            dir.path(),
        );
        let provider = Arc::new(crate::agent::mock_provider::MockProvider::new(
            "mock",
            "mock-model",
        ));
        // Turn 1: invokes a tool call (leaves turn 2 as tool-free synthesis)
        provider.push_response(
            &["Inspecting file."],
            vec![crate::agent::types::ToolCall {
                id: "call_1".to_string(),
                name: "file_search".to_string(),
                arguments: serde_json::json!({ "pattern": "*.js" }),
            }],
        );
        // Turn 2 (attempt 1): simulates MiniMax hitting max_tokens inside unclosed <think>
        provider.push_response(&["<think>Evaluating every line of app.js..."], vec![]);
        // Turn 2 (nudge retry): emits concise visible report
        provider.push_response(
            &["<think>ok</think>\nNo defects found.\nSTATUS: DONE"],
            vec![],
        );

        let res = worker.run(provider).await.expect("worker run");
        assert!(
            res.success,
            "Reviewer should recover via synthesis nudge when attempt 1 truncates inside <think>: {:?}",
            res.final_summary
        );
        assert!(res.final_summary.contains("No defects found."));
    }

    #[test]
    fn test_should_abort_zero_edit_spin_spares_distinct_workspace_spec_reads_and_aborts_spin() {
        use crate::agent::subagent::transcript::SubagentStepRecord;
        let mk_step = |idx: usize, tool: &str, path_or_cmd: &str, ok: bool| {
            let args = match tool {
                "exec_cmd" => serde_json::json!({ "command": path_or_cmd }),
                _ => serde_json::json!({ "path": path_or_cmd }),
            };
            SubagentStepRecord::new(idx, idx, tool.to_string(), args, "ok".to_string(), ok, 10)
        };

        // 1. Productive Frontend worker reading distinct workspace specs at turn 11 & 13 (budget 24)
        let productive_steps = vec![
            mk_step(1, "read_file", "minikit_docs/core/design.md", true),
            mk_step(2, "read_file", "minikit_docs/core/content.md", true),
            mk_step(3, "read_file", "minikit_docs/core/spec.md", true),
            mk_step(4, "read_file", "src/data/siteData.ts", true),
        ];
        assert!(
            !should_abort_zero_edit_spin(10, 24, Some(8), &productive_steps),
            "3-turn grace window after nudge at turn 8 must spare turn 10"
        );
        assert!(
            !should_abort_zero_edit_spin(11, 24, Some(8), &productive_steps),
            "Turn 11 (< early_spin_turn 13) with distinct spec reads must not abort"
        );
        assert!(
            !should_abort_zero_edit_spin(13, 24, Some(8), &productive_steps),
            "Turn 13 with novel workspace spec reads must be spared before hard_cap 16"
        );
        assert!(
            should_abort_zero_edit_spin(16, 24, Some(8), &productive_steps),
            "Hard safety ceiling at turn 16 must still abort zero-edit workers"
        );

        // 2. Worker spinning on shell commands / failures after grace window must abort early
        let spinning_steps = vec![
            mk_step(1, "read_file", "package.json", true),
            mk_step(2, "exec_cmd", "ls node_modules", true),
            mk_step(3, "exec_cmd", "cat node_modules/pkg/index.d.ts", false),
            mk_step(4, "read_file", "node_modules/react/index.d.ts", true),
        ];
        assert!(
            should_abort_zero_edit_spin(10, 16, Some(6), &spinning_steps),
            "Exploratory shell / node_modules spinning after grace window must abort at early_spin_turn"
        );

        // 3. Worker cycling on the exact same read_file already read earlier must abort
        let repeat_steps = vec![
            mk_step(1, "read_file", "src/App.tsx", true),
            mk_step(2, "read_file", "src/App.tsx", true),
            mk_step(3, "read_file", "src/App.tsx", true),
            mk_step(4, "read_file", "src/App.tsx", true),
            mk_step(5, "read_file", "src/App.tsx", true),
        ];
        assert!(
            should_abort_zero_edit_spin(10, 16, Some(6), &repeat_steps),
            "Repeated identical reads with zero novel files must abort as spin"
        );
    }

    #[test]
    fn test_minipub_workers_inherit_shared_engineering_invariants() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = SubagentConfig::for_role(SubagentRole::Coder);
        let worker = SubagentWorker::new(
            "coder-invariants-1".to_string(),
            "Implement clean modular parser".to_string(),
            cfg,
            dir.path(),
        );
        let prompt = worker.build_system_prompt();
        assert!(prompt.contains("<engineering_invariants>"));
        assert!(prompt.contains(crate::agent::prompt::SHARED_ENGINEERING_INVARIANTS));
        assert!(prompt.contains("</engineering_invariants>"));
    }
}
