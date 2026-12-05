//! Native Rust Self-Updater, Release Checker, Data Backup & Rollback Engine.
//!
//! Designed for zero-friction, safe updates without external updater binaries:
//! - Non-blocking GitHub Releases check cached for 6 hours (`~/.config/minicode/update_state.json`)
//!   with zero startup penalty, offline fail-open, and `MINICODE_NO_UPDATE_CHECK=1` opt-out.
//! - Automatic pre-update backup (`~/.config/minicode/backups/v<ver>-<ts>/`) of user configuration,
//!   MCP pins, vault/skills, and the currently installed binaries (`minicode`, `minidoctor`,
//!   `minibrowse`), retaining the 5 most recent snapshots for instant `--rollback`.
//! - Pure-Rust NIST-verified SHA-256 verification (`ccr_cache::sha256_digest`) against the
//!   release's `.sha256` / `checksums.txt` before touching installed binaries.
//! - Atomic binary swap + post-teardown `exec()` self-restart in the exact same terminal session.

use crate::context::budget::ccr_cache::sha256_digest;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

const GITHUB_REPO: &str = "aswin402/minicode";
const UPDATE_CHECK_CACHE_TTL_SECS: u64 = 6 * 3600;
const RELEASE_CHECK_TIMEOUT_SECS: u64 = 4;
const DOWNLOAD_TIMEOUT_SECS: u64 = 120;
const MAX_BACKUPS_RETAINED: usize = 5;
const COMPANION_BINARIES: &[&str] = &["minicode", "minidoctor", "minibrowse"];

/// Current compile-time binary version.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Pure-Rust SemVer `(major, minor, patch, pre_release)` comparator (zero regexes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        let (core, pre) = match trimmed.split_once('-') {
            Some((c, p)) => (c, Some(p.split('+').next().unwrap_or(p).to_string())),
            None => (trimmed.split('+').next().unwrap_or(trimmed), None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    /// Returns `true` when `self` is strictly newer than `other` (ignoring prereleases when
    /// comparing against an equal stable `major.minor.patch`).
    #[must_use]
    pub fn is_newer_than(&self, other: &Self) -> bool {
        match (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => other.pre.is_some() && self.pre.is_none(),
        }
    }
}

/// Detected installation channel so self-update warns cleanly instead of colliding with package managers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallChannel {
    Standalone,
    Homebrew,
    Cargo,
    ReadOnly,
}

impl InstallChannel {
    #[must_use]
    pub fn detect(exe_path: &Path) -> Self {
        let path_str = exe_path.to_string_lossy().replace('\\', "/");
        if path_str.contains("/Cellar/")
            || path_str.contains("/homebrew/")
            || path_str.contains("/linuxbrew/")
        {
            return Self::Homebrew;
        }
        if path_str.contains("/.cargo/bin/") {
            return Self::Cargo;
        }
        if let Some(dir) = exe_path.parent() {
            let probe = dir.join(format!(".minicode-write-probe-{}", std::process::id()));
            if fs::write(&probe, b"").is_ok() {
                let _ = fs::remove_file(&probe);
                return Self::Standalone;
            }
            return Self::ReadOnly;
        }
        Self::ReadOnly
    }
}

/// Persisted lightweight release-check cache stored at `~/.config/minicode/update_state.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateCheckState {
    pub last_checked_epoch_secs: u64,
    #[serde(default)]
    pub skipped_version: Option<String>,
    #[serde(default)]
    pub cached_release: Option<ReleaseInfo>,
}

/// Verified metadata for a newer GitHub Release matching this platform target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub release_url: String,
    pub notes_summary: String,
    pub asset_name: String,
    pub asset_download_url: String,
    #[serde(default)]
    pub checksum_url: Option<String>,
    #[serde(default)]
    pub published_at: String,
}

/// Live progress stages emitted during `perform_self_update` for TUI modal feedback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateProgress {
    BackingUp(String),
    Downloading(String),
    VerifyingChecksum,
    Extracting,
    Installing,
    Complete {
        new_version: String,
        backup_dir: PathBuf,
        restart_binary: PathBuf,
        updated_binaries: Vec<String>,
    },
    Failed(String),
}

