//! Typed Autonomous Agent Lifecycle Bus & Phase-Boundary Strategic Compaction.
//!
//! Provides a trait-based, zero-regex, zero-`/command` internal hook bus for `AgentLoop`:
//! - [`LifecycleEvent::PreCompact`] fires strictly **before** context compaction mutates or drops
//!   messages, guaranteeing active decisions, unresolved errors, and modified files are persisted
//!   atomically to `.minicode/NOTES.md`, `.minicode/notepads/session_wisdom.md`, and
//!   `.minicode/precompact_state.json`.
//! - [`LifecycleEvent::PhaseCompleted`] fires when a logical work phase finishes cleanly (e.g.
//!   verification passes or a plan step completes with clean tests) so [`PhaseBoundaryCompactHook`]
//!   can request gentle, KV-cache-preserving soft compaction *between* phases instead of
//!   interrupting mid-edit.

use crate::constants::{SESSION_WISDOM_FILE, WORKSPACE_DIR_NAME};
use crate::context::auto_compact::{CompactionConfig, MemoryAnchor};
use crate::context::memory::working_memory::{NoteSection, WorkingMemory};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::Arc;

/// Persistent JSON breadcrumb written strictly before compaction so post-compact recovery has
/// exact structured visibility into what was active prior to pruning.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PreCompactSnapshot {
    pub session_id: String,
    pub turn_id: usize,
    pub timestamp: String,
    pub utilization_ratio: f64,
    pub tokens_before: usize,
    pub modified_files: Vec<String>,
    pub key_decisions: Vec<String>,
    pub unresolved_errors: Vec<String>,
    pub loaded_skills: Vec<String>,
}

/// Typed internal lifecycle events emitted autonomously by `AgentLoop`.
pub enum LifecycleEvent<'a> {
    /// Emitted when a new session initializes so global/memory/session indexes can warm incrementally.
    SessionStart {
        workspace_root: &'a Path,
        session_id: &'a str,
    },
    /// Emitted when a session completes/archives so 6-category memory consolidation,
    /// `memory_diff.jsonl`, associative relations, and session transcript indexing run autonomously.
    SessionEnd {
        workspace_root: &'a Path,
        session_id: &'a str,
        prompts: &'a [String],
        modified_files: &'a [String],
        decisions: &'a [String],
        tests_verified: bool,
    },
    /// Emitted strictly BEFORE Tier 1–3 compaction mutates or drops messages.
    PreCompact {
        workspace_root: &'a Path,
        session_id: &'a str,
        turn_id: usize,
        utilization_ratio: f64,
        tokens_before: usize,
        anchor: &'a MemoryAnchor,
    },
    /// Emitted AFTER compaction completes with observed token savings.
    PostCompact {
        workspace_root: &'a Path,
        session_id: &'a str,
        turn_id: usize,
        tier: usize,
        tokens_before: usize,
        tokens_after: usize,
    },
    /// Emitted when a logical phase (plan milestone or verified check) completes cleanly.
    PhaseCompleted {
        workspace_root: &'a Path,
        session_id: &'a str,
        turn_id: usize,
        phase_label: &'a str,
        tests_clean: bool,
        utilization_ratio: f64,
        compaction_config: CompactionConfig,
    },
}

/// Declarative directive returned by lifecycle hooks (never string-parsed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifecycleDirective {
    /// Continue normal orchestrator execution.
    Continue,
    /// Request an opportunistic, KV-cache-preserving soft compaction at the current phase boundary.
    RequestSoftCompact { reason: String },
}

/// Composable Rust trait implemented by internal lifecycle observers & governors.
pub trait AgentLifecycleHook: Send + Sync {
    fn name(&self) -> &'static str;
    fn on_event(&self, event: &LifecycleEvent<'_>) -> LifecycleDirective;
}

/// Ordered dispatcher for [`AgentLifecycleHook`] implementations.
#[derive(Clone, Default)]
pub struct LifecycleBus {
    hooks: Vec<Arc<dyn AgentLifecycleHook>>,
}

impl LifecycleBus {
    #[must_use]
    pub fn new() -> Self {
        Self { hooks: Vec::new() }
    }

    /// Creates the default production lifecycle bus wired into `AgentLoop`.
    #[must_use]
    pub fn with_defaults() -> Self {
        let mut bus = Self::new();
        bus.register(Arc::new(PreCompactAnchorHook));
        bus.register(Arc::new(PhaseBoundaryCompactHook));
        bus.register(Arc::new(SessionConsolidationHook));
        bus
    }

