//! MiniVault storage, multi-tier discovery, and CRUD engine.
//!
//! Modularized into focused domain submodules under `src/vault/store_impl/`:
//! - `skill_crud.rs` — skill creation, loading/unloading, surgical patching, deletion, remote import, and manifest active-skill mutation
//! - `context_and_bundles.rs` — stack token detection, skill-to-context scoring, progressive disclosure prompt assembly, and bundle management
//! - `tests.rs` — unit tests

#[path = "store_impl/context_and_bundles.rs"]
mod context_and_bundles;
#[path = "store_impl/skill_crud.rs"]
mod skill_crud;
pub use skill_crud::SkillPatchSpec;
#[cfg(test)]
#[path = "store_impl/tests.rs"]
mod tests;

use crate::vault::builtin::get_all_builtin_skills;
use crate::vault::models::{
    parse_skill_markdown, sanitize_skill_name, GlobalGotcha, LearnedSource, Result,
    SkillFrontmatter, SkillKind, SkillScope, SourceKind, VaultError, VaultSkill,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const VAULT_INDEX_MAGIC: [u8; 8] = *b"MCVLTSIX";
const VAULT_INDEX_VERSION: u32 = 2;
const VAULT_INDEX_FILE_NAME: &str = ".vault_index.bin";

const SKILLSPECTOR_CACHE_MAGIC: [u8; 8] = *b"MCSPCK01";
const SKILLSPECTOR_CACHE_VERSION: u32 = 1;
const SKILLSPECTOR_CACHE_FILE_NAME: &str = ".skillspector_cache.bin";

type VaultIndexCacheMap = std::collections::HashMap<PathBuf, ((u64, u64, u32), VaultBinaryIndex)>;
type SkillSpectorCacheMap =
    std::collections::HashMap<PathBuf, ((u64, u64, u32), SkillSpectorBinaryCache)>;

fn vault_index_memory_cache() -> &'static std::sync::RwLock<VaultIndexCacheMap> {
    static CACHE: std::sync::OnceLock<std::sync::RwLock<VaultIndexCacheMap>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()))
}

fn skillspector_verdict_memory_cache() -> &'static std::sync::RwLock<SkillSpectorCacheMap> {
    static CACHE: std::sync::OnceLock<std::sync::RwLock<SkillSpectorCacheMap>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()))
}

/// Summary of a disk skill automatically blocked by the SkillSpector runtime quarantine gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantinedSkill {
    pub name: String,
    pub scope: SkillScope,
    pub risk_score: u8,
    pub recommendation: String,
    pub summary: String,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct SkillSpectorCacheEntry {
    content_fingerprint: u64,
    baseline_fingerprint: u64,
    safe_to_install: bool,
    risk_score: u8,
    recommendation: String,
    summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SkillSpectorBinaryCache {
    magic: [u8; 8],
    version: u32,
    entries: std::collections::HashMap<String, SkillSpectorCacheEntry>,
}

impl Default for SkillSpectorBinaryCache {
    fn default() -> Self {
        Self {
            magic: SKILLSPECTOR_CACHE_MAGIC,
            version: SKILLSPECTOR_CACHE_VERSION,
            entries: std::collections::HashMap::new(),
        }
    }
}

/// Binary index record cached in `.minicode/vault/.vault_index.bin` and
/// `~/.config/minicode/vault/.vault_index.bin` via `bincode` + `memmap2`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VaultSkillIndexEntry {
    pub file_path: String,
    pub file_size: u64,
    pub mtime_secs: u64,
    pub mtime_nanos: u32,
    pub frontmatter: SkillFrontmatter,
    pub instructions: String,
    pub raw_content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultBinaryIndex {
    magic: [u8; 8],
    version: u32,
    entries: std::collections::HashMap<String, VaultSkillIndexEntry>,
}

impl Default for VaultBinaryIndex {
    fn default() -> Self {
        Self {
            magic: VAULT_INDEX_MAGIC,
            version: VAULT_INDEX_VERSION,
            entries: std::collections::HashMap::new(),
        }
    }
}

fn inherit_omitted_frontmatter(fm: &mut SkillFrontmatter, shadowed: Option<&VaultSkill>) {
    let Some(base) = shadowed else {
        return;
    };
    if fm.globs.is_empty() && !base.frontmatter.globs.is_empty() {
        fm.globs.clone_from(&base.frontmatter.globs);
    }
    if fm.triggers.is_empty() && !base.frontmatter.triggers.is_empty() {
        fm.triggers.clone_from(&base.frontmatter.triggers);
    }
    if fm.allowed_tools.is_empty() && !base.frontmatter.allowed_tools.is_empty() {
        fm.allowed_tools.clone_from(&base.frontmatter.allowed_tools);
    }
    if fm.category.is_none() && base.frontmatter.category.is_some() {
        fm.category.clone_from(&base.frontmatter.category);
    }
    if fm.kind.is_none() && base.frontmatter.kind.is_some() {
        fm.kind.clone_from(&base.frontmatter.kind);
    }
}

fn vault_file_fingerprint(meta: &fs::Metadata) -> (u64, u64, u32) {
    let size = meta.len();
    let (secs, nanos) = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| (d.as_secs(), d.subsec_nanos()))
        .unwrap_or((0, 0));
    (size, secs, nanos)
}

fn load_mmap_vault_index(index_path: &Path) -> VaultBinaryIndex {
    let Ok(meta) = fs::metadata(index_path) else {
        return VaultBinaryIndex::default();
    };
    let fp = vault_file_fingerprint(&meta);
    if let Ok(guard) = vault_index_memory_cache().read() {
        if let Some((cached_fp, cached_idx)) = guard.get(index_path) {
            if *cached_fp == fp {
                return cached_idx.clone();
            }
        }
    }

    let Ok(file) = fs::File::open(index_path) else {
        return VaultBinaryIndex::default();
    };
    let parsed: Option<VaultBinaryIndex> =
        if let Ok(mmap) = unsafe { memmap2::MmapOptions::new().map(&file) } {
            bincode::deserialize(&mmap[..]).ok()
        } else if let Ok(bytes) = fs::read(index_path) {
            bincode::deserialize(&bytes).ok()
        } else {
            None
        };

    match parsed {
        Some(idx) if idx.magic == VAULT_INDEX_MAGIC && idx.version == VAULT_INDEX_VERSION => {
            if let Ok(mut guard) = vault_index_memory_cache().write() {
                guard.insert(index_path.to_path_buf(), (fp, idx.clone()));
            }
            idx
        }
        _ => VaultBinaryIndex::default(),
    }
}

