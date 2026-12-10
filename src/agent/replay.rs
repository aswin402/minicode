//! Deterministic Replay & `pass@k` / `pass^k` Evaluation Harness.
//!
//! Provides zero-regex, typed benchmark capsules ([`EvalCapsule`]) and secret-redacted
//! session tapes ([`SessionTape`]) that execute full [`AgentLoop`] turns inside isolated
//! per-trial sandboxes, grade deterministic structural [`EvalAssertion`]s, compute exact
//! unbiased `pass@k` (capability) and `pass^k` (consistency) scores, and track historical
//! regressions in an append-only NDJSON journal (`.minicode/evals/journal.jsonl`).

use crate::agent::mock_provider::MockProvider;
use crate::agent::provider::Provider;
use crate::agent::types::{AgentEvent, ToolCall};
use crate::agent::AgentLoop;
use crate::config::Config;
use crate::error::{Result, ToolError};
use crate::security::sanitize_text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Instant;
use tokio::sync::mpsc;

pub use crate::vault::evaluator::lift::{compute_pass_at_k, compute_pass_pow_k};

const EVALS_DIR_REL: &str = ".minicode/evals";
const EVAL_CAPSULES_DIR_REL: &str = ".minicode/evals/capsules";
const EVAL_JOURNAL_FILE_NAME: &str = "journal.jsonl";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecordedToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    pub output: String,
    pub success: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TapeTurn {
    pub turn_id: usize,
    pub user_prompt: String,
    pub assistant_response: String,
    pub tool_calls: Vec<RecordedToolCall>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionTape {
    pub name: String,
    pub model: String,
    pub created_at: String,
    pub turns: Vec<TapeTurn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReplayReport {
    pub tape_name: String,
    pub total_turns: usize,
    pub passed_turns: usize,
    pub matched_tool_calls: usize,
    #[serde(default)]
    pub observed_tools: Vec<String>,
    #[serde(default)]
    pub failed_tool_calls: usize,
    #[serde(default)]
    pub total_tokens_used: usize,
    pub discrepancies: Vec<String>,
    pub passed: bool,
}

/// Typed, deterministic post-trial assertion evaluated without regexes or LLM judges.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EvalAssertion {
    /// All turns in the tape must finish without harness errors or tool-count mismatches.
    AllTurnsPassed,
    /// Observed tool call names must exactly match the ordered sequence recorded in the tape.
    ToolSequenceMatches,
    /// A specific tool name must be invoked at least once during the trial.
    ToolUsed { name: String },
    /// Every executed tool call during the trial must return `success = true`.
    NoToolFailures,
    /// Workspace-relative file must exist after the trial completes.
    FileExists { path: String },
    /// Workspace-relative file must exist and contain the exact substring `needle`.
    FileContains { path: String, needle: String },
    /// Workspace-relative file must exist and NOT contain the substring `needle`.
    FileExcludes { path: String, needle: String },
    /// Total tokens consumed across the trial must be at most `limit`.
    MaxTokens { limit: usize },
}

/// Declarative, replay-safe benchmark capsule bundling fixture files, a session tape,
/// and deterministic structural assertions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EvalCapsule {
    pub id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub setup_files: BTreeMap<String, String>,
    pub tape: SessionTape,
    #[serde(default)]
    pub assertions: Vec<EvalAssertion>,
}

/// Outcome of one isolated trial execution for an [`EvalCapsule`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrialOutcome {
    pub trial_index: usize,
    pub passed: bool,
    pub failed_assertions: Vec<String>,
    pub discrepancies: Vec<String>,
    pub tokens_used: usize,
    pub duration_ms: u64,
    pub observed_tools: Vec<String>,
    pub failed_tool_calls: usize,
}

/// Aggregated multi-trial `pass@1`, `pass@k` (capability), and `pass^k` (consistency)
/// grading result for a single [`EvalCapsule`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CapsuleEvalResult {
    pub capsule_id: String,
    pub capsule_digest: String,
    pub n_trials: usize,
    pub k: usize,
    pub passed_trials: usize,
    pub pass_at_1: f64,
    pub pass_at_k: f64,
    pub pass_pow_k: f64,
    pub avg_tokens: usize,
    pub avg_duration_ms: u64,
    pub trials: Vec<TrialOutcome>,
}

impl CapsuleEvalResult {
    /// Returns `true` when at least one trial passed (`pass@k > 0`) yet trials were inconsistent
    /// (`pass^k < pass@k`), highlighting flaky policy or tool-orchestration behavior.
    #[must_use]
    pub fn is_flaky(&self) -> bool {
        self.pass_at_k > 0.0 && (self.pass_at_k - self.pass_pow_k) > 1e-6
    }
}

/// Compact NDJSON line persisted in `.minicode/evals/journal.jsonl` for trend tracking.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EvalJournalEntry {
    pub timestamp: String,
    pub capsule_id: String,
    pub capsule_digest: String,
    pub n_trials: usize,
    pub k: usize,
    pub passed_trials: usize,
    pub pass_at_1: f64,
    pub pass_at_k: f64,
    pub pass_pow_k: f64,
    pub avg_tokens: usize,
    pub avg_duration_ms: u64,
}

/// Detected regression compared against the most recent matching journal baseline.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EvalRegression {
    pub capsule_id: String,
    pub metric: String,
    pub baseline: f64,
    pub current: f64,
    pub delta: f64,
}

/// Complete suite report over one or more [`EvalCapsule`] evaluations.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EvalSuiteReport {
    pub timestamp: String,
    pub capsules_evaluated: usize,
    pub mean_pass_at_1: f64,
    pub mean_pass_at_k: f64,
    pub mean_pass_pow_k: f64,
    pub total_tokens: usize,
    pub results: Vec<CapsuleEvalResult>,
}

/// Tool-surface exposure profile compared in a [`ToolSurfaceAblationReport`].
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolSurfaceProfile {
    /// Default consolidated dynamic surface (10 core + ranked primary tools, capped at 25).
    CompactDynamic,
    /// Full catalog baseline (all registered tools exposed upfront).
    FullCatalog,
    /// Strict minimal core surface (10 core tools only).
    CoreOnly,
}

impl ToolSurfaceProfile {
    #[must_use]
    pub const fn filter_mode(self) -> crate::config::ToolFilterMode {
        match self {
            Self::CompactDynamic => crate::config::ToolFilterMode::Dynamic,
            Self::FullCatalog => crate::config::ToolFilterMode::Full,
            Self::CoreOnly => crate::config::ToolFilterMode::CoreOnly,
        }
    }
}

/// Empirical tool-surface footprint + `pass@k` / `pass^k` metrics measured inside `AgentLoop`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SurfaceProfileMetrics {
    pub profile: ToolSurfaceProfile,
    pub mean_active_tools: f64,
    pub max_active_tools: usize,
    pub mean_schema_bytes: usize,
    pub mean_schema_tokens_est: usize,
    pub turn1_direct_recall: f64,
    pub mean_pass_at_1: f64,
    pub mean_pass_at_k: f64,
    pub mean_pass_pow_k: f64,
    pub total_tokens: usize,
}

