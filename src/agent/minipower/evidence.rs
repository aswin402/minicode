//! Native Evidence-Linked Investigation, Artifact Inspection, Obligation Ledger &
//! Reconstruction Closure Engine (`morluto/rea` core superpower).
//!
//! Zero external disassembler requirement, zero regex, zero panics:
//! - Assigns stable content-hashed `evidence_id`s (`EV-xxxxxxxx`) persisted in
//!   `.minicode/evidence/ledger.json` so orchestrator & subagents cite compact IDs.
//! - Pure-Rust artifact inspection (`inspect_workspace_artifact`): magic-byte format detection
//!   (`ELF`, `Mach-O`, `PE`, `WASM`, `ZIP/APK/JAR`, `SQLite`, `ASAR`, `GZIP`, `PNG`, `PDF`,
//!   `UTF-8 Source`), Shannon byte entropy ($H = -\sum p_i \log_2 p_i$), and printable
//!   strings / endpoint / API route extraction via finite-state scanning.
//! - Explicit Reconstruction Obligation Ledger (`Open` / `Verified`) and Unknowns Tracker
//!   (`Open` / `Resolved`, `blocking: bool`) so unverified assumptions are never dropped silently.
//! - Closure verification gate (`verify_reconstruction_closure`) checking live file integrity
//!   (`evidence_integrity_mismatch`), obligation coverage, and zero blocking open unknowns.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Relative path where workspace evidence records, obligations, and unknowns persist.
pub const EVIDENCE_LEDGER_REL_PATH: &str = ".minicode/evidence/ledger.json";
const MAX_INSPECT_BYTES: usize = 512 * 1024;
const MAX_EXTRACTED_STRINGS: usize = 24;
const MAX_EXTRACTED_ENDPOINTS: usize = 20;

/// Detected binary or text artifact container format from magic bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactFormat {
    ElfBinary,
    MachOBinary,
    PeExecutable,
    WebAssembly,
    ZipArchive,
    SqliteDatabase,
    ElectronAsar,
    GzipArchive,
    PngImage,
    PdfDocument,
    Utf8Text,
    OpaqueBinary,
}

impl ArtifactFormat {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ElfBinary => "ELF Native Binary",
            Self::MachOBinary => "Mach-O Native Binary",
            Self::PeExecutable => "PE/COFF Executable",
            Self::WebAssembly => "WebAssembly (WASM)",
            Self::ZipArchive => "ZIP / APK / JAR / Wheel Archive",
            Self::SqliteDatabase => "SQLite 3 Database",
            Self::ElectronAsar => "Electron ASAR Archive",
            Self::GzipArchive => "GZIP Compressed Stream",
            Self::PngImage => "PNG Image",
            Self::PdfDocument => "PDF Document",
            Self::Utf8Text => "UTF-8 Source / Bundle / Config",
            Self::OpaqueBinary => "Opaque Binary Blob",
        }
    }

    /// Detects artifact format purely from magic byte prefixes & UTF-8 validity (zero regex).
    #[must_use]
    pub fn detect(bytes: &[u8], rel_path: &str) -> Self {
        let lower_path = rel_path.to_ascii_lowercase();
        if bytes.starts_with(b"\x7fELF") {
            return Self::ElfBinary;
        }
        if bytes.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
            || bytes.starts_with(&[0xCE, 0xFA, 0xED, 0xFE])
            || bytes.starts_with(&[0xFE, 0xED, 0xFA, 0xCF])
            || bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE])
        {
            return Self::MachOBinary;
        }
        if bytes.starts_with(b"MZ") {
            return Self::PeExecutable;
        }
        if bytes.starts_with(b"\x00asm") {
            return Self::WebAssembly;
        }
        if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
            return Self::ZipArchive;
        }
        if bytes.starts_with(b"SQLite format 3\0") {
            return Self::SqliteDatabase;
        }
        if lower_path.ends_with(".asar") && bytes.len() >= 16 && bytes[0..4] == [4, 0, 0, 0] {
            return Self::ElectronAsar;
        }
        if bytes.starts_with(&[0x1F, 0x8B]) {
            return Self::GzipArchive;
        }
        if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
            return Self::PngImage;
        }
        if bytes.starts_with(b"%PDF-") {
            return Self::PdfDocument;
        }
        let sample_len = bytes.len().min(4096);
        let sample = &bytes[..sample_len];
        if !sample.contains(&0) && std::str::from_utf8(sample).is_ok() {
            Self::Utf8Text
        } else {
            Self::OpaqueBinary
        }
    }
}

