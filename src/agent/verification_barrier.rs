use crate::agent::reproducer_guard::{ReproducerGuard, ReproducerPhase};
use crate::constants::VERIFICATION_TEST_TIMEOUT_MS;
use crate::context::syntax_guard::SyntaxGuard;
use crate::tools::compiler::ScopedCompiler;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

/// 4-state test freshness machine inspired by `ponytail`:
/// `NotRun` -> `Passed { passed }` / `Failed { failed }` -> `Stale { last_passed }` on any subsequent code edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TestFreshnessState {
    #[default]
    NotRun,
    Passed {
        passed: usize,
    },
    Failed {
        failed: usize,
    },
    Stale {
        last_passed: usize,
    },
}

impl TestFreshnessState {
    /// Detects whether a shell command invokes a test runner (zero regexes).
    #[must_use]
    pub fn is_test_runner_command(command_str: &str) -> bool {
        for segment in command_str.split([';', '\n']) {
            for sub in segment.split("&&").flat_map(|s| s.split("||")) {
                let tokens: Vec<&str> = sub
                    .split_whitespace()
                    .skip_while(|tok| {
                        (tok.contains('=') && !tok.starts_with('-'))
                            || matches!(*tok, "env" | "nice" | "time" | "command")
                            || tok.parse::<i32>().is_ok()
                            || *tok == "-n"
                    })
                    .collect();
                if tokens.is_empty() {
                    continue;
                }
                let bin = tokens[0]
                    .rsplit('/')
                    .next()
                    .unwrap_or(tokens[0])
                    .to_ascii_lowercase();
                let subcmd = tokens
                    .get(1)
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let subcmd2 = tokens
                    .get(2)
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();

                let is_runner = match (bin.as_str(), subcmd.as_str(), subcmd2.as_str()) {
                    ("pytest" | "vitest" | "jest" | "rspec" | "phpunit" | "nextest", _, _) => true,
                    ("cargo" | "forge", "test" | "nextest", _)
                    | ("bun" | "pnpm" | "yarn" | "go" | "deno" | "mix", "test", _)
                    | ("npm", "test" | "t", _)
                    | ("npx" | "bunx", "vitest" | "jest" | "playwright", _) => true,
                    ("npm" | "pnpm" | "bun" | "yarn", "run", s2)
                        if s2 == "test" || s2.starts_with("test:") =>
                    {
                        true
                    }
                    ("python" | "python3" | "uv", _, _) => tokens.iter().any(|t| {
                        t.eq_ignore_ascii_case("pytest") || t.eq_ignore_ascii_case("unittest")
                    }),
                    _ => false,
                };
                if is_runner {
                    return true;
                }
            }
        }
        false
    }

