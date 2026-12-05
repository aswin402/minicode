//! Unified Virtual Context URI Namespace (`mc://`), Longest-Prefix Segment Trie Mount Table,
//! and Immutable Stable-ID Registry (`mc://id/<12hex>`).
//!
//! Unifies fragmented knowledge silos (workspace code, OKF wiki, ProjectBrain, cross-repo global
//! context, web recall, 6-category memories, MiniVault skills, and indexed past sessions) behind
//! a single trait-based virtual filesystem router with zero `if/else` prefix dispatch and zero regex.

use crate::context::budget::ccr_cache::sha256_digest;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

/// Canonical scheme prefix for all unified MiniCode context URIs.
pub const MC_SCHEME: &str = "mc://";

/// Information-density tier for progressive context loading (inspired by OpenViking L0/L1/L2).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum ContextTier {
    /// Ultra-compact abstract (~80-120 tokens) for fast directory/manifest scouting.
    #[default]
    L0,
    /// Structured overview (~800-1,800 tokens): headings, public API signatures, and relations.
    L1,
    /// Full verbatim source document or exact `#fragment` section loaded strictly on demand.
    L2,
}

impl ContextTier {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::L0 => "l0",
            Self::L1 => "l1",
            Self::L2 => "l2",
        }
    }

    /// Parses a tier token (`l0`/`abstract`, `l1`/`overview`, `l2`/`detail`/`full`) cleanly.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "l0" | "abstract" | "summary" => Some(Self::L0),
            "l1" | "overview" | "outline" => Some(Self::L1),
            "l2" | "detail" | "full" | "raw" => Some(Self::L2),
            _ => None,
        }
    }
}

/// Errors returned by URI parsing or virtual mount routing.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VfsError {
    #[error("invalid mc:// URI '{uri}': {reason}")]
    InvalidUri { uri: String, reason: String },
    #[error("path traversal rejected in URI '{0}'")]
    PathTraversal(String),
    #[error("no context mount registered for URI '{0}'")]
    Unmounted(String),
    #[error("unknown stable id '{0}'")]
    UnknownStableId(String),
}

/// Parsed, normalized `mc://` context URI (`mc://<seg1>/<seg2>...[#fragment]`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContextUri {
    segments: Vec<String>,
    fragment: Option<String>,
}

impl ContextUri {
    /// Parses and canonicalizes a `mc://` URI with strict path-traversal rejection (zero regex).
    pub fn parse(raw: &str) -> std::result::Result<Self, VfsError> {
        let trimmed = raw.trim();
        let rest = trimmed
            .strip_prefix(MC_SCHEME)
            .ok_or_else(|| VfsError::InvalidUri {
                uri: trimmed.to_string(),
                reason: "must start with 'mc://'".to_string(),
            })?;

        let (path_part, fragment) = match rest.split_once('#') {
            Some((p, f)) => {
                let frag = f.trim();
                (p, (!frag.is_empty()).then(|| frag.to_string()))
            }
            None => (rest, None),
        };

        let normalized = path_part.replace('\\', "/");
        let mut segments = Vec::new();
        for seg in normalized.split('/') {
            let s = seg.trim();
            if s.is_empty() || s == "." {
                continue;
            }
            if s == ".." || s.contains('\0') {
                return Err(VfsError::PathTraversal(trimmed.to_string()));
            }
            segments.push(s.to_string());
        }

        if segments.is_empty() {
            return Err(VfsError::InvalidUri {
                uri: trimmed.to_string(),
                reason: "missing mount segment after 'mc://'".to_string(),
            });
        }

        Ok(Self { segments, fragment })
    }

    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    #[must_use]
    pub fn fragment(&self) -> Option<&str> {
        self.fragment.as_deref()
    }

    /// Canonical path without fragment (e.g. `mc://workspace/src/main.rs`).
    #[must_use]
    pub fn canonical_path(&self) -> String {
        format!("{MC_SCHEME}{}", self.segments.join("/"))
    }

    /// Canonical URI including `#fragment` when present.
    #[must_use]
    pub fn as_uri_string(&self) -> String {
        match &self.fragment {
            Some(frag) => format!("{}#{frag}", self.canonical_path()),
            None => self.canonical_path(),
        }
    }

    /// Returns `Some(stable_id)` when this URI is an immutable `mc://id/<stable_id>` reference.
    #[must_use]
    pub fn stable_id_target(&self) -> Option<&str> {
        if self.segments.len() == 2 && self.segments[0] == "id" {
            Some(self.segments[1].as_str())
        } else {
            None
        }
    }
}

