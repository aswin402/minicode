use crate::error::{Result, ToolError};
use crate::tools::minikit::stacks::{builtin::builtin_stacks, Stack};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, RwLock};
use std::time::SystemTime;

static BUILTIN_STACKS_CACHE: LazyLock<Vec<Stack>> = LazyLock::new(builtin_stacks);
static GLOBAL_DB_SEEDED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug)]
struct DirectoryStackCache {
    last_mtime: SystemTime,
    json_count: usize,
    stacks: Vec<Stack>,
}

static STACK_DIR_CACHE: LazyLock<RwLock<HashMap<PathBuf, DirectoryStackCache>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Native engine for scaffolding application stacks, generating manifests, and auto-installing packages.
pub struct MiniKitScaffolder;

impl MiniKitScaffolder {
    /// Clears the directory stack cache (useful for testing and post-mutation invalidation).
    pub fn clear_cache() {
        if let Ok(mut cache) = STACK_DIR_CACHE.write() {
            cache.clear();
        }
        let _ = crate::tools::minikit::remote::MiniKitRemoteManager::clear_cache();
    }

    /// Returns the path to the user-level global stack template database (`~/.config/minicode/stacks`).
    /// Can be overridden via `MINIKIT_STACKS_DIR` (useful for CI and isolated tests).
    pub fn global_stacks_db_dir() -> Option<PathBuf> {
        if let Some(override_dir) = std::env::var_os("MINIKIT_STACKS_DIR") {
            if !override_dir.is_empty() {
                return Some(PathBuf::from(override_dir));
            }
        }
        dirs::home_dir().map(|h| h.join(".config").join("minicode").join("stacks"))
    }