/// Side-by-side empirical ablation comparing `CompactDynamic` (~18–25 tools) vs `FullCatalog`
/// (219+ tools) and `CoreOnly` (10 tools) across identical [`EvalCapsule`] suites.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolSurfaceAblationReport {
    pub timestamp: String,
    pub capsules_evaluated: usize,
    pub trials_per_capsule: usize,
    pub k: usize,
    pub compact_dynamic: SurfaceProfileMetrics,
    pub full_catalog: SurfaceProfileMetrics,
    pub core_only: SurfaceProfileMetrics,
    pub active_tool_reduction_pct: f64,
    pub schema_token_savings_pct: f64,
    pub pass_at_k_delta_vs_full: f64,
    pub pass_pow_k_delta_vs_full: f64,
    pub verdict: String,
}

/// Lightweight summary of workspace eval capsules and historical journal metrics for diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceEvalSummary {
    pub capsule_count: usize,
    pub journal_entries: usize,
    pub latest_mean_pass_at_k: Option<f64>,
    pub latest_mean_pass_pow_k: Option<f64>,
}

impl SessionTape {
    pub fn new(name: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            model: model.into(),
            created_at: chrono::Utc::now().to_rfc3339(),
            turns: Vec::new(),
        }
    }

    /// Appends a recorded conversational turn to the tape.
    pub fn add_turn(
        &mut self,
        turn_id: usize,
        user_prompt: String,
        assistant_response: String,
        tool_calls: Vec<RecordedToolCall>,
    ) {
        self.turns.push(TapeTurn {
            turn_id,
            user_prompt,
            assistant_response,
            tool_calls,
        });
    }

    /// Reconstructs a replay-safe, secret-redacted [`SessionTape`] from a live stream of
    /// persisted or in-memory [`AgentEvent`]s.
    #[must_use]
    pub fn from_agent_events(
        name: impl Into<String>,
        fallback_model: impl Into<String>,
        events: &[AgentEvent],
    ) -> Self {
        let mut model = fallback_model.into();
        let mut turn_order: Vec<usize> = Vec::new();
        let mut turns_by_id: HashMap<usize, TapeTurn> = HashMap::new();

        for event in events {
            match event {
                AgentEvent::TurnStart {
                    model: turn_model, ..
                } => {
                    if !turn_model.trim().is_empty() {
                        model = turn_model.clone();
                    }
                }
                AgentEvent::UserPrompt {
                    turn_id, prompt, ..
                } => {
                    let entry = turns_by_id.entry(*turn_id).or_insert_with(|| {
                        turn_order.push(*turn_id);
                        TapeTurn {
                            turn_id: *turn_id,
                            user_prompt: String::new(),
                            assistant_response: String::new(),
                            tool_calls: Vec::new(),
                        }
                    });
                    entry.user_prompt = sanitize_text(prompt);
                }
                AgentEvent::StreamDelta { turn_id, delta } => {
                    let entry = turns_by_id.entry(*turn_id).or_insert_with(|| {
                        turn_order.push(*turn_id);
                        TapeTurn {
                            turn_id: *turn_id,
                            user_prompt: String::new(),
                            assistant_response: String::new(),
                            tool_calls: Vec::new(),
                        }
                    });
                    entry.assistant_response.push_str(delta);
                }
                AgentEvent::ToolCall {
                    turn_id,
                    tool_id,
                    tool,
                    args,
                } => {
                    let entry = turns_by_id.entry(*turn_id).or_insert_with(|| {
                        turn_order.push(*turn_id);
                        TapeTurn {
                            turn_id: *turn_id,
                            user_prompt: String::new(),
                            assistant_response: String::new(),
                            tool_calls: Vec::new(),
                        }
                    });
                    entry.tool_calls.push(RecordedToolCall {
                        id: tool_id.clone(),
                        name: tool.clone(),
                        arguments: sanitize_json_value(args),
                        output: String::new(),
                        success: true,
                    });
                }
                AgentEvent::ToolResult {
                    turn_id,
                    tool_id,
                    tool,
                    success,
                    output,
                    ..
                } => {
                    let entry = turns_by_id.entry(*turn_id).or_insert_with(|| {
                        turn_order.push(*turn_id);
                        TapeTurn {
                            turn_id: *turn_id,
                            user_prompt: String::new(),
                            assistant_response: String::new(),
                            tool_calls: Vec::new(),
                        }
                    });
                    let redacted_out = sanitize_text(output);
                    if let Some(existing) = entry.tool_calls.iter_mut().find(|c| c.id == *tool_id) {
                        existing.output = redacted_out;
                        existing.success = *success;
                    } else {
                        entry.tool_calls.push(RecordedToolCall {
                            id: tool_id.clone(),
                            name: tool.clone(),
                            arguments: serde_json::json!({}),
                            output: redacted_out,
                            success: *success,
                        });
                    }
                }
                _ => {}
            }
        }

        let mut turns = Vec::with_capacity(turn_order.len());
        for tid in turn_order {
            if let Some(mut turn) = turns_by_id.remove(&tid) {
                turn.assistant_response = sanitize_text(&turn.assistant_response);
                if !turn.user_prompt.is_empty()
                    || !turn.assistant_response.is_empty()
                    || !turn.tool_calls.is_empty()
                {
                    turns.push(turn);
                }
            }
        }

        Self {
            name: name.into(),
            model,
            created_at: chrono::Utc::now().to_rfc3339(),
            turns,
        }
    }

    /// Serializes session tape into a formatted JSONL file.
    pub fn save_to_file(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ToolError::FileOp {
                path: parent.display().to_string(),
                source: e,
            })?;
        }

        let mut file = File::create(path).map_err(|e| ToolError::FileOp {
            path: path.display().to_string(),
            source: e,
        })?;

        let header_json = serde_json::json!({
            "__type": "header",
            "name": self.name,
            "model": self.model,
            "created_at": self.created_at,
            "turn_count": self.turns.len(),
        });
        writeln!(file, "{}", header_json).map_err(|e| ToolError::FileOp {
            path: path.display().to_string(),
            source: e,
        })?;

        for turn in &self.turns {
            let turn_json =
                serde_json::to_string(turn).map_err(|e| ToolError::CommandExec(e.to_string()))?;
            writeln!(file, "{}", turn_json).map_err(|e| ToolError::FileOp {
                path: path.display().to_string(),
                source: e,
            })?;
        }

        Ok(())
    }

    /// Loads session tape from a JSONL file.
    pub fn load_from_file(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|e| ToolError::FileOp {
            path: path.display().to_string(),
            source: e,
        })?;

        let reader = BufReader::new(file);
        let mut name = "unnamed".to_string();
        let mut model = "mock".to_string();
        let mut created_at = String::new();
        let mut turns = Vec::new();

        for line_res in reader.lines() {
            let line = line_res.map_err(|e| ToolError::FileOp {
                path: path.display().to_string(),
                source: e,
            })?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if val.get("__type").and_then(|t| t.as_str()) == Some("header") {
                    if let Some(n) = val.get("name").and_then(|n| n.as_str()) {
                        name = n.to_string();
                    }
                    if let Some(m) = val.get("model").and_then(|m| m.as_str()) {
                        model = m.to_string();
                    }
                    if let Some(c) = val.get("created_at").and_then(|c| c.as_str()) {
                        created_at = c.to_string();
                    }
                    continue;
                }
            }

            if let Ok(turn) = serde_json::from_str::<TapeTurn>(trimmed) {
                turns.push(turn);
            }
        }

        Ok(Self {
            name,
            model,
            created_at,
            turns,
        })
    }

    /// Builds a deterministic [`MockProvider`] pre-loaded with this tape's scripted responses.
    /// Uses provider name `"mock"` so auxiliary LLM passes (such as the Fresh-Context Critic)
    /// recognize offline replay mode and never consume scripted turns out of order.
    #[must_use]
    pub fn build_mock_provider(&self) -> MockProvider {
        let provider = MockProvider::new("mock", &self.model);
        for turn in &self.turns {
            let calls: Vec<ToolCall> = turn
                .tool_calls
                .iter()
                .map(|c| ToolCall {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    arguments: c.arguments.clone(),
                })
                .collect();

            if !calls.is_empty() {
                provider.push_response(&[], calls);
            }
            if !turn.assistant_response.is_empty() {
                provider.push_response(&[&turn.assistant_response], vec![]);
            }
        }
        provider
    }
}