impl std::fmt::Display for ContextUri {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_uri_string())
    }
}

/// Deterministic 12-hex-character immutable entity identifier (`mc://id/<12hex>`).
///
/// Remains invariant when underlying files or wiki documents are renamed or moved via
/// [`StableIdRegistry::rebind_uri`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StableId(pub String);

impl StableId {
    /// Derives a deterministic 12-hex-character SHA-256 prefix from `seed` and optional collision `nonce`.
    #[must_use]
    pub fn derive(seed: &str, nonce: u32) -> Self {
        let mut payload = Vec::with_capacity(seed.len() + 8);
        payload.extend_from_slice(seed.as_bytes());
        if nonce > 0 {
            payload.push(0);
            payload.extend_from_slice(&nonce.to_le_bytes());
        }
        let digest = sha256_digest(&payload);
        let mut hex = String::with_capacity(12);
        for b in &digest[..6] {
            let _ = std::fmt::Write::write_fmt(&mut hex, format_args!("{b:02x}"));
        }
        Self(hex)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn as_mc_uri(&self) -> String {
        format!("{MC_SCHEME}id/{}", self.0)
    }
}

impl std::fmt::Display for StableId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Persisted bidirectional O(1) mapping between immutable [`StableId`]s and canonical `mc://` URIs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StableIdRegistry {
    id_to_uri: BTreeMap<String, String>,
    #[serde(skip)]
    uri_to_id: HashMap<String, String>,
}

impl StableIdRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads registry from disk (failing open to an empty registry if absent or corrupted).
    #[must_use]
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::new();
        };
        let mut reg: Self = serde_json::from_str(&raw).unwrap_or_default();
        reg.rebuild_reverse_index();
        reg
    }

    /// Atomically persists the registry to `path`.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, payload)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    fn rebuild_reverse_index(&mut self) {
        self.uri_to_id.clear();
        for (id, uri) in &self.id_to_uri {
            self.uri_to_id.insert(uri.clone(), id.clone());
        }
    }

    /// Returns the existing [`StableId`] for `canonical_uri` or deterministically assigns a new one
    /// (with linear collision probing so distinct URIs can never collide).
    pub fn assign_or_get(&mut self, canonical_uri: &str) -> StableId {
        if let Some(existing) = self.uri_to_id.get(canonical_uri) {
            return StableId(existing.clone());
        }
        let mut nonce = 0u32;
        loop {
            let candidate = StableId::derive(canonical_uri, nonce);
            match self.id_to_uri.get(candidate.as_str()) {
                None => {
                    self.id_to_uri
                        .insert(candidate.0.clone(), canonical_uri.to_string());
                    self.uri_to_id
                        .insert(canonical_uri.to_string(), candidate.0.clone());
                    return candidate;
                }
                Some(owner) if owner == canonical_uri => {
                    self.uri_to_id
                        .insert(canonical_uri.to_string(), candidate.0.clone());
                    return candidate;
                }
                Some(_) => {
                    nonce = nonce.saturating_add(1);
                }
            }
        }
    }

    #[must_use]
    pub fn resolve_id(&self, id: &str) -> Option<&str> {
        self.id_to_uri.get(id).map(String::as_str)
    }

    #[must_use]
    pub fn id_for_uri(&self, canonical_uri: &str) -> Option<StableId> {
        self.uri_to_id
            .get(canonical_uri)
            .map(|s| StableId(s.clone()))
    }

    /// Rebinds `old_uri` to `new_uri` while preserving the exact same [`StableId`], guaranteeing
    /// zero broken links or citations across file moves and renames.
    pub fn rebind_uri(&mut self, old_uri: &str, new_uri: &str) -> Option<StableId> {
        let id = self.uri_to_id.remove(old_uri)?;
        self.id_to_uri.insert(id.clone(), new_uri.to_string());
        self.uri_to_id.insert(new_uri.to_string(), id.clone());
        Some(StableId(id))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.id_to_uri.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.id_to_uri.is_empty()
    }

    /// Default workspace persistence path for stable ID mappings.
    #[must_use]
    pub fn workspace_registry_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("context")
            .join("stable_ids.json")
    }
}

/// Entry kind inside the virtual context filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VfsEntryKind {
    Directory,
    Document,
    Memory,
    Skill,
    Session,
}

/// Lightweight directory listing / metadata entry returned by [`ContextMount::list`] and `stat`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VfsEntry {
    pub uri: String,
    pub stable_id: Option<StableId>,
    pub name: String,
    pub kind: VfsEntryKind,
    pub l0_abstract: String,
    pub estimated_tokens: usize,
    pub content_hash: Option<String>,
}

