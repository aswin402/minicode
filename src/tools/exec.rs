use crate::error::{Result, ToolError};
use crate::sandbox::env::build_sanitized_command;
#[cfg(target_os = "linux")]
use crate::sandbox::landlock::apply_landlock_sandbox;
use std::path::Path;
use std::time::Duration;

/// Resolves the context window token limit for tool execution.
/// First checks the global active context limit, then environment variables, then workspace configuration.
pub fn resolve_context_window(workspace_root: &Path) -> usize {
    let active = crate::context::budget::donut::get_active_context_limit();
    if active > 0 {
        return active;
    }

    if let Ok(val) = std::env::var("MINICODE_CONTEXT_WINDOW") {
        if let Ok(parsed) = val.parse::<usize>() {
            return parsed;
        }
    }

    if let Ok(model) = std::env::var("MINICODE_MODEL") {
        return crate::agent::models::get_model_context_limit(&model);
    }

    // Check workspace-local config.toml if it exists
    let local_cfg = workspace_root
        .join(crate::constants::WORKSPACE_DIR_NAME)
        .join(crate::constants::CONFIG_FILE_NAME);
    if local_cfg.exists() {
        if let Ok(content) = std::fs::read_to_string(&local_cfg) {
            if let Ok(val) = toml::from_str::<serde_json::Value>(&content) {
                if let Some(ctx) = val
                    .get("provider")
                    .and_then(|p| p.get("context_window"))
                    .and_then(|c| c.as_u64())
                {
                    return ctx as usize;
                }
                if let Some(model) = val
                    .get("provider")
                    .and_then(|p| p.get("model"))
                    .and_then(|m| m.as_str())
                {
                    return crate::agent::models::get_model_context_limit(model);
                }
            }
        }
    }

    0
}

static CONFIGURED_EXEC_TIMEOUT_SECS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(crate::constants::EXEC_DEFAULT_TIMEOUT_SECS);

/// Updates the configured base execution timeout from `config.agent.timeout` or CLI `--timeout`.
pub fn set_configured_exec_timeout(secs: u64) {
    CONFIGURED_EXEC_TIMEOUT_SECS.store(secs.max(5), std::sync::atomic::Ordering::Relaxed);
}

/// Returns the active configured base execution timeout in seconds.
pub fn get_configured_exec_timeout() -> u64 {
    CONFIGURED_EXEC_TIMEOUT_SECS
        .load(std::sync::atomic::Ordering::Relaxed)
        .max(5)
}

/// Determines the optimal execution timeout dynamically based on command characteristics,
/// environment configurations, and command workload intensity.
///
/// Prevents premature timeout when an LLM echoes schema defaults (e.g. 30s) on heavy build or install tasks,
/// while dynamically scaling time based on environment settings and hardware concurrency.
pub fn resolve_smart_exec_timeout(command_str: &str, explicit_timeout: Option<u64>) -> Duration {
    // 1. Dynamic base timeout from environment, runtime config.toml / CLI (-t), or default
    let env_timeout = std::env::var("MINICODE_CMD_TIMEOUT")
        .or_else(|_| std::env::var("MINICODE_TIMEOUT"))
        .ok()
        .and_then(|v| v.parse::<u64>().ok());

    let base_timeout_secs = env_timeout.unwrap_or_else(get_configured_exec_timeout);

    // 2. Classify command intensity and compute dynamic duration
    let cmd = command_str.trim().to_lowercase();
    let (dynamic_floor_secs, is_heavy) = compute_dynamic_command_floor(&cmd, base_timeout_secs);

    // 3. Resolve with explicit timeout (if provided by LLM or caller)
    if let Some(explicit) = explicit_timeout {
        if is_heavy {
            // If heavy task and caller passed a low explicit timeout (e.g. schema default 30s or lower),
            // dynamically elevate to dynamic_floor_secs.
            // If caller explicitly asked for more time (e.g. 300s), respect their choice.
            Duration::from_secs(std::cmp::max(explicit, dynamic_floor_secs))
        } else {
            // For standard lightweight commands, respect whatever explicit timeout the caller requested
            Duration::from_secs(explicit)
        }
    } else {
        Duration::from_secs(dynamic_floor_secs)
    }
}

/// Semantic workload category derived by token-stream analysis of a shell command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandWorkload {
    /// Fast inspection, version/help flag, or piped output filter (`ls`, `git status`, `--version`, `| head`).
    InstantProbe,
    /// Persistent server, listener, or file-watching daemon (`--watch`, `dev`, `serve`, `http.server`, trailing `&`).
    ServerDaemon,
    /// Network-bound dependency resolution or package synchronization (`install`, `sync`, `fetch`, `add`, `ci`).
    DependencyInstall,
    /// Compilation, test suite, typecheck, or bundle workload (`build`, `test`, `check`, `compile`, `pytest`, `tsc`).
    BuildOrTest,
    /// General script, runner, or multi-step automation task (`bash script.sh`, `python run.py`, `cargo run`).
    ManagedTask,
}

/// Structural token-stream profile of an arbitrary shell command across any language or stack.
#[derive(Debug, Clone)]
pub struct CommandProfile {
    pub program: String,
    pub action: Option<String>,
    pub task_slug: String,
    pub workload: CommandWorkload,
    pub port_hint: Option<u16>,
}