    /// Deterministic 64-bit FNV-1a hex digest used to detect whether a seeded built-in stack JSON
    /// on disk is still unmodified (safe to auto-upgrade) or user-customized (never overwrite).
    fn fnv1a_64_hex(bytes: &[u8]) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }

    fn load_builtin_hashes(dir: &Path) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if let Ok(raw) = fs::read_to_string(dir.join(".builtin_hashes")) {
            for line in raw.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    let k = k.trim();
                    let v = v.trim();
                    if !k.is_empty() && !v.is_empty() {
                        map.insert(k.to_string(), v.to_string());
                    }
                }
            }
        }
        map
    }

    fn save_builtin_hashes(dir: &Path, hashes: &HashMap<String, String>) {
        let mut pairs: Vec<(&String, &String)> = hashes.iter().collect();
        pairs.sort_by(|a, b| a.0.cmp(b.0));
        let mut out = String::new();
        for (k, v) in pairs {
            out.push_str(k);
            out.push('=');
            out.push_str(v);
            out.push('\n');
        }
        let _ = fs::write(dir.join(".builtin_hashes"), out);
    }

    /// Computes a lightweight `(latest_mtime, json_file_count)` fingerprint for a stack directory
    /// so in-place edits to `<stack>.json` files as well as file additions/removals invalidate the cache.
    fn compute_dir_fingerprint(dir: &Path) -> Option<(SystemTime, usize)> {
        let meta = fs::metadata(dir).ok()?;
        if !meta.is_dir() {
            return None;
        }
        let mut latest = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let mut json_count = 0usize;
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "json") {
                    if let Ok(emeta) = entry.metadata() {
                        if emeta.is_file() {
                            json_count += 1;
                            if let Ok(mtime) = emeta.modified() {
                                if mtime > latest {
                                    latest = mtime;
                                }
                            }
                        }
                    }
                }
            }
        }
        Some((latest, json_count))
    }

    /// Resolves a stack name or shorthand alias (e.g. `react` -> `react-vite`) against built-in stacks.
    fn resolve_builtin_stack_name(name: &str) -> Option<&'static str> {
        let norm = name.trim().to_lowercase();
        let alias = match norm.as_str() {
            "rust" | "cargo" => "rust-cli",
            "wasm" => "rust-wasm",
            "express" => "express-api",
            "elysia" => "elysia-api",
            "worker" | "cloudflare" | "cf-worker" => "cloudflare-worker",
            "static" | "html" | "web" => "static-website",
            "scss" | "sass" | "html-scss" | "vanilla-scss" => "html-scss-ts",
            "html-tailwind" | "vanilla-ts" => "html-tailwind-ts",
            "vue" => "vue-vite",
            "solid" | "solidjs" => "solid-vite",
            "mcp" | "mcp-ts" => "mcp-server-ts",
            "mcp-py" | "mcp-python" => "mcp-server-py",
            "lib" | "npm-lib" => "ts-lib",
            "extension" | "chrome" | "browser-ext" => "chrome-extension",
            "flutter" | "flutter-riverpod" | "riverpod" => "flutter-riverpod-my_app",
            "react" => "react-vite",
            "next" | "nextjs" => "next-template",
            "hono" => "hono-full",
            "python" | "py" => "fastapi",
            other => other,
        };
        BUILTIN_STACKS_CACHE
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(alias))
            .map(|s| s.name.as_str())
    }

    /// Seeds built-in stack templates as standalone `<stack.name>.json` files into `target_dir`.
    /// When `overwrite` is `false`, existing JSON files on disk are preserved so user customizations are never lost.
    /// When `overwrite` is `true`, built-in stack JSON files are restored to their canonical binary definitions.
    pub fn seed_builtin_stacks_to_dir(
        target_dir: &Path,
        stack_filter: Option<&str>,
        overwrite: bool,
    ) -> Result<Vec<PathBuf>> {
        fs::create_dir_all(target_dir).map_err(|e| ToolError::FileOp {
            path: target_dir.display().to_string(),
            source: e,
        })?;

        let resolved_filter = match stack_filter.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => {
                let Some(canonical) = Self::resolve_builtin_stack_name(raw) else {
                    let available: Vec<&str> = BUILTIN_STACKS_CACHE
                        .iter()
                        .map(|s| s.name.as_str())
                        .collect();
                    return Err(ToolError::InvalidArguments {
                        name: "kit_stack_reset".to_string(),
                        reason: format!(
                            "Built-in stack `{}` not found. Available built-in stacks: {}",
                            raw,
                            available.join(", ")
                        ),
                    }
                    .into());
                };
                Some(canonical)
            }
            None => None,
        };

        let hash_manifest_path = target_dir.join(".builtin_hashes");
        let has_hash_manifest = hash_manifest_path.is_file();
        let has_legacy_seed_version = target_dir.join(".seed_version").is_file();
        let mut recorded_hashes = Self::load_builtin_hashes(target_dir);
        let mut hashes_dirty = !has_hash_manifest;

        let mut written = Vec::new();
        for stack in BUILTIN_STACKS_CACHE.iter() {
            if let Some(target_name) = resolved_filter {
                if !stack.name.eq_ignore_ascii_case(target_name) {
                    continue;
                }
            }
            let file_path = target_dir.join(format!("{}.json", stack.name));
            let json =
                serde_json::to_string_pretty(stack).map_err(|e| ToolError::InvalidArguments {
                    name: "kit_stack_reset".to_string(),
                    reason: format!("Failed to serialize built-in stack `{}`: {}", stack.name, e),
                })?;
            let canonical_hash = Self::fnv1a_64_hex(json.as_bytes());

            let should_write = if overwrite || !file_path.exists() {
                true
            } else {
                let disk_content = fs::read_to_string(&file_path).unwrap_or_default();
                let disk_hash = Self::fnv1a_64_hex(disk_content.as_bytes());
                if disk_hash == canonical_hash {
                    // Already up to date on disk; ensure hash manifest records it.
                    if recorded_hashes.get(&stack.name) != Some(&canonical_hash) {
                        recorded_hashes.insert(stack.name.clone(), canonical_hash.clone());
                        hashes_dirty = true;
                    }
                    false
                } else if let Some(prev_hash) = recorded_hashes.get(&stack.name) {
                    // Auto-upgrade ONLY if the user has never modified the previously seeded file.
                    *prev_hash == disk_hash
                } else if !has_hash_manifest && has_legacy_seed_version {
                    // One-time migration for legacy pre-hash ~/.config/minicode/stacks/ seeds
                    // (e.g. old onpkg-branded or hardcoded-version built-ins without `{{pkg:...}}`).
                    disk_content.contains("onpkg")
                        || (json.contains("{{pkg:") && !disk_content.contains("{{pkg:"))
                        || (disk_content.contains("\"eslint\"") && !json.contains("\"eslint\""))
                } else {
                    false
                }
            };

            if !should_write {
                continue;
            }

            fs::write(&file_path, &json).map_err(|e| ToolError::FileOp {
                path: file_path.display().to_string(),
                source: e,
            })?;
            recorded_hashes.insert(stack.name.clone(), canonical_hash);
            hashes_dirty = true;
            written.push(file_path);
        }

        if hashes_dirty {
            Self::save_builtin_hashes(target_dir, &recorded_hashes);
        }

        let version_stamp = target_dir.join(".seed_version");
        let _ = fs::write(&version_stamp, env!("CARGO_PKG_VERSION"));

        if !written.is_empty() {
            Self::clear_cache();
        }

        Ok(written)
    }

    /// Ensures the global stack database (`~/.config/minicode/stacks/*.json`) has all built-in
    /// templates seeded and safely auto-upgrades unmodified built-in JSONs when `minicode` ships
    /// updated templates, while preserving any user-customized stack JSONs untouched.
    /// Users can also explicitly force-refresh via `kit_stack_reset` / `minicode stack reset`.
    pub fn ensure_global_stack_db_seeded() {
        if GLOBAL_DB_SEEDED.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some(global_dir) = Self::global_stacks_db_dir() else {
            return;
        };
        let _ = Self::seed_builtin_stacks_to_dir(&global_dir, None, false);
    }

    /// Resets one or all built-in stack templates in `~/.config/minicode/stacks/` back to their
    /// canonical embedded definitions.
    pub fn reset_builtin_stacks(stack_name: Option<&str>) -> Result<Vec<PathBuf>> {
        let global_dir =
            Self::global_stacks_db_dir().ok_or_else(|| ToolError::InvalidArguments {
                name: "kit_stack_reset".to_string(),
                reason: "Could not determine user home directory for ~/.config/minicode/stacks"
                    .to_string(),
            })?;
        let paths = Self::seed_builtin_stacks_to_dir(&global_dir, stack_name, true)?;
        GLOBAL_DB_SEEDED.store(true, Ordering::SeqCst);
        Ok(paths)
    }

    /// Resolves the active on-disk JSON database path for a stack (`<workspace>/.minicode/stacks/<name>.json`
    /// or `~/.config/minicode/stacks/<name>.json`), if present on disk.
    pub fn resolve_stack_db_path(
        workspace_root: Option<&Path>,
        stack_name: &str,
    ) -> Option<PathBuf> {
        Self::ensure_global_stack_db_seeded();
        let safe = super::validate_safe_identifier(stack_name, "stack", "kit_stack_show").ok()?;
        let filename = format!("{}.json", safe.to_lowercase());
        if let Some(ws) = workspace_root {
            for sub in &[".minicode", ".minikit"] {
                let candidate = ws.join(sub).join("stacks").join(&filename);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        if let Some(global_dir) = Self::global_stacks_db_dir() {
            let candidate = global_dir.join(&filename);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    /// Returns the count of built-in stacks embedded in the binary.
    pub fn builtin_stack_count() -> usize {
        BUILTIN_STACKS_CACHE.len()
    }

    /// Checks whether `pkg_name` matches a built-in starter stack name or the default `"name"`
    /// field in any built-in stack's `package.json`.
    pub fn is_builtin_starter_package_name(pkg_name: &str) -> bool {
        let trimmed = pkg_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        if trimmed.to_ascii_lowercase().starts_with("minikit-") {
            return true;
        }
        BUILTIN_STACKS_CACHE.iter().any(|stack| {
            stack.name.eq_ignore_ascii_case(trimmed)
                || stack.files.iter().any(|sf| {
                    sf.path.trim_start_matches("./") == "package.json"
                        && serde_json::from_str::<serde_json::Value>(&sf.content)
                            .ok()
                            .and_then(|v| {
                                v.get("name").and_then(|n| n.as_str()).map(str::to_string)
                            })
                            .is_some_and(|n| n.eq_ignore_ascii_case(trimmed))
                })
        })
    }

    /// Returns all available stacks, prioritizing workspace-local (`.minicode/stacks/`) and
    /// user-global (`~/.config/minicode/stacks/`) database JSONs over embedded fallback definitions.
    pub fn get_all_stacks() -> Vec<Stack> {
        Self::get_all_stacks_for(None)
    }

    /// Zero-allocation check for whether `(rel_path, content_trimmed)` matches an unmodified starter file
    /// in any built-in stack or loaded custom/database stack.
    /// Avoids deep-cloning `BUILTIN_STACKS_CACHE` on every `write_file`.
    pub fn is_scaffold_file_content(
        workspace_root: Option<&Path>,
        rel_path: &str,
        content_trimmed: &str,
    ) -> bool {
        let clean_rel = rel_path.trim_start_matches("./");
        if clean_rel.eq_ignore_ascii_case("README.md")
            && (content_trimmed.starts_with(crate::constants::STARTER_README_BOILERPLATE_PREFIX)
                || (content_trimmed.contains(
                    "This repository follows the Three-Pillar Agent-First Documentation Standard inspired by [VoltAgent/awesome-design-md]",
                ) && content_trimmed
                    .contains("https://img.shields.io/badge/Agent_Ready-minicode-ffca85")))
        {
            return true;
        }
        let matches_scaffold_entry = |sf_path: &str, sf_content: &str| -> bool {
            if sf_path.trim_start_matches("./") != clean_rel {
                return false;
            }
            let sf_trimmed = sf_content.trim();
            if sf_trimmed == content_trimmed {
                return true;
            }
            // Also match `index.html` when `kit_stack_add` substituted `<title>minikit ...</title>` with `<title><project_name></title>`
            if clean_rel.ends_with("index.html") && sf_trimmed.contains("<title>minikit ") {
                if let (Some(s_start), Some(s_end), Some(c_start), Some(c_end)) = (
                    sf_trimmed.find("<title>"),
                    sf_trimmed.find("</title>"),
                    content_trimmed.find("<title>"),
                    content_trimmed.find("</title>"),
                ) {
                    if s_start < s_end && c_start < c_end {
                        return sf_trimmed[..s_start] == content_trimmed[..c_start]
                            && sf_trimmed[s_end..] == content_trimmed[c_end..];
                    }
                }
            }
            false
        };
        for stack in BUILTIN_STACKS_CACHE.iter() {
            for sf in &stack.files {
                if matches_scaffold_entry(&sf.path, &sf.content) {
                    return true;
                }
            }
        }
        // Check any already-cached disk stack directories without triggering disk I/O
        if let Ok(cache) = STACK_DIR_CACHE.read() {
            for entry in cache.values() {
                for stack in &entry.stacks {
                    for sf in &stack.files {
                        if matches_scaffold_entry(&sf.path, &sf.content) {
                            return true;
                        }
                    }
                }
            }
        }
        // Only inspect workspace custom stack directories if they exist on disk
        if let Some(ws) = workspace_root {
            let custom1 = ws.join(".minicode").join("stacks");
            let custom2 = ws.join(".minikit").join("stacks");
            if custom1.is_dir() || custom2.is_dir() {
                for stack in Self::get_all_stacks_for(Some(ws)) {
                    for sf in &stack.files {
                        if matches_scaffold_entry(&sf.path, &sf.content) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Returns all available stacks, loading from the local stack database in priority order:
    /// 1. Workspace `.minicode/stacks/*.json` & `.minikit/stacks/*.json`
    /// 2. Global user DB `~/.config/minicode/stacks/*.json` (auto-seeded on first run)
    /// 3. Embedded binary fallback (`BUILTIN_STACKS_CACHE`)
    pub fn get_all_stacks_for(workspace_root: Option<&Path>) -> Vec<Stack> {
        Self::ensure_global_stack_db_seeded();

        let mut stacks = BUILTIN_STACKS_CACHE.clone();
        let mut overridden_names: HashSet<String> = HashSet::new();

        let mut search_dirs = Vec::new();
        if let Some(ws) = workspace_root {
            if !ws.as_os_str().is_empty() {
                let s1 = ws.join(".minicode").join("stacks");
                let s2 = ws.join(".minikit").join("stacks");
                if !search_dirs.contains(&s1) {
                    search_dirs.push(s1);
                }
                if !search_dirs.contains(&s2) {
                    search_dirs.push(s2);
                }
            }
        } else if let Ok(cwd) = std::env::current_dir() {
            let s1 = cwd.join(".minicode").join("stacks");
            let s2 = cwd.join(".minikit").join("stacks");
            if !search_dirs.contains(&s1) {
                search_dirs.push(s1);
            }
            if !search_dirs.contains(&s2) {
                search_dirs.push(s2);
            }
        }
        if let Some(global_dir) = Self::global_stacks_db_dir() {
            if !search_dirs.contains(&global_dir) {
                search_dirs.push(global_dir);
            }
        }
        if let Some(home) = dirs::home_dir() {
            let s2 = home.join(".minikit").join("stacks");
            if !search_dirs.contains(&s2) {
                search_dirs.push(s2);
            }
        }

        for dir in search_dirs {
            let Some((current_mtime, current_count)) = Self::compute_dir_fingerprint(&dir) else {
                if let Ok(mut cache) = STACK_DIR_CACHE.write() {
                    cache.remove(&dir);
                }
                continue;
            };

            // Fast path: check read cache
            let cached_stacks = {
                let cache = STACK_DIR_CACHE.read().ok();
                cache.and_then(|c| {
                    c.get(&dir).and_then(|entry| {
                        if entry.last_mtime == current_mtime && entry.json_count == current_count {
                            Some(entry.stacks.clone())
                        } else {
                            None
                        }
                    })
                })
            };

            let dir_stacks = if let Some(hit) = cached_stacks {
                hit
            } else {
                let mut loaded = Vec::new();
                if let Ok(entries) = fs::read_dir(&dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() && path.extension().is_some_and(|e| e == "json") {
                            if let Ok(content) = fs::read_to_string(&path) {
                                if let Ok(stack) = serde_json::from_str::<Stack>(&content) {
                                    loaded.push(stack);
                                }
                            }
                        }
                    }
                }
                loaded.sort_by(|a, b| a.name.cmp(&b.name));
                if let Ok(mut cache) = STACK_DIR_CACHE.write() {
                    cache.insert(
                        dir.clone(),
                        DirectoryStackCache {
                            last_mtime: current_mtime,
                            json_count: current_count,
                            stacks: loaded.clone(),
                        },
                    );
                }
                loaded
            };

            for stack in dir_stacks {
                let lower_name = stack.name.to_lowercase();
                if overridden_names.contains(&lower_name) {
                    continue;
                }
                overridden_names.insert(lower_name);

                if let Some(existing) = stacks
                    .iter_mut()
                    .find(|s| s.name.eq_ignore_ascii_case(&stack.name))
                {
                    *existing = stack;
                } else {
                    stacks.push(stack);
                }
            }
        }

        stacks
    }

    /// Finds a stack by name across built-in and custom templates with alias resolution.
    #[allow(dead_code)]
    pub fn find_stack(name: &str) -> Option<Stack> {
        Self::find_stack_in_workspace(&PathBuf::new(), name)
    }

    fn resolve_custom_stack_file(
        workspace_root: &Path,
        name: &str,
        global: bool,
        tool_name: &str,
        create_dir: bool,
    ) -> Result<(String, PathBuf)> {
        let norm = name.trim().to_lowercase();
        if norm.is_empty() || norm.contains('/') || norm.contains('\\') || norm.contains("..") {
            return Err(ToolError::InvalidArguments {
                name: tool_name.to_string(),
                reason: format!(
                    "Invalid stack name '{}': must not contain path separators or traversal",
                    name
                ),
            }
            .into());
        }

        let target_dir = if global {
            let home = dirs::home_dir().ok_or_else(|| ToolError::InvalidArguments {
                name: tool_name.to_string(),
                reason: "Could not determine home directory".to_string(),
            })?;
            home.join(".config").join("minicode").join("stacks")
        } else {
            workspace_root.join(".minicode").join("stacks")
        };

        if create_dir {
            fs::create_dir_all(&target_dir).map_err(|e| ToolError::FileOp {
                path: target_dir.display().to_string(),
                source: e,
            })?;
        }

        let file_path = target_dir.join(format!("{}.json", norm));
        Ok((norm, file_path))
    }

    /// Creates a starter custom stack template JSON in `.minicode/stacks/<name>.json` (or globally in `~/.config/minicode/stacks/<name>.json`).
    pub fn create_custom_stack(
        workspace_root: &Path,
        name: &str,
        runtime: &str,
        global: bool,
    ) -> Result<PathBuf> {
        let (norm, file_path) =
            Self::resolve_custom_stack_file(workspace_root, name, global, "kit_stack_new", true)?;
        if file_path.exists() {
            return Err(ToolError::InvalidArguments {
                name: "kit_stack_new".to_string(),
                reason: format!(
                    "Custom stack template `{}` already exists at `{}`",
                    norm,
                    file_path.display()
                ),
            }
            .into());
        }

        let desc = format!("Custom {} stack template for {}", runtime, norm);
        let starter_stack = Stack {
            name: norm.clone(),
            runtime: runtime.trim().to_lowercase(),
            description: desc.clone(),
            packages: vec![],
            dev_packages: vec![],
            transitive_packages: vec![],
            files: vec![crate::tools::minikit::stacks::StackFile {
                path: "README.md".to_string(),
                content: super::sync::MiniKitSyncEngine::generate_awesome_readme_template(
                    &norm,
                    runtime.trim(),
                    &norm,
                    &desc,
                    &[],
                ),
                binary_content: None,
            }],
            hooks: vec![],
        };

        let json = serde_json::to_string_pretty(&starter_stack).map_err(|e| {
            ToolError::InvalidArguments {
                name: "kit_stack_new".to_string(),
                reason: format!("Failed to serialize stack JSON: {}", e),
            }
        })?;

        fs::write(&file_path, json).map_err(|e| ToolError::FileOp {
            path: file_path.display().to_string(),
            source: e,
        })?;

        Self::clear_cache();

        Ok(file_path)
    }

    /// Snapshots the current workspace or subproject into a reusable MiniKit stack template JSON
    /// in `.minicode/stacks/<name>.json` (or globally in `~/.config/minicode/stacks/<name>.json`).
    pub fn snapshot_workspace_to_stack(
        workspace_root: &Path,
        name: &str,
        description: Option<&str>,
        global: bool,
    ) -> Result<(PathBuf, usize, usize)> {
        let (norm, file_path) = Self::resolve_custom_stack_file(
            workspace_root,
            name,
            global,
            "kit_stack_snapshot",
            true,
        )?;

        // 1. Detect runtime and package manager
        let (runtime, _) = super::sync::MiniKitSyncEngine::detect_runtime(workspace_root);

        // 2. Extract dependencies from manifest or project config files
        let (packages, dev_packages) = Self::extract_dependencies_from_workspace(workspace_root);

        // 3. Collect files using ignore::WalkBuilder (respects .gitignore)
        let files = Self::collect_files_for_snapshot(workspace_root)?;
        let files_count = files.len();
        let packages_count = packages.len() + dev_packages.len();

        let desc = match description {
            Some(d) if !d.trim().is_empty() => d.trim().to_string(),
            _ => format!(
                "Snapshot template of {} ({} files, {} packages)",
                norm, files_count, packages_count
            ),
        };

        let stack = Stack {
            name: norm.clone(),
            runtime: runtime.to_string(),
            description: desc,
            packages,
            dev_packages,
            transitive_packages: vec![],
            files,
            hooks: vec![],
        };

        let json =
            serde_json::to_string_pretty(&stack).map_err(|e| ToolError::InvalidArguments {
                name: "kit_stack_snapshot".to_string(),
                reason: format!("Failed to serialize stack JSON: {}", e),
            })?;

        fs::write(&file_path, json).map_err(|e| ToolError::FileOp {
            path: file_path.display().to_string(),
            source: e,
        })?;

        Self::clear_cache();

        Ok((file_path, files_count, packages_count))
    }

    pub fn extract_dependencies_from_workspace(
        workspace_root: &Path,
    ) -> (Vec<String>, Vec<String>) {
        let mut packages = Vec::new();
        let mut dev_packages = Vec::new();
        let push_unique = |vec: &mut Vec<String>, item: &str| {
            if !vec.iter().any(|existing| existing == item) {
                vec.push(item.to_string());
            }
        };

        // 1. Check authoritative language manifests first (`package.json`, `Cargo.toml`, `requirements.txt`, `pubspec.yaml`)
        //    so `bun add` / `bun remove` / `cargo add` mutations are reflected immediately.
        let pkg_json = workspace_root.join("package.json");
        let mut had_lang_manifest = false;
        if pkg_json.exists() {
            had_lang_manifest = true;
            if let Ok(content) = fs::read_to_string(&pkg_json) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(deps) = val.get("dependencies").and_then(|d| d.as_object()) {
                        packages.extend(deps.keys().cloned());
                    }
                    if let Some(devs) = val.get("devDependencies").and_then(|d| d.as_object()) {
                        dev_packages.extend(devs.keys().cloned());
                    }
                }
            }
        }

        // 2. Check Cargo.toml (Rust)
        let cargo_toml = workspace_root.join("Cargo.toml");
        if cargo_toml.exists() {
            had_lang_manifest = true;
            if let Ok(content) = fs::read_to_string(&cargo_toml) {
                if let Ok(val) = toml::from_str::<toml::Value>(&content) {
                    if let Some(deps) = val.get("dependencies").and_then(|d| d.as_table()) {
                        packages.extend(deps.keys().cloned());
                    }
                    if let Some(devs) = val.get("dev-dependencies").and_then(|d| d.as_table()) {
                        dev_packages.extend(devs.keys().cloned());
                    }
                }
            }
        }

        // 3. Check pyproject.toml (Python / UV)
        let pyproject = workspace_root.join("pyproject.toml");
        if pyproject.exists() {
            had_lang_manifest = true;
            if let Ok(content) = fs::read_to_string(&pyproject) {
                if let Ok(val) = toml::from_str::<toml::Value>(&content) {
                    if let Some(deps) = val
                        .get("project")
                        .and_then(|p| p.get("dependencies"))
                        .and_then(|d| d.as_array())
                    {
                        for item in deps.iter().filter_map(|v| v.as_str()) {
                            let clean = item
                                .split(['=', '<', '>', '~', '!', ';', '['])
                                .next()
                                .unwrap_or("")
                                .trim();
                            if !clean.is_empty() {
                                push_unique(&mut packages, clean);
                            }
                        }
                    }
                    if let Some(dev_deps) = val
                        .get("dependency-groups")
                        .and_then(|g| g.get("dev"))
                        .and_then(|d| d.as_array())
                    {
                        for item in dev_deps.iter().filter_map(|v| v.as_str()) {
                            let clean = item
                                .split(['=', '<', '>', '~', '!', ';', '['])
                                .next()
                                .unwrap_or("")
                                .trim();
                            if !clean.is_empty() {
                                push_unique(&mut dev_packages, clean);
                            }
                        }
                    }
                }
            }
        }

        // 4. Check requirements.txt (Python)
        let req_txt = workspace_root.join("requirements.txt");
        if req_txt.exists() {
            had_lang_manifest = true;
            if let Ok(content) = fs::read_to_string(&req_txt) {
                for line in content.lines() {
                    let trimmed = line.split('#').next().unwrap_or("").trim();
                    if trimmed.is_empty() || trimmed.starts_with('-') {
                        continue;
                    }
                    let pkg_name = trimmed
                        .split(['=', '<', '>', '~', '!', ';', '['])
                        .next()
                        .unwrap_or("")
                        .trim();
                    if !pkg_name.is_empty() {
                        push_unique(&mut packages, pkg_name);
                    }
                }
            }
        }

        // 5. Check pubspec.yaml (Flutter/Dart) — only 2-space indented dependency keys
        let pubspec = workspace_root.join("pubspec.yaml");
        if pubspec.exists() {
            had_lang_manifest = true;
            if let Ok(content) = fs::read_to_string(&pubspec) {
                let mut in_deps = false;
                let mut in_dev_deps = false;
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("dependencies:") {
                        in_deps = true;
                        in_dev_deps = false;
                        continue;
                    } else if trimmed.starts_with("dev_dependencies:") {
                        in_deps = false;
                        in_dev_deps = true;
                        continue;
                    } else if !line.starts_with(' ')
                        && !line.starts_with('\t')
                        && line.contains(':')
                    {
                        in_deps = false;
                        in_dev_deps = false;
                    }

                    if (in_deps || in_dev_deps)
                        && line.starts_with("  ")
                        && !line.starts_with("    ")
                        && !trimmed.is_empty()
                        && !trimmed.starts_with('#')
                    {
                        if let Some((k, _)) = trimmed.split_once(':') {
                            let k = k.trim();
                            if k != "flutter" && k != "sdk" {
                                if in_deps {
                                    push_unique(&mut packages, k);
                                } else if in_dev_deps {
                                    push_unique(&mut dev_packages, k);
                                }
                            }
                        }
                    }
                }
            }
        }

        // Fallback: Check minikit.json or minicode.json only when no native language manifest exists
        if !had_lang_manifest && packages.is_empty() && dev_packages.is_empty() {
            for manifest_name in &[
                crate::constants::MINIKIT_MANIFEST_FILE,
                crate::constants::MINICODE_MANIFEST_FILE,
            ] {
                let manifest_path = workspace_root.join(manifest_name);
                if manifest_path.exists() {
                    if let Ok(content) = fs::read_to_string(&manifest_path) {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                            if let Some(pkgs) = val.get("packages").and_then(|p| p.as_array()) {
                                for p in pkgs.iter().filter_map(|p| p.as_str()) {
                                    push_unique(&mut packages, p);
                                }
                            }
                            if let Some(dev) = val.get("dev_packages").and_then(|d| d.as_array()) {
                                for d in dev.iter().filter_map(|d| d.as_str()) {
                                    push_unique(&mut dev_packages, d);
                                }
                            }
                            if !packages.is_empty() || !dev_packages.is_empty() {
                                break;
                            }
                        }
                    }
                }
            }
        }

        packages.sort();
        packages.dedup();
        dev_packages.sort();
        dev_packages.dedup();
        (packages, dev_packages)
    }

    fn collect_files_for_snapshot(
        workspace_root: &Path,
    ) -> Result<Vec<crate::tools::minikit::stacks::StackFile>> {
        let mut files = Vec::new();
        const MAX_FILE_SIZE: u64 = 512 * 1024; // 512 KB
        const MAX_TOTAL_FILES: usize = 500;
        const EXCLUDED_DIRS: &[&str] = &[
            ".git",
            ".minicode",
            ".minikit",
            "node_modules",
            "target",
            "dist",
            "build",
            ".next",
            "__pycache__",
            ".venv",
            "venv",
            ".turbo",
            ".cache",
        ];

        let walker = ignore::WalkBuilder::new(workspace_root)
            .hidden(false)
            .parents(!workspace_root.join(".git").exists())
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true)
            .filter_entry(|entry| {
                if entry.depth() > 0 && entry.file_type().is_some_and(|ft| ft.is_dir()) {
                    if let Some(name) = entry.file_name().to_str() {
                        return !EXCLUDED_DIRS.contains(&name);
                    }
                }
                true
            })
            .build();

        for entry in walker {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };

            let path = entry.path();
            if !path.is_file() {
                continue;
            }

            let rel = match path.strip_prefix(workspace_root) {
                Ok(r) => r,
                Err(_) => continue,
            };

            let rel_str = rel.to_string_lossy().replace('\\', "/");

            // Exclude meta-files, lockfiles, and secrets (.env*, private keys)
            let file_name = rel
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let is_secret_env = file_name == ".env"
                || (file_name.starts_with(".env.")
                    && file_name != ".env.example"
                    && file_name != ".env.sample"
                    && file_name != ".env.template");
            let should_exclude = is_secret_env
                || file_name.ends_with(".pem")
                || file_name.ends_with(".key")
                || file_name.ends_with(".p12")
                || rel_str.ends_with(".lock")
                || rel_str == "package-lock.json"
                || rel_str == "pnpm-lock.yaml"
                || rel_str == "yarn.lock"
                || rel_str == "bun.lockb"
                || rel_str == "bun.lock"
                || rel_str.ends_with(".sqlite")
                || rel_str.ends_with(".sqlite3")
                || rel_str.ends_with(".db")
                || rel_str.ends_with(".pyc")
                || rel_str.ends_with(".DS_Store");

            if should_exclude {
                continue;
            }

            if let Ok(metadata) = path.metadata() {
                if metadata.len() > MAX_FILE_SIZE {
                    continue;
                }
            }

            if let Ok(bytes) = fs::read(path) {
                match String::from_utf8(bytes) {
                    Ok(text) => {
                        files.push(crate::tools::minikit::stacks::StackFile {
                            path: rel_str,
                            content: text,
                            binary_content: None,
                        });
                    }
                    Err(e) => {
                        files.push(crate::tools::minikit::stacks::StackFile {
                            path: rel_str,
                            content: String::new(),
                            binary_content: Some(e.into_bytes()),
                        });
                    }
                }
            }

            if files.len() >= MAX_TOTAL_FILES {
                break;
            }
        }

        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    /// Deletes a custom stack template from `.minicode/stacks/<name>.json` (or globally `~/.config/minicode/stacks/`).
    pub fn delete_custom_stack(
        workspace_root: &Path,
        stack_name: &str,
        global: bool,
    ) -> Result<String> {
        let (norm, file_path) = Self::resolve_custom_stack_file(
            workspace_root,
            stack_name,
            global,
            "kit_stack_remove",
            false,
        )?;

        if file_path.exists() {
            fs::remove_file(&file_path).map_err(|e| ToolError::FileOp {
                path: file_path.display().to_string(),
                source: e,
            })?;
            Self::clear_cache();
            Ok(format!(
                "✔ Successfully removed custom stack template `{}` at `{}`",
                norm,
                file_path.display()
            ))
        } else {
            Err(ToolError::InvalidArguments {
                name: "kit_stack_remove".to_string(),
                reason: format!(
                    "Custom stack template `{}` not found at `{}`",
                    norm,
                    file_path.display()
                ),
            }
            .into())
        }
    }

    /// Finds a stack by name, prioritizing workspace-specific stacks in `.minicode/stacks`, with alias resolution.
    pub fn find_stack_in_workspace(workspace_root: &Path, name: &str) -> Option<Stack> {
        let raw_norm = name.trim().to_lowercase();
        let norm = raw_norm.replace(':', "-");
        let all = Self::get_all_stacks_for(if workspace_root.as_os_str().is_empty() {
            None
        } else {
            Some(workspace_root)
        });

        // 1. Exact match (also handles `stack:variant` shorthand normalized to `stack-variant`)
        if let Some(s) = all
            .iter()
            .find(|s| s.name.to_lowercase() == norm || s.name.to_lowercase() == raw_norm)
        {
            return Some(s.clone());
        }

        // 2. Canonical technology & variant aliases
        let alias = match norm.as_str() {
            "rust" | "cargo" | "rust-default" => "rust-cli",
            "axum" | "rust-api" | "rust-web" => "rust-axum",
            "tui" | "ratatui" => "rust-tui",
            "wasm" | "wasm-bindgen" => "rust-wasm",
            "rust-ws" | "cargo-workspace" => "rust-workspace",
            "go" | "golang" | "go-http" => "go-api",
            "fiber" => "go-fiber",
            "express" => "express-api",
            "elysia" => "elysia-api",
            "worker" | "workers" | "cloudflare" | "cf-worker" => "cloudflare-worker",
            "static" | "html" | "web" => "static-website",
            "scss" | "sass" | "html-scss" | "vanilla-scss" => "html-scss-ts",
            "html-tailwind" | "vanilla-ts" => "html-tailwind-ts",
            "vue" | "vue3" => "vue-vite",
            "solid" | "solidjs" => "solid-vite",
            "mcp" | "mcp-ts" => "mcp-server-ts",
            "mcp-py" | "mcp-python" => "mcp-server-py",
            "lib" | "npm-lib" | "tsdown" => "ts-lib",
            "extension" | "chrome" | "mv3" | "browser-ext" => "chrome-extension",
            "flutter" | "flutter-riverpod" | "riverpod" => "flutter-riverpod-my_app",
            "react" => "react-vite",
            "biome" | "react-biome" => "react-vite-biome",
            "tanstack" | "tanstack-router" => "tanstack-react",
            "astro" => "astro-site",
            "svelte" | "svelte5" => "sveltekit",
            "next" | "nextjs" | "next-full" => "next-template",
            "nextjs-minimal" => "next-minimal",
            "nextjs-drizzle" => "next-drizzle",
            "hono" => "hono-full",
            "drizzle" => "hono-drizzle",
            "monorepo" | "turbo" | "turborepo" => "bun-monorepo",
            "tauri" | "desktop" => "tauri-react",
            "python" | "py" => "fastapi",
            "polars" | "data" => "python-data",
            _ => norm.as_str(),
        };
        if let Some(s) = all.iter().find(|s| s.name.to_lowercase() == alias) {
            return Some(s.clone());
        }

        // 3. Guarded prefix match (requires >= 3 chars so empty or 1-char strings don't wildcard)
        if norm.len() < 3 {
            return None;
        }
        all.into_iter().find(|s| {
            let sn = s.name.to_lowercase();
            sn.starts_with(&norm)
        })
    }

    /// Checks if a stack name or path is a remote repository specification.
    pub fn is_remote_spec(name: &str) -> bool {
        crate::tools::minikit::remote::RemoteStackSpec::is_remote(name)
    }

    /// Inspects and displays information about a remote repository stack template.
    pub async fn show_remote(workspace_root: &Path, stack_name: &str) -> Result<String> {
        crate::tools::minikit::remote::MiniKitRemoteManager::show_remote(workspace_root, stack_name)
            .await
    }

    /// Scaffolds a stack into `target_dir` with default safe collision handling.
    pub async fn scaffold(
        workspace_root: &Path,
        stack_name: &str,
        target_dir_opt: Option<&str>,
        no_install: bool,
    ) -> Result<String> {
        Self::scaffold_with_options(
            workspace_root,
            stack_name,
            target_dir_opt,
            no_install,
            false,
            false,
        )
        .await
    }

    /// Scaffolds a stack with 3-tier dynamic version resolution, strict workspace path sandboxing,
    /// non-destructive collision guard (`force`), and optional `dry_run` preview.
    pub async fn scaffold_with_options(
        workspace_root: &Path,
        stack_name: &str,
        target_dir_opt: Option<&str>,
        no_install: bool,
        force: bool,
        dry_run: bool,
    ) -> Result<String> {
        if Self::is_remote_spec(stack_name) {
            return crate::tools::minikit::remote::MiniKitRemoteManager::scaffold_remote(
                workspace_root,
                stack_name,
                target_dir_opt,
                no_install,
            )
            .await;
        }

        let stack = Self::find_stack_in_workspace(workspace_root, stack_name).ok_or_else(|| {
            let available: Vec<String> = Self::get_all_stacks_for(Some(workspace_root))
                .into_iter()
                .map(|s| s.name)
                .collect();
            ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: format!(
                    "Stack `{}` not found. Available built-in and custom stacks: {}",
                    stack_name,
                    available.join(", ")
                ),
            }
        })?;

        let raw_dest: PathBuf = match target_dir_opt {
            Some(rel) if !rel.trim().is_empty() => {
                let p = Path::new(rel.trim());
                if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    workspace_root.join(p)
                }
            }
            _ => workspace_root.to_path_buf(),
        };
        let dest_dir = crate::sandbox::path::validate_path_in_workspace(workspace_root, &raw_dest)?;

        let project_name = dest_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app")
            .to_string();

        // Build per-scaffold render context (3-tier live -> 24h cache -> single-source LKG fallback)
        // Skip live network lookups when `no_install` is true (fast offline / test execution)
        let render_ctx = super::versions::ScaffoldRenderContext::build(
            &project_name,
            &stack.runtime,
            stack.files.iter().map(|f| f.content.as_str()),
            !no_install,
        )
        .await;

        // Pre-validate every template file path against path traversal before creating any directory or file
        let mut planned_writes: Vec<(
            &crate::tools::minikit::stacks::StackFile,
            String,
            PathBuf,
            bool,
        )> = Vec::with_capacity(stack.files.len());
        for f in &stack.files {
            let rendered_rel =
                super::versions::ScaffoldRenderContext::render_rel_path(&f.path, &project_name);
            let clean_rel_path = if rendered_rel.contains("/skills/") {
                rendered_rel.replacen("/skills/", "/packages/", 1)
            } else if rendered_rel.starts_with("skills/") {
                rendered_rel.replacen("skills/", "packages/", 1)
            } else {
                rendered_rel
            };
            let is_doc =
                clean_rel_path.starts_with(&format!("{}/", crate::constants::MINIKIT_DOCS_DIR));
            let base = if is_doc { workspace_root } else { &dest_dir };
            let file_path =
                super::validate_template_rel_path(base, &clean_rel_path, "kit_stack_add")?;
            planned_writes.push((f, clean_rel_path, file_path, is_doc));
        }

        if dry_run {
            let mut preview = format!(
                "🔍 **Dry-Run Preview: Stack `{}` -> `{}`**\n• Runtime: `{}`\n• Files planned: {}\n",
                stack.name,
                dest_dir.display(),
                stack.runtime,
                planned_writes.len()
            );
            if let Some(ver_summary) = render_ctx.resolution_summary() {
                preview.push_str(&format!("• Version Resolution: {}\n", ver_summary));
            }
            for (_, rel, path, _) in planned_writes.iter().take(30) {
                let status = if path.exists() {
                    if force {
                        "overwrite"
                    } else {
                        "exists (preserve)"
                    }
                } else {
                    "create"
                };
                preview.push_str(&format!("  ├── `{}` [{}]\n", rel, status));
            }
            if planned_writes.len() > 30 {
                preview.push_str(&format!(
                    "  ╰── ... and {} more files\n",
                    planned_writes.len() - 30
                ));
            }
            return Ok(preview);
        }

        fs::create_dir_all(&dest_dir).map_err(|e| ToolError::FileOp {
            path: dest_dir.display().to_string(),
            source: e,
        })?;

        let files_count = planned_writes.len();
        let mut skipped_collisions: Vec<String> = Vec::new();

        // 1. Write all validated template files with dynamic token rendering & collision guard
        for (f, clean_rel_path, file_path, is_doc) in planned_writes {
            if is_doc && file_path.exists() {
                continue;
            }
            // Safe collision guard: if a non-doc file already exists and has custom user content,
            // preserve it unless `force = true`.
            if !force && file_path.exists() {
                let is_untouched_starter =
                    fs::read_to_string(&file_path).ok().is_some_and(|existing| {
                        existing.trim().is_empty()
                            || Self::is_scaffold_file_content(
                                Some(workspace_root),
                                &clean_rel_path,
                                existing.trim(),
                            )
                    });
                if !is_untouched_starter {
                    skipped_collisions.push(clean_rel_path);
                    continue;
                }
            }

            if let Some(parent) = file_path.parent() {
                fs::create_dir_all(parent).map_err(|e| ToolError::FileOp {
                    path: parent.display().to_string(),
                    source: e,
                })?;
            }

            if let Some(bin) = &f.binary_content {
                fs::write(&file_path, bin).map_err(|e| ToolError::FileOp {
                    path: file_path.display().to_string(),
                    source: e,
                })?;
            } else {
                let rendered = render_ctx.render(&f.content);
                let content_to_write = if clean_rel_path.ends_with("index.html")
                    && rendered.contains("<title>minikit ")
                {
                    if let (Some(t_start), Some(t_end)) =
                        (rendered.find("<title>minikit "), rendered.find("</title>"))
                    {
                        if t_start < t_end {
                            format!(
                                "{}<title>{}</title>{}",
                                &rendered[..t_start],
                                project_name,
                                &rendered[t_end + "</title>".len()..]
                            )
                        } else {
                            rendered
                        }
                    } else {
                        rendered
                    }
                } else {
                    rendered
                };
                fs::write(&file_path, &content_to_write).map_err(|e| ToolError::FileOp {
                    path: file_path.display().to_string(),
                    source: e,
                })?;
            }
        }

        // 2. Dynamically resolve matching skills from the catalog using stack files & package dependencies
        let stack_file_paths: Vec<String> = stack.files.iter().map(|f| f.path.clone()).collect();
        let mut stack_packages = stack.packages.clone();
        stack_packages.extend(stack.dev_packages.clone());
        let mut active_skills = super::skills::MiniKitSkillsManager::resolve_skills_for_stack(
            &dest_dir,
            &stack_file_paths,
            &stack_packages,
        );
        active_skills.retain(|s| !s.starts_with("minikit-") && !s.starts_with("pkg-"));

        // Install resolved active workflow skills into target workspace .minicode/skills/
        // Security: NEVER bypass VaultError::SecurityGateRejected!
        let vault_store = crate::vault::store::VaultStore::new(&dest_dir);
        for skill_name in &active_skills {
            if let Err(err) = vault_store.load_to_project(skill_name) {
                tracing::warn!(
                    skill = %skill_name,
                    error = %err,
                    "Skipped installing skill during stack scaffold (respecting MiniVault / SkillSpector gate)"
                );
            }
        }

        let manifest = serde_json::json!({
            "name": project_name,
            "version": "0.1.0",
            "runtime": stack.runtime,
            "package_manager": stack.runtime,
            "stack": stack.name,
            "description": stack.description,
            "packages": stack.packages,
            "dev_packages": stack.dev_packages,
            "active_skills": active_skills.clone()
        });

        let manifest_path = dest_dir.join(crate::constants::MINIKIT_MANIFEST_FILE);
        let manifest_json = serde_json::to_string_pretty(&manifest).unwrap_or_default();
        fs::write(&manifest_path, &manifest_json).ok();
        if dest_dir != workspace_root {
            let root_manifest = workspace_root.join(crate::constants::MINIKIT_MANIFEST_FILE);
            if !root_manifest.exists() {
                fs::write(&root_manifest, &manifest_json).ok();
            }
        }

        let has_lucide = stack
            .files
            .iter()
            .any(|f| f.content.contains("lucide-react"))
            || stack.packages.iter().any(|d| d == "lucide-react")
            || stack.dev_packages.iter().any(|d| d == "lucide-react");
        let has_frontend = stack.files.iter().any(|f| {
            f.path.ends_with(".tsx")
                || f.path.ends_with(".jsx")
                || f.path.ends_with(".vue")
                || f.path.ends_with(".html")
        });
        let has_react_components = stack
            .files
            .iter()
            .any(|f| f.path.ends_with(".tsx") || f.path.ends_with(".jsx"));
        let is_static_web =
            stack.files.iter().any(|f| f.path == "index.html") && !has_react_components;
        let starter_code_files: Vec<String> = stack
            .files
            .iter()
            .filter(|f| {
                f.binary_content.is_none()
                    && !f.path.starts_with("minikit_docs/")
                    && !f.path.starts_with(".minicode/")
            })
            .take(24)
            .map(|f| format!("`{}`", f.path))
            .collect();

        // 3. Generate .minicode/minicode.md canonical workspace instructions
        let mut convention_rules = vec![
            "All project specifications and task tracking live under `minikit_docs/`.".to_string(),
            format!("Use `{}` as the runtime / package manager.", stack.runtime),
            format!("Follow standard {} best practices.", stack.runtime),
            "Code Modification: Use `patch_file` for targeted edits to single files. Use `replace_in_files` ONLY when applying the exact same pattern replacement across 2 or more files simultaneously.".to_string(),
        ];
        if has_frontend {
            convention_rules.push("Lighting & Glows: Use CSS radial gradients instead of massive blur filters (`blur-[128px]`) to ensure clean rendering in headless browsers.".to_string());
            convention_rules.push("UI & Layout: Fixed navbars require adequate hero top-padding (`pt-28`+ or equivalent CSS top padding) to avoid title overlap. Animations must initialize with visible content.".to_string());
        }
        if has_lucide {
            convention_rules.push("Brand Icons: Modern `lucide-react` does NOT export brand icons (Github, Twitter, Discord, Google, LinkedIn). Render brand icons as inline `<svg>` elements with `viewBox=\"0 0 24 24\"` or standard UI icons (`Globe`, `Terminal`, `Share2`).".to_string());
        }
        if has_react_components {
            convention_rules.push("Modular Architecture: Avoid monolithic single-file pages. Split landing pages into modular section components (<200 lines each) under `src/components/`.".to_string());
            convention_rules.push("React Hooks v7 Lint (`react-hooks/set-state-in-effect`): Never call `setState` synchronously inside a `useEffect` body (e.g. `if (cond) { setDone(true); return; }`). Initialize state lazily via `useState(() => ...)` or derive values during render, and only call `setState` inside async/timer/observer/event callbacks.".to_string());
        } else if is_static_web {
            convention_rules.push("Starter Files & Modular ES6: Update or overwrite the scaffolded starter files (`index.html`, `style.css`, `app.js`) directly instead of creating duplicate filenames (do not create `styles.css` alongside `style.css` or leave an unused root `app.js` when adding ES modules under `js/`).".to_string());
        }
        let numbered_conventions = convention_rules
            .iter()
            .enumerate()
            .map(|(i, rule)| format!("{}. {}", i + 1, rule))
            .collect::<Vec<_>>()
            .join("\n");

        let minicode_md = format!(
            "# {} — Agent Guidelines & Repository Instructions 🧠\n\n\
            > Scaffolded with `minicode` + `MiniKit` native stack engine.\n\n\
            ## Project Summary\n\
            - **Name:** `{}`\n\
            - **Stack:** `{}`\n\
            - **Runtime / Package Manager:** `{}`\n\
            - **Description:** {}\n\n\
            ## Architecture & Conventions\n\
            {}\n",
            project_name,
            project_name,
            stack.name,
            stack.runtime,
            stack.description,
            numbered_conventions
        );
        let dest_minicode_dir = dest_dir.join(crate::constants::WORKSPACE_DIR_NAME);
        let _ = fs::create_dir_all(&dest_minicode_dir);
        fs::write(
            dest_dir.join(crate::constants::MINICODE_MD_FILE),
            &minicode_md,
        )
        .ok();
        if dest_dir != workspace_root {
            let root_minicode_md = workspace_root.join(crate::constants::MINICODE_MD_FILE);
            if !root_minicode_md.exists() {
                let _ =
                    fs::create_dir_all(workspace_root.join(crate::constants::WORKSPACE_DIR_NAME));
                fs::write(&root_minicode_md, &minicode_md).ok();
            }
        }

        // 4. Generate initial workflow docs under dest_dir
        let docs_dir = dest_dir.join(crate::constants::MINIKIT_DOCS_DIR);
        super::sync::MiniKitSyncEngine::ensure_workflow_docs(
            &docs_dir,
            &project_name,
            &stack.runtime,
        );
        if dest_dir != workspace_root {
            let root_docs = workspace_root.join(crate::constants::MINIKIT_DOCS_DIR);
            if !root_docs.exists() {
                super::sync::MiniKitSyncEngine::ensure_workflow_docs(
                    &root_docs,
                    &project_name,
                    &stack.runtime,
                );
            }
        }

        // 4b. Ensure an awesome-design-md style README.md exists in dest_dir (upgrading any 19-line starter stub)
        let readme_path = dest_dir.join("README.md");
        let is_starter_readme_stub = fs::read_to_string(&readme_path).is_ok_and(|c| {
            c.trim_start()
                .starts_with(crate::constants::STARTER_README_BOILERPLATE_PREFIX)
        });
        if !readme_path.exists() || is_starter_readme_stub {
            let readme_content = super::sync::MiniKitSyncEngine::generate_awesome_readme_template(
                &project_name,
                &stack.runtime,
                &stack.name,
                &stack.description,
                &stack.packages,
            );
            let _ = fs::write(&readme_path, readme_content);
        }

        // 5. Post-scaffold install hooks
        let mut install_msg = String::new();
        if !no_install {
            install_msg = Self::run_package_installer(&stack.runtime, &dest_dir).await;
        }

        let has_starter_layout = stack.files.iter().any(|f| {
            f.path.contains("RootLayout") || f.path.contains("Navbar") || f.path.contains("Footer")
        });
        let mut guidance_lines = Vec::new();
        if has_starter_layout {
            guidance_lines.push("• ⚡ Layout Architecture: This starter template already includes a global layout wrapper (e.g. `src/layouts/RootLayout.tsx` with `<Navbar />` and `<Footer />`).\n  DO NOT duplicate `<Navbar />` or `<Footer />` inside page components (`HomePage.tsx`). Modify `RootLayout.tsx` or the existing components directly to customize navigation.".to_string());
        }
        let starter_files_display = if starter_code_files.is_empty() {
            "`index.html`, `src/main.rs`".to_string()
        } else {
            starter_code_files.join(", ")
        };
        if is_static_web {
            guidance_lines.push(format!(
                "• 📝 Starter Files & Overwrite:\n  - Existing files: {}\n  - Read multiple starter files in one turn with `batch_read(paths=[...])` (never use `exec_cmd(\"cat/find ...\")`).\n  - Update or overwrite these exact files (`overwrite: true` in `write_file` or `patch_file`) instead of creating duplicate filenames.",
                starter_files_display
            ));
        } else {
            guidance_lines.push(format!(
                "• 📝 Starter Files & Overwrite:\n  - Existing files: {}\n  - Read multiple starter files in one turn with `batch_read(paths=[...])` (never use `exec_cmd(\"cat/find ...\")`).\n  - When replacing starter files, pass `overwrite: true` in `write_file` or use `patch_file`.",
                starter_files_display
            ));
        }

        if has_lucide {
            guidance_lines.push("• 🎨 Brand Icons: `lucide-react` does NOT export brand icons (`Github`, `Twitter`, `Discord`).\n  Always render brand icons as inline `<svg>` elements or use standard UI icons (`Code`, `Globe`, `Share2`, `Terminal`).".to_string());
        }

        if has_frontend {
            guidance_lines.push("• 💡 Lighting & Ambient Glows: In headless browser / CI environments, extreme CSS blur filters (e.g. `blur-[128px]`) are dropped by software rasterizers (SwiftShader).\n  Build ambient background glows with CSS radial gradients (e.g. `radial-gradient(circle, rgba(...) 0%, transparent 70%)`), which render crisply in both hardware GPU and headless capture.".to_string());
            guidance_lines.push("• 📐 Layout, Fixed Navbar Spacing & Mobile Code Wrapping: When using fixed or floating top navbars (`fixed top-0`, `fixed top-4`), add adequate top padding to the page or hero section (`pt-28` or `pt-32`) so headings are never occluded. In terminal/CLI preview cards, wrap long prompt or command lines cleanly on `375px` mobile viewports (`whitespace-pre-wrap break-words`) instead of clipping horizontally.".to_string());
            if has_react_components {
                guidance_lines.push("• 🎬 Animation & GSAP Invariant: Register plugins globally ONCE in the entrypoint (`main.tsx` or `App.tsx`) with `gsap.registerPlugin(ScrollTrigger)`.\n  In child components, only import what is actively used (avoid TS6133 unused imports) and keep initial element states visible for headless screenshots.".to_string());
            }
        }

        // Handoff: point at the natural next subsystems so one tool leads to the next.
        let framework_hint = if stack
            .files
            .iter()
            .any(|f| f.path.ends_with(".tsx") || f.path.ends_with(".jsx"))
        {
            Some("react")
        } else if stack.files.iter().any(|f| f.path.ends_with(".html")) {
            Some("css")
        } else {
            None
        };
        // Ensure .gitignore in dest_dir excludes build artifacts, package caches, .minicode/,
        // generated package reference docs (`minikit_docs/packages/`, `index.md`, `log.md`), and
        // `minikit.json`, while keeping `minikit_docs/core/*.md` trackable so README spec links work.
        let gitignore_path = dest_dir.join(".gitignore");
        if gitignore_path.exists() {
            if let Ok(mut gi) = std::fs::read_to_string(&gitignore_path) {
                let mut changed = false;
                let ignores_whole_minikit_docs = gi.lines().any(|l| {
                    matches!(
                        l.trim(),
                        "minikit_docs" | "minikit_docs/" | "/minikit_docs" | "/minikit_docs/"
                    )
                });
                for entry in [
                    "node_modules",
                    "dist",
                    "dist-ssr",
                    ".minicode/",
                    "screenshots/",
                    "minikit_docs/packages/",
                    "minikit_docs/index.md",
                    "minikit_docs/log.md",
                    "minikit.json",
                ] {
                    if ignores_whole_minikit_docs && entry.starts_with("minikit_docs/") {
                        continue;
                    }
                    if !gi
                        .lines()
                        .any(|l| l.trim() == entry || l.trim() == entry.trim_end_matches('/'))
                    {
                        if !gi.ends_with('\n') {
                            gi.push('\n');
                        }
                        gi.push_str(entry);
                        gi.push('\n');
                        changed = true;
                    }
                }
                if changed {
                    let _ = std::fs::write(&gitignore_path, gi);
                }
            }
        } else {
            let default_gitignore = "\
# Dependencies & build output
node_modules
dist
dist-ssr
build
.next
target
.venv
__pycache__
*.log
*.local
.DS_Store

# minicode & minikit metadata (core specs in minikit_docs/core/ stay tracked)
.minicode/
screenshots/
minikit_docs/packages/
minikit_docs/index.md
minikit_docs/log.md
minikit.json
";
            let _ = std::fs::write(&gitignore_path, default_gitignore);
        }

        // Automatically initialize a Git repository if neither dest_dir nor workspace_root has one yet,
        // so `power_review`, `git diff`, and auto-commits work out of the box on newly scaffolded projects.
        if !dest_dir.join(".git").exists() && !workspace_root.join(".git").exists() {
            let _ = std::process::Command::new("git")
                .arg("init")
                .current_dir(&dest_dir)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }

        guidance_lines.push("Next steps:".to_string());
        guidance_lines.push(
            "1. Read .minicode/minicode.md and the generated entry files before editing; extend the template instead of rewriting it.".to_string(),
        );
        guidance_lines.push(
            "2. Right-sized planning: call create_plan (2-3 steps for small tasks, 4-8+ verifiable steps for medium/large tasks), then update_progress as each step finishes.".to_string(),
        );
        if let Some(fw) = framework_hint {
            guidance_lines.push(format!(
                "3. UI: block_palettes for colour tokens and block_search(query=\"hero\", framework=\"{}\", include_code=true) for section components.",
                fw
            ));
            if fw == "react" {
                guidance_lines.push(
                    "• Brand Icons: lucide-react does NOT export brand icons (Github, Twitter, Discord). Use inline <svg> or UI icons (Globe, Terminal).".to_string()
                );
                guidance_lines.push(
                    "• Modular Sections: Split page sections into separate components under src/components/ (<200 lines each).".to_string()
                );
            }
        }
        guidance_lines.push(
            "4. Run it with minitask(action=\"start\", ...) using the template's dev script and verify with browser_navigate or tests.".to_string(),
        );

        let layout_notice = if guidance_lines.is_empty() {
            String::new()
        } else {
            format!("\n{}", guidance_lines.join("\n"))
        };

        let skills_summary = if active_skills.is_empty() {
            "none".to_string()
        } else {
            format!(
                "{} (loaded in `.minicode/skills/` & active in session)",
                active_skills.join(", ")
            )
        };

        let version_line = render_ctx
            .resolution_summary()
            .map(|s| format!("• Dependencies: {}\n", s))
            .unwrap_or_default();
        let collision_line = if skipped_collisions.is_empty() {
            String::new()
        } else {
            format!(
                "• Preserved existing files ({} skipped; pass `force: true` to overwrite): {}\n",
                skipped_collisions.len(),
                skipped_collisions.join(", ")
            )
        };

        Ok(format!(
            "✔ Successfully scaffolded stack `{}` in `{}`\n\
            • Files created: {} files\n\
            • Manifest: minikit.json, .minicode/minicode.md, minikit_docs/\n\
            • Active Skills: {}\n\
            • Runtime: {}\n{}{}{}{}",
            stack.name,
            dest_dir.display(),
            files_count.saturating_sub(skipped_collisions.len()),
            skills_summary,
            stack.runtime,
            version_line,
            collision_line,
            install_msg,
            layout_notice
        ))
    }

    /// Automatically runs the best available package installer for the runtime with manifest checks
    /// and fallback package-manager chains (`bun -> pnpm -> npm -> yarn`, `uv -> pip`).
    pub async fn run_package_installer(runtime: &str, dest_dir: &Path) -> String {
        if runtime.eq_ignore_ascii_case("static") || runtime.eq_ignore_ascii_case("none") {
            return "• Package install: ℹ Static stack (zero build dependencies required)."
                .to_string();
        }

        let candidates: Vec<(&str, Vec<&str>, &[&str])> = match runtime {
            "bun" => vec![
                ("bun", vec!["install", "--no-progress"], &["package.json"]),
                ("pnpm", vec!["install"], &["package.json"]),
                (
                    "npm",
                    vec!["install", "--no-audit", "--no-fund"],
                    &["package.json"],
                ),
                ("yarn", vec!["install"], &["package.json"]),
            ],
            "pnpm" => vec![
                ("pnpm", vec!["install"], &["package.json"]),
                ("bun", vec!["install", "--no-progress"], &["package.json"]),
                (
                    "npm",
                    vec!["install", "--no-audit", "--no-fund"],
                    &["package.json"],
                ),
            ],
            "yarn" => vec![
                ("yarn", vec!["install"], &["package.json"]),
                (
                    "npm",
                    vec!["install", "--no-audit", "--no-fund"],
                    &["package.json"],
                ),
            ],
            "npm" | "node" => vec![
                (
                    "npm",
                    vec!["install", "--no-audit", "--no-fund"],
                    &["package.json"],
                ),
                ("bun", vec!["install", "--no-progress"], &["package.json"]),
            ],
            "uv" | "python" => vec![
                ("uv", vec!["sync"], &["pyproject.toml"]),
                (
                    "pip",
                    vec!["install", "-r", "requirements.txt"],
                    &["requirements.txt"],
                ),
            ],
            "cargo" | "rust" => vec![("cargo", vec!["check"], &["Cargo.toml"])],
            "flutter" | "dart" => vec![("flutter", vec!["pub", "get"], &["pubspec.yaml"])],
            "go" | "golang" => vec![("go", vec!["mod", "tidy"], &["go.mod"])],
            _ => {
                return "• Package install: ℹ Skipped auto-install (no installer for runtime)."
                    .to_string()
            }
        };

        // Pick first candidate whose required manifest exists AND binary is on PATH
        let mut selected: Option<(&str, Vec<&str>)> = None;
        let mut manifest_present = false;
        for (cmd, args, required_files) in &candidates {
            if required_files.iter().any(|f| dest_dir.join(f).exists()) {
                manifest_present = true;
                if which::which(cmd).is_ok() {
                    selected = Some((*cmd, args.clone()));
                    break;
                }
            }
        }

        if !manifest_present {
            return format!(
                "• Package install: ℹ Skipped (`{}` manifest not present in `{}`).",
                runtime,
                dest_dir.display()
            );
        }

        let Some((cmd, args)) = selected else {
            let first = &candidates[0];
            return format!(
                "• Package install: ℹ No compatible package manager found in PATH for `{}`. Run `{} {}` manually.",
                runtime,
                first.0,
                first.1.join(" ")
            );
        };

        let mut command = tokio::process::Command::new(cmd);
        command
            .args(&args)
            .current_dir(dest_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);

        match tokio::time::timeout(std::time::Duration::from_secs(90), command.output()).await {
            Ok(Ok(output)) if output.status.success() => {
                format!(
                    "• Package install: ✔ `{} {}` completed successfully.",
                    cmd,
                    args.join(" ")
                )
            }
            Ok(Ok(output)) => {
                let err = String::from_utf8_lossy(&output.stderr);
                let out_s = String::from_utf8_lossy(&output.stdout);
                let detail = err
                    .lines()
                    .chain(out_s.lines())
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("exited with non-zero status");
                format!(
                    "• Package install: ⚠ `{} {}` exited with error: {}",
                    cmd,
                    args.join(" "),
                    detail
                )
            }
            Ok(Err(e)) => {
                format!(
                    "• Package install: ℹ Failed to launch `{}` ({}). Run `{} {}` manually.",
                    cmd,
                    e,
                    cmd,
                    args.join(" ")
                )
            }
            Err(_) => {
                format!(
                    "• Package install: ⚠ `{} {}` timed out after 90s. Run `{}` manually if needed.",
                    cmd,
                    args.join(" "),
                    cmd
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn test_custom_workspace_stack_scaffolding() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        // 1. Create a custom stack template in .minicode/stacks/my-custom.json
        let stacks_dir = ws.join(".minicode").join("stacks");
        fs::create_dir_all(&stacks_dir).unwrap();

        let custom_stack = serde_json::json!({
            "name": "my-custom",
            "runtime": "bun",
            "description": "My custom microservice template",
            "packages": ["hono"],
            "dev_packages": ["typescript"],
            "files": [
                {
                    "path": "src/index.ts",
                    "content": "import { Hono } from 'hono';\nconst app = new Hono();\nexport default app;"
                }
            ]
        });
        fs::write(
            stacks_dir.join("my-custom.json"),
            serde_json::to_string_pretty(&custom_stack).unwrap(),
        )
        .unwrap();

        // 2. Discover stack
        let found = MiniKitScaffolder::find_stack_in_workspace(ws, "my-custom");
        assert!(found.is_some());
        let stack = found.unwrap();
        assert_eq!(stack.name, "my-custom");
        assert_eq!(stack.files.len(), 1);

        // 3. Scaffold stack
        let target = ws.join("service-output");
        let res =
            MiniKitScaffolder::scaffold(ws, "my-custom", Some(target.to_str().unwrap()), true)
                .await
                .unwrap();
        assert!(res.contains("Successfully scaffolded stack `my-custom`"));
        assert!(target.join("src/index.ts").exists());
        assert!(target.join("minikit.json").exists());
        assert!(target.join(crate::constants::MINICODE_MD_FILE).exists());
    }

    #[test]
    fn test_create_custom_stack() {
        let temp = TempDir::new().unwrap();
        let path = MiniKitScaffolder::create_custom_stack(temp.path(), "my-starter", "bun", false)
            .unwrap();
        assert!(path.exists());
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("\"name\": \"my-starter\""));
        assert!(content.contains("\"runtime\": \"bun\""));

        let found = MiniKitScaffolder::find_stack_in_workspace(temp.path(), "my-starter");
        assert!(found.is_some());
    }

    #[tokio::test]
    async fn test_snapshot_workspace_to_stack_and_scaffold_lifecycle() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        // 1. Create realistic project files
        let src = ws.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("index.ts"),
            "import { Hono } from 'hono';\nexport const app = new Hono();\n",
        )
        .unwrap();
        fs::write(
            ws.join("README.md"),
            "# Sample Project\nSnapshot test project\n",
        )
        .unwrap();

        let pkg_json = serde_json::json!({
            "name": "sample-project",
            "dependencies": {
                "hono": "^4.0.0",
                "@hono/node-server": "^1.0.0"
            },
            "devDependencies": {
                "typescript": "^5.0.0",
                "@types/node": "^20.0.0"
            }
        });
        fs::write(
            ws.join("package.json"),
            serde_json::to_string_pretty(&pkg_json).unwrap(),
        )
        .unwrap();

        // 2. Perform snapshot
        let (stack_path, files_count, pkgs_count) = MiniKitScaffolder::snapshot_workspace_to_stack(
            ws,
            "snap-api",
            Some("Snapshot of API"),
            false,
        )
        .unwrap();

        assert!(stack_path.exists());
        assert_eq!(files_count, 3); // src/index.ts, README.md, package.json
        assert_eq!(pkgs_count, 4); // 2 deps + 2 devDeps

        // 3. Find and verify stack
        let found = MiniKitScaffolder::find_stack_in_workspace(ws, "snap-api");
        assert!(found.is_some());
        let stack = found.unwrap();
        assert_eq!(stack.name, "snap-api");
        assert_eq!(stack.description, "Snapshot of API");
        assert!(stack.packages.contains(&"hono".to_string()));
        assert!(stack.dev_packages.contains(&"typescript".to_string()));

        // 4. Scaffold from this snapshot into a new directory
        let out_dir = temp.path().join("generated-app");
        let scaffold_res =
            MiniKitScaffolder::scaffold(ws, "snap-api", Some(out_dir.to_str().unwrap()), true)
                .await
                .unwrap();

        assert!(scaffold_res.contains("Successfully scaffolded stack `snap-api`"));
        assert!(out_dir.join("src/index.ts").exists());
        assert!(out_dir.join("package.json").exists());
        assert!(out_dir.join("README.md").exists());
        assert!(out_dir.join("minikit.json").exists());
    }

    #[test]
    fn test_snapshot_excludes_vcs_and_build_artifacts() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        // Create normal file
        fs::create_dir_all(ws.join("src")).unwrap();
        fs::write(ws.join("src/main.rs"), "fn main() {}").unwrap();

        // Create git and build directories
        fs::create_dir_all(ws.join(".git/objects")).unwrap();
        fs::write(ws.join(".git/HEAD"), "ref: refs/heads/main").unwrap();
        fs::create_dir_all(ws.join("target/debug")).unwrap();
        fs::write(ws.join("target/debug/bin"), "binary").unwrap();
        fs::create_dir_all(ws.join("node_modules/pkg")).unwrap();
        fs::write(ws.join("node_modules/pkg/index.js"), "module").unwrap();
        fs::write(ws.join("Cargo.lock"), "# lockfile").unwrap();

        let (stack_path, files_count, _) =
            MiniKitScaffolder::snapshot_workspace_to_stack(ws, "clean-snap", None, false).unwrap();

        assert!(stack_path.exists());
        // Only src/main.rs should be included
        assert_eq!(files_count, 1);
        let stack = MiniKitScaffolder::find_stack_in_workspace(ws, "clean-snap").unwrap();
        assert_eq!(stack.files.len(), 1);
        assert_eq!(stack.files[0].path, "src/main.rs");
    }

    #[test]
    fn test_snapshot_invalid_names() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        assert!(MiniKitScaffolder::snapshot_workspace_to_stack(ws, "", None, false).is_err());
        assert!(
            MiniKitScaffolder::snapshot_workspace_to_stack(ws, "../traversal", None, false)
                .is_err()
        );
        assert!(
            MiniKitScaffolder::snapshot_workspace_to_stack(ws, "sub/dir", None, false).is_err()
        );
    }

    #[test]
    fn test_stack_cache_mtime_invalidation_lifecycle() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        MiniKitScaffolder::clear_cache();

        // 1. Initial count
        let initial_count = MiniKitScaffolder::get_all_stacks_for(Some(ws)).len();

        // 2. Create custom stack
        MiniKitScaffolder::create_custom_stack(ws, "cached-test", "bun", false).unwrap();

        // 3. get_all_stacks_for should immediately see it (cache cleared on create)
        let with_custom = MiniKitScaffolder::get_all_stacks_for(Some(ws));
        assert_eq!(with_custom.len(), initial_count + 1);
        assert!(with_custom.iter().any(|s| s.name == "cached-test"));

        // 4. Repeated call hits cache
        let cached_hit = MiniKitScaffolder::get_all_stacks_for(Some(ws));
        assert_eq!(cached_hit.len(), initial_count + 1);

        // 5. Delete stack
        MiniKitScaffolder::delete_custom_stack(ws, "cached-test", false).unwrap();
        let after_delete = MiniKitScaffolder::get_all_stacks_for(Some(ws));
        assert_eq!(after_delete.len(), initial_count);
        assert!(!after_delete.iter().any(|s| s.name == "cached-test"));
    }

    #[tokio::test]
    async fn test_scaffold_static_website_tailors_minicode_md_and_package_docs() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        let res = MiniKitScaffolder::scaffold(ws, "static-website", None, true)
            .await
            .unwrap();
        assert!(res.contains("Successfully scaffolded stack `static-website`"));
        assert!(res.contains("`index.html`, `style.css`, `app.js`"));
        assert!(!res.contains("lucide-react"));

        let minicode_md = fs::read_to_string(ws.join(crate::constants::MINICODE_MD_FILE)).unwrap();
        assert!(minicode_md.contains("Starter Files & Modular ES6"));
        assert!(!minicode_md.contains("lucide-react"));
        assert!(!minicode_md.contains("src/components/"));

        assert!(!ws.join("minikit_docs/packages/minikit_react.md").exists());
    }

    #[test]
    fn test_seed_builtin_stacks_and_database_first_override() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();
        let db_dir = ws.join(".minicode").join("stacks");

        // 1. Seed all built-in stacks into db_dir
        let seeded = MiniKitScaffolder::seed_builtin_stacks_to_dir(&db_dir, None, false).unwrap();
        assert_eq!(seeded.len(), MiniKitScaffolder::builtin_stack_count());
        assert!(db_dir.join("react-vite.json").exists());
        assert!(db_dir.join("react-vite-full.json").exists());

        // 2. Customize react-vite.json on disk
        let rv_path = db_dir.join("react-vite.json");
        let mut rv_stack: Stack =
            serde_json::from_str(&fs::read_to_string(&rv_path).unwrap()).unwrap();
        rv_stack.description = "Customized React Vite from Local Stack DB".to_string();
        fs::write(&rv_path, serde_json::to_string_pretty(&rv_stack).unwrap()).unwrap();
        MiniKitScaffolder::clear_cache();

        // 3. Re-seeding with overwrite=false must NOT overwrite user customizations
        let reseeded = MiniKitScaffolder::seed_builtin_stacks_to_dir(&db_dir, None, false).unwrap();
        assert!(reseeded.is_empty());

        // 4. Database-First priority: find_stack_in_workspace returns the customized disk stack
        let loaded = MiniKitScaffolder::find_stack_in_workspace(ws, "react-vite").unwrap();
        assert_eq!(
            loaded.description,
            "Customized React Vite from Local Stack DB"
        );

        // 5. Resetting with overwrite=true restores canonical built-in definition
        let reset =
            MiniKitScaffolder::seed_builtin_stacks_to_dir(&db_dir, Some("react"), true).unwrap();
        assert_eq!(reset.len(), 1);
        let restored = MiniKitScaffolder::find_stack_in_workspace(ws, "react-vite").unwrap();
        assert_ne!(
            restored.description,
            "Customized React Vite from Local Stack DB"
        );
    }

    #[test]
    fn test_react_vite_minimal_vs_react_vite_full_separation() {
        let minimal = BUILTIN_STACKS_CACHE
            .iter()
            .find(|s| s.name == "react-vite")
            .unwrap();
        let full = BUILTIN_STACKS_CACHE
            .iter()
            .find(|s| s.name == "react-vite-full")
            .unwrap();

        // Minimal react-vite must NOT include full-stack state/data libraries
        assert!(!minimal.packages.iter().any(|p| p == "zustand"));
        assert!(!minimal.packages.iter().any(|p| p == "axios"));
        assert!(!minimal
            .packages
            .iter()
            .any(|p| p == "@tanstack/react-query"));
        assert!(!minimal.packages.iter().any(|p| p == "zod"));
        assert!(minimal.packages.iter().any(|p| p == "react"));
        assert!(minimal.packages.iter().any(|p| p == "lucide-react"));
        assert!(minimal.packages.iter().any(|p| p == "react-router-dom"));
        assert!(minimal.packages.iter().any(|p| p == "tailwindcss"));

        // Minimal react-vite files must not contain QueryProvider or Zustand store files
        assert!(!minimal
            .files
            .iter()
            .any(|f| f.path.contains("QueryProvider")));
        assert!(!minimal
            .files
            .iter()
            .any(|f| f.path.starts_with("src/store/")));
        assert!(!minimal.files.iter().any(|f| f.path.starts_with("src/api/")));

        // Full react-vite-full MUST include them
        assert!(full.packages.iter().any(|p| p == "zustand"));
        assert!(full.packages.iter().any(|p| p == "axios"));
        assert!(full.packages.iter().any(|p| p == "@tanstack/react-query"));
        assert!(full.packages.iter().any(|p| p == "zod"));
        assert!(full.files.iter().any(|f| f.path.contains("QueryProvider")));
    }

    #[test]
    fn test_builtin_auto_upgrade_preserves_user_customization() {
        let temp = TempDir::new().unwrap();
        let db_dir = temp.path().join("stacks");

        // 1. Seed fresh built-ins (creates `.builtin_hashes`)
        let initial = MiniKitScaffolder::seed_builtin_stacks_to_dir(&db_dir, None, false).unwrap();
        assert_eq!(initial.len(), MiniKitScaffolder::builtin_stack_count());
        assert!(db_dir.join(".builtin_hashes").is_file());

        // 2. Simulate an older unmodified built-in (`hono-api`) whose disk bytes match its recorded hash
        let hono_path = db_dir.join("hono-api.json");
        let old_hono = r#"{"name":"hono-api","runtime":"bun","description":"Old Unmodified","packages":[],"dev_packages":[],"transitive_packages":[],"files":[],"hooks":[]}"#;
        fs::write(&hono_path, old_hono).unwrap();
        let mut hashes = MiniKitScaffolder::load_builtin_hashes(&db_dir);
        hashes.insert(
            "hono-api".to_string(),
            MiniKitScaffolder::fnv1a_64_hex(old_hono.as_bytes()),
        );
        MiniKitScaffolder::save_builtin_hashes(&db_dir, &hashes);

        // 3. Simulate a user-customized built-in (`rust-cli`) whose disk bytes do NOT match its recorded hash
        let rust_path = db_dir.join("rust-cli.json");
        let mut custom_rust: Stack =
            serde_json::from_str(&fs::read_to_string(&rust_path).unwrap()).unwrap();
        custom_rust.description = "My Custom Rust CLI".to_string();
        fs::write(
            &rust_path,
            serde_json::to_string_pretty(&custom_rust).unwrap(),
        )
        .unwrap();

        // 4. Re-seed with overwrite=false: unmodified `hono-api` auto-upgrades; customized `rust-cli` is preserved
        let upgraded = MiniKitScaffolder::seed_builtin_stacks_to_dir(&db_dir, None, false).unwrap();
        assert_eq!(upgraded.len(), 1);
        assert!(upgraded[0].ends_with("hono-api.json"));

        let upgraded_hono: Stack =
            serde_json::from_str(&fs::read_to_string(&hono_path).unwrap()).unwrap();
        assert_ne!(upgraded_hono.description, "Old Unmodified");

        let preserved_rust: Stack =
            serde_json::from_str(&fs::read_to_string(&rust_path).unwrap()).unwrap();
        assert_eq!(preserved_rust.description, "My Custom Rust CLI");
    }
}