/// Tiered read payload returned by [`ContextMount::read`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VfsReadResult {
    pub uri: String,
    pub stable_id: Option<StableId>,
    pub tier: ContextTier,
    pub content: String,
    pub estimated_tokens: usize,
    pub has_deeper_tier: bool,
    pub content_hash: Option<String>,
}

/// Ranked candidate hit returned by [`ContextMount::search`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VfsSearchHit {
    pub uri: String,
    pub stable_id: Option<StableId>,
    pub store: String,
    pub title: String,
    pub l0_abstract: String,
    pub score: f32,
    pub kind: VfsEntryKind,
}

/// Trait implemented by every storage backend mounted into [`ContextVfsRouter`].
pub trait ContextMount: Send + Sync {
    /// Canonical mount prefix without `mc://` (e.g. `"workspace"`, `"global"`, `"global/web"`).
    fn mount_prefix(&self) -> &str;

    /// Lists direct children under `rel_path` (`""` for mount root).
    fn list(&self, rel_path: &str) -> Vec<VfsEntry>;

    /// Returns metadata for a single node at `rel_path`.
    fn stat(&self, rel_path: &str) -> Option<VfsEntry>;

    /// Reads content at the requested progressive disclosure [`ContextTier`] (and optional `#fragment`).
    fn read(
        &self,
        rel_path: &str,
        tier: ContextTier,
        fragment: Option<&str>,
    ) -> Option<VfsReadResult>;

    /// Searches this mount and returns ranked [`VfsSearchHit`] candidates.
    fn search(&self, query: &str, limit: usize) -> Vec<VfsSearchHit>;
}

/// Node in the segment radix trie providing $O(\text{depth})$ longest-prefix mount dispatch.
#[derive(Default)]
struct MountTrieNode {
    children: BTreeMap<String, MountTrieNode>,
    mount: Option<Arc<dyn ContextMount>>,
}

/// Unified Virtual Context Filesystem Router dispatching `mc://` URIs via a longest-prefix
/// segment radix trie and resolving `mc://id/<12hex>` aliases in $O(1)$ time.
pub struct ContextVfsRouter {
    root: MountTrieNode,
    mounts: Vec<Arc<dyn ContextMount>>,
    ids: StableIdRegistry,
}

impl Default for ContextVfsRouter {
    fn default() -> Self {
        Self::new(StableIdRegistry::new())
    }
}

impl ContextVfsRouter {
    #[must_use]
    pub fn new(ids: StableIdRegistry) -> Self {
        Self {
            root: MountTrieNode::default(),
            mounts: Vec::new(),
            ids,
        }
    }

    /// Registers a [`ContextMount`] at its declared `mount_prefix()` inside the segment radix trie.
    pub fn register_mount(&mut self, mount: Arc<dyn ContextMount>) {
        let prefix = mount.mount_prefix().trim().trim_matches('/');
        let mut cursor = &mut self.root;
        for seg in prefix.split('/').filter(|s| !s.is_empty()) {
            cursor = cursor.children.entry(seg.to_string()).or_default();
        }
        cursor.mount = Some(Arc::clone(&mount));
        self.mounts.push(mount);
    }

    /// Lists top-level registered mount prefixes.
    #[must_use]
    pub fn mount_prefixes(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .mounts
            .iter()
            .map(|m| format!("{MC_SCHEME}{}", m.mount_prefix().trim_matches('/')))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    #[must_use]
    pub fn registry(&self) -> &StableIdRegistry {
        &self.ids
    }

    pub fn registry_mut(&mut self) -> &mut StableIdRegistry {
        &mut self.ids
    }

    /// Resolves `mc://id/<stable_id>` indirections to their current canonical [`ContextUri`].
    pub fn resolve_uri(&self, raw_uri: &str) -> std::result::Result<ContextUri, VfsError> {
        let parsed = ContextUri::parse(raw_uri)?;
        if let Some(id) = parsed.stable_id_target() {
            let target = self
                .ids
                .resolve_id(id)
                .ok_or_else(|| VfsError::UnknownStableId(id.to_string()))?;
            let mut resolved = ContextUri::parse(target)?;
            if resolved.fragment.is_none() {
                resolved.fragment = parsed.fragment;
            }
            return Ok(resolved);
        }
        Ok(parsed)
    }

    /// Longest-prefix segment trie lookup returning `(mount, relative_subpath)`.
    fn match_mount<'a>(&'a self, uri: &ContextUri) -> Option<(&'a Arc<dyn ContextMount>, String)> {
        let mut cursor = &self.root;
        let mut best: Option<(&Arc<dyn ContextMount>, usize)> = None;

        for (idx, seg) in uri.segments().iter().enumerate() {
            let Some(next) = cursor.children.get(seg) else {
                break;
            };
            cursor = next;
            if let Some(ref m) = cursor.mount {
                best = Some((m, idx + 1));
            }
        }

        best.map(|(mount, consumed)| {
            let rel = if consumed >= uri.segments().len() {
                String::new()
            } else {
                uri.segments()[consumed..].join("/")
            };
            (mount, rel)
        })
    }

