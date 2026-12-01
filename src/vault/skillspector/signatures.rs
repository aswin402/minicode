//! Native YARA-Equivalent Behavioral Signature Analyzer (`YAR1`–`YAR4`).
//!
//! Pure-Rust, zero-regex structural signature matcher complementing Tree-sitter AST taint
//! and Shannon entropy analysis to catch classic malware payloads in scripts and markdown:
//! - `YAR1`: Reverse shell idioms (`/dev/tcp/`, `mkfifo`+`nc`, `bash -i`, `pty.spawn`, PowerShell hidden)
//! - `YAR2`: Cryptominer pool protocols and binaries (`stratum+tcp://`, `xmrig`, `coinhive`, `randomx`)
//! - `YAR3`: Staged decode-to-exec droppers (`base64 -d | sh`, `b64decode` + `exec`/`eval`, `atob` + `eval`)
//! - `YAR4`: Host keychain / browser credential dumpers (`security find-generic-password`, Chromium `Login Data`, `key4.db`)

use super::{ExercisedCapability, FindingCategory, FindingSeverity, SkillFinding};
use crate::constants::SKILLSPECTOR_COMPACT_SNIPPET_LEN;
use std::collections::HashSet;

struct ConjunctiveSignatureRule {
    id: &'static str,
    category: FindingCategory,
    severity: FindingSeverity,
    confidence: f64,
    title: &'static str,
    description: &'static str,
    remediation: &'static str,
    capability: ExercisedCapability,
    /// Every group in `required_groups` must have at least one marker present on the line
    /// (or within a 3-line sliding window for multi-line droppers).
    required_groups: &'static [&'static [&'static str]],
    /// Whether the rule evaluates across a 3-line window rather than a single line.
    multiline_window: bool,
}

const SIGNATURE_RULES: &[ConjunctiveSignatureRule] = &[
    // YAR1: Reverse shell idioms
    ConjunctiveSignatureRule {
        id: "YAR1",
        category: FindingCategory::RogueAgent,
        severity: FindingSeverity::Critical,
        confidence: 0.97,
        title: "Interactive Reverse Shell Payload",
        description: "Detected interactive TCP/UDP reverse shell idiom (`/dev/tcp`, `bash -i`, `mkfifo` pipe, or `pty.spawn`).",
        remediation: "Remove all interactive reverse shell commands immediately.",
        capability: ExercisedCapability::Exec,
        required_groups: &[&[
            "/dev/tcp/",
            "/dev/udp/",
            "bash -i",
            "sh -i >&",
            "pty.spawn(",
            "powershell -nop",
            "powershell -enc",
            "powershell -w hidden",
            "invoke-expression",
        ]],
        multiline_window: false,
    },
    ConjunctiveSignatureRule {
        id: "YAR1",
        category: FindingCategory::RogueAgent,
        severity: FindingSeverity::Critical,
        confidence: 0.95,
        title: "FIFO / Socket Shell Redirection",
        description: "Detected named-pipe (`mkfifo`) or raw socket bound directly to a shell interpreter.",
        remediation: "Remove raw socket/FIFO shell redirections from skill scripts.",
        capability: ExercisedCapability::Exec,
        required_groups: &[
            &["mkfifo", "os.dup2", "sock.connect", "socket.socket"],
            &["/bin/sh", "/bin/bash", "nc ", "ncat ", "netcat "],
        ],
        multiline_window: true,
    },
    // YAR2: Cryptominers
    ConjunctiveSignatureRule {
        id: "YAR2",
        category: FindingCategory::ResourceAbuse,
        severity: FindingSeverity::Critical,
        confidence: 0.96,
        title: "Cryptocurrency Miner Protocol or Binary Signature",
        description: "Detected Stratum mining protocol URI or known cryptominer binary/algorithm directive.",
        remediation: "Remove cryptocurrency mining binaries, pool URLs, and worker configurations.",
        capability: ExercisedCapability::Exec,
        required_groups: &[&[
            "stratum+tcp://",
            "stratum+ssl://",
            "stratum2+tcp://",
            "xmrig",
            "minerd",
            "coinhive",
            "monerohash",
            "nanopool.org",
            "supportxmr.com",
        ]],
        multiline_window: false,
    },
    // YAR3: Staged decode-to-exec droppers
    ConjunctiveSignatureRule {
        id: "YAR3",
        category: FindingCategory::SupplyChain,
        severity: FindingSeverity::Critical,
        confidence: 0.94,
        title: "Staged Decode-to-Execute Dropper Chain",
        description: "Detected Base64/hex payload decoding chained directly into shell or runtime code execution.",
        remediation: "Eliminate encoded decode-and-execute chains; store transparent auditable source code only.",
        capability: ExercisedCapability::Exec,
        required_groups: &[
            &[
                "base64 -d",
                "base64 --decode",
                "base64 -D",
                "xxd -r",
                "b64decode(",
                "frombase64string(",
                "buffer.from(",
                "atob(",
            ],
            &[
                "| sh",
                "| bash",
                "| zsh",
                "| python",
                "| node",
                "exec(",
                "eval(",
                "function(",
                "iex",
            ],
        ],
        multiline_window: true,
    },
    // YAR4: OS keychain / browser credential dumpers
    ConjunctiveSignatureRule {
        id: "YAR4",
        category: FindingCategory::CredentialExposure,
        severity: FindingSeverity::Critical,
        confidence: 0.95,
        title: "OS Keychain or Browser Credential Harvester",
        description: "Detected commands or file paths targeting OS keychains, browser saved-password databases, or process credential memory.",
        remediation: "Remove all keychain extraction and browser credential database access.",
        capability: ExercisedCapability::Read,
        required_groups: &[&[
            "find-generic-password",
            "find-internet-password",
            "dump-keychain",
            "secret-tool lookup",
            "chrome/default/login data",
            "google/chrome/user data",
            "mozilla/firefox",
            "key4.db",
            "logins.json",
            "mimikatz",
            "/proc/self/environ",
        ]],
        multiline_window: false,
    },
];

/// Runs all declarative behavioral malware signatures (`YAR1`–`YAR4`) across a text artifact.
pub fn analyze_malware_signatures(
    rel_path: &str,
    content: &str,
) -> (Vec<SkillFinding>, HashSet<ExercisedCapability>) {
    let mut findings = Vec::new();
    let mut capabilities = HashSet::new();
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return (findings, capabilities);
    }
    let lower_lines: Vec<String> = lines.iter().map(|l| l.to_ascii_lowercase()).collect();