/// Manifest written inside each pre-update backup snapshot directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub created_at: String,
    pub previous_version: String,
    pub exe_dir: String,
    pub backed_up_binaries: Vec<String>,
    pub backed_up_data: Vec<String>,
}

/// Resolves the exact GitHub release archive target triple matching `.github/workflows/release.yml`.
#[must_use]
pub fn current_platform_asset() -> Option<(&'static str, &'static str)> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some(("minicode-x86_64-unknown-linux-gnu.tar.gz", "tar.gz")),
        ("linux", "aarch64") => Some(("minicode-aarch64-unknown-linux-gnu.tar.gz", "tar.gz")),
        ("macos", "aarch64") => Some(("minicode-aarch64-apple-darwin.tar.gz", "tar.gz")),
        ("macos", "x86_64") => Some(("minicode-x86_64-apple-darwin.tar.gz", "tar.gz")),
        ("windows", "x86_64") => Some(("minicode-x86_64-pc-windows-msvc.zip", "zip")),
        _ => None,
    }
}

fn config_root_dir() -> Option<PathBuf> {
    if let Ok(override_dir) = std::env::var("MINICODE_CONFIG_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    dirs::home_dir().map(|h| h.join(".config").join("minicode"))
}

fn update_state_path() -> Option<PathBuf> {
    config_root_dir().map(|d| d.join("update_state.json"))
}

fn backups_root_dir() -> Option<PathBuf> {
    config_root_dir().map(|d| d.join("backups"))
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Loads persisted update check cache/skip preferences.
#[must_use]
pub fn load_update_state() -> UpdateCheckState {
    let Some(path) = update_state_path() else {
        return UpdateCheckState::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<UpdateCheckState>(&raw).ok())
        .unwrap_or_default()
}

/// Saves persisted update check cache/skip preferences atomically.
pub fn save_update_state(state: &UpdateCheckState) {
    let Some(path) = update_state_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(body) = serde_json::to_string_pretty(state) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &body).is_ok() && fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&tmp);
            let _ = fs::write(&path, body);
        }
    }
}

/// Records that the user dismissed/skipped a specific version so the TUI startup modal
/// does not prompt again until an even newer release ships.
pub fn skip_version(version: &str) {
    let mut state = load_update_state();
    state.skipped_version = Some(version.trim().trim_start_matches(['v', 'V']).to_string());
    save_update_state(&state);
}

/// Checks GitHub Releases for a strictly newer stable version of `minicode`.
/// Honors `MINICODE_NO_UPDATE_CHECK=1`, respects a 6-hour cache TTL unless `force_network` is true,
/// skips versions dismissed via [`skip_version`], and always fails open (`None`) when offline.
pub async fn check_for_update(force_network: bool) -> Option<ReleaseInfo> {
    if !force_network && std::env::var("MINICODE_NO_UPDATE_CHECK").ok().as_deref() == Some("1") {
        return None;
    }

    let current = SemVer::parse(CURRENT_VERSION)?;
    let (expected_asset, _) = current_platform_asset()?;
    let mut state = load_update_state();
    let now = now_epoch_secs();

    let candidate = if !force_network
        && now.saturating_sub(state.last_checked_epoch_secs) < UPDATE_CHECK_CACHE_TTL_SECS
    {
        state.cached_release.clone()
    } else {
        let fetched = fetch_latest_github_release(expected_asset).await;
        state.last_checked_epoch_secs = now;
        if let Some(ref rel) = fetched {
            state.cached_release = Some(rel.clone());
        }
        save_update_state(&state);
        fetched
    }?;

    let remote_ver = SemVer::parse(&candidate.version)?;
    if !remote_ver.is_newer_than(&current) {
        return None;
    }
    if !force_network {
        if let Some(ref skipped) = state.skipped_version {
            if skipped.eq_ignore_ascii_case(&candidate.version) {
                return None;
            }
        }
    }
    Some(candidate)
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

async fn fetch_latest_github_release(expected_asset: &str) -> Option<ReleaseInfo> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(RELEASE_CHECK_TIMEOUT_SECS))
        .user_agent(format!("minicode/{CURRENT_VERSION}"))
        .build()
        .ok()?;

    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let gh: GhRelease = resp.json().await.ok()?;
    if gh.draft || gh.prerelease {
        return None;
    }

    let asset = gh.assets.iter().find(|a| a.name == expected_asset)?;
    let sha_name = format!("{expected_asset}.sha256");
    let checksum_url = gh
        .assets
        .iter()
        .find(|a| a.name == sha_name)
        .or_else(|| gh.assets.iter().find(|a| a.name == "checksums.txt"))
        .map(|a| a.browser_download_url.clone());

    let clean_ver = gh
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let notes_summary = summarize_release_notes(gh.body.as_deref().unwrap_or(""));

    Some(ReleaseInfo {
        tag_name: gh.tag_name,
        version: clean_ver,
        release_url: if gh.html_url.is_empty() {
            format!("https://github.com/{GITHUB_REPO}/releases")
        } else {
            gh.html_url
        },
        notes_summary,
        asset_name: asset.name.clone(),
        asset_download_url: asset.browser_download_url.clone(),
        checksum_url,
        published_at: gh.published_at,
    })
}

