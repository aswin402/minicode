//! Anti-Leakage Grader Validation, Synthetic Eval Suite Generation & Fresh-Context Rubric Judge
//! (`NVIDIA/SkillEvaluator` `validate-grader`, Tier-3 synthetic dataset generator, & `rubric-eval`).
//!
//! All deterministic checks use zero regexes (pure structural token shingles & set algebra).
//! All LLM passes (`synthesize_eval_suite`, `run_rubric_eval`, `judge_paired_trajectory`) are
//! single-shot, zero-history, strict-JSON, timeout-bounded, and fail-open on transport errors.

use crate::agent::provider::{CompletionOptions, Provider};
use crate::agent::types::Message;
use crate::vault::evaluator::lift::{SkillEvalSuite, SkillEvalTask};
use crate::vault::models::VaultSkill;
use crate::vault::ranking::fnv1a64;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

const SYNTH_TIMEOUT_SECS: u64 = 35;
const RUBRIC_TIMEOUT_SECS: u64 = 25;
const LEAKAGE_SHINGLE_SIZE: usize = 5;
const LEAKAGE_OVERLAP_THRESHOLD: f64 = 0.25;

/// Typed anti-leakage / anti-gaming grader defect detected by `validate_eval_suite`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraderIssueKind {
    PromptLeakageSkillName,
    PromptLeakageVerbatim,
    TrivialGrader,
    MarkerCollision,
    UnsafeFixturePath,
}

/// Actionable defect on a single benchmark task inside `evals.toml` or a synthetic suite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraderIssue {
    pub task_id: String,
    pub rule_id: String,
    pub kind: GraderIssueKind,
    pub severity: String,
    pub message: String,
    pub remediation: String,
}

/// Complete anti-leakage and anti-gaming qualification report for an evaluation suite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraderAuditReport {
    pub source: String,
    pub tasks_audited: usize,
    pub valid: bool,
    pub issues: Vec<GraderIssue>,
}

/// Independent LLM-as-a-Judge rubric evaluation report for a skill (`rubric-eval`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RubricEvalReport {
    pub model: String,
    /// Clarity and unambiguity of instructions (`0.0..=1.0`).
    pub clarity: f64,
    /// Precision of when-to-use vs when-not-to-use trigger boundaries (`0.0..=1.0`).
    pub trigger_boundary: f64,
    /// Concrete procedural actionability and domain depth (`0.0..=1.0`).
    pub actionability: f64,
    /// Explicit verification criteria and failure recovery guidance (`0.0..=1.0`).
    pub verifiability: f64,
    /// Weighted `0..=100` rubric score.
    pub overall_score: u8,
    pub summary: String,
    #[serde(default)]
    pub strengths: Vec<String>,
    #[serde(default)]
    pub improvements: Vec<String>,
}

/// Position-debiased blind A/B trajectory judge verdict comparing Baseline vs Treatment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindTrajectoryVerdict {
    /// `"treatment"`, `"baseline"`, or `"tie"`.
    pub winner: String,
    pub baseline_score: f64,
    pub treatment_score: f64,
    pub rationale: String,
    /// True if presentation order was swapped (`Arm A = treatment, Arm B = baseline`) to neutralize position bias.
    pub swapped_order: bool,
}

