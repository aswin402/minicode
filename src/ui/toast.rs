//! Minimalist, high-signal floating TUI Toast & Notification overlay engine.
//!
//! Renders non-blocking, auto-expiring notification cards anchored at the top-right
//! of the terminal viewport. All geometry, word wrapping, TTL progress hairlines, and
//! color tokens are computed dynamically from the terminal `Rect`, active `Theme`,
//! and structured `AgentEvent` / runtime state.

use crate::agent::types::AgentEvent;
use crate::ui::theme::Theme;
use crate::ui::view::TimelineView;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Semantic category of a floating TUI notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
    Subagent,
    Task,
    Skill,
}

/// Declarative symbol palette mapping all 7 `ToastKind` categories for a `ToastSymbolTheme`.
#[derive(Debug, Clone, Copy)]
pub struct ToastSymbolPalette {
    pub theme: crate::config::ToastSymbolTheme,
    /// Ordered by `ToastKind::index()`: `[Success, Info, Warning, Error, Subagent, Task, Skill]`
    pub glyphs: [&'static str; 7],
}

pub const TOAST_SYMBOL_PALETTES: &[ToastSymbolPalette] = &[
    ToastSymbolPalette {
        theme: crate::config::ToastSymbolTheme::Ascii,
        glyphs: ["✓", "i", "!", "x", "@", "#", "*"],
    },
    ToastSymbolPalette {
        theme: crate::config::ToastSymbolTheme::Geometric,
        glyphs: ["✓", "◈", "△", "✗", "◉", "◆", "✦"],
    },
    ToastSymbolPalette {
        theme: crate::config::ToastSymbolTheme::Emoji,
        glyphs: ["✅", "💡", "⚠️", "❌", "🤖", "📋", "🧠"],
    },
    ToastSymbolPalette {
        theme: crate::config::ToastSymbolTheme::Kaomoji,
        glyphs: [
            "(•‿•)",
            "(・_・)",
            "(°△°)",
            "(×_×)",
            "(◉_◉)",
            "(ง•_•)ง",
            "(✧_✧)",
        ],
    },
    ToastSymbolPalette {
        theme: crate::config::ToastSymbolTheme::Cyber,
        glyphs: ["✔", "▸", "⚡", "✖", "❖", "⚙", "✧"],
    },
    ToastSymbolPalette {
        theme: crate::config::ToastSymbolTheme::Bracket,
        glyphs: ["[OK]", "[i]", "[!]", "[ERR]", "[BOT]", "[TSK]", "[SKL]"],
    },
    ToastSymbolPalette {
        theme: crate::config::ToastSymbolTheme::Technical,
        glyphs: ["✓", "◈", "△", "✗", "❖", "⎇", "⚡"],
    },
    ToastSymbolPalette {
        theme: crate::config::ToastSymbolTheme::NerdFont,
        // Placeholder fallback entries; `ToastKind::glyph_for` dynamically resolves via `ui::icons::nf`
        // so non-Nerd-Font terminals never render hollow `▯` tofu boxes.
        glyphs: ["✓", "◉", "△", "✗", "❖", "⎇", "✦"],
    },
];

impl ToastKind {
    /// Zero-based slot index into `ToastSymbolPalette::glyphs`.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Success => 0,
            Self::Info => 1,
            Self::Warning => 2,
            Self::Error => 3,
            Self::Subagent => 4,
            Self::Task => 5,
            Self::Skill => 6,
        }
    }

    /// Resolves the semantic accent color dynamically from the active `Theme`.
    #[must_use]
    pub fn accent_color(self, theme: &Theme) -> Color {
        match self {
            Self::Success => theme.success,
            Self::Info => theme.info,
            Self::Warning => theme.warning,
            Self::Error => theme.destructive,
            Self::Subagent => theme.highlight,
            Self::Task => theme.brand_accent,
            Self::Skill => theme.brand_accent,
        }
    }

    /// Resolves the status indicator glyph for the configured `ToastSymbolTheme` via table lookup.
    #[must_use]
    pub fn glyph_for(self, symbol_theme: crate::config::ToastSymbolTheme) -> &'static str {
        if symbol_theme == crate::config::ToastSymbolTheme::NerdFont {
            use crate::ui::icons::{nf, NerdIcon};
            return match self {
                Self::Success => nf(NerdIcon::Check),
                Self::Info => nf(NerdIcon::Info),
                Self::Warning => nf(NerdIcon::Warning),
                Self::Error => nf(NerdIcon::Error),
                Self::Subagent => nf(NerdIcon::Bot),
                Self::Task => nf(NerdIcon::Checklist),
                Self::Skill => nf(NerdIcon::Think),
            };
        }
        let idx = self.index();
        TOAST_SYMBOL_PALETTES
            .iter()
            .find_map(|palette| (palette.theme == symbol_theme).then_some(palette.glyphs[idx]))
            .unwrap_or(TOAST_SYMBOL_PALETTES[0].glyphs[idx])
    }

    /// Default status indicator glyph (`ToastSymbolTheme::Ascii`).
    #[must_use]
    pub fn glyph(self) -> &'static str {
        self.glyph_for(crate::config::ToastSymbolTheme::default())
    }

    /// Default time-to-live derived from notification severity.
    #[must_use]
    pub const fn default_ttl(self) -> Duration {
        match self {
            Self::Error | Self::Warning => Duration::from_millis(5500),
            Self::Subagent | Self::Task | Self::Skill => Duration::from_millis(4500),
            Self::Success | Self::Info => Duration::from_millis(3800),
        }
    }
}

struct SkillActionDescriptor {
    action: &'static str,
    title: &'static str,
    badge: &'static str,
    verb: &'static str,
}

const SKILL_ACTION_DESCRIPTORS: &[SkillActionDescriptor] = &[
    SkillActionDescriptor {
        action: "loaded",
        title: "Skill Loaded",
        badge: "Loaded",
        verb: "Loaded into active workspace",
    },
    SkillActionDescriptor {
        action: "using",
        title: "Using Skill",
        badge: "Active",
        verb: "Applying domain guidelines",
    },
    SkillActionDescriptor {
        action: "saved",
        title: "Skill Saved",
        badge: "Saved",
        verb: "Persisted to MiniVault",
    },
    SkillActionDescriptor {
        action: "unloaded",
        title: "Skill Unloaded",
        badge: "Removed",
        verb: "Removed from project scope",
    },
];

struct ToolCallToastRule {
    kind: ToastKind,
    dedup_scope: &'static str,
    tools: &'static [&'static str],
    title: &'static str,
    badge: &'static str,
    arg_keys: &'static [&'static str],
    fallback_msg: &'static str,
}

