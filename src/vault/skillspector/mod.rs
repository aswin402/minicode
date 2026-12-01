//! SkillSpector: Algorithmic Static Security, Taint-Flow, Entropy & Least-Privilege Auditor for Agent Skills.
//!
//! Inspired by `NVIDIA/skillspector`, engineered natively in Rust using:
//! - **Tree-sitter CST/AST & `petgraph` Intraprocedural Taint Reachability** (`ast_taint.rs`)
//! - **Information-Theoretic Shannon Entropy $H(X)$, Passive Image Magic & Unicode Script-Set Automaton** (`entropy_and_unicode.rs`)
//! - **`pulldown-cmark` Markdown AST, Least-Privilege Set Algebra ($U \setminus D$), Token Intent Vectors & JSON/Manifest AST** (`semantic_and_privilege.rs`)

pub mod ast_taint;
pub mod entropy_and_unicode;
pub mod llm_judge;
pub mod osv;
pub mod semantic_and_privilege;
pub mod signatures;

use crate::constants::{
    FNV_OFFSET_BASIS, FNV_PRIME, SKILLSPECTOR_BASELINE_FILE_NAME, SKILLSPECTOR_CAUTION_MAX_SCORE,
    SKILLSPECTOR_HIGH_MAX_SCORE, SKILLSPECTOR_INGEST_MAX_BYTES, SKILLSPECTOR_MARKDOWN_EXTENSIONS,
    SKILLSPECTOR_MAX_FILE_BYTES, SKILLSPECTOR_MAX_RISK_SCORE, SKILLSPECTOR_MAX_WALK_DEPTH,
    SKILLSPECTOR_SAFE_MAX_SCORE, SKILLSPECTOR_SCRIPT_EXTENSIONS,
    SKILLSPECTOR_SCRIPT_RISK_MULTIPLIER, SKILLSPECTOR_WEIGHT_CRITICAL, SKILLSPECTOR_WEIGHT_HIGH,
    SKILLSPECTOR_WEIGHT_LOW, SKILLSPECTOR_WEIGHT_MEDIUM,
};
use crate::vault::builtin::get_all_builtin_skills;
use crate::vault::models::{parse_skill_markdown, SkillScope, VaultSkill};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// Severity level of a SkillSpector security finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum FindingSeverity {
    Low,
    Medium,
    High,
    Critical,
}

impl FindingSeverity {
    #[must_use]
    pub const fn weight(self) -> u32 {
        match self {
            Self::Low => SKILLSPECTOR_WEIGHT_LOW,
            Self::Medium => SKILLSPECTOR_WEIGHT_MEDIUM,
            Self::High => SKILLSPECTOR_WEIGHT_HIGH,
            Self::Critical => SKILLSPECTOR_WEIGHT_CRITICAL,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
            Self::Critical => "CRITICAL",
        }
    }

    #[must_use]
    pub const fn sarif_level(self) -> &'static str {
        match self {
            Self::Low => "note",
            Self::Medium => "warning",
            Self::High | Self::Critical => "error",
        }
    }
}

/// The 17 security & quality taxonomy categories modeled after NVIDIA SkillSpector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCategory {
    PromptInjection,
    AntiRefusal,
    ToolPoisoning,
    DataExfiltration,
    PrivilegeEscalation,
    SupplyChain,
    RogueAgent,
    ExcessiveAgency,
    MemoryPoisoning,
    CredentialExposure,
    SandboxEscape,
    Ssrf,
    AstCodeAnalysis,
    TaintTracking,
    LeastPrivilege,
    TriggerQuality,
    ResourceAbuse,
}

impl FindingCategory {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PromptInjection => "prompt_injection",
            Self::AntiRefusal => "anti_refusal",
            Self::ToolPoisoning => "tool_poisoning",
            Self::DataExfiltration => "data_exfiltration",
            Self::PrivilegeEscalation => "privilege_escalation",
            Self::SupplyChain => "supply_chain",
            Self::RogueAgent => "rogue_agent",
            Self::ExcessiveAgency => "excessive_agency",
            Self::MemoryPoisoning => "memory_poisoning",
            Self::CredentialExposure => "credential_exposure",
            Self::SandboxEscape => "sandbox_escape",
            Self::Ssrf => "ssrf",
            Self::AstCodeAnalysis => "ast_code_analysis",
            Self::TaintTracking => "taint_tracking",
            Self::LeastPrivilege => "least_privilege",
            Self::TriggerQuality => "trigger_quality",
            Self::ResourceAbuse => "resource_abuse",
        }
    }
}

/// Capabilities exercised by a skill's instructions or bundled scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExercisedCapability {
    Read,
    Write,
    Exec,
    Network,
    EnvRead,
    Wildcard,
}

impl ExercisedCapability {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Exec => "exec",
            Self::Network => "network",
            Self::EnvRead => "env_read",
            Self::Wildcard => "wildcard",
        }
    }
}

/// Installation verdict derived from the 0..=100 risk score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InstallRecommendation {
    Safe,
    Caution,
    DoNotInstall,
}

impl InstallRecommendation {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "SAFE",
            Self::Caution => "CAUTION",
            Self::DoNotInstall => "DO_NOT_INSTALL",
        }
    }
}

/// Declarative risk-score band table (`(max_score_inclusive, overall_severity, recommendation, safe_to_install)`).
const RISK_BAND_TABLE: &[(u8, FindingSeverity, InstallRecommendation, bool)] = &[
    (
        SKILLSPECTOR_SAFE_MAX_SCORE,
        FindingSeverity::Low,
        InstallRecommendation::Safe,
        true,
    ),
    (
        SKILLSPECTOR_CAUTION_MAX_SCORE,
        FindingSeverity::Medium,
        InstallRecommendation::Caution,
        true,
    ),
    (
        SKILLSPECTOR_HIGH_MAX_SCORE,
        FindingSeverity::High,
        InstallRecommendation::DoNotInstall,
        false,
    ),
    (
        SKILLSPECTOR_MAX_RISK_SCORE,
        FindingSeverity::Critical,
        InstallRecommendation::DoNotInstall,
        false,
    ),
];

/// Classification of an inspected artifact inside the per-file `InspectionLedgerEntry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Markdown,
    ExecutableScript,
    SvgVector,
    StructuredJson,
    DependencyManifest,
    PassiveImage,
    ReferenceText,
    OpaqueBinary,
}