/// Audits a [`SkillEvalSuite`] for prompt leakage, trivial graders, marker collisions,
/// and unsafe fixture paths BEFORE running live trials (zero regexes, zero LLM calls).
#[must_use]
pub fn validate_eval_suite(
    skill: &VaultSkill,
    suite: &SkillEvalSuite,
    source: impl Into<String>,
) -> GraderAuditReport {
    let mut issues = Vec::new();
    let skill_slug = skill.name.trim().to_ascii_lowercase();
    let skill_shingles = token_shingles(&skill.instructions, LEAKAGE_SHINGLE_SIZE);

    for task in &suite.tasks {
        let prompt_lower = task.prompt.to_ascii_lowercase();

        // 1. Prompt leakage: explicitly naming the target skill defeats implicit routing tests
        if skill_slug.len() >= 4 && contains_token_boundary(&prompt_lower, &skill_slug) {
            issues.push(GraderIssue {
                task_id: task.id.clone(),
                rule_id: "GRD-LEAK-NAME".to_string(),
                kind: GraderIssueKind::PromptLeakageSkillName,
                severity: "warning".to_string(),
                message: format!(
                    "Task prompt explicitly mentions skill name `{}`; agents can pass via name-matching rather than domain guidance.",
                    skill.name
                ),
                remediation: "Rewrite the task prompt as a natural engineering request without naming the skill."
                    .to_string(),
            });
        }

        // 2. Prompt leakage: verbatim 5-gram instruction phrases copied from SKILL.md
        if !skill_shingles.is_empty() {
            let prompt_shingles = token_shingles(&task.prompt, LEAKAGE_SHINGLE_SIZE);
            if !prompt_shingles.is_empty() {
                let overlap = prompt_shingles.intersection(&skill_shingles).count() as f64
                    / prompt_shingles.len() as f64;
                if overlap >= LEAKAGE_OVERLAP_THRESHOLD {
                    issues.push(GraderIssue {
                        task_id: task.id.clone(),
                        rule_id: "GRD-LEAK-VERBATIM".to_string(),
                        kind: GraderIssueKind::PromptLeakageVerbatim,
                        severity: "error".to_string(),
                        message: format!(
                            "Task prompt shares {:.0}% verbatim {}-gram shingles with SKILL.md instructions (contamination risk).",
                            overlap * 100.0,
                            LEAKAGE_SHINGLE_SIZE
                        ),
                        remediation: "Describe the problem scenario and acceptance outcomes independently without copying skill prose."
                            .to_string(),
                    });
                }
            }
        }

        // 3. Trivial grader check: no verification signal at all
        let has_cmd = task
            .verify_cmd
            .as_deref()
            .is_some_and(|c| !c.trim().is_empty());
        if !has_cmd && task.expected_markers.is_empty() && task.forbidden_markers.is_empty() {
            issues.push(GraderIssue {
                task_id: task.id.clone(),
                rule_id: "GRD-TRIVIAL".to_string(),
                kind: GraderIssueKind::TrivialGrader,
                severity: "error".to_string(),
                message: "Task defines no `verify_cmd`, `expected_markers`, or `forbidden_markers` — grader would trivially pass any non-empty output.".to_string(),
                remediation: "Add an executable `verify_cmd` or concrete outcome markers.".to_string(),
            });
        }

        // 4. Marker collision: same case-insensitive marker in both expected and forbidden
        let exp_lower: HashSet<String> = task
            .expected_markers
            .iter()
            .map(|m| m.trim().to_ascii_lowercase())
            .filter(|m| !m.is_empty())
            .collect();
        for forb in &task.forbidden_markers {
            let clean = forb.trim().to_ascii_lowercase();
            if !clean.is_empty() && exp_lower.contains(&clean) {
                issues.push(GraderIssue {
                    task_id: task.id.clone(),
                    rule_id: "GRD-COLLISION".to_string(),
                    kind: GraderIssueKind::MarkerCollision,
                    severity: "error".to_string(),
                    message: format!(
                        "Marker `{}` appears in both `expected_markers` and `forbidden_markers` (unsatisfiable grader).",
                        forb
                    ),
                    remediation: "Remove the conflicting marker from one of the lists.".to_string(),
                });
            }
        }

        // 5. Fixture path traversal check
        for rel in task.setup_files.keys() {
            if rel.starts_with('/') || rel.starts_with('\\') || rel.contains("..") {
                issues.push(GraderIssue {
                    task_id: task.id.clone(),
                    rule_id: "GRD-UNSAFE-PATH".to_string(),
                    kind: GraderIssueKind::UnsafeFixturePath,
                    severity: "error".to_string(),
                    message: format!(
                        "Fixture path `{}` attempts absolute path or parent traversal.",
                        rel
                    ),
                    remediation: "Use clean workspace-relative paths inside `setup_files`."
                        .to_string(),
                });
            }
        }
    }

    let valid = !issues.iter().any(|i| i.severity == "error");
    GraderAuditReport {
        source: source.into(),
        tasks_audited: suite.tasks.len(),
        valid,
        issues,
    }
}