    /// Lists entries under `raw_uri` (or lists all root mounts when `raw_uri` is `"mc://"` or empty).
    pub fn list(&mut self, raw_uri: &str) -> std::result::Result<Vec<VfsEntry>, VfsError> {
        let trimmed = raw_uri.trim();
        if trimmed.is_empty() || trimmed == MC_SCHEME || trimmed == "mc:" {
            let mut root_entries = Vec::with_capacity(self.mounts.len());
            for mount in &self.mounts {
                let prefix = mount.mount_prefix().trim_matches('/');
                let uri = format!("{MC_SCHEME}{prefix}");
                let sid = self.ids.assign_or_get(&uri);
                root_entries.push(VfsEntry {
                    uri,
                    stable_id: Some(sid),
                    name: prefix.to_string(),
                    kind: VfsEntryKind::Directory,
                    l0_abstract: format!("Mounted context namespace '{prefix}'"),
                    estimated_tokens: 16,
                    content_hash: None,
                });
            }
            root_entries.sort_by(|a, b| a.uri.cmp(&b.uri));
            return Ok(root_entries);
        }

        let uri = self.resolve_uri(trimmed)?;
        let (mount, rel) = self
            .match_mount(&uri)
            .ok_or_else(|| VfsError::Unmounted(uri.as_uri_string()))?;
        let mut entries = mount.list(&rel);
        for entry in &mut entries {
            if entry.stable_id.is_none() {
                entry.stable_id = Some(self.ids.assign_or_get(&entry.uri));
            }
        }
        Ok(entries)
    }

    /// Reads content at `raw_uri` using progressive disclosure tier `L0` / `L1` / `L2`.
    pub fn read(
        &mut self,
        raw_uri: &str,
        tier: ContextTier,
    ) -> std::result::Result<Option<VfsReadResult>, VfsError> {
        let uri = self.resolve_uri(raw_uri)?;
        let (mount, rel) = self
            .match_mount(&uri)
            .ok_or_else(|| VfsError::Unmounted(uri.as_uri_string()))?;
        let mut result = mount.read(&rel, tier, uri.fragment());
        if let Some(ref mut r) = result {
            if r.stable_id.is_none() {
                r.stable_id = Some(self.ids.assign_or_get(&r.uri));
            }
        }
        Ok(result)
    }

    /// Queries metadata for a single `mc://` URI.
    pub fn stat(&mut self, raw_uri: &str) -> std::result::Result<Option<VfsEntry>, VfsError> {
        let uri = self.resolve_uri(raw_uri)?;
        let (mount, rel) = self
            .match_mount(&uri)
            .ok_or_else(|| VfsError::Unmounted(uri.as_uri_string()))?;
        let mut entry = mount.stat(&rel);
        if let Some(ref mut e) = entry {
            if e.stable_id.is_none() {
                e.stable_id = Some(self.ids.assign_or_get(&e.uri));
            }
        }
        Ok(entry)
    }