fn summarize_release_notes(raw_body: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in raw_body.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("<!--") || t.starts_with("**Full Changelog**") {
            continue;
        }
        let cleaned = t.trim_start_matches(['#', ' ']).trim();
        if !cleaned.is_empty() {
            lines.push(crate::utils::strings::truncate_ellipsis(cleaned, 74));
            if lines.len() >= 4 {
                break;
            }
        }
    }
    if lines.is_empty() {
        "Performance improvements, new tools, and bug fixes.".to_string()
    } else {
        lines.join("\n")
    }
}

/// Creates a timestamped backup snapshot of user configuration, vault/skills, MCP pins,
/// and installed binaries (`minicode`, `minidoctor`, `minibrowse`) before upgrading.
pub fn create_pre_update_backup(exe_path: &Path) -> Result<(PathBuf, BackupManifest), String> {
    let config_dir = config_root_dir()
        .ok_or_else(|| "Could not determine ~/.config/minicode directory".to_string())?;
    let backups_root =
        backups_root_dir().ok_or_else(|| "Could not determine backups directory".to_string())?;
    fs::create_dir_all(&backups_root)
        .map_err(|e| format!("Failed to create backups directory: {e}"))?;

    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let backup_dir = backups_root.join(format!("v{CURRENT_VERSION}-{stamp}"));
    let data_dir = backup_dir.join("data");
    let bin_dir = backup_dir.join("bin");
    fs::create_dir_all(&data_dir).map_err(|e| format!("Failed to create backup data dir: {e}"))?;
    fs::create_dir_all(&bin_dir).map_err(|e| format!("Failed to create backup bin dir: {e}"))?;

    // 1. Back up user configuration & global data files (skipping backups/ & staging/ recursion)
    let mut backed_up_data = Vec::new();
    if config_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&config_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if matches!(
                    name_str.as_ref(),
                    "backups" | "staging" | "logs" | "cache" | "tmp"
                ) {
                    continue;
                }
                let src = entry.path();
                let dst = data_dir.join(&name);
                if src.is_file() {
                    if fs::copy(&src, &dst).is_ok() {
                        backed_up_data.push(name_str.to_string());
                    }
                } else if src.is_dir() && copy_dir_bounded(&src, &dst, 0).is_ok() {
                    backed_up_data.push(format!("{name_str}/"));
                }
            }
        }
    }

    // 2. Back up currently installed binaries for one-command rollback
    let mut backed_up_binaries = Vec::new();
    let exe_dir = exe_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let bin_ext = if cfg!(windows) { ".exe" } else { "" };

    for base in COMPANION_BINARIES {
        let file_name = format!("{base}{bin_ext}");
        let src = if *base == "minicode" {
            exe_path.to_path_buf()
        } else {
            exe_dir.join(&file_name)
        };
        if src.is_file() {
            let dst = bin_dir.join(&file_name);
            if fs::copy(&src, &dst).is_ok() {
                backed_up_binaries.push(file_name);
            }
        }
    }

    let manifest = BackupManifest {
        created_at: chrono::Utc::now().to_rfc3339(),
        previous_version: CURRENT_VERSION.to_string(),
        exe_dir: exe_dir.display().to_string(),
        backed_up_binaries,
        backed_up_data,
    };
    if let Ok(json) = serde_json::to_string_pretty(&manifest) {
        let _ = fs::write(backup_dir.join("manifest.json"), json);
    }

    prune_old_backups(&backups_root, MAX_BACKUPS_RETAINED);
    Ok((backup_dir, manifest))
}