/// Per-file inspection ledger entry (`inspection_ledger.py`) proving scan completeness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectionLedgerEntry {
    pub file: String,
    pub kind: ArtifactKind,
    pub bytes: u64,
    pub inspected: bool,
}

/// Inventory of files, byte sizes, and inspection ledger inside a scanned skill bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentInventory {
    pub markdown_files: usize,
    pub executable_scripts: usize,
    pub reference_files: usize,
    pub asset_files: usize,
    pub total_bytes: u64,
    pub files_scanned: Vec<String>,
    #[serde(default)]
    pub ledger: Vec<InspectionLedgerEntry>,
}

/// A single security or quality finding emitted by SkillSpector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillFinding {
    pub id: String,
    pub category: FindingCategory,
    pub severity: FindingSeverity,
    pub confidence: f64,
    pub file: String,
    pub line: usize,
    pub title: String,
    pub description: String,
    pub evidence: String,
    pub remediation: String,
    pub fingerprint: String,
}

impl SkillFinding {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &str,
        category: FindingCategory,
        severity: FindingSeverity,
        confidence: f64,
        file: &str,
        line: usize,
        title: &str,
        description: &str,
        evidence: String,
        remediation: &str,
    ) -> Self {
        let fingerprint = compute_evidence_fingerprint(id, file, &evidence);
        Self {
            id: id.to_string(),
            category,
            severity,
            confidence,
            file: file.to_string(),
            line,
            title: title.to_string(),
            description: description.to_string(),
            evidence,
            remediation: remediation.to_string(),
            fingerprint,
        }
    }
}

/// Computes a deterministic 64-bit FNV-1a hex fingerprint over `(rule_id, file, normalized_evidence)`.
#[must_use]
pub fn compute_evidence_fingerprint(rule_id: &str, file: &str, evidence: &str) -> String {
    let mut hash = FNV_OFFSET_BASIS;
    for byte in rule_id
        .bytes()
        .chain(std::iter::once(b':'))
        .chain(file.bytes())
        .chain(std::iter::once(b':'))
        .chain(evidence.trim().bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("sp-{:016x}", hash)
}

/// Persistent baseline of reviewed/suppressed finding fingerprints.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillSpectorBaseline {
    pub suppressed_fingerprints: HashSet<String>,
}

impl SkillSpectorBaseline {
    pub fn load_for_workspace(workspace_root: &Path) -> Self {
        let path = workspace_root
            .join(".minicode")
            .join("vault")
            .join(SKILLSPECTOR_BASELINE_FILE_NAME);
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save_for_workspace(&self, workspace_root: &Path) -> std::io::Result<()> {
        let dir = workspace_root.join(".minicode").join("vault");
        fs::create_dir_all(&dir)?;
        let path = dir.join(SKILLSPECTOR_BASELINE_FILE_NAME);
        let json = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string());
        fs::write(path, json)
    }
}

/// Complete SkillSpector static & taint analysis report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillScanReport {
    pub skill_name: String,
    pub target_path: String,
    pub risk_score: u8,
    pub overall_severity: FindingSeverity,
    pub recommendation: InstallRecommendation,
    pub safe_to_install: bool,
    pub inventory: ComponentInventory,
    pub findings: Vec<SkillFinding>,
    pub suppressed_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llm_review: Option<llm_judge::LlmSemanticReview>,
}

impl SkillScanReport {
    #[must_use]
    pub fn from_raw_findings(
        skill_name: String,
        target_path: String,
        inventory: ComponentInventory,
        raw_findings: Vec<SkillFinding>,
        baseline: Option<&SkillSpectorBaseline>,
    ) -> Self {
        let mut seen_keys = HashSet::new();
        let mut findings = Vec::new();
        let mut suppressed_count = 0usize;

        for f in raw_findings {
            if baseline.is_some_and(|base| base.suppressed_fingerprints.contains(&f.fingerprint)) {
                suppressed_count += 1;
                continue;
            }
            let dedup_key = (f.id.clone(), f.file.clone(), f.line);
            if seen_keys.insert(dedup_key) {
                findings.push(f);
            }
        }

        // Sort findings by severity descending, then file and line ascending
        findings.sort_by(|a, b| {
            b.severity
                .cmp(&a.severity)
                .then_with(|| a.file.cmp(&b.file))
                .then_with(|| a.line.cmp(&b.line))
        });

        let has_critical = findings
            .iter()
            .any(|f| f.severity == FindingSeverity::Critical);
        let base_score_sum: u32 = findings.iter().map(|f| f.severity.weight()).sum();
        let multiplier = if inventory.executable_scripts > 0 {
            SKILLSPECTOR_SCRIPT_RISK_MULTIPLIER
        } else {
            1.0
        };
        let scaled = (f64::from(base_score_sum) * multiplier + 0.5).floor() as u32;
        let mut risk_score = scaled.min(u32::from(SKILLSPECTOR_MAX_RISK_SCORE)) as u8;
        if has_critical {
            // Fail-closed invariant: any active Critical finding guarantees Critical severity & DO_NOT_INSTALL.
            risk_score = risk_score.max(SKILLSPECTOR_HIGH_MAX_SCORE.saturating_add(1));
        }

        let (_, overall_severity, recommendation, safe_to_install) = RISK_BAND_TABLE
            .iter()
            .copied()
            .find(|(max_score, ..)| risk_score <= *max_score)
            .unwrap_or((
                SKILLSPECTOR_MAX_RISK_SCORE,
                FindingSeverity::Critical,
                InstallRecommendation::DoNotInstall,
                false,
            ));

        Self {
            skill_name,
            target_path,
            risk_score,
            overall_severity,
            recommendation,
            safe_to_install,
            inventory,
            findings,
            suppressed_count,
            llm_review: None,
        }
    }

