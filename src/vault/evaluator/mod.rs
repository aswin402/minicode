//! SkillEvaluator: 3-Tier Native Rust Skill Quality, Hygiene, Overlap, Routing, Rubric & Live Lift Suite.
//!
//! Full native Rust realization of `NVIDIA/SkillEvaluator` tightly integrated with `SkillSpector` & `MiniVault`:
//! - **Tier 1 (`quality.rs` + `hygiene.rs`)**: Offline `0..=100` static quality, harness compatibility,
//!   zero-regex PII/local-path hygiene scan (`pii-scan`), and Tree-sitter bundled script syntax/shell linting (`lint-scripts`).
//! - **Tier 2 (`overlap.rs`)**: Zero-LLM Smooth-IDF catalog overlap, intra-skill redundancy, and
//!   BM25F trigger routing Precision/Recall/F1.
//! - **Tier 3 (`lift.rs` + `stats.rs` + `synth.rs`)**: Live paired Baseline-vs-Treatment **Skill Lift**,
//!   unbiased `pass@k` + consistency `pass^k`, statistical rigor (95% Wilson CI, Exact McNemar's test,
//!   Paired Bootstrap 95% CI, Dataset Sufficiency), synthetic non-leaking eval generation, anti-leakage
//!   grader validation (`validate-grader`), and fresh-context LLM-as-a-Judge (`rubric-eval`).
//! - **Reporting**: Markdown, JSON, and standards-compliant **SARIF 2.1.0** (`to_sarif()`).