fn save_mmap_vault_index(index_path: &Path, index: &VaultBinaryIndex) {
    let Ok(encoded) = bincode::serialize(index) else {
        return;
    };
    let Some(parent) = index_path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp_path = parent.join(format!(
        "{}.tmp.{}.{}",
        VAULT_INDEX_FILE_NAME,
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    if fs::write(&tmp_path, &encoded).is_ok() {
        if fs::rename(&tmp_path, index_path).is_ok() {
            if let Ok(meta) = fs::metadata(index_path) {
                let fp = vault_file_fingerprint(&meta);
                if let Ok(mut guard) = vault_index_memory_cache().write() {
                    guard.insert(index_path.to_path_buf(), (fp, index.clone()));
                }
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(crate::constants::FNV_PRIME);
    }
}

fn load_skillspector_cache(cache_path: &Path) -> SkillSpectorBinaryCache {
    let Ok(meta) = fs::metadata(cache_path) else {
        return SkillSpectorBinaryCache::default();
    };
    let fp = vault_file_fingerprint(&meta);
    if let Ok(guard) = skillspector_verdict_memory_cache().read() {
        if let Some((cached_fp, cached)) = guard.get(cache_path) {
            if *cached_fp == fp {
                return cached.clone();
            }
        }
    }

    let parsed: Option<SkillSpectorBinaryCache> = fs::read(cache_path)
        .ok()
        .and_then(|bytes| bincode::deserialize(&bytes).ok());

    match parsed {
        Some(cache)
            if cache.magic == SKILLSPECTOR_CACHE_MAGIC
                && cache.version == SKILLSPECTOR_CACHE_VERSION =>
        {
            if let Ok(mut guard) = skillspector_verdict_memory_cache().write() {
                guard.insert(cache_path.to_path_buf(), (fp, cache.clone()));
            }
            cache
        }
        _ => SkillSpectorBinaryCache::default(),
    }
}

fn save_skillspector_cache(cache_path: &Path, cache: &SkillSpectorBinaryCache) {
    let Ok(encoded) = bincode::serialize(cache) else {
        return;
    };
    let Some(parent) = cache_path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp_path = parent.join(format!(
        "{}.tmp.{}.{}",
        SKILLSPECTOR_CACHE_FILE_NAME,
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    if fs::write(&tmp_path, &encoded).is_ok() {
        if fs::rename(&tmp_path, cache_path).is_ok() {
            if let Ok(meta) = fs::metadata(cache_path) {
                let fp = vault_file_fingerprint(&meta);
                if let Ok(mut guard) = skillspector_verdict_memory_cache().write() {
                    guard.insert(cache_path.to_path_buf(), (fp, cache.clone()));
                }
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

fn baseline_file_fingerprint(workspace_root: &Path) -> u64 {
    let path = workspace_root
        .join(".minicode")
        .join("vault")
        .join(crate::constants::SKILLSPECTOR_BASELINE_FILE_NAME);
    let mut hash = crate::constants::FNV_OFFSET_BASIS;
    if let Ok(bytes) = fs::read(&path) {
        fnv1a_update(&mut hash, &bytes);
    }
    hash
}

fn should_runtime_scan_skill(skill: &VaultSkill) -> bool {
    if skill.scope == SkillScope::Builtin {
        return false;
    }
    // Workspace project spec docs under `minikit_docs/core/` are PRDs/specs,
    // not third-party skills. Root `DESIGN.md` / `SKILL.md` and all skill/package/runtime folders ARE scanned.
    if skill
        .frontmatter
        .kind
        .as_deref()
        .is_some_and(|k| k.eq_ignore_ascii_case("core"))
    {
        if let Some(parent_name) = skill
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|d| d.file_name())
            .and_then(|n| n.to_str())
        {
            if parent_name.eq_ignore_ascii_case("core") {
                return false;
            }
        }
    }
    true
}

fn recursive_skill_fingerprint(skill: &VaultSkill) -> u64 {
    let mut hash = crate::constants::FNV_OFFSET_BASIS;
    fnv1a_update(&mut hash, skill.name.as_bytes());
    fnv1a_update(&mut hash, b"|");
    fnv1a_update(&mut hash, skill.raw_content.as_bytes());

    let Some(ref skill_path) = skill.path else {
        return hash;
    };
    let is_folder_skill = skill_path
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"));
    let Some(skill_dir) = is_folder_skill.then(|| skill_path.parent()).flatten() else {
        return hash;
    };
    if !skill_dir.is_dir() {
        return hash;
    }

    let mut entries: Vec<PathBuf> = ignore::WalkBuilder::new(skill_dir)
        .hidden(false)
        .git_ignore(true)
        .follow_links(false)
        .max_depth(Some(crate::constants::SKILLSPECTOR_MAX_WALK_DEPTH))
        .build()
        .flatten()
        .map(|e| e.into_path())
        .filter(|p| {
            p != skill_dir
                && p != skill_path
                && !p
                    .components()
                    .any(|c| c.as_os_str() == ".git" || c.as_os_str() == ".DS_Store")
        })
        .collect();
    entries.sort();

    for entry_path in entries {
        let rel = entry_path
            .strip_prefix(skill_dir)
            .unwrap_or(&entry_path)
            .to_string_lossy();
        fnv1a_update(&mut hash, b"\x1f");
        fnv1a_update(&mut hash, rel.as_bytes());
        let Ok(sym_meta) = fs::symlink_metadata(&entry_path) else {
            continue;
        };
        if sym_meta.file_type().is_symlink() {
            fnv1a_update(&mut hash, b":SYM:");
            if let Ok(target) = fs::read_link(&entry_path) {
                fnv1a_update(&mut hash, target.to_string_lossy().as_bytes());
            }
            continue;
        }
        if sym_meta.is_file() {
            let (size, secs, nanos) = vault_file_fingerprint(&sym_meta);
            fnv1a_update(&mut hash, &size.to_le_bytes());
            fnv1a_update(&mut hash, &secs.to_le_bytes());
            fnv1a_update(&mut hash, &nanos.to_le_bytes());
            if size <= 32 * 1024 {
                if let Ok(bytes) = fs::read(&entry_path) {
                    fnv1a_update(&mut hash, &bytes);
                }
            }
        }
    }

    hash
}

fn summarize_scan_findings(report: &crate::vault::skillspector::SkillScanReport) -> String {
    report
        .findings
        .iter()
        .take(4)
        .map(|f| {
            format!(
                "[{} {}] {} ({}:{})",
                f.id,
                f.severity.as_str(),
                f.title,
                f.file,
                f.line
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Multi-tier skills vault manager for minicode.
#[derive(Debug, Clone)]
pub struct VaultStore {
    workspace_root: PathBuf,
    custom_global_vault_dir: Option<PathBuf>,
    available_tools: Option<std::collections::HashSet<String>>,
    active_tools: Option<std::collections::HashSet<String>>,
}

impl VaultStore {
    /// Creates a new `VaultStore` for the given workspace.
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            custom_global_vault_dir: None,
            available_tools: None,
            active_tools: None,
        }
    }

    /// Returns the workspace root directory managed by this `VaultStore`.
    #[must_use]
    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    /// Attaches live session tool capability sets (`available_tools` across registry + connected MCPs,
    /// and currently `active_tools` in the turn schema) so `requires_tools` and `fallback_for_tools`
    /// evaluate dynamically at runtime.
    #[must_use]
    pub fn with_tool_capabilities(
        mut self,
        available_tools: std::collections::HashSet<String>,
        active_tools: std::collections::HashSet<String>,
    ) -> Self {
        self.available_tools = Some(available_tools);
        self.active_tools = Some(active_tools);
        self
    }

    /// Sets an explicit custom directory for the global vault (used for testing or sandboxing).
    pub fn with_custom_global_vault(mut self, path: PathBuf) -> Self {
        self.custom_global_vault_dir = Some(path);
        self
    }

    /// Primary project skills directory: `.minicode/skills`
    pub fn project_skills_dir(&self) -> PathBuf {
        self.workspace_root.join(".minicode").join("skills")
    }

    /// Secondary project documentation skills directory: `minikit_docs/skills`
    pub fn project_docs_skills_dir(&self) -> PathBuf {
        self.workspace_root
            .join(crate::constants::MINIKIT_DOCS_DIR)
            .join("skills")
    }

    /// Global user vault base directory: `~/.config/minicode/vault` (or custom/env override)
    pub fn global_vault_dir(&self) -> Option<PathBuf> {
        if let Some(ref custom) = self.custom_global_vault_dir {
            return Some(custom.clone());
        }
        if let Ok(override_dir) = std::env::var("MINICODE_VAULT_DIR") {
            if !override_dir.trim().is_empty() {
                return Some(PathBuf::from(override_dir.trim()));
            }
        }
        dirs::home_dir().map(|home| {
            home.join(".config")
                .join(crate::constants::CONFIG_DIR_NAME)
                .join("vault")
        })
    }

    /// Global user skills directory: `~/.config/minicode/vault/skills`
    pub fn global_skills_dir(&self) -> Option<PathBuf> {
        self.global_vault_dir().map(|v| v.join("skills"))
    }

    /// Legacy global skills directories (`~/.config/minicode/skills`, `~/.minikit/skills`).
    pub fn legacy_global_skills_dirs(&self) -> Vec<PathBuf> {
        if self.custom_global_vault_dir.is_some() {
            return Vec::new();
        }
        let Some(home) = dirs::home_dir() else {
            return Vec::new();
        };
        vec![
            home.join(".config")
                .join(crate::constants::CONFIG_DIR_NAME)
                .join("skills"),
            home.join(".minikit").join("skills"),
        ]
    }

    /// Legacy global skills directory: `~/.config/minicode/skills`
    pub fn legacy_global_skills_dir(&self) -> Option<PathBuf> {
        self.legacy_global_skills_dirs().into_iter().next()
    }

    /// Primary project bundles directory: `.minicode/bundles`
    pub fn project_bundles_dir(&self) -> PathBuf {
        self.workspace_root.join(".minicode").join("bundles")
    }

    /// Global user bundles directory: `~/.config/minicode/vault/bundles`
    pub fn global_bundles_dir(&self) -> Option<PathBuf> {
        self.global_vault_dir().map(|v| v.join("bundles"))
    }

    /// Global learned sources file: `~/.config/minicode/vault/sources.json`
    pub fn global_sources_file(&self) -> Option<PathBuf> {
        self.global_vault_dir().map(|d| d.join("sources.json"))
    }

    /// Project-local learned sources fallback file: `.minicode/vault/sources.json`
    pub fn project_sources_file(&self) -> PathBuf {
        self.workspace_root
            .join(".minicode")
            .join("vault")
            .join("sources.json")
    }

    /// Global learned gotchas file: `~/.config/minicode/vault/gotchas.json`
    pub fn global_gotchas_file(&self) -> Option<PathBuf> {
        self.global_vault_dir().map(|d| d.join("gotchas.json"))
    }

    /// Project-local learned gotchas fallback file: `.minicode/vault/gotchas.json`
    pub fn project_gotchas_file(&self) -> PathBuf {
        self.workspace_root
            .join(".minicode")
            .join("vault")
            .join("gotchas.json")
    }

    /// Project-local deleted skills tombstone file: `.minicode/vault/deleted_skills.json`
    pub fn project_deleted_skills_file(&self) -> PathBuf {
        self.workspace_root
            .join(".minicode")
            .join("vault")
            .join("deleted_skills.json")
    }

    /// Project-local ledger of auto-synced manifest skills: `.minicode/vault/auto_skills.json`
    /// Used by set-theoretic `sync_project_active_skills` ($U = (M_{\text{prev}} \setminus A_{\text{prev}}) \cup D_{\text{installed}}$)
    /// so user-pinned skills are preserved while obsolete stack/glob skills are cleanly pruned.
    pub fn project_auto_skills_file(&self) -> PathBuf {
        self.workspace_root
            .join(".minicode")
            .join("vault")
            .join("auto_skills.json")
    }

    /// Project-local ledger of explicitly unloaded skills: `.minicode/vault/unloaded_skills.json`.
    /// Prevents `sync_project_active_skills` from immediately re-activating a skill that the user
    /// or agent explicitly unloaded via `vault_unload`, while keeping the skill discoverable in `vault_search`.
    pub fn project_unloaded_skills_file(&self) -> PathBuf {
        self.workspace_root
            .join(".minicode")
            .join("vault")
            .join("unloaded_skills.json")
    }

    /// Project-local empirical skill usage & verification telemetry ledger: `.minicode/vault/skill_telemetry.json`.
    pub fn project_skill_telemetry_file(&self) -> PathBuf {
        self.workspace_root
            .join(".minicode")
            .join("vault")
            .join("skill_telemetry.json")
    }

    /// Project-local binary SkillSpector runtime verdict cache: `.minicode/vault/.skillspector_cache.bin`.
    pub fn project_skillspector_cache_file(&self) -> PathBuf {
        self.workspace_root
            .join(".minicode")
            .join("vault")
            .join(SKILLSPECTOR_CACHE_FILE_NAME)
    }

    /// Loads empirical skill usage & verification telemetry map keyed by lowercase skill name.
    pub fn load_skill_telemetry(
        &self,
    ) -> std::collections::HashMap<String, crate::vault::models::SkillOutcomeStats> {
        let path = self.project_skill_telemetry_file();
        let Ok(raw) = fs::read_to_string(&path) else {
            return std::collections::HashMap::new();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    fn save_skill_telemetry(
        &self,
        map: &std::collections::HashMap<String, crate::vault::models::SkillOutcomeStats>,
    ) {
        let path = self.project_skill_telemetry_file();
        let Some(parent) = path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_ok() {
            if let Ok(encoded) = serde_json::to_string_pretty(map) {
                let _ = fs::write(&path, encoded);
            }
        }
    }

    /// Records activation timestamps and usage counts for skills activated or inspected in a turn.
    pub fn record_skill_activations<I, S>(&self, skill_names: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut map = self.load_skill_telemetry();
        let mut changed = false;
        for name in skill_names {
            let clean = sanitize_skill_name(name.as_ref());
            if !clean.is_empty() {
                let entry = map.entry(clean).or_default();
                entry.activations = entry.activations.saturating_add(1);
                entry.last_used_unix_secs = now;
                changed = true;
            }
        }
        if changed {
            self.save_skill_telemetry(&map);
        }
    }

    /// Records empirical verification outcome (`passed`, `heal_attempts`) for active turn skills.
    pub fn record_skill_verification_outcome<I, S>(
        &self,
        skill_names: I,
        passed: bool,
        heal_attempts: usize,
    ) where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut map = self.load_skill_telemetry();
        let mut changed = false;
        let mut updated_entries: Vec<(String, crate::vault::models::SkillOutcomeStats)> =
            Vec::new();
        for name in skill_names {
            let clean = sanitize_skill_name(name.as_ref());
            if !clean.is_empty() {
                let entry = map.entry(clean.clone()).or_default();
                entry.last_used_unix_secs = now;
                match (passed, heal_attempts) {
                    (true, 0) => {
                        entry.verify_first_pass = entry.verify_first_pass.saturating_add(1)
                    }
                    (true, _) => {
                        entry.verify_after_heal = entry.verify_after_heal.saturating_add(1)
                    }
                    (false, _) => entry.verify_failures = entry.verify_failures.saturating_add(1),
                }
                updated_entries.push((clean, entry.clone()));
                changed = true;
            }
        }
        if changed {
            self.save_skill_telemetry(&map);
            // SkillOpt auto-rollback guard: if a recently patched skill regresses sharply below
            // its pre-edit snapshot pass rate, automatically restore `best_skill.md` and log the
            // edit to `.minicode/vault/rejected_edits.json`.
            for (skill_slug, stats_snapshot) in updated_entries {
                let _ = crate::vault::optimizer::maybe_auto_rollback_on_regression(
                    &self.workspace_root,
                    &skill_slug,
                    &stats_snapshot,
                );
            }
        }
    }

    /// Resets degraded failure/heal telemetry for `skill_name` after it has been refined/patched.
    pub fn reset_skill_telemetry_after_patch(&self, skill_name: &str) {
        let clean = sanitize_skill_name(skill_name);
        if clean.is_empty() {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut map = self.load_skill_telemetry();
        let entry = map.entry(clean).or_default();
        entry.reset_after_patch(now);
        self.save_skill_telemetry(&map);
    }

    /// Returns any skills from `skill_names` whose empirical telemetry is currently degraded
    /// (sorted by verification failures descending).
    #[must_use]
    pub fn find_degraded_skills<I, S>(
        &self,
        skill_names: I,
    ) -> Vec<(String, crate::vault::models::SkillOutcomeStats)>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let telemetry = self.load_skill_telemetry();
        if telemetry.is_empty() {
            return Vec::new();
        }
        let mut seen = std::collections::HashSet::new();
        let mut degraded = Vec::new();
        for name in skill_names {
            let clean = sanitize_skill_name(name.as_ref());
            if clean.is_empty() || !seen.insert(clean.clone()) {
                continue;
            }
            if let Some(stats) = telemetry.get(&clean) {
                if stats.is_degraded() {
                    degraded.push((clean, stats.clone()));
                }
            }
        }
        degraded.sort_by(|a, b| {
            b.1.verify_failures
                .cmp(&a.1.verify_failures)
                .then_with(|| b.1.verify_after_heal.cmp(&a.1.verify_after_heal))
                .then_with(|| a.0.cmp(&b.0))
        });
        degraded
    }

    /// Global deleted skills tombstone file: `~/.config/minicode/vault/deleted_skills.json`
    pub fn global_deleted_skills_file(&self) -> Option<PathBuf> {
        self.global_vault_dir()
            .map(|d| d.join("deleted_skills.json"))
    }

    /// Project-local binary skill header/content index: `.minicode/vault/.vault_index.bin`
    pub fn project_vault_index_file(&self) -> PathBuf {
        self.workspace_root
            .join(".minicode")
            .join("vault")
            .join(VAULT_INDEX_FILE_NAME)
    }

    /// Global binary skill header/content index: `~/.config/minicode/vault/.vault_index.bin`
    pub fn global_vault_index_file(&self) -> Option<PathBuf> {
        self.global_vault_dir()
            .map(|d| d.join(VAULT_INDEX_FILE_NAME))
    }

    fn upsert_mmap_vault_index_entry(
        &self,
        scope: SkillScope,
        file_path: &Path,
        frontmatter: &SkillFrontmatter,
        instructions: &str,
        raw_content: &str,
    ) {
        let Some(index_path) = (match scope {
            SkillScope::Global => self.global_vault_index_file(),
            SkillScope::Project | SkillScope::Builtin => Some(self.project_vault_index_file()),
        }) else {
            return;
        };
        let Ok(fs_meta) = fs::metadata(file_path) else {
            return;
        };
        let (file_size, mtime_secs, mtime_nanos) = vault_file_fingerprint(&fs_meta);
        let key = file_path.to_string_lossy().to_string();
        let mut index = load_mmap_vault_index(&index_path);
        index.entries.insert(
            key.clone(),
            VaultSkillIndexEntry {
                file_path: key,
                file_size,
                mtime_secs,
                mtime_nanos,
                frontmatter: frontmatter.clone(),
                instructions: instructions.to_string(),
                raw_content: raw_content.to_string(),
            },
        );
        save_mmap_vault_index(&index_path, &index);
    }

    fn read_tombstone_set(path: &Path) -> std::collections::HashSet<String> {
        if !path.exists() {
            return std::collections::HashSet::new();
        }
        let Ok(content) = fs::read_to_string(path) else {
            return std::collections::HashSet::new();
        };
        serde_json::from_str::<Vec<String>>(&content)
            .unwrap_or_default()
            .into_iter()
            .map(|s| sanitize_skill_name(&s))
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn write_tombstone_set(path: &Path, set: &std::collections::HashSet<String>) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| VaultError::Io {
                path: parent.display().to_string(),
                source: e,
            })?;
        }
        let mut sorted: Vec<String> = set.iter().cloned().collect();
        sorted.sort();
        let json = serde_json::to_string_pretty(&sorted)
            .map_err(|e| VaultError::InvalidSkill(e.to_string()))?;
        fs::write(path, json).map_err(|e| VaultError::Io {
            path: path.display().to_string(),
            source: e,
        })?;
        Ok(())
    }

    /// Loads the set of deleted/suppressed skill names across project and global tombstones.
    pub fn load_deleted_skills(&self) -> std::collections::HashSet<String> {
        let mut deleted = Self::read_tombstone_set(&self.project_deleted_skills_file());
        if let Some(global_file) = self.global_deleted_skills_file() {
            deleted.extend(Self::read_tombstone_set(&global_file));
        }
        deleted
    }

    fn record_skill_tombstone(&self, scope: SkillScope, clean_name: &str) -> Result<()> {
        let target_file = match scope {
            SkillScope::Global => self
                .global_deleted_skills_file()
                .unwrap_or_else(|| self.project_deleted_skills_file()),
            SkillScope::Project | SkillScope::Builtin => self.project_deleted_skills_file(),
        };
        let mut set = Self::read_tombstone_set(&target_file);
        set.insert(clean_name.to_lowercase());
        Self::write_tombstone_set(&target_file, &set)
    }

    pub(super) fn record_project_unloaded_skill(&self, clean_name: &str) {
        let lower = clean_name.to_lowercase();
        let path = self.project_unloaded_skills_file();
        let mut set = Self::read_tombstone_set(&path);
        if set.insert(lower) {
            let _ = Self::write_tombstone_set(&path, &set);
        }
    }

    pub(super) fn clear_project_unloaded_skill(&self, clean_name: &str) {
        let lower = clean_name.to_lowercase();
        let path = self.project_unloaded_skills_file();
        if path.exists() {
            let mut set = Self::read_tombstone_set(&path);
            if set.remove(&lower) {
                let _ = Self::write_tombstone_set(&path, &set);
            }
        }
    }

    pub(super) fn remove_from_project_auto_skills(&self, clean_name: &str) {
        let lower = clean_name.to_lowercase();
        let path = self.project_auto_skills_file();
        if path.exists() {
            let mut set = Self::read_tombstone_set(&path);
            if set.remove(&lower) {
                let _ = Self::write_tombstone_set(&path, &set);
            }
        }
    }

    fn clear_skill_tombstone(&self, clean_name: &str) {
        let lower = clean_name.to_lowercase();
        let proj_file = self.project_deleted_skills_file();
        if proj_file.exists() {
            let mut set = Self::read_tombstone_set(&proj_file);
            if set.remove(&lower) {
                let _ = Self::write_tombstone_set(&proj_file, &set);
            }
        }
        if let Some(global_file) = self.global_deleted_skills_file() {
            if global_file.exists() {
                let mut set = Self::read_tombstone_set(&global_file);
                if set.remove(&lower) {
                    let _ = Self::write_tombstone_set(&global_file, &set);
                }
            }
        }
    }

    /// Loads all bookmarked learned sources from `sources.json` (plus workspace-local `.minicode/vault/sources.json` fallback).
    pub fn load_sources(&self) -> Vec<LearnedSource> {
        let mut combined: Vec<LearnedSource> = Vec::new();
        if let Some(path) = self.global_sources_file() {
            if path.exists() {
                if let Ok(data) = fs::read_to_string(&path) {
                    if let Ok(list) = serde_json::from_str::<Vec<LearnedSource>>(&data) {
                        combined.extend(list);
                    }
                }
            }
        }
        let proj_path = self.project_sources_file();
        if proj_path.exists() {
            if let Ok(data) = fs::read_to_string(&proj_path) {
                if let Ok(list) = serde_json::from_str::<Vec<LearnedSource>>(&data) {
                    for s in list {
                        if !combined.iter().any(|c| c.uri.eq_ignore_ascii_case(&s.uri)) {
                            combined.push(s);
                        }
                    }
                }
            }
        }
        combined
    }

    /// Saves the learned sources array to global `sources.json`, falling back to `.minicode/vault/sources.json`
    /// when the global config directory is read-only (e.g. sandboxed environments).
    pub fn save_sources(&self, sources: &[LearnedSource]) -> Result<()> {
        let content = serde_json::to_string_pretty(sources)
            .map_err(|e| VaultError::InvalidSkill(e.to_string()))?;
        if let Some(path) = self.global_sources_file() {
            let global_ok = path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&path, &content));
            if global_ok.is_ok() {
                return Ok(());
            }
        }
        let proj_path = self.project_sources_file();
        if let Some(parent) = proj_path.parent() {
            fs::create_dir_all(parent).map_err(|e| VaultError::Io {
                path: parent.display().to_string(),
                source: e,
            })?;
        }
        fs::write(&proj_path, content).map_err(|e| VaultError::Io {
            path: proj_path.display().to_string(),
            source: e,
        })?;
        Ok(())
    }

    /// Adds or updates a learned source by URI.
    pub fn add_or_update_source(&self, source: LearnedSource) -> Result<()> {
        let mut sources = self.load_sources();
        if let Some(existing) = sources
            .iter_mut()
            .find(|s| s.uri.eq_ignore_ascii_case(&source.uri))
        {
            existing.title = source.title;
            existing.summary = source.summary;
            existing.tags = source.tags;
            existing.last_referenced = chrono::Utc::now().to_rfc3339();
            if source.extracted_skill_or_doc.is_some() {
                existing.extracted_skill_or_doc = source.extracted_skill_or_doc;
            }
        } else {
            sources.push(source);
        }
        self.save_sources(&sources)
    }

    /// Searches bookmarked sources.
    pub fn search_sources(&self, query: &str) -> Vec<LearnedSource> {
        let sources = self.load_sources();
        if query.trim().is_empty() {
            return sources;
        }
        sources
            .into_iter()
            .filter(|s| s.matches_query(query))
            .collect()
    }

    /// Computes a deterministic, privacy-preserving 64-bit FNV-1a repository fingerprint derived
    /// from the Git `origin` remote URL (if available) or the canonicalized workspace root path.
    #[must_use]
    pub fn workspace_repo_fingerprint(workspace_root: &Path) -> String {
        let identity = std::process::Command::new("git")
            .args(["config", "--get", "remote.origin.url"])
            .current_dir(workspace_root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .to_ascii_lowercase()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                fs::canonicalize(workspace_root)
                    .unwrap_or_else(|_| workspace_root.to_path_buf())
                    .to_string_lossy()
                    .to_string()
            });

        let mut hash = crate::constants::FNV_OFFSET_BASIS;
        for b in identity.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(crate::constants::FNV_PRIME);
        }
        format!("{hash:016x}")
    }

    fn now_epoch_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn load_gotchas_from_file(path: &Path) -> Vec<GlobalGotcha> {
        if !path.is_file() {
            return Vec::new();
        }
        fs::read_to_string(path)
            .ok()
            .and_then(|data| serde_json::from_str::<Vec<GlobalGotcha>>(&data).ok())
            .unwrap_or_default()
    }

    fn write_gotchas_to_file(path: &Path, gotchas: &[GlobalGotcha]) -> Result<()> {
        let content = serde_json::to_string_pretty(gotchas)
            .map_err(|e| VaultError::InvalidSkill(e.to_string()))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| VaultError::Io {
                path: parent.display().to_string(),
                source: e,
            })?;
        }
        fs::write(path, content).map_err(|e| VaultError::Io {
            path: path.display().to_string(),
            source: e,
        })?;
        Ok(())
    }

    fn gotcha_matches_existing(existing: &GlobalGotcha, incoming: &GlobalGotcha) -> bool {
        if !existing
            .context_scope
            .eq_ignore_ascii_case(incoming.context_scope.trim())
        {
            return false;
        }
        let ex_lower = existing.trigger.to_lowercase();
        let in_lower = incoming.trigger.trim().to_lowercase();
        ex_lower == in_lower
            || ex_lower.contains(&in_lower)
            || in_lower.contains(&ex_lower)
            || crate::vault::ranking::jaccard_stem_similarity(&existing.trigger, &incoming.trigger)
                >= 0.60
    }

    /// Loads active learned instincts/gotchas for this workspace by merging project-local
    /// `.minicode/vault/gotchas.json` with promoted/compatible global `gotchas.json`.
    pub fn load_global_gotchas(&self) -> Vec<GlobalGotcha> {
        let repo_fp = Self::workspace_repo_fingerprint(&self.workspace_root);
        let mut combined: Vec<GlobalGotcha> =
            Self::load_gotchas_from_file(&self.project_gotchas_file());

        if let Some(global_path) = self.global_gotchas_file() {
            for g in Self::load_gotchas_from_file(&global_path) {
                let belongs_here = g.promoted_global
                    || g.origin_repos.is_empty()
                    || g.origin_repos.iter().any(|r| r == &repo_fp);
                if !belongs_here {
                    continue;
                }
                if !combined
                    .iter()
                    .any(|c| c.trigger.eq_ignore_ascii_case(&g.trigger))
                {
                    combined.push(g);
                }
            }
        }
        combined
    }

    /// Saves universal gotchas to global `gotchas.json` (falling back to `.minicode/vault/gotchas.json`
    /// if global config is read-only/sandboxed).
    pub fn save_global_gotchas(&self, gotchas: &[GlobalGotcha]) -> Result<()> {
        if let Some(path) = self.global_gotchas_file() {
            if Self::write_gotchas_to_file(&path, gotchas).is_ok() {
                return Ok(());
            }
        }
        Self::write_gotchas_to_file(&self.project_gotchas_file(), gotchas)
    }

    /// Adds or updates a learned instinct/gotcha. Caps at 50 per scope to prevent unbounded bloat.
    pub fn add_or_update_global_gotcha(&self, gotcha: GlobalGotcha) -> Result<()> {
        self.upsert_global_gotcha(gotcha).map(|_| ())
    }

    /// Upserts a repo-scoped Bayesian instinct/gotcha with cross-repo auto-promotion:
    /// - Always stamps the current repository fingerprint into `origin_repos` and reinforces
    ///   `confirmation_count` + `last_reinforced_epoch_secs`.
    /// - Persists project-scoped instincts locally in `.minicode/vault/gotchas.json` so repo-specific
    ///   quirks never contaminate unrelated repositories.
    /// - Automatically promotes instincts verified across `>= 2` distinct repos at Bayesian confidence
    ///   `>= 0.70` into global `gotchas.json`.
    pub fn upsert_global_gotcha(&self, mut gotcha: GlobalGotcha) -> Result<GlobalGotcha> {
        let now = Self::now_epoch_secs();
        let repo_fp = Self::workspace_repo_fingerprint(&self.workspace_root);

        if !gotcha.origin_repos.iter().any(|r| r == &repo_fp) {
            gotcha.origin_repos.push(repo_fp.clone());
        }
        gotcha.last_reinforced_epoch_secs = now;
        gotcha.occurrence_count = gotcha.occurrence_count.max(1);
        gotcha.confirmation_count = gotcha.confirmation_count.max(gotcha.occurrence_count);

        let mut project_list = Self::load_gotchas_from_file(&self.project_gotchas_file());
        let mut global_list = self
            .global_gotchas_file()
            .map(|p| Self::load_gotchas_from_file(&p))
            .unwrap_or_default();

        // Check if this instinct already exists in global or project storage so cross-repo hits coalesce.
        let mut merged = if let Some(existing) = global_list
            .iter_mut()
            .find(|g| Self::gotcha_matches_existing(g, &gotcha))
        {
            existing.failed_attempt = gotcha.failed_attempt.clone();
            existing.verified_fix = gotcha.verified_fix.clone();
            existing.occurrence_count = existing.occurrence_count.saturating_add(1);
            existing.confirmation_count = existing.confirmation_count.saturating_add(1);
            existing.last_reinforced_epoch_secs = now;
            if !existing.origin_repos.iter().any(|r| r == &repo_fp) {
                existing.origin_repos.push(repo_fp.clone());
            }
            if existing.is_eligible_for_global_promotion(now) {
                existing.promoted_global = true;
            }
            existing.clone()
        } else if let Some(existing) = project_list
            .iter_mut()
            .find(|g| Self::gotcha_matches_existing(g, &gotcha))
        {
            existing.failed_attempt = gotcha.failed_attempt.clone();
            existing.verified_fix = gotcha.verified_fix.clone();
            existing.occurrence_count = existing.occurrence_count.saturating_add(1);
            existing.confirmation_count = existing.confirmation_count.saturating_add(1);
            existing.last_reinforced_epoch_secs = now;
            for r in &gotcha.origin_repos {
                if !existing.origin_repos.iter().any(|e| e == r) {
                    existing.origin_repos.push(r.clone());
                }
            }
            if existing.is_eligible_for_global_promotion(now) {
                existing.promoted_global = true;
            }
            existing.clone()
        } else {
            if gotcha.is_eligible_for_global_promotion(now) {
                gotcha.promoted_global = true;
            }
            gotcha.clone()
        };

        if merged.is_eligible_for_global_promotion(now) {
            merged.promoted_global = true;
        }

        // Sync merged record into project-local store
        if let Some(pos) = project_list
            .iter()
            .position(|g| Self::gotcha_matches_existing(g, &merged))
        {
            project_list[pos] = merged.clone();
        } else {
            project_list.push(merged.clone());
        }
        if project_list.len() > 50 {
            project_list.sort_by(|a, b| {
                b.bayesian_confidence(now)
                    .total_cmp(&a.bayesian_confidence(now))
                    .then_with(|| b.occurrence_count.cmp(&a.occurrence_count))
            });
            project_list.truncate(50);
        }
        let _ = Self::write_gotchas_to_file(&self.project_gotchas_file(), &project_list);

        // Sync into global store ONLY when promoted globally (or already tracking cross-repo candidates)
        if let Some(global_path) = self.global_gotchas_file() {
            if let Some(pos) = global_list
                .iter()
                .position(|g| Self::gotcha_matches_existing(g, &merged))
            {
                global_list[pos] = merged.clone();
            } else {
                // Store with explicit `origin_repos` + `promoted_global = false` so a second repo can
                // corroborate & auto-promote it, while `load_global_gotchas` strictly filters out
                // unpromoted foreign-repo records!
                global_list.push(merged.clone());
            }
            if global_list.len() > 50 {
                global_list.sort_by(|a, b| {
                    b.promoted_global
                        .cmp(&a.promoted_global)
                        .then_with(|| {
                            b.bayesian_confidence(now)
                                .total_cmp(&a.bayesian_confidence(now))
                        })
                        .then_with(|| b.occurrence_count.cmp(&a.occurrence_count))
                });
                global_list.truncate(50);
            }
            let _ = Self::write_gotchas_to_file(&global_path, &global_list);
        }

        Ok(merged)
    }

    /// Updates Bayesian confirmation/contradiction telemetry for instincts matching the dominant
    /// technology scopes of `modified_files` after a verification barrier pass or failure.
    pub fn record_gotcha_verification_outcome(&self, modified_files: &[String], verified_ok: bool) {
        if modified_files.is_empty() {
            return;
        }
        let now = Self::now_epoch_secs();
        let scopes: std::collections::HashSet<String> = modified_files
            .iter()
            .map(|p| {
                crate::context::workspace_profile::WorkspaceProfile::language_label_for_path(
                    Path::new(p),
                )
                .to_ascii_lowercase()
            })
            .filter(|l| !l.is_empty() && l != "general")
            .collect();
        if scopes.is_empty() {
            return;
        }

        let update_list = |list: &mut [GlobalGotcha]| -> bool {
            let mut dirty = false;
            for g in list.iter_mut() {
                let g_scope = g.context_scope.to_ascii_lowercase();
                if !scopes
                    .iter()
                    .any(|s| g_scope.contains(s) || s.contains(&g_scope))
                {
                    continue;
                }
                if verified_ok {
                    g.confirmation_count = g.confirmation_count.saturating_add(1);
                    g.last_reinforced_epoch_secs = now;
                    if g.is_eligible_for_global_promotion(now) {
                        g.promoted_global = true;
                    }
                } else {
                    g.contradiction_count = g.contradiction_count.saturating_add(1);
                    if g.bayesian_confidence(now) < GlobalGotcha::MIN_ACTIVE_CONFIDENCE {
                        g.promoted_global = false;
                    }
                }
                dirty = true;
            }
            dirty
        };

        let proj_path = self.project_gotchas_file();
        let mut proj = Self::load_gotchas_from_file(&proj_path);
        if update_list(&mut proj) {
            let _ = Self::write_gotchas_to_file(&proj_path, &proj);
        }
        if let Some(global_path) = self.global_gotchas_file() {
            let mut glob = Self::load_gotchas_from_file(&global_path);
            if update_list(&mut glob) {
                let _ = Self::write_gotchas_to_file(&global_path, &glob);
            }
        }
    }

    /// Finds relevant active instincts/gotchas via Okapi BM25 + stem matching weighted by
    /// Bayesian posterior confidence and `(1.0 + ln(occurrence_count))`. Automatically suppresses
    /// contradicted/decayed instincts (`conf < 0.35`) and foreign unpromoted project instincts.
    pub fn find_relevant_gotchas(&self, query_or_tech: &str) -> Vec<GlobalGotcha> {
        let now = Self::now_epoch_secs();
        let repo_fp = Self::workspace_repo_fingerprint(&self.workspace_root);
        let gotchas: Vec<GlobalGotcha> = self
            .load_global_gotchas()
            .into_iter()
            .filter(|g| g.is_active_for_repo(Some(&repo_fp), now))
            .collect();
        if gotchas.is_empty() {
            return Vec::new();
        }
        if query_or_tech.trim().is_empty() {
            let mut ranked = gotchas;
            ranked.sort_by(|a, b| {
                b.bayesian_confidence(now)
                    .total_cmp(&a.bayesian_confidence(now))
            });
            return ranked.into_iter().take(5).collect();
        }

        let lower = query_or_tech.to_lowercase();
        let query_stems: std::collections::HashSet<String> = lower
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|w| w.len() >= 3)
            .map(|w| VaultSkill::normalize_stem(w).to_string())
            .filter(|s| s.len() >= 3)
            .collect();

        // Build per-gotcha weighted stem TF and DF across the gotcha corpus
        let mut docs: Vec<(std::collections::HashMap<String, f64>, f64)> =
            Vec::with_capacity(gotchas.len());
        let mut df: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut total_len = 0.0_f64;

        for g in &gotchas {
            let mut tf: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
            for (field, w) in [
                (g.trigger.as_str(), 4.0),
                (g.context_scope.as_str(), 3.0),
                (g.failed_attempt.as_str(), 1.5),
                (g.verified_fix.as_str(), 1.0),
            ] {
                for tok in field
                    .to_lowercase()
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .filter(|t| t.len() >= 3)
                {
                    let stem = VaultSkill::normalize_stem(tok).to_string();
                    if stem.len() >= 3 {
                        *tf.entry(stem).or_insert(0.0) += w;
                    }
                }
            }
            let len: f64 = tf.values().sum();
            for term in tf.keys() {
                *df.entry(term.clone()).or_insert(0) += 1;
            }
            total_len += len;
            docs.push((tf, len));
        }

        let n_docs = gotchas.len() as f64;
        let avgdl = (total_len / n_docs).max(1.0);
        let k1 = crate::constants::BM25_K1;
        let b = crate::constants::BM25_B;

        let mut scored: Vec<(f64, GlobalGotcha)> = gotchas
            .into_iter()
            .zip(docs)
            .filter_map(|(g, (tf, len))| {
                let mut bm25 = 0.0_f64;
                for q_stem in &query_stems {
                    let Some(&f) = tf.get(q_stem) else {
                        continue;
                    };
                    let doc_freq = *df.get(q_stem).unwrap_or(&1) as f64;
                    let idf = (1.0 + (n_docs - doc_freq + 0.5) / (doc_freq + 0.5)).ln();
                    let denom = f + k1 * (1.0 - b + b * (len / avgdl));
                    bm25 += idf * ((f * (k1 + 1.0)) / denom.max(1e-6));
                }
                let exact_match =
                    g.matches_query(&lower) || lower.contains(&g.context_scope.to_lowercase());
                if bm25 < 1.2 && !exact_match {
                    return None;
                }
                let base = if exact_match { bm25 + 2.5 } else { bm25 };
                let freq_weight = 1.0 + (g.occurrence_count.max(1) as f64).ln();
                let confidence_weight = g.bayesian_confidence(now);
                Some((base * freq_weight * confidence_weight, g))
            })
            .collect();

        scored.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| b.1.occurrence_count.cmp(&a.1.occurrence_count))
        });
        scored.into_iter().take(5).map(|(_, g)| g).collect()
    }

    /// Ingests an external source (HTTP URL or local directory/repo), registers it in `sources.json`,
    /// and synthesizes a corresponding `[Doc]` or `[Skill]` in the target vault scope.
    pub async fn ingest_source(
        &self,
        uri: &str,
        title_override: Option<&str>,
        target_scope: SkillScope,
        custom_instructions: Option<&str>,
    ) -> Result<(LearnedSource, Option<VaultSkill>)> {
        let uri = uri.trim();
        let now = chrono::Utc::now().to_rfc3339();

        if uri.starts_with("http://") || uri.starts_with("https://") {
            // Web source
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .map_err(|e| VaultError::Network {
                    url: uri.to_string(),
                    reason: e.to_string(),
                })?;

            let resp = client
                .get(uri)
                .send()
                .await
                .map_err(|e| VaultError::Network {
                    url: uri.to_string(),
                    reason: e.to_string(),
                })?;

            if !resp.status().is_success() {
                return Err(VaultError::Network {
                    url: uri.to_string(),
                    reason: format!("HTTP {}", resp.status()),
                });
            }

            let body = resp.text().await.map_err(|e| VaultError::Network {
                url: uri.to_string(),
                reason: e.to_string(),
            })?;

            // Derive name and title
            let fallback_name = uri
                .split('/')
                .rfind(|s| !s.is_empty())
                .unwrap_or("web-source")
                .trim_end_matches(".html")
                .trim_end_matches(".md");
            let clean_name = sanitize_skill_name(title_override.unwrap_or(fallback_name));
            let title = title_override.unwrap_or(fallback_name).to_string();

            // Check if body is raw markdown or HTML
            let instructions = if let Some(custom) = custom_instructions {
                custom.to_string()
            } else if body.starts_with("---") || uri.ends_with(".md") {
                let (_, parsed_body) = parse_skill_markdown(&body, &clean_name);
                parsed_body
            } else {
                // Basic HTML clean-up: extract meaningful text lines
                let text_lines: Vec<_> = body
                    .lines()
                    .map(|l| l.trim())
                    .filter(|l| !l.is_empty() && !l.starts_with('<') && !l.starts_with("//"))
                    .take(150)
                    .collect();
                if text_lines.is_empty() {
                    format!(
                        "# Documentation for {}\n\nSource: {}\n\nRefer to {}",
                        title, uri, uri
                    )
                } else {
                    format!(
                        "# Documentation for {}\n\nSource: {}\n\n{}",
                        title,
                        uri,
                        text_lines.join("\n")
                    )
                }
            };

            let scan_report = crate::vault::skillspector::SkillSpectorEngine::scan_raw_markdown(
                &clean_name,
                "SKILL.md",
                &instructions,
                target_scope,
            );
            self.enforce_security_gate(&scan_report)?;

            let skill = self.create_skill(
                target_scope,
                &clean_name,
                &format!("Ingested reference documentation for {}", title),
                Some("reference"),
                Some("reference"),
                &instructions,
                vec![clean_name.clone()],
                Vec::new(),
            )?;

            let source = LearnedSource {
                id: format!("src-{}", uuid::Uuid::new_v4().simple()),
                uri: uri.to_string(),
                title,
                kind: SourceKind::WebDoc,
                summary: format!("Documentation for {}", clean_name),
                tags: vec![clean_name.clone(), "web".to_string()],
                extracted_skill_or_doc: Some(clean_name),
                created_at: now.clone(),
                last_referenced: now,
            };

            self.add_or_update_source(source.clone())?;
            Ok((source, Some(skill)))
        } else {
            // Local path / repo template
            let path = Path::new(uri);
            if !path.exists() {
                return Err(VaultError::InvalidSkill(format!(
                    "Path '{}' does not exist",
                    uri
                )));
            }

            let fallback_name = path
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("local-repo");
            let clean_name = sanitize_skill_name(title_override.unwrap_or(fallback_name));
            let title = title_override.unwrap_or(fallback_name).to_string();

            let instructions = if let Some(custom) = custom_instructions {
                custom.to_string()
            } else {
                let readme_path = path.join("README.md");
                let alt_readme = path.join("readme.md");
                let readme_content = if readme_path.exists() {
                    fs::read_to_string(&readme_path).ok()
                } else if alt_readme.exists() {
                    fs::read_to_string(&alt_readme).ok()
                } else {
                    None
                };

                let readme_snippet = readme_content
                    .as_deref()
                    .map(|c| c.lines().take(60).collect::<Vec<_>>().join("\n"))
                    .unwrap_or_else(|| "No README found in repository.".to_string());

                format!(
                    "# Architectural Reference: {}\n\nLocal Source: `{}`\n\n## Overview\n{}\n",
                    title,
                    path.display(),
                    readme_snippet
                )
            };

            let scan_report = crate::vault::skillspector::SkillSpectorEngine::scan_raw_markdown(
                &clean_name,
                "SKILL.md",
                &instructions,
                target_scope,
            );
            self.enforce_security_gate(&scan_report)?;

            let skill = self.create_skill(
                target_scope,
                &clean_name,
                &format!("Reference architecture pattern from {}", title),
                Some("architecture"),
                Some("workflow"),
                &instructions,
                vec![clean_name.clone()],
                Vec::new(),
            )?;

            let source = LearnedSource {
                id: format!("src-{}", uuid::Uuid::new_v4().simple()),
                uri: uri.to_string(),
                title,
                kind: SourceKind::RepoTemplate,
                summary: format!("Local reference repository at {}", path.display()),
                tags: vec![clean_name.clone(), "repo".to_string()],
                extracted_skill_or_doc: Some(clean_name),
                created_at: now.clone(),
                last_referenced: now,
            };

            self.add_or_update_source(source.clone())?;
            Ok((source, Some(skill)))
        }
    }

    /// Discovers all raw skills across all 3 tiers (Built-in, Global, Project) WITHOUT filtering
    /// quarantined skills. Used internally by `scan_skill`, `load_to_project`, `patch_skill_with_spec`,
    /// `delete_skill`, and `list_all_skills_with_quarantine`.
    pub fn list_all_skills_unfiltered(&self) -> Vec<VaultSkill> {
        let deleted = self.load_deleted_skills();
        let mut skill_map: std::collections::BTreeMap<String, VaultSkill> =
            std::collections::BTreeMap::new();

        // Global `.vault_index.bin` backs both Legacy Global (Tier 0) and Current Global (Tier 2).
        let global_idx_path = self.global_vault_index_file();
        let mut global_index = global_idx_path
            .as_deref()
            .map(load_mmap_vault_index)
            .unwrap_or_default();
        let mut global_dirty = false;
        let mut global_live_keys = std::collections::HashSet::new();

        // 0. Legacy Global Skills (`~/.minikit/skills`, `~/.config/minicode/skills`)
        // Scanned FIRST (lowest precedence, reversed so `~/.config/minicode/skills` beats `~/.minikit/skills`)
        // so stale external legacy skills never silently clobber curated Built-in skills OR explicit
        // Global Vault CRUD writes in `~/.config/minicode/vault/skills/`.
        for legacy_dir in self.legacy_global_skills_dirs().into_iter().rev() {
            self.scan_directory_into_map(
                &legacy_dir,
                SkillScope::Global,
                Some(SkillKind::Workflow),
                false,
                &deleted,
                &mut skill_map,
                &mut global_index,
                &mut global_dirty,
                &mut global_live_keys,
            );
        }

        // 1. Built-in Curated Core Skills (Tier 1 — supersedes stale legacy dirs, overridden by Current Global & Project)
        for skill in get_all_builtin_skills() {
            let lower = skill.name.to_lowercase();
            if !deleted.contains(&lower) {
                skill_map.insert(lower, skill);
            }
        }

        // 2. Current Global User Vault Skills (`~/.config/minicode/vault/skills`, Tier 2 — overrides Built-in & Legacy)
        if let Some(global_dir) = self.global_skills_dir() {
            self.scan_directory_into_map(
                &global_dir,
                SkillScope::Global,
                Some(SkillKind::Workflow),
                false,
                &deleted,
                &mut skill_map,
                &mut global_index,
                &mut global_dirty,
                &mut global_live_keys,
            );
        }

        let prev_global_len = global_index.entries.len();
        global_index
            .entries
            .retain(|k, _| global_live_keys.contains(k));
        if global_index.entries.len() != prev_global_len {
            global_dirty = true;
        }
        if global_dirty {
            if let Some(ref idx_path) = global_idx_path {
                if !global_index.entries.is_empty() || idx_path.exists() {
                    save_mmap_vault_index(idx_path, &global_index);
                }
            }
        }

        // 3. Project Skills & Knowledge Domains (Tier 3 - highest precedence) — backed by `.minicode/vault/.vault_index.bin`
        let proj_idx_path = self.project_vault_index_file();
        let mut proj_index = load_mmap_vault_index(&proj_idx_path);
        let mut proj_dirty = false;
        let mut proj_live_keys = std::collections::HashSet::new();

        // 3a. Primary project skills (.minicode/skills/ and legacy .skills/)
        let project_dir = self.project_skills_dir();
        self.scan_directory_into_map(
            &project_dir,
            SkillScope::Project,
            Some(SkillKind::Workflow),
            true,
            &deleted,
            &mut skill_map,
            &mut proj_index,
            &mut proj_dirty,
            &mut proj_live_keys,
        );
        let dot_skills_dir = self.workspace_root.join(crate::constants::SKILLS_DIR_NAME);
        self.scan_directory_into_map(
            &dot_skills_dir,
            SkillScope::Project,
            Some(SkillKind::Workflow),
            true,
            &deleted,
            &mut skill_map,
            &mut proj_index,
            &mut proj_dirty,
            &mut proj_live_keys,
        );

        // 3b. Structured project documentation directory (minikit_docs/)
        let docs_dir = crate::tools::minikit::resolve_docs_dir(&self.workspace_root);
        if docs_dir.exists() {
            let docs_skills_dir = docs_dir.join("skills");
            self.scan_directory_into_map(
                &docs_skills_dir,
                SkillScope::Project,
                Some(SkillKind::Workflow),
                true,
                &deleted,
                &mut skill_map,
                &mut proj_index,
                &mut proj_dirty,
                &mut proj_live_keys,
            );

            // Tier 3a: packages/ -> Package Reference Docs & Continuous Learning Base
            let packages_dir = docs_dir.join("packages");
            self.scan_directory_into_map(
                &packages_dir,
                SkillScope::Project,
                Some(SkillKind::Reference),
                false,
                &deleted,
                &mut skill_map,
                &mut proj_index,
                &mut proj_dirty,
                &mut proj_live_keys,
            );

            // Tier 3c: runtimes/ or stack subdirectories (e.g. rust/, python/, flutter/) -> Runtime Workflows
            let runtimes_dir = docs_dir.join("runtimes");
            self.scan_directory_into_map(
                &runtimes_dir,
                SkillScope::Project,
                Some(SkillKind::Runtime),
                false,
                &deleted,
                &mut skill_map,
                &mut proj_index,
                &mut proj_dirty,
                &mut proj_live_keys,
            );

            if let Ok(entries) = fs::read_dir(&docs_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        let dname = p.file_name().unwrap_or_default().to_string_lossy();
                        if dname != "skills"
                            && dname != "packages"
                            && dname != "core"
                            && dname != "runtimes"
                            && !dname.starts_with('.')
                        {
                            self.scan_directory_into_map(
                                &p,
                                SkillScope::Project,
                                Some(SkillKind::Runtime),
                                false,
                                &deleted,
                                &mut skill_map,
                                &mut proj_index,
                                &mut proj_dirty,
                                &mut proj_live_keys,
                            );
                        }
                    }
                }
            }

            // Tier 3d: core/ -> Core Invariants & Specs
            let core_dir = docs_dir.join("core");
            self.scan_directory_into_map(
                &core_dir,
                SkillScope::Project,
                Some(SkillKind::Core),
                false,
                &deleted,
                &mut skill_map,
                &mut proj_index,
                &mut proj_dirty,
                &mut proj_live_keys,
            );
        }

        // Tier 3f: Root SKILL.md if workspace itself defines a root skill contract
        let root_skill_md = self.workspace_root.join(crate::constants::SKILL_MD_FILE);
        if root_skill_md.is_file() {
            if let Ok(content) = fs::read_to_string(&root_skill_md) {
                if !content.trim().is_empty() {
                    let fallback = self
                        .workspace_root
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "root-skill".to_string());
                    let (fm, instructions) = parse_skill_markdown(&content, &fallback);
                    let lower = fm.name.to_lowercase();
                    if !deleted.contains(&lower) && !skill_map.contains_key(&lower) {
                        skill_map.insert(
                            lower,
                            VaultSkill {
                                name: fm.name.clone(),
                                description: fm.description.clone(),
                                scope: SkillScope::Project,
                                frontmatter: fm,
                                instructions,
                                raw_content: content,
                                path: Some(root_skill_md),
                                is_active_in_project: true,
                            },
                        );
                    }
                }
            }
        }

        // Tier 3e: Root DESIGN.md (Google Stitch / VoltAgent awesome-design-md standard)
        // Automatically discovers a root `DESIGN.md` file dropped into the workspace root and activates it
        // as an authoritative `SkillKind::Core` design system specification.
        let root_design_md = self.workspace_root.join("DESIGN.md");
        if root_design_md.is_file() && !deleted.contains("design") {
            if let Ok(content) = fs::read_to_string(&root_design_md) {
                if !content.trim().is_empty() {
                    let (mut fm, instructions) = parse_skill_markdown(&content, "design");
                    fm.name = "design".to_string();
                    fm.kind = Some(SkillKind::Core.as_str().to_string());
                    fm.category = Some("ui-styling".to_string());
                    fm.always_apply = true;
                    if fm.triggers.is_empty() {
                        fm.triggers = vec![
                            "design".to_string(),
                            "design.md".to_string(),
                            "design-md".to_string(),
                            "ui".to_string(),
                            "theme".to_string(),
                            "styling".to_string(),
                        ];
                    }
                    skill_map.insert(
                        "design".to_string(),
                        VaultSkill {
                            name: "design".to_string(),
                            description: fm.description.clone(),
                            scope: SkillScope::Project,
                            frontmatter: fm,
                            instructions,
                            raw_content: content,
                            path: Some(root_design_md),
                            is_active_in_project: true,
                        },
                    );
                }
            }
        }

        let prev_proj_len = proj_index.entries.len();
        proj_index.entries.retain(|k, _| proj_live_keys.contains(k));
        if proj_index.entries.len() != prev_proj_len {
            proj_dirty = true;
        }
        if proj_dirty && (!proj_index.entries.is_empty() || proj_idx_path.exists()) {
            save_mmap_vault_index(&proj_idx_path, &proj_index);
        }

        // Mark active status based on manifest (minikit.json), auto_skills.json, or presence in .minicode/skills/
        let unloaded = Self::read_tombstone_set(&self.project_unloaded_skills_file());
        let mut active_set: std::collections::HashSet<String> = self
            .get_manifest_active_skills()
            .into_iter()
            .map(|s| s.to_lowercase())
            .collect();
        active_set.extend(Self::read_tombstone_set(&self.project_auto_skills_file()));
        active_set.retain(|name| !unloaded.contains(name));

        let mut skills: Vec<VaultSkill> = skill_map
            .into_values()
            .map(|mut s| {
                if active_set.contains(&s.name.to_lowercase()) {
                    s.is_active_in_project = true;
                }
                s
            })
            .collect();

        skills.sort_by(|a, b| a.name.cmp(&b.name));
        skills
    }

    /// Scans a directory for `.md` files or `<name>/SKILL.md` folders and inserts them into `map`,
    /// utilizing the memory-mapped `VaultBinaryIndex` when `(file_size, mtime_secs, mtime_nanos)` matches.
    #[allow(clippy::too_many_arguments)]
    fn scan_directory_into_map(
        &self,
        dir: &Path,
        scope: SkillScope,
        default_kind: Option<SkillKind>,
        is_active: bool,
        deleted: &std::collections::HashSet<String>,
        map: &mut std::collections::BTreeMap<String, VaultSkill>,
        index: &mut VaultBinaryIndex,
        index_dirty: &mut bool,
        live_keys: &mut std::collections::HashSet<String>,
    ) {
        if !dir.exists() || !dir.is_dir() {
            return;
        }

        let entries = match fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return,
        };

        let mut load_into_map =
            |file_path: PathBuf,
             fallback_name: &str,
             map: &mut std::collections::BTreeMap<String, VaultSkill>| {
                let Ok(fs_meta) = fs::metadata(&file_path) else {
                    return;
                };
                let (file_size, mtime_secs, mtime_nanos) = vault_file_fingerprint(&fs_meta);
                let key = file_path.to_string_lossy().to_string();
                live_keys.insert(key.clone());

                if let Some(cached) = index.entries.get(&key).filter(|e| {
                    e.file_size == file_size
                        && e.mtime_secs == mtime_secs
                        && e.mtime_nanos == mtime_nanos
                }) {
                    let mut fm = cached.frontmatter.clone();
                    let lower_name = fm.name.to_lowercase();
                    if deleted.contains(&lower_name) {
                        return;
                    }
                    inherit_omitted_frontmatter(&mut fm, map.get(&lower_name));
                    if default_kind == Some(SkillKind::Core) {
                        fm.name = sanitize_skill_name(fallback_name);
                        fm.kind = Some(SkillKind::Core.as_str().to_string());
                    } else if fm
                        .kind
                        .as_deref()
                        .and_then(|k| k.parse::<SkillKind>().ok())
                        .is_none()
                    {
                        if let Some(dk) = default_kind {
                            fm.kind = Some(dk.as_str().to_string());
                        }
                    }
                    let skill = VaultSkill {
                        name: fm.name.clone(),
                        description: fm.description.clone(),
                        scope,
                        frontmatter: fm,
                        instructions: cached.instructions.clone(),
                        raw_content: cached.raw_content.clone(),
                        path: Some(file_path),
                        is_active_in_project: is_active,
                    };
                    map.insert(lower_name, skill);
                    return;
                }

                if let Ok(content) = fs::read_to_string(&file_path) {
                    let (mut fm, instructions) = parse_skill_markdown(&content, fallback_name);
                    if default_kind == Some(SkillKind::Core) {
                        fm.name = sanitize_skill_name(fallback_name);
                        fm.kind = Some(SkillKind::Core.as_str().to_string());
                    }
                    let lower_name = fm.name.to_lowercase();
                    inherit_omitted_frontmatter(&mut fm, map.get(&lower_name));
                    if default_kind != Some(SkillKind::Core)
                        && fm
                            .kind
                            .as_deref()
                            .and_then(|k| k.parse::<SkillKind>().ok())
                            .is_none()
                    {
                        if let Some(dk) = default_kind {
                            fm.kind = Some(dk.as_str().to_string());
                        }
                    }
                    index.entries.insert(
                        key.clone(),
                        VaultSkillIndexEntry {
                            file_path: key,
                            file_size,
                            mtime_secs,
                            mtime_nanos,
                            frontmatter: fm.clone(),
                            instructions: instructions.clone(),
                            raw_content: content.clone(),
                        },
                    );
                    *index_dirty = true;

                    if deleted.contains(&lower_name) {
                        return;
                    }

                    let skill = VaultSkill {
                        name: fm.name.clone(),
                        description: fm.description.clone(),
                        scope,
                        frontmatter: fm,
                        instructions,
                        raw_content: content,
                        path: Some(file_path),
                        is_active_in_project: is_active,
                    };
                    map.insert(lower_name, skill);
                }
            };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("md") {
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                if name.eq_ignore_ascii_case("index") || name.eq_ignore_ascii_case("log") {
                    continue;
                }
                load_into_map(path, &name, map);
            } else if path.is_dir() {
                let skill_file = path.join("SKILL.md");
                let alt_file = path.join("skill.md");
                let target_file = if skill_file.exists() {
                    Some(skill_file)
                } else if alt_file.exists() {
                    Some(alt_file)
                } else {
                    None
                };

                if let Some(target) = target_file {
                    let folder_name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    load_into_map(target, &folder_name, map);
                }
            }
        }
    }

    fn evaluate_skill_runtime_verdict(
        &self,
        skill: &VaultSkill,
        baseline_fp: u64,
        baseline_cell: &mut Option<crate::vault::skillspector::SkillSpectorBaseline>,
        cache: &mut SkillSpectorBinaryCache,
        cache_dirty: &mut bool,
        live_keys: &mut std::collections::HashSet<String>,
    ) -> Option<QuarantinedSkill> {
        if !should_runtime_scan_skill(skill) {
            return None;
        }
        let cache_key = skill
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("mem:{}", skill.name.to_lowercase()));
        live_keys.insert(cache_key.clone());

        let content_fp = recursive_skill_fingerprint(skill);
        if let Some(entry) = cache.entries.get(&cache_key) {
            if entry.content_fingerprint == content_fp && entry.baseline_fingerprint == baseline_fp
            {
                if entry.safe_to_install {
                    return None;
                }
                return Some(QuarantinedSkill {
                    name: skill.name.clone(),
                    scope: skill.scope,
                    risk_score: entry.risk_score,
                    recommendation: entry.recommendation.clone(),
                    summary: entry.summary.clone(),
                    path: skill.path.clone(),
                });
            }
        }

        let baseline = baseline_cell.get_or_insert_with(|| {
            crate::vault::skillspector::SkillSpectorBaseline::load_for_workspace(
                &self.workspace_root,
            )
        });
        let report =
            crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(skill, Some(baseline));
        let summary = summarize_scan_findings(&report);
        let entry = SkillSpectorCacheEntry {
            content_fingerprint: content_fp,
            baseline_fingerprint: baseline_fp,
            safe_to_install: report.safe_to_install,
            risk_score: report.risk_score,
            recommendation: report.recommendation.as_str().to_string(),
            summary: summary.clone(),
        };
        cache.entries.insert(cache_key, entry);
        *cache_dirty = true;

        if report.safe_to_install {
            None
        } else {
            tracing::warn!(
                skill = %skill.name,
                score = report.risk_score,
                recommendation = report.recommendation.as_str(),
                "SkillSpector runtime gate quarantined untrusted disk skill"
            );
            Some(QuarantinedSkill {
                name: skill.name.clone(),
                scope: skill.scope,
                risk_score: report.risk_score,
                recommendation: report.recommendation.as_str().to_string(),
                summary,
                path: skill.path.clone(),
            })
        }
    }

    /// Discovers all skills across all 3 tiers (Built-in, Global, Project) and runs every
    /// non-builtin disk skill through the cached SkillSpector runtime quarantine gate.
    /// Returns `(verified_safe_skills, quarantined_skills)`.
    pub fn list_all_skills_with_quarantine(&self) -> (Vec<VaultSkill>, Vec<QuarantinedSkill>) {
        let unfiltered = self.list_all_skills_unfiltered();
        let cache_path = self.project_skillspector_cache_file();
        let mut cache = load_skillspector_cache(&cache_path);
        let baseline_fp = baseline_file_fingerprint(&self.workspace_root);
        let mut baseline_cell = None;
        let mut cache_dirty = false;
        let mut live_keys = std::collections::HashSet::new();

        let mut safe_skills = Vec::with_capacity(unfiltered.len());
        let mut quarantined = Vec::new();

        for skill in unfiltered {
            if let Some(q) = self.evaluate_skill_runtime_verdict(
                &skill,
                baseline_fp,
                &mut baseline_cell,
                &mut cache,
                &mut cache_dirty,
                &mut live_keys,
            ) {
                quarantined.push(q);
            } else {
                safe_skills.push(skill);
            }
        }

        let prev_len = cache.entries.len();
        cache.entries.retain(|k, _| live_keys.contains(k));
        if cache.entries.len() != prev_len {
            cache_dirty = true;
        }
        if cache_dirty && (!cache.entries.is_empty() || cache_path.exists()) {
            save_skillspector_cache(&cache_path, &cache);
        }

        (safe_skills, quarantined)
    }

    /// Discovers all verified safe skills across all 3 tiers (Built-in, Global, Project).
    /// Any non-builtin disk skill failing SkillSpector (`safe_to_install == false`) is
    /// automatically quarantined so it can never enter orchestrator prompts or tool catalogs.
    pub fn list_all_skills(&self) -> Vec<VaultSkill> {
        self.list_all_skills_with_quarantine().0
    }

    /// Returns all non-builtin disk skills currently quarantined by SkillSpector.
    pub fn quarantined_skills(&self) -> Vec<QuarantinedSkill> {
        self.list_all_skills_with_quarantine().1
    }

    /// Finds a skill by name or trigger/alias across the hierarchy WITHOUT filtering quarantined skills.
    pub fn get_skill_unfiltered(&self, name: &str) -> Result<VaultSkill> {
        let clean = sanitize_skill_name(name);
        let all = self.list_all_skills_unfiltered();

        // 1. Exact canonical name match
        if let Some(s) = all.iter().find(|s| s.name.eq_ignore_ascii_case(&clean)) {
            return Ok(s.clone());
        }

        // 2. Exact absorbed alias match (e.g. "gsap-scrolltrigger" -> "gsap", "impeccable-audit" -> "ui-audit-and-anti-slop")
        if let Some(s) = all.iter().find(|s| {
            s.frontmatter
                .aliases
                .iter()
                .any(|a| a.eq_ignore_ascii_case(&clean))
        }) {
            return Ok(s.clone());
        }

        // 3. Trigger or prefix alias match (e.g. "tailwind" -> "tailwind-v4", "next" -> "nextjs", "rust" -> "rust-engineering")
        if let Some(s) = all.iter().find(|s| {
            s.frontmatter
                .triggers
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&clean))
                || s.name.starts_with(&format!("{}-", clean))
        }) {
            return Ok(s.clone());
        }

        Err(VaultError::NotFound(name.to_string()))
    }

    /// Finds a verified safe skill by name or trigger/alias across the hierarchy (Project -> Global -> Built-in).
    /// Fails closed with [`VaultError::SecurityGateRejected`] if the resolved disk skill is quarantined.
    pub fn get_skill(&self, name: &str) -> Result<VaultSkill> {
        let skill = self.get_skill_unfiltered(name)?;
        if should_runtime_scan_skill(&skill) {
            let cache_path = self.project_skillspector_cache_file();
            let mut cache = load_skillspector_cache(&cache_path);
            let baseline_fp = baseline_file_fingerprint(&self.workspace_root);
            let mut baseline_cell = None;
            let mut cache_dirty = false;
            let mut live_keys = std::collections::HashSet::new();

            let verdict = self.evaluate_skill_runtime_verdict(
                &skill,
                baseline_fp,
                &mut baseline_cell,
                &mut cache,
                &mut cache_dirty,
                &mut live_keys,
            );
            if cache_dirty && (!cache.entries.is_empty() || cache_path.exists()) {
                save_skillspector_cache(&cache_path, &cache);
            }
            if let Some(q) = verdict {
                return Err(VaultError::SecurityGateRejected {
                    skill: q.name,
                    score: q.risk_score,
                    recommendation: q.recommendation,
                    summary: q.summary,
                });
            }
        }
        Ok(skill)
    }

    /// Lists skills filtered by optional scope.
    pub fn list_by_scope(&self, scope: Option<SkillScope>) -> Vec<VaultSkill> {
        let all = self.list_all_skills();
        match scope {
            Some(s) => all.into_iter().filter(|k| k.scope == s).collect(),
            None => all,
        }
    }

    /// Searches skills by keyword, matching name, triggers, description, globs, and category.
    pub fn search_skills(&self, query: &str) -> Vec<VaultSkill> {
        self.search_skills_categorized(query, None)
    }

    /// Searches skills with optional category filtering and BM25F multi-field ranking.
    pub fn search_skills_categorized(
        &self,
        query: &str,
        category: Option<&str>,
    ) -> Vec<VaultSkill> {
        let all = self.list_all_skills();
        let corpus = crate::vault::ranking::SkillCorpusIndex::build(&all);
        corpus.search_ranked(query, category)
    }
}
