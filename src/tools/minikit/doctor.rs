use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Native multi-runtime environment health diagnostics.
pub struct MiniKitDoctor;

impl MiniKitDoctor {
    fn probe_tool(bin: &str, flag: &str, timeout: Duration) -> Option<String> {
        let mut child = Command::new(bin)
            .arg(flag)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;

        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() {
                        return None;
                    }
                    let output = child.wait_with_output().ok()?;
                    let ver = String::from_utf8_lossy(&output.stdout);
                    let first_line = ver.lines().next().unwrap_or("Installed").trim();
                    let compact: String = if first_line.chars().count() > 40 {
                        first_line.chars().take(40).collect()
                    } else {
                        first_line.to_string()
                    };
                    return Some(compact);
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Some("Installed (probe timed out)".to_string());
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return None,
            }
        }
    }

    /// Inspects all runtime tools and package managers on the current system with bounded timeouts.
    pub fn diagnose() -> String {
        let tools = [
            ("Bun", "bun", "--version"),
            ("UV (Python)", "uv", "--version"),
            ("Node.js", "node", "--version"),
            ("Python 3", "python3", "--version"),
            ("Rust / Forge", "forge", "--forge-version"),
            ("Rust / Cargo", "cargo", "--version"),
            ("Go", "go", "version"),
            ("Flutter", "flutter", "--version"),
            ("npm", "npm", "--version"),
            ("pnpm", "pnpm", "--version"),
            ("yarn", "yarn", "--version"),
            ("Git", "git", "--version"),
            ("GitHub CLI", "gh", "--version"),
        ];

        let mut res = String::from("🩺 **minicode + MiniKit Multi-Runtime Diagnostics**\n\n");
        res.push_str("| Runtime / Tool | Status | Version / Details |\n");
        res.push_str("| :--- | :---: | :--- |\n");

        let probe_timeout = Duration::from_secs(3);
        for (name, bin, flag) in tools {
            match Self::probe_tool(bin, flag, probe_timeout) {
                Some(compact_ver) => {
                    res.push_str(&format!("| **{}** | ✔ | `{}` |\n", name, compact_ver));
                }
                None => {
                    res.push_str(&format!("| **{}** | ○ | *Not found in PATH* |\n", name));
                }
            }
        }

        // OS sandbox status (kept inside the same Markdown table — no stray blank line!)
        res.push_str("| **OS Sandbox** |");
        if crate::sandbox::landlock::is_landlock_supported() {
            res.push_str(" ✔ | Landlock available — path enforcement active |\n");
        } else {
            #[cfg(target_os = "linux")]
            {
                res.push_str(" ⚠ | Landlock unavailable (kernel < 5.13) — path checks only |\n");
            }
            #[cfg(not(target_os = "linux"))]
            {
                res.push_str(" ○ | Landlock not supported on this OS |\n");
            }
        }

        // Local Stack Template Database status
        crate::tools::minikit::scaffolder::MiniKitScaffolder::ensure_global_stack_db_seeded();
        if let Some(db_dir) =
            crate::tools::minikit::scaffolder::MiniKitScaffolder::global_stacks_db_dir()
        {
            let json_count = std::fs::read_dir(&db_dir)
                .ok()
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
                        .count()
                })
                .unwrap_or(0);
            let builtin_count =
                crate::tools::minikit::scaffolder::MiniKitScaffolder::builtin_stack_count();
            res.push_str(&format!(
                "| **Stack Template DB** | ✔ | `{}` ({} JSON templates, {} built-in seeded) |\n",
                db_dir.display(),
                json_count,
                builtin_count
            ));
        }

        // Autonomous MCP & Harness Security Shield summary (zero network I/O)
        let cwd = std::env::current_dir().ok();
        let cfg = cwd
            .as_deref()
            .map(crate::config::Config::load_for_workspace)
            .unwrap_or_default();
        let harness_audit =
            crate::mcp::McpShield::audit_workspace_harness(cwd.as_deref(), &cfg.mcp);
        if harness_audit.findings.is_empty() {
            res.push_str(&format!(
                "| **MCP & Harness Shield** | ✔ | Active ({} MCP server(s) clean, rug-pull pinning on) |\n",
                harness_audit.servers_audited
            ));
        } else {
            res.push_str(&format!(
                "| **MCP & Harness Shield** | ⚠ | {} security finding(s) across {} MCP server(s)/manifests |\n",
                harness_audit.findings.len(),
                harness_audit.servers_audited
            ));
        }

        // Deterministic Replay Eval Harness summary (pass@k & pass^k journal telemetry)
        if let Some(ref root) = cwd {
            let eval_summary =
                crate::agent::replay::EvalSuiteReport::summarize_workspace_evals(root);
            match (
                eval_summary.latest_mean_pass_at_k,
                eval_summary.latest_mean_pass_pow_k,
            ) {
                (Some(pak), Some(ppk)) => {
                    res.push_str(&format!(
                        "| **Replay Eval Harness** | ✔ | {} capsule(s), {} journal run(s) (latest `pass@k={:.2}`, `pass^k={:.2}`) |\n",
                        eval_summary.capsule_count, eval_summary.journal_entries, pak, ppk
                    ));
                }
                _ => {
                    res.push_str(&format!(
                        "| **Replay Eval Harness** | ✔ | Ready ({} capsule(s) in `.minicode/evals/capsules`) |\n",
                        eval_summary.capsule_count
                    ));
                }
            }

            // SkillEvaluator workspace health summary (Tier-1 quality, PII/script hygiene, Tier-2 overlap)
            let skill_reports =
                crate::vault::evaluator::SkillEvaluatorEngine::evaluate_all_project_skills(root);
            if skill_reports.is_empty() {
                res.push_str("| **SkillEvaluator** | ✔ | Active (0 project skills; 3-tier quality, PII/AST hygiene & lift ready) |\n");
            } else {
                let count = skill_reports.len();
                let avg_q: usize = skill_reports
                    .iter()
                    .map(|r| usize::from(r.tier1_quality.quality_score))
                    .sum::<usize>()
                    / count;
                let flagged = skill_reports.iter().filter(|r| !r.overall_pass).count();
                let hyg_issues: usize = skill_reports
                    .iter()
                    .flat_map(|r| r.tier1_quality.hygiene_findings.iter())
                    .filter(|f| {
                        f.severity != crate::vault::evaluator::hygiene::HygieneSeverity::Info
                    })
                    .count();
                let icon = if flagged == 0 && hyg_issues == 0 {
                    "✔"
                } else {
                    "⚠"
                };
                res.push_str(&format!(
                    "| **SkillEvaluator** | {} | {} project skill(s), avg quality `{}/100` ({} flagged, {} PII/script hygiene alert(s)) |\n",
                    icon, count, avg_q, flagged, hyg_issues
                ));
            }
        }

        res
    }
}