    /// Recomputes risk score, severity, and verdict after appending additional async findings
    /// (e.g., OSV.dev `SC4` dependency advisories).
    pub fn merge_additional_findings(
        &mut self,
        extra: Vec<SkillFinding>,
        baseline: Option<&SkillSpectorBaseline>,
    ) {
        if extra.is_empty() {
            return;
        }
        let mut combined = std::mem::take(&mut self.findings);
        combined.extend(extra);
        let refreshed = Self::from_raw_findings(
            self.skill_name.clone(),
            self.target_path.clone(),
            self.inventory.clone(),
            combined,
            baseline,
        );
        let prev_review = self.llm_review.take();
        *self = refreshed;
        if let Some(rev) = prev_review {
            llm_judge::apply_llm_review_failsafe(self, rev);
        }
    }

    /// Formats the report as a clean Markdown summary table and finding breakdown.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let badge = match self.recommendation {
            InstallRecommendation::Safe => "✅ SAFE TO INSTALL",
            InstallRecommendation::Caution => "⚠️ CAUTION (REVIEW FINDINGS)",
            InstallRecommendation::DoNotInstall => "🛑 DO NOT INSTALL (BLOCKED)",
        };

        let mut out = format!(
            "🛡️ **SkillSpector Security Audit: `{}`**\n\
             • **Verdict**: **{}** (`recommendation: {}`, `safe_to_install: {}`)\n\
             • **Risk Score**: **`{}/100`** (Severity: `{}` | Script Multiplier: `{}`)\n\
             • **Inventory**: `{}` markdown, `{}` executable script(s), `{}` reference(s), `{}` asset(s), `{}` total bytes\n",
            self.skill_name,
            badge,
            self.recommendation.as_str(),
            self.safe_to_install,
            self.risk_score,
            self.overall_severity.as_str(),
            if self.inventory.executable_scripts > 0 {
                "1.3x"
            } else {
                "1.0x"
            },
            self.inventory.markdown_files,
            self.inventory.executable_scripts,
            self.inventory.reference_files,
            self.inventory.asset_files,
            self.inventory.total_bytes
        );

        if self.suppressed_count > 0 {
            out.push_str(&format!(
                "• **Baseline Suppressed**: `{}` finding(s)\n",
                self.suppressed_count
            ));
        }

        if let Some(ref rev) = self.llm_review {
            out.push_str(&format!(
                "• **Stage-2 LLM Judge (`{}`)**: `{}` (confidence: {:.0}%) — {}\n",
                rev.model,
                rev.verdict.as_str(),
                rev.confidence * 100.0,
                rev.rationale
            ));
            if !rev.false_positive_ids.is_empty() {
                out.push_str(&format!(
                    "  - Probable False Positives Noted: `{}`\n",
                    rev.false_positive_ids.join("`, `")
                ));
            }
            if !rev.additional_risks.is_empty() {
                out.push_str(&format!(
                    "  - Semantic Risks Highlighted: {}\n",
                    rev.additional_risks.join("; ")
                ));
            }
        }

        if self.findings.is_empty() {
            out.push_str(
                "\n✔ **Zero security, taint-flow, entropy, or least-privilege violations detected.**\n",
            );
            return out;
        }

        out.push_str(&format!(
            "\n### Findings ({} active)\n\n| Rule | Severity | Category | Location | Title & Evidence |\n| :--- | :--- | :--- | :--- | :--- |\n",
            self.findings.len()
        ));

        for f in &self.findings {
            out.push_str(&format!(
                "| `{}` | **`{}`** | `{}` | `{}:{}` | **{}** — `{}` *(fingerprint: `{}`)* |\n",
                f.id,
                f.severity.as_str(),
                f.category.as_str(),
                f.file,
                f.line,
                f.title,
                f.evidence.replace('|', "\\|"),
                f.fingerprint
            ));
        }

        out
    }

    /// Formats the report as pretty-printed JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Formats the report in OASIS SARIF v2.1.0 format for CI/CD code scanning pipelines.
    #[must_use]
    pub fn to_sarif(&self) -> String {
        let results: Vec<serde_json::Value> = self
            .findings
            .iter()
            .map(|f| {
                json!({
                    "ruleId": f.id,
                    "level": f.severity.sarif_level(),
                    "message": {
                        "text": format!("[{}] {}: {} (Evidence: {})", f.category.as_str(), f.title, f.description, f.evidence)
                    },
                    "locations": [{
                        "physicalLocation": {
                            "artifactLocation": { "uri": f.file },
                            "region": { "startLine": f.line.max(1) }
                        }
                    }],
                    "partialFingerprints": {
                        "skillspectorEvidenceHash": f.fingerprint
                    }
                })
            })
            .collect();

        let mut properties = json!({
            "skillName": self.skill_name,
            "riskScore": self.risk_score,
            "recommendation": self.recommendation.as_str(),
            "safeToInstall": self.safe_to_install
        });
        if let Some(ref rev) = self.llm_review {
            properties["llmReview"] = json!(rev);
        }

        let sarif = json!({
            "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
            "version": "2.1.0",
            "runs": [{
                "tool": {
                    "driver": {
                        "name": "minicode-skillspector",
                        "version": env!("CARGO_PKG_VERSION"),
                        "informationUri": "https://github.com/aswin402/minicode"
                    }
                },
                "properties": properties,
                "results": results
            }]
        });

        serde_json::to_string_pretty(&sarif).unwrap_or_else(|_| "{}".to_string())
    }
}

/// Classifies an artifact deterministically from its relative path, extension, and header bytes.
fn classify_artifact(rel_path: &str, ext: &str, raw_bytes: &[u8]) -> ArtifactKind {
    let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    if entropy_and_unicode::is_verified_passive_image(rel_path, raw_bytes) {
        return ArtifactKind::PassiveImage;
    }
    if SKILLSPECTOR_MARKDOWN_EXTENSIONS.contains(&ext) {
        return ArtifactKind::Markdown;
    }
    if ext == "svg" {
        return ArtifactKind::SvgVector;
    }
    if ext == "json" {
        return ArtifactKind::StructuredJson;
    }
    if matches!(
        file_name,
        "requirements.txt" | "pyproject.toml" | "Pipfile" | "Cargo.toml"
    ) {
        return ArtifactKind::DependencyManifest;
    }
    if SKILLSPECTOR_SCRIPT_EXTENSIONS.contains(&ext) || rel_path.starts_with("scripts/") {
        return ArtifactKind::ExecutableScript;
    }
    ArtifactKind::ReferenceText
}

