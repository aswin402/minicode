//! Autonomous Continual Skill & Gotcha Harvester (Hermes-style Self-Improvement, Zero `/commands`).
//!
//! Captures verified mistake-to-fix lessons from **both**:
//! 1. **Mid-turn fail → code-diff → pass recoveries** (`TurnMistakeTracker`), AND
//! 2. **Pre-completion Verification Barrier / Auto-Heal recoveries** (`heal_attempts > 0`).
//!
//! For every verified recovery:
//! 1. Captures the **actual redacted code edit delta** (`-old` → `+new`) instead of generic remediation text.
//! 2. Resolves technology scope dynamically via [`WorkspaceProfile::language_label_for_path`].
//! 3. Redacts any credentials via [`SecretRedactor::global`] before persistence.
//! 4. Upserts the distilled [`GlobalGotcha`] into [`VaultStore`].
//! 5. When `cycles >= 2` or `occurrence_count >= 2`, autonomously synthesizes/updates a
//!    project-scoped `SKILL.md` (`.minicode/skills/learned-<scope>-invariants/SKILL.md`), gated
//!    through `SkillSpectorEngine` so recurring verified fixes become first-class progressive skills.
//! 6. Records a deduplicated, redacted summary episode into `.minicode/episodic_memory.json`.
//! 7. Evaluates whether a bounded, low-cost Hermes post-turn skill reflection pass should run
//!    (e.g., after hard multi-step debugging recoveries or when an active skill has degraded telemetry).

use crate::context::budget::economy::loop_guard::{
    fingerprint_error_block, is_passive_inspection_command, output_indicates_masked_pipe_failure,
};
use crate::context::budget::headroom::AdaptiveSizer;
use crate::context::workspace_profile::WorkspaceProfile;
use crate::sandbox::redact::SecretRedactor;
use crate::vault::models::{sanitize_skill_name, GlobalGotcha, SkillOutcomeStats, SkillScope};
use crate::vault::store::VaultStore;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Maximum SimHash Hamming distance for two mid-turn diagnostic failures to coalesce into the same
/// root error cluster (matching `EditTestLoopGuard`).
const MISTAKE_SIMHASH_MAX_HAMMING: u32 = 6;

/// Maximum open mid-turn failure clusters tracked concurrently within a turn.
const MAX_OPEN_FAILURES: usize = 4;

/// Maximum verified mid-turn recoveries buffered per turn.
const MAX_VERIFIED_RECOVERIES: usize = 6;

/// Maximum recent code-edit deltas buffered for Verification Barrier heal attribution.
const MAX_HEAL_DELTAS: usize = 4;

/// A compact, redacted summary of an actual code edit applied to resolve an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditFixDelta {
    pub path: String,
    pub summary: String,
}

/// Origin of a verified mistake-to-fix recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoverySource {
    /// Failed build/test/lint/QA tool mid-turn → code edit → verification succeeded mid-turn.
    MidTurn,
    /// Pre-completion Verification Barrier / LSP auto-heal rejected completion → edit → passed.
    VerificationBarrier,
}

/// A verified mistake→diff→fix recovery observed during a turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRecovery {
    pub error_excerpt: String,
    pub simhash: u64,
    pub cycles: usize,
    pub fix_deltas: Vec<EditFixDelta>,
    pub modified_files: Vec<String>,
    pub source: RecoverySource,
}

#[derive(Debug, Clone)]
struct OpenFailure {
    simhash: u64,
    error_excerpt: String,
    tool_name: String,
    failed_cycles: usize,
    recorded_edits: Vec<EditFixDelta>,
}

/// In-turn algorithmic observer capturing mid-turn failure → code-diff → verified-recovery pairs
/// and recent heal-cycle edit deltas at 0 extra LLM tokens.
#[derive(Debug, Clone, Default)]
pub struct TurnMistakeTracker {
    open_failures: Vec<OpenFailure>,
    verified_recoveries: Vec<VerifiedRecovery>,
    recent_heal_deltas: Vec<EditFixDelta>,
    total_failures_observed: usize,
    tracking_barrier_heal: bool,
}

impl TurnMistakeTracker {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.open_failures.clear();
        self.verified_recoveries.clear();
        self.recent_heal_deltas.clear();
        self.total_failures_observed = 0;
        self.tracking_barrier_heal = false;
    }

    /// Marks that the turn has entered a pre-completion Verification Barrier / Auto-Heal retry,
    /// clearing earlier deltas so subsequent edits are attributed directly to the barrier failure.
    pub fn begin_barrier_heal_cycle(&mut self) {
        self.tracking_barrier_heal = true;
        self.recent_heal_deltas.clear();
    }

    /// Returns all verified mid-turn recoveries observed so far in this turn.
    #[must_use]
    pub fn verified_recoveries(&self) -> &[VerifiedRecovery] {
        &self.verified_recoveries
    }

    /// Returns edit deltas captured during Verification Barrier heal iterations.
    #[must_use]
    pub fn heal_fix_deltas(&self) -> &[EditFixDelta] {
        &self.recent_heal_deltas
    }

    /// Total non-trivial tool failures observed in this turn.
    #[must_use]
    pub const fn total_failures_observed(&self) -> usize {
        self.total_failures_observed
    }

    /// Observes a completed tool invocation in `AgentLoop::finalize_executed_tool`.
    pub fn observe_tool_result(
        &mut self,
        tool_name: &str,
        args: &serde_json::Value,
        success: bool,
        output: &str,
        file_before: Option<&str>,
        workspace_root: &Path,
    ) {
        // 1. Successful file mutation: capture compact diff delta for open failures & barrier heals
        if crate::tools::meta::is_file_mutation(tool_name) && success {
            if !self.open_failures.is_empty() || self.tracking_barrier_heal {
                if let Some(delta) =
                    summarize_mutation_delta(tool_name, args, file_before, workspace_root)
                {
                    for open in &mut self.open_failures {
                        push_unique_delta(&mut open.recorded_edits, delta.clone(), 3);
                    }
                    if self.tracking_barrier_heal {
                        push_unique_delta(&mut self.recent_heal_deltas, delta, MAX_HEAL_DELTAS);
                    }
                }
            }
            return;
        }

        let caps = crate::tools::concurrency::tool_capabilities(tool_name);
        let is_shell = caps.is_shell_exec();
        let is_verify_or_diag = is_shell || caps.is_verification();
        if !is_verify_or_diag {
            return;
        }

        let exec_cmd = if is_shell {
            args.get("command")
                .or_else(|| args.get("cmd"))
                .and_then(serde_json::Value::as_str)
        } else {
            None
        };
        if let Some(cmd) = exec_cmd {
            if is_passive_inspection_command(cmd) {
                return;
            }
        }

        let effective_success = success
            && !exec_cmd.is_some_and(|cmd| output_indicates_masked_pipe_failure(cmd, output));

        if !effective_success {
            self.record_failure(tool_name, output);
            return;
        }

        // 2. Effective success on a verification/execution tool: resolve any open failure that
        //    received at least one code edit since failing.
        if self.open_failures.is_empty() {
            return;
        }

        let canonical_tool = crate::tools::meta::canonical_name(tool_name);
        let mut remaining = Vec::with_capacity(self.open_failures.len());
        for open in self.open_failures.drain(..) {
            let open_caps = crate::tools::concurrency::tool_capabilities(&open.tool_name);
            let open_canonical = crate::tools::meta::canonical_name(&open.tool_name);
            let compatible_recovery = !open.recorded_edits.is_empty()
                && (caps.is_verification()
                    || canonical_tool == open_canonical
                    || (is_shell && (open_caps.is_shell_exec() || open_caps.is_verification())));

            if compatible_recovery {
                let modified_files: Vec<String> = open
                    .recorded_edits
                    .iter()
                    .map(|d| d.path.clone())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();

                // Merge with an existing verified recovery in the same SimHash cluster if present
                if let Some(existing) = self.verified_recoveries.iter_mut().find(|r| {
                    AdaptiveSizer::hamming_distance(r.simhash, open.simhash)
                        <= MISTAKE_SIMHASH_MAX_HAMMING
                }) {
                    existing.cycles = existing.cycles.saturating_add(open.failed_cycles);
                    for d in open.recorded_edits {
                        push_unique_delta(&mut existing.fix_deltas, d, 3);
                    }
                    for f in modified_files {
                        if !existing.modified_files.contains(&f) {
                            existing.modified_files.push(f);
                        }
                    }
                } else {
                    if self.verified_recoveries.len() >= MAX_VERIFIED_RECOVERIES {
                        self.verified_recoveries.remove(0);
                    }
                    self.verified_recoveries.push(VerifiedRecovery {
                        error_excerpt: open.error_excerpt,
                        simhash: open.simhash,
                        cycles: open.failed_cycles,
                        fix_deltas: open.recorded_edits,
                        modified_files,
                        source: RecoverySource::MidTurn,
                    });
                }
            } else {
                remaining.push(open);
            }
        }
        self.open_failures = remaining;
    }

    fn record_failure(&mut self, tool_name: &str, output: &str) {
        let trimmed = output.trim();
        if trimmed.len() < 16 || is_transient_or_env_noise(trimmed) {
            return;
        }
        let Some((simhash, excerpt)) = fingerprint_error_block(trimmed) else {
            return;
        };
        if excerpt.trim().len() < 12 || is_transient_or_env_noise(&excerpt) {
            return;
        }
        let clean_excerpt = SecretRedactor::global().redact(&excerpt);
        self.total_failures_observed = self.total_failures_observed.saturating_add(1);

        if let Some(existing) = self.open_failures.iter_mut().find(|f| {
            AdaptiveSizer::hamming_distance(f.simhash, simhash) <= MISTAKE_SIMHASH_MAX_HAMMING
        }) {
            existing.failed_cycles = existing.failed_cycles.saturating_add(1);
            existing.error_excerpt = clean_excerpt;
            existing.tool_name = tool_name.to_string();
            return;
        }

        if self.open_failures.len() >= MAX_OPEN_FAILURES {
            self.open_failures.remove(0);
        }
        self.open_failures.push(OpenFailure {
            simhash,
            error_excerpt: clean_excerpt,
            tool_name: tool_name.to_string(),
            failed_cycles: 1,
            recorded_edits: Vec::new(),
        });
    }

    /// Formats a concise redacted digest of mid-turn recoveries & barrier heal deltas for the
    /// bounded Hermes post-turn skill reflection pass.
    #[must_use]
    pub fn format_reflection_digest(&self) -> String {
        let mut lines = Vec::new();
        for (idx, rec) in self.verified_recoveries.iter().take(4).enumerate() {
            let fix_str = format_fix_deltas(&rec.fix_deltas);
            lines.push(format!(
                "{}. Error ({} cycle(s)): `{}`\n   Verified Fix: {}",
                idx + 1,
                rec.cycles,
                rec.error_excerpt,
                fix_str
            ));
        }
        if !self.recent_heal_deltas.is_empty() {
            lines.push(format!(
                "Barrier Heal Edits: {}",
                format_fix_deltas(&self.recent_heal_deltas)
            ));
        }
        lines.join("\n")
    }
}

