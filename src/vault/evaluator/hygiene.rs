//! Tier-1 PII, Local-Path Hygiene Scanner & Tree-sitter Bundled Script Linter
//! (`NVIDIA/SkillEvaluator` Tier-1 `pii-scan` + `lint-scripts`, implemented natively in Rust).
//!
//! Zero regexes, zero external binaries, zero `walkdir`:
//! - Structural token/byte scanners detect leaked developer home directories (`/home/<user>/`,
//!   `/Users/<user>/`, `C:\Users\<user>\`), personal emails, private RFC1918 IPv4 hosts,
//!   SSN-shaped identifiers, and embedded credentials (via `SecretRedactor`).
//! - Tree-sitter CST parsers (Python, JS, TS, TSX, Rust) and structural shell checks lint
//!   executable helper scripts bundled inside `<skill_dir>/scripts/`, `bin/`, or `hooks/`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use tree_sitter::{Language, Node, Parser};

const SCRIPT_SUBDIRS: &[&str] = &["scripts", "bin", "hooks"];
const MAX_SCRIPT_SCAN_FILES: usize = 32;
const MAX_SCRIPT_SCAN_DEPTH: usize = 3;
const MAX_SCRIPT_BYTES: usize = 256 * 1024;

/// Severity of a Tier-1 PII or bundled-script hygiene finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HygieneSeverity {
    Info,
    Warning,
    Error,
}

impl HygieneSeverity {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// Typed category for Tier-1 PII & script hygiene findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HygieneKind {
    LocalHomePath,
    PersonalEmail,
    PrivateIpAddress,
    SsnIdentifier,
    EmbeddedSecret,
    ScriptSyntaxError,
    ShellShebangMissing,
    ShellStrictModeMissing,
}

/// A single actionable hygiene diagnostic produced by Tier-1 scanning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygieneFinding {
    pub rule_id: String,
    pub kind: HygieneKind,
    pub severity: HygieneSeverity,
    pub file: String,
    pub line: usize,
    pub message: String,
    pub remediation: String,
}

/// Scans a skill's `SKILL.md` content and optional on-disk skill folder for PII/local-path
/// leakage and bundled script hygiene issues.
#[must_use]
pub fn audit_skill_hygiene(
    markdown_content: &str,
    skill_dir: Option<&Path>,
) -> Vec<HygieneFinding> {
    let mut findings = scan_text_pii_and_paths("SKILL.md", markdown_content);

    if let Some(dir) = skill_dir {
        let mut script_findings = lint_bundled_scripts(dir);
        findings.append(&mut script_findings);
    }

    findings
}

/// Sanitizes workspace-specific absolute paths and user home-directory prefixes into
/// portable workspace-relative or `~/` paths before persisting auto-harvested skills.
#[must_use]
pub fn sanitize_local_paths(text: &str, workspace_root: &Path) -> String {
    let mut out = text.to_string();

    let mut prefixes: Vec<String> = Vec::new();
    let raw_ws = workspace_root.to_string_lossy().replace('\\', "/");
    if raw_ws.len() >= 4 {
        prefixes.push(raw_ws);
    }
    if let Ok(canon) = fs::canonicalize(workspace_root) {
        let c = canon.to_string_lossy().replace('\\', "/");
        if c.len() >= 4 && !prefixes.contains(&c) {
            prefixes.push(c);
        }
    }
    // Longest prefix first so nested paths replace cleanly
    prefixes.sort_by_key(|p| std::cmp::Reverse(p.len()));

    for prefix in &prefixes {
        let with_slash = if prefix.ends_with('/') {
            prefix.clone()
        } else {
            format!("{prefix}/")
        };
        if out.contains(&with_slash) {
            out = out.replace(&with_slash, "./");
        }
        if out.contains(prefix) {
            out = out.replace(prefix, ".");
        }
    }

    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home_str = home.to_string_lossy().replace('\\', "/");
        if home_str.len() >= 4 {
            let with_slash = if home_str.ends_with('/') {
                home_str.clone()
            } else {
                format!("{home_str}/")
            };
            if out.contains(&with_slash) {
                out = out.replace(&with_slash, "~/");
            }
        }
    }

    out
}