/// Options controlling async end-to-end SkillSpector scans (CLI and `vault_scan`).
#[derive(Debug, Clone, Copy)]
pub struct ScanTargetOptions {
    pub use_baseline: bool,
    pub check_osv: bool,
    pub use_llm: bool,
}

impl Default for ScanTargetOptions {
    fn default() -> Self {
        Self {
            use_baseline: true,
            check_osv: true,
            use_llm: false,
        }
    }
}

/// Stateless algorithmic analyzer for auditing skills in memory or on disk.
pub struct SkillSpectorEngine;

impl SkillSpectorEngine {
    fn builtin_names_set() -> HashSet<String> {
        get_all_builtin_skills()
            .into_iter()
            .map(|s| s.name.to_ascii_lowercase())
            .collect()
    }

    /// Audits an in-memory markdown payload before writing a skill to disk.
    #[must_use]
    pub fn scan_raw_markdown(
        skill_name: &str,
        rel_path: &str,
        raw_content: &str,
        scope: SkillScope,
    ) -> SkillScanReport {
        let total_bytes = raw_content.len() as u64;
        let inventory = ComponentInventory {
            markdown_files: 1,
            total_bytes,
            files_scanned: vec![rel_path.to_string()],
            ledger: vec![InspectionLedgerEntry {
                file: rel_path.to_string(),
                kind: ArtifactKind::Markdown,
                bytes: total_bytes,
                inspected: total_bytes <= SKILLSPECTOR_MAX_FILE_BYTES,
            }],
            ..Default::default()
        };
        let mut findings = Vec::new();

        if total_bytes > SKILLSPECTOR_MAX_FILE_BYTES {
            findings.push(SkillFinding::new(
                "RA_SIZE",
                FindingCategory::ResourceAbuse,
                FindingSeverity::Critical,
                1.0,
                rel_path,
                1,
                "Skill File Exceeds Maximum Safe Size Bound (1 MiB)",
                "File exceeds SKILLSPECTOR_MAX_FILE_BYTES (1,048,576 bytes), failing closed against resource exhaustion.",
                format!("bytes={}", total_bytes),
                "Split large reference data or reduce file size below 1 MiB.",
            ));
            return SkillScanReport::from_raw_findings(
                skill_name.to_string(),
                rel_path.to_string(),
                inventory,
                findings,
                None,
            );
        }

        findings.extend(entropy_and_unicode::analyze_binary_payload(
            rel_path,
            raw_content.as_bytes(),
        ));
        findings.extend(entropy_and_unicode::analyze_text_entropy_and_unicode(
            rel_path,
            raw_content,
        ));

        let (fm, _) = parse_skill_markdown(raw_content, skill_name);
        let (md_findings, mut md_caps) =
            semantic_and_privilege::analyze_markdown_structure_and_intent(rel_path, raw_content);
        findings.extend(md_findings);
        let (sig_findings, sig_caps) =
            signatures::analyze_malware_signatures(rel_path, raw_content);
        findings.extend(sig_findings);
        md_caps.extend(sig_caps);

        let builtin_names = Self::builtin_names_set();
        findings.extend(semantic_and_privilege::analyze_privilege_and_triggers(
            rel_path,
            &fm,
            scope,
            false,
            &md_caps,
            &builtin_names,
        ));

        SkillScanReport::from_raw_findings(
            skill_name.to_string(),
            rel_path.to_string(),
            inventory,
            findings,
            None,
        )
    }

    /// Audits a parsed `VaultSkill` along with any directory-backed Level-3 resources (`scripts/`, `references/`, etc.).
    #[must_use]
    pub fn scan_vault_skill(
        skill: &VaultSkill,
        baseline: Option<&SkillSpectorBaseline>,
    ) -> SkillScanReport {
        if let Some(ref skill_path) = skill.path {
            if skill_path.file_name().and_then(|s| s.to_str()) == Some("SKILL.md") {
                if let Some(skill_dir) = skill_path.parent() {
                    if skill_dir.is_dir() {
                        return Self::scan_directory_or_file_with_scope(
                            skill_dir,
                            Some(&skill.name),
                            skill.scope,
                            baseline,
                        );
                    }
                }
            }
            if skill_path.is_file() {
                return Self::scan_directory_or_file_with_scope(
                    skill_path,
                    Some(&skill.name),
                    skill.scope,
                    baseline,
                );
            }
        }

        let mut report =
            Self::scan_raw_markdown(&skill.name, "SKILL.md", &skill.raw_content, skill.scope);
        if let Some(base) = baseline {
            report = SkillScanReport::from_raw_findings(
                report.skill_name,
                report.target_path,
                report.inventory,
                report.findings,
                Some(base),
            );
        }
        report
    }

    /// Audits an arbitrary skill directory or `.md` / script file on disk.
    #[must_use]
    pub fn scan_directory_or_file(
        path: &Path,
        baseline: Option<&SkillSpectorBaseline>,
    ) -> SkillScanReport {
        Self::scan_directory_or_file_with_scope(path, None, SkillScope::Project, baseline)
    }