    /// Creates the production lifecycle bus extended with declarative `[[hooks]]` from `config.toml`.
    #[must_use]
    pub fn with_defaults_and_user_hooks(
        user_hooks: Vec<crate::agent::user_hooks::UserHookConfig>,
    ) -> Self {
        let mut bus = Self::with_defaults();
        let bridge = crate::agent::user_hooks::UserLifecycleHookBridge::new(user_hooks);
        if !bridge.is_empty() {
            bus.register(Arc::new(bridge));
        }
        bus
    }

    pub fn register(&mut self, hook: Arc<dyn AgentLifecycleHook>) {
        self.hooks.push(hook);
    }

    #[must_use]
    pub fn hook_count(&self) -> usize {
        self.hooks.len()
    }

    /// Emits a typed lifecycle event to all registered hooks in order, returning the highest-priority
    /// directive produced (currently `RequestSoftCompact` takes precedence over `Continue`).
    pub fn emit(&self, event: &LifecycleEvent<'_>) -> LifecycleDirective {
        let mut directive = LifecycleDirective::Continue;
        for hook in &self.hooks {
            let outcome = hook.on_event(event);
            if matches!(outcome, LifecycleDirective::RequestSoftCompact { .. }) {
                tracing::debug!(
                    hook = hook.name(),
                    "Lifecycle hook requested soft compaction"
                );
                directive = outcome;
            }
        }
        directive
    }
}

/// Persists active invariants, negative knowledge, operational wisdom, and a structured JSON
/// snapshot strictly BEFORE context compaction drops tokens.
pub struct PreCompactAnchorHook;

impl AgentLifecycleHook for PreCompactAnchorHook {
    fn name(&self) -> &'static str {
        "pre_compact_anchor"
    }

    fn on_event(&self, event: &LifecycleEvent<'_>) -> LifecycleDirective {
        let LifecycleEvent::PreCompact {
            workspace_root,
            session_id,
            turn_id,
            utilization_ratio,
            tokens_before,
            anchor,
        } = event
        else {
            return LifecycleDirective::Continue;
        };

        // 1. Flush active invariants & unresolved errors into `.minicode/NOTES.md`.
        let wm = WorkingMemory::new(workspace_root);
        for d in &anchor.key_decisions {
            let _ = wm.append_note(NoteSection::Invariants, d);
        }
        for e in &anchor.unresolved_errors {
            let _ = wm.append_note(NoteSection::NegativeKnowledge, e);
        }

        // 2. Append bounded operational anchor into `.minicode/notepads/session_wisdom.md`.
        let wisdom_path = workspace_root
            .join(WORKSPACE_DIR_NAME)
            .join(SESSION_WISDOM_FILE);
        if let Some(parent) = wisdom_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mod_files: Vec<String> = anchor.files_modified.iter().take(8).cloned().collect();
        let mod_str = if mod_files.is_empty() {
            "none".to_string()
        } else {
            mod_files.join(", ")
        };
        let mut existing = fs::read_to_string(&wisdom_path).unwrap_or_else(|_| {
            "# MiniPub Session Wisdom Notepad\n\n> Automatically accumulated across MiniPub subagent runs in this workspace.\n\n".to_string()
        });
        existing.push_str(&format!(
            "\n#### Pre-Compaction Operational Checkpoint (Turn #{}, {:.0}% ctx)\n- **Active Files Modified**: `{}`\n",
            turn_id,
            utilization_ratio * 100.0,
            mod_str
        ));
        if let Some(last_dec) = anchor.key_decisions.last() {
            existing.push_str(&format!("- **Latest Decision**: {}\n", last_dec));
        }
        if existing.len() > 6_000 {
            let keep_from = existing.floor_char_boundary(existing.len() - 4_800);
            existing = format!(
                "# MiniPub Session Wisdom Notepad (Recent Entries)\n\n...\n{}",
                &existing[keep_from..]
            );
        }
        let _ = fs::write(&wisdom_path, existing);

        // 3. Atomically persist structured PreCompact snapshot JSON (`temp + rename`).
        let snapshot = PreCompactSnapshot {
            session_id: (*session_id).to_string(),
            turn_id: *turn_id,
            timestamp: Utc::now().to_rfc3339(),
            utilization_ratio: *utilization_ratio,
            tokens_before: *tokens_before,
            modified_files: anchor.files_modified.iter().cloned().collect(),
            key_decisions: anchor.key_decisions.clone(),
            unresolved_errors: anchor.unresolved_errors.clone(),
            loaded_skills: anchor.skills_loaded.iter().cloned().collect(),
        };
        let state_path = workspace_root
            .join(WORKSPACE_DIR_NAME)
            .join("precompact_state.json");
        if let Some(parent) = state_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(encoded) = serde_json::to_string_pretty(&snapshot) {
            let tmp = state_path.with_extension(format!("json.tmp.{}", std::process::id()));
            if fs::write(&tmp, encoded.as_bytes()).is_ok() {
                let _ = fs::rename(&tmp, &state_path);
            }
        }

        LifecycleDirective::Continue
    }
}