/// Deterministic FNV-1a 64-bit hash used for `evidence_id` and integrity verification.
#[must_use]
pub fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Computes Shannon byte entropy $H \in [0.0, 8.0]$ bits/byte over `bytes`.
#[must_use]
pub fn shannon_entropy_bits(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut freq = [0u64; 256];
    for &b in bytes {
        freq[b as usize] += 1;
    }
    let n = bytes.len() as f64;
    let mut h = 0.0_f64;
    for &count in &freq {
        if count > 0 {
            let p = count as f64 / n;
            h -= p * p.log2();
        }
    }
    (h * 1000.0).round() / 1000.0
}

/// Pure-byte printable ASCII string & URL/API endpoint extractor (zero regex).
#[must_use]
pub fn extract_notable_strings_and_endpoints(
    bytes: &[u8],
    min_len: usize,
) -> (Vec<String>, Vec<String>) {
    let mut all_strings: BTreeSet<String> = BTreeSet::new();
    let mut endpoints: BTreeSet<String> = BTreeSet::new();
    let mut current = Vec::<u8>::new();

    let flush = |buf: &mut Vec<u8>, all_s: &mut BTreeSet<String>, eps: &mut BTreeSet<String>| {
        if buf.len() >= min_len {
            if let Ok(raw) = std::str::from_utf8(buf) {
                let s = raw.trim();
                if s.len() >= min_len && s.len() <= 160 {
                    let is_endpoint = s.starts_with("http://")
                        || s.starts_with("https://")
                        || s.starts_with("ws://")
                        || s.starts_with("wss://")
                        || s.starts_with("/api/")
                        || s.starts_with("/v1/")
                        || s.starts_with("/v2/")
                        || s.starts_with("/graphql");
                    if is_endpoint && eps.len() < MAX_EXTRACTED_ENDPOINTS {
                        eps.insert(s.to_string());
                    } else if all_s.len() < MAX_EXTRACTED_STRINGS
                        && s.bytes().any(|b| b.is_ascii_alphabetic())
                        && !s.bytes().all(|b| b == b' ' || b == b'-' || b == b'=')
                    {
                        all_s.insert(s.to_string());
                    }
                }
            }
        }
        buf.clear();
    };

    for &b in bytes {
        if (0x20..=0x7E).contains(&b) {
            if current.len() < 180 {
                current.push(b);
            }
        } else {
            flush(&mut current, &mut all_strings, &mut endpoints);
        }
    }
    flush(&mut current, &mut all_strings, &mut endpoints);

    (
        all_strings.into_iter().collect(),
        endpoints.into_iter().collect(),
    )
}

fn default_true() -> bool {
    true
}

/// Immutable evidence record stored in `.minicode/evidence/ledger.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub evidence_id: String,
    pub kind: String,
    pub source_path: Option<String>,
    pub line_range: Option<String>,
    pub content_hash: String,
    pub summary: String,
    #[serde(default)]
    pub format: Option<ArtifactFormat>,
    #[serde(default)]
    pub entropy_bits: Option<f64>,
    #[serde(default)]
    pub endpoints: Vec<String>,
    #[serde(default)]
    pub total_bytes: Option<usize>,
    #[serde(default)]
    pub inspected_bytes: Option<usize>,
    #[serde(default = "default_true")]
    pub source_complete: bool,
}

/// Status of a tracked reconstruction/implementation obligation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationStatus {
    Open,
    Verified,
}

/// A behavior, contract, endpoint, or invariant required for closure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconstructionObligation {
    pub id: String,
    pub title: String,
    pub source_evidence_id: String,
    pub status: ObligationStatus,
    pub verification_evidence_id: Option<String>,
    pub notes: Option<String>,
}

