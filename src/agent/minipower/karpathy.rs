//! Native Karpathy 4-Principle Surgical Scope & Agentic Context Hygiene Engine.
//!
//! Unites:
//! - `multica-ai/andrej-karpathy-skills`: deterministic git-diff surgical-scope, drive-by
//!   comment/whitespace churn, simplicity bloat ratio, and goal-driven test freshness checks.
//! - `shanraisshan/claude-code-best-practice`: algebraic 3-tier Context-Rot Guard (`<35%`,
//!   `35..59%`, `>=60%`) and Lean Workspace Instruction File Hygiene Auditor (`.minicode/minicode.md`,
//!   `AGENTS.md`, `CLAUDE.md` <= 120 lines recommended, <= 200 lines ceiling).
//!
//! Zero regex, zero panics, pure linear scans and algebraic types.

use crate::agent::verification_barrier::{SessionQualityTelemetry, TestFreshnessState};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Recommended lean ceiling for root project instruction files (`claude-code-best-practice`).
pub const LEAN_RULES_WARN_LINES: usize = 120;
/// Hard over-budget line threshold where instruction files cause context rot.
pub const LEAN_RULES_MAX_LINES: usize = 200;

/// Single-file substantive net growth ceiling above which modular folder splitting is advised.
const SINGLE_FILE_MONOLITH_ADDED_LINES: usize = 350;
/// Added `else if` / `elif` branch density threshold per file in one diff.
const ELSE_IF_LADDER_THRESHOLD: usize = 6;
/// Added regex construction density threshold per file in one diff.
const REGEX_CONSTRUCTOR_THRESHOLD: usize = 3;

const SOURCE_CODE_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "kt", "cs", "cpp", "cc", "c",
    "h", "hpp", "swift", "rb", "php", "dart", "zig", "scala",
];

const ELSE_IF_LINE_PREFIXES: &[&str] = &[
    "else if ",
    "else if(",
    "} else if ",
    "} else if(",
    "elif ",
    "elif(",
];

const REGEX_CONSTRUCTOR_TOKENS: &[&str] = &[
    "Regex::new(",
    "RegexBuilder::new(",
    "new RegExp(",
    "re.compile(",
    "re.search(",
    "re.match(",
    "regexp.MustCompile(",
    "regexp.Compile(",
];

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

/// Parses changed file paths and per-file added/removed/substantive line stats from a unified git diff (zero regex).
#[derive(Debug, Default)]
struct FileDiffStats {
    added: usize,
    removed: usize,
    substantive_changes: usize,
    substantive_added: usize,
    else_if_branches: usize,
    regex_constructors: usize,
}

fn is_comment_or_whitespace_line(content: &str) -> bool {
    let trimmed = content.trim();
    trimmed.is_empty()
        || trimmed.starts_with("//")
        || trimmed.starts_with('#')
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with("*/")
        || trimmed.starts_with("<!--")
}

fn is_production_source_file(rel_path: &str) -> bool {
    let lower = rel_path.to_ascii_lowercase();
    if lower.contains("/tests/")
        || lower.starts_with("tests/")
        || lower.contains("_test.")
        || lower.contains(".test.")
        || lower.contains(".spec.")
    {
        return false;
    }
    Path::new(&lower)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| SOURCE_CODE_EXTENSIONS.contains(&ext))
}

fn is_else_if_branch_line(content: &str) -> bool {
    let trimmed = content.trim_start();
    ELSE_IF_LINE_PREFIXES
        .iter()
        .any(|&prefix| trimmed.starts_with(prefix))
}

fn count_regex_constructors(content: &str) -> usize {
    let mut count = 0;
    for &tok in REGEX_CONSTRUCTOR_TOKENS {
        if content.contains(tok) {
            count += 1;
        }
    }
    count
}

