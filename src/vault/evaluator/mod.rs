//! SkillEvaluator: 3-Tier Native Rust Skill Quality, Overlap, Routing & Live Lift Suite.
//!
//! Inspired by `NVIDIA/SkillEvaluator` and integrated tightly with `SkillSpector` & `MiniVault`:
//! - **Tier 1 (`quality.rs`)**: Offline `0..=100` static quality & harness compatibility score.
//! - **Tier 2 (`overlap.rs`)**: Zero-LLM Smooth-IDF catalog overlap, intra-skill redundancy, and
//!   BM25F trigger routing Precision/Recall/F1.
//! - **Tier 3 (`lift.rs`)**: Optional live paired Baseline-vs-Treatment **Skill Lift** & `pass@k`
//!   over declarative `evals.toml` task suites.

pub mod lift;
pub mod overlap;
pub mod quality;

use crate::vault::models::VaultSkill;
use crate::vault::skillspector::{InstallRecommendation, SkillSpectorBaseline, SkillSpectorEngine};
use crate::vault::store::VaultStore;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Compact SkillSpector security summary embedded inside [`SkillEvalReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityGateSummary {
    pub risk_score: u8,
    pub recommendation: String,
    pub safe_to_install: bool,
    pub active_findings: usize,
}

/// Complete multi-tier SkillEvaluator report for a single skill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillEvalReport {
    pub skill_name: String,
    pub security: SecurityGateSummary,
    pub tier1_quality: quality::Tier1QualityReport,
    pub tier2_overlap: overlap::Tier2OverlapReport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier3_lift: Option<lift::Tier3LiftReport>,
    pub overall_pass: bool,
}

impl SkillEvalReport {
    /// Renders a concise, structured Markdown summary across all evaluated tiers.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let status_badge = if self.overall_pass {
            "✅ PASS"
        } else {
            "⚠️ NEEDS ATTENTION"
        };
        let mut out = format!(
            "📊 **SkillEvaluator Report: `{}`** — **{}**\n\
             • **Tier 1 Security (SkillSpector)**: `{}/100` (`{}`, {} finding(s))\n\
             • **Tier 1 Quality Score**: **`{}/100`** (Grade `{}` | ~`{}` tokens | {} headings, {} list items, {} code blocks)\n\
             • **Dimensions**: Metadata `{}/20` · Actionability `{}/25` · Context `{}/20` · Resources `{}/15` · Harness `{}/20`\n\
             • **Tier 2 Distinctiveness**: Max catalog overlap `{:.2}` | Max intra-skill redundancy `{:.2}`\n\
             • **Tier 2 BM25F Routing ({})**: Precision `{:.2}` · Recall `{:.2}` · **F1 `{:.2}`** (TP={}, FN={}, FP={}, TN={})\n",
            self.skill_name,
            status_badge,
            self.security.risk_score,
            self.security.recommendation,
            self.security.active_findings,
            self.tier1_quality.quality_score,
            self.tier1_quality.grade,
            self.tier1_quality.estimated_tokens,
            self.tier1_quality.heading_count,
            self.tier1_quality.list_item_count,
            self.tier1_quality.code_block_count,
            self.tier1_quality.dimensions.metadata_discoverability,
            self.tier1_quality.dimensions.structure_actionability,
            self.tier1_quality.dimensions.context_efficiency,
            self.tier1_quality.dimensions.resource_integrity,
            self.tier1_quality.dimensions.harness_compatibility,
            self.tier2_overlap.max_inter_skill_overlap,
            self.tier2_overlap.max_intra_section_redundancy,
            self.tier2_overlap.routing.source,
            self.tier2_overlap.routing.precision,
            self.tier2_overlap.routing.recall,
            self.tier2_overlap.routing.f1,
            self.tier2_overlap.routing.true_positives,
            self.tier2_overlap.routing.false_negatives,
            self.tier2_overlap.routing.false_positives,
            self.tier2_overlap.routing.true_negatives,
        );

        if let Some(ref l) = self.tier3_lift {
            out.push_str(&format!(
                "• **Tier 3 Live Skill Lift (`{}`, k={})**: **`{:+.3}`** (`{}`) | Baseline `pass@k={:.2}` → Treatment `pass@k={:.2}`\n",
                l.model,
                l.trials_per_task,
                l.composite_skill_lift,
                l.verdict.as_str(),
                l.baseline_pass_at_k,
                l.treatment_pass_at_k
            ));
        }

        if !self.tier1_quality.suggestions.is_empty() {
            out.push_str("\n### Tier-1 Quality Suggestions\n");
            for s in &self.tier1_quality.suggestions {
                out.push_str(&format!(
                    "- **[{} / `{}`]** {} — *{}*\n",
                    s.severity.to_ascii_uppercase(),
                    s.dimension,
                    s.message,
                    s.remediation
                ));
            }
        }

        if !self.tier2_overlap.inter_skill_overlaps.is_empty() {
            out.push_str("\n### Tier-2 Inter-Skill Catalog Overlaps\n");
            for o in &self.tier2_overlap.inter_skill_overlaps {
                out.push_str(&format!(
                    "- **`{}`** [{}] — combined `{:.2}` (content `{:.2}`, triggers `{:.2}`, shared: `{}`)\n",
                    o.other_skill,
                    o.severity.to_ascii_uppercase(),
                    o.combined_score,
                    o.content_cosine,
                    o.trigger_jaccard,
                    if o.shared_triggers.is_empty() {
                        "-".to_string()
                    } else {
                        o.shared_triggers.join(", ")
                    }
                ));
            }
        }

        if !self.tier2_overlap.intra_section_redundancies.is_empty() {
            out.push_str("\n### Tier-2 Intra-Skill Section Redundancies\n");
            for r in &self.tier2_overlap.intra_section_redundancies {
                out.push_str(&format!(
                    "- **`{}`** ↔ **`{}`** — cosine `{:.2}` (consider merging or pruning duplicate guidance)\n",
                    r.section_a, r.section_b, r.cosine_similarity
                ));
            }
        }

        if let Some(ref l) = self.tier3_lift {
            if !l.task_outcomes.is_empty() {
                out.push_str("\n### Tier-3 Paired Task Outcomes\n\n| Task | Baseline pass@k | Treatment pass@k | Skill Lift | Avg Token Δ |\n| :--- | :--- | :--- | :--- | :--- |\n");
                for t in &l.task_outcomes {
                    out.push_str(&format!(
                        "| `{}` | `{:.2}` ({}/{}) | `{:.2}` ({}/{}) | **`{:+.3}`** | `{:+}` |\n",
                        t.task_id,
                        t.baseline_pass_at_k,
                        t.baseline_passes,
                        t.trials,
                        t.treatment_pass_at_k,
                        t.treatment_passes,
                        t.trials,
                        t.skill_lift,
                        t.token_delta_avg
                    ));
                }
            }
        }

        out
    }

    /// Formats the report as pretty-printed JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }
}

/// Options for async end-to-end SkillEvaluator runs (`vault_eval` and `minicode skill eval`).
#[derive(Debug, Clone, Copy)]
pub struct EvalOptions {
    pub run_live: bool,
    pub trials_per_task: usize,
}

impl Default for EvalOptions {
    fn default() -> Self {
        Self {
            run_live: false,
            trials_per_task: 1,
        }
    }
}

/// Stateless 3-tier SkillEvaluator orchestrator.
pub struct SkillEvaluatorEngine;

impl SkillEvaluatorEngine {
    /// Runs offline Tier-1 (Security + Quality) and Tier-2 (Overlap + Routing F1) synchronously.
    #[must_use]
    pub fn evaluate_skill_static(
        skill: &VaultSkill,
        catalog: &[VaultSkill],
        workspace_root: &Path,
    ) -> SkillEvalReport {
        let baseline = SkillSpectorBaseline::load_for_workspace(workspace_root);
        let scan = SkillSpectorEngine::scan_vault_skill(skill, Some(&baseline));
        let security = SecurityGateSummary {
            risk_score: scan.risk_score,
            recommendation: scan.recommendation.as_str().to_string(),
            safe_to_install: scan.safe_to_install,
            active_findings: scan.findings.len(),
        };

        let tier1_quality =
            quality::evaluate_tier1_quality_with_catalog(skill, Some(catalog), workspace_root);
        let suite = lift::load_eval_suite_for_skill(skill);
        let (pos, neg) = suite
            .as_ref()
            .map(|s| {
                (
                    s.positive_triggers.as_slice(),
                    s.negative_triggers.as_slice(),
                )
            })
            .unwrap_or((&[], &[]));

        let tier2_overlap =
            overlap::evaluate_tier2_overlap(skill, catalog, workspace_root, pos, neg);

        let overall_pass = scan.recommendation != InstallRecommendation::DoNotInstall
            && tier1_quality.quality_score >= 60
            && tier1_quality.broken_resources.is_empty();

        SkillEvalReport {
            skill_name: skill.name.clone(),
            security,
            tier1_quality,
            tier2_overlap,
            tier3_lift: None,
            overall_pass,
        }
    }

    /// Evaluates a vault skill name or local `SKILL.md` / directory path across Tiers 1, 2, and optionally Tier 3.
    pub async fn evaluate_target_async(
        workspace_root: &Path,
        target: &str,
        opts: EvalOptions,
    ) -> std::result::Result<SkillEvalReport, String> {
        let store = VaultStore::new(workspace_root);
        let catalog = store.list_all_skills_unfiltered();
        let trimmed = target.trim();

        let skill = resolve_target_skill(&store, workspace_root, trimmed)?;
        let mut report = Self::evaluate_skill_static(&skill, &catalog, workspace_root);

        if opts.run_live {
            if let Some(suite) = lift::load_eval_suite_for_skill(&skill) {
                if !suite.tasks.is_empty() {
                    let (provider, model) =
                        SkillSpectorEngine::resolve_llm_runtime(workspace_root).await;
                    if let Some(lift_rep) = lift::run_live_skill_lift(
                        provider,
                        &model,
                        &skill,
                        &suite,
                        opts.trials_per_task,
                    )
                    .await
                    {
                        if lift_rep.verdict == lift::LiftVerdict::NegativeRegression {
                            report.overall_pass = false;
                        }
                        report.tier3_lift = Some(lift_rep);
                    }
                }
            }
        }

        Ok(report)
    }

    /// Evaluates all Project-scoped skills in the workspace across Tiers 1 & 2.
    #[must_use]
    pub fn evaluate_all_project_skills(workspace_root: &Path) -> Vec<SkillEvalReport> {
        let store = VaultStore::new(workspace_root);
        let catalog = store.list_all_skills_unfiltered();
        catalog
            .iter()
            .filter(|s| s.scope == crate::vault::models::SkillScope::Project)
            .map(|s| Self::evaluate_skill_static(s, &catalog, workspace_root))
            .collect()
    }
}

fn resolve_target_skill(
    store: &VaultStore,
    workspace_root: &Path,
    target: &str,
) -> std::result::Result<VaultSkill, String> {
    let candidate = if Path::new(target).is_absolute() {
        Path::new(target).to_path_buf()
    } else {
        workspace_root.join(target)
    };
    if candidate.exists() {
        let skill_md = if candidate.is_dir() {
            let s1 = candidate.join("SKILL.md");
            if s1.is_file() {
                s1
            } else {
                candidate.join("skill.md")
            }
        } else {
            candidate.clone()
        };
        if skill_md.is_file() {
            let content = std::fs::read_to_string(&skill_md)
                .map_err(|e| format!("Failed to read '{}': {}", skill_md.display(), e))?;
            let fallback = skill_md
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("local-skill");
            let (fm, instructions) = crate::vault::models::parse_skill_markdown(&content, fallback);
            return Ok(VaultSkill {
                name: fm.name.clone(),
                description: fm.description.clone(),
                scope: crate::vault::models::SkillScope::Project,
                frontmatter: fm,
                instructions,
                raw_content: content,
                path: Some(skill_md),
                is_active_in_project: true,
            });
        }
    }

    store
        .get_skill_unfiltered(target)
        .map_err(|e| format!("SkillEvaluator target '{}' not found: {}", target, e))
}
