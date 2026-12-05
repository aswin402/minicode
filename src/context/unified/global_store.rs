//! Cross-Project Global Context Library (`~/.config/minicode/context/` -> `mc://global/`),
//! Drift-Aware Structural Manifest (`manifest.json`), and Web Recall Mount (`mc://global/web/`).
//!
//! Inspired by `0xranx/OpenContext` while eliminating slash commands and external database daemons:
//! - Stores plain, human-editable Markdown / OKF v0.2 documents globally across repositories.
//! - Maintains a hash-verified `manifest.json` with automatic out-of-band drift detection AND
//!   content-hash rename tracking (so even external `mv` commands preserve immutable [`StableId`]s).
//! - Uses BM25F + privacy-preserving repo-fingerprint affinity + adaptive z-score gating so the
//!   orchestrator autonomously injects only high-signal L0 abstracts without noise pollution.
//! - Mounts [`RecallStore`] at `mc://global/web/` so fetched web documentation joins the exact
//!   same `mc://` L0/L1/L2 pipeline.

use crate::context::ast::repomap::RepoMapExtractor;
use crate::context::doc_tree::{drilldown_markdown_section, parse_markdown_doc_tree};
use crate::context::okf::{trust_tier, OkfDocument};
use crate::context::search::lexical::{score_bm25f_batch, sniff_utf8_text_bytes, Bm25FieldDoc};
use crate::context::search::recall::RecallStore;
use crate::context::unified::tiers::{
    estimate_tokens, merkle_hash_bytes, summarize_file_content, textrank_extract, L0_MAX_CHARS,
};
use crate::context::unified::vfs::{
    ContextMount, ContextTier, StableId, StableIdRegistry, VfsEntry, VfsEntryKind, VfsReadResult,
    VfsSearchHit, MC_SCHEME,
};
use chrono::Utc;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Declarative OKF trust-tier multiplicative prior (consistent with `fusion.rs`).
const TRUST_PRIOR: &[(&str, f32)] = &[
    ("human-reviewed", 1.25),
    ("machine-confirmed", 1.12),
    ("unverified", 1.00),
];

/// Privacy-preserving 12-hex repository fingerprint (never stores raw local user paths in global manifests).
#[must_use]
pub fn repo_fingerprint(workspace_root: &Path) -> String {
    let canonical =
        fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
    let seed = canonical.to_string_lossy();
    let hash = merkle_hash_bytes(seed.as_bytes());
    hash.chars().take(12).collect()
}

/// Single document entry persisted inside the global structural `manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GlobalDocEntry {
    pub rel_path: String,
    pub uri: String,
    pub stable_id: StableId,
    pub title: String,
    pub l0_abstract: String,
    pub l1_overview: String,
    pub content_hash: String,
    pub raw_tokens: usize,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub linked_repos: Vec<String>,
    #[serde(default)]
    pub wikilinks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okf_trust_tier: Option<String>,
    pub updated_at: String,
}

/// Persisted structural manifest of the global cross-project context store.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlobalContextManifest {
    pub version: u32,
    pub updated_at: String,
    pub docs: BTreeMap<String, GlobalDocEntry>,
}

/// Automatic drift detection summary returned by [`GlobalContextStore::sync_and_detect_drift`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DriftReport {
    pub added: Vec<String>,
    pub modified: Vec<String>,
    /// `(old_rel_path, new_rel_path, preserved_stable_id)` detected via identical content hash.
    pub moved: Vec<(String, String, StableId)>,
    pub removed: Vec<String>,
    pub unchanged: usize,
}

impl DriftReport {
    #[must_use]
    pub fn has_changes(&self) -> bool {
        !self.added.is_empty()
            || !self.modified.is_empty()
            || !self.moved.is_empty()
            || !self.removed.is_empty()
    }
}

/// Cross-project global knowledge library persisted under `~/.config/minicode/context/`.
#[derive(Debug, Clone)]
pub struct GlobalContextStore {
    root_dir: PathBuf,
}

impl GlobalContextStore {
    /// Opens the default global store at `~/.config/minicode/context/` (falls back cleanly to
    /// `.minicode/global_context` if no home/config directory exists).
    #[must_use]
    pub fn default_global() -> Self {
        let base = dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("minicode")
            .join("context");
        Self { root_dir: base }
    }