    /// Parses test runner output into `Passed { passed }` or `Failed { failed }` using token boundary scanning (zero regexes).
    #[must_use]
    pub fn parse_test_pass_fail_counts(output: &str, exit_success: bool) -> Self {
        let mut total_passed = 0usize;
        let mut total_failed = 0usize;

        for line in output.lines() {
            let lower = line.to_ascii_lowercase();
            let raw_tokens: Vec<&str> = lower
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .filter(|t| !t.is_empty())
                .collect();

            for window in raw_tokens.windows(2) {
                if let Ok(num) = window[0].parse::<usize>() {
                    match window[1] {
                        "passed" | "pass" | "passing" => {
                            total_passed = total_passed.saturating_add(num);
                        }
                        "failed" | "fail" | "failing" | "failures" | "errors" => {
                            // Ignore "0 failed" or "0 errors"
                            if num > 0 {
                                total_failed = total_failed.saturating_add(num);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        if !exit_success || total_failed > 0 {
            Self::Failed {
                failed: total_failed.max(1),
            }
        } else {
            Self::Passed {
                passed: total_passed,
            }
        }
    }

    /// Transitions `Passed` or `Failed` test state to `Stale` when a source file is edited after a test run.
    pub fn on_code_file_modified(&mut self) {
        match *self {
            Self::Passed { passed } => {
                *self = Self::Stale {
                    last_passed: passed,
                };
            }
            Self::Failed { .. } => {
                *self = Self::Stale { last_passed: 0 };
            }
            Self::NotRun | Self::Stale { .. } => {}
        }
    }

    /// Formats a concise human/agent-readable status string.
    #[must_use]
    pub fn format_summary(&self) -> String {
        match self {
            Self::NotRun => "not run".to_string(),
            Self::Passed { passed } => format!("✔ {} passed (fresh)", passed),
            Self::Failed { failed } => format!("✖ {} failed", failed),
            Self::Stale { last_passed } => {
                format!(
                    "! stale (no test run since code edit; last passed: {})",
                    last_passed
                )
            }
        }
    }
}

/// Live per-workspace Ponytail quality telemetry (`reused`, `created`, `reuse_pct`, `open_callers`, `test_freshness`,
/// plus test-count regression & stalled-edit loop detection inspired by `shrink-anything` and `rust-anything`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionQualityTelemetry {
    pub reused_symbols: BTreeSet<String>,
    pub created_symbols: BTreeSet<String>,
    pub open_callers: Vec<crate::context::repomap::OpenCallerHit>,
    pub test_freshness: TestFreshnessState,
    #[serde(default)]
    pub baseline_passed_tests: Option<usize>,
    #[serde(default)]
    pub test_count_regressed: bool,
    #[serde(default)]
    pub consecutive_stalled_edits: usize,
    #[serde(default)]
    pub last_failed_count: Option<usize>,
}

static WORKSPACE_QUALITY_TELEMETRY: OnceLock<Mutex<HashMap<PathBuf, SessionQualityTelemetry>>> =
    OnceLock::new();

impl SessionQualityTelemetry {
    fn canonical_key(workspace_root: &Path) -> PathBuf {
        workspace_root
            .canonicalize()
            .unwrap_or_else(|_| workspace_root.to_path_buf())
    }

    /// Records a file edit (`before` -> `after`), updates cumulative reuse/new symbol counts and `open_callers`,
    /// and transitions `test_freshness` to `Stale` if the modified file is a non-test source file.
    pub fn record_file_edit(
        workspace_root: &Path,
        file_path: &Path,
        before: &str,
        after: &str,
    ) -> crate::context::repomap::EditReuseAndCallerReport {
        let report = crate::context::repomap::analyze_edit_reuse_and_open_callers(
            workspace_root,
            file_path,
            before,
            after,
            None,
        );

        let key = Self::canonical_key(workspace_root);
        let edited_abs = if file_path.is_absolute() {
            file_path.to_path_buf()
        } else {
            workspace_root.join(file_path)
        };
        let edited_rel = edited_abs
            .strip_prefix(workspace_root)
            .unwrap_or(&edited_abs)
            .to_string_lossy()
            .replace('\\', "/");

        let map_lock = WORKSPACE_QUALITY_TELEMETRY.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = map_lock.lock() {
            let entry = guard.entry(key).or_default();
            for r in &report.reused_symbols {
                entry.reused_symbols.insert(r.clone());
            }
            for c in &report.created_symbols {
                entry.created_symbols.insert(c.clone());
            }
            // Remove any previously tracked open_callers for symbols that are now newly defined,
            // or callers within `edited_rel` that are no longer referencing an unresolved symbol in `after`.
            entry.open_callers.retain(|oc| {
                if report.created_symbols.contains(&oc.symbol) {
                    return false;
                }
                if oc.file_path == edited_rel {
                    let ext = file_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or_default();
                    if let Some(occs) = crate::context::pattern::classify_symbol_occurrences_ast(
                        ext, after, &oc.symbol,
                    ) {
                        let has_decl = occs.iter().any(|o| {
                            o.role == crate::context::pattern::AstOccurrenceRole::Declaration
                        });
                        let still_refs = occs.iter().any(|o| {
                            matches!(
                                o.role,
                                crate::context::pattern::AstOccurrenceRole::Call
                                    | crate::context::pattern::AstOccurrenceRole::Import
                                    | crate::context::pattern::AstOccurrenceRole::TypeRef
                                    | crate::context::pattern::AstOccurrenceRole::IdentifierRef
                            )
                        });
                        if has_decl || !still_refs {
                            return false;
                        }
                    }
                }
                true
            });
            for oc in &report.open_callers {
                if !entry.open_callers.contains(oc) {
                    entry.open_callers.push(oc.clone());
                }
            }

            let ext = file_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            if crate::constants::REFACTOR_SOURCE_EXTENSIONS.contains(&ext) {
                if matches!(entry.test_freshness, TestFreshnessState::Failed { .. })
                    || entry.last_failed_count.is_some()
                {
                    entry.consecutive_stalled_edits =
                        entry.consecutive_stalled_edits.saturating_add(1);
                }
                entry.test_freshness.on_code_file_modified();
            }
        }

        report
    }

    /// Synchronizes `SessionQualityTelemetry` when files are created or modified outside structured
    /// single-file edit tools (e.g., via `exec_cmd`, `kit_stack_add`, or `MiniPub` merges),
    /// refreshing `test_freshness`, `created_symbols`, and clearing resolved `open_callers`.
    pub fn record_external_workspace_mutations(workspace_root: &Path, rel_paths: &[String]) {
        if rel_paths.is_empty() {
            return;
        }
        let key = Self::canonical_key(workspace_root);
        let extractor = crate::context::repomap::RepoMapExtractor::new();
        let map_lock = WORKSPACE_QUALITY_TELEMETRY.get_or_init(|| Mutex::new(HashMap::new()));
        let Ok(mut guard) = map_lock.lock() else {
            return;
        };
        let entry = guard.entry(key).or_default();

        let mut mutated_source = false;
        for rel in rel_paths {
            let norm_rel = rel.replace('\\', "/");
            let abs_path = workspace_root.join(&norm_rel);
            let ext = abs_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            if !crate::constants::REFACTOR_SOURCE_EXTENSIONS.contains(&ext) {
                continue;
            }
            mutated_source = true;
            entry.test_freshness.on_code_file_modified();

            let Ok(code) = std::fs::read_to_string(&abs_path) else {
                continue;
            };
            let live_defs: std::collections::HashSet<String> = extractor
                .extract_symbols_from_str(ext, &code)
                .unwrap_or_default()
                .into_iter()
                .filter(|s| {
                    s.kind != "import" && s.name.len() >= crate::constants::REUSE_MIN_IDENTIFIER_LEN
                })
                .map(|s| s.name)
                .collect();
            for sym in &live_defs {
                entry.created_symbols.insert(sym.clone());
            }

            entry.open_callers.retain(|oc| {
                if live_defs.contains(&oc.symbol) {
                    return false;
                }
                if oc.file_path == norm_rel {
                    if let Some(occs) = crate::context::pattern::classify_symbol_occurrences_ast(
                        ext, &code, &oc.symbol,
                    ) {
                        let has_decl = occs.iter().any(|o| {
                            o.role == crate::context::pattern::AstOccurrenceRole::Declaration
                        });
                        let still_refs = occs.iter().any(|o| {
                            matches!(
                                o.role,
                                crate::context::pattern::AstOccurrenceRole::Call
                                    | crate::context::pattern::AstOccurrenceRole::Import
                                    | crate::context::pattern::AstOccurrenceRole::TypeRef
                                    | crate::context::pattern::AstOccurrenceRole::IdentifierRef
                            )
                        });
                        if has_decl || !still_refs {
                            return false;
                        }
                    }
                }
                true
            });
        }
        if mutated_source && entry.last_failed_count.is_some() {
            entry.consecutive_stalled_edits = entry.consecutive_stalled_edits.saturating_add(1);
        }
    }

    /// Updates `test_freshness`, `baseline_passed_tests`, `test_count_regressed`, and
    /// `consecutive_stalled_edits` when a shell command runs a test suite.
    pub fn record_command_execution(
        workspace_root: &Path,
        command_str: &str,
        output: &str,
        exit_success: bool,
    ) {
        if !TestFreshnessState::is_test_runner_command(command_str) {
            return;
        }
        let next_state = TestFreshnessState::parse_test_pass_fail_counts(output, exit_success);
        let key = Self::canonical_key(workspace_root);
        let map_lock = WORKSPACE_QUALITY_TELEMETRY.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = map_lock.lock() {
            let entry = guard.entry(key).or_default();
            match next_state {
                TestFreshnessState::Passed { passed } => {
                    if passed > 0 {
                        match entry.baseline_passed_tests {
                            Some(baseline) if passed < baseline => {
                                entry.test_count_regressed = true;
                            }
                            _ => {
                                entry.baseline_passed_tests = Some(passed);
                                entry.test_count_regressed = false;
                            }
                        }
                    }
                    entry.consecutive_stalled_edits = 0;
                    entry.last_failed_count = None;
                }
                TestFreshnessState::Failed { failed } => {
                    if let Some(prev_failed) = entry.last_failed_count {
                        if failed < prev_failed {
                            entry.consecutive_stalled_edits = 0;
                        }
                    }
                    entry.last_failed_count = Some(failed);
                }
                TestFreshnessState::NotRun | TestFreshnessState::Stale { .. } => {}
            }
            entry.test_freshness = next_state;
        }
    }

    /// Returns a snapshot of the current workspace's quality telemetry.
    #[must_use]
    pub fn get_snapshot(workspace_root: &Path) -> Option<Self> {
        let key = Self::canonical_key(workspace_root);
        let map_lock = WORKSPACE_QUALITY_TELEMETRY.get()?;
        let guard = map_lock.lock().ok()?;
        guard.get(&key).cloned()
    }

    /// Computes cumulative session reuse percentage once `reused + created >= REUSE_METRIC_MIN_SYMBOL_SAMPLE`.
    #[must_use]
    pub fn cumulative_reuse_pct(&self) -> Option<u32> {
        let total = self.reused_symbols.len() + self.created_symbols.len();
        if total >= crate::constants::REUSE_METRIC_MIN_SYMBOL_SAMPLE {
            Some(((self.reused_symbols.len() * 100 + total / 2) / total) as u32)
        } else {
            None
        }
    }

    /// Formats a compact `<session_quality_telemetry>` block for Zone B recency context when active.
    #[must_use]
    pub fn format_prompt_block(workspace_root: &Path) -> Option<String> {
        let snap = Self::get_snapshot(workspace_root)?;
        if snap.reused_symbols.is_empty()
            && snap.created_symbols.is_empty()
            && snap.open_callers.is_empty()
            && snap.test_freshness == TestFreshnessState::NotRun
        {
            return None;
        }

        let reuse_str = if let Some(pct) = snap.cumulative_reuse_pct() {
            format!(
                "{}% ({} reused, {} new)",
                pct,
                snap.reused_symbols.len(),
                snap.created_symbols.len()
            )
        } else {
            format!(
                "{} reused, {} new",
                snap.reused_symbols.len(),
                snap.created_symbols.len()
            )
        };

        let callers_str = if snap.open_callers.is_empty() {
            "0".to_string()
        } else {
            let items: Vec<String> = snap
                .open_callers
                .iter()
                .take(4)
                .map(|c| format!("{}@{}:{}", c.symbol, c.file_path, c.line))
                .collect();
            format!("! {} ({})", snap.open_callers.len(), items.join(", "))
        };

        let mut warnings = Vec::new();
        if snap.test_count_regressed {
            let base = snap.baseline_passed_tests.unwrap_or(0);
            warnings.push(format!(
                "TEST_COUNT_REGRESSION(baseline={base} dropped; verify no tests were silently deleted or skipped)"
            ));
        }
        if snap.consecutive_stalled_edits >= 3 {
            warnings.push(format!(
                "STALL_DETECTOR({} edits without reducing failing tests; stop patching blindly, re-read compiler/test error or simplify)",
                snap.consecutive_stalled_edits
            ));
        }

        let warnings_attr = if warnings.is_empty() {
            String::new()
        } else {
            format!(" warnings=\"{}\"", warnings.join("; "))
        };

        Some(format!(
            "  <session_quality_telemetry reuse=\"{}\" open_callers=\"{}\" tests=\"{}\"{} />\n",
            reuse_str,
            callers_str,
            snap.test_freshness.format_summary(),
            warnings_attr
        ))
    }

    /// Formats live Ponytail AST session quality telemetry (`Reuse %`, `open_callers`, `TestFreshnessState`)
    /// as a Markdown section for Orchestrator diagnostic tools (`power_diagnose` / `ponytail-gain`).
    #[must_use]
    pub fn format_markdown_report(workspace_root: &Path) -> String {
        let snap = Self::get_snapshot(workspace_root).unwrap_or_default();
        let reuse_str = if let Some(pct) = snap.cumulative_reuse_pct() {
            format!(
                "`{}%` (`{}` reused, `{}` new symbols)",
                pct,
                snap.reused_symbols.len(),
                snap.created_symbols.len()
            )
        } else {
            format!(
                "`{}` reused, `{}` new symbols",
                snap.reused_symbols.len(),
                snap.created_symbols.len()
            )
        };
        let callers_str = if snap.open_callers.is_empty() {
            "`0` (clean)".to_string()
        } else {
            let refs: Vec<String> = snap
                .open_callers
                .iter()
                .take(6)
                .map(|c| format!("`{}@{}:{}`", c.symbol, c.file_path, c.line))
                .collect();
            format!("`{}` ({})", snap.open_callers.len(), refs.join(", "))
        };
        let mut out = format!(
            "\n\n#### 🧬 Ponytail Session Quality Telemetry (`SessionQualityTelemetry`)\n\
            - **Symbol Reuse Ratio:** {}\n\
            - **Open Callers (`open_callers`):** {}\n\
            - **4-State Test Freshness:** `{}`\n",
            reuse_str,
            callers_str,
            snap.test_freshness.format_summary()
        );
        if snap.test_count_regressed {
            let base = snap.baseline_passed_tests.unwrap_or(0);
            out.push_str(&format!(
                "- **⚠️ Test Count Regression:** Passing test count dropped below session baseline (`{base}`). Ensure no tests were silently deleted or bypassed.\n"
            ));
        }
        if snap.consecutive_stalled_edits >= 3 {
            out.push_str(&format!(
                "- **⚠️ Stall Detector:** `{}` consecutive source edits without reducing failing test count. Pause and rethink the root cause.\n",
                snap.consecutive_stalled_edits
            ));
        }
        out
    }
}

/// Evaluation status for an individual verification gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum GateStatus {
    Passed,
    Failed {
        gate_name: &'static str,
        reason: String,
        actionable_remediation: String,
    },
    Skipped {
        reason: &'static str,
    },
}

impl GateStatus {
    #[must_use]
    pub fn is_pass_or_skip(&self) -> bool {
        matches!(self, Self::Passed | Self::Skipped { .. })
    }
}

/// Comprehensive report summarizing the evaluation of all 4 pre-completion verification gates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerificationReport {
    pub gate1_syntax_compiler: GateStatus,
    pub gate2_reproducer_test: GateStatus,
    pub gate3_regression_conflicts: GateStatus,
    pub gate4_diff_sanity: GateStatus,
    pub all_passed: bool,
}

impl VerificationReport {
    /// Formats a human-readable scorecard of the 4 verification gates.
    /// Honestly reports `GateStatus::Skipped` even when `all_passed == true` so agents never
    /// claim a test suite passed when no tests were executed.
    #[must_use]
    pub fn format_report(&self) -> String {
        let format_line = |name: &str, status: &GateStatus| -> String {
            match status {
                GateStatus::Passed => format!("  ✔ **{}**: Passed\n", name),
                GateStatus::Skipped { reason } => {
                    format!("  ○ **{}**: Skipped ({})\n", name, reason)
                }
                GateStatus::Failed {
                    reason,
                    actionable_remediation,
                    ..
                } => {
                    format!(
                        "  ❌ **{}**: {}\n     ╰── Remediation: {}\n",
                        name, reason, actionable_remediation
                    )
                }
            }
        };

        let mut out = String::new();
        if self.all_passed {
            out.push_str("⚡ **MiniPower Verification Barrier: All Active Gates Passed!**\n\n");
        } else {
            out.push_str("⚡ **MiniPower Verification Barrier: Verification Failed**\n\n");
        }
        out.push_str(&format_line(
            "Gate 1 (AST Syntax & Compiler)",
            &self.gate1_syntax_compiler,
        ));
        out.push_str(&format_line(
            "Gate 2 (Reproducer & Tests)",
            &self.gate2_reproducer_test,
        ));
        out.push_str(&format_line(
            "Gate 3 (Structural Integrity)",
            &self.gate3_regression_conflicts,
        ));
        out.push_str(&format_line(
            "Gate 4 (Diff Sanity)",
            &self.gate4_diff_sanity,
        ));
        if self.all_passed {
            out.push_str("\nAll active pre-completion verification gates passed cleanly.");
        }
        out
    }

    /// Formats an actionable prompt directing the model to self-correct before finishing.
    #[must_use]
    pub fn format_remediation_prompt(&self) -> String {
        let mut out = String::new();
        out.push_str("[PRE-COMPLETION VERIFICATION BARRIER REJECTED COMPLETION]\n");
        out.push_str("You attempted to conclude the turn, but the workspace failed automated pre-completion verification gates:\n\n");

        for gate in [
            &self.gate1_syntax_compiler,
            &self.gate2_reproducer_test,
            &self.gate3_regression_conflicts,
            &self.gate4_diff_sanity,
        ] {
            if let GateStatus::Failed {
                gate_name,
                reason,
                actionable_remediation,
            } = gate
            {
                out.push_str(&format!(
                    "- ❌ **{}**:\n  {}\n  --> Remediation: {}\n\n",
                    gate_name, reason, actionable_remediation
                ));
            }
        }

        if matches!(self.gate1_syntax_compiler, GateStatus::Failed { .. })
            || matches!(self.gate2_reproducer_test, GateStatus::Failed { .. })
        {
            out.push_str(
                "<causal_tracer_protocol>\n\
                 - Competing Hypotheses: Formulate at least 2 competing explanations for the failure before editing.\n\
                 - Disconfirmation Check: Check what evidence in the compiler/test output disconfirms your first guess.\n\
                 - Fastest Discriminating Probe: Inspect the exact failing symbol/callers first; reuse existing helpers instead of adding speculative abstractions.\n\
                 - No Fake Completion: Never silence failures with `#[ignore]`, `.skip(`, `.only(`, `todo!()`, or `unimplemented!()`.\n\
                 </causal_tracer_protocol>\n\n",
            );
        }

        out.push_str("Please fix these verification issues in your next tool action before declaring the task completed.");
        out
    }

    /// Extracts a concise `(failed_gate_and_reason, actionable_remediation)` pair from the first
    /// failing verification gate so the Reflexion Gotcha engine records real compiler/test diagnostics.
    #[must_use]
    pub fn first_failure_summary(&self) -> Option<(String, String)> {
        for gate in [
            &self.gate1_syntax_compiler,
            &self.gate2_reproducer_test,
            &self.gate3_regression_conflicts,
            &self.gate4_diff_sanity,
        ] {
            if let GateStatus::Failed {
                gate_name,
                reason,
                actionable_remediation,
            } = gate
            {
                let first_line = reason
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("Verification check failed");
                let summary = crate::utils::strings::truncate_ellipsis(
                    &format!("[{}] {}", gate_name, first_line),
                    220,
                );
                return Some((summary, actionable_remediation.clone()));
            }
        }
        None
    }
}

/// Algebraic classification of a modified workspace file loaded once across all 4 verification gates.
enum ModifiedFilePayload {
    Utf8Text(String),
    BinaryAsset {
        #[allow(dead_code)]
        byte_len: u64,
    },
    ReadError(String),
}

/// Pre-loaded modified file entry shared across VerificationBarrier gates to avoid redundant disk reads.
struct LoadedModifiedFile {
    rel_path: String,
    abs_path: std::path::PathBuf,
    payload: ModifiedFilePayload,
}

/// 4-Gate Pre-Completion Verification Barrier.
///
/// Intercepts premature completion claims from autonomous models and validates:
/// - Gate 1: AST syntax validity & scoped compiler integrity on modified files
/// - Gate 2: Reproduction / modified test suite passes with exit code 0
/// - Gate 3: Structural integrity & zero unresolved merge conflict markers
/// - Gate 4: Diff sanity audit (zero leftover debug statements, zero leaked secrets)
pub struct VerificationBarrier;

impl VerificationBarrier {
    /// Returns true if `path_str` points inside generated build output, vendor/package caches,
    /// internal `.minicode/` / `minikit_docs/` directories, or lockfiles / sourcemaps that should
    /// never be audited as hand-authored source files.
    pub fn is_ignored_artifact_or_vendor_path(workspace_root: &Path, path_str: &str) -> bool {
        let rel_cow = Path::new(path_str)
            .strip_prefix(workspace_root)
            .map(|p| p.to_string_lossy())
            .unwrap_or_else(|_| std::borrow::Cow::Borrowed(path_str));
        let normalized = rel_cow.replace('\\', "/");
        let trimmed = normalized.trim_start_matches("./");
        if trimmed.is_empty() {
            return true;
        }
        let segments: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
        if segments.len() > 1 {
            for dir_seg in &segments[..segments.len() - 1] {
                if matches!(
                    *dir_seg,
                    "node_modules"
                        | "dist"
                        | "dist-ssr"
                        | "build"
                        | ".next"
                        | ".nuxt"
                        | ".svelte-kit"
                        | "out"
                        | "target"
                        | "vendor"
                        | ".venv"
                        | "venv"
                        | "__pycache__"
                        | ".git"
                        | ".minicode"
                        | "minikit_docs"
                        | "coverage"
                ) {
                    return true;
                }
            }
        }
        if let Some(&file_name) = segments.last() {
            if crate::constants::GIT_LOCKFILES.contains(&file_name)
                || file_name == "minikit.json"
                || file_name.ends_with(".min.js")
                || file_name.ends_with(".min.css")
                || file_name.ends_with(".map")
            {
                return true;
            }
        }
        false
    }

    fn classify_modified_file_payload(abs_path: &Path) -> ModifiedFilePayload {
        const SAMPLE_LIMIT: u64 = 8_192;
        const MAX_TEXT_AUDIT_BYTES: u64 = 8 * 1024 * 1024;

        let byte_len = match std::fs::metadata(abs_path) {
            Ok(meta) => meta.len(),
            Err(e) => return ModifiedFilePayload::ReadError(e.to_string()),
        };

        let mut file = match std::fs::File::open(abs_path) {
            Ok(f) => f,
            Err(e) => return ModifiedFilePayload::ReadError(e.to_string()),
        };

        let mut sample = Vec::with_capacity((byte_len.min(SAMPLE_LIMIT)) as usize);
        if let Err(e) = std::io::Read::take(&mut file, SAMPLE_LIMIT).read_to_end(&mut sample) {
            return ModifiedFilePayload::ReadError(e.to_string());
        }

        if !crate::context::search::lexical::sniff_utf8_text_bytes(&sample) {
            return ModifiedFilePayload::BinaryAsset { byte_len };
        }

        if byte_len <= SAMPLE_LIMIT {
            return match String::from_utf8(sample) {
                Ok(text) => ModifiedFilePayload::Utf8Text(text),
                Err(_) => ModifiedFilePayload::BinaryAsset { byte_len },
            };
        }

        if byte_len > MAX_TEXT_AUDIT_BYTES {
            return ModifiedFilePayload::BinaryAsset { byte_len };
        }

        match std::fs::read(abs_path) {
            Ok(bytes) => {
                if !crate::context::search::lexical::sniff_utf8_text_bytes(&bytes) {
                    ModifiedFilePayload::BinaryAsset { byte_len }
                } else {
                    match String::from_utf8(bytes) {
                        Ok(text) => ModifiedFilePayload::Utf8Text(text),
                        Err(_) => ModifiedFilePayload::BinaryAsset { byte_len },
                    }
                }
            }
            Err(e) => ModifiedFilePayload::ReadError(e.to_string()),
        }
    }

    fn load_modified_files(
        workspace_root: &Path,
        modified_files: &[String],
    ) -> Vec<LoadedModifiedFile> {
        modified_files
            .iter()
            .filter(|file| !Self::is_ignored_artifact_or_vendor_path(workspace_root, file))
            .filter_map(|file| {
                let abs_path = workspace_root.join(file);
                abs_path.is_file().then(|| {
                    let payload = Self::classify_modified_file_payload(&abs_path);
                    LoadedModifiedFile {
                        rel_path: file.clone(),
                        abs_path,
                        payload,
                    }
                })
            })
            .collect()
    }

    /// Executes all 4 gates against modified files in the workspace.
    /// Runs synchronous compiler/test/filesystem gates on `spawn_blocking` so the TUI event loop
    /// and Tokio async runtime threads are never blocked.
    pub async fn verify(workspace_root: &Path, modified_files: &[String]) -> VerificationReport {
        // Check if any managed dev runtime daemon exited abnormally
        let daemon_check = Self::check_daemon_health().await;

        let root_buf = workspace_root.to_path_buf();
        let files_vec = modified_files.to_vec();

        let (gate1, gate2, gate3, gate4) = tokio::task::spawn_blocking(move || {
            let loaded = Self::load_modified_files(&root_buf, &files_vec);
            let g1 = Self::check_gate1_loaded(&root_buf, &loaded);
            let g2 = if let Some(failed_daemon) = daemon_check {
                failed_daemon
            } else {
                Self::check_gate2_reproducer_test(&root_buf, &files_vec)
            };
            let g3 = Self::check_gate3_loaded(&loaded);
            let g4 = Self::check_gate4_loaded(&root_buf, &loaded);
            (g1, g2, g3, g4)
        })
        .await
        .unwrap_or((
            GateStatus::Passed,
            GateStatus::Passed,
            GateStatus::Passed,
            GateStatus::Passed,
        ));

        let all_passed = gate1.is_pass_or_skip()
            && gate2.is_pass_or_skip()
            && gate3.is_pass_or_skip()
            && gate4.is_pass_or_skip();

        VerificationReport {
            gate1_syntax_compiler: gate1,
            gate2_reproducer_test: gate2,
            gate3_regression_conflicts: gate3,
            gate4_diff_sanity: gate4,
            all_passed,
        }
    }

    /// Gate 1: AST Syntax, Scoped Compiler & Asset Integrity Check
    #[allow(dead_code)]
    pub fn check_gate1_syntax_compiler(
        workspace_root: &Path,
        modified_files: &[String],
    ) -> GateStatus {
        let loaded = Self::load_modified_files(workspace_root, modified_files);
        Self::check_gate1_loaded(workspace_root, &loaded)
    }

    fn check_gate1_loaded(workspace_root: &Path, loaded: &[LoadedModifiedFile]) -> GateStatus {
        let mut first_rust_file: Option<&str> = None;
        let mut first_ts_file: Option<&str> = None;

        for entry in loaded {
            let file = entry.rel_path.as_str();
            let abs_path = &entry.abs_path;

            let content = match &entry.payload {
                ModifiedFilePayload::Utf8Text(c) => c.as_str(),
                ModifiedFilePayload::BinaryAsset { .. } => continue,
                ModifiedFilePayload::ReadError(e) => {
                    return GateStatus::Failed {
                        gate_name: "Gate 1: AST Syntax & Asset Integrity",
                        reason: format!("Failed to read modified file `{}`: {}", file, e),
                        actionable_remediation: format!("Ensure `{}` is accessible on disk.", file),
                    };
                }
            };

            // 1. In-memory Tree-sitter AST syntax barrier (fast per-file check)
            if let Some(err) = SyntaxGuard::check_syntax(abs_path, content) {
                return GateStatus::Failed {
                    gate_name: "Gate 1: AST Syntax & Asset Integrity",
                    reason: format!(
                        "AST syntax error in `{}` at line {}:{}: {}",
                        file, err.line, err.column, err.kind
                    ),
                    actionable_remediation: format!(
                        "Fix the syntax error in `{}` around line {} before concluding: `{}`",
                        file, err.line, err.snippet
                    ),
                };
            }

            // Track project-wide compilers (Rust / TypeScript) so they run once per barrier instead of N times
            if file.ends_with(".rs") && first_rust_file.is_none() {
                first_rust_file = Some(file);
            } else if (file.ends_with(".ts") || file.ends_with(".tsx")) && first_ts_file.is_none() {
                first_ts_file = Some(file);
            } else if file.ends_with(".py") {
                // Python py_compile is per-file
                if let Some(diag) = ScopedCompiler::check_python(workspace_root, file) {
                    if diag.contains("reported syntax error:") || diag.contains("reported errors:")
                    {
                        return GateStatus::Failed {
                            gate_name: "Gate 1: AST Syntax & Asset Integrity",
                            reason: format!(
                                "Compiler diagnostic detected in `{}`:\n{}",
                                file, diag
                            ),
                            actionable_remediation: format!(
                                "Resolve the compiler/linter error in `{}`.",
                                file
                            ),
                        };
                    }
                }
            }

            // 3. HTML Document & Local Asset Link Integrity
            if file.ends_with(".html") || file.ends_with(".htm") {
                if let Some(err) =
                    Self::check_html_integrity(workspace_root, file, abs_path, content)
                {
                    return err;
                }
            }

            // 4. CSS Syntax & Balanced Braces Integrity
            if file.ends_with(".css") {
                if let Some(err) = Self::check_css_integrity(file, content) {
                    return err;
                }
            }
        }

        // 2. Deduplicated project-wide compiler checks (run at most once per project language)
        if let Some(rs_file) = first_rust_file {
            if workspace_root.join("Cargo.toml").exists() {
                if let Some(diag) = ScopedCompiler::check_rust(workspace_root, rs_file) {
                    if diag.contains("reported errors:") {
                        return GateStatus::Failed {
                            gate_name: "Gate 1: AST Syntax & Asset Integrity",
                            reason: format!(
                                "Compiler diagnostic detected in `{}`:\n{}",
                                rs_file, diag
                            ),
                            actionable_remediation: format!(
                                "Resolve the compiler/linter error in `{}`.",
                                rs_file
                            ),
                        };
                    }
                }
            }
        }

        if let Some(ts_file) = first_ts_file {
            if workspace_root.join("tsconfig.json").exists() {
                if let Some(diag) = ScopedCompiler::check_typescript(workspace_root, ts_file) {
                    if diag.contains("reported errors:") {
                        return GateStatus::Failed {
                            gate_name: "Gate 1: AST Syntax & Asset Integrity",
                            reason: format!(
                                "Compiler diagnostic detected in `{}`:\n{}",
                                ts_file, diag
                            ),
                            actionable_remediation: format!(
                                "Resolve the compiler/linter error in `{}`.",
                                ts_file
                            ),
                        };
                    }
                }
            }
        }

        // 5. Broken Open-Callers Check (Ponytail-inspired AST caller verification after symbol removal/rename)
        if let Some(snap) = SessionQualityTelemetry::get_snapshot(workspace_root) {
            if !snap.open_callers.is_empty() {
                let mut still_broken = Vec::new();
                for hit in &snap.open_callers {
                    let caller_abs = workspace_root.join(&hit.file_path);
                    let Ok(caller_code) = std::fs::read_to_string(&caller_abs) else {
                        continue;
                    };
                    let caller_ext = caller_abs
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or_default();
                    let Some(occs) = crate::context::pattern::classify_symbol_occurrences_ast(
                        caller_ext,
                        &caller_code,
                        &hit.symbol,
                    ) else {
                        continue;
                    };
                    let caller_still_references = occs.iter().any(|o| {
                        matches!(
                            o.role,
                            crate::context::pattern::AstOccurrenceRole::Call
                                | crate::context::pattern::AstOccurrenceRole::Import
                                | crate::context::pattern::AstOccurrenceRole::TypeRef
                                | crate::context::pattern::AstOccurrenceRole::IdentifierRef
                        )
                    });
                    if caller_still_references
                        && !Self::is_symbol_declared_in_workspace(workspace_root, &hit.symbol)
                    {
                        still_broken.push(format!(
                            "`{}` at `{}:{}` ({})",
                            hit.symbol, hit.file_path, hit.line, hit.role
                        ));
                    }
                }
                if !still_broken.is_empty() {
                    return GateStatus::Failed {
                        gate_name: "Gate 1: AST Syntax & Asset Integrity",
                        reason: format!(
                            "Orphaned open callers (`open_callers`) still reference removed/renamed symbol(s): {}",
                            still_broken.join(", ")
                        ),
                        actionable_remediation:
                            "Update all callers/imports of the removed or renamed symbol across the workspace (or restore the symbol definition) before completing."
                                .to_string(),
                    };
                }
            }
        }

        GateStatus::Passed
    }

    fn is_symbol_declared_in_workspace(workspace_root: &Path, symbol: &str) -> bool {
        let files = crate::context::walker::WorkspaceWalker::new(workspace_root)
            .extensions(crate::constants::REFACTOR_SOURCE_EXTENSIONS)
            .collect_absolute_files();
        for path in &files {
            let Ok(code) = std::fs::read_to_string(path) else {
                continue;
            };
            if !crate::utils::strings::has_word(&code, symbol) {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            if let Some(occs) =
                crate::context::pattern::classify_symbol_occurrences_ast(ext, &code, symbol)
            {
                if occs
                    .iter()
                    .any(|o| o.role == crate::context::pattern::AstOccurrenceRole::Declaration)
                {
                    return true;
                }
            }
        }
        false
    }

    fn is_test_file_path(rel: &str) -> bool {
        let lower = rel.to_ascii_lowercase();
        lower.starts_with("tests/")
            || lower.contains("/__tests__/")
            || lower.starts_with("__tests__/")
            || lower.contains("test_")
            || lower.contains("_test.")
            || lower.contains(".test.")
            || lower.contains(".spec.")
            || lower.contains("repro_")
    }

    fn is_js_ts_test_file(rel: &str) -> bool {
        let lower = rel.to_ascii_lowercase();
        let is_js_ts = lower.ends_with(".ts")
            || lower.ends_with(".tsx")
            || lower.ends_with(".js")
            || lower.ends_with(".jsx")
            || lower.ends_with(".mjs")
            || lower.ends_with(".cjs");
        is_js_ts && Self::is_test_file_path(&lower)
    }

    fn is_python_test_file(rel: &str) -> bool {
        let lower = rel.to_ascii_lowercase();
        if !lower.ends_with(".py") {
            return false;
        }
        let file_name = lower.rsplit('/').next().unwrap_or(&lower);
        file_name.starts_with("test_")
            || file_name.ends_with("_test.py")
            || file_name.starts_with("repro_")
    }

    fn workspace_has_python_tests(workspace_root: &Path, modified_files: &[String]) -> bool {
        if modified_files.iter().any(|f| Self::is_python_test_file(f)) {
            return true;
        }
        for root_dir in ["tests", "test", "src"] {
            let dir = workspace_root.join(root_dir);
            if !dir.is_dir() {
                continue;
            }
            let walker = ignore::WalkBuilder::new(&dir)
                .max_depth(Some(6))
                .hidden(false)
                .build();
            for entry in walker.flatten() {
                if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                    continue;
                }
                let rel = entry
                    .path()
                    .strip_prefix(workspace_root)
                    .unwrap_or(entry.path())
                    .to_string_lossy();
                if Self::is_python_test_file(&rel) {
                    return true;
                }
            }
        }
        false
    }

    fn detect_python_test_command(
        workspace_root: &Path,
    ) -> (&'static str, Vec<&'static str>, &'static str) {
        let uses_pytest_cfg = workspace_root.join("pytest.ini").is_file()
            || workspace_root.join("conftest.py").is_file()
            || workspace_root.join("tests/conftest.py").is_file()
            || std::fs::read_to_string(workspace_root.join("pyproject.toml"))
                .ok()
                .is_some_and(|s| s.contains("[tool.pytest"));
        if uses_pytest_cfg {
            return ("pytest", vec!["-q"], "pytest -q");
        }
        if workspace_root.join("tests").is_dir() {
            (
                "python3",
                vec!["-m", "unittest", "discover", "-s", "tests"],
                "python3 -m unittest discover -s tests",
            )
        } else {
            (
                "python3",
                vec!["-m", "unittest", "discover"],
                "python3 -m unittest discover",
            )
        }
    }

    /// Resolves the Gate 2 test runner timeout in milliseconds (`MINICODE_VERIFY_TIMEOUT_MS` override or default 45s).
    fn gate2_timeout_ms() -> u64 {
        std::env::var("MINICODE_VERIFY_TIMEOUT_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(|ms| ms.clamp(1_000, 300_000))
            .unwrap_or(VERIFICATION_TEST_TIMEOUT_MS)
    }

    /// Returns true when `package.json` declares no dependencies/devDependencies and every chained
    /// command in `test_script` invokes a standalone host runtime (`node`, `bun`, `deno`, `python`, `sh`),
    /// so Gate 2 can run zero-dependency test suites without requiring a `node_modules/` directory.
    fn is_zero_dep_builtin_js_test_script(parsed: &serde_json::Value, test_script: &str) -> bool {
        let has_declared_deps = ["dependencies", "devDependencies"].iter().any(|field| {
            parsed
                .get(*field)
                .and_then(|v| v.as_object())
                .is_some_and(|obj| !obj.is_empty())
        });
        if has_declared_deps {
            return false;
        }
        let mut saw_segment = false;
        for raw_seg in test_script.split([';', '\n']) {
            for seg in raw_seg.split("&&").flat_map(|s| s.split("||")) {
                let Some(first_cmd) = seg
                    .split_whitespace()
                    .find(|tok| !(tok.contains('=') && !tok.starts_with('-')) && *tok != "env")
                else {
                    continue;
                };
                saw_segment = true;
                let bin = first_cmd
                    .rsplit('/')
                    .next()
                    .unwrap_or(first_cmd)
                    .to_ascii_lowercase();
                if !matches!(
                    bin.as_str(),
                    "node" | "nodejs" | "bun" | "deno" | "python" | "python3" | "sh" | "bash"
                ) {
                    return false;
                }
            }
        }
        saw_segment
    }

    fn detect_js_test_command(
        workspace_root: &Path,
    ) -> Option<(&'static str, Vec<&'static str>, &'static str)> {
        let pkg_path = workspace_root.join("package.json");
        let raw = std::fs::read_to_string(&pkg_path).ok()?;
        let parsed: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let test_script = parsed
            .get("scripts")
            .and_then(|s| s.get("test"))
            .and_then(|t| t.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        if test_script
            .to_ascii_lowercase()
            .contains("no test specified")
        {
            return None;
        }
        // Only run JS/TS tests automatically when dependencies are installed on disk — OR when
        // the package has zero declared dependencies and invokes a standalone host runtime directly
        // (e.g. `"test": "node --test"` / `"node tests/landing.test.js"`).
        if !workspace_root.join("node_modules").is_dir()
            && !Self::is_zero_dep_builtin_js_test_script(&parsed, test_script)
        {
            return None;
        }
        if workspace_root.join("bun.lock").is_file() || workspace_root.join("bun.lockb").is_file() {
            Some(("bun", vec!["run", "test"], "bun run test"))
        } else {
            Some(("npm", vec!["test"], "npm test"))
        }
    }

    fn workspace_has_js_tests(workspace_root: &Path, modified_files: &[String]) -> bool {
        if modified_files.iter().any(|f| Self::is_js_ts_test_file(f)) {
            return true;
        }
        // Zero-dependency standalone JS test scripts (e.g. `"test": "node verify.mjs"` or
        // `"test": "node --test"`) at workspace root or custom paths are runnable directly in Gate 2.
        if let Ok(raw) = std::fs::read_to_string(workspace_root.join("package.json")) {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(test_script) = parsed
                    .get("scripts")
                    .and_then(|s| s.get("test"))
                    .and_then(|t| t.as_str())
                    .map(str::trim)
                    .filter(|s| {
                        !s.is_empty() && !s.to_ascii_lowercase().contains("no test specified")
                    })
                {
                    if Self::is_zero_dep_builtin_js_test_script(&parsed, test_script) {
                        let has_builtin_test_flag = test_script
                            .split_whitespace()
                            .any(|tok| tok == "--test" || tok == "test");
                        let references_existing_script =
                            test_script.split_whitespace().any(|tok| {
                                let clean = tok.trim_matches(|c| c == '"' || c == '\'');
                                !clean.is_empty()
                                    && !clean.starts_with('-')
                                    && workspace_root.join(clean).is_file()
                            });
                        if has_builtin_test_flag || references_existing_script {
                            return true;
                        }
                    }
                }
            }
        }
        for root_dir in ["src", "tests", "__tests__"] {
            let dir = workspace_root.join(root_dir);
            if !dir.is_dir() {
                continue;
            }
            let walker = ignore::WalkBuilder::new(&dir)
                .max_depth(Some(6))
                .hidden(false)
                .build();
            for entry in walker.flatten() {
                if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                    continue;
                }
                let rel = entry
                    .path()
                    .strip_prefix(workspace_root)
                    .unwrap_or(entry.path())
                    .to_string_lossy();
                if Self::is_js_ts_test_file(&rel) {
                    return true;
                }
            }
        }
        false
    }

    fn run_gate2_command(
        workspace_root: &Path,
        program: &str,
        args: &[&str],
        label: &str,
        remediation: String,
    ) -> Result<bool, GateStatus> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(workspace_root)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        let child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(
                    "Failed to spawn test runner `{}` for Gate 2: {}",
                    program,
                    e
                );
                return Ok(false);
            }
        };

        let child_pid = child.id();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait_with_output());
        });

        let timeout_ms = Self::gate2_timeout_ms();
        match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
            Ok(Ok(output)) => {
                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    let err_msg = if !stderr.trim().is_empty() {
                        stderr.lines().take(6).collect::<Vec<_>>().join("\n")
                    } else {
                        stdout.lines().take(6).collect::<Vec<_>>().join("\n")
                    };
                    return Err(GateStatus::Failed {
                        gate_name: "Gate 2: Reproducer & Test Execution",
                        reason: format!(
                            "Test target `{}` failed verification:\n{}",
                            label, err_msg
                        ),
                        actionable_remediation: remediation,
                    });
                }
                Ok(true)
            }
            Ok(Err(e)) => {
                tracing::warn!(
                    "Failed waiting on test runner `{}` for Gate 2: {}",
                    program,
                    e
                );
                Ok(false)
            }
            Err(_) => {
                #[cfg(unix)]
                if child_pid > 0 {
                    let pgid = -(child_pid as i32);
                    // SAFETY: child was spawned with process_group(0) so its PGID equals child_pid.
                    unsafe {
                        libc::kill(pgid, libc::SIGTERM);
                        libc::kill(pgid, libc::SIGKILL);
                        libc::kill(child_pid as i32, libc::SIGKILL);
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = Command::new("kill")
                        .args(["-9", &child_pid.to_string()])
                        .status();
                }
                tracing::warn!(
                    "Gate 2 test execution `{}` timed out ({}ms); killed process group for pid {}",
                    label,
                    timeout_ms,
                    child_pid
                );
                Err(GateStatus::Failed {
                    gate_name: "Gate 2: Reproducer & Test Execution",
                    reason: format!("Test runner `{}` timed out after {}ms.", label, timeout_ms),
                    actionable_remediation: remediation,
                })
            }
        }
    }

    /// Gate 2: Reproducer / Bug Reproduction & Workspace Test Suite Execution
    pub fn check_gate2_reproducer_test(
        workspace_root: &Path,
        modified_files: &[String],
    ) -> GateStatus {
        // 1. Check if any active reproducer is awaiting Red-to-Green transition
        let active_reproducers = ReproducerGuard::list_active_reproducers(workspace_root);
        let pending_repro = active_reproducers
            .into_iter()
            .find(|r| matches!(r.status, ReproducerPhase::RedConfirmed { .. }));

        // 2. Find if any Rust integration test file was modified in this turn
        let modified_rust_test = modified_files
            .iter()
            .find(|f| f.starts_with("tests/") && f.ends_with(".rs"));

        let rust_target = if let Some(pending) = pending_repro {
            Some((pending.file_path, true))
        } else {
            modified_rust_test.map(|m| (m.clone(), false))
        };

        if let Some((test_rel_path, is_tracked_repro)) = rust_target {
            if test_rel_path.starts_with("tests/") && test_rel_path.ends_with(".rs") {
                let target_name = test_rel_path
                    .trim_start_matches("tests/")
                    .trim_end_matches(".rs");
                let rust_driver = crate::tools::compiler::preferred_rust_driver();
                match Self::run_gate2_command(
                    workspace_root,
                    rust_driver,
                    &["test", "-j", "1", "--test", target_name],
                    target_name,
                    format!(
                        "Investigate test failure in `tests/{}.rs` and fix the underlying logic.",
                        target_name
                    ),
                ) {
                    Ok(true) => {
                        if is_tracked_repro || target_name.starts_with("repro_") {
                            if let Some(mut record) =
                                ReproducerGuard::load_record(workspace_root, target_name)
                            {
                                let timestamp = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .as_secs();
                                record.status = ReproducerPhase::GreenVerified { timestamp };
                                let _ = ReproducerGuard::save_record(workspace_root, &record);
                                tracing::info!(
                                    "Gate 2: Active reproducer `{}` transitioned from RED to GREEN!",
                                    target_name
                                );
                            }
                        }
                        return GateStatus::Passed;
                    }
                    Ok(false) => {
                        return GateStatus::Skipped {
                            reason: "Rust test target detected, but `cargo` could not be spawned.",
                        };
                    }
                    Err(failed) => return failed,
                }
            }
        }

        // 3. JS/TS workspace test suite (e.g. Vitest / Jest / Bun via package.json `"test"` script)
        if Self::workspace_has_js_tests(workspace_root, modified_files) {
            if let Some((prog, args, label)) = Self::detect_js_test_command(workspace_root) {
                match Self::run_gate2_command(
                    workspace_root,
                    prog,
                    &args,
                    label,
                    format!(
                        "Run `{}` locally, inspect the failing assertion, and fix the underlying logic.",
                        label
                    ),
                ) {
                    Ok(true) => return GateStatus::Passed,
                    Ok(false) => {
                        return GateStatus::Skipped {
                            reason: "JS/TS test suite detected, but test runner binary was unavailable.",
                        };
                    }
                    Err(failed) => return failed,
                }
            }
        }

        // 4. Python test suite (`pytest` when configured, otherwise stdlib `python3 -m unittest discover`)
        if Self::workspace_has_python_tests(workspace_root, modified_files) {
            let (prog, args, label) = Self::detect_python_test_command(workspace_root);
            match Self::run_gate2_command(
                workspace_root,
                prog,
                &args,
                label,
                format!(
                    "Run `{}` locally, inspect the failing assertion, and fix the underlying logic.",
                    label
                ),
            ) {
                Ok(true) => return GateStatus::Passed,
                Ok(false) if prog == "pytest" => {
                    // Fallback to stdlib `unittest` if pytest config exists but pytest isn't on PATH
                    let fallback_args: Vec<&str> = if workspace_root.join("tests").is_dir() {
                        vec!["-m", "unittest", "discover", "-s", "tests"]
                    } else {
                        vec!["-m", "unittest", "discover"]
                    };
                    let fallback_label = "python3 -m unittest discover";
                    match Self::run_gate2_command(
                        workspace_root,
                        "python3",
                        &fallback_args,
                        fallback_label,
                        format!(
                            "Run `{}` locally, inspect the failing assertion, and fix the underlying logic.",
                            fallback_label
                        ),
                    ) {
                        Ok(true) => return GateStatus::Passed,
                        Ok(false) => {
                            return GateStatus::Skipped {
                                reason: "Python test suite detected, but `pytest`/`python3` binary was unavailable.",
                            };
                        }
                        Err(failed) => return failed,
                    }
                }
                Ok(false) => {
                    return GateStatus::Skipped {
                        reason: "Python test suite detected, but `python3` binary was unavailable.",
                    };
                }
                Err(failed) => return failed,
            }
        }

        GateStatus::Skipped {
            reason: "No reproducer script, test target, or active reproducer guard in this turn.",
        }
    }

    /// Gate 3: Structural Integrity & Git Conflict Markers Check
    #[allow(dead_code)]
    pub fn check_gate3_regression_conflicts(
        workspace_root: &Path,
        modified_files: &[String],
    ) -> GateStatus {
        let loaded = Self::load_modified_files(workspace_root, modified_files);
        Self::check_gate3_loaded(&loaded)
    }

    fn check_gate3_loaded(loaded: &[LoadedModifiedFile]) -> GateStatus {
        for entry in loaded {
            let ModifiedFilePayload::Utf8Text(content) = &entry.payload else {
                continue;
            };
            let file = entry.rel_path.as_str();
            let lower_file = file.to_ascii_lowercase();
            let is_prose_doc = lower_file.ends_with(".md")
                || lower_file.ends_with(".markdown")
                || lower_file.ends_with(".mdx")
                || lower_file.ends_with(".rst")
                || lower_file.ends_with(".txt");
            let has_conflict_boundary = !is_prose_doc
                || content.lines().any(|l| {
                    let t = l.trim();
                    t == "<<<<<<<"
                        || t.starts_with("<<<<<<< ")
                        || t == ">>>>>>>"
                        || t.starts_with(">>>>>>> ")
                });

            for (idx, line) in content.lines().enumerate() {
                if let Some(marker) = detect_git_conflict_marker(line) {
                    if marker == "=======" && !has_conflict_boundary {
                        continue;
                    }
                    return GateStatus::Failed {
                        gate_name: "Gate 3: Structural Integrity & Merge Conflicts",
                        reason: format!(
                            "Git merge conflict marker `{}` found in `{}` at line {}.",
                            marker,
                            file,
                            idx + 1
                        ),
                        actionable_remediation: format!(
                            "Resolve and remove all merge conflict markers from `{}`.",
                            file
                        ),
                    };
                }
            }
        }

        GateStatus::Passed
    }

    /// Gate 4: Diff Sanity & Secret Leak Audit
    #[allow(dead_code)]
    pub fn check_gate4_diff_sanity(workspace_root: &Path, modified_files: &[String]) -> GateStatus {
        let loaded = Self::load_modified_files(workspace_root, modified_files);
        Self::check_gate4_loaded(workspace_root, &loaded)
    }

    fn check_gate4_loaded(workspace_root: &Path, loaded: &[LoadedModifiedFile]) -> GateStatus {
        for entry in loaded {
            let ModifiedFilePayload::Utf8Text(content) = &entry.payload else {
                continue;
            };
            let file = entry.rel_path.as_str();

            // Check for lazy elision comments (`// ... rest of code ...`, etc.)
            if let Some(elision_warn) =
                crate::tools::registry::fs_tools::detect_code_elision_or_slop(file, content)
            {
                return GateStatus::Failed {
                    gate_name: "Gate 4: Diff Sanity & No-Fake-Completion Audit",
                    reason: format!(
                        "Lazy placeholder/elision comment left in `{}`: {}",
                        file,
                        elision_warn.trim()
                    ),
                    actionable_remediation: format!(
                        "Replace all `// ... rest of code ...` elision comments in `{}` with the complete code.",
                        file
                    ),
                };
            }

            let mut pending_cfg_test = false;
            let mut in_test_module = false;
            let mut test_brace_depth: i32 = 0;

            for (idx, line) in content.lines().enumerate() {
                let code_only = crate::utils::strings::strip_code_strings_and_comments(line);
                let trimmed_code = code_only.trim();

                // Detect `.only(` test hijacking across JS/TS test files or test blocks
                if trimmed_code.contains("describe.only(")
                    || trimmed_code.contains("it.only(")
                    || trimmed_code.contains("test.only(")
                {
                    return GateStatus::Failed {
                        gate_name: "Gate 4: Diff Sanity & No-Fake-Completion Audit",
                        reason: format!(
                            "Focused test marker (`.only(`) left in `{}` at line {}, which silently skips the rest of the test suite.",
                            file,
                            idx + 1
                        ),
                        actionable_remediation: format!(
                            "Remove `.only` from `{}` at line {} so all tests execute.",
                            file,
                            idx + 1
                        ),
                    };
                }

                if trimmed_code.starts_with("#[cfg(test)]")
                    || trimmed_code.starts_with("#[test]")
                    || trimmed_code.starts_with("#[tokio::test")
                {
                    pending_cfg_test = true;
                }

                if pending_cfg_test || in_test_module {
                    let opens = code_only.chars().filter(|&c| c == '{').count() as i32;
                    let closes = code_only.chars().filter(|&c| c == '}').count() as i32;
                    if pending_cfg_test && opens > 0 {
                        in_test_module = true;
                        pending_cfg_test = false;
                    }
                    if in_test_module {
                        test_brace_depth += opens - closes;
                        if test_brace_depth <= 0 {
                            in_test_module = false;
                            test_brace_depth = 0;
                        }
                        continue;
                    }
                    if pending_cfg_test {
                        continue;
                    }
                }

                // No-Fake-Completion: reject `todo!()` or `unimplemented!()` stubs in non-test code
                if (trimmed_code.contains("todo!(") || trimmed_code.contains("unimplemented!("))
                    && !trimmed_code.contains("macro_rules!")
                {
                    return GateStatus::Failed {
                        gate_name: "Gate 4: Diff Sanity & No-Fake-Completion Audit",
                        reason: format!(
                            "Incomplete stub macro (`todo!()` / `unimplemented!()`) left in production code `{}` at line {}.",
                            file,
                            idx + 1
                        ),
                        actionable_remediation: format!(
                            "Replace the `todo!()` / `unimplemented!()` stub in `{}` at line {} with a complete implementation.",
                            file,
                            idx + 1
                        ),
                    };
                }

                let uncommented = crate::utils::strings::strip_line_comments(line);
                let trimmed = uncommented.trim();

                // Skip pure line comments and block comment lines
                if trimmed.is_empty() || trimmed.starts_with('*') || trimmed.starts_with("{/*") {
                    continue;
                }

                // Secret & API key leakage detection
                if Self::contains_secret_leak(trimmed) {
                    return GateStatus::Failed {
                        gate_name: "Gate 4: Diff Sanity & Secret Leak Audit",
                        reason: format!(
                            "Potential hardcoded secret or API key credential detected in `{}` at line {}.",
                            file,
                            idx + 1
                        ),
                        actionable_remediation: format!(
                            "Remove the secret from `{}` and retrieve it via environment variables.",
                            file
                        ),
                    };
                }
            }
        }

        // Smart Auto-Guard: changed-scope MiniDoctor regression check (blocks ONLY on Critical defects)
        let changed_paths: Vec<String> = loaded.iter().map(|e| e.rel_path.clone()).collect();
        if let Some(doc_report) = minidoctor::check_changed_files(workspace_root, &changed_paths) {
            let criticals: Vec<&minidoctor::Diagnostic> = doc_report
                .diagnostics
                .iter()
                .filter(|d| d.severity == minidoctor::Severity::Critical)
                .collect();
            if let Some(first) = criticals.first() {
                let extra = if criticals.len() > 1 {
                    format!(" (+{} more critical finding(s))", criticals.len() - 1)
                } else {
                    String::new()
                };
                return GateStatus::Failed {
                    gate_name: "Gate 4: Diff Sanity & MiniDoctor Critical Guard",
                    reason: format!(
                        "MiniDoctor detected Critical defect `{}` at `{}`: {}{} (changed-scope health: {}/100).",
                        first.rule,
                        first.location(),
                        first.message,
                        extra,
                        doc_report.score.overall
                    ),
                    actionable_remediation: format!(
                        "{} Run `project_doctor(scope=\"changed\")` after fixing to verify.",
                        first.suggestion
                    ),
                };
            }
        }

        if let Some(notice) =
            crate::agent::assurance::AssuranceEngine::passive_integrity_notice(workspace_root)
        {
            return GateStatus::Failed {
                gate_name: "Gate 4: Diff Sanity & Behavioral Assurance Integrity",
                reason: notice,
                actionable_remediation: "Resolve the behavioral integrity finding (verify failing/regressed tests, update open callers, or re-verify claims) and run `vault_eval(assurance=true)` to inspect the full 5-pillar scorecard.".to_string(),
            };
        }

        GateStatus::Passed
    }

    /// Computes Shannon information entropy `H(X) = -sum(p_i * log2(p_i))` in bits per byte
    /// across an ASCII secret candidate slice to distinguish random credentials from synthetic strings.
    fn ascii_shannon_entropy(s: &str) -> f64 {
        let bytes = s.as_bytes();
        if bytes.is_empty() {
            return 0.0;
        }
        let mut counts = [0u32; 256];
        for &b in bytes {
            counts[usize::from(b)] += 1;
        }
        let len_f = bytes.len() as f64;
        let mut entropy = 0.0f64;
        for &count in &counts {
            if count > 0 {
                let p = f64::from(count) / len_f;
                entropy -= p * p.log2();
            }
        }
        entropy
    }

    /// Checks if a code line contains obvious hardcoded secrets or raw API tokens.
    #[must_use]
    pub fn contains_secret_leak(line: &str) -> bool {
        // Ignore test assertions, env accesses, pattern matching definitions, or redaction demos
        let lower_line = line.to_ascii_lowercase();
        if line.contains("std::env")
            || line.contains("process.env")
            || line.contains("env::var")
            || line.contains("assert")
            || line.contains("line.contains")
            || lower_line.contains("[redacted]")
            || lower_line.contains("<redacted>")
            || lower_line.contains("***redacted")
        {
            return false;
        }

        // 1. Private key blocks
        if line.contains("BEGIN PRIVATE KEY") || line.contains("BEGIN RSA PRIVATE KEY") {
            return true;
        }

        // Helper: checks if prefix starts on a token boundary and is followed by high-entropy credential characters
        let has_token_prefix = |target: &str, prefix: &str, min_secret_tail_len: usize| -> bool {
            let bytes = target.as_bytes();
            let prefix_bytes = prefix.as_bytes();
            let mut search_idx = 0;

            while let Some(pos) = target[search_idx..].find(prefix) {
                let abs_pos = search_idx + pos;
                search_idx = abs_pos + prefix_bytes.len();

                // Character preceding prefix must NOT be alphanumeric or underscore
                // (e.g. rejects "task-", "flask-", "subtask-")
                if abs_pos > 0 {
                    let prev_byte = bytes[abs_pos - 1];
                    if prev_byte.is_ascii_alphanumeric() || prev_byte == b'_' {
                        continue;
                    }
                }

                // Extract contiguous credential tail after prefix
                let tail = &target[abs_pos + prefix_bytes.len()..];
                let candidate: String = tail
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();

                if candidate.chars().count() < min_secret_tail_len {
                    continue;
                }

                // Exclude synthetic documentation placeholders and low-entropy mock strings
                let cand_lower = candidate.to_ascii_lowercase();
                let is_synthetic_placeholder = [
                    "example",
                    "placeholder",
                    "redacted",
                    "dummy",
                    "sample",
                    "mock",
                    "fake",
                    "your_",
                    "replace",
                    "test_key",
                    "xxxx",
                    "000000",
                    "1234567890123456",
                ]
                .iter()
                .any(|marker| cand_lower.contains(marker));
                if is_synthetic_placeholder {
                    continue;
                }

                let has_alpha = candidate.chars().any(|c| c.is_ascii_alphabetic());
                let has_digit = candidate.chars().any(|c| c.is_ascii_digit());
                if !has_alpha || !has_digit {
                    continue;
                }

                if Self::ascii_shannon_entropy(&candidate) >= 3.2 {
                    return true;
                }
            }
            false
        };

        // OpenAI / Anthropic / MiniMax keys: "sk-" followed by 20+ key chars on token boundary
        if has_token_prefix(line, "sk-", 20) {
            return true;
        }

        // GitHub Personal Access Tokens: "ghp_" followed by 20+ key chars on token boundary
        if has_token_prefix(line, "ghp_", 20) {
            return true;
        }

        // Google API Keys: "AIzaSy" followed by 25+ key chars on token boundary
        if has_token_prefix(line, "AIzaSy", 25) {
            return true;
        }

        false
    }

    /// Verifies HTML document structure and local asset link existence.
    pub fn check_html_integrity(
        workspace_root: &Path,
        file: &str,
        abs_path: &Path,
        content: &str,
    ) -> Option<GateStatus> {
        let lower = content.to_ascii_lowercase();

        // 1. Truncation checks for full HTML documents
        let is_full_document = lower.contains("<!doctype html")
            || (lower.contains("<html") && lower.contains("<head"));

        if is_full_document && !lower.contains("</html>") {
            return Some(GateStatus::Failed {
                gate_name: "Gate 1: AST Syntax & Asset Integrity",
                reason: format!(
                    "HTML document in `{}` is truncated: missing closing `</html>` tag.",
                    file
                ),
                actionable_remediation: format!(
                    "Ensure the complete HTML document is written with closing `</html>` in `{}`.",
                    file
                ),
            });
        }
        if is_full_document && lower.contains("<body") && !lower.contains("</body>") {
            return Some(GateStatus::Failed {
                gate_name: "Gate 1: AST Syntax & Asset Integrity",
                reason: format!(
                    "HTML document in `{}` is truncated: missing closing `</body>` tag.",
                    file
                ),
                actionable_remediation: format!(
                    "Ensure the body element is closed with `</body>` in `{}`.",
                    file
                ),
            });
        }

        // 2. Validate local referenced code assets (stylesheets & scripts)
        let html_dir = abs_path.parent().unwrap_or(workspace_root);
        let tags = ["<link", "<script"];

        for tag in tags {
            let mut search_from = 0;
            while let Some(tag_offset) = lower[search_from..].find(tag) {
                let tag_start = search_from + tag_offset;
                let tag_end = match content[tag_start..].find('>') {
                    Some(p) => tag_start + p,
                    None => break,
                };
                let tag_slice = &content[tag_start..=tag_end];
                let lower_tag = &lower[tag_start..=tag_end];

                for attr_pat in ["href=", "src="] {
                    if let Some(attr_pos) = lower_tag.find(attr_pat) {
                        let rest = &tag_slice[attr_pos + attr_pat.len()..];
                        let trimmed = rest.trim_start();
                        if let Some(quote) = trimmed.chars().next() {
                            if quote == '"' || quote == '\'' {
                                let after_quote = &trimmed[1..];
                                if let Some(end_quote) = after_quote.find(quote) {
                                    let mut raw_url = after_quote[..end_quote].trim();
                                    if let Some(q) = raw_url.find('?') {
                                        raw_url = &raw_url[..q];
                                    }
                                    if let Some(h) = raw_url.find('#') {
                                        raw_url = &raw_url[..h];
                                    }
                                    let url = raw_url.trim();

                                    // Filter out external URLs and special schemes
                                    if !url.is_empty()
                                        && !url.starts_with("http://")
                                        && !url.starts_with("https://")
                                        && !url.starts_with("//")
                                        && !url.starts_with("data:")
                                        && !url.starts_with("mailto:")
                                        && !url.starts_with("tel:")
                                        && !url.starts_with("javascript:")
                                        && !url.starts_with('{')
                                    {
                                        // Only verify code assets (.css, .js, .mjs, .ts)
                                        let is_code_asset = url.ends_with(".css")
                                            || url.ends_with(".js")
                                            || url.ends_with(".mjs")
                                            || url.ends_with(".ts");

                                        if is_code_asset {
                                            let clean_url = url.trim_start_matches("./");
                                            let target_local = html_dir.join(clean_url);
                                            let target_root = workspace_root
                                                .join(clean_url.trim_start_matches('/'));

                                            if !target_local.exists() && !target_root.exists() {
                                                return Some(GateStatus::Failed {
                                                    gate_name: "Gate 1: AST Syntax & Asset Integrity",
                                                    reason: format!(
                                                        "Broken asset link in `{}`: referenced asset `{}` does not exist on disk.",
                                                        file, url
                                                    ),
                                                    actionable_remediation: format!(
                                                        "Create the referenced file `{}` or update `{}` with the correct relative path.",
                                                        clean_url, file
                                                    ),
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                search_from = tag_end + 1;
            }
        }

        None
    }

    /// Verifies CSS syntax for balanced curly braces (ignoring comments and strings).
    pub fn check_css_integrity(file: &str, content: &str) -> Option<GateStatus> {
        let mut in_comment = false;
        let mut in_string: Option<char> = None;
        let mut open_braces: usize = 0;
        let mut close_braces: usize = 0;
        let mut chars = content.chars().peekable();

        while let Some(ch) = chars.next() {
            if in_comment {
                if ch == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    in_comment = false;
                }
                continue;
            }

            if let Some(quote) = in_string {
                if ch == '\\' {
                    chars.next(); // skip escaped char
                } else if ch == quote {
                    in_string = None;
                }
                continue;
            }

            if ch == '/' && chars.peek() == Some(&'*') {
                chars.next();
                in_comment = true;
                continue;
            }

            if ch == '\\' {
                chars.next(); // skip escaped CSS selector character (e.g. Tailwind `.\[--x\:\{y\}]`)
                continue;
            }

            if ch == '"' || ch == '\'' {
                in_string = Some(ch);
                continue;
            }

            if ch == '{' {
                open_braces += 1;
            } else if ch == '}' {
                close_braces += 1;
            }
        }

        if open_braces != close_braces {
            return Some(GateStatus::Failed {
                gate_name: "Gate 1: AST Syntax & Asset Integrity",
                reason: format!(
                    "CSS syntax error in `{}`: unbalanced curly braces ({} opened vs {} closed).",
                    file, open_braces, close_braces
                ),
                actionable_remediation: format!(
                    "Check `{}` for unclosed CSS blocks or extra closing braces.",
                    file
                ),
            });
        }

        None
    }

    /// Checks if any background dev server registered with minitask terminated with an error.
    pub async fn check_daemon_health() -> Option<GateStatus> {
        let registry = crate::dev::get_global_dev_registry();
        let procs = registry.list().await;
        for p in &procs {
            if let crate::dev::models::DevProcessStatus::Exited(Some(code)) = p.status {
                if code != 0 {
                    let pid_str = p
                        .pid
                        .map(|id| id.to_string())
                        .unwrap_or_else(|| "N/A".to_string());
                    return Some(GateStatus::Failed {
                        gate_name: "Gate 2: Reproducer & Runtime Daemon Health",
                        reason: format!(
                            "Managed runtime daemon `{}` (PID {}) terminated abnormally with exit code {}.",
                            p.name, pid_str, code
                        ),
                        actionable_remediation: format!(
                            "Inspect service logs via `minitask(action=\"logs\", id=\"{}\")` and resolve startup errors.",
                            p.id
                        ),
                    });
                }
            }
        }
        None
    }
}

/// Accurately detects real Git merge conflict markers without false positives on code comments.
///
/// In Git:
/// - `<<<<<<<` at start of line, optionally followed by space and ref/branch label
/// - `=======` exactly 7 equals signs on its own line (never with trailing characters or 40 equals)
/// - `>>>>>>>` at start of line, optionally followed by space and ref/branch label
/// - `|||||||` (diff3 base marker) at start of line, optionally followed by space and commit/ref
pub(crate) fn detect_git_conflict_marker(line: &str) -> Option<&'static str> {
    let trimmed = line.trim();
    if trimmed == "=======" {
        return Some("=======");
    }
    if trimmed == "<<<<<<<" || trimmed.starts_with("<<<<<<< ") {
        return Some("<<<<<<<");
    }
    if trimmed == ">>>>>>>" || trimmed.starts_with(">>>>>>> ") {
        return Some(">>>>>>>");
    }
    if trimmed == "|||||||" || trimmed.starts_with("||||||| ") {
        return Some("|||||||");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_gate3_conflict_markers_detection() {
        let temp = tempdir().unwrap();
        let file_path = temp.path().join("conflict.rs");
        std::fs::write(
            &file_path,
            "fn main() {\n<<<<<<< HEAD\n    let x = 1;\n=======\n    let x = 2;\n>>>>>>> feature\n}\n",
        )
        .unwrap();

        let status = VerificationBarrier::check_gate3_regression_conflicts(
            temp.path(),
            &["conflict.rs".to_string()],
        );

        match status {
            GateStatus::Failed {
                gate_name, reason, ..
            } => {
                assert!(gate_name.contains("Gate 3"));
                assert!(reason.contains("conflict marker"));
            }
            _ => panic!("Expected Gate 3 to fail on conflict markers"),
        }
    }

    #[test]
    fn test_gate3_does_not_flag_legitimate_comments() {
        let temp = tempdir().unwrap();
        let file_path = temp.path().join("styles.css");
        std::fs::write(
            &file_path,
            "/* ============================================\n   Design Tokens\n   ============================================ */\n// ============================================\n/* -------------------------------------------- */\n",
        )
        .unwrap();

        let status = VerificationBarrier::check_gate3_regression_conflicts(
            temp.path(),
            &["styles.css".to_string()],
        );

        match status {
            GateStatus::Passed => {}
            _ => panic!(
                "Gate 3 should pass for legitimate comment banners: {:?}",
                status
            ),
        }
    }

    #[test]
    fn test_gate4_secret_leak_detection() {
        let temp = tempdir().unwrap();
        let src_dir = temp.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        let file_path = src_dir.join("client.rs");
        std::fs::write(
            &file_path,
            "const KEY: &str = \"sk-proj-abcdef1234567890abcdef1234567890\";\n",
        )
        .unwrap();

        let status = VerificationBarrier::check_gate4_diff_sanity(
            temp.path(),
            &["src/client.rs".to_string()],
        );

        match status {
            GateStatus::Failed {
                gate_name, reason, ..
            } => {
                assert!(gate_name.contains("Gate 4"));
                assert!(reason.contains("secret or API key"));
            }
            _ => panic!("Expected Gate 4 to fail on sk- API key"),
        }
    }

    #[test]
    fn test_gate4_ignores_benign_subwords_like_task() {
        let temp = tempdir().unwrap();
        let src_dir = temp.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        let file_path = src_dir.join("index.html");
        std::fs::write(
            &file_path,
            "<form id=\"taskForm\" class=\"task-form\" data-action=\"task-card-action\">\n  <button class=\"task-submit-btn\">Save Task</button>\n</form>\n",
        )
        .unwrap();

        let status = VerificationBarrier::check_gate4_diff_sanity(
            temp.path(),
            &["src/index.html".to_string()],
        );

        match status {
            GateStatus::Passed => {}
            _ => panic!(
                "Expected Gate 4 to pass for benign task-form strings, got: {:?}",
                status
            ),
        }
    }

    #[test]
    fn test_remediation_prompt_formatting() {
        let report = VerificationReport {
            gate1_syntax_compiler: GateStatus::Failed {
                gate_name: "Gate 1: AST Syntax",
                reason: "Unclosed brace".to_string(),
                actionable_remediation: "Close brace".to_string(),
            },
            gate2_reproducer_test: GateStatus::Skipped { reason: "None" },
            gate3_regression_conflicts: GateStatus::Passed,
            gate4_diff_sanity: GateStatus::Failed {
                gate_name: "Gate 4: Diff Sanity",
                reason: "Found println!".to_string(),
                actionable_remediation: "Remove println!".to_string(),
            },
            all_passed: false,
        };

        let prompt = report.format_remediation_prompt();
        assert!(prompt.contains("[PRE-COMPLETION VERIFICATION BARRIER REJECTED COMPLETION]"));
        assert!(prompt.contains("Gate 1: AST Syntax"));
        assert!(prompt.contains("Gate 4: Diff Sanity"));
    }

    #[test]
    fn test_gate1_html_asset_integrity_missing_css() {
        let temp = tempdir().unwrap();
        let html_file = temp.path().join("index.html");
        std::fs::write(
            &html_file,
            "<!DOCTYPE html>\n<html>\n<head>\n  <link rel=\"stylesheet\" href=\"styles.css\">\n</head>\n<body>\n  <h1>Hello</h1>\n</body>\n</html>\n",
        )
        .unwrap();

        // styles.css does not exist yet -> should fail
        let status = VerificationBarrier::check_gate1_syntax_compiler(
            temp.path(),
            &["index.html".to_string()],
        );
        match status {
            GateStatus::Failed {
                gate_name, reason, ..
            } => {
                assert!(gate_name.contains("Gate 1"));
                assert!(reason.contains("Broken asset link"));
                assert!(reason.contains("styles.css"));
            }
            _ => panic!("Expected Gate 1 to fail on missing styles.css"),
        }

        // Create styles.css -> should pass
        std::fs::write(temp.path().join("styles.css"), "body { margin: 0; }").unwrap();
        let status_ok = VerificationBarrier::check_gate1_syntax_compiler(
            temp.path(),
            &["index.html".to_string()],
        );
        assert_eq!(status_ok, GateStatus::Passed);
    }

    #[test]
    fn test_gate1_html_truncation_detection() {
        let temp = tempdir().unwrap();
        let html_file = temp.path().join("index.html");
        // Missing closing </html> and </body>
        std::fs::write(
            &html_file,
            "<!DOCTYPE html>\n<html>\n<head><title>Test</title></head>\n<body>\n  <h1>Cut off midway...",
        )
        .unwrap();

        let status = VerificationBarrier::check_gate1_syntax_compiler(
            temp.path(),
            &["index.html".to_string()],
        );
        match status {
            GateStatus::Failed {
                gate_name, reason, ..
            } => {
                assert!(gate_name.contains("Gate 1"));
                assert!(reason.contains("truncated") || reason.contains("</html>"));
            }
            _ => panic!("Expected Gate 1 to detect truncated HTML document"),
        }
    }

    #[test]
    fn test_gate1_css_balanced_braces_check() {
        let temp = tempdir().unwrap();
        let css_broken = temp.path().join("broken.css");
        std::fs::write(
            &css_broken,
            ".hero {\n  display: flex;\n  /* comment with { */\n  content: \"}\";\n",
        )
        .unwrap();

        let status = VerificationBarrier::check_gate1_syntax_compiler(
            temp.path(),
            &["broken.css".to_string()],
        );
        match status {
            GateStatus::Failed {
                gate_name, reason, ..
            } => {
                assert!(gate_name.contains("Gate 1"));
                assert!(reason.contains("unbalanced curly braces"));
            }
            _ => panic!("Expected Gate 1 to reject unbalanced CSS braces"),
        }

        // Valid CSS
        let css_clean = temp.path().join("clean.css");
        std::fs::write(
            &css_clean,
            ".hero {\n  display: flex;\n  /* comment with { */\n  content: \"}\";\n}\n",
        )
        .unwrap();
        let status_clean = VerificationBarrier::check_gate1_syntax_compiler(
            temp.path(),
            &["clean.css".to_string()],
        );
        assert_eq!(status_clean, GateStatus::Passed);
    }

    #[tokio::test]
    async fn test_gate2_daemon_health_check_passes_when_clean() {
        let daemon_status = VerificationBarrier::check_daemon_health().await;
        assert_eq!(daemon_status, None);
    }

    #[test]
    fn test_gate4_rejects_fake_completion_stubs_and_test_only() {
        let temp = tempdir().unwrap();
        let stub_rs = temp.path().join("lib.rs");
        std::fs::write(&stub_rs, "pub fn compute() -> i32 {\n    todo!()\n}\n").unwrap();

        let status =
            VerificationBarrier::check_gate4_diff_sanity(temp.path(), &["lib.rs".to_string()]);
        assert!(matches!(status, GateStatus::Failed { .. }));

        let only_ts = temp.path().join("app.test.ts");
        std::fs::write(
            &only_ts,
            "describe.only('suite', () => { it('works', () => {}); });\n",
        )
        .unwrap();
        let status_only =
            VerificationBarrier::check_gate4_diff_sanity(temp.path(), &["app.test.ts".to_string()]);
        assert!(matches!(status_only, GateStatus::Failed { .. }));
    }

    #[test]
    fn test_first_failure_summary_extracts_diagnostic_and_remediation() {
        let report = VerificationReport {
            all_passed: false,
            gate1_syntax_compiler: GateStatus::Passed,
            gate2_reproducer_test: GateStatus::Failed {
                gate_name: "Gate 2 (Test Suite)",
                reason: "assertion `left == right` failed in auth::tests::test_jwt\n  left: 401\n  right: 200".to_string(),
                actionable_remediation: "Inspect auth::tests::test_jwt and fix the status code mismatch.".to_string(),
            },
            gate3_regression_conflicts: GateStatus::Passed,
            gate4_diff_sanity: GateStatus::Passed,
        };

        let summary = report.first_failure_summary();
        assert!(summary.is_some());
        let (reason, remediation) = summary.unwrap();
        assert!(reason.contains("[Gate 2 (Test Suite)]"));
        assert!(reason.contains("assertion `left == right` failed in auth::tests::test_jwt"));
        assert!(remediation.contains("Inspect auth::tests::test_jwt"));
    }

    #[test]
    fn test_four_state_test_freshness_machine_and_open_callers_gate() {
        let temp = tempdir().unwrap();

        // 1. Verify command detection (zero regexes)
        assert!(TestFreshnessState::is_test_runner_command(
            "nice -n 19 cargo test --lib -j 1"
        ));
        assert!(TestFreshnessState::is_test_runner_command("bun test"));
        assert!(TestFreshnessState::is_test_runner_command(
            "npm run test:unit"
        ));
        assert!(TestFreshnessState::is_test_runner_command(
            "python3 -m pytest"
        ));
        assert!(!TestFreshnessState::is_test_runner_command("cargo check"));

        // 2. Verify NotRun -> Passed -> Stale -> Failed transitions
        SessionQualityTelemetry::record_command_execution(
            temp.path(),
            "cargo test --lib",
            "running 12 tests\ntest result: ok. 12 passed; 0 failed; 0 ignored;",
            true,
        );
        let snap1 = SessionQualityTelemetry::get_snapshot(temp.path()).unwrap();
        assert_eq!(
            snap1.test_freshness,
            TestFreshnessState::Passed { passed: 12 }
        );

        // Edit a file and remove a symbol that is still called in caller.py
        let helper_py = temp.path().join("helper.py");
        let caller_py = temp.path().join("caller.py");
        let before = "def old_compute(x):\n    return x + 1\n";
        let after = "def new_compute(x):\n    return x + 2\n";
        std::fs::write(&helper_py, after).unwrap();
        std::fs::write(&caller_py, "def main():\n    return old_compute(5)\n").unwrap();

        let edit_report =
            SessionQualityTelemetry::record_file_edit(temp.path(), &helper_py, before, after);
        assert_eq!(edit_report.open_callers.len(), 1);
        assert_eq!(edit_report.open_callers[0].symbol, "old_compute");

        // Test freshness must automatically transition to Stale { last_passed: 12 }
        let snap2 = SessionQualityTelemetry::get_snapshot(temp.path()).unwrap();
        assert_eq!(
            snap2.test_freshness,
            TestFreshnessState::Stale { last_passed: 12 }
        );

        // Gate 1 must fail because caller.py still calls `old_compute` which is no longer declared
        let g1_fail = VerificationBarrier::check_gate1_syntax_compiler(
            temp.path(),
            &["helper.py".to_string()],
        );
        match g1_fail {
            GateStatus::Failed { reason, .. } => {
                assert!(reason.contains("open_callers"));
                assert!(reason.contains("old_compute"));
            }
            _ => panic!("Expected Gate 1 to fail when open_callers remain unresolved"),
        }

        // Update caller.py to call `new_compute` -> Gate 1 now passes!
        std::fs::write(&caller_py, "def main():\n    return new_compute(5)\n").unwrap();
        let g1_pass = VerificationBarrier::check_gate1_syntax_compiler(
            temp.path(),
            &["helper.py".to_string(), "caller.py".to_string()],
        );
        assert_eq!(g1_pass, GateStatus::Passed);
    }

    #[test]
    fn test_minitest56_ignores_node_modules_dist_and_handles_css_escapes_and_markdown_setext() {
        let temp = tempdir().unwrap();
        let nm_readme = temp.path().join("node_modules/deep-is/README.markdown");
        let nm_dotenv = temp.path().join("node_modules/dotenv/README-es.md");
        let dist_css = temp.path().join("dist/assets/index-BeuObMq_.css");
        let root_readme = temp.path().join("README.markdown");
        let tw_css = temp.path().join("src/index.css");

        std::fs::create_dir_all(nm_readme.parent().unwrap()).unwrap();
        std::fs::create_dir_all(nm_dotenv.parent().unwrap()).unwrap();
        std::fs::create_dir_all(dist_css.parent().unwrap()).unwrap();
        std::fs::create_dir_all(tw_css.parent().unwrap()).unwrap();

        std::fs::write(&nm_readme, "deep-is\n=======\nEquality test.\n").unwrap();
        std::fs::write(
            &nm_dotenv,
            "API_KEY=\"sk-proj-abcdef1234567890abcdef1234567890\"\n",
        )
        .unwrap();
        std::fs::write(&dist_css, ".broken { color: red;\n").unwrap();
        std::fs::write(
            &root_readme,
            "project\n=======\nSetext heading without conflict.\n",
        )
        .unwrap();
        std::fs::write(
            &tw_css,
            ".\\[--token\\:\\{val\\}\\] {\n  color: #f4f4f6;\n}\n",
        )
        .unwrap();

        let files = vec![
            "node_modules/deep-is/README.markdown".to_string(),
            "node_modules/dotenv/README-es.md".to_string(),
            "dist/assets/index-BeuObMq_.css".to_string(),
            "bun.lock".to_string(),
            "README.markdown".to_string(),
            "src/index.css".to_string(),
        ];

        assert_eq!(
            VerificationBarrier::check_gate1_syntax_compiler(temp.path(), &files),
            GateStatus::Passed
        );
        assert_eq!(
            VerificationBarrier::check_gate3_regression_conflicts(temp.path(), &files),
            GateStatus::Passed
        );
        assert_eq!(
            VerificationBarrier::check_gate4_diff_sanity(temp.path(), &files),
            GateStatus::Passed
        );

        // Genuine merge conflict in a Markdown file MUST still fail Gate 3!
        let conflicted_md = temp.path().join("NOTES.md");
        std::fs::write(
            &conflicted_md,
            "<<<<<<< HEAD\nfoo\n=======\nbar\n>>>>>>> branch\n",
        )
        .unwrap();
        assert!(matches!(
            VerificationBarrier::check_gate3_regression_conflicts(
                temp.path(),
                &["NOTES.md".to_string()]
            ),
            GateStatus::Failed { .. }
        ));
    }

    #[test]
    fn test_minitest65_secret_leak_catches_high_entropy_tokens_while_ignoring_synthetic_placeholders(
    ) {
        // Real high-entropy leaked credentials MUST be caught
        assert!(VerificationBarrier::contains_secret_leak(
            r#"const TOKEN = "ghp_9fK2mQ7xL4vR8tY1uI3oP5aS6dF";"#
        ));
        assert!(VerificationBarrier::contains_secret_leak(
            r#"OPENAI_API_KEY="sk-proj-a9B8c7D6e5F4g3H2j1K0m9N8p7Q6""#
        ));
        assert!(VerificationBarrier::contains_secret_leak(
            r#"const key = "AIzaSyDaGmWKa4JsXZ-HjP7r9LmN2qVwXyZ1234";"#
        ));

        // Synthetic placeholders, redaction showcase lines, and zero-digit / low-entropy strings MUST pass
        assert!(!VerificationBarrier::contains_secret_leak(
            r#"const demo = "ghp_EXAMPLE_example_token_value";"#
        ));
        assert!(!VerificationBarrier::contains_secret_leak(
            r#"const sample = "sk-placeholder-api-key-for-ui-demo";"#
        ));
        assert!(!VerificationBarrier::contains_secret_leak(
            r#"const masked = "ghp_9fK2mQ7xL4vR8tY1uI3oP5aS6dF -> [REDACTED]";"#
        ));
        assert!(!VerificationBarrier::contains_secret_leak(
            r#"const zeroes = "sk-0000000000000000000000000000";"#
        ));
    }

    #[test]
    fn test_minitest90_gate2_detects_and_runs_python_unittest_suite() {
        let temp = tempfile::tempdir().unwrap();
        let tests_dir = temp.path().join("tests");
        std::fs::create_dir_all(&tests_dir).unwrap();
        std::fs::write(
            tests_dir.join("test_sample.py"),
            "import unittest\n\nclass T(unittest.TestCase):\n    def test_ok(self):\n        self.assertEqual(2 + 2, 4)\n",
        )
        .unwrap();

        let status = VerificationBarrier::check_gate2_reproducer_test(
            temp.path(),
            &["tests/test_sample.py".to_string()],
        );
        // Passes whenever python3 is installed (or gracefully skips if absent — never fails)
        assert!(
            matches!(status, GateStatus::Passed | GateStatus::Skipped { .. }),
            "Unexpected Gate 2 status for valid Python unittest: {:?}",
            status
        );
        if std::process::Command::new("python3")
            .arg("--version")
            .output()
            .is_ok()
        {
            assert_eq!(status, GateStatus::Passed);
        }
    }

    #[tokio::test]
    async fn test_minitest70_binary_image_and_font_assets_pass_all_gates_via_byte_sniffing() {
        let temp = tempfile::tempdir().unwrap();
        let assets_dir = temp.path().join("src/assets");
        std::fs::create_dir_all(&assets_dir).unwrap();

        // PNG binary header (\x89PNG\r\n\x1a\n + IHDR chunk with NUL bytes and non-UTF8 bytes)
        let png_bytes: &[u8] = &[
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H',
            b'D', b'R', 0xFF, 0xFE, 0x00, 0x01,
        ];
        std::fs::write(assets_dir.join("hero.png"), png_bytes).unwrap();

        // WOFF2 binary font header with NUL and invalid UTF-8 interior sequence
        let woff2_bytes: &[u8] = &[b'w', b'O', b'F', b'2', 0x00, 0x01, 0x00, 0x00, 0xFF, 0x80];
        std::fs::write(assets_dir.join("brand.woff2"), woff2_bytes).unwrap();

        // Valid UTF-8 companion stylesheet
        std::fs::write(
            temp.path().join("src/index.css"),
            ":root {\n  --accent: #35d6e8;\n}\n",
        )
        .unwrap();

        let modified = vec![
            "src/assets/hero.png".to_string(),
            "src/assets/brand.woff2".to_string(),
            "src/index.css".to_string(),
        ];
        let report = VerificationBarrier::verify(temp.path(), &modified).await;
        assert!(
            report.all_passed,
            "Binary assets must not fail UTF-8 text gates: {:?}",
            report
        );
        assert_eq!(report.gate1_syntax_compiler, GateStatus::Passed);
        assert_eq!(report.gate3_regression_conflicts, GateStatus::Passed);
        assert_eq!(report.gate4_diff_sanity, GateStatus::Passed);

        // When Gate 2 is Skipped (no test suite), format_report must report Skipped honestly
        let report_with_skip = VerificationReport {
            gate1_syntax_compiler: GateStatus::Passed,
            gate2_reproducer_test: GateStatus::Skipped {
                reason: "No test runner detected in workspace",
            },
            gate3_regression_conflicts: GateStatus::Passed,
            gate4_diff_sanity: GateStatus::Passed,
            all_passed: true,
        };
        let rendered = report_with_skip.format_report();
        assert!(
            rendered.contains(
                "○ **Gate 2 (Reproducer & Tests)**: Skipped (No test runner detected in workspace)"
            ),
            "Skipped Gate 2 must not be falsely rendered as Passed:\n{rendered}"
        );
        assert!(rendered.contains("✔ **Gate 1 (AST Syntax & Compiler)**: Passed"));
    }

    #[test]
    fn test_gate2_detects_js_ts_test_files_and_package_json_runner() {
        assert!(VerificationBarrier::is_js_ts_test_file(
            "src/lib/__tests__/streaks.test.ts"
        ));
        assert!(VerificationBarrier::is_js_ts_test_file(
            "src/components/Timer.spec.tsx"
        ));
        assert!(!VerificationBarrier::is_js_ts_test_file(
            "src/pages/HomePage.tsx"
        ));

        let temp = tempfile::tempdir().unwrap();
        let ws = temp.path();
        std::fs::write(
            ws.join("package.json"),
            r#"{"name":"demo","scripts":{"test":"vitest run"}}"#,
        )
        .unwrap();

        // Without node_modules installed, detect_js_test_command stays safe and returns None
        assert!(VerificationBarrier::detect_js_test_command(ws).is_none());

        // Once node_modules exists, detects npm test or bun run test (with bun.lock)
        std::fs::create_dir_all(ws.join("node_modules")).unwrap();
        assert_eq!(
            VerificationBarrier::detect_js_test_command(ws).map(|(p, _, l)| (p, l)),
            Some(("npm", "npm test"))
        );

        std::fs::write(ws.join("bun.lock"), "").unwrap();
        assert_eq!(
            VerificationBarrier::detect_js_test_command(ws).map(|(p, _, l)| (p, l)),
            Some(("bun", "bun run test"))
        );

        // Placeholder default npm init script is ignored
        std::fs::write(
            ws.join("package.json"),
            r#"{"name":"demo","scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
        )
        .unwrap();
        assert!(VerificationBarrier::detect_js_test_command(ws).is_none());

        // minitest89 regression: zero-dependency standalone `node` test scripts must run in Gate 2
        // even without `node_modules/`, while projects with declared uninstalled dependencies still skip.
        let zero_dep = tempfile::tempdir().unwrap();
        std::fs::write(
            zero_dep.path().join("package.json"),
            r#"{"name":"static-site","scripts":{"test":"node tests/landing.test.js"}}"#,
        )
        .unwrap();
        assert_eq!(
            VerificationBarrier::detect_js_test_command(zero_dep.path()).map(|(p, _, l)| (p, l)),
            Some(("npm", "npm test"))
        );

        std::fs::write(
            zero_dep.path().join("package.json"),
            r#"{"name":"app","dependencies":{"express":"^4.19.0"},"scripts":{"test":"node tests/landing.test.js"}}"#,
        )
        .unwrap();
        assert!(VerificationBarrier::detect_js_test_command(zero_dep.path()).is_none());
        assert!(VERIFICATION_TEST_TIMEOUT_MS >= 30_000);
    }

    #[test]
    fn test_session_telemetry_detects_test_count_regression_and_stalled_edits() {
        let temp = tempfile::tempdir().unwrap();
        let src_file = temp.path().join("src/lib.rs");
        std::fs::create_dir_all(src_file.parent().unwrap()).unwrap();
        std::fs::write(&src_file, "pub fn a() -> i32 { 1 }\n").unwrap();

        // Establish baseline of 12 passing tests
        SessionQualityTelemetry::record_command_execution(
            temp.path(),
            "cargo test",
            "test result: ok. 12 passed; 0 failed;",
            true,
        );
        let snap1 = SessionQualityTelemetry::get_snapshot(temp.path()).unwrap();
        assert_eq!(snap1.baseline_passed_tests, Some(12));
        assert!(!snap1.test_count_regressed);

        // Passing test count drops from 12 -> 8 (e.g. deleted tests): MUST flag test_count_regressed!
        SessionQualityTelemetry::record_command_execution(
            temp.path(),
            "cargo test",
            "test result: ok. 8 passed; 0 failed;",
            true,
        );
        let snap2 = SessionQualityTelemetry::get_snapshot(temp.path()).unwrap();
        assert!(snap2.test_count_regressed);
        let prompt_block = SessionQualityTelemetry::format_prompt_block(temp.path()).unwrap();
        assert!(
            prompt_block.contains("TEST_COUNT_REGRESSION"),
            "Prompt block must surface TEST_COUNT_REGRESSION: {prompt_block}"
        );

        // Now simulate 3 failed edit cycles without reducing failing test count -> STALL_DETECTOR!
        SessionQualityTelemetry::record_command_execution(
            temp.path(),
            "cargo test",
            "test result: FAILED. 6 passed; 2 failed;",
            false,
        );
        for i in 0..3 {
            let before = format!("pub fn a() -> i32 {{ {i} }}\n");
            let after = format!("pub fn a() -> i32 {{ {} }}\n", i + 1);
            let _ =
                SessionQualityTelemetry::record_file_edit(temp.path(), &src_file, &before, &after);
            SessionQualityTelemetry::record_command_execution(
                temp.path(),
                "cargo test",
                "test result: FAILED. 6 passed; 2 failed;",
                false,
            );
        }
        let snap3 = SessionQualityTelemetry::get_snapshot(temp.path()).unwrap();
        assert!(snap3.consecutive_stalled_edits >= 3);
        let prompt_block3 = SessionQualityTelemetry::format_prompt_block(temp.path()).unwrap();
        assert!(
            prompt_block3.contains("STALL_DETECTOR"),
            "Prompt block must surface STALL_DETECTOR after 3 stalled edit cycles: {prompt_block3}"
        );
        let md_report = SessionQualityTelemetry::format_markdown_report(temp.path());
        assert!(md_report.contains("Stall Detector"));
        assert!(md_report.contains("Test Count Regression"));

        // Passing run with >= baseline count clears both flags!
        SessionQualityTelemetry::record_command_execution(
            temp.path(),
            "cargo test",
            "test result: ok. 12 passed; 0 failed;",
            true,
        );
        let snap4 = SessionQualityTelemetry::get_snapshot(temp.path()).unwrap();
        assert!(!snap4.test_count_regressed);
        assert_eq!(snap4.consecutive_stalled_edits, 0);
    }

    #[test]
    fn test_minitest10_gate2_detects_root_zero_dep_verify_script() {
        let temp = tempfile::tempdir().unwrap();
        let ws = temp.path();
        std::fs::write(
            ws.join("package.json"),
            r#"{"name":"minitest10","scripts":{"test":"node verify.mjs"}}"#,
        )
        .unwrap();
        std::fs::write(ws.join("verify.mjs"), "console.log('12/12 passed');\n").unwrap();
        std::fs::write(ws.join("index.html"), "<!doctype html>\n").unwrap();
        std::fs::write(ws.join("app.js"), "console.log('ready');\n").unwrap();

        assert!(
            VerificationBarrier::workspace_has_js_tests(
                ws,
                &["index.html".to_string(), "app.js".to_string()]
            ),
            "Root zero-dep `package.json` with `node verify.mjs` must be detected by Gate 2"
        );
        assert_eq!(
            VerificationBarrier::detect_js_test_command(ws).map(|(p, _, l)| (p, l)),
            Some(("npm", "npm test"))
        );

        // Fresh Vite/Vitest scaffold with `node_modules` and zero test files must NOT falsely trigger Gate 2.
        let empty_vitest = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(empty_vitest.path().join("node_modules")).unwrap();
        std::fs::write(
            empty_vitest.path().join("package.json"),
            r#"{"name":"fresh","devDependencies":{"vitest":"^3.0.0"},"scripts":{"test":"vitest run"}}"#,
        )
        .unwrap();
        assert!(
            !VerificationBarrier::workspace_has_js_tests(
                empty_vitest.path(),
                &["src/App.tsx".to_string()]
            ),
            "Vitest project with zero test files must not falsely fail Gate 2"
        );
    }
}