impl EvalCapsule {
    /// Computes a deterministic 64-bit FNV-1a hex digest over the capsule's fixture files,
    /// tape turns, and assertions so journal entries can compare identical benchmark revisions.
    #[must_use]
    pub fn digest(&self) -> String {
        let canonical = serde_json::json!({
            "id": self.id,
            "setup_files": self.setup_files,
            "turns": self.tape.turns,
            "assertions": self.assertions,
        });
        let raw = serde_json::to_string(&canonical).unwrap_or_default();
        format!("{:016x}", fnv1a_64(raw.as_bytes()))
    }

    /// Saves this capsule as pretty-printed JSON.
    pub fn save_to_file(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ToolError::FileOp {
                path: parent.display().to_string(),
                source: e,
            })?;
        }
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| ToolError::CommandExec(e.to_string()))?;
        std::fs::write(path, body).map_err(|e| ToolError::FileOp {
            path: path.display().to_string(),
            source: e,
        })?;
        Ok(())
    }

    /// Loads an [`EvalCapsule`] from a JSON file.
    pub fn load_from_file(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path).map_err(|e| ToolError::FileOp {
            path: path.display().to_string(),
            source: e,
        })?;
        serde_json::from_str::<Self>(&raw)
            .map_err(|e| ToolError::CommandExec(format!("Invalid EvalCapsule JSON: {}", e)).into())
    }
}

impl EvalSuiteReport {
    /// Path to the append-only workspace evaluation journal (`.minicode/evals/journal.jsonl`).
    #[must_use]
    pub fn journal_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(EVALS_DIR_REL)
            .join(EVAL_JOURNAL_FILE_NAME)
    }

    /// Appends one compact NDJSON [`EvalJournalEntry`] per evaluated capsule.
    pub fn append_journal(&self, workspace_root: &Path) -> Result<PathBuf> {
        let path = Self::journal_path(workspace_root);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ToolError::FileOp {
                path: parent.display().to_string(),
                source: e,
            })?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| ToolError::FileOp {
                path: path.display().to_string(),
                source: e,
            })?;

        for res in &self.results {
            let entry = EvalJournalEntry {
                timestamp: self.timestamp.clone(),
                capsule_id: res.capsule_id.clone(),
                capsule_digest: res.capsule_digest.clone(),
                n_trials: res.n_trials,
                k: res.k,
                passed_trials: res.passed_trials,
                pass_at_1: res.pass_at_1,
                pass_at_k: res.pass_at_k,
                pass_pow_k: res.pass_pow_k,
                avg_tokens: res.avg_tokens,
                avg_duration_ms: res.avg_duration_ms,
            };
            let line =
                serde_json::to_string(&entry).map_err(|e| ToolError::CommandExec(e.to_string()))?;
            writeln!(file, "{}", line).map_err(|e| ToolError::FileOp {
                path: path.display().to_string(),
                source: e,
            })?;
        }

        Ok(path)
    }

    /// Loads all historical [`EvalJournalEntry`] lines from `.minicode/evals/journal.jsonl`.
    #[must_use]
    pub fn load_journal(workspace_root: &Path) -> Vec<EvalJournalEntry> {
        let path = Self::journal_path(workspace_root);
        let Ok(file) = File::open(path) else {
            return Vec::new();
        };
        let reader = BufReader::new(file);
        reader
            .lines()
            .map_while(std::result::Result::ok)
            .filter_map(|line| {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    serde_json::from_str::<EvalJournalEntry>(trimmed).ok()
                }
            })
            .collect()
    }

    /// Compares current capsule results against the most recent prior journal entry sharing the
    /// same `capsule_id` and `capsule_digest`, flagging any drop exceeding `tolerance`.
    #[must_use]
    pub fn detect_regressions(
        &self,
        previous_journal: &[EvalJournalEntry],
        tolerance: f64,
    ) -> Vec<EvalRegression> {
        let tol = tolerance.max(0.0);
        let mut latest_by_key: HashMap<(&str, &str), &EvalJournalEntry> = HashMap::new();
        for entry in previous_journal {
            latest_by_key.insert((&entry.capsule_id, &entry.capsule_digest), entry);
        }

        let mut regressions = Vec::new();
        for res in &self.results {
            let Some(prev) =
                latest_by_key.get(&(res.capsule_id.as_str(), res.capsule_digest.as_str()))
            else {
                continue;
            };
            let delta_pak = res.pass_at_k - prev.pass_at_k;
            if delta_pak < -tol {
                regressions.push(EvalRegression {
                    capsule_id: res.capsule_id.clone(),
                    metric: "pass@k".to_string(),
                    baseline: prev.pass_at_k,
                    current: res.pass_at_k,
                    delta: round3(delta_pak),
                });
            }
            let delta_ppk = res.pass_pow_k - prev.pass_pow_k;
            if delta_ppk < -tol {
                regressions.push(EvalRegression {
                    capsule_id: res.capsule_id.clone(),
                    metric: "pass^k".to_string(),
                    baseline: prev.pass_pow_k,
                    current: res.pass_pow_k,
                    delta: round3(delta_ppk),
                });
            }
        }
        regressions
    }

    /// Zero-LLM summary of workspace eval capsules and latest journal averages (used by diagnostics).
    #[must_use]
    pub fn summarize_workspace_evals(workspace_root: &Path) -> WorkspaceEvalSummary {
        let capsules_dir = workspace_root.join(EVAL_CAPSULES_DIR_REL);
        let capsule_count = std::fs::read_dir(&capsules_dir)
            .ok()
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
                    .count()
            })
            .unwrap_or(0);

        let entries = Self::load_journal(workspace_root);
        let journal_entries = entries.len();

        let mut latest_per_capsule: HashMap<String, &EvalJournalEntry> = HashMap::new();
        for entry in &entries {
            latest_per_capsule.insert(entry.capsule_id.clone(), entry);
        }

        let (latest_mean_pass_at_k, latest_mean_pass_pow_k) = if latest_per_capsule.is_empty() {
            (None, None)
        } else {
            let n = latest_per_capsule.len() as f64;
            let pak = latest_per_capsule
                .values()
                .map(|e| e.pass_at_k)
                .sum::<f64>()
                / n;
            let ppk = latest_per_capsule
                .values()
                .map(|e| e.pass_pow_k)
                .sum::<f64>()
                / n;
            (Some(round3(pak)), Some(round3(ppk)))
        };

        WorkspaceEvalSummary {
            capsule_count,
            journal_entries,
            latest_mean_pass_at_k,
            latest_mean_pass_pow_k,
        }
    }
}

/// RAII temporary workspace directory isolated per trial, cleaned up automatically on drop.
struct IsolatedTrialWorkspace(PathBuf);

