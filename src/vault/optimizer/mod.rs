//! SkillOpt: Validation-Gated Text-Space Skill Optimizer, Anti-Drift Guardrails, Snapshots & Sleep.
//!
//! Inspired by `microsoft/SkillOpt` (`arXiv:2605.23904`) and `SkillOpt-Sleep`:
//! - **Bounded Text-Space Edit Algebra**: Limits autonomous skill edits to at most 4 discrete
//!   `AddSection` / `AddRule` / `ReplaceText` / `DeleteText` operations per step with strict
//!   token-growth bounds (the "textual learning rate") to eliminate prompt bloat and drift.
//! - **Strict Multi-Gate Validation**: Candidate skill updates must pass SkillSpector security,
//!   Tier-1 quality, Tier-2 redundancy, and Routing F1 non-regression before promotion.
//! - **Rejected-Edit Buffer**: Persists gate-rejected and rolled-back edits in
//!   `.minicode/vault/rejected_edits.json` and feeds them as negative constraints into future
//!   reflection and consolidation passes.
//! - **Versioned `best_skill.md` Snapshots & Auto-Rollback**: Snapshots skills before autonomous
//!   patches into `.minicode/vault/history/<skill>/` and automatically rolls back if empirical
//!   verification telemetry regresses below the pre-edit baseline.

pub mod sleep;

use crate::constants::{
    SKILL_OPT_MAX_NET_TOKEN_GROWTH, SKILL_OPT_MAX_OPS_PER_STEP, SKILL_OPT_MAX_SKILL_TOKENS,
    SKILL_OPT_PARETO_WEIGHT_QUALITY, SKILL_OPT_PARETO_WEIGHT_REDUNDANCY,
    SKILL_OPT_PARETO_WEIGHT_ROUTING, SKILL_OPT_ROLLBACK_PASS_RATE_DELTA,
};
use crate::vault::evaluator::{quality, SkillEvaluatorEngine};
use crate::vault::models::{
    format_skill_markdown, parse_skill_markdown, sanitize_skill_name, SkillOutcomeStats,
    SkillScope, VaultSkill,
};
use crate::vault::ranking::{fnv1a64, jaccard_stem_similarity};
use crate::vault::skillspector::{SkillSpectorBaseline, SkillSpectorEngine};
use crate::vault::store::VaultStore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Maximum discrete edit operations allowed per autonomous optimization step ("textual learning rate").
pub const MAX_OPS_PER_STEP: usize = SKILL_OPT_MAX_OPS_PER_STEP;
/// Maximum net token increase permitted in a single autonomous skill update.
pub const MAX_NET_TOKEN_GROWTH: usize = SKILL_OPT_MAX_NET_TOKEN_GROWTH;
/// Hard ceiling on total skill tokens after autonomous edits.
pub const MAX_SKILL_TOKENS: usize = SKILL_OPT_MAX_SKILL_TOKENS;
/// Maximum historical rejected-edit records kept in `.minicode/vault/rejected_edits.json`.
const MAX_REJECTED_EDITS: usize = 64;
/// Filename for the persistent rejected-edit buffer.
const REJECTED_EDITS_FILE: &str = "rejected_edits.json";

/// Continuous Pareto utility scalar governing SkillOpt validation-gate acceptance:
/// $U(s) = w_Q \cdot (Q / 100) + w_F \cdot F_1 - w_R \cdot R_{\text{intra}}$.
#[must_use]
pub fn compute_skill_pareto_utility(
    quality_score: u8,
    routing_f1: f64,
    intra_redundancy: f64,
) -> f64 {
    SKILL_OPT_PARETO_WEIGHT_QUALITY * (f64::from(quality_score) / 100.0)
        + SKILL_OPT_PARETO_WEIGHT_ROUTING * routing_f1.clamp(0.0, 1.0)
        - SKILL_OPT_PARETO_WEIGHT_REDUNDANCY * intra_redundancy.clamp(0.0, 1.0)
}

/// A single bounded text-space edit operation on a skill document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SkillEditOp {
    AddSection { heading: String, body: String },
    AddRule { bullet: String },
    ReplaceText { target: String, replacement: String },
    DeleteText { target: String },
}

