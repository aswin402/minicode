//! Dynamic context matching, progressive disclosure prompt assembly, and skill bundles for [`VaultStore`].

use super::*;
use crate::vault::builtin::get_all_builtin_bundles;
use crate::vault::models::{
    sanitize_skill_name, Result, SkillKind, SkillScope, VaultBundle, VaultError, VaultSkill,
};
use std::fs;
use std::path::Path;

impl VaultStore {
    // =========================================================================
    // Dynamic Context Matching & Prompt Assembly Engine (Zero-Hardcoding)
    // =========================================================================

    /// Scans workspace manifests and configuration files to extract a normalized set of technology package tokens.
    /// Delegates to [`WorkspaceProfile::extract_stack_tokens`] so manifest rules remain unified across the engine.
    pub fn detect_workspace_package_tokens(&self) -> std::collections::HashSet<String> {
        crate::context::workspace_profile::WorkspaceProfile::extract_stack_tokens(
            &self.workspace_root,
        )
    }

    /// Evaluates if a skill matches the workspace stack via pure set-theoretic inclusion
    /// ($S_{\text{id}}(d) \subseteq T_{\text{pkg}}$) in [`crate::vault::ranking::matches_stack_set_inclusion`].
    pub fn matches_skill_to_stack(
        &self,
        skill: &VaultSkill,
        stack_tokens: &std::collections::HashSet<String>,
    ) -> bool {
        crate::vault::ranking::matches_stack_set_inclusion(skill, stack_tokens)
    }

