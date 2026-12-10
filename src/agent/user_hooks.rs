//! Declarative User Hooks (`[[hooks]]` in `config.toml`) wired into `LifecycleBus` & `ToolPipeline`.
//!
//! Enables developers to attach arbitrary local scripts or checks to `PreToolUse`, `PostToolUse`,
//! `PreCompact`, `PostCompact`, `SessionStart`, `SessionEnd`, and `PhaseCompleted` directly in
//! global (`~/.config/minicode/config.toml`) or workspace (`.minicode/config.toml`) config —
//! with zero `/commands`, zero regexes, strict timeouts, secret-scrubbed environments, structured
//! JSON stdin payloads, and non-zero exit / JSON veto support on `PreToolUse`.

use crate::agent::lifecycle::{AgentLifecycleHook, LifecycleDirective, LifecycleEvent};
use crate::agent::types::ToolResult;
use crate::constants::{BLOCKED_PREFIXES, SECRET_PATTERNS, WHITELIST_ENV_VARS};
use crate::sandbox::redact::SecretRedactor;
use crate::tools::middleware::{AdmissionDecision, ToolContext, ToolMiddleware};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DEFAULT_HOOK_TIMEOUT_MS: u64 = 5_000;
const MIN_HOOK_TIMEOUT_MS: u64 = 100;
const MAX_HOOK_TIMEOUT_MS: u64 = 60_000;
const MAX_HOOK_OUTPUT_BYTES: usize = 8_192;

fn default_hook_timeout_ms() -> u64 {
    DEFAULT_HOOK_TIMEOUT_MS
}

fn default_true() -> bool {
    true
}

/// Typed lifecycle / tool hook trigger event configured via `[[hooks]]` in `config.toml`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum UserHookEvent {
    #[serde(alias = "PreToolUse")]
    PreToolUse,
    #[serde(alias = "PostToolUse")]
    PostToolUse,
    #[serde(alias = "PreCompact")]
    PreCompact,
    #[serde(alias = "PostCompact")]
    PostCompact,
    #[serde(alias = "SessionStart")]
    SessionStart,
    #[serde(alias = "SessionEnd")]
    SessionEnd,
    #[serde(alias = "PhaseCompleted")]
    PhaseCompleted,
}

impl UserHookEvent {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PreToolUse => "pre_tool_use",
            Self::PostToolUse => "post_tool_use",
            Self::PreCompact => "pre_compact",
            Self::PostCompact => "post_compact",
            Self::SessionStart => "session_start",
            Self::SessionEnd => "session_end",
            Self::PhaseCompleted => "phase_completed",
        }
    }
}

/// Failure handling policy when a user hook exits non-zero or times out.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HookErrorPolicy {
    /// Veto/block `PreToolUse` execution on non-zero exit or timeout.
    #[serde(alias = "Block")]
    Block,
    /// Log a warning and allow execution to continue.
    #[serde(alias = "Warn")]
    Warn,
}