/// A bounded batch of edit operations (at most [`MAX_OPS_PER_STEP`]) targeting one skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillEditPatch {
    pub skill_name: String,
    pub rationale: String,
    pub ops: Vec<SkillEditOp>,
}

impl SkillEditPatch {
    /// Computes a deterministic FNV-1a fingerprint over `(skill_name, ops)` for deduplication
    /// against the Rejected-Edit Buffer.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        let serialized = serde_json::to_string(&self.ops).unwrap_or_default();
        let payload = format!(
            "{}::{}",
            sanitize_skill_name(&self.skill_name),
            serialized.trim()
        );
        format!("opt-{:016x}", fnv1a64(payload.as_bytes()))
    }
}

/// Applies a bounded [`SkillEditPatch`] to `current_instructions`, enforcing `MAX_OPS_PER_STEP`,
/// `MAX_NET_TOKEN_GROWTH`, `MAX_SKILL_TOKENS`, and semantic bullet deduplication.
pub fn apply_bounded_patch(
    current_instructions: &str,
    patch: &SkillEditPatch,
) -> std::result::Result<(String, usize), String> {
    if patch.ops.is_empty() {
        return Err("SkillEditPatch contains zero operations".to_string());
    }
    if patch.ops.len() > MAX_OPS_PER_STEP {
        return Err(format!(
            "SkillEditPatch exceeds textual learning rate ({} ops > max {})",
            patch.ops.len(),
            MAX_OPS_PER_STEP
        ));
    }

    let old_tokens = current_instructions.chars().count().div_ceil(4);
    let mut working = current_instructions.trim().to_string();
    let mut applied = 0usize;

    for op in &patch.ops {
        match op {
            SkillEditOp::AddSection { heading, body } => {
                let clean_h = heading.trim().trim_start_matches('#').trim();
                let clean_b = body.trim();
                if clean_h.is_empty() || clean_b.is_empty() {
                    continue;
                }
                let already_present = working.lines().any(|l| {
                    l.trim_start_matches('#')
                        .trim()
                        .eq_ignore_ascii_case(clean_h)
                });
                if !already_present {
                    if !working.is_empty() {
                        working.push_str("\n\n");
                    }
                    working.push_str(&format!("## {}\n\n{}", clean_h, clean_b));
                    applied += 1;
                }
            }
            SkillEditOp::AddRule { bullet } => {
                let trimmed = bullet.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let formatted = if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
                    trimmed.to_string()
                } else {
                    format!("- {}", trimmed)
                };
                // Semantic deduplication via stem Jaccard to avoid redundant rule accumulation
                let duplicate = working.lines().any(|line| {
                    let l = line.trim();
                    (l.starts_with("- ") || l.starts_with("* "))
                        && jaccard_stem_similarity(l, &formatted) >= 0.72
                });
                if !duplicate {
                    if !working.is_empty() {
                        working.push('\n');
                    }
                    working.push_str(&formatted);
                    applied += 1;
                }
            }
            SkillEditOp::ReplaceText {
                target,
                replacement,
            } => {
                if !target.is_empty() && working.contains(target.as_str()) {
                    working = working.replacen(target.as_str(), replacement.as_str(), 1);
                    applied += 1;
                }
            }
            SkillEditOp::DeleteText { target } => {
                if !target.is_empty() && working.contains(target.as_str()) {
                    working = working.replacen(target.as_str(), "", 1);
                    while working.contains("\n\n\n") {
                        working = working.replace("\n\n\n", "\n\n");
                    }
                    working = working.trim().to_string();
                    applied += 1;
                }
            }
        }
    }

    if applied == 0 {
        return Err("No edit operations matched or changed the skill document".to_string());
    }

    let new_tokens = working.chars().count().div_ceil(4);
    if new_tokens > MAX_SKILL_TOKENS {
        return Err(format!(
            "Candidate skill exceeds token budget ({} > {} tokens)",
            new_tokens, MAX_SKILL_TOKENS
        ));
    }
    if new_tokens > old_tokens.saturating_add(MAX_NET_TOKEN_GROWTH) {
        return Err(format!(
            "Candidate net token growth (+{}) exceeds step budget (+{} tokens)",
            new_tokens.saturating_sub(old_tokens),
            MAX_NET_TOKEN_GROWTH
        ));
    }

    Ok((working, applied))
}