impl CommandProfile {
    const WRAPPERS: &'static [&'static str] = &[
        "nice", "nohup", "time", "env", "sudo", "stdbuf", "timeout", "chrt", "ionice", "taskset",
    ];

    const INSTANT_UTILITIES: &'static [&'static str] = &[
        "cd",
        "pushd",
        "popd",
        "export",
        "source",
        "unset",
        "set",
        "alias",
        "ulimit",
        "umask",
        "echo",
        "printf",
        "pwd",
        "ls",
        "cat",
        "head",
        "tail",
        "grep",
        "rg",
        "find",
        "which",
        "whereis",
        "uname",
        "whoami",
        "id",
        "date",
        "stat",
        "wc",
        "du",
        "df",
        "free",
        "nproc",
        "uptime",
        "tree",
        "tr",
        "cut",
        "sort",
        "uniq",
        "sed",
        "awk",
        "perl",
        "jq",
        "diff",
        "file",
        "realpath",
        "dirname",
        "basename",
        "readlink",
        "printenv",
        "type",
        "command",
        "hash",
        "ps",
        "pgrep",
        "kill",
        "pkill",
        "killall",
        "lsof",
        "ss",
        "netstat",
        "fuser",
        "mkdir",
        "rmdir",
        "rm",
        "cp",
        "mv",
        "touch",
        "chmod",
        "chown",
        "ln",
        "true",
        "false",
        "test",
        "sleep",
        "wait",
        "curl",
        "wget",
        "git",
        "gh",
        "md5sum",
        "sha256sum",
        "shasum",
        "base64",
        "xxd",
        "hexdump",
        "strings",
        "nl",
        "tac",
        "rev",
        "paste",
        "comm",
        "column",
        "fold",
        "fmt",
        "seq",
        "tee",
        "xargs",
    ];

    const FILLER_SUBCOMMANDS: &'static [&'static str] = &["run", "exec", "task", "x", "pip", "cmd"];

    const INSTALL_ACTIONS: &'static [&'static str] = &[
        "install", "i", "ci", "add", "sync", "fetch", "download", "restore", "update", "upgrade",
    ];

    const BUILD_TEST_ACTIONS: &'static [&'static str] = &[
        "build",
        "compile",
        "test",
        "check",
        "clippy",
        "bench",
        "bundle",
        "release",
        "package",
        "verify",
        "audit",
        "lint",
        "typecheck",
    ];

    const BUILD_TEST_PROGRAMS: &'static [&'static str] = &[
        "pytest",
        "vitest",
        "jest",
        "rspec",
        "phpunit",
        "mypy",
        "pyright",
        "ruff",
        "tsc",
        "rustc",
        "gcc",
        "g++",
        "clang",
        "clang++",
        "cmake",
        "ninja",
        "make",
        "golangci-lint",
    ];

    const SERVER_ACTIONS: &'static [&'static str] = &[
        "dev",
        "serve",
        "server",
        "preview",
        "watch",
        "listen",
        "up",
        "http-server",
        "simplehttpserver",
    ];

    const SERVER_PROGRAMS: &'static [&'static str] = &[
        "uvicorn",
        "gunicorn",
        "http-server",
        "vite",
        "next",
        "astro",
        "remix",
    ];

    const SERVER_FLAGS: &'static [&'static str] =
        &["--watch", "--reload", "--live-reload", "--hot", "--serve"];

    fn sanitize_slug(raw: &str) -> String {
        let stem = Path::new(raw)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(raw);
        Self::sanitize_module_slug(stem)
    }

    /// Normalizes a dotted module/package identifier (e.g. `http.server` -> `http-server`)
    /// without stripping the segment after `.` as a file extension.
    fn sanitize_module_slug(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        let mut last_dash = false;
        for ch in raw.chars() {
            if ch.is_ascii_alphanumeric() {
                out.push(ch.to_ascii_lowercase());
                last_dash = false;
            } else if !last_dash && !out.is_empty() {
                out.push('-');
                last_dash = true;
            }
        }
        out.trim_matches('-').to_string()
    }

    /// Parses a shell heredoc delimiter after `<<` (or `<<-`), returning `(unquoted_delimiter, strip_leading_tabs, next_byte_idx)`.
    fn parse_heredoc_delimiter(cmd: &str, after_lt_lt: usize) -> Option<(String, bool, usize)> {
        let bytes = cmd.as_bytes();
        let len = bytes.len();
        let mut pos = after_lt_lt;
        let mut strip_tabs = false;
        if pos < len && bytes[pos] == b'-' {
            strip_tabs = true;
            pos += 1;
        }
        while pos < len && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
            pos += 1;
        }
        if pos >= len || bytes[pos] == b'\n' {
            return None;
        }

        let mut delim = String::new();
        let mut q_single = false;
        let mut q_double = false;
        while pos < len {
            let ch = cmd[pos..].chars().next()?;
            let ch_len = ch.len_utf8();
            if q_single {
                if ch == '\'' {
                    q_single = false;
                } else {
                    delim.push(ch);
                }
                pos += ch_len;
                continue;
            }
            if q_double {
                if ch == '"' {
                    q_double = false;
                } else if ch == '\\' && pos + ch_len < len {
                    let next_ch = cmd[pos + ch_len..].chars().next()?;
                    delim.push(next_ch);
                    pos += ch_len + next_ch.len_utf8();
                    continue;
                } else {
                    delim.push(ch);
                }
                pos += ch_len;
                continue;
            }
            match ch {
                '\'' => {
                    q_single = true;
                    pos += ch_len;
                }
                '"' => {
                    q_double = true;
                    pos += ch_len;
                }
                '\\' if pos + ch_len < len => {
                    let next_ch = cmd[pos + ch_len..].chars().next()?;
                    delim.push(next_ch);
                    pos += ch_len + next_ch.len_utf8();
                }
                ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')' => break,
                _ => {
                    delim.push(ch);
                    pos += ch_len;
                }
            }
        }

        if delim.is_empty() {
            None
        } else {
            Some((delim, strip_tabs, pos))
        }
    }

    /// Consumes queued heredoc bodies starting right after a `\n` (at `body_start`), returning the index
    /// immediately after the final delimiter line (at its trailing `\n` or `cmd.len()`).
    fn consume_heredoc_bodies(
        cmd: &str,
        mut pos: usize,
        pending: &mut Vec<(String, bool)>,
    ) -> usize {
        let len = cmd.len();
        for (delim, strip_tabs) in pending.drain(..) {
            while pos < len {
                let line_end = cmd[pos..].find('\n').map(|rel| pos + rel).unwrap_or(len);
                let raw_line = cmd[pos..line_end]
                    .strip_suffix('\r')
                    .unwrap_or(&cmd[pos..line_end]);
                let candidate = if strip_tabs {
                    raw_line.trim_start_matches('\t')
                } else {
                    raw_line
                };
                pos = line_end;
                if candidate == delim {
                    break;
                }
                if pos < len && cmd.as_bytes()[pos] == b'\n' {
                    pos += 1;
                }
            }
        }
        pos
    }

    /// Splits a shell command string into top-level `(segment, terminated_by_bg_amp)` pairs separated by
    /// `;`, `\n`, `&&`, `||`, or standalone `&` while respecting single/double quotes, backslash escapes,
    /// subshell/brace grouping `(...)` / `{...}`, heredoc bodies (`<<EOF` / `<<-EOF`), and file-descriptor redirections.
    fn split_shell_segments(cmd: &str) -> Vec<(&str, bool)> {
        let bytes = cmd.as_bytes();
        let len = bytes.len();
        let mut segments = Vec::new();
        let mut start = 0usize;
        let mut i = 0usize;
        let mut in_single = false;
        let mut in_double = false;
        let mut escaped = false;
        let mut group_depth = 0usize;
        let mut pending_heredocs: Vec<(String, bool)> = Vec::new();

        while i < len {
            let b = bytes[i];
            if escaped {
                escaped = false;
                i += 1;
                continue;
            }
            if b == b'\\' && !in_single {
                escaped = true;
                i += 1;
                continue;
            }
            if b == b'\'' && !in_double {
                in_single = !in_single;
                i += 1;
                continue;
            }
            if b == b'"' && !in_single {
                in_double = !in_double;
                i += 1;
                continue;
            }
            if !in_single && !in_double {
                // Detect heredoc operator `<<` (excluding here-string `<<<`)
                if b == b'<'
                    && i + 1 < len
                    && bytes[i + 1] == b'<'
                    && (i + 2 >= len || bytes[i + 2] != b'<')
                {
                    if let Some((delim, strip_tabs, next_i)) =
                        Self::parse_heredoc_delimiter(cmd, i + 2)
                    {
                        pending_heredocs.push((delim, strip_tabs));
                        i = next_i;
                        continue;
                    }
                }
                if b == b'(' || b == b'{' {
                    group_depth += 1;
                    i += 1;
                    continue;
                }
                if b == b')' || b == b'}' {
                    group_depth = group_depth.saturating_sub(1);
                    i += 1;
                    continue;
                }
                if b == b'\n' && !pending_heredocs.is_empty() {
                    let after_body =
                        Self::consume_heredoc_bodies(cmd, i + 1, &mut pending_heredocs);
                    if group_depth == 0 {
                        let seg = cmd[start..after_body].trim();
                        if !seg.is_empty() {
                            segments.push((seg, false));
                        }
                        i = if after_body < len && bytes[after_body] == b'\n' {
                            after_body + 1
                        } else {
                            after_body
                        };
                        start = i;
                    } else {
                        i = if after_body < len && bytes[after_body] == b'\n' {
                            after_body + 1
                        } else {
                            after_body
                        };
                    }
                    continue;
                }
                if group_depth == 0 {
                    if b == b';' || b == b'\n' {
                        let seg = cmd[start..i].trim();
                        if !seg.is_empty() {
                            segments.push((seg, false));
                        }
                        i += 1;
                        start = i;
                        continue;
                    }
                    if (b == b'&' && i + 1 < len && bytes[i + 1] == b'&')
                        || (b == b'|' && i + 1 < len && bytes[i + 1] == b'|')
                    {
                        let seg = cmd[start..i].trim();
                        if !seg.is_empty() {
                            segments.push((seg, false));
                        }
                        i += 2;
                        start = i;
                        continue;
                    }
                    if b == b'&' {
                        let prev_is_redirect =
                            i > 0 && (bytes[i - 1] == b'>' || bytes[i - 1] == b'<');
                        let next_is_redirect = i + 1 < len && bytes[i + 1] == b'>';
                        if !prev_is_redirect && !next_is_redirect {
                            let seg = cmd[start..i].trim();
                            if !seg.is_empty() {
                                segments.push((seg, true));
                            }
                            i += 1;
                            start = i;
                            continue;
                        }
                    }
                }
            }
            i += 1;
        }

        if start < len {
            let seg = cmd[start..len].trim();
            if !seg.is_empty() {
                segments.push((seg, false));
            }
        }
        segments
    }

    /// Splits a single shell segment into whitespace-delimited words while keeping quoted
    /// substrings (`'...'`, `"..."`) and backslash-escaped spaces intact so variable assignments
    /// like `UA="Mozilla/5.0 (X11; Linux x86_64)..."` stay a single token.
    fn split_shell_words(seg: &str) -> Vec<&str> {
        let bytes = seg.as_bytes();
        let len = bytes.len();
        let mut words = Vec::new();
        let mut i = 0usize;
        while i < len {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len {
                break;
            }
            let start = i;
            let mut in_single = false;
            let mut in_double = false;
            let mut escaped = false;
            while i < len {
                let b = bytes[i];
                if escaped {
                    escaped = false;
                    i += 1;
                    continue;
                }
                if b == b'\\' && !in_single {
                    escaped = true;
                    i += 1;
                    continue;
                }
                if b == b'\'' && !in_double {
                    in_single = !in_single;
                    i += 1;
                    continue;
                }
                if b == b'"' && !in_single {
                    in_double = !in_double;
                    i += 1;
                    continue;
                }
                if !in_single && !in_double && b.is_ascii_whitespace() {
                    break;
                }
                i += 1;
            }
            words.push(&seg[start..i]);
        }
        words
    }

    /// Returns true if `flag` for execution wrapper `wrapper` consumes the following shell word as
    /// its value (e.g. `time -f "%e s"`, `timeout -s TERM`, `nice -n 19`, `sudo -u root`).
    fn wrapper_flag_takes_value(wrapper: &str, flag: &str) -> bool {
        matches!(
            (wrapper, flag),
            ("time", "-f" | "--format" | "-o" | "--output")
                | ("nice", "-n" | "--adjustment")
                | ("timeout", "-k" | "--kill-after" | "-s" | "--signal")
                | (
                    "stdbuf",
                    "-i" | "--input" | "-o" | "--output" | "-e" | "--error"
                )
                | (
                    "env",
                    "-u" | "--unset" | "-C" | "--chdir" | "-S" | "--split-string"
                )
                | (
                    "sudo",
                    "-u" | "-g" | "-C" | "-h" | "-p" | "-r" | "-t" | "-U"
                )
                | (
                    "ionice",
                    "-c" | "--class" | "-n" | "--classdata" | "-p" | "-P" | "-u"
                )
                | ("taskset", "-c" | "--cpu-list" | "-p" | "--pid")
                | ("chrt", "-p" | "--pid")
        )
    }

    /// Returns true if `tok` is a numeric scalar or GNU `timeout` duration (`180`, `30s`, `2m`, `1.5h`).
    fn is_duration_or_numeric_token(tok: &str) -> bool {
        let stripped = tok.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(tok);
        !stripped.is_empty()
            && stripped.chars().any(|c| c.is_ascii_digit())
            && stripped.chars().all(|c| c.is_ascii_digit() || c == '.')
    }

    /// Returns true if `seg` is a self-detaching subshell `( ... & )` that returns immediately to the parent shell.
    fn is_detached_subshell(seg: &str) -> bool {
        let t = seg.trim();
        if t.starts_with('(') && t.ends_with(')') && t.len() >= 3 {
            let inner = t[1..t.len() - 1].trim();
            return inner.ends_with('&') && !inner.ends_with("&&") && !inner.ends_with(">&");
        }
        false
    }

    /// Parses a shell command pipeline into a normalized `CommandProfile` without hardcoded command strings.
    pub fn analyze(command_str: &str) -> Self {
        let trimmed = command_str.trim();
        let top_segments = Self::split_shell_segments(trimmed);
        let has_trailing_amp = top_segments
            .last()
            .is_some_and(|&(seg, bg)| bg && !Self::is_detached_subshell(seg));
        let clean = if has_trailing_amp {
            trimmed.trim_end_matches('&').trim()
        } else {
            trimmed
        };

        // Detect trailing pipe into bounded output filter (| head, | tail, | wc, | grep, | cat)
        let has_pipe_pager = clean
            .rsplit_once('|')
            .and_then(|(_, rhs)| rhs.split_whitespace().next())
            .is_some_and(|pager| {
                let p = Self::sanitize_slug(pager);
                matches!(
                    p.as_str(),
                    "head" | "tail" | "wc" | "grep" | "rg" | "cat" | "sed" | "awk" | "jq"
                )
            });

        let mut selected_program = String::new();
        let mut selected_action: Option<String> = None;
        let mut selected_inline_eval = false;
        let mut selected_is_final_fg = true;
        let mut has_meta_flag = false;
        let mut has_server_flag = false;
        let mut port_hint: Option<u16> = None;

        let segments = Self::split_shell_segments(clean);
        // Identify the index of the last foreground (non-detached) segment
        let last_fg_idx = segments
            .iter()
            .rposition(|&(s, bg)| !bg && !Self::is_detached_subshell(s));

        for (seg_idx, (raw_seg, is_bg)) in segments.iter().copied().enumerate() {
            // Skip backgrounded mid-pipeline segments (`cmd & next_cmd`) and detached subshells (`(cmd &)`)
            // because the shell detaches them immediately and continues executing foreground stages.
            if Self::is_detached_subshell(raw_seg)
                || (is_bg && Some(seg_idx) != last_fg_idx && seg_idx + 1 < segments.len())
            {
                continue;
            }
            let unwrapped = raw_seg
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .unwrap_or(raw_seg);
            // If this segment embeds a multi-line heredoc (`<<EOF\n...\nEOF`), inspect only the command header line
            // so heredoc body tokens (`|`, strings, script statements) never pollute command classification.
            let cmd_header = if unwrapped.contains("<<") && unwrapped.contains('\n') {
                unwrapped.lines().next().unwrap_or(unwrapped)
            } else {
                unwrapped
            };
            let seg = cmd_header
                .split_once('|')
                .map(|(lhs, _)| lhs)
                .unwrap_or(cmd_header)
                .trim();
            if seg.is_empty() {
                continue;
            }
            let tokens: Vec<&str> = Self::split_shell_words(seg);
            let mut idx = 0;

            // Skip leading ENV=VAL assignments (unless `VAR=$(cmd ...)` command substitution),
            // POSIX shell clause prefixes (do, then, else, while, if), and execution wrappers.
            let mut substituted_cmd_override: Option<&str> = None;
            while idx < tokens.len() {
                let tok = tokens[idx];
                if tok.contains('=') && !tok.starts_with('-') {
                    if let Some((_, rhs)) = tok.split_once('=') {
                        let rhs_unquoted = rhs.trim_matches(['"', '\'']);
                        if let Some(inner) = rhs_unquoted
                            .strip_prefix("$(")
                            .or_else(|| rhs_unquoted.strip_prefix('`'))
                            .and_then(|s| s.split_whitespace().next())
                            .map(|s| s.trim_end_matches([')', '`']))
                            .filter(|s| !s.is_empty())
                        {
                            substituted_cmd_override = Some(inner);
                            break;
                        }
                    }
                    idx += 1;
                    continue;
                }
                if matches!(
                    tok,
                    "do" | "then" | "else" | "elif" | "while" | "until" | "if" | "!"
                ) {
                    idx += 1;
                    continue;
                }
                let slug = Self::sanitize_slug(tok);
                if Self::WRAPPERS.contains(&slug.as_str()) {
                    idx += 1;
                    while idx < tokens.len() {
                        let next_tok = tokens[idx];
                        if next_tok == "--" {
                            idx += 1;
                            break;
                        }
                        if slug == "env" && next_tok.contains('=') && !next_tok.starts_with('-') {
                            idx += 1;
                            continue;
                        }
                        if next_tok.starts_with('-') {
                            idx += 1;
                            if !next_tok.contains('=')
                                && idx < tokens.len()
                                && (Self::wrapper_flag_takes_value(&slug, next_tok)
                                    || Self::is_duration_or_numeric_token(tokens[idx]))
                            {
                                idx += 1;
                            }
                        } else if Self::is_duration_or_numeric_token(next_tok) {
                            idx += 1;
                        } else {
                            break;
                        }
                    }
                    continue;
                }
                break;
            }

            if idx >= tokens.len() {
                continue;
            }

            // Pure POSIX shell loop/branch/test header or closer clauses execute no external daemon/task
            let raw_prog_tok = substituted_cmd_override.unwrap_or(tokens[idx]);
            if matches!(
                raw_prog_tok,
                "for"
                    | "select"
                    | "case"
                    | "done"
                    | "fi"
                    | "esac"
                    | "{"
                    | "}"
                    | "["
                    | "[["
                    | "test"
            ) || raw_prog_tok.starts_with('-')
            {
                continue;
            }

            if raw_prog_tok == "." {
                selected_program = "source".to_string();
                selected_action = None;
                continue;
            }

            let prog_slug = Self::sanitize_slug(raw_prog_tok);
            if prog_slug.is_empty() {
                continue;
            }

            let mut seg_action: Option<String> = None;
            let mut seg_meta_flag = false;
            let mut seg_inline_eval = false;
            let mut seg_has_heredoc = false;
            let mut seg_server_flag = false;
            let mut j = idx + 1;
            while j < tokens.len() {
                let tok = tokens[j];
                // Skip shell file-descriptor redirections and heredoc markers (>, >>, <, <<, <<-, 2>&1, &>)
                if tok.contains('>') || tok.contains('<') {
                    if tok.contains("<<") && !tok.contains("<<<") {
                        seg_has_heredoc = true;
                    }
                    if matches!(tok, ">" | ">>" | "<" | "<<" | "<<-" | "&>" | "1>" | "2>") {
                        j += 2;
                    } else {
                        j += 1;
                    }
                    continue;
                }
                let lower_tok = tok.to_ascii_lowercase();
                let is_syntax_check_flag = (lower_tok == "--check"
                    && matches!(
                        prog_slug.as_str(),
                        "node" | "nodejs" | "deno" | "bun" | "rustfmt" | "prettier"
                    ))
                    || (lower_tok == "-n"
                        && matches!(prog_slug.as_str(), "sh" | "bash" | "zsh" | "dash" | "ksh"))
                    || (lower_tok == "-l" && prog_slug == "php");
                if matches!(
                    lower_tok.as_str(),
                    "--version" | "--help" | "-v" | "-h" | "version" | "help"
                ) || is_syntax_check_flag
                {
                    seg_meta_flag = true;
                }
                let is_combined_eval_short_flag = lower_tok.starts_with('-')
                    && !lower_tok.starts_with("--")
                    && lower_tok.len() >= 2
                    && lower_tok.ends_with('e')
                    && lower_tok[1..].chars().all(|c| c.is_ascii_alphanumeric());
                let is_print_eval_flag = lower_tok == "-p"
                    && matches!(
                        prog_slug.as_str(),
                        "node" | "nodejs" | "bun" | "deno" | "ruby" | "perl"
                    )
                    && tokens
                        .get(j + 1)
                        .is_none_or(|nxt| nxt.parse::<u16>().is_err());
                if matches!(lower_tok.as_str(), "-e" | "-c" | "--eval" | "--print")
                    || is_combined_eval_short_flag
                    || is_print_eval_flag
                {
                    seg_inline_eval = true;
                }
                if Self::SERVER_FLAGS.contains(&lower_tok.as_str()) {
                    seg_server_flag = true;
                }
                if let Ok(port) = tok.parse::<u16>() {
                    if (1024..=65535).contains(&port) {
                        port_hint = port_hint.or(Some(port));
                    }
                }
                if lower_tok == "-m" && j + 1 < tokens.len() {
                    let mod_slug = Self::sanitize_module_slug(tokens[j + 1]);
                    if mod_slug == "py-compile" {
                        seg_meta_flag = true;
                    }
                    if !mod_slug.is_empty() {
                        seg_action = Some(mod_slug);
                    }
                    j += 2;
                    continue;
                }
                let trimmed_tok = tok.trim_matches(['"', '\'']);
                if !tok.starts_with('-')
                    && !trimmed_tok.starts_with('$')
                    && !trimmed_tok.starts_with("/dev/")
                    && !trimmed_tok.contains("://")
                    && !trimmed_tok.starts_with('%')
                    && !tok
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == '.' || c == 's')
                {
                    let cand = Self::sanitize_slug(tok);
                    if !cand.is_empty()
                        && !Self::FILLER_SUBCOMMANDS.contains(&cand.as_str())
                        && seg_action.is_none()
                    {
                        seg_action = Some(cand);
                    }
                }
                j += 1;
            }

            if seg_has_heredoc && seg_action.is_none() {
                seg_inline_eval = true;
            }

            let seg_is_server = seg_server_flag
                || Self::SERVER_PROGRAMS.contains(&prog_slug.as_str())
                || seg_action.as_deref().is_some_and(|a| {
                    Self::SERVER_ACTIONS.contains(&a) || Self::SERVER_PROGRAMS.contains(&a)
                });

            // Do not let trailing diagnostic/shell-control builtins (`echo`, `printf`, `true`, etc.)
            // overwrite a substantive command already seen earlier in a loop or compound script
            // (e.g. `for u in ...; do curl ...; echo "$u"; done` -> slug `curl`, not `echo`).
            let is_diagnostic_builtin = matches!(
                prog_slug.as_str(),
                "echo"
                    | "printf"
                    | "true"
                    | "false"
                    | "cd"
                    | "pwd"
                    | "export"
                    | "unset"
                    | "set"
                    | "sleep"
                    | "wait"
            );
            if selected_program.is_empty() || !is_diagnostic_builtin {
                selected_program = prog_slug.clone();
                selected_action = seg_action;
                has_meta_flag = seg_meta_flag;
                selected_inline_eval = seg_inline_eval && !seg_is_server;
                selected_is_final_fg = last_fg_idx.is_none_or(|last_idx| seg_idx == last_idx);
            }
            if seg_server_flag {
                has_server_flag = true;
            }
            if !Self::INSTANT_UTILITIES.contains(&prog_slug.as_str())
                && !selected_inline_eval
                && !has_meta_flag
            {
                break;
            }
        }

        if port_hint.is_none() {
            port_hint = crate::dev::ports::scan_ports_from_output(clean)
                .into_iter()
                .next();
        }

        let prog = selected_program.as_str();
        let act = selected_action.as_deref().unwrap_or("");

        if matches!(act, "http-server" | "simplehttpserver") && port_hint.is_none() {
            port_hint = Some(8000);
        }

        let is_instant = prog.is_empty()
            || has_meta_flag
            || has_pipe_pager
            || selected_inline_eval
            || Self::INSTANT_UTILITIES.contains(&prog);

        let is_install = !is_instant && Self::INSTALL_ACTIONS.contains(&act);
        let is_build_or_test = !is_instant
            && !is_install
            && (Self::BUILD_TEST_ACTIONS.contains(&act)
                || (Self::BUILD_TEST_PROGRAMS.contains(&prog)
                    && !Self::SERVER_ACTIONS.contains(&act)));
        // A compound pipeline is only a resident ServerDaemon if the server command is the terminal
        // foreground stage (or explicitly ends with top-level `&`), not when followed by synchronous stages.
        let is_server = !is_instant
            && !is_install
            && !is_build_or_test
            && selected_is_final_fg
            && (has_trailing_amp
                || has_server_flag
                || Self::SERVER_ACTIONS.contains(&act)
                || Self::SERVER_PROGRAMS.contains(&act)
                || (Self::SERVER_PROGRAMS.contains(&prog) && act != "build"));

        let workload = if is_instant {
            CommandWorkload::InstantProbe
        } else if is_install {
            CommandWorkload::DependencyInstall
        } else if is_build_or_test {
            CommandWorkload::BuildOrTest
        } else if is_server {
            CommandWorkload::ServerDaemon
        } else {
            CommandWorkload::ManagedTask
        };

        let normalized_act = match act {
            "i" | "add" => "install",
            other => other,
        };
        let task_slug = if prog.is_empty() {
            "bg-task".to_string()
        } else if !normalized_act.is_empty() && normalized_act != prog {
            format!("{}-{}", prog, normalized_act)
        } else {
            prog.to_string()
        };

        Self {
            program: selected_program,
            action: selected_action,
            task_slug,
            workload,
            port_hint,
        }
    }
}

