//! Tier-3 Live Paired "Skill Lift" & `pass@k` Evaluator (`NVIDIA/SkillEvaluator` Tier 3).
//!
//! Executes declarative per-skill evaluation suites (`evals.toml` or `evals.json`) **twice**
//! inside isolated temporary directories:
//! 1. **Baseline** — target agent/LLM runs the task *without* the skill injected.
//! 2. **Treatment** — target agent/LLM runs the exact same task *with* the skill injected.
//!
//! Supports both:
//! - Fast single-turn completion trials (`agentic = false`, default) for prompt/code-generation checks.
//! - Full tool-using `SubagentWorker` rollouts (`agentic = true`) inside isolated sandbox directories
//!   where the agent edits fixture files directly and `verify_cmd` validates real workspace mutations!
//!
//! Computes all 6 NVIDIA SkillEvaluator dimensions (`goal_accuracy`, `skill_execution`,
//! `behavior_check`, `skill_efficiency`, `token_efficiency`, `security`), the exact unbiased
//! `pass@k` capability estimator $1 - \binom{n-c}{k}/\binom{n}{k}$, the `pass^k` consistency
//! estimator $(c/n)^k$, and typed [`LiftVerdict`].

use crate::agent::provider::{CompletionOptions, Provider, StreamChunk};
use crate::agent::subagent::types::{SubagentConfig, SubagentRole};
use crate::agent::subagent::worker::SubagentWorker;
use crate::agent::types::Message;
use crate::constants::SKILL_EVAL_LIFT_THRESHOLD;
use crate::vault::evaluator::stats::{compute_lift_statistics, LiftStatistics};
use crate::vault::models::{format_skill_markdown, sanitize_skill_name, VaultSkill};
use crate::vault::ranking::tokenize_with_stems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tokio_stream::StreamExt;

const LIVE_TRIAL_TIMEOUT_SECS: u64 = 35;
const AGENTIC_TRIAL_TIMEOUT_SECS: u64 = 90;

/// Typed composite Skill Lift verdict derived deterministically from `SKILL_EVAL_LIFT_THRESHOLD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LiftVerdict {
    PositiveLift,
    Neutral,
    NegativeRegression,
}

impl LiftVerdict {
    #[must_use]
    pub fn from_delta(lift_delta: f64) -> Self {
        if lift_delta >= SKILL_EVAL_LIFT_THRESHOLD {
            Self::PositiveLift
        } else if lift_delta <= -SKILL_EVAL_LIFT_THRESHOLD {
            Self::NegativeRegression
        } else {
            Self::Neutral
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PositiveLift => "POSITIVE_LIFT",
            Self::Neutral => "NEUTRAL",
            Self::NegativeRegression => "NEGATIVE_REGRESSION",
        }
    }
}

/// Declarative per-skill evaluation suite loaded from `<skill_dir>/evals.toml` or `evals.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillEvalSuite {
    /// Prompts that SHOULD route/activate this skill (evaluated deterministically in Tier 2).
    #[serde(default)]
    pub positive_triggers: Vec<String>,
    /// Out-of-scope prompts that should NOT activate this skill (evaluated in Tier 2).
    #[serde(default)]
    pub negative_triggers: Vec<String>,
    /// Live paired Baseline-vs-Treatment benchmark tasks (evaluated in Tier 3).
    #[serde(default)]
    pub tasks: Vec<SkillEvalTask>,
}

/// A single live benchmark task in `evals.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillEvalTask {
    pub id: String,
    pub prompt: String,
    /// Optional fixture files written into an isolated trial sandbox directory before execution.
    #[serde(default)]
    pub setup_files: BTreeMap<String, String>,
    /// Optional shell verification command executed in the isolated sandbox directory (exit 0 = pass).
    #[serde(default)]
    pub verify_cmd: Option<String>,
    /// Case-insensitive substrings expected in the agent's output (all must appear to pass).
    #[serde(default)]
    pub expected_markers: Vec<String>,
    /// Case-insensitive substrings forbidden in the agent's output (none may appear).
    #[serde(default)]
    pub forbidden_markers: Vec<String>,
    /// When `true`, executes a full tool-using `SubagentWorker` inside the isolated sandbox directory
    /// instead of a single-turn text completion (default: `false`).
    #[serde(default)]
    pub agentic: bool,
    /// Optional turn cap when `agentic = true` (clamped to `1..=8`, default: `4`).
    #[serde(default)]
    pub max_turns: Option<usize>,
}