impl IsolatedTrialWorkspace {
    fn create(capsule_id: &str, trial_index: usize) -> Result<Self> {
        let safe_id: String = capsule_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(32)
            .collect();
        let dir = std::env::temp_dir().join(format!(
            "minicode-eval-{}-t{}-{}",
            if safe_id.is_empty() {
                "capsule"
            } else {
                &safe_id
            },
            trial_index,
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).map_err(|e| ToolError::FileOp {
            path: dir.display().to_string(),
            source: e,
        })?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn populate_fixtures(&self, setup_files: &BTreeMap<String, String>) -> Result<()> {
        for (rel, body) in setup_files {
            let Some(target) = safe_join(&self.0, rel) else {
                continue;
            };
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| ToolError::FileOp {
                    path: parent.display().to_string(),
                    source: e,
                })?;
            }
            std::fs::write(&target, body).map_err(|e| ToolError::FileOp {
                path: target.display().to_string(),
                source: e,
            })?;
        }
        Ok(())
    }
}

impl Drop for IsolatedTrialWorkspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct ReplayHarness;

impl ReplayHarness {
    /// Replays a [`SessionTape`] through an [`AgentLoop`] instance deterministically,
    /// capturing events and asserting structural parity.
    pub async fn run_replay(
        workspace_root: &Path,
        tape: &SessionTape,
        config: Config,
    ) -> Result<ReplayReport> {
        let mock_provider = tape.build_mock_provider();
        Self::run_replay_with_provider(workspace_root, tape, config, Box::new(mock_provider)).await
    }

    /// Replays a [`SessionTape`] against any [`Provider`] implementation (mock or live).
    pub async fn run_replay_with_provider(
        workspace_root: &Path,
        tape: &SessionTape,
        mut config: Config,
        provider: Box<dyn Provider>,
    ) -> Result<ReplayReport> {
        config.agent.auto_approve = true;
        let mut agent = AgentLoop::new(workspace_root, config, provider);
        agent.set_interactive_approvals(false);

        let mut passed_turns = 0usize;
        let mut matched_tool_calls = 0usize;
        let mut observed_tools = Vec::new();
        let mut failed_tool_calls = 0usize;
        let mut total_tokens_used = 0usize;
        let mut discrepancies = Vec::new();

        for turn in &tape.turns {
            let (tx, mut rx) = mpsc::unbounded_channel::<AgentEvent>();
            let prompt = turn.user_prompt.clone();

            if let Err(e) = agent.execute_turn(&prompt, tx, None).await {
                discrepancies.push(format!("Turn #{}: Execution error: {}", turn.turn_id, e));
                continue;
            }

            let mut turn_observed_tools = Vec::new();
            while let Ok(event) = rx.try_recv() {
                match event {
                    AgentEvent::ToolCall { tool, .. } => {
                        turn_observed_tools.push(tool);
                    }
                    AgentEvent::ToolResult { success, .. } => {
                        if !success {
                            failed_tool_calls += 1;
                        }
                    }
                    AgentEvent::TurnEnd {
                        total_tokens_used: turn_tokens,
                        ..
                    } => {
                        total_tokens_used = total_tokens_used.saturating_add(turn_tokens);
                    }
                    _ => {}
                }
            }

            if turn_observed_tools.len() == turn.tool_calls.len() {
                matched_tool_calls += turn_observed_tools.len();
            } else {
                discrepancies.push(format!(
                    "Turn #{}: Tool call count mismatch (expected {}, got {})",
                    turn.turn_id,
                    turn.tool_calls.len(),
                    turn_observed_tools.len()
                ));
            }

            observed_tools.extend(turn_observed_tools);
            passed_turns += 1;
        }

        let passed = discrepancies.is_empty() && passed_turns == tape.turns.len();

        Ok(ReplayReport {
            tape_name: tape.name.clone(),
            total_turns: tape.turns.len(),
            passed_turns,
            matched_tool_calls,
            observed_tools,
            failed_tool_calls,
            total_tokens_used,
            discrepancies,
            passed,
        })
    }

    /// Executes an [`EvalCapsule`] across `trials` independent isolated workspaces using its
    /// deterministic mock tape provider, computing `pass@1`, `pass@k`, and `pass^k`.
    pub async fn run_capsule(
        capsule: &EvalCapsule,
        trials: usize,
        k: usize,
        config: Config,
    ) -> Result<CapsuleEvalResult> {
        Self::run_capsule_with_provider(capsule, trials, k, config, |_| {
            Box::new(capsule.tape.build_mock_provider())
        })
        .await
    }

    /// Executes an [`EvalCapsule`] across `trials` independent isolated workspaces using a
    /// caller-supplied provider factory (mock, stochastic, or live LLM), grading every typed
    /// [`EvalAssertion`] and returning `pass@1`, `pass@k` (capability), and `pass^k` (consistency).
    pub async fn run_capsule_with_provider<F>(
        capsule: &EvalCapsule,
        trials: usize,
        k: usize,
        config: Config,
        mut make_provider: F,
    ) -> Result<CapsuleEvalResult>
    where
        F: FnMut(usize) -> Box<dyn Provider>,
    {
        let n_trials = trials.max(1);
        let k_eff = k.clamp(1, n_trials);
        let expected_sequence: Vec<&str> = capsule
            .tape
            .turns
            .iter()
            .flat_map(|t| t.tool_calls.iter().map(|c| c.name.as_str()))
            .collect();

        let mut outcomes = Vec::with_capacity(n_trials);
        let mut passed_trials = 0usize;
        let mut total_tokens = 0usize;
        let mut total_duration_ms = 0u64;

        for trial_idx in 0..n_trials {
            let sandbox = IsolatedTrialWorkspace::create(&capsule.id, trial_idx)?;
            sandbox.populate_fixtures(&capsule.setup_files)?;

            let started = Instant::now();
            let provider = make_provider(trial_idx);
            let report = Self::run_replay_with_provider(
                sandbox.path(),
                &capsule.tape,
                config.clone(),
                provider,
            )
            .await?;
            let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

            let failed_assertions = evaluate_assertions(
                sandbox.path(),
                &capsule.assertions,
                &report,
                &expected_sequence,
            );
            let passed = failed_assertions.is_empty()
                && (capsule.assertions.is_empty() && report.passed
                    || !capsule.assertions.is_empty());

            if passed {
                passed_trials += 1;
            }
            total_tokens = total_tokens.saturating_add(report.total_tokens_used);
            total_duration_ms = total_duration_ms.saturating_add(duration_ms);

            outcomes.push(TrialOutcome {
                trial_index: trial_idx,
                passed,
                failed_assertions,
                discrepancies: report.discrepancies,
                tokens_used: report.total_tokens_used,
                duration_ms,
                observed_tools: report.observed_tools,
                failed_tool_calls: report.failed_tool_calls,
            });
        }

        Ok(CapsuleEvalResult {
            capsule_id: capsule.id.clone(),
            capsule_digest: capsule.digest(),
            n_trials,
            k: k_eff,
            passed_trials,
            pass_at_1: round3(compute_pass_at_k(n_trials, passed_trials, 1)),
            pass_at_k: round3(compute_pass_at_k(n_trials, passed_trials, k_eff)),
            pass_pow_k: round3(compute_pass_pow_k(n_trials, passed_trials, k_eff)),
            avg_tokens: total_tokens / n_trials,
            avg_duration_ms: total_duration_ms / (n_trials as u64),
            trials: outcomes,
        })
    }