/// Record of an edit that failed the validation gate or caused post-edit telemetry rollback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedEditRecord {
    pub skill_name: String,
    pub patch_fingerprint: String,
    pub edit_summary: String,
    pub reason: String,
    pub quality_before: u8,
    pub quality_after: u8,
    pub created_at: String,
}

/// Persistent Rejected-Edit Buffer (`.minicode/vault/rejected_edits.json`) preventing
/// autonomous loops from repeating previously failed or regressive skill edits.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RejectedEditBuffer {
    #[serde(default)]
    pub entries: Vec<RejectedEditRecord>,
}

impl RejectedEditBuffer {
    fn path_for(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("vault")
            .join(REJECTED_EDITS_FILE)
    }

    #[must_use]
    pub fn load(workspace_root: &Path) -> Self {
        let path = Self::path_for(workspace_root);
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, workspace_root: &Path) -> std::io::Result<()> {
        let path = Self::path_for(workspace_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string());
        fs::write(path, json)
    }

    #[must_use]
    pub fn contains_fingerprint(&self, fp: &str) -> bool {
        self.entries.iter().any(|e| e.patch_fingerprint == fp)
    }

    pub fn record(&mut self, rec: RejectedEditRecord) {
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.patch_fingerprint == rec.patch_fingerprint)
        {
            *existing = rec;
            return;
        }
        self.entries.push(rec);
        if self.entries.len() > MAX_REJECTED_EDITS {
            let drain_n = self.entries.len() - MAX_REJECTED_EDITS;
            self.entries.drain(0..drain_n);
        }
    }

    /// Formats recent rejected edits for `skill_name` as negative constraints for reflection/optimizer prompts.
    #[must_use]
    pub fn format_negative_constraints(&self, skill_name: &str, limit: usize) -> String {
        let clean = sanitize_skill_name(skill_name);
        let hits: Vec<&RejectedEditRecord> = self
            .entries
            .iter()
            .rev()
            .filter(|e| sanitize_skill_name(&e.skill_name) == clean)
            .take(limit)
            .collect();
        if hits.is_empty() {
            return String::new();
        }
        let mut out = format!(
            "Previously rejected/rolled-back edits for `{}` (DO NOT repeat):\n",
            clean
        );
        for h in hits {
            out.push_str(&format!(
                "  - `{}` (quality {}→{}) — rejected because: {}\n",
                h.edit_summary, h.quality_before, h.quality_after, h.reason
            ));
        }
        out
    }
}

/// Metadata persisted alongside `.minicode/vault/history/<skill>/best_skill.md`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillSnapshotMeta {
    pub skill_name: String,
    pub timestamp_unix: u64,
    pub quality_score: u8,
    pub pre_edit_pass_rate: f64,
    pub edit_summary: String,
    pub patch_fingerprint: String,
    /// `true` while monitoring post-patch empirical telemetry for regressions.
    pub active_after_patch: bool,
}

fn snapshot_dir_for(workspace_root: &Path, skill_name: &str) -> PathBuf {
    workspace_root
        .join(".minicode")
        .join("vault")
        .join("history")
        .join(sanitize_skill_name(skill_name))
}

/// Saves a versioned `best_skill.md` snapshot before promoting an autonomous edit.
pub fn save_best_skill_snapshot(
    workspace_root: &Path,
    skill: &VaultSkill,
    quality_score: u8,
    pre_edit_pass_rate: f64,
    edit_summary: &str,
    patch_fingerprint: &str,
) -> std::io::Result<()> {
    let dir = snapshot_dir_for(workspace_root, &skill.name);
    fs::create_dir_all(&dir)?;
    let raw = if skill.raw_content.trim().is_empty() {
        format_skill_markdown(&skill.frontmatter, &skill.instructions)
    } else {
        skill.raw_content.clone()
    };
    fs::write(dir.join("best_skill.md"), raw)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let meta = SkillSnapshotMeta {
        skill_name: sanitize_skill_name(&skill.name),
        timestamp_unix: now,
        quality_score,
        pre_edit_pass_rate,
        edit_summary: edit_summary.to_string(),
        patch_fingerprint: patch_fingerprint.to_string(),
        active_after_patch: true,
    };
    let json = serde_json::to_string_pretty(&meta).unwrap_or_else(|_| "{}".to_string());
    fs::write(dir.join("snapshot.json"), json)
}