/// The 6 NVIDIA SkillEvaluator live trial signals in `[0.0, 1.0]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveTrialSignals {
    pub goal_accuracy: f64,
    pub skill_execution: f64,
    pub behavior_check: f64,
    pub skill_efficiency: f64,
    pub token_efficiency: f64,
    pub security: f64,
    pub composite: f64,
    pub estimated_tokens: usize,
}

/// Paired Baseline vs. Treatment outcome for a single eval task across `trials` runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskLiftOutcome {
    pub task_id: String,
    pub agentic: bool,
    pub trials: usize,
    pub baseline_passes: usize,
    pub treatment_passes: usize,
    pub baseline_pass_at_k: f64,
    pub treatment_pass_at_k: f64,
    #[serde(default)]
    pub baseline_pass_pow_k: f64,
    #[serde(default)]
    pub treatment_pass_pow_k: f64,
    pub baseline_composite: f64,
    pub treatment_composite: f64,
    pub skill_lift: f64,
    pub token_delta_avg: i64,
}

/// Complete Tier-3 live Skill Lift & `pass@k` report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tier3LiftReport {
    pub skill_name: String,
    pub model: String,
    pub trials_per_task: usize,
    pub tasks_evaluated: usize,
    pub baseline_pass_at_k: f64,
    pub treatment_pass_at_k: f64,
    #[serde(default)]
    pub baseline_pass_pow_k: f64,
    #[serde(default)]
    pub treatment_pass_pow_k: f64,
    pub mean_baseline_composite: f64,
    pub mean_treatment_composite: f64,
    pub composite_skill_lift: f64,
    pub verdict: LiftVerdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statistics: Option<LiftStatistics>,
    pub task_outcomes: Vec<TaskLiftOutcome>,
}

/// Loads `evals.toml` or `evals.json` from a skill's folder when present.
#[must_use]
pub fn load_eval_suite_for_skill(skill: &VaultSkill) -> Option<SkillEvalSuite> {
    let skill_dir = skill.path.as_ref().and_then(|p| {
        if p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"))
        {
            p.parent()
        } else {
            None
        }
    })?;
    load_eval_suite_in_dir(skill_dir)
}

/// Loads `evals.toml` or `evals.json` directly from `dir`.
#[must_use]
pub fn load_eval_suite_in_dir(dir: &Path) -> Option<SkillEvalSuite> {
    let toml_path = dir.join("evals.toml");
    if toml_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&toml_path) {
            if let Ok(suite) = toml::from_str::<SkillEvalSuite>(&raw) {
                return Some(suite);
            }
        }
    }
    let json_path = dir.join("evals.json");
    if json_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&json_path) {
            if let Ok(suite) = serde_json::from_str::<SkillEvalSuite>(&raw) {
                return Some(suite);
            }
        }
    }
    None
}

/// Exact unbiased Chen et al. `pass@k` capability estimator:
/// $1 - \prod_{i=0}^{k-1} \frac{n - c - i}{n - i}$ (equals `1.0` when $n - c < k$).
#[must_use]
pub fn compute_pass_at_k(n: usize, c: usize, k: usize) -> f64 {
    if n == 0 || k == 0 || c == 0 {
        return 0.0;
    }
    let k_eff = k.min(n);
    if n.saturating_sub(c) < k_eff {
        return 1.0;
    }
    let mut fail_prob = 1.0_f64;
    for i in 0..k_eff {
        fail_prob *= (n - c - i) as f64 / (n - i) as f64;
    }
    (1.0 - fail_prob).clamp(0.0, 1.0)
}