pub mod hygiene;
pub mod lift;
pub mod overlap;
pub mod quality;
pub mod stats;
pub mod synth;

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
    pub grader_audit: Option<synth::GraderAuditReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rubric_eval: Option<synth::RubricEvalReport>,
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
        let hygiene_err = self
            .tier1_quality
            .hygiene_findings
            .iter()
            .filter(|f| f.severity == hygiene::HygieneSeverity::Error)
            .count();
        let hygiene_warn = self
            .tier1_quality
            .hygiene_findings
            .iter()
            .filter(|f| f.severity == hygiene::HygieneSeverity::Warning)
            .count();

        let mut out = format!(
            "📊 **SkillEvaluator Report: `{}`** — **{}**\n\
             • **Tier 1 Security (SkillSpector)**: `{}/100` (`{}`, {} finding(s))\n\
             • **Tier 1 Quality Score**: **`{}/100`** (Grade `{}` | ~`{}` tokens | {} headings, {} list items, {} code blocks)\n\
             • **Tier 1 Hygiene (PII & Script AST)**: {} error(s), {} warning(s), {} total finding(s)\n\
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
            hygiene_err,
            hygiene_warn,
            self.tier1_quality.hygiene_findings.len(),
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

        if let Some(ref g) = self.grader_audit {
            out.push_str(&format!(
                "• **Grader Anti-Leakage Audit ({})**: {} ({} task(s), {} issue(s))\n",
                g.source,
                if g.valid {
                    "✅ VALID"
                } else {
                    "⚠️ ISSUES"
                },
                g.tasks_audited,
                g.issues.len()
            ));
        }

        if let Some(ref r) = self.rubric_eval {
            out.push_str(&format!(
                "• **Rubric Judge (`{}`)**: **`{}/100`** (Clarity `{:.2}` · Trigger `{:.2}` · Actionability `{:.2}` · Verifiability `{:.2}`)\n",
                r.model,
                r.overall_score,
                r.clarity,
                r.trigger_boundary,
                r.actionability,
                r.verifiability
            ));
        }

        if let Some(ref l) = self.tier3_lift {
            out.push_str(&format!(
                "• **Tier 3 Live Skill Lift (`{}`, k={})**: **`{:+.3}`** (`{}`) | Baseline `pass@k={:.2}` (`pass^k={:.2}`) → Treatment `pass@k={:.2}` (`pass^k={:.2}`)\n",
                l.model,
                l.trials_per_task,
                l.composite_skill_lift,
                l.verdict.as_str(),
                l.baseline_pass_at_k,
                l.baseline_pass_pow_k,
                l.treatment_pass_at_k,
                l.treatment_pass_pow_k
            ));
            if let Some(ref st) = l.statistics {
                out.push_str(&format!(
                    "• **Statistical Rigor (n={})**: Wilson 95% CI Base `[{:.2}, {:.2}]` → Treat `[{:.2}, {:.2}]` | Bootstrap Lift CI `[{:+.3}, {:+.3}]` | McNemar `p={:.4}` ({}) | Sufficiency: {}\n",
                    st.total_paired_trials,
                    st.baseline_pass_rate_ci95.lower,
                    st.baseline_pass_rate_ci95.upper,
                    st.treatment_pass_rate_ci95.lower,
                    st.treatment_pass_rate_ci95.upper,
                    st.composite_lift_bootstrap_ci95.lower,
                    st.composite_lift_bootstrap_ci95.upper,
                    st.mcnemar.p_value,
                    if st.mcnemar.statistically_significant {
                        "significant"
                    } else {
                        "not significant"
                    },
                    if st.sufficiency.sufficient {
                        "✅ sufficient"
                    } else {
                        "⚠️ insufficient"
                    }
                ));
            }
        }

        if !self.tier1_quality.hygiene_findings.is_empty() {
            out.push_str("\n### Tier-1 PII & Bundled Script Hygiene\n");
            for f in &self.tier1_quality.hygiene_findings {
                out.push_str(&format!(
                    "- **[{} / `{}` `{}:{}`]** {} — *{}*\n",
                    f.severity.as_str().to_ascii_uppercase(),
                    f.rule_id,
                    f.file,
                    f.line,
                    f.message,
                    f.remediation
                ));
            }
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

        if let Some(ref g) = self.grader_audit {
            if !g.issues.is_empty() {
                out.push_str("\n### Grader Anti-Leakage Findings\n");
                for issue in &g.issues {
                    out.push_str(&format!(
                        "- **[{} / `{}` task `{}`]** {} — *{}*\n",
                        issue.severity.to_ascii_uppercase(),
                        issue.rule_id,
                        issue.task_id,
                        issue.message,
                        issue.remediation
                    ));
                }
            }
        }

        if let Some(ref r) = self.rubric_eval {
            if !r.summary.trim().is_empty() || !r.improvements.is_empty() {
                out.push_str("\n### Rubric Judge Critique\n");
                if !r.summary.trim().is_empty() {
                    out.push_str(&format!("{}\n", r.summary.trim()));
                }
                for imp in &r.improvements {
                    out.push_str(&format!("- {}\n", imp));
                }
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

    /// Exports findings as a standards-compliant **SARIF 2.1.0** document for CI/CD code scanning
    /// (GitHub Code Scanning, GitLab SAST, IDE SARIF viewers) without external crates.
    #[must_use]
    pub fn to_sarif(&self) -> String {
        let mut results: Vec<serde_json::Value> = Vec::new();
        let artifact_uri = format!("{}/SKILL.md", self.skill_name);

        for hf in &self.tier1_quality.hygiene_findings {
            let level = match hf.severity {
                hygiene::HygieneSeverity::Error => "error",
                hygiene::HygieneSeverity::Warning => "warning",
                hygiene::HygieneSeverity::Info => "note",
            };
            results.push(serde_json::json!({
                "ruleId": hf.rule_id,
                "level": level,
                "message": { "text": format!("{} ({})", hf.message, hf.remediation) },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": format!("{}/{}", self.skill_name, hf.file) },
                        "region": { "startLine": hf.line.max(1) }
                    }
                }]
            }));
        }

        for sug in &self.tier1_quality.suggestions {
            if sug.dimension == "hygiene_security" {
                continue;
            }
            let level = match sug.severity.as_str() {
                "error" => "error",
                "warning" => "warning",
                _ => "note",
            };
            results.push(serde_json::json!({
                "ruleId": format!("EVAL-{}", sug.dimension.to_ascii_uppercase()),
                "level": level,
                "message": { "text": format!("{} ({})", sug.message, sug.remediation) },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": &artifact_uri },
                        "region": { "startLine": 1 }
                    }
                }]
            }));
        }

        for ov in &self.tier2_overlap.inter_skill_overlaps {
            let level = if ov.severity == "high" {
                "warning"
            } else {
                "note"
            };
            results.push(serde_json::json!({
                "ruleId": "EVAL-CATALOG-OVERLAP",
                "level": level,
                "message": {
                    "text": format!(
                        "Overlaps with skill `{}` (combined {:.2}, content {:.2}, triggers {:.2}).",
                        ov.other_skill, ov.combined_score, ov.content_cosine, ov.trigger_jaccard
                    )
                },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": &artifact_uri },
                        "region": { "startLine": 1 }
                    }
                }]
            }));
        }

        if let Some(ref g) = self.grader_audit {
            for issue in &g.issues {
                let level = if issue.severity == "error" {
                    "error"
                } else {
                    "warning"
                };
                results.push(serde_json::json!({
                    "ruleId": issue.rule_id,
                    "level": level,
                    "message": { "text": format!("[task:{}] {} ({})", issue.task_id, issue.message, issue.remediation) },
                    "locations": [{
                        "physicalLocation": {
                            "artifactLocation": { "uri": format!("{}/evals.toml", self.skill_name) },
                            "region": { "startLine": 1 }
                        }
                    }]
                }));
            }
        }

        let doc = serde_json::json!({
            "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
            "version": "2.1.0",
            "runs": [{
                "tool": {
                    "driver": {
                        "name": "minicode-skillevaluator",
                        "version": env!("CARGO_PKG_VERSION"),
                        "informationUri": "https://github.com/NVIDIA/SkillEvaluator"
                    }
                },
                "properties": {
                    "skillName": self.skill_name,
                    "qualityScore": self.tier1_quality.quality_score,
                    "qualityGrade": self.tier1_quality.grade,
                    "securityRiskScore": self.security.risk_score,
                    "routingF1": self.tier2_overlap.routing.f1,
                    "overallPass": self.overall_pass
                },
                "results": results
            }]
        });
        serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_string())
    }
}