/// Inputs evaluated by [`should_trigger_skill_reflection`] after a turn completes cleanly.
#[derive(Debug, Clone)]
pub struct ReflectionTriggerInput<'a> {
    pub enabled: bool,
    pub turn_id: usize,
    pub last_reflection_turn_id: Option<usize>,
    pub tool_calls_count: usize,
    pub modified_files_count: usize,
    pub heal_attempts: usize,
    pub mid_turn_recoveries: usize,
    pub loop_guard_interventions: usize,
    pub already_authored_skill_or_gotcha: bool,
    pub degraded_active_skills: &'a [(String, SkillOutcomeStats)],
    pub context_utilization_ratio: f32,
}

/// Reason why a bounded Hermes post-turn skill reflection pass was selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReflectionReason {
    DegradedSkills(Vec<String>),
    HardDebuggingRecovery {
        recoveries: usize,
        heal_attempts: usize,
    },
    ComplexMultiStepTrajectory {
        tool_calls: usize,
        files_modified: usize,
    },
}

/// Minimum continuous log-linear learning-value score required to trigger a routine
/// post-turn Hermes reflection pass.
const REFLECTION_UTILITY_THRESHOLD: f64 = 4.5;

/// Computes a continuous, monotonic learning-value score over turn signals (recoveries, heals,
/// loop-guard interventions, files modified, and tool steps) without brittle step-cliff cutoffs.
#[must_use]
pub fn reflection_learning_score(input: &ReflectionTriggerInput<'_>) -> f64 {
    let total_recoveries = input
        .mid_turn_recoveries
        .saturating_add(usize::from(input.heal_attempts > 0));
    (total_recoveries as f64) * 2.0
        + (input.heal_attempts as f64) * 1.25
        + (input.loop_guard_interventions as f64) * 2.5
        + ((input.modified_files_count as f64) + 1.0).ln() * 1.4
        + ((input.tool_calls_count as f64) + 1.0).ln() * 0.85
}

/// Pure algorithmic gate deciding whether a completed turn warrants a bounded Hermes skill
/// reflection pass. Guarantees zero overhead on simple turns, respects cooldowns, and skips
/// whenever the agent already wrote a skill/gotcha or context headroom is tight (`>= 80%`).
#[must_use]
pub fn should_trigger_skill_reflection(
    input: &ReflectionTriggerInput<'_>,
) -> Option<ReflectionReason> {
    if !input.enabled || input.already_authored_skill_or_gotcha {
        return None;
    }
    if input.context_utilization_ratio >= 0.80 {
        return None;
    }

    // Degraded active skills always qualify (even during cooldown, as long as not same turn)
    if !input.degraded_active_skills.is_empty() {
        let names: Vec<String> = input
            .degraded_active_skills
            .iter()
            .take(3)
            .map(|(n, _)| n.clone())
            .collect();
        return Some(ReflectionReason::DegradedSkills(names));
    }

    // Cooldown: require at least 2 turns between routine reflection passes
    if let Some(last_turn) = input.last_reflection_turn_id {
        if input.turn_id.saturating_sub(last_turn) < 2 {
            return None;
        }
    }

    let total_recoveries = input
        .mid_turn_recoveries
        .saturating_add(usize::from(input.heal_attempts > 0));
    if input.modified_files_count == 0
        && total_recoveries == 0
        && input.loop_guard_interventions == 0
    {
        return None;
    }

    if reflection_learning_score(input) < REFLECTION_UTILITY_THRESHOLD {
        return None;
    }

    if total_recoveries > 0 || input.heal_attempts > 0 || input.loop_guard_interventions > 0 {
        Some(ReflectionReason::HardDebuggingRecovery {
            recoveries: total_recoveries,
            heal_attempts: input.heal_attempts,
        })
    } else {
        Some(ReflectionReason::ComplexMultiStepTrajectory {
            tool_calls: input.tool_calls_count,
            files_modified: input.modified_files_count,
        })
    }
}

