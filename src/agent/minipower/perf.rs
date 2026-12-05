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
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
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
    NoisyEnvironment,
    Regression,
    CommandFailed,
}

impl BenchmarkVerdict {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::NetWin => "NET_WIN",
            Self::NoSpeedup => "NO_SPEEDUP",
            Self::NoisyEnvironment => "NOISY_ENVIRONMENT",
            Self::Regression => "REGRESSION",
            Self::CommandFailed => "COMMAND_FAILED",
        }
    }
}

/// Complete interleaved A/B benchmark proof report (with A/A noise control).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterleavedBenchReport {
    pub verdict: BenchmarkVerdict,
    pub runs_per_side: usize,
    pub baseline_median_ms: f64,
    pub candidate_median_ms: f64,
    pub baseline_min_ms: f64,
    pub candidate_min_ms: f64,
    pub speedup_factor: f64,
    #[serde(default)]
    pub aa_noise_pct: f64,
    pub failure_detail: Option<String>,
}

/// Deterministic frame-by-frame simulation trace parity report (`erkamyaman/rea-games`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceParityReport {
    pub parity_passed: bool,
    pub frames_expected: usize,
    pub frames_actual: usize,
    pub tape_used_expected: Option<usize>,
    pub tape_used_actual: Option<usize>,
    pub first_diff_frame: Option<usize>,
    pub first_diff_path: Option<String>,
    pub diff_summary: String,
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

