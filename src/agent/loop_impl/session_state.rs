//! Session state, context compaction, event hydration, turn rollback, and helper methods for `AgentLoop`.

use super::{classify_mandatory_approval_with_workspace, AgentLoop};
use crate::agent::provider::{CompletionOptions, Provider, StreamChunk};
use crate::agent::types::{AgentEvent, Message, ToolCall};
use crate::config::Config;
use crate::constants::CONTEXT_MIN_PRESERVED_MESSAGES;
use crate::error::Result;
use tokio::sync::mpsc;
use tokio_stream::StreamExt;

impl AgentLoop {
    /// Returns a reference to the reactive agent-to-agent mailbox, if available.
    #[allow(dead_code)]
    pub fn mailbox(&self) -> Option<&crate::agent::subagent::mailbox::AgentMailbox> {
        self.mailbox.as_ref()
    }

    /// Returns a handle to the in-flight approval registry for hosts (TUI/NDJSON).
    pub fn approval_registry(&self) -> super::super::types::ApprovalRegistry {
        self.pending_approvals.clone()
    }

    /// Returns a handle to the in-flight inquiry registry for hosts (TUI/NDJSON).
    pub fn inquiry_registry(&self) -> crate::agent::inquiry::InquiryRegistry {
        self.pending_inquiries.clone()
    }

    /// Disables blocking approval waits (headless mode): dangerous tools are
    /// rejected immediately unless `config.agent.auto_approve` is set.
    pub fn set_interactive_approvals(&mut self, enabled: bool) {
        self.interactive_approvals = enabled;
    }

    /// Returns `Some(reason)` when this tool call must pause for an interactive user approval decision.
    /// Critical remote-mutating or destructive operations (`git push`, `git pull`, `git reset --hard`,
    /// `git clean -f`, `gh pr merge`, `cargo/npm publish`, etc.) ALWAYS require explicit permission
    /// in interactive mode, even when `config.agent.auto_approve` ("Allow session") is enabled.
    pub(super) fn requires_approval(
        &self,
        tool_name: &str,
        args: &serde_json::Value,
    ) -> Option<String> {
        if !self.interactive_approvals {
            return None;
        }
        if let Some(reason) =
            classify_mandatory_approval_with_workspace(tool_name, args, Some(&self.workspace_root))
        {
            return Some(reason);
        }
        if !self.config.agent.auto_approve
            && crate::tools::meta::requires_strict_approval(tool_name)
        {
            return Some("requires user approval in strict mode".to_string());
        }
        None
    }

    #[allow(dead_code)]
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    #[allow(dead_code)]
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    #[allow(dead_code)]
    pub fn messages_mut(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }

    /// Returns the total cumulative tokens consumed across all turns in this session.
    #[allow(dead_code)]
    #[must_use]
    pub fn cumulative_tokens_used(&self) -> usize {
        self.cumulative_tokens_used
    }

    /// Returns the current turn index of the agent loop.
    #[allow(dead_code)]
    #[must_use]
    pub fn current_turn_id(&self) -> usize {
        self.current_turn_id
    }

    /// Returns the active session memory anchor.
    #[allow(dead_code)]
    #[must_use]
    pub fn memory_anchor(&self) -> &crate::context::auto_compact::MemoryAnchor {
        self.compactor.anchor()
    }

    /// Returns the active working set of accessed files.
    #[allow(dead_code)]
    #[must_use]
    pub fn active_working_set(&self) -> &std::collections::VecDeque<String> {
        &self.active_working_set
    }

    /// Returns the living execution ledger and goal anchor, if active.
    #[allow(dead_code)]
    pub fn intent_ledger(&self) -> Option<&crate::context::memory::intent::IntentLedger> {
        self.intent_ledger.as_ref()
    }

    /// Exports the persisted event stream of the current session into a secret-redacted,
    /// deterministic [`crate::agent::replay::SessionTape`] suitable for `pass@k` / `pass^k`
    /// replay regression capsules.
    pub fn export_replay_tape(&self) -> Result<crate::agent::replay::SessionTape> {
        let (_, events) = self
            .session_store
            .load_session_with_metadata(&self.session_id)?;
        Ok(crate::agent::replay::SessionTape::from_agent_events(
            self.session_id.clone(),
            self.config.provider.model.clone(),
            &events,
        ))
    }

    /// Returns a mutable reference to the living execution ledger, if active.
    #[allow(dead_code)]
    pub fn intent_ledger_mut(
        &mut self,
    ) -> Option<&mut crate::context::memory::intent::IntentLedger> {
        self.intent_ledger.as_mut()
    }

    /// Records a file path into the active working set (Zone 3 Recency).
    pub fn record_file_access(&mut self, file_path: &str) {
        let trimmed = file_path.trim();
        if trimmed.is_empty() {
            return;
        }
        self.active_working_set.retain(|p| p != trimmed);
        self.active_working_set.push_front(trimmed.to_string());
        if self.active_working_set.len() > 10 {
            self.active_working_set.pop_back();
        }
    }

    /// Formats live user steering prompt(s) submitted while the orchestrator, `minitask`,
    /// or `MiniPub` background workers are running, enriched with live `minitask` and `MiniPub`
    /// telemetry plus the active `todo.md` / `task_plan.md` continuation state.
    pub(super) async fn build_live_steering_block(&self, prompts: &[String]) -> String {
        let wm = crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
        let joined_prompts = prompts.join("\n\n---\n\n");
        let active_tasks_ctx = crate::dev::registry::get_global_dev_registry()
            .format_active_tasks_context()
            .await;
        let active_minipub_ctx =
            if let Some(pool) = crate::agent::subagent::try_get_global_subagent_pool() {
                pool.format_orchestrator_context_block()
                    .await
                    .map(|b| format!("{}\n", b))
                    .unwrap_or_default()
            } else {
                String::new()
            };
        let todo_state = if let Some(plan_summary) = wm.read_active_plan_summary() {
            let remaining = plan_summary
                .total_tasks
                .saturating_sub(plan_summary.completed_tasks);
            let active_step = plan_summary
                .active_task
                .unwrap_or_else(|| "next pending task".to_string());
            format!(
                "<active_todo_continuation completed=\"{}\" total=\"{}\" remaining=\"{}\">\n  Active Step [>]: {}\n</active_todo_continuation>\n",
                plan_summary.completed_tasks, plan_summary.total_tasks, remaining, active_step
            )
        } else {
            String::new()
        };

        format!(
            "[SYSTEM - LIVE USER PROMPT RECEIVED DURING ASYNC EXECUTION]\n\
             The user submitted a new prompt while background task(s), `MiniPub` subagent(s), or orchestration steps were running:\n\
             <live_user_prompt>\n{}\n</live_user_prompt>\n\
             {}{}{}\
             <async_orchestrator_triage_protocol>\n\
             1. **Status Question / Simple Question / Read-Only Inspection / Non-Conflicting Request**: Answer or handle it directly right now using the live `<active_minipub_workers>` and `<active_minitask_processes>` telemetry above while background `MiniPub` subagents and `minitask` processes keep running uninterrupted; the runtime will automatically resume waiting and deliver their Boomerang completion reports when they finish.\n\
             2. **Independent Parallel Task**: Spawn a `MiniPub` subagent (`delegate_task` or `dispatch_subagent`, using `isolation=\"worktree\"` if file edits might overlap with an active build/test) so both workflows progress concurrently.\n\
             3. **Conflicting Direction / Pivot / Requires Stopping Active Build or Subagent**: Do NOT blindly kill running `minitask` builds or `MiniPub` subagents or abandon `todo.md`. First call `ask_user` explaining the impact on the active background work and `todo.md` roadmap so the user can approve stopping/pivoting or queuing it for after completion.\n\
             </async_orchestrator_triage_protocol>",
            joined_prompts, active_minipub_ctx, active_tasks_ctx, todo_state
        )
    }

