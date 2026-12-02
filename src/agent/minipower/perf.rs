//! Native Performance Hotspot & Portability Scanner, Interleaved A/B Benchmark Harness,
//! and Output Parity Verifier (`EL4CTEO/fast-anything` core superpower).
//!
//! Zero regex, zero panics, proof-not-vibes engineering:
//! - `scan_hotspots`: multi-language static loop-depth, inner-loop allocation/serialization,
//!   and Rust-portability scoring (identifying pure data-in/data-out hot functions).
//! - `run_interleaved_benchmark`: interleaved `A, B, A, B` timing runs (`1..=10`) returning
//!   exact medians, speedup ratio, and `NET_WIN` / `NO_SPEEDUP` / `REGRESSION` verdict.
//! - `verify_command_parity`: executes baseline and candidate commands and checks exit-code +
//!   output equivalence (exact or float-tolerance numeric parity).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

/// Ranked performance hotspot candidate discovered during static scanning.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotspotCandidate {
    pub path: String,
    pub line: usize,
    pub language: String,
    pub function_hint: String,
    pub hotspot_score: u8,
    pub portability_score: u8,
    pub max_loop_depth: usize,
    pub signals: Vec<String>,
    pub recommendation: String,
}

/// Complete static hotspot scan report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotspotScanReport {
    pub files_scanned: usize,
    pub candidates: Vec<HotspotCandidate>,
}

/// Proof verdict emitted by interleaved A/B benchmarking ("Proof, Not Vibes").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchmarkVerdict {
    NetWin,
    NoSpeedup,
    Regression,
    CommandFailed,
}

impl BenchmarkVerdict {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::NetWin => "NET_WIN",
            Self::NoSpeedup => "NO_SPEEDUP",
            Self::Regression => "REGRESSION",
            Self::CommandFailed => "COMMAND_FAILED",
        }
    }
}

/// Complete interleaved A/B benchmark proof report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterleavedBenchReport {
    pub verdict: BenchmarkVerdict,
    pub runs_per_side: usize,
    pub baseline_median_ms: f64,
    pub candidate_median_ms: f64,
    pub baseline_min_ms: f64,
    pub candidate_min_ms: f64,
    pub speedup_factor: f64,
    pub failure_detail: Option<String>,
}

/// Output parity verification result between baseline and candidate implementations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParityVerifyReport {
    pub parity_passed: bool,
    pub baseline_exit: i32,
    pub candidate_exit: i32,
    pub exact_stdout_match: bool,
    pub numeric_tolerance_match: bool,
    pub diff_summary: String,
}

fn lang_for_ext(ext: &str) -> Option<&'static str> {
    match ext {
        "py" => Some("python"),
        "ts" | "tsx" | "js" | "mjs" | "cjs" => Some("js-ts"),
        "rb" => Some("ruby"),
        "php" => Some("php"),
        "go" => Some("go"),
        "java" => Some("java"),
        "cs" => Some("csharp"),
        "rs" => Some("rust"),
        _ => None,
    }
}

fn extract_function_name(trimmed: &str) -> Option<String> {
    let prefixes = [
        "pub async fn ",
        "pub fn ",
        "async fn ",
        "fn ",
        "async def ",
        "def ",
        "export async function ",
        "export function ",
        "async function ",
        "function ",
        "func ",
    ];
    for p in prefixes {
        if let Some(rest) = trimmed.strip_prefix(p) {
            let ident: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !ident.is_empty() {
                return Some(ident);
            }
        }
    }
    None
}

fn is_loop_header(lower_trimmed: &str) -> bool {
    lower_trimmed.starts_with("for ")
        || lower_trimmed.starts_with("for(")
        || lower_trimmed.starts_with("while ")
        || lower_trimmed.starts_with("while(")
        || lower_trimmed.starts_with("loop ")
        || lower_trimmed == "loop {"
        || lower_trimmed.contains(".foreach(")
        || lower_trimmed.contains(".iterrows(")
}

const IO_BOUNDARY_CUES: &[&str] = &[
    "fetch(",
    "reqwest::",
    "http.",
    "requests.",
    "fs::",
    "open(",
    "readfilesync",
    "writefilesync",
    "sqlx",
    "cursor.execute",
    "prisma.",
    "tokio::net",
];