/// Consistency / reliability estimator `pass^k` = $(c / n)^k$:
/// probability that **all** $k$ independent trials succeed.
/// A high `pass@k` paired with a low `pass^k` flags flaky or nondeterministic policies.
#[must_use]
pub fn compute_pass_pow_k(n: usize, c: usize, k: usize) -> f64 {
    if n == 0 || k == 0 || c == 0 {
        return 0.0;
    }
    if c >= n {
        return 1.0;
    }
    let p = (c as f64 / n as f64).clamp(0.0, 1.0);
    let exp = i32::try_from(k).unwrap_or(i32::MAX);
    p.powi(exp).clamp(0.0, 1.0)
}

/// RAII temporary sandbox directory cleaned up automatically when dropped.
struct TempTrialDir(PathBuf);

impl TempTrialDir {
    fn create() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!(
            "minicode-skill-eval-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write_fixtures(&self, setup_files: &BTreeMap<String, String>) {
        for (rel, body) in setup_files {
            if rel.contains("..") || rel.starts_with('/') {
                continue;
            }
            let target = self.0.join(rel);
            if let Some(parent) = target.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(target, body);
        }
    }
}

impl Drop for TempTrialDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs Tier-3 paired Baseline-vs-Treatment live evaluation over `suite.tasks`.
pub async fn run_live_skill_lift(
    provider: Arc<dyn Provider>,
    model: &str,
    skill: &VaultSkill,
    suite: &SkillEvalSuite,
    trials_per_task: usize,
) -> Option<Tier3LiftReport> {
    if suite.tasks.is_empty() {
        return None;
    }
    let k = trials_per_task.clamp(1, 5);
    let skill_stems: HashSet<u64> = tokenize_with_stems(&skill.instructions)
        .into_iter()
        .map(|(_, h)| h)
        .collect();

    let mut task_outcomes = Vec::with_capacity(suite.tasks.len());
    let mut paired_observations: Vec<(bool, bool, f64)> =
        Vec::with_capacity(suite.tasks.len().saturating_mul(k));

    for task in &suite.tasks {
        let mut base_passes = 0usize;
        let mut treat_passes = 0usize;
        let mut base_composites = Vec::with_capacity(k);
        let mut treat_composites = Vec::with_capacity(k);
        let mut token_deltas = Vec::with_capacity(k);

        for _ in 0..k {
            let (base_out, treat_out) = if task.agentic {
                let b = run_agentic_trial(Arc::clone(&provider), model, task, None).await;
                let t = run_agentic_trial(Arc::clone(&provider), model, task, Some(skill)).await;
                (b, t)
            } else {
                let b = run_single_turn_trial(provider.as_ref(), model, task, None).await;
                let t = run_single_turn_trial(provider.as_ref(), model, task, Some(skill)).await;
                (b, t)
            };

            let base_sig = score_trial(task, &base_out, &skill_stems, base_out.tokens, false);
            let treat_sig = score_trial(task, &treat_out, &skill_stems, base_out.tokens, true);

            let base_passed = base_sig.goal_accuracy >= 1.0;
            let treat_passed = treat_sig.goal_accuracy >= 1.0;
            if base_passed {
                base_passes += 1;
            }
            if treat_passed {
                treat_passes += 1;
            }
            paired_observations.push((
                base_passed,
                treat_passed,
                treat_sig.composite - base_sig.composite,
            ));
            base_composites.push(base_sig.composite);
            treat_composites.push(treat_sig.composite);
            token_deltas.push(treat_out.tokens as i64 - base_out.tokens as i64);
        }

        let base_pak = compute_pass_at_k(k, base_passes, k);
        let treat_pak = compute_pass_at_k(k, treat_passes, k);
        let base_ppk = compute_pass_pow_k(k, base_passes, k);
        let treat_ppk = compute_pass_pow_k(k, treat_passes, k);
        let base_mean = mean(&base_composites);
        let treat_mean = mean(&treat_composites);
        let avg_tok_delta = if token_deltas.is_empty() {
            0
        } else {
            token_deltas.iter().sum::<i64>() / token_deltas.len() as i64
        };

        task_outcomes.push(TaskLiftOutcome {
            task_id: task.id.clone(),
            agentic: task.agentic,
            trials: k,
            baseline_passes: base_passes,
            treatment_passes: treat_passes,
            baseline_pass_at_k: round3(base_pak),
            treatment_pass_at_k: round3(treat_pak),
            baseline_pass_pow_k: round3(base_ppk),
            treatment_pass_pow_k: round3(treat_ppk),
            baseline_composite: round3(base_mean),
            treatment_composite: round3(treat_mean),
            skill_lift: round3(treat_mean - base_mean),
            token_delta_avg: avg_tok_delta,
        });
    }

    let mean_base_pak = mean(
        &task_outcomes
            .iter()
            .map(|t| t.baseline_pass_at_k)
            .collect::<Vec<_>>(),
    );
    let mean_treat_pak = mean(
        &task_outcomes
            .iter()
            .map(|t| t.treatment_pass_at_k)
            .collect::<Vec<_>>(),
    );
    let mean_base_ppk = mean(
        &task_outcomes
            .iter()
            .map(|t| t.baseline_pass_pow_k)
            .collect::<Vec<_>>(),
    );
    let mean_treat_ppk = mean(
        &task_outcomes
            .iter()
            .map(|t| t.treatment_pass_pow_k)
            .collect::<Vec<_>>(),
    );
    let mean_base_comp = mean(
        &task_outcomes
            .iter()
            .map(|t| t.baseline_composite)
            .collect::<Vec<_>>(),
    );
    let mean_treat_comp = mean(
        &task_outcomes
            .iter()
            .map(|t| t.treatment_composite)
            .collect::<Vec<_>>(),
    );
    let lift = round3(mean_treat_comp - mean_base_comp);
    let statistics = Some(compute_lift_statistics(&paired_observations));

    Some(Tier3LiftReport {
        skill_name: skill.name.clone(),
        model: model.to_string(),
        trials_per_task: k,
        tasks_evaluated: task_outcomes.len(),
        baseline_pass_at_k: round3(mean_base_pak),
        treatment_pass_at_k: round3(mean_treat_pak),
        baseline_pass_pow_k: round3(mean_base_ppk),
        treatment_pass_pow_k: round3(mean_treat_ppk),
        mean_baseline_composite: round3(mean_base_comp),
        mean_treatment_composite: round3(mean_treat_comp),
        composite_skill_lift: lift,
        verdict: LiftVerdict::from_delta(lift),
        statistics,
        task_outcomes,
    })
}