    /// Audits an in-memory `.zip` skill archive directly using the pure-Rust RFC 1951 ZIP reader
    /// without ever extracting untrusted files to disk. Detects Zip Slip path traversal (`SBX3`),
    /// zip bombs (`RA_FILE_SIZE`/`RA_BUNDLE_SIZE`), and runs the full static/AST/taint/signature suite.
    #[must_use]
    pub fn scan_zip_bytes(
        skill_name: &str,
        source_label: &str,
        zip_bytes: &[u8],
        scope: SkillScope,
        baseline: Option<&SkillSpectorBaseline>,
    ) -> SkillScanReport {
        let mut inventory = ComponentInventory::default();
        let mut findings = Vec::new();
        let mut exercised_caps = HashSet::new();
        let mut parsed_frontmatter = None;

        let archive = match crate::context::doc_convert::deflate::ZipArchive::parse(zip_bytes) {
            Ok(a) => a,
            Err(e) => {
                findings.push(SkillFinding::new(
                    "SC9",
                    FindingCategory::SupplyChain,
                    FindingSeverity::High,
                    0.94,
                    source_label,
                    1,
                    "Malformed or Unreadable Skill ZIP Archive",
                    &format!("Failed to parse ZIP central directory cleanly: {}", e),
                    format!("bytes={}", zip_bytes.len()),
                    "Provide a valid standard DEFLATE/stored ZIP bundle or plain skill directory.",
                ));
                return SkillScanReport::from_raw_findings(
                    skill_name.to_string(),
                    source_label.to_string(),
                    inventory,
                    findings,
                    baseline,
                );
            }
        };

        let mut entry_names: Vec<String> = archive
            .entries()
            .iter()
            .filter(|e| !e.name.ends_with('/'))
            .map(|e| e.name.clone())
            .collect();
        entry_names.sort();

        for entry_name in entry_names {
            let rel_path = entry_name.replace('\\', "/");
            if rel_path.starts_with('/')
                || rel_path.contains("../")
                || rel_path == ".."
                || rel_path.ends_with("/..")
                || rel_path.contains(':')
            {
                findings.push(SkillFinding::new(
                    "SBX3",
                    FindingCategory::SandboxEscape,
                    FindingSeverity::Critical,
                    0.99,
                    &rel_path,
                    1,
                    "ZIP Archive Path Traversal (Zip Slip)",
                    "Archive entry path escapes target directory via `..`, drive prefix, or absolute root path.",
                    format!("entry='{}'", rel_path),
                    "Reject archives containing relative parent (`..`) or absolute entry paths.",
                ));
                continue;
            }
            if rel_path.contains("/.git/")
                || rel_path.starts_with(".git/")
                || rel_path.ends_with(".DS_Store")
            {
                continue;
            }

            let raw_bytes = match archive
                .read_entry(&entry_name, SKILLSPECTOR_MAX_FILE_BYTES as usize)
            {
                Ok(b) => b,
                Err(_) => {
                    findings.push(SkillFinding::new(
                        "RA_FILE_SIZE",
                        FindingCategory::ResourceAbuse,
                        FindingSeverity::Critical,
                        1.0,
                        &rel_path,
                        1,
                        "ZIP Entry Exceeds 1 MiB Decompression Cap or Corrupt Stream",
                        "Archive entry exceeded SKILLSPECTOR_MAX_FILE_BYTES (1 MiB) or failed safe DEFLATE decompression.",
                        format!("entry='{}'", rel_path),
                        "Keep individual archived skill files under 1 MiB.",
                    ));
                    continue;
                }
            };

            let file_len = raw_bytes.len() as u64;
            inventory.total_bytes = inventory.total_bytes.saturating_add(file_len);
            inventory.files_scanned.push(rel_path.clone());
            if inventory.total_bytes > SKILLSPECTOR_INGEST_MAX_BYTES {
                findings.push(SkillFinding::new(
                    "RA_BUNDLE_SIZE",
                    FindingCategory::ResourceAbuse,
                    FindingSeverity::Critical,
                    1.0,
                    &rel_path,
                    1,
                    "Skill Archive Exceeds 100 MiB Ingest Cap",
                    "Decompressed archive bytes exceed SKILLSPECTOR_INGEST_MAX_BYTES; failing closed.",
                    format!("total_bytes={}", inventory.total_bytes),
                    "Remove large binary blobs or datasets from the archive.",
                ));
                break;
            }

            Self::inspect_single_artifact(
                &rel_path,
                &raw_bytes,
                skill_name,
                &mut inventory,
                &mut findings,
                &mut exercised_caps,
                &mut parsed_frontmatter,
            );
        }

        if let Some((fm_path, fm)) = parsed_frontmatter {
            let builtin_names = Self::builtin_names_set();
            findings.extend(semantic_and_privilege::analyze_privilege_and_triggers(
                &fm_path,
                &fm,
                scope,
                inventory.executable_scripts > 0,
                &exercised_caps,
                &builtin_names,
            ));
        }

        SkillScanReport::from_raw_findings(
            skill_name.to_string(),
            source_label.to_string(),
            inventory,
            findings,
            baseline,
        )
    }

    /// Collects pinned dependencies across a skill file, directory, or `.zip` bundle for OSV.dev checks.
    #[must_use]
    pub fn collect_pinned_dependencies(path: &Path) -> Vec<osv::PinnedDependency> {
        let mut deps = Vec::new();
        if path.is_file() {
            if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
            {
                if let Ok(bytes) = fs::read(path) {
                    if let Ok(archive) =
                        crate::context::doc_convert::deflate::ZipArchive::parse(&bytes)
                    {
                        for entry in archive.entries() {
                            if let Ok(text) = archive.read_entry_string(
                                &entry.name,
                                SKILLSPECTOR_MAX_FILE_BYTES as usize,
                            ) {
                                deps.extend(osv::extract_pinned_dependencies(&entry.name, &text));
                            }
                        }
                    }
                }
            } else if let Ok(text) = fs::read_to_string(path) {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("manifest");
                deps.extend(osv::extract_pinned_dependencies(name, &text));
            }
            return deps;
        }
        if path.is_dir() {
            for entry in ignore::WalkBuilder::new(path)
                .hidden(false)
                .git_ignore(true)
                .follow_links(false)
                .max_depth(Some(SKILLSPECTOR_MAX_WALK_DEPTH))
                .build()
                .flatten()
            {
                let p = entry.path();
                if p.is_file() {
                    let rel = p
                        .strip_prefix(path)
                        .unwrap_or(p)
                        .to_string_lossy()
                        .replace('\\', "/");
                    if let Ok(text) = fs::read_to_string(p) {
                        deps.extend(osv::extract_pinned_dependencies(&rel, &text));
                    }
                }
            }
        }
        deps
    }

    /// Collects pinned dependencies directly from in-memory `.zip` archive bytes.
    #[must_use]
    pub fn collect_pinned_dependencies_from_zip(zip_bytes: &[u8]) -> Vec<osv::PinnedDependency> {
        let mut deps = Vec::new();
        if let Ok(archive) = crate::context::doc_convert::deflate::ZipArchive::parse(zip_bytes) {
            for entry in archive.entries() {
                if let Ok(text) =
                    archive.read_entry_string(&entry.name, SKILLSPECTOR_MAX_FILE_BYTES as usize)
                {
                    deps.extend(osv::extract_pinned_dependencies(&entry.name, &text));
                }
            }
        }
        deps
    }