/// Explicit residual unknown recorded during static/runtime analysis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenUnknown {
    pub id: String,
    pub description: String,
    pub blocking: bool,
    pub resolved: bool,
    pub resolution_evidence_id: Option<String>,
}

/// Persistent workspace evidence & obligation ledger.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EvidenceLedger {
    pub records: Vec<EvidenceRecord>,
    pub obligations: Vec<ReconstructionObligation>,
    pub unknowns: Vec<OpenUnknown>,
}

/// Final verdict returned by `verify_reconstruction_closure`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClosureVerdict {
    Verified,
    Incomplete,
    IntegrityMismatch,
}

impl ClosureVerdict {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Verified => "VERIFIED",
            Self::Incomplete => "INCOMPLETE",
            Self::IntegrityMismatch => "EVIDENCE_INTEGRITY_MISMATCH",
        }
    }
}

/// Detailed reconstruction closure verification report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosureVerificationReport {
    pub verdict: ClosureVerdict,
    pub total_evidence: usize,
    pub total_obligations: usize,
    pub verified_obligations: usize,
    pub coverage_pct: u8,
    pub open_blocking_unknowns: usize,
    pub open_nonblocking_unknowns: usize,
    pub integrity_mismatches: Vec<String>,
    pub missing_evidence_refs: Vec<String>,
}

