//! Native Karpathy 4-Principle Surgical Scope & Agentic Context Hygiene Engine.
//!
//! Modularized cleanly into domain submodules:
//! - `diff_parser.rs` — Deterministic unified-diff hunk interval state machine.
//! - `ast_audit.rs` — Tree-sitter CST traversal (connected conditional chains, executable regex nodes, test-subtree pruning).
//! - `cohesion.rs` — `CodeGraph` undirected BFS connected-component cohesion (LCOM).
//! - `hygiene.rs` — Algebraic 3-tier Context-Rot Guard & lean workspace rules hygiene auditor.
//! - `tests.rs` — Multi-language unit tests (Rust, Python, JS/TS, CodeGraph cohesion).
//!
//! Zero regex, zero panics, pure AST/graph algorithms and algebraic types.

mod ast_audit;
mod cohesion;
mod diff_parser;
mod hygiene;
#[cfg(test)]
mod tests;

pub use hygiene::{
    audit_workspace_instruction_hygiene, format_agentic_hygiene_markdown, AgenticHygieneReport,
    ContextRotTier, RulesFileHygiene, LEAN_RULES_MAX_LINES, LEAN_RULES_WARN_LINES,
};

use crate::agent::verification_barrier::{SessionQualityTelemetry, TestFreshnessState};
use crate::context::graph::CodeGraph;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// The four Karpathy senior engineering discipline axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KarpathyPrinciple {
    ThinkBeforeCoding,
    SimplicityFirst,
    SurgicalChanges,
    GoalDrivenExecution,
}

impl KarpathyPrinciple {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ThinkBeforeCoding => "Think Before Coding",
            Self::SimplicityFirst => "Simplicity First",
            Self::SurgicalChanges => "Surgical Changes",
            Self::GoalDrivenExecution => "Goal-Driven Execution",
        }
    }
}

/// Individual finding emitted by the deterministic Karpathy diff/scope auditor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KarpathyFinding {
    pub principle: KarpathyPrinciple,
    pub severity: String,
    pub message: String,
    pub fix_hint: String,
}

/// Complete deterministic Karpathy 4-Principle audit report for an active diff/task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KarpathyAuditReport {
    pub score: u8,
    pub surgical_pass: bool,
    pub files_touched: usize,
    pub added_lines: usize,
    pub removed_lines: usize,
    pub out_of_scope_files: Vec<String>,
    pub churn_only_files: Vec<String>,
    pub findings: Vec<KarpathyFinding>,
}