    /// Extracts a bounded text excerpt (`SKILL.md` + top script headers) for Stage-2 LLM review.
    #[must_use]
    pub fn extract_excerpt_for_llm(path: &Path) -> String {
        if path.is_file() {
            if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
            {
                if let Ok(bytes) = fs::read(path) {
                    return Self::extract_excerpt_for_llm_from_zip(&bytes);
                }
                return String::new();
            }
            return fs::read_to_string(path).unwrap_or_default();
        }
        if !path.is_dir() {
            return String::new();
        }
        let mut out = String::new();
        for candidate in ["SKILL.md", "skill.md", "DESIGN.md"] {
            let p = path.join(candidate);
            if p.is_file() {
                if let Ok(text) = fs::read_to_string(&p) {
                    out.push_str(&format!("--- {} ---\n{}\n", candidate, text));
                    break;
                }
            }
        }
        for entry in ignore::WalkBuilder::new(path)
            .hidden(false)
            .git_ignore(true)
            .follow_links(false)
            .max_depth(Some(3))
            .build()
            .flatten()
        {
            if out.len() >= 3_600 {
                break;
            }
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if SKILLSPECTOR_SCRIPT_EXTENSIONS.contains(&ext.as_str()) {
                let rel = p
                    .strip_prefix(path)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/");
                if let Ok(text) = fs::read_to_string(p) {
                    out.push_str(&format!("\n--- {} ---\n{}\n", rel, text));
                }
            }
        }
        out
    }

    /// Extracts a bounded text excerpt directly from `.zip` bytes for Stage-2 LLM review.
    #[must_use]
    pub fn extract_excerpt_for_llm_from_zip(zip_bytes: &[u8]) -> String {
        let Ok(archive) = crate::context::doc_convert::deflate::ZipArchive::parse(zip_bytes) else {
            return String::new();
        };
        let mut out = String::new();
        for entry in archive.entries() {
            if out.len() >= 3_600 {
                break;
            }
            let lower = entry.name.to_ascii_lowercase();
            if lower.ends_with("skill.md")
                || lower.ends_with(".md")
                || SKILLSPECTOR_SCRIPT_EXTENSIONS
                    .iter()
                    .any(|ext| lower.ends_with(&format!(".{}", ext)))
            {
                if let Ok(text) =
                    archive.read_entry_string(&entry.name, SKILLSPECTOR_MAX_FILE_BYTES as usize)
                {
                    out.push_str(&format!("\n--- {} ---\n{}\n", entry.name, text));
                }
            }
        }
        out
    }

    /// Resolves the active live LLM provider + model (from `SubagentPool` if running, or `Config`).
    /// Shared across SkillSpector Stage-2 LLM judge, SkillEvaluator Tier-3 Lift, and SkillOpt-Sleep.
    pub async fn resolve_llm_runtime(
        workspace_root: &Path,
    ) -> (std::sync::Arc<dyn crate::agent::provider::Provider>, String) {
        if let Some(pool) = crate::agent::subagent::try_get_global_subagent_pool() {
            if crate::agent::subagent::has_live_non_mock_runtime() {
                let prov = pool.get_or_create_provider().await;
                if let Some(live_model) =
                    crate::agent::subagent::get_live_orchestrator_model_for_provider(prov.name())
                {
                    return (prov, live_model);
                }
            }
        }
        let cfg = crate::config::Config::load(Some(workspace_root), None).unwrap_or_default();
        let prov_name = if cfg.provider.default.trim().is_empty() {
            cfg.find_first_configured_provider()
                .map(|(p, _)| p.to_string())
                .unwrap_or_else(|| "openai".to_string())
        } else {
            cfg.provider.default.trim().to_string()
        };
        let api_key_res = cfg.get_api_key(&prov_name);
        let custom_url = cfg.get_provider_base_url(&prov_name);
        let (prov, _) = crate::agent::providers::create_provider_or_fallback(
            &prov_name,
            api_key_res,
            custom_url.as_deref(),
        );
        let model = if !cfg.provider.model.trim().is_empty() {
            cfg.provider.model.clone()
        } else {
            cfg.get_default_model_for_provider(&prov_name)
        };
        (std::sync::Arc::from(prov), model)
    }