/// Scans workspace source files for algorithmic/runtime hotspots and Rust-portability candidates.
#[must_use]
pub fn scan_hotspots(workspace_root: &Path, limit: usize) -> HotspotScanReport {
    let mut files_scanned = 0usize;
    let mut candidates = Vec::new();
    let max_results = limit.clamp(1, 30);

    let walker = ignore::WalkBuilder::new(workspace_root)
        .hidden(true)
        .git_ignore(true)
        .max_depth(Some(8))
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let full = entry.path();
        let rel = full
            .strip_prefix(workspace_root)
            .unwrap_or(full)
            .to_string_lossy()
            .replace('\\', "/");
        if rel.contains("node_modules/")
            || rel.contains("target/")
            || rel.contains("dist/")
            || rel.contains("test")
            || rel.contains("spec")
        {
            continue;
        }
        let ext = full
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let Some(lang) = lang_for_ext(&ext) else {
            continue;
        };
        let Ok(content) = fs::read_to_string(full) else {
            continue;
        };
        files_scanned += 1;

        let is_indent_lang = lang == "python";
        let mut current_fn = String::from("<module>");
        let mut current_fn_line = 1usize;
        let mut loop_stack: Vec<usize> = Vec::new();
        let mut brace_depth = 0usize;
        let mut max_loop_depth = 0usize;
        let mut peak_line = 1usize;
        let mut signals: Vec<String> = Vec::new();
        let mut io_hits = 0usize;

        for (idx, raw_line) in content.lines().enumerate() {
            let line_no = idx + 1;
            let indent = raw_line.len() - raw_line.trim_start().len();
            let trimmed = raw_line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("//")
                || trimmed.starts_with('#')
                || trimmed.starts_with("/*")
            {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();

            if let Some(fn_name) = extract_function_name(trimmed) {
                current_fn = fn_name;
                current_fn_line = line_no;
            }

            if is_indent_lang {
                while loop_stack.last().is_some_and(|&ind| indent <= ind) {
                    loop_stack.pop();
                }
            } else {
                let closes = trimmed.bytes().filter(|&b| b == b'}').count();
                brace_depth = brace_depth.saturating_sub(closes);
                while loop_stack.last().is_some_and(|&bd| brace_depth < bd) {
                    loop_stack.pop();
                }
            }

            if is_loop_header(&lower) {
                if is_indent_lang {
                    loop_stack.push(indent);
                } else {
                    let opens = trimmed.bytes().filter(|&b| b == b'{').count();
                    brace_depth += opens;
                    loop_stack.push(brace_depth.max(1));
                }
                if loop_stack.len() > max_loop_depth {
                    max_loop_depth = loop_stack.len();
                    peak_line = line_no;
                }
            } else if !is_indent_lang {
                let opens = trimmed.bytes().filter(|&b| b == b'{').count();
                brace_depth += opens;
            }

            if !loop_stack.is_empty() {
                if lower.contains(".iterrows(") && !signals.iter().any(|s| s.contains("iterrows")) {
                    signals.push(format!("L{line_no}: pandas `.iterrows()` row-by-row loop"));
                }
                if (lower.contains("re.compile(")
                    || lower.contains("regex::new(")
                    || lower.contains("new regexp("))
                    && !signals.iter().any(|s| s.contains("regex compile"))
                {
                    signals.push(format!("L{line_no}: regex compiled inside loop"));
                }
                if (lower.contains("json.loads(")
                    || lower.contains("json.parse(")
                    || lower.contains("serde_json::from_str"))
                    && !signals.iter().any(|s| s.contains("JSON parse"))
                {
                    signals.push(format!("L{line_no}: JSON parse inside loop"));
                }
                if (lower.contains(".sort(") || lower.contains(".sort_by("))
                    && !signals.iter().any(|s| s.contains("sort inside loop"))
                {
                    signals.push(format!("L{line_no}: sort inside loop"));
                }
                if IO_BOUNDARY_CUES.iter().any(|c| lower.contains(*c)) {
                    io_hits += 1;
                    if io_hits == 1 {
                        signals.push(format!("L{line_no}: I/O call inside loop"));
                    }
                }
            }
        }

        if max_loop_depth >= 2 || !signals.is_empty() {
            if max_loop_depth >= 2 {
                signals.insert(
                    0,
                    format!("L{peak_line}: nested loop depth {max_loop_depth} (O(N^{max_loop_depth}) risk)"),
                );
            }
            let hotspot_score = ((max_loop_depth as u8).saturating_mul(22)
                + (signals.len() as u8).saturating_mul(14))
            .min(100);
            let is_interpreted = matches!(lang, "python" | "js-ts" | "ruby" | "php");
            let base_portability: u8 = if is_interpreted { 85 } else { 50 };
            let portability_score = base_portability
                .saturating_sub((io_hits as u8).saturating_mul(25))
                .clamp(10, 98);

            let recommendation = if is_interpreted && portability_score >= 70 {
                "Pure CPU-bound hotspot in interpreted runtime: strong candidate for algorithmic refactor or isolated Rust/native micro-port verified via `power_perf(action=\"verify_parity\"|\"bench\")`.".to_string()
            } else if io_hits > 0 {
                "I/O inside loop: batch queries/requests or pipeline concurrently before considering CPU micro-ports.".to_string()
            } else {
                "Reduce nested loop complexity via hash/index lookup, pre-allocated buffers, or hoist invariant work out of inner loops.".to_string()
            };

            candidates.push(HotspotCandidate {
                path: rel,
                line: current_fn_line.max(peak_line),
                language: lang.to_string(),
                function_hint: current_fn,
                hotspot_score,
                portability_score,
                max_loop_depth,
                signals,
                recommendation,
            });
        }
    }

    candidates.sort_by(|a, b| {
        b.hotspot_score
            .cmp(&a.hotspot_score)
            .then_with(|| b.portability_score.cmp(&a.portability_score))
            .then_with(|| a.path.cmp(&b.path))
    });
    candidates.truncate(max_results);

    HotspotScanReport {
        files_scanned,
        candidates,
    }
}