/// Loads the last verified `best_skill.md` snapshot and its metadata for `skill_name`.
#[must_use]
pub fn load_best_skill_snapshot(
    workspace_root: &Path,
    skill_name: &str,
) -> Option<(SkillSnapshotMeta, String)> {
    let dir = snapshot_dir_for(workspace_root, skill_name);
    let meta_raw = fs::read_to_string(dir.join("snapshot.json")).ok()?;
    let meta: SkillSnapshotMeta = serde_json::from_str(&meta_raw).ok()?;
    let content = fs::read_to_string(dir.join("best_skill.md")).ok()?;
    Some((meta, content))
}

/// Restores `skill_name` back to its `best_skill.md` snapshot and records the rolled-back patch
/// in `.minicode/vault/rejected_edits.json`.
pub fn rollback_skill_to_best(
    workspace_root: &Path,
    skill_name: &str,
    reason: &str,
) -> std::result::Result<String, String> {
    let clean = sanitize_skill_name(skill_name);
    let Some((mut meta, best_md)) = load_best_skill_snapshot(workspace_root, &clean) else {
        return Err(format!("No best_skill.md snapshot found for '{}'", clean));
    };

    let target_dir = workspace_root.join(".minicode").join("skills").join(&clean);
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let target_file = target_dir.join("SKILL.md");

    let current_quality = fs::read_to_string(&target_file)
        .ok()
        .map(|raw| {
            let (fm, inst) = parse_skill_markdown(&raw, &clean);
            let s = VaultSkill {
                name: fm.name.clone(),
                description: fm.description.clone(),
                scope: SkillScope::Project,
                frontmatter: fm,
                instructions: inst,
                raw_content: raw,
                path: Some(target_file.clone()),
                is_active_in_project: true,
            };
            quality::evaluate_tier1_quality(&s, workspace_root).quality_score
        })
        .unwrap_or(meta.quality_score);

    fs::write(&target_file, &best_md).map_err(|e| e.to_string())?;

    // Disarm snapshot rollback flag so we do not loop-rollback
    meta.active_after_patch = false;
    let dir = snapshot_dir_for(workspace_root, &clean);
    if let Ok(json) = serde_json::to_string_pretty(&meta) {
        let _ = fs::write(dir.join("snapshot.json"), json);
    }

    // Record the rolled-back edit in the Rejected-Edit Buffer
    let mut buf = RejectedEditBuffer::load(workspace_root);
    buf.record(RejectedEditRecord {
        skill_name: clean.clone(),
        patch_fingerprint: meta.patch_fingerprint.clone(),
        edit_summary: meta.edit_summary.clone(),
        reason: reason.to_string(),
        quality_before: meta.quality_score,
        quality_after: current_quality,
        created_at: chrono::Utc::now().to_rfc3339(),
    });
    let _ = buf.save(workspace_root);

    let store = VaultStore::new(workspace_root);
    store.reset_skill_telemetry_after_patch(&clean);

    tracing::warn!(
        skill = %clean,
        reason = %reason,
        "SkillOpt auto-rollback restored best_skill.md and logged edit to rejected_edits.json"
    );

    Ok(format!(
        "Rolled back `{}` to verified `best_skill.md` snapshot (reason: {}).",
        clean, reason
    ))
}

/// Called from `VaultStore::record_skill_verification_outcome`: automatically rolls back a
/// recently autonomously-patched skill if its empirical verification pass rate degrades sharply
/// below the pre-edit checkpoint.
pub fn maybe_auto_rollback_on_regression(
    workspace_root: &Path,
    skill_name: &str,
    stats: &SkillOutcomeStats,
) -> Option<String> {
    if !stats.is_degraded() {
        return None;
    }
    let (meta, _) = load_best_skill_snapshot(workspace_root, skill_name)?;
    if !meta.active_after_patch {
        return None;
    }
    let current_rate = stats.smoothed_pass_rate();
    if current_rate + SKILL_OPT_ROLLBACK_PASS_RATE_DELTA < meta.pre_edit_pass_rate {
        let reason = format!(
            "Post-edit telemetry regressed (smoothed pass rate {:.2} < pre-edit {:.2}, {} failures)",
            current_rate, meta.pre_edit_pass_rate, stats.verify_failures
        );
        return rollback_skill_to_best(workspace_root, skill_name, &reason).ok();
    }
    None
}