/// Declarative user hook entry deserialized from `[[hooks]]` in `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserHookConfig {
    /// Optional human-readable hook label (defaults to event name + command prefix).
    #[serde(default)]
    pub name: Option<String>,
    /// Lifecycle or tool trigger event.
    pub event: UserHookEvent,
    /// Shell command to execute in `workspace_root` with structured JSON payload on `stdin`.
    pub command: String,
    /// Optional exact or prefix-wildcard (`foo_*`) tool filter for `PreToolUse`/`PostToolUse`.
    /// Empty matches all tools.
    #[serde(default, alias = "tool_match")]
    pub tools: Vec<String>,
    /// Hard wall-clock timeout in milliseconds (default `5000`, clamped to `100..=60000`).
    #[serde(default = "default_hook_timeout_ms")]
    pub timeout_ms: u64,
    /// Failure handling (`block` default for `PreToolUse`; `warn` default for observational events).
    #[serde(default)]
    pub on_error: Option<HookErrorPolicy>,
    /// Toggle hook on/off without removing its config block.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl UserHookConfig {
    #[must_use]
    pub fn effective_name(&self) -> String {
        if let Some(ref n) = self.name {
            let trimmed = n.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        let preview: String = self.command.trim().chars().take(28).collect();
        format!("{}:{}", self.event.as_str(), preview)
    }

    #[must_use]
    pub fn effective_timeout_ms(&self) -> u64 {
        self.timeout_ms
            .clamp(MIN_HOOK_TIMEOUT_MS, MAX_HOOK_TIMEOUT_MS)
    }

    #[must_use]
    pub fn effective_on_error(&self) -> HookErrorPolicy {
        self.on_error.unwrap_or(match self.event {
            UserHookEvent::PreToolUse => HookErrorPolicy::Block,
            _ => HookErrorPolicy::Warn,
        })
    }

    /// Pure deterministic tool matcher: exact case-insensitive match or trailing `*` prefix match.
    #[must_use]
    pub fn matches_tool(&self, tool_name: &str) -> bool {
        if self.tools.is_empty() {
            return true;
        }
        let target = tool_name.trim().to_ascii_lowercase();
        let canonical = crate::tools::meta::canonical_name(&target);
        self.tools.iter().any(|raw| {
            let pat = raw.trim().to_ascii_lowercase();
            if pat.is_empty() || pat == "*" {
                return true;
            }
            if let Some(prefix) = pat.strip_suffix('*') {
                target.starts_with(prefix) || canonical.starts_with(prefix)
            } else {
                target == pat || canonical == pat
            }
        })
    }
}

/// Structured decision emitted by an executed user hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookDecision {
    Allow,
    Block { reason: String },
    Advisory { note: String },
}

/// Complete redacted execution telemetry of one user hook invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookRunOutcome {
    pub hook_name: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
    pub decision: HookDecision,
}

#[derive(Debug, Deserialize)]
struct HookJsonResponse {
    #[serde(default)]
    decision: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

fn read_bounded<R: Read>(mut reader: R, max_bytes: usize) -> String {
    let mut buf = Vec::with_capacity(max_bytes.min(1024));
    let mut limited = (&mut reader).take(max_bytes as u64);
    let _ = limited.read_to_end(&mut buf);
    // Drain remainder to avoid SIGPIPE in the child process.
    let mut sink = std::io::sink();
    let _ = std::io::copy(&mut reader, &mut sink);
    SecretRedactor::global().redact(&String::from_utf8_lossy(&buf))
}

fn build_hook_command(
    command_str: &str,
    workspace_root: &Path,
    event: UserHookEvent,
    tool_name: Option<&str>,
) -> Command {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(command_str);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let shell = crate::sandbox::env::resolve_preferred_shell();
        let mut c = Command::new(shell);
        c.arg("-c").arg(command_str);
        c
    };

    cmd.current_dir(workspace_root);
    cmd.env_clear();

    for &var_name in WHITELIST_ENV_VARS {
        if let Ok(val) = std::env::var(var_name) {
            cmd.env(var_name, val);
        }
    }
    for (key, val) in std::env::vars() {
        let key_upper = key.to_ascii_uppercase();
        let is_sensitive = SECRET_PATTERNS.iter().any(|&pat| key_upper.contains(pat));
        let has_blocked_prefix = BLOCKED_PREFIXES
            .iter()
            .any(|&pfx| key_upper.starts_with(pfx));
        if !is_sensitive && !has_blocked_prefix && !WHITELIST_ENV_VARS.contains(&key.as_str()) {
            cmd.env(key, val);
        }
    }

    cmd.env("MINICODE_HOOK_EVENT", event.as_str());
    cmd.env("MINICODE_WORKSPACE", workspace_root);
    if let Some(tool) = tool_name {
        cmd.env("MINICODE_HOOK_TOOL", tool);
    }

    cmd.stdin(Stdio::piped());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd
}