/// Dynamically calculates the minimum execution timeout based on `CommandProfile` workload semantics
/// and hardware concurrency. Returns `(computed_timeout_seconds, is_heavy_operation)`.
fn compute_dynamic_command_floor(cmd: &str, base_secs: u64) -> (u64, bool) {
    if let Ok(val) = std::env::var("MINICODE_BUILD_TIMEOUT_SECS") {
        if let Ok(custom) = val.parse::<u64>() {
            return (custom, true);
        }
    }

    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let concurrency_multiplier = if cores <= 2 { 1.5 } else { 1.0 };

    let profile = CommandProfile::analyze(cmd);
    match profile.workload {
        CommandWorkload::DependencyInstall => (
            ((base_secs as f64 * 4.0 * concurrency_multiplier) as u64).max(120),
            true,
        ),
        CommandWorkload::BuildOrTest => (
            ((base_secs as f64 * 3.0 * concurrency_multiplier) as u64).max(90),
            true,
        ),
        CommandWorkload::ManagedTask | CommandWorkload::ServerDaemon => (
            ((base_secs as f64 * 2.0 * concurrency_multiplier) as u64).max(60),
            true,
        ),
        CommandWorkload::InstantProbe => (base_secs, false),
    }
}

/// Extracts `(bin_name, args)` command invocations from a shell script, descending into
/// `$(...)` / backtick command substitutions while skipping quoted strings, `#` comments,
/// and heredoc bodies so benign `echo`/`grep`/heredoc payloads never trigger false positives.
fn extract_shell_invocations(cmd: &str) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    collect_shell_invocations(cmd, &mut out, 0);
    out
}