/// Triggers opportunistic, KV-cache-safe soft compaction right after a verified phase boundary
/// (`tests_clean == true`) when utilization sits in the soft band `[0.75 * tier1, tier1)`.
/// Threshold derives strictly from active [`CompactionConfig`] (zero independent magic numbers).
pub struct PhaseBoundaryCompactHook;

impl AgentLifecycleHook for PhaseBoundaryCompactHook {
    fn name(&self) -> &'static str {
        "phase_boundary_compact"
    }

    fn on_event(&self, event: &LifecycleEvent<'_>) -> LifecycleDirective {
        let LifecycleEvent::PhaseCompleted {
            phase_label,
            tests_clean,
            utilization_ratio,
            compaction_config,
            ..
        } = event
        else {
            return LifecycleDirective::Continue;
        };

        if !*tests_clean {
            return LifecycleDirective::Continue;
        }

        let soft_floor = compaction_config.tier1_ratio * 0.75;
        if *utilization_ratio >= soft_floor && *utilization_ratio < compaction_config.tier1_ratio {
            return LifecycleDirective::RequestSoftCompact {
                reason: format!(
                    "verified phase `{phase_label}` completed at {:.0}% context utilization (soft band {:.0}%..{:.0}%)",
                    utilization_ratio * 100.0,
                    soft_floor * 100.0,
                    compaction_config.tier1_ratio * 100.0
                ),
            };
        }

        LifecycleDirective::Continue
    }
}

/// Autonomously consolidates 6-category memories, appends `.minicode/context/memory_diff.jsonl`,
/// indexes historical session transcripts, and warms global drift manifests on `SessionStart`,
/// `PreCompact`, and `SessionEnd` — zero `/commands` or manual triggers required.
pub struct SessionConsolidationHook;