/// Executes a configured [`UserHookConfig`] synchronously with strict timeout, JSON stdin
/// payload, secret-scrubbed env, bounded stdout/stderr capture, and optional JSON veto parsing.
#[must_use]
pub fn execute_user_hook(
    hook: &UserHookConfig,
    workspace_root: &Path,
    tool_name: Option<&str>,
    payload: &serde_json::Value,
) -> HookRunOutcome {
    let hook_name = hook.effective_name();
    let trimmed_cmd = hook.command.trim();
    if trimmed_cmd.is_empty() {
        return HookRunOutcome {
            hook_name,
            exit_code: Some(0),
            timed_out: false,
            stdout: String::new(),
            stderr: String::new(),
            decision: HookDecision::Allow,
        };
    }

    let mut cmd = build_hook_command(trimmed_cmd, workspace_root, hook.event, tool_name);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let reason = format!("Failed to spawn hook '{}': {}", hook_name, e);
            tracing::warn!(hook = %hook_name, error = %e, "User hook spawn failed");
            let decision = if hook.event == UserHookEvent::PreToolUse
                && hook.effective_on_error() == HookErrorPolicy::Block
            {
                HookDecision::Block {
                    reason: reason.clone(),
                }
            } else {
                HookDecision::Allow
            };
            return HookRunOutcome {
                hook_name,
                exit_code: None,
                timed_out: false,
                stdout: String::new(),
                stderr: reason,
                decision,
            };
        }
    };

    // Feed structured JSON payload on stdin and close immediately so child receives EOF.
    let payload_bytes = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&payload_bytes);
        let _ = stdin.write_all(b"\n");
    }

    let stdout_handle = child
        .stdout
        .take()
        .map(|s| std::thread::spawn(move || read_bounded(s, MAX_HOOK_OUTPUT_BYTES)));
    let stderr_handle = child
        .stderr
        .take()
        .map(|s| std::thread::spawn(move || read_bounded(s, MAX_HOOK_OUTPUT_BYTES)));

    let timeout = Duration::from_millis(hook.effective_timeout_ms());
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let mut exit_code: Option<i32> = None;

    let mut poll_ms = 5u64;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_code = status.code();
                break;
            }
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                let rem = deadline.saturating_duration_since(now);
                std::thread::sleep(rem.min(Duration::from_millis(poll_ms)));
                poll_ms = (poll_ms.saturating_mul(2)).min(25);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }

    let stdout = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    let decision =
        interpret_hook_decision(hook, &hook_name, exit_code, timed_out, &stdout, &stderr);

    HookRunOutcome {
        hook_name,
        exit_code,
        timed_out,
        stdout,
        stderr,
        decision,
    }
}

fn interpret_hook_decision(
    hook: &UserHookConfig,
    hook_name: &str,
    exit_code: Option<i32>,
    timed_out: bool,
    stdout: &str,
    stderr: &str,
) -> HookDecision {
    let stdout_trimmed = stdout.trim();
    let stderr_trimmed = stderr.trim();

    if timed_out {
        let reason = format!(
            "Hook '{}' timed out after {}ms",
            hook_name,
            hook.effective_timeout_ms()
        );
        tracing::warn!(hook = %hook_name, timeout_ms = hook.effective_timeout_ms(), "User hook timed out");
        return if hook.event == UserHookEvent::PreToolUse
            && hook.effective_on_error() == HookErrorPolicy::Block
        {
            HookDecision::Block { reason }
        } else {
            HookDecision::Allow
        };
    }

    // Optional structured JSON directive on stdout: `{"decision":"block","reason":"..."}`
    if stdout_trimmed.starts_with('{') && stdout_trimmed.ends_with('}') {
        if let Ok(parsed) = serde_json::from_str::<HookJsonResponse>(stdout_trimmed) {
            if hook.event == UserHookEvent::PreToolUse
                && parsed.decision.as_deref().is_some_and(|d| {
                    d.eq_ignore_ascii_case("block") || d.eq_ignore_ascii_case("deny")
                })
            {
                let reason = parsed
                    .reason
                    .filter(|r| !r.trim().is_empty())
                    .unwrap_or_else(|| format!("Blocked by hook '{}'", hook_name));
                return HookDecision::Block { reason };
            }
            if let Some(note) = parsed.note.filter(|n| !n.trim().is_empty()) {
                return HookDecision::Advisory { note };
            }
        }
    }

    if exit_code != Some(0) {
        let detail = if !stderr_trimmed.is_empty() {
            stderr_trimmed
        } else if !stdout_trimmed.is_empty() {
            stdout_trimmed
        } else {
            "non-zero exit status"
        };
        let code_label = exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".to_string());
        let reason = format!("Hook '{}' exited ({code_label}): {detail}", hook_name);
        tracing::warn!(hook = %hook_name, exit_code = ?exit_code, "User hook returned non-zero status");
        if hook.event == UserHookEvent::PreToolUse
            && hook.effective_on_error() == HookErrorPolicy::Block
        {
            return HookDecision::Block { reason };
        }
        return HookDecision::Allow;
    }

    if hook.event == UserHookEvent::PostToolUse && !stdout_trimmed.is_empty() {
        let clipped: String = stdout_trimmed.chars().take(600).collect();
        return HookDecision::Advisory { note: clipped };
    }

    HookDecision::Allow
}

