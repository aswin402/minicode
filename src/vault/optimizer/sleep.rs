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

    let project_skills: Vec<VaultSkill> = catalog
        .iter()
        .filter(|s| s.scope == SkillScope::Project)
        .cloned()
        .collect();

    let mut staged_updates = Vec::new();
    let mut rejected_candidates = Vec::new();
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
            .filter(|r| r.cosine_similarity >= 0.58)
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