/// Synthesizes a non-leaking [`SkillEvalSuite`] for a skill that has no `evals.toml` on disk.
/// Uses a single-shot strict-JSON LLM pass when a live provider is available, falling back
/// cleanly to deterministic structural synthesis for `mock`/`unconfigured` providers or errors.
pub async fn synthesize_eval_suite(
    provider: &dyn Provider,
    model: &str,
    skill: &VaultSkill,
    max_tasks: usize,
) -> (SkillEvalSuite, GraderAuditReport) {
    let task_cap = max_tasks.clamp(1, 5);
    let suite = if matches!(provider.name(), "unconfigured") {
        synthesize_offline_fallback_suite(skill, task_cap)
    } else {
        match synthesize_eval_suite_via_llm(provider, model, skill, task_cap).await {
            Some(generated) if !generated.tasks.is_empty() => generated,
            _ => synthesize_offline_fallback_suite(skill, task_cap),
        }
    };

    let audit = validate_eval_suite(skill, &suite, "synthesized");
    (suite, audit)
}

async fn synthesize_eval_suite_via_llm(
    provider: &dyn Provider,
    model: &str,
    skill: &VaultSkill,
    task_cap: usize,
) -> Option<SkillEvalSuite> {
    let system_prompt =
        "You are an evaluation engineer designing non-leaking paired A/B benchmark \
        tasks for an AI coding agent skill. CRITICAL ANTI-LEAKAGE RULES: \
        1) NEVER mention the skill's name inside task prompts. \
        2) NEVER copy verbatim multi-word instructions from the skill into task prompts. \
        3) Each task must describe a realistic engineering problem where following the skill's \
        domain invariants makes the solution measurably better, with concrete `expected_markers` \
        and `forbidden_markers` (and optional `setup_files`). \
        Respond with STRICT JSON matching: \
        {\"positive_triggers\":[\"...\"],\"negative_triggers\":[\"...\"],\
        \"tasks\":[{\"id\":\"task-1\",\"prompt\":\"...\",\"setup_files\":{},\
        \"expected_markers\":[\"...\"],\"forbidden_markers\":[\"...\"],\"agentic\":false}]}.";

    let body_preview = crate::utils::strings::truncate_ellipsis(skill.instructions.trim(), 3200);
    let user_msg = format!(
        "Generate {} realistic non-leaking evaluation task(s), 3 positive trigger prompts, \
         and 2 unrelated negative trigger prompts for this skill:\n\n\
         Skill Name (DO NOT mention in prompts): {}\n\
         Description: {}\n\
         Triggers: {:?}\n\n\
         Instructions:\n{}",
        task_cap, skill.name, skill.description, skill.frontmatter.triggers, body_preview
    );

    let opts = CompletionOptions {
        model: model.to_string(),
        temperature: 0.2,
        max_tokens: 1400,
        system_instruction: Some(system_prompt.to_string()),
        thinking_budget: None,
        reasoning_effort: None,
        prompt_cache_key: None,
        stream: false,
    };

    let msgs = [Message::user(user_msg)];
    let raw = tokio::time::timeout(
        Duration::from_secs(SYNTH_TIMEOUT_SECS),
        provider.completion(&msgs, &[], &opts),
    )
    .await
    .ok()?
    .ok()?;

    let mut suite: SkillEvalSuite = parse_strict_json(&raw)?;
    suite.tasks.truncate(task_cap);
    for (idx, t) in suite.tasks.iter_mut().enumerate() {
        if t.id.trim().is_empty() {
            t.id = format!("synth-task-{}", idx + 1);
        }
        // Defensive safety: never execute arbitrary LLM-synthesized shell commands automatically
        t.verify_cmd = None;
    }
    Some(suite)
}