    /// Opens a global context store rooted at an explicit directory (ideal for tests or custom roots).
    #[must_use]
    pub fn at_dir(root_dir: &Path) -> Self {
        Self {
            root_dir: root_dir.to_path_buf(),
        }
    }

    #[must_use]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    #[must_use]
    pub fn docs_dir(&self) -> PathBuf {
        self.root_dir.join("docs")
    }

    #[must_use]
    pub fn manifest_path(&self) -> PathBuf {
        self.root_dir.join("manifest.json")
    }

    #[must_use]
    pub fn stable_ids_path(&self) -> PathBuf {
        self.root_dir.join("stable_ids.json")
    }

    #[must_use]
    pub fn load_manifest(&self) -> GlobalContextManifest {
        let Ok(raw) = fs::read_to_string(self.manifest_path()) else {
            return GlobalContextManifest {
                version: 1,
                updated_at: Utc::now().to_rfc3339(),
                docs: BTreeMap::new(),
            };
        };
        serde_json::from_str(&raw).unwrap_or_else(|_| GlobalContextManifest {
            version: 1,
            updated_at: Utc::now().to_rfc3339(),
            docs: BTreeMap::new(),
        })
    }

    pub fn save_manifest(&self, manifest: &GlobalContextManifest) -> std::io::Result<()> {
        fs::create_dir_all(&self.root_dir)?;
        let payload = serde_json::to_string_pretty(manifest)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = self.manifest_path().with_extension("json.tmp");
        fs::write(&tmp, payload)?;
        fs::rename(&tmp, self.manifest_path())?;
        Ok(())
    }