fn copy_dir_bounded(src: &Path, dst: &Path, depth: usize) -> std::io::Result<()> {
    if depth > 4 {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)?.flatten() {
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_bounded(&path, &target, depth + 1)?;
        } else if meta.is_file() && meta.len() <= 20 * 1024 * 1024 {
            let _ = fs::copy(&path, &target);
        }
    }
    Ok(())
}

fn prune_old_backups(backups_root: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(backups_root) else {
        return;
    };
    let mut dirs: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.is_dir() {
                let mtime = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                Some((mtime, p))
            } else {
                None
            }
        })
        .collect();
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_dir) in dirs.into_iter().skip(keep) {
        let _ = fs::remove_dir_all(old_dir);
    }
}

/// Restores the most recent pre-update backup snapshot (binaries + user config data).
pub fn rollback_latest_backup() -> Result<String, String> {
    let backups_root =
        backups_root_dir().ok_or_else(|| "Could not locate backups directory".to_string())?;
    let entries = fs::read_dir(&backups_root)
        .map_err(|_| "No pre-update backups found in ~/.config/minicode/backups/".to_string())?;
    let mut dirs: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.is_dir() && p.join("manifest.json").is_file() {
                let mtime = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                Some((mtime, p))
            } else {
                None
            }
        })
        .collect();
    dirs.sort_by(|a, b| b.0.cmp(&a.0));

    let (_, latest_dir) = dirs
        .into_iter()
        .next()
        .ok_or_else(|| "No valid pre-update backup snapshots found.".to_string())?;
    let manifest_raw = fs::read_to_string(latest_dir.join("manifest.json"))
        .map_err(|e| format!("Failed to read backup manifest: {e}"))?;
    let manifest: BackupManifest = serde_json::from_str(&manifest_raw)
        .map_err(|e| format!("Malformed backup manifest: {e}"))?;

    let target_bin_dir = PathBuf::from(&manifest.exe_dir);
    let mut restored_bins = Vec::new();
    for bin_name in &manifest.backed_up_binaries {
        let src = latest_dir.join("bin").join(bin_name);
        if src.is_file() {
            let dst = target_bin_dir.join(bin_name);
            atomic_replace_binary(&src, &dst)?;
            restored_bins.push(bin_name.clone());
        }
    }

    if let Some(config_dir) = config_root_dir() {
        let data_src = latest_dir.join("data");
        if data_src.is_dir() {
            let _ = copy_dir_bounded(&data_src, &config_dir, 0);
        }
    }

    Ok(format!(
        "Restored minicode v{} ({}) from {}",
        manifest.previous_version,
        restored_bins.join(", "),
        latest_dir.display()
    ))
}