/// Options for async end-to-end SkillEvaluator runs (`vault_eval` and `minicode skill eval`).
#[derive(Debug, Clone, Copy, Default)]
pub struct EvalOptions {
    pub run_live: bool,
    pub trials_per_task: usize,
    /// When `true` (or when `run_live` is `true` and `evals.toml` is absent), automatically
    /// synthesizes non-leaking paired evaluation tasks and runs anti-leakage grader validation.
    pub synthesize_evals: bool,
    /// When `true`, runs an independent fresh-context LLM-as-a-Judge rubric evaluation (`rubric-eval`).
    pub run_rubric: bool,
}

/// Stateless 3-tier SkillEvaluator orchestrator.
pub struct SkillEvaluatorEngine;

impl SkillEvaluatorEngine {
    /// Runs offline Tier-1 (Security + Quality + PII/Script Hygiene) and Tier-2 (Overlap + Routing F1 + Grader Audit) synchronously.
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
        let grader_audit = suite
            .as_ref()
            .map(|s| synth::validate_eval_suite(skill, s, "evals.toml"));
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

        let has_hygiene_error = tier1_quality
            .hygiene_findings
            .iter()
            .any(|f| f.severity == hygiene::HygieneSeverity::Error);

        let overall_pass = scan.recommendation != InstallRecommendation::DoNotInstall
            && tier1_quality.quality_score >= 60
            && tier1_quality.broken_resources.is_empty()
            && !has_hygiene_error;

        SkillEvalReport {
            skill_name: skill.name.clone(),
            security,
            tier1_quality,
            tier2_overlap,
            grader_audit,
            rubric_eval: None,
            tier3_lift: None,
            overall_pass,
        }
    }

    /// Evaluates a vault skill name or local `SKILL.md` / directory path across Tiers 1, 2,
    /// optional Rubric Judge (`rubric-eval`), optional Synthetic Eval Generation + Anti-Leakage
    /// Grader Validation, and optional Tier-3 Paired Live Lift + Statistical Rigor.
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

        let needs_llm = opts.run_live || opts.synthesize_evals || opts.run_rubric;
        if needs_llm {
            let (provider, model) = SkillSpectorEngine::resolve_llm_runtime(workspace_root).await;

            if opts.run_rubric {
                report.rubric_eval =
                    synth::run_rubric_eval(provider.as_ref(), &model, &skill).await;
            }

            let loaded_suite = lift::load_eval_suite_for_skill(&skill);
            let effective_suite = match loaded_suite {
                Some(s) if !s.tasks.is_empty() => Some(s),
                _ if opts.synthesize_evals || opts.run_live => {
                    let (synthesized, audit) =
                        synth::synthesize_eval_suite(provider.as_ref(), &model, &skill, 3).await;
                    report.grader_audit = Some(audit);
                    Some(synthesized)
                }
                _ => None,
            };

            if opts.run_live {
                if let Some(suite) = effective_suite {
                    if !suite.tasks.is_empty() {
                        let trials = opts.trials_per_task.max(1);
                        if let Some(lift_rep) =
                            lift::run_live_skill_lift(provider, &model, &skill, &suite, trials)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::models::{SkillFrontmatter, SkillScope};

    #[test]
    fn test_sarif_export_includes_hygiene_and_quality_findings() {
        let ws = tempfile::tempdir().unwrap();
        let body = "# Leaky Skill\n\nContact ops@acmecorp.io and check `/home/jdoe/secrets`.\n";
        let skill = VaultSkill {
            name: "leaky-demo".to_string(),
            description: "Demo".to_string(),
            scope: SkillScope::Project,
            frontmatter: SkillFrontmatter {
                name: "leaky-demo".to_string(),
                description: "Demo".to_string(),
                ..Default::default()
            },
            instructions: body.to_string(),
            raw_content: format!("---\nname: leaky-demo\ndescription: Demo\n---\n\n{body}"),
            path: None,
            is_active_in_project: true,
        };

        let report =
            SkillEvaluatorEngine::evaluate_skill_static(&skill, &[skill.clone()], ws.path());
        assert!(!report.tier1_quality.hygiene_findings.is_empty());

        let sarif_raw = report.to_sarif();
        let sarif: serde_json::Value = serde_json::from_str(&sarif_raw).unwrap();
        assert_eq!(sarif["version"], "2.1.0");
        let results = sarif["runs"][0]["results"].as_array().unwrap();
        assert!(results.iter().any(|r| r["ruleId"] == "PII-PATH"));
        assert!(results.iter().any(|r| r["ruleId"] == "PII-EMAIL"));
    }
}