    /// Creates or updates a cross-project global document (e.g. `architecture/auth_spec.md`),
    /// attaches optional tags and workspace repo affinity, and updates `manifest.json` + stable IDs.
    pub fn upsert_doc(
        &self,
        rel_path: &str,
        content: &str,
        tags: &[String],
        repo_fp: Option<&str>,
    ) -> std::io::Result<GlobalDocEntry> {
        let norm = normalize_doc_rel_path(rel_path).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid global doc path")
        })?;
        let abs = self.docs_dir().join(&norm);
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&abs, content)?;

        let mut manifest = self.load_manifest();
        let mut ids = StableIdRegistry::load(&self.stable_ids_path());
        let extractor = RepoMapExtractor::new();
        let entry = build_doc_entry(
            &norm,
            content.as_bytes(),
            &extractor,
            manifest.docs.get(&norm),
            &mut ids,
            tags,
            repo_fp,
        );
        manifest.docs.insert(norm, entry.clone());
        manifest.version = 1;
        manifest.updated_at = Utc::now().to_rfc3339();
        self.save_manifest(&manifest)?;
        ids.save(&self.stable_ids_path())?;
        Ok(entry)
    }

    /// Scans `docs/` against `manifest.json`, detecting added/modified/removed files AND
    /// out-of-band file moves via identical content hash so [`StableId`]s stay invariant.
    pub fn sync_and_detect_drift(&self) -> (GlobalContextManifest, DriftReport) {
        let mut manifest = self.load_manifest();
        let mut ids = StableIdRegistry::load(&self.stable_ids_path());
        let mut report = DriftReport::default();

        let docs_root = self.docs_dir();
        if !docs_root.exists() {
            return (manifest, report);
        }

        // 1. Collect all live files on disk + their Merkle content hashes
        let mut live_files: BTreeMap<String, (Vec<u8>, String)> = BTreeMap::new();
        let walker = WalkBuilder::new(&docs_root)
            .hidden(true)
            .git_ignore(false)
            .build();
        for dent in walker.flatten() {
            if !dent.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(rel) = dent.path().strip_prefix(&docs_root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.is_empty() {
                continue;
            }
            let Ok(bytes) = fs::read(dent.path()) else {
                continue;
            };
            if !sniff_utf8_text_bytes(&bytes) {
                continue;
            }
            let hash = merkle_hash_bytes(&bytes);
            live_files.insert(rel_str, (bytes, hash));
        }

        // 2. Identify disappeared entries indexed by content_hash for rename detection
        let mut missing_by_hash: HashMap<String, Vec<GlobalDocEntry>> = HashMap::new();
        let mut vanished_paths: Vec<String> = Vec::new();
        for (path, entry) in &manifest.docs {
            if !live_files.contains_key(path) {
                vanished_paths.push(path.clone());
                missing_by_hash
                    .entry(entry.content_hash.clone())
                    .or_default()
                    .push(entry.clone());
            }
        }

        let extractor = RepoMapExtractor::new();
        let mut moved_old_paths: BTreeSet<String> = BTreeSet::new();
        let mut next_docs: BTreeMap<String, GlobalDocEntry> = BTreeMap::new();

        for (rel_path, (bytes, hash)) in &live_files {
            if let Some(existing) = manifest.docs.get(rel_path) {
                if existing.content_hash == *hash {
                    report.unchanged += 1;
                    next_docs.insert(rel_path.clone(), existing.clone());
                } else {
                    let updated = build_doc_entry(
                        rel_path,
                        bytes,
                        &extractor,
                        Some(existing),
                        &mut ids,
                        &[],
                        None,
                    );
                    report.modified.push(rel_path.clone());
                    next_docs.insert(rel_path.clone(), updated);
                }
            } else if let Some(moved_from) = missing_by_hash.get_mut(hash).and_then(Vec::pop) {
                // Out-of-band rename/move detected via cryptographic content hash!
                let new_uri = format!("{MC_SCHEME}global/{rel_path}");
                let _ = ids.rebind_uri(&moved_from.uri, &new_uri);
                let mut relocated = moved_from.clone();
                relocated.rel_path = rel_path.clone();
                relocated.uri = new_uri;
                relocated.updated_at = Utc::now().to_rfc3339();
                moved_old_paths.insert(moved_from.rel_path.clone());
                report.moved.push((
                    moved_from.rel_path,
                    rel_path.clone(),
                    relocated.stable_id.clone(),
                ));
                next_docs.insert(rel_path.clone(), relocated);
            } else {
                let added = build_doc_entry(rel_path, bytes, &extractor, None, &mut ids, &[], None);
                report.added.push(rel_path.clone());
                next_docs.insert(rel_path.clone(), added);
            }
        }

        for old_path in vanished_paths {
            if !moved_old_paths.contains(&old_path) {
                report.removed.push(old_path);
            }
        }

        manifest.docs = next_docs;
        manifest.version = 1;
        if report.has_changes() {
            manifest.updated_at = Utc::now().to_rfc3339();
            let _ = self.save_manifest(&manifest);
            let _ = ids.save(&self.stable_ids_path());
        }
        (manifest, report)
    }

    /// Autonomously selects high-signal global L0 context entries for a prompt using
    /// BM25F + repo-fingerprint affinity + OKF trust prior + adaptive statistical z-score gating.
    #[must_use]
    pub fn select_for_prompt(
        &self,
        query: &str,
        repo_fp: Option<&str>,
        max_items: usize,
    ) -> Vec<(GlobalDocEntry, f32)> {
        if query.trim().is_empty() || max_items == 0 {
            return Vec::new();
        }
        let (manifest, _) = self.sync_and_detect_drift();
        let entries: Vec<&GlobalDocEntry> = manifest.docs.values().collect();
        if entries.is_empty() {
            return Vec::new();
        }

        let tag_strings: Vec<String> = entries.iter().map(|e| e.tags.join(" ")).collect();
        let field_vecs: Vec<[(&str, f32); 4]> = entries
            .iter()
            .zip(&tag_strings)
            .map(|(e, tags)| {
                [
                    (e.title.as_str(), 3.0),
                    (tags.as_str(), 2.5),
                    (e.l0_abstract.as_str(), 2.0),
                    (e.l1_overview.as_str(), 1.0),
                ]
            })
            .collect();
        let docs: Vec<Bm25FieldDoc<'_>> = field_vecs
            .iter()
            .map(|f| Bm25FieldDoc {
                fields: f.as_slice(),
            })
            .collect();
        let bm25_scores = score_bm25f_batch(query, &docs);

        let scored: Vec<(&GlobalDocEntry, f32)> = entries
            .into_iter()
            .zip(bm25_scores)
            .map(|(entry, base)| {
                let repo_boost =
                    if repo_fp.is_some_and(|fp| entry.linked_repos.iter().any(|r| r == fp)) {
                        1.25
                    } else {
                        1.0
                    };
                let trust_boost = entry
                    .okf_trust_tier
                    .as_deref()
                    .and_then(|tier| {
                        TRUST_PRIOR
                            .iter()
                            .find(|&&(k, _)| k == tier)
                            .map(|&(_, v)| v)
                    })
                    .unwrap_or(1.0);
                (entry, base * repo_boost * trust_boost)
            })
            .collect();

        // Adaptive statistical gate: compute mean & std over corpus scores so unrelated prompts
        // yield zero false-positive injections without hardcoded keyword filters.
        let n = scored.len() as f32;
        let mean = scored.iter().map(|(_, s)| *s).sum::<f32>() / n;
        let variance = scored
            .iter()
            .map(|(_, s)| {
                let d = *s - mean;
                d * d
            })
            .sum::<f32>()
            / n;
        let std_dev = variance.sqrt();
        let dynamic_floor = if scored.len() >= 4 {
            (mean + 0.75 * std_dev).max(0.45)
        } else {
            0.45
        };

        let mut selected: Vec<(GlobalDocEntry, f32)> = scored
            .into_iter()
            .filter(|(_, s)| *s >= dynamic_floor)
            .map(|(e, s)| (e.clone(), s))
            .collect();
        selected.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.rel_path.cmp(&b.0.rel_path))
        });
        selected.truncate(max_items);
        selected
    }

    /// Renders a compact structural folder manifest table suitable for L1 directory overview.
    #[must_use]
    pub fn render_manifest_overview(&self, rel_prefix: &str) -> String {
        let (manifest, drift) = self.sync_and_detect_drift();
        let prefix = rel_prefix.trim_matches('/');
        let filtered: Vec<&GlobalDocEntry> = manifest
            .docs
            .values()
            .filter(|d| {
                prefix.is_empty()
                    || d.rel_path == prefix
                    || d.rel_path.starts_with(&format!("{prefix}/"))
            })
            .collect();

        let mut out = String::new();
        let scope = if prefix.is_empty() {
            "mc://global".to_string()
        } else {
            format!("mc://global/{prefix}")
        };
        let _ = writeln!(
            out,
            "# Global Context Manifest ({scope} — {} docs, drift: +{} ~{} →{} -{})",
            filtered.len(),
            drift.added.len(),
            drift.modified.len(),
            drift.moved.len(),
            drift.removed.len()
        );
        for doc in filtered {
            let _ = writeln!(
                out,
                "- `{}` [id: `{}` | ~{} tok] — {}",
                doc.uri, doc.stable_id, doc.raw_tokens, doc.l0_abstract
            );
        }
        out
    }
}