/// Zero-regex structural scanner for local home paths, personal emails, private RFC1918 IPs,
/// SSN-shaped identifiers, and embedded credentials.
#[must_use]
pub fn scan_text_pii_and_paths(rel_file: &str, content: &str) -> Vec<HygieneFinding> {
    let mut findings = Vec::new();

    for (idx, line) in content.lines().enumerate() {
        let line_no = idx + 1;

        if let Some(leaked_path) = detect_local_home_path(line) {
            findings.push(HygieneFinding {
                rule_id: "PII-PATH".to_string(),
                kind: HygieneKind::LocalHomePath,
                severity: HygieneSeverity::Warning,
                file: rel_file.to_string(),
                line: line_no,
                message: format!(
                    "Hardcoded developer home directory path `{}` leaks local environment identity.",
                    leaked_path
                ),
                remediation: "Replace absolute user paths with workspace-relative paths or `~/`."
                    .to_string(),
            });
        }

        if let Some(email) = detect_personal_email(line) {
            findings.push(HygieneFinding {
                rule_id: "PII-EMAIL".to_string(),
                kind: HygieneKind::PersonalEmail,
                severity: HygieneSeverity::Warning,
                file: rel_file.to_string(),
                line: line_no,
                message: format!("Non-placeholder email address `{}` detected in skill.", email),
                remediation: "Remove personal emails or replace with an RFC-2606 placeholder (`user@example.com`)."
                    .to_string(),
            });
        }

        if let Some(ip) = detect_private_ipv4(line) {
            findings.push(HygieneFinding {
                rule_id: "PII-NET".to_string(),
                kind: HygieneKind::PrivateIpAddress,
                severity: HygieneSeverity::Info,
                file: rel_file.to_string(),
                line: line_no,
                message: format!("Private RFC1918 IPv4 address `{}` embedded in skill.", ip),
                remediation: "Parameterize internal hosts via environment variables or RFC-5737 test ranges (`192.0.2.x`)."
                    .to_string(),
            });
        }

        if detect_ssn_shape(line) {
            findings.push(HygieneFinding {
                rule_id: "PII-SSN".to_string(),
                kind: HygieneKind::SsnIdentifier,
                severity: HygieneSeverity::Error,
                file: rel_file.to_string(),
                line: line_no,
                message: "SSN-shaped numeric identifier (`DDD-DD-DDDD`) detected.".to_string(),
                remediation: "Scrub personal government identifiers from skill files immediately."
                    .to_string(),
            });
        }
    }

    // Reuse unified SecretRedactor (prefix + Shannon entropy + active env secret harvesting)
    let redacted = crate::security::redact_secrets(content);
    for (line_no, warning) in redacted.warnings {
        findings.push(HygieneFinding {
            rule_id: "PII-SECRET".to_string(),
            kind: HygieneKind::EmbeddedSecret,
            severity: HygieneSeverity::Error,
            file: rel_file.to_string(),
            line: line_no.max(1),
            message: format!("Embedded secret/credential detected: {}", warning),
            remediation:
                "Remove hardcoded secrets and read credentials from runtime environment variables."
                    .to_string(),
        });
    }

    findings
}

/// Lints helper scripts bundled under `<skill_dir>/scripts/`, `bin/`, or `hooks/`
/// using Tree-sitter CST parsers (Python/JS/TS/TSX/Rust) and structural shell checks.
#[must_use]
pub fn lint_bundled_scripts(skill_dir: &Path) -> Vec<HygieneFinding> {
    let mut files = Vec::new();
    for subdir in SCRIPT_SUBDIRS {
        let root = skill_dir.join(subdir);
        if root.is_dir() {
            collect_files_bounded(skill_dir, &root, 0, &mut files);
        }
    }

    let mut findings = Vec::new();
    for (rel_path, full_path) in files {
        let Ok(meta) = fs::metadata(&full_path) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || (meta.len() as usize) > MAX_SCRIPT_BYTES {
            continue;
        }
        let Ok(code) = fs::read_to_string(&full_path) else {
            continue;
        };

        // Run PII & secret scan on bundled scripts as well
        findings.extend(scan_text_pii_and_paths(&rel_path, &code));

        let ext = full_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();

        if let Some(lang) = tree_sitter_language_for_ext(&ext) {
            findings.extend(lint_tree_sitter_syntax(&rel_path, &code, lang));
        } else if matches!(ext.as_str(), "sh" | "bash") {
            findings.extend(lint_shell_script_hygiene(&rel_path, &code));
        }
    }

    findings
}