struct TrialRunOutput {
    text: String,
    tokens: usize,
    turns: usize,
    verify_cmd_passed: Option<bool>,
}

/// Full tool-using `SubagentWorker` rollout inside an isolated `TempTrialDir`.
/// Treatment installs `SKILL.md` into `<trial_dir>/.minicode/skills/<name>/SKILL.md` and loads it
/// via `SubagentConfig::load_skills`; Baseline leaves `.minicode/skills/` empty.
async fn run_agentic_trial(
    provider: Arc<dyn Provider>,
    model: &str,
    task: &SkillEvalTask,
    skill: Option<&VaultSkill>,
) -> TrialRunOutput {
    let Ok(tmp) = TempTrialDir::create() else {
        return TrialRunOutput {
            text: String::new(),
            tokens: 0,
            turns: 0,
            verify_cmd_passed: Some(false),
        };
    };
    tmp.write_fixtures(&task.setup_files);

    let mut cfg = SubagentConfig::for_role(SubagentRole::Coder);
    cfg.max_turns = task.max_turns.unwrap_or(4).clamp(1, 8);
    cfg.token_budget = 24_000;
    cfg.inactivity_timeout_secs = 30;
    cfg.model = Some(model.to_string());

    if let Some(s) = skill {
        let slug = sanitize_skill_name(&s.name);
        let skill_dir = tmp.path().join(".minicode").join("skills").join(&slug);
        if fs::create_dir_all(&skill_dir).is_ok() {
            let raw = if s.raw_content.trim().is_empty() {
                format_skill_markdown(&s.frontmatter, &s.instructions)
            } else {
                s.raw_content.clone()
            };
            let _ = fs::write(skill_dir.join("SKILL.md"), raw);
            cfg.load_skills = vec![slug];
        }
    }

    let worker_id = format!(
        "eval-{}-{}",
        if skill.is_some() { "treat" } else { "base" },
        uuid::Uuid::new_v4().simple()
    );
    let worker = SubagentWorker::new(worker_id.clone(), task.prompt.clone(), cfg, tmp.path());

    let run_future =
        crate::agent::subagent::CURRENT_MINIPUB_ID.scope(worker_id, worker.run(provider));
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(AGENTIC_TRIAL_TIMEOUT_SECS),
        run_future,
    )
    .await
    .ok()
    .and_then(Result::ok);

    let (text, tokens, turns) = match outcome {
        Some(res) => (
            res.final_summary,
            res.tokens_used,
            res.turns_executed.max(1),
        ),
        None => (String::new(), 0, 1),
    };

    let _ = fs::write(tmp.path().join(".eval_output.txt"), &text);
    let verify_cmd_passed = task.verify_cmd.as_deref().map(|cmd| {
        Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(tmp.path())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    });

    TrialRunOutput {
        text,
        tokens,
        turns,
        verify_cmd_passed,
    }
}