const TOOL_CALL_TOAST_RULES: &[ToolCallToastRule] = &[
    ToolCallToastRule {
        kind: ToastKind::Skill,
        dedup_scope: "skill_inspect",
        tools: &[
            "vault_show",
            "vault_skill_show",
            "skill_show",
            "kit_skill_show",
            "minikit_skill_show",
        ],
        title: "Using Skill",
        badge: "Inspect",
        arg_keys: &["name", "skill_name"],
        fallback_msg: "Inspecting skill guidelines.",
    },
    ToolCallToastRule {
        kind: ToastKind::Skill,
        dedup_scope: "skill_load",
        tools: &[
            "vault_load",
            "vault_skill_load",
            "skill_load",
            "kit_skill_install",
            "minikit_skill_install",
            "vault_bundle_load",
            "vault_ingest",
            "vault_source_ingest",
        ],
        title: "Loading Skill",
        badge: "Load",
        arg_keys: &["name", "skill_name", "bundle", "uri"],
        fallback_msg: "Loading skill into active project.",
    },
    ToolCallToastRule {
        kind: ToastKind::Skill,
        dedup_scope: "skill_save",
        tools: &[
            "vault_create",
            "vault_skill_create",
            "skill_create",
            "vault_update",
            "vault_skill_update",
            "skill_update",
            "vault_patch",
            "vault_skill_patch",
            "skill_patch",
            "vault_gotcha_add",
        ],
        title: "Saving Skill",
        badge: "Vault",
        arg_keys: &["name", "trigger"],
        fallback_msg: "Persisting skill knowledge to MiniVault.",
    },
    ToolCallToastRule {
        kind: ToastKind::Skill,
        dedup_scope: "brainstorm",
        tools: &["power_brainstorm", "minipower_brainstorm"],
        title: "Socratic Discovery",
        badge: "Discovery",
        arg_keys: &["topic", "title", "goal", "domain"],
        fallback_msg: "Running architecture & intent discovery (source edits locked).",
    },
    ToolCallToastRule {
        kind: ToastKind::Success,
        dedup_scope: "decision",
        tools: &["record_decision"],
        title: "Decision Recorded",
        badge: "Decision",
        arg_keys: &["id_or_title", "title", "topic", "decision"],
        fallback_msg: "Persisting architectural decision to .minicode/decisions.md.",
    },
    ToolCallToastRule {
        kind: ToastKind::Task,
        dedup_scope: "plan",
        tools: &["power_plan", "minipower_plan", "create_plan"],
        title: "Plan Review",
        badge: "Review",
        arg_keys: &["topic", "title", "goal"],
        fallback_msg: "Validating tactical implementation steps.",
    },
    ToolCallToastRule {
        kind: ToastKind::Info,
        dedup_scope: "review",
        tools: &["power_review", "minipower_review"],
        title: "Adversarial Review",
        badge: "Review",
        arg_keys: &["stage", "task_name"],
        fallback_msg: "Auditing diff for spec compliance and code quality.",
    },
    ToolCallToastRule {
        kind: ToastKind::Task,
        dedup_scope: "verify",
        tools: &["power_verify", "minipower_verify"],
        title: "4-Gate Verification",
        badge: "Verify",
        arg_keys: &["test_command"],
        fallback_msg: "Executing pre-completion compiler & test verification.",
    },
    ToolCallToastRule {
        kind: ToastKind::Subagent,
        dedup_scope: "subagent_call",
        tools: &[
            "delegate_task",
            "dispatch_subagent",
            "spawn_subagent",
            "invoke_subagent",
            "fanout_subagents",
        ],
        title: "Dispatching MiniPub",
        badge: "MiniPub",
        arg_keys: &["category", "role", "id", "description", "prompt"],
        fallback_msg: "Spawning specialized subagent worker.",
    },
];

struct HeartbeatToastRule {
    tag: &'static str,
    kind: ToastKind,
    badge: &'static str,
}

const HEARTBEAT_TOAST_RULES: &[HeartbeatToastRule] = &[
    HeartbeatToastRule {
        tag: "ultrawork",
        kind: ToastKind::Skill,
        badge: "ULW",
    },
    HeartbeatToastRule {
        tag: "boulder",
        kind: ToastKind::Task,
        badge: "Boulder",
    },
    HeartbeatToastRule {
        tag: "ralph",
        kind: ToastKind::Task,
        badge: "Ralph",
    },
    HeartbeatToastRule {
        tag: "boomerang",
        kind: ToastKind::Subagent,
        badge: "MiniPub",
    },
];

/// A single live toast notification entry.
#[derive(Debug, Clone)]
pub struct ToastItem {
    #[allow(dead_code)]
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub message: String,
    pub badge: Option<String>,
    pub dedup_key: Option<String>,
    pub created_at: Instant,
    pub ttl: Duration,
}

impl ToastItem {
    #[must_use]
    pub fn is_expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.created_at) >= self.ttl
    }
}

/// Manages active floating toast notifications with in-place deduplication and TTL pruning.
#[derive(Debug)]
pub struct ToastManager {
    items: VecDeque<ToastItem>,
    next_id: u64,
    max_visible: usize,
    long_tool_threshold_ms: u64,
    long_turn_threshold_secs: u64,
}

impl Default for ToastManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ToastManager {
    #[must_use]
    pub fn new() -> Self {
        Self {
            items: VecDeque::new(),
            next_id: 1,
            max_visible: 3,
            long_tool_threshold_ms: 3000,
            long_turn_threshold_secs: 5,
        }
    }

    /// Removes expired toasts based on the current monotonic clock.
    pub fn prune_expired(&mut self, now: Instant) {
        self.items.retain(|item| !item.is_expired(now));
    }

    /// Returns true if there is at least one non-expired toast to render.
    #[allow(dead_code)]
    #[must_use]
    pub fn has_active(&mut self) -> bool {
        self.prune_expired(Instant::now());
        !self.items.is_empty()
    }

    /// Prunes expired items at `now` and returns the earliest upcoming expiration `Instant`
    /// across active toasts (`None` when no toasts are visible, allowing zero-CPU idle sleep).
    #[must_use]
    pub fn next_expiry_instant(&mut self, now: Instant) -> Option<Instant> {
        self.prune_expired(now);
        self.items
            .iter()
            .map(|item| item.created_at + item.ttl)
            .min()
    }

    /// Parses a status string and pushes a corresponding Toast notification.
    pub fn push_status(&mut self, message: impl Into<String>) {
        let msg = message.into();
        let trimmed = msg.trim();
        let kind = if trimmed.starts_with('✕') || trimmed.starts_with('✗') {
            ToastKind::Error
        } else if trimmed.starts_with('⚠') || trimmed.starts_with('⏸') {
            ToastKind::Warning
        } else if trimmed.starts_with('✔') || trimmed.starts_with('✓') || trimmed.starts_with('✨')
        {
            ToastKind::Success
        } else {
            ToastKind::Info
        };
        let clean_body = trimmed
            .trim_start_matches(['✔', '✓', '✕', '✗', '⚠', '⚙', '✨', 'ℹ', '⏸', '⏹', '⊘'])
            .trim();
        let title = match kind {
            ToastKind::Error => "Operation Failed",
            ToastKind::Warning => "System Warning",
            ToastKind::Success => "Action Completed",
            _ => "System Update",
        };
        self.push(
            kind,
            title,
            clean_body,
            None,
            Some("status_banner".to_string()),
        );
    }