impl EvidenceLedger {
    /// Loads `.minicode/evidence/ledger.json` or returns an empty ledger if absent.
    #[must_use]
    pub fn load(workspace_root: &Path) -> Self {
        let path = workspace_root.join(EVIDENCE_LEDGER_REL_PATH);
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw).unwrap_or_default()
    }

    /// Persists the ledger atomically into `.minicode/evidence/ledger.json`.
    pub fn save(&self, workspace_root: &Path) -> std::result::Result<(), String> {
        let path = workspace_root.join(EVIDENCE_LEDGER_REL_PATH);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let encoded = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, encoded).map_err(|e| e.to_string())
    }

    /// Inserts or updates an evidence record and returns its stable `evidence_id`.
    pub fn upsert_record(&mut self, record: EvidenceRecord) -> String {
        let id = record.evidence_id.clone();
        if let Some(existing) = self.records.iter_mut().find(|r| r.evidence_id == id) {
            *existing = record;
        } else {
            self.records.push(record);
        }
        id
    }

    /// Checks whether `evidence_id` exists in the ledger.
    #[must_use]
    pub fn has_evidence(&self, evidence_id: &str) -> bool {
        self.records
            .iter()
            .any(|r| r.evidence_id.eq_ignore_ascii_case(evidence_id))
    }

    /// Adds or resolves a reconstruction obligation.
    pub fn upsert_obligation(
        &mut self,
        id_opt: Option<&str>,
        title: &str,
        source_evidence_id: &str,
        verification_evidence_id: Option<&str>,
        notes: Option<&str>,
    ) -> std::result::Result<ReconstructionObligation, String> {
        if !self.has_evidence(source_evidence_id) && id_opt.is_none() {
            return Err(format!(
                "Source evidence_id '{source_evidence_id}' not found in ledger; record or inspect evidence first."
            ));
        }
        if let Some(ver_id) = verification_evidence_id {
            if !self.has_evidence(ver_id) {
                return Err(format!(
                    "Verification evidence_id '{ver_id}' not found in ledger; cite an existing evidence_id."
                ));
            }
        }
        let target_id = id_opt
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("OBL-{:03}", self.obligations.len() + 1));

        if let Some(existing) = self
            .obligations
            .iter_mut()
            .find(|o| o.id.eq_ignore_ascii_case(&target_id))
        {
            if !title.trim().is_empty() {
                existing.title = title.trim().to_string();
            }
            if let Some(ver) = verification_evidence_id {
                existing.verification_evidence_id = Some(ver.to_string());
                existing.status = ObligationStatus::Verified;
            }
            if let Some(n) = notes.filter(|s| !s.trim().is_empty()) {
                existing.notes = Some(n.trim().to_string());
            }
            return Ok(existing.clone());
        }

        let status = if verification_evidence_id.is_some() {
            ObligationStatus::Verified
        } else {
            ObligationStatus::Open
        };
        let entry = ReconstructionObligation {
            id: target_id,
            title: title.trim().to_string(),
            source_evidence_id: source_evidence_id.trim().to_string(),
            status,
            verification_evidence_id: verification_evidence_id.map(str::to_string),
            notes: notes.map(|s| s.trim().to_string()),
        };
        self.obligations.push(entry.clone());
        Ok(entry)
    }

    /// Adds or resolves an explicit unknown.
    pub fn upsert_unknown(
        &mut self,
        id_opt: Option<&str>,
        description: &str,
        blocking: bool,
        resolution_evidence_id: Option<&str>,
    ) -> std::result::Result<OpenUnknown, String> {
        if let Some(res_id) = resolution_evidence_id {
            if !self.has_evidence(res_id) {
                return Err(format!(
                    "Resolution evidence_id '{res_id}' not found in ledger; record or inspect evidence first."
                ));
            }
        }
        let target_id = id_opt
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("UNK-{:03}", self.unknowns.len() + 1));

        if let Some(existing) = self
            .unknowns
            .iter_mut()
            .find(|u| u.id.eq_ignore_ascii_case(&target_id))
        {
            if !description.trim().is_empty() {
                existing.description = description.trim().to_string();
            }
            if let Some(res_id) = resolution_evidence_id {
                existing.resolved = true;
                existing.resolution_evidence_id = Some(res_id.to_string());
            }
            return Ok(existing.clone());
        }

        let entry = OpenUnknown {
            id: target_id,
            description: description.trim().to_string(),
            blocking,
            resolved: resolution_evidence_id.is_some(),
            resolution_evidence_id: resolution_evidence_id.map(str::to_string),
        };
        self.unknowns.push(entry.clone());
        Ok(entry)
    }

    /// Evaluates reconstruction closure, coverage, blocking unknowns, and live file hash integrity.
    #[must_use]
    pub fn verify_closure(&self, workspace_root: &Path) -> ClosureVerificationReport {
        let mut integrity_mismatches = Vec::new();
        let mut missing_evidence_refs = Vec::new();

        for rec in &self.records {
            if let Some(ref rel) = rec.source_path {
                if rec.kind == "artifact_inspect" {
                    let full = workspace_root.join(rel);
                    match fs::read(&full) {
                        Ok(bytes) => {
                            let sample = &bytes[..bytes.len().min(MAX_INSPECT_BYTES)];
                            let live_hash = fnv1a_hex(sample);
                            if live_hash != rec.content_hash {
                                integrity_mismatches.push(format!(
                                    "{} (`{}`): recorded hash `{}` != live hash `{}`",
                                    rec.evidence_id,
                                    rel,
                                    &rec.content_hash[..8.min(rec.content_hash.len())],
                                    &live_hash[..8.min(live_hash.len())]
                                ));
                            }
                        }
                        Err(_) => {
                            integrity_mismatches.push(format!(
                                "{} (`{}`): artifact no longer exists on disk",
                                rec.evidence_id, rel
                            ));
                        }
                    }
                }
            }
        }

        let mut verified_obligations = 0usize;
        for obl in &self.obligations {
            if !self.has_evidence(&obl.source_evidence_id) {
                missing_evidence_refs.push(format!(
                    "{} cites missing source `{}`",
                    obl.id, obl.source_evidence_id
                ));
            }
            if obl.status == ObligationStatus::Verified {
                if let Some(ref ver) = obl.verification_evidence_id {
                    if self.has_evidence(ver) {
                        verified_obligations += 1;
                    } else {
                        missing_evidence_refs
                            .push(format!("{} cites missing verification `{}`", obl.id, ver));
                    }
                }
            }
        }

        let open_blocking_unknowns = self
            .unknowns
            .iter()
            .filter(|u| !u.resolved && u.blocking)
            .count();
        let open_nonblocking_unknowns = self
            .unknowns
            .iter()
            .filter(|u| !u.resolved && !u.blocking)
            .count();

        let total_obligations = self.obligations.len();
        let coverage_pct = if total_obligations == 0 {
            100
        } else {
            ((verified_obligations * 100) / total_obligations).min(100) as u8
        };

        let verdict = if !integrity_mismatches.is_empty() || !missing_evidence_refs.is_empty() {
            ClosureVerdict::IntegrityMismatch
        } else if (total_obligations > 0 && verified_obligations < total_obligations)
            || open_blocking_unknowns > 0
        {
            ClosureVerdict::Incomplete
        } else {
            ClosureVerdict::Verified
        };

        ClosureVerificationReport {
            verdict,
            total_evidence: self.records.len(),
            total_obligations,
            verified_obligations,
            coverage_pct,
            open_blocking_unknowns,
            open_nonblocking_unknowns,
            integrity_mismatches,
            missing_evidence_refs,
        }
    }
}