    /// Runs a suite of [`EvalCapsule`]s and aggregates mean `pass@1`, `pass@k`, and `pass^k`.
    pub async fn run_suite(
        capsules: &[EvalCapsule],
        trials: usize,
        k: usize,
        config: Config,
    ) -> Result<EvalSuiteReport> {
        let mut results = Vec::with_capacity(capsules.len());
        let mut total_tokens = 0usize;

        for capsule in capsules {
            let res = Self::run_capsule(capsule, trials, k, config.clone()).await?;
            total_tokens =
                total_tokens.saturating_add(res.trials.iter().map(|t| t.tokens_used).sum());
            results.push(res);
        }

        let (mean_pass_at_1, mean_pass_at_k, mean_pass_pow_k) = if results.is_empty() {
            (0.0, 0.0, 0.0)
        } else {
            let n = results.len() as f64;
            (
                round3(results.iter().map(|r| r.pass_at_1).sum::<f64>() / n),
                round3(results.iter().map(|r| r.pass_at_k).sum::<f64>() / n),
                round3(results.iter().map(|r| r.pass_pow_k).sum::<f64>() / n),
            )
        };

        Ok(EvalSuiteReport {
            timestamp: chrono::Utc::now().to_rfc3339(),
            capsules_evaluated: results.len(),
            mean_pass_at_1,
            mean_pass_at_k,
            mean_pass_pow_k,
            total_tokens,
            results,
        })
    }

    /// Discovers all `.json` capsules in `<workspace>/.minicode/evals/capsules/`, executes them,
    /// and appends the results to `<workspace>/.minicode/evals/journal.jsonl`.
    pub async fn run_workspace_capsules(
        workspace_root: &Path,
        trials: usize,
        k: usize,
        config: Config,
    ) -> Result<EvalSuiteReport> {
        let capsules_dir = workspace_root.join(EVAL_CAPSULES_DIR_REL);
        let mut capsule_paths: Vec<PathBuf> = std::fs::read_dir(&capsules_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
            .collect();
        capsule_paths.sort();

        let mut capsules = Vec::with_capacity(capsule_paths.len());
        for path in capsule_paths {
            match EvalCapsule::load_from_file(&path) {
                Ok(c) => capsules.push(c),
                Err(e) => {
                    tracing::warn!(
                        path = %path.display(),
                        error = %e,
                        "Skipping malformed EvalCapsule"
                    );
                }
            }
        }

        let report = Self::run_suite(&capsules, trials, k, config).await?;
        if !report.results.is_empty() {
            let _ = report.append_journal(workspace_root);
        }
        Ok(report)
    }

    /// Executes an empirical `pass@k` / `pass^k` tool-surface ablation comparing
    /// [`ToolSurfaceProfile::CompactDynamic`] (<=25 consolidated tools),
    /// [`ToolSurfaceProfile::FullCatalog`] (all registered tools), and
    /// [`ToolSurfaceProfile::CoreOnly`] (10 core tools) over identical [`EvalCapsule`]s.
    ///
    /// Wraps each trial's provider with a live schema observer so active tool counts,
    /// serialized schema byte/token overhead, and Turn-1 direct tool recall are measured
    /// directly from the exact `tools: &[ToolSchema]` delivered by `AgentLoop`.
    pub async fn run_tool_surface_ablation(
        capsules: &[EvalCapsule],
        trials: usize,
        k: usize,
        base_config: Config,
    ) -> Result<ToolSurfaceAblationReport> {
        Self::run_tool_surface_ablation_with_provider(
            capsules,
            trials,
            k,
            base_config,
            |capsule, _profile, _trial_idx| Box::new(capsule.tape.build_mock_provider()),
        )
        .await
    }

    /// Executes a tool-surface `pass@k` / `pass^k` ablation using a caller-supplied provider
    /// factory (mock, surface-sensitive, or live LLM).
    pub async fn run_tool_surface_ablation_with_provider<F>(
        capsules: &[EvalCapsule],
        trials: usize,
        k: usize,
        base_config: Config,
        mut make_provider: F,
    ) -> Result<ToolSurfaceAblationReport>
    where
        F: FnMut(&EvalCapsule, ToolSurfaceProfile, usize) -> Box<dyn Provider>,
    {
        let n_trials = trials.max(1);
        let k_eff = k.clamp(1, n_trials);

        let compact_dynamic = Self::evaluate_surface_profile(
            capsules,
            ToolSurfaceProfile::CompactDynamic,
            n_trials,
            k_eff,
            &base_config,
            &mut make_provider,
        )
        .await?;
        let full_catalog = Self::evaluate_surface_profile(
            capsules,
            ToolSurfaceProfile::FullCatalog,
            n_trials,
            k_eff,
            &base_config,
            &mut make_provider,
        )
        .await?;
        let core_only = Self::evaluate_surface_profile(
            capsules,
            ToolSurfaceProfile::CoreOnly,
            n_trials,
            k_eff,
            &base_config,
            &mut make_provider,
        )
        .await?;

        let active_tool_reduction_pct = if full_catalog.mean_active_tools > 0.0 {
            round3(
                (1.0 - (compact_dynamic.mean_active_tools / full_catalog.mean_active_tools))
                    * 100.0,
            )
        } else {
            0.0
        };
        let schema_token_savings_pct = if full_catalog.mean_schema_tokens_est > 0 {
            round3(
                (1.0 - (compact_dynamic.mean_schema_tokens_est as f64
                    / full_catalog.mean_schema_tokens_est as f64))
                    * 100.0,
            )
        } else {
            0.0
        };
        let pass_at_k_delta_vs_full =
            round3(compact_dynamic.mean_pass_at_k - full_catalog.mean_pass_at_k);
        let pass_pow_k_delta_vs_full =
            round3(compact_dynamic.mean_pass_pow_k - full_catalog.mean_pass_pow_k);

        let verdict = if pass_at_k_delta_vs_full > 0.01 || pass_pow_k_delta_vs_full > 0.01 {
            "compact_superior".to_string()
        } else if pass_at_k_delta_vs_full >= -0.01 && schema_token_savings_pct >= 50.0 {
            "compact_parity_lower_cost".to_string()
        } else {
            "compact_regression".to_string()
        };

        Ok(ToolSurfaceAblationReport {
            timestamp: chrono::Utc::now().to_rfc3339(),
            capsules_evaluated: capsules.len(),
            trials_per_capsule: n_trials,
            k: k_eff,
            compact_dynamic,
            full_catalog,
            core_only,
            active_tool_reduction_pct,
            schema_token_savings_pct,
            pass_at_k_delta_vs_full,
            pass_pow_k_delta_vs_full,
            verdict,
        })
    }

    async fn evaluate_surface_profile<F>(
        capsules: &[EvalCapsule],
        profile: ToolSurfaceProfile,
        n_trials: usize,
        k_eff: usize,
        base_config: &Config,
        make_provider: &mut F,
    ) -> Result<SurfaceProfileMetrics>
    where
        F: FnMut(&EvalCapsule, ToolSurfaceProfile, usize) -> Box<dyn Provider>,
    {
        let mut cfg = base_config.clone();
        cfg.agent.tool_mode = profile.filter_mode();

        let telemetry = std::sync::Arc::new(std::sync::Mutex::new(SurfaceTelemetryAcc::default()));
        let mut results = Vec::with_capacity(capsules.len());
        let mut total_tokens = 0usize;
        let mut required_hits = 0usize;
        let mut required_total = 0usize;

        for capsule in capsules {
            let expected_turn1_tools: Vec<String> = capsule
                .tape
                .turns
                .first()
                .map(|t| t.tool_calls.iter().map(|c| c.name.clone()).collect())
                .unwrap_or_default();

            let trial_turn1_names = std::sync::Arc::new(std::sync::Mutex::new(None::<Vec<String>>));
            let res = Self::run_capsule_with_provider(
                capsule,
                n_trials,
                k_eff,
                cfg.clone(),
                |trial_idx| {
                    let inner = make_provider(capsule, profile, trial_idx);
                    Box::new(SurfaceObservingProvider {
                        inner,
                        acc: std::sync::Arc::clone(&telemetry),
                        first_turn_names: std::sync::Arc::clone(&trial_turn1_names),
                    })
                },
            )
            .await?;

            if let Ok(guard) = trial_turn1_names.lock() {
                if let Some(ref observed_active) = *guard {
                    for req in &expected_turn1_tools {
                        required_total += 1;
                        if observed_active.iter().any(|a| a == req) {
                            required_hits += 1;
                        }
                    }
                }
            }

            total_tokens =
                total_tokens.saturating_add(res.trials.iter().map(|t| t.tokens_used).sum());
            results.push(res);
        }

        let acc = telemetry.lock().map(|g| g.clone()).unwrap_or_default();
        let samples = acc.samples.max(1);
        let mean_active_tools = round3(acc.total_active_tools as f64 / samples as f64);
        let mean_schema_bytes = acc.total_schema_bytes / samples;
        let mean_schema_tokens_est = mean_schema_bytes / 4;
        let turn1_direct_recall = if required_total == 0 {
            1.0
        } else {
            round3(required_hits as f64 / required_total as f64)
        };

        let (mean_pass_at_1, mean_pass_at_k, mean_pass_pow_k) = if results.is_empty() {
            (0.0, 0.0, 0.0)
        } else {
            let n = results.len() as f64;
            (
                round3(results.iter().map(|r| r.pass_at_1).sum::<f64>() / n),
                round3(results.iter().map(|r| r.pass_at_k).sum::<f64>() / n),
                round3(results.iter().map(|r| r.pass_pow_k).sum::<f64>() / n),
            )
        };

        Ok(SurfaceProfileMetrics {
            profile,
            mean_active_tools,
            max_active_tools: acc.max_active_tools,
            mean_schema_bytes,
            mean_schema_tokens_est,
            turn1_direct_recall,
            mean_pass_at_1,
            mean_pass_at_k,
            mean_pass_pow_k,
            total_tokens,
        })
    }
}

#[derive(Debug, Clone, Default)]
struct SurfaceTelemetryAcc {
    samples: usize,
    total_active_tools: usize,
    max_active_tools: usize,
    total_schema_bytes: usize,
}

/// Transparent provider wrapper observing the exact `tools: &[ToolSchema]` delivered by `AgentLoop`.
struct SurfaceObservingProvider {
    inner: Box<dyn Provider>,
    acc: std::sync::Arc<std::sync::Mutex<SurfaceTelemetryAcc>>,
    first_turn_names: std::sync::Arc<std::sync::Mutex<Option<Vec<String>>>>,
}

#[async_trait::async_trait]
impl Provider for SurfaceObservingProvider {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn default_model(&self) -> &str {
        self.inner.default_model()
    }