    /// Synchronizes workspace-applicable skills into `minikit.json` (`active_skills`)
    /// using differential set algebra:
    /// $$U = (M_{\text{prev}} \setminus A_{\text{prev}}) \cup D_{\text{installed}}, \qquad M_{\text{now}} = (U \cup A_{\text{now}}) \setminus \text{Deleted}$$
    /// Preserves all user-pinned skills (regardless of category) while automatically pruning stale
    /// auto-detected skills when dependencies or files are removed from the workspace.
    pub fn sync_project_active_skills<P: AsRef<Path>>(&self, workspace_files: &[P]) -> Vec<String> {
        let all_skills = self.list_all_skills();
        let stack_tokens = self.detect_workspace_package_tokens();
        let deleted = self.load_deleted_skills();
        let unloaded = Self::read_tombstone_set(&self.project_unloaded_skills_file());
        let project_skills_dir = self.project_skills_dir();
        let dot_skills_dir = self.workspace_root.join(crate::constants::SKILLS_DIR_NAME);

        let manifest_prev: std::collections::HashSet<String> =
            self.get_manifest_active_skills().into_iter().collect();
        let auto_ledger_path = self.project_auto_skills_file();
        let auto_prev = Self::read_tombstone_set(&auto_ledger_path);

        // User-pinned set: anything previously in manifest that wasn't merely auto-synced
        let mut user_pinned: std::collections::BTreeSet<String> = manifest_prev
            .difference(&auto_prev)
            .filter(|name| !deleted.contains(*name) && !unloaded.contains(*name))
            .cloned()
            .collect();

        let code_workspace_files: Vec<&Path> = workspace_files
            .iter()
            .map(AsRef::as_ref)
            .filter(|p| {
                let rel = p.strip_prefix(&self.workspace_root).unwrap_or(p);
                let rel_str = rel.to_string_lossy();
                let clean = rel_str.trim_start_matches("./");
                let ext = rel
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                !clean.starts_with("minikit_docs/")
                    && !clean.starts_with(".minicode/")
                    && !clean.starts_with(".git/")
                    && !matches!(ext.as_str(), "md" | "mdx" | "markdown" | "txt" | "lock")
            })
            .collect();

        let mut auto_now: std::collections::HashSet<String> = std::collections::HashSet::new();

        for skill in &all_skills {
            let lower = skill.name.to_lowercase();
            let is_ondisk_doc = skill.kind() == SkillKind::Core
                || lower.starts_with("minikit-")
                || lower.starts_with("pkg-")
                || skill.path.as_ref().is_some_and(|p| {
                    p.components()
                        .any(|c| matches!(c.as_os_str().to_str(), Some("packages" | "core")))
                });
            if is_ondisk_doc {
                continue;
            }

            let installed_on_disk = project_skills_dir.join(&skill.name).is_dir()
                || project_skills_dir
                    .join(format!("{}.md", skill.name))
                    .is_file()
                || dot_skills_dir.join(&skill.name).is_dir()
                || dot_skills_dir.join(format!("{}.md", skill.name)).is_file();

            if installed_on_disk {
                user_pinned.insert(lower.clone());
            }

            // Persistent workspace auto-sync pins:
            // 1. Standing `always_apply` invariants,
            // 2. Exact stack dependency set-inclusion (`S_id(d) \subseteq T_pkg`),
            // 3. Language/framework `Reference` or `Runtime` manuals matched by real source-code files
            //    (excluding episodic `Workflow` skills, which activate dynamically per-turn via BM25F).
            let stack_matched = skill.frontmatter.category.as_deref() != Some("efficiency")
                && crate::vault::ranking::matches_stack_set_inclusion(skill, &stack_tokens);
            let reference_glob_matched =
                matches!(skill.kind(), SkillKind::Reference | SkillKind::Runtime)
                    && skill.frontmatter.when_repo_state.is_empty()
                    && crate::vault::ranking::compute_file_glob_specificity(
                        skill,
                        &self.workspace_root,
                        &code_workspace_files,
                    ) > 0.0;
            let auto_matched =
                skill.frontmatter.always_apply || stack_matched || reference_glob_matched;

            if auto_matched && !deleted.contains(&lower) && !unloaded.contains(&lower) {
                auto_now.insert(lower);
            }
        }

        let mut desired: std::collections::BTreeSet<String> = user_pinned;
        for s in &auto_now {
            desired.insert(s.clone());
        }

        let has_manifest = ["minikit.json", "minicode.json"]
            .into_iter()
            .any(|name| self.workspace_root.join(name).exists());
        if has_manifest
            || auto_ledger_path.exists()
            || !workspace_files.is_empty()
            || !stack_tokens.is_empty()
        {
            let _ = Self::write_tombstone_set(&auto_ledger_path, &auto_now);
        }

        let desired_vec: Vec<String> = desired.into_iter().collect();
        let _ = self.mutate_manifest_active_skills(|arr| {
            let current: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_lowercase()))
                .collect();
            if current == desired_vec {
                false
            } else {
                *arr = desired_vec
                    .iter()
                    .map(|s| serde_json::Value::String(s.clone()))
                    .collect();
                true
            }
        });

        desired_vec
    }

    fn matches_declared_repo_state(
        skill: &VaultSkill,
        repo_state: Option<crate::agent::orchestrator::RepoState>,
    ) -> Option<bool> {
        if skill.frontmatter.when_repo_state.is_empty() {
            return None;
        }
        let rs = repo_state?;
        let state_slug = match rs {
            crate::agent::orchestrator::RepoState::FreshWorkspace => "fresh",
            crate::agent::orchestrator::RepoState::DocsOnly => "docs_only",
            crate::agent::orchestrator::RepoState::ExistingCodebase => "existing",
        };
        Some(
            skill
                .frontmatter
                .when_repo_state
                .iter()
                .any(|w| w.trim().eq_ignore_ascii_case(state_slug)),
        )
    }

    fn match_from_loaded_skills<P: AsRef<Path>>(
        &self,
        all_skills: &[VaultSkill],
        stack_tokens: &std::collections::HashSet<String>,
        prompt: Option<&str>,
        session_objective: Option<&str>,
        active_files: &[P],
    ) -> Vec<VaultSkill> {
        let (repo_state, _, _) =
            crate::agent::orchestrator::WorkflowRouter::scan_repository_state(&self.workspace_root);
        let telemetry = self.load_skill_telemetry();
        let corpus = crate::vault::ranking::SkillCorpusIndex::build(all_skills);
        corpus
            .rank_all(
                &self.workspace_root,
                stack_tokens,
                Some(repo_state),
                prompt,
                session_objective,
                active_files,
                self.available_tools.as_ref(),
                self.active_tools.as_ref(),
                Some(&telemetry),
            )
            .into_iter()
            .map(|cand| cand.skill)
            .collect()
    }

    /// Matches skills for the current context (stack tokens, active files, user prompt, and session objective)
    /// using multi-field BM25F + set-theoretic stack & glob specificity ranking.
    pub fn match_skills_for_context<P: AsRef<Path>>(
        &self,
        prompt: Option<&str>,
        session_objective: Option<&str>,
        active_files: &[P],
    ) -> Vec<VaultSkill> {
        let all_skills = self.list_all_skills();
        let stack_tokens = self.detect_workspace_package_tokens();
        self.match_from_loaded_skills(
            &all_skills,
            &stack_tokens,
            prompt,
            session_objective,
            active_files,
        )
    }

    /// Resolves the specific domain and workflow skills actively matched for this turn
    /// via BM25F corpus ranking + stack inclusion + glob specificity + live tool capability gating.
    pub fn resolve_turn_active_skills<P: AsRef<Path>>(
        &self,
        prompt: &str,
        session_objective: Option<&str>,
        active_files: &[P],
    ) -> Vec<String> {
        let all_skills = self.list_all_skills();
        if all_skills.is_empty() {
            return Vec::new();
        }
        let stack_tokens = self.detect_workspace_package_tokens();
        let (repo_state, _, _) =
            crate::agent::orchestrator::WorkflowRouter::scan_repository_state(&self.workspace_root);
        let telemetry = self.load_skill_telemetry();
        let corpus = crate::vault::ranking::SkillCorpusIndex::build(&all_skills);
        corpus
            .rank_all(
                &self.workspace_root,
                &stack_tokens,
                Some(repo_state),
                Some(prompt),
                session_objective,
                active_files,
                self.available_tools.as_ref(),
                self.active_tools.as_ref(),
                Some(&telemetry),
            )
            .into_iter()
            .filter(|cand| {
                // Global `always_apply` baseline skills are already present in the static prompt;
                // only report them in turn-level `SkillActivity` when directly queried in `prompt`.
                if cand.skill.frontmatter.always_apply && cand.prompt_bm25 < 3.0 {
                    return false;
                }
                let domain_grounded = cand.matched_stack
                    || (cand.glob_specificity > 0.0
                        && (cand.skill.is_active_in_project || cand.lexical_score >= 1.8));
                matches!(
                    cand.skill.kind(),
                    SkillKind::Runtime | SkillKind::Reference | SkillKind::Workflow
                ) && (cand.lexical_score >= 2.8 || domain_grounded)
                    && cand.total_score >= 4.5
            })
            .take(4)
            .map(|cand| cand.skill.name)
            .collect()
    }

    /// Formats progressive agent prompt context using Anthropic/Hermes 3-Level Progressive Disclosure:
    /// - Level 1: Compact metadata index (`name`, `description`, `path` / `triggers`) for local package references and available vault skills.
    /// - Level 2: Full guidelines for concise active stack/workflow skills within a bounded token budget; executive summary + on-demand pointer (`vault_show` / `read_file`) for large skill manuals.
    /// - Level 3: Bundled `scripts/`, `references/`, and `assets/` paths surfaced for on-demand inspection.
    pub fn format_prompt_skills_context<P: AsRef<Path>>(
        &self,
        prompt: Option<&str>,
        session_objective: Option<&str>,
        active_files: &[P],
    ) -> String {
        let max_inline_skill_chars = crate::constants::VAULT_MAX_INLINE_SKILL_CHARS;
        let total_level2_budget_chars = prompt
            .map_or(crate::constants::VAULT_STATIC_LEVEL2_BUDGET_CHARS, |_| {
                crate::constants::VAULT_DYNAMIC_LEVEL2_BUDGET_CHARS
            });
        let executive_summary_chars = crate::constants::VAULT_EXECUTIVE_SUMMARY_CHARS;

        let all_skills = self.list_all_skills();
        if all_skills.is_empty() {
            return String::new();
        }

        let stack_tokens = self.detect_workspace_package_tokens();
        let telemetry = self.load_skill_telemetry();
        let matched = self.match_from_loaded_skills(
            &all_skills,
            &stack_tokens,
            prompt,
            session_objective,
            active_files,
        );
        let matched_names: std::collections::HashSet<String> =
            matched.iter().map(|s| s.name.to_lowercase()).collect();

        let mut out = String::new();
        let mut used_level2_chars: usize = 0;

        // 1. Core Project Invariants & Specifications (Authoritative)
        let max_core_spec_inline_chars = crate::constants::VAULT_MAX_CORE_SPEC_INLINE_CHARS;
        let core_specs: Vec<_> = matched
            .iter()
            .filter(|s| s.kind() == SkillKind::Core)
            .collect();
        if !core_specs.is_empty() {
            out.push_str("\n# Core Project Invariants & Specifications (Authoritative):\n");
            out.push_str("The following project specifications define the non-negotiable contract and architecture for this workspace:\n\n");
            for s in core_specs {
                let body = s.instructions.trim();
                if body.len() <= max_core_spec_inline_chars {
                    out.push_str(&format!("## Core Spec: `{}`\n{}\n\n", s.name, body));
                } else {
                    let cutoff = body.floor_char_boundary(max_core_spec_inline_chars);
                    let path_hint = s
                        .path
                        .as_ref()
                        .and_then(|p| {
                            p.strip_prefix(&self.workspace_root)
                                .ok()
                                .or(Some(p.as_path()))
                        })
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| format!("{}.md", s.name));
                    out.push_str(&format!(
                        "## Core Spec: `{}`\n{}\n\n> Full specification continues in `{}` — call `read_file(\"{}\")` to inspect remaining sections.\n\n",
                        s.name,
                        body[..cutoff].trim(),
                        path_hint,
                        path_hint
                    ));
                }
            }
        }

        // Helper to determine if a Reference skill is an on-disk `minikit_docs/packages/<pkg>.md` manual
        let is_package_manual = |s: &VaultSkill| -> bool {
            s.kind() == SkillKind::Reference
                && s.path
                    .as_ref()
                    .is_some_and(|p| p.components().any(|c| c.as_os_str() == "packages"))
                && s.instructions.len() > crate::constants::VAULT_PACKAGE_MANUAL_MIN_CHARS
        };

        // 2, 3 & 4. Unified Progressive Level-2 Budget across Runtime, Reference & Workflow Skills
        for (kind, heading, subheading) in [
            (
                SkillKind::Runtime,
                "\n# Project Architecture & Runtime Workflow Conventions:\n",
                "The workspace runtime conventions are active. Adhere strictly to these patterns:\n\n",
            ),
            (
                SkillKind::Reference,
                "\n# Active Technology & Methodology Skills:\n",
                "The following domain skills are actively applied to this workspace/task. Adhere strictly to their guidelines and invariants:\n\n",
            ),
            (
                SkillKind::Workflow,
                "\n# Active Procedural & Behavioral Skills:\n",
                "The following engineering methodologies govern execution quality for this workspace:\n\n",
            ),
        ] {
            let group: Vec<_> = matched
                .iter()
                .filter(|s| s.kind() == kind && !is_package_manual(s))
                .collect();

            if !group.is_empty() {
                out.push_str(heading);
                out.push_str(subheading);
                for skill in group {
                    let rendered = skill.render_instructions(&self.workspace_root);
                    let body = rendered.trim();
                    let bundled = skill.discover_bundled_resources();
                    let bundled_line = Self::format_bundled_resources_line(
                        &skill.name,
                        body,
                        prompt,
                        &bundled,
                    );

                    let is_fork =
                        skill.frontmatter.context_mode() == crate::vault::models::SkillContextMode::Fork;
                    let stale_line = telemetry
                        .get(&skill.name.to_ascii_lowercase())
                        .filter(|st| st.is_degraded())
                        .map(|st| {
                            format!(
                                "\n> ⚠ Stale-Skill Telemetry ({} fail, {} heal, {} clean pass): verify these instructions against the current codebase and surgically patch via `vault_update(name=\"{}\", search_block=..., replace_block=...)` if outdated.\n",
                                st.verify_failures,
                                st.verify_after_heal,
                                st.verify_first_pass,
                                skill.name
                            )
                        })
                        .unwrap_or_default();

                    if !is_fork
                        && body.len() <= max_inline_skill_chars
                        && used_level2_chars.saturating_add(body.len()) <= total_level2_budget_chars
                    {
                        used_level2_chars = used_level2_chars.saturating_add(body.len());
                        out.push_str(&format!(
                            "## Skill `{}` ({})\n_{}_{}{}\n\n{}\n\n",
                            skill.name,
                            skill.category(),
                            skill.description,
                            bundled_line,
                            stale_line,
                            body
                        ));
                    } else if !is_fork
                        && used_level2_chars.saturating_add(executive_summary_chars)
                            <= total_level2_budget_chars.saturating_mul(2)
                    {
                        let preview_end = body
                            .char_indices()
                            .take_while(|(idx, _)| *idx < executive_summary_chars)
                            .last()
                            .map(|(idx, ch)| idx + ch.len_utf8())
                            .unwrap_or(0);
                        let preview = body[..preview_end].trim();
                        used_level2_chars = used_level2_chars.saturating_add(preview.len());
                        let path_hint = skill
                            .path
                            .as_ref()
                            .and_then(|p| {
                                p.strip_prefix(&self.workspace_root)
                                    .ok()
                                    .or(Some(p.as_path()))
                            })
                            .map(|p| format!(" or `read_file(\"{}\")`", p.display()))
                            .unwrap_or_default();
                        let section_toc: Vec<String> =
                            crate::vault::evaluator::overlap::split_markdown_sections(body)
                                .into_iter()
                                .map(|s| format!("`{}`", s.heading))
                                .take(12)
                                .collect();
                        let toc_line = if section_toc.len() >= 2 {
                            format!(
                                "\n> Available sections (load any via `vault_show(name=\"{}\", section=\"<heading>\")`): {}\n",
                                skill.name,
                                section_toc.join(", ")
                            )
                        } else {
                            String::new()
                        };
                        out.push_str(&format!(
                            "## Skill `{}` ({} | domain: {}) [Progressive Level-2 Summary]\n_{}_{}{}\n\n{}{}\n> Full specification available on-demand via `vault_show(\"{}\")`{}.\n\n",
                            skill.name,
                            skill.category(),
                            skill.domain_family(),
                            skill.description,
                            bundled_line,
                            stale_line,
                            preview,
                            toc_line,
                            skill.name,
                            path_hint
                        ));
                    } else {
                        let fork_hint = if is_fork {
                            let role = skill.frontmatter.agent.as_deref().unwrap_or("scout");
                            format!(
                                " [context: fork -> `delegate_task(role=\"{}\", load_skills=[\"{}\"])`]",
                                role, skill.name
                            )
                        } else {
                            format!(" [load: `vault_show(\"{}\")`]", skill.name)
                        };
                        out.push_str(&format!(
                            "• **`{}`** ({}) — {}{}\n",
                            skill.name,
                            skill.category(),
                            skill.description,
                            fork_hint
                        ));
                    }
                }
                out.push('\n');
            }
        }

        // 5. Local Package References & Continuous Learning Protocol (Level 1 Index -> Level 3 On-Demand)
        let package_manuals: Vec<_> = matched.iter().filter(|s| is_package_manual(s)).collect();
        if !package_manuals.is_empty() {
            out.push_str("\n# Local Package References & Self-Improving Knowledge Base:\n");
            out.push_str("Installed Workspace Package Manuals (inspect on-demand via `read_file` or `vault_show(name)`):\n");
            for pkg in package_manuals {
                let rel_path = pkg
                    .path
                    .as_ref()
                    .and_then(|p| p.strip_prefix(&self.workspace_root).ok())
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| format!("minikit_docs/packages/{}.md", pkg.name));
                out.push_str(&format!(
                    "  • `{}` (`{}`): {}\n",
                    pkg.name, rel_path, pkg.description
                ));
            }
            out.push('\n');
        }

        // Section 6: Ecosystem-Scoped Semantic Directory of Available Skills (Level 1 Metadata Index)
        let mut by_category: std::collections::BTreeMap<String, Vec<(String, String)>> =
            std::collections::BTreeMap::new();
        let mut hidden_foreign_refs = 0usize;
        for s in all_skills
            .into_iter()
            .filter(|s| !matched_names.contains(&s.name.to_lowercase()))
        {
            if !crate::vault::ranking::is_capability_eligible(
                &s,
                self.available_tools.as_ref(),
                self.active_tools.as_ref(),
            ) {
                continue;
            }
            // Omit disjoint foreign-stack (and undetected fresh-workspace) API Reference cheatsheets
            // from the static prompt so the catalog can scale cleanly with zero token bloat while
            // staying 100% auto-activatable via BM25F and searchable via `vault_search`.
            if s.kind() == SkillKind::Reference {
                let id_tokens = crate::vault::ranking::extract_skill_identifier_tokens(&s.name);
                let omit_reference = stack_tokens.is_empty()
                    || (!id_tokens.is_empty()
                        && id_tokens.iter().all(|tok| !stack_tokens.contains(tok)));
                if omit_reference {
                    hidden_foreign_refs += 1;
                    continue;
                }
            }
            let short_desc = crate::utils::strings::truncate_chars(&s.description, 56).to_string();
            by_category
                .entry(s.category().to_lowercase())
                .or_default()
                .push((s.name, short_desc));
        }

        if !by_category.is_empty() || hidden_foreign_refs > 0 {
            out.push_str("# Available Domain Skills in Vault:\n");
            out.push_str("<available_skills>\n");
            const MAX_REPS_PER_CAT: usize = 3;
            let mut omitted_overflow = 0usize;
            for (cat, mut items) in by_category {
                items.sort_by(|a, b| a.0.cmp(&b.0));
                let total_in_cat = items.len();
                let overflow = total_in_cat.saturating_sub(MAX_REPS_PER_CAT);
                omitted_overflow += overflow;
                let formatted: Vec<String> = items
                    .into_iter()
                    .take(MAX_REPS_PER_CAT)
                    .map(|(name, desc)| format!("`{}` ({})", name, desc))
                    .collect();
                if overflow > 0 {
                    out.push_str(&format!(
                        "  • {} ({}): {} (+{} more via `vault_search`)\n",
                        cat,
                        total_in_cat,
                        formatted.join("; "),
                        overflow
                    ));
                } else {
                    out.push_str(&format!(
                        "  • {} ({}): {}\n",
                        cat,
                        total_in_cat,
                        formatted.join("; ")
                    ));
                }
            }
            if hidden_foreign_refs > 0 || omitted_overflow > 0 {
                out.push_str(&format!(
                    "  • cross-stack-references ({} foreign refs, {} overflow workflows omitted for low-dilution Zone-1): auto-compiled per turn or query via `vault_search(query=\"...\")`\n",
                    hidden_foreign_refs, omitted_overflow
                ));
            }
            out.push_str("</available_skills>\n");
            out.push_str("<skills_guidance>\n");
            out.push_str("Relevant skill sections are auto-compiled per turn with overlap suppression. Call `vault_show(name=\"<skill>\", section=\"<heading>\")` for surgical section drilldown, `vault_show(name=\"<skill>\", file_path=\"references/...\")` for Level-3 bundled resources, or pass `load_skills: [\"<skill>\"]` to `delegate_task` for isolated subagent execution.\n");
            out.push_str("</skills_guidance>\n\n");
        }

        out
    }

    /// Collects the lowercase skill names that are actually inlined in full into the static baseline system prompt
    /// within `VAULT_STATIC_LEVEL2_BUDGET_CHARS`.
    #[must_use]
    pub fn collect_baseline_inlined_skill_names(&self) -> Vec<String> {
        let max_inline_skill_chars = crate::constants::VAULT_MAX_INLINE_SKILL_CHARS;
        let total_budget = crate::constants::VAULT_STATIC_LEVEL2_BUDGET_CHARS;
        let all_skills = self.list_all_skills();
        let stack_tokens = self.detect_workspace_package_tokens();
        let (_, mut workspace_files, doc_files) =
            crate::agent::orchestrator::WorkflowRouter::scan_repository_state(&self.workspace_root);
        workspace_files.extend(doc_files);
        let matched =
            self.match_from_loaded_skills(&all_skills, &stack_tokens, None, None, &workspace_files);

        let mut used = 0usize;
        let mut inlined = Vec::new();
        for kind in [
            SkillKind::Runtime,
            SkillKind::Reference,
            SkillKind::Workflow,
        ] {
            for skill in matched.iter().filter(|s| s.kind() == kind) {
                let body_len = skill.instructions.trim().len();
                let is_fork = skill.frontmatter.context_mode()
                    == crate::vault::models::SkillContextMode::Fork;
                if !is_fork
                    && body_len <= max_inline_skill_chars
                    && used.saturating_add(body_len) <= total_budget
                {
                    used = used.saturating_add(body_len);
                    inlined.push(skill.name.to_lowercase());
                }
            }
        }
        inlined
    }

    /// Formats dynamic turn-level skill activations and returns `(rendered_block, newly_inlined_skill_names)`
    /// so `AgentLoop` can record newly inlined skills into `session_active_skills` and never re-dump them
    /// on subsequent turns.
    pub fn format_dynamic_turn_skills_with_names<P: AsRef<Path>>(
        &self,
        prompt: Option<&str>,
        session_objective: Option<&str>,
        active_files: &[P],
        exclude_skills: &[String],
    ) -> Option<(String, Vec<String>)> {
        let max_inline_skill_chars = crate::constants::VAULT_MAX_INLINE_SKILL_CHARS;
        let total_dynamic_budget = crate::constants::VAULT_DYNAMIC_LEVEL2_BUDGET_CHARS;

        let all_skills = self.list_all_skills();
        if all_skills.is_empty() {
            return None;
        }
        let stack_tokens = self.detect_workspace_package_tokens();
        let (repo_state, _, _) =
            crate::agent::orchestrator::WorkflowRouter::scan_repository_state(&self.workspace_root);

        let mut exclude_set: std::collections::HashSet<String> =
            exclude_skills.iter().map(|s| s.to_lowercase()).collect();

        if exclude_set.is_empty() {
            for name in self.collect_baseline_inlined_skill_names() {
                exclude_set.insert(name);
            }
        }

        let telemetry = self.load_skill_telemetry();
        let corpus = crate::vault::ranking::SkillCorpusIndex::build(&all_skills);
        let partition = corpus.partition_turn_skills(
            &self.workspace_root,
            &stack_tokens,
            Some(repo_state),
            prompt,
            session_objective,
            active_files,
            &exclude_set,
            self.available_tools.as_ref(),
            self.active_tools.as_ref(),
            Some(&telemetry),
            max_inline_skill_chars,
            total_dynamic_budget,
        );

        if partition.inline_skills.is_empty() && partition.candidate_slate.is_empty() {
            return None;
        }

        let mut newly_inlined_names = Vec::new();
        let mut out = String::from("<auto_activated_skills>\n");
        out.push_str("  Hermes Progressive Skill Intelligence Activated (Section-Compiled):\n");
        let section_util = crate::vault::compiler::SectionUtilityStore::load(&self.workspace_root);
        let compile_query = [prompt.unwrap_or(""), session_objective.unwrap_or("")]
            .join(" ")
            .trim()
            .to_string();
        let mut active_compiled_section_keys: Vec<String> = Vec::new();
        let mut used_dynamic_chars = 0usize;

        // Pull up to 3 high-confidence non-fork complementary skills BEFORE whole-skill slate
        // deduplication so `SkillCompiler::compile_brief` performs fine-grained *section-level*
        // MMR deduplication across related specialists (e.g. `frontend-design` + `ui-audit-and-anti-slop`
        // + `better-interface` + `web-motion-and-3d`) without discarding unique anti-slop or motion sections.
        let complementary_non_fork: Vec<VaultSkill> = partition
            .candidate_slate
            .iter()
            .filter(|c| {
                c.confidence >= 0.48
                    && c.skill.frontmatter.context_mode()
                        != crate::vault::models::SkillContextMode::Fork
            })
            .take(3)
            .map(|c| c.skill.clone())
            .collect();

        // Deduplicate candidate slate via TF-IDF cosine orthogonality for the compact menu below.
        let orthogonal_slate = crate::vault::compiler::SkillCompiler::deduplicate_candidate_slate(
            partition.candidate_slate,
            5,
        );

        if !partition.inline_skills.is_empty() {
            out.push_str("  BM25F High-Confidence Active Skills (section-compiled with MMR overlap suppression):\n");
            for cand in &partition.inline_skills {
                let skill = &cand.skill;
                newly_inlined_names.push(skill.name.to_lowercase());
                let conf_pct = (cand.confidence * 100.0).round() as usize;
                out.push_str(&format!(
                    "  • Skill `{}` ({} | relevance: {}%): {}\n",
                    skill.name,
                    skill.category(),
                    conf_pct,
                    skill.description
                ));
                if let Some(stats) = telemetry.get(&skill.name.to_ascii_lowercase()) {
                    if stats.is_degraded() {
                        out.push_str(&format!(
                            "    ⚠ Stale-Skill Telemetry ({} fail, {} heal, {} clean pass): verify these instructions against the current codebase and surgically patch via `vault_update(name=\"{}\", search_block=..., replace_block=...)` if outdated.\n",
                            stats.verify_failures,
                            stats.verify_after_heal,
                            stats.verify_first_pass,
                            skill.name
                        ));
                    }
                }
                let bundled = skill.discover_bundled_resources();
                if !bundled.is_empty() {
                    let skill_dir = skill.base_dir(&self.workspace_root);
                    out.push_str(&format!(
                        "    Bundled Level-3 Resources in `{}` (read via `vault_show(name=\"{}\", file_path=\"...\")`): {}\n",
                        skill_dir.display(),
                        skill.name,
                        bundled.join(", ")
                    ));
                }
                let remaining = total_dynamic_budget.saturating_sub(used_dynamic_chars);
                let allowed_for_this = max_inline_skill_chars.min(remaining.max(1_200));
                let mut compile_pool = Vec::with_capacity(1 + complementary_non_fork.len());
                compile_pool.push(skill.clone());
                for extra in &complementary_non_fork {
                    if !extra.name.eq_ignore_ascii_case(&skill.name) {
                        compile_pool.push(extra.clone());
                    }
                }
                let brief = crate::vault::compiler::SkillCompiler::compile_brief(
                    &self.workspace_root,
                    &compile_pool,
                    &compile_query,
                    allowed_for_this,
                    10,
                    Some(&section_util),
                );
                if !brief.is_empty() {
                    active_compiled_section_keys.extend(brief.section_keys());
                    used_dynamic_chars = used_dynamic_chars.saturating_add(brief.total_chars);
                    if brief.suppressed_duplicates > 0 {
                        out.push_str(&format!(
                            "    Compiled Task-Relevant Sections ({} overlapping duplicate sections suppressed via MMR):\n",
                            brief.suppressed_duplicates
                        ));
                    } else {
                        out.push_str("    Compiled Task-Relevant Sections:\n");
                    }
                    for sec in &brief.selected_sections {
                        if sec.skill_name.eq_ignore_ascii_case(&skill.name) {
                            out.push_str(&format!("      ## {}\n", sec.heading));
                        } else {
                            out.push_str(&format!(
                                "      ## [{} # {}]\n",
                                sec.skill_name, sec.heading
                            ));
                        }
                        for line in sec.body.lines() {
                            let trimmed = line.trim();
                            if !trimmed.is_empty() && !trimmed.starts_with("---") {
                                out.push_str(&format!("      {}\n", trimmed));
                            }
                        }
                    }
                    if !brief.deferred_pointers.is_empty() {
                        out.push_str(&format!(
                            "      > [Selective Sections Omitted: inspect any via `vault_show(name=\"{}\", section=\"<heading>\")`: {}]\n",
                            skill.name,
                            brief
                                .deferred_pointers
                                .iter()
                                .take(5)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                } else {
                    out.push_str("    Guidelines & Invariants:\n");
                    let rendered = skill.render_instructions(&self.workspace_root);
                    let trimmed_body = rendered.trim();
                    let end =
                        trimmed_body.floor_char_boundary(allowed_for_this.min(trimmed_body.len()));
                    used_dynamic_chars = used_dynamic_chars.saturating_add(end);
                    for line in trimmed_body[..end].lines() {
                        let trimmed = line.trim();
                        if !trimmed.is_empty() && !trimmed.starts_with("---") {
                            out.push_str(&format!("      {}\n", trimmed));
                        }
                    }
                }
                out.push('\n');
            }
        }

        if !orthogonal_slate.is_empty() {
            out.push_str("  Orchestrator Orthogonal Candidate Skill Slate (overlap-filtered; load section-only or isolate in MiniPub):\n");
            for cand in &orthogonal_slate {
                let skill = &cand.skill;
                let conf_pct = (cand.confidence * 100.0).round() as usize;
                let bundled = skill.discover_bundled_resources();
                let res_note = if bundled.is_empty() {
                    String::new()
                } else {
                    format!(" [resources: {}]", bundled.join(", "))
                };
                let degraded_note = telemetry
                    .get(&skill.name.to_ascii_lowercase())
                    .filter(|st| st.is_degraded())
                    .map(|st| {
                        format!(
                            " [stale telemetry: {} fail/{} clean — verify & patch via `vault_update` if outdated]",
                            st.verify_failures, st.verify_first_pass
                        )
                    })
                    .unwrap_or_default();
                if skill.frontmatter.context_mode() == crate::vault::models::SkillContextMode::Fork
                {
                    let role = skill.frontmatter.agent.as_deref().unwrap_or("scout");
                    out.push_str(&format!(
                        "  • `{}` ({} | {}% | context: fork): {}{}{} -> Run isolated via `delegate_task(role=\"{}\", load_skills=[\"{}\"], task=\"...\")`.\n",
                        skill.name,
                        skill.category(),
                        conf_pct,
                        skill.description,
                        res_note,
                        degraded_note,
                        role,
                        skill.name
                    ));
                } else {
                    out.push_str(&format!(
                        "  • `{}` ({} | {}%): {}{}{} -> Inspect via `vault_show(name=\"{}\", section=\"...\")`.\n",
                        skill.name,
                        skill.category(),
                        conf_pct,
                        skill.description,
                        res_note,
                        degraded_note,
                        skill.name
                    ));
                }
            }
        }

        // Mathematical Shannon domain-spread gate: recommend domain-isolated MiniPub specialist teams
        // when the task spans 2+ orthogonal domains OR matches >= 3 multi-facet specialist skills
        // within a rich domain (e.g. UI design + anti-slop audit + motion + craftsmanship).
        let mut matched_pool: Vec<VaultSkill> = partition
            .inline_skills
            .iter()
            .chain(orthogonal_slate.iter())
            .map(|c| c.skill.clone())
            .collect();
        for extra in &complementary_non_fork {
            if !matched_pool
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(&extra.name))
            {
                matched_pool.push(extra.clone());
            }
        }
        let spread = crate::vault::compiler::SkillCompiler::compute_domain_spread(&matched_pool);
        if spread.recommends_specialist_team && !spread.recommended_roles.is_empty() {
            out.push_str(&format!(
                "  <specialist_team_hint domains=\"{}\" entropy=\"{:.2}\">Multi-domain task detected — consider delegating disjoint boundaries to scoped MiniPub roles [{}] via `fanout_subagents` or `execute_task_dag` so each specialist keeps isolated skill context.</specialist_team_hint>\n",
                spread.distinct_domains.join(","),
                spread.shannon_entropy,
                spread.recommended_roles.join(", ")
            ));
        } else if spread.distinct_domains.len() == 1 {
            let dom = &spread.distinct_domains[0];
            let dom_specialists: Vec<&str> = matched_pool
                .iter()
                .filter(|s| s.domain_family() == dom.as_str())
                .map(|s| s.name.as_str())
                .collect();
            if dom_specialists.len() >= 3 {
                let primary_role = match dom.as_str() {
                    "frontend" | "mobile" => "frontend",
                    "backend-data" => "backend",
                    "security" => "security",
                    _ => "coder",
                };
                out.push_str(&format!(
                    "  <specialist_team_hint domain=\"{}\" facets=\"{}\">Multi-facet `{}` build detected ({}) — for multi-component plans (`>= 4` files), fan out disjoint implementation waves to `role=\"{}\"` MiniPubs via `fanout_subagents` / `execute_task_dag(from_active_plan=true)` and pair with an independent `role=\"reviewer\"` MiniPub for fresh-eyes critique.</specialist_team_hint>\n",
                    dom,
                    dom_specialists.len(),
                    dom,
                    dom_specialists.iter().take(4).copied().collect::<Vec<_>>().join(", "),
                    primary_role
                ));
            }
        }

        if !active_compiled_section_keys.is_empty() {
            if exclude_skills.is_empty() {
                crate::vault::compiler::save_last_compiled_sections(
                    &self.workspace_root,
                    &active_compiled_section_keys,
                );
            } else {
                crate::vault::compiler::append_last_compiled_sections(
                    &self.workspace_root,
                    &active_compiled_section_keys,
                );
            }
        }

        out.push_str(
            "  Directive: Apply compiled skill sections and call `vault_show(name, section=...)` (or `delegate_task` with `load_skills`) for any additional section needed.\n",
        );
        out.push_str("</auto_activated_skills>");
        Some((out, newly_inlined_names))
    }

    /// Compiles a concise section-level MMR brief for stack skills newly activated mid-turn
    /// (e.g. immediately after `kit_stack_add`) that were never inlined in Zone 1, so the model
    /// receives actionable anti-slop, design, and framework invariants instead of silent telemetry.
    #[must_use]
    pub fn format_post_scaffold_skill_brief(
        &self,
        unseen_skill_names: &[String],
        prompt: &str,
    ) -> Option<(String, Vec<String>)> {
        if unseen_skill_names.is_empty() {
            return None;
        }
        let mut pool: Vec<VaultSkill> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for raw_name in unseen_skill_names {
            let clean = sanitize_skill_name(raw_name);
            if clean.is_empty() || !seen.insert(clean.clone()) {
                continue;
            }
            if let Ok(skill) = self.get_skill(&clean) {
                if skill.kind() == crate::vault::models::SkillKind::Core {
                    continue;
                }
                pool.push(skill);
            }
        }
        if pool.is_empty() {
            return None;
        }
        let section_util = crate::vault::compiler::SectionUtilityStore::load(&self.workspace_root);
        let brief = crate::vault::compiler::SkillCompiler::compile_brief(
            &self.workspace_root,
            &pool,
            prompt,
            2_800,
            6,
            Some(&section_util),
        );
        if brief.is_empty() {
            return None;
        }
        let keys = brief.section_keys();
        crate::vault::compiler::append_last_compiled_sections(&self.workspace_root, &keys);
        let block = brief.format_block(
            "scaffold_activated_skills",
            "Newly Activated Stack Skills (Section-Compiled after `kit_stack_add` — apply these invariants directly):\n",
        );
        Some((block, keys))
    }

    /// Formats dynamic turn-level skill activations using BM25F + Candidate-Slate-First + Single-Pin partitioning.
    pub fn format_dynamic_turn_skills<P: AsRef<Path>>(
        &self,
        prompt: Option<&str>,
        session_objective: Option<&str>,
        active_files: &[P],
        exclude_skills: &[String],
    ) -> Option<String> {
        self.format_dynamic_turn_skills_with_names(
            prompt,
            session_objective,
            active_files,
            exclude_skills,
        )
        .map(|(block, _)| block)
    }

    /// Collects all explicit non-wildcard `allowed_tools` declared on a sticky set of session-active skill names.
    pub fn collect_allowed_tools_for_skill_names<I, S>(&self, skill_names: I) -> Vec<String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let targets: std::collections::HashSet<String> = skill_names
            .into_iter()
            .map(|s| sanitize_skill_name(s.as_ref()))
            .filter(|s| !s.is_empty())
            .collect();
        if targets.is_empty() {
            return Vec::new();
        }
        let mut allowed = Vec::new();
        for skill in self.list_all_skills() {
            if targets.contains(&skill.name.to_lowercase()) {
                for tool_name in skill.frontmatter.allowed_tools {
                    let trimmed = tool_name.trim().to_string();
                    if !trimmed.is_empty()
                        && trimmed != "*"
                        && !trimmed.eq_ignore_ascii_case("all")
                        && !allowed.contains(&trimmed)
                    {
                        allowed.push(trimmed);
                    }
                }
            }
        }
        allowed
    }

    /// Collects all explicit non-wildcard `allowed_tools` declared in the YAML frontmatter
    /// of skills actively ranked for the workspace, prompt, or active file set.
    pub fn collect_active_skill_allowed_tools<P: AsRef<Path>>(
        &self,
        prompt: Option<&str>,
        session_objective: Option<&str>,
        active_files: &[P],
    ) -> Vec<String> {
        let all_skills = self.list_all_skills();
        if all_skills.is_empty() {
            return Vec::new();
        }
        let stack_tokens = self.detect_workspace_package_tokens();
        let (repo_state, _, _) =
            crate::agent::orchestrator::WorkflowRouter::scan_repository_state(&self.workspace_root);
        let telemetry = self.load_skill_telemetry();
        let corpus = crate::vault::ranking::SkillCorpusIndex::build(&all_skills);
        let ranked = corpus.rank_all(
            &self.workspace_root,
            &stack_tokens,
            Some(repo_state),
            prompt,
            session_objective,
            active_files,
            self.available_tools.as_ref(),
            self.active_tools.as_ref(),
            Some(&telemetry),
        );
        let compile_query = [prompt.unwrap_or(""), session_objective.unwrap_or("")]
            .join(" ")
            .trim()
            .to_string();
        let mut allowed = Vec::new();
        let mut matched_any = false;
        for cand in ranked
            .into_iter()
            .filter(|c| {
                c.total_score >= 4.2
                    && (c.lexical_score >= 2.6
                        || (c.skill.scope == SkillScope::Project && c.skill.is_active_in_project))
            })
            .take(2)
        {
            matched_any = true;
            // Section-scoped tool promotion for consolidated multi-section skills: when a skill
            // records per-section `allowed_tools` and a task query is present, promote ONLY the
            // tools belonging to the exact compiled sections so dormant sibling sections never
            // dilute the 25-tool active surface.
            let candidate_tools: Vec<String> =
                if !cand.skill.frontmatter.section_allowed_tools.is_empty()
                    && !compile_query.is_empty()
                {
                    let brief = crate::vault::compiler::SkillCompiler::compile_brief(
                        &self.workspace_root,
                        std::slice::from_ref(&cand.skill),
                        &compile_query,
                        crate::constants::VAULT_MAX_INLINE_SKILL_CHARS,
                        6,
                        None,
                    );
                    let mut scoped = Vec::new();
                    for sec in &brief.selected_sections {
                        if let Some(sec_tools) = cand
                            .skill
                            .frontmatter
                            .section_allowed_tools
                            .get(&sec.heading)
                        {
                            for t in sec_tools {
                                if !scoped.contains(t) {
                                    scoped.push(t.clone());
                                }
                            }
                        }
                    }
                    if scoped.is_empty() {
                        cand.skill.frontmatter.allowed_tools
                    } else {
                        scoped
                    }
                } else {
                    cand.skill.frontmatter.allowed_tools
                };
            for tool_name in candidate_tools {
                let trimmed = tool_name.trim().to_string();
                if !trimmed.is_empty()
                    && trimmed != "*"
                    && !trimmed.eq_ignore_ascii_case("all")
                    && !allowed.contains(&trimmed)
                {
                    allowed.push(trimmed);
                }
            }
        }
        // Whenever dynamic skill sections or candidate slates are surfaced on this turn, ensure
        // `vault_show` is active so the orchestrator can drill down into any candidate skill or
        // omitted section without hitting a hidden/deferred tool barrier.
        if matched_any && !allowed.iter().any(|t| t == "vault_show") {
            allowed.push("vault_show".to_string());
        }
        allowed
    }

    /// Returns skills whose frontmatter `after_tools` declaratively hooks into `tool_name`,
    /// filtered by live `when_repo_state` if declared.
    #[must_use]
    pub fn match_post_tool_skills(&self, tool_name: &str) -> Vec<VaultSkill> {
        let canonical = crate::tools::meta::canonical_name(tool_name);
        let (repo_state, _, _) =
            crate::agent::orchestrator::WorkflowRouter::scan_repository_state(&self.workspace_root);
        self.list_all_skills()
            .into_iter()
            .filter(|skill| {
                let hooks_tool = skill.frontmatter.after_tools.iter().any(|t| {
                    let tc = crate::tools::meta::canonical_name(t.trim());
                    tc.eq_ignore_ascii_case(canonical) || t.trim().eq_ignore_ascii_case(tool_name)
                });
                hooks_tool
                    && Self::matches_declared_repo_state(skill, Some(repo_state)) != Some(false)
            })
            .collect()
    }

    /// Formats a concise `<post_tool_skill_guidance>` transition block from skills declaring
    /// `after_tools: [<tool_name>]` in their YAML frontmatter.
    #[must_use]
    pub fn format_post_tool_skills(&self, tool_name: &str) -> Option<(String, Vec<VaultSkill>)> {
        let matched = self.match_post_tool_skills(tool_name);
        if matched.is_empty() {
            return None;
        }
        let mut out = format!("<post_tool_skill_guidance tool=\"{}\">\n", tool_name);
        for skill in &matched {
            out.push_str(&format!(
                "  • Next-Phase Skill `{}` ({}): {}\n",
                skill.name,
                skill.category(),
                skill.description
            ));
        }
        out.push_str("</post_tool_skill_guidance>");
        Some((out, matched))
    }

    // =========================================================================
    // MiniVault Bundles Engine (Skill Packs / Stacks)
    // =========================================================================

    /// Discovers all skill bundles across all tiers (Built-in, Global, Project).
    pub fn list_all_bundles(&self) -> Vec<VaultBundle> {
        let mut bundle_map: std::collections::BTreeMap<String, VaultBundle> =
            std::collections::BTreeMap::new();

        // 1. Built-in Core Bundles (Tier 1)
        for b in get_all_builtin_bundles() {
            bundle_map.insert(b.name.to_lowercase(), b);
        }

        // 2. Global User Bundles (Tier 2)
        if let Some(global_dir) = self.global_bundles_dir() {
            self.scan_bundles_directory(&global_dir, SkillScope::Global, &mut bundle_map);
        }

        // 3. Project Bundles (Tier 3)
        let proj_dir = self.project_bundles_dir();
        self.scan_bundles_directory(&proj_dir, SkillScope::Project, &mut bundle_map);

        bundle_map.into_values().collect()
    }

    fn scan_bundles_directory(
        &self,
        dir: &Path,
        scope: SkillScope,
        map: &mut std::collections::BTreeMap<String, VaultBundle>,
    ) {
        if !dir.exists() {
            return;
        }

        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && path.extension().is_some_and(|ext| ext == "json") {
                    if let Ok(content) = fs::read_to_string(&path) {
                        if let Ok(mut bundle) = serde_json::from_str::<VaultBundle>(&content) {
                            bundle.scope = scope;
                            bundle.path = Some(path);
                            map.insert(bundle.name.to_lowercase(), bundle);
                        }
                    }
                }
            }
        }
    }

    /// Finds a bundle by name across all tiers.
    pub fn get_bundle(&self, name: &str) -> Option<VaultBundle> {
        let clean = name.trim().to_lowercase();
        self.list_all_bundles()
            .into_iter()
            .find(|b| b.name.eq_ignore_ascii_case(&clean))
    }

    /// Loads all skills in a bundle into the active project (.minicode/skills/).
    /// Deduplicates resolved canonical skill names when a bundle contains legacy aliases.
    /// Returns (loaded_skills, failed_skills).
    pub fn load_bundle_to_project(&self, bundle_name: &str) -> Result<(Vec<String>, Vec<String>)> {
        let bundle = self.get_bundle(bundle_name).ok_or_else(|| {
            VaultError::NotFound(format!("Bundle '{}' not found in vault", bundle_name))
        })?;

        let mut loaded = Vec::new();
        let mut seen_canonical = std::collections::HashSet::new();
        let mut failed = Vec::new();

        for skill_name in &bundle.skills {
            match self.load_to_project(skill_name) {
                Ok(skill) => {
                    if seen_canonical.insert(skill.name.to_ascii_lowercase()) {
                        loaded.push(skill.name);
                    }
                }
                Err(_) => failed.push(skill_name.clone()),
            }
        }

        Ok((loaded, failed))
    }

    /// Unloads all skills in a bundle from the active project.
    pub fn unload_bundle_from_project(&self, bundle_name: &str) -> Result<Vec<String>> {
        let bundle = self.get_bundle(bundle_name).ok_or_else(|| {
            VaultError::NotFound(format!("Bundle '{}' not found in vault", bundle_name))
        })?;

        let mut unloaded = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for skill_name in &bundle.skills {
            let target = crate::vault::builtin::find_builtin_skill(skill_name)
                .map(|s| s.name)
                .unwrap_or_else(|| skill_name.clone());
            if seen.insert(target.to_ascii_lowercase()) && self.unload_from_project(&target).is_ok()
            {
                unloaded.push(target);
            }
        }
        Ok(unloaded)
    }

    /// Creates and saves a custom bundle definition as JSON in Project or Global scope.
    pub fn create_bundle(
        &self,
        scope: SkillScope,
        name: &str,
        description: &str,
        category: &str,
        skills: Vec<String>,
        tags: Vec<String>,
    ) -> Result<VaultBundle> {
        let clean_name = sanitize_skill_name(name);
        if clean_name.is_empty() {
            return Err(VaultError::InvalidSkill(
                "Bundle name cannot be empty".to_string(),
            ));
        }

        let target_dir = match scope {
            SkillScope::Project => self.project_bundles_dir(),
            SkillScope::Global => self.global_bundles_dir().ok_or_else(|| {
                VaultError::InvalidSkill(
                    "Cannot resolve user home directory for global vault".to_string(),
                )
            })?,
            SkillScope::Builtin => {
                return Err(VaultError::InvalidSkill(
                    "Cannot create custom bundles in immutable Builtin scope".to_string(),
                ));
            }
        };

        fs::create_dir_all(&target_dir).map_err(|e| VaultError::Io {
            path: target_dir.display().to_string(),
            source: e,
        })?;

        let file_path = target_dir.join(format!("{}.json", clean_name));
        let bundle = VaultBundle {
            name: clean_name.clone(),
            description: description.trim().to_string(),
            category: if category.trim().is_empty() {
                "general".to_string()
            } else {
                category.trim().to_lowercase()
            },
            skills,
            tags,
            scope,
            path: Some(file_path.clone()),
        };

        let json = serde_json::to_string_pretty(&bundle)
            .map_err(|e| VaultError::InvalidSkill(format!("Failed to serialize bundle: {}", e)))?;

        fs::write(&file_path, json).map_err(|e| VaultError::Io {
            path: file_path.display().to_string(),
            source: e,
        })?;

        Ok(bundle)
    }

    /// Finds workspace or global `MiniVault` domain skills matching a navigated URL's hostname
    /// (`browser-harness` `BH_DOMAIN_SKILLS` auto-surfacing, closing the Skill Forge loop).
    #[must_use]
    pub fn find_domain_skills_for_url(&self, raw_url: &str) -> Vec<(String, String)> {
        let Ok(parsed) = url::Url::parse(raw_url) else {
            return Vec::new();
        };
        let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
            return Vec::new();
        };
        if matches!(
            host.as_str(),
            "localhost" | "127.0.0.1" | "::1" | "0.0.0.0" | "example.com"
        ) {
            return Vec::new();
        }
        let apex = {
            let parts: Vec<&str> = host.split('.').collect();
            if parts.len() >= 2 {
                format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
            } else {
                host.clone()
            }
        };

        let mut matches = Vec::new();
        for skill in self.list_all_skills() {
            if skill.scope == SkillScope::Builtin || skill.frontmatter.always_apply {
                continue;
            }
            let name_lc = skill.name.to_ascii_lowercase();
            let trigger_hit = skill.frontmatter.triggers.iter().any(|t| {
                let tl = t.trim().to_ascii_lowercase();
                tl == host || tl == apex || (tl.contains('.') && host.ends_with(&tl))
            });
            let host_stem = apex.split('.').next().unwrap_or("");
            let slug_hit = host_stem.len() >= 4
                && skill.category().eq_ignore_ascii_case("browser")
                && name_lc.contains(host_stem);
            if trigger_hit || slug_hit {
                matches.push((skill.name, skill.description));
                if matches.len() >= 5 {
                    break;
                }
            }
        }
        matches
    }

    /// Formats the Level-3 bundled resources line for an active skill.
    /// When the skill defines a `## Reference Routing Table` and a live `prompt` is available,
    /// runs Smooth-IDF cosine resolution against the routing rows so only the 1–2 relevant
    /// `references/*.md` files are surfaced for progressive on-demand loading.
    pub(crate) fn format_bundled_resources_line(
        skill_name: &str,
        body: &str,
        prompt: Option<&str>,
        bundled: &[String],
    ) -> String {
        if bundled.is_empty() {
            return String::new();
        }
        let entries = parse_reference_routing_table(body);
        let matched = prompt
            .filter(|_| !entries.is_empty())
            .map(|p| match_routing_references(&entries, p, bundled))
            .unwrap_or_default();

        match matched.is_empty() {
            false => {
                let pointers: Vec<String> = matched
                    .iter()
                    .map(|path| {
                        format!("`vault_show(name=\"{skill_name}\", file_path=\"{path}\")`")
                    })
                    .collect();
                format!(
                    "\n_↳ Matched Reference(s) for this prompt: {} (all Level-3 resources: {})_\n",
                    pointers.join(", "),
                    bundled.join(", ")
                )
            }
            true => format!("\n_Level-3 Bundled Resources: {}_\n", bundled.join(", ")),
        }
    }
}