    /// Pushes a new toast or updates an existing toast in-place when `dedup_key` matches.
    pub fn push(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        message: impl Into<String>,
        badge: Option<String>,
        dedup_key: Option<String>,
    ) {
        let now = Instant::now();
        self.prune_expired(now);

        let title_str = Self::first_line_clean(&title.into());
        let msg_str = Self::first_line_clean(&message.into());
        let badge = badge.map(|b| Self::first_line_clean(&b));
        if title_str.is_empty() && msg_str.is_empty() {
            return;
        }

        let ttl = kind.default_ttl();

        if let Some(ref key) = dedup_key {
            if let Some(existing) = self
                .items
                .iter_mut()
                .find(|item| item.dedup_key.as_deref() == Some(key.as_str()))
            {
                existing.kind = kind;
                existing.title = title_str;
                existing.message = msg_str;
                existing.badge = badge;
                existing.created_at = now;
                existing.ttl = ttl;
                return;
            }
        }

        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.items.push_back(ToastItem {
            id,
            kind,
            title: title_str,
            message: msg_str,
            badge,
            dedup_key,
            created_at: now,
            ttl,
        });

        while self.items.len() > self.max_visible {
            self.items.pop_front();
        }
    }

    /// Convenience helper for simple status notifications.
    #[allow(dead_code)]
    pub fn notify(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.push(kind, title, message, None, None);
    }