    pub fn update_config(&mut self, config: Config, provider: Box<dyn Provider>) {
        let prev_endpoint = self
            .config
            .provider
            .custom_endpoints
            .get(&self.config.provider.default)
            .cloned();
        let next_endpoint = config
            .provider
            .custom_endpoints
            .get(&config.provider.default)
            .cloned();
        let model_or_provider_changed = self.config.provider.default != config.provider.default
            || self.config.provider.model != config.provider.model
            || self.config.provider.context_window != config.provider.context_window
            || prev_endpoint != next_endpoint;

        let provider: std::sync::Arc<dyn Provider> = std::sync::Arc::from(provider);
        crate::agent::subagent::sync_live_orchestrator_runtime(
            &self.workspace_root,
            std::sync::Arc::clone(&provider),
            &config.provider.model,
            None,
        );
        self.config = config;
        self.provider = provider;
        if model_or_provider_changed {
            // Only invalidate KV-cache watermarks and regional endpoint caches when the
            // active provider/model/endpoint/window actually changed; cycling effort level
            // or toggling auto_approve keeps the prompt prefix cache intact.
            crate::agent::providers::clear_provider_regional_cache();
            self.kv_watermark_idx = 0;
            self.prefix_ledger.reset();
            self.context_chunk_cache.clear_all_prefix_anchors();
            self.last_provider_call_at = None;
            self.cached_live_param_billions = None;
            self.cached_static_system_prompt = None;
        }
        self.compactor.update_model(
            &self.config.provider.model,
            self.config.provider.context_window,
        );
        crate::context::budget::donut::set_active_context_limit(self.compactor.model_token_limit());
        crate::tools::exec::set_configured_exec_timeout(self.config.agent.timeout);
        self.speculative_executor = crate::agent::speculative::SpeculativeExecutor::new(
            self.workspace_root.clone(),
            self.config.agent.max_parallel_tools,
            self.config.agent.speculative_execution,
            self.config.agent.parallel_tools,
        );
        tracing::info!(
            provider = %self.config.provider.default,
            model = %self.config.provider.model,
            context_limit = self.compactor.model_token_limit(),
            kv_cache_reset = model_or_provider_changed,
            "Updated agent configuration at runtime"
        );
    }

