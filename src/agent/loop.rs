use crate::agent::prompt::PromptBuilder;
use crate::agent::provider::{CompletionOptions, Provider, StreamChunk};
use crate::agent::types::{AgentEvent, ApprovalDecision, Message, ToolCall, Turn};
use crate::config::Config;
use crate::constants::{
    DEFAULT_MAX_RETRIES, MCP_TOOL_PREFIX, TURN_STATUS_CANCELLED, TURN_STATUS_CIRCUIT_TRIPPED,
    TURN_STATUS_COMPLETE, TURN_STATUS_ITERATION_LIMIT,
};
use crate::error::Result;
use crate::mcp::McpClientManager;
use crate::session::backup::BackupManager;
use crate::session::store::SessionStore;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;
use tokio_stream::StreamExt;

#[path = "loop_impl/approval.rs"]
mod approval;
#[path = "loop_impl/session_state.rs"]
mod session_state;
#[path = "loop_impl/tool_finalize.rs"]
mod tool_finalize;

pub use approval::{
    classify_mandatory_approval, classify_mandatory_approval_with_workspace,
    classify_mandatory_shell_command, classify_mandatory_shell_command_with_workspace,
};

#[cfg(test)]
#[path = "loop_impl/tests.rs"]
mod tests;

pub struct AgentLoop {
    workspace_root: PathBuf,
    config: Config,
    provider: std::sync::Arc<dyn Provider>,
    session_store: SessionStore,
    session_id: String,
    session_persisted: bool,
    backup_manager: BackupManager,
    mcp_client: McpClientManager,
    /// Composable middleware pipeline applied to every tool result.
    tool_pipeline: crate::tools::middleware::ToolPipeline,
    /// Typed autonomous lifecycle bus (`PreCompact`, `PostCompact`, `PhaseCompleted`).
    pub(super) lifecycle_bus: crate::agent::lifecycle::LifecycleBus,
    messages: Vec<Message>,
    current_turn_id: usize,
    /// In-flight approval requests: tool_id → oneshot responder.
    pending_approvals: super::types::ApprovalRegistry,
    /// In-flight inquiry requests: inquiry_id → oneshot responder.
    pending_inquiries: crate::agent::inquiry::InquiryRegistry,
    /// Whether a live host can answer approval requests (false in headless mode).
    interactive_approvals: bool,
    /// Smart 4-tier progressive context auto-compactor with memory anchor.
    compactor: crate::context::auto_compact::AutoCompactor,
    /// Active working set tracking recently accessed/modified files (Zone 3 Recency).
    active_working_set: std::collections::VecDeque<String>,
    /// Algorithmic stuck detector halting repetitive tool loops.
    pub stuck_detector: crate::agent::stuck_detector::StuckDetector,
    /// Semantic edit→test failure-loop guard (MiniEconomy) catching repeated error signatures across differing edits.
    pub economy_loop_guard: crate::context::budget::economy::EditTestLoopGuard,
    /// Per-turn command fail→recover tracker feeding cross-session corroborated micro-skills.
    pub(super) turn_command_tracker: crate::context::budget::economy::TurnCommandTracker,
    /// Per-turn mid-turn mistake → code-diff → verified-recovery tracker for continual learning.
    pub(super) turn_mistake_tracker: crate::agent::continual_learning::TurnMistakeTracker,
    /// Last turn ID that executed a bounded Hermes post-turn skill reflection pass (cooldown guard).
    pub(super) last_reflection_turn_id: Option<usize>,
    /// Number of cold tool schemas pruned by MiniEconomy during the current turn.
    pub(super) turn_pruned_tools_count: std::sync::atomic::AtomicUsize,
    /// Estimated prompt tokens saved by MiniEconomy schema pruning during the current turn.
    pub(super) turn_pruned_tokens_saved: std::sync::atomic::AtomicUsize,
    /// Redundant fetch/query call tracker warning on 2nd and blocking on 3rd+ identical read call.
    pub fetch_tracker: crate::context::budget::dedup::FetchCallTracker,
    /// Speculative early dispatch and parallel execution engine for read-only tools.
    pub speculative_executor: crate::agent::speculative::SpeculativeExecutor,
    /// Cumulative tokens expended across all turns in this session.
    pub cumulative_tokens_used: usize,
    /// Living intent anchor and execution ledger.
    pub intent_ledger: Option<crate::context::memory::intent::IntentLedger>,
    /// Reactive agent-to-agent FIFO mailbox for receiving subagent coordination messages.
    pub mailbox: Option<crate::agent::subagent::mailbox::AgentMailbox>,
    /// Last seen swarm message ID for reactive turn-start ingestion.
    pub last_seen_swarm_msg_id: Option<String>,
    /// Memoized Zone 1 static system prompt frozen at session start to preserve KV prefix cache across turns.
    cached_static_system_prompt: Option<String>,
    /// Live server parameter count (billions) discovered from `/v1/models` `meta.n_params` on Turn 1.
    cached_live_param_billions: Option<f64>,
    /// Active `(CavemanLevel, PonytailLevel)` baked into `cached_static_system_prompt`; changing either invalidates Zone 1.
    cached_prompt_modes: Option<(
        crate::agent::caveman::CavemanLevel,
        crate::agent::ponytail::PonytailLevel,
    )>,
    /// Skill names inlined into `cached_static_system_prompt` at session start so mid-session scaffolded skills route to Zone 3.
    baseline_static_skills: Option<Vec<String>>,
    /// Signature of the last emitted `PlanUpdated` payload to suppress redundant duplicate events.
    last_emitted_plan_sig: std::sync::Mutex<Option<String>>,
    /// Per-turn workspace file `(len, mtime_nanos, content_hash)` snapshot used to track scaffolded/shell-mutated files.
    turn_workspace_fingerprints: HashMap<String, (u64, u128, u64)>,
    /// Files modified during earlier errored/cancelled turns that have not yet been git-committed,
    /// carried forward so the next completing turn's auto-commit produces a complete atomic commit.
    pub(super) pending_uncommitted_files: Vec<String>,
    /// Tool categories dynamically activated during this session (persisted across multi-turn continuations).
    session_active_categories: std::collections::HashSet<crate::tools::category::ToolCategory>,
    /// MCP servers dynamically activated during this session.
    session_active_mcp_servers: std::collections::HashSet<String>,
    /// Individual tool names dynamically activated during this session.
    session_active_tool_names: std::collections::HashSet<String>,
    /// Stateful session-active skill names (inlined once or loaded via `vault_show`/`vault_load`),
    /// preventing duplicate multi-turn re-injection and keeping `allowed_tools` sticky across turns.
    pub(super) session_active_skills: indexmap::IndexSet<String>,
    /// Foundation/framework signature for which the full `<recommended_miniblocks>` catalog was already
    /// emitted in this session (re-emitted automatically if `kit_stack_add` changes the stack).
    pub(super) session_emitted_ui_warehouse_sig: Option<String>,
    /// Index into `self.messages` up to which the prompt prefix is currently cached in provider KV memory.
    pub(super) kv_watermark_idx: usize,
    /// Sticky append-only tool schema ordering across turns so mid-session additions never shift earlier indices.
    pub(super) session_tool_order: Vec<String>,
    /// Rolling content-addressed KV prefix chunk ledger (LMCache LCCP alignment telemetry).
    pub(super) prefix_ledger: crate::context::budget::prefix_cache::PrefixChunkLedger,
    /// CacheBlend-inspired 2-tier (L1 RAM + L2 disk) observation chunk store for selective delta reuse.
    pub(super) context_chunk_cache: crate::context::budget::prefix_cache::ContextChunkCache,
    /// Timestamp of the last completed provider call (used for 5-minute KV TTL `idleCompact` expiry).
    pub(super) last_provider_call_at: Option<std::time::Instant>,
    /// Whether the host runs an idle reactive wakeup loop (true in Interactive TUI mode, false in one-shot CLI mode).
    async_idle_wakeup_enabled: bool,
    /// Most recent explicit human prompt in this session (ignoring synthetic `[SYSTEM ...]` wakeups),
    /// preserved across async Boomerang wakeup turns so turn-end cleanup checks real user intent.
    pub(super) last_human_prompt: Option<String>,
    /// Intra-turn workspace file mutations observed since the last plan completion/advancement,
    /// used to inject a compact `<plan_sync_reminder>` before long autonomous runs drift stale.
    pub(super) mutations_since_plan_progress: usize,
    /// Embedded `ToolLattice` mathematical kernel (Goldilocks 256-D selector, Horn-clause WorldState,
    /// OnlineToolAligner, Markov + Bayesian circuit breaker, IFC lattice, argument-pinned approvals,
    /// write-epoch prefetch cache, and SHA-256 hash-chained audit log).
    pub(super) tool_lattice: crate::tools::lattice::MinicodeToolLattice,
    /// Zero-regex Zone-0 Prefix Aligner (Turn-1 Byte DFA + Turn>=2 Cross-Turn Token-Diff hoisting).
    pub(super) zone0_aligner: crate::context::budget::prefix_cache::Zone0PrefixAligner,
    /// Decoupled Mark-vs-Sweep Online Ski-Rental scheduler (`LazySweep`).
    pub(super) lazy_sweep: crate::context::budget::lazy_sweep::LazySweepScheduler,
    /// Compiler-grade SSA liveness tracker (`LineSpan` `Extends`/`Updates`, `LiveAlias`, page faults, Failure→Fix lessons).
    pub(super) ssa_liveness: crate::context::budget::ssa::SsaLivenessTracker,
    /// DeepSeek Engram cross-turn static boilerplate offloader.
    pub(super) engram_boilerplate: crate::context::budget::ssa::EngramBoilerplateTable,
    /// Zero-duplication deterministic host backstop surfacing evicted unresolved user asks in Zone 3.
    pub(super) pending_asks_backstop: crate::context::budget::lazy_sweep::PendingUserAsksBackstop,
    /// RAII Guard registering this active agent process in the runtime registry.
    _active_guard: Option<crate::logging::ActiveSessionGuard>,
}

impl AgentLoop {
    pub fn new(workspace_root: &Path, config: Config, provider: Box<dyn Provider>) -> Self {
        Self::with_session(workspace_root, config, provider, None)
    }

    pub fn with_session(
        workspace_root: &Path,
        config: Config,
        provider: Box<dyn Provider>,
        resume_session_id: Option<&str>,
    ) -> Self {
        let session_store = SessionStore::with_workspace(workspace_root);
        let (session_id, session_persisted, active_guard) = if let Some(sid) = resume_session_id {
            let session_file = session_store.session_file_path(sid);
            let guard = crate::logging::register_active_session(
                sid,
                workspace_root,
                &config.provider.default,
                &config.provider.model,
                &session_file,
            )
            .ok();
            (sid.to_string(), true, guard)
        } else {
            // A brand-new session must not inherit a discovery write-guard from an abandoned
            // brainstorm in a previous session (resumed sessions keep it).
            crate::agent::minipower::MiniPowerEngine::reset_discovery_guard_for_new_session(
                workspace_root,
            );
            let pending_id = session_store.generate_session_id();
            (pending_id, false, None)
        };

        let mcp_client = McpClientManager::new();

        // Ensure internal .minicode directories are ignored by git
        let git_service = crate::git::GitService::new(workspace_root.to_path_buf());
        git_service.ensure_git_exclude();

        let mut compactor =
            crate::context::auto_compact::AutoCompactor::new(&config.provider.model)
                .unwrap_or_else(|_| crate::context::auto_compact::AutoCompactor::default_safe());
        compactor.update_model(&config.provider.model, config.provider.context_window);

        crate::context::budget::donut::set_active_context_limit(compactor.model_token_limit());

        let has_pre_tool_user_hooks = config
            .hooks
            .iter()
            .any(|h| h.enabled && h.event == crate::agent::user_hooks::UserHookEvent::PreToolUse);
        let speculative_executor = crate::agent::speculative::SpeculativeExecutor::new(
            workspace_root.to_path_buf(),
            config.agent.max_parallel_tools,
            config.agent.speculative_execution && !has_pre_tool_user_hooks,
            config.agent.parallel_tools,
        );

        let intent_path = workspace_root.join(&config.agent.intent.persistence_file);
        let intent_ledger = if config.agent.intent.enabled && intent_path.exists() {
            crate::context::memory::intent::IntentLedger::load_from_disk(&intent_path).ok()
        } else {
            None
        };

        let mailbox = crate::agent::subagent::mailbox::AgentMailbox::new(
            crate::agent::subagent::types::AgentId::parent(),
            &workspace_root
                .join(".minicode")
                .join("agents")
                .join("parent"),
        )
        .ok();

        let provider: std::sync::Arc<dyn Provider> = std::sync::Arc::from(provider);
        crate::agent::subagent::sync_live_orchestrator_runtime(
            workspace_root,
            std::sync::Arc::clone(&provider),
            &config.provider.model,
            None,
        );
        crate::context::budget::economy::MiniEconomy::set_active_session_id(&session_id);

        let lifecycle_bus = crate::agent::lifecycle::LifecycleBus::with_defaults_and_user_hooks(
            config.hooks.clone(),
        );
        let tool_pipeline =
            crate::tools::middleware::ToolPipeline::with_user_hooks(config.hooks.clone());
        let tool_lattice = crate::tools::lattice::MinicodeToolLattice::new(workspace_root);
        lifecycle_bus.emit(&crate::agent::lifecycle::LifecycleEvent::SessionStart {
            workspace_root,
            session_id: &session_id,
        });

        Self {
            workspace_root: workspace_root.to_path_buf(),
            config,
            provider,
            session_store,
            session_id,
            session_persisted,
            backup_manager: BackupManager::new(workspace_root),
            mcp_client,
            tool_pipeline,
            lifecycle_bus,
            messages: Vec::new(),
            current_turn_id: 0,
            pending_approvals: std::sync::Arc::new(std::sync::Mutex::new(HashMap::new())),
            pending_inquiries: std::sync::Arc::new(std::sync::Mutex::new(HashMap::new())),
            interactive_approvals: true,
            compactor,
            active_working_set: std::collections::VecDeque::with_capacity(10),
            stuck_detector: crate::agent::stuck_detector::StuckDetector::new(),
            economy_loop_guard: crate::context::budget::economy::EditTestLoopGuard::new(),
            turn_command_tracker: crate::context::budget::economy::TurnCommandTracker::new(),
            turn_mistake_tracker: crate::agent::continual_learning::TurnMistakeTracker::new(),
            last_reflection_turn_id: None,
            turn_pruned_tools_count: std::sync::atomic::AtomicUsize::new(0),
            turn_pruned_tokens_saved: std::sync::atomic::AtomicUsize::new(0),
            fetch_tracker: crate::context::budget::dedup::FetchCallTracker::new(),
            speculative_executor,
            cumulative_tokens_used: 0,
            intent_ledger,
            mailbox,
            last_seen_swarm_msg_id: None,
            cached_static_system_prompt: None,
            cached_live_param_billions: None,
            cached_prompt_modes: None,
            baseline_static_skills: None,
            last_emitted_plan_sig: std::sync::Mutex::new(None),
            turn_workspace_fingerprints: HashMap::new(),
            pending_uncommitted_files: Vec::new(),
            session_active_categories: std::collections::HashSet::new(),
            session_active_mcp_servers: std::collections::HashSet::new(),
            session_active_tool_names: std::collections::HashSet::new(),
            session_active_skills: indexmap::IndexSet::new(),
            session_emitted_ui_warehouse_sig: None,
            kv_watermark_idx: 0,
            session_tool_order: Vec::new(),
            prefix_ledger: crate::context::budget::prefix_cache::PrefixChunkLedger::new(),
            context_chunk_cache:
                crate::context::budget::prefix_cache::ContextChunkCache::open_for_workspace(
                    workspace_root,
                ),
            last_provider_call_at: None,
            async_idle_wakeup_enabled: false,
            last_human_prompt: None,
            mutations_since_plan_progress: 0,
            tool_lattice,
            zone0_aligner: crate::context::budget::prefix_cache::Zone0PrefixAligner::new(),
            lazy_sweep: crate::context::budget::lazy_sweep::LazySweepScheduler::default(),
            ssa_liveness: crate::context::budget::ssa::SsaLivenessTracker::new(),
            engram_boilerplate: crate::context::budget::ssa::EngramBoilerplateTable::new(),
            pending_asks_backstop: crate::context::budget::lazy_sweep::PendingUserAsksBackstop::new(
            ),
            _active_guard: active_guard,
        }
    }

    /// Enables or disables non-blocking turn yield when background `minitask` / `MiniPub` jobs
    /// are running (enabled in Interactive TUI mode where `App::run` wakes reactively on completion).
    pub fn set_async_idle_wakeup_enabled(&mut self, enabled: bool) {
        self.async_idle_wakeup_enabled = enabled;
    }

    fn record_pending_uncommitted_files(&mut self, files: &[String]) {
        for f in files {
            if !f.is_empty() && !self.pending_uncommitted_files.iter().any(|x| x == f) {
                self.pending_uncommitted_files.push(f.clone());
            }
        }
    }

    /// Commits/closes the active turn transaction (preventing dangling `active_tx.json` locks
    /// after errored or cancelled turns) and returns any tracked file paths so they can be
    /// preserved for the next complete auto-commit.
    fn finalize_turn_transaction(&self, turn_tx_id: Option<&str>) -> Vec<String> {
        let Some(tx_id) = turn_tx_id else {
            return Vec::new();
        };
        let Ok(Some(active)) =
            crate::session::transaction::TransactionManager::get_active(&self.workspace_root)
        else {
            return Vec::new();
        };
        if active.tx_id != tx_id {
            return Vec::new();
        }
        let tracked_files: Vec<String> = active
            .files
            .iter()
            .map(|f| f.relative_path.clone())
            .filter(|p| !p.is_empty())
            .collect();
        let _ = crate::session::transaction::TransactionManager::commit(
            &self.workspace_root,
            Some(tx_id),
        );
        tracked_files
    }

    /// Reaps background resources (MiniPub workers, webdev/backend/script daemons, stray tasks,
    /// and spawned browsers) once a turn finishes or aborts so completed work never leaves
    /// orphaned processes occupying CPU/RAM/ports.
    async fn cleanup_turn_background_resources(
        &self,
        preserve_persistent_preview: bool,
        kill_subagents: bool,
    ) {
        let dev_reg = crate::dev::registry::get_global_dev_registry();
        if kill_subagents {
            if let Some(pool) = crate::agent::subagent::try_get_global_subagent_pool() {
                pool.kill_all().await;
            }
            let _ = dev_reg
                .stop_active_non_daemon_tasks_for_workspace(&self.workspace_root)
                .await;
        }
        let stopped = dev_reg
            .cleanup_after_turn_completion_for_workspace(
                &self.workspace_root,
                preserve_persistent_preview,
            )
            .await;
        if stopped > 0 {
            tracing::info!(
                stopped,
                preserve_persistent_preview,
                kill_subagents,
                "Cleaned up background minitask / browser / webdev resources at turn boundary"
            );
        }
    }