/// Deterministically evaluates a unified diff against the 4 Karpathy principles.
#[must_use]
pub fn audit_karpathy_discipline(
    workspace_root: &Path,
    unified_diff: &str,
    planned_target_files: &[String],
) -> KarpathyAuditReport {
    let mut per_file: Vec<(String, FileDiffStats)> = Vec::new();
    let mut current_idx: Option<usize> = None;

    for line in unified_diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let b_path = rest
                .split_whitespace()
                .nth(1)
                .map(|s| s.trim_start_matches("b/").to_string())
                .unwrap_or_default();
            if !b_path.is_empty() {
                per_file.push((b_path, FileDiffStats::default()));
                current_idx = Some(per_file.len() - 1);
            } else {
                current_idx = None;
            }
            continue;
        }
        if line.starts_with("+++ ") || line.starts_with("--- ") || line.starts_with("@@ ") {
            continue;
        }
        let Some(idx) = current_idx else {
            continue;
        };
        if let Some(body) = line.strip_prefix('+') {
            per_file[idx].1.added += 1;
            if !is_comment_or_whitespace_line(body) {
                per_file[idx].1.substantive_changes += 1;
                per_file[idx].1.substantive_added += 1;
                if is_else_if_branch_line(body) {
                    per_file[idx].1.else_if_branches += 1;
                }
                per_file[idx].1.regex_constructors += count_regex_constructors(body);
            }
        } else if let Some(body) = line.strip_prefix('-') {
            per_file[idx].1.removed += 1;
            if !is_comment_or_whitespace_line(body) {
                per_file[idx].1.substantive_changes += 1;
            }
        }
    }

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
    let mut else_if_ladders = Vec::new();
    let mut regex_heavy_files = Vec::new();

    for (path, stats) in &per_file {
        let norm = path.trim_start_matches("./").replace('\\', "/");
        total_added += stats.added;
        total_removed += stats.removed;

        let is_internal_meta = norm.starts_with(".minicode/") || norm.starts_with("minikit_docs/");
        if !normalized_planned.is_empty()
            && !is_internal_meta
            && !normalized_planned.contains(&norm)
        {
            out_of_scope.push(norm.clone());
        }
        if (stats.added + stats.removed) >= 4 && stats.substantive_changes == 0 {
            churn_only.push(norm.clone());
        }
        if is_production_source_file(&norm) {
            if stats.substantive_added >= SINGLE_FILE_MONOLITH_ADDED_LINES && stats.removed < 20 {
                monolith_files.push(format!("{norm} (+{} lines)", stats.substantive_added));
            }
            if stats.else_if_branches >= ELSE_IF_LADDER_THRESHOLD {
                else_if_ladders.push(format!("{norm} ({} branches)", stats.else_if_branches));
            }
            if stats.regex_constructors >= REGEX_CONSTRUCTOR_THRESHOLD {
                regex_heavy_files.push(format!("{norm} ({} regexes)", stats.regex_constructors));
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
                out_of_scope
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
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
                churn_only
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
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
                "Single-file monolith growth detected in {} file(s): {}",
                monolith_files.len(),
                monolith_files
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            fix_hint: "Split distinct responsibilities into clean, domain-separated folders/modules (< ~250 lines) instead of writing everything in one file.".to_string(),
        });
    } else if total_added > 600 && total_removed < 20 && per_file.len() <= 2 {
        score = score.saturating_sub(10);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SimplicityFirst,
            severity: "INFO".to_string(),
            message: format!(
                "High concentrated net growth (+{total_added}/-{total_removed} across {} file(s)).",
                per_file.len()
            ),
            fix_hint: "Apply the Senior Engineer Test: cut single-use wrappers, speculative flags, or redundant helpers and keep modules cleanly separated.".to_string(),
        });
    }

    if !else_if_ladders.is_empty() {
        score = score.saturating_sub(5);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SimplicityFirst,
            severity: "INFO".to_string(),
            message: format!(
                "High `else if`/`elif` branch density introduced in: {}",
                else_if_ladders
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            fix_hint: "Replace brittle `if/else` ladders with algebraic `enum`/`match` dispatch, declarative lookup tables, or structured algorithms.".to_string(),
        });
    }

    if !regex_heavy_files.is_empty() {
        score = score.saturating_sub(5);
        findings.push(KarpathyFinding {
            principle: KarpathyPrinciple::SimplicityFirst,
            severity: "INFO".to_string(),
            message: format!(
                "Repeated ad-hoc regex constructions introduced in: {}",
                regex_heavy_files
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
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
        files_touched: per_file.len(),
        added_lines: total_added,
        removed_lines: total_removed,
        out_of_scope_files: out_of_scope,
        churn_only_files: churn_only,
        findings,
    }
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

// =========================================================================
// shanraisshan/claude-code-best-practice — Context-Rot Guard & Rules Hygiene
// =========================================================================

/// Algebraic 3-tier context-rot pressure classifier (`<35%` Green, `35..=59%` Caution, `>=60%` Critical).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextRotTier {
    Green,
    Caution,
    Critical,
}

impl ContextRotTier {
    #[must_use]
    pub const fn classify(context_pressure_pct: u8) -> Self {
        match context_pressure_pct {
            0..=34 => Self::Green,
            35..=59 => Self::Caution,
            _ => Self::Critical,
        }
    }

    /// Formats a targeted context-stewardship directive for Orchestrator guidance.
    #[must_use]
    pub fn orchestrator_directive(self, pct: u8) -> Option<String> {
        match self {
            Self::Green => None,
            Self::Caution => Some(format!(
                "Context Budget Pressure: {pct}% used [Context-Rot CAUTION] — keep main thread <40–50% by delegating broad multi-file searches (`delegate_task(role=\"scout\")`) and parallel waves (`execute_task_dag(from_active_plan=true)`)."
            )),
            Self::Critical => Some(format!(
                "Context Budget Pressure: {pct}% used [Context-Rot CRITICAL] — above 60% budget ceiling; avoid stacking failed retries in main context, use `checkpoint_session` on dead ends, and isolate remaining edits in `power_worktree_task` or `execute_task_dag(from_active_plan=true)`."
            )),
        }
    }
}

/// Hygiene check result for a single workspace rules file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulesFileHygiene {
    pub rel_path: String,
    pub lines: usize,
    pub has_verify_commands: bool,
    pub status: String,
}

/// Workspace-level Agentic Best Practices hygiene report (`power_diagnose`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgenticHygieneReport {
    pub rules_files: Vec<RulesFileHygiene>,
    pub modular_skill_count: usize,
    pub recommendations: Vec<String>,
}