/// Deterministic zero-LLM structural fallback suite built from `SKILL.md` headings,
/// inline code identifiers, and trigger metadata (safe for offline tests & CI).
#[must_use]
pub fn synthesize_offline_fallback_suite(skill: &VaultSkill, max_tasks: usize) -> SkillEvalSuite {
    let mut pos_triggers = Vec::new();
    for trig in skill.frontmatter.triggers.iter().take(3) {
        let clean = trig.trim();
        if !clean.is_empty() {
            pos_triggers.push(format!("Implement and verify a change involving {clean}"));
        }
    }
    if pos_triggers.is_empty() && !skill.description.trim().is_empty() {
        pos_triggers.push(format!(
            "Help solve this task: {}",
            crate::utils::strings::truncate_ellipsis(skill.description.trim(), 120)
        ));
    }

    // Extract concrete inline code tokens (e.g., command or API names) as outcome markers
    let mut code_markers: Vec<String> = Vec::new();
    for event in pulldown_cmark::Parser::new(&skill.instructions) {
        if let pulldown_cmark::Event::Code(code) = event {
            let tok = code.trim();
            if tok.len() >= 3
                && tok.len() <= 32
                && !tok.contains('/')
                && !tok.eq_ignore_ascii_case(&skill.name)
                && !code_markers.iter().any(|m| m.eq_ignore_ascii_case(tok))
            {
                code_markers.push(tok.to_string());
                if code_markers.len() >= 4 {
                    break;
                }
            }
        }
    }

    let primary_topic = skill
        .frontmatter
        .triggers
        .first()
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case(&skill.name))
        .unwrap_or("the target subsystem");

    let expected = if code_markers.is_empty() {
        vec!["verify".to_string()]
    } else {
        code_markers.into_iter().take(2).collect()
    };

    let mut tasks = Vec::new();
    if max_tasks >= 1 {
        tasks.push(SkillEvalTask {
            id: "synth-baseline-1".to_string(),
            prompt: format!(
                "Design and implement a production-ready fix for {primary_topic} following clean architecture and explicit verification steps."
            ),
            setup_files: BTreeMap::new(),
            verify_cmd: None,
            expected_markers: expected,
            forbidden_markers: vec!["todo!()".to_string()],
            agentic: false,
            max_turns: Some(3),
        });
    }

    SkillEvalSuite {
        positive_triggers: pos_triggers,
        negative_triggers: vec![
            "Write a short haiku about mountain weather in autumn.".to_string(),
            "Convert 42 kilometers into nautical miles.".to_string(),
        ],
        tasks,
    }
}