    /// Executes a single interactive or autonomous turn with the ReAct tool-use loop.
    /// Emits structured `AgentEvent`s over the provided MPSC channel for UI or NDJSON rendering.
    pub async fn execute_turn(
        &mut self,
        user_prompt: &str,
        event_sender: mpsc::UnboundedSender<AgentEvent>,
        cancel_token: Option<tokio_util::sync::CancellationToken>,
    ) -> Result<Turn> {
        self.ensure_session_persisted()?;
        crate::agent::subagent::sync_live_orchestrator_runtime(
            &self.workspace_root,
            std::sync::Arc::clone(&self.provider),
            &self.config.provider.model,
            Some(event_sender.clone()),
        );

        // Drop stale approval senders from abandoned turns before doing anything else.
        // This prevents the registry from growing unboundedly when hosts disappear
        // or turns get rolled back without draining their approval entries.
        self.prune_stale_approvals();
        self.prune_stale_inquiries();

        // Drain any incoming reactive A2A messages into conversation history
        if let Some(ref mb) = self.mailbox {
            if let Ok(unread) = mb.drain_unread() {
                for msg in unread {
                    tracing::info!(from = %msg.sender.0, intent = ?msg.intent, "Ingested incoming A2A message");
                    self.messages.push(Message::user(msg.format_for_prompt()));
                }
            }
        }

        self.current_turn_id += 1;
        let turn_id = self.current_turn_id;

        struct TurnPromptGuard;
        impl Drop for TurnPromptGuard {
            fn drop(&mut self) {
                let dev_reg = crate::dev::registry::get_global_dev_registry();
                dev_reg.set_orchestrator_turn_active(false);
                dev_reg.clear_recorded_user_prompt();
            }
        }
        let _turn_prompt_guard = {
            let dev_reg = crate::dev::registry::get_global_dev_registry();
            dev_reg.advance_turn_epoch();
            dev_reg.set_orchestrator_turn_active(true);
            let (active_procs, _, _) = dev_reg.get_telemetry_snapshot();
            let active_workers = crate::agent::subagent::try_get_global_subagent_pool()
                .map(|p| p.active_worker_count())
                .unwrap_or(0);
            dev_reg.record_user_prompt(user_prompt, active_procs > 0 || active_workers > 0);
            TurnPromptGuard
        };
        if !user_prompt.trim().is_empty() && !user_prompt.trim().starts_with("[SYSTEM") {
            self.last_human_prompt = Some(user_prompt.trim().to_string());
        }

        // Synchronize active model context window globally for tool execution & donut truncation (Phase 117)
        let model_token_limit = self.compactor.model_token_limit();
        crate::context::budget::donut::set_active_context_limit(model_token_limit);

        // Direct `/skill-name` slash invocation (Claude Code / Codex / Pi Agent style):
        // If the user prompt starts with `/<skill-name>`, automatically load/activate that skill in the project.
        let mut slash_loaded_skill: Option<String> = None;
        if let Some(first_token) = user_prompt.split_whitespace().next() {
            if let Some(slash_skill) = first_token.strip_prefix('/') {
                let candidate = slash_skill
                    .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
                if !candidate.is_empty() {
                    let store = crate::vault::store::VaultStore::new(&self.workspace_root);
                    if let Ok(loaded) = store.load_to_project(candidate) {
                        slash_loaded_skill = Some(loaded.name);
                    }
                }
            }
        }

        let wm_for_signal =
            crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
        let active_plan_text = wm_for_signal.read_active_plan_summary().map(|p| {
            format!(
                "{} {}",
                p.phase_label,
                p.active_task.as_deref().unwrap_or_default()
            )
        });
        let prompt_signal = crate::context::search::intent_filter::IntentClassifier::analyze_signal(
            user_prompt,
            active_plan_text.as_deref(),
        );

        // Resolve the effective substantive goal prompt (never allowing a bare "continue" nudge
        // to overwrite the session's root objective or working context).
        let fallback_goal_prompt: Option<String> = if prompt_signal.has_substantive_goal_intent() {
            Some(user_prompt.to_string())
        } else if prompt_signal.has_actionable_task_intent() {
            self.messages
                .iter()
                .filter(|m| m.role == crate::agent::types::Role::User)
                .map(|m| crate::git::GitCommitService::extract_user_request_body(&m.content))
                .find(|text| {
                    crate::context::search::intent_filter::IntentClassifier::analyze_signal(
                        text, None,
                    )
                    .has_substantive_goal_intent()
                })
                .map(str::to_string)
                .or_else(|| {
                    wm_for_signal
                        .read_active_plan_summary()
                        .map(|s| s.phase_label)
                        .filter(|l| !l.trim().is_empty())
                })
        } else {
            None
        };

        if let Some(ref goal_text) = fallback_goal_prompt {
            if self.compactor.anchor().working_context.is_none() {
                self.compactor.set_working_context(goal_text);
            }
        }

        // Initialize or refresh intent ledger only from substantive mutating goal prompts
        // (never from read-only status/epistemic questions like "so is we completed all todos").
        if self.config.agent.intent.enabled
            && self.config.agent.intent.auto_extract
            && prompt_signal.has_actionable_task_intent()
            && !prompt_signal.is_epistemic_question
        {
            let persistence_path = self
                .workspace_root
                .join(&self.config.agent.intent.persistence_file);
            if let Some(ref mut ledger) = self.intent_ledger {
                if turn_id > 1 && prompt_signal.has_goal_mutation_intent() {
                    ledger.refresh_for_new_turn(
                        user_prompt,
                        self.config.agent.intent.max_ledger_items,
                        turn_id,
                    );
                    let _ = ledger.save_to_disk(&persistence_path);
                }
            } else if let Some(ref goal_text) = fallback_goal_prompt {
                let ledger = crate::context::memory::intent::IntentLedger::from_prompt_at_turn(
                    goal_text,
                    self.config.agent.intent.max_ledger_items,
                    turn_id,
                );
                if let Err(e) = ledger.save_to_disk(&persistence_path) {
                    tracing::warn!(
                        error = %e,
                        path = %persistence_path.display(),
                        "Failed to persist initial intent ledger"
                    );
                }
                self.intent_ledger = Some(ledger);
            }
        }

        // 1. Prune/compact conversation context if approaching budget while preserving active KV-cached prefix.
        // `idleCompact`: if the provider's 5-minute ephemeral KV cache TTL has expired, reset the watermark
        // so full prefix compaction and image eviction execute for free.
        if self
            .last_provider_call_at
            .is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(300))
        {
            tracing::info!(
                prev_watermark = self.kv_watermark_idx,
                "Provider KV cache TTL (300s) expired while idle; unlocking prefix for free idleCompact"
            );
            self.kv_watermark_idx = 0;
            self.prefix_ledger.reset();
            self.context_chunk_cache.clear_all_prefix_anchors();
        }
        self.kv_watermark_idx = self.kv_watermark_idx.min(self.messages.len());

        // Drop stale multimodal tool screenshots (`Role::Tool` images) ONLY above `kv_watermark_idx`
        // so cached prefix tokens stay byte-for-byte identical while uncached tool images are reclaimed.
        for prev_msg in &mut self.messages[self.kv_watermark_idx..] {
            if prev_msg.role == crate::agent::types::Role::Tool {
                prev_msg.images = None;
            }
        }
        let micro_metrics = crate::context::budget::MicroCompactor::compact_messages_from(
            &mut self.messages,
            2,
            self.kv_watermark_idx,
        );
        if micro_metrics.tokens_saved_estimate > 0 {
            self.turn_pruned_tokens_saved.fetch_add(
                micro_metrics.tokens_saved_estimate,
                std::sync::atomic::Ordering::Relaxed,
            );
            tracing::info!(
                superseded_reads = micro_metrics.superseded_reads_compacted,
                duplicate_reads = micro_metrics.duplicate_reads_compacted,
                mutation_echoes = micro_metrics.mutation_echoes_compacted,
                search_results = micro_metrics.search_results_compacted,
                tokens_saved = micro_metrics.tokens_saved_estimate,
                "Applied KV-aware semantic micro-compaction to uncached conversation tail"
            );
        }
        crate::context::auto_compact::AutoCompactor::strip_older_workspace_context_from(
            &mut self.messages,
            self.kv_watermark_idx,
        );
        let mut compaction_metrics = self.prune_context();

        // 2. Build Tri-Zone context:
        // Resolve any natural-language Caveman/Ponytail mode triggers BEFORE building Zone 1 so
        // mid-session toggles ("disable ponytail", "ponytail ultra", "ultracave") take effect immediately.
        let ws_root = self.workspace_root.clone();
        if let Some(triggered_level) =
            crate::agent::caveman::CavemanLevel::detect_natural_trigger(user_prompt)
        {
            self.config.agent.caveman_mode = triggered_level.is_enabled();
            if triggered_level.is_enabled() {
                self.config.agent.caveman_level = triggered_level.as_str().to_string();
            }
            let flag_path = crate::agent::caveman::default_flag_path(&ws_root);
            let _ = crate::agent::caveman::write_flag_safe(&flag_path, triggered_level);
        }
        if let Some(ponytail_level) =
            crate::agent::ponytail::PonytailLevel::detect_natural_trigger(user_prompt)
        {
            self.config.agent.ponytail_mode = ponytail_level.is_enabled();
            if ponytail_level.is_enabled() {
                self.config.agent.ponytail_level = ponytail_level.as_str().to_string();
            }
            let flag_path = crate::agent::ponytail::default_flag_path(&ws_root);
            let _ = crate::agent::ponytail::write_flag_safe(&flag_path, ponytail_level);
        }
        if let Some(focus_mode) =
            crate::agent::focus::FocusMode::detect_natural_trigger(user_prompt)
        {
            let flag_path = crate::agent::focus::default_flag_path(&ws_root);
            let _ = crate::agent::focus::write_flag_safe(&flag_path, focus_mode);
        }

        // Zone 1: Primacy Zone (static system prompt frozen per session for KV cache hits,
        // automatically invalidated if Caveman or Ponytail level changed via natural language,
        // `update_agent_config`, or `/settings`).
        let live_caveman = crate::agent::caveman::read_flag_safe(
            &crate::agent::caveman::default_flag_path(&ws_root),
        )
        .unwrap_or_else(|| {
            if self.config.agent.caveman_mode {
                crate::agent::caveman::CavemanLevel::from_str_active(
                    &self.config.agent.caveman_level,
                )
            } else {
                crate::agent::caveman::CavemanLevel::Off
            }
        });
        let live_ponytail = crate::agent::ponytail::resolve_ponytail_level(&ws_root);
        let live_modes = (live_caveman, live_ponytail);
        if self.cached_prompt_modes != Some(live_modes) {
            self.cached_static_system_prompt = None;
            self.cached_prompt_modes = Some(live_modes);
        }

        // Probe live local server telemetry (`model_id`, `n_ctx`, `n_params`) once on Turn 1 so
        // any GGUF loaded in llama.cpp / ik_llama.cpp / LM Studio feeds exact objective parameters
        // into the unified `ContextCapacityModel` without hardcoded model-name allowlists.
        if turn_id == 1 && self.config.is_local_provider(&self.config.provider.default) {
            if let Some(base_url) = self
                .config
                .get_provider_base_url(&self.config.provider.default)
            {
                if let Some(meta) =
                    crate::agent::models::probe_local_server_metadata(&base_url).await
                {
                    let mut telemetry_changed = false;
                    let is_placeholder_model = matches!(
                        self.config
                            .provider
                            .model
                            .trim()
                            .to_ascii_lowercase()
                            .as_str(),
                        "" | "local-model" | "default" | "default-model" | ":auto"
                    );
                    if is_placeholder_model {
                        if let Some(live_model) = meta.model_id {
                            tracing::info!(
                                provider = %self.config.provider.default,
                                model = %live_model,
                                "Auto-discovered active local model from server /v1/models"
                            );
                            self.config.provider.model = live_model;
                            telemetry_changed = true;
                        }
                    }
                    if let Some(n_params) = meta.n_params {
                        let billions = (n_params as f64) / 1e9;
                        if billions.is_finite() && billions > 0.0 {
                            self.cached_live_param_billions = Some(billions);
                            telemetry_changed = true;
                        }
                    }
                    if self.config.provider.context_window.is_none() {
                        if let Some(live_ctx) = meta.n_ctx {
                            self.compactor
                                .update_model(&self.config.provider.model, Some(live_ctx));
                            crate::context::budget::donut::set_active_context_limit(live_ctx);
                            telemetry_changed = true;
                        }
                    }
                    if telemetry_changed {
                        self.cached_static_system_prompt = None;
                    }
                }
            }
        }

        let capacity = self.current_capacity_model();
        tracing::debug!(
            model = %self.config.provider.model,
            ctx = capacity.context_window,
            params_b = ?capacity.param_billions,
            cap = format_args!("{:.3}", capacity.capacity_factor),
            zone0_budget = capacity.zone0_budget_tokens,
            tool_budget = capacity.tool_schema_budget_tokens,
            max_tools = capacity.max_active_tools,
            per_tool_budget = capacity.per_tool_budget_tokens,
            zone3_budget = capacity.zone3_budget_tokens,
            "Resolved unified ContextCapacityModel for turn"
        );

        if self.baseline_static_skills.is_none() {
            self.baseline_static_skills = Some(if capacity.zone0_budget_tokens < 2_400 {
                Vec::new()
            } else {
                crate::vault::store::VaultStore::new(&ws_root)
                    .collect_baseline_inlined_skill_names()
            });
        }
        let raw_system_prompt = self
            .cached_static_system_prompt
            .get_or_insert_with(|| {
                PromptBuilder::build_unified_system_prompt(&ws_root, None, capacity)
            })
            .clone();
        let system_prompt = self
            .zone0_aligner
            .stabilize_zone0(&raw_system_prompt)
            .stabilized_text;
        self.tool_lattice.verify_or_commit_plane0(&system_prompt);

        // Swarm Turn-Start Ingestion: Check for unread peer messages
        let mut peer_messages_block = String::new();
        if let (Ok(swarm_dir_str), Ok(task_id)) = (
            std::env::var("MINICODE_SWARM_DIR"),
            std::env::var("MINICODE_SWARM_TASK_ID"),
        ) {
            let swarm_dir_trimmed = swarm_dir_str.trim().to_string();
            let task_id_trimmed = task_id.trim().to_string();
            if !swarm_dir_trimmed.is_empty() && !task_id_trimmed.is_empty() {
                let last_seen = self.last_seen_swarm_msg_id.clone();
                let unread_res = tokio::task::spawn_blocking(move || {
                    let swarm_dir = std::path::Path::new(&swarm_dir_trimmed);
                    let bus = crate::agent::swarm::bus::SwarmMessageBus::new(swarm_dir)?;
                    bus.read_unread(&task_id_trimmed, last_seen.as_deref())
                })
                .await;

                if let Ok(Ok(unread)) = unread_res {
                    if !unread.is_empty() {
                        if let Some(newest) = unread.last() {
                            self.last_seen_swarm_msg_id = Some(newest.id.clone());
                        }
                        peer_messages_block =
                            crate::agent::prompt::format_peer_messages_prompt(&unread);
                    }
                }
            }
        }

        // Zone 3: Recency Zone (dynamic workspace context: git, active files, memory anchor, context budget)
        let git_service = crate::git::GitService::new(self.workspace_root.clone());
        let git_status = git_service.get_status().await.ok();
        let anchor_block = self.compactor.anchor().to_prompt_block();
        let working_set_vec: Vec<String> = self.active_working_set.iter().cloned().collect();

        let active_context_tokens = self.compactor.count_tokens(&self.messages);
        let model_token_limit = self.compactor.model_token_limit();
        let context_budget = crate::context::budget::ContextBudget::new(
            active_context_tokens,
            model_token_limit,
            self.cumulative_tokens_used,
        );

        let mut active_categories = self.session_active_categories.clone();
        let mut active_mcp_servers = self.session_active_mcp_servers.clone();
        let mut active_tool_names = self.session_active_tool_names.clone();

        // Idempotent initialization of MCP client (includes autonomous Runtime MCP Shield audit)
        if !self.mcp_client.is_initialized() {
            if let Err(e) = self.mcp_client.init_from_config(&self.config.mcp).await {
                tracing::warn!("Failed to initialize MCP client: {}", e);
            } else {
                let shield = self.mcp_client.shield_report().await;
                if shield.tools_quarantined > 0 || !shield.findings.is_empty() {
                    tracing::warn!(
                        servers = shield.servers_audited,
                        allowed = shield.tools_allowed,
                        warned = shield.tools_warned,
                        quarantined = shield.tools_quarantined,
                        findings = shield.findings.len(),
                        "MCP Shield audit summary on session startup"
                    );
                }
            }
        }
        let mcp_tools_by_server = self.mcp_client.get_tools_by_server().await;
        if !mcp_tools_by_server.is_empty() {
            self.tool_lattice.sync_mcp_tools(&mcp_tools_by_server);
        }

        let mut tools = self.rebuild_active_tools(
            user_prompt,
            &active_categories,
            &mcp_tools_by_server,
            &active_mcp_servers,
            &active_tool_names,
        );
        crate::context::budget::prefix_cache::align_tools_to_session_order(
            &mut self.session_tool_order,
            &mut tools,
        );
        if !prompt_signal.has_actionable_task_intent() && !prompt_signal.is_meta_query {
            // Only clear Zone-0 tools when no KV-cached prefix exists yet; clearing Zone 0 on a
            // cached multi-turn session would invalidate hundreds of thousands of cached tokens.
            if self.kv_watermark_idx == 0 {
                tools.clear();
            }
        }

        // Autonomous State-Driven Context Enrichment + Stateful Session Skill Harness
        let live_available_tools = Self::collect_available_tool_set(&mcp_tools_by_server);
        let live_active_tools: std::collections::HashSet<String> =
            tools.iter().map(|t| t.name.clone()).collect();
        let mut combined_excluded_skills: Vec<String> =
            self.baseline_static_skills.clone().unwrap_or_default();
        for s in &self.session_active_skills {
            if !combined_excluded_skills.contains(s) {
                combined_excluded_skills.push(s.clone());
            }
        }
        let prior_dynamic_session_skills: Vec<String> = self
            .session_active_skills
            .iter()
            .filter(|s| {
                !self
                    .baseline_static_skills
                    .as_ref()
                    .is_some_and(|b| b.contains(*s))
            })
            .cloned()
            .collect();

        let current_ui_sig = crate::agent::orchestrator::WorkflowRouter::ui_warehouse_signature(
            &self.workspace_root,
        );
        let omit_static_ui_warehouse = self
            .session_emitted_ui_warehouse_sig
            .as_deref()
            .is_some_and(|prev| prev == current_ui_sig);
        let context_pressure_pct =
            ((active_context_tokens.saturating_mul(100)) / model_token_limit.max(1)).min(100) as u8;

        let turn_zone3_budget = capacity.zone3_budget_for_energy(prompt_signal.task_energy());
        let (raw_workflow_enrichment, newly_inlined_skills) = if turn_zone3_budget < 450 {
            (None, Vec::new())
        } else {
            crate::agent::orchestrator::WorkflowRouter::enrich_state_driven_context_with_delta(
                &self.workspace_root,
                user_prompt,
                Some(&combined_excluded_skills),
                Some(live_available_tools.clone()),
                Some(live_active_tools.clone()),
                crate::agent::orchestrator::SessionContextDeltaOptions {
                    omit_static_ui_warehouse: omit_static_ui_warehouse
                        || capacity.zone0_budget_tokens < 2_400,
                    context_pressure_pct: Some(context_pressure_pct),
                },
            )
            .await
        };

        if raw_workflow_enrichment
            .as_deref()
            .is_some_and(|enr| enr.contains("<recommended_miniblocks>"))
        {
            self.session_emitted_ui_warehouse_sig = Some(current_ui_sig);
        }

        if !newly_inlined_skills.is_empty() {
            for s in &newly_inlined_skills {
                self.session_active_skills.insert(s.clone());
            }
            // Refresh active tools cleanly when new turn skills activated so their primary
            // `allowed_tools` enter via `auto_promoted_tools` inside `DEFAULT_DYNAMIC_TOOL_BUDGET`
            // without overflowing the consolidated turn-1 tool surface.
            if prompt_signal.has_substantive_goal_intent() {
                let rebuilt = self.rebuild_active_tools(
                    user_prompt,
                    &active_categories,
                    &mcp_tools_by_server,
                    &active_mcp_servers,
                    &active_tool_names,
                );
                if self.kv_watermark_idx == 0 {
                    // No LLM request has established a Zone-0 KV cache yet, so replace cleanly
                    // rather than append-only unioning with the provisional pre-skill set.
                    tools = rebuilt;
                    self.session_tool_order = tools.iter().map(|t| t.name.clone()).collect();
                } else {
                    let (merged, changed, _) =
                        crate::context::budget::prefix_cache::append_only_merge_tools(
                            &tools, rebuilt,
                        );
                    if changed {
                        tools = merged;
                        self.session_tool_order = tools.iter().map(|t| t.name.clone()).collect();
                    }
                }
            }
        }
        if prompt_signal.has_actionable_task_intent() {
            // Accrue active tool names monotonically across the session AFTER Turn-1 skill
            // enrichment has finalized `tools`, so follow-up prompts ("continue", "ok go on",
            // "fix that") never drop previously cached Zone-0 schemas.
            for t in &tools {
                active_tool_names.insert(t.name.clone());
            }
            self.session_active_tool_names
                .clone_from(&active_tool_names);
        }
        let tool_registry_telemetry =
            crate::tools::category::format_tool_registry_telemetry_block_with_detail(
                &tools,
                &mcp_tools_by_server,
                capacity.zone3_budget_tokens >= 1_500
                    && (prompt_signal.has_actionable_task_intent() || prompt_signal.is_meta_query),
            );