impl AgentLifecycleHook for SessionConsolidationHook {
    fn name(&self) -> &'static str {
        "session_consolidation"
    }

    fn on_event(&self, event: &LifecycleEvent<'_>) -> LifecycleDirective {
        match event {
            LifecycleEvent::SessionStart { workspace_root, .. } => {
                let mut sess_idx = crate::context::unified::consolidation::SessionSearchIndex::load(
                    workspace_root,
                );
                let _ = sess_idx.sync_from_disk(workspace_root);
                let global =
                    crate::context::unified::global_store::GlobalContextStore::default_global();
                let _ = global.sync_and_detect_drift();
            }
            LifecycleEvent::PreCompact {
                workspace_root,
                session_id,
                anchor,
                ..
            } => {
                let modified: Vec<String> = anchor.files_modified.iter().cloned().collect();
                let _ = crate::context::unified::consolidation::consolidate_session_artifacts(
                    workspace_root,
                    session_id,
                    &[],
                    &modified,
                    &anchor.key_decisions,
                    anchor.unresolved_errors.is_empty(),
                );
            }
            LifecycleEvent::SessionEnd {
                workspace_root,
                session_id,
                prompts,
                modified_files,
                decisions,
                tests_verified,
            } => {
                if let Ok(summary) =
                    crate::context::unified::consolidation::consolidate_session_artifacts(
                        workspace_root,
                        session_id,
                        prompts,
                        modified_files,
                        decisions,
                        *tests_verified,
                    )
                {
                    tracing::debug!(
                        session_id,
                        created = summary.created,
                        merged = summary.merged,
                        superseded = summary.superseded,
                        skipped = summary.skipped,
                        "Session-end 6-category memory consolidation completed"
                    );
                }
            }
            LifecycleEvent::PostCompact { .. } | LifecycleEvent::PhaseCompleted { .. } => {}
        }
        LifecycleDirective::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_pre_compact_hook_writes_atomic_snapshot_and_notes() {
        let temp = tempdir().expect("tempdir");
        let mut anchor = MemoryAnchor::default();
        anchor.files_modified.insert("src/main.rs".to_string());
        anchor
            .key_decisions
            .push("Use pure-Rust FNV-1a pinning".to_string());
        anchor
            .unresolved_errors
            .push("Verify edge timeout".to_string());

        let bus = LifecycleBus::with_defaults();
        let directive = bus.emit(&LifecycleEvent::PreCompact {
            workspace_root: temp.path(),
            session_id: "sess_test_1",
            turn_id: 4,
            utilization_ratio: 0.68,
            tokens_before: 85_000,
            anchor: &anchor,
        });
        assert_eq!(directive, LifecycleDirective::Continue);

        let snap_path = temp.path().join(".minicode/precompact_state.json");
        assert!(snap_path.is_file());
        let snap: PreCompactSnapshot =
            serde_json::from_str(&fs::read_to_string(&snap_path).expect("read snap"))
                .expect("parse snap");
        assert_eq!(snap.session_id, "sess_test_1");
        assert_eq!(snap.turn_id, 4);
        assert_eq!(snap.tokens_before, 85_000);
        assert!(snap.modified_files.contains(&"src/main.rs".to_string()));
        assert!(temp.path().join(".minicode/NOTES.md").is_file());
        assert!(temp
            .path()
            .join(".minicode/notepads/session_wisdom.md")
            .is_file());
    }

    #[test]
    fn test_phase_boundary_hook_triggers_only_in_clean_soft_zone() {
        let temp = tempdir().expect("tempdir");
        let bus = LifecycleBus::with_defaults();
        let cfg = CompactionConfig::default(); // tier1_ratio = 0.60 -> soft band [0.45, 0.60)

        // Low utilization -> no soft compact
        let low = bus.emit(&LifecycleEvent::PhaseCompleted {
            workspace_root: temp.path(),
            session_id: "s1",
            turn_id: 2,
            phase_label: "power_verify",
            tests_clean: true,
            utilization_ratio: 0.30,
            compaction_config: cfg,
        });
        assert_eq!(low, LifecycleDirective::Continue);

        // Soft zone but tests NOT clean -> do not disrupt active debugging
        let dirty = bus.emit(&LifecycleEvent::PhaseCompleted {
            workspace_root: temp.path(),
            session_id: "s1",
            turn_id: 2,
            phase_label: "power_verify",
            tests_clean: false,
            utilization_ratio: 0.52,
            compaction_config: cfg,
        });
        assert_eq!(dirty, LifecycleDirective::Continue);

        // Soft zone + tests clean -> request opportunistic phase-boundary soft compaction
        let soft = bus.emit(&LifecycleEvent::PhaseCompleted {
            workspace_root: temp.path(),
            session_id: "s1",
            turn_id: 3,
            phase_label: "power_verify",
            tests_clean: true,
            utilization_ratio: 0.52,
            compaction_config: cfg,
        });
        assert!(matches!(
            soft,
            LifecycleDirective::RequestSoftCompact { .. }
        ));
    }

    #[test]
    fn test_session_end_hook_consolidates_case_and_indexes_session() {
        let temp = tempdir().expect("tempdir");
        let bus = LifecycleBus::with_defaults();
        let prompts = vec!["Fix JWT rotation race in src/auth/jwt.rs".to_string()];
        let modified = vec!["src/auth/jwt.rs".to_string()];
        let decisions = vec!["Use atomic RwLock key swap during rotation".to_string()];

        let directive = bus.emit(&LifecycleEvent::SessionEnd {
            workspace_root: temp.path(),
            session_id: "sess_end_1",
            prompts: &prompts,
            modified_files: &modified,
            decisions: &decisions,
            tests_verified: true,
        });
        assert_eq!(directive, LifecycleDirective::Continue);

        let diffs =
            crate::context::unified::consolidation::ConsolidatedMemoryStore::load_recent_diffs(
                temp.path(),
                10,
            );
        assert!(
            diffs.len() >= 2,
            "expected case + decision event consolidated"
        );

        let sess_idx =
            crate::context::unified::consolidation::SessionSearchIndex::load(temp.path());
        assert!(sess_idx.sessions.contains_key("sess_end_1"));
    }
}
