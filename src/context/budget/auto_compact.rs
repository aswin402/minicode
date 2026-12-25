use crate::agent::models::get_model_context_limit;
use crate::agent::types::{Message, Role};
use crate::constants::{
    COMPACT_MAX_DECISIONS_IN_ANCHOR, COMPACT_MAX_DECISIONS_PER_TURN, COMPACT_MAX_DECISION_CHARS,
    COMPACT_MAX_ERRORS_PER_TURN, COMPACT_MAX_ERROR_CHARS, COMPACT_MAX_FILES_IN_ANCHOR,
    COMPACT_PRESERVE_RECENT_MESSAGES,
};
use crate::context::compressor::ContextCompressor;
use crate::error::Result;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Unified compaction tier configuration.
/// All threshold ratios are expressed as a fraction of the model's context window limit.
#[derive(Debug, Clone, Copy)]
pub struct CompactionConfig {
    /// Ratio that triggers Tier 1 (Observation Masking). Default: 0.60.
    pub tier1_ratio: f64,
    /// Ratio that triggers Tier 2 (Turn Summarization). Default: 0.80.
    pub tier2_ratio: f64,
    /// Ratio that triggers Tier 3 (Memory Anchor + Aggressive Prune). Default: 0.95.
    pub tier3_ratio: f64,
    /// Safety headroom subtracted from warning_threshold in simple compress mode. Default: 0.15.
    pub safety_margin: f64,
}

impl Default for CompactionConfig {
    fn default() -> Self {
        use crate::constants::{
            COMPACT_TIER1_RATIO, COMPACT_TIER2_RATIO, COMPACT_TIER3_RATIO, COMPRESSOR_SAFETY_MARGIN,
        };
        Self {
            tier1_ratio: COMPACT_TIER1_RATIO,
            tier2_ratio: COMPACT_TIER2_RATIO,
            tier3_ratio: COMPACT_TIER3_RATIO,
            safety_margin: COMPRESSOR_SAFETY_MARGIN,
        }
    }
}

#[inline]
fn is_skill_payload_tool(tool_name: Option<&str>) -> bool {
    tool_name.is_some_and(|n| crate::tools::concurrency::tool_capabilities(n).is_skill_loader())
}

#[inline]
fn is_skill_unload_tool(tool_name: &str) -> bool {
    crate::tools::concurrency::tool_capabilities(tool_name).is_skill_unloader()
}

fn extract_skill_uri_from_args(args: &serde_json::Value) -> Option<String> {
    let raw_name = ["name", "skill_name"]
        .into_iter()
        .find_map(|k| args.get(k).and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let clean_name = crate::vault::models::sanitize_skill_name(raw_name);
    if clean_name.is_empty() {
        return None;
    }
    if let Some(fp) = args
        .get("file_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(format!("skill://{}#{}", clean_name, fp))
    } else {
        Some(format!("skill://{}", clean_name))
    }
}

/// Structured representation of compressed turn history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TurnSummary {
    pub turn_range: (usize, usize),
    pub files_read: Vec<String>,
    pub files_modified: Vec<String>,
    #[serde(default)]
    pub skills_used: Vec<String>,
    pub decisions: Vec<String>,
    pub errors_resolved: Vec<String>,
    pub tools_used: HashMap<String, usize>,
    #[serde(default)]
    pub ccr_id: Option<String>,
}

impl TurnSummary {
    /// Formats the summary into a clean, compact markdown block for prompt context.
    pub fn to_markdown(&self) -> String {
        let mut md = format!(
            "📋 **Context Summary (Turns {}-{})**:\n",
            self.turn_range.0, self.turn_range.1
        );

        if !self.files_read.is_empty() {
            md.push_str(&format!(
                "• **Files Read**: {}\n",
                self.files_read.join(", ")
            ));
        }

        if !self.files_modified.is_empty() {
            md.push_str(&format!(
                "• **Files Modified**: {}\n",
                self.files_modified.join(", ")
            ));
        }

        if !self.skills_used.is_empty() {
            md.push_str(&format!(
                "• **Active Skills Loaded**: {} (call `vault_show(name=\"...\")` to reload full guidelines if needed)\n",
                self.skills_used.join(", ")
            ));
        }

        if !self.decisions.is_empty() {
            md.push_str("• **Decisions & Actions**:\n");
            for d in &self.decisions {
                md.push_str(&format!("  - {}\n", d));
            }
        }

        if !self.errors_resolved.is_empty() {
            md.push_str("• **Errors Resolved**:\n");
            for e in &self.errors_resolved {
                md.push_str(&format!("  - {}\n", e));
            }
        }

        if !self.tools_used.is_empty() {
            let mut tool_strs: Vec<String> = self
                .tools_used
                .iter()
                .map(|(t, count)| format!("{t} ({count}x)"))
                .collect();
            tool_strs.sort();
            md.push_str(&format!("• **Tools Used**: {}\n", tool_strs.join(", ")));
        }

        if let Some(ref ccr) = self.ccr_id {
            md.push_str(&format!(
                "• **Lossless Turn Archive**: Call `retrieve_observation(id=\"{}\", query=\"...\")` to search or restore full pre-compaction turns.\n",
                ccr
            ));
        }

        md
    }
}

/// Rolling persistent session memory anchor injected into system prompts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct MemoryAnchor {
    pub working_context: Option<String>,
    pub key_decisions: Vec<String>,
    pub file_state: IndexMap<String, String>,
    pub unresolved_errors: Vec<String>,
    /// Deterministic ledger of all workspace files read during the session (survives compaction).
    #[serde(default)]
    pub files_read: std::collections::BTreeSet<String>,
    /// Deterministic ledger of all workspace files modified/written during the session (survives compaction).
    #[serde(default)]
    pub files_modified: std::collections::BTreeSet<String>,
    /// Deterministic ledger of `skill://<name>` URIs loaded/inspected during the session (survives compaction).
    #[serde(default)]
    pub skills_loaded: std::collections::BTreeSet<String>,
}

impl MemoryAnchor {
    /// Records a relative file path as read in the deterministic session tracker.
    pub fn record_file_read(&mut self, path: &str) {
        let clean = path.trim().trim_start_matches("./");
        if !clean.is_empty() && self.files_read.len() < 128 {
            self.files_read.insert(clean.to_string());
        }
    }

    /// Records a relative file path as modified in the deterministic session tracker.
    pub fn record_file_modified(&mut self, path: &str) {
        let clean = path.trim().trim_start_matches("./");
        if !clean.is_empty() && self.files_modified.len() < 128 {
            self.files_modified.insert(clean.to_string());
            self.file_state
                .insert(clean.to_string(), "modified".to_string());
            if self.file_state.len() > COMPACT_MAX_FILES_IN_ANCHOR {
                self.file_state.shift_remove_index(0);
            }
        }
    }

    /// Removes transient paths (e.g., starter template files created and deleted within the same turn)
    /// from session file ledgers so `CONTINUITY.md` only tracks net workspace artifacts.
    pub fn prune_transient_files(&mut self, paths: &[String]) {
        for raw in paths {
            let clean = raw.trim().trim_start_matches("./");
            if !clean.is_empty() {
                self.files_modified.remove(clean);
                self.files_read.remove(clean);
                self.file_state.shift_remove(clean);
            }
        }
    }

    /// Records a key architectural decision or milestone into the persistent session anchor.
    pub fn record_decision(&mut self, decision: &str) {
        let clean = decision.trim();
        if clean.is_empty() {
            return;
        }
        let clamped = crate::utils::strings::truncate_chars(clean, 220).to_string();
        if !self.key_decisions.iter().any(|d| d == &clamped) {
            if self.key_decisions.len() >= COMPACT_MAX_DECISIONS_IN_ANCHOR {
                self.key_decisions.remove(0);
            }
            self.key_decisions.push(clamped);
        }
    }

    /// Records a `skill://<name>` URI as active in the deterministic session anchor.
    pub fn record_skill_loaded(&mut self, skill_uri: &str) {
        let clean = skill_uri.trim();
        if !clean.is_empty() && self.skills_loaded.len() < 64 {
            self.skills_loaded.insert(clean.to_string());
        }
    }

    /// Removes a `skill://<name>` URI (and any `#file_path` sub-resources) when unloaded/deleted.
    pub fn remove_skill_loaded(&mut self, skill_name: &str) {
        let clean = crate::vault::models::sanitize_skill_name(skill_name);
        if clean.is_empty() {
            return;
        }
        let base_uri = format!("skill://{}", clean);
        let prefix = format!("skill://{}#", clean);
        self.skills_loaded
            .retain(|u| u != &base_uri && !u.starts_with(&prefix));
    }