    /// Runs a single non-streaming LLM iteration: calls completion(), collects all
    /// tool calls and usage metadata internally, then emits aggregated events.
    pub(super) async fn run_nonstreaming_iteration(
        &self,
        messages: &[Message],
        tools: &[crate::agent::provider::ToolSchema],
        options: &CompletionOptions,
        event_sender: &mpsc::UnboundedSender<AgentEvent>,
        session_id: &str,
        turn_id: usize,
    ) -> Result<(String, Vec<ToolCall>, usize, usize, usize)> {
        let mut nonstream_opts = options.clone();
        nonstream_opts.stream = false;
        let mut stream = self
            .provider
            .stream_completion(messages, tools, &nonstream_opts)
            .await?;

        let mut text = String::new();
        let mut pending_tool_calls = Vec::new();
        let mut last_prompt_tokens = 0_usize;
        let mut cumulative_completion_tokens = 0_usize;
        let mut last_cached_prompt_tokens = 0_usize;

        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(StreamChunk::Delta(delta)) => {
                    text.push_str(&delta);
                }
                Ok(StreamChunk::ToolCallProgress { .. }) => {}
                Ok(StreamChunk::ToolCallChunk(tc)) => {
                    pending_tool_calls.push(tc);
                }
                Ok(StreamChunk::Usage {
                    prompt_tokens,
                    completion_tokens,
                    cached_prompt_tokens,
                }) => {
                    if prompt_tokens > 0 {
                        last_prompt_tokens = prompt_tokens;
                        last_cached_prompt_tokens = cached_prompt_tokens;
                    } else if cached_prompt_tokens > 0 {
                        last_cached_prompt_tokens = cached_prompt_tokens;
                    }
                    cumulative_completion_tokens += completion_tokens;
                }
                Ok(StreamChunk::Done) => {
                    break;
                }
                Err(e) => {
                    let err_str = e.to_string().to_lowercase();
                    if (!text.is_empty() || !pending_tool_calls.is_empty())
                        && err_str.contains("stream ended")
                    {
                        break;
                    }
                    return Err(e);
                }
            }
        }

        // Demultiplex <thought>/<think> blocks into ThinkingDelta vs StreamDelta
        let mut splitter = crate::agent::prompt::ThoughtStreamSplitter::new();
        let mut segments = splitter.push(&text);
        segments.extend(splitter.flush());
        for seg in segments {
            let ev = match seg {
                crate::agent::prompt::ThoughtSegment::Thinking(d) => {
                    AgentEvent::ThinkingDelta { turn_id, delta: d }
                }
                crate::agent::prompt::ThoughtSegment::Content(d) => {
                    AgentEvent::StreamDelta { turn_id, delta: d }
                }
            };
            let _ = self.session_store.append_event(session_id, &ev);
            let _ = event_sender.send(ev);
        }

        // Emit ToolCall events for each detected tool call.
        for tc in &pending_tool_calls {
            let call_event = AgentEvent::ToolCall {
                turn_id,
                tool_id: tc.id.clone(),
                tool: tc.name.clone(),
                args: tc.arguments.clone(),
            };
            let _ = self.session_store.append_event(session_id, &call_event);
            let _ = event_sender.send(call_event);
        }

        Ok((
            text,
            pending_tool_calls,
            last_prompt_tokens,
            cumulative_completion_tokens,
            last_cached_prompt_tokens,
        ))
    }

    /// Prunes conversation message history progressively via CAPC KV-cache-aware 4-tier auto-compaction,
    /// or deduplicates repetitive file reads/diagnostics in the uncached suffix.
    pub fn prune_context(&mut self) -> Option<crate::context::auto_compact::CompactionMetrics> {
        self.kv_watermark_idx = self.kv_watermark_idx.min(self.messages.len());

        // 0. Tier-3 Degenerate Marathon-Thinking Offload + Ski-Rental `clear_thinking` Break-Even:
        // Offload repetitive looping thoughts on uncached assistant turns, then evaluate provider-exact
        // Ski-Rental break-even before stripping older historical reasoning blocks.
        let pricing =
            crate::context::budget::lazy_sweep::ProviderPricingProfile::from_provider_and_model(
                &self.config.provider.default,
                &self.config.provider.model,
            );
        for msg in self.messages.iter_mut().skip(self.kv_watermark_idx) {
            if msg.role == crate::agent::types::Role::Assistant {
                if let Some(ref thought) = msg.reasoning_content {
                    if let Some((compact, _)) =
                        self.economy_loop_guard.offload_degenerate_thinking(thought)
                    {
                        msg.reasoning_content = Some(compact);
                    }
                }
            }
        }
        let hist_reasoning_toks: usize = self
            .messages
            .iter()
            .skip(self.kv_watermark_idx)
            .rev()
            .skip(2)
            .filter_map(|m| m.reasoning_content.as_deref())
            .map(crate::context::compressor::ContextCompressor::count_tokens_fast)
            .sum();
        let suffix_toks: usize = self
            .messages
            .iter()
            .skip(self.kv_watermark_idx)
            .map(|m| crate::context::compressor::ContextCompressor::count_tokens_fast(&m.content))
            .sum();
        if crate::context::budget::lazy_sweep::evaluate_clear_thinking_breakeven(
            &pricing,
            hist_reasoning_toks,
            suffix_toks,
            6.0,
        )
        .should_clear_thinking
        {
            crate::context::budget::auto_compact::AutoCompactor::strip_older_reasoning_from(
                &mut self.messages,
                self.kv_watermark_idx,
            );
        }

        // 0b. Cache-Safe Multimodal Image Tiering: offload older uncached Base64 screenshots into
        //     CcrCache while preserving the most recent image frame verbatim at the tail (0 KV busts).
        let media_metrics = crate::context::budget::ssa::tier_older_media_frames(
            &mut self.messages,
            self.kv_watermark_idx,
            1,
        );
        if media_metrics.frames_offloaded > 0 {
            self.turn_pruned_tokens_saved.fetch_add(
                media_metrics.bytes_reclaimed / 4,
                std::sync::atomic::Ordering::Relaxed,
            );
        }

        if self.messages.len() <= CONTEXT_MIN_PRESERVED_MESSAGES {
            return None;
        }

        // 1. Deduplicate identical file reads and repetitive compiler checks ONLY above `kv_watermark_idx`
        crate::context::dedup::ObservationDeduplicator::deduplicate_messages_from(
            &mut self.messages,
            self.kv_watermark_idx,
        );

        // 1b. Decoupled Mark-vs-Sweep Online Ski-Rental (`LazySweep`) over SSA-killed & older dead
        //     tool results — keeps frozen prefix immutable until accumulated rent crosses `P_buy(i*)`.
        let (tokens_now, limit_now, util_now) = self.compactor.peek_utilization(&self.messages);
        let protect_tail_from = self
            .messages
            .len()
            .saturating_sub(CONTEXT_MIN_PRESERVED_MESSAGES.max(4));
        let spans: Vec<crate::context::budget::lazy_sweep::SweepSpan> = self
            .messages
            .iter()
            .enumerate()
            .map(|(idx, m)| {
                let toks =
                    crate::context::compressor::ContextCompressor::count_tokens_fast(&m.content);
                let is_tool = m.role == crate::agent::types::Role::Tool
                    && toks >= 140
                    && !m.content.starts_with("[LIVE_ALIAS:")
                    && !m.content.starts_with("[LAZY_SWEEP_STUB")
                    && !m.content.starts_with("[LATTICE_QUARANTINED");
                let ssa_killed = self.ssa_liveness.is_killed(idx);
                let is_pinned_base = self.ssa_liveness.is_delta_pinned_base(idx);
                let marked_dead = idx < protect_tail_from
                    && !is_pinned_base
                    && (ssa_killed || (is_tool && util_now >= 0.45));
                crate::context::budget::lazy_sweep::SweepSpan {
                    msg_index: idx,
                    tokens: toks,
                    marked_dead,
                    ssa_killed,
                    is_stubbable_tool: is_tool,
                    blendable: false,
                }
            })
            .collect();
        let effective_win = ((limit_now as f64) * 0.55) as usize;
        let usable_win = ((limit_now as f64) * 0.92) as usize;
        let sweep_dec =
            self.lazy_sweep
                .evaluate(&spans, &pricing, tokens_now, effective_win, usable_win);
        if sweep_dec.should_sweep {
            let targets = crate::context::budget::lazy_sweep::filter_protocol_safe_sweep_targets(
                sweep_dec.cut_index,
                &spans,
            );
            let mut swept_saved = 0usize;
            for idx in targets {
                if let Some(msg) = self.messages.get_mut(idx) {
                    let old_toks = crate::context::compressor::ContextCompressor::count_tokens_fast(
                        &msg.content,
                    );
                    let ccr_id = crate::context::budget::ccr_cache::CcrCache::store(&msg.content);
                    let tname = msg.tool_name.as_deref().unwrap_or("tool");
                    let reason_tag = if self.ssa_liveness.is_killed(idx) {
                        "superseded"
                    } else {
                        "offloaded"
                    };
                    let stub = format!(
                        "[LAZY_SWEEP_STUB tool=\"{tname}\" status={reason_tag} orig_tok={old_toks} ccr_id={ccr_id} — call retrieve_observation(id=\"{ccr_id}\") if verbatim output is needed]"
                    );
                    let new_toks =
                        crate::context::compressor::ContextCompressor::count_tokens_fast(&stub);
                    if new_toks < old_toks {
                        swept_saved = swept_saved.saturating_add(old_toks - new_toks);
                        self.lazy_sweep.observe_stub_tokens(new_toks);
                        msg.content = stub;
                        self.ssa_liveness.mark_physically_swept(idx);
                    }
                }
            }
            if swept_saved > 0 {
                self.kv_watermark_idx = self.kv_watermark_idx.min(sweep_dec.cut_index);
                self.context_chunk_cache
                    .invalidate_prefix_anchors_from(self.kv_watermark_idx);
                self.turn_pruned_tokens_saved
                    .fetch_add(swept_saved, std::sync::atomic::Ordering::Relaxed);
                tracing::debug!(
                    cut = sweep_dec.cut_index,
                    saved_tokens = swept_saved,
                    reason = ?sweep_dec.reason,
                    "LazySweep Ski-Rental reclaimed dead context spans"
                );
            }
        }
        self.lazy_sweep
            .observe_turn_feedback(self.ssa_liveness.true_page_fault_count(), util_now);

        // 2. Emit PreCompact strictly BEFORE compaction mutates or drops conversation tokens
        let (tokens_before_compact, _, utilization_ratio) =
            self.compactor.peek_utilization(&self.messages);
        if tokens_before_compact > self.compactor.effective_tier1_threshold() {
            let _ = self
                .lifecycle_bus
                .emit(&crate::agent::lifecycle::LifecycleEvent::PreCompact {
                    workspace_root: &self.workspace_root,
                    session_id: &self.session_id,
                    turn_id: self.current_turn_id,
                    utilization_ratio,
                    tokens_before: tokens_before_compact,
                    anchor: self.compactor.anchor(),
                });
        }

        // 3. CAPC KV-cache break-even 4-tier progressive auto-compaction
        let prev_wm = self.kv_watermark_idx;
        let metrics = self.compactor.compact_with_kv_watermark(
            &mut self.messages,
            self.current_turn_id,
            &mut self.kv_watermark_idx,
        );
        if self.kv_watermark_idx < prev_wm {
            self.context_chunk_cache
                .invalidate_prefix_anchors_from(self.kv_watermark_idx);
        }

        if let Some(ref m) = metrics {
            let saved = m.tokens_before.saturating_sub(m.tokens_after);
            if saved > 0 {
                self.turn_pruned_tokens_saved
                    .fetch_add(saved, std::sync::atomic::Ordering::Relaxed);
            }
            self.compactor
                .write_continuity_ledger(&self.workspace_root, &self.session_id);
            let _ =
                self.lifecycle_bus
                    .emit(&crate::agent::lifecycle::LifecycleEvent::PostCompact {
                        workspace_root: &self.workspace_root,
                        session_id: &self.session_id,
                        turn_id: self.current_turn_id,
                        tier: m.tier,
                        tokens_before: m.tokens_before,
                        tokens_after: m.tokens_after,
                    });
        }

        metrics
    }

    /// Ensures that the persistent session file exists on disk and is registered in the
    /// runtime session registry. This is called lazily on the first user prompt or turn,
    /// preventing empty 0-event session files when the user exits from the welcome screen.
    pub fn ensure_session_persisted(&mut self) -> Result<()> {
        if !self.session_persisted {
            let session_file = self
                .session_store
                .init_session_file(&self.session_id, &self.workspace_root)?;
            self._active_guard = crate::logging::register_active_session(
                &self.session_id,
                &self.workspace_root,
                &self.config.provider.default,
                &self.config.provider.model,
                &session_file,
            )
            .ok();
            self.session_persisted = true;
            tracing::info!(session_id = %self.session_id, "Initialized persistent session file on first prompt");
        }
        Ok(())
    }

    /// Removes the session file if it only contains the initial header line (<= 1 non-empty line).
    pub(super) fn cleanup_empty_session_file(&self) {
        if self.session_persisted {
            let _ = self.session_store.flush_buffered();
            let path = self.session_store.session_file_path(&self.session_id);
            if let Ok(content) = std::fs::read_to_string(&path) {
                let non_empty_lines = content.lines().filter(|l| !l.trim().is_empty()).count();
                if non_empty_lines <= 1 {
                    let _ = std::fs::remove_file(&path);
                    tracing::debug!(path = %path.display(), "Cleaned up placeholder session file");
                }
            }
        }
    }

    /// Computes a deterministic 64-bit FNV-1a content hash for workspace files up to 16 MiB
    /// so mtime-only touches with identical bytes never register as false workspace mutations.
    fn compute_file_content_hash(path: &std::path::Path, len: u64) -> u64 {
        const MAX_HASHABLE_BYTES: u64 = 16 * 1024 * 1024;
        const FNV_OFFSET: u64 = 0xcbf29ce484222325;
        const FNV_PRIME: u64 = 0x100000001b3;

        if len > MAX_HASHABLE_BYTES {
            return FNV_OFFSET ^ len;
        }
        match std::fs::read(path) {
            Ok(bytes) => {
                let mut hash = FNV_OFFSET;
                for &b in &bytes {
                    hash ^= u64::from(b);
                    hash = hash.wrapping_mul(FNV_PRIME);
                }
                hash
            }
            Err(_) => FNV_OFFSET ^ len,
        }
    }

    /// Captures `(size_bytes, mtime_nanos, content_hash)` fingerprints for all non-gitignored workspace files
    /// (excluding `.git/` and `.minicode/`) to detect files created or mutated by scaffolders,
    /// code generators, and shell commands without hardcoding tool names or file lists.
    pub(super) fn snapshot_workspace_fingerprints(
        &self,
    ) -> std::collections::HashMap<String, (u64, u128, u64)> {
        let mut map = std::collections::HashMap::new();
        if !self.workspace_root.is_dir() {
            return map;
        }
        let ws_root = self.workspace_root.clone();
        let walker = ignore::WalkBuilder::new(&self.workspace_root)
            .hidden(false)
            .parents(false)
            .git_ignore(true)
            .git_global(false)
            .git_exclude(true)
            .require_git(false)
            .max_depth(Some(10))
            .filter_entry(move |entry| {
                if entry.path() == ws_root {
                    return true;
                }
                let name = entry.file_name().to_string_lossy();
                !(crate::context::walker::is_transient_cache_entry(&name)
                    || name == crate::constants::WORKSPACE_DIR_NAME)
            })
            .build();

        for entry in walker.flatten() {
            let path = entry.path();
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(rel) = path.strip_prefix(&self.workspace_root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.is_empty() {
                continue;
            }
            if let Ok(meta) = std::fs::metadata(path) {
                let len = meta.len();
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let content_hash = match self.turn_workspace_fingerprints.get(&rel_str) {
                    Some(&(prev_len, prev_mtime, prev_hash))
                        if prev_len == len && prev_mtime == mtime && mtime != 0 =>
                    {
                        prev_hash
                    }
                    _ => Self::compute_file_content_hash(path, len),
                };
                map.insert(rel_str, (len, mtime, content_hash));
            }
        }
        map
    }

    /// Updates `self.turn_workspace_fingerprints` for a single known relative path after `write_file`/`patch_file`.
    pub(super) fn record_single_file_fingerprint(&mut self, rel_path: &str) {
        let clean = rel_path.trim_start_matches("./").replace('\\', "/");
        let full = self.workspace_root.join(&clean);
        if let Ok(meta) = std::fs::metadata(&full) {
            if meta.is_file() {
                let len = meta.len();
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let content_hash = Self::compute_file_content_hash(&full, len);
                self.turn_workspace_fingerprints
                    .insert(clean, (len, mtime, content_hash));
            }
        } else {
            self.turn_workspace_fingerprints.remove(&clean);
        }
    }

    /// Diffs the live non-gitignored workspace files against `self.turn_workspace_fingerprints`,
    /// recording any newly created, modified, or deleted files into `turn_files_modified` and
    /// returning the slice of newly discovered paths since the previous sync.
    pub(super) fn sync_workspace_mutations(
        &mut self,
        turn_files_modified: &mut Vec<String>,
    ) -> Vec<String> {
        let current = self.snapshot_workspace_fingerprints();
        let mut newly_changed = Vec::new();

        for (rel, fp) in &current {
            let changed = match self.turn_workspace_fingerprints.get(rel) {
                None => true,
                Some(&(prev_len, _, prev_hash)) => prev_len != fp.0 || prev_hash != fp.2,
            };
            if changed {
                newly_changed.push(rel.clone());
                if !turn_files_modified.contains(rel) {
                    turn_files_modified.push(rel.clone());
                }
            }
        }

        // Detect files that existed in the baseline snapshot and were deleted on disk
        for prev_rel in self.turn_workspace_fingerprints.keys() {
            if !current.contains_key(prev_rel)
                && !self.workspace_root.join(prev_rel).exists()
                && !turn_files_modified.contains(prev_rel)
            {
                turn_files_modified.push(prev_rel.clone());
            }
        }

        newly_changed.sort();
        self.turn_workspace_fingerprints = current;
        newly_changed
    }

    /// Reconciles `turn_files_modified` at turn completion against `turn_start_fingerprints` and
    /// `self.turn_workspace_fingerprints` (the end-of-turn snapshot), pruning:
    /// 1. Transient files created mid-turn (e.g., starter template files) and deleted before turn end.
    /// 2. Files touched mid-turn whose end-of-turn size and content hash are identical to turn start.
    ///
    /// Also removes pruned transient files from `self.compactor` so `CONTINUITY.md` stays clean.
    pub(super) fn reconcile_net_turn_mutations(
        &mut self,
        turn_start_fingerprints: &std::collections::HashMap<String, (u64, u128, u64)>,
        turn_files_modified: &mut Vec<String>,
    ) {
        if turn_files_modified.is_empty() {
            return;
        }
        let mut net_modified = Vec::with_capacity(turn_files_modified.len());
        let mut pruned_transient = Vec::new();
        let mut seen = std::collections::HashSet::with_capacity(turn_files_modified.len());

        for raw in turn_files_modified.iter() {
            let norm = raw.trim().trim_start_matches("./").replace('\\', "/");
            if norm.is_empty() || !seen.insert(norm.clone()) {
                continue;
            }
            let full_path = self.workspace_root.join(&norm);
            let exists_now = full_path.is_file();
            match (exists_now, turn_start_fingerprints.get(&norm)) {
                (false, None) => {
                    // Created and deleted within the same turn: net no-op
                    pruned_transient.push(norm);
                }
                (true, Some(&(start_len, _, start_hash))) => {
                    let unchanged = match self.turn_workspace_fingerprints.get(&norm) {
                        Some(&(end_len, _, end_hash)) => {
                            start_len == end_len && start_hash == end_hash
                        }
                        None => full_path.metadata().is_ok_and(|meta| {
                            meta.len() == start_len
                                && Self::compute_file_content_hash(&full_path, meta.len())
                                    == start_hash
                        }),
                    };
                    if !unchanged {
                        net_modified.push(norm);
                    }
                }
                _ => {
                    // Either newly created and still present, or pre-existing and deleted/modified
                    net_modified.push(norm);
                }
            }
        }

        if !pruned_transient.is_empty() {
            self.compactor.prune_transient_files(&pruned_transient);
        }
        *turn_files_modified = net_modified;
    }

    /// Returns the full set of available tool names across built-in categories and connected MCP servers.
    pub(super) fn collect_available_tool_set(
        mcp_tools_by_server: &std::collections::HashMap<
            String,
            Vec<crate::agent::provider::ToolSchema>,
        >,
    ) -> std::collections::HashSet<String> {
        static BASE_REGISTERED_TOOLS: std::sync::OnceLock<std::collections::HashSet<String>> =
            std::sync::OnceLock::new();
        let base = BASE_REGISTERED_TOOLS.get_or_init(|| {
            let mut set = std::collections::HashSet::new();
            for s in crate::tools::category::get_core_schemas() {
                set.insert(s.name);
            }
            for cat in crate::tools::category::ToolCategory::ALL {
                for s in cat.get_schemas() {
                    set.insert(s.name);
                }
            }
            for s in crate::tools::registry::context_tools::graph::get_schemas() {
                set.insert(s.name);
            }
            set
        });
        let mut out = base.clone();
        for schemas in mcp_tools_by_server.values() {
            for s in schemas {
                out.insert(s.name.clone());
            }
        }
        out
    }

    /// Computes the continuous unified capacity envelope for the currently active model from
    /// live context-window and parameter telemetry (single algorithm for every model scale).
    pub(super) fn current_capacity_model(&self) -> crate::context::budget::ContextCapacityModel {
        let param_billions = self.cached_live_param_billions.or_else(|| {
            crate::agent::models::parse_parameter_billions_from_tag(&self.config.provider.model)
        });
        crate::context::budget::ContextCapacityModel::from_telemetry(
            self.compactor.model_token_limit(),
            param_billions,
        )
    }

    /// Rebuilds, projects under unified continuous capacity, and deterministically sorts the active tool schema list.
    pub(super) fn rebuild_active_tools(
        &self,
        user_prompt: &str,
        active_categories: &std::collections::HashSet<crate::tools::category::ToolCategory>,
        mcp_tools_by_server: &std::collections::HashMap<
            String,
            Vec<crate::agent::provider::ToolSchema>,
        >,
        active_mcp_servers: &std::collections::HashSet<String>,
        active_tool_names: &std::collections::HashSet<String>,
    ) -> Vec<crate::agent::provider::ToolSchema> {
        // Plan Lifecycle Liveness Promotion & Skill-Allowed Tool Promotion:
        // Keep explicit `active_tool_names` (`activate_tools(select:...)`) unconditional, while
        // routing opportunistic auto-promotions through `auto_promoted_tools` so `Dynamic` mode
        // honors `DEFAULT_DYNAMIC_TOOL_BUDGET` (~18–25 razor-sharp tools) without prompt dilution.
        let mut auto_promoted_tools: Vec<String> = Vec::new();
        let mut goldilocks_ready: Vec<String> = Vec::new();
        let mut push_auto = |name: String| {
            if !active_tool_names.contains(&name) && !auto_promoted_tools.contains(&name) {
                auto_promoted_tools.push(name);
            }
        };
        let is_meta =
            crate::context::search::intent_filter::IntentClassifier::is_meta_introspection_query(
                user_prompt,
            );
        if !is_meta {
            // 1. Highest priority: ToolLattice Goldilocks + 256-D SemanticConcept + OnlineToolAligner +
            //    Horn ReadyFrontier query-matched tools occupy the top `priority_auto` slots first.
            let goldilocks_cap =
                if self.config.agent.tool_mode == crate::config::ToolFilterMode::Goldilocks {
                    5
                } else {
                    4
                };
            let goldilocks = self.tool_lattice.select_goldilocks_promotions_readonly(
                user_prompt,
                goldilocks_cap,
                self.compactor.model_token_limit(),
            );
            goldilocks_ready = goldilocks.ready_tools.clone();
            for ready_tool in goldilocks.ready_tools {
                push_auto(ready_tool);
            }
            // 2. Plan Lifecycle & Workspace Liveness Promotions
            if crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root)
                .has_active_plan()
            {
                push_auto("archive_plan".to_string());
                push_auto("power_verify".to_string());
                push_auto("power_review".to_string());
            }
            if crate::agent::orchestrator::WorkflowRouter::project_manifest(&self.workspace_root)
                .is_none()
            {
                push_auto("kit_stack_add".to_string());
                push_auto("kit_stack_list".to_string());
            }
            // Auto-promote `project_brain` when the workspace has a `BRAIN.md` or `brain/pages/`
            // (zero schema token cost in workspaces that have not opted into Project Brain)
            if crate::context::memory::brain::ProjectBrain::is_initialized(&self.workspace_root) {
                push_auto("project_brain".to_string());
            }
            // 3. Auto-promote `allowed_tools` declared in frontmatter of BM25F-matched active skills
            //    AND sticky `session_active_skills` (preserving tool availability on follow-ups like "fix line 42")
            let vstore = crate::vault::store::VaultStore::new(&self.workspace_root);
            for skill_tool in vstore.collect_active_skill_allowed_tools(
                Some(user_prompt),
                None,
                &Vec::<String>::new(),
            ) {
                push_auto(skill_tool);
            }
            if !self.session_active_skills.is_empty() {
                for sticky_tool in
                    vstore.collect_allowed_tools_for_skill_names(&self.session_active_skills)
                {
                    push_auto(sticky_tool);
                }
            }
        }

        let mut tools = crate::tools::category::assemble_active_tools_budgeted(
            self.config.agent.tool_mode,
            user_prompt,
            active_categories,
            mcp_tools_by_server,
            active_mcp_servers,
            active_tool_names,
            &auto_promoted_tools,
        );

        // Beta-Bernoulli Bayesian Circuit Breaker: deprioritize repeatedly failing non-core tools
        // unless explicitly requested via `activate_tools(select:...)`.
        tools.retain(|s| {
            crate::constants::CORE_ACTIVE_TOOL_NAMES.contains(&s.name.as_str())
                || active_tool_names.contains(&s.name)
                || !self.tool_lattice.is_circuit_open(&s.name)
        });

        let mut protected_names = active_tool_names.clone();
        for name in auto_promoted_tools {
            protected_names.insert(name);
        }

        // MiniEconomy: experience-driven pruning of cold non-essential tool schemas
        let (pruned_names, est_saved) =
            crate::context::budget::economy::MiniEconomy::prune_inactive_schemas(
                &self.workspace_root,
                &mut tools,
                &protected_names,
            );
        self.turn_pruned_tools_count
            .store(pruned_names.len(), std::sync::atomic::Ordering::Relaxed);
        self.turn_pruned_tokens_saved
            .store(est_saved, std::sync::atomic::Ordering::Relaxed);
        if !pruned_names.is_empty() {
            tracing::debug!(
                pruned_count = pruned_names.len(),
                est_tokens_saved = est_saved,
                pruned = %pruned_names.join(","),
                "MiniEconomy pruned cold inactive tool schemas"
            );
        }

        let active_caveman_level = if self.config.agent.caveman_mode {
            crate::agent::caveman::CavemanLevel::from_str_active(&self.config.agent.caveman_level)
        } else {
            crate::agent::caveman::read_flag_safe(&crate::agent::caveman::default_flag_path(
                &self.workspace_root,
            ))
            .unwrap_or(crate::agent::caveman::CavemanLevel::Off)
        };

        // Unified continuous capacity projection (zero LLM/SLM fork; no-op at frontier capacity >= 0.85
        // or when the user explicitly selected `ToolFilterMode::Full`).
        let capacity = self.current_capacity_model();
        if self.config.agent.tool_mode != crate::config::ToolFilterMode::Full
            && capacity.capacity_factor < 0.85
        {
            tools = crate::tools::category::project_tools_for_capacity(
                tools,
                capacity,
                &goldilocks_ready,
                active_tool_names,
            );
        } else if self.config.agent.compact_tool_schemas || active_caveman_level.is_enabled() {
            tools =
                crate::context::budget::headroom::CacheAligner::compact_tool_schemas_for_pressure(
                    &tools,
                    active_caveman_level,
                );
        } else if !mcp_tools_by_server.is_empty()
            || !matches!(
                self.config.agent.tool_mode,
                crate::config::ToolFilterMode::Dynamic
                    | crate::config::ToolFilterMode::Goldilocks
                    | crate::config::ToolFilterMode::CoreOnly
            )
        {
            crate::context::budget::headroom::CacheAligner::normalize_tool_schemas(&mut tools);
        } else {
            tools.sort_by(|a, b| a.name.cmp(&b.name));
        }
        tools
    }

    /// Counts the token usage of `self.messages` in $O(1)$ per cached message via `MessageMeta`.
    pub(super) fn count_current_context_tokens(&self) -> usize {
        crate::context::compressor::ContextCompressor::default_safe()
            .count_messages_tokens(&self.messages)
    }

    /// Resets the conversation history and allocates a fresh, unpersisted session ID.
    pub fn reset_session(&mut self) {
        self.cleanup_empty_session_file();
        self.messages.clear();
        self.kv_watermark_idx = 0;
        self.prefix_ledger.reset();
        self.context_chunk_cache.clear_all_prefix_anchors();
        self.zone0_aligner.reset();
        self.lazy_sweep.reset();
        self.ssa_liveness.clear();
        self.engram_boilerplate.clear();
        self.pending_asks_backstop.clear();
        self.last_provider_call_at = None;
        self.current_turn_id = 0;
        self.cumulative_tokens_used = 0;
        self.session_id = self.session_store.generate_session_id();
        crate::context::budget::economy::MiniEconomy::set_active_session_id(&self.session_id);
        self.session_persisted = false;
        self.last_seen_swarm_msg_id = None;
        if let Ok(mut guard) = self.last_emitted_plan_sig.lock() {
            *guard = None;
        }
        self.session_active_categories.clear();
        self.session_active_mcp_servers.clear();
        self.session_active_tool_names.clear();
        self.session_active_skills.clear();
        self.session_tool_order.clear();
        self.session_emitted_ui_warehouse_sig = None;
        self.last_human_prompt = None;
        self.cached_static_system_prompt = None;
        self.cached_prompt_modes = None;
        self.fetch_tracker.clear();
        self.economy_loop_guard.reset();
        self.turn_command_tracker.reset();
        self.turn_mistake_tracker.reset();
        self.last_reflection_turn_id = None;
        self.turn_pruned_tools_count
            .store(0, std::sync::atomic::Ordering::Relaxed);
        self.turn_pruned_tokens_saved
            .store(0, std::sync::atomic::Ordering::Relaxed);
        self._active_guard = None;
        crate::context::budget::ccr_cache::reclaim_idle_heap();
        tracing::info!(session_id = %self.session_id, "Reset to fresh lazy session");
    }

    /// Extracts multimodal `ImageAttachment`s from `<attached_images>` blocks (`[img 1]`, `[img 2]`)
    /// or image paths referenced in the user's prompt.
    pub(super) fn extract_user_image_attachments(
        user_prompt: &str,
        workspace_root: &std::path::Path,
    ) -> Vec<crate::agent::types::ImageAttachment> {
        const IMAGE_EXTENSIONS: &[&str] = &[".png", ".jpg", ".jpeg", ".gif", ".webp"];
        let mut attachments = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for token in user_prompt.split_whitespace() {
            // Match `path="..."` from `<attached_images>` or direct/`@`-mentioned `.png/.jpg/.jpeg/.gif/.webp` paths
            let raw = if let Some(rest) = token.strip_prefix("path=\"") {
                rest.trim_end_matches('"')
            } else {
                token
                    .trim_matches(|c: char| {
                        matches!(
                            c,
                            '`' | '\'' | '"' | '(' | ')' | '[' | ']' | ',' | ';' | ':' | '<' | '>'
                        )
                    })
                    .trim_start_matches('@')
            };

            if raw.is_empty() {
                continue;
            }
            let lower = raw.to_lowercase();
            if !IMAGE_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
                continue;
            }

            let candidate = std::path::Path::new(raw);
            let resolved = if candidate.is_absolute() {
                candidate.to_path_buf()
            } else {
                workspace_root.join(candidate)
            };

            if resolved.is_file() && seen.insert(resolved.clone()) {
                if let Some(att) = crate::agent::types::ImageAttachment::from_path(&resolved) {
                    attachments.push(att);
                    if attachments.len() >= 6 {
                        break;
                    }
                }
            }
        }

        attachments
    }

    /// Detects high-intensity autonomous execution cues (`ultrawork`, `ulw`, `ultrathink`, `do not stop until`)
    /// in the user prompt without requiring a manual `/command`, while ignoring meta-introspection
    /// questions and quoted mentions (e.g. `"what does ultrawork do?"`).
    pub(crate) fn detect_ultrawork_intent(user_prompt: &str) -> bool {
        if crate::context::search::intent_filter::IntentClassifier::is_meta_introspection_query(
            user_prompt,
        ) {
            return false;
        }
        let trimmed = user_prompt.trim();
        let lower_raw = trimmed.to_lowercase();
        let is_interrogative_about = lower_raw.ends_with('?')
            && [
                "what ",
                "how ",
                "why ",
                "explain ",
                "describe ",
                "does ",
                "is ",
                "tell me about ",
            ]
            .iter()
            .any(|p| lower_raw.starts_with(p));
        if is_interrogative_about {
            return false;
        }

        // Strip quoted spans (`"..."`, `'...'`, `` `...` ``) so quoted mentions don't trigger mode switch
        let mut unquoted = String::with_capacity(lower_raw.len());
        let mut active_quote: Option<char> = None;
        for ch in lower_raw.chars() {
            match active_quote {
                Some(q) if ch == q => {
                    active_quote = None;
                    unquoted.push(' ');
                }
                Some(_) => {}
                None if matches!(ch, '"' | '`' | '\'') => {
                    // Only treat `'` as quote opener if preceded by whitespace or start of string (not `don't`)
                    if ch == '\''
                        && unquoted
                            .chars()
                            .last()
                            .is_some_and(|prev| prev.is_alphabetic())
                    {
                        unquoted.push(ch);
                    } else {
                        active_quote = Some(ch);
                        unquoted.push(' ');
                    }
                }
                None => unquoted.push(ch),
            }
        }

        if unquoted.contains("ultrawork")
            || unquoted.contains("ultrathink")
            || unquoted.contains("do not stop until")
            || unquoted.contains("don't stop until")
        {
            return true;
        }
        unquoted
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|tok| tok == "ulw")
    }

    /// Reconstructs the agent conversation history, turn counter, and working set
    /// from a sequence of recorded `AgentEvent`s loaded from session persistence.
    pub fn hydrate_from_events(&mut self, session_id: &str, events: &[AgentEvent]) {
        if self.session_id != session_id {
            self.cleanup_empty_session_file();
        }
        self.session_id = session_id.to_string();
        self.session_persisted = true;
        let session_file = self.session_store.session_file_path(&self.session_id);
        self._active_guard = crate::logging::register_active_session(
            &self.session_id,
            &self.workspace_root,
            &self.config.provider.default,
            &self.config.provider.model,
            &session_file,
        )
        .ok();
        self.messages.clear();
        self.kv_watermark_idx = 0;
        self.prefix_ledger.reset();
        self.context_chunk_cache.clear_all_prefix_anchors();
        self.zone0_aligner.reset();
        self.lazy_sweep.reset();
        self.ssa_liveness.clear();
        self.engram_boilerplate.clear();
        self.pending_asks_backstop.clear();
        self.last_provider_call_at = None;
        self.active_working_set.clear();

        let mut current_delta = String::new();
        let mut pending_tool_calls: Vec<ToolCall> = Vec::new();
        let mut unanswered_tool_calls: Vec<(String, String)> = Vec::new();
        let mut max_turn_id: usize = 0;
        let mut total_tokens: usize = 0;
        let mut first_turn_prompt: Option<String> = None;

        let flush_incomplete_tool_batch =
            |messages: &mut Vec<Message>,
             current_delta: &mut String,
             pending_tool_calls: &mut Vec<ToolCall>,
             unanswered_tool_calls: &mut Vec<(String, String)>| {
                if !pending_tool_calls.is_empty() {
                    let clean = crate::agent::prompt::strip_thought_blocks(current_delta);
                    for tc in pending_tool_calls.iter() {
                        unanswered_tool_calls.push((tc.id.clone(), tc.name.clone()));
                    }
                    messages.push(Message::assistant_with_tools(
                        clean,
                        std::mem::take(pending_tool_calls),
                    ));
                    current_delta.clear();
                }
                for (id, name) in unanswered_tool_calls.drain(..) {
                    messages.push(Message::tool_result(
                        id,
                        name,
                        "[Tool execution interrupted before completion]".to_string(),
                    ));
                }
            };

        for event in events {
            match event {
                AgentEvent::UserPrompt {
                    turn_id, prompt, ..
                } => {
                    flush_incomplete_tool_batch(
                        &mut self.messages,
                        &mut current_delta,
                        &mut pending_tool_calls,
                        &mut unanswered_tool_calls,
                    );
                    // If there was an in-flight assistant response from previous turn, flush it
                    if !current_delta.is_empty() {
                        let clean = crate::agent::prompt::strip_thought_blocks(&current_delta);
                        self.messages.push(Message::assistant(clean));
                        current_delta.clear();
                    }
                    max_turn_id = max_turn_id.max(*turn_id);

                    if first_turn_prompt.is_none()
                        && crate::context::search::intent_filter::IntentClassifier::analyze_signal(
                            prompt, None,
                        )
                        .has_substantive_goal_intent()
                    {
                        first_turn_prompt = Some(prompt.clone());
                    }

                    self.messages.push(Message::user(prompt.clone()));
                }
                AgentEvent::StreamDelta { delta, .. } => {
                    if !unanswered_tool_calls.is_empty() {
                        flush_incomplete_tool_batch(
                            &mut self.messages,
                            &mut current_delta,
                            &mut pending_tool_calls,
                            &mut unanswered_tool_calls,
                        );
                    }
                    current_delta.push_str(delta);
                }
                AgentEvent::ToolCall {
                    tool_id,
                    tool,
                    args,
                    ..
                } => {
                    if !unanswered_tool_calls.is_empty() {
                        flush_incomplete_tool_batch(
                            &mut self.messages,
                            &mut current_delta,
                            &mut pending_tool_calls,
                            &mut unanswered_tool_calls,
                        );
                    }
                    pending_tool_calls.push(ToolCall {
                        id: tool_id.clone(),
                        name: tool.clone(),
                        arguments: args.clone(),
                    });
                    if tool == "activate_tools" {
                        let cat_arg = crate::tools::param::get_str_with_aliases(
                            args,
                            &["category", "query", "search", "tools", "tool"],
                        );
                        let extra_query = crate::tools::param::opt_str(args, "query");
                        if let Some(cat_str) = cat_arg {
                            if cat_str == "all" {
                                self.session_active_categories
                                    .extend(crate::tools::category::ToolCategory::ALL);
                            } else {
                                let has_explicit_query =
                                    extra_query.is_some_and(|q| !q.trim().is_empty());
                                let empty_mcp = std::collections::HashMap::new();
                                let search_target =
                                    extra_query.filter(|q| !q.is_empty()).unwrap_or(cat_str);
                                let matched = crate::tools::category::search_individual_tools(
                                    search_target,
                                    &empty_mcp,
                                );
                                if !(has_explicit_query && !matched.is_empty()) {
                                    for part in cat_str
                                        .split(',')
                                        .map(|s| s.trim())
                                        .filter(|s| !s.is_empty())
                                    {
                                        if let Ok(cat) =
                                            part.parse::<crate::tools::category::ToolCategory>()
                                        {
                                            self.session_active_categories.insert(cat);
                                        }
                                    }
                                }
                                for m in matched {
                                    self.session_active_tool_names.insert(m.name);
                                }
                            }
                        }
                    } else if tool == "kit_stack_add"
                        && crate::blocks::seed::ProjectStackInfo::detect(&self.workspace_root)
                            .framework
                            .is_some()
                    {
                        self.session_active_categories
                            .insert(crate::tools::category::ToolCategory::Blocks);
                        self.session_active_categories
                            .insert(crate::tools::category::ToolCategory::Web);
                        self.session_active_categories
                            .insert(crate::tools::category::ToolCategory::Dev);
                    } else if matches!(
                        tool.as_str(),
                        "vault_show"
                            | "vault_skill_show"
                            | "skill_show"
                            | "kit_skill_show"
                            | "inspect_skill"
                            | "vault_load"
                            | "kit_skill_install"
                    ) {
                        if let Some(sname) = ["name", "skill_name"]
                            .into_iter()
                            .find_map(|k| args.get(k).and_then(|v| v.as_str()))
                        {
                            let clean = crate::vault::models::sanitize_skill_name(sname);
                            if !clean.is_empty() {
                                self.session_active_skills.insert(clean);
                            }
                        }
                    }
                }
                AgentEvent::ToolResult {
                    tool_id,
                    tool,
                    output,
                    ..
                } => {
                    // Before the first tool result of a batch, flush the assistant message with tools
                    if !pending_tool_calls.is_empty() {
                        let clean = crate::agent::prompt::strip_thought_blocks(&current_delta);
                        for tc in pending_tool_calls.iter() {
                            unanswered_tool_calls.push((tc.id.clone(), tc.name.clone()));
                        }
                        self.messages.push(Message::assistant_with_tools(
                            clean,
                            std::mem::take(&mut pending_tool_calls),
                        ));
                        current_delta.clear();
                    }
                    unanswered_tool_calls.retain(|(id, _)| id != tool_id);

                    self.messages.push(Message::tool_result(
                        tool_id.clone(),
                        tool.clone(),
                        output.clone(),
                    ));
                }
                AgentEvent::FileModified { path, .. } => {
                    self.record_file_access(path);
                }
                AgentEvent::TurnEnd {
                    turn_id,
                    total_tokens_used,
                    files_modified,
                    ..
                } => {
                    flush_incomplete_tool_batch(
                        &mut self.messages,
                        &mut current_delta,
                        &mut pending_tool_calls,
                        &mut unanswered_tool_calls,
                    );
                    // If assistant produced final text, flush it
                    if !current_delta.is_empty() {
                        let clean = crate::agent::prompt::strip_thought_blocks(&current_delta);
                        self.messages.push(Message::assistant(clean));
                        current_delta.clear();
                    }
                    max_turn_id = max_turn_id.max(*turn_id);
                    total_tokens = total_tokens.saturating_add(*total_tokens_used);
                    for path in files_modified {
                        self.record_file_access(path);
                        if !path.is_empty()
                            && !self.pending_uncommitted_files.iter().any(|x| x == path)
                        {
                            self.pending_uncommitted_files.push(path.clone());
                        }
                    }
                }
                AgentEvent::GitCommit { files, .. } => {
                    self.pending_uncommitted_files
                        .retain(|p| !files.iter().any(|c| c == p));
                }
                _ => {}
            }
        }

        // Final cleanup if delta or tool calls were trailing
        flush_incomplete_tool_batch(
            &mut self.messages,
            &mut current_delta,
            &mut pending_tool_calls,
            &mut unanswered_tool_calls,
        );
        if !current_delta.is_empty() {
            let clean = crate::agent::prompt::strip_thought_blocks(&current_delta);
            self.messages.push(Message::assistant(clean));
        }

        self.current_turn_id = max_turn_id;
        self.cumulative_tokens_used = total_tokens;

        let intent_path = self
            .workspace_root
            .join(&self.config.agent.intent.persistence_file);
        if self.config.agent.intent.enabled && intent_path.exists() {
            self.intent_ledger =
                crate::context::memory::intent::IntentLedger::load_from_disk(&intent_path).ok();
        }

        if let Some(first_prompt) = first_turn_prompt {
            self.compactor.set_working_context(&first_prompt);
        }

        tracing::info!(
            session_id = %self.session_id,
            turns = self.current_turn_id,
            messages = self.messages.len(),
            working_set = self.active_working_set.len(),
            "Successfully hydrated AgentLoop from session history"
        );
    }

    /// Rolls back the agent's turn counter and truncates message history
    pub fn rollback_turn(&mut self, target_turn_id: usize, message_index: usize) {
        self.current_turn_id = target_turn_id.saturating_sub(1);
        if message_index < self.messages.len() {
            self.messages.truncate(message_index);
            self.kv_watermark_idx = self.kv_watermark_idx.min(self.messages.len());
            self.context_chunk_cache
                .invalidate_prefix_anchors_from(self.messages.len());
            tracing::info!(
                target_turn = target_turn_id,
                remaining_messages = self.messages.len(),
                "Agent conversation history rolled back"
            );
        }

        // Drop all in-flight approval senders — the conversation state that would
        // answer them no longer exists. Callers who already received ApprovalRequest
        // events will simply never receive a decision; the cancellation path handles
        // those cleanly.
        let mut guard = self
            .pending_approvals
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let count = guard.len();
        guard.clear();
        if count > 0 {
            tracing::debug!(
                cleared_approvals = count,
                "Cleared in-flight approvals during rollback"
            );
        }

        let mut inq_guard = self
            .pending_inquiries
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let inq_count = inq_guard.len();
        inq_guard.clear();
        if inq_count > 0 {
            tracing::debug!(
                cleared_inquiries = inq_count,
                "Cleared in-flight inquiries during rollback"
            );
        }
    }

    /// Removes entries whose sender half has already been dropped (e.g. host closed
    /// without responding, or turn was rolled back). Calling this at the start of
    /// each turn prevents the registry from growing unboundedly across long sessions.
    pub fn prune_stale_approvals(&self) {
        let mut guard = self
            .pending_approvals
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let before = guard.len();
        guard.retain(|_id, sender| !sender.is_closed());
        let pruned = before.saturating_sub(guard.len());
        if pruned > 0 {
            tracing::debug!(
                pruned = pruned,
                remaining = guard.len(),
                "Pruned stale approval senders from registry"
            );
        }
    }

    /// Removes inquiry entries whose sender half has already been dropped. Calling this
    /// at the start of each turn prevents the inquiry registry from growing unboundedly.
    pub fn prune_stale_inquiries(&self) {
        let mut guard = self
            .pending_inquiries
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let before = guard.len();
        guard.retain(|_id, sender| !sender.is_closed());
        let pruned = before.saturating_sub(guard.len());
        if pruned > 0 {
            tracing::debug!(
                pruned = pruned,
                remaining = guard.len(),
                "Pruned stale inquiry senders from registry"
            );
        }
    }

    /// Emits events, session records, and LLM-visible messages for a denied
    /// or cancelled tool call so function-call/result pairing stays valid.
    pub(super) fn emit_rejected_tool_result(
        &mut self,
        event_sender: &mpsc::UnboundedSender<AgentEvent>,
        turn_id: usize,
        tool_call: &ToolCall,
        reason: &str,
        turn_tool_results: &mut Vec<crate::agent::types::ToolResult>,
    ) {
        let output = format!(
            "Execution of '{}' was {}: approve via the prompt, or rerun with --yes.",
            tool_call.name, reason
        );
        let rejected = crate::agent::types::ToolResult {
            tool_id: tool_call.id.clone(),
            tool_name: tool_call.name.clone(),
            success: false,
            output: output.clone(),
            display_output: String::new(),
            duration_ms: 0,
        };
        let res_event = AgentEvent::ToolResult {
            turn_id,
            tool_id: rejected.tool_id.clone(),
            tool: rejected.tool_name.clone(),
            success: false,
            output: output.clone(),
            duration_ms: 0,
        };
        let _ = self
            .session_store
            .append_event(&self.session_id, &res_event);
        let _ = event_sender.send(res_event);
        self.messages.push(Message::tool_result(
            tool_call.id.clone(),
            tool_call.name.clone(),
            output,
        ));
        turn_tool_results.push(rejected);
    }

    /// Emits events, session records, and LLM-visible messages for an in-flight tool
    /// cancelled via Esc/Abort, preserving actual elapsed execution duration and an
    /// accurate cancellation notice (without misleading approval-prompt instructions).
    pub(super) fn emit_cancelled_tool_result(
        &mut self,
        event_sender: &mpsc::UnboundedSender<AgentEvent>,
        turn_id: usize,
        tool_call: &ToolCall,
        duration_ms: u64,
        turn_tool_results: &mut Vec<crate::agent::types::ToolResult>,
    ) {
        let output = format!(
            "Execution of '{}' was cancelled by user (Esc/Abort) after {}ms.",
            tool_call.name, duration_ms
        );
        let cancelled = crate::agent::types::ToolResult {
            tool_id: tool_call.id.clone(),
            tool_name: tool_call.name.clone(),
            success: false,
            output: output.clone(),
            display_output: String::new(),
            duration_ms,
        };
        let res_event = AgentEvent::ToolResult {
            turn_id,
            tool_id: cancelled.tool_id.clone(),
            tool: cancelled.tool_name.clone(),
            success: false,
            output: output.clone(),
            duration_ms,
        };
        let _ = self
            .session_store
            .append_event(&self.session_id, &res_event);
        let _ = event_sender.send(res_event);
        self.messages.push(Message::tool_result(
            tool_call.id.clone(),
            tool_call.name.clone(),
            output,
        ));
        turn_tool_results.push(cancelled);
    }

    /// Checks WorkingMemory for current active execution plan tasks and emits
    /// an `AgentEvent::PlanUpdated` only when the plan state has actually changed.
    pub fn emit_current_plan(
        &self,
        turn_id: Option<usize>,
        event_sender: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        let wm = crate::context::memory::working_memory::WorkingMemory::new(&self.workspace_root);
        if let Some(summary) = wm.read_active_plan_summary() {
            let sig = serde_json::to_string(&(
                &summary.phase_label,
                summary.total_tasks,
                summary.completed_tasks,
                &summary.active_task,
                &summary.tasks,
            ))
            .unwrap_or_default();
            if let Ok(mut last_sig) = self.last_emitted_plan_sig.lock() {
                if last_sig.as_deref() == Some(sig.as_str()) {
                    return;
                }
                *last_sig = Some(sig);
            }
            let event = AgentEvent::PlanUpdated {
                turn_id,
                phase_label: Some(summary.phase_label.clone()),
                total_tasks: summary.total_tasks,
                completed_tasks: summary.completed_tasks,
                active_task: summary.active_task,
                tasks: summary.tasks,
            };
            let _ = self.session_store.append_event(&self.session_id, &event);
            let _ = event_sender.send(event);
        } else {
            let mut was_non_empty = false;
            if let Ok(mut last_sig) = self.last_emitted_plan_sig.lock() {
                if last_sig.as_deref() == Some("EMPTY") {
                    return;
                }
                was_non_empty = last_sig.is_some();
                *last_sig = Some("EMPTY".to_string());
            }
            let event = AgentEvent::PlanUpdated {
                turn_id,
                phase_label: None,
                total_tasks: 0,
                completed_tasks: 0,
                active_task: None,
                tasks: Vec::new(),
            };
            if was_non_empty {
                let _ = self.session_store.append_event(&self.session_id, &event);
            }
            let _ = event_sender.send(event);
        }
    }

    /// Runs a silent, strictly bounded (max 2 tool rounds, 25s timeout, ~1K-token isolated context)
    /// Hermes-style post-turn reflection pass to author a reusable skill, record a non-obvious
    /// gotcha, or surgically patch a degraded active skill without polluting user chat output or
    /// invalidating the main conversation's KV prefix cache.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn run_post_turn_skill_reflection(
        &self,
        turn_id: usize,
        reason: &crate::agent::continual_learning::ReflectionReason,
        task_headline: &str,
        turn_files_modified: &[String],
        degraded_skills: &[(String, crate::vault::models::SkillOutcomeStats)],
        event_sender: &mpsc::UnboundedSender<AgentEvent>,
        cancel_token: Option<&tokio_util::sync::CancellationToken>,
    ) -> usize {
        use crate::agent::provider::{CompletionOptions, StreamChunk};
        use tokio_stream::StreamExt;

        const ALLOWED_REFLECTION_TOOLS: &[&str] = &[
            "vault_search",
            "vault_show",
            "vault_eval",
            "vault_create",
            "vault_update",
            "vault_gotcha_add",
        ];
        const MAX_REFLECTION_ROUNDS: usize = 2;
        const MAX_CALLS_PER_ROUND: usize = 2;
        const REFLECTION_TIMEOUT_SECS: u64 = 25;

        let refl_tools: Vec<crate::agent::provider::ToolSchema> =
            crate::tools::registry::vault_tools::get_schemas()
                .into_iter()
                .filter(|s| ALLOWED_REFLECTION_TOOLS.contains(&s.name.as_str()))
                .collect();

        let active_skills: Vec<String> = self.session_active_skills.iter().cloned().collect();
        let digest = self.turn_mistake_tracker.format_reflection_digest();
        let prompt = crate::agent::continual_learning::build_skill_reflection_prompt_for_workspace(
            &self.workspace_root,
            reason,
            task_headline,
            turn_files_modified,
            &digest,
            &active_skills,
            degraded_skills,
        );

        let mut refl_messages = vec![Message::user(prompt)];
        let mut refl_options = CompletionOptions {
            model: self.config.provider.model.clone(),
            temperature: 0.15,
            max_tokens: 1_200,
            system_instruction: Some(
                "You are minicode's silent Hermes Continual Skill Evolution reviewer. \
                 Preserve high signal-to-noise: only create/patch a skill or record a gotcha \
                 when genuinely reusable across future sessions. Never echo the user's answer \
                 or include secrets. Reply `NO_SKILL_UPDATE` when nothing merits saving."
                    .to_string(),
            ),
            thinking_budget: self
                .config
                .provider
                .effective_thinking_budget()
                .map(|b| b.min(1_024)),
            reasoning_effort: Some("low".to_string()),
            prompt_cache_key: None,
            stream: true,
        };
        if !self.config.agent.streaming {
            refl_options.stream = false;
        }

        let work = async {
            let mut saved_count = 0usize;
            for _round in 0..MAX_REFLECTION_ROUNDS {
                let mut stream = match self
                    .provider
                    .stream_completion(&refl_messages, &refl_tools, &refl_options)
                    .await
                {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::debug!(error = %e, "Skipped post-turn skill reflection (provider unavailable)");
                        break;
                    }
                };

                let mut text = String::new();
                let mut pending_calls: Vec<ToolCall> = Vec::new();
                while let Some(chunk) = stream.next().await {
                    match chunk {
                        Ok(StreamChunk::Delta(d)) => text.push_str(&d),
                        Ok(StreamChunk::ToolCallChunk(tc)) => pending_calls.push(tc),
                        Ok(
                            StreamChunk::ToolCallProgress { .. }
                            | StreamChunk::Usage { .. }
                            | StreamChunk::Done,
                        ) => {}
                        Err(e) => {
                            tracing::debug!(error = %e, "Post-turn skill reflection stream ended early");
                            break;
                        }
                    }
                }

                let clean_text = crate::agent::prompt::strip_thought_blocks(&text);
                if pending_calls.is_empty() || clean_text.contains("NO_SKILL_UPDATE") {
                    break;
                }

                let capped_calls: Vec<ToolCall> = pending_calls
                    .into_iter()
                    .filter(|tc| ALLOWED_REFLECTION_TOOLS.contains(&tc.name.as_str()))
                    .take(MAX_CALLS_PER_ROUND)
                    .collect();
                if capped_calls.is_empty() {
                    break;
                }

                refl_messages.push(Message::assistant_with_tools(
                    clean_text,
                    capped_calls.clone(),
                ));

                let mut executed_mutating = false;
                for tc in capped_calls {
                    let result_str = match crate::tools::registry::vault_tools::dispatch(
                        &tc.name,
                        &tc.arguments,
                        &self.workspace_root,
                    )
                    .await
                    {
                        Some(Ok(out)) => {
                            if crate::tools::registry::vault_tools::is_knowledge_authoring_tool(
                                &tc.name,
                            ) {
                                executed_mutating = true;
                                saved_count += 1;
                                let (skills, detail) = if tc.name == "vault_gotcha_add" {
                                    let (badges, summary) =
                                        super::tool_finalize::format_gotcha_skill_activity(
                                            &tc.arguments,
                                        );
                                    let det = match summary {
                                        Some(s) => format!("Hermes reflection: {s}"),
                                        None => {
                                            format!("Hermes post-turn reflection ({})", tc.name)
                                        }
                                    };
                                    (badges, det)
                                } else {
                                    let target = tc
                                        .arguments
                                        .get("name")
                                        .or_else(|| tc.arguments.get("trigger"))
                                        .and_then(|v| v.as_str())
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or(tc.name.as_str())
                                        .to_string();
                                    (
                                        vec![target],
                                        format!("Hermes post-turn reflection ({})", tc.name),
                                    )
                                };
                                let toast_label =
                                    skills.first().cloned().unwrap_or_else(|| tc.name.clone());
                                let skill_event = AgentEvent::SkillActivity {
                                    turn_id,
                                    action: "saved".to_string(),
                                    skills,
                                    detail: Some(detail),
                                };
                                let _ = self
                                    .session_store
                                    .append_event(&self.session_id, &skill_event);
                                let _ = event_sender.send(skill_event);
                                let _ = event_sender.send(AgentEvent::Heartbeat {
                                    turn_id: Some(turn_id),
                                    timestamp: chrono::Utc::now().to_rfc3339(),
                                    status: format!(
                                        "toast:skill\tSelf-Improved Knowledge\tSaved `{}` via {}",
                                        toast_label, tc.name
                                    ),
                                });
                            }
                            out
                        }
                        Some(Err(e)) => format!("Error: {}", e),
                        None => format!("Tool `{}` is unavailable in reflection mode.", tc.name),
                    };
                    refl_messages.push(Message::tool_result(tc.id, tc.name, result_str));
                }

                // If we already wrote/updated knowledge this round, stop cleanly
                if executed_mutating {
                    break;
                }
            }
            saved_count
        };

        let timed = tokio::time::timeout(
            std::time::Duration::from_secs(REFLECTION_TIMEOUT_SECS),
            work,
        );
        let saved = if let Some(cancel) = cancel_token {
            tokio::select! {
                res = timed => res.unwrap_or(0),
                _ = cancel.cancelled() => 0,
            }
        } else {
            timed.await.unwrap_or(0)
        };
        if saved > 0 {
            tracing::info!(
                turn_id,
                saved,
                "Hermes post-turn skill reflection persisted updated knowledge"
            );
        }
        saved
    }
}

impl Drop for AgentLoop {
    fn drop(&mut self) {
        self.cleanup_empty_session_file();
    }
}