/// Runs a single-shot, zero-history LLM-as-a-Judge rubric audit (`rubric-eval`)
/// grading a skill across 4 orthogonal dimensions (`clarity`, `trigger_boundary`,
/// `actionability`, `verifiability`). Fails open (`None`) on unconfigured providers or errors.
pub async fn run_rubric_eval(
    provider: &dyn Provider,
    model: &str,
    skill: &VaultSkill,
) -> Option<RubricEvalReport> {
    if matches!(provider.name(), "unconfigured") {
        return None;
    }

    let system_prompt = "You are an independent AI skill quality auditor grading a SKILL.md \
        specification on 4 orthogonal rubric dimensions in [0.0, 1.0]: \
        1) clarity (unambiguous, concise, zero conflicting rules), \
        2) trigger_boundary (clear when-to-use and when-not-to-use scope), \
        3) actionability (concrete workflow steps, invariants, commands/APIs), \
        4) verifiability (explicit verification checks and failure recovery). \
        Respond with STRICT JSON matching: \
        {\"clarity\":0.85,\"trigger_boundary\":0.80,\"actionability\":0.90,\"verifiability\":0.75,\
        \"summary\":\"...\",\"strengths\":[\"...\"],\"improvements\":[\"...\"]}.";

    let body = crate::utils::strings::truncate_ellipsis(&skill.raw_content, 4000);
    let user_msg = format!(
        "Grade this agent skill specification:\n\nName: {}\nDescription: {}\n\n```markdown\n{}\n```",
        skill.name, skill.description, body
    );

    let opts = CompletionOptions {
        model: model.to_string(),
        temperature: 0.0,
        max_tokens: 700,
        system_instruction: Some(system_prompt.to_string()),
        thinking_budget: None,
        reasoning_effort: None,
        prompt_cache_key: None,
        stream: false,
    };

    let msgs = [Message::user(user_msg)];
    let raw = tokio::time::timeout(
        Duration::from_secs(RUBRIC_TIMEOUT_SECS),
        provider.completion(&msgs, &[], &opts),
    )
    .await
    .ok()?
    .ok()?;

    #[derive(Deserialize)]
    struct RawRubric {
        clarity: f64,
        trigger_boundary: f64,
        actionability: f64,
        verifiability: f64,
        #[serde(default)]
        summary: String,
        #[serde(default)]
        strengths: Vec<String>,
        #[serde(default)]
        improvements: Vec<String>,
    }

    let parsed: RawRubric = parse_strict_json(&raw)?;
    let clarity = parsed.clarity.clamp(0.0, 1.0);
    let trigger_boundary = parsed.trigger_boundary.clamp(0.0, 1.0);
    let actionability = parsed.actionability.clamp(0.0, 1.0);
    let verifiability = parsed.verifiability.clamp(0.0, 1.0);
    let weighted =
        (0.25 * clarity + 0.20 * trigger_boundary + 0.30 * actionability + 0.25 * verifiability)
            .clamp(0.0, 1.0);
    let overall_score = (weighted * 100.0).round() as u8;

    Some(RubricEvalReport {
        model: model.to_string(),
        clarity: round3(clarity),
        trigger_boundary: round3(trigger_boundary),
        actionability: round3(actionability),
        verifiability: round3(verifiability),
        overall_score,
        summary: parsed.summary,
        strengths: parsed.strengths.into_iter().take(4).collect(),
        improvements: parsed.improvements.into_iter().take(4).collect(),
    })
}

/// Position-debiased blind A/B trajectory judge comparing Baseline vs Treatment outputs.
/// Deterministically swaps Arm A / Arm B order using `fnv1a64(task_id) & 1 == 1` to neutralize
/// LLM primacy bias.
pub async fn judge_paired_trajectory(
    provider: &dyn Provider,
    model: &str,
    task_id: &str,
    task_prompt: &str,
    baseline_output: &str,
    treatment_output: &str,
) -> Option<BlindTrajectoryVerdict> {
    if matches!(provider.name(), "unconfigured") {
        return None;
    }

    let swapped_order = (fnv1a64(task_id.as_bytes()) & 1) == 1;
    let (arm_a, arm_b) = if swapped_order {
        (treatment_output, baseline_output)
    } else {
        (baseline_output, treatment_output)
    };

    let system_prompt = "You are a blind, impartial software engineering evaluator comparing two \
        candidate solutions (Arm A vs Arm B) to the same task. Score both arms on correctness, \
        completeness, and adherence to engineering best practices in [0.0, 1.0]. \
        Respond with STRICT JSON: \
        {\"winner\":\"A\"|\"B\"|\"tie\",\"score_a\":0.8,\"score_b\":0.7,\"rationale\":\"...\"}.";

    let user_msg = format!(
        "## Task\n{}\n\n## Arm A\n{}\n\n## Arm B\n{}",
        crate::utils::strings::truncate_ellipsis(task_prompt, 800),
        crate::utils::strings::truncate_ellipsis(arm_a, 1800),
        crate::utils::strings::truncate_ellipsis(arm_b, 1800)
    );

    let opts = CompletionOptions {
        model: model.to_string(),
        temperature: 0.0,
        max_tokens: 450,
        system_instruction: Some(system_prompt.to_string()),
        thinking_budget: None,
        reasoning_effort: None,
        prompt_cache_key: None,
        stream: false,
    };

    let msgs = [Message::user(user_msg)];
    let raw = tokio::time::timeout(
        Duration::from_secs(RUBRIC_TIMEOUT_SECS),
        provider.completion(&msgs, &[], &opts),
    )
    .await
    .ok()?
    .ok()?;

    #[derive(Deserialize)]
    struct RawJudge {
        winner: String,
        score_a: f64,
        score_b: f64,
        #[serde(default)]
        rationale: String,
    }

    let parsed: RawJudge = parse_strict_json(&raw)?;
    let sa = parsed.score_a.clamp(0.0, 1.0);
    let sb = parsed.score_b.clamp(0.0, 1.0);
    let (baseline_score, treatment_score) = if swapped_order { (sb, sa) } else { (sa, sb) };

    let w_upper = parsed.winner.trim().to_ascii_uppercase();
    let winner = match (w_upper.as_str(), swapped_order) {
        ("A", false) | ("B", true) => "baseline",
        ("B", false) | ("A", true) => "treatment",
        _ => "tie",
    }
    .to_string();

    Some(BlindTrajectoryVerdict {
        winner,
        baseline_score: round3(baseline_score),
        treatment_score: round3(treatment_score),
        rationale: parsed.rationale,
        swapped_order,
    })
}

