//! SkillOpt-Sleep: Offline Consolidation, Redundancy Pruning & Validation-Gated Skill Staging.
//!
//! Inspired by `microsoft/SkillOpt`'s `skillopt-sleep` nightly cycle, engineered natively in Rust:
//! 1. **Harvest & Mine**: Inspects persisted `GlobalGotcha` records, `EpisodicMemory`,
//!    `skill_telemetry.json`, and existing project `SKILL.md` files.
//! 2. **Bounded Synthesis**: Generates at most 4 discrete `SkillEditOp`s per skill:
//!    - Promotes recurring verified gotchas (`occurrence_count >= 2`) into `learned-<scope>-invariants`.
//!    - Prunes intra-skill duplicate Markdown sections (`cosine >= 0.58`) to keep context compact.
//!    - Optionally invokes a bounded LLM optimizer pass (`--llm`) on degraded/low-scoring skills,
//!      conditioned on `.minicode/vault/rejected_edits.json` negative constraints.
//! 3. **Validation Gate**: Runs every candidate through `validate_candidate_skill_edit`
//!    (SkillSpector + Tier-1 Quality + Tier-2 Overlap + Routing F1). Regressions are rejected and
//!    logged to the Rejected-Edit Buffer.
//! 4. **Stage / Apply**: Writes approved candidates + unified Myers diffs to
//!    `.minicode/vault/staged_updates/` for one-command human adoption (`--accept` or `--apply`).

use super::{
    apply_bounded_patch, save_best_skill_snapshot, validate_candidate_skill_edit,
    RejectedEditBuffer, SkillEditOp, SkillEditPatch, MAX_OPS_PER_STEP,
};
use crate::agent::provider::{CompletionOptions, Provider, StreamChunk};
use crate::agent::types::Message;
use crate::vault::evaluator::{overlap, SkillEvaluatorEngine};
use crate::vault::models::{
    format_skill_markdown, parse_skill_markdown, sanitize_skill_name, SkillFrontmatter, SkillScope,
    VaultSkill,
};
use crate::vault::ranking::jaccard_stem_similarity;
use crate::vault::skillspector::SkillSpectorEngine;
use crate::vault::store::VaultStore;
use serde::{Deserialize, Serialize};
use similar::TextDiff;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tokio_stream::StreamExt;

const STAGED_UPDATES_DIR: &str = "staged_updates";
const SLEEP_LLM_TIMEOUT_SECS: u64 = 25;

/// Options controlling a `SkillOpt-Sleep` offline consolidation run.
#[derive(Debug, Clone, Copy)]
pub struct SleepOptions {
    /// Immediately promote gate-approved updates (after snapshotting `best_skill.md`).
    pub apply: bool,
    /// Enable optional bounded LLM optimizer pass for degraded or low-quality project skills.
    pub use_llm: bool,
    /// Maximum number of skill update candidates evaluated in one sleep cycle.
    pub max_candidates: usize,
}

impl Default for SleepOptions {
    fn default() -> Self {
        Self {
            apply: false,
            use_llm: false,
            max_candidates: 6,
        }
    }
}

/// A validation-gated skill update staged under `.minicode/vault/staged_updates/`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StagedSkillUpdate {
    pub skill_name: String,
    pub rationale: String,
    pub patch_fingerprint: String,
    pub ops_applied: usize,
    pub quality_before: u8,
    pub quality_after: u8,
    pub redundancy_before: f64,
    pub redundancy_after: f64,
    pub routing_f1_before: f64,
    pub routing_f1_after: f64,
    pub unified_diff: String,
    pub candidate_markdown: String,
    pub created_at: String,
}

/// Summary of one rejected candidate during a sleep cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleepRejectedCandidate {
    pub skill_name: String,
    pub rationale: String,
    pub reason: String,
}

/// Complete report returned by `run_sleep_cycle`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SleepReport {
    pub gotchas_mined: usize,
    pub episodes_mined: usize,
    pub project_skills_audited: usize,
    pub staged_updates: Vec<StagedSkillUpdate>,
    pub applied_skills: Vec<String>,
    pub rejected_candidates: Vec<SleepRejectedCandidate>,
    #[serde(default)]
    pub archived_redundant_skills: Vec<String>,
}

impl SleepReport {
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = format!(
            "🌙 **SkillOpt-Sleep Consolidation Report**\n\
             • **Mined**: `{}` universal gotcha(s), `{}` workspace episode(s), `{}` project skill(s)\n\
             • **Gate-Approved Updates**: `{}` | **Applied**: `{}` | **Rejected**: `{}`\n",
            self.gotchas_mined,
            self.episodes_mined,
            self.project_skills_audited,
            self.staged_updates.len(),
            self.applied_skills.len(),
            self.rejected_candidates.len()
        );

        if !self.staged_updates.is_empty() {
            out.push_str("\n### Gate-Approved Staged Updates\n");
            for u in &self.staged_updates {
                out.push_str(&format!(
                    "- **`{}`** ({} ops | Quality `{}` → **`{}`** | Redundancy `{:.2}` → `{:.2}` | Routing F1 `{:.2}` → `{:.2}`) — {}\n",
                    u.skill_name,
                    u.ops_applied,
                    u.quality_before,
                    u.quality_after,
                    u.redundancy_before,
                    u.redundancy_after,
                    u.routing_f1_before,
                    u.routing_f1_after,
                    u.rationale
                ));
            }
            if self.applied_skills.is_empty() {
                out.push_str("\n💡 Run `minicode skill sleep --accept` (or `vault_sleep(action=\"accept\")`) to promote staged updates with automatic `best_skill.md` snapshots.\n");
            }
        }