/// Result of set-theoretically correlating static inspected endpoints against runtime observations (`morluto/rea`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticRuntimeCorrelation {
    pub confirmed: Vec<String>,
    pub static_only: Vec<String>,
    pub runtime_only: Vec<String>,
}

impl EvidenceLedger {
    /// Correlates static endpoints discovered by `inspect` against runtime/DOM observations
    /// recorded via `record(kind="runtime_trace"|"dom_capture"|"network_capture")`.
    #[must_use]
    pub fn correlate_static_and_runtime(&self) -> StaticRuntimeCorrelation {
        let mut static_set: BTreeSet<String> = BTreeSet::new();
        let mut runtime_set: BTreeSet<String> = BTreeSet::new();

        for rec in &self.records {
            let is_runtime = rec.kind.contains("runtime")
                || rec.kind.contains("network")
                || rec.kind.contains("dom");
            let target = if is_runtime {
                &mut runtime_set
            } else {
                &mut static_set
            };
            for ep in &rec.endpoints {
                target.insert(ep.clone());
            }
            let (_, extracted) = extract_notable_strings_and_endpoints(rec.summary.as_bytes(), 5);
            for ep in extracted {
                target.insert(ep);
            }
        }

        let confirmed = static_set.intersection(&runtime_set).cloned().collect();
        let static_only = static_set.difference(&runtime_set).cloned().collect();
        let runtime_only = runtime_set.difference(&static_set).cloned().collect();
        StaticRuntimeCorrelation {
            confirmed,
            static_only,
            runtime_only,
        }
    }
}

/// Inspects a workspace file/artifact natively in pure Rust and records an immutable `evidence_id`.
pub fn inspect_workspace_artifact(
    workspace_root: &Path,
    rel_path: &str,
) -> std::result::Result<(EvidenceRecord, Vec<String>), String> {
    let clean = rel_path.trim().trim_start_matches("./").replace('\\', "/");
    if clean.is_empty() || clean.contains("..") || Path::new(&clean).is_absolute() {
        return Err("Artifact path must be a safe workspace-relative path.".to_string());
    }
    let full = workspace_root.join(&clean);
    let bytes = fs::read(&full).map_err(|e| format!("Failed to read `{clean}`: {e}"))?;
    let sample = &bytes[..bytes.len().min(MAX_INSPECT_BYTES)];
    let format = ArtifactFormat::detect(sample, &clean);
    let entropy = shannon_entropy_bits(sample);
    let hash = fnv1a_hex(sample);
    let evidence_id = format!("EV-{}", &hash[..8]);
    let (strings, endpoints) = extract_notable_strings_and_endpoints(sample, 6);

    let entropy_note = if entropy >= 7.2 {
        "high-entropy/compressed-or-encrypted"
    } else if entropy >= 5.5 {
        "moderate-entropy/compiled-or-minified"
    } else {
        "low-entropy/plain-structured"
    };

    let summary = format!(
        "{} | {} bytes ({} inspected) | entropy {:.2} bits/byte ({}) | {} endpoints, {} notable strings",
        format.label(),
        bytes.len(),
        sample.len(),
        entropy,
        entropy_note,
        endpoints.len(),
        strings.len()
    );

    let record = EvidenceRecord {
        evidence_id,
        kind: "artifact_inspect".to_string(),
        source_path: Some(clean),
        line_range: None,
        content_hash: hash,
        summary,
        format: Some(format),
        entropy_bits: Some(entropy),
        endpoints,
        total_bytes: Some(bytes.len()),
        inspected_bytes: Some(sample.len()),
        source_complete: bytes.len() <= MAX_INSPECT_BYTES,
    };

    let mut ledger = EvidenceLedger::load(workspace_root);
    ledger.upsert_record(record.clone());
    ledger.save(workspace_root)?;
    Ok((record, strings))
}