fn collect_files_bounded(
    base_dir: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<(String, std::path::PathBuf)>,
) {
    if depth > MAX_SCRIPT_SCAN_DEPTH || out.len() >= MAX_SCRIPT_SCAN_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if out.len() >= MAX_SCRIPT_SCAN_FILES {
            break;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files_bounded(base_dir, &path, depth + 1, out);
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(base_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
}

fn tree_sitter_language_for_ext(ext: &str) -> Option<Language> {
    match ext {
        "py" | "pyw" => Some(tree_sitter_python::LANGUAGE.into()),
        "js" | "mjs" | "cjs" | "jsx" => Some(tree_sitter_javascript::LANGUAGE.into()),
        "ts" | "mts" | "cts" => Some(tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()),
        "tsx" => Some(tree_sitter_typescript::LANGUAGE_TSX.into()),
        "rs" => Some(tree_sitter_rust::LANGUAGE.into()),
        _ => None,
    }
}

fn lint_tree_sitter_syntax(rel_path: &str, code: &str, lang: Language) -> Vec<HygieneFinding> {
    let mut parser = Parser::new();
    if parser.set_language(&lang).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(code, None) else {
        return Vec::new();
    };
    let root = tree.root_node();
    if !root.has_error() {
        return Vec::new();
    }

    let mut error_lines: Vec<(usize, String)> = Vec::new();
    collect_cst_errors(root, &mut error_lines);
    error_lines.truncate(5);

    error_lines
        .into_iter()
        .map(|(line, kind)| HygieneFinding {
            rule_id: "SCR-AST-SYNTAX".to_string(),
            kind: HygieneKind::ScriptSyntaxError,
            severity: HygieneSeverity::Error,
            file: rel_path.to_string(),
            line,
            message: format!(
                "Tree-sitter parse error (`{}`) in bundled script `{}` at line {}.",
                kind, rel_path, line
            ),
            remediation: "Fix syntax error in the bundled helper script before shipping the skill."
                .to_string(),
        })
        .collect()
}

fn collect_cst_errors(node: Node<'_>, out: &mut Vec<(usize, String)>) {
    if out.len() >= 8 {
        return;
    }
    if node.is_error() || node.is_missing() {
        let line = node.start_position().row + 1;
        let kind = if node.is_missing() {
            format!("missing {}", node.kind())
        } else {
            "ERROR".to_string()
        };
        if !out.iter().any(|(l, _)| *l == line) {
            out.push((line, kind));
        }
        return;
    }
    if !node.has_error() {
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.has_error() || child.is_error() || child.is_missing() {
            collect_cst_errors(child, out);
        }
    }
}

fn lint_shell_script_hygiene(rel_path: &str, code: &str) -> Vec<HygieneFinding> {
    let mut findings = Vec::new();
    let first_non_empty = code.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    if !first_non_empty.starts_with("#!") {
        findings.push(HygieneFinding {
            rule_id: "SCR-SH-SHEBANG".to_string(),
            kind: HygieneKind::ShellShebangMissing,
            severity: HygieneSeverity::Warning,
            file: rel_path.to_string(),
            line: 1,
            message: format!(
                "Bundled shell script `{}` is missing a `#!` shebang.",
                rel_path
            ),
            remediation: "Add `#!/usr/bin/env bash` (or `#!/bin/sh`) on line 1.".to_string(),
        });
    }

    let has_strict_mode = code.lines().take(25).any(|line| {
        let trimmed = line.trim();
        !trimmed.starts_with('#')
            && trimmed.starts_with("set ")
            && (trimmed.contains("-e") || trimmed.contains("errexit"))
    });
    if !has_strict_mode {
        findings.push(HygieneFinding {
            rule_id: "SCR-SH-STRICT".to_string(),
            kind: HygieneKind::ShellStrictModeMissing,
            severity: HygieneSeverity::Info,
            file: rel_path.to_string(),
            line: 1,
            message: format!(
                "Bundled shell script `{}` does not enable fail-fast mode (`set -euo pipefail` or `set -e`).",
                rel_path
            ),
            remediation: "Add `set -euo pipefail` near the top so command failures fail loudly."
                .to_string(),
        });
    }

    findings
}

fn detect_local_home_path(line: &str) -> Option<String> {
    const PREFIXES: &[&str] = &["/home/", "/Users/", "C:\\Users\\", "c:\\users\\"];
    const PLACEHOLDER_USERS: &[&str] = &[
        "user",
        "username",
        "yourname",
        "your-user",
        "your_user",
        "alice",
        "bob",
        "dev",
        "developer",
        "runner",
        "ubuntu",
        "root",
        "example",
        "me",
    ];

    for prefix in PREFIXES {
        let mut offset = 0usize;
        while let Some(pos) = line[offset..].find(prefix) {
            let start = offset + pos;
            let rest = &line[start + prefix.len()..];
            let sep = if prefix.contains('\\') { '\\' } else { '/' };
            let user_seg: String = rest
                .chars()
                .take_while(|&c| {
                    c != sep
                        && !c.is_whitespace()
                        && !matches!(c, '"' | '\'' | '`' | ')' | ']' | '>' | ',')
                })
                .collect();
            offset = start + prefix.len();

            let lower_user = user_seg.to_ascii_lowercase();
            let valid_user = user_seg.len() >= 2
                && !user_seg.starts_with('<')
                && !user_seg.starts_with('$')
                && !user_seg.starts_with('{')
                && !user_seg.contains('*')
                && !PLACEHOLDER_USERS.contains(&lower_user.as_str());

            if valid_user {
                return Some(format!("{prefix}{user_seg}{sep}"));
            }
        }
    }
    None
}

fn detect_personal_email(line: &str) -> Option<String> {
    const SAFE_DOMAINS: &[&str] = &[
        "example.com",
        "example.org",
        "example.net",
        "test.com",
        "localhost",
        "users.noreply.github.com",
        "noreply.github.com",
    ];

    for raw_tok in line.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '<' | '>' | '"' | '\'' | '`' | '(' | ')' | '[' | ']' | ',' | ';'
            )
    }) {
        let tok = raw_tok.trim_matches(|c: char| matches!(c, '.' | ':' | '!'));
        let Some((local, domain)) = tok.split_once('@') else {
            continue;
        };
        if local.len() < 2 || domain.len() < 4 || domain.contains('@') {
            continue;
        }
        if !local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
        {
            continue;
        }
        if !domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        {
            continue;
        }
        let Some((host, tld)) = domain.rsplit_once('.') else {
            continue;
        };
        if host.is_empty()
            || tld.len() < 2
            || tld.len() > 12
            || !tld.chars().all(|c| c.is_ascii_alphabetic())
        {
            continue;
        }
        let domain_lower = domain.to_ascii_lowercase();
        if SAFE_DOMAINS
            .iter()
            .any(|safe| domain_lower == *safe || domain_lower.ends_with(&format!(".{safe}")))
        {
            continue;
        }
        // Skip npm scoped packages (`@scope/pkg`) — already excluded by domain char check (`/`),
        // and skip Rust/TS generic annotations or placeholder locals like `user@` / `you@`.
        let local_lower = local.to_ascii_lowercase();
        if matches!(
            local_lower.as_str(),
            "user" | "you" | "your" | "name" | "email" | "noreply" | "no-reply" | "placeholder"
        ) {
            continue;
        }
        return Some(tok.to_string());
    }
    None
}