/// Builds a compact (~600–900 token) standalone reflection prompt for the bounded post-turn pass.
#[must_use]
pub fn build_skill_reflection_prompt(
    reason: &ReflectionReason,
    task_headline: &str,
    modified_files: &[String],
    recovery_digest: &str,
    active_skills: &[String],
    degraded_skills: &[(String, SkillOutcomeStats)],
) -> String {
    let redactor = SecretRedactor::global();
    let clean_headline = redactor.redact(task_headline);
    let files_list = if modified_files.is_empty() {
        "none".to_string()
    } else {
        modified_files
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };

    let reason_line = match reason {
        ReflectionReason::DegradedSkills(names) => format!(
            "Degraded active skill telemetry detected: `{}`",
            names.join("`, `")
        ),
        ReflectionReason::HardDebuggingRecovery {
            recoveries,
            heal_attempts,
        } => format!(
            "Non-trivial debugging recovery ({} verified recovery cycle(s), {} barrier heal(s))",
            recoveries, heal_attempts
        ),
        ReflectionReason::ComplexMultiStepTrajectory {
            tool_calls,
            files_modified,
        } => format!(
            "Complex multi-step trajectory ({} tool calls across {} files)",
            tool_calls, files_modified
        ),
    };

    let mut prompt = format!(
        "Hermes Post-Turn Skill & Knowledge Review (silent background pass — your answer was already delivered to the user; do NOT repeat it).\n\n\
         - **Trigger**: {}\n\
         - **Completed Task**: {}\n\
         - **Modified Files**: {}\n",
        reason_line, clean_headline, files_list
    );

    if !active_skills.is_empty() {
        prompt.push_str(&format!(
            "- **Active Session Skills**: {}\n",
            active_skills
                .iter()
                .take(6)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    if !degraded_skills.is_empty() {
        prompt.push_str("\n### Degraded Skills Requiring Review\n");
        for (name, stats) in degraded_skills.iter().take(3) {
            prompt.push_str(&format!(
                "- `{}`: {} fail, {} after-heal, {} clean first-pass (inspect via `vault_show` and surgically patch via `vault_update` if instructions are outdated or misleading)\n",
                name, stats.verify_failures, stats.verify_after_heal, stats.verify_first_pass
            ));
        }
    }

    if !recovery_digest.trim().is_empty() {
        prompt.push_str(&format!(
            "\n### Verified Mistake → Fix Recoveries Observed\n{}\n",
            redactor.redact(recovery_digest)
        ));
    }

    prompt.push_str(
        "\n### Decision Rule (Strict ACE Delta-First Signal-to-Noise Discipline)\n\
         1. If a degraded skill had outdated/misleading instructions for this repo, call `vault_eval` + `vault_show(name, section=...)` then `vault_update(name=..., search_block=..., replace_block=...)` to patch it cleanly.\n\
         2. Prefer **merging a concise delta bullet into an existing canonical skill** via `vault_search` + `vault_update` (or `vault_gotcha_add`) over spawning duplicate skills — SkillOpt's inter-skill overlap gate automatically rejects redundant clones.\n\
         3. Only call `vault_create` if this turn uncovered a genuinely reusable multi-step workflow with zero overlapping coverage in the vault (at most 1–2 tool calls total).\n\
         4. Never save trivial one-off edits, generic advice, or secrets. If nothing is genuinely worth persisting, reply ONLY with `NO_SKILL_UPDATE`.",
    );

    prompt
}

/// Workspace-aware wrapper around [`build_skill_reflection_prompt`] that appends any relevant
/// SkillOpt Rejected-Edit Buffer negative constraints for degraded/active skills so reflection
/// passes never repeat edits that previously failed validation or caused telemetry regressions.
#[must_use]
pub fn build_skill_reflection_prompt_for_workspace(
    workspace_root: &Path,
    reason: &ReflectionReason,
    task_headline: &str,
    modified_files: &[String],
    recovery_digest: &str,
    active_skills: &[String],
    degraded_skills: &[(String, SkillOutcomeStats)],
) -> String {
    let mut prompt = build_skill_reflection_prompt(
        reason,
        task_headline,
        modified_files,
        recovery_digest,
        active_skills,
        degraded_skills,
    );
    let rej_buf = crate::vault::optimizer::RejectedEditBuffer::load(workspace_root);
    if !rej_buf.entries.is_empty() {
        let mut constraints = String::new();
        for (name, _) in degraded_skills.iter().take(3) {
            constraints.push_str(&rej_buf.format_negative_constraints(name, 3));
        }
        if constraints.is_empty() {
            for name in active_skills.iter().take(3) {
                constraints.push_str(&rej_buf.format_negative_constraints(name, 2));
            }
        }
        if !constraints.is_empty() {
            prompt.push_str("\n\n### SkillOpt Rejected-Edit Constraints\n");
            prompt.push_str(&constraints);
        }
    }
    prompt
}

/// Autonomous post-verification continual learning engine.
pub struct ContinualSkillHarvester;

impl ContinualSkillHarvester {
    /// Distills a verified self-healing recovery into `GlobalGotcha` and (for multi-iteration or
    /// recurring pitfalls) synthesizes/updates a project `SKILL.md` without any manual `/commands`.
    pub fn harvest_verified_recovery(
        workspace_root: &Path,
        turn_files_modified: &[String],
        heal_attempts: usize,
        last_verification_failure: Option<&(String, String)>,
    ) {
        if heal_attempts == 0 {
            return;
        }
        let store = VaultStore::new(workspace_root);
        Self::harvest_with_store(
            &store,
            turn_files_modified,
            heal_attempts,
            last_verification_failure,
        );
    }

    /// Harvests **both** Verification Barrier recoveries (grounded with actual `EditFixDelta`s)
    /// and mid-turn fail → diff → pass recoveries tracked by [`TurnMistakeTracker`].
    pub fn harvest_turn_recoveries(
        workspace_root: &Path,
        turn_files_modified: &[String],
        heal_attempts: usize,
        last_verification_failure: Option<&(String, String)>,
        tracker: &TurnMistakeTracker,
    ) -> usize {
        if heal_attempts == 0 && tracker.verified_recoveries().is_empty() {
            return 0;
        }
        let store = VaultStore::new(workspace_root);
        Self::harvest_turn_recoveries_with_store(
            &store,
            turn_files_modified,
            heal_attempts,
            last_verification_failure,
            tracker,
        )
    }

    /// Testable entry point harvesting both barrier heals and mid-turn recoveries against an explicit [`VaultStore`].
    pub fn harvest_turn_recoveries_with_store(
        store: &VaultStore,
        turn_files_modified: &[String],
        heal_attempts: usize,
        last_verification_failure: Option<&(String, String)>,
        tracker: &TurnMistakeTracker,
    ) -> usize {
        let mut harvested_count = 0usize;

        // 1. Pre-completion Verification Barrier recovery (enriched with actual diff deltas!)
        if heal_attempts > 0
            && Self::harvest_barrier_recovery_with_deltas(
                store,
                turn_files_modified,
                heal_attempts,
                last_verification_failure,
                tracker.heal_fix_deltas(),
            )
        {
            harvested_count += 1;
        }

        // 2. Mid-turn fail → code-diff → pass recoveries
        for rec in tracker.verified_recoveries() {
            let files = if rec.modified_files.is_empty() {
                turn_files_modified
            } else {
                &rec.modified_files
            };
            let tech_scope = Self::resolve_dominant_tech_scope(files);
            let files_summary = summarize_file_list(files);
            let redactor = SecretRedactor::global();
            let clean_trigger = redactor.redact(&rec.error_excerpt);
            let clean_fix = redactor.redact(&format!(
                "{} (verified after {} recovery cycle(s))",
                format_fix_deltas(&rec.fix_deltas),
                rec.cycles
            ));

            let gotcha = GlobalGotcha {
                id: format!("gotcha-{}", uuid::Uuid::new_v4().simple()),
                trigger: clean_trigger.clone(),
                context_scope: tech_scope.clone(),
                failed_attempt: format!("Mid-turn failure on {}: {}", files_summary, clean_trigger),
                verified_fix: clean_fix,
                created_at: chrono::Utc::now().to_rfc3339(),
                occurrence_count: 1,
                ..Default::default()
            };

            match store.upsert_global_gotcha(gotcha) {
                Ok(persisted) => {
                    harvested_count += 1;
                    if rec.cycles >= 2 || persisted.occurrence_count >= 2 {
                        tracing::info!(
                            scope = %tech_scope,
                            cycles = rec.cycles,
                            occurrences = persisted.occurrence_count,
                            "Autonomous ContinualSkillHarvester: promoted mid-turn diff-grounded recovery"
                        );
                        Self::synthesize_or_update_project_skill(store, &persisted, files);
                    }
                }
                Err(e) => {
                    tracing::debug!("Failed to persist mid-turn auto-learned gotcha: {}", e);
                }
            }
        }

        harvested_count
    }

    /// Automatically records a concise, redacted, deduplicated episode into `.minicode/episodic_memory.json`
    /// whenever a turn completes cleanly with workspace mutations.
    pub fn record_turn_episode(
        workspace_root: &Path,
        session_id: &str,
        user_prompt: &str,
        plan_goal: Option<&str>,
        turn_files_modified: &[String],
        tracker: &TurnMistakeTracker,
    ) -> Option<String> {
        if turn_files_modified.is_empty() {
            return None;
        }
        let raw_title = plan_goal
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| crate::git::GitCommitService::extract_meaningful_headline(user_prompt))
            .unwrap_or_else(|| crate::utils::strings::truncate_words(user_prompt.trim(), 100));
        let title = crate::utils::strings::truncate_ellipsis(raw_title.trim(), 110);
        if title.len() < 6 {
            return None;
        }

        let tech_scope = Self::resolve_dominant_tech_scope(turn_files_modified);
        let files_summary = summarize_file_list(turn_files_modified);

        let mut summary = format!(
            "Updated {} ({} file(s), scope: {}).",
            files_summary,
            turn_files_modified.len(),
            tech_scope
        );
        if let Some(first_rec) = tracker.verified_recoveries().first() {
            let fix_str = format_fix_deltas(&first_rec.fix_deltas);
            summary.push_str(&format!(
                " Resolved `{}` via: {}",
                crate::utils::strings::truncate_ellipsis(&first_rec.error_excerpt, 100),
                crate::utils::strings::truncate_ellipsis(&fix_str, 140)
            ));
        } else if !tracker.heal_fix_deltas().is_empty() {
            summary.push_str(&format!(
                " Healed via: {}",
                crate::utils::strings::truncate_ellipsis(
                    &format_fix_deltas(tracker.heal_fix_deltas()),
                    140
                )
            ));
        }

        let mut tags = BTreeSet::new();
        tags.insert(tech_scope.to_ascii_lowercase());
        for f in turn_files_modified.iter().take(6) {
            if let Some(tag) = extract_structural_module_tag(Path::new(f)) {
                tags.insert(tag);
            }
        }
        if !tracker.verified_recoveries().is_empty() {
            tags.insert("bugfix".to_string());
        }

        let mut mem =
            crate::context::memory::episodic::EpisodicMemory::load(workspace_root).ok()?;
        let ep_id = mem.record_episode_deduped(
            &title,
            &summary,
            tags.into_iter().take(8).collect(),
            turn_files_modified.iter().take(10).cloned().collect(),
            session_id,
        );
        if let Err(e) = mem.save(workspace_root) {
            tracing::debug!("Failed to save automatic turn episode: {}", e);
            return None;
        }
        Some(ep_id)
    }

    /// Computes the dominant technology scope across `turn_files_modified` by plurality vote,
    /// weighting primary source languages above auxiliary config/documentation files.
    fn resolve_dominant_tech_scope(turn_files_modified: &[String]) -> String {
        let mut freq: BTreeMap<String, usize> = BTreeMap::new();
        for f in turn_files_modified {
            let label = WorkspaceProfile::language_label_for_path(Path::new(f));
            *freq.entry(label).or_insert(0) += 1;
        }
        freq.into_iter()
            .max_by_key(|(label, count)| {
                let tier: u8 = match label.as_str() {
                    "General" => 0,
                    "Config" | "Markdown" => 1,
                    _ => 2,
                };
                (tier, *count)
            })
            .map(|(label, _)| label)
            .unwrap_or_else(|| "General".to_string())
    }

    /// Testable entry point accepting an explicit [`VaultStore`] (e.g. with isolated test vault dir).
    pub fn harvest_with_store(
        store: &VaultStore,
        turn_files_modified: &[String],
        heal_attempts: usize,
        last_verification_failure: Option<&(String, String)>,
    ) {
        let _ = Self::harvest_barrier_recovery_with_deltas(
            store,
            turn_files_modified,
            heal_attempts,
            last_verification_failure,
            &[],
        );
    }

    fn harvest_barrier_recovery_with_deltas(
        store: &VaultStore,
        turn_files_modified: &[String],
        heal_attempts: usize,
        last_verification_failure: Option<&(String, String)>,
        heal_deltas: &[EditFixDelta],
    ) -> bool {
        if heal_attempts == 0 {
            return false;
        }

        // Skip transient filesystem/binary-stream read diagnostics and single-attempt unattributed retries
        if let Some((fail_reason, _)) = last_verification_failure {
            if fail_reason.contains("Failed to read modified file")
                || fail_reason.contains("stream did not contain valid UTF-8")
            {
                return false;
            }
        } else if heal_attempts < 2 {
            return false;
        }

        let tech_scope = Self::resolve_dominant_tech_scope(turn_files_modified);
        let files_summary = summarize_file_list(turn_files_modified);
        let redactor = SecretRedactor::global();

        let concrete_delta_note = if heal_deltas.is_empty() {
            None
        } else {
            Some(redactor.redact(&format_fix_deltas(heal_deltas)))
        };

        let (trigger, failed_attempt, verified_fix) =
            if let Some((fail_reason, remediation)) = last_verification_failure {
                let clean_fail = redactor.redact(fail_reason);
                let clean_rem = redactor.redact(remediation);
                let fix_desc = match concrete_delta_note {
                    Some(delta_str) => format!(
                        "{} (verified all gates pass on {})",
                        delta_str, files_summary
                    ),
                    None => format!(
                        "Applied remediation ({}) and verified all gates pass on {}.",
                        clean_rem, files_summary
                    ),
                };
                (
                    clean_fail.clone(),
                    format!(
                        "Edit on {} failed verification: {}",
                        files_summary, clean_fail
                    ),
                    fix_desc,
                )
            } else {
                let fix_desc = match concrete_delta_note {
                    Some(delta_str) => format!(
                        "{} (verified all gates pass on {})",
                        delta_str, files_summary
                    ),
                    None => format!(
                        "Verified all tests, lints, and compiler diagnostics pass on {}.",
                        files_summary
                    ),
                };
                (
                    format!(
                        "Modifications to {} required {} verification recovery iteration(s)",
                        files_summary, heal_attempts
                    ),
                    format!(
                        "Initial edit did not pass verification gates on {}",
                        files_summary
                    ),
                    fix_desc,
                )
            };

        let gotcha = GlobalGotcha {
            id: format!("gotcha-{}", uuid::Uuid::new_v4().simple()),
            trigger,
            context_scope: tech_scope.clone(),
            failed_attempt,
            verified_fix,
            created_at: chrono::Utc::now().to_rfc3339(),
            occurrence_count: 1,
            ..Default::default()
        };

        let persisted = match store.upsert_global_gotcha(gotcha) {
            Ok(g) => {
                if heal_attempts >= 2 || g.occurrence_count >= 2 {
                    tracing::info!(
                        scope = %tech_scope,
                        occurrences = g.occurrence_count,
                        "Autonomous ContinualSkillHarvester: persisted recurring verified recovery gotcha"
                    );
                } else {
                    tracing::debug!(
                        scope = %tech_scope,
                        occurrences = g.occurrence_count,
                        "Autonomous ContinualSkillHarvester: recorded initial recovery candidate"
                    );
                }
                g
            }
            Err(e) => {
                tracing::debug!("Failed to persist auto-learned gotcha: {}", e);
                return false;
            }
        };

        // Synthesize or update a project-local procedural SKILL.md when the recovery required >= 2
        // iterations or the pitfall has recurred >= 2 times across sessions.
        if heal_attempts >= 2 || persisted.occurrence_count >= 2 {
            Self::synthesize_or_update_project_skill(store, &persisted, turn_files_modified);
        }
        true
    }

    fn synthesize_or_update_project_skill(
        store: &VaultStore,
        gotcha: &GlobalGotcha,
        turn_files_modified: &[String],
    ) {
        let scope_slug = sanitize_skill_name(&gotcha.context_scope);
        let skill_name = if scope_slug.is_empty() {
            "learned-workspace-invariants".to_string()
        } else {
            format!("learned-{}-invariants", scope_slug)
        };

        let mut globs: BTreeSet<String> = BTreeSet::new();
        for f in turn_files_modified {
            if let Some(ext) = Path::new(f).extension().and_then(|e| e.to_str()) {
                if !ext.is_empty()
                    && ext.len() <= 10
                    && ext.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    globs.insert(format!("*.{}", ext.to_ascii_lowercase()));
                }
            }
        }

        let mut triggers: BTreeSet<String> = BTreeSet::new();
        triggers.insert(gotcha.context_scope.to_ascii_lowercase());
        for tok in extract_high_signal_triggers(&gotcha.trigger, 5) {
            triggers.insert(tok);
        }

        let entry_bullet = format!(
            "- **Trigger (`{}`)**: {}\n  - **Avoid**: {}\n  - **Verified Pattern**: {}",
            gotcha.context_scope,
            gotcha
                .trigger
                .lines()
                .next()
                .unwrap_or(&gotcha.trigger)
                .trim(),
            gotcha.failed_attempt.trim(),
            gotcha.verified_fix.trim()
        );

        let existing_project = store
            .get_skill(&skill_name)
            .ok()
            .filter(|s| s.scope == SkillScope::Project);

        let (instructions, merged_globs, merged_triggers): (String, Vec<String>, Vec<String>) =
            match existing_project.as_ref() {
            Some(existing) => {
                for g in &existing.frontmatter.globs {
                    globs.insert(g.clone());
                }
                for t in &existing.frontmatter.triggers {
                    triggers.insert(t.clone());
                }
                let updated_body = merge_learned_invariant_bullet(
                    &gotcha.context_scope,
                    &existing.instructions,
                    &entry_bullet,
                );
                (
                    updated_body,
                    globs.into_iter().collect(),
                    triggers.into_iter().take(12).collect(),
                )
            }
            None => (
                format!(
                    "# Learned {} Verification Invariants\n\n\
                     Automatically harvested from verified multi-step self-healing recoveries in this workspace:\n\n\
                     {}",
                    gotcha.context_scope, entry_bullet
                ),
                globs.into_iter().collect(),
                triggers.into_iter().take(12).collect(),
            ),
        };

        let description = format!(
            "Use when editing {} files in this workspace to prevent recurring verification failures and compiler/test regressions.",
            gotcha.context_scope
        );

        // Scrub workspace-specific absolute paths & developer home directories before validation/storage
        let description = crate::vault::evaluator::hygiene::sanitize_local_paths(
            &description,
            store.workspace_root(),
        );
        let instructions = crate::vault::evaluator::hygiene::sanitize_local_paths(
            &instructions,
            store.workspace_root(),
        );

        // SkillOpt anti-drift Pareto validation gate + snapshot before persisting project skill
        let patch_fp = format!(
            "harv-{:016x}",
            crate::vault::ranking::fnv1a64(format!("{}::{}", skill_name, entry_bullet).as_bytes())
        );
        let edit_summary = format!("Auto-harvested {} invariant", gotcha.context_scope);
        let candidate_fm = crate::vault::models::SkillFrontmatter {
            name: skill_name.clone(),
            description: description.clone(),
            version: "1.0.0".to_string(),
            author: Some("minicode".to_string()),
            category: Some("quality".to_string()),
            kind: Some("workflow".to_string()),
            globs: merged_globs.clone(),
            triggers: merged_triggers.clone(),
            always_apply: false,
            allowed_tools: vec![
                "read_file".to_string(),
                "patch_file".to_string(),
                "power_verify".to_string(),
            ],
            ..Default::default()
        };
        let candidate_raw =
            crate::vault::models::format_skill_markdown(&candidate_fm, &instructions);
        let candidate_skill = crate::vault::models::VaultSkill {
            name: skill_name.clone(),
            description: description.clone(),
            scope: SkillScope::Project,
            frontmatter: candidate_fm,
            instructions: instructions.clone(),
            raw_content: candidate_raw,
            path: existing_project.as_ref().and_then(|s| s.path.clone()),
            is_active_in_project: true,
        };
        let catalog = store.list_all_skills_unfiltered();
        let decision = crate::vault::optimizer::validate_candidate_skill_edit(
            store.workspace_root(),
            existing_project.as_ref(),
            &candidate_skill,
            &patch_fp,
            &edit_summary,
            false,
            &catalog,
        );
        if !decision.accepted {
            tracing::debug!(
                skill = %skill_name,
                reason = %decision.reason,
                "SkillOpt validation gate rejected autonomous skill update"
            );
            return;
        }
        if let Some(ref existing) = existing_project {
            let pre_rate = store
                .load_skill_telemetry()
                .get(&skill_name)
                .map(|s| s.smoothed_pass_rate())
                .unwrap_or(2.0 / 3.0);
            let _ = crate::vault::optimizer::save_best_skill_snapshot(
                store.workspace_root(),
                existing,
                decision.quality_before,
                pre_rate,
                &edit_summary,
                &patch_fp,
            );
        }

        if let Err(e) = store.create_skill_with_tools(
            SkillScope::Project,
            &skill_name,
            &description,
            Some("quality"),
            Some("workflow"),
            &instructions,
            merged_triggers,
            merged_globs,
            vec![
                "read_file".to_string(),
                "patch_file".to_string(),
                "power_verify".to_string(),
            ],
        ) {
            tracing::debug!(
                skill = %skill_name,
                error = %e,
                "Skipped autonomous skill synthesis"
            );
        } else {
            tracing::info!(
                skill = %skill_name,
                "Autonomous ContinualSkillHarvester: synthesized/updated project SKILL.md"
            );
        }
    }
}

/// Sorted generic noise tokens excluded from auto-harvested skill triggers so BM25F matching
/// stays sharp on real diagnostic rule IDs, symbols, and framework concepts.
const HARVEST_TRIGGER_NOISE: &[&str] = &[
    "about", "after", "avoid", "before", "between", "calling", "cannot", "code", "command",
    "could", "during", "error", "errors", "exit", "exited", "expected", "fail", "failed",
    "failure", "file", "files", "found", "from", "into", "line", "lines", "must", "only",
    "returned", "running", "script", "should", "status", "that", "their", "there", "these", "this",
    "using", "warning", "warnings", "when", "where", "which", "while", "with", "within", "without",
    "works",
];

/// Extracts high-signal diagnostic triggers (prioritizing rule identifiers like
/// `react-refresh/only-export-components` or compiler codes like `e0597`, while skipping generic
/// shell/runner noise words and line:column locations like `18:7`). Pure lexical tokenizer — zero regexes.
fn extract_high_signal_triggers(trigger_text: &str, max_count: usize) -> Vec<String> {
    let mut ranked: Vec<(u8, String)> = Vec::new();
    for raw in trigger_text.split_whitespace() {
        let cleaned = raw
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_' | '/'))
            .to_ascii_lowercase();
        let alpha_count = cleaned.chars().filter(char::is_ascii_alphabetic).count();
        if cleaned.len() < 4
            || cleaned.contains(':')
            || alpha_count < 2
            || cleaned.bytes().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        if HARVEST_TRIGGER_NOISE
            .binary_search(&cleaned.as_str())
            .is_ok()
        {
            continue;
        }
        let score = if cleaned.contains('/') || cleaned.contains('-') || cleaned.contains('_') {
            3
        } else if cleaned.chars().any(|c| c.is_ascii_digit()) {
            2
        } else {
            1
        };
        if !ranked.iter().any(|(_, existing)| existing == &cleaned) {
            ranked.push((score, cleaned));
        }
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    ranked
        .into_iter()
        .take(max_count)
        .map(|(_, tok)| tok)
        .collect()
}

fn summarize_file_list(files: &[String]) -> String {
    if files.is_empty() {
        "workspace".to_string()
    } else {
        files.iter().take(4).cloned().collect::<Vec<_>>().join(", ")
    }
}

/// Selects the highest-specificity module identifier from a file path by comparing the leaf file
/// stem against its owning directory component(s) (favoring higher character-length information
/// content rather than maintaining hardcoded per-language entrypoint filename lists).
fn extract_structural_module_tag(path: &Path) -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        let clean = stem.to_ascii_lowercase();
        if clean.len() >= 3 && clean.chars().any(|c| c.is_ascii_alphabetic()) {
            candidates.push(clean);
        }
    }
    if let Some(parent) = path.parent() {
        for comp in parent.components().rev().take(2) {
            if let std::path::Component::Normal(os) = comp {
                if let Some(seg) = os.to_str() {
                    let clean = seg.to_ascii_lowercase();
                    if clean.len() >= 4
                        && !clean.starts_with('.')
                        && clean.chars().any(|c| c.is_ascii_alphabetic())
                    {
                        candidates.push(clean);
                    }
                }
            }
        }
    }
    candidates.into_iter().max_by_key(|s| s.len())
}

