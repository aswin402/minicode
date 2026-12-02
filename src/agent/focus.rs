//! Native Executive-Clarity & Action-First Focus Engine (`ayghri/i-have-adhd` core superpower).
//!
//! Zero `/commands`, zero regex, zero panics:
//! - Natural-language activation/deactivation (`FocusMode::detect_natural_trigger`) persisted
//!   via symlink-safe `.minicode/.focus-active` (mirroring `Caveman` and `Ponytail`).
//! - Injects the 10 concrete cognitive-clarity rules (action-first lead, numbered multi-step
//!   tasks, single concrete next step, zero tangents, explicit state anchor, bounded time
//!   estimates, visible incremental wins, matter-of-fact errors, max-5 list cap, zero filler).
//! - Deterministic response cognitive-load auditor (`audit_focus_response`) for telemetry & tests.

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Hard list-item ceiling enforced by `ayghri/i-have-adhd` Rule 9.
pub const MAX_FOCUS_LIST_ITEMS: usize = 5;
const MAX_FLAG_BYTES: u64 = 32;

/// Declarative natural-language deactivation phrases (zero regex).
const FOCUS_OFF_PHRASES: &[&str] = &[
    "stop focus mode",
    "disable focus mode",
    "focus mode off",
    "stop adhd mode",
    "disable adhd mode",
    "adhd mode off",
    "normal output mode",
    "verbose mode",
];

/// Declarative natural-language activation phrases (zero regex).
const FOCUS_ON_PHRASES: &[&str] = &[
    "i have adhd",
    "i-have-adhd",
    "adhd mode",
    "enable adhd mode",
    "focus mode",
    "enable focus mode",
    "use focus mode",
    "action first mode",
    "zero fluff mode",
];

/// Declarative conversational preamble phrases flagged by Rule 1 & Rule 10.
const FILLER_PREAMBLES: &[&str] = &[
    "great question",
    "that's a great question",
    "sure thing",
    "certainly!",
    "absolutely!",
    "of course!",
    "let me think about this",
    "happy to help",
    "i'd be happy to",
];

/// Declarative conversational closing phrases flagged by Rule 10.
const FILLER_CLOSERS: &[&str] = &[
    "hope this helps",
    "let me know if you need anything else",
    "feel free to ask",
    "don't hesitate to reach out",
    "good luck!",
];

/// Executive-clarity focus mode state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FocusMode {
    #[default]
    Off,
    Active,
}

impl FocusMode {
    /// Parses a persisted or configured focus mode string.
    #[must_use]
    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" | "on" | "enabled" | "true" | "adhd" | "focus" => Self::Active,
            _ => Self::Off,
        }
    }

    /// Canonical string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Active => "active",
        }
    }

    /// Returns `true` when executive-clarity focus mode is enabled.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        matches!(self, Self::Active)
    }

    /// Detects natural-language activation/deactivation triggers in a user prompt
    /// without requiring any slash command or regex.
    #[must_use]
    pub fn detect_natural_trigger(user_message: &str) -> Option<Self> {
        let trimmed = user_message.trim();
        if trimmed.is_empty() || trimmed.len() > 300 {
            return None;
        }
        let lower = trimmed.to_ascii_lowercase();
        if FOCUS_OFF_PHRASES.iter().any(|p| lower.contains(*p)) {
            return Some(Self::Off);
        }
        if FOCUS_ON_PHRASES.iter().any(|p| lower.contains(*p)) {
            return Some(Self::Active);
        }
        None
    }
}

/// Default workspace flag file path: `.minicode/.focus-active`.
#[must_use]
pub fn default_flag_path(workspace_dir: &Path) -> PathBuf {
    workspace_dir
        .join(crate::constants::WORKSPACE_DIR_NAME)
        .join(".focus-active")
}

/// Safely reads `.minicode/.focus-active`, rejecting symlinks and oversized files.
#[must_use]
pub fn read_flag_safe(flag_path: &Path) -> Option<FocusMode> {
    let meta = fs::symlink_metadata(flag_path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_FLAG_BYTES {
        return None;
    }
    let file = fs::File::open(flag_path).ok()?;
    let mut buf = String::new();
    file.take(MAX_FLAG_BYTES).read_to_string(&mut buf).ok()?;
    Some(FocusMode::from_str_loose(&buf))
}

/// Safely writes or clears `.minicode/.focus-active`, refusing to traverse symlinks.
pub fn write_flag_safe(flag_path: &Path, mode: FocusMode) -> std::io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(flag_path) {
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Refusing to write focus flag through symlink",
            ));
        }
    }
    match mode {
        FocusMode::Off => {
            if flag_path.exists() {
                fs::remove_file(flag_path)?;
            }
            Ok(())
        }
        FocusMode::Active => {
            if let Some(parent) = flag_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut f = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(flag_path)?;
            std::io::Write::write_all(&mut f, b"active\n")
        }
    }
}

/// Resolves live workspace FocusMode from `.minicode/.focus-active`.
#[must_use]
pub fn resolve_focus_mode(workspace_dir: &Path) -> FocusMode {
    read_flag_safe(&default_flag_path(workspace_dir)).unwrap_or(FocusMode::Off)
}