    /// Renders the anchor into a system prompt section if non-empty.
    pub fn to_prompt_block(&self) -> String {
        if self.working_context.is_none()
            && self.key_decisions.is_empty()
            && self.file_state.is_empty()
            && self.unresolved_errors.is_empty()
            && self.files_read.is_empty()
            && self.files_modified.is_empty()
            && self.skills_loaded.is_empty()
        {
            return String::new();
        }

        let mut block = String::from("\n# Session Memory Anchor (Persistent Context):\n");

        if let Some(ref ctx) = self.working_context {
            block.push_str(&format!("- **Active Goal**: {}\n", ctx));
        }

        if !self.key_decisions.is_empty() {
            block.push_str("- **Key Decisions**:\n");
            for d in &self.key_decisions {
                block.push_str(&format!("  • {}\n", d));
            }
        }

        if !self.file_state.is_empty() {
            let mut entries: Vec<(&String, &String)> = self.file_state.iter().collect();
            entries.sort_by_key(|a| a.0);
            block.push_str("- **Tracked File State**:\n");
            for (f, state) in entries {
                block.push_str(&format!("  • `{}`: {}\n", f, state));
            }
        }

        if !self.files_read.is_empty() || !self.files_modified.is_empty() {
            block.push_str("<file-operations>\n");
            if !self.files_read.is_empty() {
                let list: Vec<&str> = self
                    .files_read
                    .iter()
                    .map(|s| s.as_str())
                    .take(40)
                    .collect();
                block.push_str(&format!(
                    "Read ({}): {}\n",
                    self.files_read.len(),
                    list.join(", ")
                ));
            }
            if !self.files_modified.is_empty() {
                let list: Vec<&str> = self
                    .files_modified
                    .iter()
                    .map(|s| s.as_str())
                    .take(40)
                    .collect();
                block.push_str(&format!(
                    "Modified ({}): {}\n",
                    self.files_modified.len(),
                    list.join(", ")
                ));
            }
            block.push_str("</file-operations>\n");
        }

        if !self.skills_loaded.is_empty() {
            let list: Vec<&str> = self
                .skills_loaded
                .iter()
                .map(String::as_str)
                .take(24)
                .collect();
            block.push_str(&format!(
                "<active-skills>\nLoaded ({}): {} — reload full rules anytime via `vault_show(name=\"<skill>\")`\n</active-skills>\n",
                self.skills_loaded.len(),
                list.join(", ")
            ));
        }

        if !self.unresolved_errors.is_empty() {
            block.push_str("- **Unresolved Issues**:\n");
            for e in &self.unresolved_errors {
                block.push_str(&format!("  • {}\n", e));
            }
        }

        block
    }

    /// Formats the persistent session state as a structured Continuity Ledger Markdown document
    /// (`.minicode/ledgers/CONTINUITY.md`).
    pub fn to_continuity_ledger_markdown(&self, session_id: &str) -> String {
        let mut md = format!("# Session Continuity Ledger (`{}`)\n\n", session_id);
        md.push_str("## Goal\n");
        md.push_str(
            self.working_context
                .as_deref()
                .unwrap_or("*(active session)*"),
        );
        md.push_str("\n\n## Key Decisions & Progress\n");
        if self.key_decisions.is_empty() {
            md.push_str("- *(none recorded yet)*\n");
        } else {
            for d in &self.key_decisions {
                md.push_str(&format!("- {}\n", d));
            }
        }

        md.push_str("\n## File Operations\n<file-operations>\n");
        if self.files_read.is_empty() {
            md.push_str("Read: (none)\n");
        } else {
            let list: Vec<&str> = self.files_read.iter().map(|s| s.as_str()).collect();
            md.push_str(&format!("Read: {}\n", list.join(", ")));
        }
        if self.files_modified.is_empty() {
            md.push_str("Modified: (none)\n");
        } else {
            let list: Vec<&str> = self.files_modified.iter().map(|s| s.as_str()).collect();
            md.push_str(&format!("Modified: {}\n", list.join(", ")));
        }
        md.push_str("</file-operations>\n");

        if !self.skills_loaded.is_empty() {
            let list: Vec<&str> = self
                .skills_loaded
                .iter()
                .map(String::as_str)
                .take(24)
                .collect();
            md.push_str(&format!(
                "\n## Active Skills\n<active-skills>\nLoaded ({}): {}\n</active-skills>\n",
                self.skills_loaded.len(),
                list.join(", ")
            ));
        }

        if !self.unresolved_errors.is_empty() {
            md.push_str("\n## Unresolved Issues\n");
            for e in &self.unresolved_errors {
                md.push_str(&format!("- {}\n", e));
            }
        }
        md
    }
}

/// Statistics emitted when conversation history is compacted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionMetrics {
    pub tier: usize,
    pub turns_summarized: usize,
    pub tokens_before: usize,
    pub tokens_after: usize,
    pub savings_percent: usize,
}

/// Smart 4-Tier Auto-Compaction Engine.
pub struct AutoCompactor {
    compressor: ContextCompressor,
    anchor: MemoryAnchor,
    model: String,
    custom_limit: Option<usize>,
    compaction_config: CompactionConfig,
}

impl AutoCompactor {
    /// Creates a new `AutoCompactor` for the specified LLM model.
    pub fn new(model: &str) -> Result<Self> {
        let compressor = ContextCompressor::new()?;
        Ok(Self {
            compressor,
            anchor: MemoryAnchor::default(),
            model: model.to_string(),
            custom_limit: None,
            compaction_config: CompactionConfig::default(),
        })
    }

    /// Infallible fallback constructor that never panics or fails.
    pub fn default_safe() -> Self {
        Self {
            compressor: ContextCompressor::default_safe(),
            anchor: MemoryAnchor::default(),
            model: "default".to_string(),
            custom_limit: None,
            compaction_config: CompactionConfig::default(),
        }
    }

    /// Overrides model context limit for testing or specific provider configurations.
    #[allow(dead_code)]
    #[must_use]
    pub fn with_custom_limit(mut self, limit: usize) -> Self {
        self.custom_limit = Some(limit);
        self
    }

    /// Updates the active model and optional custom context window limit while preserving the session memory anchor.
    pub fn update_model(&mut self, model: &str, custom_limit: Option<usize>) {
        self.model = model.to_string();
        self.custom_limit = custom_limit;
    }

    /// Returns the effective max context window length in tokens.
    pub fn model_token_limit(&self) -> usize {
        self.custom_limit
            .unwrap_or_else(|| get_model_context_limit(&self.model))
    }

    /// Counts total tokens for a slice of messages using the internal compressor.
    #[must_use]
    pub fn count_tokens(&self, messages: &[Message]) -> usize {
        self.compressor.count_messages_tokens(messages)
    }

    /// Returns a reference to the internal context compressor.
    #[allow(dead_code)]
    #[must_use]
    pub fn compressor(&self) -> &ContextCompressor {
        &self.compressor
    }

    pub fn anchor(&self) -> &MemoryAnchor {
        &self.anchor
    }

    #[allow(dead_code)]
    pub fn anchor_mut(&mut self) -> &mut MemoryAnchor {
        &mut self.anchor
    }

    /// Summarizes a long multi-paragraph user prompt into a concise, high-signal goal string (`<= 360` chars)
    /// using CommonMark paragraph boundaries + Caveman AST compression while keeping short goals untouched.
    #[must_use]
    pub fn summarize_goal_compact(goal: &str) -> String {
        let trimmed = goal.trim();
        if trimmed.len() <= 360 {
            return trimmed.to_string();
        }
        let first_para = trimmed
            .split("\n\n")
            .map(str::trim)
            .find(|p| !p.is_empty())
            .unwrap_or(trimmed);
        let compressed = crate::agent::caveman::compress_markdown_ast_auto(
            first_para,
            crate::agent::caveman::CavemanLevel::Full,
        );
        crate::utils::strings::truncate_chars(compressed.trim(), 360).to_string()
    }

    /// Sets the high-level working goal in the persistent memory anchor.
    pub fn set_working_context(&mut self, goal: &str) {
        if !goal.trim().is_empty() {
            self.anchor.working_context = Some(Self::summarize_goal_compact(goal));
        }
    }