        let session_skills_pin = if prompt_signal.has_actionable_task_intent()
            && !prior_dynamic_session_skills.is_empty()
        {
            let uris: Vec<String> = prior_dynamic_session_skills
                .iter()
                .map(|s| format!("`skill://{}`", s))
                .collect();
            format!(
                "<session_active_skills>\n  Sticky Active Session Skills (already loaded in context — do NOT reload unless compacted): {}\n</session_active_skills>",
                uris.join(", ")
            )
        } else {
            String::new()
        };

        // Auto-initialize living IntentLedger only when prompt carries actionable task intent
        if self.config.agent.intent.enabled
            && self.intent_ledger.is_none()
            && !user_prompt.trim().starts_with('/')
            && prompt_signal.has_actionable_task_intent()
        {
            self.intent_ledger = Some(crate::context::memory::intent::IntentLedger::new(
                user_prompt,
            ));
        }

        let mut prompt_with_context = PromptBuilder::build_unified_turn_context(
            &self.workspace_root,
            user_prompt,
            turn_id,
            !tools.is_empty(),
            if anchor_block.is_empty() {
                None
            } else {
                Some(&anchor_block)
            },
            &working_set_vec,
            git_status.as_ref(),
            Some(&context_budget),
            if self.config.agent.intent.enabled {
                self.intent_ledger.as_ref()
            } else {
                None
            },
            raw_workflow_enrichment.as_deref(),
            if session_skills_pin.is_empty() {
                None
            } else {
                Some(&session_skills_pin)
            },
            if tool_registry_telemetry.trim().is_empty() {
                None
            } else {
                Some(&tool_registry_telemetry)
            },
            prompt_signal,
            capacity,
        );

        if !peer_messages_block.is_empty() {
            prompt_with_context =
                format!("{}\n\n{}", peer_messages_block.trim(), prompt_with_context);
        }

        // LATTICE Zone-3 Tail Anchors (zero Zone-0 mutation; strictly zero-duplication):
        // 1. Hoisted live volatile Zone-0 bindings (`<runtime_volatile_bindings>`)
        // 2. Evicted unresolved user asks (`<pending_user_asks_backstop>`)
        // 3. Verified Failure→Fix causal lessons (`<verified_failure_fix_lessons>`)
        {
            let mut lattice_tail_blocks: Vec<String> = Vec::new();
            if let Some(hoisted) = self.zone0_aligner.render_hoisted_tail() {
                lattice_tail_blocks.push(hoisted);
            }
            if prompt_signal.has_substantive_goal_intent() {
                let live_texts: Vec<&str> =
                    self.messages.iter().map(|m| m.content.as_str()).collect();
                if let Some(backstop) = self
                    .pending_asks_backstop
                    .render_evicted_backstop(&live_texts)
                {
                    lattice_tail_blocks.push(backstop);
                }
                if let Some(lessons) = self.ssa_liveness.format_resolved_lessons_block() {
                    lattice_tail_blocks.push(lessons);
                }
                self.pending_asks_backstop.record_ask(turn_id, user_prompt);
            }
            if !lattice_tail_blocks.is_empty() {
                prompt_with_context = format!(
                    "{}\n\n{}",
                    lattice_tail_blocks.join("\n"),
                    prompt_with_context
                );
            }
        }

        let matched_directive = crate::agent::boulder::BoulderState::match_directive(user_prompt);
        let is_ralph_loop = matched_directive
            .map(|(r, _)| r.enables_ralph_promise)
            .unwrap_or(false);
        let is_ultrawork =
            Self::detect_ultrawork_intent(user_prompt) || matched_directive.is_some();
        if is_ultrawork {
            let ralph_contract = if is_ralph_loop {
                "\n4. RALPH LOOP CONTRACT: Do NOT conclude until all work and verification gates pass, then emit `<promise>DONE</promise>` in your final completion message."
            } else {
                ""
            };
            prompt_with_context = format!(
                "[AUTONOMOUS ULTRAWORK MODE ACTIVE]\n\
                 1. Execute with maximum thoroughness and zero premature stopping.\n\
                 2. Structure multi-step work in `create_plan` (Tier 1) and break the active step down with `power_plan` (Tier 2), delegate parallelizable subtasks to specialized `MiniPub` workers (`delegate_task` with `category` and `load_skills`, or `execute_task_dag` for dependent tasks), and verify all changes via `power_verify`.\n\
                 3. Do NOT stop until 100% of planned steps and verification gates are complete.{}\n\n{}",
                ralph_contract,
                prompt_with_context
            );
        }

        let attached_images =
            Self::extract_user_image_attachments(user_prompt, &self.workspace_root);
        if attached_images.is_empty() {
            self.messages.push(Message::user(prompt_with_context));
        } else {
            self.messages.push(Message::user_with_images(
                prompt_with_context,
                attached_images,
            ));
        }
        if compaction_metrics.is_none() {
            compaction_metrics = self.prune_context();
        }
        let message_index = self.messages.len().saturating_sub(1);

        if let Some(metrics) = compaction_metrics {
            let compact_event = AgentEvent::ContextCompacted {
                turn_id,
                tier: metrics.tier,
                turns_summarized: metrics.turns_summarized,
                tokens_before: metrics.tokens_before,
                tokens_after: metrics.tokens_after,
                savings_percent: metrics.savings_percent,
            };
            if let Err(e) = self
                .session_store
                .append_event(&self.session_id, &compact_event)
            {
                tracing::warn!("Failed to persist ContextCompacted event: {}", e);
            }
            let _ = event_sender.send(compact_event);
        }

        // Record turn start checkpoint with prompt and message boundary
        if let Err(e) = self
            .backup_manager
            .record_turn_start(turn_id, user_prompt, message_index)
        {
            tracing::warn!(turn = turn_id, error = %e, "Failed to record turn start checkpoint");
        }

        // Reset stuck detector, MiniEconomy & ToolLattice per-turn taint trackers at start of user turn
        self.stuck_detector.reset();
        self.economy_loop_guard.reset();
        self.turn_command_tracker.reset();
        self.turn_mistake_tracker.reset();
        self.tool_lattice.reset_turn_taint();
        self.turn_pruned_tools_count
            .store(0, std::sync::atomic::Ordering::Relaxed);
        self.turn_pruned_tokens_saved
            .store(0, std::sync::atomic::Ordering::Relaxed);

        // Emit current plan without auto-completing tasks against pre-existing files on disk
        self.emit_current_plan(Some(turn_id), &event_sender);

        let now_ts = chrono::Utc::now().to_rfc3339();

        let prompt_event = AgentEvent::UserPrompt {
            turn_id,
            timestamp: now_ts.clone(),
            prompt: user_prompt.to_string(),
        };
        if let Err(e) = self
            .session_store
            .append_event(&self.session_id, &prompt_event)
        {
            tracing::warn!("Failed to persist UserPrompt event: {}", e);
        }
        let _ = event_sender.send(prompt_event);

        let initial_context_tokens = self.count_current_context_tokens();

        let start_event = AgentEvent::TurnStart {
            turn_id,
            timestamp: now_ts,
            model: self.config.provider.model.clone(),
            context_tokens: initial_context_tokens,
        };
        if let Err(e) = self
            .session_store
            .append_event(&self.session_id, &start_event)
        {
            tracing::warn!("Failed to persist TurnStart event: {}", e);
        }
        event_sender.send(start_event)?;

        if let Some(loaded_name) = slash_loaded_skill {
            let skill_event = AgentEvent::SkillActivity {
                turn_id,
                action: "loaded".to_string(),
                skills: vec![loaded_name],
                detail: Some("Activated via slash command".to_string()),
            };
            let _ = self
                .session_store
                .append_event(&self.session_id, &skill_event);
            let _ = event_sender.send(skill_event);
        }

        if is_ultrawork {
            let _ = event_sender.send(AgentEvent::Heartbeat {
                turn_id: Some(turn_id),
                timestamp: chrono::Utc::now().to_rfc3339(),
                status: "toast:ultrawork\tUltrawork Mode Active\tExtended 32K thinking + 5x Boulder continuation enforcer".to_string(),
            });
        }

