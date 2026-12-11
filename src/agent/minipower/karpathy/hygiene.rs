//! Agentic Context-Rot Guard & Lean Workspace Instruction File Hygiene Auditor
//! (`shanraisshan/claude-code-best-practice`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Recommended lean ceiling for root project instruction files (`claude-code-best-practice`).
pub const LEAN_RULES_WARN_LINES: usize = 120;
/// Hard over-budget line threshold where instruction files cause context rot.
pub const LEAN_RULES_MAX_LINES: usize = 200;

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