/// Audits workspace instruction files (`.minicode/minicode.md`, `AGENTS.md`, `CLAUDE.md`) for
/// lean line budgets and modular skill hygiene (`shanraisshan/claude-code-best-practice`).
#[must_use]
pub fn audit_workspace_instruction_hygiene(workspace_root: &Path) -> AgenticHygieneReport {
    const RULE_CANDIDATES: &[&str] = &[".minicode/minicode.md", "AGENTS.md", "CLAUDE.md"];
    const VERIFY_CUES: &[&str] = &[
        "cargo test",
        "npm test",
        "bun test",
        "pytest",
        "go test",
        "vitest",
        "jest",
        "cargo clippy",
        "power_verify",
    ];

    let mut rules_files = Vec::new();
    let mut recommendations = Vec::new();

    for rel in RULE_CANDIDATES {
        let full = workspace_root.join(rel);
        let Ok(content) = fs::read_to_string(&full) else {
            continue;
        };
        let lines = content.lines().count();
        let lower = content.to_ascii_lowercase();
        let has_verify_commands = VERIFY_CUES.iter().any(|c| lower.contains(*c));
        let status = if lines > LEAN_RULES_MAX_LINES {
            "OVER_BUDGET"
        } else if lines > LEAN_RULES_WARN_LINES {
            "HEAVY"
        } else {
            "LEAN"
        };
        if lines > LEAN_RULES_MAX_LINES {
            recommendations.push(format!(
                "`{rel}` is {lines} lines (>{LEAN_RULES_MAX_LINES}): move domain rules into modular `.minicode/skills/<name>/SKILL.md` so main context stays lean."
            ));
        }
        if !has_verify_commands {
            recommendations.push(format!(
                "`{rel}` omits explicit build/test verification commands: add exact test & lint commands for deterministic verification loops."
            ));
        }
        rules_files.push(RulesFileHygiene {
            rel_path: (*rel).to_string(),
            lines,
            has_verify_commands,
            status: status.to_string(),
        });
    }

    let skills_dir = workspace_root.join(".minicode/skills");
    let modular_skill_count = fs::read_dir(&skills_dir)
        .map(|it| it.flatten().count())
        .unwrap_or(0);

    AgenticHygieneReport {
        rules_files,
        modular_skill_count,
        recommendations,
    }
}