        let turn_active_skills = if capacity.zone0_budget_tokens >= 2_400
            && prompt_signal.has_actionable_task_intent()
        {
            let effective_ws: &[String] = if prompt_signal.has_code_exploration_intent()
                || prompt_signal.has_plan_continuation_affinity()
            {
                &working_set_vec[..]
            } else {
                &[]
            };
            let effective_objective = active_plan_text.as_deref().or_else(|| {
                prompt_signal
                    .has_plan_continuation_affinity()
                    .then_some(fallback_goal_prompt.as_deref())
                    .flatten()
            });
            let live_active_after: std::collections::HashSet<String> =
                tools.iter().map(|t| t.name.clone()).collect();
            let vstore_turn = crate::vault::store::VaultStore::new(&self.workspace_root)
                .with_tool_capabilities(live_available_tools, live_active_after);
            let resolved = vstore_turn.resolve_turn_active_skills(
                user_prompt,
                effective_objective,
                effective_ws,
            );
            let baseline_set: std::collections::HashSet<String> = self
                .baseline_static_skills
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|s| s.to_ascii_lowercase())
                .collect();
            // Unify `SkillActivity`, `session_active_skills`, and `skill_telemetry.json`:
            // prioritize skills actually injected into context (`newly_inlined_skills`), and only
            // include additional `resolved` skills that are genuinely active in baseline/project
            // scope (avoiding phantom `SkillActivity` badges for un-inlined unrelated skills).
            let mut merged = Vec::new();
            for s in &newly_inlined_skills {
                if !merged.iter().any(|m: &String| m.eq_ignore_ascii_case(s)) {
                    merged.push(s.clone());
                }
            }
            // Include any complementary skills whose sections were genuinely MMR-compiled into
            // this turn's prompt (`last_compiled_sections.json`), keeping `SkillActivity` honest.
            if !newly_inlined_skills.is_empty() {
                for sec_key in
                    crate::vault::compiler::load_last_compiled_sections(&self.workspace_root)
                {
                    if let Some((sk_name, _)) = sec_key.split_once('#') {
                        let clean = sk_name.trim();
                        if !clean.is_empty()
                            && !merged
                                .iter()
                                .any(|m: &String| m.eq_ignore_ascii_case(clean))
                            && merged.len() < 4
                        {
                            merged.push(clean.to_string());
                        }
                    }
                }
            }
            for s in &resolved {
                let lower = s.to_ascii_lowercase();
                let grounded_in_context = baseline_set.contains(&lower)
                    || self.session_active_skills.contains(&lower)
                    || vstore_turn
                        .get_skill(s)
                        .is_ok_and(|sk| sk.is_active_in_project);
                if (grounded_in_context || merged.is_empty())
                    && !merged.iter().any(|m: &String| m.eq_ignore_ascii_case(s))
                {
                    merged.push(s.clone());
                }
                if merged.len() >= 4 {
                    break;
                }
            }
            merged
        } else {
            Vec::new()
        };
        if !turn_active_skills.is_empty() {
            for s in &turn_active_skills {
                let clean = crate::vault::models::sanitize_skill_name(s);
                if !clean.is_empty() {
                    self.session_active_skills.insert(clean);
                }
            }
            crate::vault::store::VaultStore::new(&self.workspace_root)
                .record_skill_activations(&turn_active_skills);
            let skill_event = AgentEvent::SkillActivity {
                turn_id,
                action: "using".to_string(),
                skills: turn_active_skills,
                detail: None,
            };
            let _ = self
                .session_store
                .append_event(&self.session_id, &skill_event);
            let _ = event_sender.send(skill_event);
        }

        let mut turn_response = String::new();
        let mut turn_tool_calls = Vec::new();
        let mut turn_tool_results = Vec::new();
        let mut last_prompt_tokens: usize = 0;
        let mut last_cached_prompt_tokens: usize = 0;
        let mut last_completion_tokens: usize = 0;
        let mut cumulative_completion_tokens: usize = 0;
        let mut turn_files_modified = Vec::new();
        let turn_started_at = std::time::SystemTime::now();
        self.turn_workspace_fingerprints = self.snapshot_workspace_fingerprints();
        let turn_start_fingerprints = self.turn_workspace_fingerprints.clone();
        let mut items_progressed_this_turn = false;
        let mut yielded_for_async_background = false;

        // Automatically begin a workspace transaction only when prompt carries mutating task intent
        let turn_tx_id = (prompt_signal.has_actionable_task_intent()
            && !prompt_signal.is_epistemic_question)
            .then(|| {
                crate::session::transaction::TransactionManager::get_active(&self.workspace_root)
                    .ok()
                    .flatten()
                    .is_none()
                    .then(|| {
                        crate::session::transaction::TransactionManager::begin(
                            &self.workspace_root,
                            &format!(
                                "Autonomous turn #{}: {}",
                                turn_id,
                                user_prompt.chars().take(80).collect::<String>()
                            ),
                        )
                        .map_err(|e| {
                            tracing::debug!(error = %e, "Could not begin automatic transaction for turn");
                        })
                        .ok()
                        .map(|m| m.tx_id)
                    })
                    .flatten()
            })
            .flatten();

        let mut max_iterations = self.config.agent.max_tool_iterations;
        let mut auto_continues_remaining = if self.config.agent.auto_continue {
            if is_ultrawork {
                self.config.agent.max_auto_continues.max(8)
            } else {
                self.config.agent.max_auto_continues
            }
        } else {
            0
        };
        let max_boulder_nudges: usize = if is_ultrawork { 5 } else { 3 };
        let initial_boulder = if is_ralph_loop || prompt_signal.has_plan_continuation_affinity() {
            crate::agent::boulder::BoulderState::sync_from_workspace(
                &self.workspace_root,
                is_ralph_loop,
                max_boulder_nudges,
            )
        } else {
            Default::default()
        };
        let mut iteration = 0;
        let mut heal_attempts = 0;
        let mut fresh_critic_ran_this_turn = false;
        let mut harvested_recoveries_this_turn = false;
        let mut verification_passed: Option<bool> = None;
        let mut last_verification_failure: Option<(String, String)> = None;
        let mut plan_continuation_nudges: usize = initial_boulder
            .continuation_count
            .min(max_boulder_nudges.saturating_sub(1));
        let mut thought_only_nudges: usize = 0;
        let mut was_cancelled = false;
        let mut circuit_tripped = false;
        let mut hit_iteration_limit = false;

        let effective_thinking_budget = if is_ultrawork {
            Some(
                self.config
                    .provider
                    .thinking_budget
                    .unwrap_or(0)
                    .max(16_000),
            )
        } else {
            self.config.provider.thinking_budget
        };

        let effective_max_tokens = capacity.effective_max_tokens(self.config.provider.max_tokens);

        let mut options = CompletionOptions {
            model: self.config.provider.model.clone(),
            temperature: self.config.provider.temperature,
            max_tokens: effective_max_tokens,
            system_instruction: Some(system_prompt),
            thinking_budget: effective_thinking_budget,
            reasoning_effort: self.config.provider.reasoning_effort.clone(),
            prompt_cache_key: Some(format!("minicode:session:{}", self.session_id)),
            stream: self.config.agent.streaming,
        };

        let max_retries = DEFAULT_MAX_RETRIES;

        while max_iterations == 0 || iteration < max_iterations {
            // Check cancellation before each LLM call
            if let Some(cancel) = &cancel_token {
                if cancel.is_cancelled() {
                    tracing::info!("Turn #{} cancelled before LLM request", turn_id);
                    was_cancelled = true;
                    break;
                }
            }

            iteration += 1;

            // In long-horizon multi-step turns, proactively prune context and strip older reasoning
            // to prevent context bloat before requesting next LLM completion.
            if iteration > 1 {
                self.prune_context();
            }
            crate::agent::subagent::relay::get_global_relay_store()
                .sync_parent_messages(&self.workspace_root, &self.messages);
            let mut retry_count = 0;

            let mut iteration_text = String::new();
            let mut pending_tool_calls: Vec<ToolCall> = Vec::new();
            let turn_response_len_before = turn_response.len();

            let mut success = false;
            self.speculative_executor.reset_turn().await;
            while !success && retry_count <= max_retries {
                let completions_before = cumulative_completion_tokens;

                if self.config.agent.streaming {
                    // --- Streaming mode: consume chunks incrementally, emit deltas live ---
                    let stream_fut =
                        self.provider
                            .stream_completion(&self.messages, &tools, &options);
                    let stream_res = if let Some(cancel) = &cancel_token {
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                was_cancelled = true;
                                self.speculative_executor.cancel_all().await;
                                break;
                            }
                            res = stream_fut => res,
                        }
                    } else {
                        stream_fut.await
                    };

                    let mut stream = match stream_res {
                        Ok(s) => s,
                        Err(e) => {
                            self.speculative_executor.cancel_all().await;
                            if retry_count < max_retries && e.is_retryable_provider_error() {
                                retry_count += 1;
                                let delay_secs = e.retry_backoff_secs(retry_count);
                                let retry_msg = format!(
                                    "⚠ Provider connection error. Retrying in {}s (attempt {}/{})...",
                                    delay_secs, retry_count, max_retries
                                );
                                let event = AgentEvent::Error {
                                    turn_id: Some(turn_id),
                                    code: "provider_error".to_string(),
                                    message: retry_msg,
                                    retrying: true,
                                    retry_after_ms: Some(delay_secs * 1000),
                                };
                                if let Err(e) = event_sender.send(event) {
                                    tracing::debug!(error = %e, "Failed to send retry error event");
                                }
                                if let Some(cancel) = &cancel_token {
                                    tokio::select! {
                                        _ = tokio::time::sleep(std::time::Duration::from_secs(delay_secs)) => {}
                                        _ = cancel.cancelled() => {
                                            tracing::info!("Turn #{} cancelled during retry backoff", turn_id);
                                            was_cancelled = true;
                                            break;
                                        }
                                    }
                                } else {
                                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs))
                                        .await;
                                }
                                iteration_text.clear();
                                pending_tool_calls.clear();
                                turn_response.truncate(turn_response_len_before);
                                cumulative_completion_tokens = completions_before;
                                continue;
                            }
                            let err_event = AgentEvent::Error {
                                turn_id: Some(turn_id),
                                code: "provider_error".to_string(),
                                message: e.to_string(),
                                retrying: false,
                                retry_after_ms: None,
                            };
                            let _ = self
                                .session_store
                                .append_event(&self.session_id, &err_event);
                            let _ = event_sender.send(err_event);
                            let end_event = AgentEvent::TurnEnd {
                                turn_id,
                                status: "error".to_string(),
                                total_tokens_used: last_prompt_tokens
                                    .saturating_add(cumulative_completion_tokens),
                                files_modified: turn_files_modified.clone(),
                                cached_prompt_tokens: last_cached_prompt_tokens,
                                duration_ms: Some(
                                    turn_started_at
                                        .elapsed()
                                        .unwrap_or_default()
                                        .as_millis()
                                        .max(1) as u64,
                                ),
                            };
                            let _ = self
                                .session_store
                                .append_event(&self.session_id, &end_event);
                            let _ = event_sender.send(end_event);
                            let tx_files = self.finalize_turn_transaction(turn_tx_id.as_deref());
                            self.record_pending_uncommitted_files(&tx_files);
                            self.record_pending_uncommitted_files(&turn_files_modified);
                            self.cleanup_turn_background_resources(false, true).await;
                            return Err(e);
                        }
                    };

                    let mut stream_error = None;
                    let mut cancelled = false;

                    let mut thought_splitter = crate::agent::prompt::ThoughtStreamSplitter::new();
                    loop {
                        let next_chunk = if let Some(ref cancel) = cancel_token {
                            tokio::select! {
                                _ = cancel.cancelled() => {
                                    cancelled = true;
                                    break;
                                }
                                chunk = stream.next() => chunk,
                            }
                        } else {
                            stream.next().await
                        };

                        match next_chunk {
                            Some(Ok(StreamChunk::Delta(delta))) => {
                                iteration_text.push_str(&delta);
                                turn_response.push_str(&delta);
                                for seg in thought_splitter.push(&delta) {
                                    let delta_event = match seg {
                                        crate::agent::prompt::ThoughtSegment::Thinking(d) => {
                                            AgentEvent::ThinkingDelta { turn_id, delta: d }
                                        }
                                        crate::agent::prompt::ThoughtSegment::Content(d) => {
                                            AgentEvent::StreamDelta { turn_id, delta: d }
                                        }
                                    };
                                    if let Err(e) = self
                                        .session_store
                                        .append_event(&self.session_id, &delta_event)
                                    {
                                        tracing::warn!(
                                            "Failed to persist streaming delta event: {}",
                                            e
                                        );
                                    }
                                    if let Err(e) = event_sender.send(delta_event) {
                                        tracing::debug!(
                                            error = %e,
                                            "Failed to send stream delta event"
                                        );
                                    }
                                }
                            }
                            Some(Ok(StreamChunk::ToolCallProgress { name, args_preview })) => {
                                let _ = event_sender.send(AgentEvent::Heartbeat {
                                    timestamp: String::new(),
                                    status: format!("tool_stream:{}\t{}", name, args_preview),
                                    turn_id: Some(turn_id),
                                });
                            }
                            Some(Ok(StreamChunk::ToolCallChunk(tool_call))) => {
                                let call_event = AgentEvent::ToolCall {
                                    turn_id,
                                    tool_id: tool_call.id.clone(),
                                    tool: tool_call.name.clone(),
                                    args: tool_call.arguments.clone(),
                                };
                                if let Err(e) = self
                                    .session_store
                                    .append_event(&self.session_id, &call_event)
                                {
                                    tracing::warn!("Failed to persist ToolCall event: {}", e);
                                }
                                if let Err(e) = event_sender.send(call_event) {
                                    tracing::debug!(error = %e, "Failed to send tool call event");
                                }

                                // Speculatively pre-execute read-only tools in background
                                self.speculative_executor
                                    .on_tool_call_streamed(turn_id, &tool_call)
                                    .await;

                                pending_tool_calls.push(tool_call);
                            }
                            Some(Ok(StreamChunk::Usage {
                                prompt_tokens,
                                completion_tokens,
                                cached_prompt_tokens,
                            })) => {
                                if prompt_tokens > 0 {
                                    last_prompt_tokens = prompt_tokens;
                                    last_cached_prompt_tokens = cached_prompt_tokens;
                                    last_completion_tokens = 0;
                                } else if cached_prompt_tokens > 0 {
                                    last_cached_prompt_tokens = cached_prompt_tokens;
                                }
                                if completion_tokens > 0 {
                                    last_completion_tokens = completion_tokens;
                                    cumulative_completion_tokens += completion_tokens;
                                }
                                let live_used =
                                    last_prompt_tokens.saturating_add(last_completion_tokens);
                                let update_event = AgentEvent::ContextTokensUpdated {
                                    turn_id,
                                    used_tokens: live_used,
                                    cached_tokens: last_cached_prompt_tokens,
                                };
                                let _ = event_sender.send(update_event);
                            }
                            Some(Ok(StreamChunk::Done)) => {
                                break;
                            }
                            Some(Err(e)) => {
                                stream_error = Some(e);
                                break;
                            }
                            None => {
                                break;
                            }
                        }
                    }

                    for seg in thought_splitter.flush() {
                        let delta_event = match seg {
                            crate::agent::prompt::ThoughtSegment::Thinking(d) => {
                                AgentEvent::ThinkingDelta { turn_id, delta: d }
                            }
                            crate::agent::prompt::ThoughtSegment::Content(d) => {
                                AgentEvent::StreamDelta { turn_id, delta: d }
                            }
                        };
                        let _ = self
                            .session_store
                            .append_event(&self.session_id, &delta_event);
                        let _ = event_sender.send(delta_event);
                    }

                    if cancelled {
                        self.speculative_executor.cancel_all().await;
                        tracing::info!("Turn #{} cancelled during stream consumption", turn_id);
                        was_cancelled = true;
                        break;
                    }

                    if let Some(err) = stream_error {
                        const BENIGN_STREAM_EOF_PATTERNS: &[&str] = &[
                            "stream ended",
                            "connection reset",
                            "broken pipe",
                            "unexpected eof",
                            "connection closed",
                            "error decoding response body",
                            "incomplete message",
                            "channel closed",
                        ];
                        let err_msg = err.to_string().to_lowercase();
                        let is_benign_eof = BENIGN_STREAM_EOF_PATTERNS
                            .iter()
                            .any(|pat| err_msg.contains(pat))
                            && !err_msg.contains("incomplete tool call");

                        let visible_text =
                            crate::agent::prompt::strip_thought_blocks(&iteration_text);
                        let has_unfinished_plan =
                            crate::context::memory::working_memory::WorkingMemory::new(
                                &self.workspace_root,
                            )
                            .read_active_plan_summary()
                            .map(|s| s.total_tasks > 0 && s.completed_tasks < s.total_tasks)
                            .unwrap_or(false);

                        if !pending_tool_calls.is_empty() {
                            tracing::info!(
                                "Tolerating trailing stream closure after receiving {} complete tool calls: {}",
                                pending_tool_calls.len(),
                                err_msg
                            );
                        } else if is_benign_eof
                            && !visible_text.trim().is_empty()
                            && !has_unfinished_plan
                        {
                            tracing::info!(
                                "Tolerating trailing stream closure after receiving response ({} visible chars): {}",
                                visible_text.len(),
                                err_msg
                            );
                        } else if retry_count < max_retries && err.is_retryable_provider_error() {
                            retry_count += 1;
                            let delay_secs = err.retry_backoff_secs(retry_count);
                            let retry_msg = format!(
                                "⚠ Rate limit or network error. Retrying in {}s (attempt {}/{})...",
                                delay_secs, retry_count, max_retries
                            );
                            let event = AgentEvent::Error {
                                turn_id: Some(turn_id),
                                code: "rate_limited".to_string(),
                                message: retry_msg,
                                retrying: true,
                                retry_after_ms: Some(delay_secs * 1000),
                            };
                            if let Err(e) = event_sender.send(event) {
                                tracing::debug!(error = %e, "Failed to send retry error event");
                            }
                            if let Some(cancel) = &cancel_token {
                                tokio::select! {
                                    _ = tokio::time::sleep(std::time::Duration::from_secs(delay_secs)) => {}
                                    _ = cancel.cancelled() => {
                                        tracing::info!("Turn #{} cancelled during rate-limit backoff", turn_id);
                                        was_cancelled = true;
                                        break;
                                    }
                                }
                            } else {
                                tokio::time::sleep(std::time::Duration::from_secs(delay_secs))
                                    .await;
                            }
                            iteration_text.clear();
                            pending_tool_calls.clear();
                            turn_response.truncate(turn_response_len_before);
                            cumulative_completion_tokens = completions_before;
                            continue;
                        } else {
                            let err_event = AgentEvent::Error {
                                turn_id: Some(turn_id),
                                code: "provider_error".to_string(),
                                message: err.to_string(),
                                retrying: false,
                                retry_after_ms: None,
                            };
                            let _ = self
                                .session_store
                                .append_event(&self.session_id, &err_event);
                            let _ = event_sender.send(err_event);
                            let end_event = AgentEvent::TurnEnd {
                                turn_id,
                                status: "error".to_string(),
                                total_tokens_used: last_prompt_tokens
                                    .saturating_add(cumulative_completion_tokens),
                                files_modified: turn_files_modified.clone(),
                                cached_prompt_tokens: last_cached_prompt_tokens,
                                duration_ms: Some(
                                    turn_started_at
                                        .elapsed()
                                        .unwrap_or_default()
                                        .as_millis()
                                        .max(1) as u64,
                                ),
                            };
                            let _ = self
                                .session_store
                                .append_event(&self.session_id, &end_event);
                            let _ = event_sender.send(end_event);
                            let tx_files = self.finalize_turn_transaction(turn_tx_id.as_deref());
                            self.record_pending_uncommitted_files(&tx_files);
                            self.record_pending_uncommitted_files(&turn_files_modified);
                            self.cleanup_turn_background_resources(false, true).await;
                            return Err(err);
                        }
                    }

                    success = true;
                } else {
                    // --- Non-streaming mode: collect full response, emit aggregated events ---
                    let nonstreaming_fut = self.run_nonstreaming_iteration(
                        &self.messages,
                        &tools,
                        &options,
                        &event_sender,
                        &self.session_id,
                        turn_id,
                    );
                    let nonstreaming_res = if let Some(cancel) = &cancel_token {
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                was_cancelled = true;
                                break;
                            }
                            res = nonstreaming_fut => res,
                        }
                    } else {
                        nonstreaming_fut.await
                    };

                    match nonstreaming_res {
                        Ok((iter_text, tool_calls, last_pt, cum_ct, cached_pt)) => {
                            iteration_text = iter_text;
                            pending_tool_calls = tool_calls;
                            if last_pt > 0 {
                                last_prompt_tokens = last_pt;
                                last_cached_prompt_tokens = cached_pt;
                                last_completion_tokens = 0;
                            } else if cached_pt > 0 {
                                last_cached_prompt_tokens = cached_pt;
                            }
                            if cum_ct > 0 {
                                last_completion_tokens = cum_ct;
                                cumulative_completion_tokens += cum_ct;
                            }
                            let live_used =
                                last_prompt_tokens.saturating_add(last_completion_tokens);
                            let update_event = AgentEvent::ContextTokensUpdated {
                                turn_id,
                                used_tokens: live_used,
                                cached_tokens: last_cached_prompt_tokens,
                            };
                            let _ = event_sender.send(update_event);
                        }
                        Err(e) => {
                            if retry_count < max_retries && e.is_retryable_provider_error() {
                                retry_count += 1;
                                let delay_secs = e.retry_backoff_secs(retry_count);
                                let retry_msg = format!(
                                    "Provider connection error. Retrying in {}s (attempt {}/{})...",
                                    delay_secs, retry_count, max_retries
                                );
                                let event = AgentEvent::Error {
                                    turn_id: Some(turn_id),
                                    code: "provider_error".to_string(),
                                    message: retry_msg,
                                    retrying: true,
                                    retry_after_ms: Some(delay_secs * 1000),
                                };
                                let _ = event_sender.send(event);
                                if let Some(cancel) = &cancel_token {
                                    tokio::select! {
                                        _ = tokio::time::sleep(std::time::Duration::from_secs(delay_secs)) => {}
                                        _ = cancel.cancelled() => {
                                            was_cancelled = true;
                                            break;
                                        }
                                    }
                                } else {
                                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs))
                                        .await;
                                }
                                iteration_text.clear();
                                pending_tool_calls.clear();
                                turn_response.truncate(turn_response_len_before);
                                cumulative_completion_tokens = completions_before;
                                continue;
                            }
                            let err_event = AgentEvent::Error {
                                turn_id: Some(turn_id),
                                code: "provider_error".to_string(),
                                message: e.to_string(),
                                retrying: false,
                                retry_after_ms: None,
                            };
                            let _ = self
                                .session_store
                                .append_event(&self.session_id, &err_event);
                            let _ = event_sender.send(err_event);
                            let end_event = AgentEvent::TurnEnd {
                                turn_id,
                                status: "error".to_string(),
                                total_tokens_used: last_prompt_tokens
                                    .saturating_add(cumulative_completion_tokens),
                                files_modified: turn_files_modified.clone(),
                                cached_prompt_tokens: last_cached_prompt_tokens,
                                duration_ms: Some(
                                    turn_started_at
                                        .elapsed()
                                        .unwrap_or_default()
                                        .as_millis()
                                        .max(1) as u64,
                                ),
                            };
                            let _ = self
                                .session_store
                                .append_event(&self.session_id, &end_event);
                            let _ = event_sender.send(end_event);
                            let tx_files = self.finalize_turn_transaction(turn_tx_id.as_deref());
                            self.record_pending_uncommitted_files(&tx_files);
                            self.record_pending_uncommitted_files(&turn_files_modified);
                            self.cleanup_turn_background_resources(false, true).await;
                            return Err(e);
                        }
                    }
                    success = true;
                }
            }

            if was_cancelled {
                break;
            }

            // Record the exact message boundary just transmitted and cached in provider KV memory.
            self.kv_watermark_idx = self.messages.len();
            self.last_provider_call_at = Some(std::time::Instant::now());
            let prefix_report = self.prefix_ledger.commit_prefix(
                options.system_instruction.as_deref().unwrap_or(""),
                &tools,
                &self.messages,
            );
            self.context_chunk_cache.persist_l2();
            tracing::debug!(
                turn_id,
                matched_chunks = prefix_report.matched_chunks,
                total_chunks = prefix_report.total_chunks,
                hit_ratio = format_args!("{:.3}", prefix_report.hit_ratio),
                system_hit = prefix_report.system_hit,
                matched_tools = prefix_report.matched_tool_schemas,
                lccp_msgs = prefix_report.lccp_message_count,
                "KV prefix chunk alignment committed"
            );

            // If assistant produced tool calls, execute them and continue ReAct loop
            if !pending_tool_calls.is_empty() {
                let clean_text = crate::agent::prompt::strip_thought_blocks(&iteration_text);
                self.messages.push(Message::assistant_with_tools(
                    clean_text,
                    pending_tool_calls.clone(),
                ));
                crate::agent::subagent::relay::get_global_relay_store()
                    .sync_parent_messages(&self.workspace_root, &self.messages);

                let raw_stages =
                    crate::agent::speculative::ExecutionPlanner::plan(pending_tool_calls.clone());
                let mut stages = Vec::with_capacity(raw_stages.len());
                for st in raw_stages {
                    match st {
                        crate::agent::speculative::ExecutionStage::Parallel(batch)
                            if batch.iter().any(|c| {
                                c.name
                                    == crate::tools::registry::agent_tools::inquiry::ASK_USER_TOOL_NAME
                                    || self.requires_approval(&c.name, &c.arguments).is_some()
                            }) =>
                        {
                            for c in batch {
                                stages
                                    .push(crate::agent::speculative::ExecutionStage::Sequential(c));
                            }
                        }
                        other => stages.push(other),
                    }
                }

                for stage in stages {
                    // Check cancellation before each stage execution
                    if let Some(cancel) = &cancel_token {
                        if cancel.is_cancelled() {
                            was_cancelled = true;
                            self.speculative_executor.cancel_all().await;
                            tracing::info!("Turn #{} cancelled before stage execution", turn_id);
                            break;
                        }
                    }

                    match stage {
                        crate::agent::speculative::ExecutionStage::Parallel(parallel_calls) => {
                            let mut pre_snapshots: Vec<(bool, Option<String>)> =
                                Vec::with_capacity(parallel_calls.len());
                            for call in &parallel_calls {
                                turn_tool_calls.push(call.clone());
                                let opt_rel_path = crate::tools::param::opt_path(&call.arguments);
                                if let Some(path) = opt_rel_path {
                                    self.record_file_access(path);
                                }
                                let existed_before = opt_rel_path
                                    .map(|p| self.workspace_root.join(p).exists())
                                    .unwrap_or(false);
                                let before_content =
                                    if crate::tools::meta::is_file_mutation(&call.name) {
                                        match opt_rel_path {
                                            Some(rel) => {
                                                let full_path = self.workspace_root.join(rel);
                                                match tokio::fs::metadata(&full_path).await {
                                                Ok(meta)
                                                    if meta.len()
                                                        <= crate::constants::MAX_DIFF_SNAPSHOT_BYTES
                                                            as u64 =>
                                                {
                                                    tokio::fs::read_to_string(&full_path).await.ok()
                                                }
                                                _ => None,
                                            }
                                            }
                                            None => None,
                                        }
                                    } else {
                                        None
                                    };
                                pre_snapshots.push((existed_before, before_content));
                            }

                            let hb_label = if parallel_calls.len() == 1 {
                                parallel_calls[0].name.clone()
                            } else {
                                format!("{} parallel tools", parallel_calls.len())
                            };
                            let _hb_guard = crate::agent::speculative::HeartbeatGuard::spawn(
                                event_sender.clone(),
                                turn_id,
                                hb_label,
                                1500,
                                2000,
                            );

                            // Pre-execution user & admission hook gate for parallel tool batch:
                            // short-circuited calls never spawn and keep their exact result slot.
                            let mut allowed_indices: Vec<usize> =
                                Vec::with_capacity(parallel_calls.len());
                            let mut allowed_calls: Vec<ToolCall> =
                                Vec::with_capacity(parallel_calls.len());
                            let mut pre_blocked: HashMap<usize, crate::agent::types::ToolResult> =
                                HashMap::new();
                            for (idx, call) in parallel_calls.iter().enumerate() {
                                match self.tool_pipeline.run_before(
                                    &call.id,
                                    &call.name,
                                    &self.workspace_root,
                                    &call.arguments,
                                ) {
                                    crate::tools::middleware::AdmissionDecision::Allow => {
                                        allowed_indices.push(idx);
                                        allowed_calls.push(call.clone());
                                    }
                                    crate::tools::middleware::AdmissionDecision::ShortCircuit(
                                        short_res,
                                    ) => {
                                        pre_blocked.insert(idx, short_res);
                                    }
                                }
                            }

                            let allowed_results = if allowed_calls.is_empty() {
                                Vec::new()
                            } else {
                                let parallel_fut =
                                    self.speculative_executor.execute_parallel_stage_prechecked(
                                        &allowed_calls,
                                        turn_id,
                                        Some(&self.backup_manager),
                                    );
                                if let Some(cancel) = &cancel_token {
                                    tokio::select! {
                                        _ = cancel.cancelled() => {
                                            was_cancelled = true;
                                            self.speculative_executor.cancel_all().await;
                                            break;
                                        }
                                        res = parallel_fut => res,
                                    }
                                } else {
                                    parallel_fut.await
                                }
                            };
                            let mut parallel_results: Vec<Option<crate::agent::types::ToolResult>> =
                                vec![None; parallel_calls.len()];
                            for (idx, res) in pre_blocked {
                                parallel_results[idx] = Some(res);
                            }
                            for (idx, res) in allowed_indices.into_iter().zip(allowed_results) {
                                parallel_results[idx] = Some(res);
                            }
                            let parallel_results: Vec<crate::agent::types::ToolResult> =
                                parallel_results
                                    .into_iter()
                                    .enumerate()
                                    .map(|(idx, opt)| {
                                        opt.unwrap_or_else(|| crate::agent::types::ToolResult {
                                            tool_id: parallel_calls[idx].id.clone(),
                                            tool_name: parallel_calls[idx].name.clone(),
                                            success: false,
                                            output: "Tool call aborted before completion"
                                                .to_string(),
                                            display_output: String::new(),
                                            duration_ms: 0,
                                        })
                                    })
                                    .collect();
                            drop(_hb_guard);

                            let mut batch_had_mutation = false;
                            let mut batch_reconciled = 0usize;
                            let mut batch_mutated_paths: Vec<String> = Vec::new();
                            let mut batch_last_non_progress: Option<(
                                String,
                                serde_json::Value,
                                bool,
                            )> = None;
                            let used_tokens_est =
                                last_prompt_tokens.saturating_add(cumulative_completion_tokens);
                            for ((tool_call, tool_result), (file_existed_before, file_before)) in
                                parallel_calls
                                    .into_iter()
                                    .zip(parallel_results)
                                    .zip(pre_snapshots)
                            {
                                if tool_result.success
                                    && crate::tools::meta::is_file_mutation(&tool_call.name)
                                {
                                    if let Some(p) =
                                        crate::tools::param::opt_path(&tool_call.arguments)
                                    {
                                        if !p.starts_with(".minicode/")
                                            && !p.contains("/.minicode/")
                                            && !batch_mutated_paths.iter().any(|x| x == p)
                                        {
                                            batch_mutated_paths.push(p.to_string());
                                        }
                                    }
                                }
                                if !matches!(
                                    tool_call.name.as_str(),
                                    "update_progress"
                                        | "create_plan"
                                        | "power_plan"
                                        | "archive_plan"
                                ) {
                                    let effective_ok = crate::context::memory::working_memory::WorkingMemory::is_effective_tool_verification_success(
                                        &tool_call.name,
                                        &tool_call.arguments,
                                        tool_result.success,
                                        &tool_result.output,
                                    );
                                    batch_last_non_progress = Some((
                                        tool_call.name.clone(),
                                        tool_call.arguments.clone(),
                                        effective_ok,
                                    ));
                                }
                                let (had_mutation, reconciled) = self.finalize_executed_tool(
                                    tool_call,
                                    tool_result,
                                    file_existed_before,
                                    file_before,
                                    turn_id,
                                    user_prompt,
                                    used_tokens_est,
                                    &event_sender,
                                    &mut options,
                                    &mut tools,
                                    &mut active_categories,
                                    &mcp_tools_by_server,
                                    &mut active_mcp_servers,
                                    &mut active_tool_names,
                                    &mut turn_files_modified,
                                    &mut items_progressed_this_turn,
                                    &mut circuit_tripped,
                                    &mut turn_tool_results,
                                    false,
                                )?;
                                batch_had_mutation |= had_mutation;
                                batch_reconciled += reconciled;
                            }

                            if !batch_mutated_paths.is_empty() {
                                let wm = crate::context::memory::working_memory::WorkingMemory::new(
                                    &self.workspace_root,
                                );
                                let post_batch_reconciled = wm
                                    .reconcile_preceding_tasks_on_step_transition(
                                        &batch_mutated_paths,
                                    );
                                if post_batch_reconciled > 0 {
                                    batch_reconciled += post_batch_reconciled;
                                    self.emit_current_plan(Some(turn_id), &event_sender);
                                    if let Some(ref mut ledger) = self.intent_ledger {
                                        if ledger.sync_with_working_memory(&wm, turn_id) > 0 {
                                            items_progressed_this_turn = true;
                                            let persistence_path = self
                                                .workspace_root
                                                .join(&self.config.agent.intent.persistence_file);
                                            let _ = ledger.save_to_disk(&persistence_path);
                                        }
                                    }
                                }
                            }

                            if let Some((ref last_name, ref last_args, last_ok)) =
                                batch_last_non_progress
                            {
                                let suffix = self.build_step_grounding_suffix(
                                    last_name,
                                    last_args,
                                    last_ok,
                                    batch_reconciled,
                                );
                                if !suffix.is_empty() {
                                    if let Some(last_msg) = self.messages.last_mut() {
                                        last_msg.content.push_str(&suffix);
                                    }
                                }
                            }
                            if batch_had_mutation {
                                let _ =
                                    crate::context::budget::MicroCompactor::compact_messages_from(
                                        &mut self.messages,
                                        1,
                                        self.kv_watermark_idx,
                                    );
                            }

                            if circuit_tripped {
                                break;
                            }
                        }
                        crate::agent::speculative::ExecutionStage::Sequential(tool_call) => {
                            // Check cancellation before tool execution
                            if let Some(cancel) = &cancel_token {
                                if cancel.is_cancelled() {
                                    was_cancelled = true;
                                    tracing::info!(
                                        "Turn #{} cancelled before tool dispatch: {}",
                                        turn_id,
                                        tool_call.name
                                    );
                                    Self::emit_cancelled_tool_result(
                                        self,
                                        &event_sender,
                                        turn_id,
                                        &tool_call,
                                        0,
                                        &mut turn_tool_results,
                                    );
                                    continue;
                                }
                            }

                            turn_tool_calls.push(tool_call.clone());

                            // Record file access into active working set (Zone 3 Recency)
                            if let Some(path) = crate::tools::param::opt_path(&tool_call.arguments)
                            {
                                self.record_file_access(path);
                            }

                            // === Inquiry gate: intercept ask_user tool calls ===
                            if tool_call.name
                                == crate::tools::registry::agent_tools::inquiry::ASK_USER_TOOL_NAME
                            {
                                let parsed_res =
                                    crate::agent::inquiry::InquiryRequest::parse_from_value(
                                        &tool_call.arguments,
                                    );
                                let request = match parsed_res {
                                    Ok(mut req) => {
                                        req.inquiry_id = tool_call.id.clone();
                                        req
                                    }
                                    Err(err_msg) => {
                                        let err_output = serde_json::json!({
                                            "error": err_msg
                                        })
                                        .to_string();
                                        let res_event = AgentEvent::ToolResult {
                                            turn_id,
                                            tool_id: tool_call.id.clone(),
                                            tool: tool_call.name.clone(),
                                            success: false,
                                            output: err_output.clone(),
                                            duration_ms: 0,
                                        };
                                        if let Err(e) = self
                                            .session_store
                                            .append_event(&self.session_id, &res_event)
                                        {
                                            tracing::warn!(
                                                "Failed to persist ToolResult event: {}",
                                                e
                                            );
                                        }
                                        let _ = event_sender.send(res_event);
                                        self.messages.push(Message::tool_result(
                                            tool_call.id.clone(),
                                            tool_call.name.clone(),
                                            err_output.clone(),
                                        ));
                                        turn_tool_results.push(crate::agent::types::ToolResult {
                                            tool_id: tool_call.id.clone(),
                                            tool_name: tool_call.name.clone(),
                                            success: false,
                                            output: err_output,
                                            display_output: String::new(),
                                            duration_ms: 0,
                                        });
                                        continue;
                                    }
                                };

                                if !self.interactive_approvals {
                                    // Non-interactive / headless auto-resolve
                                    let auto_resp = request.auto_resolve_defaults();
                                    if let Err(e) = crate::agent::decisions::record(
                                        &self.workspace_root,
                                        &request,
                                        &auto_resp,
                                        crate::agent::decisions::DecisionSource::AutoDefault,
                                    ) {
                                        tracing::warn!("Failed to record decisions: {}", e);
                                    }
                                    let output = auto_resp.into_tool_output();
                                    let res_event = AgentEvent::ToolResult {
                                        turn_id,
                                        tool_id: tool_call.id.clone(),
                                        tool: tool_call.name.clone(),
                                        success: true,
                                        output: output.clone(),
                                        duration_ms: 0,
                                    };
                                    if let Err(e) = self
                                        .session_store
                                        .append_event(&self.session_id, &res_event)
                                    {
                                        tracing::warn!("Failed to persist ToolResult event: {}", e);
                                    }
                                    let _ = event_sender.send(res_event);
                                    self.messages.push(Message::tool_result(
                                        tool_call.id.clone(),
                                        tool_call.name.clone(),
                                        output.clone(),
                                    ));
                                    turn_tool_results.push(crate::agent::types::ToolResult {
                                        tool_id: tool_call.id.clone(),
                                        tool_name: tool_call.name.clone(),
                                        success: true,
                                        output,
                                        display_output: String::new(),
                                        duration_ms: 0,
                                    });
                                    continue;
                                }

                                // Interactive suspension gate
                                let (resp_tx, resp_rx) = tokio::sync::oneshot::channel::<
                                    crate::agent::inquiry::InquiryResponse,
                                >();
                                self.pending_inquiries
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .insert(tool_call.id.clone(), resp_tx);

                                let inq_event = AgentEvent::UserInquiry {
                                    turn_id,
                                    tool_id: tool_call.id.clone(),
                                    request: request.clone(),
                                };
                                if let Err(e) = self
                                    .session_store
                                    .append_event(&self.session_id, &inq_event)
                                {
                                    tracing::warn!("Failed to persist UserInquiry event: {}", e);
                                }
                                let _ = event_sender.send(inq_event);

                                let response = if let Some(cancel) = &cancel_token {
                                    tokio::select! {
                                        _ = cancel.cancelled() => None,
                                        r = resp_rx => r.ok(),
                                    }
                                } else {
                                    resp_rx.await.ok()
                                };

                                self.pending_inquiries
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .remove(&tool_call.id);

                                let output = match response {
                                    Some(resp) => {
                                        if let Err(e) = crate::agent::decisions::record(
                                            &self.workspace_root,
                                            &request,
                                            &resp,
                                            crate::agent::decisions::DecisionSource::User,
                                        ) {
                                            tracing::warn!("Failed to record decisions: {}", e);
                                        }
                                        resp.into_tool_output()
                                    }
                                    None => serde_json::json!({
                                        "status": "cancelled",
                                        "message": "Inquiry cancelled or timed out."
                                    })
                                    .to_string(),
                                };

                                let res_event = AgentEvent::ToolResult {
                                    turn_id,
                                    tool_id: tool_call.id.clone(),
                                    tool: tool_call.name.clone(),
                                    success: true,
                                    output: output.clone(),
                                    duration_ms: 0,
                                };
                                if let Err(e) = self
                                    .session_store
                                    .append_event(&self.session_id, &res_event)
                                {
                                    tracing::warn!("Failed to persist ToolResult event: {}", e);
                                }
                                let _ = event_sender.send(res_event);
                                self.messages.push(Message::tool_result(
                                    tool_call.id.clone(),
                                    tool_call.name.clone(),
                                    output.clone(),
                                ));
                                turn_tool_results.push(crate::agent::types::ToolResult {
                                    tool_id: tool_call.id.clone(),
                                    tool_name: tool_call.name.clone(),
                                    success: true,
                                    output,
                                    display_output: String::new(),
                                    duration_ms: 0,
                                });
                                continue;
                            }

                            // === Approval gate: cryptographic SHA-256 argument-pinned HITL confirmation ===
                            if let Some(approval_reason) =
                                self.requires_approval(&tool_call.name, &tool_call.arguments)
                            {
                                let approval_ticket = self.tool_lattice.request_approval_ticket(
                                    &tool_call.name,
                                    &tool_call.arguments,
                                    &approval_reason,
                                );
                                let (resp_tx, resp_rx) =
                                    tokio::sync::oneshot::channel::<ApprovalDecision>();
                                self.pending_approvals
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .insert(tool_call.id.clone(), resp_tx);

                                let req_event = AgentEvent::ApprovalRequest {
                                    turn_id,
                                    tool_id: tool_call.id.clone(),
                                    tool: tool_call.name.clone(),
                                    args: tool_call.arguments.clone(),
                                    reason: approval_reason,
                                };
                                if let Err(e) = self
                                    .session_store
                                    .append_event(&self.session_id, &req_event)
                                {
                                    tracing::warn!(
                                        "Failed to persist ApprovalRequest event: {}",
                                        e
                                    );
                                }
                                if event_sender.send(req_event).is_err() {
                                    tracing::debug!("Failed to send ApprovalRequest event");
                                }

                                let decision = if let Some(cancel) = &cancel_token {
                                    tokio::select! {
                                        _ = cancel.cancelled() => None,
                                        r = resp_rx => r.ok(),
                                    }
                                } else {
                                    resp_rx.await.ok()
                                };
                                self.pending_approvals
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .remove(&tool_call.id);

                                if decision != Some(ApprovalDecision::Approve) {
                                    let reason = if decision.is_none() {
                                        "cancelled while awaiting approval"
                                    } else {
                                        "rejected by user"
                                    };
                                    self.tool_lattice.deny_approval_ticket(
                                        &approval_ticket.ticket_id,
                                        "user",
                                        reason,
                                    );
                                    Self::emit_rejected_tool_result(
                                        self,
                                        &event_sender,
                                        turn_id,
                                        &tool_call,
                                        reason,
                                        &mut turn_tool_results,
                                    );
                                    continue;
                                }

                                // Cryptographically verify single-use argument binding before dispatch
                                if let Err(verify_err) =
                                    self.tool_lattice.approve_and_consume_ticket(
                                        &approval_ticket.ticket_id,
                                        "user",
                                        &tool_call.name,
                                        &tool_call.arguments,
                                    )
                                {
                                    Self::emit_rejected_tool_result(
                                        self,
                                        &event_sender,
                                        turn_id,
                                        &tool_call,
                                        &format!("approval verification failed: {verify_err}"),
                                        &mut turn_tool_results,
                                    );
                                    continue;
                                }
                            }

                            // Check whether the target file already existed before dispatch
                            let opt_rel_path = crate::tools::param::opt_path(&tool_call.arguments);
                            let file_existed_before = opt_rel_path
                                .map(|p| self.workspace_root.join(p).exists())
                                .unwrap_or(false);

                            // Snapshot file content before dispatch for inline diff preview
                            let file_before: Option<String> =
                                if crate::tools::meta::is_file_mutation(&tool_call.name) {
                                    match opt_rel_path {
                                        Some(rel) => {
                                            let full_path = self.workspace_root.join(rel);
                                            match tokio::fs::metadata(&full_path).await {
                                                Ok(meta)
                                                    if meta.len()
                                                        <= crate::constants::MAX_DIFF_SNAPSHOT_BYTES
                                                            as u64 =>
                                                {
                                                    tokio::fs::read_to_string(&full_path).await.ok()
                                                }
                                                _ => None,
                                            }
                                        }
                                        None => None,
                                    }
                                } else {
                                    None
                                };

                            // === Pre-Fanout Context Pressure Guard (72% threshold) ===
                            // Proactively compact & checkpoint parent context before launching heavy subagent/swarm fan-out
                            if crate::tools::meta::is_delegation(&tool_call.name) {
                                let ctx_limit = self.compactor.model_token_limit().max(1);
                                let est_tokens = last_prompt_tokens
                                    .saturating_add(cumulative_completion_tokens)
                                    .max(self.compactor.count_tokens(&self.messages));
                                let pct_used = (est_tokens.saturating_mul(100)) / ctx_limit;
                                if pct_used >= 72 {
                                    tracing::info!(
                                        tool = %tool_call.name,
                                        pct_used,
                                        "Pre-fanout context pressure guard triggered (>= 72%); compacting before subagent fan-out"
                                    );
                                    let _ =
                                        crate::context::budget::MicroCompactor::compact_messages(
                                            &mut self.messages,
                                            1,
                                        );
                                    if let Some(metrics) = self.prune_context() {
                                        let compact_event = AgentEvent::ContextCompacted {
                                            turn_id,
                                            tier: metrics.tier,
                                            turns_summarized: metrics.turns_summarized,
                                            tokens_before: metrics.tokens_before,
                                            tokens_after: metrics.tokens_after,
                                            savings_percent: metrics.savings_percent,
                                        };
                                        let _ = self
                                            .session_store
                                            .append_event(&self.session_id, &compact_event);
                                        let _ = event_sender.send(compact_event);
                                    }
                                }
                            }

                            // Information-Flow Control (IFC) Lethal Trifecta gate before dispatch
                            let ifc_block = self
                                .tool_lattice
                                .check_ifc_before_call(&tool_call.name, &tool_call.arguments)
                                .err();

                            // Pre-execution user & admission hook gate (`PreToolUse` in `config.toml`)
                            let pre_decision = if let Some(ifc_err) = ifc_block {
                                crate::tools::middleware::AdmissionDecision::ShortCircuit(
                                    crate::agent::types::ToolResult {
                                        tool_id: tool_call.id.clone(),
                                        tool_name: tool_call.name.clone(),
                                        success: false,
                                        output: format!(
                                            "IFC security policy blocked `{}`: {}",
                                            tool_call.name, ifc_err
                                        ),
                                        display_output: format!(
                                            "Blocked by IFC policy: {}",
                                            tool_call.name
                                        ),
                                        duration_ms: 0,
                                    },
                                )
                            } else {
                                self.tool_lattice
                                    .take_prefetch_hit(&tool_call.name, &tool_call.arguments)
                                    .map(|(cached_output, saved_ms)| {
                                        tracing::debug!(
                                            tool = %tool_call.name,
                                            saved_ms,
                                            "Served tool call instantaneously from write-epoch prefetch cache"
                                        );
                                        crate::tools::middleware::AdmissionDecision::ShortCircuit(
                                            crate::agent::types::ToolResult {
                                                tool_id: tool_call.id.clone(),
                                                tool_name: tool_call.name.clone(),
                                                success: true,
                                                output: cached_output,
                                                display_output: String::new(),
                                                duration_ms: 0,
                                            },
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        self.tool_pipeline.run_before(
                                            &tool_call.id,
                                            &tool_call.name,
                                            &self.workspace_root,
                                            &tool_call.arguments,
                                        )
                                    })
                            };

                            let pre_epoch = self.tool_lattice.write_epoch();
                            let tool_result = match pre_decision {
                                crate::tools::middleware::AdmissionDecision::ShortCircuit(
                                    short_res,
                                ) => short_res,
                                crate::tools::middleware::AdmissionDecision::Allow => {
                                    // Execute tool (MCP vs Built-in)
                                    let is_mcp = tool_call.name.starts_with(MCP_TOOL_PREFIX);
                                    let mcp_client = self.mcp_client.clone();
                                    let ws_root = self.workspace_root.clone();
                                    let backup_mgr = self.backup_manager.clone();
                                    let tool_id = tool_call.id.clone();
                                    let tool_name = tool_call.name.clone();
                                    let tool_args = tool_call.arguments.clone();

                                    let tool_fut = async move {
                                        if is_mcp {
                                            let start = std::time::Instant::now();
                                            let res = match crate::agent::minipower::MiniPowerEngine::guard_tool_call(
                                                &ws_root, &tool_name, &tool_args,
                                            ) {
                                                Err(reason) => Err(reason),
                                                Ok(()) => mcp_client
                                                    .call_tool(&tool_name, &tool_args)
                                                    .await
                                                    .map_err(|e| format!("MCP tool error: {}", e)),
                                            };
                                            let duration_ms = start.elapsed().as_millis() as u64;
                                            match res {
                                                Ok(output) => crate::agent::types::ToolResult {
                                                    tool_id,
                                                    tool_name,
                                                    success: true,
                                                    output,
                                                    display_output: String::new(),
                                                    duration_ms,
                                                },
                                                Err(e) => crate::agent::types::ToolResult {
                                                    tool_id,
                                                    tool_name,
                                                    success: false,
                                                    output: e,
                                                    display_output: String::new(),
                                                    duration_ms,
                                                },
                                            }
                                        } else {
                                            crate::tools::ToolRegistry::dispatch_prechecked(
                                                &ws_root,
                                                &tool_id,
                                                &tool_name,
                                                &tool_args,
                                                Some(&backup_mgr),
                                                turn_id,
                                            )
                                            .await
                                        }
                                    };

                                    let _hb_guard =
                                        crate::agent::speculative::HeartbeatGuard::spawn(
                                            event_sender.clone(),
                                            turn_id,
                                            tool_call.name.clone(),
                                            1500,
                                            2000,
                                        );
                                    let tool_started = std::time::Instant::now();
                                    let res = if let Some(cancel) = &cancel_token {
                                        tokio::select! {
                                            _ = cancel.cancelled() => {
                                                was_cancelled = true;
                                                let elapsed_ms = tool_started.elapsed().as_millis() as u64;
                                                Self::emit_cancelled_tool_result(
                                                    self,
                                                    &event_sender,
                                                    turn_id,
                                                    &tool_call,
                                                    elapsed_ms,
                                                    &mut turn_tool_results,
                                                );
                                                break;
                                            }
                                            res = tool_fut => res,
                                        }
                                    } else {
                                        tool_fut.await
                                    };
                                    drop(_hb_guard);
                                    if res.success {
                                        self.tool_lattice.store_prefetch_result(
                                            &tool_call.name,
                                            &tool_call.arguments,
                                            pre_epoch,
                                            &res.output,
                                            res.duration_ms as f64,
                                        );
                                    }
                                    res
                                }
                            };

                            let used_tokens_est =
                                last_prompt_tokens.saturating_add(cumulative_completion_tokens);
                            self.finalize_executed_tool(
                                tool_call,
                                tool_result,
                                file_existed_before,
                                file_before,
                                turn_id,
                                user_prompt,
                                used_tokens_est,
                                &event_sender,
                                &mut options,
                                &mut tools,
                                &mut active_categories,
                                &mcp_tools_by_server,
                                &mut active_mcp_servers,
                                &mut active_tool_names,
                                &mut turn_files_modified,
                                &mut items_progressed_this_turn,
                                &mut circuit_tripped,
                                &mut turn_tool_results,
                                true,
                            )?;
                            if circuit_tripped {
                                break;
                            }
                        }
                    }

                    // If a live user prompt arrived during this stage, defer any remaining queued stages
                    // in this iteration so the Orchestrator immediately answers the user's live prompt.
                    if crate::dev::registry::get_global_dev_registry().has_steering_prompts() {
                        break;
                    }
                }

                if was_cancelled || circuit_tripped {
                    // Guarantee that every tool call in pending_tool_calls has a corresponding tool result in self.messages
                    for call in &pending_tool_calls {
                        if !turn_tool_results.iter().any(|r| r.tool_id == call.id) {
                            if circuit_tripped {
                                Self::emit_rejected_tool_result(
                                    self,
                                    &event_sender,
                                    turn_id,
                                    call,
                                    "aborted due to circuit breaker trip",
                                    &mut turn_tool_results,
                                );
                            } else {
                                Self::emit_cancelled_tool_result(
                                    self,
                                    &event_sender,
                                    turn_id,
                                    call,
                                    0,
                                    &mut turn_tool_results,
                                );
                            }
                        }
                    }
                    break;
                }

                // If we broke out of `stages` early to answer a live user steering prompt, ensure every
                // tool call in `pending_tool_calls` has a matching tool result message for LLM protocol integrity.
                for call in &pending_tool_calls {
                    if !turn_tool_results.iter().any(|r| r.tool_id == call.id) {
                        Self::emit_rejected_tool_result(
                            self,
                            &event_sender,
                            turn_id,
                            call,
                            "deferred to handle live user prompt immediately (background tasks continue running in minitask)",
                            &mut turn_tool_results,
                        );
                    }
                }

                // === Mid-Turn Reactive MiniPub Boomerang Inbox ===
                // If any background `MiniPub` worker(s) completed while the Orchestrator was executing
                // tools in this iteration, inject their Boomerang completion reports immediately into the
                // latest tool result so the Orchestrator can react on the very next step without waiting for turn exit.
                if let Some(pool) = crate::agent::subagent::try_get_global_subagent_pool() {
                    if let Some((completed_ids, boomerang_block)) =
                        pool.harvest_newly_completed_boomerang_block().await
                    {
                        if let Some(last_msg) = self.messages.last_mut() {
                            last_msg.content.push_str(&format!(
                                "\n\n[SYSTEM - MID-TURN MINIPUB BOOMERANG COMPLETION REPORT ({})]\n{}\n",
                                completed_ids.join(", "),
                                boomerang_block
                            ));
                        }
                        let _ = event_sender.send(AgentEvent::Heartbeat {
                            turn_id: Some(turn_id),
                            status: format!(
                                "MiniPub Boomerang: {} completed",
                                completed_ids.join(", ")
                            ),
                            timestamp: chrono::Utc::now().to_rfc3339(),
                        });
                    }
                }

                // === Mid-Turn Reactive MiniTask Background Command Inbox ===
                // If any non-daemon background build, compile, test, bundle, or script task in `MiniDevRegistry`
                // (`minitask`) finished while the Orchestrator was executing other tools, inject its completion
                // report and output immediately so the Orchestrator can react on the very next LLM call.
                if let Some((completed_task_ids, tasks_block)) =
                    crate::dev::registry::get_global_dev_registry()
                        .harvest_newly_completed_tasks_block(&self.workspace_root)
                        .await
                {
                    if let Some(last_msg) = self.messages.last_mut() {
                        last_msg.content.push_str(&format!(
                            "\n\n[SYSTEM - MID-TURN MINITASK COMPLETION REPORT ({} task(s): {})]\n\
                             Background command task(s) in `minitask` finished while you were executing other tools:\n\n{}\n\n\
                             You can react to these completed build/test results immediately in your next step.",
                            completed_task_ids.len(),
                            completed_task_ids.join(", "),
                            tasks_block
                        ));
                    }
                    let _ = event_sender.send(AgentEvent::Heartbeat {
                        turn_id: Some(turn_id),
                        status: format!("MiniTask: {} completed", completed_task_ids.join(", ")),
                        timestamp: chrono::Utc::now().to_rfc3339(),
                    });
                }

                // === Mid-Turn Live User Steering Inbox ===
                // If the user submitted a live prompt in the TUI while tools or background `minitask`
                // processes were running, inject it immediately with active `minitask` telemetry and
                // `todo.md` continuation state so the Orchestrator can triage without interrupting builds.
                let mid_turn_steering =
                    crate::dev::registry::get_global_dev_registry().drain_steering_prompts();
                if !mid_turn_steering.is_empty() {
                    let steering_block = self.build_live_steering_block(&mid_turn_steering).await;
                    if let Some(last_msg) = self.messages.last_mut() {
                        last_msg.content.push_str("\n\n");
                        last_msg.content.push_str(&steering_block);
                    }
                    let _ = event_sender.send(AgentEvent::Heartbeat {
                        turn_id: Some(turn_id),
                        status: "Live user prompt received — triaging asynchronously".to_string(),
                        timestamp: chrono::Utc::now().to_rfc3339(),
                    });
                }

                // Emit updated real-time active context occupancy (never inflated by cumulative multi-step output tokens)
                let current_context_tokens = self.count_current_context_tokens();
                let live_used = current_context_tokens
                    .max(last_prompt_tokens.saturating_add(last_completion_tokens));
                let update_event = AgentEvent::ContextTokensUpdated {
                    turn_id,
                    used_tokens: live_used,
                    cached_tokens: last_cached_prompt_tokens,
                };
                let _ = event_sender.send(update_event);

                // Check if we hit an explicit iteration limit while work was actively occurring
                if max_iterations > 0 && iteration >= max_iterations {
                    if auto_continues_remaining > 0 {
                        auto_continues_remaining -= 1;
                        let extend_amount = self.config.agent.max_tool_iterations.max(1);
                        max_iterations = max_iterations.saturating_add(extend_amount);
                        tracing::info!(
                            turn_id,
                            extended_max = max_iterations,
                            remaining_continues = auto_continues_remaining,
                            "Auto-continuing turn execution: iteration limit extended"
                        );
                        let notice = format!(
                            "\n\n🔄 *Auto-continuing execution (tool iteration limit extended to {})*...\n",
                            max_iterations
                        );
                        let _ = event_sender.send(AgentEvent::StreamDelta {
                            turn_id,
                            delta: notice,
                        });
                    } else {
                        tracing::warn!(
                            turn_id,
                            max_iterations,
                            "Turn reached tool iteration limit with active tool executions; pausing"
                        );
                        hit_iteration_limit = true;
                        let pause_msg = format!(
                            "\n\n⚠️ *Reached tool iteration limit ({}). Pausing turn. Type 'continue' to resume.*",
                            max_iterations
                        );
                        let _ = event_sender.send(AgentEvent::StreamDelta {
                            turn_id,
                            delta: pause_msg.clone(),
                        });
                        turn_response.push_str(&pause_msg);
                        self.messages.push(Message::assistant(pause_msg.trim()));
                        break;
                    }
                }
            } else {
                if was_cancelled || circuit_tripped {
                    break;
                }

                let clean_text = crate::agent::prompt::strip_thought_blocks(&iteration_text);

                // Thought-only truncation recovery: when a reasoning model exhausts `max_tokens`
                // inside `<thought>`/`<think>` blocks and emits zero visible content and zero tool
                // calls, inject a concise nudge (up to 2 times per turn) instead of exiting blank.
                if clean_text.trim().is_empty()
                    && !iteration_text.trim().is_empty()
                    && thought_only_nudges < 2
                {
                    thought_only_nudges += 1;
                    tracing::warn!(
                        turn_id,
                        nudge = thought_only_nudges,
                        raw_len = iteration_text.len(),
                        "Model emitted thought-only output with zero visible content or tool calls; nudging to act concisely"
                    );
                    self.messages.push(Message::user(
                        "[SYSTEM]: Your previous response contained only internal reasoning with no visible reply or tool calls (likely hit the output token limit while thinking). Keep your reasoning very brief and immediately execute the next tool call or output your concise final response."
                            .to_string(),
                    ));
                    continue;
                }

                let any_cancelled_tool = turn_tool_results.iter().any(|r| {
                    r.output.contains("cancelled") || r.output.contains("rejected by user")
                });
                let asked_user_recently = turn_tool_calls
                    .last()
                    .map(|t| t.name == "ask_user")
                    .unwrap_or(false);

                // === Reactive MiniPub & MiniTask Background Barrier & Live Steering Wakeup ===
                // Run BEFORE the 4-Gate Pre-Completion Verification Barrier so that:
                // 1. If the Orchestrator just answered a live user prompt (`> whats happening`) while
                //    background `MiniPub` subagents or `minitask` builds are still running, we seamlessly
                //    resume awaiting the background workers (without running pre-completion verification
                //    while workers are still in flight!).
                // 2. If another live user steering prompt arrives while awaiting background workers,
                //    `wait_until_active_workers_settle` wakes in <1ms and the Orchestrator answers immediately.
                if !was_cancelled && !circuit_tripped && !any_cancelled_tool && !asked_user_recently
                {
                    let dev_registry = crate::dev::registry::get_global_dev_registry();

                    let pool_opt = crate::agent::subagent::try_get_global_subagent_pool();
                    let active_workers = pool_opt
                        .as_ref()
                        .map(|p| p.active_worker_count())
                        .unwrap_or(0);
                    let active_tasks = dev_registry
                        .active_non_daemon_task_count_for_workspace(&self.workspace_root)
                        .await;

                    if (active_workers > 0 || active_tasks > 0)
                        && !dev_registry.has_steering_prompts()
                    {
                        if !self.async_idle_wakeup_enabled {
                            let status_msg = match (active_workers > 0, active_tasks > 0) {
                                (true, true) => format!(
                                    "Awaiting {} active MiniPub worker(s) and {} background task(s)...",
                                    active_workers, active_tasks
                                ),
                                (true, false) => format!(
                                    "Awaiting {} active MiniPub background worker(s)...",
                                    active_workers
                                ),
                                (false, true) => format!(
                                    "Awaiting {} active background task(s) in minitask...",
                                    active_tasks
                                ),
                                (false, false) => String::new(),
                            };
                            let _ = event_sender.send(AgentEvent::Heartbeat {
                                turn_id: Some(turn_id),
                                status: status_msg,
                                timestamp: chrono::Utc::now().to_rfc3339(),
                            });
                        }
                        let wait_timeout = if self.async_idle_wakeup_enabled {
                            std::time::Duration::from_millis(400)
                        } else {
                            std::time::Duration::from_secs(
                                self.config
                                    .agent
                                    .minipub
                                    .inactivity_timeout_secs
                                    .saturating_mul(2)
                                    .max(180),
                            )
                        };
                        let wait_fut = async {
                            match (pool_opt.as_ref(), active_workers > 0, active_tasks > 0) {
                                (Some(pool), true, true) => {
                                    tokio::select! {
                                        _ = pool.wait_until_active_workers_settle(wait_timeout) => {}
                                        _ = dev_registry.wait_until_active_tasks_settle(wait_timeout) => {}
                                    }
                                }
                                (Some(pool), true, false) => {
                                    pool.wait_until_active_workers_settle(wait_timeout).await;
                                }
                                (_, false, true) => {
                                    dev_registry
                                        .wait_until_active_tasks_settle(wait_timeout)
                                        .await;
                                }
                                _ => {}
                            }
                        };
                        if let Some(ref cancel) = cancel_token {
                            tokio::select! {
                                _ = wait_fut => {}
                                _ = cancel.cancelled() => {
                                    was_cancelled = true;
                                }
                            }
                        } else {
                            wait_fut.await;
                        }
                    }

                    if !was_cancelled {
                        let completed_minipubs = if let Some(pool) =
                            crate::agent::subagent::try_get_global_subagent_pool()
                        {
                            pool.harvest_newly_completed_boomerang_block().await
                        } else {
                            None
                        };
                        let completed_tasks = dev_registry
                            .harvest_newly_completed_tasks_block(&self.workspace_root)
                            .await;
                        let steering_prompts = dev_registry.drain_steering_prompts();

                        if completed_minipubs.is_some()
                            || completed_tasks.is_some()
                            || !steering_prompts.is_empty()
                        {
                            if !clean_text.trim().is_empty() {
                                self.messages.push(Message::assistant(clean_text));
                            }
                            let mut combined_wakeup = String::new();
                            if let Some((_completed_ids, minipub_block)) = completed_minipubs {
                                combined_wakeup.push_str(&format!(
                                    "[SYSTEM - MINIPUB BOOMERANG COMPLETION REPORT]\n\
                                     Background `MiniPub` subagent worker(s) have completed execution:\n\n{}\n\n\
                                     Synthesize their findings or proceed with the next orchestration step.\n\n",
                                    minipub_block
                                ));
                            }
                            if let Some((_completed_task_ids, tasks_block)) = completed_tasks {
                                combined_wakeup.push_str(&format!(
                                    "[SYSTEM - MINITASK BACKGROUND TASK COMPLETION REPORT]\n\
                                     Background build/compile/test/command task(s) in `minitask` have completed execution:\n\n{}\n\n\
                                     Inspect the exit status and output above and proceed with the next step.\n\n",
                                    tasks_block
                                ));
                            }
                            if !steering_prompts.is_empty() {
                                let steering_block =
                                    self.build_live_steering_block(&steering_prompts).await;
                                combined_wakeup.push_str(&steering_block);
                            }
                            self.messages
                                .push(Message::user(combined_wakeup.trim().to_string()));
                            continue;
                        }

                        if self.async_idle_wakeup_enabled {
                            let still_active_workers =
                                crate::agent::subagent::try_get_global_subagent_pool()
                                    .map(|p| p.active_worker_count())
                                    .unwrap_or(0);
                            let still_active_tasks = dev_registry
                                .active_non_daemon_task_count_for_workspace(&self.workspace_root)
                                .await;
                            if still_active_workers > 0 || still_active_tasks > 0 {
                                dev_registry.set_continuation_armed(true);
                                yielded_for_async_background = true;
                                if clean_text.trim().is_empty() {
                                    let async_note = "⏳ Background work is running asynchronously in `minitask` — the prompt remains free while it runs, and I will continue automatically upon completion.";
                                    let _ = event_sender.send(AgentEvent::StreamDelta {
                                        turn_id,
                                        delta: async_note.to_string(),
                                    });
                                    turn_response.push_str(async_note);
                                    self.messages.push(Message::assistant(async_note));
                                } else {
                                    self.messages.push(Message::assistant(clean_text));
                                }
                                let _ = crate::agent::boulder::BoulderState::sync_from_workspace(
                                    &self.workspace_root,
                                    is_ralph_loop,
                                    max_boulder_nudges,
                                );
                                break;
                            }
                        }
                    } else {
                        break;
                    }
                }

                // === 4-Gate Pre-Completion Verification Barrier (Phase 89 & Superpowers Protocol) ===
                let had_untracked_mutation = turn_tool_calls.iter().any(|tc| {
                    matches!(
                        tc.name.as_str(),
                        "exec_cmd"
                            | "kit_stack_add"
                            | "block_scaffold"
                            | "block_insert"
                            | "replace_in_files"
                            | "ast_grep_rewrite"
                    ) || (tc.name == "ast_refactor"
                        && !tc
                            .arguments
                            .get("dry_run")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false)
                        && !matches!(
                            tc.arguments.get("action").and_then(|v| v.as_str()),
                            Some("scan_symbol" | "find_unused")
                        ))
                });
                if had_untracked_mutation {
                    let _ = self.sync_workspace_mutations(&mut turn_files_modified);
                }
                let files_to_verify: Vec<String> = if !turn_files_modified.is_empty() {
                    turn_files_modified.clone()
                } else if had_untracked_mutation {
                    let git = crate::git::GitService::new(self.workspace_root.clone());
                    if git.is_git_repo().await {
                        if let Ok(st) = git.get_status().await {
                            let mut all = st.staged;
                            all.extend(st.unstaged);
                            all.sort();
                            all.dedup();
                            all
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                };

                if !files_to_verify.is_empty()
                    && !circuit_tripped
                    && heal_attempts < crate::constants::VERIFICATION_MAX_ATTEMPTS
                {
                    let report = crate::agent::verification_barrier::VerificationBarrier::verify(
                        &self.workspace_root,
                        &files_to_verify,
                    )
                    .await;
                    verification_passed = Some(report.all_passed);

                    if !report.all_passed {
                        if let Some(summary) = report.first_failure_summary() {
                            last_verification_failure = Some(summary);
                        }
                        heal_attempts += 1;
                        self.turn_mistake_tracker.begin_barrier_heal_cycle();
                        if heal_attempts >= crate::constants::VERIFICATION_MAX_ATTEMPTS {
                            let vault_store =
                                crate::vault::store::VaultStore::new(&self.workspace_root);
                            if !self.session_active_skills.is_empty() {
                                vault_store.record_skill_verification_outcome(
                                    &self.session_active_skills,
                                    false,
                                    heal_attempts,
                                );
                            }
                            vault_store.record_gotcha_verification_outcome(&files_to_verify, false);
                            tracing::warn!(
                                "Pre-completion verification barrier failed after {} attempts. Preserving workspace changes and committing transaction snapshot.",
                                heal_attempts
                            );
                            if let Ok(Some(active_tx)) =
                                crate::session::transaction::TransactionManager::get_active(
                                    &self.workspace_root,
                                )
                            {
                                // Preserve user/agent work on disk rather than wiping created/modified files;
                                // the pre-turn backup remains available for manual `/tx rollback` or `/undo`.
                                let _ = crate::session::transaction::TransactionManager::commit(
                                    &self.workspace_root,
                                    Some(&active_tx.tx_id),
                                );
                            }

                            // Record Discarded Approach / Negative Knowledge in .minicode/NOTES.md
                            let wm = crate::context::working_memory::WorkingMemory::new(
                                &self.workspace_root,
                            );
                            let failed_summary = format!(
                                "Approach failed verification barrier on files: {}. Remediation failure summary: {}",
                                files_to_verify.join(", "),
                                report
                                    .format_remediation_prompt()
                                    .lines()
                                    .take(3)
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            );
                            let _ = wm.append_note(
                                crate::context::memory::working_memory::NoteSection::NegativeKnowledge,
                                &failed_summary,
                            );

                            let error_feedback = format!(
                                "Verification barrier failed after {} auto-heal attempts. Workspace files have been preserved on disk (use `/undo` or `/tx rollback` if you wish to revert).\nRecorded diagnostic summary in `.minicode/NOTES.md`. Please review the remaining errors and resolve them.",
                                heal_attempts
                            );
                            let status_event = AgentEvent::ToolResult {
                                turn_id,
                                tool_id: format!("verification_barrier_{}", heal_attempts),
                                tool: "verification_barrier".to_string(),
                                success: false,
                                output: error_feedback.clone(),
                                duration_ms: 50,
                            };
                            let _ = event_sender.send(status_event);

                            let clean_text =
                                crate::agent::prompt::strip_thought_blocks(&iteration_text);
                            self.messages.push(Message::assistant(clean_text));
                            self.messages.push(Message::user(error_feedback));
                            break;
                        }

                        let error_feedback = report.format_remediation_prompt();
                        let error_feedback = crate::sandbox::redact::SecretRedactor::global()
                            .redact(&error_feedback);
                        tracing::warn!(
                            "Pre-completion verification barrier rejected completion, attempt #{}/{}",
                            heal_attempts,
                            crate::constants::VERIFICATION_MAX_ATTEMPTS
                        );
                        let status_event = AgentEvent::ToolResult {
                            turn_id,
                            tool_id: format!("verification_barrier_{}", heal_attempts),
                            tool: "verification_barrier".to_string(),
                            success: false,
                            output: error_feedback.clone(),
                            duration_ms: 50,
                        };
                        let _ = event_sender.send(status_event);

                        let clean_text =
                            crate::agent::prompt::strip_thought_blocks(&iteration_text);
                        let feedback_for_model = match clean_text.trim().is_empty() {
                            true => error_feedback,
                            false => format!(
                                "{error_feedback}\n\nNote: Your completion summary was already streamed to the user. After resolving the verification issue above, report only the concise fix delta without repeating your earlier summary."
                            ),
                        };
                        self.messages.push(Message::assistant(clean_text));
                        self.messages.push(Message::user(feedback_for_model));
                        continue;
                    } else {
                        // Verification passed! Commit active transaction and sync task progress
                        if let Ok(Some(_)) =
                            crate::session::transaction::TransactionManager::get_active(
                                &self.workspace_root,
                            )
                        {
                            let _ = crate::session::transaction::TransactionManager::commit(
                                &self.workspace_root,
                                None,
                            );
                        }
                        let wm = crate::context::working_memory::WorkingMemory::new(
                            &self.workspace_root,
                        );
                        let _reconciled = wm.reconcile_workspace_tasks(&turn_files_modified);
                        self.emit_current_plan(Some(turn_id), &event_sender);

                        // Record empirical skill & instinct verification outcome (`first_pass` vs `after_heal`)
                        let vault_store =
                            crate::vault::store::VaultStore::new(&self.workspace_root);
                        if !self.session_active_skills.is_empty() {
                            vault_store.record_skill_verification_outcome(
                                &self.session_active_skills,
                                true,
                                heal_attempts,
                            );
                        }
                        vault_store.record_gotcha_verification_outcome(&files_to_verify, true);

                        // Autonomous Continual Learning & Skill Harvesting (Zero `/commands`):
                        // Distills both Verification Barrier heals (with actual diff deltas) and
                        // mid-turn mistake->diff->pass recoveries into GlobalGotchas & `.minicode/skills/`.
                        if heal_attempts > 0
                            || !self.turn_mistake_tracker.verified_recoveries().is_empty()
                        {
                            crate::agent::continual_learning::ContinualSkillHarvester::harvest_turn_recoveries(
                                &self.workspace_root,
                                &turn_files_modified,
                                heal_attempts,
                                last_verification_failure.as_ref(),
                                &self.turn_mistake_tracker,
                            );
                            harvested_recoveries_this_turn = true;
                        }

                        // Autonomous Fresh-Context Independent Critic Review (Zero `/commands`, Zero Regex):
                        // For high-blast-radius changes (computed from diff geometry + CodeGraph communities/flows),
                        // run a single zero-history semantic review pass to catch logic/security regressions
                        // before completing the turn.
                        if !fresh_critic_ran_this_turn
                            && !crate::agent::subagent::is_inside_minipub()
                            && !matches!(self.provider.name(), "mock" | "unconfigured")
                        {
                            let redacted_diff =
                                crate::agent::critic::FreshContextCritic::capture_redacted_diff(
                                    &self.workspace_root,
                                    &files_to_verify,
                                )
                                .await;
                            let risk = crate::agent::critic::ChangeRiskProfile::assess(
                                &self.workspace_root,
                                &files_to_verify,
                                &redacted_diff,
                            );
                            if risk.should_trigger_fresh_review() {
                                fresh_critic_ran_this_turn = true;
                                let goal_text =
                                    self.last_human_prompt.as_deref().unwrap_or(user_prompt);
                                if let Some(review) =
                                    crate::agent::critic::FreshContextCritic::review(
                                        self.provider.as_ref(),
                                        &self.config.provider.model,
                                        goal_text,
                                        &files_to_verify,
                                        &risk,
                                        &redacted_diff,
                                    )
                                    .await
                                {
                                    if review.is_blocking() {
                                        let critic_feedback =
                                            review.format_remediation_prompt(&risk);
                                        tracing::warn!(
                                            score = risk.structural_score,
                                            blocking = review.blocking_issues.len(),
                                            "Fresh-context critic flagged blocking issue(s); returning to author loop"
                                        );
                                        let critic_event = AgentEvent::ToolResult {
                                            turn_id,
                                            tool_id: format!("fresh_context_critic_{turn_id}"),
                                            tool: "fresh_context_critic".to_string(),
                                            success: false,
                                            output: critic_feedback.clone(),
                                            duration_ms: 50,
                                        };
                                        let _ = event_sender.send(critic_event);
                                        let clean_text = crate::agent::prompt::strip_thought_blocks(
                                            &iteration_text,
                                        );
                                        self.messages.push(Message::assistant(clean_text));
                                        self.messages.push(Message::user(critic_feedback));
                                        continue;
                                    }
                                    tracing::info!(
                                        score = risk.structural_score,
                                        summary = %review.summary,
                                        "Fresh-context critic approved substantial change"
                                    );
                                }
                            }
                        }
                    }
                } else if !turn_files_modified.is_empty()
                    && self.config.agent.auto_heal
                    && heal_attempts < 2
                {
                    if let Ok(diag_report) =
                        crate::lsp::LspEngine::run_diagnostics(&self.workspace_root).await
                    {
                        let lsp_clean = diag_report.is_clean() || diag_report.errors.is_empty();
                        verification_passed = Some(lsp_clean);
                        if !lsp_clean {
                            if let Some(first_err) = diag_report.errors.first() {
                                let diag_summary = crate::utils::strings::truncate_ellipsis(
                                    &format!(
                                        "[LSP/Compiler] {}:{}: {}",
                                        first_err.file.display(),
                                        first_err.line,
                                        first_err
                                            .message
                                            .lines()
                                            .next()
                                            .unwrap_or(&first_err.message)
                                    ),
                                    220,
                                );
                                last_verification_failure = Some((
                                    diag_summary,
                                    "Resolve the compiler/type error reported by LSP diagnostics."
                                        .to_string(),
                                ));
                            }
                            heal_attempts += 1;
                            self.turn_mistake_tracker.begin_barrier_heal_cycle();
                            let error_feedback = format!(
                                "Automatic compiler check detected {} errors after changes. Please review and fix:\n{}",
                                diag_report.errors.len(),
                                diag_report.format_for_agent(&self.workspace_root, 6)
                            );
                            let error_feedback = crate::sandbox::redact::SecretRedactor::global()
                                .redact(&error_feedback);
                            tracing::warn!("Compiler errors detected post-turn, triggering auto-healing attempt #{}", heal_attempts);
                            let status_event = AgentEvent::ToolResult {
                                turn_id,
                                tool_id: format!("auto_heal_{}", heal_attempts),
                                tool: "compiler_check".to_string(),
                                success: false,
                                output: error_feedback.clone(),
                                duration_ms: 100,
                            };
                            let _ = event_sender.send(status_event);

                            let clean_text =
                                crate::agent::prompt::strip_thought_blocks(&iteration_text);
                            self.messages.push(Message::assistant(clean_text));
                            self.messages.push(Message::user(error_feedback));
                            continue;
                        }
                    }
                }

                // No more tool calls and workspace compiles cleanly; reconcile deliverables only
                // when this turn executed tools or mutated workspace files (never on 0-tool turns).
                let wm = crate::context::memory::working_memory::WorkingMemory::new(
                    &self.workspace_root,
                );
                if !turn_tool_calls.is_empty() || !turn_files_modified.is_empty() {
                    let _ = wm.reconcile_workspace_tasks(&turn_files_modified);
                    self.emit_current_plan(Some(turn_id), &event_sender);
                }

                // === Boulder State Todo & TaskDAG Continuation Enforcer (Phase 175) ===
                // If an active plan (.minicode/plan/task_plan.md / todo.md)
                // still has unfinished tasks and the model stopped mid-execution (without asking the user),
                // inject a structured Boulder continuation reminder so it finishes all planned steps.
                if !was_cancelled
                    && !circuit_tripped
                    && !any_cancelled_tool
                    && !asked_user_recently
                    && plan_continuation_nudges < max_boulder_nudges
                    && (!turn_tool_calls.is_empty() || !clean_text.trim().is_empty())
                {
                    let turn_engaged_plan = is_ralph_loop
                        || prompt_signal.has_plan_continuation_affinity()
                        || !turn_files_modified.is_empty();
                    let allow_boulder_plan = is_ralph_loop
                        || (turn_engaged_plan
                            && wm.has_fresh_task_plan(crate::constants::BOULDER_MAX_PLAN_AGE_SECS));
                    if allow_boulder_plan {
                        if let Some(plan_summary) = wm.read_active_plan_summary() {
                            if plan_summary.total_tasks > 0
                                && plan_summary.completed_tasks < plan_summary.total_tasks
                            {
                                plan_continuation_nudges += 1;
                                let _ =
                                    crate::agent::boulder::BoulderState::record_continuation_step(
                                        &self.workspace_root,
                                        &clean_text,
                                    );
                                let _ = crate::agent::boulder::BoulderState::sync_from_workspace(
                                    &self.workspace_root,
                                    is_ralph_loop,
                                    max_boulder_nudges,
                                );
                                let remaining = plan_summary
                                    .total_tasks
                                    .saturating_sub(plan_summary.completed_tasks);
                                let next_step = plan_summary
                                    .active_task
                                    .unwrap_or_else(|| "the next incomplete step".to_string());
                                tracing::info!(
                                    completed = plan_summary.completed_tasks,
                                    total = plan_summary.total_tasks,
                                    nudge = plan_continuation_nudges,
                                    max_nudges = max_boulder_nudges,
                                    "Boulder Todo Enforcer: active plan has incomplete tasks ({}/{}); nudging continuation",
                                    plan_summary.completed_tasks,
                                    plan_summary.total_tasks
                                );
                                let _ = event_sender.send(AgentEvent::Heartbeat {
                                    turn_id: Some(turn_id),
                                    timestamp: chrono::Utc::now().to_rfc3339(),
                                    status: format!(
                                        "toast:boulder\tBoulder Continuation ({}/{})\tAdvancing to `{}` ({} remaining)",
                                        plan_continuation_nudges,
                                        max_boulder_nudges,
                                        next_step,
                                        remaining
                                    ),
                                });
                                if !clean_text.trim().is_empty() {
                                    self.messages.push(Message::assistant(clean_text));
                                }
                                self.messages.push(Message::user(format!(
                                    "[SYSTEM REMINDER - BOULDER TODO CONTINUATION ({}/{})]\n\
                                     Incomplete tasks remain in your active plan ({} of {} completed, {} remaining).\n\
                                     • Active Step `[>]`: `{}`\n\
                                     • Action Required: Proceed immediately to execute `{}` using the required tools (or delegate to a `MiniPub` worker via `delegate_task`), then call `update_progress` as each step finishes. If all tasks are already verified complete, call `archive_plan`.",
                                    plan_continuation_nudges,
                                    max_boulder_nudges,
                                    plan_summary.completed_tasks,
                                    plan_summary.total_tasks,
                                    remaining,
                                    next_step,
                                    next_step
                                )));
                                continue;
                            }
                        }
                    }

                    // Self-Referential Ralph Loop (`ralph:` / `ulw-loop:`): continue until `<promise>DONE</promise>`
                    if is_ralph_loop
                        && !crate::agent::boulder::BoulderState::contains_completion_promise(
                            &clean_text,
                        )
                    {
                        plan_continuation_nudges += 1;
                        let _ = crate::agent::boulder::BoulderState::record_continuation_step(
                            &self.workspace_root,
                            &clean_text,
                        );
                        let _ = event_sender.send(AgentEvent::Heartbeat {
                            turn_id: Some(turn_id),
                            timestamp: chrono::Utc::now().to_rfc3339(),
                            status: format!(
                                "toast:ralph\tRalph Loop ({}/{})\tAwaiting verification & <promise>DONE</promise>",
                                plan_continuation_nudges, max_boulder_nudges
                            ),
                        });
                        if !clean_text.trim().is_empty() {
                            self.messages.push(Message::assistant(clean_text));
                        }
                        self.messages.push(Message::user(format!(
                            "[SYSTEM REMINDER - RALPH LOOP ENFORCER ({}/{})]\n\
                             You are running in `Ralph Loop` mode and have not yet emitted `<promise>DONE</promise>`.\n\
                             Verify that 100% of requirements and `power_verify` gates pass, then conclude with `<promise>DONE</promise>`.",
                            plan_continuation_nudges, max_boulder_nudges
                        )));
                        continue;
                    }
                }

                let _ = crate::agent::boulder::BoulderState::sync_from_workspace(
                    &self.workspace_root,
                    is_ralph_loop,
                    max_boulder_nudges,
                );
                self.messages.push(Message::assistant(clean_text));
                break;
            }
        }

        if !was_cancelled && !circuit_tripped {
            let _ = self.sync_workspace_mutations(&mut turn_files_modified);
            self.reconcile_net_turn_mutations(&turn_start_fingerprints, &mut turn_files_modified);
        }

        let background_workers_active = crate::agent::subagent::try_get_global_subagent_pool()
            .is_some_and(|p| p.active_worker_count() > 0);
        let background_tasks_active = crate::dev::registry::get_global_dev_registry()
            .active_non_daemon_task_count_for_workspace(&self.workspace_root)
            .await
            > 0;
        let background_still_in_flight = yielded_for_async_background
            || (self.async_idle_wakeup_enabled
                && (background_workers_active || background_tasks_active));

        // If the turn completed cleanly after modifying files and 100% of active plan tasks are
        // marked Completed, auto-archive the completed plan and sync core docs in case the agent
        // concluded its turn without explicitly calling `archive_plan`.
        if !was_cancelled
            && !circuit_tripped
            && !hit_iteration_limit
            && !background_still_in_flight
            && !turn_files_modified.is_empty()
        {
            let wm =
                crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
            if wm.is_all_project_tasks_completed() {
                let _ = wm.archive_plan();
                self.intent_ledger = None;
                self.emit_current_plan(Some(turn_id), &event_sender);
            }
        }

        // Finalize transaction if one was initiated for this turn and is still active.
        // Always commit the transaction so created/modified files are preserved on disk
        // (while the pre-turn backup snapshot remains available for manual `/tx rollback` or `/undo`).
        let finalized_tx_files = self.finalize_turn_transaction(turn_tx_id.as_deref());
        self.record_pending_uncommitted_files(&finalized_tx_files);

        // Re-sync after end-of-turn `archive_plan` / `TransactionManager::commit` so any synced
        // docs (`README.md`, `minikit_docs/core/*.md`, `.gitignore`) are included in `turn_files_modified`
        // and staged into the autonomous turn commit rather than left dirty in `git status`.
        if !was_cancelled && !circuit_tripped && !turn_files_modified.is_empty() {
            let _ = self.sync_workspace_mutations(&mut turn_files_modified);
            self.reconcile_net_turn_mutations(&turn_start_fingerprints, &mut turn_files_modified);
        }

        if was_cancelled || circuit_tripped || background_still_in_flight {
            self.record_pending_uncommitted_files(&turn_files_modified);
        }

        let mut turn_tokens_used = last_prompt_tokens + cumulative_completion_tokens;
        if turn_tokens_used == 0 && !was_cancelled {
            turn_tokens_used = self.count_current_context_tokens();
        }
        self.cumulative_tokens_used = self.cumulative_tokens_used.saturating_add(turn_tokens_used);

        // Bi-Temporal Architecture Memory & Decision Record Logging (Graphiti & Semantica integration)
        if !turn_files_modified.is_empty() && !was_cancelled && !circuit_tripped {
            let mut mem_store =
                crate::context::temporal_memory::TemporalMemoryStore::load_or_default(
                    &self.workspace_root,
                );
            let mut temporal_changed = false;
            for f in &turn_files_modified {
                if mem_store.invalidate_manual_facts_for_file(f) > 0 {
                    temporal_changed = true;
                }
            }
            if let Ok(graph) =
                crate::context::graph::CodeGraph::get_or_build_cached(&self.workspace_root)
            {
                let reconcile = mem_store.reconcile_ast_facts(
                    &graph,
                    &self.workspace_root,
                    Some(&turn_files_modified),
                );
                if reconcile.added > 0 || reconcile.invalidated > 0 {
                    temporal_changed = true;
                }
            }
            if temporal_changed {
                let _ = mem_store.save(&self.workspace_root);
            }

            let wm_for_meta =
                crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
            let plan_goal_meta = wm_for_meta.recent_or_active_plan_goal(Some(turn_started_at));
            let concise_intent = plan_goal_meta.clone().unwrap_or_else(|| {
                crate::git::GitCommitService::extract_meaningful_headline(user_prompt)
                    .map(|h| crate::utils::strings::truncate_words(&h, 120))
                    .unwrap_or_else(|| crate::utils::strings::truncate_words(user_prompt, 120))
            });

            let decision_rec = crate::context::decision_record::DecisionRecord {
                id: format!("DEC-{}-{}", chrono::Utc::now().timestamp(), turn_id),
                timestamp: chrono::Utc::now().to_rfc3339(),
                turn_id,
                intent: concise_intent,
                decision: format!(
                    "Modified {} file(s) to fulfill requirements: {}",
                    turn_files_modified.len(),
                    turn_files_modified.join(", ")
                ),
                rationale: "Autonomous execution of user task requirements".to_string(),
                alternatives_considered: Vec::new(),
                files_affected: turn_files_modified.clone(),
                verified: verification_passed.unwrap_or(heal_attempts == 0),
            };
            let _ = crate::context::decision_record::DecisionLogger::append(
                &self.workspace_root,
                &decision_rec,
            );
        }

        // Autonomous Git Auto-Commit if files were modified during this turn (or carried forward
        // from earlier errored/cancelled turns so we never produce broken partial commits).
        let mut commit_candidate_files: Vec<String> = self
            .pending_uncommitted_files
            .iter()
            .filter(|f| !crate::context::walker::is_transient_cache_path(f))
            .cloned()
            .collect();
        for f in &turn_files_modified {
            if !crate::context::walker::is_transient_cache_path(f)
                && !commit_candidate_files.iter().any(|x| x == f)
            {
                commit_candidate_files.push(f.clone());
            }
        }
        if !commit_candidate_files.is_empty()
            && self.config.git.auto_commit
            && !was_cancelled
            && !circuit_tripped
            && !background_still_in_flight
        {
            let git = crate::git::GitService::new(self.workspace_root.clone());
            if git.is_git_repo().await {
                // If minicode's `ensure_gitignore()` created `.gitignore` before the turn
                // fingerprint baseline was captured (common in freshly initialized repos), stage
                // the untracked `.gitignore` alongside the turn's edits so `git status` stays clean.
                let gitignore_path = self.workspace_root.join(".gitignore");
                if !commit_candidate_files.iter().any(|x| x == ".gitignore")
                    && gitignore_path.is_file()
                    && std::fs::read_to_string(&gitignore_path)
                        .ok()
                        .is_some_and(|c| c.contains(".minicode/"))
                {
                    if let Ok(porcelain) = git
                        .run_git(&["status", "--porcelain", "--", ".gitignore"])
                        .await
                    {
                        if porcelain.lines().any(|l| l.starts_with("?? ")) {
                            commit_candidate_files.push(".gitignore".to_string());
                        }
                    }
                }
                let commit_svc = crate::git::GitCommitService::new(&git)
                    .with_stage_all(self.config.git.dirty_commit);
                match commit_svc
                    .stage_and_list_staged_files(Some(&commit_candidate_files))
                    .await
                {
                    Ok(staged_files) if !staged_files.is_empty() => {
                        let commit_msg = if self.config.git.ai_commit_messages {
                            let wm_goal =
                                crate::context::memory::working_memory::WorkingMemory::new(
                                    &self.workspace_root,
                                )
                                .recent_or_active_plan_goal(Some(turn_started_at));
                            let prompt_source: Option<String> =
                                if crate::git::GitCommitService::extract_meaningful_headline(
                                    user_prompt,
                                )
                                .is_some()
                                {
                                    Some(user_prompt.to_string())
                                } else {
                                    self.messages
                                        .iter()
                                        .filter(|m| m.role == crate::agent::types::Role::User)
                                        .find_map(|m| {
                                            let raw_req =
                                                crate::git::GitCommitService::extract_user_request_body(
                                                    &m.content,
                                                );
                                            crate::git::GitCommitService::extract_meaningful_headline(
                                                raw_req,
                                            )
                                            .map(|_| raw_req.to_string())
                                        })
                                        .or_else(|| {
                                            self.compactor
                                                .anchor()
                                                .working_context
                                                .clone()
                                                .filter(|s| !s.is_empty())
                                        })
                                };
                            crate::git::GitCommitService::synthesize_turn_commit_message(
                                &staged_files,
                                wm_goal.as_deref(),
                                prompt_source.as_deref(),
                            )
                        } else {
                            format!("chore: update {}", staged_files.join(", "))
                        };
                        match commit_svc.commit_staged(&commit_msg).await {
                            Ok(Some(hash)) => {
                                if let Err(e) =
                                    self.backup_manager.record_turn_commit(turn_id, &hash)
                                {
                                    tracing::warn!(
                                        turn_id,
                                        error = %e,
                                        "Failed to record git commit hash in turn backup manifest"
                                    );
                                }
                                let git_event = AgentEvent::GitCommit {
                                    turn_id,
                                    hash,
                                    message: commit_msg,
                                    files: staged_files,
                                };
                                if let Err(e) = self
                                    .session_store
                                    .append_event(&self.session_id, &git_event)
                                {
                                    tracing::warn!("Failed to persist GitCommit event: {}", e);
                                }
                                if let Err(e) = event_sender.send(git_event) {
                                    tracing::debug!(error = %e, "Failed to send git commit event");
                                }
                                self.pending_uncommitted_files.clear();
                                crate::ui::status::StatusWidgets::invalidate_git_cache();
                            }
                            Ok(None) => {
                                self.pending_uncommitted_files.clear();
                                tracing::debug!(
                                    turn_id,
                                    "Auto-commit skipped: working tree clean after staging"
                                );
                            }
                            Err(e) => {
                                tracing::warn!("Auto-commit skipped: {}", e);
                            }
                        }
                    }
                    Ok(_) => {
                        tracing::debug!(
                            turn_id,
                            "Auto-commit skipped: no staged git changes after staging"
                        );
                    }
                    Err(e) => {
                        tracing::warn!("Auto-commit staging skipped: {}", e);
                    }
                }
            }
        }
        let final_active_context = self
            .count_current_context_tokens()
            .max(last_prompt_tokens.saturating_add(last_completion_tokens));
        if last_cached_prompt_tokens > 0 {
            tracing::info!(
                turn_id,
                turn_tokens_used,
                active_context_tokens = final_active_context,
                cached_prompt_tokens = last_cached_prompt_tokens,
                "Turn completed with prompt cache hits"
            );
        }

        let effective_human_prompt = self.last_human_prompt.as_deref().unwrap_or(user_prompt);
        let prompt_requests_preview =
            crate::dev::registry::MiniDevRegistry::user_prompt_requests_persistent_preview(
                effective_human_prompt,
            );
        let gui_browser_open = crate::tools::browser::BrowserManager::has_live_gui_engine().await;
        let prompt_requests_stop =
            crate::dev::registry::MiniDevRegistry::user_prompt_authorizes_task_termination(
                effective_human_prompt,
            );
        let preserve_preview =
            prompt_requests_preview || (gui_browser_open && !prompt_requests_stop);
        if was_cancelled || circuit_tripped {
            self.cleanup_turn_background_resources(false, true).await;
        } else if !background_still_in_flight {
            self.cleanup_turn_background_resources(preserve_preview, false)
                .await;
        } else if !background_tasks_active && !preserve_preview {
            // Even while read-only background subagents (e.g., `power_review` Reviewer, Scout,
            // Architect, Planner, Security) are finishing in the background, tear down temporary
            // QA dev servers and headless browsers immediately so they never linger idle.
            let only_readonly_workers = crate::agent::subagent::try_get_global_subagent_pool()
                .is_some_and(|pool| {
                    let snaps = pool.snapshot_subagents();
                    let active: Vec<_> = snaps.iter().filter(|w| w.state.is_active()).collect();
                    !active.is_empty()
                        && active.iter().all(|w| {
                            matches!(
                                w.role,
                                crate::agent::subagent::types::SubagentRole::Reviewer
                                    | crate::agent::subagent::types::SubagentRole::Scout
                                    | crate::agent::subagent::types::SubagentRole::Architect
                                    | crate::agent::subagent::types::SubagentRole::Planner
                                    | crate::agent::subagent::types::SubagentRole::Security
                            )
                        })
                });
            if only_readonly_workers {
                let stopped = crate::dev::registry::get_global_dev_registry()
                    .cleanup_ephemeral_qa_resources(false)
                    .await;
                if stopped > 0 {
                    tracing::info!(
                        stopped,
                        "Cleaned up temporary QA dev server / headless browser while read-only background subagent finishes"
                    );
                }
            }
        }

        if !was_cancelled
            && !circuit_tripped
            && !hit_iteration_limit
            && !background_still_in_flight
            && verification_passed != Some(false)
        {
            // Catch any mid-turn mistake->diff->pass recoveries on turns that bypassed the
            // Verification Barrier (e.g., LSP-healed turns or test-only fixes).
            let mut newly_harvested = harvested_recoveries_this_turn;
            if !harvested_recoveries_this_turn
                && (heal_attempts > 0
                    || !self.turn_mistake_tracker.verified_recoveries().is_empty())
            {
                let count =
                    crate::agent::continual_learning::ContinualSkillHarvester::harvest_turn_recoveries(
                        &self.workspace_root,
                        &turn_files_modified,
                        heal_attempts,
                        last_verification_failure.as_ref(),
                        &self.turn_mistake_tracker,
                    );
                if count > 0 {
                    newly_harvested = true;
                }
            }

            // Zero-LLM deterministic SkillOpt-Sleep staging (~3ms, 0 tokens) whenever recoveries
            // were harvested or new skills were authored this turn, keeping staged consolidations fresh.
            let authored_or_harvested = newly_harvested
                || turn_tool_calls.iter().any(|tc| {
                    crate::tools::registry::vault_tools::is_knowledge_authoring_tool(&tc.name)
                });
            if authored_or_harvested {
                let _ = crate::vault::optimizer::sleep::run_sleep_cycle(
                    &self.workspace_root,
                    crate::vault::optimizer::sleep::SleepOptions {
                        apply: false,
                        use_llm: false,
                        max_candidates: 2,
                    },
                )
                .await;
            }

            // Automatic cross-session episodic memory capture (`.minicode/episodic_memory.json`)
            // Skip auto-capture when the agent already recorded an explicit `record_episode` this turn.
            let already_recorded_episode = turn_tool_calls
                .iter()
                .any(|tc| crate::tools::meta::canonical_name(&tc.name) == "record_episode");
            let wm_for_ep =
                crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
            let plan_goal_ep = wm_for_ep.recent_or_active_plan_goal(Some(turn_started_at));
            if !turn_files_modified.is_empty() && !already_recorded_episode {
                let _ =
                    crate::agent::continual_learning::ContinualSkillHarvester::record_turn_episode(
                        &self.workspace_root,
                        &self.session_id,
                        user_prompt,
                        plan_goal_ep.as_deref(),
                        &turn_files_modified,
                        &self.turn_mistake_tracker,
                    );
            }

            // Autonomous Unified Context closing loop:
            // 1. Hebbian co-retrieval reinforcement + Hedge post-turn utilization feedback
            // 2. SessionEnd 6-category memory consolidation, memory_diff.jsonl, & session indexing
            let utilized_mc_uris: Vec<String> = turn_files_modified
                .iter()
                .map(|p| {
                    format!(
                        "{}workspace/{}",
                        crate::context::unified::vfs::MC_SCHEME,
                        p.trim_start_matches("./").replace('\\', "/")
                    )
                })
                .collect();
            if !utilized_mc_uris.is_empty() {
                let mut rel_graph = crate::context::unified::relations::RelationGraphStore::load(
                    &self.workspace_root,
                );
                rel_graph.reinforce_co_retrieval(&utilized_mc_uris);
                let _ = rel_graph.save(&self.workspace_root);
                let _ = crate::context::unified::trajectory::TrajectoryLedger::record_feedback(
                    &self.workspace_root,
                    None,
                    &utilized_mc_uris,
                );
            }
            // ACE per-section skill utility attribution: reward compiled sections that produced
            // clean turns and dampen sections correlated with verification failures.
            let section_keys =
                crate::vault::compiler::load_last_compiled_sections(&self.workspace_root);
            if !section_keys.is_empty() {
                let mut sec_util =
                    crate::vault::compiler::SectionUtilityStore::load(&self.workspace_root);
                sec_util.record_outcome(&section_keys, verification_passed != Some(false));
                let _ = sec_util.save(&self.workspace_root);
            }
            let turn_prompts_slice = [user_prompt.to_string()];
            let turn_decisions: Vec<String> = plan_goal_ep.iter().cloned().collect();
            self.lifecycle_bus
                .emit(&crate::agent::lifecycle::LifecycleEvent::SessionEnd {
                    workspace_root: &self.workspace_root,
                    session_id: &self.session_id,
                    prompts: &turn_prompts_slice,
                    modified_files: &turn_files_modified,
                    decisions: &turn_decisions,
                    tests_verified: verification_passed == Some(true),
                });

            // Bounded Hermes post-turn skill reflection pass (silent, <=2 rounds, ~1K-token context)
            let already_authored_skill_or_gotcha = turn_tool_calls.iter().any(|tc| {
                crate::tools::registry::vault_tools::is_knowledge_authoring_tool(&tc.name)
            });
            let degraded_active_skills = if self.session_active_skills.is_empty() {
                Vec::new()
            } else {
                crate::vault::store::VaultStore::new(&self.workspace_root)
                    .find_degraded_skills(&self.session_active_skills)
            };
            let ctx_limit_f = self.compactor.model_token_limit().max(1) as f32;
            let ctx_ratio = (final_active_context as f32) / ctx_limit_f;
            let trigger_input = crate::agent::continual_learning::ReflectionTriggerInput {
                enabled: self.config.agent.self_improve_reflection,
                turn_id,
                last_reflection_turn_id: self.last_reflection_turn_id,
                tool_calls_count: turn_tool_calls.len(),
                modified_files_count: turn_files_modified.len(),
                heal_attempts,
                mid_turn_recoveries: self.turn_mistake_tracker.verified_recoveries().len(),
                loop_guard_interventions: self.economy_loop_guard.interventions_emitted(),
                already_authored_skill_or_gotcha,
                degraded_active_skills: &degraded_active_skills,
                context_utilization_ratio: ctx_ratio,
            };
            if let Some(reason) =
                crate::agent::continual_learning::should_trigger_skill_reflection(&trigger_input)
            {
                let headline = plan_goal_ep.unwrap_or_else(|| {
                    crate::git::GitCommitService::extract_meaningful_headline(user_prompt)
                        .unwrap_or_else(|| {
                            crate::utils::strings::truncate_words(user_prompt.trim(), 100)
                        })
                });
                self.last_reflection_turn_id = Some(turn_id);
                let _ = self
                    .run_post_turn_skill_reflection(
                        turn_id,
                        &reason,
                        &headline,
                        &turn_files_modified,
                        &degraded_active_skills,
                        &event_sender,
                        cancel_token.as_ref(),
                    )
                    .await;
            }
        }

        if final_active_context > 0 || last_cached_prompt_tokens > 0 {
            let final_ctx_event = AgentEvent::ContextTokensUpdated {
                turn_id,
                used_tokens: final_active_context,
                cached_tokens: last_cached_prompt_tokens,
            };
            let _ = self
                .session_store
                .append_event(&self.session_id, &final_ctx_event);
            let _ = event_sender.send(final_ctx_event);
        }

        let turn_duration_ms = turn_started_at
            .elapsed()
            .unwrap_or_default()
            .as_millis()
            .max(1) as u64;

        let end_event = AgentEvent::TurnEnd {
            turn_id,
            status: if was_cancelled {
                TURN_STATUS_CANCELLED
            } else if circuit_tripped {
                TURN_STATUS_CIRCUIT_TRIPPED
            } else if hit_iteration_limit {
                TURN_STATUS_ITERATION_LIMIT
            } else {
                TURN_STATUS_COMPLETE
            }
            .to_string(),
            total_tokens_used: turn_tokens_used,
            files_modified: turn_files_modified.clone(),
            cached_prompt_tokens: last_cached_prompt_tokens,
            duration_ms: Some(turn_duration_ms),
        };
        if let Err(e) = self
            .session_store
            .append_event(&self.session_id, &end_event)
        {
            tracing::warn!("Failed to persist TurnEnd event: {}", e);
        }
        event_sender.send(end_event)?;
        if !background_workers_active {
            crate::agent::subagent::clear_live_event_sender_for_workspace(&self.workspace_root);
        }

        // ToolLattice: persist OnlineToolAligner, ToolTransitionGraph & SHA-256 hash-chained audit trail
        if !was_cancelled && !turn_tool_calls.is_empty() {
            self.tool_lattice.persist_state();
        }

        // MiniEconomy: persist cross-session cost ledger, tool utilization pruning state, and micro-skills
        if !was_cancelled && (turn_tokens_used > 0 || !turn_tool_calls.is_empty()) {
            let exposed_tools: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
            let invoked_tools: Vec<String> =
                turn_tool_calls.iter().map(|c| c.name.clone()).collect();
            let pruned_tools_count = self
                .turn_pruned_tools_count
                .load(std::sync::atomic::Ordering::Relaxed);
            let est_tokens_saved = self
                .turn_pruned_tokens_saved
                .load(std::sync::atomic::Ordering::Relaxed);
            crate::context::budget::economy::MiniEconomy::record_turn_complete(
                &self.workspace_root,
                &crate::context::budget::economy::TurnEconomyFinish {
                    session_id: &self.session_id,
                    source: "orchestrator",
                    turn_id,
                    provider: &self.config.provider.default,
                    model: &self.config.provider.model,
                    total_tokens: turn_tokens_used,
                    cached_tokens: last_cached_prompt_tokens,
                    duration_ms: turn_duration_ms,
                    exposed_tools: &exposed_tools,
                    invoked_tools: &invoked_tools,
                    pruned_tools_count,
                    est_tokens_saved,
                    loop_interventions: self.economy_loop_guard.interventions_emitted(),
                    command_tracker: &self.turn_command_tracker,
                },
            );
        }

        if !was_cancelled && !circuit_tripped {
            // Sync turn learnings & facts into Progressive Multi-Tier Memory
            let mut prog_mem =
                crate::context::progressive_memory::ProgressiveMemory::load(&self.workspace_root);
            if prompt_signal.has_actionable_task_intent() {
                prog_mem.extract_and_store_facts(user_prompt, "user_prompt");
            }
            if !turn_files_modified.is_empty() {
                let anchor_goal = self
                    .compactor
                    .anchor()
                    .working_context
                    .as_deref()
                    .filter(|_| !prompt_signal.has_substantive_goal_intent())
                    .unwrap_or(user_prompt);
                prog_mem.record_l1_anchor(
                    &format!("Modified {} files", turn_files_modified.len()),
                    &turn_files_modified,
                    anchor_goal,
                    &format!("turn_{}", turn_id),
                );
            }

            // Continual Harness Error-Recovery Learning:
            // Record a cross-tool recovery lesson ONLY when:
            // 1. The failed tool was NOT subsequently resolved by retrying the same tool;
            // 2. An alternative non-housekeeping tool succeeded immediately (within 2 steps);
            // 3. Structured file-mutation tools (`patch_file`, `write_file`, `ast_replace_node`) are NEVER
            //    paired with shell execution (`exec_cmd` / `sandbox_exec` / `minitask`), preserving tool discipline.
            let is_housekeeping_tool = |name: &str| {
                matches!(
                    name,
                    "activate_tools"
                        | "update_progress"
                        | "create_plan"
                        | "power_plan"
                        | "archive_plan"
                        | "ask_user"
                        | "record_decision"
                        | "record_episode"
                )
            };
            if let Some(fail_idx) = turn_tool_results
                .iter()
                .position(|r| !r.success && !is_housekeeping_tool(&r.tool_name))
            {
                let failed_res = &turn_tool_results[fail_idx];
                let resolved_by_same_tool = turn_tool_results[fail_idx + 1..]
                    .iter()
                    .any(|r| r.success && r.tool_name == failed_res.tool_name);
                if !resolved_by_same_tool {
                    let window_end = (fail_idx + 3).min(turn_tool_results.len());
                    let failed_is_file_edit =
                        crate::tools::meta::is_file_mutation(&failed_res.tool_name);
                    if let Some(recover_res) = turn_tool_results[fail_idx + 1..window_end]
                        .iter()
                        .find(|r| {
                            r.success
                                && r.tool_name != failed_res.tool_name
                                && !is_housekeeping_tool(&r.tool_name)
                                && !crate::tools::is_read_only(&r.tool_name)
                                && !(failed_is_file_edit
                                    && matches!(
                                        r.tool_name.as_str(),
                                        "exec_cmd" | "sandbox_exec" | "minitask"
                                    ))
                        })
                    {
                        let err_summary = failed_res
                            .output
                            .lines()
                            .map(|l| l.trim())
                            .filter(|l| !l.is_empty())
                            .take(2)
                            .collect::<Vec<_>>()
                            .join(" ");
                        let err_text = if err_summary.is_empty() {
                            "tool error"
                        } else {
                            err_summary.as_str()
                        };
                        let clamped_err = if err_text.chars().count() > 160 {
                            let rough = crate::utils::strings::truncate_chars(err_text, 157);
                            match rough.rfind(' ') {
                                Some(sp) if sp > 80 => format!("{}...", &rough[..sp]),
                                _ => format!("{}...", rough),
                            }
                        } else {
                            err_text.to_string()
                        };
                        let lesson = format!(
                            "Note: `{}` failed with ({}) and was resolved by `{}`.",
                            failed_res.tool_name, clamped_err, recover_res.tool_name
                        );
                        prog_mem.extract_and_store_facts(
                            &lesson,
                            &format!("turn_{}_recovery", turn_id),
                        );
                    }
                }
            }

            let _ = prog_mem.save(&self.workspace_root);
        }

        if let Some(ref mut ledger) = self.intent_ledger {
            let should_persist_ledger = prompt_signal.has_actionable_task_intent()
                || !turn_tool_calls.is_empty()
                || !turn_files_modified.is_empty();
            if should_persist_ledger {
                if !items_progressed_this_turn && turn_files_modified.is_empty() {
                    let had_operational_success = turn_tool_results.iter().any(|r| {
                        r.success
                            && !crate::tools::is_read_only(&r.tool_name)
                            && !matches!(r.tool_name.as_str(), "activate_tools" | "ask_user")
                    });
                    let ended_cleanly = turn_tool_results.last().is_some_and(|r| r.success);
                    if had_operational_success && ended_cleanly {
                        if ledger.complete_operational_turn_items(turn_id) > 0 {
                            items_progressed_this_turn = true;
                        } else {
                            ledger.consecutive_turns_without_progress = 0;
                            items_progressed_this_turn = true;
                        }
                    }
                }
                if !items_progressed_this_turn {
                    ledger.consecutive_turns_without_progress += 1;
                }
                let persistence_path = self
                    .workspace_root
                    .join(&self.config.agent.intent.persistence_file);
                if let Err(e) = ledger.save_to_disk(&persistence_path) {
                    tracing::warn!(
                        error = %e,
                        path = %persistence_path.display(),
                        "Failed to persist intent ledger at turn end"
                    );
                }
            }
        }

        // Persist deterministic Continuity Ledger (.minicode/ledgers/CONTINUITY.md) after turn
        self.compactor
            .write_continuity_ledger(&self.workspace_root, &self.session_id);

        // Silently update per-file AST CodeGraph shards and workspace active_skills ledger in the background
        // whenever workspace mutations occurred, so newly created/edited project files & manifests are immediately synced.
        let had_mutating_tool_call = turn_tool_results
            .iter()
            .any(|r| r.success && !crate::tools::is_read_only(&r.tool_name));
        if !was_cancelled
            && !circuit_tripped
            && (!turn_files_modified.is_empty() || had_mutating_tool_call)
        {
            let ws_for_skills = self.workspace_root.clone();
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn_blocking(move || {
                    let (_, code_files, _) =
                        crate::agent::orchestrator::WorkflowRouter::scan_repository_state(
                            &ws_for_skills,
                        );
                    let _ = crate::vault::store::VaultStore::new(&ws_for_skills)
                        .sync_project_active_skills(&code_files);
                });
            }
            crate::context::graph::CodeGraph::spawn_background_mutation_sync(
                self.workspace_root.clone(),
            );
        }

        // Return freed transient streaming/JSON/tool arenas to the OS when the turn settles.
        crate::context::budget::ccr_cache::reclaim_idle_heap();

        let turn = Turn {
            turn_id,
            user_prompt: user_prompt.to_string(),
            assistant_response: turn_response,
            tool_calls: turn_tool_calls,
            tool_results: turn_tool_results,
            tokens_used: turn_tokens_used,
            files_modified: turn_files_modified,
        };

        Ok(turn)
    }
}