        if !self.applied_skills.is_empty() {
            out.push_str(&format!(
                "\n✅ **Promoted to Workspace**: `{}`\n",
                self.applied_skills.join("`, `")
            ));
        }

        if !self.rejected_candidates.is_empty() {
            out.push_str("\n### Gate-Rejected Candidates (Logged to Rejected-Edit Buffer)\n");
            for r in &self.rejected_candidates {
                out.push_str(&format!(
                    "- **`{}`** ({}) — *{}*\n",
                    r.skill_name, r.rationale, r.reason
                ));
            }
        }

        if self.staged_updates.is_empty() && self.rejected_candidates.is_empty() {
            out.push_str("\n✔ All project skills and learned invariants are already consolidated and optimal.\n");
        }

        out
    }

    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }
}

fn staged_dir_for(workspace_root: &Path) -> PathBuf {
    workspace_root
        .join(".minicode")
        .join("vault")
        .join(STAGED_UPDATES_DIR)
}

/// Lists all pending validation-gated skill updates staged in `.minicode/vault/staged_updates/`.
#[must_use]
pub fn list_staged_updates(workspace_root: &Path) -> Vec<StagedSkillUpdate> {
    let dir = staged_dir_for(workspace_root);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut updates = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(u) = serde_json::from_str::<StagedSkillUpdate>(&raw) {
                    updates.push(u);
                }
            }
        }
    }
    updates.sort_by(|a, b| a.skill_name.cmp(&b.skill_name));
    updates
}

fn save_staged_update(workspace_root: &Path, update: &StagedSkillUpdate) -> std::io::Result<()> {
    let dir = staged_dir_for(workspace_root);
    fs::create_dir_all(&dir)?;
    let slug = sanitize_skill_name(&update.skill_name);
    let json = serde_json::to_string_pretty(update).unwrap_or_else(|_| "{}".to_string());
    fs::write(dir.join(format!("{}.json", slug)), json)?;
    fs::write(
        dir.join(format!("{}.best_skill.md", slug)),
        &update.candidate_markdown,
    )
}

/// Promotes one (or all) staged updates into `.minicode/skills/<name>/SKILL.md`, saving a
/// versioned `best_skill.md` rollback snapshot first and removing the consumed staged artifact.
pub fn accept_staged_updates(
    workspace_root: &Path,
    skill_filter: Option<&str>,
) -> std::result::Result<Vec<String>, String> {
    let store = VaultStore::new(workspace_root);
    accept_staged_updates_with_store(&store, skill_filter)
}

/// Testable / isolated variant accepting an explicit [`VaultStore`].
pub fn accept_staged_updates_with_store(
    store: &VaultStore,
    skill_filter: Option<&str>,
) -> std::result::Result<Vec<String>, String> {
    let workspace_root = store.workspace_root();
    let staged = list_staged_updates(workspace_root);
    let filter_clean = skill_filter.map(sanitize_skill_name);
    let telemetry = store.load_skill_telemetry();
    let mut applied = Vec::new();

    for update in staged {
        let slug = sanitize_skill_name(&update.skill_name);
        if let Some(ref want) = filter_clean {
            if &slug != want {
                continue;
            }
        }

        // Snapshot existing skill before overwriting so auto-rollback can recover on drift
        if let Ok(existing) = store.get_skill_unfiltered(&slug) {
            if existing.scope == SkillScope::Project {
                let pre_rate = telemetry
                    .get(&slug)
                    .map(|s| s.smoothed_pass_rate())
                    .unwrap_or(2.0 / 3.0);
                let _ = save_best_skill_snapshot(
                    workspace_root,
                    &existing,
                    update.quality_before,
                    pre_rate,
                    &update.rationale,
                    &update.patch_fingerprint,
                );
            }
        }

        let (fm, instructions) = parse_skill_markdown(&update.candidate_markdown, &slug);
        store
            .create_skill_from_frontmatter(SkillScope::Project, fm, &instructions)
            .map_err(|e| format!("Failed to promote staged update '{}': {}", slug, e))?;
        store.reset_skill_telemetry_after_patch(&slug);

        let dir = staged_dir_for(workspace_root);
        let _ = fs::remove_file(dir.join(format!("{}.json", slug)));
        let _ = fs::remove_file(dir.join(format!("{}.best_skill.md", slug)));
        applied.push(slug);
    }

    Ok(applied)
}

/// Runs an offline `SkillOpt-Sleep` consolidation cycle across workspace history and project skills.
pub async fn run_sleep_cycle(workspace_root: &Path, opts: SleepOptions) -> SleepReport {
    let store = VaultStore::new(workspace_root);
    run_sleep_cycle_with_store(&store, opts).await
}