fn detect_private_ipv4(line: &str) -> Option<String> {
    for raw_tok in line.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
        let tok = raw_tok.trim_matches('.');
        if tok.is_empty() {
            continue;
        }
        let parts: Vec<&str> = tok.split('.').collect();
        if parts.len() != 4 {
            continue;
        }
        let octets: Option<Vec<u8>> = parts.iter().map(|p| p.parse::<u8>().ok()).collect();
        let Some(o) = octets else {
            continue;
        };
        let is_rfc1918 = o[0] == 10
            || (o[0] == 172 && (16..=31).contains(&o[1]))
            || (o[0] == 192 && o[1] == 168);
        // Ignore common gateway/doc examples like 10.0.0.1 or 192.168.1.1? Keep conservative:
        // exclude only `.0.0` network masks & `.0.1` doc examples, flag concrete internal host IPs.
        let is_doc_example =
            (o == [10, 0, 0, 1]) || (o == [192, 168, 0, 1]) || (o == [192, 168, 1, 1]);
        if is_rfc1918 && !is_doc_example {
            return Some(tok.to_string());
        }
    }
    None
}

fn detect_ssn_shape(line: &str) -> bool {
    let bytes = line.as_bytes();
    if bytes.len() < 11 {
        return false;
    }
    for i in 0..=bytes.len() - 11 {
        let slice = &bytes[i..i + 11];
        if slice[3] != b'-' || slice[6] != b'-' {
            continue;
        }
        let digits_ok = slice[0..3].iter().all(u8::is_ascii_digit)
            && slice[4..6].iter().all(u8::is_ascii_digit)
            && slice[7..11].iter().all(u8::is_ascii_digit);
        if !digits_ok {
            continue;
        }
        let left_boundary =
            i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-');
        let right_boundary = i + 11 == bytes.len()
            || !(bytes[i + 11].is_ascii_alphanumeric() || bytes[i + 11] == b'-');
        if !left_boundary || !right_boundary {
            continue;
        }
        let candidate = &line[i..i + 11];
        if candidate == "123-45-6789"
            || candidate.starts_with("000-")
            || candidate.starts_with("666-")
            || candidate.starts_with('9')
            || &candidate[4..6] == "00"
            || &candidate[7..11] == "0000"
        {
            continue;
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pii_scanner_detects_local_paths_emails_private_ips_and_ignores_placeholders() {
        let clean = "Run `cargo test` at `/home/user/project`, contact `user@example.com`, gateway `192.168.1.1`.";
        assert!(scan_text_pii_and_paths("SKILL.md", clean).is_empty());

        let leaky = "\
See `/home/alice_dev/secret-repo/config.toml`
Owner: engineering.lead@acmecorp.io
Staging DB: 10.42.8.19:5432
";
        let hits = scan_text_pii_and_paths("SKILL.md", leaky);
        assert!(hits.iter().any(|h| h.kind == HygieneKind::LocalHomePath));
        assert!(hits.iter().any(|h| h.kind == HygieneKind::PersonalEmail));
        assert!(hits.iter().any(|h| h.kind == HygieneKind::PrivateIpAddress));
    }

    #[test]
    fn test_sanitize_local_paths_rewrites_workspace_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        let raw = format!("Edit `{}/src/main.rs` cleanly.", ws.display());
        let cleaned = sanitize_local_paths(&raw, ws);
        assert!(cleaned.contains("./src/main.rs"), "got: {cleaned}");
        assert!(!cleaned.contains(&ws.display().to_string()));
    }

    #[test]
    fn test_tree_sitter_bundled_script_linter_catches_syntax_and_shell_hygiene() {
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join("scripts");
        fs::create_dir_all(&scripts).unwrap();

        // Broken Python syntax
        fs::write(scripts.join("broken.py"), "def foo(:\n    return 1\n").unwrap();
        // Valid Python script
        fs::write(scripts.join("valid.py"), "def ok(x):\n    return x + 1\n").unwrap();
        // Shell script missing shebang & strict mode
        fs::write(scripts.join("helper.sh"), "echo hello\n").unwrap();

        let findings = lint_bundled_scripts(dir.path());
        assert!(findings
            .iter()
            .any(|f| f.file == "scripts/broken.py" && f.kind == HygieneKind::ScriptSyntaxError));
        assert!(!findings
            .iter()
            .any(|f| f.file == "scripts/valid.py" && f.kind == HygieneKind::ScriptSyntaxError));
        assert!(findings
            .iter()
            .any(|f| f.file == "scripts/helper.sh" && f.kind == HygieneKind::ShellShebangMissing));
        assert!(findings.iter().any(
            |f| f.file == "scripts/helper.sh" && f.kind == HygieneKind::ShellStrictModeMissing
        ));
    }
}