/// Parses expected lowercase hex SHA-256 for `asset_name` from a `.sha256` or `checksums.txt` body.
#[must_use]
pub fn parse_expected_sha256(checksum_body: &str, asset_name: &str) -> Option<String> {
    for line in checksum_body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let rest = parts.next().map(|s| s.trim_start_matches('*'));
        if rest.is_none() || rest.is_some_and(|r| r == asset_name || r.ends_with(asset_name)) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Computes lowercase hex SHA-256 using our NIST-tested pure-Rust implementation.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256_digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Executes the full verified self-update pipeline:
/// 1. Detect install channel & permissions
/// 2. Back up user data + current binaries (`~/.config/minicode/backups/...`)
/// 3. Download release archive + SHA-256 checksum
/// 4. Verify SHA-256 digest natively in Rust
/// 5. Extract to isolated staging directory & smoke-test extracted binary (`--version`)
/// 6. Atomically replace `minicode` (plus `minidoctor`, `minibrowse` if present)
pub async fn perform_self_update(
    release: &ReleaseInfo,
    progress_tx: Option<mpsc::UnboundedSender<UpdateProgress>>,
) -> Result<(PathBuf, PathBuf, Vec<String>), String> {
    let emit = |ev: UpdateProgress| {
        if let Some(ref tx) = progress_tx {
            let _ = tx.send(ev);
        }
    };

    let exe_path =
        std::env::current_exe().map_err(|e| format!("Could not resolve current binary: {e}"))?;
    let exe_path = fs::canonicalize(&exe_path).unwrap_or(exe_path);

    match InstallChannel::detect(&exe_path) {
        InstallChannel::Homebrew => {
            let msg =
                "minicode is managed by Homebrew. Run `brew upgrade minicode` to update cleanly."
                    .to_string();
            emit(UpdateProgress::Failed(msg.clone()));
            return Err(msg);
        }
        InstallChannel::ReadOnly => {
            let msg = format!(
                "Binary directory `{}` is not writable. Re-run installer with permissions or run `curl -fsSL https://raw.githubusercontent.com/{GITHUB_REPO}/main/install.sh | bash`.",
                exe_path.parent().map_or_else(|| ".".to_string(), |p| p.display().to_string())
            );
            emit(UpdateProgress::Failed(msg.clone()));
            return Err(msg);
        }
        InstallChannel::Standalone | InstallChannel::Cargo => {}
    }

    // 1. Automatic pre-update backup of user data + binaries
    emit(UpdateProgress::BackingUp(format!(
        "Backing up config, vault & v{CURRENT_VERSION} binaries..."
    )));
    let (backup_dir, _) = create_pre_update_backup(&exe_path).inspect_err(|e| {
        emit(UpdateProgress::Failed(e.clone()));
    })?;

    // 2. Download archive & checksum
    emit(UpdateProgress::Downloading(format!(
        "Downloading {}...",
        release.asset_name
    )));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(DOWNLOAD_TIMEOUT_SECS))
        .user_agent(format!("minicode/{CURRENT_VERSION}"))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let archive_resp = client
        .get(&release.asset_download_url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    if !archive_resp.status().is_success() {
        let msg = format!("Download HTTP error: {}", archive_resp.status());
        emit(UpdateProgress::Failed(msg.clone()));
        return Err(msg);
    }
    let archive_bytes = archive_resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading archive bytes: {e}"))?;

    // 3. Verify SHA-256 digest natively in Rust
    emit(UpdateProgress::VerifyingChecksum);
    if let Some(ref checksum_url) = release.checksum_url {
        let csum_resp = client
            .get(checksum_url)
            .send()
            .await
            .map_err(|e| format!("Failed fetching SHA-256 checksum: {e}"))?;
        if !csum_resp.status().is_success() {
            let msg = format!("Checksum download HTTP error: {}", csum_resp.status());
            emit(UpdateProgress::Failed(msg.clone()));
            return Err(msg);
        }
        let csum_text = csum_resp
            .text()
            .await
            .map_err(|e| format!("Failed reading checksum text: {e}"))?;
        let expected = parse_expected_sha256(&csum_text, &release.asset_name).ok_or_else(|| {
            let msg = format!(
                "Could not find SHA-256 entry for `{}` in release checksums.",
                release.asset_name
            );
            emit(UpdateProgress::Failed(msg.clone()));
            msg
        })?;
        let actual = sha256_hex(&archive_bytes);
        if actual != expected {
            let msg = format!(
                "SHA-256 integrity mismatch for {}! Expected {}, got {}. Aborting update (backup preserved at {}).",
                release.asset_name,
                expected,
                actual,
                backup_dir.display()
            );
            emit(UpdateProgress::Failed(msg.clone()));
            return Err(msg);
        }
    }

    // 4. Extract archive inside isolated staging directory
    emit(UpdateProgress::Extracting);
    let stage_dir =
        std::env::temp_dir().join(format!("minicode-update-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&stage_dir).map_err(|e| format!("Failed creating staging dir: {e}"))?;
    let archive_path = stage_dir.join(&release.asset_name);
    fs::write(&archive_path, &archive_bytes)
        .map_err(|e| format!("Failed writing staged archive: {e}"))?;

    let extract_dir = stage_dir.join("extracted");
    fs::create_dir_all(&extract_dir).map_err(|e| format!("Failed creating extract dir: {e}"))?;

    let extract_status = if release.asset_name.ends_with(".zip") {
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                    archive_path.display(),
                    extract_dir.display()
                ),
            ])
            .status()
    } else {
        Command::new("tar")
            .arg("-xzf")
            .arg(&archive_path)
            .arg("-C")
            .arg(&extract_dir)
            .status()
    };

    match extract_status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            let _ = fs::remove_dir_all(&stage_dir);
            let msg = format!("Archive extraction failed with exit code {:?}", s.code());
            emit(UpdateProgress::Failed(msg.clone()));
            return Err(msg);
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&stage_dir);
            let msg = format!("Failed invoking archive extractor: {e}");
            emit(UpdateProgress::Failed(msg.clone()));
            return Err(msg);
        }
    }

    // 5. Verify staged binary before swapping (smoke test `--version`)
    let bin_ext = if cfg!(windows) { ".exe" } else { "" };
    let staged_minicode = extract_dir.join(format!("minicode{bin_ext}"));
    if !staged_minicode.is_file() {
        let _ = fs::remove_dir_all(&stage_dir);
        let msg = "Extracted archive did not contain the `minicode` binary.".to_string();
        emit(UpdateProgress::Failed(msg.clone()));
        return Err(msg);
    }
    set_executable_permissions(&staged_minicode);

    let smoke_ok = Command::new(&staged_minicode)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !smoke_ok {
        let _ = fs::remove_dir_all(&stage_dir);
        let msg = "Downloaded binary failed `--version` smoke check; aborting safely.".to_string();
        emit(UpdateProgress::Failed(msg.clone()));
        return Err(msg);
    }

    // 6. Atomic replacement of minicode + companion binaries (minidoctor, minibrowse)
    emit(UpdateProgress::Installing);
    let target_dir = exe_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut updated_binaries = Vec::new();

    for base in COMPANION_BINARIES {
        let bin_name = format!("{base}{bin_ext}");
        let src = extract_dir.join(&bin_name);
        if !src.is_file() {
            continue;
        }
        set_executable_permissions(&src);
        let dst = if *base == "minicode" {
            exe_path.clone()
        } else {
            target_dir.join(&bin_name)
        };
        if let Err(e) = atomic_replace_binary(&src, &dst) {
            let _ = fs::remove_dir_all(&stage_dir);
            emit(UpdateProgress::Failed(e.clone()));
            return Err(e);
        }
        updated_binaries.push(bin_name);
    }

    let _ = fs::remove_dir_all(&stage_dir);

    // Clear stale cached release so the newly launched binary starts fresh
    let mut state = load_update_state();
    state.cached_release = None;
    state.skipped_version = None;
    state.last_checked_epoch_secs = now_epoch_secs();
    save_update_state(&state);

    emit(UpdateProgress::Complete {
        new_version: release.version.clone(),
        backup_dir: backup_dir.clone(),
        restart_binary: exe_path.clone(),
        updated_binaries: updated_binaries.clone(),
    });

    Ok((exe_path, backup_dir, updated_binaries))
}