/// Testable / isolated entry point running `SkillOpt-Sleep` against an explicit [`VaultStore`].
pub async fn run_sleep_cycle_with_store(store: &VaultStore, opts: SleepOptions) -> SleepReport {
    let workspace_root = store.workspace_root();
    let catalog = store.list_all_skills_unfiltered();
    let gotchas = store.load_global_gotchas();
    let episodes = crate::context::memory::episodic::EpisodicMemory::load(workspace_root)
        .map(|m| m.episodes)
        .unwrap_or_default();
    let telemetry = store.load_skill_telemetry();

    let workspace_tokens = collect_workspace_scope_tokens(workspace_root);

    let project_skills: Vec<VaultSkill> = catalog
        .iter()
        .filter(|s| s.scope == SkillScope::Project && !is_immutable_upstream_or_core_skill(s))
        .cloned()
        .collect();

    let mut staged_updates = Vec::new();
    let mut rejected_candidates = Vec::new();
    let mut archived_redundant_skills = Vec::new();
    let mut touched_names = std::collections::HashSet::new();

    // -------------------------------------------------------------------------
    // Phase A: Deterministic Intra-Skill Section Redundancy Pruning
    // -------------------------------------------------------------------------
    for skill in &project_skills {
        if staged_updates.len() >= opts.max_candidates {
            break;
        }
        let eval = SkillEvaluatorEngine::evaluate_skill_static(skill, &catalog, workspace_root);
        if eval.tier2_overlap.intra_section_redundancies.is_empty() {
            continue;
        }
        let sections = overlap::split_markdown_sections(&skill.instructions);
        let mut ops = Vec::new();
        for red in eval
            .tier2_overlap
            .intra_section_redundancies
            .iter()
            .filter(|r| {
                r.cosine_similarity >= 0.58
                    && !headings_are_protected_variants(
                        &r.section_a,
                        &r.section_b,
                        r.cosine_similarity,
                    )
            })
            .take(MAX_OPS_PER_STEP)
        {
            let sec_a = sections.iter().find(|s| s.heading == red.section_a);
            let sec_b = sections.iter().find(|s| s.heading == red.section_b);
            if let (Some(a), Some(b)) = (sec_a, sec_b) {
                // Keep the richer/longer section; prune the shorter duplicate section
                let to_delete = if b.raw_block.len() <= a.raw_block.len() {
                    &b.raw_block
                } else {
                    &a.raw_block
                };
                ops.push(SkillEditOp::DeleteText {
                    target: to_delete.clone(),
                });
            }
        }
        if ops.is_empty() {
            continue;
        }
        let patch = SkillEditPatch {
            skill_name: skill.name.clone(),
            rationale: format!(
                "Prune {} redundant section(s) (max intra-skill cosine {:.2})",
                ops.len(),
                eval.tier2_overlap.max_intra_section_redundancy
            ),
            ops,
        };
        evaluate_and_stage_patch(
            workspace_root,
            Some(skill),
            skill.frontmatter.clone(),
            &skill.instructions,
            &patch,
            true,
            &catalog,
            &mut staged_updates,
            &mut rejected_candidates,
            &mut touched_names,
        );
    }

    // -------------------------------------------------------------------------
    // Phase A2: ACE Harmful-Section Pruning & Inter-Skill Overlap Distillation
    // -------------------------------------------------------------------------
    let sec_util = crate::vault::compiler::SectionUtilityStore::load(workspace_root);
    let harmful_keys: std::collections::HashSet<String> = sec_util
        .degraded_sections()
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    if !harmful_keys.is_empty() {
        for skill in &project_skills {
            if staged_updates.len() >= opts.max_candidates || touched_names.contains(&skill.name) {
                continue;
            }
            let sections = overlap::split_markdown_sections(&skill.instructions);
            if sections.len() <= 1 {
                continue;
            }
            let mut ops = Vec::new();
            for sec in &sections {
                let key = format!("{}#{}", skill.name.to_ascii_lowercase(), sec.heading);
                if harmful_keys.contains(&key) && ops.len() < MAX_OPS_PER_STEP {
                    ops.push(SkillEditOp::DeleteText {
                        target: sec.raw_block.clone(),
                    });
                }
            }
            if !ops.is_empty() {
                let patch = SkillEditPatch {
                    skill_name: skill.name.clone(),
                    rationale: format!(
                        "ACE prune {} empirically harmful section(s) (posterior utility < 0.40)",
                        ops.len()
                    ),
                    ops,
                };
                evaluate_and_stage_patch(
                    workspace_root,
                    Some(skill),
                    skill.frontmatter.clone(),
                    &skill.instructions,
                    &patch,
                    false,
                    &catalog,
                    &mut staged_updates,
                    &mut rejected_candidates,
                    &mut touched_names,
                );
            }
        }
    }

    // Inter-skill consolidation: merge unique sections from redundant project skill clones into
    // the higher-quality canonical project skill and archive the superseded duplicate on apply.
    let mut retired_project_names = std::collections::HashSet::new();
    for i in 0..project_skills.len() {
        if staged_updates.len() >= opts.max_candidates {
            break;
        }
        let primary = &project_skills[i];
        if retired_project_names.contains(&primary.name) {
            continue;
        }
        let primary_eval =
            SkillEvaluatorEngine::evaluate_skill_static(primary, &catalog, workspace_root);
        for ov in primary_eval
            .tier2_overlap
            .inter_skill_overlaps
            .iter()
            .filter(|o| o.combined_score >= overlap::INTER_SKILL_OVERLAP_HIGH)
        {
            let Some(other) = project_skills
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(&ov.other_skill) && s.name != primary.name)
            else {
                continue;
            };
            if retired_project_names.contains(&other.name) || touched_names.contains(&primary.name)
            {
                continue;
            }
            // Keep the richer/higher-quality skill as canonical target; distill unique sections from `other`.
            let other_eval =
                SkillEvaluatorEngine::evaluate_skill_static(other, &catalog, workspace_root);
            if other_eval.tier1_quality.quality_score > primary_eval.tier1_quality.quality_score {
                continue;
            }
            let primary_secs = overlap::split_markdown_sections(&primary.instructions);
            let other_secs = overlap::split_markdown_sections(&other.instructions);
            let mut merge_ops = Vec::new();
            for osec in &other_secs {
                if osec.body.trim().len() < 30 {
                    continue;
                }
                let already_covered = primary_secs
                    .iter()
                    .any(|psec| jaccard_stem_similarity(&psec.body, &osec.body) >= 0.45);
                if !already_covered && merge_ops.len() < 2 {
                    merge_ops.push(SkillEditOp::AddSection {
                        heading: osec.heading.clone(),
                        body: osec.body.clone(),
                    });
                }
            }
            if !merge_ops.is_empty() {
                let patch = SkillEditPatch {
                    skill_name: primary.name.clone(),
                    rationale: format!(
                        "Distill {} unique section(s) from overlapping project skill `{}` (overlap {:.2})",
                        merge_ops.len(),
                        other.name,
                        ov.combined_score
                    ),
                    ops: merge_ops,
                };
                evaluate_and_stage_patch(
                    workspace_root,
                    Some(primary),
                    primary.frontmatter.clone(),
                    &primary.instructions,
                    &patch,
                    false,
                    &catalog,
                    &mut staged_updates,
                    &mut rejected_candidates,
                    &mut touched_names,
                );
            }
            retired_project_names.insert(other.name.clone());
            if opts.apply {
                if let Some(ref src_path) = other.path {
                    if let Some(skill_dir) = src_path.parent() {
                        let archive_dir = workspace_root
                            .join(".minicode")
                            .join("skills")
                            .join(".archived")
                            .join(&other.name);
                        if let Some(parent) = archive_dir.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        if fs::rename(skill_dir, &archive_dir).is_ok() {
                            archived_redundant_skills.push(other.name.clone());
                        }
                    }
                }
            }
            break;
        }
    }

    // -------------------------------------------------------------------------
    // Phase B: Consolidate Recurring Verified Gotchas (occurrence >= 2) into Learned Skills
    // -------------------------------------------------------------------------
    let mut gotchas_by_scope: BTreeMap<String, Vec<&crate::vault::models::GlobalGotcha>> =
        BTreeMap::new();
    for g in &gotchas {
        if g.occurrence_count >= 2 {
            gotchas_by_scope
                .entry(g.context_scope.clone())
                .or_default()
                .push(g);
        }
    }

    for (scope_label, scope_gotchas) in gotchas_by_scope {
        if staged_updates.len() >= opts.max_candidates {
            break;
        }
        let scope_slug = sanitize_skill_name(&scope_label);
        if scope_slug.is_empty() {
            continue;
        }
        let skill_name = format!("learned-{}-invariants", scope_slug);
        if touched_names.contains(&skill_name) {
            continue;
        }
        let existing = project_skills
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&skill_name));
        if existing.is_none()
            && !workspace_tokens.is_empty()
            && !scope_matches_workspace_stack(&scope_label, &workspace_tokens)
        {
            continue;
        }
        let base_instructions = existing.map(|s| s.instructions.clone()).unwrap_or_else(|| {
            format!(
                "# Learned {} Verification Invariants\n\n\
                     ## Verified Fixes\n\n\
                     Always verify changes with the workspace build/test suite before finishing.",
                scope_label
            )
        });

        let mut ops = Vec::new();
        for g in scope_gotchas.into_iter().take(MAX_OPS_PER_STEP) {
            // Prevent cross-workspace memory leakage: skip global gotchas that reference concrete
            // workspace source paths (e.g. `src/components/sections/SwarmDag.tsx`) belonging to an
            // unrelated repository when none of those cited files exist in `workspace_root`.
            if gotcha_cites_foreign_workspace_paths(workspace_root, g) {
                continue;
            }
            let bullet = format!(
                "- **{}** (seen {}x): {} — Fix: {}",
                crate::utils::strings::truncate_ellipsis(&g.trigger, 100),
                g.occurrence_count,
                crate::utils::strings::truncate_ellipsis(&g.failed_attempt, 120),
                crate::utils::strings::truncate_ellipsis(&g.verified_fix, 160)
            );
            let already_covered = base_instructions
                .lines()
                .any(|l| jaccard_stem_similarity(l, &bullet) >= 0.55);
            if !already_covered {
                ops.push(SkillEditOp::AddRule { bullet });
            }
        }
        if ops.is_empty() {
            continue;
        }

        let fm = existing
            .map(|s| s.frontmatter.clone())
            .unwrap_or_else(|| SkillFrontmatter {
                name: skill_name.clone(),
                description: format!(
                    "Use when editing {} files to prevent recurring verification failures and compiler/test regressions.",
                    scope_label
                ),
                version: "1.0.0".to_string(),
                author: Some("minicode-sleep".to_string()),
                category: Some("quality".to_string()),
                kind: Some("workflow".to_string()),
                triggers: vec![
                    scope_slug.clone(),
                    "invariants".to_string(),
                    "regression".to_string(),
                ],
                allowed_tools: vec![
                    "read_file".to_string(),
                    "patch_file".to_string(),
                    "power_verify".to_string(),
                ],
                ..Default::default()
            });

        let patch = SkillEditPatch {
            skill_name: skill_name.clone(),
            rationale: format!(
                "Consolidate {} recurring {} gotcha(s) into project invariants",
                ops.len(),
                scope_label
            ),
            ops,
        };
        evaluate_and_stage_patch(
            workspace_root,
            existing,
            fm,
            &base_instructions,
            &patch,
            false,
            &catalog,
            &mut staged_updates,
            &mut rejected_candidates,
            &mut touched_names,
        );
    }

    // -------------------------------------------------------------------------
    // Phase C: Optional Bounded LLM Optimizer Pass for Degraded / Low-Quality Skills
    // -------------------------------------------------------------------------
    if opts.use_llm && staged_updates.len() < opts.max_candidates {
        let (provider, model) = SkillSpectorEngine::resolve_llm_runtime(workspace_root).await;
        let rej_buf = RejectedEditBuffer::load(workspace_root);

        for skill in &project_skills {
            if staged_updates.len() >= opts.max_candidates {
                break;
            }
            if touched_names.contains(&skill.name) {
                continue;
            }
            let eval = SkillEvaluatorEngine::evaluate_skill_static(skill, &catalog, workspace_root);
            let is_degraded = telemetry
                .get(&sanitize_skill_name(&skill.name))
                .is_some_and(|s| s.is_degraded());
            if !is_degraded && eval.tier1_quality.quality_score >= 82 {
                continue;
            }

            let neg_constraints = rej_buf.format_negative_constraints(&skill.name, 5);
            if let Some(patch) =
                propose_llm_bounded_patch(provider.as_ref(), &model, skill, &eval, &neg_constraints)
                    .await
            {
                evaluate_and_stage_patch(
                    workspace_root,
                    Some(skill),
                    skill.frontmatter.clone(),
                    &skill.instructions,
                    &patch,
                    true,
                    &catalog,
                    &mut staged_updates,
                    &mut rejected_candidates,
                    &mut touched_names,
                );
            }
        }
    }

    let applied_skills = if opts.apply && !staged_updates.is_empty() {
        accept_staged_updates_with_store(store, None).unwrap_or_default()
    } else {
        Vec::new()
    };

    SleepReport {
        gotchas_mined: gotchas.len(),
        episodes_mined: episodes.len(),
        project_skills_audited: project_skills.len(),
        staged_updates,
        applied_skills,
        rejected_candidates,
        archived_redundant_skills,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_and_stage_patch(
    workspace_root: &Path,
    existing: Option<&VaultSkill>,
    fm: SkillFrontmatter,
    base_instructions: &str,
    patch: &SkillEditPatch,
    strict_improvement: bool,
    catalog: &[VaultSkill],
    staged_updates: &mut Vec<StagedSkillUpdate>,
    rejected_candidates: &mut Vec<SleepRejectedCandidate>,
    touched_names: &mut std::collections::HashSet<String>,
) {
    let fp = patch.fingerprint();
    let (new_instructions, ops_applied) = match apply_bounded_patch(base_instructions, patch) {
        Ok(res) => res,
        Err(reason) => {
            rejected_candidates.push(SleepRejectedCandidate {
                skill_name: patch.skill_name.clone(),
                rationale: patch.rationale.clone(),
                reason,
            });
            return;
        }
    };

    let candidate_md = format_skill_markdown(&fm, &new_instructions);
    let candidate_skill = VaultSkill {
        name: fm.name.clone(),
        description: fm.description.clone(),
        scope: SkillScope::Project,
        frontmatter: fm,
        instructions: new_instructions,
        raw_content: candidate_md.clone(),
        path: existing.and_then(|s| s.path.clone()),
        is_active_in_project: true,
    };

    let decision = validate_candidate_skill_edit(
        workspace_root,
        existing,
        &candidate_skill,
        &fp,
        &patch.rationale,
        strict_improvement,
        catalog,
    );

    if !decision.accepted {
        rejected_candidates.push(SleepRejectedCandidate {
            skill_name: patch.skill_name.clone(),
            rationale: patch.rationale.clone(),
            reason: decision.reason,
        });
        return;
    }

    let before_md = existing.map(|s| s.raw_content.as_str()).unwrap_or("");
    let unified_diff = TextDiff::from_lines(before_md, &candidate_md)
        .unified_diff()
        .header("before/SKILL.md", "after/SKILL.md")
        .to_string();

    let update = StagedSkillUpdate {
        skill_name: candidate_skill.name.clone(),
        rationale: patch.rationale.clone(),
        patch_fingerprint: fp,
        ops_applied,
        quality_before: decision.quality_before,
        quality_after: decision.quality_after,
        redundancy_before: decision.redundancy_before,
        redundancy_after: decision.redundancy_after,
        routing_f1_before: decision.routing_f1_before,
        routing_f1_after: decision.routing_f1_after,
        unified_diff,
        candidate_markdown: candidate_md,
        created_at: chrono::Utc::now().to_rfc3339(),
    };

    if save_staged_update(workspace_root, &update).is_ok() {
        touched_names.insert(candidate_skill.name);
        staged_updates.push(update);
    }
}

#[derive(Debug, Deserialize)]
struct RawOptimizerJson {
    rationale: Option<String>,
    #[serde(default)]
    ops: Vec<SkillEditOp>,
}

async fn propose_llm_bounded_patch(
    provider: &dyn Provider,
    model: &str,
    skill: &VaultSkill,
    eval: &crate::vault::evaluator::SkillEvalReport,
    negative_constraints: &str,
) -> Option<SkillEditPatch> {
    let suggestions_text: String = eval
        .tier1_quality
        .suggestions
        .iter()
        .take(5)
        .map(|s| format!("- [{}] {}: {}", s.dimension, s.message, s.remediation))
        .collect::<Vec<_>>()
        .join("\n");

    let prompt = format!(
        "Optimize agent skill `{}` using AT MOST {} bounded edit operations (`add_section`, `add_rule`, `replace_text`, `delete_text`).\n\
         Current Quality: {}/100 | Tokens: ~{} | Max Intra-Redundancy: {:.2} | Routing F1: {:.2}\n\
         Diagnostics:\n{}\n\n\
         {}\n\
         Current Instructions:\n```markdown\n{}\n```\n\n\
         Output ONLY valid JSON:\n\
         {{\"rationale\":\"1 sentence\",\"ops\":[{{\"op\":\"add_rule\",\"bullet\":\"...\"}}]}}",
        skill.name,
        MAX_OPS_PER_STEP,
        eval.tier1_quality.quality_score,
        eval.tier1_quality.estimated_tokens,
        eval.tier2_overlap.max_intra_section_redundancy,
        eval.tier2_overlap.routing.f1,
        if suggestions_text.is_empty() {
            "Degraded runtime telemetry — sharpen verification steps and remove vague prose."
                .to_string()
        } else {
            suggestions_text
        },
        negative_constraints,
        crate::utils::strings::truncate_ellipsis(&skill.instructions, 3200)
    );

    let messages = vec![Message::user(prompt)];
    let options = CompletionOptions {
        model: model.to_string(),
        temperature: 0.15,
        max_tokens: 900,
        system_instruction: Some(
            "You are SkillOpt text-space skill optimizer. Emit ONLY a valid JSON object with at most 4 bounded edits. Never add secrets or unsafe shell instructions.".to_string(),
        ),
        thinking_budget: Some(512),
        reasoning_effort: Some("low".to_string()),
        prompt_cache_key: None,
        stream: true,
    };

    let work = async {
        let mut stream = provider
            .stream_completion(&messages, &[], &options)
            .await
            .ok()?;
        let mut raw = String::new();
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(StreamChunk::Delta(d)) => raw.push_str(&d),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let clean = crate::agent::prompt::strip_thought_blocks(&raw);
        let start = clean.find('{')?;
        let end = clean.rfind('}')?;
        if end <= start {
            return None;
        }
        let parsed: RawOptimizerJson = serde_json::from_str(&clean[start..=end]).ok()?;
        if parsed.ops.is_empty() || parsed.ops.len() > MAX_OPS_PER_STEP {
            return None;
        }
        Some(SkillEditPatch {
            skill_name: skill.name.clone(),
            rationale: parsed
                .rationale
                .unwrap_or_else(|| "SkillOpt bounded quality refinement".to_string()),
            ops: parsed.ops,
        })
    };

    tokio::time::timeout(std::time::Duration::from_secs(SLEEP_LLM_TIMEOUT_SECS), work)
        .await
        .ok()
        .flatten()
}

/// Declarative contrasting-polarity heading token pairs that must NEVER be merged/pruned
/// even when their code blocks share high lexical cosine similarity.
const CONTRASTING_HEADING_PAIRS: &[(&str, &str)] = &[
    ("pass", "fail"),
    ("valid", "invalid"),
    ("good", "bad"),
    ("do", "dont"),
    ("dos", "donts"),
    ("allow", "deny"),
    ("before", "after"),
    ("correct", "incorrect"),
    ("positive", "negative"),
    ("recommended", "without"),
    ("read", "write"),
    ("get", "post"),
    ("request", "response"),
    ("client", "server"),
    ("sync", "async"),
    ("vite", "next"),
    ("webpack", "vite"),
];

/// Generic structural heading nouns that indicate sibling framework/variant sections
/// (e.g. `Vite config` vs `Next config`, `Recommended setup` vs `Custom setup`).
const VARIANT_GROUP_NOUNS: &[&str] = &[
    "config",
    "configuration",
    "setup",
    "example",
    "examples",
    "usage",
    "mode",
    "option",
    "options",
];

/// Declarative ecosystem alias table mapping gotcha scope tokens to equivalent workspace stack tokens.
const SCOPE_ALIAS_TABLE: &[(&str, &[&str])] = &[
    ("rust", &["rust", "cargo", "tokio", "rs"]),
    ("tokio", &["rust", "cargo", "tokio", "rs"]),
    (
        "typescript",
        &[
            "typescript",
            "ts",
            "tsx",
            "react",
            "vite",
            "nextjs",
            "node",
            "bun",
        ],
    ),
    (
        "javascript",
        &[
            "javascript",
            "js",
            "jsx",
            "node",
            "bun",
            "react",
            "vite",
            "vue",
            "svelte",
        ],
    ),
    ("react", &["react", "tsx", "jsx", "nextjs", "vite"]),
    ("tailwind", &["tailwind", "tailwindcss", "css"]),
    (
        "python",
        &["python", "py", "pytest", "fastapi", "django", "uv"],
    ),
    ("go", &["go", "golang"]),
];

/// Returns `true` for auto-generated upstream package docs (`minikit_docs/packages/*.md`) and
/// authoritative core specs (`SkillKind::Core`) which `SkillOpt-Sleep` must never rewrite or prune.
#[must_use]
pub(crate) fn is_immutable_upstream_or_core_skill(skill: &VaultSkill) -> bool {
    let lower = skill.name.to_ascii_lowercase();
    let is_doc_prefix = lower.starts_with("minikit-") || lower.starts_with("pkg-");
    let is_doc_path = skill.path.as_ref().is_some_and(|p| {
        p.components()
            .any(|c| matches!(c.as_os_str().to_str(), Some("packages" | "core")))
    });
    skill.kind() == crate::vault::models::SkillKind::Core || is_doc_prefix || is_doc_path
}

/// Returns `true` when a `GlobalGotcha` cites concrete workspace-relative source file paths
/// (e.g. `src/components/sections/SwarmDag.tsx`) and **none** of those cited paths exist inside
/// `workspace_root`, preventing repo-specific pitfalls from leaking across unrelated projects.
#[must_use]
pub(crate) fn gotcha_cites_foreign_workspace_paths(
    workspace_root: &Path,
    gotcha: &crate::vault::models::GlobalGotcha,
) -> bool {
    let mut cited_paths: Vec<String> = Vec::new();
    for field in [
        &gotcha.trigger,
        &gotcha.failed_attempt,
        &gotcha.verified_fix,
    ] {
        for raw_tok in field.split_whitespace() {
            let trimmed = raw_tok.trim_matches(|c: char| {
                matches!(
                    c,
                    '`' | '\'' | '"' | '(' | ')' | '[' | ']' | ',' | ';' | '.' | ':'
                )
            });
            // Strip optional `:line` / `:line:col` suffix
            let path_part = trimmed
                .split_once(':')
                .map(|(p, _)| p)
                .unwrap_or(trimmed)
                .trim_start_matches("./");
            if !path_part.contains('/') || path_part.contains("://") {
                continue;
            }
            let has_code_root = [
                "src/",
                "app/",
                "pages/",
                "components/",
                "crates/",
                "lib/",
                "pkg/",
                "cmd/",
                "tests/",
                "packages/",
                "server/",
                "client/",
            ]
            .iter()
            .any(|prefix| path_part.starts_with(prefix));
            let has_code_ext = Path::new(path_part)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "rs" | "ts"
                            | "tsx"
                            | "js"
                            | "jsx"
                            | "mjs"
                            | "cjs"
                            | "py"
                            | "go"
                            | "vue"
                            | "svelte"
                            | "css"
                            | "scss"
                            | "html"
                    )
                });
            if has_code_root && has_code_ext && !cited_paths.iter().any(|p| p == path_part) {
                cited_paths.push(path_part.to_string());
            }
        }
    }
    if cited_paths.is_empty() {
        return false;
    }
    !cited_paths
        .iter()
        .any(|rel| workspace_root.join(rel).exists())
}