    /// Deterministically records file read/write operations and architectural milestones from a completed tool execution.
    pub fn record_tool_file_ops(&mut self, tool_name: &str, args: &serde_json::Value) {
        match tool_name {
            "record_decision" => {
                let title = args
                    .get("id_or_title")
                    .or_else(|| args.get("title"))
                    .or_else(|| args.get("topic"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Decision");
                let dec = args
                    .get("decision")
                    .or_else(|| args.get("value"))
                    .or_else(|| args.get("summary"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !dec.is_empty() {
                    self.anchor
                        .record_decision(&format!("{}: {}", title.trim(), dec.trim()));
                }
                return;
            }
            "record_episode" => {
                if let Some(summary) = args
                    .get("task_summary")
                    .or_else(|| args.get("summary"))
                    .and_then(|v| v.as_str())
                {
                    self.anchor
                        .record_decision(&format!("Episode completed: {}", summary.trim()));
                }
                return;
            }
            "kit_stack_add" => {
                if let Some(stack) = args
                    .get("stack_name")
                    .or_else(|| args.get("stack"))
                    .and_then(|v| v.as_str())
                {
                    self.anchor
                        .record_decision(&format!("Scaffolded starter stack `{}`", stack.trim()));
                }
                return;
            }
            "create_plan" | "power_plan" => {
                if let Some(title) = args
                    .get("title")
                    .or_else(|| args.get("topic"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                {
                    if self.anchor.working_context.is_none() {
                        self.set_working_context(title);
                    }
                    self.anchor
                        .record_decision(&format!("Initialized plan: {}", title));
                }
                return;
            }
            "power_verify" => {
                self.anchor
                    .record_decision("Passed 4-Gate Pre-Completion Verification (`power_verify`)");
                return;
            }
            "archive_plan" => {
                self.anchor
                    .record_decision("Archived completed task plan (`archive_plan`)");
                return;
            }
            "batch_read" => {
                if let Some(paths) = args.get("paths").and_then(|v| v.as_array()) {
                    for p in paths.iter().filter_map(|v| v.as_str()) {
                        self.anchor.record_file_read(p);
                    }
                }
                return;
            }
            _ => {}
        }

        if is_skill_payload_tool(Some(tool_name)) {
            if let Some(uri) = extract_skill_uri_from_args(args) {
                self.anchor.record_skill_loaded(&uri);
            }
            return;
        }
        if is_skill_unload_tool(tool_name) {
            if let Some(raw_name) = ["name", "skill_name"]
                .into_iter()
                .find_map(|k| args.get(k).and_then(|v| v.as_str()))
            {
                self.anchor.remove_skill_loaded(raw_name);
            }
            return;
        }

        if let Some(p) =
            crate::context::budget::micro_compact::MicroCompactor::extract_target_path_from_args(
                args,
            )
        {
            if crate::context::budget::micro_compact::is_mutation_tool(tool_name) {
                self.anchor.record_file_modified(&p);
            } else if crate::context::budget::micro_compact::is_inspection_tool(tool_name) {
                self.anchor.record_file_read(&p);
            }
        }
    }

    /// Records workspace files discovered via post-tool filesystem diffing (e.g., `exec_cmd`, `kit_stack_add`, or `MiniPub`).
    pub fn record_external_files_modified(&mut self, paths: &[String]) {
        for p in paths {
            let is_internal = p.starts_with(".minicode/") || p.contains("/.minicode/");
            if !is_internal {
                self.anchor.record_file_modified(p);
            }
        }
    }

    /// Prunes transient created-and-deleted paths from the active `MemoryAnchor`.
    pub fn prune_transient_files(&mut self, paths: &[String]) {
        self.anchor.prune_transient_files(paths);
    }

    /// Persists the Continuity Ledger (`.minicode/ledgers/CONTINUITY.md`) to disk so session
    /// goals, decisions, and `<file-operations>` survive compaction and session reloads.
    pub fn write_continuity_ledger(&self, workspace_root: &std::path::Path, session_id: &str) {
        let ledgers_dir = workspace_root.join(".minicode").join("ledgers");
        if std::fs::create_dir_all(&ledgers_dir).is_ok() {
            let mut merged_anchor = self.anchor.clone();
            for dec in crate::agent::decisions::list_decision_summaries(workspace_root) {
                merged_anchor.record_decision(&dec);
            }
            let md = merged_anchor.to_continuity_ledger_markdown(session_id);
            let _ = std::fs::write(ledgers_dir.join("CONTINUITY.md"), &md);
            let short_id: String = session_id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .take(16)
                .collect();
            if !short_id.is_empty() {
                let _ =
                    std::fs::write(ledgers_dir.join(format!("CONTINUITY_{}.md", short_id)), &md);
            }
        }
    }

    /// Algorithmic extraction of structured facts from a slice of messages without LLM calls.
    pub fn extract_turn_summary(
        messages: &[Message],
        turn_start: usize,
        turn_end: usize,
    ) -> TurnSummary {
        let mut summary = TurnSummary {
            turn_range: (turn_start, turn_end),
            ..Default::default()
        };

        let mut read_set: HashSet<String> = HashSet::new();
        let mut mod_set: HashSet<String> = HashSet::new();
        let mut skill_set: HashSet<String> = HashSet::new();
        let mut raw_decision_candidates: Vec<(bool, String)> = Vec::new();
        let mut errors_vec: Vec<String> = Vec::new();
        let mut error_hashes: Vec<u64> = Vec::new();
        let mut raw_archive = String::new();

        for msg in messages {
            if !msg.content.trim().is_empty() {
                raw_archive.push_str(&format!("[{:?}]: {}\n", msg.role, msg.content.trim()));
            }
            // Count tool calls if available and extract target paths via canonical classifiers
            if let Some(ref calls) = msg.tool_calls {
                for c in calls {
                    *summary.tools_used.entry(c.name.clone()).or_insert(0) += 1;

                    if is_skill_payload_tool(Some(&c.name)) {
                        if let Some(uri) = extract_skill_uri_from_args(&c.arguments) {
                            skill_set.insert(uri);
                        }
                    } else if c.name == "batch_read" {
                        if let Some(paths) = c.arguments.get("paths").and_then(|v| v.as_array()) {
                            for p in paths.iter().filter_map(|v| v.as_str()) {
                                read_set.insert(p.to_string());
                            }
                        }
                    } else if let Some(p) =
                        crate::context::budget::micro_compact::MicroCompactor::extract_target_path(
                            c,
                        )
                    {
                        if crate::context::budget::micro_compact::is_mutation_tool(&c.name) {
                            mod_set.insert(p);
                        } else if crate::context::budget::micro_compact::is_inspection_tool(&c.name)
                        {
                            read_set.insert(p);
                        }
                    }
                }
            }

            match msg.role {
                Role::User | Role::Assistant => {
                    // Never scrape synthetic `[SYSTEM ...]` reminders/wakeups as architectural decisions
                    if msg.role == Role::User && msg.content.trim_start().starts_with("[SYSTEM") {
                        continue;
                    }
                    // Mid-turn assistant messages that accompany tool calls are transient progress
                    // narrations (e.g. "Now replacing the scaffold README..."), not architectural
                    // invariants; skip them so they never pollute `.minicode/NOTES.md`.
                    if msg.role == Role::Assistant
                        && msg.tool_calls.as_ref().is_some_and(|c| !c.is_empty())
                    {
                        continue;
                    }
                    let clean_body =
                        Self::strip_injected_prompt_blocks(&Self::strip_thought_tags(&msg.content));
                    for line in clean_body.lines() {
                        let clean = line
                            .trim()
                            .trim_start_matches('-')
                            .trim_start_matches('*')
                            .trim_start_matches('•')
                            .trim();
                        if clean.len() < 12 || clean.len() > COMPACT_MAX_DECISION_CHARS {
                            continue;
                        }
                        if Self::is_noise_decision_fragment(clean) {
                            continue;
                        }
                        raw_decision_candidates.push((msg.role == Role::User, clean.to_string()));
                    }
                }
                Role::Tool => {
                    // Extract file read headers (e.g., "File Content (path):")
                    let is_file_read_payload = msg.content.starts_with("File Content (")
                        || msg
                            .tool_name
                            .as_deref()
                            .map(crate::context::budget::micro_compact::is_read_tool)
                            .unwrap_or(false);
                    if let Some(start) = msg.content.find("File Content (") {
                        if let Some(end) = msg.content[start..].find(')') {
                            let path = &msg.content[start + "File Content (".len()..start + end];
                            read_set.insert(path.trim().to_string());
                        }
                    }

                    // Extract diagnostic / error lines via SmartDonutTruncator + SimHash deduplication
                    if !is_file_read_payload {
                        for line in msg.content.lines() {
                            let trimmed = line.trim();
                            if !trimmed.is_empty()
                                && trimmed.len() <= COMPACT_MAX_ERROR_CHARS
                                && !trimmed.starts_with("Successfully ")
                                && crate::context::donut::SmartDonutTruncator::is_diagnostic_line(
                                    trimmed,
                                )
                            {
                                let h = crate::context::budget::headroom::AdaptiveSizer::simhash_64(
                                    trimmed,
                                );
                                if error_hashes.iter().all(|&existing| {
                                    crate::context::budget::headroom::AdaptiveSizer::hamming_distance(
                                        h, existing,
                                    ) > 6
                                }) {
                                    error_hashes.push(h);
                                    errors_vec.push(trimmed.to_string());
                                    if errors_vec.len() >= COMPACT_MAX_ERRORS_PER_TURN {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                Role::System => {}
            }
        }

        summary.files_read = read_set.into_iter().collect();
        summary.files_read.sort();

        summary.files_modified = mod_set.into_iter().collect();
        summary.files_modified.sort();

        summary.skills_used = skill_set.into_iter().collect();
        summary.skills_used.sort();

        // Build turn-corpus document frequency table for IDF-weighted decision scoring
        let total_candidates = raw_decision_candidates.len().max(1) as f64;
        let mut token_df: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for (_, cand) in &raw_decision_candidates {
            let mut seen_in_line: HashSet<String> = HashSet::new();
            for tok in cand
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
                .filter(|t| t.len() >= 3)
            {
                seen_in_line.insert(tok.to_ascii_lowercase());
            }
            for tok in seen_in_line {
                *token_df.entry(tok).or_insert(0) += 1;
            }
        }

        let mut scored_decisions: Vec<(usize, String)> = Vec::new();
        for (is_user, cand) in raw_decision_candidates {
            let score = Self::score_decision_candidate_with_idf(
                &cand,
                is_user,
                &token_df,
                total_candidates,
            );
            if score >= 6 {
                scored_decisions.push((score, cand));
            }
        }

        // Rank candidate decisions by score descending and deduplicate via 64-bit 4-gram SimHash
        scored_decisions.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut kept_decisions: Vec<String> = Vec::new();
        let mut kept_hashes: Vec<u64> = Vec::new();
        for (_, cand) in scored_decisions {
            let h = crate::context::budget::headroom::AdaptiveSizer::simhash_64(&cand);
            if kept_hashes.iter().all(|&existing| {
                crate::context::budget::headroom::AdaptiveSizer::hamming_distance(h, existing) > 6
            }) {
                kept_hashes.push(h);
                kept_decisions.push(cand);
                if kept_decisions.len() >= COMPACT_MAX_DECISIONS_PER_TURN {
                    break;
                }
            }
        }
        kept_decisions.sort();
        summary.decisions = kept_decisions;

        errors_vec.sort();
        summary.errors_resolved = errors_vec;

        if !raw_archive.is_empty() {
            summary.ccr_id = Some(crate::context::budget::ccr_cache::CcrCache::store(
                &raw_archive,
            ));
        }

        summary
    }

    /// Scores a user or assistant line for architectural decision / constraint significance
    /// by combining imperative stem weighting, turn-corpus token IDF rarity, Shannon character entropy,
    /// and structural code-symbol density.
    fn score_decision_candidate_with_idf(
        line: &str,
        is_user: bool,
        token_df: &std::collections::HashMap<String, usize>,
        total_docs: f64,
    ) -> usize {
        const DECISION_STEMS: &[(&str, usize)] = &[
            ("decisi", 6),
            ("plan:", 6),
            ("fix:", 6),
            ("chose", 5),
            ("replac", 4),
            ("refactor", 4),
            ("implement", 4),
            ("architect", 4),
            ("invariant", 5),
            ("contract", 4),
            ("must", 4),
            ("never", 4),
            ("always", 4),
            ("avoid", 4),
            ("instead", 4),
            ("because", 4),
            ("let's", 4),
            ("do not", 5),
            ("don't", 5),
            ("use ", 4),
            ("resolved", 4),
        ];

        let lower = line.to_ascii_lowercase();
        let mut stem_score = 0usize;
        for (stem, weight) in DECISION_STEMS {
            if lower.contains(stem) {
                stem_score += *weight;
            }
        }
        if stem_score == 0 {
            return 0;
        }

        let mut score = stem_score + usize::from(is_user);

        // Mean token IDF across informative tokens (len >= 4)
        let mut idf_sum = 0.0f64;
        let mut tok_count = 0usize;
        for tok in lower
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .filter(|t| t.len() >= 4)
        {
            let df = *token_df.get(tok).unwrap_or(&1) as f64;
            let idf = (1.0 + (total_docs - df + 0.5) / (df + 0.5)).ln();
            idf_sum += idf;
            tok_count += 1;
        }
        if tok_count > 0 {
            let mean_idf = idf_sum / (tok_count as f64);
            score += (mean_idf * 2.0).round() as usize;
        }

        // Shannon character entropy bonus (rewards information-rich technical prose over repetitive text)
        let entropy = crate::context::budget::headroom::SearchCompressor::shannon_entropy(line);
        if entropy >= 3.6 {
            score += 2;
        } else if entropy >= 3.0 {
            score += 1;
        }

        // Structural code-symbol or file-path density bonus
        if line.contains('`')
            || line.contains('/')
            || line.contains("::")
            || line.contains(".rs")
            || line.contains(".ts")
            || line.contains(".py")
        {
            score += 2;
        }
        score
    }

    /// Updates persistent memory anchor with newly summarized turn data.
    pub fn update_anchor_from_summary(&mut self, summary: &TurnSummary) {
        for r in &summary.files_read {
            self.anchor.record_file_read(r);
        }
        // Track file states (IndexMap preserves insertion order -> shift_remove_index(0) evicts oldest FIFO)
        for f in &summary.files_modified {
            self.anchor.record_file_modified(f);
        }
        for s in &summary.skills_used {
            self.anchor.record_skill_loaded(s);
        }

        // Track key decisions
        for d in &summary.decisions {
            if !self.anchor.key_decisions.contains(d) {
                self.anchor.key_decisions.push(d.clone());
                if self.anchor.key_decisions.len() > COMPACT_MAX_DECISIONS_IN_ANCHOR {
                    self.anchor.key_decisions.remove(0);
                }
            }
        }
    }

    pub const THOUGHT_TAG_PAIRS: [(&'static str, &'static str); 12] = [
        ("<thought>", "</thought>"),
        ("<think>", "</think>"),
        ("<thinking>", "</thinking>"),
        ("<reasoning>", "</reasoning>"),
        ("<antThinking>", "</antThinking>"),
        ("<scratchpad>", "</scratchpad>"),
        ("<Thought>", "</Thought>"),
        ("<Thinking>", "</Thinking>"),
        ("<THINK>", "</THINK>"),
        ("<minimax:tool_call>", "</minimax:tool_call>"),
        ("<tool_call>", "</tool_call>"),
        ("<tool_use>", "</tool_use>"),
    ];

    /// Checks if a string contains any recognized thinking or reasoning XML tags.
    #[must_use]
    pub fn has_thought_tags(content: &str) -> bool {
        content.contains('<')
            && Self::THOUGHT_TAG_PAIRS
                .iter()
                .any(|(open, _)| content.contains(open))
    }

    /// Single-pass $O(N)$ lexical span stripper for XML tag blocks (`<open>...</close>`).
    /// Avoids $O(N^2)$ `String::replace_range` buffer shifting by scanning forward once
    /// and copying only surviving slices into a pre-allocated output string.
    #[must_use]
    pub fn strip_xml_tag_blocks(
        content: &str,
        tag_pairs: &[(&str, &str)],
        strip_unclosed: bool,
    ) -> String {
        if !content.contains('<') {
            return content.trim().to_string();
        }
        let bytes = content.as_bytes();
        let len = bytes.len();
        let mut out = String::with_capacity(len);
        let mut copy_from = 0usize;
        let mut idx = 0usize;

        while idx < len {
            if bytes[idx] == b'<' {
                let tail = &content[idx..];
                if let Some(&(open_tag, close_tag)) =
                    tag_pairs.iter().find(|&&(open, _)| tail.starts_with(open))
                {
                    if copy_from < idx {
                        out.push_str(&content[copy_from..idx]);
                    }
                    let after_open = idx + open_tag.len();
                    if let Some(rel_end) = content[after_open..].find(close_tag) {
                        idx = after_open + rel_end + close_tag.len();
                        copy_from = idx;
                        continue;
                    } else if strip_unclosed {
                        copy_from = len;
                        break;
                    }
                }
            }
            idx += content[idx..]
                .chars()
                .next()
                .map(|c| c.len_utf8())
                .unwrap_or(1);
        }

        if copy_from < len {
            out.push_str(&content[copy_from..]);
        }
        out.trim().to_string()
    }

    /// Strips injected prompt scaffolding (`<skill ...>`, `<active_skills>`, `<workspace_context>`,
    /// `<system-reminder>`, `<recommended_miniblocks>`, `<minipub_boomerang_report>`, etc.) so
    /// raw skill guidelines never pollute `.minicode/NOTES.md` or `CONTINUITY.md`.
    #[must_use]
    pub fn strip_injected_prompt_blocks(content: &str) -> String {
        const INJECTED_TAG_PAIRS: &[(&str, &str)] = &[
            ("<skill", "</skill>"),
            ("<active_skills", "</active_skills>"),
            ("<active-skills", "</active-skills>"),
            ("<workspace_context", "</workspace_context>"),
            ("<system-reminder", "</system-reminder>"),
            ("<system_reminder", "</system_reminder>"),
            ("<recommended_miniblocks", "</recommended_miniblocks>"),
            ("<minipub_boomerang_report", "</minipub_boomerang_report>"),
            (
                "<completed_background_tasks",
                "</completed_background_tasks>",
            ),
            ("<active_minipub_workers", "</active_minipub_workers>"),
            ("<file-operations", "</file-operations>"),
        ];
        Self::strip_xml_tag_blocks(content, INJECTED_TAG_PAIRS, true)
    }

    /// Rejects skill template placeholders, heading stubs ending with `:`, and generic agent
    /// prompt instructions so only genuine architectural decisions enter `key_decisions`.
    fn is_noise_decision_fragment(clean: &str) -> bool {
        if clean.starts_with('#')
            || clean.ends_with(':')
            || clean.contains("{skill_dir}")
            || clean.contains("SKILL.md")
        {
            return true;
        }
        let lower = clean.to_ascii_lowercase();
        lower.starts_with("guidelines & invariants")
            || lower.starts_with("core ui taste & anti-slop")
            || lower.starts_with("always spawn a subagent")
            || lower.starts_with("if `mktemp` is not available")
    }

    /// Strips XML thinking tags (`<thought>`, `<think>`, `<thinking>`, `<reasoning>`, `<antThinking>`, `<scratchpad>`)
    /// from a content string in a single $O(N)$ pass. Also handles pre-filled template reasoning
    /// where a local server (e.g. llama.cpp / LFM3 / DeepSeek-R1) emits an unopened closing
    /// `</think>` / `</thought>` tag separating thought from the final answer.
    #[must_use]
    pub fn strip_thought_tags(content: &str) -> String {
        let stripped = Self::strip_xml_tag_blocks(content, &Self::THOUGHT_TAG_PAIRS, true);
        let lower = stripped.to_ascii_lowercase();
        for (_, close_tag) in Self::THOUGHT_TAG_PAIRS {
            if let Some(pos) = lower.find(close_tag) {
                let after = &stripped[pos + close_tag.len()..];
                return after.trim().to_string();
            }
        }
        stripped
    }

    /// Strips bulky thought/reasoning blocks from older assistant turns,
    /// preserving thought metadata only on the most recent 2 assistant messages.
    /// This prevents O(N^2) context bloat while respecting model provider reasoning continuity.
    pub fn strip_older_reasoning(messages: &mut [Message]) {
        Self::strip_older_reasoning_from(messages, 0);
    }

    /// KV-cache-preserving variant of [`Self::strip_older_reasoning`]: counts recent assistant
    /// turns across the full slice, but mutates ONLY uncached messages at `idx >= mutable_from_idx`.
    pub fn strip_older_reasoning_from(messages: &mut [Message], mutable_from_idx: usize) {
        let mut assistant_seen = 0usize;
        for (idx, msg) in messages.iter_mut().enumerate().rev() {
            if msg.role == Role::Assistant {
                if assistant_seen < 2 {
                    assistant_seen += 1;
                } else if idx >= mutable_from_idx {
                    msg.reasoning_content = None;
                    if Self::has_thought_tags(&msg.content) {
                        msg.content = Self::strip_thought_tags(&msg.content);
                    }
                }
            }
        }
    }

    /// Strips stale `<workspace_context>...</workspace_context>` blocks from older user turns
    /// in a single $O(N)$ pass, preserving the live workspace telemetry only on the most recent user message.
    pub fn strip_older_workspace_context(messages: &mut [Message]) {
        Self::strip_older_workspace_context_from(messages, 0);
    }

    /// KV-cache-preserving variant of [`Self::strip_older_workspace_context`]: mutates ONLY
    /// uncached user messages at `idx >= mutable_from_idx`.
    pub fn strip_older_workspace_context_from(messages: &mut [Message], mutable_from_idx: usize) {
        const WORKSPACE_TAG: &[(&str, &str)] = &[("<workspace_context>", "</workspace_context>")];
        let mut user_seen = 0usize;
        for (idx, msg) in messages.iter_mut().enumerate().rev() {
            if msg.role == Role::User {
                if user_seen < 1 {
                    user_seen += 1;
                } else if idx >= mutable_from_idx && msg.content.contains("<workspace_context>") {
                    msg.content = Self::strip_xml_tag_blocks(&msg.content, WORKSPACE_TAG, false);
                }
            }
        }
    }

    /// Returns the active [`CompactionConfig`] governing compaction thresholds.
    #[must_use]
    pub fn compaction_config(&self) -> CompactionConfig {
        self.compaction_config
    }

    /// Computes the active Tier-1 token threshold (respecting practical ceiling when no custom limit is set).
    #[must_use]
    pub fn effective_tier1_threshold(&self) -> usize {
        let limit = self.model_token_limit();
        let raw_tier1 = (limit as f64 * self.compaction_config.tier1_ratio) as usize;
        if self.custom_limit.is_none() {
            raw_tier1.min(crate::constants::COMPACT_PRACTICAL_TIER1_CEILING_TOKENS)
        } else {
            raw_tier1
        }
    }

    /// Read-only inspection of current prompt token count, active limit, and utilization ratio (`0.0..`).
    #[must_use]
    pub fn peek_utilization(&self, messages: &[Message]) -> (usize, usize, f64) {
        let tokens = self.compressor.count_messages_tokens(messages);
        let limit = self.model_token_limit().max(1);
        let ratio = tokens as f64 / limit as f64;
        (tokens, limit, ratio)
    }

    /// Gentle, KV-cache-preserving soft compaction executed opportunistically at verified phase
    /// boundaries (`LifecycleEvent::PhaseCompleted`). Strictly mutates only `messages[wm..cutoff]`,
    /// never invalidating cached prompt prefixes below `kv_watermark_idx`.
    pub fn compact_phase_boundary(
        &mut self,
        messages: &mut [Message],
        kv_watermark_idx: usize,
    ) -> Option<CompactionMetrics> {
        let wm = kv_watermark_idx.min(messages.len());
        if messages.len() <= COMPACT_PRESERVE_RECENT_MESSAGES + 1 {
            return None;
        }
        let initial_tokens = self.compressor.count_messages_tokens(messages);

        Self::strip_older_reasoning_from(messages, wm);
        Self::strip_older_workspace_context_from(messages, wm);
        let _ = crate::context::budget::micro_compact::MicroCompactor::compact_messages_from(
            messages, 2, wm,
        );

        let mut cutoff = messages
            .len()
            .saturating_sub(COMPACT_PRESERVE_RECENT_MESSAGES.max(1));
        while cutoff > 0 && messages[cutoff].role == Role::Tool {
            cutoff -= 1;
        }
        if wm < cutoff {
            for msg in &mut messages[wm..cutoff] {
                if msg.role == Role::Tool
                    && !(is_skill_payload_tool(msg.tool_name.as_deref())
                        && msg.content.len() <= 8_000)
                {
                    msg.content = ContextCompressor::mask_observation(
                        &msg.content,
                        crate::constants::COMPRESSOR_MASK_LINES,
                    );
                }
            }
        }

        let after_tokens = self.compressor.count_messages_tokens(messages);
        (after_tokens < initial_tokens)
            .then(|| Self::build_metrics(1, 0, initial_tokens, after_tokens))
    }

    /// Context-Aware Prompt Cache (CAPC) compaction entrypoint.
    ///
    /// Preserves `messages[..*kv_watermark_idx]` byte-for-byte unless:
    /// 1. `*kv_watermark_idx == 0` (fresh session or 5-minute provider KV TTL expired via `idleCompact`),
    /// 2. Context pressure exceeds `tier2_threshold` after compacting the uncached tail, OR
    /// 3. The mathematical KV-cache break-even inequality holds over expected horizon $H = 6$ steps:
    ///    `0.1 * H * saved_prefix_tokens > 1.15 * invalidated_cached_tokens`
    ///    (`saved_prefix_tokens * 12 > invalidated_cached_tokens * 23`).
    pub fn compact_with_kv_watermark(
        &mut self,
        messages: &mut Vec<Message>,
        current_turn: usize,
        kv_watermark_idx: &mut usize,
    ) -> Option<CompactionMetrics> {
        *kv_watermark_idx = (*kv_watermark_idx).min(messages.len());
        let wm = *kv_watermark_idx;

        if wm == 0 {
            return self.compact(messages, current_turn);
        }

        // Mutate ONLY the uncached suffix above the KV watermark.
        Self::strip_older_reasoning_from(messages, wm);
        Self::strip_older_workspace_context_from(messages, wm);

        let initial_tokens = self.compressor.count_messages_tokens(messages);
        let limit = self.model_token_limit();
        let raw_tier1 = (limit as f64 * self.compaction_config.tier1_ratio) as usize;
        let raw_tier2 = (limit as f64 * self.compaction_config.tier2_ratio) as usize;
        let (tier1_threshold, tier2_threshold) = if self.custom_limit.is_none() {
            (
                raw_tier1.min(crate::constants::COMPACT_PRACTICAL_TIER1_CEILING_TOKENS),
                raw_tier2.min(crate::constants::COMPACT_PRACTICAL_TIER2_CEILING_TOKENS),
            )
        } else {
            (raw_tier1, raw_tier2)
        };

        if initial_tokens <= tier1_threshold || messages.len() <= 2 {
            return None;
        }

        let preserve_count = if messages.len() <= COMPACT_PRESERVE_RECENT_MESSAGES {
            2.min(messages.len().saturating_sub(2).max(1))
        } else {
            COMPACT_PRESERVE_RECENT_MESSAGES
        };
        let mut cutoff = messages.len().saturating_sub(preserve_count.max(1));
        while cutoff > 0 && messages[cutoff].role == Role::Tool {
            cutoff -= 1;
        }
        if cutoff == 0 {
            return None;
        }

        // Step 1: Compact ONLY the uncached delta slice `wm..cutoff`.
        if wm < cutoff {
            let _ = crate::context::budget::micro_compact::MicroCompactor::compact_messages_from(
                messages, 2, wm,
            );
            for msg in &mut messages[wm..cutoff] {
                if msg.role == Role::Tool
                    && !(is_skill_payload_tool(msg.tool_name.as_deref())
                        && msg.content.len() <= 8_000)
                {
                    msg.content = ContextCompressor::mask_observation(
                        &msg.content,
                        crate::constants::COMPRESSOR_MASK_LINES,
                    );
                }
            }
        }

        let tokens_after_uncached = self.compressor.count_messages_tokens(messages);
        if tokens_after_uncached <= tier1_threshold {
            return (tokens_after_uncached < initial_tokens)
                .then(|| Self::build_metrics(1, 0, initial_tokens, tokens_after_uncached));
        }

        // Step 2: Evaluate CAPC KV-cache break-even equation on `0..wm.min(cutoff)`.
        let prefix_end = wm.min(cutoff);
        let mut first_mut_idx: Option<usize> = None;
        let mut saved_prefix_tokens = 0usize;
        for (idx, msg) in messages[..prefix_end].iter().enumerate() {
            if msg.role == Role::Tool
                && msg.content.len() > 256
                && !msg.content.starts_with('[')
                && !msg.content.contains("[Tier-1 Observation Masked:")
            {
                let msg_toks = msg.meta.get_or_compute_content_tokens(
                    &msg.content,
                    ContextCompressor::count_tokens_fast,
                );
                let est_saved = msg_toks.saturating_sub(48);
                if est_saved > 0 {
                    if first_mut_idx.is_none() {
                        first_mut_idx = Some(idx);
                    }
                    saved_prefix_tokens += est_saved;
                }
            }
        }

        let invalidated_cached_tokens = if let Some(first_idx) = first_mut_idx {
            self.compressor
                .count_messages_tokens(&messages[first_idx..wm])
        } else {
            0
        };

        let hard_pressure = tokens_after_uncached > tier2_threshold;
        let capc_profitable = first_mut_idx.is_some()
            && saved_prefix_tokens.saturating_mul(12)
                > invalidated_cached_tokens.saturating_mul(23);

        if hard_pressure || capc_profitable {
            *kv_watermark_idx = 0;
            if let Some(mut metrics) = self.compact_inner(messages, current_turn, hard_pressure) {
                metrics.tokens_before = initial_tokens;
                metrics.savings_percent =
                    if initial_tokens > 0 && metrics.tokens_after < initial_tokens {
                        ((initial_tokens - metrics.tokens_after) * 100) / initial_tokens
                    } else {
                        0
                    };
                return Some(metrics);
            }
            let final_tokens = self.compressor.count_messages_tokens(messages);
            return (final_tokens < initial_tokens)
                .then(|| Self::build_metrics(1, 0, initial_tokens, final_tokens));
        }

        (tokens_after_uncached < initial_tokens)
            .then(|| Self::build_metrics(1, 0, initial_tokens, tokens_after_uncached))
    }

    /// Main compaction entrypoint: applies progressive 4-tier compaction if message history grows large.
    pub fn compact(
        &mut self,
        messages: &mut Vec<Message>,
        current_turn: usize,
    ) -> Option<CompactionMetrics> {
        self.compact_inner(messages, current_turn, false)
    }

    fn compact_inner(
        &mut self,
        messages: &mut Vec<Message>,
        current_turn: usize,
        require_headroom_after_kv_reset: bool,
    ) -> Option<CompactionMetrics> {
        // Strip older reasoning blocks and stale workspace snapshots across multi-turn sessions
        Self::strip_older_reasoning(messages);
        Self::strip_older_workspace_context(messages);

        let initial_tokens = self.compressor.count_messages_tokens(messages);
        let limit = self.model_token_limit();

        let raw_tier1 = (limit as f64 * self.compaction_config.tier1_ratio) as usize;
        let raw_tier2 = (limit as f64 * self.compaction_config.tier2_ratio) as usize;
        let (tier1_threshold, tier2_threshold) = if self.custom_limit.is_none() {
            (
                raw_tier1.min(crate::constants::COMPACT_PRACTICAL_TIER1_CEILING_TOKENS),
                raw_tier2.min(crate::constants::COMPACT_PRACTICAL_TIER2_CEILING_TOKENS),
            )
        } else {
            (raw_tier1, raw_tier2)
        };
        let tier3_threshold = (limit as f64 * self.compaction_config.tier3_ratio) as usize;

        // Invariant: Never compact if token count is safely below Tier 1 or message count cannot be partitioned
        if initial_tokens <= tier1_threshold || messages.len() <= 2 {
            return None;
        }

        // Scale preserve_count dynamically:
        // For short conversations (<= 6 messages) under pressure, preserve at most the 2 most recent messages;
        // for standard/longer conversations, preserve COMPACT_PRESERVE_RECENT_MESSAGES (6).
        let preserve_count = if messages.len() <= COMPACT_PRESERVE_RECENT_MESSAGES {
            2.min(messages.len().saturating_sub(2).max(1))
        } else {
            COMPACT_PRESERVE_RECENT_MESSAGES
        };
        let mut cutoff = messages.len().saturating_sub(preserve_count.max(1));

        // Snap cutoff backward across Role::Tool messages so the preserved recent slice
        // begins at the Role::Assistant message that issued those tool calls (or a Role::User message),
        // never separating tool results from their originating assistant tool_calls.
        while cutoff > 0 && messages[cutoff].role == Role::Tool {
            cutoff -= 1;
        }

        if cutoff == 0 {
            return None;
        }

        tracing::info!(
            initial_tokens = initial_tokens,
            limit = limit,
            tier1_threshold = tier1_threshold,
            tier2_threshold = tier2_threshold,
            tier3_threshold = tier3_threshold,
            "AutoCompactor: evaluating progressive context compaction"
        );

        // --- TIER 1: Semantic Micro-Compaction + Observation Masking on older tool messages ---
        let _ =
            crate::context::budget::micro_compact::MicroCompactor::compact_messages(messages, 2);
        for msg in messages.iter_mut().take(cutoff) {
            if msg.role == Role::Tool
                && !(is_skill_payload_tool(msg.tool_name.as_deref()) && msg.content.len() <= 8_000)
            {
                msg.content = ContextCompressor::mask_observation(
                    &msg.content,
                    crate::constants::COMPRESSOR_MASK_LINES,
                );
            }
        }

        let tokens_after_tier1 = self.compressor.count_messages_tokens(messages);
        // Hysteresis after KV-prefix reset: once we paid the cost of invalidating the cached prefix
        // because hard pressure exceeded `tier2_threshold`, require Tier 1 to reclaim meaningful
        // headroom (<= 80% of `tier2_threshold`) instead of hovering at 219.5K and thrashing the
        // KV cache on every subsequent tool call.
        let tier1_sufficient_ceiling = if require_headroom_after_kv_reset {
            tier1_threshold.max((tier2_threshold.saturating_mul(4)) / 5)
        } else {
            tier2_threshold
        };
        if tokens_after_tier1 <= tier1_sufficient_ceiling && tokens_after_tier1 < initial_tokens {
            return Some(Self::build_metrics(
                1,
                0,
                initial_tokens,
                tokens_after_tier1,
            ));
        }

        // --- TIER 2: Turn Group Summarization ---
        if tokens_after_tier1 > tier1_sufficient_ceiling && cutoff >= 2 {
            let turn_start = 1;
            let turn_end = current_turn.saturating_sub(1).max(1);

            // Extract structured summary from the older slice
            let summary = Self::extract_turn_summary(&messages[..cutoff], turn_start, turn_end);
            self.update_anchor_from_summary(&summary);

            let summary_markdown = summary.to_markdown();
            let summary_msg = Message::system(summary_markdown);

            // Replace the older slice with the single summary message
            let recent_slice: Vec<Message> = messages.drain(cutoff..).collect();
            messages.clear();
            messages.push(summary_msg);
            messages.extend(recent_slice);
            Self::strip_older_reasoning(messages);

            let tokens_after_tier2 = self.compressor.count_messages_tokens(messages);
            if tokens_after_tier2 <= tier3_threshold {
                return Some(Self::build_metrics(
                    2,
                    turn_end.saturating_sub(turn_start) + 1,
                    initial_tokens,
                    tokens_after_tier2,
                ));
            }
        }

        // --- TIER 3: Aggressive Anchor Synthesis, Message Pruning & Hard Window Clamp ---
        let mut current_tokens = self.compressor.count_messages_tokens(messages);
        if current_tokens > tier3_threshold && !messages.is_empty() {
            let mut pruned_count = 0;

            // Phase 3a: Prune older messages down to 4 (or down to 2 when still far over limit,
            // e.g., after switching a long session to a small 4K-context model).
            let min_retained = if current_tokens > limit { 2 } else { 4 };
            while messages.len() > min_retained && current_tokens > tier3_threshold {
                // If message 0 is a system summary, remove message 1 instead of removing the summary
                let remove_idx = if messages[0].role == Role::System && messages.len() > 2 {
                    1
                } else {
                    0
                };

                let removed = messages.remove(remove_idx);
                // Harvest decisions and file ops from the evicted message into MemoryAnchor before dropping
                let single_summary = Self::extract_turn_summary(
                    std::slice::from_ref(&removed),
                    current_turn,
                    current_turn,
                );
                self.update_anchor_from_summary(&single_summary);
                let removed_tokens = self
                    .compressor
                    .count_messages_tokens(std::slice::from_ref(&removed));
                current_tokens = current_tokens.saturating_sub(removed_tokens);
                pruned_count += 1;
            }

            // Ensure no orphaned tool results at the beginning
            loop {
                let orphan_idx = if messages
                    .first()
                    .map(|m| m.role == Role::System)
                    .unwrap_or(false)
                {
                    if messages
                        .get(1)
                        .map(|m| m.role == Role::Tool)
                        .unwrap_or(false)
                    {
                        Some(1)
                    } else {
                        None
                    }
                } else if messages
                    .first()
                    .map(|m| m.role == Role::Tool)
                    .unwrap_or(false)
                {
                    Some(0)
                } else {
                    None
                };

                match orphan_idx {
                    Some(idx) if messages.len() > 1 => {
                        let removed = messages.remove(idx);
                        let removed_tokens = self
                            .compressor
                            .count_messages_tokens(std::slice::from_ref(&removed));
                        current_tokens = current_tokens.saturating_sub(removed_tokens);
                    }
                    _ => break,
                }
            }

            // Phase 3b: Hard context-window guard. If remaining 1..=4 messages STILL exceed
            // `tier3_threshold` (e.g., 13K tokens on a 4K model), drop any leading summary and
            // truncate oversized message payloads so we never send guaranteed-400 oversized context.
            current_tokens = self.compressor.count_messages_tokens(messages);
            if current_tokens > tier3_threshold {
                let target_budget = (tier3_threshold * 3) / 4;
                // First shrink older / non-final messages aggressively, then clamp the final
                // message only if it alone exceeds `target_budget`.
                let msg_count = messages.len();
                let per_msg_budget = (target_budget / msg_count.max(1)).max(128);
                let max_bytes = per_msg_budget.saturating_mul(3);
                for msg in messages.iter_mut() {
                    if msg.content.len() > max_bytes {
                        let keep_head = msg.content.floor_char_boundary((max_bytes * 2) / 3);
                        let tail_budget = max_bytes / 4;
                        let tail_start = msg
                            .content
                            .ceil_char_boundary(msg.content.len().saturating_sub(tail_budget));
                        if tail_start > keep_head {
                            let head = &msg.content[..keep_head];
                            let tail = &msg.content[tail_start..];
                            msg.content = format!(
                                "{}\n\n[... truncated for model context window ({} tokens) ...]\n\n{}",
                                head, limit, tail
                            );
                        } else {
                            let cut = msg.content.floor_char_boundary(max_bytes);
                            msg.content.truncate(cut);
                            msg.content
                                .push_str("\n[... truncated for model context window ...]");
                        }
                    }
                }
            }

            let final_tokens = self.compressor.count_messages_tokens(messages);
            if final_tokens < initial_tokens || pruned_count > 0 {
                return Some(Self::build_metrics(
                    3,
                    pruned_count,
                    initial_tokens,
                    final_tokens,
                ));
            }
        }

        None
    }

    fn build_metrics(
        tier: usize,
        turns_summarized: usize,
        tokens_before: usize,
        tokens_after: usize,
    ) -> CompactionMetrics {
        let savings = tokens_before.saturating_sub(tokens_after);
        let savings_percent = if tokens_before > 0 {
            (savings * 100) / tokens_before
        } else {
            0
        };
        CompactionMetrics {
            tier,
            turns_summarized,
            tokens_before,
            tokens_after,
            savings_percent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_turn_summary_heuristics() {
        let msgs = vec![
            Message::user("Please use thiserror for all custom errors"),
            Message::tool_result(
                "tc1",
                "read_file",
                "File Content (src/main.rs):\nfn main() {}\n",
            ),
            Message::assistant("I've analyzed main.rs.\n- Decision: Chose thiserror over anyhow"),
            Message::tool_result("tc2", "patch_file", "Successfully patched src/error.rs"),
            Message::user("Now let's check compilation"),
            Message::tool_result(
                "tc3",
                "exec_cmd",
                "error[E0308]: mismatched types in src/error.rs:42",
            ),
        ];

        let summary = AutoCompactor::extract_turn_summary(&msgs, 1, 3);
        assert!(summary.files_read.contains(&"src/main.rs".to_string()));
        assert!(summary.decisions.iter().any(|d| d.contains("thiserror")));
        assert!(summary
            .errors_resolved
            .iter()
            .any(|e| e.contains("error[E0308]")));
    }

    #[test]
    fn test_memory_anchor_prompt_block() {
        let mut anchor = MemoryAnchor::default();
        anchor.working_context = Some("Build context auto-compaction".to_string());
        anchor
            .key_decisions
            .push("Use 4-tier progressive compaction".to_string());
        anchor.file_state.insert(
            "src/context/auto_compact.rs".to_string(),
            "created".to_string(),
        );

        let block = anchor.to_prompt_block();
        assert!(block.contains("Session Memory Anchor"));
        assert!(block.contains("Active Goal"));
        assert!(block.contains("Build context auto-compaction"));
        assert!(block.contains("4-tier progressive compaction"));
        assert!(block.contains("src/context/auto_compact.rs"));
    }

    #[test]
    fn test_tier1_observation_masking() {
        let mut compactor = AutoCompactor::new("liquid/lfm-2.5-2.6b:free")
            .unwrap()
            .with_custom_limit(1000);

        let mut long_output = String::new();
        for i in 1..=50 {
            long_output.push_str(&format!("Diagnostic line {}\n", i));
        }

        let mut msgs = vec![
            Message::user("Inspect diagnostics"),
            Message::tool_result("tc1", "exec_cmd", long_output.clone()),
            Message::assistant("Inspecting line 1"),
            Message::tool_result("tc2", "exec_cmd", long_output.clone()),
            Message::user("Inspect diagnostics again"),
            Message::tool_result("tc3", "exec_cmd", long_output.clone()),
            Message::assistant("Recent message 1"),
            Message::user("Recent message 2"),
        ];

        let metrics = compactor.compact(&mut msgs, 2);
        assert!(metrics.is_some());
        let m = metrics.unwrap();
        assert_eq!(m.tier, 1);
        assert!(m.tokens_after < m.tokens_before);
    }

    #[test]
    fn test_strip_older_workspace_context_and_tool_call_compaction() {
        let mut msgs = vec![
            Message::user("<workspace_context>\nOld bulky context 1\n</workspace_context>\n\n<user_request>\nFirst prompt\n</user_request>"),
            Message::assistant("Done turn 1"),
            Message::user("<workspace_context>\nNew live context 2\n</workspace_context>\n\n<user_request>\nSecond prompt\n</user_request>"),
        ];

        AutoCompactor::strip_older_workspace_context(&mut msgs);
        assert_eq!(
            msgs[0].content,
            "<user_request>\nFirst prompt\n</user_request>"
        );
        assert!(msgs[2]
            .content
            .contains("<workspace_context>\nNew live context 2\n</workspace_context>"));
    }

    #[test]
    fn test_file_ops_tracker_and_continuity_ledger() {
        let mut compactor = AutoCompactor::default_safe();
        compactor.set_working_context("Implement native Rust file operations ledger");
        compactor.record_tool_file_ops(
            "batch_read",
            &serde_json::json!({ "paths": ["src/a.rs", "src/b.rs"] }),
        );
        compactor.record_tool_file_ops("patch_file", &serde_json::json!({ "path": "src/a.rs" }));

        let block = compactor.anchor().to_prompt_block();
        assert!(block.contains("<file-operations>"));
        assert!(block.contains("Read (2): src/a.rs, src/b.rs"));
        assert!(block.contains("Modified (1): src/a.rs"));

        let temp_dir =
            std::env::temp_dir().join(format!("minicode_ledger_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        compactor.write_continuity_ledger(&temp_dir, "sess-123456");

        let ledger_path = temp_dir.join(".minicode/ledgers/CONTINUITY.md");
        assert!(ledger_path.exists());
        let ledger_text = std::fs::read_to_string(&ledger_path).unwrap();
        assert!(ledger_text.contains("Implement native Rust file operations ledger"));
        assert!(ledger_text.contains("Read: src/a.rs, src/b.rs"));
        assert!(ledger_text.contains("Modified: src/a.rs"));

        std::fs::remove_dir_all(&temp_dir).ok();
    }

    #[test]
    fn test_capc_preserves_kv_watermark_when_prefix_invalidation_is_unprofitable() {
        let mut compactor = AutoCompactor::new("test-small")
            .unwrap_or_else(|_| AutoCompactor::default_safe())
            .with_custom_limit(2_000);

        // Cached prefix: huge user context (~1,150 tokens) + tiny tool result (80 tokens)
        let cached_user = Message::user("word ".repeat(1_150));
        let cached_tool = Message::tool_result("c1", "read_file", "line\n".repeat(45));
        let original_tool_content = cached_tool.content.clone();

        let mut msgs = vec![
            cached_user,
            Message::assistant_with_tools(
                "",
                vec![crate::agent::types::ToolCall {
                    id: "c1".into(),
                    name: "read_file".into(),
                    arguments: serde_json::json!({"path": "a.rs"}),
                }],
            ),
            cached_tool,
            // Recent turns (above Tier 1 = 1400 tokens, below Tier 2 = 1700 tokens)
            Message::user("word ".repeat(260)),
            Message::assistant("ok"),
            Message::user("next"),
            Message::assistant("done"),
            Message::user("latest"),
            Message::assistant("ack"),
        ];

        let mut watermark = 6usize;
        let _ = compactor.compact_with_kv_watermark(&mut msgs, 4, &mut watermark);

        // CAPC must keep the cached prefix untouched because invalidating 1,200+ cached tokens
        // to save ~30 tokens has negative expected KV value and total tokens < tier2_threshold.
        assert_eq!(watermark, 6);
        assert_eq!(msgs[2].content, original_tool_content);
    }

    #[test]
    fn test_1m_context_model_applies_practical_tier1_ceiling() {
        // Without custom_limit, a 1M-window model (e.g. gemini-2.0-flash / MiniMax-M3.1-Flash)
        // must trigger Tier-1 observation masking above COMPACT_PRACTICAL_TIER1_CEILING_TOKENS (140K)
        // rather than waiting until 600K tokens.
        let mut compactor = AutoCompactor::new("gemini-2.0-flash")
            .unwrap_or_else(|_| AutoCompactor::default_safe());
        assert!(compactor.model_token_limit() >= crate::constants::CONTEXT_WINDOW_1M);

        let huge_tool_output =
            "log line with diagnostic details for compaction test\n".repeat(13_500);
        let mut msgs = vec![
            Message::user("build the full application"),
            Message::assistant_with_tools(
                "",
                vec![crate::agent::types::ToolCall {
                    id: "c1".into(),
                    name: "exec_cmd".into(),
                    arguments: serde_json::json!({"command": "bun run build"}),
                }],
            ),
            Message::tool_result("c1", "exec_cmd", huge_tool_output),
            Message::user("next step"),
            Message::assistant("working"),
            Message::user("verify"),
            Message::assistant("verified"),
            Message::user("status"),
            Message::assistant("done"),
        ];

        let before = compactor.count_tokens(&msgs);
        assert!(
            before > crate::constants::COMPACT_PRACTICAL_TIER1_CEILING_TOKENS && before < 600_000,
            "Expected initial tokens in (140K, 600K), got {before}"
        );

        let metrics = compactor.compact(&mut msgs, 3);
        assert!(
            metrics.is_some(),
            "Expected practical Tier-1 ceiling to compact >140K history on 1M-window model"
        );
        assert!(compactor.count_tokens(&msgs) < before);
    }

    #[test]
    fn test_tier3_hard_clamps_small_4k_context_window() {
        let mut compactor = AutoCompactor::new("allam-2-7b")
            .unwrap_or_else(|_| AutoCompactor::default_safe())
            .with_custom_limit(4096);

        // Simulate switching a long session to a 4096-token model with just 3 bulky messages (~15K tokens)
        let bulky = "detailed architecture specification and build output line\n".repeat(600);
        let mut msgs = vec![
            Message::system(format!("Previous summary:\n{bulky}")),
            Message::user(format!("continue fixing issues:\n{bulky}")),
            Message::assistant(format!("working on fixes:\n{bulky}")),
        ];

        let before = compactor.count_tokens(&msgs);
        assert!(
            before > 10_000,
            "Expected >10K initial tokens, got {before}"
        );

        let metrics = compactor
            .compact(&mut msgs, 16)
            .expect("Tier-3 hard clamp must run on 4K model");
        assert_eq!(metrics.tier, 3);
        let after = compactor.count_tokens(&msgs);
        assert!(
            after <= 4096,
            "Tier-3 hard clamp must bring tokens <= 4096 model limit, got {after}"
        );
    }

    #[test]
    fn test_kv_reset_hard_pressure_requires_headroom_no_220k_thrashing() {
        let mut compactor = AutoCompactor::new("gemini-2.0-flash")
            .unwrap_or_else(|_| AutoCompactor::default_safe());

        // Build >220K conversation (above practical Tier-2 ceiling) where Tier 1 alone
        // cannot shrink below 80% of Tier-2 threshold (176K), forcing clean Tier-2 headroom.
        let medium_user = "architectural requirement paragraph describing component behavior and state invariants.\n".repeat(2_000);
        let mut msgs = Vec::new();
        for i in 0..8 {
            msgs.push(Message::user(format!("Turn {i}:\n{medium_user}")));
            msgs.push(Message::assistant(format!("Implemented turn {i} changes.")));
        }

        let before = compactor.count_tokens(&msgs);
        assert!(
            before > crate::constants::COMPACT_PRACTICAL_TIER2_CEILING_TOKENS,
            "Expected >220K tokens, got {before}"
        );

        let mut kv_wm = msgs.len().saturating_sub(2);
        let metrics = compactor
            .compact_with_kv_watermark(&mut msgs, 8, &mut kv_wm)
            .expect("hard pressure above 220K must compact");
        assert_eq!(kv_wm, 0);
        assert!(
            metrics.tier >= 2,
            "Expected Tier >= 2 after KV reset under hard pressure to avoid 220K thrashing, got tier {}",
            metrics.tier
        );
        let after = compactor.count_tokens(&msgs);
        assert!(
            after <= (crate::constants::COMPACT_PRACTICAL_TIER2_CEILING_TOKENS * 4) / 5,
            "Expected substantial headroom <= 176K after KV reset, got {after}"
        );
    }

    #[test]
    fn test_extract_turn_summary_strips_injected_skill_blocks_and_template_noise() {
        let msgs = vec![
            Message::user(
                "Build the auth module.\n\
                 <skill name=\"frontend-design\">\n\
                 - `{skill_dir}/implementation.md`\n\
                 - If `mktemp` is not available (e.g., native Windows), use PowerShell:\n\
                 - Always spawn a subagent for implementation — even for a single design.\n\
                 - Core UI Taste & Anti-Slop Invariants:\n\
                 </skill>\n\
                 <workspace_context>\n\
                 Always use strict mode.\n\
                 </workspace_context>\n\
                 Decision: use Argon2id for password hashing in `src/auth/hash.rs`.",
            ),
            Message::user("[SYSTEM - ASYNC MINIPUB BOOMERANG COMPLETION WAKEUP]\nAlways verify."),
        ];

        let summary = AutoCompactor::extract_turn_summary(&msgs, 1, 1);
        for d in &summary.decisions {
            assert!(
                !d.contains("{skill_dir}")
                    && !d.contains("mktemp")
                    && !d.contains("spawn a subagent"),
                "Injected skill/template text leaked into extracted decisions: {d}"
            );
        }
        assert!(
            summary.decisions.iter().any(|d| d.contains("Argon2id")),
            "Expected genuine architectural decision to be preserved, got {:?}",
            summary.decisions
        );
    }

    #[test]
    fn test_extract_turn_summary_skips_assistant_tool_call_progress_narrations() {
        let mut narration_msg = Message::assistant(
            "Now replacing the scaffold README with a real project README.\nInteractivity wired. Now serving the site and running verification.",
        );
        narration_msg.tool_calls = Some(vec![crate::agent::types::ToolCall {
            id: "call_1".to_string(),
            name: "write_file".to_string(),
            arguments: serde_json::json!({ "path": "README.md" }),
        }]);
        let msgs = vec![
            Message::user("Build a static landing page without React."),
            narration_msg,
            Message::assistant(
                "Decision: always use ChaCha20-Poly1305 AEAD for `.minicode/browser_states/`.",
            ),
        ];

        let summary = AutoCompactor::extract_turn_summary(&msgs, 1, 1);
        for d in &summary.decisions {
            assert!(
                !d.contains("replacing the scaffold README") && !d.contains("Interactivity wired"),
                "Tool-call preamble narration must not enter summary.decisions: {d}"
            );
        }
        assert!(
            summary
                .decisions
                .iter()
                .any(|d| d.contains("ChaCha20-Poly1305")),
            "Genuine final architectural decision should be preserved: {:?}",
            summary.decisions
        );
    }
}