/// Outcome of the SkillOpt multi-gate candidate validation check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationGateDecision {
    pub accepted: bool,
    pub reason: String,
    pub quality_before: u8,
    pub quality_after: u8,
    pub redundancy_before: f64,
    pub redundancy_after: f64,
    pub routing_f1_before: f64,
    pub routing_f1_after: f64,
    pub utility_before: f64,
    pub utility_after: f64,
    pub security_safe: bool,
}

/// Runs the strict SkillOpt validation gate across SkillSpector Security, Rejected-Edit Buffer,
/// and the unified Pareto utility objective $U(s)$ over Tier-1 Quality, Tier-2 Redundancy,
/// and Routing F1. Rejections are logged into `.minicode/vault/rejected_edits.json`.
#[allow(clippy::too_many_arguments)]
pub fn validate_candidate_skill_edit(
    workspace_root: &Path,
    current_skill: Option<&VaultSkill>,
    candidate_skill: &VaultSkill,
    patch_fingerprint: &str,
    edit_summary: &str,
    strict_improvement: bool,
    catalog: &[VaultSkill],
) -> ValidationGateDecision {
    let mut rej_buf = RejectedEditBuffer::load(workspace_root);

    let (q_before, r_before, f1_before) = if let Some(cur) = current_skill {
        let rep = SkillEvaluatorEngine::evaluate_skill_static(cur, catalog, workspace_root);
        (
            rep.tier1_quality.quality_score,
            rep.tier2_overlap.max_intra_section_redundancy,
            rep.tier2_overlap.routing.f1,
        )
    } else {
        (0, 0.0, 0.0)
    };
    let u_before = compute_skill_pareto_utility(q_before, f1_before, r_before);

    // 1. Rejected-Edit Buffer gate
    if rej_buf.contains_fingerprint(patch_fingerprint) {
        return ValidationGateDecision {
            accepted: false,
            reason: format!(
                "Patch fingerprint '{}' already exists in Rejected-Edit Buffer",
                patch_fingerprint
            ),
            quality_before: q_before,
            quality_after: q_before,
            redundancy_before: r_before,
            redundancy_after: r_before,
            routing_f1_before: f1_before,
            routing_f1_after: f1_before,
            utility_before: u_before,
            utility_after: u_before,
            security_safe: true,
        };
    }

    // 2. SkillSpector Security gate
    let baseline = SkillSpectorBaseline::load_for_workspace(workspace_root);
    let scan = SkillSpectorEngine::scan_raw_markdown(
        &candidate_skill.name,
        "SKILL.md",
        &candidate_skill.raw_content,
        candidate_skill.scope,
    );
    let scan_filtered = crate::vault::skillspector::SkillScanReport::from_raw_findings(
        scan.skill_name,
        scan.target_path,
        scan.inventory,
        scan.findings,
        Some(&baseline),
    );
    let security_safe = scan_filtered.safe_to_install;

    // 3. Tier-1 Quality & Tier-2 Overlap/Routing evaluation on candidate
    let mut eval_catalog: Vec<VaultSkill> = catalog
        .iter()
        .filter(|s| !s.name.eq_ignore_ascii_case(&candidate_skill.name))
        .cloned()
        .collect();
    eval_catalog.push(candidate_skill.clone());

    let after_eval =
        SkillEvaluatorEngine::evaluate_skill_static(candidate_skill, &eval_catalog, workspace_root);
    let q_after = after_eval.tier1_quality.quality_score;
    let r_after = after_eval.tier2_overlap.max_intra_section_redundancy;
    let f1_after = after_eval.tier2_overlap.routing.f1;
    let top_inter_overlap = after_eval
        .tier2_overlap
        .inter_skill_overlaps
        .iter()
        .max_by(|a, b| {
            a.combined_score
                .partial_cmp(&b.combined_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    let inter_overlap_penalty = top_inter_overlap
        .filter(|o| o.combined_score > crate::vault::evaluator::overlap::INTER_SKILL_OVERLAP_HIGH)
        .map(|o| {
            (o.combined_score - crate::vault::evaluator::overlap::INTER_SKILL_OVERLAP_HIGH) * 0.25
        })
        .unwrap_or(0.0);
    let u_after =
        (compute_skill_pareto_utility(q_after, f1_after, r_after) - inter_overlap_penalty).max(0.0);

    let hygiene_err = after_eval
        .tier1_quality
        .hygiene_findings
        .iter()
        .find(|f| f.severity == crate::vault::evaluator::hygiene::HygieneSeverity::Error);

    let reject_reason: Option<String> = if !security_safe {
        Some(format!(
            "SkillSpector security gate blocked candidate (risk {}/100, {})",
            scan_filtered.risk_score,
            scan_filtered.recommendation.as_str()
        ))
    } else if let Some(hf) = hygiene_err {
        Some(format!(
            "SkillEvaluator hygiene gate blocked candidate ([{}] {}:{} — {})",
            hf.rule_id, hf.file, hf.line, hf.message
        ))
    } else if current_skill.is_none()
        && top_inter_overlap.is_some_and(|o| {
            o.combined_score >= crate::vault::evaluator::overlap::INTER_SKILL_OVERLAP_HIGH
        })
    {
        let dup = top_inter_overlap
            .map(|o| format!("`{}` (overlap {:.2})", o.other_skill, o.combined_score))
            .unwrap_or_default();
        Some(format!(
            "Inter-skill overlap gate blocked redundant new skill — overlaps strongly with existing canonical skill {dup}; merge delta rules via `vault_update` instead"
        ))
    } else if !after_eval.tier1_quality.broken_resources.is_empty() {
        Some(format!(
            "Candidate introduces broken resource link(s): {}",
            after_eval.tier1_quality.broken_resources.join(", ")
        ))
    } else if after_eval.tier2_overlap.routing.source == "evals.toml" && f1_after + 0.01 < f1_before
    {
        Some(format!(
            "Candidate regressed evals.toml routing F1 ({:.2} → {:.2})",
            f1_before, f1_after
        ))
    } else if current_skill.is_some() {
        let min_required = if strict_improvement {
            u_before + 0.005
        } else {
            u_before - 0.025
        };
        if u_after < min_required {
            Some(format!(
                "Pareto utility gate rejected candidate (U {:.3} → {:.3} | quality {}→{}, redundancy {:.2}→{:.2}, F1 {:.2}→{:.2})",
                u_before, u_after, q_before, q_after, r_before, r_after, f1_before, f1_after
            ))
        } else {
            None
        }
    } else if q_after < 55 {
        Some(format!(
            "New candidate skill quality score too low ({}/100 < 55)",
            q_after
        ))
    } else {
        None
    };

    if let Some(reason) = reject_reason {
        rej_buf.record(RejectedEditRecord {
            skill_name: sanitize_skill_name(&candidate_skill.name),
            patch_fingerprint: patch_fingerprint.to_string(),
            edit_summary: edit_summary.to_string(),
            reason: reason.clone(),
            quality_before: q_before,
            quality_after: q_after,
            created_at: chrono::Utc::now().to_rfc3339(),
        });
        let _ = rej_buf.save(workspace_root);
        return ValidationGateDecision {
            accepted: false,
            reason,
            quality_before: q_before,
            quality_after: q_after,
            redundancy_before: r_before,
            redundancy_after: r_after,
            routing_f1_before: f1_before,
            routing_f1_after: f1_after,
            utility_before: u_before,
            utility_after: u_after,
            security_safe,
        };
    }

    ValidationGateDecision {
        accepted: true,
        reason: format!(
            "Passed all gates (U {:.3} → {:.3} | quality {}→{}, redundancy {:.2}→{:.2}, F1 {:.2}→{:.2})",
            u_before, u_after, q_before, q_after, r_before, r_after, f1_before, f1_after
        ),
        quality_before: q_before,
        quality_after: q_after,
        redundancy_before: r_before,
        redundancy_after: r_after,
        routing_f1_before: f1_before,
        routing_f1_after: f1_after,
        utility_before: u_before,
        utility_after: u_after,
        security_safe,
    }
}