fn median_f64(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2.0
    }
}

fn run_shell_timed(
    workspace_root: &Path,
    cmd: &str,
) -> std::result::Result<(f64, i32, String, String), String> {
    let start = Instant::now();
    let out = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .current_dir(workspace_root)
        .output()
        .map_err(|e| format!("Failed to spawn `{cmd}`: {e}"))?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    Ok((elapsed_ms, code, stdout, stderr))
}

/// Runs interleaved `A, B, A, B` benchmark trials and enforces a proof-based speedup verdict.
#[must_use]
pub fn run_interleaved_benchmark(
    workspace_root: &Path,
    baseline_cmd: &str,
    candidate_cmd: &str,
    runs: usize,
) -> InterleavedBenchReport {
    let trials = runs.clamp(1, 10);
    let mut base_times = Vec::with_capacity(trials);
    let mut cand_times = Vec::with_capacity(trials);

    for run_idx in 0..trials {
        let (a_first, b_first) = if run_idx % 2 == 0 {
            (baseline_cmd, candidate_cmd)
        } else {
            (candidate_cmd, baseline_cmd)
        };
        match (
            run_shell_timed(workspace_root, a_first),
            run_shell_timed(workspace_root, b_first),
        ) {
            (Ok((ta, ca, _, ea)), Ok((tb, cb, _, eb))) => {
                if ca != 0 || cb != 0 {
                    return InterleavedBenchReport {
                        verdict: BenchmarkVerdict::CommandFailed,
                        runs_per_side: run_idx,
                        baseline_median_ms: 0.0,
                        candidate_median_ms: 0.0,
                        baseline_min_ms: 0.0,
                        candidate_min_ms: 0.0,
                        speedup_factor: 0.0,
                        failure_detail: Some(format!(
                            "Non-zero exit during trial {}: first exit={ca} ({}), second exit={cb} ({})",
                            run_idx + 1,
                            ea.trim(),
                            eb.trim()
                        )),
                    };
                }
                if run_idx % 2 == 0 {
                    base_times.push(ta);
                    cand_times.push(tb);
                } else {
                    cand_times.push(ta);
                    base_times.push(tb);
                }
            }
            (Err(e), _) | (_, Err(e)) => {
                return InterleavedBenchReport {
                    verdict: BenchmarkVerdict::CommandFailed,
                    runs_per_side: run_idx,
                    baseline_median_ms: 0.0,
                    candidate_median_ms: 0.0,
                    baseline_min_ms: 0.0,
                    candidate_min_ms: 0.0,
                    speedup_factor: 0.0,
                    failure_detail: Some(e),
                };
            }
        }
    }

    let baseline_min_ms = base_times.iter().copied().fold(f64::INFINITY, f64::min);
    let candidate_min_ms = cand_times.iter().copied().fold(f64::INFINITY, f64::min);
    let baseline_median_ms = median_f64(&mut base_times);
    let candidate_median_ms = median_f64(&mut cand_times);
    let speedup_factor = if candidate_median_ms > 0.0001 {
        baseline_median_ms / candidate_median_ms
    } else {
        1.0
    };

    let verdict = if speedup_factor >= 1.05 {
        BenchmarkVerdict::NetWin
    } else if speedup_factor >= 0.95 {
        BenchmarkVerdict::NoSpeedup
    } else {
        BenchmarkVerdict::Regression
    };

    InterleavedBenchReport {
        verdict,
        runs_per_side: trials,
        baseline_median_ms,
        candidate_median_ms,
        baseline_min_ms,
        candidate_min_ms,
        speedup_factor,
        failure_detail: None,
    }
}