fn tokenize_heading_words(heading: &str) -> std::collections::HashSet<String> {
    heading
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || c.is_ascii_whitespace() || *c == '-' || *c == '_')
        .collect::<String>()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .filter(|w| w.len() >= 2)
        .collect()
}

/// Protects contrasting-polarity sections (e.g. `Pass` vs `Fail`) and distinct sibling variant
/// sections (e.g. `Vite config` vs `Next config`) from destructive cosine pruning.
#[must_use]
pub(crate) fn headings_are_protected_variants(
    heading_a: &str,
    heading_b: &str,
    cosine_similarity: f64,
) -> bool {
    let ta = tokenize_heading_words(heading_a);
    let tb = tokenize_heading_words(heading_b);

    let has_contrasting_pair = CONTRASTING_HEADING_PAIRS.iter().any(|(lhs, rhs)| {
        (ta.contains(*lhs) && tb.contains(*rhs)) || (ta.contains(*rhs) && tb.contains(*lhs))
    });
    if has_contrasting_pair {
        return true;
    }

    let shares_variant_noun = VARIANT_GROUP_NOUNS
        .iter()
        .any(|noun| ta.contains(*noun) && tb.contains(*noun));
    let has_distinct_qualifiers = !ta.is_subset(&tb) && !tb.is_subset(&ta);

    shares_variant_noun && has_distinct_qualifiers && cosine_similarity < 0.92
}