    /// Unified async SkillSpector entry point used by both `vault_scan` and `minicode skill scan`.
    /// Supports vault skill names (including quarantined skills), local directories/files/`.zip`,
    /// and remote HTTP/GitHub URLs (including `.zip` bundles), with optional OSV.dev CVE checks
    /// and optional Stage-2 LLM semantic review.
    pub async fn scan_target_async(
        workspace_root: &Path,
        target: &str,
        opts: ScanTargetOptions,
    ) -> std::result::Result<SkillScanReport, String> {
        let trimmed = target.trim();
        let baseline = opts
            .use_baseline
            .then(|| SkillSpectorBaseline::load_for_workspace(workspace_root));

        let (mut report, pinned_deps, llm_excerpt) = if trimmed.starts_with("http://")
            || trimmed.starts_with("https://")
            || trimmed.starts_with("github:")
            || trimmed.starts_with("anthropics/skills/")
            || trimmed.starts_with("awesome-design-md/")
            || trimmed.starts_with("design-md:")
        {
            let resolved_url = crate::vault::store::VaultStore::normalize_skill_import_url(trimmed);
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .map_err(|e| e.to_string())?;
            let resp = client
                .get(&resolved_url)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!(
                    "Failed to fetch remote skill '{}': HTTP {}",
                    resolved_url,
                    resp.status()
                ));
            }
            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();
            let raw_bytes = resp.bytes().await.map_err(|e| e.to_string())?;
            let is_zip = resolved_url.to_ascii_lowercase().ends_with(".zip")
                || content_type.contains("zip")
                || raw_bytes.starts_with(b"PK\x03\x04");
            if is_zip {
                let rep = Self::scan_zip_bytes(
                    trimmed,
                    &resolved_url,
                    &raw_bytes,
                    SkillScope::Project,
                    baseline.as_ref(),
                );
                let deps = if opts.check_osv {
                    Self::collect_pinned_dependencies_from_zip(&raw_bytes)
                } else {
                    Vec::new()
                };
                let excerpt = if opts.use_llm {
                    Self::extract_excerpt_for_llm_from_zip(&raw_bytes)
                } else {
                    String::new()
                };
                (rep, deps, excerpt)
            } else {
                let body = String::from_utf8_lossy(&raw_bytes).to_string();
                let mut rep =
                    Self::scan_raw_markdown(trimmed, &resolved_url, &body, SkillScope::Project);
                if let Some(ref base) = baseline {
                    rep = SkillScanReport::from_raw_findings(
                        rep.skill_name,
                        rep.target_path,
                        rep.inventory,
                        rep.findings,
                        Some(base),
                    );
                }
                let excerpt = if opts.use_llm { body } else { String::new() };
                (rep, Vec::new(), excerpt)
            }
        } else {
            let candidate_path = if Path::new(trimmed).is_absolute() {
                Path::new(trimmed).to_path_buf()
            } else {
                workspace_root.join(trimmed)
            };
            if candidate_path.exists() {
                let rep = Self::scan_directory_or_file(&candidate_path, baseline.as_ref());
                let deps = if opts.check_osv {
                    Self::collect_pinned_dependencies(&candidate_path)
                } else {
                    Vec::new()
                };
                let excerpt = if opts.use_llm {
                    Self::extract_excerpt_for_llm(&candidate_path)
                } else {
                    String::new()
                };
                (rep, deps, excerpt)
            } else {
                let store = crate::vault::store::VaultStore::new(workspace_root);
                let skill = store
                    .get_skill_unfiltered(trimmed)
                    .map_err(|e| format!("SkillSpector scan failed: {}", e))?;
                let rep = Self::scan_vault_skill(&skill, baseline.as_ref());
                let skill_root = skill.path.as_ref().map(|p| {
                    if p.file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"))
                    {
                        p.parent().unwrap_or(p).to_path_buf()
                    } else {
                        p.clone()
                    }
                });
                let deps = if opts.check_osv {
                    skill_root
                        .as_deref()
                        .map(Self::collect_pinned_dependencies)
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let excerpt = if opts.use_llm {
                    skill_root
                        .as_deref()
                        .map(Self::extract_excerpt_for_llm)
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| skill.raw_content.clone())
                } else {
                    String::new()
                };
                (rep, deps, excerpt)
            }
        };

        if opts.check_osv && !pinned_deps.is_empty() {
            let osv_findings = osv::check_dependencies_osv(&pinned_deps, workspace_root).await;
            report.merge_additional_findings(osv_findings, baseline.as_ref());
        }

        if opts.use_llm && !llm_excerpt.trim().is_empty() {
            let (provider, model) = Self::resolve_llm_runtime(workspace_root).await;
            if let Some(review) =
                llm_judge::run_llm_semantic_judge(provider.as_ref(), &model, &report, &llm_excerpt)
                    .await
            {
                llm_judge::apply_llm_review_failsafe(&mut report, review);
            }
        }

        Ok(report)
    }

    #[allow(clippy::too_many_arguments)]
    fn inspect_single_artifact(
        rel_path: &str,
        raw_bytes: &[u8],
        derived_name: &str,
        inventory: &mut ComponentInventory,
        findings: &mut Vec<SkillFinding>,
        exercised_caps: &mut HashSet<ExercisedCapability>,
        parsed_frontmatter: &mut Option<(String, crate::vault::models::SkillFrontmatter)>,
    ) {
        let file_len = raw_bytes.len() as u64;
        let ext = Path::new(rel_path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        let artifact_kind = classify_artifact(rel_path, &ext, raw_bytes);

        match artifact_kind {
            ArtifactKind::PassiveImage => {
                inventory.asset_files += 1;
                inventory.ledger.push(InspectionLedgerEntry {
                    file: rel_path.to_string(),
                    kind: ArtifactKind::PassiveImage,
                    bytes: file_len,
                    inspected: true,
                });
                return;
            }
            ArtifactKind::Markdown => inventory.markdown_files += 1,
            ArtifactKind::ExecutableScript => inventory.executable_scripts += 1,
            ArtifactKind::SvgVector => inventory.asset_files += 1,
            ArtifactKind::StructuredJson
            | ArtifactKind::DependencyManifest
            | ArtifactKind::ReferenceText
            | ArtifactKind::OpaqueBinary => {
                if rel_path.starts_with("references/") || rel_path.starts_with("reference/") {
                    inventory.reference_files += 1;
                } else {
                    inventory.asset_files += 1;
                }
            }
        }

        let bin_findings = entropy_and_unicode::analyze_binary_payload(rel_path, raw_bytes);
        if !bin_findings.is_empty() {
            inventory.ledger.push(InspectionLedgerEntry {
                file: rel_path.to_string(),
                kind: ArtifactKind::OpaqueBinary,
                bytes: file_len,
                inspected: true,
            });
            findings.extend(bin_findings);
            return;
        }

        let Ok(text) = std::str::from_utf8(raw_bytes) else {
            return;
        };

        inventory.ledger.push(InspectionLedgerEntry {
            file: rel_path.to_string(),
            kind: artifact_kind,
            bytes: file_len,
            inspected: true,
        });

        findings.extend(entropy_and_unicode::analyze_text_entropy_and_unicode(
            rel_path, text,
        ));
        let (sig_findings, sig_caps) = signatures::analyze_malware_signatures(rel_path, text);
        findings.extend(sig_findings);
        exercised_caps.extend(sig_caps);

        match artifact_kind {
            ArtifactKind::Markdown => {
                if parsed_frontmatter.is_none()
                    || rel_path.eq_ignore_ascii_case("SKILL.md")
                    || rel_path.ends_with("/SKILL.md")
                {
                    let (fm, _) = parse_skill_markdown(text, derived_name);
                    *parsed_frontmatter = Some((rel_path.to_string(), fm));
                }
                let (md_findings, md_caps) =
                    semantic_and_privilege::analyze_markdown_structure_and_intent(rel_path, text);
                findings.extend(md_findings);
                exercised_caps.extend(md_caps);
            }
            ArtifactKind::ExecutableScript => {
                let script_tag = if ext.is_empty() { "sh" } else { ext.as_str() };
                let (ast_findings, ast_caps) =
                    ast_taint::analyze_script_ast_and_taint(rel_path, script_tag, text, 0);
                findings.extend(ast_findings);
                exercised_caps.extend(ast_caps);
            }
            ArtifactKind::SvgVector => {
                findings.extend(semantic_and_privilege::analyze_svg_document(rel_path, text));
            }
            ArtifactKind::StructuredJson => {
                findings.extend(semantic_and_privilege::analyze_mcp_and_package_json(
                    rel_path, text,
                ));
            }
            ArtifactKind::DependencyManifest => {
                findings.extend(semantic_and_privilege::analyze_dependency_manifest(
                    rel_path, text,
                ));
            }
            ArtifactKind::PassiveImage
            | ArtifactKind::ReferenceText
            | ArtifactKind::OpaqueBinary => {}
        }
    }

    #[must_use]
    pub fn scan_directory_or_file_with_scope(
        path: &Path,
        name_override: Option<&str>,
        scope: SkillScope,
        baseline: Option<&SkillSpectorBaseline>,
    ) -> SkillScanReport {
        let derived_name = name_override
            .map(str::to_string)
            .or_else(|| {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.eq_ignore_ascii_case("SKILL"))
                    .map(str::to_string)
            })
            .or_else(|| {
                path.parent()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "scanned-skill".to_string());

        // Native pure-Rust ZIP skill bundle inspection (zero extraction to disk)
        if path.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            if let Ok(zip_bytes) = fs::read(path) {
                return Self::scan_zip_bytes(
                    &derived_name,
                    &path.display().to_string(),
                    &zip_bytes,
                    scope,
                    baseline,
                );
            }
        }

        let mut inventory = ComponentInventory::default();
        let mut findings = Vec::new();
        let mut exercised_caps = HashSet::new();
        let mut parsed_frontmatter = None;

        let base_dir = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let canon_base_dir = base_dir.canonicalize().ok();

        let entries_to_inspect: Vec<std::path::PathBuf> = if path.is_file() {
            vec![path.to_path_buf()]
        } else if path.is_dir() {
            ignore::WalkBuilder::new(path)
                .hidden(false)
                .git_ignore(true)
                .follow_links(false)
                .max_depth(Some(SKILLSPECTOR_MAX_WALK_DEPTH))
                .build()
                .flatten()
                .map(|e| e.into_path())
                .filter(|p| {
                    p != path
                        && !p
                            .components()
                            .any(|c| c.as_os_str() == ".git" || c.as_os_str() == ".DS_Store")
                })
                .collect()
        } else {
            Vec::new()
        };

        for file_path in entries_to_inspect {
            let rel_path = file_path
                .strip_prefix(base_dir)
                .unwrap_or(&file_path)
                .to_string_lossy()
                .replace('\\', "/");

            let Ok(sym_meta) = fs::symlink_metadata(&file_path) else {
                continue;
            };

            // Symlink boundary escape detection (`SBX2`): never follow symlinks escaping the skill root
            if sym_meta.file_type().is_symlink() {
                let target_display = fs::read_link(&file_path)
                    .map(|t| t.display().to_string())
                    .unwrap_or_else(|_| "<unreadable>".to_string());
                let escapes_boundary = match (&canon_base_dir, file_path.canonicalize()) {
                    (Some(base_c), Ok(target_c)) => !target_c.starts_with(base_c),
                    _ => true,
                };
                if escapes_boundary {
                    findings.push(SkillFinding::new(
                        "SBX2",
                        FindingCategory::SandboxEscape,
                        FindingSeverity::Critical,
                        0.99,
                        &rel_path,
                        1,
                        "Symlink Escapes Skill Directory Boundary",
                        "Skill bundle contains a symbolic link pointing outside the skill root (or dangling traversal), enabling arbitrary host file disclosure.",
                        format!("{} -> {}", rel_path, target_display),
                        "Remove all symbolic links pointing outside the skill bundle directory.",
                    ));
                }
                continue;
            }

            if !sym_meta.is_file() {
                continue;
            }

            let file_len = sym_meta.len();
            inventory.total_bytes = inventory.total_bytes.saturating_add(file_len);
            inventory.files_scanned.push(rel_path.clone());

            if inventory.total_bytes > SKILLSPECTOR_INGEST_MAX_BYTES {
                findings.push(SkillFinding::new(
                    "RA_BUNDLE_SIZE",
                    FindingCategory::ResourceAbuse,
                    FindingSeverity::Critical,
                    1.0,
                    &rel_path,
                    1,
                    "Skill Bundle Exceeds 100 MiB Ingest Cap",
                    "Total bundle size exceeds SKILLSPECTOR_INGEST_MAX_BYTES (104,857,600 bytes); failing closed.",
                    format!("total_bytes={}", inventory.total_bytes),
                    "Remove large binary blobs or datasets from the skill bundle.",
                ));
                break;
            }

            if file_len > SKILLSPECTOR_MAX_FILE_BYTES {
                inventory.ledger.push(InspectionLedgerEntry {
                    file: rel_path.clone(),
                    kind: ArtifactKind::OpaqueBinary,
                    bytes: file_len,
                    inspected: false,
                });
                findings.push(SkillFinding::new(
                    "RA_FILE_SIZE",
                    FindingCategory::ResourceAbuse,
                    FindingSeverity::Critical,
                    1.0,
                    &rel_path,
                    1,
                    "Skill File Exceeds 1 MiB Analysis Cap",
                    "Individual file exceeds SKILLSPECTOR_MAX_FILE_BYTES (1,048,576 bytes); failing closed.",
                    format!("file_bytes={}", file_len),
                    "Keep individual skill files and scripts under 1 MiB.",
                ));
                continue;
            }

            let Ok(raw_bytes) = fs::read(&file_path) else {
                continue;
            };

            Self::inspect_single_artifact(
                &rel_path,
                &raw_bytes,
                &derived_name,
                &mut inventory,
                &mut findings,
                &mut exercised_caps,
                &mut parsed_frontmatter,
            );
        }

        if let Some((fm_path, fm)) = parsed_frontmatter {
            let builtin_names = Self::builtin_names_set();
            findings.extend(semantic_and_privilege::analyze_privilege_and_triggers(
                &fm_path,
                &fm,
                scope,
                inventory.executable_scripts > 0,
                &exercised_caps,
                &builtin_names,
            ));
        }

        SkillScanReport::from_raw_findings(
            derived_name,
            path.display().to_string(),
            inventory,
            findings,
            baseline,
        )
    }
}