/// Bridges `[[hooks]]` lifecycle entries (`SessionStart`, `SessionEnd`, `PreCompact`,
/// `PostCompact`, `PhaseCompleted`) directly into [`crate::agent::lifecycle::LifecycleBus`].
pub struct UserLifecycleHookBridge {
    hooks: Vec<UserHookConfig>,
}

impl UserLifecycleHookBridge {
    #[must_use]
    pub fn new(hooks: Vec<UserHookConfig>) -> Self {
        let filtered = hooks
            .into_iter()
            .filter(|h| {
                h.enabled
                    && !matches!(
                        h.event,
                        UserHookEvent::PreToolUse | UserHookEvent::PostToolUse
                    )
            })
            .collect();
        Self { hooks: filtered }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }
}

impl AgentLifecycleHook for UserLifecycleHookBridge {
    fn name(&self) -> &'static str {
        "user_declarative_hooks"
    }

    fn on_event(&self, event: &LifecycleEvent<'_>) -> LifecycleDirective {
        let (target_event, workspace_root, payload) = match event {
            LifecycleEvent::SessionStart {
                workspace_root,
                session_id,
            } => (
                UserHookEvent::SessionStart,
                *workspace_root,
                serde_json::json!({
                    "event": "session_start",
                    "workspace_root": workspace_root.display().to_string(),
                    "session_id": session_id,
                }),
            ),
            LifecycleEvent::SessionEnd {
                workspace_root,
                session_id,
                prompts,
                modified_files,
                decisions,
                tests_verified,
            } => (
                UserHookEvent::SessionEnd,
                *workspace_root,
                serde_json::json!({
                    "event": "session_end",
                    "workspace_root": workspace_root.display().to_string(),
                    "session_id": session_id,
                    "prompt_count": prompts.len(),
                    "modified_files": modified_files,
                    "decisions": decisions,
                    "tests_verified": tests_verified,
                }),
            ),
            LifecycleEvent::PreCompact {
                workspace_root,
                session_id,
                turn_id,
                utilization_ratio,
                tokens_before,
                anchor,
            } => (
                UserHookEvent::PreCompact,
                *workspace_root,
                serde_json::json!({
                    "event": "pre_compact",
                    "workspace_root": workspace_root.display().to_string(),
                    "session_id": session_id,
                    "turn_id": turn_id,
                    "utilization_ratio": utilization_ratio,
                    "tokens_before": tokens_before,
                    "modified_files": anchor.files_modified.iter().collect::<Vec<_>>(),
                    "key_decisions": anchor.key_decisions,
                }),
            ),
            LifecycleEvent::PostCompact {
                workspace_root,
                session_id,
                turn_id,
                tier,
                tokens_before,
                tokens_after,
            } => (
                UserHookEvent::PostCompact,
                *workspace_root,
                serde_json::json!({
                    "event": "post_compact",
                    "workspace_root": workspace_root.display().to_string(),
                    "session_id": session_id,
                    "turn_id": turn_id,
                    "tier": tier,
                    "tokens_before": tokens_before,
                    "tokens_after": tokens_after,
                }),
            ),
            LifecycleEvent::PhaseCompleted {
                workspace_root,
                session_id,
                turn_id,
                phase_label,
                tests_clean,
                utilization_ratio,
                ..
            } => (
                UserHookEvent::PhaseCompleted,
                *workspace_root,
                serde_json::json!({
                    "event": "phase_completed",
                    "workspace_root": workspace_root.display().to_string(),
                    "session_id": session_id,
                    "turn_id": turn_id,
                    "phase_label": phase_label,
                    "tests_clean": tests_clean,
                    "utilization_ratio": utilization_ratio,
                }),
            ),
        };

        for hook in &self.hooks {
            if hook.event != target_event {
                continue;
            }
            let outcome = execute_user_hook(hook, workspace_root, None, &payload);
            tracing::debug!(
                hook = %outcome.hook_name,
                event = target_event.as_str(),
                exit_code = ?outcome.exit_code,
                timed_out = outcome.timed_out,
                "Executed declarative user lifecycle hook"
            );
        }

        LifecycleDirective::Continue
    }
}