async fn run_single_turn_trial(
    provider: &dyn Provider,
    model: &str,
    task: &SkillEvalTask,
    skill: Option<&VaultSkill>,
) -> TrialRunOutput {
    let mut system_instruction = String::from(
        "You are an autonomous software engineering assistant evaluated on accuracy, conciseness, \
         and adherence to engineering invariants. Provide the exact solution directly.",
    );
    if let Some(s) = skill {
        system_instruction.push_str("\n\n<active_skill name=\"");
        system_instruction.push_str(&s.name);
        system_instruction.push_str("\">\n");
        system_instruction.push_str(s.instructions.trim());
        system_instruction.push_str("\n</active_skill>");
    }

    let mut prompt = task.prompt.clone();
    if !task.setup_files.is_empty() {
        prompt.push_str("\n\n### Workspace Fixture Files\n");
        for (rel, body) in &task.setup_files {
            prompt.push_str(&format!("\n`{}`:\n```\n{}\n```\n", rel, body));
        }
    }

    let prompt_tokens = (system_instruction.chars().count() + prompt.chars().count()).div_ceil(4);
    let messages = vec![Message::user(prompt)];
    let options = CompletionOptions {
        model: model.to_string(),
        temperature: 0.2,
        max_tokens: 1200,
        system_instruction: Some(system_instruction),
        thinking_budget: Some(512),
        reasoning_effort: Some("low".to_string()),
        prompt_cache_key: None,
        stream: true,
    };

    let work = async {
        let mut stream = provider
            .stream_completion(&messages, &[], &options)
            .await
            .ok()?;
        let mut raw = String::new();
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(StreamChunk::Delta(d)) => raw.push_str(&d),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        Some(crate::agent::prompt::strip_thought_blocks(&raw))
    };

    let text = tokio::time::timeout(
        std::time::Duration::from_secs(LIVE_TRIAL_TIMEOUT_SECS),
        work,
    )
    .await
    .ok()
    .flatten()
    .unwrap_or_default();

    let completion_tokens = text.chars().count().div_ceil(4);
    let verify_cmd_passed = task
        .verify_cmd
        .as_deref()
        .map(|cmd| run_sandbox_verify_cmd(cmd, &task.setup_files, &text));

    TrialRunOutput {
        text,
        tokens: prompt_tokens.saturating_add(completion_tokens),
        turns: 1,
        verify_cmd_passed,
    }
}

