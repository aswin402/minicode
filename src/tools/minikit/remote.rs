use crate::error::{Result, ToolError};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

const REMOTE_CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const GIT_CLONE_TIMEOUT_SECS: u64 = 90;

/// Specification for a remote git / GitHub stack template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteStackSpec {
    /// Original raw input string provided by user (e.g. `gh:shadcn-ui/ui/apps/www#main`)
    pub raw: String,
    /// Canonical clone URL (e.g. `https://github.com/shadcn-ui/ui.git`)
    pub clone_url: String,
    /// Repository owner / organization (e.g. `shadcn-ui`)
    pub owner: String,
    /// Repository name (e.g. `ui`)
    pub repo: String,
    /// Optional subdirectory within the repository (e.g. `apps/www`)
    pub subpath: Option<String>,
    /// Optional git branch, tag, or commit reference (e.g. `main`, `v1.2.0`)
    pub git_ref: Option<String>,
}

impl RemoteStackSpec {
    /// Determines whether an input string is a remote repository specification.
    pub fn is_remote(input: &str) -> bool {
        let trimmed = input.trim();
        trimmed.starts_with("gh:")
            || trimmed.starts_with("github:")
            || trimmed.starts_with("https://github.com/")
            || trimmed.starts_with("http://github.com/")
            || trimmed.starts_with("git@github.com:")
            || trimmed.starts_with("gitlab:")
            || trimmed.starts_with("https://gitlab.com/")
            || trimmed.starts_with("file://")
            || trimmed.ends_with(".git")
            || trimmed.contains(".git#")
    }

    /// Parses a remote specification string into structured components.
    pub fn parse(input: &str) -> Result<Self> {
        let trimmed = input.trim();
        if !Self::is_remote(trimmed) {
            return Err(ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: format!(
                    "'{}' is not a recognized remote stack repository specifier",
                    input
                ),
            }
            .into());
        }

        let raw = trimmed.to_string();

        if let Some(rest) = trimmed
            .strip_prefix("gh:")
            .or_else(|| trimmed.strip_prefix("github:"))
        {
            return Self::parse_shorthand(rest, &raw);
        }

        if let Some(rest) = trimmed.strip_prefix("gitlab:") {
            return Self::parse_gitlab_shorthand(rest, &raw);
        }

        if let Some(rest) = trimmed
            .strip_prefix("https://github.com/")
            .or_else(|| trimmed.strip_prefix("http://github.com/"))
        {
            return Self::parse_github_url(rest, &raw);
        }

        if let Some(rest) = trimmed
            .strip_prefix("https://gitlab.com/")
            .or_else(|| trimmed.strip_prefix("http://gitlab.com/"))
        {
            return Self::parse_gitlab_url(rest, &raw);
        }

        if let Some(rest) = trimmed.strip_prefix("git@github.com:") {
            return Self::parse_git_ssh("git@github.com:", rest, &raw);
        }

        if let Some(rest) = trimmed.strip_prefix("git@gitlab.com:") {
            return Self::parse_git_ssh("git@gitlab.com:", rest, &raw);
        }

        if let Some(rest) = trimmed.strip_prefix("file://") {
            return Self::parse_file_url(rest, &raw);
        }

        if trimmed.ends_with(".git") || trimmed.contains(".git#") {
            return Self::parse_generic_git(trimmed, &raw);
        }