/// Verifies behavioral parity (exit code + exact or float-tolerant stdout) between baseline and candidate.
#[must_use]
pub fn verify_command_parity(
    workspace_root: &Path,
    baseline_cmd: &str,
    candidate_cmd: &str,
    float_tol: f64,
) -> ParityVerifyReport {
    let base = match run_shell_timed(workspace_root, baseline_cmd) {
        Ok(v) => v,
        Err(e) => {
            return ParityVerifyReport {
                parity_passed: false,
                baseline_exit: -1,
                candidate_exit: -1,
                exact_stdout_match: false,
                numeric_tolerance_match: false,
                diff_summary: e,
            };
        }
    };
    let cand = match run_shell_timed(workspace_root, candidate_cmd) {
        Ok(v) => v,
        Err(e) => {
            return ParityVerifyReport {
                parity_passed: false,
                baseline_exit: base.1,
                candidate_exit: -1,
                exact_stdout_match: false,
                numeric_tolerance_match: false,
                diff_summary: e,
            };
        }
    };

    let same_exit = base.1 == cand.1;
    let exact_stdout = base.2.trim() == cand.2.trim();
    let numeric_match = if exact_stdout {
        true
    } else {
        let bt: Vec<&str> = base.2.split_whitespace().collect();
        let ct: Vec<&str> = cand.2.split_whitespace().collect();
        bt.len() == ct.len()
            && bt.iter().zip(ct.iter()).all(|(a, b)| {
                if a == b {
                    true
                } else if let (Ok(fa), Ok(fb)) = (a.parse::<f64>(), b.parse::<f64>()) {
                    (fa - fb).abs() <= float_tol
                } else {
                    false
                }
            })
    };

    let parity_passed = same_exit && (exact_stdout || numeric_match);
    let diff_summary = if parity_passed {
        format!(
            "Behavioral parity verified (exit={}, {} bytes stdout).",
            base.1,
            base.2.len()
        )
    } else if !same_exit {
        format!(
            "Exit code mismatch: baseline={}, candidate={}.",
            base.1, cand.1
        )
    } else {
        let b_preview: String = base.2.trim().chars().take(120).collect();
        let c_preview: String = cand.2.trim().chars().take(120).collect();
        format!("Stdout mismatch:\n  baseline : `{b_preview}`\n  candidate: `{c_preview}`")
    };

    ParityVerifyReport {
        parity_passed,
        baseline_exit: base.1,
        candidate_exit: cand.1,
        exact_stdout_match: exact_stdout,
        numeric_tolerance_match: numeric_match,
        diff_summary,
    }
}

/// Formats hotspot scan results as markdown.
#[must_use]
pub fn format_hotspot_scan_markdown(report: &HotspotScanReport) -> String {
    let mut out = format!(
        "### ⚡ Performance Hotspot & Portability Scan (`EL4CTEO/fast-anything`)\n\
         - **Source Files Scanned:** {} | **Ranked Hotspots:** {}\n",
        report.files_scanned,
        report.candidates.len()
    );
    if report.candidates.is_empty() {
        out.push_str(
            "\n✔ No nested-loop or inner-loop allocation/serialization hotspots detected.\n",
        );
        return out;
    }
    for (idx, c) in report.candidates.iter().enumerate() {
        out.push_str(&format!(
            "\n{}. **`{}:{}`** (`{}` / `{}`) — Hotspot `{}/100` | Portability `{}/100` | Loop Depth `{}`\n\
             \x20  - **Signals:** {}\n\
             \x20  - **Recommendation:** {}\n",
            idx + 1,
            c.path,
            c.line,
            c.function_hint,
            c.language,
            c.hotspot_score,
            c.portability_score,
            c.max_loop_depth,
            c.signals.join("; "),
            c.recommendation
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hotspot_scan_ranks_python_nested_loop_and_parity_verifies() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            dir.path().join("compute.py"),
            "import re\ndef heavy_match(rows, items):\n    for r in rows:\n        for item in items:\n            re.compile('abc')\n            pass\n",
        )
        .expect("write py");

        let report = scan_hotspots(dir.path(), 10);
        assert_eq!(report.files_scanned, 1);
        assert_eq!(report.candidates.len(), 1);
        assert_eq!(report.candidates[0].function_hint, "heavy_match");
        assert_eq!(report.candidates[0].max_loop_depth, 2);
        assert!(report.candidates[0].portability_score >= 80);

        let parity =
            verify_command_parity(dir.path(), "printf '3.14159'", "printf '3.14160'", 1e-4);
        assert!(parity.parity_passed);
        assert!(parity.numeric_tolerance_match);

        let bench = run_interleaved_benchmark(dir.path(), "true", "true", 2);
        assert_ne!(bench.verdict, BenchmarkVerdict::CommandFailed);
        assert_eq!(bench.runs_per_side, 2);
    }
}