/// Deterministically evaluates a unified diff against the 4 Karpathy principles using
/// unified-diff hunk intervals, Tree-sitter AST analysis, and `CodeGraph` cohesion metrics.
#[must_use]
pub fn audit_karpathy_discipline(
    workspace_root: &Path,
    unified_diff: &str,
    planned_target_files: &[String],
) -> KarpathyAuditReport {
    let parsed_files = diff_parser::parse_unified_diff(unified_diff);
    let code_graph = CodeGraph::try_get_or_load_fast(workspace_root);

    let normalized_planned: BTreeSet<String> = planned_target_files
        .iter()
        .map(|p| p.trim().trim_start_matches("./").replace('\\', "/"))
        .filter(|p| !p.is_empty())
        .collect();

    let mut total_added = 0usize;
    let mut total_removed = 0usize;
    let mut out_of_scope = Vec::new();
    let mut churn_only = Vec::new();
    let mut monolith_files = Vec::new();
    let mut conditional_ladders = Vec::new();
    let mut regex_heavy_files = Vec::new();

    for file_diff in &parsed_files {
        let norm = file_diff.path.trim_start_matches("./").replace('\\', "/");
        total_added += file_diff.added;
        total_removed += file_diff.removed;

        let is_internal_meta = norm.starts_with(".minicode/") || norm.starts_with("minikit_docs/");
        if !normalized_planned.is_empty()
            && !is_internal_meta
            && !normalized_planned.contains(&norm)
        {
            out_of_scope.push(norm.clone());
        }
        if (file_diff.added + file_diff.removed) >= 4 && file_diff.substantive_changes == 0 {
            churn_only.push(norm.clone());
        }

        if let Some(ast) = ast_audit::analyze_changed_file_ast(
            workspace_root,
            &norm,
            file_diff,
            code_graph.as_deref(),
        ) {
            if ast.is_structural_monolith(file_diff.substantive_added, file_diff.removed) {
                let cluster_note =
                    if ast.disconnected_clusters >= ast_audit::MIN_MONOLITH_DISCONNECTED_CLUSTERS {
                        format!(", {} disconnected clusters", ast.disconnected_clusters)
                    } else {
                        String::new()
                    };
                monolith_files.push(format!(
                    "{norm} ({} prod lines, {} top-level items{cluster_note})",
                    ast.prod_lines, ast.top_level_items
                ));
            }
            if let Some((line, branches)) = ast.max_conditional_chain {
                if branches >= ast_audit::MIN_CONNECTED_LADDER_BRANCHES {
                    conditional_ladders.push(format!("{norm}:L{line} ({branches}-branch chain)"));
                }
            }
            if ast.regex_usages_in_diff >= ast_audit::MIN_AST_REGEX_USAGES {
                regex_heavy_files.push(format!(
                    "{norm} ({} AST regex nodes)",
                    ast.regex_usages_in_diff
                ));
            }
        }
    }

    let mut findings = Vec::new();
    let mut score: u8 = 100;

    if !out_of_scope.is_empty() {
        score = score.saturating_sub(15);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SurgicalChanges,
            severity: "WARN".to_string(),
            message: format!(
                "{} modified file(s) fall outside planned `target_files`: {}",
                out_of_scope.len(),
                join_preview(&out_of_scope, 5)
            ),
            fix_hint: "Revert unrequested drive-by edits or explicitly justify why these files belong to the requested scope.".to_string(),
        });
    }

    if !churn_only.is_empty() {
        score = score.saturating_sub(10);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SurgicalChanges,
            severity: "WARN".to_string(),
            message: format!(
                "{} file(s) contain only whitespace/comment churn with zero logic edits: {}",
                churn_only.len(),
                join_preview(&churn_only, 5)
            ),
            fix_hint: "Drop cosmetic comment/formatting churn in untouched files so diffs trace strictly to the task.".to_string(),
        });
    }

    if !monolith_files.is_empty() {
        score = score.saturating_sub(10);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SimplicityFirst,
            severity: "INFO".to_string(),
            message: format!(
                "Structural monolith growth detected in {} file(s): {}",
                monolith_files.len(),
                join_preview(&monolith_files, 5)
            ),
            fix_hint: "Split unrelated domains into clean, focused folders/modules (< ~250 lines) instead of accumulating multiple responsibilities in one file.".to_string(),
        });
    } else if total_added > 600 && total_removed < 20 && parsed_files.len() <= 2 {
        score = score.saturating_sub(10);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SimplicityFirst,
            severity: "INFO".to_string(),
            message: format!(
                "High concentrated net growth (+{total_added}/-{total_removed} across {} file(s)).",
                parsed_files.len()
            ),
            fix_hint: "Apply the Senior Engineer Test: cut single-use wrappers, speculative flags, or redundant helpers and keep modules cleanly separated.".to_string(),
        });
    }

    if !conditional_ladders.is_empty() {
        score = score.saturating_sub(5);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SimplicityFirst,
            severity: "INFO".to_string(),
            message: format!(
                "Connected `if`/`else if`/`elif` dispatch ladder detected in: {}",
                join_preview(&conditional_ladders, 5)
            ),
            fix_hint: "Replace multi-branch conditional ladders with algebraic `enum`/`match` dispatch, declarative lookup tables, or structured algorithms.".to_string(),
        });
    }

    if !regex_heavy_files.is_empty() {
        score = score.saturating_sub(5);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SimplicityFirst,
            severity: "INFO".to_string(),
            message: format!(
                "Repeated executable regex usages detected via AST in: {}",
                join_preview(&regex_heavy_files, 5)
            ),
            fix_hint: "Avoid regex in unwanted places — prefer Tree-sitter AST parsing, finite-state machines, or deterministic token/data-structure algorithms.".to_string(),
        });
    }

    let freshness = SessionQualityTelemetry::get_snapshot(workspace_root)
        .map(|s| s.test_freshness)
        .unwrap_or_default();
    if total_added + total_removed > 0 {
        match freshness {
            TestFreshnessState::Failed { failed } => {
                score = score.saturating_sub(20);
                findings.push(KarpathyFinding {
                    principle: KarpathyPrinciple::GoalDrivenExecution,
                    severity: "WARN".to_string(),
                    message: format!("Latest recorded test run failed ({failed} failure(s))."),
                    fix_hint:
                        "Fix failing assertions and re-run tests via `power_verify` until green."
                            .to_string(),
                });
            }
            TestFreshnessState::Stale { .. } => {
                score = score.saturating_sub(8);
                findings.push(KarpathyFinding {
                    principle: KarpathyPrinciple::GoalDrivenExecution,
                    severity: "INFO".to_string(),
                    message: "Code was edited after the last test run (test freshness is stale)."
                        .to_string(),
                    fix_hint: "Re-run the verification test suite before completing the task."
                        .to_string(),
                });
            }
            TestFreshnessState::NotRun | TestFreshnessState::Passed { .. } => {}
        }
    }

    let surgical_pass = out_of_scope.is_empty() && churn_only.is_empty();
    KarpathyAuditReport {
        score,
        surgical_pass,
        files_touched: parsed_files.len(),
        added_lines: total_added,
        removed_lines: total_removed,
        out_of_scope_files: out_of_scope,
        churn_only_files: churn_only,
        findings,
    }
}

fn join_preview(items: &[String], limit: usize) -> String {
    items
        .iter()
        .take(limit)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

/// Formats a compact markdown section for `power_review` static audit output.
#[must_use]
pub fn format_karpathy_audit_markdown(report: &KarpathyAuditReport) -> String {
    if report.files_touched == 0 {
        return String::new();
    }
    let badge = if report.surgical_pass && report.findings.is_empty() {
        "✔ SURGICAL"
    } else if report.surgical_pass {
        "• CLEAN (ADVISORY)"
    } else {
        "! SCOPE DRIFT"
    };
    let mut out = format!(
        "\n### 🎯 Karpathy Discipline Audit (`multica-ai/andrej-karpathy-skills`): **{}** ({}/100 | {} files, +{}/-{})\n",
        badge, report.score, report.files_touched, report.added_lines, report.removed_lines
    );
    for f in &report.findings {
        out.push_str(&format!(
            "- **[{} | {}]** {} — *{}*\n",
            f.severity,
            f.principle.label(),
            f.message,
            f.fix_hint
        ));
    }
    out
}