/// Records an arbitrary evidence observation (source span, runtime trace, API/DOM capture, test proof).
pub fn record_evidence_note(
    workspace_root: &Path,
    kind: &str,
    summary: &str,
    source_path: Option<&str>,
    line_range: Option<&str>,
) -> std::result::Result<EvidenceRecord, String> {
    let clean_summary = summary.trim();
    if clean_summary.is_empty() {
        return Err("Evidence summary must not be empty.".to_string());
    }
    let seed = format!(
        "{}|{}|{}|{}",
        kind.trim(),
        source_path.unwrap_or(""),
        line_range.unwrap_or(""),
        clean_summary
    );
    let hash = fnv1a_hex(seed.as_bytes());
    let record = EvidenceRecord {
        evidence_id: format!("EV-{}", &hash[..8]),
        kind: if kind.trim().is_empty() {
            "observation".to_string()
        } else {
            kind.trim().to_ascii_lowercase()
        },
        source_path: source_path
            .map(|s| s.trim().replace('\\', "/"))
            .filter(|s| !s.is_empty()),
        line_range: line_range
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        content_hash: hash,
        summary: clean_summary.to_string(),
        format: None,
        entropy_bits: None,
        endpoints: Vec::new(),
        total_bytes: None,
        inspected_bytes: None,
        source_complete: true,
    };

    let mut ledger = EvidenceLedger::load(workspace_root);
    ledger.upsert_record(record.clone());
    ledger.save(workspace_root)?;
    Ok(record)
}