fn collect_shell_invocations(cmd: &str, out: &mut Vec<(String, Vec<String>)>, depth: usize) {
    if depth > 4 || cmd.trim().is_empty() {
        return;
    }
    let bytes = cmd.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut cur_words: Vec<String> = Vec::new();
    let mut cur_word = String::new();
    let mut in_word = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut pending_heredocs: Vec<(String, bool)> = Vec::new();

    let flush_word = |in_word: &mut bool, cur_word: &mut String, cur_words: &mut Vec<String>| {
        if *in_word {
            cur_words.push(std::mem::take(cur_word));
            *in_word = false;
        }
    };
    let flush_cmd = |cur_words: &mut Vec<String>, out: &mut Vec<(String, Vec<String>)>| {
        if cur_words.is_empty() {
            return;
        }
        let words = std::mem::take(cur_words);
        push_normalized_invocation(words, out);
    };

    while i < len {
        let b = bytes[i];
        if escaped {
            if let Some(ch) = cmd[i..].chars().next() {
                cur_word.push(ch);
                in_word = true;
                i += ch.len_utf8();
            } else {
                i += 1;
            }
            escaped = false;
            continue;
        }
        if b == b'\\' && !in_single {
            escaped = true;
            i += 1;
            continue;
        }
        if b == b'\'' && !in_double {
            in_single = !in_single;
            in_word = true;
            i += 1;
            continue;
        }
        if b == b'"' && !in_single {
            in_double = !in_double;
            in_word = true;
            i += 1;
            continue;
        }

        // Recursively inspect `$(...)` command substitutions (outside single quotes)
        if !in_single && b == b'$' && i + 1 < len && bytes[i + 1] == b'(' {
            let sub_start = i + 2;
            let mut j = sub_start;
            let mut paren_depth = 1usize;
            let mut sub_s = false;
            let mut sub_d = false;
            let mut sub_esc = false;
            while j < len && paren_depth > 0 {
                let sb = bytes[j];
                if sub_esc {
                    sub_esc = false;
                } else if sb == b'\\' && !sub_s {
                    sub_esc = true;
                } else if sb == b'\'' && !sub_d {
                    sub_s = !sub_s;
                } else if sb == b'"' && !sub_s {
                    sub_d = !sub_d;
                } else if !sub_s && !sub_d {
                    if sb == b'(' {
                        paren_depth += 1;
                    } else if sb == b')' {
                        paren_depth -= 1;
                    }
                }
                j += 1;
            }
            let sub_end = if paren_depth == 0 { j - 1 } else { j };
            if sub_end > sub_start {
                collect_shell_invocations(&cmd[sub_start..sub_end], out, depth + 1);
            }
            cur_word.push_str(&cmd[i..j]);
            in_word = true;
            i = j;
            continue;
        }

        // Recursively inspect backtick command substitutions (outside single quotes)
        if !in_single && b == b'`' {
            let sub_start = i + 1;
            let mut j = sub_start;
            let mut sub_esc = false;
            while j < len {
                let sb = bytes[j];
                if sub_esc {
                    sub_esc = false;
                } else if sb == b'\\' {
                    sub_esc = true;
                } else if sb == b'`' {
                    break;
                }
                j += 1;
            }
            if j > sub_start {
                collect_shell_invocations(&cmd[sub_start..j], out, depth + 1);
            }
            let end_inc = (j + 1).min(len);
            cur_word.push_str(&cmd[i..end_inc]);
            in_word = true;
            i = end_inc;
            continue;
        }

        if !in_single && !in_double {
            // Skip heredoc operator and record delimiter so its body is skipped after newline
            if b == b'<'
                && i + 1 < len
                && bytes[i + 1] == b'<'
                && (i + 2 >= len || bytes[i + 2] != b'<')
            {
                if let Some((delim, strip_tabs, next_i)) =
                    CommandProfile::parse_heredoc_delimiter(cmd, i + 2)
                {
                    flush_word(&mut in_word, &mut cur_word, &mut cur_words);
                    pending_heredocs.push((delim, strip_tabs));
                    i = next_i;
                    continue;
                }
            }
            // Comment to end of line
            if b == b'#' && !in_word {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            // Line break: flush current command and skip any queued heredoc bodies
            if b == b'\n' {
                flush_word(&mut in_word, &mut cur_word, &mut cur_words);
                flush_cmd(&mut cur_words, out);
                i += 1;
                if !pending_heredocs.is_empty() {
                    let queued = std::mem::take(&mut pending_heredocs);
                    for (delim, strip_tabs) in queued {
                        while i < len {
                            let line_start = i;
                            while i < len && bytes[i] != b'\n' {
                                i += 1;
                            }
                            let raw_line = cmd[line_start..i].trim_end_matches('\r');
                            if i < len && bytes[i] == b'\n' {
                                i += 1;
                            }
                            let candidate = if strip_tabs {
                                raw_line.trim_start_matches('\t')
                            } else {
                                raw_line
                            };
                            if candidate == delim {
                                break;
                            }
                        }
                    }
                }
                continue;
            }
            // Command separators
            if matches!(b, b';' | b'|' | b'&' | b'(' | b')') {
                flush_word(&mut in_word, &mut cur_word, &mut cur_words);
                flush_cmd(&mut cur_words, out);
                if (b == b'&' || b == b'|') && i + 1 < len && bytes[i + 1] == b {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if b.is_ascii_whitespace() {
                flush_word(&mut in_word, &mut cur_word, &mut cur_words);
                i += 1;
                continue;
            }
        }

        if let Some(ch) = cmd[i..].chars().next() {
            cur_word.push(ch);
            in_word = true;
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }
    flush_word(&mut in_word, &mut cur_word, &mut cur_words);
    flush_cmd(&mut cur_words, out);
}

fn push_normalized_invocation(words: Vec<String>, out: &mut Vec<(String, Vec<String>)>) {
    let mut idx = 0usize;
    while idx < words.len() {
        let w = words[idx].as_str();
        // Skip shell control-flow keywords and leading VAR=val assignments
        if matches!(
            w,
            "if" | "then" | "elif" | "else" | "fi" | "do" | "done" | "time" | "!"
        ) {
            idx += 1;
            continue;
        }
        if let Some(eq_pos) = w.find('=') {
            let lhs = &w[..eq_pos];
            if !lhs.is_empty() && lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                idx += 1;
                continue;
            }
        }
        let base = w.rsplit('/').next().unwrap_or(w);
        if matches!(
            base,
            "sudo" | "env" | "command" | "builtin" | "nohup" | "setsid" | "nice" | "timeout"
        ) {
            idx += 1;
            while idx < words.len() && words[idx].starts_with('-') {
                idx += 1;
            }
            // Skip duration positional arg on `timeout`
            if base == "timeout" && idx < words.len() {
                idx += 1;
            }
            continue;
        }
        if base == "xargs" {
            idx += 1;
            while idx < words.len() && words[idx].starts_with('-') {
                let flag = words[idx].as_str();
                idx += 1;
                if matches!(flag, "-I" | "-n" | "-L" | "-P" | "-d" | "-E" | "-s")
                    && idx < words.len()
                {
                    idx += 1;
                }
            }
            if idx < words.len() {
                let target_base = words[idx].rsplit('/').next().unwrap_or(&words[idx]);
                let mut rest = words[idx + 1..].to_vec();
                // Mark that xargs feeds dynamic stdin PIDs to the target command
                rest.push("$XARGS_STDIN".to_string());
                out.push((target_base.to_ascii_lowercase(), rest));
            }
            return;
        }
        out.push((base.to_ascii_lowercase(), words[idx + 1..].to_vec()));
        return;
    }
}

fn pattern_matches_minicode(raw: &str) -> bool {
    let cleaned: String = raw
        .chars()
        .filter(|&c| c != '[' && c != ']')
        .collect::<String>()
        .to_ascii_lowercase();
    cleaned.contains("minicode")
}

/// Deterministic, zero-regex guard that blocks shell commands likely to terminate the live
/// host `minicode` process (such as `pkill minicode`, `killall minicode`, `kill <host_pid>`,
/// `kill -9 -1`, or `PID=$(pgrep -x minicode ...) ; kill $PID`).
pub fn detect_host_self_kill_risk(cmd: &str) -> Option<String> {
    detect_host_self_kill_risk_for_pid(cmd, std::process::id())
}

pub(crate) fn detect_host_self_kill_risk_for_pid(cmd: &str, host_pid: u32) -> Option<String> {
    let invocations = extract_shell_invocations(cmd);
    let host_pid_str = host_pid.to_string();
    let neg_host_pid_str = format!("-{host_pid}");

    let mut has_minicode_pid_lookup = false;
    let mut has_dynamic_kill = false;

    for (bin, args) in &invocations {
        match bin.as_str() {
            "pkill" | "killall" => {
                let mut i = 0usize;
                while i < args.len() {
                    let a = args[i].as_str();
                    if a == "--" {
                        i += 1;
                        while i < args.len() {
                            if pattern_matches_minicode(&args[i]) {
                                return Some(format!(
                                    "Refused `{bin}` targeting `minicode` (`{}`): this would terminate the live host `minicode` session. Stop managed tasks via `minitask(action=\"stop\", id=...)` or track a child binary's PID directly via `$!` (`./minicode ... & CHILD=$!; ...; kill $CHILD`).",
                                    args[i]
                                ));
                            }
                            i += 1;
                        }
                        break;
                    }
                    if a.starts_with('-') {
                        if matches!(
                            a,
                            "-u" | "-U" | "-g" | "-G" | "-P" | "-s" | "-t" | "-F" | "--signal"
                        ) {
                            i += 2;
                        } else {
                            i += 1;
                        }
                        continue;
                    }
                    if pattern_matches_minicode(a) {
                        return Some(format!(
                            "Refused `{bin}` targeting `minicode` (`{a}`): this would terminate the live host `minicode` session. Stop managed tasks via `minitask(action=\"stop\", id=...)` or track a child binary's PID directly via `$!` (`./minicode ... & CHILD=$!; ...; kill $CHILD`)."
                        ));
                    }
                    i += 1;
                }
            }
            "pgrep" | "pidof" => {
                let mut i = 0usize;
                while i < args.len() {
                    let a = args[i].as_str();
                    if a == "--" {
                        i += 1;
                        while i < args.len() {
                            if pattern_matches_minicode(&args[i]) {
                                has_minicode_pid_lookup = true;
                            }
                            i += 1;
                        }
                        break;
                    }
                    if a.starts_with('-') {
                        if matches!(
                            a,
                            "-u" | "-U" | "-g" | "-G" | "-P" | "-s" | "-t" | "-F" | "-d" | "-o"
                        ) {
                            i += 2;
                        } else {
                            i += 1;
                        }
                        continue;
                    }
                    if pattern_matches_minicode(a) {
                        has_minicode_pid_lookup = true;
                    }
                    i += 1;
                }
            }
            "kill" => {
                let mut i = 0usize;
                let mut seen_signal_spec = false;
                let mut after_double_dash = false;
                while i < args.len() {
                    let a = args[i].as_str();
                    if !after_double_dash && a == "--" {
                        after_double_dash = true;
                        i += 1;
                        continue;
                    }
                    if !after_double_dash && (a == "-s" || a == "-n" || a == "--signal") {
                        seen_signal_spec = true;
                        i += 2;
                        continue;
                    }
                    if !after_double_dash && !seen_signal_spec && a.starts_with('-') {
                        seen_signal_spec = true;
                        i += 1;
                        continue;
                    }
                    if a == host_pid_str || a == neg_host_pid_str {
                        return Some(format!(
                            "Refused `kill` targeting live host `minicode` PID `{host_pid}`. Stop child tasks via `minitask(action=\"stop\", id=...)` instead."
                        ));
                    }
                    if a == "-1" {
                        return Some(
                            "Refused `kill` with broadcast PID `-1` (signals every process owned by the user, including host `minicode`)."
                                .to_string(),
                        );
                    }
                    if a.contains('$') || a.contains('`') {
                        has_dynamic_kill = true;
                    }
                    i += 1;
                }
            }
            _ => {}
        }
    }

    if has_minicode_pid_lookup && has_dynamic_kill {
        return Some(
            "Refused command that looks up `minicode` PIDs via `pgrep`/`pidof` and passes them to `kill`: `pgrep` matches the live host `minicode` process (which has the lowest PID) and terminates your session. If benchmarking a test binary, capture its PID directly via `$!` (`./minicode ... & CHILD=$!; ...; kill $CHILD`) or use `minitask(action=\"stop\", id=...)`."
                .to_string(),
        );
    }

    None
}

/// Returns `true` when `cmd` backgrounds a server/daemon mid-pipeline with `&` and chains
/// subsequent foreground commands (e.g. `nohup python3 -m http.server 8781 & sleep 2; curl ...`).
/// Because `exec_cmd` runs inside a supervised process group that reaps grandchildren when the
/// shell exits, such mixed `&` chains lose the server as soon as the trailing foreground probe exits.
pub fn has_mid_pipeline_background_server(workspace_root: &Path, cmd: &str) -> bool {
    let segments = CommandProfile::split_shell_segments(cmd.trim());
    if segments.len() < 2 {
        return false;
    }
    let has_trailing_fg = segments
        .last()
        .is_some_and(|&(seg, bg)| !bg && !CommandProfile::is_detached_subshell(seg));
    if !has_trailing_fg {
        return false;
    }
    segments.iter().take(segments.len() - 1).any(|&(seg, bg)| {
        if !bg && !CommandProfile::is_detached_subshell(seg) {
            return false;
        }
        let inner = seg
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim_end_matches('&')
            .trim();
        let prof = CommandProfile::analyze(inner);
        prof.workload == CommandWorkload::ServerDaemon
            || crate::dev::scripts::WorkspaceScriptDiscovery::is_server_command(
                workspace_root,
                inner,
            )
    })
}

/// Determines if a shell command represents a persistent web server, dev daemon, or background process.
pub fn is_daemon_or_server_command(workspace_root: &Path, cmd: &str) -> bool {
    if has_mid_pipeline_background_server(workspace_root, cmd) {
        return false;
    }
    let profile = CommandProfile::analyze(cmd);
    if matches!(
        profile.workload,
        CommandWorkload::InstantProbe
            | CommandWorkload::DependencyInstall
            | CommandWorkload::BuildOrTest
    ) {
        return false;
    }
    if profile.workload == CommandWorkload::ServerDaemon {
        return true;
    }
    crate::dev::scripts::WorkspaceScriptDiscovery::is_server_command(workspace_root, cmd)
}

/// Spawns a persistent background dev server or daemon task under MiniDevRegistry / MiniTask Manager.
pub async fn exec_daemon_or_server(workspace_root: &Path, command_str: &str) -> Result<String> {
    let registry = crate::dev::registry::get_global_dev_registry();
    let clean_cmd = command_str.trim().trim_end_matches('&').trim();
    let profile = CommandProfile::analyze(clean_cmd);
    let port_hint = profile.port_hint;
    let name_prefix = profile.task_slug;

    let req = crate::dev::models::SpawnDevRequest {
        command: clean_cmd.to_string(),
        name: Some(name_prefix),
        process_type: crate::dev::models::DevProcessType::from_str_loose(clean_cmd),
        working_dir: None,
        extra_env: std::collections::HashMap::new(),
        port_hint,
        max_memory_mb: None,
        port_policy: Some(crate::dev::models::PortConflictPolicy::Fallback),
        restart_policy: Some(crate::dev::models::RestartPolicy::Never),
    };

    let summary = registry.spawn(workspace_root, req).await?;

    // Wait 800ms for process to initialize or report immediate fast crash
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;

    // Inspect updated status after startup
    if let Some(updated) = registry.get(&summary.id).await {
        if let crate::dev::models::DevProcessStatus::Exited(code_opt) = updated.status {
            let logs = registry
                .logs(&summary.id, 20, None)
                .await
                .unwrap_or_default();
            let code = code_opt.unwrap_or(0);
            if code != 0 {
                return Err(ToolError::CommandExec(format!(
                    "Background process '{}' (PID {:?}) failed to start (exit code {}):\n{}",
                    summary.name,
                    summary.pid,
                    code,
                    logs.join("\n")
                ))
                .into());
            }
            return Err(ToolError::CommandExec(format!(
                "Background daemon '{}' exited immediately with code 0 instead of staying resident (avoid '&' / 'nohup' shell backgrounding — run the foreground server command directly with `minitask(action=\"start\", is_daemon=true)`):\n{}",
                summary.name,
                logs.join("\n")
            ))
            .into());
        }

        let mut output = String::new();
        output.push_str(&format!(
            "Background task launched successfully and registered with MiniTask Manager:\n• Task ID: {}\n• Name: {}\n• Type: {}\n• PID: {}\n• Status: {}\n",
            updated.id.as_str(),
            updated.name,
            updated.process_type,
            updated.pid.map(|p| p.to_string()).unwrap_or_else(|| "none".to_string()),
            updated.status
        ));

        if let Some(ref url) = updated.url {
            output.push_str(&format!("• Primary URL: {}\n", url));
        } else if !updated.ports.is_empty() {
            let p = updated.ports[0];
            let host = crate::dev::ports::resolve_listening_loopback_host(p).unwrap_or("localhost");
            output.push_str(&format!(
                "• Active Ports: {:?}\n• URL: http://{}:{}\n",
                updated.ports, host, p
            ));
        } else if let Some(hint) = port_hint {
            let host =
                crate::dev::ports::resolve_listening_loopback_host(hint).unwrap_or("localhost");
            output.push_str(&format!(
                "• Expected Port: {}\n• URL: http://{}:{}\n",
                hint, host, hint
            ));
        }

        output.push_str("\nProcess is actively running and supervised under MiniTask Manager (with automatic OOM & runaway watchdog).\nUse 'minitask' or '/tasks' in TUI to inspect logs, view telemetry, or stop the task.");

        Ok(output)
    } else {
        Ok(format!(
            "🚀 Background process launched with ID: {}",
            summary.id.as_str()
        ))
    }
}

/// Structural token-stream classifier for build, compile, test, bundle, package install, and script workloads
/// across any language, runtime, or custom script. Returns a dynamically synthesized task slug (`<program>-<action>`)
/// when the command should be supervised in `minitask` (`MiniDevRegistry`).
pub fn classify_background_task_name(cmd: &str) -> Option<String> {
    let profile = CommandProfile::analyze(cmd);
    match profile.workload {
        CommandWorkload::InstantProbe => None,
        CommandWorkload::DependencyInstall
        | CommandWorkload::BuildOrTest
        | CommandWorkload::ManagedTask
        | CommandWorkload::ServerDaemon => Some(profile.task_slug),
    }
}

/// Synthesizes a clean `<program>[-<subcommand>]` slug from any shell command pipeline
/// via `CommandProfile::analyze` (skipping leading `cd`/`export` clauses and trailing output pipes).
pub(crate) fn derive_dynamic_command_slug(clean_cmd: &str) -> String {
    let profile = CommandProfile::analyze(clean_cmd);
    if !profile.program.is_empty() && profile.task_slug != "bg-task" {
        return profile.task_slug;
    }
    "task".to_string()
}

/// Executes a non-daemon command inside `MiniDevRegistry` (`minitask`) with universal deadline-based
/// auto-backgrounding (`wait_ms`).
///
/// - If the command finishes within `wait_ms`, marks it as reported (or prunes `ephemeral_if_fast`
///   short-lived probes so `/tasks` stays clean) and returns the full RTK-compacted output synchronously.
/// - If the command is still running after `wait_ms` (or a live user prompt arrives), records structured
///   detach state in `MiniDevRegistry`, arms reactive wakeup, and returns the async `minitask` handoff.
pub async fn exec_managed_background_task(
    workspace_root: &Path,
    command_str: &str,
    wait_ms: u64,
    explicit_context: Option<usize>,
) -> Result<String> {
    exec_managed_background_task_inner(
        workspace_root,
        command_str,
        wait_ms,
        explicit_context,
        false,
    )
    .await
}

async fn exec_managed_background_task_inner(
    workspace_root: &Path,
    command_str: &str,
    wait_ms: u64,
    explicit_context: Option<usize>,
    ephemeral_if_fast: bool,
) -> Result<String> {
    let registry = crate::dev::registry::get_global_dev_registry();
    let clean_cmd = command_str.trim();
    let name_slug = derive_dynamic_command_slug(clean_cmd);

    let req = crate::dev::models::SpawnDevRequest {
        command: clean_cmd.to_string(),
        name: Some(name_slug),
        process_type: crate::dev::models::DevProcessType::Script,
        working_dir: None,
        extra_env: std::collections::HashMap::new(),
        port_hint: None,
        max_memory_mb: None,
        port_policy: None,
        restart_policy: Some(crate::dev::models::RestartPolicy::Never),
    };

    let (summary, handle) = registry
        .spawn_with_options(workspace_root, req, false)
        .await?;

    let can_detach = !crate::agent::subagent::is_inside_minipub();
    let clamped_wait_ms = wait_ms.clamp(50, 120_000);
    let deadline = tokio::time::Instant::now() + Duration::from_millis(clamped_wait_ms);
    loop {
        let notified = handle.completion_notify.notified();
        let steering_notified = registry.notified_task_or_steering();
        if !handle.status.read().await.is_alive() || (can_detach && registry.has_steering_prompts())
        {
            break;
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            break;
        }
        let remaining = deadline - now;
        tokio::select! {
            _ = notified => {}
            _ = steering_notified, if can_detach => {}
            _ = tokio::time::sleep(remaining) => break,
        }
    }

    let final_status = handle.status.read().await.clone();
    if !final_status.is_alive() {
        let lines: Vec<String> = {
            let lock = handle.logs.read().await;
            lock.iter().cloned().collect()
        };
        if ephemeral_if_fast {
            registry.remove_completed_ephemeral(&summary.id).await;
        } else {
            registry.mark_task_reported(&summary.id);
        }

        let mut combined = String::new();
        let mut stderr_only = String::new();
        for line in lines {
            if let Some(rest) = line.strip_prefix("[STDERR] ") {
                if !stderr_only.is_empty() {
                    stderr_only.push('\n');
                }
                stderr_only.push_str(rest);
                if !combined.is_empty() {
                    combined.push('\n');
                }
                combined.push_str("[stderr]: ");
                combined.push_str(rest);
            } else {
                if !combined.is_empty() {
                    combined.push('\n');
                }
                combined.push_str(&line);
            }
        }

        let exit_code = match final_status {
            crate::dev::models::DevProcessStatus::Exited(code) => code,
            crate::dev::models::DevProcessStatus::Stopped => Some(0),
            crate::dev::models::DevProcessStatus::Degraded(_) => Some(1),
            _ => Some(0),
        };

        return finalize_command_output(
            workspace_root,
            clean_cmd,
            combined,
            &stderr_only,
            exit_code,
            None,
            explicit_context,
        );
    }

    // Still running after `wait_ms` -> record structured detach state and return async handoff!
    registry.mark_command_detached(&summary.id, clean_cmd);
    if can_detach {
        registry.set_continuation_armed(true);
    }
    let preview_lines = handle.get_logs(20, None).await;
    let log_path_display = handle
        .log_path
        .as_ref()
        .map(|p| {
            p.strip_prefix(workspace_root)
                .unwrap_or(p.as_path())
                .display()
                .to_string()
        })
        .unwrap_or_else(|| format!(".minicode/logs/tasks/{}.log", summary.id.as_str()));

    let mut out = format!(
        "⏳ Command still running after {}ms — running asynchronously in `minitask` (`MiniDevRegistry`).\n\
         • Task ID: `{}`\n\
         • Name: `{}`\n\
         • PID: `{}`\n\
         • Status: `Running`\n\
         • Command: `{}`\n\
         • Live Log File: `{}`\n",
        clamped_wait_ms,
        summary.id.as_str(),
        summary.name,
        handle.pid(),
        clean_cmd,
        log_path_display
    );

    if !preview_lines.is_empty() {
        out.push_str("• Initial Output:\n```\n");
        out.push_str(&preview_lines.join("\n"));
        out.push_str("\n```\n");
    }

    if can_detach && registry.is_async_idle_wakeup_enabled() {
        out.push_str(&format!(
            "\n🔔 **Async Reactive Wakeup Armed:** `{id}` is running asynchronously in `minitask`. Do **NOT** block in `minitask(action=\"await\", id=\"{id}\")` or poll in a loop — either continue independent parallel work now or conclude your turn concisely so the user's prompt stays responsive; `minicode` will automatically wake you with `<completed_background_tasks>` as soon as `{id}` finishes.\n\
             🛠️ **Non-Blocking Controls:** `minitask(action=\"logs\", id=\"{id}\")` or `minitask(action=\"send_input\", id=\"{id}\", input=\"...\")`.",
            id = summary.id.as_str()
        ));
    } else {
        out.push_str(&format!(
            "\n🔔 **Reactive Notification:** The system will automatically notify you with `<completed_background_tasks>` as soon as `{id}` finishes — do NOT poll in a loop.\n\
             🛠️ **Task Controls:** You may continue parallel work now, or call `minitask(action=\"await\", id=\"{id}\")`, `minitask(action=\"logs\", id=\"{id}\")`, `minitask(action=\"send_input\", id=\"{id}\", input=\"...\")`, or `minitask(action=\"kill\", id=\"{id}\")`.",
            id = summary.id.as_str()
        ));
    }
    if can_detach && registry.has_steering_prompts() {
        out.push_str(
            "\n⚡ **Live User Prompt Received:** The user sent a live prompt while this task continues running in `minitask`. Handle the user's live prompt immediately; `minitask` will automatically notify you when this background task finishes.",
        );
    }

    Ok(out)
}

/// Executes a shell command inside the sandboxed workspace environment using active context window limit.
pub async fn exec_cmd(
    workspace_root: &Path,
    command_str: &str,
    timeout_secs: Option<u64>,
) -> Result<String> {
    exec_cmd_with_context(workspace_root, command_str, timeout_secs, None).await
}

/// Executes a shell command with an optional explicit context window limit.
pub async fn exec_cmd_with_context(
    workspace_root: &Path,
    command_str: &str,
    timeout_secs: Option<u64>,
    explicit_context: Option<usize>,
) -> Result<String> {
    exec_cmd_full(
        workspace_root,
        command_str,
        timeout_secs,
        explicit_context,
        false,
    )
    .await
}

/// Executes a shell command with Antigravity-style `wait_ms_before_async` and `run_in_background` support.
pub async fn exec_cmd_with_async_options(
    workspace_root: &Path,
    command_str: &str,
    timeout_secs: Option<u64>,
    explicit_context: Option<usize>,
    is_daemon: bool,
    wait_ms_before_async: Option<u64>,
    run_in_background: Option<bool>,
) -> Result<String> {
    if let Some(reason) = detect_host_self_kill_risk(command_str) {
        return Err(ToolError::InvalidArguments {
            name: "exec_cmd".to_string(),
            reason,
        }
        .into());
    }
    if has_mid_pipeline_background_server(workspace_root, command_str) {
        return Err(ToolError::InvalidArguments {
            name: "exec_cmd".to_string(),
            reason: "Do not background a server with `&` / `nohup` chained with foreground commands in `exec_cmd` — the server process group is terminated as soon as the foreground shell exits. Start the server cleanly with `minitask(action=\"start\", command=\"<server cmd without &>\", is_daemon=true, process_type=\"frontend\")` (or `exec_cmd(command=\"<server cmd>\", is_daemon=true)`), then run `curl` / `browser_navigate` in the next step.".to_string(),
        }
        .into());
    }
    if is_daemon || is_daemon_or_server_command(workspace_root, command_str) {
        return exec_daemon_or_server(workspace_root, command_str).await;
    }

    if run_in_background == Some(true) {
        let wait_ms = wait_ms_before_async.unwrap_or(500);
        return exec_managed_background_task(
            workspace_root,
            command_str,
            wait_ms,
            explicit_context,
        )
        .await;
    }

    if let Some(wait_ms) = wait_ms_before_async {
        let effective_wait_ms = wait_ms.clamp(50, 120_000);
        return exec_managed_background_task(
            workspace_root,
            command_str,
            effective_wait_ms,
            explicit_context,
        )
        .await;
    }

    // Universal deadline-based async auto-promotion in Interactive TUI mode:
    // Any command exceeding the foreground wait budget (or interrupted in <1ms by a live user
    // prompt via `steering_notified`) promotes to a supervised `minitask` job, while standard
    // CLI checks (<10s) finish synchronously and prune cleanly without multi-turn polling churn.
    let inside_minipub = crate::agent::subagent::is_inside_minipub();
    let async_tui_mode = !inside_minipub
        && crate::dev::registry::get_global_dev_registry().is_async_idle_wakeup_enabled();
    let is_classified_workload = classify_background_task_name(command_str).is_some();

    if is_classified_workload || async_tui_mode {
        let default_wait_ms = if inside_minipub {
            timeout_secs
                .map(|s| s.saturating_mul(1000).clamp(500, 120_000))
                .unwrap_or(10_000)
        } else {
            timeout_secs
                .map(|s| s.saturating_mul(1000).clamp(500, 30_000))
                .unwrap_or(10_000)
        };
        return exec_managed_background_task_inner(
            workspace_root,
            command_str,
            default_wait_ms,
            explicit_context,
            !is_classified_workload,
        )
        .await;
    }

    exec_cmd_full(
        workspace_root,
        command_str,
        timeout_secs,
        explicit_context,
        false,
    )
    .await
}

/// Executes a shell command with full control over context limit and background daemon execution.
pub async fn exec_cmd_full(
    workspace_root: &Path,
    command_str: &str,
    timeout_secs: Option<u64>,
    explicit_context: Option<usize>,
    is_daemon: bool,
) -> Result<String> {
    if let Some(reason) = detect_host_self_kill_risk(command_str) {
        return Err(ToolError::InvalidArguments {
            name: "exec_cmd".to_string(),
            reason,
        }
        .into());
    }
    if has_mid_pipeline_background_server(workspace_root, command_str) {
        return Err(ToolError::InvalidArguments {
            name: "exec_cmd".to_string(),
            reason: "Do not background a server with `&` / `nohup` chained with foreground commands in `exec_cmd` — the server process group is terminated as soon as the foreground shell exits. Start the server cleanly with `minitask(action=\"start\", command=\"<server cmd without &>\", is_daemon=true, process_type=\"frontend\")` (or `exec_cmd(command=\"<server cmd>\", is_daemon=true)`), then run `curl` / `browser_navigate` in the next step.".to_string(),
        }
        .into());
    }
    if is_daemon || is_daemon_or_server_command(workspace_root, command_str) {
        return exec_daemon_or_server(workspace_root, command_str).await;
    }

    let timeout = resolve_smart_exec_timeout(command_str, timeout_secs);
    let sandbox_cfg = crate::config::Config::load_for_workspace(workspace_root).sandbox;

    let shell_bin = crate::sandbox::env::resolve_preferred_shell();
    #[cfg(target_os = "macos")]
    let std_cmd = if sandbox_cfg.enabled && crate::sandbox::seatbelt::is_seatbelt_available() {
        let net_policy = match sandbox_cfg.network_policy.as_str() {
            "deny" => crate::sandbox::seatbelt::SeatbeltNetworkPolicy::Deny,
            "localhost" => crate::sandbox::seatbelt::SeatbeltNetworkPolicy::AllowLocalhost,
            _ => crate::sandbox::seatbelt::SeatbeltNetworkPolicy::AllowAll,
        };
        let mut spec = crate::sandbox::seatbelt::SeatbeltProfileSpec::for_workspace(
            workspace_root,
            true,
            false,
        );
        spec.network_policy = net_policy;
        spec.deny_sensitive_home_dirs = sandbox_cfg.deny_sensitive_home_dirs;
        let profile = crate::sandbox::seatbelt::generate_sbpl_profile(&spec);
        let seatbelt_bin = if Path::new("/usr/bin/sandbox-exec").is_file() {
            "/usr/bin/sandbox-exec"
        } else {
            "sandbox-exec"
        };
        let mut cmd = build_sanitized_command(seatbelt_bin, workspace_root);
        cmd.arg("-p")
            .arg(profile)
            .arg(shell_bin)
            .arg("-c")
            .arg(command_str);
        cmd
    } else {
        let mut cmd = build_sanitized_command(shell_bin, workspace_root);
        cmd.arg("-c").arg(command_str);
        cmd
    };
    #[cfg(not(target_os = "macos"))]
    let std_cmd = {
        let mut cmd = build_sanitized_command(shell_bin, workspace_root);
        #[cfg(windows)]
        cmd.arg("/C").arg(command_str);
        #[cfg(not(windows))]
        cmd.arg("-c").arg(command_str);
        #[cfg(target_os = "linux")]
        if sandbox_cfg.enabled {
            let ws = workspace_root.to_path_buf();
            let allow_net = sandbox_cfg.network_policy != "deny";
            let enable_seccomp = sandbox_cfg.seccomp;
            unsafe {
                use std::os::unix::process::CommandExt;
                cmd.pre_exec(move || {
                    apply_landlock_sandbox(&ws, allow_net).map_err(|e| {
                        std::io::Error::new(
                            std::io::ErrorKind::PermissionDenied,
                            format!("Landlock sandbox failed: {}", e),
                        )
                    })?;
                    if enable_seccomp {
                        crate::sandbox::linux_isolation::apply_linux_seccomp_filter().map_err(
                            |e| {
                                std::io::Error::new(
                                    std::io::ErrorKind::PermissionDenied,
                                    format!("Seccomp-BPF filter failed: {}", e),
                                )
                            },
                        )?;
                    }
                    Ok(())
                });
            }
        }
        cmd
    };

    let mut tokio_cmd = tokio::process::Command::from(std_cmd);
    tokio_cmd.kill_on_drop(true);
    tokio_cmd.stdin(std::process::Stdio::null());
    tokio_cmd.stdout(std::process::Stdio::piped());
    tokio_cmd.stderr(std::process::Stdio::piped());

    #[cfg(unix)]
    {
        tokio_cmd.process_group(0);
    }

    let mut child = tokio_cmd
        .spawn()
        .map_err(|e| ToolError::CommandExec(format!("Process spawn error: {}", e)))?;

    #[cfg(target_os = "windows")]
    let _win_job_guard = if sandbox_cfg.enabled {
        let spec = crate::sandbox::windows_sandbox::WindowsSandboxSpec::default();
        crate::sandbox::windows_sandbox::WindowsJobObjectGuard::create(&spec)
            .ok()
            .map(|guard| {
                if let Some(raw_h) = child.raw_handle() {
                    let _ = guard.assign_process_handle(raw_h);
                }
                guard
            })
    } else {
        None
    };

    let child_pid = child.id().unwrap_or(0);
    if child_pid > 0 {
        crate::dev::registry::get_global_dev_registry().register_external_pid(child_pid);
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let mut stdout_buf = Vec::new();
    let mut stderr_buf = Vec::new();
    let max_read_bytes = (crate::constants::EXEC_MAX_OUTPUT_BYTES as u64) + 1;

    let read_stdout = async {
        if let Some(mut out) = stdout {
            use tokio::io::AsyncReadExt;
            let mut limited = (&mut out).take(max_read_bytes);
            let _ = limited.read_to_end(&mut stdout_buf).await;
            // Drain any remaining output to sink so child process does not block on full OS pipe buffer
            let _ = tokio::io::copy(&mut out, &mut tokio::io::sink()).await;
        }
    };

    let read_stderr = async {
        if let Some(mut err) = stderr {
            use tokio::io::AsyncReadExt;
            let mut limited = (&mut err).take(max_read_bytes);
            let _ = limited.read_to_end(&mut stderr_buf).await;
            // Drain any remaining output to sink so child process does not block on full OS pipe buffer
            let _ = tokio::io::copy(&mut err, &mut tokio::io::sink()).await;
        }
    };

    let run_fut = async {
        tokio::join!(read_stdout, read_stderr);
        child.wait().await
    };

    let status = match tokio::time::timeout(timeout, run_fut).await {
        Ok(Ok(s)) => {
            #[cfg(unix)]
            if child_pid > 0 {
                let p_i32 = child_pid as i32;
                let descendants = crate::dev::ports::find_all_descendants(child_pid);
                unsafe {
                    let _ = libc::kill(-p_i32, libc::SIGTERM);
                    for &d in &descendants {
                        let _ = libc::kill(d as i32, libc::SIGTERM);
                        let _ = libc::kill(-(d as i32), libc::SIGTERM);
                    }
                }
                crate::dev::registry::get_global_dev_registry().unregister_external_pid(child_pid);
            }
            s
        }
        Ok(Err(e)) => {
            #[cfg(unix)]
            if child_pid > 0 {
                let p_i32 = child_pid as i32;
                unsafe {
                    let _ = libc::kill(-p_i32, libc::SIGTERM);
                }
                crate::dev::registry::get_global_dev_registry().unregister_external_pid(child_pid);
            }
            return Err(ToolError::CommandExec(format!("Process execution error: {}", e)).into());
        }
        Err(_) => {
            #[cfg(unix)]
            if child_pid > 0 {
                let p_i32 = child_pid as i32;
                let descendants = crate::dev::ports::find_all_descendants(child_pid);
                unsafe {
                    let _ = libc::kill(-p_i32, libc::SIGTERM);
                    let _ = libc::kill(p_i32, libc::SIGTERM);
                    for &d in &descendants {
                        let _ = libc::kill(d as i32, libc::SIGTERM);
                        let _ = libc::kill(-(d as i32), libc::SIGTERM);
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(
                    crate::constants::PROCESS_KILL_GRACE_PERIOD_MS,
                ))
                .await;
                unsafe {
                    let _ = libc::kill(-p_i32, libc::SIGKILL);
                    let _ = libc::kill(p_i32, libc::SIGKILL);
                    for &d in &descendants {
                        let _ = libc::kill(d as i32, libc::SIGKILL);
                        let _ = libc::kill(-(d as i32), libc::SIGKILL);
                    }
                }
                crate::dev::registry::get_global_dev_registry().unregister_external_pid(child_pid);
            }
            let _ = child.kill().await;
            return Err(ToolError::CommandTimeout {
                timeout_secs: timeout.as_secs(),
            }
            .into());
        }
    };

    let stdout_str = String::from_utf8_lossy(&stdout_buf);
    let stderr_str = String::from_utf8_lossy(&stderr_buf);

    let mut combined = String::new();
    if !stdout_str.is_empty() {
        combined.push_str(&stdout_str);
    }
    if !stderr_str.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str("[stderr]: ");
        combined.push_str(&stderr_str);
    }

    let exit_code = status.code();
    #[cfg(unix)]
    let term_signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let term_signal: Option<i32> = None;
    finalize_command_output(
        workspace_root,
        command_str,
        combined,
        &stderr_str,
        exit_code,
        term_signal,
        explicit_context,
    )
}

fn format_signal_name(sig: i32) -> &'static str {
    match sig {
        1 => "SIGHUP",
        2 => "SIGINT",
        3 => "SIGQUIT",
        6 => "SIGABRT",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        13 => "SIGPIPE",
        15 => "SIGTERM",
        _ => "SIGNAL",
    }
}

fn finalize_command_output(
    workspace_root: &Path,
    command_str: &str,
    mut combined: String,
    stderr_str: &str,
    exit_code: Option<i32>,
    term_signal: Option<i32>,
    explicit_context: Option<usize>,
) -> Result<String> {
    if combined.len() > crate::constants::EXEC_MAX_OUTPUT_BYTES {
        let valid_end = combined.floor_char_boundary(crate::constants::EXEC_MAX_OUTPUT_BYTES);
        let truncated = &combined[..valid_end];
        combined = format!(
            "{}\n\n[... Output truncated: exceeded max limit ...]",
            truncated
        );
    }

    let status_code = exit_code.unwrap_or(crate::constants::SIGNAL_KILLED_EXIT_CODE);

    // Preserve full execution output on disk if output exceeds threshold (Phase 115, Phase 117)
    let context_window = explicit_context.unwrap_or_else(|| resolve_context_window(workspace_root));
    let line_threshold = if context_window >= crate::constants::CONTEXT_WINDOW_128K {
        crate::constants::DONUT_EXTENDED_THRESHOLD_LINES
    } else {
        crate::constants::DONUT_STANDARD_THRESHOLD_LINES
    };

    let total_lines = combined.lines().count();
    let total_bytes = combined.len();
    let is_truncated =
        total_lines > line_threshold || total_bytes > crate::constants::EXEC_MAX_OUTPUT_BYTES;

    let rtk_res = super::rtk_filter::RtkFilter::filter_for_workspace(
        workspace_root,
        command_str,
        &combined,
        exit_code,
        context_window,
    );
    // Single-pass compaction: if a specialized RTK filter (declarative TOML rule, test runner,
    // git summary, grouped diagnostics, aligned CLI table, or fs listing) already structured the
    // output, keep it directly without double-filtering. Otherwise, if `compactor` has a dedicated
    // command strategy (`cargo check`, `git diff`, `go test`, `npm`), run `compactor` once on the
    // full ANSI/progress-stripped output so it never sees pre-chopped donut text.
    let compactor_strategy = super::compactor::detect_strategy(command_str);
    let (mut compacted, telemetry_category): (String, &'static str) = if rtk_res.specialized {
        (rtk_res.content, rtk_res.category)
    } else if compactor_strategy != super::compactor::CompactStrategy::Generic {
        let cleaned = super::rtk_filter::RtkFilter::strip_command_progress_noise(
            &super::rtk_filter::strip_ansi(&combined),
        );
        let out = super::compactor::compact_tool_output_for_context(
            command_str,
            &cleaned,
            exit_code,
            context_window,
        );
        let cat = match compactor_strategy {
            super::compactor::CompactStrategy::CargoCheck
            | super::compactor::CompactStrategy::CargoTest => "cargo",
            super::compactor::CompactStrategy::GitDiff
            | super::compactor::CompactStrategy::GitLog => "git",
            super::compactor::CompactStrategy::GoTest
            | super::compactor::CompactStrategy::Pytest => "test",
            super::compactor::CompactStrategy::Npm => "npm",
            super::compactor::CompactStrategy::Generic => rtk_res.category,
        };
        (out, cat)
    } else {
        (rtk_res.content, rtk_res.category)
    };

    if combined.len() > compacted.len() + 64 {
        crate::context::budget::economy::MiniEconomy::record_shell_filter(
            workspace_root,
            telemetry_category,
            combined.len(),
            compacted.len(),
        );
    }

    let compacted_lines = compacted.lines().count();
    let significantly_compacted = (total_lines > 40 || total_bytes > 4096)
        && (compacted_lines * 100 < total_lines.max(1) * 65
            || compacted.len() * 100 < total_bytes.max(1) * 65);
    // RTK failure-triggered `tee` recovery: if a failing command lost ANY filtered lines,
    // always preserve the full redacted output on disk so the agent never has to re-run it.
    let failed_and_filtered =
        status_code != 0 && (compacted_lines < total_lines || compacted.len() + 32 < total_bytes);

    if is_truncated || significantly_compacted || failed_and_filtered {
        let logs_dir = workspace_root.join(".minicode").join("logs");
        if let Err(e) = std::fs::create_dir_all(&logs_dir) {
            tracing::debug!("Could not create .minicode/logs: {}", e);
        }
        let log_file = logs_dir.join("last_exec.log");
        let redacted_raw = crate::sandbox::redact::SecretRedactor::global().redact(&combined);
        if let Err(e) = std::fs::write(&log_file, &redacted_raw) {
            tracing::debug!("Could not write last_exec.log: {}", e);
        }
        let spillover_path =
            super::middleware::save_spillover_output(workspace_root, "exec_cmd", &combined)
                .unwrap_or_else(|| ".minicode/logs/last_exec.log".to_string());
        let log_notice = format!(
            "\n[Full untruncated output ({} lines, {}B) saved to {} (and .minicode/logs/last_exec.log) — use read_file or grep_search on this path if you need omitted lines]",
            total_lines, total_bytes, spillover_path
        );
        if !compacted.contains("last_exec.log") && !compacted.contains("tmp/tool_outputs/") {
            compacted.push_str(&log_notice);
        }
    }
    compacted = crate::security::sanitize_text(&compacted);

    if status_code != 0 {
        let trailing_cmd = command_str
            .rsplit([';', '&', '|'])
            .next()
            .unwrap_or(command_str)
            .trim();
        let trailing_prog = trailing_cmd.split_whitespace().next().unwrap_or("");
        if status_code == 1
            && stderr_str.trim().is_empty()
            && matches!(trailing_prog, "grep" | "egrep" | "fgrep" | "rg")
        {
            return if compacted.trim().is_empty() {
                Ok("(0 matches found)".to_string())
            } else {
                Ok(format!("{}\n(0 matches found)", compacted.trim_end()))
            };
        }

        let frames = crate::context::search::fault_localizer::FaultLocalizer::extract_trace_frames(
            &combined,
        );
        let mut fault_hint = String::new();
        if !frames.is_empty() {
            fault_hint.push_str("\n\n[Where] 📍 Probable Fault Sites:\n");
            let mut seen_locations = std::collections::HashSet::new();
            for frame in frames.iter().take(4) {
                let key = (frame.file_path.clone(), frame.line_number);
                if seen_locations.insert(key) {
                    let start_suggest = frame.line_number.saturating_sub(10).max(1);
                    let end_suggest = frame.line_number + 15;
                    fault_hint.push_str(&format!(
                        "  • `{}:{}` -> Suggested action: `read_file(path: \"{}\", start_line: {}, end_line: {})`\n",
                        frame.file_path, frame.line_number, frame.file_path, start_suggest, end_suggest
                    ));
                }
            }
            fault_hint.push_str("\n[Suggested Next Action]\nInspect the failing code envelopes at the fault sites above and apply surgical repairs using `patch_file`.");
        }

        let out_body = if compacted.trim().is_empty() {
            "(No output captured on stdout/stderr)".to_string()
        } else {
            compacted
        };

        let status_header = if exit_code.is_none() {
            let mut hdr = if let Some(sig) = term_signal {
                format!(
                    "Command terminated by signal {} ({sig})",
                    format_signal_name(sig)
                )
            } else {
                format!("Command terminated by signal (status {status_code})")
            };
            if term_signal.is_none_or(|s| s == 15)
                && command_str.contains("pkill")
                && command_str.contains("-f")
            {
                hdr.push_str(" — `pkill -f` matched its own `bash -c` command line (use a bracket trick like `pkill -f \"[p]attern\"` or stop managed daemons via `minitask(action=\"kill\", id=...)`)");
            }
            hdr
        } else {
            format!("Command exited with non-zero status ({status_code})")
        };

        return Err(ToolError::CommandExec(format!(
            "{status_header}:\n{}{}",
            out_body, fault_hint
        ))
        .into());
    }

    if compacted.trim().is_empty() {
        Ok("Command executed successfully (no output).".to_string())
    } else {
        Ok(compacted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_exec_echo() {
        let temp_dir = std::env::temp_dir();
        let out = exec_cmd(&temp_dir, "echo 'hello minicode'", Some(5))
            .await
            .unwrap();
        assert!(out.contains("hello minicode"));
    }

    #[tokio::test]
    async fn test_exec_timeout() {
        let temp_dir = std::env::temp_dir();
        let res = exec_cmd(&temp_dir, "sleep 3", Some(1)).await;
        assert!(res.is_err());
    }

    #[tokio::test]
    async fn test_exec_nonzero_exit_returns_err_with_fault_sites() {
        let temp_dir = std::env::temp_dir();
        let out = exec_cmd(
            &temp_dir,
            "echo 'error[E0425]: cannot find value `foo` in this scope\n  --> src/main.rs:42:15'; exit 1",
            Some(5),
        )
        .await;
        assert!(out.is_err());
        let err_msg = out.unwrap_err().to_string();
        assert!(err_msg.contains("non-zero status (1)"));
        assert!(err_msg.contains("Probable Fault Sites"));
        assert!(err_msg.contains("src/main.rs:42"));
    }

    #[tokio::test]
    async fn test_exec_grep_zero_matches_succeeds_cleanly() {
        let temp_dir = std::env::temp_dir();
        let out = exec_cmd(
            &temp_dir,
            "echo 'checked'; printf 'alpha\\nbeta\\n' | grep 'nonexistent_token_xyz'",
            Some(5),
        )
        .await
        .expect("grep with 0 matches and empty stderr should succeed");
        assert!(out.contains("checked"));
        assert!(out.contains("(0 matches found)"));
    }

    #[test]
    fn test_resolve_smart_exec_timeout() {
        // Explicit timeout for lightweight commands is honored
        assert_eq!(
            resolve_smart_exec_timeout("ls -la", Some(10)),
            Duration::from_secs(10)
        );

        // Package managers dynamically scale up even if caller passed schema default 30s
        assert!(resolve_smart_exec_timeout("npm install lucide-react", Some(30)).as_secs() >= 120);

        // Heavy install operations dynamically scale to at least 120s
        assert!(resolve_smart_exec_timeout("npm install lucide-react", None).as_secs() >= 120);
        assert!(resolve_smart_exec_timeout("pnpm add react", None).as_secs() >= 60);
        assert!(resolve_smart_exec_timeout("cargo test -j 1", None).as_secs() >= 90);
        assert!(resolve_smart_exec_timeout("uv sync", None).as_secs() >= 120);

        // Explicit large timeout is honored
        assert_eq!(
            resolve_smart_exec_timeout("npm install lucide-react", Some(300)),
            Duration::from_secs(300)
        );

        // Regular commands stay at default 30s (or dynamic base)
        assert_eq!(
            resolve_smart_exec_timeout("ls -la", None),
            Duration::from_secs(30)
        );
        assert_eq!(
            resolve_smart_exec_timeout("cat src/main.rs", None),
            Duration::from_secs(30)
        );
    }

    #[test]
    fn test_classify_background_task_name() {
        assert_eq!(
            classify_background_task_name("bun build src/index.ts --outdir dist").as_deref(),
            Some("bun-build")
        );
        assert_eq!(
            classify_background_task_name("CARGO_BUILD_JOBS=1 cargo test --lib").as_deref(),
            Some("cargo-test")
        );
        assert_eq!(
            classify_background_task_name("pytest -q tests/").as_deref(),
            Some("pytest-tests")
        );
        assert_eq!(
            classify_background_task_name("go build ./...").as_deref(),
            Some("go-build")
        );
        assert_eq!(
            classify_background_task_name("tsc --noEmit").as_deref(),
            Some("tsc")
        );
        assert_eq!(
            classify_background_task_name("bash localupdate.sh").as_deref(),
            Some("bash-localupdate")
        );
        assert_eq!(classify_background_task_name("cargo --version"), None);
        assert_eq!(classify_background_task_name("ls -la"), None);
        assert_eq!(
            classify_background_task_name(
                "cd /home/aswin/programming/vscode/minitest/minitest41 && grep -rn \"foo\" src/"
            ),
            None
        );
        assert_eq!(
            classify_background_task_name(
                "ls node_modules/.bin > /tmp/bins.txt 2>&1; cat /tmp/bins.txt"
            ),
            None
        );
        assert_eq!(
            classify_background_task_name(
                "cd /home/aswin/programming/vscode/minitest/minitest41 && bun run build"
            )
            .as_deref(),
            Some("bun-build")
        );
    }

    #[tokio::test]
    async fn test_exec_cmd_wait_ms_before_async_promotion_and_completion() {
        let temp = tempfile::tempdir().expect("tempdir");

        // 1. Fast command finishes within wait_ms_before_async (2000ms) -> returns output directly
        let fast_out = exec_cmd_with_async_options(
            temp.path(),
            "echo 'fast-build-ok'",
            Some(5),
            None,
            false,
            Some(2000),
            None,
        )
        .await
        .expect("fast command succeeds");
        assert!(fast_out.contains("fast-build-ok"));

        // 2. Slow command exceeds wait_ms_before_async (150ms) -> promotes to async task in minitask
        let async_out = exec_cmd_with_async_options(
            temp.path(),
            "echo 'starting-bundle'; sleep 1; echo 'bundle-complete'",
            Some(10),
            None,
            false,
            Some(150),
            None,
        )
        .await
        .expect("async handoff succeeds");
        assert!(
            async_out.contains("running asynchronously in `minitask`"),
            "Expected minitask async handoff, got:\n{}",
            async_out
        );
        assert!(async_out.contains(".minicode/logs/tasks/"));

        // Wait for background task to finish and verify reactive harvest
        let registry = crate::dev::registry::get_global_dev_registry();
        registry
            .wait_until_active_tasks_settle(Duration::from_secs(4))
            .await;
        let (_ids, block) = registry
            .harvest_newly_completed_tasks_block(temp.path())
            .await
            .expect("expected harvested completed task");
        assert!(block.contains("<completed_background_tasks>"));
        assert!(block.contains("bundle-complete"));
    }

    #[test]
    fn test_minitest50_detached_subshell_and_perl_eval_workload_classification() {
        // 1. Compound command containing a detached background subshell `(bun run preview ... &)`
        //    followed by synchronous `sleep` + `curl` MUST classify as InstantProbe, never ServerDaemon!
        let compound = "pkill -f \"vite preview\"; sleep 1; (bun run preview -- --port 4181 >/tmp/preview.log 2>&1 &); sleep 5; curl http://127.0.0.1:4180";
        let prof = CommandProfile::analyze(compound);
        assert_eq!(prof.workload, CommandWorkload::InstantProbe);
        assert!(!is_daemon_or_server_command(Path::new("."), compound));
        assert_eq!(classify_background_task_name(compound), None);

        // 2. Inline perl / python / node one-liner evaluations MUST classify as InstantProbe!
        let perl_cmd = "perl -0pi -e 's/foo/bar/g' src/components/sections/DualMode.tsx";
        assert_eq!(
            CommandProfile::analyze(perl_cmd).workload,
            CommandWorkload::InstantProbe
        );
        assert_eq!(classify_background_task_name(perl_cmd), None);
        assert_eq!(
            CommandProfile::analyze("python3 -c \"print(42)\"").workload,
            CommandWorkload::InstantProbe
        );
        assert_eq!(
            CommandProfile::analyze("node -e \"console.log(1)\"").workload,
            CommandWorkload::InstantProbe
        );

        // 3. True standalone servers (including `-p <port>`) still classify as ServerDaemon!
        assert_eq!(
            CommandProfile::analyze("bun run dev -- --port 5180").workload,
            CommandWorkload::ServerDaemon
        );
        assert_eq!(
            CommandProfile::analyze("http-server -p 8080").workload,
            CommandWorkload::ServerDaemon
        );
    }

    #[tokio::test]
    async fn test_exec_cmd_honors_explicit_timeout_secs_without_2500ms_clamp() {
        let _global_lock = crate::dev::registry::global_dev_registry_test_lock()
            .lock()
            .await;
        let temp = tempfile::tempdir().expect("tempdir");
        // Command sleeps 3s (> old 2.5s clamp) with explicit timeout_secs = Some(8) and wait_ms_before_async = None;
        // must execute synchronously to completion without backgrounding into minitask!
        let out = exec_cmd_with_async_options(
            temp.path(),
            "sleep 3; echo 'sync-after-3s-ok'",
            Some(8),
            None,
            false,
            None,
            None,
        )
        .await
        .expect("explicit timeout command succeeds synchronously");
        assert!(
            out.contains("sync-after-3s-ok"),
            "Expected synchronous completion output, got:\n{}",
            out
        );
        assert!(!out.contains("running asynchronously in `minitask`"));
    }

    #[test]
    fn test_minitest51_heredoc_python_inline_eval_and_segment_splitting() {
        let heredoc_cmd = r#"python3 - << 'EOF'
with open('FeatureTabs.tsx', 'w') as f:
    f.write("""export function FeatureTabs() { return <div />; };""")
print("patched; done && verified")
EOF
grep -c "FeatureTabs" FeatureTabs.tsx"#;

        let segs = CommandProfile::split_shell_segments(heredoc_cmd);
        assert_eq!(
            segs.len(),
            2,
            "Heredoc body must stay intact inside segment 0; got: {:?}",
            segs
        );
        assert!(segs[0].0.starts_with("python3 - << 'EOF'"));
        assert!(segs[0].0.ends_with("EOF"));
        assert_eq!(segs[1].0, "grep -c \"FeatureTabs\" FeatureTabs.tsx");

        let prof = CommandProfile::analyze(heredoc_cmd);
        assert_eq!(prof.workload, CommandWorkload::InstantProbe);
        assert_eq!(classify_background_task_name(heredoc_cmd), None);
    }

    #[test]
    fn test_minitest54_posix_for_loop_probe_not_misclassified_as_managed_task() {
        let loop_probe = r#"cd /tmp && for f in src/App.tsx src/pages/HomePage.tsx src/components/Navbar.tsx; do echo "=== $f ==="; cat -n "$f"; done"#;
        let prof = CommandProfile::analyze(loop_probe);
        assert_eq!(prof.workload, CommandWorkload::InstantProbe);
        assert_eq!(classify_background_task_name(loop_probe), None);

        let loop_build = r#"for pkg in core cli; do cargo test -p "$pkg"; done"#;
        let build_prof = CommandProfile::analyze(loop_build);
        assert_eq!(build_prof.workload, CommandWorkload::BuildOrTest);
    }

    #[test]
    fn test_minitest59_for_loop_command_substitution_assignment_stays_instant_probe() {
        let loop_wc = r#"for f in src/components/*.tsx; do n=$(wc -l < "$f"); if [ "$n" -gt 200 ]; then echo "OVER: $n $f"; fi; done; echo "check done""#;
        let prof = CommandProfile::analyze(loop_wc);
        assert_eq!(prof.workload, CommandWorkload::InstantProbe);
        assert_eq!(classify_background_task_name(loop_wc), None);
        assert_ne!(prof.task_slug, "l");
    }

    #[tokio::test]
    async fn test_minitest64_piped_cd_slug_wait_ms_honored_and_bash_pipestatus() {
        // 1. Leading `cd <dir> &&` + trailing `| tail` / `| head` must synthesize `<prog>-<action>`, never `cd-minitest64`
        assert_eq!(
            derive_dynamic_command_slug(
                "cd /home/aswin/programming/vscode/minitest/minitest64 && npm run build 2>&1 | tail -25"
            ),
            "npm-build"
        );
        assert_eq!(
            derive_dynamic_command_slug(
                "cd /home/aswin/programming/vscode/minitest/minitest64 && npx eslint . 2>&1 | head -60"
            ),
            "npx-eslint"
        );

        // 2. Bash `${PIPESTATUS[0]}` executes cleanly without `sh: 1: Bad substitution` when bash is available
        let temp = tempfile::tempdir().expect("tempdir");
        if std::path::Path::new("/bin/bash").is_file()
            || std::path::Path::new("/usr/bin/bash").is_file()
        {
            let pipe_out = exec_cmd_with_async_options(
                temp.path(),
                "echo 'lint-clean' | tail -1; echo \"pipe_rc=${PIPESTATUS[0]}\"",
                Some(5),
                None,
                false,
                Some(2_000),
                None,
            )
            .await
            .expect("bash PIPESTATUS command succeeds");
            assert!(
                pipe_out.contains("pipe_rc=0"),
                "Expected pipe_rc=0, got: {}",
                pipe_out
            );
        }
    }

    #[test]
    fn test_minitest77_mid_pipeline_background_server_rejected() {
        let temp = tempfile::tempdir().expect("tempdir");
        let mixed = "cd /tmp && nohup python3 -m http.server 8781 --bind 127.0.0.1 > /tmp/serve.log 2>&1 & sleep 2; curl -s http://127.0.0.1:8781/index.html";
        assert!(has_mid_pipeline_background_server(temp.path(), mixed));
        assert!(!is_daemon_or_server_command(temp.path(), mixed));

        // Clean daemon server command without chained foreground probe must still classify as server daemon
        let clean_server = "python3 -m http.server 8781 --bind 127.0.0.1";
        assert!(!has_mid_pipeline_background_server(
            temp.path(),
            clean_server
        ));
        assert!(is_daemon_or_server_command(temp.path(), clean_server));

        // minitest78 regression: read-only instant shell probes like `du -sh` / `df` / `sha256sum`
        // must classify as InstantProbe and never spawn a managed `minitask` entry/log!
        let du_probe = "cd /tmp && ls -la assets && wc -l index.html && du -sh index.html assets/";
        assert_eq!(
            CommandProfile::analyze(du_probe).workload,
            CommandWorkload::InstantProbe
        );
        assert_eq!(classify_background_task_name(du_probe), None);
        assert_eq!(classify_background_task_name("sha256sum index.html"), None);

        // minitest79 regression: syntax-only checks (`node --check "$f"`, `bash -n`, `python3 -m py_compile`)
        // must classify as InstantProbe and never spawn a managed `node-f` minitask log!
        let node_check_loop = r#"for f in js/*.js; do node --check "$f" && echo "OK $f"; done; grep -n 'foo' index.html || echo "CLEAN""#;
        assert_eq!(
            CommandProfile::analyze(node_check_loop).workload,
            CommandWorkload::InstantProbe
        );
        assert_eq!(classify_background_task_name(node_check_loop), None);
        assert_eq!(
            classify_background_task_name("bash -n localupdate.sh"),
            None
        );
        assert_eq!(
            classify_background_task_name("python3 -m py_compile app.py"),
            None
        );

        // minitest81 regression: quoted shell variable assignments containing spaces & semicolons
        // (`UA="Mozilla/5.0 (X11; Linux x86_64)..."`) must remain a single skipped token so
        // `cd && rm && curl` stays InstantProbe instead of spawning a `x11-linux` minitask log!
        let quoted_ua_curl = "cd assets/fonts && rm -f *.woff2\nUA=\"Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/120.0 Safari/537.36\"\ncurl -s -A \"$UA\" \"https://fonts.googleapis.com/css2?family=Inter\" -o inter.css\ncat inter.css";
        let ua_prof = CommandProfile::analyze(quoted_ua_curl);
        assert_eq!(ua_prof.workload, CommandWorkload::InstantProbe);
        assert_eq!(classify_background_task_name(quoted_ua_curl), None);
        assert_ne!(ua_prof.task_slug, "x11-linux");
        // minitest89 regression: `/usr/bin/time -f "%e s" node ...` wrapper format flags must not
        // corrupt the program slug into `e-s-node`, and `rmdir` must classify as InstantProbe.
        let timed_node = r#"cd /tmp && /usr/bin/time -f "%e s" node tests/landing.test.js"#;
        let timed_prof = CommandProfile::analyze(timed_node);
        assert_eq!(timed_prof.program, "node");
        assert_ne!(timed_prof.task_slug, "e-s-node");

        let rmdir_cmd = "cd /tmp && cat package.json && rm -f package-lock.json && rmdir node_modules 2>/dev/null; ls -a";
        assert_eq!(
            CommandProfile::analyze(rmdir_cmd).workload,
            CommandWorkload::InstantProbe
        );
        assert_eq!(classify_background_task_name(rmdir_cmd), None);
        assert_eq!(
            crate::dev::models::DevProcessType::from_str_loose(
                "minibrowse serve --port 9444 --headless"
            )
            .to_string(),
            "Browser"
        );
    }

    #[test]
    fn test_minitest90_shell_loop_with_trailing_echo_preserves_substantive_command_slug() {
        let cmd = r#"for u in https://example.com https://example.org; do code=$(curl -s -o /dev/null -w "%{http_code}" "$u"); echo "$u -> $code"; done"#;
        let slug = derive_dynamic_command_slug(cmd);
        assert_eq!(
            slug, "curl",
            "Shell loop with curl + trailing echo must derive slug 'curl', not 'echo'"
        );
    }

    #[test]
    fn test_finalize_command_output_single_pass_avoids_double_filtering() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cfg_dir = tmp.path().join(".minicode");
        std::fs::create_dir_all(&cfg_dir).expect("mkdir .minicode");
        std::fs::write(
            cfg_dir.join("rtk_filters.toml"),
            r#"
[[filters]]
name = "custom-cargo"
match_command = "cargo test"
keep_lines_matching = ["^CUSTOM_KEEP:"]
"#,
        )
        .expect("write rtk_filters.toml");

        let mut raw = String::new();
        for i in 1..=20 {
            raw.push_str(&format!("running noise line {i}\n"));
        }
        raw.push_str("CUSTOM_KEEP: sentinel-survived-single-pass\n");

        let out = finalize_command_output(
            tmp.path(),
            "cargo test",
            raw,
            "",
            Some(0),
            None,
            Some(64_000),
        )
        .expect("finalize succeeds");
        assert!(
            out.contains("CUSTOM_KEEP: sentinel-survived-single-pass"),
            "specialized RTK filter output must not be overwritten or double-filtered by compactor; got: {out}"
        );

        // minitest89 regression: signal termination (`pkill -f` self-match) reports SIGTERM clearly
        let sig_err = finalize_command_output(
            tmp.path(),
            r#"pkill -f "http.server 4180" ; sleep 1"#,
            String::new(),
            "",
            None,
            Some(15),
            Some(64_000),
        )
        .expect_err("signal kill must return Err")
        .to_string();
        assert!(sig_err.contains("SIGTERM (15)"), "got: {sig_err}");
        assert!(sig_err.contains("pkill -f"), "got: {sig_err}");
    }

    #[test]
    fn test_detect_host_self_kill_risk_blocks_minitest2_and_allows_safe_commands() {
        // Exact minitest2 incident: `pgrep -x minicode | head -1` picked the live host minicode PID
        let minitest2_cmd = "cd /tmp/mcrel && setsid ./minicode < /dev/null > /tmp/mc_tui.log 2>&1 &\nsleep 4\nPID=$(pgrep -x minicode | head -1)\necho \"pid=$PID\"\nif [ -n \"$PID\" ]; then grep -E \"VmRSS|VmHWM|Threads\" /proc/$PID/status; fi\nkill $PID 2>/dev/null";
        assert!(
            detect_host_self_kill_risk_for_pid(minitest2_cmd, 252929).is_some(),
            "Must block pgrep minicode + kill $PID self-kill pattern"
        );

        // Direct pkill / killall / bracket trick / xargs / direct host PID / broadcast -1
        assert!(detect_host_self_kill_risk_for_pid("pkill -x minicode", 252929).is_some());
        assert!(detect_host_self_kill_risk_for_pid("pkill -f \"[m]inicode\"", 252929).is_some());
        assert!(detect_host_self_kill_risk_for_pid("killall -9 minicode", 252929).is_some());
        assert!(
            detect_host_self_kill_risk_for_pid("pgrep minicode | xargs kill", 252929).is_some()
        );
        assert!(detect_host_self_kill_risk_for_pid("kill 252929", 252929).is_some());
        assert!(detect_host_self_kill_risk_for_pid("kill -9 252929", 252929).is_some());
        assert!(detect_host_self_kill_risk_for_pid("kill -TERM -1", 252929).is_some());
        assert!(detect_host_self_kill_risk_for_pid("kill -9 -1", 252929).is_some());

        // Safe patterns must remain allowed (zero false positives)
        assert!(
            detect_host_self_kill_risk_for_pid(
                "cd /tmp/mcrel && ./minicode < /dev/null & CHILD=$!; sleep 2; kill $CHILD",
                252929
            )
            .is_none(),
            "Capturing child PID via $! must be allowed"
        );
        assert!(
            detect_host_self_kill_risk_for_pid("pkill -f \"http.server 4173\"", 252929).is_none()
        );
        assert!(detect_host_self_kill_risk_for_pid("kill 999999", 252929).is_none());
        assert!(
            detect_host_self_kill_risk_for_pid("echo \"never run pkill minicode\"", 252929)
                .is_none()
        );
        assert!(detect_host_self_kill_risk_for_pid(
            "grep \"killall minicode\" src/tools/exec.rs",
            252929
        )
        .is_none());
        assert!(detect_host_self_kill_risk_for_pid(
            "python3 - <<'PY'\n# pkill minicode\nprint('ok')\nPY",
            252929
        )
        .is_none());
    }
}