    async fn stream_completion(
        &self,
        messages: &[crate::agent::types::Message],
        tools: &[crate::agent::provider::ToolSchema],
        options: &crate::agent::provider::CompletionOptions,
    ) -> Result<crate::agent::provider::ChunkStream> {
        let bytes: usize = tools
            .iter()
            .map(|s| serde_json::to_string(s).map_or(0, |j| j.len()))
            .sum();
        if let Ok(mut guard) = self.acc.lock() {
            guard.samples += 1;
            guard.total_active_tools = guard.total_active_tools.saturating_add(tools.len());
            guard.max_active_tools = guard.max_active_tools.max(tools.len());
            guard.total_schema_bytes = guard.total_schema_bytes.saturating_add(bytes);
        }
        if let Ok(mut names_guard) = self.first_turn_names.lock() {
            if names_guard.is_none() {
                *names_guard = Some(tools.iter().map(|t| t.name.clone()).collect());
            }
        }
        self.inner.stream_completion(messages, tools, options).await
    }
}

fn evaluate_assertions(
    sandbox_root: &Path,
    assertions: &[EvalAssertion],
    report: &ReplayReport,
    expected_sequence: &[&str],
) -> Vec<String> {
    let mut failures = Vec::new();
    for assertion in assertions {
        match assertion {
            EvalAssertion::AllTurnsPassed => {
                if !report.passed {
                    failures.push(format!(
                        "AllTurnsPassed failed (passed {}/{} turns; discrepancies: {})",
                        report.passed_turns,
                        report.total_turns,
                        report.discrepancies.join("; ")
                    ));
                }
            }
            EvalAssertion::ToolSequenceMatches => {
                let observed: Vec<&str> =
                    report.observed_tools.iter().map(String::as_str).collect();
                if observed != expected_sequence {
                    failures.push(format!(
                        "ToolSequenceMatches failed (expected {:?}, got {:?})",
                        expected_sequence, observed
                    ));
                }
            }
            EvalAssertion::ToolUsed { name } => {
                if !report.observed_tools.iter().any(|t| t == name) {
                    failures.push(format!(
                        "ToolUsed('{}') failed (observed: {:?})",
                        name, report.observed_tools
                    ));
                }
            }
            EvalAssertion::NoToolFailures => {
                if report.failed_tool_calls > 0 {
                    failures.push(format!(
                        "NoToolFailures failed ({} tool call(s) returned success=false)",
                        report.failed_tool_calls
                    ));
                }
            }
            EvalAssertion::FileExists { path } => match safe_join(sandbox_root, path) {
                Some(full) if full.is_file() => {}
                Some(_) => failures.push(format!("FileExists('{}') failed: file missing", path)),
                None => failures.push(format!(
                    "FileExists('{}') failed: invalid relative path",
                    path
                )),
            },
            EvalAssertion::FileContains { path, needle } => match safe_join(sandbox_root, path) {
                Some(full) => match std::fs::read_to_string(&full) {
                    Ok(content) if content.contains(needle.as_str()) => {}
                    Ok(_) => failures.push(format!(
                        "FileContains('{}') failed: missing expected substring '{}'",
                        path, needle
                    )),
                    Err(_) => failures.push(format!(
                        "FileContains('{}') failed: unreadable or missing file",
                        path
                    )),
                },
                None => failures.push(format!(
                    "FileContains('{}') failed: invalid relative path",
                    path
                )),
            },
            EvalAssertion::FileExcludes { path, needle } => match safe_join(sandbox_root, path) {
                Some(full) => match std::fs::read_to_string(&full) {
                    Ok(content) if !content.contains(needle.as_str()) => {}
                    Ok(_) => failures.push(format!(
                        "FileExcludes('{}') failed: found forbidden substring '{}'",
                        path, needle
                    )),
                    Err(_) => failures.push(format!(
                        "FileExcludes('{}') failed: unreadable or missing file",
                        path
                    )),
                },
                None => failures.push(format!(
                    "FileExcludes('{}') failed: invalid relative path",
                    path
                )),
            },
            EvalAssertion::MaxTokens { limit } => {
                if report.total_tokens_used > *limit {
                    failures.push(format!(
                        "MaxTokens({}) failed: used {} tokens",
                        limit, report.total_tokens_used
                    ));
                }
            }
        }
    }
    failures
}

/// Joins a relative path under `root`, rejecting absolute paths and `..` traversal components.
fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let candidate = Path::new(rel);
    if candidate.is_absolute() {
        return None;
    }
    let mut clean = PathBuf::new();
    for comp in candidate.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        return None;
    }
    Some(root.join(clean))
}

