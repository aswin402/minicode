//! Native Release Exposure & Counter-REA Hardening Auditor (`qybaihe/bla` core superpower).
//!
//! Zero regex, zero external Node scripts, zero panics:
//! Audits workspace build configs, JS/TS/Vite/Next bundles, Electron Fuses/IPC surfaces,
//! Rust release profiles, and shipped binary/WASM/SQLite artifacts for reverse-engineering
//! exposure (leaked SourceMaps, unstripped debug symbols, plaintext secrets/internal endpoints,
//! insecure Electron `nodeIntegration`/`contextIsolation`, and exposed low-entropy strings).

use crate::agent::minipower::evidence::{
    extract_notable_strings_and_endpoints, shannon_entropy_bits, ArtifactFormat,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Risk severity for a release-hardening exposure finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardeningSeverity {
    High,
    Medium,
    Low,
}

impl HardeningSeverity {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::High => "HIGH",
            Self::Medium => "MEDIUM",
            Self::Low => "LOW",
        }
    }

    #[must_use]
    pub const fn deduction(self) -> u8 {
        match self {
            Self::High => 18,
            Self::Medium => 8,
            Self::Low => 3,
        }
    }
}

/// A single counter-REA exposure finding.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardeningFinding {
    pub severity: HardeningSeverity,
    pub rule_id: String,
    pub path: String,
    pub message: String,
    pub fix_hint: String,
}

fn default_score_kind() -> String {
    "static_structural_estimate".to_string()
}

/// Complete deterministic Counter-REA release hardening report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardeningAuditReport {
    pub hardened: bool,
    pub score: u8,
    #[serde(default = "default_score_kind")]
    pub score_kind: String,
    pub artifacts_scanned: usize,
    pub sourcemap_files: usize,
    pub findings: Vec<HardeningFinding>,
}

const SECRET_PREFIXES: &[&str] = &[
    "sk_live_",
    "sk-proj-",
    "sk-ant-",
    "ghp_",
    "gho_",
    "akia",
    "xoxb-",
    "-----begin private key-----",
    "-----begin rsa private key-----",
];

const SINGLE_POINT_AUTH_GATE_CUES: &[&str] = &[
    "islicensed === true",
    "islicensed===true",
    "checklicense() === true",
    "checklicense()===true",
    "return true; // license",
    "keysha256 ===",
    "validlicense === true",
    "validlicense===true",
];

fn is_shipped_hygiene_leak(lower_rel: &str) -> bool {
    let in_build_output = lower_rel.starts_with("dist/")
        || lower_rel.starts_with("build/")
        || lower_rel.starts_with("out/")
        || lower_rel.contains("/dist/");
    if !in_build_output {
        return false;
    }
    let file_name = lower_rel.rsplit('/').next().unwrap_or(lower_rel);
    matches!(
        file_name,
        ".env"
            | ".env.local"
            | ".env.production"
            | ".env.staging"
            | "id_rsa"
            | "id_ed25519"
            | "solution.md"
    ) || file_name.ends_with(".pem")
        || file_name.ends_with(".key")
        || file_name.ends_with(".p12")
        || file_name.ends_with(".pfx")
        || file_name.ends_with(".bak")
}