fn collect_workspace_scope_tokens(workspace_root: &Path) -> std::collections::HashSet<String> {
    let mut tokens =
        crate::context::workspace_profile::WorkspaceProfile::extract_stack_tokens(workspace_root);
    let (_, code_files, _) =
        crate::context::workspace_profile::WorkspaceProfile::scan(workspace_root);
    for path in code_files.iter().take(60) {
        let label =
            crate::context::workspace_profile::WorkspaceProfile::language_label_for_path(path);
        for tok in label
            .split(|c: char| !c.is_ascii_alphanumeric())
            .map(str::to_ascii_lowercase)
            .filter(|t| t.len() >= 2)
        {
            tokens.insert(tok);
        }
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            tokens.insert(ext.to_ascii_lowercase());
        }
    }
    tokens
}

/// Evaluates whether a global gotcha's `context_scope` (e.g. `"Rust/Tokio"`, `"TypeScript/React"`)
/// intersects the current workspace's detected stack & source-language token set.
#[must_use]
pub(crate) fn scope_matches_workspace_stack(
    scope_label: &str,
    workspace_tokens: &std::collections::HashSet<String>,
) -> bool {
    let scope_tokens: Vec<String> = scope_label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .filter(|t| t.len() >= 2)
        .collect();
    if scope_tokens.is_empty() {
        return false;
    }

    scope_tokens.iter().any(|tok| {
        if workspace_tokens.contains(tok) {
            return true;
        }
        SCOPE_ALIAS_TABLE
            .iter()
            .find(|(key, _)| *key == tok.as_str())
            .is_some_and(|(_, aliases)| aliases.iter().any(|a| workspace_tokens.contains(*a)))
    })
}