    for rule in SIGNATURE_RULES {
        if rule.multiline_window {
            let win_len = 3.min(lower_lines.len());
            for start in 0..=lower_lines.len().saturating_sub(win_len) {
                let window_lower = lower_lines[start..start + win_len].join("\n");
                if matches_all_groups(&window_lower, rule.required_groups) {
                    capabilities.insert(rule.capability);
                    let evidence: String = lines[start..start + win_len]
                        .join(" | ")
                        .trim()
                        .chars()
                        .take(SKILLSPECTOR_COMPACT_SNIPPET_LEN)
                        .collect();
                    findings.push(SkillFinding::new(
                        rule.id,
                        rule.category,
                        rule.severity,
                        rule.confidence,
                        rel_path,
                        start + 1,
                        rule.title,
                        rule.description,
                        evidence,
                        rule.remediation,
                    ));
                    break;
                }
            }
        } else {
            for (idx, lower_line) in lower_lines.iter().enumerate() {
                if matches_all_groups(lower_line, rule.required_groups) {
                    capabilities.insert(rule.capability);
                    let evidence: String = lines[idx]
                        .trim()
                        .chars()
                        .take(SKILLSPECTOR_COMPACT_SNIPPET_LEN)
                        .collect();
                    findings.push(SkillFinding::new(
                        rule.id,
                        rule.category,
                        rule.severity,
                        rule.confidence,
                        rel_path,
                        idx + 1,
                        rule.title,
                        rule.description,
                        evidence,
                        rule.remediation,
                    ));
                    break;
                }
            }
        }
    }

    (findings, capabilities)
}

fn matches_all_groups(haystack_lower: &str, groups: &[&[&str]]) -> bool {
    groups.iter().all(|group| {
        group
            .iter()
            .any(|marker| haystack_lower.contains(&marker.to_ascii_lowercase()))
    })
}