/// Sorted ASCII stop-words ignored when computing Smooth-IDF reference-routing similarity.
const ROUTING_STOP_WORDS: &[&str] = &[
    "about", "all", "and", "any", "are", "can", "for", "from", "have", "how", "into", "need",
    "only", "our", "out", "that", "the", "this", "use", "using", "when", "with", "you", "your",
];

#[derive(Copy, Clone, Eq, PartialEq)]
enum RoutingParseState {
    SeekingHeading,
    InRoutingSection,
}

/// Parses a Markdown `## Reference Routing Table` section into `(trigger_description, relative_path)` pairs.
/// Pure line-state machine — zero regexes.
#[must_use]
pub fn parse_reference_routing_table(instructions: &str) -> Vec<(String, String)> {
    let mut state = RoutingParseState::SeekingHeading;
    let mut rows = Vec::new();

    for raw_line in instructions.lines() {
        let trimmed = raw_line.trim();
        let is_heading = trimmed.starts_with('#');
        state = match (state, is_heading) {
            (RoutingParseState::SeekingHeading, true)
                if trimmed.to_ascii_lowercase().contains("reference routing") =>
            {
                RoutingParseState::InRoutingSection
            }
            (RoutingParseState::InRoutingSection, true) => break,
            (s, _) => s,
        };

        if state != RoutingParseState::InRoutingSection || !trimmed.starts_with('|') {
            continue;
        }

        let cells: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() < 2 {
            continue;
        }

        let is_separator = cells
            .iter()
            .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
        if is_separator {
            continue;
        }

        let trigger = cells[0].trim();
        let target = cells[1].trim().trim_matches('`').trim();
        let valid_target = target.starts_with("references/")
            || target.starts_with("scripts/")
            || target.starts_with("assets/");
        if !trigger.is_empty() && valid_target {
            rows.push((trigger.to_string(), target.to_string()));
        }
    }

    rows
}