        Err(ToolError::InvalidArguments {
            name: "kit_stack_add".to_string(),
            reason: format!("Failed to parse remote specifier: {}", input),
        }
        .into())
    }

    fn split_git_ref(input: &str) -> (&str, Option<String>) {
        match input.split_once('#') {
            Some((b, r)) => {
                let r_trim = r.trim();
                (
                    b,
                    if r_trim.is_empty() {
                        None
                    } else {
                        Some(r_trim.to_string())
                    },
                )
            }
            None => (input, None),
        }
    }

    fn parse_hosted_spec(
        rest: &str,
        raw: &str,
        host_base: &str,
        allow_tree_ref: bool,
        err_reason: String,
    ) -> Result<Self> {
        let (body, hash_ref) = Self::split_git_ref(rest);
        let parts: Vec<&str> = body.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() < 2 {
            return Err(ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: err_reason,
            }
            .into());
        }

        let owner = parts[0].to_string();
        let repo = parts[1]
            .strip_suffix(".git")
            .unwrap_or(parts[1])
            .to_string();

        Self::validate_ident("owner", &owner)?;
        Self::validate_ident("repo", &repo)?;

        let (git_ref, subpath) = if allow_tree_ref && parts.len() >= 4 && parts[2] == "tree" {
            let branch = parts[3].to_string();
            Self::validate_git_ref(&branch)?;
            let sub = if parts.len() > 4 {
                let s = parts[4..].join("/");
                Self::validate_subpath(&s)?;
                Some(s)
            } else {
                None
            };
            (Some(branch), sub)
        } else if allow_tree_ref && parts.len() >= 5 && parts[2] == "-" && parts[3] == "tree" {
            let branch = parts[4].to_string();
            Self::validate_git_ref(&branch)?;
            let sub = if parts.len() > 5 {
                let s = parts[5..].join("/");
                Self::validate_subpath(&s)?;
                Some(s)
            } else {
                None
            };
            (Some(branch), sub)
        } else {
            if let Some(ref r) = hash_ref {
                Self::validate_git_ref(r)?;
            }
            let sub = if parts.len() > 2 {
                let s = parts[2..].join("/");
                Self::validate_subpath(&s)?;
                Some(s)
            } else {
                None
            };
            (hash_ref, sub)
        };

        let clone_url = if host_base.ends_with(':') {
            format!("{}{}/{}.git", host_base, owner, repo)
        } else {
            format!("{}/{}/{}.git", host_base, owner, repo)
        };

        Ok(Self {
            raw: raw.to_string(),
            clone_url,
            owner,
            repo,
            subpath,
            git_ref,
        })
    }

    fn parse_shorthand(rest: &str, raw: &str) -> Result<Self> {
        Self::parse_hosted_spec(
            rest,
            raw,
            "https://github.com",
            false,
            format!(
                "Invalid shorthand specifier '{}': expected 'gh:owner/repo[/subpath]'",
                rest
            ),
        )
    }

    fn parse_gitlab_shorthand(rest: &str, raw: &str) -> Result<Self> {
        Self::parse_hosted_spec(
            rest,
            raw,
            "https://gitlab.com",
            false,
            format!(
                "Invalid GitLab shorthand specifier '{}': expected 'gitlab:owner/repo[/subpath]'",
                rest
            ),
        )
    }

    fn parse_github_url(rest: &str, raw: &str) -> Result<Self> {
        Self::parse_hosted_spec(
            rest,
            raw,
            "https://github.com",
            true,
            format!(
                "Invalid GitHub URL '{}': expected 'https://github.com/owner/repo'",
                raw
            ),
        )
    }

    fn parse_gitlab_url(rest: &str, raw: &str) -> Result<Self> {
        Self::parse_hosted_spec(
            rest,
            raw,
            "https://gitlab.com",
            true,
            format!(
                "Invalid GitLab URL '{}': expected 'https://gitlab.com/owner/repo'",
                raw
            ),
        )
    }

    fn parse_git_ssh(ssh_prefix: &str, rest: &str, raw: &str) -> Result<Self> {
        Self::parse_hosted_spec(
            rest,
            raw,
            ssh_prefix,
            false,
            format!("Invalid SSH specifier: {}", raw),
        )
    }

    fn parse_file_url(rest: &str, raw: &str) -> Result<Self> {
        let (body, git_ref) = Self::split_git_ref(rest);
        let body_trimmed = body.trim();
        if body_trimmed.is_empty() || body_trimmed.starts_with('-') {
            return Err(ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: format!("Invalid file:// repository URL '{}'", raw),
            }
            .into());
        }
        if let Some(ref r) = git_ref {
            Self::validate_git_ref(r)?;
        }

        let path = Path::new(body_trimmed);
        let raw_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("local-repo");
        let repo_raw = raw_name.strip_suffix(".git").unwrap_or(raw_name);
        let repo = Self::sanitize_cache_ident(repo_raw, "local-repo");
        let owner_raw = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("local");
        let owner = Self::sanitize_cache_ident(owner_raw, "local");

        Ok(Self {
            raw: raw.to_string(),
            clone_url: body_trimmed.to_string(),
            owner,
            repo,
            subpath: None,
            git_ref,
        })
    }

    fn parse_generic_git(trimmed: &str, raw: &str) -> Result<Self> {
        let (body, git_ref) = Self::split_git_ref(trimmed);
        let body_trimmed = body.trim();
        if body_trimmed.is_empty()
            || body_trimmed.starts_with('-')
            || body_trimmed.chars().any(char::is_whitespace)
        {
            return Err(ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: format!("Invalid git repository URL '{}'", raw),
            }
            .into());
        }
        if let Some(ref r) = git_ref {
            Self::validate_git_ref(r)?;
        }

        let stripped = body_trimmed.strip_suffix(".git").unwrap_or(body_trimmed);
        let parts: Vec<&str> = stripped.split('/').filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            return Err(ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: format!("Invalid git repository specifier: {}", raw),
            }
            .into());
        }

        let repo = Self::sanitize_cache_ident(parts.last().copied().unwrap_or("repo"), "repo");
        let owner = if parts.len() >= 2 {
            Self::sanitize_cache_ident(parts[parts.len() - 2], "remote")
        } else {
            "remote".to_string()
        };

        Ok(Self {
            raw: raw.to_string(),
            clone_url: body_trimmed.to_string(),
            owner,
            repo,
            subpath: None,
            git_ref,
        })
    }

    fn sanitize_cache_ident(raw: &str, fallback: &str) -> String {
        let cleaned: String = raw
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let trimmed = cleaned.trim_matches('_');
        if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
            fallback.to_string()
        } else {
            trimmed.to_string()
        }
    }

    fn validate_ident(kind: &str, s: &str) -> Result<()> {
        if s.is_empty()
            || s == "."
            || s == ".."
            || s.starts_with('-')
            || s.contains("..")
            || !s
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err(ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: format!(
                    "Invalid characters in {} identifier '{}': alphanumeric, dash, dot, and underscore allowed (no leading '-' or '..')",
                    kind, s
                ),
            }
            .into());
        }
        Ok(())
    }

    fn validate_git_ref(git_ref: &str) -> Result<()> {
        if git_ref.is_empty()
            || git_ref.starts_with('-')
            || git_ref.contains("..")
            || git_ref.contains('\\')
            || git_ref.chars().any(|c| {
                c.is_whitespace()
                    || c.is_control()
                    || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | ';')
            })
        {
            return Err(ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: format!(
                    "Invalid git ref '{}': disallowed characters or option prefix",
                    git_ref
                ),
            }
            .into());
        }
        Ok(())
    }

    fn validate_subpath(sub: &str) -> Result<()> {
        for seg in sub.split('/') {
            if seg == ".." || seg == "." || seg.is_empty() {
                return Err(ToolError::InvalidArguments {
                    name: "kit_stack_add".to_string(),
                    reason: format!(
                        "Subpath '{}' contains invalid traversal or empty segments",
                        sub
                    ),
                }
                .into());
            }
        }
        Ok(())
    }
}