/// Filters out transient binary/cancellation noise and environment/missing-binary shell errors
/// (delegated directly to `micro_skills::detect_environment_failure_hint` so `MicroSkillStore`
/// and `TurnMistakeTracker` stay mutually exclusive by construction).
fn is_transient_or_env_noise(text: &str) -> bool {
    if crate::context::budget::economy::micro_skills::detect_environment_failure_hint(text)
        .is_some()
    {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    lower.contains("failed to read modified file")
        || lower.contains("stream did not contain valid utf-8")
        || lower.contains("rejected by user")
        || lower.contains("cancelled by user")
}

fn push_unique_delta(buf: &mut Vec<EditFixDelta>, delta: EditFixDelta, cap: usize) {
    if let Some(existing) = buf.iter_mut().find(|d| d.path == delta.path) {
        existing.summary = delta.summary;
        return;
    }
    if buf.len() >= cap {
        buf.remove(0);
    }
    buf.push(delta);
}

fn format_fix_deltas(deltas: &[EditFixDelta]) -> String {
    if deltas.is_empty() {
        return "Applied verified code fix".to_string();
    }
    deltas
        .iter()
        .take(3)
        .map(|d| format!("{}: {}", d.path, d.summary))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Extracts a concise, redacted code-change summary (`-old` -> `+new`) directly from a file
/// mutation tool's arguments or before/after file snapshot.
fn summarize_mutation_delta(
    tool_name: &str,
    args: &serde_json::Value,
    file_before: Option<&str>,
    workspace_root: &Path,
) -> Option<EditFixDelta> {
    let path = crate::tools::param::opt_path(args)?.trim().to_string();
    if path.is_empty() || path.starts_with(".minicode/") || path.contains("/.minicode/") {
        return None;
    }
    let redactor = SecretRedactor::global();

    // 1. Structured search/replace patch (`patch_file` / `edit_file`)
    let search_block = args
        .get("search_block")
        .or_else(|| args.get("old_str"))
        .or_else(|| args.get("target"))
        .and_then(serde_json::Value::as_str);
    let updated_code = args
        .get("updated_code")
        .or_else(|| args.get("new_str"))
        .or_else(|| args.get("replacement"))
        .and_then(serde_json::Value::as_str);

    if let (Some(old_s), Some(new_s)) = (search_block, updated_code) {
        let diff_str = compact_line_diff(old_s, new_s);
        return Some(EditFixDelta {
            path,
            summary: redactor.redact(&diff_str),
        });
    }

    // 2. AST symbol replacement (`ast_replace_node` / `ast_refactor`)
    if let Some(sym) = args
        .get("symbol")
        .or_else(|| args.get("symbol_name"))
        .or_else(|| args.get("node_name"))
        .and_then(serde_json::Value::as_str)
    {
        if !sym.trim().is_empty() {
            return Some(EditFixDelta {
                path,
                summary: redactor.redact(&format!(
                    "updated symbol `{}` via `{}`",
                    sym.trim(),
                    tool_name
                )),
            });
        }
    }

    // 3. Before/after snapshot diff (e.g. `write_file` overwrite or `multi_edit`)
    if let Some(before) = file_before {
        let after_owned = args
            .get("content")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .or_else(|| std::fs::read_to_string(workspace_root.join(&path)).ok());
        if let Some(after) = after_owned {
            let diff_str = compact_line_diff(before, &after);
            return Some(EditFixDelta {
                path,
                summary: redactor.redact(&diff_str),
            });
        }
    }

    Some(EditFixDelta {
        path,
        summary: format!("updated via `{}`", tool_name),
    })
}

/// Returns true when a trimmed diff line carries semantic code tokens rather than pure
/// closing braces/delimiters (`}`, `};`, `)`, `]);`).
fn is_meaningful_diff_line(line: &str) -> bool {
    !line.is_empty() && line.chars().any(|c| c.is_ascii_alphanumeric())
}

/// Computes a concise, single-line summary of the first minimal meaningful changed hunk between
/// `before` and `after` using Myers diff (`similar::TextDiff::from_lines`), skipping indentation-only
/// no-op replacements (`r == a`) and pure brace/delimiter lines (`}; -> };`).
fn compact_line_diff(before: &str, after: &str) -> String {
    use similar::{ChangeTag, TextDiff};

    let diff = TextDiff::from_lines(before, after);
    for group in diff.grouped_ops(0) {
        let mut deleted: Vec<&str> = Vec::new();
        let mut inserted: Vec<&str> = Vec::new();
        for op in &group {
            for change in diff.iter_changes(op) {
                let line = change.value().trim();
                if !is_meaningful_diff_line(line) {
                    continue;
                }
                match change.tag() {
                    ChangeTag::Delete => deleted.push(line),
                    ChangeTag::Insert => inserted.push(line),
                    _ => {}
                }
            }
        }
        let removed = deleted.iter().copied().find(|d| !inserted.contains(d));
        let added = inserted.iter().copied().find(|a| !deleted.contains(a));
        match (removed, added) {
            (Some(r), Some(a)) if r != a => {
                return format!(
                    "changed `{}` -> `{}`",
                    crate::utils::strings::truncate_ellipsis(r, 72),
                    crate::utils::strings::truncate_ellipsis(a, 72)
                );
            }
            (None, Some(a)) => {
                return format!(
                    "added `{}`",
                    crate::utils::strings::truncate_ellipsis(a, 110)
                );
            }
            (Some(r), None) => {
                return format!(
                    "removed `{}`",
                    crate::utils::strings::truncate_ellipsis(r, 110)
                );
            }
            _ => {}
        }
    }

    "updated code block".to_string()
}

/// Deduplicates and bounds learned invariant bullets using shared digit-insensitive Jaccard
/// stem similarity ($J(A, B) = |A \cap B| / |A \cup B| \ge 0.60$) so semantically equivalent
/// compiler/test diagnostics replace stale entries in place rather than accumulating duplicates.
fn merge_learned_invariant_bullet(
    context_scope: &str,
    existing_instructions: &str,
    new_bullet: &str,
) -> String {
    const MAX_BULLETS: usize = 12;

    let mut bullets: Vec<String> = existing_instructions
        .split("\n- **Trigger")
        .enumerate()
        .filter_map(|(i, chunk)| {
            if i == 0 {
                chunk
                    .find("- **Trigger")
                    .map(|pos| chunk[pos..].trim().to_string())
            } else {
                Some(format!("- **Trigger{}", chunk.trim_end()))
            }
        })
        .collect();

    let mut replaced = false;
    for existing_b in &mut bullets {
        if crate::vault::ranking::jaccard_stem_similarity(existing_b, new_bullet) >= 0.60 {
            *existing_b = new_bullet.to_string();
            replaced = true;
            break;
        }
    }

    if !replaced {
        bullets.push(new_bullet.to_string());
    }
    if bullets.len() > MAX_BULLETS {
        let drain_count = bullets.len() - MAX_BULLETS;
        bullets.drain(0..drain_count);
    }

    format!(
        "# Learned {} Verification Invariants\n\n\
         Automatically harvested from verified multi-step self-healing recoveries in this workspace:\n\n\
         {}",
        context_scope,
        bullets.join("\n\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    #[test]
    fn test_continual_skill_harvester_synthesizes_project_skill_on_recurring_gotcha() {
        let ws = tempdir().unwrap();
        let global_vault = tempdir().unwrap();
        let store =
            VaultStore::new(ws.path()).with_custom_global_vault(global_vault.path().to_path_buf());

        let modified = vec!["src/auth/middleware.rs".to_string()];
        let failure = (
            "error[E0382]: borrow of moved value `token`".to_string(),
            "clone token slice or borrow `&str` before passing to validator".to_string(),
        );

        // First single-attempt heal records gotcha (occurrence_count = 1)
        ContinualSkillHarvester::harvest_with_store(&store, &modified, 1, Some(&failure));
        let recalled = store.find_relevant_gotchas("E0382 borrow moved value token");
        assert_eq!(recalled.len(), 1);
        assert_eq!(recalled[0].context_scope, "Rust");

        // Second occurrence promotes it into `.minicode/skills/learned-rust-invariants/SKILL.md`
        ContinualSkillHarvester::harvest_with_store(&store, &modified, 1, Some(&failure));
        let skill = store.get_skill("learned-rust-invariants").unwrap();
        assert_eq!(skill.scope, SkillScope::Project);
        assert!(skill.instructions.contains("E0382"));
        assert!(skill.frontmatter.globs.contains(&"*.rs".to_string()));
    }

    #[test]
    fn test_minitest70_harvester_plurality_scope_and_skips_binary_utf8_read_noise() {
        let ws = tempdir().unwrap();
        let global_vault = tempdir().unwrap();
        let store =
            VaultStore::new(ws.path()).with_custom_global_vault(global_vault.path().to_path_buf());

        // Leading `.gitignore` + `package.json` (`Config`) must not overshadow plurality `TypeScript` files
        let modified = vec![
            ".gitignore".to_string(),
            "package.json".to_string(),
            "src/Hero.tsx".to_string(),
            "src/Swarm.tsx".to_string(),
            "src/Tools.tsx".to_string(),
        ];

        // Binary UTF-8 read failure must be ignored completely
        let utf8_noise = (
            "[Gate 1: AST Syntax & Asset Integrity] Failed to read modified file `src/assets/hero.png`: stream did not contain valid UTF-8".to_string(),
            "Ensure `src/assets/hero.png` is accessible on disk.".to_string(),
        );
        ContinualSkillHarvester::harvest_with_store(&store, &modified, 1, Some(&utf8_noise));
        assert!(store.find_relevant_gotchas("UTF-8 hero.png").is_empty());

        // Real TypeScript diagnostic attributes to dominant `TypeScript` scope (not `Config`)
        let ts_failure = (
            "src/Hero.tsx:14: error TS6133: 'Sparkles' is declared but its value is never read."
                .to_string(),
            "Remove unused import from src/Hero.tsx".to_string(),
        );
        ContinualSkillHarvester::harvest_with_store(&store, &modified, 1, Some(&ts_failure));
        let recalled = store.find_relevant_gotchas("TS6133 unused import Sparkles");
        assert_eq!(recalled.len(), 1);
        assert_eq!(recalled[0].context_scope, "TypeScript/React");
    }

    #[test]
    fn test_mid_turn_mistake_tracker_captures_diff_grounded_recovery_and_promotes_skill() {
        let ws = tempdir().unwrap();
        let global_vault = tempdir().unwrap();
        let store =
            VaultStore::new(ws.path()).with_custom_global_vault(global_vault.path().to_path_buf());

        let mut tracker = TurnMistakeTracker::new();

        // Cycle 1: mid-turn test fails on line 14
        tracker.observe_tool_result(
            "exec_cmd",
            &json!({"command": "cargo test"}),
            false,
            "error[E0308]: mismatched types at src/billing.rs:14:9 expected `u64`, found `i64`",
            None,
            ws.path(),
        );
        // Edit 1 (still fails on line 16)
        tracker.observe_tool_result(
            "patch_file",
            &json!({
                "path": "src/billing.rs",
                "search_block": "let total: u64 = raw_cents;",
                "updated_code": "let total: u64 = raw_cents as i64;"
            }),
            true,
            "Patched src/billing.rs",
            None,
            ws.path(),
        );
        // Cycle 2: same SimHash cluster on line 16
        tracker.observe_tool_result(
            "exec_cmd",
            &json!({"command": "cargo test"}),
            false,
            "error[E0308]: mismatched types at src/billing.rs:16:9 expected `u64`, found `i64`",
            None,
            ws.path(),
        );
        // Edit 2: real fix
        tracker.observe_tool_result(
            "patch_file",
            &json!({
                "path": "src/billing.rs",
                "search_block": "let total: u64 = raw_cents as i64;",
                "updated_code": "let total: u64 = u64::try_from(raw_cents).unwrap_or(0);"
            }),
            true,
            "Patched src/billing.rs",
            None,
            ws.path(),
        );
        // Verification passes!
        tracker.observe_tool_result(
            "exec_cmd",
            &json!({"command": "cargo test"}),
            true,
            "test result: ok. 12 passed; 0 failed",
            None,
            ws.path(),
        );

        assert_eq!(tracker.verified_recoveries().len(), 1);
        let rec = &tracker.verified_recoveries()[0];
        assert_eq!(rec.cycles, 2);
        assert!(rec.fix_deltas[0]
            .summary
            .contains("u64::try_from(raw_cents)"));

        // Harvest even when heal_attempts == 0!
        let harvested = ContinualSkillHarvester::harvest_turn_recoveries_with_store(
            &store,
            &["src/billing.rs".to_string()],
            0,
            None,
            &tracker,
        );
        assert_eq!(harvested, 1);

        let recalled = store.find_relevant_gotchas("E0308 mismatched types billing");
        assert_eq!(recalled.len(), 1);
        assert!(
            recalled[0]
                .verified_fix
                .contains("u64::try_from(raw_cents)"),
            "verified_fix must capture actual code diff, got: {}",
            recalled[0].verified_fix
        );

        // Because cycles == 2, it autonomously synthesizes `.minicode/skills/learned-rust-invariants/SKILL.md`
        let skill = store.get_skill("learned-rust-invariants").unwrap();
        assert!(skill.instructions.contains("u64::try_from(raw_cents)"));
    }

    #[test]
    fn test_barrier_heal_uses_actual_diff_delta_instead_of_generic_remediation() {
        let ws = tempdir().unwrap();
        let global_vault = tempdir().unwrap();
        let store =
            VaultStore::new(ws.path()).with_custom_global_vault(global_vault.path().to_path_buf());

        let mut tracker = TurnMistakeTracker::new();
        tracker.begin_barrier_heal_cycle();
        tracker.observe_tool_result(
            "patch_file",
            &json!({
                "path": "src/api.ts",
                "search_block": "return resp.json;",
                "updated_code": "return await resp.json();"
            }),
            true,
            "Patched src/api.ts",
            None,
            ws.path(),
        );

        let failure = (
            "src/api.ts:9: error TS2322: Type '() => Promise<any>' is not assignable to type 'User'.".to_string(),
            "Resolve the compiler/type error reported by LSP diagnostics.".to_string(),
        );
        let harvested = ContinualSkillHarvester::harvest_turn_recoveries_with_store(
            &store,
            &["src/api.ts".to_string()],
            1,
            Some(&failure),
            &tracker,
        );
        assert_eq!(harvested, 1);
        let recalled = store.find_relevant_gotchas("TS2322 Promise assignable");
        assert_eq!(recalled.len(), 1);
        assert!(recalled[0].verified_fix.contains("await resp.json()"));
        assert!(!recalled[0]
            .verified_fix
            .contains("Resolve the compiler/type error"));
    }

    #[test]
    fn test_auto_episodic_memory_capture_dedup_and_recall() {
        let ws = tempdir().unwrap();
        let mut tracker = TurnMistakeTracker::new();
        tracker.observe_tool_result(
            "exec_cmd",
            &json!({"command": "cargo test"}),
            false,
            "error[E0599]: no method named `parse_cookie` found for struct `HeaderMap`",
            None,
            ws.path(),
        );
        tracker.observe_tool_result(
            "patch_file",
            &json!({
                "path": "src/http/cookies.rs",
                "search_block": "headers.parse_cookie()",
                "updated_code": "parse_cookie_header(&headers)"
            }),
            true,
            "ok",
            None,
            ws.path(),
        );
        tracker.observe_tool_result(
            "exec_cmd",
            &json!({"command": "cargo test"}),
            true,
            "test result: ok. 5 passed",
            None,
            ws.path(),
        );

        let ep1 = ContinualSkillHarvester::record_turn_episode(
            ws.path(),
            "sess-1",
            "Fix HTTP cookie header parsing in auth middleware",
            None,
            &["src/http/cookies.rs".to_string()],
            &tracker,
        );
        assert!(ep1.is_some());

        // Recording the exact same solved task again deduplicates in place
        let ep2 = ContinualSkillHarvester::record_turn_episode(
            ws.path(),
            "sess-2",
            "Fix HTTP cookie header parsing in auth middleware",
            None,
            &["src/http/cookies.rs".to_string()],
            &tracker,
        );
        assert_eq!(ep1, ep2);

        let loaded = crate::context::memory::episodic::EpisodicMemory::load(ws.path()).unwrap();
        assert_eq!(loaded.episodes.len(), 1);
        assert!(loaded.episodes[0]
            .summary
            .contains("parse_cookie_header(&headers)"));

        let recalled =
            loaded.format_recall_prompt_block("cookie header parsing auth middleware", 2, 0.30);
        assert!(recalled.is_some());
        assert!(recalled.unwrap().contains("<past_session_episodes>"));
    }

    #[test]
    fn test_reflection_trigger_gate_is_strict_and_respects_degraded_skills() {
        let degraded = vec![(
            "legacy-api".to_string(),
            SkillOutcomeStats {
                activations: 5,
                verify_first_pass: 0,
                verify_after_heal: 1,
                verify_failures: 2,
                last_used_unix_secs: 1_700_000_000,
                patches_applied: 0,
            },
        )];
        assert!(degraded[0].1.is_degraded());

        // Simple normal turn -> None (zero extra LLM overhead)
        let simple = ReflectionTriggerInput {
            enabled: true,
            turn_id: 3,
            last_reflection_turn_id: None,
            tool_calls_count: 4,
            modified_files_count: 1,
            heal_attempts: 0,
            mid_turn_recoveries: 0,
            loop_guard_interventions: 0,
            already_authored_skill_or_gotcha: false,
            degraded_active_skills: &[],
            context_utilization_ratio: 0.25,
        };
        assert_eq!(should_trigger_skill_reflection(&simple), None);

        // Hard debugging turn (2+ recoveries) -> HardDebuggingRecovery
        let mut hard = simple.clone();
        hard.mid_turn_recoveries = 2;
        assert!(matches!(
            should_trigger_skill_reflection(&hard),
            Some(ReflectionReason::HardDebuggingRecovery { recoveries: 2, .. })
        ));

        // Cooldown blocks routine re-trigger on consecutive turn
        hard.last_reflection_turn_id = Some(2);
        assert_eq!(should_trigger_skill_reflection(&hard), None);

        // Degraded skill bypasses routine cooldown so outdated skills get patched
        let mut with_degraded = hard.clone();
        with_degraded.degraded_active_skills = &degraded;
        assert!(matches!(
            should_trigger_skill_reflection(&with_degraded),
            Some(ReflectionReason::DegradedSkills(_))
        ));

        // Tight context window (>= 80%) always skips reflection
        with_degraded.context_utilization_ratio = 0.85;
        assert_eq!(should_trigger_skill_reflection(&with_degraded), None);
    }

    #[test]
    fn test_myers_diff_and_structural_module_tag_without_hardcoded_lists() {
        // Multi-hunk Myers diff isolates the first real changed hunk cleanly
        let before = "fn a() {}\nlet x = 1;\nfn middle() {}\nlet y = 2;\n";
        let after = "fn a() {}\nlet x: u64 = 1;\nfn middle() {}\nlet y: u64 = 2;\n";
        let summary = compact_line_diff(before, after);
        assert_eq!(summary, "changed `let x = 1;` -> `let x: u64 = 1;`");

        // Structural path-specificity selects informative module names across any language
        assert_eq!(
            extract_structural_module_tag(Path::new("src/auth/mod.rs")).as_deref(),
            Some("auth")
        );
        assert_eq!(
            extract_structural_module_tag(Path::new("src/billing/index.ts")).as_deref(),
            Some("billing")
        );
        assert_eq!(
            extract_structural_module_tag(Path::new("app/checkout/page.tsx")).as_deref(),
            Some("checkout")
        );
        assert_eq!(
            extract_structural_module_tag(Path::new("src/http/cookies.rs")).as_deref(),
            Some("cookies")
        );
        assert_eq!(
            extract_structural_module_tag(Path::new("crates/minibrowse/src/lib.rs")).as_deref(),
            Some("minibrowse")
        );
    }

    #[test]
    fn test_extract_high_signal_triggers_prioritizes_rule_ids_and_drops_generic_noise() {
        let triggers = extract_high_signal_triggers(
            "15:14 error Fast refresh only works when a file only exports components react-refresh/only-export-components",
            4,
        );
        assert_eq!(
            triggers.first().map(String::as_str),
            Some("react-refresh/only-export-components")
        );
        for noise in ["error", "exited", "script", "only", "when", "file", "works"] {
            assert!(
                !triggers.iter().any(|t| t == noise),
                "generic noise token `{noise}` leaked into triggers: {triggers:?}"
            );
        }
    }

    #[test]
    fn test_minitest7_harvester_filters_line_col_triggers_and_noop_brace_diffs() {
        let triggers = extract_high_signal_triggers(
            "18:7 error Calling setState synchronously within an effect react-hooks/set-state-in-effect",
            6,
        );
        assert!(
            !triggers.iter().any(|t| t.contains(':')),
            "line:col coordinates like `18:7` must never become skill triggers: {triggers:?}"
        );
        assert!(
            !triggers.iter().any(|t| t == "calling" || t == "within"),
            "generic prose stopwords must not become triggers: {triggers:?}"
        );
        assert!(
            triggers
                .iter()
                .any(|t| t == "react-hooks/set-state-in-effect"),
            "ESLint rule ID should be preserved: {triggers:?}"
        );

        // Indentation-only brace move must NOT emit `changed `};` -> `};``
        let before = "    };\n    const ready = false;\n";
        let after = "  };\n  const ready = true;\n";
        let diff_summary = compact_line_diff(before, after);
        assert_eq!(
            diff_summary,
            "changed `const ready = false;` -> `const ready = true;`"
        );

        let pure_reindent = "    };\n";
        let pure_reindent_after = "  };\n";
        assert_eq!(
            compact_line_diff(pure_reindent, pure_reindent_after),
            "updated code block"
        );
    }
}