/// Bridges `PreToolUse` and `PostToolUse` `[[hooks]]` entries directly into
/// [`crate::tools::middleware::ToolPipeline`].
pub struct UserToolHookMiddleware {
    pre_hooks: Vec<UserHookConfig>,
    post_hooks: Vec<UserHookConfig>,
}

impl UserToolHookMiddleware {
    #[must_use]
    pub fn new(hooks: Vec<UserHookConfig>) -> Self {
        let mut pre_hooks = Vec::new();
        let mut post_hooks = Vec::new();
        for h in hooks {
            if !h.enabled {
                continue;
            }
            match h.event {
                UserHookEvent::PreToolUse => pre_hooks.push(h),
                UserHookEvent::PostToolUse => post_hooks.push(h),
                _ => {}
            }
        }
        Self {
            pre_hooks,
            post_hooks,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pre_hooks.is_empty() && self.post_hooks.is_empty()
    }
}

impl ToolMiddleware for UserToolHookMiddleware {
    fn before(&self, ctx: &ToolContext<'_>) -> AdmissionDecision {
        if self.pre_hooks.is_empty() {
            return AdmissionDecision::Allow;
        }
        let payload = serde_json::json!({
            "event": "pre_tool_use",
            "workspace_root": ctx.workspace_root.display().to_string(),
            "tool_name": ctx.tool_name,
            "arguments": ctx.args,
        });

        for hook in &self.pre_hooks {
            if !hook.matches_tool(ctx.tool_name) {
                continue;
            }
            let outcome =
                execute_user_hook(hook, ctx.workspace_root, Some(ctx.tool_name), &payload);
            if let HookDecision::Block { reason } = outcome.decision {
                let msg = format!(
                    "Blocked `{}` by user PreToolUse hook `{}`: {}",
                    ctx.tool_name, outcome.hook_name, reason
                );
                return AdmissionDecision::ShortCircuit(ToolResult {
                    tool_id: String::new(),
                    tool_name: ctx.tool_name.to_string(),
                    success: false,
                    output: msg.clone(),
                    display_output: msg,
                    duration_ms: 0,
                });
            }
        }

        AdmissionDecision::Allow
    }