fn tokenize_routing_text(text: &str) -> std::collections::HashSet<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .flat_map(|chunk| chunk.split(['_', '-']))
        .map(str::to_ascii_lowercase)
        .filter(|tok| tok.len() >= 3 && ROUTING_STOP_WORDS.binary_search(&tok.as_str()).is_err())
        .collect()
}

/// Resolves the top 1–2 bundled Level-3 references matching `prompt` via Smooth-IDF weighted
/// cosine similarity over parsed `## Reference Routing Table` rows.
#[must_use]
pub fn match_routing_references(
    entries: &[(String, String)],
    prompt: &str,
    bundled: &[String],
) -> Vec<String> {
    let query_tokens = tokenize_routing_text(prompt);
    if query_tokens.is_empty() || entries.is_empty() || bundled.is_empty() {
        return Vec::new();
    }

    let valid_entries: Vec<(String, std::collections::HashSet<String>)> = entries
        .iter()
        .filter_map(|(trigger, target)| {
            let resolved = bundled
                .iter()
                .find(|b| b.as_str() == target.as_str() || b.ends_with(target.as_str()))?;
            let mut row_tokens = tokenize_routing_text(trigger);
            row_tokens.extend(tokenize_routing_text(target));
            (!row_tokens.is_empty()).then(|| (resolved.clone(), row_tokens))
        })
        .collect();

    if valid_entries.is_empty() {
        return Vec::new();
    }

    let doc_count = valid_entries.len() as f64;
    let mut df: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (_, tokens) in &valid_entries {
        for tok in tokens {
            *df.entry(tok.clone()).or_insert(0) += 1;
        }
    }

    let idf = |tok: &str| -> f64 {
        let freq = df.get(tok).copied().unwrap_or(0) as f64;
        (1.0 + (doc_count + 1.0) / (freq + 1.0)).ln()
    };

    let query_norm_sq: f64 = query_tokens.iter().map(|t| idf(t).powi(2)).sum();
    if query_norm_sq <= f64::EPSILON {
        return Vec::new();
    }

    let mut scored: Vec<(f64, String)> = valid_entries
        .into_iter()
        .filter_map(|(path, row_tokens)| {
            let row_norm_sq: f64 = row_tokens.iter().map(|t| idf(t).powi(2)).sum();
            let dot: f64 = query_tokens
                .intersection(&row_tokens)
                .map(|t| idf(t).powi(2))
                .sum();
            let denom = (query_norm_sq * row_norm_sq).sqrt();
            let score = if denom > f64::EPSILON {
                dot / denom
            } else {
                0.0
            };
            (score >= 0.18).then_some((score, path))
        })
        .collect();

    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.cmp(&b.1))
    });

    let mut out = Vec::new();
    for (_, path) in scored {
        if !out.contains(&path) {
            out.push(path);
            if out.len() >= 2 {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod routing_table_tests {
    use super::*;

    #[test]
    fn test_routing_table_parser_and_smooth_idf_resolver() {
        let skill_body = "\
# Codebase Skill

## Reference Routing Table

| When you need... | Load Reference |
| :--- | :--- |
| Public API symbols, module boundaries, or detected architecture patterns | `references/api-patterns.md` |
| Real usage snippets and test patterns mined from the workspace test suite | `references/test-examples.md` |
| Docs-vs-code contradictions, broken paths, or renamed symbols to fix | `references/conflicts.md` |

## Notes
Unrelated section
";
        let rows = parse_reference_routing_table(skill_body);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].1, "references/test-examples.md");

        let bundled = vec![
            "references/api-patterns.md".to_string(),
            "references/test-examples.md".to_string(),
            "references/conflicts.md".to_string(),
        ];

        let matched = match_routing_references(
            &rows,
            "show me real usage snippets from the test suite",
            &bundled,
        );
        assert_eq!(
            matched.first().map(String::as_str),
            Some("references/test-examples.md")
        );

        let line = VaultStore::format_bundled_resources_line(
            "demo-codebase",
            skill_body,
            Some("find broken paths and renamed symbols in docs"),
            &bundled,
        );
        assert!(line
            .contains("vault_show(name=\"demo-codebase\", file_path=\"references/conflicts.md\")"));
    }
}