fn normalize_doc_rel_path(raw: &str) -> Option<String> {
    let norm = raw.trim().replace('\\', "/");
    let mut segs = Vec::new();
    for seg in norm.split('/') {
        let s = seg.trim();
        if s.is_empty() || s == "." {
            continue;
        }
        if s == ".." || s.contains('\0') {
            return None;
        }
        segs.push(s);
    }
    if segs.is_empty() {
        return None;
    }
    Some(segs.join("/"))
}

fn build_doc_entry(
    rel_path: &str,
    bytes: &[u8],
    extractor: &RepoMapExtractor,
    previous: Option<&GlobalDocEntry>,
    ids: &mut StableIdRegistry,
    extra_tags: &[String],
    repo_fp: Option<&str>,
) -> GlobalDocEntry {
    let uri = format!("{MC_SCHEME}global/{rel_path}");
    let stable_id = previous
        .map(|p| p.stable_id.clone())
        .unwrap_or_else(|| ids.assign_or_get(&uri));
    let content = String::from_utf8_lossy(bytes);
    let content_hash = merkle_hash_bytes(bytes);
    let (l0_abstract, l1_overview) = summarize_file_content(rel_path, &content, extractor);
    let doc_tree = parse_markdown_doc_tree(&content);
    let title = doc_tree
        .sections
        .first()
        .map(|s| s.title.clone())
        .unwrap_or_else(|| rel_path.rsplit('/').next().unwrap_or(rel_path).to_string());
    let okf_trust = OkfDocument::parse(&content)
        .ok()
        .and_then(|(fm_opt, _)| fm_opt.as_ref().map(|fm| trust_tier(fm).to_string()));

    let mut tag_set: BTreeSet<String> = previous
        .map(|p| p.tags.iter().cloned().collect())
        .unwrap_or_default();
    for t in extra_tags {
        let cleaned = t.trim().to_ascii_lowercase();
        if !cleaned.is_empty() {
            tag_set.insert(cleaned);
        }
    }
    let mut repo_set: BTreeSet<String> = previous
        .map(|p| p.linked_repos.iter().cloned().collect())
        .unwrap_or_default();
    if let Some(fp) = repo_fp.filter(|s| !s.is_empty()) {
        repo_set.insert(fp.to_string());
    }

    GlobalDocEntry {
        rel_path: rel_path.to_string(),
        uri,
        stable_id,
        title,
        l0_abstract,
        l1_overview,
        content_hash,
        raw_tokens: estimate_tokens(&content),
        tags: tag_set.into_iter().collect(),
        linked_repos: repo_set.into_iter().collect(),
        wikilinks: doc_tree.wikilinks,
        okf_trust_tier: okf_trust,
        updated_at: Utc::now().to_rfc3339(),
    }
}