    /// Derives high-signal toast notifications directly from structured `AgentEvent` variants.
    pub fn ingest_agent_event(&mut self, event: &AgentEvent, turn_elapsed: Option<Duration>) {
        match event {
            AgentEvent::SubagentProgress {
                subagent_id,
                role,
                action,
                status,
                ..
            } => {
                if status == "started" || status == "spawned" {
                    let detail = Self::first_line_clean(action);
                    let msg = if detail.is_empty() {
                        format!("Worker \"{}\" launched.", role)
                    } else {
                        format!("\"{}\" — {}", role, detail)
                    };
                    self.push(
                        ToastKind::Subagent,
                        "Subagent Spawned",
                        msg,
                        Some(subagent_id.clone()),
                        Some(format!("subagent:{subagent_id}")),
                    );
                }
            }
            AgentEvent::SubagentCompleted {
                subagent_id,
                role,
                success,
                summary,
                ..
            } => {
                let kind = if *success {
                    ToastKind::Subagent
                } else {
                    ToastKind::Error
                };
                let title = if *success {
                    "Subagent Completed"
                } else {
                    "Subagent Failed"
                };
                let detail = Self::first_line_clean(summary);
                let msg = if detail.is_empty() {
                    format!("Task \"{}\" finished.", role)
                } else {
                    format!("\"{}\" — {}", role, detail)
                };
                self.push(
                    kind,
                    title,
                    msg,
                    Some(subagent_id.clone()),
                    Some(format!("subagent:{subagent_id}")),
                );
            }
            AgentEvent::PlanUpdated {
                phase_label,
                total_tasks,
                completed_tasks,
                active_task,
                ..
            } if *total_tasks > 0 => {
                let pct = (*completed_tasks * 100) / (*total_tasks);
                let badge = Some(format!("{completed_tasks}/{total_tasks} · {pct}%"));
                if *completed_tasks >= *total_tasks {
                    let title = phase_label
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("Plan Completed");
                    self.push(
                        ToastKind::Success,
                        title,
                        format!("All {total_tasks} plan tasks verified complete."),
                        badge,
                        Some("plan_progress".to_string()),
                    );
                } else if *completed_tasks > 0 {
                    let title = phase_label
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("Plan Step Completed");
                    let msg = active_task
                        .as_deref()
                        .map(|next| format!("Next: \"{next}\""))
                        .unwrap_or_else(|| {
                            format!("Completed {completed_tasks} of {total_tasks} steps.")
                        });
                    self.push(
                        ToastKind::Task,
                        title,
                        msg,
                        badge,
                        Some("plan_progress".to_string()),
                    );
                } else {
                    let title = phase_label
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("Plan Initialized");
                    let msg = active_task
                        .as_deref()
                        .map(|first| format!("Starting: \"{first}\""))
                        .unwrap_or_else(|| format!("{total_tasks} steps scheduled."));
                    self.push(
                        ToastKind::Info,
                        title,
                        msg,
                        Some(format!("0/{total_tasks}")),
                        Some("plan_progress".to_string()),
                    );
                }
            }
            AgentEvent::ApprovalRequest { tool, reason, .. } => {
                let detail = Self::first_line_clean(reason);
                self.push(
                    ToastKind::Warning,
                    "Approval Required",
                    if detail.is_empty() {
                        format!("Tool `{tool}` is waiting for confirmation.")
                    } else {
                        detail
                    },
                    Some(tool.clone()),
                    Some("approval_request".to_string()),
                );
            }
            AgentEvent::UserInquiry { request, .. } => {
                let q_count = request.questions.len();
                self.push(
                    ToastKind::Info,
                    "Clarification Requested",
                    if request.title.trim().is_empty() {
                        format!("{q_count} question(s) waiting for your input.")
                    } else {
                        request.title.clone()
                    },
                    Some(format!("{q_count}Q")),
                    Some("user_inquiry".to_string()),
                );
            }
            AgentEvent::ContextCompacted {
                tier,
                turns_summarized,
                tokens_before,
                tokens_after,
                savings_percent,
                ..
            } => {
                self.push(
                    ToastKind::Info,
                    "Context Compacted",
                    format!(
                        "Summarized {} turns ({}k → {}k tokens).",
                        turns_summarized,
                        tokens_before / 1000,
                        tokens_after / 1000
                    ),
                    Some(format!("-{savings_percent}% · T{tier}")),
                    Some("context_compaction".to_string()),
                );
            }
            AgentEvent::GitCommit {
                hash,
                message,
                files,
                ..
            } => {
                let short_hash: String = hash
                    .split_whitespace()
                    .next()
                    .unwrap_or(hash.as_str())
                    .chars()
                    .take(7)
                    .collect();
                let subject = message
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("Workspace changes committed");
                let clean_file_count = files
                    .iter()
                    .filter(|f| !f.trim_start_matches("./").starts_with(".minicode/"))
                    .count();
                let badge = match clean_file_count {
                    0 => short_hash,
                    1 => format!("{short_hash} · 1 file"),
                    n => format!("{short_hash} · {n} files"),
                };
                self.push(
                    ToastKind::Success,
                    "Git Commit",
                    subject,
                    Some(badge),
                    Some("git_commit".to_string()),
                );
            }
            AgentEvent::AntiThrashTripped { intervention, .. } => {
                let line = intervention
                    .lines()
                    .find(|l| {
                        let t = l.trim();
                        !t.is_empty() && !t.starts_with('[')
                    })
                    .unwrap_or("Adaptive loop intervention applied.");
                self.push(
                    ToastKind::Warning,
                    "Loop Guardrail Active",
                    line.trim_start_matches('•').trim(),
                    Some("Guard".to_string()),
                    Some("anti_thrash".to_string()),
                );
            }
            AgentEvent::Error {
                message, retrying, ..
            } => {
                let kind = if *retrying {
                    ToastKind::Warning
                } else {
                    ToastKind::Error
                };
                let title = if *retrying {
                    "Retrying Request"
                } else {
                    "Execution Error"
                };
                self.push(
                    kind,
                    title,
                    message.clone(),
                    retrying.then(|| "Retry".to_string()),
                    Some("agent_error".to_string()),
                );
            }
            AgentEvent::SkillActivity {
                action,
                skills,
                detail,
                ..
            } if !skills.is_empty() => {
                let desc = SKILL_ACTION_DESCRIPTORS
                    .iter()
                    .find(|d| d.action.eq_ignore_ascii_case(action))
                    .unwrap_or(&SKILL_ACTION_DESCRIPTORS[1]);
                let joined = skills
                    .iter()
                    .take(3)
                    .map(|s| format!("`{s}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let suffix = if skills.len() > 3 {
                    format!(" +{}", skills.len() - 3)
                } else {
                    String::new()
                };
                let msg = match detail.as_deref().map(Self::first_line_clean) {
                    Some(ref d) if !d.is_empty() => format!("{joined}{suffix} — {d}"),
                    _ => format!("{joined}{suffix} · {}", desc.verb),
                };
                let badge = if skills.len() > 1 {
                    Some(format!("{} · {}", skills.len(), desc.badge))
                } else {
                    Some(desc.badge.to_string())
                };
                self.push(
                    ToastKind::Skill,
                    desc.title,
                    msg,
                    badge,
                    Some(format!("skill:{}", desc.action)),
                );
            }
            AgentEvent::ToolCall { tool, args, .. } => {
                if let Some(rule) = TOOL_CALL_TOAST_RULES
                    .iter()
                    .find(|r| r.tools.contains(&tool.as_str()))
                {
                    let target = rule
                        .arg_keys
                        .iter()
                        .find_map(|k| args.get(*k).and_then(|v| v.as_str()))
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let msg = match target {
                        Some(name) => format!("`{name}` — {}", rule.fallback_msg),
                        None => rule.fallback_msg.to_string(),
                    };
                    self.push(
                        rule.kind,
                        rule.title,
                        msg,
                        Some(rule.badge.to_string()),
                        Some(format!("tool_call:{}:{}", rule.dedup_scope, tool)),
                    );
                }
            }
            AgentEvent::Heartbeat { status, .. } => {
                if let Some(rest) = status.strip_prefix("toast:") {
                    let mut parts = rest.splitn(3, '\t');
                    if let (Some(tag), Some(title), Some(msg)) =
                        (parts.next(), parts.next(), parts.next())
                    {
                        let rule = HEARTBEAT_TOAST_RULES
                            .iter()
                            .find(|r| r.tag.eq_ignore_ascii_case(tag))
                            .unwrap_or(&HEARTBEAT_TOAST_RULES[1]);
                        self.push(
                            rule.kind,
                            title,
                            msg,
                            Some(rule.badge.to_string()),
                            Some(format!("hb_toast:{}", rule.tag)),
                        );
                    }
                }
            }
            AgentEvent::ToolResult {
                tool,
                success,
                output,
                duration_ms,
                ..
            } => {
                let dur_badge = Some(Self::format_duration(Duration::from_millis(*duration_ms)));
                if !*success {
                    let reason = Self::first_line_clean(output);
                    let title = format!("{} Rejected", TimelineView::format_tool_title(tool));
                    self.push(
                        ToastKind::Warning,
                        title,
                        if reason.is_empty() {
                            format!("Tool `{tool}` returned an error.")
                        } else {
                            reason
                        },
                        dur_badge,
                        Some(format!("tool_err:{tool}")),
                    );
                } else if *duration_ms >= self.long_tool_threshold_ms
                    || matches!(
                        tool.as_str(),
                        "minitask"
                            | "kit_stack_add"
                            | "power_verify"
                            | "archive_plan"
                            | "browser_action"
                            | "browser_screenshot"
                            | "dev_start"
                            | "process_start"
                    )
                {
                    let human_tool = TimelineView::format_tool_title(tool);
                    let summary = Self::first_line_clean(output);
                    let msg = if summary.is_empty() {
                        format!(
                            "Task \"{human_tool}\" finished in {}.",
                            Self::format_duration(Duration::from_millis(*duration_ms))
                        )
                    } else {
                        summary
                    };
                    self.push(
                        ToastKind::Task,
                        format!("{human_tool} Completed"),
                        msg,
                        dur_badge,
                        Some(format!("tool_done:{tool}")),
                    );
                }
            }
            AgentEvent::TurnEnd {
                status,
                total_tokens_used,
                ..
            } => {
                if let Some(elapsed) = turn_elapsed {
                    if elapsed.as_secs() >= self.long_turn_threshold_secs {
                        let is_ok = status == crate::constants::TURN_STATUS_COMPLETE;
                        let dur_str = Self::format_duration(elapsed);
                        self.push(
                            if is_ok {
                                ToastKind::Success
                            } else {
                                ToastKind::Warning
                            },
                            if is_ok {
                                "Background Turn Completed"
                            } else {
                                "Turn Paused"
                            },
                            format!(
                                "Finished in {} ({:.1}k tokens).",
                                dur_str,
                                *total_tokens_used as f64 / 1000.0
                            ),
                            Some(dur_str),
                            Some("turn_end".to_string()),
                        );
                    }
                }
            }
            _ => {}
        }
    }

    /// Formats a `Duration` into a compact human-readable string (`"420ms"`, `"27s"`, `"3m 41s"`).
    #[must_use]
    pub fn format_duration(dur: Duration) -> String {
        let total_ms = dur.as_millis();
        if total_ms < 1000 {
            format!("{total_ms}ms")
        } else {
            let total_secs = dur.as_secs();
            if total_secs < 60 {
                format!("{total_secs}s")
            } else {
                let mins = total_secs / 60;
                let secs = total_secs % 60;
                if secs == 0 {
                    format!("{mins}m")
                } else {
                    format!("{mins}m {secs}s")
                }
            }
        }
    }

    fn first_line_clean(input: &str) -> String {
        let first = input
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("");
        crate::ui::markdown::MarkdownRenderer::normalize_status_glyphs(first)
            .trim()
            .to_string()
    }

    /// Word-wraps `text` into lines of at most `max_width` terminal cells.
    fn wrap_text(text: &str, max_width: usize, max_lines: usize) -> Vec<String> {
        if max_width == 0 || max_lines == 0 {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut current = String::new();
        let mut current_w = 0;
        let mut overflowed = false;

        for word in text.split_whitespace() {
            let word_w = UnicodeWidthStr::width(word);
            let sep_w = usize::from(!current.is_empty());
            if current_w + sep_w + word_w <= max_width {
                if !current.is_empty() {
                    current.push(' ');
                    current_w += 1;
                }
                current.push_str(word);
                current_w += word_w;
            } else {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    if lines.len() >= max_lines {
                        overflowed = true;
                        break;
                    }
                }
                if word_w <= max_width {
                    current.push_str(word);
                    current_w = word_w;
                } else {
                    let (truncated, w) = Self::fit_width(word, max_width);
                    current = truncated;
                    current_w = w;
                }
            }
        }

        if !current.is_empty() && lines.len() < max_lines {
            lines.push(current);
        }

        if overflowed {
            if let Some(last) = lines.last_mut() {
                let (fitted, _) = Self::fit_width(&format!("{last}…"), max_width);
                *last = fitted;
            }
        }

        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    /// Truncates a string to fit within `max_width` cells.
    fn fit_width(text: &str, max_width: usize) -> (String, usize) {
        let mut out = String::new();
        let mut w = 0;
        let total_w = UnicodeWidthStr::width(text);
        if total_w <= max_width {
            return (text.to_string(), total_w);
        }
        let limit = max_width.saturating_sub(1);
        for ch in text.chars() {
            let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
            if w + cw > limit {
                break;
            }
            out.push(ch);
            w += cw;
        }
        out.push('…');
        w += 1;
        (out, w)
    }

    /// Renders all active toasts anchored at the top-right of `area` using the default `OpenCode` style.
    #[allow(dead_code)]
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        self.render_with_style(frame, area, theme, crate::config::ToastStyle::OpenCode);
    }

    /// Renders all active toasts anchored at the top-right of `area` using the configured `ToastStyle` and default symbols.
    pub fn render_with_style(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        theme: &Theme,
        style: crate::config::ToastStyle,
    ) {
        self.render_with_style_and_symbols(
            frame,
            area,
            theme,
            style,
            crate::config::ToastSymbolTheme::default(),
        );
    }

    /// Renders all active toasts anchored at the top-right of `area` using the configured `ToastStyle` and `ToastSymbolTheme`.
    pub fn render_with_style_and_symbols(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        theme: &Theme,
        style: crate::config::ToastStyle,
        symbol_theme: crate::config::ToastSymbolTheme,
    ) {
        let now = Instant::now();
        self.prune_expired(now);
        if self.items.is_empty() || area.width < 24 || area.height < 4 {
            return;
        }

        // Dynamic viewport-proportional width constraints (zero fixed magic dimensions)
        let right_margin: u16 = (area.width / 60).clamp(1, 3);
        let top_margin: u16 = if area.height >= 8 { 2 } else { 1 };
        let min_card_w = (area.width / 3)
            .max(36)
            .min(area.width.saturating_sub(right_margin + 1)) as usize;
        let max_card_w = ((area.width as usize * 48) / 100)
            .max(min_card_w)
            .min(area.width.saturating_sub(right_margin + 1) as usize);

        let mut cursor_y = area.y.saturating_add(top_margin);

        // Render newest at the top of the stack
        for item in self.items.iter().rev() {
            let accent = item.kind.accent_color(theme);
            let effective_symbol_theme = match style {
                crate::config::ToastStyle::NerdFont => crate::config::ToastSymbolTheme::NerdFont,
                crate::config::ToastStyle::Kaomoji => crate::config::ToastSymbolTheme::Kaomoji,
                crate::config::ToastStyle::Emoji => crate::config::ToastSymbolTheme::Emoji,
                crate::config::ToastStyle::Ascii => crate::config::ToastSymbolTheme::Bracket,
                _ => symbol_theme,
            };
            let glyph = item.kind.glyph_for(effective_symbol_theme);
            let glyph_w = UnicodeWidthStr::width(glyph);
            let badge_text = item.badge.as_deref().unwrap_or("");
            let badge_extra = match style {
                crate::config::ToastStyle::PoshPill if !badge_text.is_empty() => 4,
                crate::config::ToastStyle::NerdFont if !badge_text.is_empty() => 4,
                _ => 2,
            };
            let badge_w = if badge_text.is_empty() {
                0
            } else {
                UnicodeWidthStr::width(badge_text) + badge_extra
            };

            let (left_border, right_border) = match style {
                crate::config::ToastStyle::OpenCode => ("┃  ", "  ┃"),
                crate::config::ToastStyle::Rounded
                | crate::config::ToastStyle::RoundedPadded
                | crate::config::ToastStyle::Bracket
                | crate::config::ToastStyle::NerdFont
                | crate::config::ToastStyle::Emoji => ("│  ", "  │"),
                crate::config::ToastStyle::Kaomoji => ("   ", "   "),
                crate::config::ToastStyle::Ascii => ("|  ", "  |"),
                crate::config::ToastStyle::LeftBar | crate::config::ToastStyle::PoshPill => {
                    ("┃  ", "   ")
                }
                crate::config::ToastStyle::CradleRound
                | crate::config::ToastStyle::CradleSquare
                | crate::config::ToastStyle::LRound
                | crate::config::ToastStyle::LSquare => ("│  ", "   "),
            };
            let side_pad =
                UnicodeWidthStr::width(left_border) + UnicodeWidthStr::width(right_border);

            let header_natural_w =
                side_pad + glyph_w + 1 + UnicodeWidthStr::width(item.title.as_str()) + badge_w + 3;
            let msg_natural_w = side_pad + UnicodeWidthStr::width(item.message.as_str()) + 4;
            let card_w = header_natural_w
                .max(msg_natural_w)
                .clamp(min_card_w, max_card_w);

            let content_w = card_w.saturating_sub(side_pad);
            let msg_budget = content_w.saturating_sub(2);
            let wrapped_msg = Self::wrap_text(&item.message, msg_budget, 2);

            let top_lines_count: usize = match style {
                crate::config::ToastStyle::RoundedPadded => 2,
                crate::config::ToastStyle::LRound | crate::config::ToastStyle::LSquare => 0,
                _ => 1,
            };
            let bottom_lines_count: usize = match style {
                crate::config::ToastStyle::RoundedPadded => 2,
                _ => 1,
            };
            let card_h = (top_lines_count + 1 + wrapped_msg.len() + bottom_lines_count) as u16;

            if cursor_y.saturating_add(card_h) > area.y.saturating_add(area.height) {
                break;
            }

            let card_x = area
                .x
                .saturating_add(area.width.saturating_sub(card_w as u16 + right_margin));
            let card_rect = Rect {
                x: card_x,
                y: cursor_y,
                width: card_w as u16,
                height: card_h,
            };

            let rail_style = Style::default().fg(accent).bg(theme.bg_elevated);
            let bg_style = Style::default().bg(theme.bg_elevated);
            let title_style = Style::default()
                .fg(theme.text_primary)
                .bg(theme.bg_elevated)
                .add_modifier(Modifier::BOLD);
            let glyph_style = Style::default()
                .fg(accent)
                .bg(theme.bg_elevated)
                .add_modifier(Modifier::BOLD);
            let badge_style = Style::default().fg(accent).bg(theme.bg_elevated);
            let msg_style = Style::default().fg(theme.muted).bg(theme.bg_elevated);

            let mut lines = Vec::with_capacity(card_h as usize);

            // 1. Top Frame / Breathing Row(s)
            Self::push_frame_lines(&mut lines, style, true, card_w, glyph, rail_style, bg_style);

            // 2. Header Row (`✔ Title ... badge`)
            let show_inline_glyph = style != crate::config::ToastStyle::Kaomoji;
            let glyph_prefix = if show_inline_glyph {
                format!("{glyph} ")
            } else {
                String::new()
            };
            let glyph_prefix_w = UnicodeWidthStr::width(glyph_prefix.as_str());
            let title_max_w = content_w.saturating_sub(glyph_prefix_w + badge_w);
            let (fitted_title, fitted_title_w) = Self::fit_width(&item.title, title_max_w);
            let used_header_w = glyph_prefix_w + fitted_title_w + badge_w;
            let spacer_w = content_w.saturating_sub(used_header_w);

            let mut header_spans = vec![Span::styled(left_border, rail_style)];
            if show_inline_glyph {
                header_spans.push(Span::styled(glyph_prefix, glyph_style));
            }
            header_spans.push(Span::styled(fitted_title, title_style));
            header_spans.push(Span::styled(" ".repeat(spacer_w), bg_style));
            if !badge_text.is_empty() {
                match style {
                    crate::config::ToastStyle::PoshPill => {
                        header_spans.push(Span::styled("  ", bg_style));
                        header_spans.push(Span::styled(
                            "\u{e0b6}",
                            Style::default().fg(theme.border).bg(theme.bg_elevated),
                        ));
                        header_spans.push(Span::styled(
                            badge_text.to_string(),
                            Style::default()
                                .fg(accent)
                                .bg(theme.border)
                                .add_modifier(Modifier::BOLD),
                        ));
                        header_spans.push(Span::styled(
                            "\u{e0b4}",
                            Style::default().fg(theme.border).bg(theme.bg_elevated),
                        ));
                    }
                    crate::config::ToastStyle::NerdFont => {
                        let clk = crate::ui::icons::nf(crate::ui::icons::NerdIcon::Clock);
                        header_spans
                            .push(Span::styled(format!("  {clk} {badge_text}"), badge_style));
                    }
                    _ => {
                        header_spans.push(Span::styled(format!("  {badge_text}"), badge_style));
                    }
                }
            }
            header_spans.push(Span::styled(right_border, rail_style));
            lines.push(Line::from(header_spans));

            // 3. Body Message Row(s)
            for msg_line in wrapped_msg {
                let fitted_w = UnicodeWidthStr::width(msg_line.as_str());
                let pad_w = msg_budget.saturating_sub(fitted_w);
                lines.push(Line::from(vec![
                    Span::styled(left_border, rail_style),
                    Span::styled("  ", bg_style),
                    Span::styled(msg_line, msg_style),
                    Span::styled(" ".repeat(pad_w), bg_style),
                    Span::styled(right_border, rail_style),
                ]));
            }

            // 4. Bottom Frame / Breathing Row(s)
            Self::push_frame_lines(
                &mut lines, style, false, card_w, glyph, rail_style, bg_style,
            );

            frame.render_widget(Clear, card_rect);
            let paragraph = Paragraph::new(lines).block(Block::default().style(bg_style));
            frame.render_widget(paragraph, card_rect);

            cursor_y = cursor_y.saturating_add(card_h + 1);
        }
    }

    fn push_frame_lines(
        lines: &mut Vec<Line<'static>>,
        style: crate::config::ToastStyle,
        is_top: bool,
        card_w: usize,
        glyph: &str,
        rail_style: Style,
        bg_style: Style,
    ) {
        let inner_w = card_w.saturating_sub(2);
        match style {
            crate::config::ToastStyle::OpenCode => {
                lines.push(Line::from(vec![
                    Span::styled("┃", rail_style),
                    Span::styled(" ".repeat(inner_w), bg_style),
                    Span::styled("┃", rail_style),
                ]));
            }
            crate::config::ToastStyle::Rounded
            | crate::config::ToastStyle::NerdFont
            | crate::config::ToastStyle::Emoji => {
                let (l, r) = if is_top {
                    ("╭", "╮")
                } else {
                    ("╰", "╯")
                };
                lines.push(Line::from(vec![
                    Span::styled(l, rail_style),
                    Span::styled("─".repeat(inner_w), rail_style),
                    Span::styled(r, rail_style),
                ]));
            }
            crate::config::ToastStyle::Kaomoji => {
                if is_top {
                    let prefix = format!("╭─ {glyph} ");
                    let prefix_w = UnicodeWidthStr::width(prefix.as_str());
                    let rem = card_w.saturating_sub(prefix_w + 1);
                    lines.push(Line::from(vec![
                        Span::styled("╭─ ", rail_style),
                        Span::styled(format!("{glyph} "), rail_style.add_modifier(Modifier::BOLD)),
                        Span::styled("─".repeat(rem), rail_style),
                        Span::styled("╮", rail_style),
                    ]));
                } else {
                    lines.push(Line::from(vec![
                        Span::styled("╰", rail_style),
                        Span::styled("─".repeat(inner_w), rail_style),
                        Span::styled("╯", rail_style),
                    ]));
                }
            }
            crate::config::ToastStyle::Ascii => {
                lines.push(Line::from(vec![
                    Span::styled("+", rail_style),
                    Span::styled("-".repeat(inner_w), rail_style),
                    Span::styled("+", rail_style),
                ]));
            }
            crate::config::ToastStyle::RoundedPadded => {
                let border = Line::from(vec![
                    Span::styled(if is_top { "╭" } else { "╰" }, rail_style),
                    Span::styled("─".repeat(inner_w), rail_style),
                    Span::styled(if is_top { "╮" } else { "╯" }, rail_style),
                ]);
                let pad = Line::from(vec![
                    Span::styled("│", rail_style),
                    Span::styled(" ".repeat(inner_w), bg_style),
                    Span::styled("│", rail_style),
                ]);
                if is_top {
                    lines.push(border);
                    lines.push(pad);
                } else {
                    lines.push(pad);
                    lines.push(border);
                }
            }
            crate::config::ToastStyle::Bracket => {
                let (l, r) = if is_top {
                    ("┌─", "─┐")
                } else {
                    ("└─", "─┘")
                };
                lines.push(Line::from(vec![
                    Span::styled(l, rail_style),
                    Span::styled(" ".repeat(card_w.saturating_sub(4)), bg_style),
                    Span::styled(r, rail_style),
                ]));
            }
            crate::config::ToastStyle::LeftBar | crate::config::ToastStyle::PoshPill => {
                lines.push(Line::from(vec![
                    Span::styled("┃", rail_style),
                    Span::styled(" ".repeat(card_w.saturating_sub(1)), bg_style),
                ]));
            }
            crate::config::ToastStyle::CradleRound | crate::config::ToastStyle::CradleSquare => {
                let round = matches!(style, crate::config::ToastStyle::CradleRound);
                if is_top {
                    let top_w = ((card_w * 42) / 100).max(14).min(card_w.saturating_sub(1));
                    let open_right = card_w.saturating_sub(top_w + 1);
                    lines.push(Line::from(vec![
                        Span::styled(if round { "╭" } else { "┌" }, rail_style),
                        Span::styled("─".repeat(top_w), rail_style),
                        Span::styled(" ".repeat(open_right), bg_style),
                    ]));
                } else {
                    lines.push(Line::from(vec![
                        Span::styled(if round { "╰" } else { "└" }, rail_style),
                        Span::styled("─".repeat(card_w.saturating_sub(1)), rail_style),
                    ]));
                }
            }
            crate::config::ToastStyle::LRound | crate::config::ToastStyle::LSquare => {
                if !is_top {
                    let corner = if matches!(style, crate::config::ToastStyle::LRound) {
                        "╰"
                    } else {
                        "└"
                    };
                    lines.push(Line::from(vec![
                        Span::styled(corner, rail_style),
                        Span::styled("─".repeat(card_w.saturating_sub(1)), rail_style),
                    ]));
                }
            }
        }
    }

    /// Renders a live, theme-colored miniature toast preview for `/theme` → `5. Toast Styles`.
    pub fn render_style_preview(
        style: crate::config::ToastStyle,
        symbol_theme: crate::config::ToastSymbolTheme,
        theme: &Theme,
    ) -> Vec<Line<'static>> {
        let kind = ToastKind::Success;
        let accent = kind.accent_color(theme);
        let eff_sym = match style {
            crate::config::ToastStyle::NerdFont => crate::config::ToastSymbolTheme::NerdFont,
            crate::config::ToastStyle::Kaomoji => crate::config::ToastSymbolTheme::Kaomoji,
            crate::config::ToastStyle::Emoji => crate::config::ToastSymbolTheme::Emoji,
            crate::config::ToastStyle::Ascii => crate::config::ToastSymbolTheme::Bracket,
            _ => symbol_theme,
        };
        let glyph = kind.glyph_for(eff_sym);
        let card_w = 46usize;
        let rail_st = Style::default().fg(accent).bg(theme.bg_elevated);
        let bg_st = Style::default().bg(theme.bg_elevated);
        let title_st = Style::default()
            .fg(theme.text_primary)
            .bg(theme.bg_elevated)
            .add_modifier(Modifier::BOLD);
        let glyph_st = Style::default()
            .fg(accent)
            .bg(theme.bg_elevated)
            .add_modifier(Modifier::BOLD);
        let badge_st = Style::default().fg(accent).bg(theme.bg_elevated);
        let msg_st = Style::default().fg(theme.muted).bg(theme.bg_elevated);

        let (lb, rb) = match style {
            crate::config::ToastStyle::OpenCode => ("┃  ", "  ┃"),
            crate::config::ToastStyle::Rounded
            | crate::config::ToastStyle::RoundedPadded
            | crate::config::ToastStyle::Bracket
            | crate::config::ToastStyle::NerdFont
            | crate::config::ToastStyle::Emoji => ("│  ", "  │"),
            crate::config::ToastStyle::Kaomoji => ("   ", "   "),
            crate::config::ToastStyle::Ascii => ("|  ", "  |"),
            crate::config::ToastStyle::LeftBar | crate::config::ToastStyle::PoshPill => {
                ("┃  ", "   ")
            }
            crate::config::ToastStyle::CradleRound
            | crate::config::ToastStyle::CradleSquare
            | crate::config::ToastStyle::LRound
            | crate::config::ToastStyle::LSquare => ("│  ", "   "),
        };
        let side_pad = UnicodeWidthStr::width(lb) + UnicodeWidthStr::width(rb);
        let content_w = card_w.saturating_sub(side_pad);

        let mut raw = Vec::new();
        Self::push_frame_lines(&mut raw, style, true, card_w, glyph, rail_st, bg_st);

        let show_inline = style != crate::config::ToastStyle::Kaomoji;
        let title = "Subagent Completed";
        let badge = "27s";
        let badge_w = match style {
            crate::config::ToastStyle::PoshPill | crate::config::ToastStyle::NerdFont => {
                badge.len() + 4
            }
            _ => badge.len() + 2,
        };
        let g_pfx = if show_inline {
            format!("{glyph} ")
        } else {
            String::new()
        };
        let used = UnicodeWidthStr::width(g_pfx.as_str()) + title.len() + badge_w;
        let sp = content_w.saturating_sub(used);

        let mut h_spans = vec![Span::styled(lb, rail_st)];
        if show_inline {
            h_spans.push(Span::styled(g_pfx, glyph_st));
        }
        h_spans.push(Span::styled(title, title_st));
        h_spans.push(Span::styled(" ".repeat(sp), bg_st));
        match style {
            crate::config::ToastStyle::PoshPill => {
                h_spans.push(Span::styled("  ", bg_st));
                h_spans.push(Span::styled(
                    "\u{e0b6}",
                    Style::default().fg(theme.border).bg(theme.bg_elevated),
                ));
                h_spans.push(Span::styled(
                    badge,
                    Style::default()
                        .fg(accent)
                        .bg(theme.border)
                        .add_modifier(Modifier::BOLD),
                ));
                h_spans.push(Span::styled(
                    "\u{e0b4}",
                    Style::default().fg(theme.border).bg(theme.bg_elevated),
                ));
            }
            crate::config::ToastStyle::NerdFont => {
                let clk = crate::ui::icons::nf(crate::ui::icons::NerdIcon::Clock);
                h_spans.push(Span::styled(format!("  {clk} {badge}"), badge_st));
            }
            _ => {
                h_spans.push(Span::styled(format!("  {badge}"), badge_st));
            }
        }
        h_spans.push(Span::styled(rb, rail_st));
        raw.push(Line::from(h_spans));

        let msg = "\"Security Auditor\" finished";
        let pad_m = content_w.saturating_sub(2 + msg.len());
        raw.push(Line::from(vec![
            Span::styled(lb, rail_st),
            Span::styled("  ", bg_st),
            Span::styled(msg, msg_st),
            Span::styled(" ".repeat(pad_m), bg_st),
            Span::styled(rb, rail_st),
        ]));

        Self::push_frame_lines(&mut raw, style, false, card_w, glyph, rail_st, bg_st);

        raw.into_iter()
            .map(|l| {
                let mut s = Vec::with_capacity(l.spans.len() + 1);
                s.push(Span::raw("  "));
                s.extend(l.spans);
                Line::from(s)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ToastStyle;
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn test_toast_deduplication_and_rendering_all_styles() {
        let mut mgr = ToastManager::new();
        mgr.push(
            ToastKind::Task,
            "Plan Step Completed",
            "Next: \"HeroSection.tsx\"",
            Some("1/16 · 6%".to_string()),
            Some("plan_progress".to_string()),
        );
        mgr.push(
            ToastKind::Task,
            "Plan Step Completed",
            "Next: \"Navbar.tsx\"",
            Some("2/16 · 12%".to_string()),
            Some("plan_progress".to_string()),
        );

        // In-place deduplication keeps exactly 1 item for the same dedup_key
        assert_eq!(mgr.items.len(), 1);
        assert_eq!(mgr.items[0].badge.as_deref(), Some("2/16 · 12%"));

        let theme = Theme::aura_dark();
        for style in [
            ToastStyle::OpenCode,
            ToastStyle::Rounded,
            ToastStyle::RoundedPadded,
            ToastStyle::Bracket,
            ToastStyle::LeftBar,
            ToastStyle::CradleRound,
            ToastStyle::CradleSquare,
            ToastStyle::LRound,
            ToastStyle::LSquare,
            ToastStyle::NerdFont,
            ToastStyle::Kaomoji,
            ToastStyle::Emoji,
            ToastStyle::Ascii,
            ToastStyle::PoshPill,
        ] {
            let backend = TestBackend::new(100, 24);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|frame| {
                    mgr.render_with_style(frame, frame.area(), &theme, style);
                })
                .unwrap();

            let buf = terminal.backend().buffer();
            let mut rendered_text = String::new();
            for y in 0..24 {
                for x in 0..100 {
                    rendered_text.push_str(buf[(x, y)].symbol());
                }
                rendered_text.push('\n');
            }
            assert!(rendered_text.contains("Plan Step Completed"));
            assert!(rendered_text.contains("2/16 · 12%"));
            assert!(rendered_text.contains("Next: \"Navbar.tsx\""));
        }
    }

    #[test]
    fn test_skill_toast_notifications_and_symbol_themes() {
        use crate::config::ToastSymbolTheme;

        assert_eq!(ToastKind::Subagent.glyph(), "❖");
        assert_eq!(ToastKind::Task.glyph(), "⚙");
        assert_eq!(ToastKind::Skill.glyph(), "✧");

        assert_eq!(ToastKind::Subagent.glyph_for(ToastSymbolTheme::Ascii), "@");
        assert_eq!(ToastKind::Task.glyph_for(ToastSymbolTheme::Ascii), "#");
        assert_eq!(ToastKind::Skill.glyph_for(ToastSymbolTheme::Ascii), "*");

        assert_eq!(
            ToastKind::Subagent.glyph_for(ToastSymbolTheme::Geometric),
            "◉"
        );
        assert_eq!(ToastKind::Task.glyph_for(ToastSymbolTheme::Geometric), "◆");
        assert_eq!(ToastKind::Skill.glyph_for(ToastSymbolTheme::Geometric), "✦");

        assert_eq!(ToastKind::Subagent.glyph_for(ToastSymbolTheme::Emoji), "🤖");
        assert_eq!(ToastKind::Task.glyph_for(ToastSymbolTheme::Emoji), "📋");
        assert_eq!(ToastKind::Skill.glyph_for(ToastSymbolTheme::Emoji), "🧠");

        assert_eq!(
            ToastKind::Subagent.glyph_for(ToastSymbolTheme::Kaomoji),
            "(◉_◉)"
        );
        assert_eq!(
            ToastKind::Task.glyph_for(ToastSymbolTheme::Kaomoji),
            "(ง•_•)ง"
        );
        assert_eq!(
            ToastKind::Skill.glyph_for(ToastSymbolTheme::Kaomoji),
            "(✧_✧)"
        );

        assert_eq!(ToastKind::Subagent.glyph_for(ToastSymbolTheme::Cyber), "❖");
        assert_eq!(ToastKind::Task.glyph_for(ToastSymbolTheme::Cyber), "⚙");
        assert_eq!(ToastKind::Skill.glyph_for(ToastSymbolTheme::Cyber), "✧");

        assert_eq!(
            ToastKind::Subagent.glyph_for(ToastSymbolTheme::Bracket),
            "[BOT]"
        );
        assert_eq!(
            ToastKind::Task.glyph_for(ToastSymbolTheme::Bracket),
            "[TSK]"
        );
        assert_eq!(
            ToastKind::Skill.glyph_for(ToastSymbolTheme::Bracket),
            "[SKL]"
        );

        let mut mgr = ToastManager::new();
        mgr.ingest_agent_event(
            &AgentEvent::SkillActivity {
                turn_id: 1,
                action: "loaded".to_string(),
                skills: vec!["frontend-design".to_string()],
                detail: Some("Activated via slash command".to_string()),
            },
            None,
        );
        assert_eq!(mgr.items.len(), 1);
        assert_eq!(mgr.items[0].kind, ToastKind::Skill);
        assert_eq!(mgr.items[0].title, "Skill Loaded");
        assert!(mgr.items[0].message.contains("`frontend-design`"));

        mgr.ingest_agent_event(
            &AgentEvent::SkillActivity {
                turn_id: 1,
                action: "using".to_string(),
                skills: vec!["systematic-debugging".to_string(), "rust-tokio".to_string()],
                detail: None,
            },
            None,
        );
        assert_eq!(mgr.items.len(), 2);
        assert_eq!(mgr.items[1].kind, ToastKind::Skill);
        assert_eq!(mgr.items[1].title, "Using Skill");
        assert_eq!(mgr.items[1].badge.as_deref(), Some("2 · Active"));
        assert!(mgr.items[1].message.contains("`systematic-debugging`"));

        // Verify declarative TOOL_CALL_TOAST_RULES and HEARTBEAT_TOAST_RULES
        let mut mgr2 = ToastManager::new();
        mgr2.ingest_agent_event(
            &AgentEvent::ToolCall {
                turn_id: 1,
                tool_id: "c1".to_string(),
                tool: "power_brainstorm".to_string(),
                args: serde_json::json!({"topic": "Auth Engine"}),
            },
            None,
        );
        assert_eq!(mgr2.items.len(), 1);
        assert_eq!(mgr2.items[0].title, "Socratic Discovery");
        assert_eq!(mgr2.items[0].badge.as_deref(), Some("Discovery"));

        mgr2.ingest_agent_event(
            &AgentEvent::Heartbeat {
                timestamp: String::new(),
                status: "toast:boulder\tBoulder Continuation (1/3)\tAdvancing to `Step 2`"
                    .to_string(),
                turn_id: Some(1),
            },
            None,
        );
        assert_eq!(mgr2.items.len(), 2);
        assert_eq!(mgr2.items[1].kind, ToastKind::Task);
        assert_eq!(mgr2.items[1].badge.as_deref(), Some("Boulder"));
    }

    #[test]
    fn test_toast_style_previews_cover_all_styles_and_zero_box_fallback() {
        let theme = Theme::aura_dark();
        let all_styles = [
            ToastStyle::OpenCode,
            ToastStyle::Rounded,
            ToastStyle::RoundedPadded,
            ToastStyle::Bracket,
            ToastStyle::LeftBar,
            ToastStyle::CradleRound,
            ToastStyle::CradleSquare,
            ToastStyle::LRound,
            ToastStyle::LSquare,
            ToastStyle::NerdFont,
            ToastStyle::Kaomoji,
            ToastStyle::Emoji,
            ToastStyle::Ascii,
            ToastStyle::PoshPill,
        ];
        for style in all_styles {
            let preview = ToastManager::render_style_preview(
                style,
                crate::config::ToastSymbolTheme::default(),
                &theme,
            );
            assert!(
                preview.len() >= 3,
                "style {:?} preview should have at least 3 rows",
                style
            );
            let joined: String = preview
                .iter()
                .map(|l| {
                    l.spans
                        .iter()
                        .map(|s| s.content.as_ref())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains("Subagent Completed"),
                "style {:?} preview missing title",
                style
            );
            if style == ToastStyle::Ascii {
                assert!(
                    joined.is_ascii(),
                    "ASCII toast preview must be pure 7-bit ASCII: {joined}"
                );
            }
            if style == ToastStyle::NerdFont {
                assert!(
                    !joined
                        .chars()
                        .any(|c| ('\u{EA60}'..='\u{F8FF}').contains(&c)),
                    "NerdFont toast preview in auto/fallback test mode must emit zero PUA glyphs: {joined}"
                );
            }
        }
    }
}