    /// Searches across either all registered mounts or a single scoped `scope_uri` subtree.
    pub fn search(
        &mut self,
        query: &str,
        scope_uri: Option<&str>,
        limit: usize,
    ) -> std::result::Result<Vec<VfsSearchHit>, VfsError> {
        let mut hits = Vec::new();
        if let Some(scope) = scope_uri.filter(|s| !s.trim().is_empty()) {
            let uri = self.resolve_uri(scope)?;
            let (mount, _rel) = self
                .match_mount(&uri)
                .ok_or_else(|| VfsError::Unmounted(uri.as_uri_string()))?;
            let scope_prefix = uri.canonical_path();
            for hit in mount.search(query, limit.saturating_mul(2).max(4)) {
                if hit.uri == scope_prefix || hit.uri.starts_with(&format!("{scope_prefix}/")) {
                    hits.push(hit);
                }
            }
        } else {
            for mount in &self.mounts {
                hits.extend(mount.search(query, limit.max(4)));
            }
        }

        for hit in &mut hits {
            if hit.stable_id.is_none() {
                hit.stable_id = Some(self.ids.assign_or_get(&hit.uri));
            }
        }
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.uri.cmp(&b.uri))
        });
        hits.truncate(limit);
        Ok(hits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockMount {
        prefix: String,
        body: String,
    }

    impl ContextMount for MockMount {
        fn mount_prefix(&self) -> &str {
            &self.prefix
        }

        fn list(&self, rel_path: &str) -> Vec<VfsEntry> {
            vec![VfsEntry {
                uri: if rel_path.is_empty() {
                    format!("{MC_SCHEME}{}/item", self.prefix)
                } else {
                    format!("{MC_SCHEME}{}/{rel_path}/item", self.prefix)
                },
                stable_id: None,
                name: "item".to_string(),
                kind: VfsEntryKind::Document,
                l0_abstract: self.body.clone(),
                estimated_tokens: 12,
                content_hash: None,
            }]
        }

        fn stat(&self, rel_path: &str) -> Option<VfsEntry> {
            Some(VfsEntry {
                uri: format!("{MC_SCHEME}{}/{rel_path}", self.prefix),
                stable_id: None,
                name: rel_path.to_string(),
                kind: VfsEntryKind::Document,
                l0_abstract: self.body.clone(),
                estimated_tokens: 12,
                content_hash: None,
            })
        }

        fn read(
            &self,
            rel_path: &str,
            tier: ContextTier,
            fragment: Option<&str>,
        ) -> Option<VfsReadResult> {
            Some(VfsReadResult {
                uri: format!("{MC_SCHEME}{}/{rel_path}", self.prefix),
                stable_id: None,
                tier,
                content: format!("{}:{}:{}:{:?}", self.prefix, rel_path, self.body, fragment),
                estimated_tokens: 10,
                has_deeper_tier: tier != ContextTier::L2,
                content_hash: None,
            })
        }

        fn search(&self, _query: &str, _limit: usize) -> Vec<VfsSearchHit> {
            vec![VfsSearchHit {
                uri: format!("{MC_SCHEME}{}/doc", self.prefix),
                stable_id: None,
                store: self.prefix.clone(),
                title: self.body.clone(),
                l0_abstract: self.body.clone(),
                score: 0.9,
                kind: VfsEntryKind::Document,
            }]
        }
    }

    #[test]
    fn test_uri_parse_normalizes_and_rejects_traversal() {
        let u = ContextUri::parse("mc://workspace/src\\ui//brand.rs#Wave").expect("valid uri");
        assert_eq!(u.canonical_path(), "mc://workspace/src/ui/brand.rs");
        assert_eq!(u.fragment(), Some("Wave"));
        assert_eq!(
            ContextUri::parse("mc://workspace/../etc/passwd"),
            Err(VfsError::PathTraversal(
                "mc://workspace/../etc/passwd".to_string()
            ))
        );
        assert!(matches!(
            ContextUri::parse("http://example.com"),
            Err(VfsError::InvalidUri { .. })
        ));
    }

    #[test]
    fn test_longest_prefix_trie_routes_nested_mount_and_stable_id_survives_rename() {
        let mut reg = StableIdRegistry::new();
        let orig_id = reg.assign_or_get("mc://global/specs/old_auth.md");
        let rebound = reg
            .rebind_uri(
                "mc://global/specs/old_auth.md",
                "mc://global/specs/auth_v2.md",
            )
            .expect("rebind succeeds");
        assert_eq!(orig_id, rebound);
        assert_eq!(
            reg.resolve_id(orig_id.as_str()),
            Some("mc://global/specs/auth_v2.md")
        );

        let mut router = ContextVfsRouter::new(reg);
        router.register_mount(Arc::new(MockMount {
            prefix: "global".to_string(),
            body: "global-docs".to_string(),
        }));
        router.register_mount(Arc::new(MockMount {
            prefix: "global/web".to_string(),
            body: "web-recall".to_string(),
        }));

        // Nested prefix `global/web` wins over `global` via radix trie longest-prefix match
        let web_read = router
            .read("mc://global/web/rust-lang", ContextTier::L1)
            .expect("route")
            .expect("payload");
        assert!(web_read
            .content
            .starts_with("global/web:rust-lang:web-recall"));

        // Immutable stable ID resolves transparently to renamed URI
        let id_uri = format!("{}#TokenFlow", orig_id.as_mc_uri());
        let doc_read = router
            .read(&id_uri, ContextTier::L0)
            .expect("route by stable id")
            .expect("payload");
        assert_eq!(doc_read.uri, "mc://global/specs/auth_v2.md");
        assert!(doc_read.content.contains("Some(\"TokenFlow\")"));
    }
}