/// Native manager for fetching, caching, inspecting, and scaffolding remote git stacks.
pub struct MiniKitRemoteManager;

impl MiniKitRemoteManager {
    /// Returns the global cache directory for remote stacks (`~/.config/minicode/cache/remote_stacks`),
    /// automatically falling back to `$TMPDIR/minicode_remote_stacks` when `$HOME` is read-only.
    pub fn get_cache_dir() -> PathBuf {
        if let Some(home) = dirs::home_dir() {
            let candidate = home
                .join(".config")
                .join("minicode")
                .join("cache")
                .join("remote_stacks");
            if fs::create_dir_all(&candidate).is_ok() {
                return candidate;
            }
        }
        std::env::temp_dir().join("minicode_remote_stacks")
    }

    /// Clears the global remote stacks cache.
    pub fn clear_cache() -> Result<()> {
        let dir = Self::get_cache_dir();
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| ToolError::FileOp {
                path: dir.display().to_string(),
                source: e,
            })?;
        }
        Ok(())
    }

    /// Computes the dedicated cache path for a specific remote stack repository, host, and ref.
    pub fn cache_dir_for_spec(spec: &RemoteStackSpec) -> PathBuf {
        let sanitized_ref = spec.git_ref.as_deref().unwrap_or("default");
        let safe_ref: String = sanitized_ref
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        // Include a short FNV-1a fingerprint of the full clone URL so github/gitlab/local hosts never collide
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in spec.clone_url.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        let host_tag = format!("{:08x}", (h & 0xffff_ffff) as u32);
        let folder_name = format!(
            "{}_{}_{}_{}",
            host_tag,
            RemoteStackSpec::sanitize_cache_ident(&spec.owner, "owner"),
            RemoteStackSpec::sanitize_cache_ident(&spec.repo, "repo"),
            safe_ref
        );
        Self::get_cache_dir().join(folder_name)
    }

    async fn run_git_command(args: &[&str], cwd: Option<&Path>) -> Result<std::process::Output> {
        let mut cmd = tokio::process::Command::new("git");
        cmd.args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        let fut = cmd.output();
        match tokio::time::timeout(Duration::from_secs(GIT_CLONE_TIMEOUT_SECS), fut).await {
            Ok(Ok(out)) => Ok(out),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(ToolError::InvalidArguments {
                    name: "kit_stack_add".to_string(),
                    reason: "Git is required to scaffold remote stacks but was not found on PATH. Please install git.".to_string(),
                }
                .into())
            }
            Ok(Err(e)) => Err(ToolError::CommandExec(format!("git {:?} failed: {}", args, e)).into()),
            Err(_) => Err(ToolError::CommandExec(format!(
                "git {:?} timed out after {}s",
                args, GIT_CLONE_TIMEOUT_SECS
            ))
            .into()),
        }
    }

    /// Fetches or updates a remote stack repository via shallow clone into an atomic temp cache dir.
    pub async fn fetch_or_update(spec: &RemoteStackSpec, force_refresh: bool) -> Result<PathBuf> {
        let cache_dir = Self::cache_dir_for_spec(spec);
        let parent = cache_dir
            .parent()
            .ok_or_else(|| ToolError::InvalidArguments {
                name: "kit_stack_add".to_string(),
                reason: "Invalid cache directory path".to_string(),
            })?;
        fs::create_dir_all(parent).map_err(|e| ToolError::FileOp {
            path: parent.display().to_string(),
            source: e,
        })?;

        // Re-use cached copy if present, within TTL (24h), and not force-refreshing
        if cache_dir.exists() && !force_refresh {
            let within_ttl = fs::metadata(&cache_dir)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .is_some_and(|age| age.as_secs() < REMOTE_CACHE_TTL_SECS);
            let has_git = cache_dir.join(".git").exists();
            let has_files = fs::read_dir(&cache_dir)
                .map(|mut d| d.next().is_some())
                .unwrap_or(false);
            if within_ttl && (has_git || has_files) {
                tracing::info!(
                    cache_dir = %cache_dir.display(),
                    url = %spec.clone_url,
                    "Using cached remote stack repository"
                );
                return Ok(cache_dir);
            }
        }

        // Clone into a unique staging directory and swap atomically so concurrent workers never race
        let staging_dir = parent.join(format!(".staging_{}", uuid::Uuid::new_v4().simple()));
        let staging_str = staging_dir.to_string_lossy().to_string();

        let mut clone_args: Vec<&str> = vec!["clone", "--depth", "1"];
        if let Some(r) = &spec.git_ref {
            clone_args.push("--branch");
            clone_args.push(r.as_str());
        }
        clone_args.push("--");
        clone_args.push(&spec.clone_url);
        clone_args.push(&staging_str);

        tracing::info!(
            url = %spec.clone_url,
            git_ref = ?spec.git_ref,
            dest = %cache_dir.display(),
            "Cloning remote stack repository shallowly"
        );

        let output = Self::run_git_command(&clone_args, None).await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if let Some(r) = &spec.git_ref {
                tracing::warn!(
                    err = %stderr,
                    "Branch-specific shallow clone failed; retrying default shallow clone + explicit fetch/checkout"
                );
                let _ = fs::remove_dir_all(&staging_dir);
                let fb_args = ["clone", "--depth", "1", "--", &spec.clone_url, &staging_str];
                let fallback = Self::run_git_command(&fb_args, None).await?;
                if !fallback.status.success() {
                    let _ = fs::remove_dir_all(&staging_dir);
                    let fb_err = String::from_utf8_lossy(&fallback.stderr);
                    return Err(ToolError::InvalidArguments {
                        name: "kit_stack_add".to_string(),
                        reason: format!(
                            "Failed to clone remote repository '{}': {}",
                            spec.clone_url,
                            fb_err.trim()
                        ),
                    }
                    .into());
                }

                // Fetch the explicit commit/tag/branch ref before checking out, and fail hard if absent
                let _ = Self::run_git_command(
                    &["fetch", "--depth", "1", "origin", "--", r.as_str()],
                    Some(&staging_dir),
                )
                .await;
                let co = Self::run_git_command(
                    &["checkout", "--detach", r.as_str()],
                    Some(&staging_dir),
                )
                .await?;
                if !co.status.success() {
                    let co_fetch = Self::run_git_command(
                        &["checkout", "--detach", "FETCH_HEAD"],
                        Some(&staging_dir),
                    )
                    .await?;
                    if !co_fetch.status.success() {
                        let _ = fs::remove_dir_all(&staging_dir);
                        let co_err = String::from_utf8_lossy(&co.stderr);
                        return Err(ToolError::InvalidArguments {
                            name: "kit_stack_add".to_string(),
                            reason: format!(
                                "Failed to checkout requested ref '{}' in '{}': {}",
                                r,
                                spec.clone_url,
                                co_err.trim()
                            ),
                        }
                        .into());
                    }
                }
            } else {
                let _ = fs::remove_dir_all(&staging_dir);
                return Err(ToolError::InvalidArguments {
                    name: "kit_stack_add".to_string(),
                    reason: format!(
                        "Failed to clone remote repository '{}': {}",
                        spec.clone_url,
                        stderr.trim()
                    ),
                }
                .into());
            }
        }

        if cache_dir.exists() {
            let _ = fs::remove_dir_all(&cache_dir);
        }
        if fs::rename(&staging_dir, &cache_dir).is_err() {
            // If another worker already swapped into place, clean staging and use cache_dir
            let _ = fs::remove_dir_all(&staging_dir);
            if !cache_dir.exists() {
                return Err(ToolError::CommandExec(format!(
                    "Failed to commit cloned cache directory '{}'",
                    cache_dir.display()
                ))
                .into());
            }
        }

        Ok(cache_dir)
    }

    fn is_excluded_remote_rel_path(rel: &Path) -> bool {
        const EXCLUDED_COMPONENTS: &[&str] = &[
            ".git",
            "node_modules",
            "target",
            "dist",
            "build",
            ".next",
            ".turbo",
            ".venv",
            "venv",
            "__pycache__",
            ".DS_Store",
        ];
        rel.components().any(|comp| match comp {
            Component::Normal(os) => os
                .to_str()
                .is_some_and(|s| EXCLUDED_COMPONENTS.contains(&s)),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => true,
            Component::CurDir => false,
        })
    }

    /// Recursively copies source directory files to destination, excluding git/build artifacts
    /// and skipping symlinks (preventing symlink file-disclosure from untrusted remote repos).
    pub fn copy_dir_clean(source: &Path, dest: &Path) -> Result<usize> {
        let mut files_copied = 0;
        fs::create_dir_all(dest).map_err(|e| ToolError::FileOp {
            path: dest.display().to_string(),
            source: e,
        })?;

        let walker = ignore::WalkBuilder::new(source)
            .hidden(false)
            .follow_links(false)
            .git_ignore(false)
            .git_global(false)
            .git_exclude(false)
            .build();

        for entry in walker {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };

            let path = entry.path();
            let rel = match path.strip_prefix(source) {
                Ok(r) => r,
                Err(_) => continue,
            };

            if rel.as_os_str().is_empty() || Self::is_excluded_remote_rel_path(rel) {
                continue;
            }

            // Use symlink_metadata so malicious symlinks in remote repos are NEVER dereferenced
            let Ok(sym_meta) = fs::symlink_metadata(path) else {
                continue;
            };
            if sym_meta.file_type().is_symlink() {
                tracing::warn!(
                    path = %path.display(),
                    "Skipping symlink in remote stack repository for security"
                );
                continue;
            }

            let target_path = dest.join(rel);

            if sym_meta.is_dir() {
                fs::create_dir_all(&target_path).map_err(|e| ToolError::FileOp {
                    path: target_path.display().to_string(),
                    source: e,
                })?;
            } else if sym_meta.is_file() {
                if let Some(parent) = target_path.parent() {
                    fs::create_dir_all(parent).map_err(|e| ToolError::FileOp {
                        path: parent.display().to_string(),
                        source: e,
                    })?;
                }
                fs::copy(path, &target_path).map_err(|e| ToolError::FileOp {
                    path: target_path.display().to_string(),
                    source: e,
                })?;
                files_copied += 1;
            }
        }

        Ok(files_copied)
    }

    /// Scaffolds a remote repository stack into the workspace or subproject.
    /// For safety, remote repositories do NOT auto-execute untrusted package install hooks unless
    /// the caller explicitly runs the package manager after inspecting the scaffolded files.
    pub async fn scaffold_remote(
        workspace_root: &Path,
        spec_str: &str,
        target_dir_opt: Option<&str>,
        _no_install: bool,
    ) -> Result<String> {
        let spec = RemoteStackSpec::parse(spec_str)?;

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
        fs::create_dir_all(&dest_dir).map_err(|e| ToolError::FileOp {
            path: dest_dir.display().to_string(),
            source: e,
        })?;

        let cache_dir = Self::fetch_or_update(&spec, false).await?;
        let source_dir = Self::resolve_subpath_dir(&cache_dir, &spec, "kit_stack_add")?;
        let files_count = Self::copy_dir_clean(&source_dir, &dest_dir)?;

        let project_name = dest_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app")
            .to_string();

        let (runtime, package_manager) = super::sync::MiniKitSyncEngine::detect_runtime(&dest_dir);
        let (packages, dev_packages) =
            super::scaffolder::MiniKitScaffolder::extract_dependencies_from_workspace(&dest_dir);

        let mut all_pkgs = packages.clone();
        all_pkgs.extend(dev_packages.clone());
        let active_skills = super::skills::MiniKitSkillsManager::resolve_skills_for_stack(
            &dest_dir,
            &[],
            &all_pkgs,
        );

        // Generate minikit.json if not present in the remote template
        let manifest_path = dest_dir.join(crate::constants::MINIKIT_MANIFEST_FILE);
        if !manifest_path.exists() {
            let manifest = serde_json::json!({
                "name": project_name,
                "version": "0.1.0",
                "runtime": runtime,
                "package_manager": package_manager,
                "stack": spec.raw,
                "description": format!("Remote stack scaffolded from {}", spec.raw),
                "packages": packages,
                "dev_packages": dev_packages,
                "active_skills": active_skills
            });
            let manifest_json = serde_json::to_string_pretty(&manifest).unwrap_or_default();
            let _ = fs::write(&manifest_path, &manifest_json);
        }

        // Generate .minicode/minicode.md instructions if not present
        let minicode_md_path = dest_dir.join(crate::constants::MINICODE_MD_FILE);
        if !minicode_md_path.exists() {
            let tech_pkgs = if packages.is_empty() {
                "none detected".to_string()
            } else {
                packages.join(", ")
            };
            let minicode_md = format!(
                "# {} — Agent Guidelines & Repository Instructions 🧠\n\n\
                > Scaffolded from remote repository `{}` with `minicode` + `MiniKit`.\n\n\
                ## Project Summary\n\
                - **Name:** `{}`\n\
                - **Source:** `{}`\n\
                - **Runtime / Package Manager:** `{}`\n\
                - **Detected Packages:** {}\n\n\
                ## Architecture & Conventions\n\
                1. All project specifications and task tracking live under `minikit_docs/`.\n\
                2. Use `{}` as the package manager.\n\
                3. Follow standard {} best practices.\n",
                project_name,
                spec.raw,
                project_name,
                spec.raw,
                package_manager,
                tech_pkgs,
                package_manager,
                runtime
            );
            let _ = fs::create_dir_all(dest_dir.join(crate::constants::WORKSPACE_DIR_NAME));
            let _ = fs::write(&minicode_md_path, &minicode_md);
            if dest_dir != workspace_root {
                let root_minicode_md = workspace_root.join(crate::constants::MINICODE_MD_FILE);
                if !root_minicode_md.exists() {
                    let _ = fs::create_dir_all(
                        workspace_root.join(crate::constants::WORKSPACE_DIR_NAME),
                    );
                    let _ = fs::write(&root_minicode_md, &minicode_md);
                }
            }
        }

        // Generate standard workflow docs under dest_dir
        let docs_dir = dest_dir.join(crate::constants::MINIKIT_DOCS_DIR);
        super::sync::MiniKitSyncEngine::ensure_workflow_docs(&docs_dir, &project_name, runtime);
        if dest_dir != workspace_root {
            let root_docs = workspace_root.join(crate::constants::MINIKIT_DOCS_DIR);
            if !root_docs.exists() {
                super::sync::MiniKitSyncEngine::ensure_workflow_docs(
                    &root_docs,
                    &project_name,
                    runtime,
                );
            }
        }

        // Security: never auto-execute install scripts from untrusted remote repositories
        let install_msg = format!(
            "• Dependencies: Skipped automatic install for remote repo safety — inspect manifests and run `{}` manually when ready.",
            package_manager
        );

        let ref_info = spec.git_ref.as_deref().unwrap_or("default");
        let subpath_info = spec.subpath.as_deref().unwrap_or("/");

        Ok(format!(
            "✔ Successfully scaffolded remote stack `{}` in `{}`\n\
            • Remote URL: {}\n\
            • Branch / Ref: {}\n\
            • Subpath: {}\n\
            • Files created: {} files\n\
            • Runtime: {} ({})\n\
            • Manifest: minikit.json, .minicode/minicode.md, minikit_docs/\n{}",
            spec.raw,
            dest_dir.display(),
            spec.clone_url,
            ref_info,
            subpath_info,
            files_count,
            runtime,
            package_manager,
            install_msg
        ))
    }

    fn resolve_subpath_dir(
        cache_dir: &Path,
        spec: &RemoteStackSpec,
        tool_name: &str,
    ) -> Result<PathBuf> {
        if let Some(sub) = &spec.subpath {
            let target = cache_dir.join(sub);
            if !target.exists() {
                let entries_summary = list_dir_summary(cache_dir);
                return Err(ToolError::InvalidArguments {
                    name: tool_name.to_string(),
                    reason: format!(
                        "Subpath '{}' not found in remote repository '{}'. Available entries: {}",
                        sub, spec.clone_url, entries_summary
                    ),
                }
                .into());
            }

            let canon_target = target.canonicalize().map_err(|e| ToolError::FileOp {
                path: target.display().to_string(),
                source: e,
            })?;
            let canon_cache = cache_dir.canonicalize().map_err(|e| ToolError::FileOp {
                path: cache_dir.display().to_string(),
                source: e,
            })?;

            if !canon_target.starts_with(&canon_cache) {
                return Err(ToolError::InvalidArguments {
                    name: tool_name.to_string(),
                    reason: "Subpath traversal attempts escape outside repository".to_string(),
                }
                .into());
            }

            Ok(canon_target)
        } else {
            Ok(cache_dir.to_path_buf())
        }
    }

    /// Inspects and displays information about a remote repository stack template.
    pub async fn show_remote(_workspace_root: &Path, spec_str: &str) -> Result<String> {
        let spec = RemoteStackSpec::parse(spec_str)?;
        let cache_dir = Self::fetch_or_update(&spec, false).await?;
        let source_dir = Self::resolve_subpath_dir(&cache_dir, &spec, "kit_stack_show")?;

        let (runtime, package_manager) =
            super::sync::MiniKitSyncEngine::detect_runtime(&source_dir);
        let (packages, dev_packages) =
            super::scaffolder::MiniKitScaffolder::extract_dependencies_from_workspace(&source_dir);

        let mut all_files = Vec::new();

        let walker = ignore::WalkBuilder::new(&source_dir)
            .hidden(false)
            .follow_links(false)
            .git_ignore(false)
            .build();

        for e in walker.flatten() {
            let p = e.path();
            if fs::symlink_metadata(p).is_ok_and(|m| m.is_file()) {
                if let Ok(rel) = p.strip_prefix(&source_dir) {
                    if !Self::is_excluded_remote_rel_path(rel) {
                        all_files.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        all_files.sort();
        let total_files = all_files.len();
        let sample_files: Vec<String> = all_files.into_iter().take(25).collect();

        let ref_info = spec.git_ref.as_deref().unwrap_or("default");
        let subpath_info = spec.subpath.as_deref().unwrap_or("/");

        let mut out = format!(
            "📦 **Remote Stack: `{}`**\n\
            • **Repository:** `{}`\n\
            • **Branch / Tag:** `{}`\n\
            • **Subpath:** `{}`\n\
            • **Runtime / Package Manager:** `{} ({})`\n\
            • **Total Files:** {} files\n\
            • **Packages:** {}\n\
            • **Dev Packages:** {}\n\n\
            ### File Structure:\n",
            spec.raw,
            spec.clone_url,
            ref_info,
            subpath_info,
            runtime,
            package_manager,
            total_files,
            if packages.is_empty() {
                "none".to_string()
            } else {
                packages.join(", ")
            },
            if dev_packages.is_empty() {
                "none".to_string()
            } else {
                dev_packages.join(", ")
            },
        );

        for f in &sample_files {
            out.push_str(&format!("  ├── {}\n", f));
        }
        if total_files > sample_files.len() {
            out.push_str(&format!(
                "  ╰── ... and {} more files\n",
                total_files - sample_files.len()
            ));
        }

        Ok(out)
    }
}

fn list_dir_summary(dir: &Path) -> String {
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with('.') {
                names.push(name);
            }
        }
    }
    names.sort();
    if names.is_empty() {
        "(empty)".to_string()
    } else {
        names.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_remote_recognition() {
        assert!(RemoteStackSpec::is_remote("gh:shadcn-ui/ui"));
        assert!(RemoteStackSpec::is_remote("github:owner/repo#branch"));
        assert!(RemoteStackSpec::is_remote("https://github.com/owner/repo"));
        assert!(RemoteStackSpec::is_remote(
            "https://github.com/owner/repo/tree/main/apps/www"
        ));
        assert!(RemoteStackSpec::is_remote("git@github.com:owner/repo.git"));
        assert!(RemoteStackSpec::is_remote("gitlab:owner/repo"));
        assert!(RemoteStackSpec::is_remote("file:///path/to/repo.git"));
        assert!(RemoteStackSpec::is_remote(
            "https://gitlab.com/group/repo.git"
        ));

        assert!(!RemoteStackSpec::is_remote("fastapi"));
        assert!(!RemoteStackSpec::is_remote("react-vite"));
        assert!(!RemoteStackSpec::is_remote("rust-cli"));
    }

    #[test]
    fn test_parse_github_shorthand() {
        let spec = RemoteStackSpec::parse("gh:owner/repo").unwrap();
        assert_eq!(spec.owner, "owner");
        assert_eq!(spec.repo, "repo");
        assert_eq!(spec.clone_url, "https://github.com/owner/repo.git");
        assert_eq!(spec.subpath, None);
        assert_eq!(spec.git_ref, None);

        let spec2 = RemoteStackSpec::parse("gh:owner/repo/apps/web#canary").unwrap();
        assert_eq!(spec2.owner, "owner");
        assert_eq!(spec2.repo, "repo");
        assert_eq!(spec2.subpath, Some("apps/web".to_string()));
        assert_eq!(spec2.git_ref, Some("canary".to_string()));

        let spec3 = RemoteStackSpec::parse("github:shadcn-ui/ui/apps/www").unwrap();
        assert_eq!(spec3.owner, "shadcn-ui");
        assert_eq!(spec3.repo, "ui");
        assert_eq!(spec3.subpath, Some("apps/www".to_string()));
    }

    #[test]
    fn test_parse_github_urls() {
        let spec = RemoteStackSpec::parse("https://github.com/vercel/next.js").unwrap();
        assert_eq!(spec.owner, "vercel");
        assert_eq!(spec.repo, "next.js");
        assert_eq!(spec.clone_url, "https://github.com/vercel/next.js.git");
        assert_eq!(spec.subpath, None);

        let spec_tree =
            RemoteStackSpec::parse("https://github.com/shadcn-ui/ui/tree/main/apps/www").unwrap();
        assert_eq!(spec_tree.owner, "shadcn-ui");
        assert_eq!(spec_tree.repo, "ui");
        assert_eq!(spec_tree.git_ref, Some("main".to_string()));
        assert_eq!(spec_tree.subpath, Some("apps/www".to_string()));

        let spec_hash = RemoteStackSpec::parse("https://github.com/owner/repo#v1.0.0").unwrap();
        assert_eq!(spec_hash.owner, "owner");
        assert_eq!(spec_hash.repo, "repo");
        assert_eq!(spec_hash.git_ref, Some("v1.0.0".to_string()));
    }

    #[test]
    fn test_parse_security_checks() {
        assert!(RemoteStackSpec::parse("gh:owner/repo/../etc").is_err());
        assert!(RemoteStackSpec::parse("gh:owner/repo/apps/../../root").is_err());
        assert!(RemoteStackSpec::parse("gh:invalid;name/repo").is_err());
        assert!(RemoteStackSpec::parse("gh:owner/invalid|repo").is_err());
    }

    #[test]
    fn test_copy_dir_clean_and_manifest_generation() {
        let temp_src = tempfile::tempdir().unwrap();
        let src_path = temp_src.path();
        let temp_dst = tempfile::tempdir().unwrap();
        let dst_path = temp_dst.path();

        // Create test source repo files
        fs::write(src_path.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        fs::create_dir_all(src_path.join("src")).unwrap();
        fs::write(src_path.join("src").join("main.rs"), "fn main() {}\n").unwrap();
        fs::create_dir_all(src_path.join(".git")).unwrap();
        fs::write(src_path.join(".git").join("config"), "git-config").unwrap();
        fs::create_dir_all(src_path.join("node_modules")).unwrap();
        fs::write(src_path.join("node_modules").join("dummy.js"), "// dummy").unwrap();

        let count = MiniKitRemoteManager::copy_dir_clean(src_path, dst_path).unwrap();
        assert_eq!(count, 2);
        assert!(dst_path.join("Cargo.toml").exists());
        assert!(dst_path.join("src").join("main.rs").exists());
        assert!(!dst_path.join(".git").exists());
        assert!(!dst_path.join("node_modules").exists());
    }
}