/// Runs the native Counter-REA & release exposure audit across configs and build outputs.
#[must_use]
pub fn audit_release_hardening(workspace_root: &Path) -> HardeningAuditReport {
    let mut findings = Vec::new();
    let mut artifacts_scanned = 0usize;
    let mut sourcemap_files = 0usize;

    // 1. Rust Cargo.toml release profile stripping check
    let cargo_toml = workspace_root.join("Cargo.toml");
    if let Ok(raw) = fs::read_to_string(&cargo_toml) {
        artifacts_scanned += 1;
        let lower = raw.to_ascii_lowercase();
        if lower.contains("[package]") && !lower.contains("strip =") && !lower.contains("strip=") {
            findings.push(HardeningFinding {
                severity: HardeningSeverity::Medium,
                rule_id: "rust-unstripped-release".to_string(),
                path: "Cargo.toml".to_string(),
                message: "`[profile.release]` does not set `strip = true` (retains full symbol tables for binary RE).".to_string(),
                fix_hint: "Add `[profile.release]\\nstrip = true\\nlto = \"thin\"\\ncodegen-units = 1` for smaller, hardened release binaries.".to_string(),
            });
        }
    }

    // 2. Frontend bundler & Electron config checks
    for cfg_name in [
        "vite.config.ts",
        "vite.config.js",
        "vite.config.mjs",
        "next.config.ts",
        "next.config.mjs",
        "next.config.js",
    ] {
        let p = workspace_root.join(cfg_name);
        if let Ok(raw) = fs::read_to_string(&p) {
            artifacts_scanned += 1;
            let lower = raw.to_ascii_lowercase();
            if lower.contains("sourcemap: true")
                || lower.contains("sourcemap:true")
                || lower.contains("productionbrowsersourcemaps: true")
            {
                findings.push(HardeningFinding {
                    severity: HardeningSeverity::High,
                    rule_id: "bundler-public-sourcemap".to_string(),
                    path: cfg_name.to_string(),
                    message: "Production bundler config enables public browser SourceMaps (exposes original source tree).".to_string(),
                    fix_hint: "Set `sourcemap: 'hidden'` (upload privately to error tracker) or `false` for production bundles.".to_string(),
                });
            }
        }
    }

    // 3. Walk workspace (incl. dist/build/out & dotfiles like leaked dist/.env) for shipped maps, Electron fuse flaws, plaintext secrets, and WASM/ASAR exposure
    let walker = ignore::WalkBuilder::new(workspace_root)
        .hidden(false)
        .git_ignore(false)
        .max_depth(Some(6))
        .build();

    let mut inspected_bundles = 0usize;
    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let full = entry.path();
        let rel = full
            .strip_prefix(workspace_root)
            .unwrap_or(full)
            .to_string_lossy()
            .replace('\\', "/");
        if rel.starts_with(".git/")
            || rel.contains("node_modules/")
            || rel.starts_with("target/")
            || rel.starts_with(".minicode/")
        {
            continue;
        }
        let lower_rel = rel.to_ascii_lowercase();

        // Shipped SourceMaps in build outputs
        if (lower_rel.ends_with(".js.map") || lower_rel.ends_with(".css.map"))
            && (lower_rel.starts_with("dist/")
                || lower_rel.starts_with("build/")
                || lower_rel.starts_with("out/")
                || lower_rel.contains("/dist/"))
        {
            sourcemap_files += 1;
            artifacts_scanned += 1;
            if sourcemap_files == 1 {
                findings.push(HardeningFinding {
                    severity: HardeningSeverity::High,
                    rule_id: "shipped-sourcemap-artifact".to_string(),
                    path: rel.clone(),
                    message: "Shipped `.map` SourceMap artifact found inside build output directory.".to_string(),
                    fix_hint: "Strip `*.map` files from public deploy artifacts and remove `//# sourceMappingURL=` trailers.".to_string(),
                });
            }
            continue;
        }

        // Shipped hygiene leak (.env, private keys, backups, solution notes inside build output)
        if is_shipped_hygiene_leak(&lower_rel) {
            artifacts_scanned += 1;
            findings.push(HardeningFinding {
                severity: HardeningSeverity::High,
                rule_id: "shipped-hygiene-leak".to_string(),
                path: rel.clone(),
                message: "Sensitive environment, private key, backup, or internal solution artifact leaked inside build output directory.".to_string(),
                fix_hint: "Purge `.env*`, `*.pem`/`*.key`/`*.p12`, `*.bak`, and internal notes from `dist/`/`build/`/`out/` before packaging.".to_string(),
            });
            continue;
        }

        // WASM / ASAR / SQLite binary artifact exposure scan
        if lower_rel.ends_with(".wasm")
            || lower_rel.ends_with(".asar")
            || lower_rel.ends_with(".sqlite")
            || lower_rel.ends_with(".db")
        {
            if let Ok(bytes) = fs::read(full) {
                artifacts_scanned += 1;
                let sample = &bytes[..bytes.len().min(256 * 1024)];
                let fmt = ArtifactFormat::detect(sample, &rel);
                let entropy = shannon_entropy_bits(sample);
                let (_strings, endpoints) = extract_notable_strings_and_endpoints(sample, 6);
                if !endpoints.is_empty() {
                    findings.push(HardeningFinding {
                        severity: HardeningSeverity::Medium,
                        rule_id: "artifact-plaintext-endpoints".to_string(),
                        path: rel.clone(),
                        message: format!(
                            "{} embeds {} plaintext URL/endpoint literal(s) (entropy {:.2} bits/byte), e.g. `{}`.",
                            fmt.label(),
                            endpoints.len(),
                            entropy,
                            endpoints[0]
                        ),
                        fix_hint: "Keep internal endpoints server-side or externalize runtime config instead of embedding literals in client binaries.".to_string(),
                    });
                }
            }
            continue;
        }

        // JS/TS source & built bundles: Electron security flags + hardcoded secret literals
        let is_script = lower_rel.ends_with(".js")
            || lower_rel.ends_with(".mjs")
            || lower_rel.ends_with(".cjs")
            || lower_rel.ends_with(".ts")
            || lower_rel.ends_with(".tsx");
        if is_script && inspected_bundles < 200 {
            let Ok(raw) = fs::read_to_string(full) else {
                continue;
            };
            inspected_bundles += 1;
            artifacts_scanned += 1;
            let lower = raw.to_ascii_lowercase();

            if lower.contains("nodeintegration: true")
                || lower.contains("nodeintegration:true")
                || lower.contains("contextisolation: false")
                || lower.contains("contextisolation:false")
                || lower.contains("websecurity: false")
            {
                findings.push(HardeningFinding {
                    severity: HardeningSeverity::High,
                    rule_id: "electron-insecure-renderer".to_string(),
                    path: rel.clone(),
                    message: "Electron BrowserWindow weakens renderer isolation (`nodeIntegration: true`, `contextIsolation: false`, or `webSecurity: false`).".to_string(),
                    fix_hint: "Enforce `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`, and lock Electron Fuses (`RunAsNode=0`, `EnableNodeOptionsEnvironmentVariable=0`).".to_string(),
                });
            }

            if (lower_rel.starts_with("dist/") || lower_rel.starts_with("build/"))
                && lower.contains("sourcemappingurl=")
            {
                findings.push(HardeningFinding {
                    severity: HardeningSeverity::Medium,
                    rule_id: "bundle-sourcemappingurl-trailer".to_string(),
                    path: rel.clone(),
                    message: "Built JS bundle retains `//# sourceMappingURL=` reference."
                        .to_string(),
                    fix_hint:
                        "Strip SourceMap trailer comments before distributing production bundles."
                            .to_string(),
                });
            }

            if let Some(&cue) = SINGLE_POINT_AUTH_GATE_CUES
                .iter()
                .find(|c| lower.contains(**c))
            {
                findings.push(HardeningFinding {
                    severity: HardeningSeverity::Medium,
                    rule_id: "single-point-auth-gate".to_string(),
                    path: rel.clone(),
                    message: format!(
                        "Client-side single-point license/entitlement boolean gate (`{cue}`) is trivially patchable by binary/JS inspection."
                    ),
                    fix_hint: "Move authorization/entitlement verification to signed server-side tokens or server-enforced APIs instead of client boolean gates.".to_string(),
                });
            }

            if let Some(&prefix) = SECRET_PREFIXES.iter().find(|p| lower.contains(**p)) {
                findings.push(HardeningFinding {
                    severity: HardeningSeverity::High,
                    rule_id: "plaintext-secret-literal".to_string(),
                    path: rel,
                    message: format!(
                        "High-confidence plaintext credential prefix (`{prefix}...`) found in source/bundle."
                    ),
                    fix_hint: "Rotate the credential immediately, load secrets server-side via environment/vault, and never ship private keys in client artifacts.".to_string(),
                });
            }
        }
    }

    findings.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut score: u8 = 100;
    for f in &findings {
        score = score.saturating_sub(f.severity.deduction());
    }
    let high_count = findings
        .iter()
        .filter(|f| f.severity == HardeningSeverity::High)
        .count();
    HardeningAuditReport {
        hardened: high_count == 0 && score >= 80,
        score,
        score_kind: default_score_kind(),
        artifacts_scanned,
        sourcemap_files,
        findings,
    }
}

