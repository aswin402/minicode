//! Post-tool execution pipeline (`finalize_executed_tool`) for `AgentLoop`.

use super::AgentLoop;
use crate::agent::provider::CompletionOptions;
use crate::agent::stuck_detector::BreakerAction;
use crate::agent::types::{AgentEvent, Message, ToolCall};
use crate::error::Result;
use std::collections::HashMap;
use tokio::sync::mpsc;

impl AgentLoop {
    #[inline]
    fn apply_rebuilt_tools(
        kv_watermark_idx: &mut usize,
        session_tool_order: &mut Vec<String>,
        tools: &mut Vec<crate::agent::provider::ToolSchema>,
        rebuilt: Vec<crate::agent::provider::ToolSchema>,
    ) {
        let (merged, changed, prefix_preserved) =
            crate::context::budget::prefix_cache::append_only_merge_tools(tools, rebuilt);
        if changed {
            let prev_len = tools.len();
            *tools = merged;
            *session_tool_order = tools.iter().map(|t| t.name.clone()).collect();
            *kv_watermark_idx = 0;
            tracing::debug!(
                prev_tools = prev_len,
                new_tools = tools.len(),
                prefix_preserved,
                "Updated active tool schemas with append-only prefix stabilization"
            );
        }
    }

    /// Unified post-tool processing for both parallel and sequential execution stages:
    /// runs middleware, donut truncation, anti-thrashing circuit breaker, dynamic tool
    /// schema activation, `AgentEvent::ToolResult` persistence, WorkingMemory/IntentLedger
    /// reconciliation, learned gotcha injection, observation pruning, and micro-compaction.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn finalize_executed_tool(
        &mut self,
        tool_call: ToolCall,
        tool_result: crate::agent::types::ToolResult,
        file_existed_before: bool,
        file_before: Option<String>,
        turn_id: usize,
        user_prompt: &str,
        used_tokens_est: usize,
        event_sender: &mpsc::UnboundedSender<AgentEvent>,
        options: &mut CompletionOptions,
        tools: &mut Vec<crate::agent::provider::ToolSchema>,
        active_categories: &mut std::collections::HashSet<crate::tools::category::ToolCategory>,
        mcp_tools_by_server: &HashMap<String, Vec<crate::agent::provider::ToolSchema>>,
        active_mcp_servers: &mut std::collections::HashSet<String>,
        active_tool_names: &mut std::collections::HashSet<String>,
        turn_files_modified: &mut Vec<String>,
        items_progressed_this_turn: &mut bool,
        circuit_tripped: &mut bool,
        turn_tool_results: &mut Vec<crate::agent::types::ToolResult>,
        inject_step_grounding: bool,
    ) -> Result<(bool, usize)> {
        crate::context::budget::donut::set_active_context_used(used_tokens_est);
        let mut tool_result = self.tool_pipeline.run(
            tool_result,
            &tool_call.name,
            &self.workspace_root,
            &tool_call.arguments,
            file_before.as_deref(),
        );
        if tool_result.success
            && matches!(
                tool_call.name.as_str(),
                "kit_stack_add"
                    | "kit_skill_install"
                    | "kit_skill_remove"
                    | "create_skill"
                    | "vault_load"
                    | "vault_unload"
                    | "vault_bundle_load"
                    | "vault_create"
                    | "vault_update"
                    | "vault_patch"
                    | "vault_delete"
                    | "vault_import_url"
            )
        {
            // Only rewrite Zone 1 (`options.system_instruction`) when no KV-cached prefix exists yet;
            // once `kv_watermark_idx > 0`, mid-session skills route cleanly via `baseline_static_skills`
            // into Zone 3 (`recency_block` / `transition_context`), preserving 100% of the Zone-1 KV cache.
            if self.kv_watermark_idx == 0 {
                let refreshed = crate::agent::prompt::PromptBuilder::build_static_system_prompt(
                    &self.workspace_root,
                    None,
                );
                if let Some(first_msg) = self.messages.first_mut() {
                    if first_msg.role == crate::agent::types::Role::System {
                        first_msg.content = refreshed.clone();
                    }
                }
                options.system_instruction = Some(refreshed);
            }
            if matches!(
                tool_call.name.as_str(),
                "kit_stack_add" | "minikit_stack_add"
            ) {
                let manifest_skills: Vec<String> =
                    std::fs::read_to_string(self.workspace_root.join("minikit.json"))
                        .ok()
                        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                        .and_then(|val| {
                            val.get("active_skills")
                                .and_then(|arr| arr.as_array())
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|v| v.as_str().map(str::to_string))
                                        .collect::<Vec<_>>()
                                })
                        })
                        .unwrap_or_default();
                let stack_skills = if !manifest_skills.is_empty() {
                    manifest_skills
                } else {
                    crate::vault::store::VaultStore::new(&self.workspace_root)
                        .resolve_turn_active_skills(
                            user_prompt,
                            Some("kit_stack_add"),
                            &Vec::<String>::new(),
                        )
                };
                if !stack_skills.is_empty() {
                    let vstore = crate::vault::store::VaultStore::new(&self.workspace_root);
                    let unseen_stack_skills: Vec<String> = stack_skills
                        .iter()
                        .filter(|s| {
                            let clean = crate::vault::models::sanitize_skill_name(s);
                            !clean.is_empty()
                                && !self.session_active_skills.contains(&clean)
                                && !self
                                    .baseline_static_skills
                                    .as_ref()
                                    .is_some_and(|b| b.contains(&clean))
                        })
                        .cloned()
                        .collect();
                    if let Some((brief_block, _)) =
                        vstore.format_post_scaffold_skill_brief(&unseen_stack_skills, user_prompt)
                    {
                        tool_result.output.push_str("\n\n");
                        tool_result.output.push_str(&brief_block);
                    }
                    for s in &stack_skills {
                        let clean = crate::vault::models::sanitize_skill_name(s);
                        if !clean.is_empty() {
                            self.session_active_skills.insert(clean);
                        }
                    }
                    vstore.record_skill_activations(&stack_skills);
                    let mut added_any = false;
                    for allowed_tool in vstore.collect_allowed_tools_for_skill_names(&stack_skills)
                    {
                        if active_tool_names.insert(allowed_tool) {
                            added_any = true;
                        }
                    }
                    if added_any {
                        let rebuilt = self.rebuild_active_tools(
                            user_prompt,
                            active_categories,
                            mcp_tools_by_server,
                            active_mcp_servers,
                            active_tool_names,
                        );
                        Self::apply_rebuilt_tools(
                            &mut self.kv_watermark_idx,
                            &mut self.session_tool_order,
                            tools,
                            rebuilt,
                        );
                    }
                    let skill_event = AgentEvent::SkillActivity {
                        turn_id,
                        action: "using".to_string(),
                        skills: stack_skills,
                        detail: Some("Auto-activated from scaffolded stack".to_string()),
                    };
                    let _ = self
                        .session_store
                        .append_event(&self.session_id, &skill_event);
                    let _ = event_sender.send(skill_event);
                }
            }
        }

        if tool_result.success {
            const SKILL_TOOL_ACTIVITY_TABLE: &[(&[&str], &str, &[&str])] = &[
                (
                    &[
                        "vault_show",
                        "vault_skill_show",
                        "skill_show",
                        "kit_skill_show",
                        "minikit_skill_show",
                    ],
                    "using",
                    &["name", "skill_name"],
                ),
                (
                    &[
                        "vault_load",
                        "vault_skill_load",
                        "skill_load",
                        "kit_skill_install",
                        "minikit_skill_install",
                        "vault_bundle_load",
                        "vault_ingest",
                        "vault_source_ingest",
                        "vault_import_url",
                    ],
                    "loaded",
                    &["name", "skill_name", "bundle", "uri", "url"],
                ),
                (
                    &[
                        "vault_create",
                        "vault_skill_create",
                        "skill_create",
                        "create_skill",
                        "vault_update",
                        "vault_skill_update",
                        "skill_update",
                        "vault_patch",
                        "vault_skill_patch",
                        "skill_patch",
                        "vault_gotcha_add",
                    ],
                    "saved",
                    &["name", "trigger"],
                ),
                (
                    &[
                        "vault_unload",
                        "kit_skill_remove",
                        "minikit_skill_remove",
                        "vault_bundle_unload",
                        "vault_delete",
                    ],
                    "unloaded",
                    &["name", "skill_name", "bundle"],
                ),
            ];

            if let Some((_, action, arg_keys)) = SKILL_TOOL_ACTIVITY_TABLE
                .iter()
                .find(|(tools, _, _)| tools.contains(&tool_call.name.as_str()))
            {
                let raw_target = arg_keys
                    .iter()
                    .find_map(|k| tool_call.arguments.get(*k).and_then(|v| v.as_str()))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(tool_call.name.as_str());
                // For `vault_import_url` without an explicit `name`, extract the canonical imported slug
                // from the tool output (`imported skill `<slug>``) instead of passing a raw URL.
                let imported_slug = if tool_call.name == "vault_import_url"
                    && (raw_target.starts_with("http://")
                        || raw_target.starts_with("https://")
                        || raw_target.contains('/'))
                {
                    tool_result
                        .output
                        .split("imported skill `")
                        .nth(1)
                        .and_then(|rest| rest.split('`').next())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                } else {
                    None
                };
                let target = imported_slug.unwrap_or(raw_target);
                let vstore = crate::vault::store::VaultStore::new(&self.workspace_root);
                let (resolved_skill_names, detail) = if tool_call.name == "vault_gotcha_add" {
                    format_gotcha_skill_activity(&tool_call.arguments)
                } else {
                    let names: Vec<String> = if tool_call.name == "vault_bundle_load" {
                        vstore
                            .get_bundle(target)
                            .map(|b| b.skills)
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| vec![target.to_string()])
                    } else {
                        vec![target.to_string()]
                    };
                    let file_detail = tool_call
                        .arguments
                        .get("file_path")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|fp| format!("Read Level-3 resource `{fp}`"));
                    (names, file_detail)
                };
                let skill_event = AgentEvent::SkillActivity {
                    turn_id,
                    action: (*action).to_string(),
                    skills: resolved_skill_names.clone(),
                    detail,
                };
                let _ = self
                    .session_store
                    .append_event(&self.session_id, &skill_event);
                let _ = event_sender.send(skill_event);

                // Update sticky `session_active_skills`, `baseline_static_skills`, telemetry, and `allowed_tools`
                if matches!(*action, "using" | "loaded" | "saved")
                    && tool_call.name != "vault_gotcha_add"
                {
                    let mut activated_names: Vec<String> = Vec::new();
                    let mut added_any = false;
                    for skill_ref in &resolved_skill_names {
                        if let Ok(skill) = vstore.get_skill(skill_ref) {
                            let lower = skill.name.to_lowercase();
                            // If a previously baseline-inlined skill was updated mid-session (`saved`),
                            // evict it from `baseline_static_skills` so Zone 3 delivers the refreshed rules.
                            if *action == "saved" {
                                if let Some(ref mut baseline) = self.baseline_static_skills {
                                    baseline.retain(|b| !b.eq_ignore_ascii_case(&lower));
                                }
                            }
                            if *action != "saved" || skill.is_active_in_project {
                                self.session_active_skills.insert(lower);
                                activated_names.push(skill.name.clone());
                                for declared in &skill.frontmatter.allowed_tools {
                                    let clean_tool = declared.trim();
                                    if !clean_tool.is_empty()
                                        && clean_tool != "*"
                                        && !clean_tool.eq_ignore_ascii_case("all")
                                        && active_tool_names.insert(clean_tool.to_string())
                                    {
                                        added_any = true;
                                    }
                                }
                            }
                        }
                    }
                    if !activated_names.is_empty() && matches!(*action, "using" | "loaded") {
                        vstore.record_skill_activations(&activated_names);
                    }
                    if added_any {
                        let rebuilt = self.rebuild_active_tools(
                            user_prompt,
                            active_categories,
                            mcp_tools_by_server,
                            active_mcp_servers,
                            active_tool_names,
                        );
                        Self::apply_rebuilt_tools(
                            &mut self.kv_watermark_idx,
                            &mut self.session_tool_order,
                            tools,
                            rebuilt,
                        );
                    }
                } else if *action == "unloaded" {
                    let clean = crate::vault::models::sanitize_skill_name(target);
                    self.session_active_skills.shift_remove(&clean);
                    if let Some(ref mut baseline) = self.baseline_static_skills {
                        baseline.retain(|b| !b.eq_ignore_ascii_case(&clean));
                    }
                }
            }
        }

        // === Zero-Regex Reverse-CAPTCHA Security Guard on Untrusted External Outputs ===
        let canonical_tool_name = crate::tools::meta::canonical_name(&tool_call.name);
        let is_untrusted_external = canonical_tool_name
            .starts_with(crate::constants::MCP_TOOL_PREFIX)
            || matches!(
                canonical_tool_name,
                "webfetch"
                    | "search_web"
                    | "web_crawl"
                    | "recency_research"
                    | "browser_navigate"
                    | "browser_snapshot"
                    | "browser_extract"
                    | "browser_get_text"
            );
        if is_untrusted_external && !tool_result.output.is_empty() {
            let sec_report =
                crate::context::budget::trust_guard::screen_untrusted_content(&tool_result.output);
            if sec_report.is_prompt_injection {
                tracing::warn!(
                    tool = %tool_call.name,
                    signals = %sec_report.matched_signals.join(","),
                    "Quarantined untrusted tool output via Reverse-CAPTCHA security guard"
                );
                tool_result.output =
                    crate::context::budget::trust_guard::quarantine_untrusted_output(
                        &tool_call.name,
                        &tool_result.output,
                        &sec_report,
                    );
            }
        }

        // === DeepSeek Engram Cross-Turn Static Boilerplate Offloading ===
        let is_source_read = matches!(canonical_tool_name, "read_file" | "batch_read" | "look_at");
        if tool_result.success
            && !is_source_read
            && !tool_result.output.starts_with("[LATTICE_QUARANTINED")
        {
            let query_terms: std::collections::HashSet<String> = user_prompt
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .filter(|w| w.len() >= 4)
                .map(|w| w.to_ascii_lowercase())
                .collect();
            if let Some((rewritten, saved_bytes)) = self
                .engram_boilerplate
                .offload_repeating_boilerplate(turn_id, &tool_result.output, &query_terms)
            {
                self.turn_pruned_tokens_saved
                    .fetch_add(saved_bytes / 4, std::sync::atomic::Ordering::Relaxed);
                tool_result.output = rewritten;
            }
        }

        // === Compiler-Grade SSA Liveness (`LiveAlias`, `LineSpan` Extends/Updates, FastCDC, Failure→Fix) ===
        let predicted_msg_idx = self.messages.len();
        if tool_result.success {
            if is_source_read {
                if let Some(path) = crate::tools::param::opt_path(&tool_call.arguments) {
                    let start_l = tool_call
                        .arguments
                        .get("start_line")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as usize);
                    let end_l = tool_call
                        .arguments
                        .get("end_line")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as usize);
                    let span = match (start_l, end_l) {
                        (Some(s), Some(e)) => {
                            Some(crate::context::budget::ssa::LineSpan::new(s, e))
                        }
                        _ => None,
                    };
                    let ssa_out = self.ssa_liveness.record_read(
                        path,
                        &tool_result.output,
                        span,
                        predicted_msg_idx,
                        turn_id,
                    );
                    if let Some(alias) = ssa_out.live_alias_stub {
                        let saved_tok = tool_result.output.len().saturating_sub(alias.len()) / 4;
                        self.turn_pruned_tokens_saved
                            .fetch_add(saved_tok, std::sync::atomic::Ordering::Relaxed);
                        tool_result.output = alias;
                    } else if let Some(delta) = ssa_out.fastcdc_delta_stub {
                        let saved_tok = tool_result.output.len().saturating_sub(delta.len()) / 4;
                        self.turn_pruned_tokens_saved
                            .fetch_add(saved_tok, std::sync::atomic::Ordering::Relaxed);
                        tool_result.output = delta;
                    }
                }
            } else if crate::tools::meta::is_file_mutation(canonical_tool_name) {
                if let Some(path) = crate::tools::param::opt_path(&tool_call.arguments) {
                    let _ = self.ssa_liveness.record_write(path, predicted_msg_idx);
                }
            }
        }
        if matches!(
            canonical_tool_name,
            "exec_cmd" | "sandbox_exec" | "power_verify"
        ) {
            let target = crate::tools::param::get_str_with_aliases(
                &tool_call.arguments,
                &["command", "cmd", "scope"],
            )
            .unwrap_or(canonical_tool_name);
            let _ = self.ssa_liveness.record_verification_outcome(
                target,
                tool_result.success,
                &tool_result.output,
                predicted_msg_idx,
                turn_id,
            );
            if tool_result.success {
                self.economy_loop_guard
                    .record_clean_ancestor(predicted_msg_idx);
            }
        }

        // === Smart Donut Truncator (Phase 88, 115 + Dynamic Context-Remaining Scaling) ===
        let ctx_limit = self.compactor.model_token_limit();
        tool_result.output =
            crate::context::donut::SmartDonutTruncator::truncate_for_remaining_context(
                &tool_result.output,
                ctx_limit,
                used_tokens_est,
            )
            .content;
        if tool_result.success {
            self.compactor
                .record_tool_file_ops(&tool_call.name, &tool_call.arguments);
        }

        // === Algorithmic Stuck Detector & Anti-Thrashing Circuit Breaker (Phase 112) ===
        match self.stuck_detector.check_with_output(
            &tool_call.name,
            &tool_call.arguments,
            tool_result.success,
            &tool_result.output,
        ) {
            BreakerAction::Pass => {}
            BreakerAction::Warning(intervention) => {
                tracing::warn!(
                    tool = %tool_call.name,
                    "Anti-thrashing stuck detector warning injected"
                );
                tool_result.output.push_str("\n\n");
                tool_result.output.push_str(&intervention);
            }
            BreakerAction::Trip { reason, loop_type } => {
                tracing::warn!(
                    tool = %tool_call.name,
                    pattern = %loop_type.pattern_name(),
                    "Anti-thrashing circuit breaker intervention injected"
                );
                tool_result.output.push_str("\n\n");
                tool_result.output.push_str(&reason);

                let trip_event = AgentEvent::AntiThrashTripped {
                    turn_id,
                    pattern: loop_type.pattern_name().to_string(),
                    target: loop_type.target_file(),
                    failures: loop_type.failures(),
                    intervention: reason,
                };
                if let Err(e) = self
                    .session_store
                    .append_event(&self.session_id, &trip_event)
                {
                    tracing::warn!("Failed to persist AntiThrashTripped event: {}", e);
                }
                let _ = event_sender.send(trip_event);
                *circuit_tripped = true;
            }
        }

        // === MiniEconomy: Command Fail→Recover Observation & Semantic Edit→Test Loop Guard ===
        if tool_call.name == "exec_cmd" {
            if let Some(cmd) =
                crate::tools::param::get_str_with_aliases(&tool_call.arguments, &["command", "cmd"])
            {
                self.turn_command_tracker.observe_exec_cmd(
                    cmd,
                    tool_result.success,
                    &tool_result.output,
                );
            }
        }
        // ToolLattice: advance write_epoch on mutations, register secret handles on confidential
        // file reads, update WorldState predicates, Markov priors, Beta-Bernoulli circuit breaker,
        // integrity-gated OnlineToolAligner, and SHA-256 AuditLog.
        {
            if tool_result.success {
                self.tool_lattice.register_secrets_from_output(
                    &tool_call.name,
                    &tool_call.arguments,
                    &tool_result.output,
                );
            }
            let active_names_snapshot: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
            self.tool_lattice.record_tool_outcome(
                user_prompt,
                &tool_call.name,
                &tool_call.arguments,
                tool_result.success,
                &active_names_snapshot,
            );
        }

        // Continual Learning: track mid-turn failure -> actual file diff -> verified recovery
        self.turn_mistake_tracker.observe_tool_result(
            &tool_call.name,
            &tool_call.arguments,
            tool_result.success,
            &tool_result.output,
            file_before.as_deref(),
            &self.workspace_root,
        );
        // Tier-2 k-cycle oscillation guard (k in 1..=4) alongside Tier-1 SimHash edit→verify guard
        if let Some(period_k) = self.economy_loop_guard.observe_action_cycle(
            &tool_call.name,
            &tool_call.arguments,
            tool_result.success,
        ) {
            let ancestor_hint = self
                .economy_loop_guard
                .lowest_clean_ancestor()
                .map(|idx| format!(" (last clean verified state: msg #{idx})"))
                .unwrap_or_default();
            tracing::warn!(
                tool = %tool_call.name,
                period_k,
                "3-Tier LoopGuard detected repeating k-cycle failure oscillation"
            );
            tool_result.output.push_str(&format!(
                "\n\n[LOOP_GUARD k={period_k}]: Repeating {period_k}-step failing action cycle detected{ancestor_hint}. Stop alternating identical failing actions; diagnose root cause or change strategy."
            ));
        }

        match self.economy_loop_guard.observe(
            &tool_call.name,
            &tool_call.arguments,
            tool_result.success,
            &tool_result.output,
        ) {
            crate::context::budget::economy::LoopIntervention::None => {}
            crate::context::budget::economy::LoopIntervention::Redirect {
                cycles, message, ..
            } => {
                tracing::warn!(
                    tool = %tool_call.name,
                    cycles,
                    "MiniEconomy edit→test loop guard redirect injected"
                );
                tool_result.output.push_str("\n\n");
                tool_result.output.push_str(&message);
            }
            crate::context::budget::economy::LoopIntervention::Escalate {
                cycles, message, ..
            } => {
                tracing::warn!(
                    tool = %tool_call.name,
                    cycles,
                    "MiniEconomy edit→test loop guard escalation injected"
                );
                tool_result.output.push_str("\n\n");
                tool_result.output.push_str(&message);
            }
        }

        // Dynamic tool schema activation (unified single-source parsing shared with `ToolRegistry`)
        if tool_call.name == "activate_tools" && tool_result.success {
            let empty_configured = std::collections::HashSet::new();
            if let Ok((directive, cat_str, _reason)) =
                crate::tools::category::ActivateToolsDirective::parse(
                    &tool_call.arguments,
                    mcp_tools_by_server,
                    &empty_configured,
                )
            {
                let mut already_active_cats = Vec::new();
                match directive {
                    crate::tools::category::ActivateToolsDirective::All => {
                        active_categories.extend(crate::tools::category::ToolCategory::ALL);
                        active_mcp_servers.extend(mcp_tools_by_server.keys().cloned());
                    }
                    crate::tools::category::ActivateToolsDirective::AllMcp => {
                        active_mcp_servers.extend(mcp_tools_by_server.keys().cloned());
                    }
                    crate::tools::category::ActivateToolsDirective::SingleCategory(cat) => {
                        active_categories.insert(cat);
                    }
                    crate::tools::category::ActivateToolsDirective::McpServer(server) => {
                        active_mcp_servers.insert(server);
                    }
                    crate::tools::category::ActivateToolsDirective::Selective {
                        categories,
                        tool_names,
                        ..
                    } => {
                        for cat in categories {
                            if !active_categories.insert(cat) {
                                already_active_cats.push(cat.name().to_string());
                            }
                        }
                        for name in tool_names {
                            active_tool_names.insert(name);
                        }
                    }
                }
                if !already_active_cats.is_empty() {
                    tool_result.output.push_str(&format!(
                        "\n[Note: Category '{}' was already active in context — avoid redundant `activate_tools` calls.]",
                        already_active_cats.join(", ")
                    ));
                }
                let rebuilt = self.rebuild_active_tools(
                    user_prompt,
                    active_categories,
                    mcp_tools_by_server,
                    active_mcp_servers,
                    active_tool_names,
                );
                Self::apply_rebuilt_tools(
                    &mut self.kv_watermark_idx,
                    &mut self.session_tool_order,
                    tools,
                    rebuilt,
                );
                tool_result.output.push_str(&format!(
                    "\n[Tool Registry Telemetry: {} Active Tool Schemas in Context / {} Built-in Domain Tools]",
                    tools.len(),
                    crate::constants::TOTAL_TOOL_COUNT
                ));
                tracing::info!(
                    "Dynamically activated '{}'; active schemas count now {}",
                    cat_str,
                    tools.len()
                );
            }
        } else if tool_result.success
            && !tools.iter().any(|t| t.name == tool_call.name)
            && active_tool_names.insert(tool_call.name.clone())
        {
            let rebuilt = self.rebuild_active_tools(
                user_prompt,
                active_categories,
                mcp_tools_by_server,
                active_mcp_servers,
                active_tool_names,
            );
            Self::apply_rebuilt_tools(
                &mut self.kv_watermark_idx,
                &mut self.session_tool_order,
                tools,
                rebuilt,
            );
        } else if !tool_result.success
            && tool_result.output.contains("Tool '")
            && tool_result.output.contains("not found")
        {
            let mut added = false;
            for matched in crate::tools::category::search_individual_tools(
                &tool_call.name,
                mcp_tools_by_server,
            ) {
                if active_tool_names.insert(matched.name) {
                    added = true;
                }
            }
            if added {
                let rebuilt = self.rebuild_active_tools(
                    user_prompt,
                    active_categories,
                    mcp_tools_by_server,
                    active_mcp_servers,
                    active_tool_names,
                );
                Self::apply_rebuilt_tools(
                    &mut self.kv_watermark_idx,
                    &mut self.session_tool_order,
                    tools,
                    rebuilt,
                );
            }
        }

        let res_event = AgentEvent::ToolResult {
            turn_id,
            tool_id: tool_result.tool_id.clone(),
            tool: tool_result.tool_name.clone(),
            success: tool_result.success,
            output: tool_result.display_output().to_string(),
            duration_ms: tool_result.duration_ms,
        };
        if let Err(e) = self
            .session_store
            .append_event(&self.session_id, &res_event)
        {
            tracing::warn!("Failed to persist ToolResult event: {}", e);
        }
        event_sender.send(res_event)?;

        let mut had_mutation = false;
        let mut total_reconciled = 0usize;
        let mut plan_emitted = false;
        if tool_result.success && crate::tools::meta::is_file_mutation(&tool_call.name) {
            had_mutation = true;
            let _ =
                std::fs::remove_file(self.workspace_root.join(".minicode/plan/last_verify.json"));
            let _ =
                std::fs::remove_file(self.workspace_root.join(".minicode/plan/last_review.json"));
            if let Some(path_str) = crate::tools::param::opt_path(&tool_call.arguments) {
                let p_owned = path_str.to_string();
                let is_internal_minicode =
                    p_owned.starts_with(".minicode/") || p_owned.contains("/.minicode/");
                if !is_internal_minicode {
                    self.record_single_file_fingerprint(&p_owned);
                    if !turn_files_modified.contains(&p_owned) {
                        turn_files_modified.push(p_owned.clone());
                    }
                }
                let (created, modified) = if file_existed_before {
                    (Vec::new(), vec![p_owned.clone()])
                } else {
                    (vec![p_owned.clone()], Vec::new())
                };
                let wm = crate::context::memory::working_memory::WorkingMemory::new(
                    &self.workspace_root,
                );
                wm.invalidate_verification_evidence_on_code_mutation(std::slice::from_ref(
                    &p_owned,
                ));
                let reopened =
                    wm.reopen_completed_plan_on_code_mutation(std::slice::from_ref(&p_owned));
                let reconciled = if inject_step_grounding && !reopened {
                    wm.reconcile_preceding_tasks_on_step_transition(&[p_owned])
                } else {
                    0
                };
                if reopened || reconciled > 0 {
                    total_reconciled += reconciled;
                    self.emit_current_plan(Some(turn_id), event_sender);
                    plan_emitted = true;
                }
                if let Some(ref mut ledger) = self.intent_ledger {
                    let mut updated =
                        ledger.update_from_file_activity(&created, &modified, turn_id);
                    if reopened || reconciled > 0 {
                        updated += ledger.sync_with_working_memory(&wm, turn_id);
                    }
                    if updated > 0 {
                        *items_progressed_this_turn = true;
                    }
                    let persistence_path = self
                        .workspace_root
                        .join(&self.config.agent.intent.persistence_file);
                    if let Err(e) = ledger.save_to_disk(&persistence_path) {
                        tracing::warn!(
                            error = %e,
                            path = %persistence_path.display(),
                            "Failed to persist intent ledger after tool execution"
                        );
                    }
                }
            } else if tool_call.name == "write_file" {
                self.emit_current_plan(Some(turn_id), event_sender);
                plan_emitted = true;
            }
        } else if tool_result.success && tool_call.name == "archive_plan" {
            let wm_idx = self.kv_watermark_idx.min(self.messages.len());
            for prev in &mut self.messages[wm_idx..] {
                if prev.role == crate::agent::types::Role::Tool {
                    prev.images = None;
                }
            }
            self.intent_ledger = None;
            self.mutations_since_plan_progress = 0;
            let persistence_path = self
                .workspace_root
                .join(&self.config.agent.intent.persistence_file);
            let _ = std::fs::remove_file(&persistence_path);
            *items_progressed_this_turn = true;
        } else if tool_result.success && tool_call.name == "update_progress" {
            self.mutations_since_plan_progress = 0;
            let wm =
                crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
            let persistence_path = self
                .workspace_root
                .join(&self.config.agent.intent.persistence_file);
            if let Ok(disk_ledger) =
                crate::context::memory::intent::IntentLedger::load_from_disk(&persistence_path)
            {
                self.intent_ledger = Some(disk_ledger);
            }
            if let Some(ref mut ledger) = self.intent_ledger {
                let synced = ledger.sync_with_working_memory(&wm, turn_id);
                if synced > 0 {
                    *items_progressed_this_turn = true;
                    let _ = ledger.save_to_disk(&persistence_path);
                }
            }
        }

        if tool_result.success
            && (tool_call.name == "create_plan" || tool_call.name == "power_plan")
        {
            self.mutations_since_plan_progress = 0;
            let persistence_path = self
                .workspace_root
                .join(&self.config.agent.intent.persistence_file);
            if let Ok(disk_ledger) =
                crate::context::memory::intent::IntentLedger::load_from_disk(&persistence_path)
            {
                self.intent_ledger = Some(disk_ledger);
            }
            let rebuilt = self.rebuild_active_tools(
                user_prompt,
                active_categories,
                mcp_tools_by_server,
                active_mcp_servers,
                active_tool_names,
            );
            Self::apply_rebuilt_tools(
                &mut self.kv_watermark_idx,
                &mut self.session_tool_order,
                tools,
                rebuilt,
            );
            self.emit_current_plan(Some(turn_id), event_sender);
            plan_emitted = true;
        } else if !crate::tools::is_read_only(&tool_call.name)
            && (!crate::tools::meta::is_file_mutation(&tool_call.name)
                || crate::tools::param::opt_path(&tool_call.arguments).is_none())
        {
            let newly_changed = self.sync_workspace_mutations(turn_files_modified);
            let is_scaffold_tool = tool_result.success
                && matches!(
                    tool_call.name.as_str(),
                    "kit_stack_add" | "block_scaffold" | "block_insert"
                );
            let is_plan_sync_tool = tool_result.success
                && matches!(
                    tool_call.name.as_str(),
                    "update_progress" | "archive_plan" | "create_plan" | "power_plan"
                );
            if !newly_changed.is_empty() || is_scaffold_tool {
                had_mutation = !is_plan_sync_tool;
                if !is_plan_sync_tool {
                    let _ = std::fs::remove_file(
                        self.workspace_root.join(".minicode/plan/last_verify.json"),
                    );
                    let _ = std::fs::remove_file(
                        self.workspace_root.join(".minicode/plan/last_review.json"),
                    );
                }
                if !newly_changed.is_empty() {
                    self.compactor
                        .record_external_files_modified(&newly_changed);
                    crate::context::graph::CodeGraph::invalidate_cache();
                    if !is_plan_sync_tool {
                        crate::agent::verification_barrier::SessionQualityTelemetry::record_external_workspace_mutations(
                            &self.workspace_root,
                            &newly_changed,
                        );
                    }
                    for rel_p in &newly_changed {
                        self.record_file_access(rel_p);
                        let mod_ev = AgentEvent::FileModified {
                            turn_id,
                            path: rel_p.clone(),
                            action: "modified".to_string(),
                            backup: String::new(),
                        };
                        let _ = self.session_store.append_event(&self.session_id, &mod_ev);
                        let _ = event_sender.send(mod_ev);
                    }
                    if tool_result.success
                        && crate::tools::concurrency::tool_capabilities(&tool_call.name)
                            .is_shell_exec()
                        && !tool_result.output.contains("[Compiler ")
                    {
                        let mut family_counts: std::collections::HashMap<&'static str, usize> =
                            std::collections::HashMap::new();
                        let mut compiler_notes = Vec::new();
                        for rel_p in &newly_changed {
                            if let Some((family, max_checks)) =
                                crate::tools::compiler::ScopedCompiler::check_budget_family(rel_p)
                            {
                                let count = family_counts.entry(family).or_insert(0);
                                if *count < max_checks {
                                    *count += 1;
                                    if let Some(diag) =
                                        crate::tools::compiler::ScopedCompiler::run_scoped_check(
                                            &self.workspace_root,
                                            rel_p,
                                        )
                                    {
                                        compiler_notes.push(diag);
                                    }
                                }
                            }
                        }
                        if !compiler_notes.is_empty() {
                            tool_result.output.push('\n');
                            tool_result.output.push_str(&compiler_notes.join("\n"));
                            tool_result.output.push_str(
                                "\n[Tip: Prefer `patch_file` or `write_file` over shell heredoc scripts for source-code edits so AST symbol telemetry and transactions track line-level diffs.]",
                            );
                        }
                    }
                }
                if !is_plan_sync_tool {
                    let wm = crate::context::memory::working_memory::WorkingMemory::new(
                        &self.workspace_root,
                    );
                    let mut reopened_extra = false;
                    if !is_scaffold_tool && !newly_changed.is_empty() {
                        wm.invalidate_verification_evidence_on_code_mutation(&newly_changed);
                        reopened_extra = wm.reopen_completed_plan_on_code_mutation(&newly_changed);
                    }
                    let auto_reconciled_extra = if reopened_extra {
                        0
                    } else {
                        wm.reconcile_preceding_tasks_on_step_transition(&newly_changed)
                    };
                    if reopened_extra || auto_reconciled_extra > 0 {
                        total_reconciled += auto_reconciled_extra;
                        self.emit_current_plan(Some(turn_id), event_sender);
                        plan_emitted = true;
                    }
                    if !newly_changed.is_empty() {
                        if let Some(ref mut ledger) = self.intent_ledger {
                            let mut updated =
                                ledger.update_from_file_activity(&[], &newly_changed, turn_id);
                            if reopened_extra || auto_reconciled_extra > 0 {
                                updated += ledger.sync_with_working_memory(&wm, turn_id);
                            }
                            if updated > 0 {
                                *items_progressed_this_turn = true;
                            }
                            let persistence_path = self
                                .workspace_root
                                .join(&self.config.agent.intent.persistence_file);
                            let _ = ledger.save_to_disk(&persistence_path);
                        }
                    }
                }
            }
        }

        let subagent_modified = crate::agent::subagent::relay::get_global_relay_store()
            .drain_modified_files(&self.workspace_root);
        if !subagent_modified.is_empty() {
            had_mutation = true;
            let _ =
                std::fs::remove_file(self.workspace_root.join(".minicode/plan/last_verify.json"));
            let _ =
                std::fs::remove_file(self.workspace_root.join(".minicode/plan/last_review.json"));
            self.compactor
                .record_external_files_modified(&subagent_modified);
            crate::context::graph::CodeGraph::invalidate_cache();
            crate::agent::verification_barrier::SessionQualityTelemetry::record_external_workspace_mutations(
                &self.workspace_root,
                &subagent_modified,
            );
            for p in &subagent_modified {
                let is_internal_minicode = p.starts_with(".minicode/") || p.contains("/.minicode/");
                if !is_internal_minicode && !turn_files_modified.contains(p) {
                    turn_files_modified.push(p.clone());
                }
            }
            let wm =
                crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
            wm.invalidate_verification_evidence_on_code_mutation(&subagent_modified);
            let reopened_sub = wm.reopen_completed_plan_on_code_mutation(&subagent_modified);
            let reconciled = if reopened_sub {
                0
            } else {
                wm.reconcile_preceding_tasks_on_step_transition(&subagent_modified)
            };
            if reopened_sub || reconciled > 0 {
                total_reconciled += reconciled;
                self.emit_current_plan(Some(turn_id), event_sender);
                plan_emitted = true;
            }
            if let Some(ref mut ledger) = self.intent_ledger {
                let mut updated =
                    ledger.update_from_file_activity(&[], &subagent_modified, turn_id);
                if reopened_sub || reconciled > 0 {
                    updated += ledger.sync_with_working_memory(&wm, turn_id);
                }
                if updated > 0 {
                    *items_progressed_this_turn = true;
                }
                let persistence_path = self
                    .workspace_root
                    .join(&self.config.agent.intent.persistence_file);
                let _ = ledger.save_to_disk(&persistence_path);
            }
        }

        let effective_verify_ok =
            crate::context::memory::working_memory::WorkingMemory::is_effective_tool_verification_success(
                &tool_call.name,
                &tool_call.arguments,
                tool_result.success,
                &tool_result.output,
            );

        if effective_verify_ok && tool_call.name != "update_progress" {
            let wm =
                crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
            let sub_reconciled = wm.reconcile_verification_substep_on_tool_output(
                &tool_call.name,
                &tool_call.arguments,
                tool_result.success,
                &tool_result.output,
            );
            if sub_reconciled > 0 {
                total_reconciled += sub_reconciled;
                *items_progressed_this_turn = true;
                self.emit_current_plan(Some(turn_id), event_sender);
                plan_emitted = true;
            }
            wm.record_verification_tool_activity_with_output(
                &tool_call.name,
                &tool_call.arguments,
                tool_result.success,
                &tool_result.output,
            );
            if total_reconciled == 0 {
                wm.clear_auto_promoted_milestone_on_tool_work(&tool_call.name);
            }
        }

        if tool_result.success
            && !crate::tools::concurrency::classify_tool(&tool_call.name).is_read_only()
        {
            if !turn_files_modified.is_empty()
                || tool_call.name.starts_with("kit_")
                || tool_call.name.starts_with("vault_")
            {
                let vault_store = crate::vault::store::VaultStore::new(&self.workspace_root);
                let (_, workspace_files, _) =
                    crate::agent::orchestrator::WorkflowRouter::scan_repository_state(
                        &self.workspace_root,
                    );
                let _ = vault_store.sync_project_active_skills(&workspace_files);
            }
            if tool_call.name == "kit_stack_add" {
                let mut auto_cats = Vec::new();
                if crate::blocks::seed::ProjectStackInfo::detect(&self.workspace_root)
                    .framework
                    .is_some()
                {
                    if active_categories.insert(crate::tools::category::ToolCategory::Blocks) {
                        auto_cats.push("blocks");
                    }
                    if active_categories.insert(crate::tools::category::ToolCategory::Web) {
                        auto_cats.push("web");
                    }
                    if active_categories.insert(crate::tools::category::ToolCategory::Dev) {
                        auto_cats.push("dev");
                    }
                }
                let rebuilt = self.rebuild_active_tools(
                    user_prompt,
                    active_categories,
                    mcp_tools_by_server,
                    active_mcp_servers,
                    active_tool_names,
                );
                Self::apply_rebuilt_tools(
                    &mut self.kv_watermark_idx,
                    &mut self.session_tool_order,
                    tools,
                    rebuilt,
                );
                if !auto_cats.is_empty() {
                    tool_result.output.push_str(&format!(
                        "\n[Tool Registry Telemetry: Auto-activated '{}' tool categories for scaffolded UI stack (`design_system`, `design_audit`, `design_motion`, `block_palettes`, `block_search`, `minitask` & `browser_*` are ALREADY active — use `design_system`/`block_palettes`/`block_search` before writing root CSS, fan out disjoint UI sections via `fanout_subagents`, and close with unified `design_audit(action=\"gate\")`).]",
                        auto_cats.join("', '")
                    ));
                }
                tracing::info!(
                    tool = %tool_call.name,
                    "Dynamic system instruction and active tool schemas refreshed following stack scaffold"
                );
            }
        }

        // Append tool result message for LLM context with smart observation pruning (JSON + Logs)
        let mut output_for_llm = crate::context::budget::ObservationPruner::prune_for_llm(
            &tool_call.name,
            &tool_result.output,
        );
        if tool_result.success {
            if crate::context::dedup::FetchCallTracker::should_invalidate_local_reads(
                &tool_call.name,
            ) {
                self.fetch_tracker.invalidate_local_reads();
            } else {
                if !output_for_llm.contains("[CCR Summary:")
                    && crate::tools::concurrency::tool_capabilities(&tool_call.name)
                        .is_content_reader()
                {
                    if let Some(target_path) = crate::tools::param::opt_path(&tool_call.arguments) {
                        let start_l = tool_call
                            .arguments
                            .get("start_line")
                            .or_else(|| tool_call.arguments.get("offset"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        let end_l = tool_call
                            .arguments
                            .get("end_line")
                            .or_else(|| tool_call.arguments.get("limit"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        let chunk_key = if start_l > 0 || end_l > 0 {
                            format!("{}:{}-{}", target_path, start_l, end_l)
                        } else {
                            target_path.to_string()
                        };
                        match self.context_chunk_cache.blend_or_record(
                            &chunk_key,
                            &output_for_llm,
                            self.messages.len(),
                            self.kv_watermark_idx,
                        ) {
                            crate::context::budget::prefix_cache::BlendDecision::FullBlock => {}
                            crate::context::budget::prefix_cache::BlendDecision::IdenticalPrefixRef {
                                bytes_saved,
                                rendered_ref,
                                ..
                            } => {
                                tracing::debug!(
                                    key = %chunk_key,
                                    bytes_saved,
                                    "CacheBlend collapsed identical live-prefix read to pointer ref"
                                );
                                output_for_llm = rendered_ref;
                            }
                            crate::context::budget::prefix_cache::BlendDecision::SelectiveDelta {
                                bytes_saved,
                                changed_lines,
                                rendered_delta,
                                ..
                            } => {
                                tracing::debug!(
                                    key = %chunk_key,
                                    bytes_saved,
                                    changed_lines,
                                    "CacheBlend emitted selective line delta against KV-cached base block"
                                );
                                output_for_llm = rendered_delta;
                            }
                        }
                    }
                }
                output_for_llm = self.fetch_tracker.record_and_annotate(
                    &tool_call.name,
                    &tool_call.arguments,
                    output_for_llm,
                );
            }
            self.fetch_tracker
                .record_preloaded_screenshot(&tool_call.name, &tool_call.arguments);
        } else if tool_result.output.trim().len() >= 16 {
            let store = crate::vault::store::VaultStore::new(&self.workspace_root);
            let matched_gotchas = store.find_relevant_gotchas(&tool_result.output);
            if !matched_gotchas.is_empty() {
                output_for_llm.push_str("\n\n<universal_learned_gotchas>\n");
                output_for_llm
                    .push_str("  Matching Pitfalls & Verified Fixes from Universal Vault:\n");
                for g in matched_gotchas.iter().take(2) {
                    output_for_llm.push_str(&format!(
                        "  {}\n",
                        g.format_prompt_block().replace('\n', "\n  ")
                    ));
                }
                output_for_llm.push_str("</universal_learned_gotchas>");
            }
        }

        if tool_result.success {
            let seen_skills_vec: Vec<String> = self
                .session_active_skills
                .iter()
                .chain(self.baseline_static_skills.iter().flatten())
                .cloned()
                .collect();
            if let Some((transition_context, newly_inlined_post)) =
                crate::agent::orchestrator::WorkflowRouter::enrich_post_tool_transition_with_seen(
                    &self.workspace_root,
                    &tool_call.name,
                    user_prompt,
                    Some(&seen_skills_vec),
                )
            {
                for sk in newly_inlined_post {
                    self.session_active_skills.insert(sk);
                }
                output_for_llm.push_str("\n\n");
                output_for_llm.push_str(&transition_context);
            }
        }

        if total_reconciled > 0 {
            self.mutations_since_plan_progress = 0;
        } else if had_mutation {
            self.mutations_since_plan_progress =
                self.mutations_since_plan_progress.saturating_add(1);
        }

        if inject_step_grounding || total_reconciled > 0 {
            let suffix = self.build_step_grounding_suffix(
                &tool_call.name,
                &tool_call.arguments,
                effective_verify_ok,
                total_reconciled,
            );
            if !suffix.is_empty() {
                output_for_llm.push_str(&suffix);
            }
        }
        if self.mutations_since_plan_progress >= 8
            && (self.mutations_since_plan_progress == 8
                || self.mutations_since_plan_progress.is_multiple_of(6))
            && !matches!(
                tool_call.name.as_str(),
                "update_progress" | "create_plan" | "power_plan" | "archive_plan"
            )
        {
            let wm =
                crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
            if let Some(summary) = wm.read_active_plan_summary() {
                if let Some(ref active) = summary.active_task {
                    output_for_llm.push_str(&format!(
                        "\n\n<plan_sync_reminder>\n  Active plan has remained at {}/{} completed (`[>] {}`) across {} file mutations without a progress update. Call `update_progress(steps=[...], status=\"completed\")` now for finished steps so live progress stays accurate.\n</plan_sync_reminder>",
                        summary.completed_tasks,
                        summary.total_tasks,
                        active,
                        self.mutations_since_plan_progress
                    ));
                }
            }
        }

        let is_fetch_blocked = output_for_llm.starts_with("<fetch-blocked");
        let obs_hash = crate::context::budget::dedup::hash_str(&output_for_llm);
        let obs_is_diag = output_for_llm.contains("Finished `dev` profile")
            || output_for_llm.contains("Finished `test` profile")
            || output_for_llm.contains("Checking ")
            || output_for_llm.contains("Compiling ");
        let obs_target_path =
            crate::tools::param::opt_path(&tool_call.arguments).map(std::sync::Arc::<str>::from);
        let provenance = crate::agent::types::ObservationProvenance {
            tool_name: std::sync::Arc::<str>::from(tool_call.name.as_str()),
            target_path: obs_target_path,
            content_hash: obs_hash,
            is_diagnostic: obs_is_diag,
        };
        let mut tool_msg =
            Message::tool_result(tool_call.id, tool_call.name.clone(), output_for_llm)
                .with_observation_provenance(provenance);
        if tool_result.success && !is_fetch_blocked && !tool_result.output.starts_with('⏭') {
            let tool_images = crate::agent::subagent::worker::extract_tool_image_attachments(
                &self.workspace_root,
                &tool_call.name,
                &tool_call.arguments,
                Some(&tool_result.output),
            );
            if !tool_images.is_empty() {
                // Enforce a strict global active-image cap across ALL prior tool messages
                // (not just after `kv_watermark_idx`), preventing multi-megabyte base64 PNG
                // accumulation from bloating context >200K tokens and triggering transport timeouts.
                const MAX_ACTIVE_TOOL_IMAGES: usize = 4;
                let mut active_image_budget = tool_images.len();
                tool_msg = tool_msg.with_images(tool_images);
                let mut earliest_pruned_idx: Option<usize> = None;
                for (msg_idx, prev) in self.messages.iter_mut().enumerate().rev() {
                    if prev.role == crate::agent::types::Role::Tool {
                        if let Some(ref imgs) = prev.images {
                            if !imgs.is_empty() {
                                if active_image_budget >= MAX_ACTIVE_TOOL_IMAGES {
                                    let dropped = imgs.len();
                                    prev.images = None;
                                    prev.content.push_str(&format!(
                                        "\n[{} earlier screenshot image(s) detached from active prompt to keep multimodal payload lean; files remain on disk]",
                                        dropped
                                    ));
                                    earliest_pruned_idx = Some(msg_idx);
                                } else {
                                    active_image_budget += imgs.len();
                                }
                            }
                        }
                    }
                }
                if let Some(pruned_idx) = earliest_pruned_idx {
                    self.kv_watermark_idx = self.kv_watermark_idx.min(pruned_idx);
                }
            }
        }
        self.messages.push(tool_msg);

        if inject_step_grounding
            && tool_result.success
            && crate::context::budget::micro_compact::is_mutation_tool(&tool_call.name)
        {
            let micro_metrics = crate::context::budget::MicroCompactor::compact_messages_from(
                &mut self.messages,
                1,
                self.kv_watermark_idx,
            );
            if micro_metrics.tokens_saved_estimate > 0 {
                self.turn_pruned_tokens_saved.fetch_add(
                    micro_metrics.tokens_saved_estimate,
                    std::sync::atomic::Ordering::Relaxed,
                );
                tracing::info!(
                    superseded_reads = micro_metrics.superseded_reads_compacted,
                    duplicate_reads = micro_metrics.duplicate_reads_compacted,
                    mutation_echoes = micro_metrics.mutation_echoes_compacted,
                    search_results = micro_metrics.search_results_compacted,
                    tokens_saved = micro_metrics.tokens_saved_estimate,
                    "Applied semantic micro-compaction after file mutation"
                );
            }
        }

        let is_noop_progress_call =
            tool_call.name == "update_progress" && tool_result.output.contains("(auto-reconciled");
        let caps = crate::tools::concurrency::tool_capabilities(&tool_call.name);
        if !plan_emitted
            && tool_result.success
            && !is_noop_progress_call
            && (tool_call.name.contains("plan")
                || tool_call.name == "update_progress"
                || caps.is_verification()
                || tool_call.arguments.to_string().contains("todo.md"))
        {
            self.emit_current_plan(Some(turn_id), event_sender);
        }

        // Phase-boundary strategic soft compaction: when a verified check or milestone finishes
        // cleanly and utilization sits in the soft band, reclaim uncached suffix tokens cleanly
        // between phases without breaking KV cache prefixes or interrupting mid-edit work.
        let is_passing_test_cmd = caps.is_shell_exec()
            && tool_result.success
            && tool_call
                .arguments
                .get("command")
                .and_then(|v| v.as_str())
                .is_some_and(
                    crate::agent::verification_barrier::TestFreshnessState::is_test_runner_command,
                );
        if tool_result.success && (caps.is_phase_boundary() || is_passing_test_cmd) {
            let (_, _, util_ratio) = self.compactor.peek_utilization(&self.messages);
            let directive =
                self.lifecycle_bus
                    .emit(&crate::agent::lifecycle::LifecycleEvent::PhaseCompleted {
                        workspace_root: &self.workspace_root,
                        session_id: &self.session_id,
                        turn_id,
                        phase_label: &tool_call.name,
                        tests_clean: tool_result.success,
                        utilization_ratio: util_ratio,
                        compaction_config: self.compactor.compaction_config(),
                    });
            if let crate::agent::lifecycle::LifecycleDirective::RequestSoftCompact { reason } =
                directive
            {
                if let Some(m) = self
                    .compactor
                    .compact_phase_boundary(&mut self.messages, self.kv_watermark_idx)
                {
                    let saved = m.tokens_before.saturating_sub(m.tokens_after);
                    if saved > 0 {
                        self.turn_pruned_tokens_saved
                            .fetch_add(saved, std::sync::atomic::Ordering::Relaxed);
                        tracing::info!(
                            phase = %tool_call.name,
                            reason = %reason,
                            tokens_saved = saved,
                            "Applied phase-boundary strategic soft compaction"
                        );
                    }
                }
            }
        }

        self.session_active_categories.clone_from(active_categories);
        self.session_active_mcp_servers
            .clone_from(active_mcp_servers);
        self.session_active_tool_names.clone_from(active_tool_names);

        turn_tool_results.push(tool_result);
        Ok((had_mutation, total_reconciled))
    }

    /// Builds the unified active-step readiness and `update_progress` grounding suffix shared by
    /// both sequential (`finalize_executed_tool`) and parallel (`ExecutionStage::Parallel`) stages.
    pub(crate) fn build_step_grounding_suffix(
        &self,
        last_tool_name: &str,
        last_tool_args: &serde_json::Value,
        last_tool_ok: bool,
        total_reconciled: usize,
    ) -> String {
        if matches!(
            last_tool_name,
            "update_progress" | "create_plan" | "power_plan" | "archive_plan"
        ) {
            return String::new();
        }

        use crate::context::memory::working_memory::{ActiveStepReadiness, WorkingMemory};
        let wm = WorkingMemory::new(&self.workspace_root);
        let has_ui_framework = crate::blocks::seed::ProjectStackInfo::detect(&self.workspace_root)
            .framework
            .is_some();
        let miniblocks_hint = if has_ui_framework {
            " Use `block_search`/`block_scaffold` for UI."
        } else {
            ""
        };
        let readiness = wm.active_step_readiness();
        let static_verify_just_passed = last_tool_ok
            && (last_tool_name == "power_verify"
                || (last_tool_name == "exec_cmd"
                    && last_tool_args
                        .get("command")
                        .or_else(|| last_tool_args.get("cmd"))
                        .and_then(|v| v.as_str())
                        .is_some_and(WorkingMemory::step_requires_static_build_or_lint)));
        let browser_qa_just_ran = last_tool_ok
            && WorkingMemory::tool_performs_browser_qa_check(last_tool_name, last_tool_args);

        if total_reconciled > 0 {
            let rem_hint = wm.format_remaining_tasks_hint();
            if let Some(summary) = wm.read_active_plan_summary() {
                if let Some(ref next_active) = summary.active_task {
                    let next_step_num = summary.completed_tasks.saturating_add(1);
                    let prev_auto_note = if summary.completed_tasks > 0 {
                        format!(
                            "Step #{} already auto-completed [x] (do NOT call `update_progress(step=\"active\")` for it) · ",
                            summary.completed_tasks
                        )
                    } else {
                        format!(
                            "{} substep(s) already auto-completed [x] (do NOT call `update_progress` for already-completed substeps) · ",
                            total_reconciled
                        )
                    };
                    return match readiness {
                        ActiveStepReadiness::DeliverablesReady => format!(
                            "\n\n{}\n[Plan {}/{} · {}Step #{} \"{}\" deliverables on disk — finish wiring or call `update_progress(step=\"active\", status=\"completed\")` before starting step #{}.{}]",
                            rem_hint,
                            summary.completed_tasks,
                            summary.total_tasks,
                            prev_auto_note,
                            next_step_num,
                            next_active,
                            next_step_num.saturating_add(1),
                            miniblocks_hint
                        ),
                        ActiveStepReadiness::AwaitingVerification => format!(
                            "\n\n{}\n[Plan {}/{} · {}Active [>] #{}: \"{}\" — run its build/lint/browser verification, then call `update_progress(step=\"active\", status=\"completed\")`.{}]",
                            rem_hint,
                            summary.completed_tasks,
                            summary.total_tasks,
                            prev_auto_note,
                            next_step_num,
                            next_active,
                            miniblocks_hint
                        ),
                        ActiveStepReadiness::InProgress => format!(
                            "\n\n{}\n[Plan {}/{} · {}Active [>] #{}: \"{}\" — complete this step first, then call `update_progress(step=\"active\", status=\"completed\")` when done.{}]",
                            rem_hint,
                            summary.completed_tasks,
                            summary.total_tasks,
                            prev_auto_note,
                            next_step_num,
                            next_active,
                            miniblocks_hint
                        ),
                    };
                } else if summary.completed_tasks == summary.total_tasks && summary.total_tasks > 0
                {
                    return format!(
                        "\n\n{}\n[Plan {}/{} (100% [x]) — run `power_review` + `power_verify`, then `archive_plan`.]",
                        rem_hint,
                        summary.completed_tasks,
                        summary.total_tasks
                    );
                }
            }
        } else if let Some(summary) = wm.read_active_plan_summary() {
            if let Some(ref active) = summary.active_task {
                let active_step_num = summary.completed_tasks.saturating_add(1);
                if readiness != ActiveStepReadiness::DeliverablesReady
                    && static_verify_just_passed
                    && WorkingMemory::step_requires_static_build_or_lint(active)
                    && !WorkingMemory::step_requires_browser_verification(active)
                {
                    return format!(
                        "\n\n[Verification Check Passed ({}/{}): Static verification command succeeded for active step #{}: \"{}\". If all checks in this step passed, call `update_progress(step=\"active\", status=\"completed\")` NOW before moving to the next step!{}]",
                        active_step_num,
                        summary.total_tasks,
                        active_step_num,
                        active,
                        miniblocks_hint
                    );
                }
                if readiness != ActiveStepReadiness::DeliverablesReady
                    && browser_qa_just_ran
                    && WorkingMemory::step_requires_browser_verification(active)
                {
                    return format!(
                        "\n\n[Browser QA Check Completed ({}/{}): Browser inspection ran for active step #{}: \"{}\". If all layout/viewport/interactive checks required by this step passed with zero defects, call `update_progress(step=\"active\", status=\"completed\")` NOW before moving to the next step; otherwise fix any detected issues first!{}]",
                        active_step_num,
                        summary.total_tasks,
                        active_step_num,
                        active,
                        miniblocks_hint
                    );
                }
                return match readiness {
                    ActiveStepReadiness::DeliverablesReady => format!(
                        "\n\n[MANDATORY STEP CHECKPOINT ({}/{}): Primary deliverables for active step #{} (\"{}\") are on disk. If step #{} still needs any remaining wiring/imports/data edits, finish them first; otherwise call `update_progress(step=\"active\", status=\"completed\")` NOW BEFORE creating or editing files for step #{} (never defer `update_progress` calls to the end)!{}]",
                        active_step_num,
                        summary.total_tasks,
                        active_step_num,
                        active,
                        active_step_num,
                        active_step_num.saturating_add(1),
                        miniblocks_hint
                    ),
                    ActiveStepReadiness::AwaitingVerification => format!(
                        "\n\n[Active Step ({}/{}): [>] \"{}\". File deliverables are on disk, and this step also requires runtime build/lint/browser verification — run the verification checks in this step now, then call `update_progress(step=\"active\", status=\"completed\")` once verified.{}]",
                        active_step_num,
                        summary.total_tasks,
                        active,
                        miniblocks_hint
                    ),
                    ActiveStepReadiness::InProgress => format!(
                        "\n\n[Active Step ({}/{}): [>] \"{}\". Complete this step's remaining work and call `update_progress(step=\"active\", status=\"completed\")` immediately once this step is finished BEFORE starting the next step (never defer `update_progress` calls to the end).{}]",
                        active_step_num,
                        summary.total_tasks,
                        active,
                        miniblocks_hint
                    ),
                };
            }
        }

        String::new()
    }
}

/// Formats a compact `SkillActivity` `(skills, detail)` pair for `vault_gotcha_add` so full
/// multi-sentence error prose never explodes the TUI skill badge row.
pub(super) fn format_gotcha_skill_activity(
    arguments: &serde_json::Value,
) -> (Vec<String>, Option<String>) {
    let scope = arguments
        .get("context_scope")
        .and_then(|v| v.as_str())
        .map(crate::vault::models::sanitize_skill_name)
        .filter(|s| !s.is_empty());
    let badge = match scope {
        Some(s) => format!("gotcha:{s}"),
        None => "gotcha".to_string(),
    };
    let trigger_summary = arguments
        .get("trigger")
        .and_then(|v| v.as_str())
        .map(|raw| {
            let single_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            if single_line.chars().count() > 72 {
                let mut truncated: String = single_line.chars().take(71).collect();
                truncated.push('…');
                truncated
            } else {
                single_line
            }
        })
        .filter(|s| !s.is_empty());
    (vec![badge], trigger_summary)
}

#[cfg(test)]
mod gotcha_activity_tests {
    use super::*;

    #[test]
    fn test_minitest8_vault_gotcha_add_emits_compact_scope_badge_and_truncated_detail() {
        let args = serde_json::json!({
            "context_scope": "vite,react,react-router",
            "trigger": "Blank page in a Vite React app with console error \"Cannot destructure property 'basename' from null or undefined value\" or \"An error occurred in the <Link> component\""
        });
        let (skills, detail) = format_gotcha_skill_activity(&args);
        assert_eq!(skills, vec!["gotcha:vite-react-react-router".to_string()]);
        let det = detail.expect("expected truncated detail");
        assert!(det.chars().count() <= 72, "detail too long: {det}");
        assert!(det.ends_with('…'));
        assert!(det.starts_with("Blank page in a Vite React app"));
    }
}