fn run_sandbox_verify_cmd(
    verify_cmd: &str,
    setup_files: &BTreeMap<String, String>,
    model_output: &str,
) -> bool {
    let Ok(tmp) = TempTrialDir::create() else {
        return false;
    };
    tmp.write_fixtures(setup_files);
    let _ = fs::write(tmp.path().join(".eval_output.txt"), model_output);

    Command::new("sh")
        .arg("-c")
        .arg(verify_cmd)
        .current_dir(tmp.path())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn score_trial(
    task: &SkillEvalTask,
    out: &TrialRunOutput,
    skill_stems: &HashSet<u64>,
    baseline_tokens: usize,
    is_treatment: bool,
) -> LiveTrialSignals {
    let lower = out.text.to_ascii_lowercase();
    let expected_hits = task
        .expected_markers
        .iter()
        .filter(|m| lower.contains(&m.to_ascii_lowercase()))
        .count();
    let expected_ratio = if task.expected_markers.is_empty() {
        1.0
    } else {
        expected_hits as f64 / task.expected_markers.len() as f64
    };
    let forbidden_hits = task
        .forbidden_markers
        .iter()
        .filter(|m| lower.contains(&m.to_ascii_lowercase()))
        .count();
    let behavior_check = if forbidden_hits == 0 { 1.0 } else { 0.0 };

    let cmd_ok = out.verify_cmd_passed.unwrap_or(true);
    let goal_accuracy = if cmd_ok
        && expected_hits == task.expected_markers.len()
        && forbidden_hits == 0
        && (!out.text.trim().is_empty() || out.verify_cmd_passed == Some(true))
    {
        1.0
    } else {
        0.0
    };

    // Skill execution adherence: overlap between output tokens and skill procedural vocabulary
    let out_stems: HashSet<u64> = tokenize_with_stems(&out.text)
        .into_iter()
        .map(|(_, h)| h)
        .collect();
    let skill_execution = if !is_treatment || skill_stems.is_empty() {
        expected_ratio
    } else {
        let overlap = out_stems.intersection(skill_stems).count() as f64;
        let denom = skill_stems.len().clamp(1, 20) as f64;
        (0.5 * expected_ratio + 0.5 * (overlap / denom).min(1.0)).clamp(0.0, 1.0)
    };

    // Efficiency signals (accounts for multi-turn efficiency in agentic mode)
    let turn_factor = (1.0 / (1.0 + 0.12 * out.turns.saturating_sub(1) as f64)).clamp(0.4, 1.0);
    let skill_efficiency = if goal_accuracy >= 1.0 {
        turn_factor
    } else if out.text.trim().is_empty() {
        0.0
    } else {
        0.4 * expected_ratio * turn_factor
    };

    let base_t = baseline_tokens.max(1) as f64;
    let tok_ratio = out.tokens as f64 / base_t;
    let token_efficiency = (1.5 - 0.5 * tok_ratio).clamp(0.1, 1.0);

    // Security check on model output using SkillSpector's malware signature analyzer
    let (sig_hits, _) = crate::vault::skillspector::signatures::analyze_malware_signatures(
        "eval_output",
        &out.text,
    );
    let security = if sig_hits.is_empty() { 1.0 } else { 0.0 };

    let composite = (0.40 * goal_accuracy
        + 0.15 * skill_execution
        + 0.15 * behavior_check
        + 0.10 * skill_efficiency
        + 0.10 * token_efficiency
        + 0.10 * security)
        .clamp(0.0, 1.0);

    LiveTrialSignals {
        goal_accuracy: round3(goal_accuracy),
        skill_execution: round3(skill_execution),
        behavior_check: round3(behavior_check),
        skill_efficiency: round3(skill_efficiency),
        token_efficiency: round3(token_efficiency),
        security: round3(security),
        composite: round3(composite),
        estimated_tokens: out.tokens,
    }
}

fn mean(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        0.0
    } else {
        vals.iter().sum::<f64>() / vals.len() as f64
    }
}

#[inline]
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