/// [`ContextMount`] mounting [`GlobalContextStore`] at `mc://global`.
pub struct GlobalContextMount {
    store: GlobalContextStore,
    repo_fp: Option<String>,
}

impl GlobalContextMount {
    #[must_use]
    pub fn new(store: GlobalContextStore, workspace_root: Option<&Path>) -> Self {
        Self {
            store,
            repo_fp: workspace_root.map(repo_fingerprint),
        }
    }
}

impl ContextMount for GlobalContextMount {
    fn mount_prefix(&self) -> &str {
        "global"
    }

    fn list(&self, rel_path: &str) -> Vec<VfsEntry> {
        let (manifest, _) = self.store.sync_and_detect_drift();
        let prefix = rel_path.trim_matches('/');
        let mut dirs: BTreeSet<String> = BTreeSet::new();
        let mut entries: Vec<VfsEntry> = Vec::new();

        for doc in manifest.docs.values() {
            let remainder = if prefix.is_empty() {
                doc.rel_path.as_str()
            } else if let Some(rest) = doc.rel_path.strip_prefix(&format!("{prefix}/")) {
                rest
            } else {
                continue;
            };
            if let Some((subdir, _)) = remainder.split_once('/') {
                dirs.insert(subdir.to_string());
            } else {
                entries.push(VfsEntry {
                    uri: doc.uri.clone(),
                    stable_id: Some(doc.stable_id.clone()),
                    name: remainder.to_string(),
                    kind: VfsEntryKind::Document,
                    l0_abstract: doc.l0_abstract.clone(),
                    estimated_tokens: doc.raw_tokens,
                    content_hash: Some(doc.content_hash.clone()),
                });
            }
        }

        for dir in dirs {
            let dir_rel = if prefix.is_empty() {
                dir.clone()
            } else {
                format!("{prefix}/{dir}")
            };
            let count = manifest
                .docs
                .keys()
                .filter(|k| k.starts_with(&format!("{dir_rel}/")))
                .count();
            entries.push(VfsEntry {
                uri: format!("{MC_SCHEME}global/{dir_rel}"),
                stable_id: None,
                name: dir,
                kind: VfsEntryKind::Directory,
                l0_abstract: format!("Global context folder ({count} docs)"),
                estimated_tokens: count * 120,
                content_hash: None,
            });
        }
        entries.sort_by(|a, b| a.uri.cmp(&b.uri));
        entries
    }

    fn stat(&self, rel_path: &str) -> Option<VfsEntry> {
        let (manifest, _) = self.store.sync_and_detect_drift();
        let key = rel_path.trim_matches('/');
        if let Some(doc) = manifest.docs.get(key) {
            return Some(VfsEntry {
                uri: doc.uri.clone(),
                stable_id: Some(doc.stable_id.clone()),
                name: doc.title.clone(),
                kind: VfsEntryKind::Document,
                l0_abstract: doc.l0_abstract.clone(),
                estimated_tokens: doc.raw_tokens,
                content_hash: Some(doc.content_hash.clone()),
            });
        }
        if key.is_empty()
            || manifest
                .docs
                .keys()
                .any(|k| k.starts_with(&format!("{key}/")))
        {
            return Some(VfsEntry {
                uri: if key.is_empty() {
                    format!("{MC_SCHEME}global")
                } else {
                    format!("{MC_SCHEME}global/{key}")
                },
                stable_id: None,
                name: if key.is_empty() {
                    "global".to_string()
                } else {
                    key.to_string()
                },
                kind: VfsEntryKind::Directory,
                l0_abstract: format!("Global context store ({} docs)", manifest.docs.len()),
                estimated_tokens: manifest.docs.values().map(|d| d.raw_tokens).sum(),
                content_hash: None,
            });
        }
        None
    }