/// Formats the compact `<focus_clarity_mode>` prompt block injected when Focus Mode is active.
#[must_use]
pub fn build_focus_recency_block() -> String {
    let mut out = String::from("  <focus_clarity_mode source=\"ayghri/i-have-adhd\">\n");
    out.push_str(
        "    ACTIVE — Apply all 10 Executive-Clarity Output Rules strictly on this turn:\n",
    );
    out.push_str(
        "    1. Lead with the immediate action or answer (zero opening preamble or pleasantries).\n",
    );
    out.push_str(
        "    2. Number multi-step workflows (1., 2., 3.) and cap any list to <= 5 items.\n",
    );
    out.push_str("    3. Restate brief current `State:` anchor and highlight visible completed wins (`✔`).\n");
    out.push_str("    4. Report errors matter-of-factly (zero apologies); give concrete time bounds (`~2 min`), zero tangents.\n");
    out.push_str(
        "    5. End with ONE concrete `Next:` step (zero closing filler like 'Hope this helps').\n",
    );
    out.push_str("  </focus_clarity_mode>\n");
    out
}

/// Result of auditing an assistant reply against the `i-have-adhd` cognitive-load rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusAuditReport {
    pub passed: bool,
    pub max_consecutive_list_items: usize,
    pub has_filler_preamble: bool,
    pub has_filler_closer: bool,
    pub has_next_action: bool,
    pub violations: Vec<String>,
}

/// Deterministically checks whether an assistant response adheres to key `i-have-adhd` rules.
#[must_use]
pub fn audit_focus_response(text: &str) -> FocusAuditReport {
    let mut violations = Vec::new();
    let trimmed = text.trim();
    let lower_first_line = trimmed
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let lower_last_lines: String = trimmed
        .lines()
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();

    let has_filler_preamble = FILLER_PREAMBLES
        .iter()
        .any(|p| lower_first_line.contains(*p));
    if has_filler_preamble {
        violations.push("Rule 1/10: Opening conversational preamble detected.".to_string());
    }

    let has_filler_closer = FILLER_CLOSERS.iter().any(|c| lower_last_lines.contains(*c));
    if has_filler_closer {
        violations.push("Rule 10: Conversational closing filler detected.".to_string());
    }

    let mut current_run = 0usize;
    let mut max_run = 0usize;
    let mut in_fence = false;
    for line in trimmed.lines() {
        let l = line.trim_start();
        if l.starts_with("```") {
            in_fence = !in_fence;
            current_run = 0;
            continue;
        }
        if in_fence {
            continue;
        }
        let is_bullet = l.starts_with("- ") || l.starts_with("* ") || l.starts_with("• ");
        let is_numbered = l
            .split_once(". ")
            .is_some_and(|(num, _)| !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()));
        if is_bullet || is_numbered {
            current_run += 1;
            if current_run > max_run {
                max_run = current_run;
            }
        } else if !l.is_empty() {
            current_run = 0;
        }
    }
    if max_run > MAX_FOCUS_LIST_ITEMS {
        violations.push(format!(
            "Rule 9: Consecutive list has {max_run} items (cap is {MAX_FOCUS_LIST_ITEMS})."
        ));
    }

    let has_next_action = lower_last_lines.contains("next:")
        || lower_last_lines.contains("next step")
        || lower_last_lines.contains("run `");

    FocusAuditReport {
        passed: violations.is_empty(),
        max_consecutive_list_items: max_run,
        has_filler_preamble,
        has_filler_closer,
        has_next_action,
        violations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_focus_natural_triggers_and_flag_persistence() {
        assert_eq!(
            FocusMode::detect_natural_trigger("I have ADHD, keep responses action-first"),
            Some(FocusMode::Active)
        );
        assert_eq!(
            FocusMode::detect_natural_trigger("enable focus mode"),
            Some(FocusMode::Active)
        );
        assert_eq!(
            FocusMode::detect_natural_trigger("stop focus mode"),
            Some(FocusMode::Off)
        );
        assert_eq!(
            FocusMode::detect_natural_trigger("refactor src/main.rs"),
            None
        );

        let dir = tempfile::tempdir().expect("tempdir");
        let flag = default_flag_path(dir.path());
        assert_eq!(resolve_focus_mode(dir.path()), FocusMode::Off);
        write_flag_safe(&flag, FocusMode::Active).expect("write active");
        assert_eq!(resolve_focus_mode(dir.path()), FocusMode::Active);
        write_flag_safe(&flag, FocusMode::Off).expect("clear flag");
        assert_eq!(resolve_focus_mode(dir.path()), FocusMode::Off);
    }

    #[test]
    fn test_focus_response_auditor() {
        let crisp = "State: auth test failing.\n1. Update `verify_token` in `src/auth.rs`.\n2. Run `cargo test auth` (~1 min).\n✔ Config loaded.\nNext: Paste the first failing line if any test fails.";
        let ok = audit_focus_response(crisp);
        assert!(ok.passed, "violations: {:?}", ok.violations);
        assert!(ok.has_next_action);
        assert_eq!(ok.max_consecutive_list_items, 2);

        let noisy = "Great question! Let me think about this.\n- a\n- b\n- c\n- d\n- e\n- f\nHope this helps!";
        let bad = audit_focus_response(noisy);
        assert!(!bad.passed);
        assert!(bad.has_filler_preamble);
        assert!(bad.has_filler_closer);
        assert_eq!(bad.max_consecutive_list_items, 6);
    }
}