/// Formats `AgenticHygieneReport` as markdown for `power_diagnose`.
#[must_use]
pub fn format_agentic_hygiene_markdown(report: &AgenticHygieneReport) -> String {
    let mut out = String::from(
        "\n### 🧠 Agentic Best Practices & Context Hygiene (`shanraisshan/claude-code-best-practice`)\n",
    );
    if report.rules_files.is_empty() {
        out.push_str("- **Root Rules:** None detected (clean slate; keep future `.minicode/minicode.md` concise <= 120 lines).\n");
    } else {
        for r in &report.rules_files {
            out.push_str(&format!(
                "- **`{}`**: {} lines [`{}`] | Verification commands documented: {}\n",
                r.rel_path,
                r.lines,
                r.status,
                if r.has_verify_commands { "yes" } else { "no" }
            ));
        }
    }
    out.push_str(&format!(
        "- **Project Modular Skills (`.minicode/skills/`):** {}\n",
        report.modular_skill_count
    ));
    for rec in &report.recommendations {
        out.push_str(&format!("  • {rec}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_karpathy_surgical_diff_audit_flags_scope_drift_and_churn() {
        let dir = tempfile::tempdir().expect("tempdir");
        let diff = "\
diff --git a/src/target.rs b/src/target.rs
--- a/src/target.rs
+++ b/src/target.rs
@@ -1,2 +1,3 @@
 fn ok() {}
+fn fix() -> bool { true }
diff --git a/src/unrelated.rs b/src/unrelated.rs
--- a/src/unrelated.rs
+++ b/src/unrelated.rs
@@ -1,4 +1,4 @@
-// old comment
+// new comment
-// another
+// another2
";
        let report = audit_karpathy_discipline(dir.path(), diff, &["src/target.rs".to_string()]);
        assert!(!report.surgical_pass);
        assert_eq!(report.out_of_scope_files, vec!["src/unrelated.rs"]);
        assert_eq!(report.churn_only_files, vec!["src/unrelated.rs"]);
        assert!(report.score < 100);
    }

    #[test]
    fn test_context_rot_tier_and_rules_hygiene() {
        assert_eq!(ContextRotTier::classify(20), ContextRotTier::Green);
        assert!(ContextRotTier::Green.orchestrator_directive(20).is_none());
        assert_eq!(ContextRotTier::classify(42), ContextRotTier::Caution);
        assert!(ContextRotTier::Caution.orchestrator_directive(42).is_some());
        assert_eq!(ContextRotTier::classify(68), ContextRotTier::Critical);
        assert!(ContextRotTier::Critical
            .orchestrator_directive(68)
            .is_some());

        let dir = tempfile::tempdir().expect("tempdir");
        let bloated = "rule line\n".repeat(210);
        fs::write(dir.path().join("CLAUDE.md"), bloated).expect("write claude md");
        let hygiene = audit_workspace_instruction_hygiene(dir.path());
        assert_eq!(hygiene.rules_files.len(), 1);
        assert_eq!(hygiene.rules_files[0].status, "OVER_BUDGET");
        assert_eq!(hygiene.recommendations.len(), 2);
    }

    #[test]
    fn test_karpathy_auditor_flags_monolith_else_if_ladders_and_ad_hoc_regex() {
        let dir = tempfile::tempdir().expect("tempdir");

        let mut monolith_diff = String::from(
            "diff --git a/src/god_file.rs b/src/god_file.rs\n--- /dev/null\n+++ b/src/god_file.rs\n@@ -0,0 +1,360 @@\n",
        );
        for i in 0..360 {
            monolith_diff.push_str(&format!("+fn step_{i}() -> usize {{ {i} }}\n"));
        }
        let monolith_report = audit_karpathy_discipline(dir.path(), &monolith_diff, &[]);
        assert!(
            monolith_report.findings.iter().any(|f| {
                f.principle == KarpathyPrinciple::SimplicityFirst
                    && f.message.contains("Single-file monolith")
            }),
            "Expected monolith finding, got: {:?}",
            monolith_report.findings
        );

        let ladder_and_regex_diff = "\
diff --git a/src/router.rs b/src/router.rs
--- a/src/router.rs
+++ b/src/router.rs
@@ -1,2 +1,16 @@
 fn route(x: &str) -> usize {
+    if x == \"a\" { 1 }
+    else if x == \"b\" { 2 }
+    else if x == \"c\" { 3 }
+    else if x == \"d\" { 4 }
+    else if x == \"e\" { 5 }
+    else if x == \"f\" { 6 }
+    else if x == \"g\" { 7 }
+    else { 0 }
+    let _r1 = Regex::new(\"foo\");
+    let _r2 = Regex::new(\"bar\");
+    let _r3 = Regex::new(\"baz\");
 }
";
        let report = audit_karpathy_discipline(dir.path(), ladder_and_regex_diff, &[]);
        assert!(report
            .findings
            .iter()
            .any(|f| f.message.contains("else if")));
        assert!(report.findings.iter().any(|f| f.message.contains("regex")));

        // Test files should not trigger production-source monolith/regex advisories
        let test_file_diff = "\
diff --git a/tests/parser_test.rs b/tests/parser_test.rs
--- a/tests/parser_test.rs
+++ b/tests/parser_test.rs
@@ -1,1 +1,5 @@
+let _r1 = Regex::new(\"a\");
+let _r2 = Regex::new(\"b\");
+let _r3 = Regex::new(\"c\");
";
        let test_report = audit_karpathy_discipline(dir.path(), test_file_diff, &[]);
        assert!(
            test_report.findings.is_empty(),
            "Test files must not trigger production regex advisories: {:?}",
            test_report.findings
        );
    }
}