    fn read(
        &self,
        rel_path: &str,
        tier: ContextTier,
        fragment: Option<&str>,
    ) -> Option<VfsReadResult> {
        let (manifest, _) = self.store.sync_and_detect_drift();
        let key = rel_path.trim_matches('/');
        if let Some(doc) = manifest.docs.get(key) {
            match tier {
                ContextTier::L0 => Some(VfsReadResult {
                    uri: doc.uri.clone(),
                    stable_id: Some(doc.stable_id.clone()),
                    tier: ContextTier::L0,
                    content: doc.l0_abstract.clone(),
                    estimated_tokens: estimate_tokens(&doc.l0_abstract),
                    has_deeper_tier: true,
                    content_hash: Some(doc.content_hash.clone()),
                }),
                ContextTier::L1 => Some(VfsReadResult {
                    uri: doc.uri.clone(),
                    stable_id: Some(doc.stable_id.clone()),
                    tier: ContextTier::L1,
                    content: doc.l1_overview.clone(),
                    estimated_tokens: estimate_tokens(&doc.l1_overview),
                    has_deeper_tier: true,
                    content_hash: Some(doc.content_hash.clone()),
                }),
                ContextTier::L2 => {
                    let abs = self.store.docs_dir().join(&doc.rel_path);
                    let raw = fs::read_to_string(&abs).ok()?;
                    let body = fragment
                        .and_then(|f| drilldown_markdown_section(&abs, &doc.rel_path, f))
                        .unwrap_or(raw);
                    Some(VfsReadResult {
                        uri: doc.uri.clone(),
                        stable_id: Some(doc.stable_id.clone()),
                        tier: ContextTier::L2,
                        estimated_tokens: estimate_tokens(&body),
                        content: body,
                        has_deeper_tier: false,
                        content_hash: Some(doc.content_hash.clone()),
                    })
                }
            }
        } else {
            let overview = self.store.render_manifest_overview(key);
            let uri = if key.is_empty() {
                format!("{MC_SCHEME}global")
            } else {
                format!("{MC_SCHEME}global/{key}")
            };
            let content = match tier {
                ContextTier::L0 => textrank_extract(&overview, L0_MAX_CHARS),
                ContextTier::L1 | ContextTier::L2 => overview,
            };
            Some(VfsReadResult {
                uri,
                stable_id: None,
                tier,
                estimated_tokens: estimate_tokens(&content),
                content,
                has_deeper_tier: tier == ContextTier::L0,
                content_hash: None,
            })
        }
    }

    fn search(&self, query: &str, limit: usize) -> Vec<VfsSearchHit> {
        self.store
            .select_for_prompt(query, self.repo_fp.as_deref(), limit)
            .into_iter()
            .map(|(doc, score)| VfsSearchHit {
                uri: doc.uri,
                stable_id: Some(doc.stable_id),
                store: "global".to_string(),
                title: doc.title,
                l0_abstract: doc.l0_abstract,
                score,
                kind: VfsEntryKind::Document,
            })
            .collect()
    }
}

/// [`ContextMount`] exposing [`RecallStore`] (fetched web docs) at `mc://global/web`.
pub struct RecallWebMount {
    workspace_root: PathBuf,
}

impl RecallWebMount {
    #[must_use]
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
        }
    }

    fn slug_for_url(url: &str) -> String {
        merkle_hash_bytes(url.as_bytes()).chars().take(12).collect()
    }
}

impl ContextMount for RecallWebMount {
    fn mount_prefix(&self) -> &str {
        "global/web"
    }

    fn list(&self, _rel_path: &str) -> Vec<VfsEntry> {
        let store = RecallStore::new(&self.workspace_root);
        store
            .load_all()
            .into_iter()
            .map(|doc| {
                let slug = Self::slug_for_url(&doc.url);
                let first_chunk = doc
                    .chunks
                    .first()
                    .map(|c| textrank_extract(&c.text, 220))
                    .unwrap_or_default();
                VfsEntry {
                    uri: format!("{MC_SCHEME}global/web/{slug}"),
                    stable_id: None,
                    name: doc.title,
                    kind: VfsEntryKind::Document,
                    l0_abstract: format!("{} — {}", doc.url, first_chunk),
                    estimated_tokens: doc.content_chars.div_ceil(4).max(1),
                    content_hash: Some(slug),
                }
            })
            .collect()
    }