fn set_executable_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Atomically replaces `dst` with `src` using same-directory staging + rename.
/// On Unix, renaming over a running executable is atomic and preserves running inode until exit.
/// On Windows, moves the running binary aside to `.old` before placing the new executable.
fn atomic_replace_binary(src: &Path, dst: &Path) -> Result<(), String> {
    let parent = dst
        .parent()
        .ok_or_else(|| format!("Invalid binary destination: {}", dst.display()))?;
    let file_name = dst
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("minicode");
    let staged_same_fs = parent.join(format!(".{file_name}.new.{}", std::process::id()));

    fs::copy(src, &staged_same_fs)
        .map_err(|e| format!("Failed staging binary into {}: {e}", parent.display()))?;
    set_executable_permissions(&staged_same_fs);

    #[cfg(windows)]
    {
        if dst.exists() {
            let old = parent.join(format!("{file_name}.old"));
            let _ = fs::remove_file(&old);
            fs::rename(dst, &old)
                .map_err(|e| format!("Failed moving running Windows binary aside: {e}"))?;
        }
    }

    fs::rename(&staged_same_fs, dst).map_err(|e| {
        let _ = fs::remove_file(&staged_same_fs);
        format!("Failed atomic swap of {}: {e}", dst.display())
    })
}

/// Replaces the current process with the freshly installed binary using identical CLI arguments.
/// Must ONLY be called after the TUI has exited alternate screen and restored raw terminal state.
pub fn reexec_updated_binary(binary_path: &Path) -> ! {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(binary_path).args(&args).exec();
        tracing::error!(error = %err, path = %binary_path.display(), "exec() restart failed");
        std::process::exit(1);
    }

    #[cfg(not(unix))]
    {
        let status = Command::new(binary_path)
            .args(&args)
            .status()
            .map(|s| s.code().unwrap_or(0))
            .unwrap_or(1);
        std::process::exit(status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison_and_prerelease_rules() {
        let cur = SemVer::parse("0.6.9").unwrap();
        let next = SemVer::parse("v0.7.0").unwrap();
        let same = SemVer::parse("0.6.9").unwrap();
        let older = SemVer::parse("0.6.8").unwrap();
        let pre = SemVer::parse("0.7.0-rc.1").unwrap();
        let stable = SemVer::parse("0.7.0").unwrap();

        assert!(next.is_newer_than(&cur));
        assert!(!same.is_newer_than(&cur));
        assert!(!older.is_newer_than(&cur));
        assert!(stable.is_newer_than(&pre));
        assert!(!pre.is_newer_than(&stable));
    }

    #[test]
    fn test_sha256_parsing_and_verification() {
        let payload = b"minicode-release-archive-bytes";
        let digest = sha256_hex(payload);
        assert_eq!(digest.len(), 64);

        let checksums = format!(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  other.tar.gz\n\
             {digest}  minicode-x86_64-unknown-linux-gnu.tar.gz\n"
        );
        let parsed =
            parse_expected_sha256(&checksums, "minicode-x86_64-unknown-linux-gnu.tar.gz").unwrap();
        assert_eq!(parsed, digest);
        assert!(parse_expected_sha256("not-a-hash  foo.tar.gz", "foo.tar.gz").is_none());
    }

    #[test]
    fn test_pre_update_backup_creates_manifest_and_preserves_data_and_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg_dir = tmp.path().join("cfg");
        let bin_dir = tmp.path().join("bin");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::create_dir_all(&bin_dir).unwrap();

        fs::write(cfg_dir.join("config.toml"), "theme = \"aura-dark-plus\"\n").unwrap();
        let fake_bin = bin_dir.join(if cfg!(windows) {
            "minicode.exe"
        } else {
            "minicode"
        });
        fs::write(&fake_bin, b"#!/bin/sh\necho old\n").unwrap();

        // Point config root to temp dir cleanly via scoped env var
        let prev = std::env::var_os("MINICODE_CONFIG_DIR");
        std::env::set_var("MINICODE_CONFIG_DIR", &cfg_dir);
        let result = create_pre_update_backup(&fake_bin);
        match prev {
            Some(v) => std::env::set_var("MINICODE_CONFIG_DIR", v),
            None => std::env::remove_var("MINICODE_CONFIG_DIR"),
        }

        let (backup_dir, manifest) = result.expect("backup succeeds");
        assert!(backup_dir.join("manifest.json").is_file());
        assert!(backup_dir.join("data/config.toml").is_file());
        assert!(manifest
            .backed_up_binaries
            .iter()
            .any(|b| b.starts_with("minicode")));
        assert!(manifest.backed_up_data.iter().any(|d| d == "config.toml"));
    }
}