/// Runs interleaved `A1, B, A2` benchmark trials with built-in A/A noise calibration and
/// enforces a proof-based speedup verdict (`EL4CTEO/fast-anything`).
#[must_use]
pub fn run_interleaved_benchmark(
    workspace_root: &Path,
    baseline_cmd: &str,
    candidate_cmd: &str,
    runs: usize,
) -> InterleavedBenchReport {
    let trials = runs.clamp(1, 10);
    let mut base_a1_times = Vec::with_capacity(trials);
    let mut base_a2_times = Vec::with_capacity(trials);
    let mut cand_times = Vec::with_capacity(trials);

    for run_idx in 0..trials {
        let (first, second, third) = if run_idx % 2 == 0 {
            (baseline_cmd, candidate_cmd, baseline_cmd)
        } else {
            (candidate_cmd, baseline_cmd, baseline_cmd)
        };
        match (
            run_shell_timed(workspace_root, first),
            run_shell_timed(workspace_root, second),
            run_shell_timed(workspace_root, third),
        ) {
            (Ok((t1, c1, _, e1)), Ok((t2, c2, _, e2)), Ok((t3, c3, _, e3))) => {
                if c1 != 0 || c2 != 0 || c3 != 0 {
                    return InterleavedBenchReport {
                        verdict: BenchmarkVerdict::CommandFailed,
                        runs_per_side: run_idx,
                        baseline_median_ms: 0.0,
                        candidate_median_ms: 0.0,
                        baseline_min_ms: 0.0,
                        candidate_min_ms: 0.0,
                        speedup_factor: 0.0,
                        aa_noise_pct: 0.0,
                        failure_detail: Some(format!(
                            "Non-zero exit during trial {}: exits=({c1}, {c2}, {c3}) ({} | {} | {})",
                            run_idx + 1,
                            e1.trim(),
                            e2.trim(),
                            e3.trim()
                        )),
                    };
                }
                if run_idx % 2 == 0 {
                    base_a1_times.push(t1);
                    cand_times.push(t2);
                    base_a2_times.push(t3);
                } else {
                    cand_times.push(t1);
                    base_a1_times.push(t2);
                    base_a2_times.push(t3);
                }
            }
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                return InterleavedBenchReport {
                    verdict: BenchmarkVerdict::CommandFailed,
                    runs_per_side: run_idx,
                    baseline_median_ms: 0.0,
                    candidate_median_ms: 0.0,
                    baseline_min_ms: 0.0,
                    candidate_min_ms: 0.0,
                    speedup_factor: 0.0,
                    aa_noise_pct: 0.0,
                    failure_detail: Some(e),
                };
            }
        }
    }

    let mut all_base_times = Vec::with_capacity(base_a1_times.len() + base_a2_times.len());
    all_base_times.extend_from_slice(&base_a1_times);
    all_base_times.extend_from_slice(&base_a2_times);

    let baseline_min_ms = all_base_times.iter().copied().fold(f64::INFINITY, f64::min);
    let candidate_min_ms = cand_times.iter().copied().fold(f64::INFINITY, f64::min);
    let a1_median_ms = median_f64(&mut base_a1_times);
    let a2_median_ms = median_f64(&mut base_a2_times);
    let baseline_median_ms = median_f64(&mut all_base_times);
    let candidate_median_ms = median_f64(&mut cand_times);
    let speedup_factor = if candidate_median_ms > 0.0001 {
        baseline_median_ms / candidate_median_ms
    } else {
        1.0
    };
    let aa_noise_pct = if baseline_median_ms > 0.0001 {
        ((a1_median_ms - a2_median_ms).abs() / baseline_median_ms) * 100.0
    } else {
        0.0
    };

    let claimed_gain_pct = (speedup_factor - 1.0) * 100.0;
    let verdict = if speedup_factor >= 1.05 {
        if trials >= 2 && aa_noise_pct >= 5.0 && aa_noise_pct > claimed_gain_pct * 0.75 {
            BenchmarkVerdict::NoisyEnvironment
        } else {
            BenchmarkVerdict::NetWin
        }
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
        aa_noise_pct,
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

fn find_first_json_diff(
    expected: &serde_json::Value,
    actual: &serde_json::Value,
    path: &str,
) -> Option<(String, String)> {
    use serde_json::Value;
    if expected == actual {
        return None;
    }
    match (expected, actual) {
        (Value::Object(em), Value::Object(am)) => {
            let mut keys: Vec<&String> = em.keys().chain(am.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let child_path = format!("{path}.{k}");
                match (em.get(k), am.get(k)) {
                    (Some(ev), Some(av)) => {
                        if let Some(diff) = find_first_json_diff(ev, av, &child_path) {
                            return Some(diff);
                        }
                    }
                    (Some(ev), None) => {
                        return Some((
                            child_path,
                            format!("missing field in candidate (expected `{ev}`)"),
                        ));
                    }
                    (None, Some(av)) => {
                        return Some((
                            child_path,
                            format!("unexpected extra field in candidate (`{av}`)"),
                        ));
                    }
                    (None, None) => {}
                }
            }
            None
        }
        (Value::Array(ea), Value::Array(aa)) => {
            let shared = ea.len().min(aa.len());
            for i in 0..shared {
                let child_path = format!("{path}[{i}]");
                if let Some(diff) = find_first_json_diff(&ea[i], &aa[i], &child_path) {
                    return Some(diff);
                }
            }
            if ea.len() != aa.len() {
                return Some((
                    path.to_string(),
                    format!(
                        "array length mismatch: expected {}, actual {}",
                        ea.len(),
                        aa.len()
                    ),
                ));
            }
            None
        }
        _ => Some((
            path.to_string(),
            format!("expected `{expected}`, actual `{actual}`"),
        )),
    }
}

/// Verifies frame-by-frame deterministic trace and RNG tape-cursor parity against a recorded
/// JSON case file (`{ inputs, tape, trace, tapeUsed? }`) per `erkamyaman/rea-games`.
#[must_use]
pub fn verify_trace_parity(
    workspace_root: &Path,
    case_path: &str,
    candidate_cmd: &str,
) -> TraceParityReport {
    let clean_rel = case_path.trim().trim_start_matches("./").replace('\\', "/");
    if clean_rel.is_empty() || clean_rel.contains("..") || Path::new(&clean_rel).is_absolute() {
        return TraceParityReport {
            parity_passed: false,
            frames_expected: 0,
            frames_actual: 0,
            tape_used_expected: None,
            tape_used_actual: None,
            first_diff_frame: None,
            first_diff_path: None,
            diff_summary: "Case path must be a safe workspace-relative path.".to_string(),
        };
    }

    let full_case = workspace_root.join(&clean_rel);
    let raw_case = match fs::read_to_string(&full_case) {
        Ok(s) => s,
        Err(e) => {
            return TraceParityReport {
                parity_passed: false,
                frames_expected: 0,
                frames_actual: 0,
                tape_used_expected: None,
                tape_used_actual: None,
                first_diff_frame: None,
                first_diff_path: None,
                diff_summary: format!("Failed to read case `{clean_rel}`: {e}"),
            };
        }
    };

    let expected_json: serde_json::Value = match serde_json::from_str(&raw_case) {
        Ok(v) => v,
        Err(e) => {
            return TraceParityReport {
                parity_passed: false,
                frames_expected: 0,
                frames_actual: 0,
                tape_used_expected: None,
                tape_used_actual: None,
                first_diff_frame: None,
                first_diff_path: None,
                diff_summary: format!("Invalid JSON in case `{clean_rel}`: {e}"),
            };
        }
    };

    let Some(expected_trace) = expected_json.get("trace").and_then(|v| v.as_array()) else {
        return TraceParityReport {
            parity_passed: false,
            frames_expected: 0,
            frames_actual: 0,
            tape_used_expected: None,
            tape_used_actual: None,
            first_diff_frame: None,
            first_diff_path: None,
            diff_summary: "Case JSON must include a `trace` array of expected frame objects."
                .to_string(),
        };
    };

    let tape_used_expected = expected_json
        .get("tapeUsed")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .or_else(|| {
            expected_json
                .get("tape")
                .and_then(|v| v.as_array())
                .map(Vec::len)
        });

    let mut child = match Command::new("sh")
        .arg("-c")
        .arg(candidate_cmd)
        .current_dir(workspace_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            return TraceParityReport {
                parity_passed: false,
                frames_expected: expected_trace.len(),
                frames_actual: 0,
                tape_used_expected,
                tape_used_actual: None,
                first_diff_frame: None,
                first_diff_path: None,
                diff_summary: format!("Failed to spawn candidate command: {e}"),
            };
        }
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(raw_case.as_bytes());
    }
    let output = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => {
            return TraceParityReport {
                parity_passed: false,
                frames_expected: expected_trace.len(),
                frames_actual: 0,
                tape_used_expected,
                tape_used_actual: None,
                first_diff_frame: None,
                first_diff_path: None,
                diff_summary: format!("Candidate runner failed: {e}"),
            };
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return TraceParityReport {
            parity_passed: false,
            frames_expected: expected_trace.len(),
            frames_actual: 0,
            tape_used_expected,
            tape_used_actual: None,
            first_diff_frame: None,
            first_diff_path: None,
            diff_summary: format!(
                "Candidate exited with code {}: {}",
                output.status.code().unwrap_or(-1),
                stderr.trim()
            ),
        };
    }

    let stdout_str = String::from_utf8_lossy(&output.stdout);
    let actual_json: serde_json::Value = match serde_json::from_str(stdout_str.trim()) {
        Ok(v) => v,
        Err(e) => {
            return TraceParityReport {
                parity_passed: false,
                frames_expected: expected_trace.len(),
                frames_actual: 0,
                tape_used_expected,
                tape_used_actual: None,
                first_diff_frame: None,
                first_diff_path: None,
                diff_summary: format!("Candidate stdout is not valid JSON: {e}"),
            };
        }
    };

    let Some(actual_trace) = actual_json.get("trace").and_then(|v| v.as_array()) else {
        return TraceParityReport {
            parity_passed: false,
            frames_expected: expected_trace.len(),
            frames_actual: 0,
            tape_used_expected,
            tape_used_actual: None,
            first_diff_frame: None,
            first_diff_path: None,
            diff_summary: "Candidate JSON output must contain a `trace` array.".to_string(),
        };
    };

    let tape_used_actual = actual_json
        .get("tapeUsed")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize);

    let shared_frames = expected_trace.len().min(actual_trace.len());
    for frame_idx in 0..shared_frames {
        let prefix = format!("frame[{frame_idx}]");
        if let Some((diff_path, detail)) = find_first_json_diff(
            &expected_trace[frame_idx],
            &actual_trace[frame_idx],
            &prefix,
        ) {
            return TraceParityReport {
                parity_passed: false,
                frames_expected: expected_trace.len(),
                frames_actual: actual_trace.len(),
                tape_used_expected,
                tape_used_actual,
                first_diff_frame: Some(frame_idx),
                first_diff_path: Some(diff_path.clone()),
                diff_summary: format!("First divergence at `{diff_path}`: {detail}"),
            };
        }
    }

    if expected_trace.len() != actual_trace.len() {
        return TraceParityReport {
            parity_passed: false,
            frames_expected: expected_trace.len(),
            frames_actual: actual_trace.len(),
            tape_used_expected,
            tape_used_actual,
            first_diff_frame: Some(shared_frames),
            first_diff_path: Some(format!("frame[{shared_frames}]")),
            diff_summary: format!(
                "Trace frame count mismatch: expected {}, actual {}.",
                expected_trace.len(),
                actual_trace.len()
            ),
        };
    }

    if let (Some(exp_tape), Some(act_tape)) = (tape_used_expected, tape_used_actual) {
        if exp_tape != act_tape {
            return TraceParityReport {
                parity_passed: false,
                frames_expected: expected_trace.len(),
                frames_actual: actual_trace.len(),
                tape_used_expected,
                tape_used_actual,
                first_diff_frame: None,
                first_diff_path: Some("tapeUsed".to_string()),
                diff_summary: format!(
                    "RNG tape cursor mismatch (`tapeUsed`): expected {exp_tape}, actual {act_tape} (call-order divergence)."
                ),
            };
        }
    }

    TraceParityReport {
        parity_passed: true,
        frames_expected: expected_trace.len(),
        frames_actual: actual_trace.len(),
        tape_used_expected,
        tape_used_actual,
        first_diff_frame: None,
        first_diff_path: None,
        diff_summary: format!(
            "Exact trace parity across all {} frames{}.",
            expected_trace.len(),
            tape_used_actual
                .map(|n| format!(" (tapeUsed={n})"))
                .unwrap_or_default()
        ),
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
        assert!(bench.aa_noise_pct >= 0.0);
    }

    #[test]
    fn test_verify_trace_parity_detects_exact_match_field_diff_and_tape_mismatch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let case_json = serde_json::json!({
            "inputs": [{"frame": 0, "jump": true}, {"frame": 1, "jump": false}],
            "tape": [0.25, 0.75],
            "tapeUsed": 2,
            "trace": [
                {"frame": 0, "player": {"x": 10, "y": 20}, "score": 0},
                {"frame": 1, "player": {"x": 14, "y": 18}, "score": 5}
            ]
        });
        fs::write(
            dir.path().join("case_jump.json"),
            serde_json::to_string_pretty(&case_json).expect("json"),
        )
        .expect("write case");

        // 1. Exact echo of stdin case JSON passes frame-by-frame & tapeUsed parity
        let pass = verify_trace_parity(dir.path(), "case_jump.json", "cat");
        assert!(pass.parity_passed, "expected pass: {:?}", pass);
        assert_eq!(pass.frames_expected, 2);
        assert_eq!(pass.frames_actual, 2);
        assert_eq!(pass.tape_used_actual, Some(2));
        assert!(pass.first_diff_frame.is_none());

        // 2. Divergent frame field reports exact frame index and JSON path
        let bad_frame = verify_trace_parity(
            dir.path(),
            "case_jump.json",
            r#"printf '{"tapeUsed":2,"trace":[{"frame":0,"player":{"x":10,"y":20},"score":0},{"frame":1,"player":{"x":99,"y":18},"score":5}]}'"#,
        );
        assert!(!bad_frame.parity_passed);
        assert_eq!(bad_frame.first_diff_frame, Some(1));
        assert_eq!(
            bad_frame.first_diff_path.as_deref(),
            Some("frame[1].player.x")
        );

        // 3. Divergent RNG tapeUsed reports call-order mismatch even when frames match
        let bad_tape = verify_trace_parity(
            dir.path(),
            "case_jump.json",
            r#"printf '{"tapeUsed":3,"trace":[{"frame":0,"player":{"x":10,"y":20},"score":0},{"frame":1,"player":{"x":14,"y":18},"score":5}]}'"#,
        );
        assert!(!bad_tape.parity_passed);
        assert_eq!(bad_tape.first_diff_path.as_deref(), Some("tapeUsed"));
    }
}