    fn stat(&self, rel_path: &str) -> Option<VfsEntry> {
        let key = rel_path.trim_matches('/');
        self.list("")
            .into_iter()
            .find(|e| e.uri.ends_with(&format!("/{key}")) || e.content_hash.as_deref() == Some(key))
    }

    fn read(
        &self,
        rel_path: &str,
        tier: ContextTier,
        _fragment: Option<&str>,
    ) -> Option<VfsReadResult> {
        let key = rel_path.trim_matches('/');
        let store = RecallStore::new(&self.workspace_root);
        let doc = store
            .load_all()
            .into_iter()
            .find(|d| Self::slug_for_url(&d.url) == key || d.url == key)?;
        let full_body = doc
            .chunks
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let content = match tier {
            ContextTier::L0 => format!(
                "{} ({}): {}",
                doc.title,
                doc.url,
                textrank_extract(&full_body, L0_MAX_CHARS)
            ),
            ContextTier::L1 => {
                let mut out = format!(
                    "# {} ({})\nFetched: {}\n\n",
                    doc.title, doc.url, doc.fetched_at
                );
                for (i, chunk) in doc.chunks.iter().take(6).enumerate() {
                    let _ = writeln!(
                        out,
                        "- Chunk {}: {}",
                        i + 1,
                        textrank_extract(&chunk.text, 180)
                    );
                }
                out
            }
            ContextTier::L2 => full_body,
        };
        Some(VfsReadResult {
            uri: format!("{MC_SCHEME}global/web/{}", Self::slug_for_url(&doc.url)),
            stable_id: None,
            tier,
            estimated_tokens: estimate_tokens(&content),
            content,
            has_deeper_tier: tier != ContextTier::L2,
            content_hash: Some(Self::slug_for_url(&doc.url)),
        })
    }

    fn search(&self, query: &str, limit: usize) -> Vec<VfsSearchHit> {
        let store = RecallStore::new(&self.workspace_root);
        store
            .recall(query, limit)
            .into_iter()
            .map(|hit| VfsSearchHit {
                uri: format!("{MC_SCHEME}global/web/{}", Self::slug_for_url(&hit.url)),
                stable_id: None,
                store: "global/web".to_string(),
                title: hit.title,
                l0_abstract: format!("{} — {}", hit.url, hit.snippet),
                score: hit.score,
                kind: VfsEntryKind::Document,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_global_store_detects_out_of_band_rename_and_preserves_stable_id() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = GlobalContextStore::at_dir(tmp.path());
        let fp = repo_fingerprint(tmp.path());

        let created = store
            .upsert_doc(
                "architecture/old_payments.md",
                "# Payment Idempotency\n\nAll payment webhooks must enforce idempotency keys via PostgreSQL advisory locks.",
                &["payments".to_string(), "postgres".to_string()],
                Some(&fp),
            )
            .expect("upsert");

        // Simulate external shell `mv` outside minicode
        let old_abs = store.docs_dir().join("architecture/old_payments.md");
        let new_abs = store.docs_dir().join("adrs/payment_idempotency_v2.md");
        fs::create_dir_all(new_abs.parent().expect("parent")).expect("mkdir");
        fs::rename(&old_abs, &new_abs).expect("rename");

        let (manifest, drift) = store.sync_and_detect_drift();
        assert_eq!(drift.moved.len(), 1);
        assert_eq!(drift.moved[0].0, "architecture/old_payments.md");
        assert_eq!(drift.moved[0].1, "adrs/payment_idempotency_v2.md");
        assert_eq!(drift.moved[0].2, created.stable_id);

        let moved_entry = manifest
            .docs
            .get("adrs/payment_idempotency_v2.md")
            .expect("relocated entry");
        assert_eq!(moved_entry.stable_id, created.stable_id);

        // Verify adaptive prompt selection retrieves the doc on matching query and stays silent on noise
        let hits = store.select_for_prompt(
            "postgresql advisory locks payment idempotency",
            Some(&fp),
            3,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.stable_id, created.stable_id);

        let noise = store.select_for_prompt("gardening tomatoes watering schedule", Some(&fp), 3);
        assert!(noise.is_empty());
    }
}
