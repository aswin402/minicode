//! Native Manus-Style Disk Working-Memory & 5-Question Reboot Engine
//! (`OthmanAdi/planning-with-files` core superpower).
//!
//! Zero regex, zero panics:
//! Evaluates whether a workspace's persistent disk memory (`task_plan.md`, `findings.md`,
//! `progress.md` inside `.minicode/plan/` or workspace root) passes the 5-Question Reboot
//! Test after any compaction or session clear:
//! 1. Where am I? (active `[>]` step)
//! 2. Where am I going? (remaining `[ ]` steps)
//! 3. What's the goal? (plan goal heading)
//! 4. What have I learned? (`findings.md` recorded discoveries)
//! 5. What have I done? (`progress.md` & completed `[x]` steps)

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Deterministic evaluation of the 5-Question Reboot Test (`OthmanAdi/planning-with-files`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FiveQuestionRebootReport {
    pub initialized: bool,
    pub reboot_ready: bool,
    pub goal: Option<String>,
    pub active_step: Option<String>,
    pub completed_steps: usize,
    pub remaining_steps: usize,
    pub findings_entries: usize,
    pub progress_entries: usize,
    pub missing_files: Vec<String>,
}

fn resolve_plan_file(workspace_root: &Path, file_name: &str) -> Option<PathBuf> {
    let internal = workspace_root
        .join(crate::constants::WORKSPACE_DIR_NAME)
        .join(crate::constants::PLAN_DIR)
        .join(file_name);
    if internal.is_file() {
        return Some(internal);
    }
    let root = workspace_root.join(file_name);
    if root.is_file() {
        return Some(root);
    }
    None
}

fn count_markdown_entries(content: &str) -> usize {
    content
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("- ") || l.starts_with("* ") || l.starts_with("## "))
        .count()
}

/// Evaluates the 5-Question Reboot Test across `task_plan.md`, `findings.md`, and `progress.md`.
#[must_use]
pub fn evaluate_five_question_reboot(workspace_root: &Path) -> FiveQuestionRebootReport {
    let plan_path = resolve_plan_file(workspace_root, crate::constants::TASK_PLAN_FILE);
    let findings_path = resolve_plan_file(workspace_root, crate::constants::FINDINGS_FILE);
    let progress_path = resolve_plan_file(workspace_root, crate::constants::PROGRESS_FILE);

    let mut missing_files = Vec::new();
    if plan_path.is_none() {
        missing_files.push(crate::constants::TASK_PLAN_FILE.to_string());
    }
    if findings_path.is_none() {
        missing_files.push(crate::constants::FINDINGS_FILE.to_string());
    }
    if progress_path.is_none() {
        missing_files.push(crate::constants::PROGRESS_FILE.to_string());
    }

    let mut goal = None;
    let mut active_step = None;
    let mut completed_steps = 0usize;
    let mut remaining_steps = 0usize;

    if let Some(ref p) = plan_path {
        if let Ok(raw) = fs::read_to_string(p) {
            for line in raw.lines() {
                let t = line.trim();
                if goal.is_none() && t.starts_with("# ") {
                    goal = Some(t.trim_start_matches("# ").trim().to_string());
                }
                if t.contains("[>]") && active_step.is_none() {
                    active_step = Some(t.to_string());
                } else if t.contains("[x]") || t.contains("[X]") {
                    completed_steps += 1;
                } else if t.contains("[ ]") {
                    remaining_steps += 1;
                }
            }
        }
    }

    let findings_entries = findings_path
        .as_deref()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|c| count_markdown_entries(&c))
        .unwrap_or(0);

    let progress_entries = progress_path
        .as_deref()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|c| count_markdown_entries(&c))
        .unwrap_or(0);

    let initialized = plan_path.is_some();
    let reboot_ready =
        initialized && goal.is_some() && (active_step.is_some() || remaining_steps == 0);

    FiveQuestionRebootReport {
        initialized,
        reboot_ready,
        goal,
        active_step,
        completed_steps,
        remaining_steps,
        findings_entries,
        progress_entries,
        missing_files,
    }
}

/// Formats the 5-Question Reboot Test summary for `power_diagnose`.
#[must_use]
pub fn format_five_question_reboot_markdown(report: &FiveQuestionRebootReport) -> String {
    if !report.initialized {
        return "\n### 🗂️ Disk Working Memory (`OthmanAdi/planning-with-files`): No active `task_plan.md` (localized task or pre-plan).\n".to_string();
    }
    let badge = if report.reboot_ready {
        "✔ REBOOT READY"
    } else {
        "! PARTIAL"
    };
    let mut out = format!(
        "\n### 🗂️ Disk Working Memory — 5-Question Reboot Check (`OthmanAdi/planning-with-files`): **{badge}**\n\
         1. **Goal:** {}\n\
         2. **Where am I (`[>]`):** {}\n\
         3. **Where am I going:** {} remaining step(s)\n\
         4. **What have I learned (`findings.md`):** {} recorded entries\n\
         5. **What have I done:** {} completed step(s) | {} `progress.md` log entries\n",
        report.goal.as_deref().unwrap_or("(unset)"),
        report.active_step.as_deref().unwrap_or("(none active)"),
        report.remaining_steps,
        report.findings_entries,
        report.completed_steps,
        report.progress_entries
    );
    if !report.missing_files.is_empty() {
        out.push_str(&format!(
            "- **Missing Companion Files:** `{}` (apply the 2-Action Rule: persist discoveries via `log_finding` after every 2 read/search/browser actions).\n",
            report.missing_files.join("`, `")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_five_question_reboot_evaluates_disk_memory() {
        let dir = tempfile::tempdir().expect("tempdir");
        let plan_dir = dir.path().join(".minicode/plan");
        fs::create_dir_all(&plan_dir).expect("mkdir");
        fs::write(
            plan_dir.join("task_plan.md"),
            "# Goal: Ship billing API\n1. [x] Schema\n2. [>] Webhook handler\n3. [ ] Tests\n",
        )
        .expect("plan");
        fs::write(
            plan_dir.join("findings.md"),
            "## Findings\n- Stripe signatures use HMAC-SHA256\n",
        )
        .expect("findings");
        fs::write(
            plan_dir.join("progress.md"),
            "## Progress\n- Schema migration passed\n",
        )
        .expect("progress");

        let report = evaluate_five_question_reboot(dir.path());
        assert!(report.initialized);
        assert!(report.reboot_ready);
        assert_eq!(report.goal.as_deref(), Some("Goal: Ship billing API"));
        assert_eq!(report.completed_steps, 1);
        assert_eq!(report.remaining_steps, 1);
        assert!(report.findings_entries >= 2);
        assert!(report.missing_files.is_empty());
    }
}