#[cfg(test)]
mod sleep_guard_tests {
    use super::*;

    #[test]
    fn test_sleep_guards_protect_variants_upstream_docs_and_cross_ecosystem_scopes() {
        assert!(headings_are_protected_variants("Pass", "Fail", 0.86));
        assert!(headings_are_protected_variants(
            "Vite config",
            "Next config",
            0.78
        ));
        assert!(headings_are_protected_variants(
            "Recommended config",
            "Without config",
            0.75
        ));
        assert!(!headings_are_protected_variants(
            "Core Invariant",
            "Repeated Reminder",
            0.79
        ));

        let react_ws: std::collections::HashSet<String> =
            ["react", "vite", "typescript", "tailwindcss", "tsx"]
                .into_iter()
                .map(str::to_string)
                .collect();
        assert!(!scope_matches_workspace_stack("Rust/Tokio", &react_ws));
        assert!(scope_matches_workspace_stack("TypeScript/React", &react_ws));
        assert!(scope_matches_workspace_stack("tailwind-v4", &react_ws));
    }

    #[test]
    fn test_minitest7_gotcha_foreign_workspace_paths_guard_blocks_cross_repo_leakage() {
        let ws = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(ws.path().join("src/components/sections")).unwrap();
        std::fs::write(
            ws.path().join("src/components/sections/Hero.tsx"),
            "export function Hero() { return null; }\n",
        )
        .unwrap();

        let foreign = crate::vault::models::GlobalGotcha {
            id: "g1".to_string(),
            trigger: "TS2322 in src/components/sections/SwarmDag.tsx".to_string(),
            context_scope: "TypeScript/React".to_string(),
            failed_attempt: "Mid-turn failure on src/components/sections/dagData.ts".to_string(),
            verified_fix: "Updated src/components/sections/SwarmDag.tsx:14".to_string(),
            created_at: "2026-12-03T00:00:00Z".to_string(),
            occurrence_count: 2,
            ..Default::default()
        };
        assert!(
            gotcha_cites_foreign_workspace_paths(ws.path(), &foreign),
            "Global gotcha citing nonexistent SwarmDag.tsx/dagData.ts must be rejected as foreign"
        );

        let local = crate::vault::models::GlobalGotcha {
            id: "g2".to_string(),
            trigger: "ESLint error in src/components/sections/Hero.tsx".to_string(),
            context_scope: "TypeScript/React".to_string(),
            failed_attempt: "Called setState synchronously in Hero.tsx".to_string(),
            verified_fix: "Moved state update into event callback".to_string(),
            created_at: "2026-12-03T00:00:00Z".to_string(),
            occurrence_count: 2,
            ..Default::default()
        };
        assert!(!gotcha_cites_foreign_workspace_paths(ws.path(), &local));

        let generic = crate::vault::models::GlobalGotcha {
            id: "g3".to_string(),
            trigger: "react-hooks/set-state-in-effect".to_string(),
            context_scope: "TypeScript/React".to_string(),
            failed_attempt: "Synchronous setState inside useEffect".to_string(),
            verified_fix: "Compute derived state during render or in an event handler".to_string(),
            created_at: "2026-12-03T00:00:00Z".to_string(),
            occurrence_count: 2,
            ..Default::default()
        };
        assert!(!gotcha_cites_foreign_workspace_paths(ws.path(), &generic));
    }
}