    fn after(&self, ctx: &ToolContext<'_>, mut result: ToolResult) -> ToolResult {
        if self.post_hooks.is_empty() {
            return result;
        }
        let preview: String = result.output.chars().take(1_024).collect();
        let payload = serde_json::json!({
            "event": "post_tool_use",
            "workspace_root": ctx.workspace_root.display().to_string(),
            "tool_name": ctx.tool_name,
            "arguments": ctx.args,
            "success": result.success,
            "duration_ms": result.duration_ms,
            "output_preview": preview,
        });

        for hook in &self.post_hooks {
            if !hook.matches_tool(ctx.tool_name) {
                continue;
            }
            let outcome =
                execute_user_hook(hook, ctx.workspace_root, Some(ctx.tool_name), &payload);
            if let HookDecision::Advisory { note } = outcome.decision {
                if !result.output.ends_with('\n') && !result.output.is_empty() {
                    result.output.push('\n');
                }
                result
                    .output
                    .push_str(&format!("[hook:{}] {}", outcome.hook_name, note));
            }
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::lifecycle::LifecycleBus;
    use crate::tools::middleware::ToolPipeline;
    use std::sync::Arc;
    use tempfile::tempdir;

    #[test]
    fn test_user_hook_toml_deserialization_and_tool_matching() {
        #[derive(Deserialize)]
        struct Wrapper {
            #[serde(default)]
            hooks: Vec<UserHookConfig>,
        }

        let toml_str = r#"
[[hooks]]
name = "guard-shell"
event = "PreToolUse"
command = "exit 0"
tools = ["exec_cmd", "git_*"]
timeout_ms = 2500
on_error = "block"

[[hooks]]
event = "session_end"
command = "echo done"
"#;
        let parsed: Wrapper = toml::from_str(toml_str).expect("parse hooks toml");
        assert_eq!(parsed.hooks.len(), 2);

        let h0 = &parsed.hooks[0];
        assert_eq!(h0.event, UserHookEvent::PreToolUse);
        assert_eq!(h0.effective_name(), "guard-shell");
        assert_eq!(h0.effective_timeout_ms(), 2500);
        assert_eq!(h0.effective_on_error(), HookErrorPolicy::Block);
        assert!(h0.matches_tool("exec_cmd"));
        assert!(h0.matches_tool("git_commit"));
        assert!(h0.matches_tool("git_push"));
        assert!(!h0.matches_tool("read_file"));

        let h1 = &parsed.hooks[1];
        assert_eq!(h1.event, UserHookEvent::SessionEnd);
        assert_eq!(h1.effective_on_error(), HookErrorPolicy::Warn);
        assert!(h1.matches_tool("anything"));
    }

    #[cfg(unix)]
    #[test]
    fn test_pre_tool_use_veto_by_exit_code_and_json_and_warn_override() {
        let temp = tempdir().expect("tempdir");

        // 1. Non-zero exit blocks PreToolUse by default
        let blocking_hook = UserHookConfig {
            name: Some("deny-rm".to_string()),
            event: UserHookEvent::PreToolUse,
            command: "echo 'rm forbidden by policy' >&2; exit 2".to_string(),
            tools: vec!["exec_cmd".to_string()],
            timeout_ms: 2_000,
            on_error: None,
            enabled: true,
        };
        let pipeline = ToolPipeline::with_user_hooks(vec![blocking_hook]);
        let args = serde_json::json!({"command": "rm -rf /"});
        let decision = pipeline.run_before("call_1", "exec_cmd", temp.path(), &args);
        match decision {
            AdmissionDecision::ShortCircuit(res) => {
                assert!(!res.success);
                assert!(res.output.contains("deny-rm"));
                assert!(res.output.contains("rm forbidden by policy"));
            }
            AdmissionDecision::Allow => panic!("Expected PreToolUse hook to block exec_cmd"),
        }

        // Unmatched tool passes cleanly
        let allow_read = pipeline.run_before(
            "call_2",
            "read_file",
            temp.path(),
            &serde_json::json!({"path": "README.md"}),
        );
        assert!(matches!(allow_read, AdmissionDecision::Allow));

        // 2. Structured JSON veto on exit 0 also blocks
        let json_veto = UserHookConfig {
            name: Some("json-gate".to_string()),
            event: UserHookEvent::PreToolUse,
            command: r#"printf '{"decision":"block","reason":"manual approval needed"}'"#
                .to_string(),
            tools: vec!["write_*".to_string()],
            timeout_ms: 2_000,
            on_error: None,
            enabled: true,
        };
        let pipeline2 = ToolPipeline::with_user_hooks(vec![json_veto]);
        match pipeline2.run_before("call_3", "write_file", temp.path(), &serde_json::json!({})) {
            AdmissionDecision::ShortCircuit(res) => {
                assert!(!res.success);
                assert!(res.output.contains("manual approval needed"));
            }
            AdmissionDecision::Allow => panic!("Expected JSON veto to block write_file"),
        }

        // 3. on_error = "warn" lets PreToolUse proceed despite non-zero exit
        let warn_hook = UserHookConfig {
            name: Some("soft-check".to_string()),
            event: UserHookEvent::PreToolUse,
            command: "exit 1".to_string(),
            tools: vec!["exec_cmd".to_string()],
            timeout_ms: 2_000,
            on_error: Some(HookErrorPolicy::Warn),
            enabled: true,
        };
        let pipeline3 = ToolPipeline::with_user_hooks(vec![warn_hook]);
        assert!(matches!(
            pipeline3.run_before("call_4", "exec_cmd", temp.path(), &args),
            AdmissionDecision::Allow
        ));
    }

    #[cfg(unix)]
    #[test]
    fn test_post_tool_use_and_session_end_receive_json_payloads_and_enforce_timeout() {
        let temp = tempdir().expect("tempdir");
        let post_capture = temp.path().join("post_payload.json");
        let session_capture = temp.path().join("session_end_payload.json");

        let post_hook = UserHookConfig {
            name: Some("audit-write".to_string()),
            event: UserHookEvent::PostToolUse,
            command: format!("cat > '{}' && printf 'lint-ok'", post_capture.display()),
            tools: vec!["write_file".to_string()],
            timeout_ms: 2_000,
            on_error: None,
            enabled: true,
        };
        let pipeline = ToolPipeline::with_user_hooks(vec![post_hook]);
        let initial = ToolResult {
            tool_id: "t1".to_string(),
            tool_name: "write_file".to_string(),
            success: true,
            output: "Wrote src/app.rs".to_string(),
            display_output: String::new(),
            duration_ms: 7,
        };
        let after = pipeline.run(
            initial,
            "write_file",
            temp.path(),
            &serde_json::json!({"path": "src/app.rs"}),
            None,
        );
        assert!(after.output.contains("[hook:audit-write] lint-ok"));
        let captured_post: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&post_capture).expect("read post json"))
                .expect("parse post json");
        assert_eq!(captured_post["event"], "post_tool_use");
        assert_eq!(captured_post["tool_name"], "write_file");
        assert_eq!(captured_post["success"], true);

        // SessionEnd through LifecycleBus
        let session_hook = UserHookConfig {
            name: Some("session-audit".to_string()),
            event: UserHookEvent::SessionEnd,
            command: format!("cat > '{}'", session_capture.display()),
            tools: vec![],
            timeout_ms: 2_000,
            on_error: None,
            enabled: true,
        };
        let mut bus = LifecycleBus::new();
        bus.register(Arc::new(UserLifecycleHookBridge::new(vec![session_hook])));
        bus.emit(&LifecycleEvent::SessionEnd {
            workspace_root: temp.path(),
            session_id: "sess_hook_42",
            prompts: &["fix bug".to_string()],
            modified_files: &["src/lib.rs".to_string()],
            decisions: &["keep zero regex".to_string()],
            tests_verified: true,
        });
        let captured_sess: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&session_capture).expect("read session json"),
        )
        .expect("parse session json");
        assert_eq!(captured_sess["event"], "session_end");
        assert_eq!(captured_sess["session_id"], "sess_hook_42");
        assert_eq!(captured_sess["tests_verified"], true);

        // Hard timeout terminates runaway hook promptly
        let runaway = UserHookConfig {
            name: Some("slow-hook".to_string()),
            event: UserHookEvent::PreToolUse,
            command: "sleep 10".to_string(),
            tools: vec![],
            timeout_ms: 150,
            on_error: Some(HookErrorPolicy::Block),
            enabled: true,
        };
        let start = Instant::now();
        let outcome = execute_user_hook(
            &runaway,
            temp.path(),
            Some("exec_cmd"),
            &serde_json::json!({}),
        );
        assert!(outcome.timed_out);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(matches!(outcome.decision, HookDecision::Block { .. }));
    }
}