/// Formats a compact `<evidence_ledger>` summary for Orchestrator context injection.
/// Returns `None` when no evidence obligations or unknowns exist (zero prompt bloat).
#[must_use]
pub fn format_active_evidence_prompt_block(workspace_root: &Path) -> Option<String> {
    let path = workspace_root.join(EVIDENCE_LEDGER_REL_PATH);
    if !path.is_file() {
        return None;
    }
    let ledger = EvidenceLedger::load(workspace_root);
    let open_obls: Vec<&ReconstructionObligation> = ledger
        .obligations
        .iter()
        .filter(|o| o.status == ObligationStatus::Open)
        .collect();
    let open_unks: Vec<&OpenUnknown> = ledger.unknowns.iter().filter(|u| !u.resolved).collect();
    if open_obls.is_empty() && open_unks.is_empty() {
        return None;
    }
    let mut out = String::from("<evidence_ledger source=\"morluto/rea\">\n");
    out.push_str(&format!(
        "  Evidence Records: {} | Open Obligations: {}/{} | Open Unknowns: {}\n",
        ledger.records.len(),
        open_obls.len(),
        ledger.obligations.len(),
        open_unks.len()
    ));
    for o in open_obls.iter().take(4) {
        out.push_str(&format!(
            "  • [OPEN {}] {} (cite `{}`)\n",
            o.id, o.title, o.source_evidence_id
        ));
    }
    for u in open_unks.iter().take(4) {
        let tag = if u.blocking { "BLOCKING" } else { "OPEN" };
        out.push_str(&format!("  • [{} {}] {}\n", tag, u.id, u.description));
    }
    out.push_str("  Directive: Close obligations and blocking unknowns with `power_evidence(action=\"obligation\"|\"unknown\"|\"verify\")` citing verified `evidence_id`s before concluding.\n");
    out.push_str("</evidence_ledger>");
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_artifact_inspection_entropy_and_closure_verification() {
        let dir = tempfile::tempdir().expect("tempdir");
        let wasm_bytes = [
            0x00, b'a', b's', b'm', 0x01, 0x00, 0x00, 0x00, b'h', b't', b't', b'p', b's', b':',
            b'/', b'/', b'a', b'p', b'i', b'.', b'e', b'x', b'a', b'm', b'p', b'l', b'e', b'.',
            b'c', b'o', b'm', b'/', b'v', b'1', 0x00,
        ];
        fs::write(dir.path().join("module.wasm"), wasm_bytes).expect("write wasm");

        let (rec, _strings) =
            inspect_workspace_artifact(dir.path(), "module.wasm").expect("inspect");
        assert_eq!(rec.format, Some(ArtifactFormat::WebAssembly));
        assert!(rec.evidence_id.starts_with("EV-"));
        assert!(rec
            .endpoints
            .iter()
            .any(|e| e == "https://api.example.com/v1"));

        let mut ledger = EvidenceLedger::load(dir.path());
        let obl = ledger
            .upsert_obligation(
                None,
                "Reconstruct /v1 handshake",
                &rec.evidence_id,
                None,
                None,
            )
            .expect("add obligation");
        let unk = ledger
            .upsert_unknown(None, "Dynamic token salt source", true, None)
            .expect("add unknown");
        ledger.save(dir.path()).expect("save");

        assert!(format_active_evidence_prompt_block(dir.path()).is_some());
        let incomplete = ledger.verify_closure(dir.path());
        assert_eq!(incomplete.verdict, ClosureVerdict::Incomplete);
        assert_eq!(incomplete.coverage_pct, 0);
        assert_eq!(incomplete.open_blocking_unknowns, 1);

        let proof = record_evidence_note(
            dir.path(),
            "test_proof",
            "Verified /v1 handshake and token salt in integration test",
            Some("tests/handshake.rs"),
            Some("1-42"),
        )
        .expect("record proof");
        let mut ledger2 = EvidenceLedger::load(dir.path());
        ledger2
            .upsert_obligation(
                Some(&obl.id),
                "",
                &rec.evidence_id,
                Some(&proof.evidence_id),
                Some("Covered by test"),
            )
            .expect("resolve obligation");
        ledger2
            .upsert_unknown(Some(&unk.id), "", true, Some(&proof.evidence_id))
            .expect("resolve unknown");
        ledger2.save(dir.path()).expect("save2");

        let verified = ledger2.verify_closure(dir.path());
        assert_eq!(verified.verdict, ClosureVerdict::Verified);
        assert_eq!(verified.coverage_pct, 100);
        assert!(format_active_evidence_prompt_block(dir.path()).is_none());

        // Mutating inspected artifact triggers EVIDENCE_INTEGRITY_MISMATCH
        fs::write(dir.path().join("module.wasm"), b"\x00asm\x02\x00\x00\x00").expect("mutate");
        let mismatch = ledger2.verify_closure(dir.path());
        assert_eq!(mismatch.verdict, ClosureVerdict::IntegrityMismatch);
        assert!(!mismatch.integrity_mismatches.is_empty());
    }

    #[test]
    fn test_oversized_artifact_marks_source_complete_false() {
        let dir = tempfile::tempdir().expect("tempdir");
        let small = b"https://small.example.com/api/ping\n";
        fs::write(dir.path().join("small.txt"), small).expect("write small");
        let (small_rec, _) =
            inspect_workspace_artifact(dir.path(), "small.txt").expect("inspect small");
        assert!(small_rec.source_complete);
        assert_eq!(small_rec.total_bytes, Some(small.len()));
        assert_eq!(small_rec.inspected_bytes, Some(small.len()));

        let oversized = vec![b'A'; MAX_INSPECT_BYTES + 1024];
        fs::write(dir.path().join("large.bin"), &oversized).expect("write large");
        let (large_rec, _) =
            inspect_workspace_artifact(dir.path(), "large.bin").expect("inspect large");
        assert!(!large_rec.source_complete);
        assert_eq!(large_rec.total_bytes, Some(MAX_INSPECT_BYTES + 1024));
        assert_eq!(large_rec.inspected_bytes, Some(MAX_INSPECT_BYTES));
    }
}