/// Formats `HardeningAuditReport` as actionable markdown.
#[must_use]
pub fn format_hardening_audit_markdown(report: &HardeningAuditReport) -> String {
    let verdict = if report.hardened {
        "HARDENED"
    } else {
        "EXPOSED"
    };
    let mut out = format!(
        "### 🛡️ Release Exposure & Counter-REA Hardening Audit (`qybaihe/bla`): **{verdict}** (Score: {}/100 — `{}`)\n\
         - **Artifacts/Configs Scanned:** {} | **Shipped SourceMaps:** {} | **Findings:** {}\n\
         - *Note: Static structural estimate only — pair with adversarial verification before claiming full resistance.*\n",
        report.score,
        report.score_kind,
        report.artifacts_scanned,
        report.sourcemap_files,
        report.findings.len()
    );
    if report.findings.is_empty() {
        out.push_str(
            "\n✔ No high-risk reverse-engineering exposures or leaked secrets detected.\n",
        );
        return out;
    }
    for f in report.findings.iter().take(20) {
        out.push_str(&format!(
            "- **[{} | `{}`]** `{}` — {}\n  - *Harden:* {}\n",
            f.severity.badge(),
            f.rule_id,
            f.path,
            f.message,
            f.fix_hint
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hardening_audit_detects_sourcemap_electron_and_unstripped_release() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("dist")).expect("mkdir dist");
        fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .expect("cargo toml");
        fs::write(
            dir.path().join("vite.config.ts"),
            "export default { build: { sourcemap: true } };\n",
        )
        .expect("vite config");
        fs::write(dir.path().join("dist/app.js.map"), "{}").expect("map");
        fs::write(
            dir.path().join("main.js"),
            "new BrowserWindow({ webPreferences: { nodeIntegration: true, contextIsolation: false } });\n",
        )
        .expect("electron main");

        let report = audit_release_hardening(dir.path());
        assert!(!report.hardened);
        assert_eq!(report.sourcemap_files, 1);
        let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
        assert!(ids.contains(&"rust-unstripped-release"));
        assert!(ids.contains(&"bundler-public-sourcemap"));
        assert!(ids.contains(&"shipped-sourcemap-artifact"));
        assert!(ids.contains(&"electron-insecure-renderer"));
        assert_eq!(report.score_kind, "static_structural_estimate");
    }

    #[test]
    fn test_hardening_audit_detects_hygiene_leak_and_single_point_auth_gate() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("dist")).expect("mkdir dist");
        fs::write(
            dir.path().join("dist/.env.production"),
            "DB_URL=postgres://x\n",
        )
        .expect("write leaked env");
        fs::write(
            dir.path().join("dist/license.js"),
            "export function unlock(user) { if (user.isLicensed === true) return true; }\n",
        )
        .expect("write license js");

        let report = audit_release_hardening(dir.path());
        assert!(!report.hardened);
        let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
        assert!(
            ids.contains(&"shipped-hygiene-leak"),
            "Expected shipped-hygiene-leak in {:?}",
            ids
        );
        assert!(
            ids.contains(&"single-point-auth-gate"),
            "Expected single-point-auth-gate in {:?}",
            ids
        );
        let md = format_hardening_audit_markdown(&report);
        assert!(md.contains("static_structural_estimate"));
    }
}