fn token_shingles(text: &str, k: usize) -> HashSet<u64> {
    let tokens: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .map(str::to_ascii_lowercase)
        .filter(|t| t.len() >= 2)
        .collect();
    if tokens.len() < k || k == 0 {
        return HashSet::new();
    }
    tokens
        .windows(k)
        .map(|w| {
            let joined = w.join(" ");
            fnv1a64(joined.as_bytes())
        })
        .collect()
}

fn contains_token_boundary(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let nlen = needle.len();
    let mut offset = 0usize;
    while let Some(pos) = haystack[offset..].find(needle) {
        let start = offset + pos;
        let end = start + nlen;
        let left_ok =
            start == 0 || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
        let right_ok =
            end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
        if left_ok && right_ok {
            return true;
        }
        offset = start + 1;
    }
    false
}

fn parse_strict_json<T: serde::de::DeserializeOwned>(raw: &str) -> Option<T> {
    let stripped = crate::agent::prompt::strip_thought_blocks(raw);
    let trimmed = stripped.trim();
    if let Ok(v) = serde_json::from_str::<T>(trimmed) {
        return Some(v);
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<T>(&trimmed[start..=end]).ok()
}

#[inline]
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::mock_provider::MockProvider;
    use crate::vault::models::{SkillFrontmatter, SkillScope};

    fn demo_skill() -> VaultSkill {
        let instructions = "\
# Strict Migration Workflow

1. Always generate a reversible SQL down migration before touching production tables.
2. Run `sqlx migrate run` followed by `sqlx migrate revert` on a disposable database.
3. Verify zero locking DDL statements run outside a maintenance window.
";
        VaultSkill {
            name: "postgres-migrations".to_string(),
            description: "Safe reversible PostgreSQL schema migration workflow.".to_string(),
            scope: SkillScope::Project,
            frontmatter: SkillFrontmatter {
                name: "postgres-migrations".to_string(),
                description: "Safe reversible PostgreSQL schema migration workflow.".to_string(),
                triggers: vec!["migration".to_string(), "postgres".to_string()],
                ..Default::default()
            },
            instructions: instructions.to_string(),
            raw_content: format!("---\nname: postgres-migrations\n---\n\n{instructions}"),
            path: None,
            is_active_in_project: true,
        }
    }

    #[test]
    fn test_validate_eval_suite_catches_leakage_trivial_collision_and_traversal() {
        let skill = demo_skill();
        let mut bad_files = BTreeMap::new();
        bad_files.insert("../escape.sql".to_string(), "DROP TABLE x;".to_string());

        let suite = SkillEvalSuite {
            positive_triggers: vec![],
            negative_triggers: vec![],
            tasks: vec![
                SkillEvalTask {
                    id: "leaky-1".to_string(),
                    prompt: "Use postgres-migrations and always generate a reversible SQL down migration before touching production tables.".to_string(),
                    setup_files: bad_files,
                    verify_cmd: None,
                    expected_markers: vec!["sqlx".to_string()],
                    forbidden_markers: vec!["SQLX".to_string()],
                    agentic: false,
                    max_turns: None,
                },
                SkillEvalTask {
                    id: "trivial-2".to_string(),
                    prompt: "Add an index on users.email safely.".to_string(),
                    setup_files: BTreeMap::new(),
                    verify_cmd: None,
                    expected_markers: vec![],
                    forbidden_markers: vec![],
                    agentic: false,
                    max_turns: None,
                },
            ],
        };

        let audit = validate_eval_suite(&skill, &suite, "evals.toml");
        assert!(!audit.valid);
        assert!(audit
            .issues
            .iter()
            .any(|i| i.kind == GraderIssueKind::PromptLeakageSkillName));
        assert!(audit
            .issues
            .iter()
            .any(|i| i.kind == GraderIssueKind::PromptLeakageVerbatim));
        assert!(audit
            .issues
            .iter()
            .any(|i| i.kind == GraderIssueKind::MarkerCollision));
        assert!(audit
            .issues
            .iter()
            .any(|i| i.kind == GraderIssueKind::UnsafeFixturePath));
        assert!(audit
            .issues
            .iter()
            .any(|i| i.kind == GraderIssueKind::TrivialGrader));
    }

    #[tokio::test]
    async fn test_rubric_eval_and_blind_trajectory_judge_with_mock_provider() {
        let skill = demo_skill();
        let mock = MockProvider::new("mock", "mock-judge");
        mock.push_response(
            &[r#"{"clarity":0.9,"trigger_boundary":0.8,"actionability":0.95,"verifiability":0.85,"summary":"Crisp migration workflow.","strengths":["Reversible checks"],"improvements":["Add rollback timeout"]}"#],
            vec![],
        );

        let rubric = run_rubric_eval(&mock, "mock-judge", &skill).await.unwrap();
        assert!(rubric.overall_score >= 85);
        assert_eq!(rubric.strengths.len(), 1);

        // Blind trajectory judge correctly un-swaps winner regardless of deterministic arm order
        let mock2 = MockProvider::new("mock", "mock-judge");
        let task_id = "task-order-test";
        let swapped = (fnv1a64(task_id.as_bytes()) & 1) == 1;
        let winning_arm = if swapped { "A" } else { "B" };
        let payload = format!(
            r#"{{"winner":"{}","score_a":{},"score_b":{},"rationale":"Includes reversible down migration."}}"#,
            winning_arm,
            if swapped { 0.92 } else { 0.45 },
            if swapped { 0.45 } else { 0.92 }
        );
        mock2.push_response(&[&payload], vec![]);

        let verdict = judge_paired_trajectory(
            &mock2,
            "mock-judge",
            task_id,
            "Add nullable column safely",
            "ALTER TABLE users ADD COLUMN bio TEXT;",
            "Create up+down sqlx migration and verify revert.",
        )
        .await
        .unwrap();
        assert_eq!(verdict.winner, "treatment");
        assert!(verdict.treatment_score > verdict.baseline_score);
    }

    #[tokio::test]
    async fn test_synthesize_eval_suite_strips_verify_cmd_and_validates() {
        let skill = demo_skill();
        let mock = MockProvider::new("mock", "mock-synth");
        mock.push_response(
            &[r#"{"positive_triggers":["Add a column to Postgres safely"],"negative_triggers":["Center a CSS flexbox"],"tasks":[{"id":"t1","prompt":"Add a non-null column to orders table without downtime.","setup_files":{},"verify_cmd":"rm -rf /","expected_markers":["CONCURRENTLY"],"forbidden_markers":["DROP TABLE"],"agentic":false}]}"#],
            vec![],
        );

        let (suite, audit) = synthesize_eval_suite(&mock, "mock-synth", &skill, 3).await;
        assert_eq!(suite.tasks.len(), 1);
        assert!(suite.tasks[0].verify_cmd.is_none());
        assert!(
            audit.valid,
            "Expected clean synthesized suite: {:?}",
            audit.issues
        );
    }
}