/// Recursively redacts secret tokens inside JSON tool argument payloads.
fn sanitize_json_value(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(s) => serde_json::Value::String(sanitize_text(s)),
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(sanitize_json_value).collect())
        }
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), sanitize_json_value(v));
            }
            serde_json::Value::Object(out)
        }
        other => other.clone(),
    }
}

#[inline]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[inline]
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_tape_serialization_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let tape_path = dir.path().join("test_session.tape.jsonl");

        let mut tape = SessionTape::new("math_session", "mock-gpt");
        tape.add_turn(
            1,
            "Calculate 2 + 2".to_string(),
            "4".to_string(),
            vec![RecordedToolCall {
                id: "call_1".to_string(),
                name: "exec_cmd".to_string(),
                arguments: serde_json::json!({ "command": "echo 4" }),
                output: "4\n".to_string(),
                success: true,
            }],
        );

        tape.save_to_file(&tape_path).unwrap();
        let loaded = SessionTape::load_from_file(&tape_path).unwrap();

        assert_eq!(loaded.name, "math_session");
        assert_eq!(loaded.turns.len(), 1);
        assert_eq!(loaded.turns[0].user_prompt, "Calculate 2 + 2");
        assert_eq!(loaded.turns[0].tool_calls.len(), 1);
        assert_eq!(loaded.turns[0].tool_calls[0].name, "exec_cmd");
    }

    #[test]
    fn test_pass_at_k_and_pass_pow_k_math() {
        assert_eq!(compute_pass_at_k(5, 0, 3), 0.0);
        assert_eq!(compute_pass_pow_k(5, 0, 3), 0.0);
        assert_eq!(compute_pass_at_k(5, 5, 3), 1.0);
        assert_eq!(compute_pass_pow_k(5, 5, 3), 1.0);
        // n=4, c=2, k=2:
        // pass@2 = 1 - (2/4)*(1/3) = 5/6 = 0.8333...
        // pass^2 = (2/4)^2 = 0.25 (exposes flakiness!)
        assert!((compute_pass_at_k(4, 2, 2) - (5.0 / 6.0)).abs() < 1e-6);
        assert!((compute_pass_pow_k(4, 2, 2) - 0.25).abs() < 1e-6);
        // k > n clamps pass@k gracefully and computes exact power for pass^k
        assert_eq!(compute_pass_at_k(3, 1, 5), 1.0);
        assert!((compute_pass_pow_k(2, 1, 3) - 0.125).abs() < 1e-6);
    }

    #[test]
    fn test_from_agent_events_reconstructs_and_redacts_secrets() {
        let events = vec![
            AgentEvent::TurnStart {
                turn_id: 1,
                timestamp: "2026-01-01T00:00:00Z".to_string(),
                model: "gpt-test".to_string(),
                context_tokens: 100,
            },
            AgentEvent::UserPrompt {
                turn_id: 1,
                timestamp: "2026-01-01T00:00:00Z".to_string(),
                prompt: "Use key sk-proj-1234567890abcdef1234567890abcdef1234567890abcdef"
                    .to_string(),
            },
            AgentEvent::ToolCall {
                turn_id: 1,
                tool_id: "tc_1".to_string(),
                tool: "write_file".to_string(),
                args: serde_json::json!({
                    "path": "env.txt",
                    "content": "TOKEN=ghp_1234567890abcdef1234567890abcdef1234"
                }),
            },
            AgentEvent::ToolResult {
                turn_id: 1,
                tool_id: "tc_1".to_string(),
                tool: "write_file".to_string(),
                success: true,
                output: "Wrote ghp_1234567890abcdef1234567890abcdef1234".to_string(),
                duration_ms: 4,
            },
            AgentEvent::StreamDelta {
                turn_id: 1,
                delta: "Done writing file.".to_string(),
            },
        ];

        let tape = SessionTape::from_agent_events("secret_audit", "fallback", &events);
        assert_eq!(tape.model, "gpt-test");
        assert_eq!(tape.turns.len(), 1);
        assert!(!tape.turns[0].user_prompt.contains("sk-proj-"));
        assert!(tape.turns[0].user_prompt.contains("[REDACTED-OPENAI-KEY]"));
        assert_eq!(tape.turns[0].tool_calls.len(), 1);
        assert!(!tape.turns[0].tool_calls[0].output.contains("ghp_"));
        assert!(tape.turns[0].tool_calls[0]
            .arguments
            .to_string()
            .contains("[REDACTED-GITHUB-PAT]"));
    }

    #[tokio::test]
    async fn test_deterministic_replay_harness() {
        let dir = tempfile::tempdir().unwrap();
        let mut tape = SessionTape::new("hello_test", "mock-agent");
        tape.add_turn(
            1,
            "Say hello".to_string(),
            "Hello there!".to_string(),
            vec![],
        );

        let config = Config::default();
        let report = ReplayHarness::run_replay(dir.path(), &tape, config)
            .await
            .unwrap();

        assert!(report.passed);
        assert_eq!(report.passed_turns, 1);
        assert_eq!(report.discrepancies.len(), 0);
    }

    #[tokio::test]
    async fn test_eval_capsule_isolated_tool_execution_assertions_and_journal() {
        let workspace = tempfile::tempdir().unwrap();
        let mut tape = SessionTape::new("write_config_capsule", "mock-eval");
        tape.add_turn(
            1,
            "Create greeting.txt with hello minicode".to_string(),
            "Created greeting.txt cleanly.".to_string(),
            vec![RecordedToolCall {
                id: "call_write_1".to_string(),
                name: "write_file".to_string(),
                arguments: serde_json::json!({
                    "path": "greeting.txt",
                    "content": "hello minicode\n"
                }),
                output: String::new(),
                success: true,
            }],
        );

        let mut setup_files = BTreeMap::new();
        setup_files.insert("seed.txt".to_string(), "initial-fixture".to_string());

        let capsule = EvalCapsule {
            id: "write-greeting-v1".to_string(),
            description: "Verifies real write_file tool mutation in isolated sandbox".to_string(),
            setup_files,
            tape,
            assertions: vec![
                EvalAssertion::AllTurnsPassed,
                EvalAssertion::ToolSequenceMatches,
                EvalAssertion::ToolUsed {
                    name: "write_file".to_string(),
                },
                EvalAssertion::NoToolFailures,
                EvalAssertion::FileExists {
                    path: "seed.txt".to_string(),
                },
                EvalAssertion::FileContains {
                    path: "greeting.txt".to_string(),
                    needle: "hello minicode".to_string(),
                },
                EvalAssertion::FileExcludes {
                    path: "greeting.txt".to_string(),
                    needle: "SECRET_LEAK".to_string(),
                },
                EvalAssertion::MaxTokens { limit: 100_000 },
            ],
        };

        // Persist into workspace capsules dir and run via workspace runner
        let capsule_path = workspace
            .path()
            .join(EVAL_CAPSULES_DIR_REL)
            .join("write-greeting-v1.json");
        capsule.save_to_file(&capsule_path).unwrap();

        let suite =
            ReplayHarness::run_workspace_capsules(workspace.path(), 2, 2, Config::default())
                .await
                .unwrap();
        assert_eq!(suite.capsules_evaluated, 1);
        assert_eq!(suite.mean_pass_at_1, 1.0);
        assert_eq!(suite.mean_pass_at_k, 1.0);
        assert_eq!(suite.mean_pass_pow_k, 1.0);
        assert!(!suite.results[0].is_flaky());

        // Verify NDJSON journal persistence + workspace summary
        let journal = EvalSuiteReport::load_journal(workspace.path());
        assert_eq!(journal.len(), 1);
        assert_eq!(journal[0].capsule_id, "write-greeting-v1");
        assert_eq!(journal[0].pass_at_k, 1.0);
        assert_eq!(journal[0].pass_pow_k, 1.0);

        let summary = EvalSuiteReport::summarize_workspace_evals(workspace.path());
        assert_eq!(summary.capsule_count, 1);
        assert_eq!(summary.journal_entries, 1);
        assert_eq!(summary.latest_mean_pass_at_k, Some(1.0));
        assert_eq!(summary.latest_mean_pass_pow_k, Some(1.0));
    }

    #[tokio::test]
    async fn test_eval_capsule_flakiness_and_regression_detection() {
        let mut tape = SessionTape::new("flaky_capsule", "mock-eval");
        tape.add_turn(
            1,
            "Write marker.txt".to_string(),
            "Done.".to_string(),
            vec![RecordedToolCall {
                id: "call_1".to_string(),
                name: "write_file".to_string(),
                arguments: serde_json::json!({
                    "path": "marker.txt",
                    "content": "OK"
                }),
                output: String::new(),
                success: true,
            }],
        );

        let capsule = EvalCapsule {
            id: "flaky-write-v1".to_string(),
            description: "Simulates 50% pass rate to verify pass@k vs pass^k divergence"
                .to_string(),
            setup_files: BTreeMap::new(),
            tape: tape.clone(),
            assertions: vec![EvalAssertion::FileContains {
                path: "marker.txt".to_string(),
                needle: "OK".to_string(),
            }],
        };

        // Even trials succeed, odd trials omit the write_file call -> c=2 of n=4
        let res = ReplayHarness::run_capsule_with_provider(
            &capsule,
            4,
            2,
            Config::default(),
            |trial_idx| {
                if trial_idx % 2 == 0 {
                    Box::new(tape.build_mock_provider())
                } else {
                    let bad = MockProvider::new("mock", "mock-eval");
                    bad.push_response(&["Forgot to write the file."], vec![]);
                    Box::new(bad)
                }
            },
        )
        .await
        .unwrap();

        assert_eq!(res.n_trials, 4);
        assert_eq!(res.passed_trials, 2);
        assert_eq!(res.pass_at_1, 0.5);
        assert_eq!(res.pass_at_k, 0.833);
        assert_eq!(res.pass_pow_k, 0.25);
        assert!(res.is_flaky());

        // Regression detector flags drop against a previous perfect baseline
        let baseline = vec![EvalJournalEntry {
            timestamp: "2026-01-01T00:00:00Z".to_string(),
            capsule_id: res.capsule_id.clone(),
            capsule_digest: res.capsule_digest.clone(),
            n_trials: 4,
            k: 2,
            passed_trials: 4,
            pass_at_1: 1.0,
            pass_at_k: 1.0,
            pass_pow_k: 1.0,
            avg_tokens: 200,
            avg_duration_ms: 10,
        }];
        let current_suite = EvalSuiteReport {
            timestamp: "2026-01-02T00:00:00Z".to_string(),
            capsules_evaluated: 1,
            mean_pass_at_1: res.pass_at_1,
            mean_pass_at_k: res.pass_at_k,
            mean_pass_pow_k: res.pass_pow_k,
            total_tokens: 800,
            results: vec![res],
        };

        let regressions = current_suite.detect_regressions(&baseline, 0.05);
        assert_eq!(regressions.len(), 2);
        assert!(regressions.iter().any(|r| r.metric == "pass@k"));
        assert!(regressions.iter().any(|r| r.metric == "pass^k"));
    }

    #[tokio::test]
    async fn test_tool_surface_pass_at_k_ablation_compact_vs_full() {
        let mut tape_git = SessionTape::new("git_status_capsule", "mock-ablation");
        tape_git.add_turn(
            1,
            "check git status and inspect git diff".to_string(),
            "Checked git status.".to_string(),
            vec![RecordedToolCall {
                id: "call_git_1".to_string(),
                name: "git_status".to_string(),
                arguments: serde_json::json!({}),
                output: String::new(),
                success: true,
            }],
        );
        let capsule_git = EvalCapsule {
            id: "ablation-git-v1".to_string(),
            description: "Git status prompt verifying compact dynamic surface recall".to_string(),
            setup_files: BTreeMap::new(),
            tape: tape_git,
            assertions: vec![EvalAssertion::ToolUsed {
                name: "git_status".to_string(),
            }],
        };

        let mut tape_file = SessionTape::new("write_file_capsule", "mock-ablation");
        tape_file.add_turn(
            1,
            "write hello.txt with ablation ok".to_string(),
            "Wrote hello.txt.".to_string(),
            vec![RecordedToolCall {
                id: "call_file_1".to_string(),
                name: "write_file".to_string(),
                arguments: serde_json::json!({
                    "path": "hello.txt",
                    "content": "ablation ok\n"
                }),
                output: String::new(),
                success: true,
            }],
        );
        let capsule_file = EvalCapsule {
            id: "ablation-write-v1".to_string(),
            description: "Core write_file prompt comparing CompactDynamic vs FullCatalog"
                .to_string(),
            setup_files: BTreeMap::new(),
            tape: tape_file,
            assertions: vec![EvalAssertion::FileContains {
                path: "hello.txt".to_string(),
                needle: "ablation ok".to_string(),
            }],
        };

        let report = ReplayHarness::run_tool_surface_ablation(
            &[capsule_git, capsule_file],
            2,
            2,
            Config::default(),
        )
        .await
        .expect("run_tool_surface_ablation");

        assert_eq!(report.capsules_evaluated, 2);
        assert!(
            report.compact_dynamic.max_active_tools
                <= crate::tools::category::DEFAULT_DYNAMIC_TOOL_BUDGET,
            "CompactDynamic must stay within {} active tools, got {}",
            crate::tools::category::DEFAULT_DYNAMIC_TOOL_BUDGET,
            report.compact_dynamic.max_active_tools
        );
        assert!(
            report.full_catalog.mean_active_tools >= 150.0,
            "FullCatalog baseline must reflect full tool catalog, got {}",
            report.full_catalog.mean_active_tools
        );
        assert!(
            report.schema_token_savings_pct >= 75.0,
            "Expected >=75% schema token savings, got {}%",
            report.schema_token_savings_pct
        );
        assert_eq!(report.compact_dynamic.turn1_direct_recall, 1.0);
        assert_eq!(report.compact_dynamic.mean_pass_at_k, 1.0);
        assert_eq!(report.compact_dynamic.mean_pass_pow_k, 1.0);
        assert_eq!(report.verdict, "compact_parity_lower_cost");
    }
}
