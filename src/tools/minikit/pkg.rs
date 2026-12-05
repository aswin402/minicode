use crate::error::{Result, ToolError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

/// Metadata for a resolved package across npm, PyPI, crates.io, pub.dev, or Go proxy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PkgInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub runtime: String,
    pub homepage: Option<String>,
    pub repository: Option<String>,
    pub license: Option<String>,
}

/// Semver drift classification for a single dependency in `kit_outdated`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionDrift {
    UpToDate,
    Patch,
    Minor,
    Major,
    Unknown,
}

impl VersionDrift {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::UpToDate => "up-to-date",
            Self::Patch => "patch",
            Self::Minor => "minor",
            Self::Major => "MAJOR",
            Self::Unknown => "check",
        }
    }
}

/// Single audited package row returned by `PkgRegistry::audit_outdated`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutdatedPkgEntry {
    pub name: String,
    pub scope: String,
    pub current: String,
    pub latest: String,
    pub drift: VersionDrift,
}

/// Complete live outdated-dependency audit report for a workspace (`kit_outdated`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutdatedAuditReport {
    pub runtime: String,
    pub package_manager: String,
    pub checked_count: usize,
    pub outdated_count: usize,
    pub entries: Vec<OutdatedPkgEntry>,
}

/// Upgraded multi-ecosystem package registry client, manifest updater, and outdated auditor.
pub struct PkgRegistry {
    client: reqwest::Client,
}

impl Default for PkgRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl PkgRegistry {
    pub fn new() -> Self {
        Self::with_timeout(Duration::from_secs(15))
    }

    pub fn with_timeout(timeout: Duration) -> Self {
        let user_agent = format!(
            "minicode/{} (https://github.com/aswin402/minicode)",
            env!("CARGO_PKG_VERSION")
        );
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent(user_agent)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }

    fn validate_pkg_name(name: &str, tool_name: &str) -> Result<String> {
        let clean = name.trim();
        if clean.is_empty()
            || clean.starts_with('-')
            || clean.chars().any(char::is_whitespace)
            || clean.contains("..")
            || clean.contains(';')
            || clean.contains('|')
            || clean.contains('&')
            || clean.contains('`')
            || clean.contains('$')
        {
            return Err(ToolError::InvalidArguments {
                name: tool_name.to_string(),
                reason: format!(
                    "Invalid package name '{}': must be non-empty, not start with '-', and contain no shell metacharacters or whitespace",
                    name
                ),
            }
            .into());
        }
        Ok(clean.to_string())
    }

    /// Auto-detects the project's upstream registry ID (`npm`, `pypi`, `cargo`, `pub`, `go`).
    pub fn detect_runtime(workspace_root: &Path) -> String {
        if let Some(manifest_path) = super::resolve_manifest_path(workspace_root) {
            if let Ok(content) = fs::read_to_string(&manifest_path) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(r) = val.get("runtime").and_then(|v| v.as_str()) {
                        if let Some(desc) = super::find_runtime_descriptor(r) {
                            return desc.registry_id.to_string();
                        }
                    }
                }
            }
        }

        super::detect_workspace_runtime_descriptor(workspace_root)
            .map(|d| d.registry_id.to_string())
            .unwrap_or_else(|| "npm".to_string())
    }

    /// Auto-detects the project's actual package manager CLI (`bun`, `pnpm`, `yarn`, `npm`, `uv`, `pip`, `cargo`, `flutter`, `go`).
    pub fn detect_package_manager(workspace_root: &Path) -> String {
        if let Some(manifest_path) = super::resolve_manifest_path(workspace_root) {
            if let Ok(content) = fs::read_to_string(&manifest_path) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(pm) = val.get("package_manager").and_then(|v| v.as_str()) {
                        if let Some(desc) = super::find_runtime_descriptor(pm) {
                            return desc.package_manager.to_string();
                        }
                    }
                    if let Some(r) = val.get("runtime").and_then(|v| v.as_str()) {
                        if let Some(desc) = super::find_runtime_descriptor(r) {
                            return desc.package_manager.to_string();
                        }
                    }
                }
            }
        }

        if workspace_root.join("uv.lock").exists() || workspace_root.join("pyproject.toml").exists()
        {
            return "uv".to_string();
        }
        if workspace_root.join("requirements.txt").exists() {
            return "pip".to_string();
        }

        super::detect_workspace_runtime_descriptor(workspace_root)
            .map(|d| d.package_manager.to_string())
            .unwrap_or_else(|| "npm".to_string())
    }

    fn registry_id_for(runtime_or_pm: &str) -> &str {
        match runtime_or_pm {
            "npm" | "bun" | "node" | "pnpm" | "yarn" => "npm",
            "pypi" | "pip" | "python" | "uv" => "pypi",
            "cargo" | "rust" => "cargo",
            "pub" | "dart" | "flutter" => "pub",
            "go" | "golang" => "go",
            other => other,
        }
    }

    /// Fetches verified package metadata and latest stable version from the upstream registry.
    pub async fn fetch_info(
        &self,
        name: &str,
        runtime_opt: Option<&str>,
        workspace_root: &Path,
    ) -> Result<PkgInfo> {
        let clean_name = Self::validate_pkg_name(name, "kit_info")?;
        let runtime = runtime_opt
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| Self::detect_runtime(workspace_root));

        match Self::registry_id_for(&runtime) {
            "npm" => self.fetch_npm(&clean_name).await,
            "pypi" => self.fetch_pypi(&clean_name).await,
            "cargo" => self.fetch_cargo(&clean_name).await,
            "pub" => self.fetch_pub(&clean_name).await,
            "go" => self.fetch_go(&clean_name).await,
            _ => Err(ToolError::InvalidArguments {
                name: "kit_info".to_string(),
                reason: format!(
                    "Unsupported runtime '{}'. Supported: npm, pypi, cargo, pub, go",
                    runtime
                ),
            }
            .into()),
        }
    }

    /// Resolves the latest stable version matching an optional major version ceiling (`compat_major`).
    /// Used by `versions.rs` during 3-tier dynamic stack scaffolding.
    pub async fn fetch_latest_version_matching(
        &self,
        name: &str,
        registry_id: &str,
        compat_major: Option<u64>,
    ) -> Result<String> {
        let clean_name = Self::validate_pkg_name(name, "kit_info")?;
        match Self::registry_id_for(registry_id) {
            "npm" => {
                self.fetch_npm_version_matching(&clean_name, compat_major)
                    .await
            }
            "pypi" => {
                let info = self.fetch_pypi(&clean_name).await?;
                if let Some(major) = compat_major {
                    if parse_semver_tuple(&info.version).is_some_and(|(m, _, _)| m == major) {
                        return Ok(info.version);
                    }
                    return Err(ToolError::CommandExec(format!(
                        "PyPI latest '{}' for '{}' does not match compat major {}",
                        info.version, clean_name, major
                    ))
                    .into());
                }
                Ok(info.version)
            }
            "cargo" => {
                let info = self.fetch_cargo(&clean_name).await?;
                if let Some(major) = compat_major {
                    if parse_semver_tuple(&info.version).is_some_and(|(m, _, _)| m == major) {
                        return Ok(info.version);
                    }
                    return Err(ToolError::CommandExec(format!(
                        "crates.io latest '{}' for '{}' does not match compat major {}",
                        info.version, clean_name, major
                    ))
                    .into());
                }
                Ok(info.version)
            }
            "pub" => {
                let info = self.fetch_pub(&clean_name).await?;
                Ok(info.version)
            }
            "go" => {
                let info = self.fetch_go(&clean_name).await?;
                Ok(info.version)
            }
            other => Err(ToolError::InvalidArguments {
                name: "kit_info".to_string(),
                reason: format!("Unsupported registry '{}'", other),
            }
            .into()),
        }
    }

    /// Adds a package to the workspace's manifest file using the project's true package manager
    /// and synchronizes `minikit.json`.
    pub async fn add_to_project(
        &self,
        workspace_root: &Path,
        name: &str,
        version_opt: Option<&str>,
        runtime_opt: Option<&str>,
        is_dev: bool,
    ) -> Result<String> {
        let clean_name = Self::validate_pkg_name(name, "kit_add")?;
        let pm = runtime_opt
            .map(|s| s.trim().to_ascii_lowercase())
            .map(|r| match r.as_str() {
                "npm" | "node" => {
                    let detected = Self::detect_package_manager(workspace_root);
                    if matches!(detected.as_str(), "bun" | "pnpm" | "yarn" | "npm") {
                        detected
                    } else {
                        "npm".to_string()
                    }
                }
                "pypi" | "python" => {
                    let detected = Self::detect_package_manager(workspace_root);
                    if matches!(detected.as_str(), "uv" | "pip") {
                        detected
                    } else {
                        "uv".to_string()
                    }
                }
                "rust" => "cargo".to_string(),
                "pub" | "dart" => "flutter".to_string(),
                "golang" => "go".to_string(),
                other => other.to_string(),
            })
            .unwrap_or_else(|| Self::detect_package_manager(workspace_root));

        let registry_id = Self::registry_id_for(&pm).to_string();

        // If version is omitted, fetch latest verified stable version from registry
        let explicit_version = version_opt
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string);
        let (version, pkg_info) = match explicit_version.clone() {
            Some(v) => (v, None),
            None => {
                let info = self
                    .fetch_info(&clean_name, Some(&registry_id), workspace_root)
                    .await?;
                (info.version.clone(), Some(info))
            }
        };

        let pkg_spec_for_cli = match (&explicit_version, pm.as_str()) {
            (Some(v), "bun" | "npm" | "pnpm" | "yarn") => format!("{clean_name}@{v}"),
            (Some(v), "cargo") => format!("{clean_name}@{v}"),
            (Some(v), "uv" | "pip") => {
                if v.starts_with(['=', '>', '<', '~']) {
                    format!("{clean_name}{v}")
                } else {
                    format!("{clean_name}=={v}")
                }
            }
            (Some(v), "flutter") => format!("{clean_name}:{v}"),
            (Some(v), "go") => {
                let prefixed = if v.starts_with('v') {
                    v.clone()
                } else {
                    format!("v{v}")
                };
                format!("{clean_name}@{prefixed}")
            }
            (None, _) => clean_name.clone(),
            (Some(_), _) => clean_name.clone(),
        };

        // 1. Try running the project's true native package manager CLI
        let mut installer_succeeded = false;
        let installer_writes_manifest = pm != "pip";
        let installer_spec: Option<(&str, Vec<&str>)> = match pm.as_str() {
            "bun" => Some((
                "bun",
                if is_dev {
                    vec!["add", "-d"]
                } else {
                    vec!["add"]
                },
            )),
            "npm" => Some((
                "npm",
                if is_dev {
                    vec!["install", "-D"]
                } else {
                    vec!["install"]
                },
            )),
            "pnpm" => Some((
                "pnpm",
                if is_dev {
                    vec!["add", "-D"]
                } else {
                    vec!["add"]
                },
            )),
            "yarn" => Some((
                "yarn",
                if is_dev {
                    vec!["add", "-D"]
                } else {
                    vec!["add"]
                },
            )),
            "cargo" => Some((
                "cargo",
                if is_dev {
                    vec!["add", "--dev"]
                } else {
                    vec!["add"]
                },
            )),
            "uv" => Some((
                "uv",
                if is_dev {
                    vec!["add", "--dev"]
                } else {
                    vec!["add"]
                },
            )),
            "pip" => Some(("pip", vec!["install"])),
            "flutter" => Some((
                "flutter",
                if is_dev {
                    vec!["pub", "add", "--dev"]
                } else {
                    vec!["pub", "add"]
                },
            )),
            "go" => Some(("go", vec!["get"])),
            _ => None,
        };

        if let Some((cmd, mut base_args)) = installer_spec {
            base_args.push(pkg_spec_for_cli.as_str());
            let mut async_cmd = tokio::process::Command::new(cmd);
            async_cmd
                .args(&base_args)
                .current_dir(workspace_root)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true);
            if let Ok(Ok(out)) =
                tokio::time::timeout(Duration::from_secs(60), async_cmd.output()).await
            {
                if out.status.success() {
                    installer_succeeded = true;
                }
            }
        }

        // 2. Fallback to manual manifest injection if CLI wasn't installed, failed, or (for pip) doesn't edit manifests
        if !installer_succeeded || !installer_writes_manifest {
            match registry_id.as_str() {
                "npm" => {
                    Self::add_to_npm_manifest(workspace_root, &clean_name, &version, is_dev)?;
                }
                "cargo" => {
                    Self::add_to_cargo_manifest(workspace_root, &clean_name, &version, is_dev)?;
                }
                "pypi" => {
                    Self::add_to_python_manifest(workspace_root, &clean_name, &version, is_dev)?;
                }
                "pub" => {
                    Self::add_to_flutter_manifest(workspace_root, &clean_name, &version, is_dev)?;
                }
                _ => {}
            }
        }

        // 3. Update minikit.json manifest
        Self::add_to_kit_manifest(workspace_root, &clean_name, is_dev)?;

        let desc = pkg_info
            .map(|i| format!("\nDescription: {}", i.description))
            .unwrap_or_default();

        Ok(format!(
            "✔ Successfully added `{}` v{} ({}, via `{}`) to project dependencies.{}",
            clean_name,
            version,
            if is_dev { "dev" } else { "production" },
            if installer_succeeded {
                pm.as_str()
            } else {
                "manifest"
            },
            desc
        ))
    }

    async fn fetch_registry_json<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        registry_label: &str,
        pkg_label: &str,
        name: &str,
        extra_headers: &[(&str, &str)],
    ) -> Result<T> {
        let mut req = self.client.get(url);
        for (k, v) in extra_headers {
            req = req.header(*k, *v);
        }
        let resp = req.send().await.map_err(|e| {
            ToolError::CommandExec(format!(
                "Failed to reach {} registry: {}",
                registry_label, e
            ))
        })?;

        if !resp.status().is_success() {
            return Err(ToolError::InvalidArguments {
                name: "kit_info".to_string(),
                reason: format!(
                    "{} '{}' not found (HTTP {})",
                    pkg_label,
                    name,
                    resp.status()
                ),
            }
            .into());
        }

        resp.json().await.map_err(|e| {
            ToolError::CommandExec(format!(
                "Failed to parse {} registry JSON: {}",
                registry_label, e
            ))
            .into()
        })
    }

    fn encode_npm_package_path(name: &str) -> String {
        if name.starts_with('@') {
            name.replace('/', "%2F")
        } else {
            name.to_string()
        }
    }

    async fn fetch_npm(&self, name: &str) -> Result<PkgInfo> {
        let encoded = Self::encode_npm_package_path(name);
        let url = format!("https://registry.npmjs.org/{}", encoded);
        let data: NpmResponse = self
            .fetch_registry_json(
                &url,
                "npm",
                "npm package",
                name,
                &[("Accept", "application/vnd.npm.install-v1+json")],
            )
            .await?;

        let latest_tag = data.dist_tags.get("latest").cloned().unwrap_or_default();
        let pkg = data.versions.get(&latest_tag).cloned().unwrap_or_default();

        Ok(PkgInfo {
            name: name.to_string(),
            version: pkg.version.unwrap_or(latest_tag),
            description: pkg.description.unwrap_or_default(),
            runtime: "npm".to_string(),
            homepage: pkg.homepage,
            repository: pkg.repository.and_then(|r| r.url),
            license: pkg.license,
        })
    }

    async fn fetch_npm_version_matching(
        &self,
        name: &str,
        compat_major: Option<u64>,
    ) -> Result<String> {
        let encoded = Self::encode_npm_package_path(name);
        let url = format!("https://registry.npmjs.org/{}", encoded);
        let data: NpmResponse = self
            .fetch_registry_json(
                &url,
                "npm",
                "npm package",
                name,
                &[("Accept", "application/vnd.npm.install-v1+json")],
            )
            .await?;

        if let Some(target_major) = compat_major {
            let mut best: Option<((u64, u64, u64), String)> = None;
            for ver_key in data.versions.keys() {
                // Skip pre-release tags like 9.0.0-rc.1 or 10.0.0-alpha.0
                if ver_key.contains('-') {
                    continue;
                }
                if let Some((maj, min, pat)) = parse_semver_tuple(ver_key) {
                    if maj == target_major {
                        let candidate = (maj, min, pat);
                        if best.as_ref().is_none_or(|(b, _)| candidate > *b) {
                            best = Some((candidate, ver_key.clone()));
                        }
                    }
                }
            }
            if let Some((_, best_str)) = best {
                return Ok(best_str);
            }
        }

        let latest = data
            .dist_tags
            .get("latest")
            .cloned()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ToolError::CommandExec(format!("npm package '{}' missing latest dist-tag", name))
            })?;
        Ok(latest)
    }

    async fn fetch_pypi(&self, name: &str) -> Result<PkgInfo> {
        let url = format!("https://pypi.org/pypi/{}/json", name);
        let data: PyPIResponse = self
            .fetch_registry_json(&url, "PyPI", "PyPI package", name, &[])
            .await?;

        let info = data.info;
        Ok(PkgInfo {
            name: info.name,
            version: info.version,
            description: info.summary.unwrap_or_default(),
            runtime: "pypi".to_string(),
            homepage: info.home_page,
            repository: info.project_urls.and_then(|u| u.get("Source").cloned()),
            license: info.license,
        })
    }

    async fn fetch_cargo(&self, name: &str) -> Result<PkgInfo> {
        let url = format!("https://crates.io/api/v1/crates/{}", name);
        let user_agent = format!(
            "minicode/{} (https://github.com/aswin402/minicode)",
            env!("CARGO_PKG_VERSION")
        );
        let data: CargoResponse = self
            .fetch_registry_json(
                &url,
                "crates.io",
                "crates.io crate",
                name,
                &[("User-Agent", &user_agent)],
            )
            .await?;

        let crate_data = data.crate_data;
        let stable_ver = crate_data
            .max_stable_version
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(crate_data.max_version);
        Ok(PkgInfo {
            name: crate_data.name,
            version: stable_ver,
            description: crate_data.description.unwrap_or_default(),
            runtime: "cargo".to_string(),
            homepage: crate_data.homepage,
            repository: crate_data.repository,
            license: crate_data.license,
        })
    }

    async fn fetch_pub(&self, name: &str) -> Result<PkgInfo> {
        let url = format!("https://pub.dev/api/packages/{}", name);
        let data: PubResponse = self
            .fetch_registry_json(&url, "pub.dev", "pub.dev package", name, &[])
            .await?;

        let pubspec = data.latest.pubspec;
        Ok(PkgInfo {
            name: pubspec.name,
            version: pubspec.version,
            description: pubspec.description.unwrap_or_default(),
            runtime: "pub".to_string(),
            homepage: pubspec.homepage,
            repository: None,
            license: None,
        })
    }

    fn escape_go_module_path(module: &str) -> String {
        let mut out = String::with_capacity(module.len());
        for c in module.chars() {
            if c.is_ascii_uppercase() {
                out.push('!');
                out.push(c.to_ascii_lowercase());
            } else {
                out.push(c);
            }
        }
        out
    }

    async fn fetch_go(&self, module: &str) -> Result<PkgInfo> {
        let escaped = Self::escape_go_module_path(module);
        let url = format!("https://proxy.golang.org/{}/@latest", escaped);
        let data: GoProxyLatest = self
            .fetch_registry_json(&url, "Go module proxy", "Go module", module, &[])
            .await?;

        Ok(PkgInfo {
            name: module.to_string(),
            version: data.version.trim_start_matches('v').to_string(),
            description: format!("Go module `{}`", module),
            runtime: "go".to_string(),
            homepage: Some(format!("https://pkg.go.dev/{}", module)),
            repository: None,
            license: None,
        })
    }

    fn add_to_npm_manifest(
        workspace_root: &Path,
        name: &str,
        version: &str,
        is_dev: bool,
    ) -> Result<()> {
        let pkg_path = workspace_root.join("package.json");
        let mut root: serde_json::Value = if pkg_path.exists() {
            let content = fs::read_to_string(&pkg_path).map_err(|e| ToolError::FileOp {
                path: pkg_path.display().to_string(),
                source: e,
            })?;
            serde_json::from_str(&content).unwrap_or_else(|_| serde_json::json!({}))
        } else {
            serde_json::json!({
                "name": workspace_root.file_name().and_then(|n| n.to_str()).unwrap_or("app"),
                "version": "0.1.0",
            })
        };

        let target_key = if is_dev {
            "devDependencies"
        } else {
            "dependencies"
        };
        if root.get(target_key).is_none() {
            root[target_key] = serde_json::json!({});
        }

        let ver_spec = if version.starts_with('^')
            || version.starts_with('~')
            || version.starts_with('>')
            || version.starts_with('=')
        {
            version.to_string()
        } else {
            format!("^{}", version)
        };

        if let Some(deps) = root.get_mut(target_key).and_then(|d| d.as_object_mut()) {
            deps.insert(name.to_string(), serde_json::Value::String(ver_spec));
        }

        let out_json = serde_json::to_string_pretty(&root).map_err(|e| {
            ToolError::CommandExec(format!("Failed to serialize package.json: {}", e))
        })?;
        fs::write(&pkg_path, out_json).map_err(|e| ToolError::FileOp {
            path: pkg_path.display().to_string(),
            source: e,
        })?;

        Ok(())
    }

    /// Checks whether a TOML key assignment line defines exact key `key` (not a suffix match like `tracing-log` for `log`).
    fn is_toml_key_line(trimmed: &str, key: &str) -> bool {
        if trimmed.starts_with('#') {
            return false;
        }
        let alt = if key.contains('-') {
            key.replace('-', "_")
        } else {
            key.replace('_', "-")
        };
        for cand in [key, alt.as_str()] {
            if let Some(rest) = trimmed.strip_prefix(cand) {
                let r = rest.trim_start();
                if r.starts_with('=') || r.starts_with('.') {
                    return true;
                }
            }
        }
        false
    }

    fn add_to_cargo_manifest(
        workspace_root: &Path,
        name: &str,
        version: &str,
        is_dev: bool,
    ) -> Result<()> {
        let cargo_path = workspace_root.join("Cargo.toml");
        if !cargo_path.exists() {
            return Ok(());
        }

        let content = fs::read_to_string(&cargo_path).map_err(|e| ToolError::FileOp {
            path: cargo_path.display().to_string(),
            source: e,
        })?;

        let target_section = if is_dev {
            "[dev-dependencies]"
        } else {
            "[dependencies]"
        };
        let dep_line = format!("{} = \"{}\"", name, version);

        // Section-scoped duplicate check (only inside [dependencies] / [dev-dependencies])
        let mut current_section = String::new();
        for line in content.lines() {
            let t = line.trim();
            if t.starts_with('[') && t.ends_with(']') {
                current_section = t.to_string();
                continue;
            }
            if (current_section == "[dependencies]" || current_section == "[dev-dependencies]")
                && Self::is_toml_key_line(t, name)
            {
                return Ok(());
            }
        }

        let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        let mut inserted = false;

        for (i, line) in lines.iter().enumerate() {
            if line.trim() == target_section {
                lines.insert(i + 1, dep_line.clone());
                inserted = true;
                break;
            }
        }

        if !inserted {
            lines.push(String::new());
            lines.push(target_section.to_string());
            lines.push(dep_line);
        }

        fs::write(&cargo_path, lines.join("\n") + "\n").map_err(|e| ToolError::FileOp {
            path: cargo_path.display().to_string(),
            source: e,
        })?;

        Ok(())
    }

    fn is_python_req_line_for(line: &str, name: &str) -> bool {
        let trimmed = line.trim().trim_matches(['"', '\'', ',']);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return false;
        }
        let lower_line = trimmed.to_ascii_lowercase().replace('_', "-");
        let lower_name = name.to_ascii_lowercase().replace('_', "-");
        if let Some(rem) = lower_line.strip_prefix(&lower_name) {
            let rem = rem.trim_start();
            rem.is_empty()
                || rem.starts_with("==")
                || rem.starts_with(">=")
                || rem.starts_with("<=")
                || rem.starts_with("~=")
                || rem.starts_with("!=")
                || rem.starts_with('>')
                || rem.starts_with('<')
                || rem.starts_with('[')
                || rem.starts_with(';')
                || rem.starts_with('@')
        } else {
            false
        }
    }

    fn add_to_python_manifest(
        workspace_root: &Path,
        name: &str,
        version: &str,
        is_dev: bool,
    ) -> Result<()> {
        let pyproject_path = workspace_root.join("pyproject.toml");
        if pyproject_path.exists() {
            let content = fs::read_to_string(&pyproject_path).unwrap_or_default();
            if content
                .lines()
                .any(|l| Self::is_python_req_line_for(l, name))
            {
                return Ok(());
            }
            let spec = if version.starts_with(['=', '>', '<', '~']) {
                format!("{name}{version}")
            } else {
                format!("{name}>={version}")
            };
            let target_key = if is_dev {
                "dev = ["
            } else {
                "dependencies = ["
            };
            let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
            let mut inserted = false;
            for (i, line) in lines.iter().enumerate() {
                if line.trim().starts_with(target_key) {
                    if line.trim().ends_with(']') {
                        let inner = line
                            .trim()
                            .trim_start_matches(target_key)
                            .trim_end_matches(']')
                            .trim();
                        let updated = if inner.is_empty() {
                            format!("{target_key}\"{spec}\"]")
                        } else {
                            format!("{target_key}{inner}, \"{spec}\"]")
                        };
                        lines[i] = updated;
                    } else {
                        lines.insert(i + 1, format!("    \"{spec}\","));
                    }
                    inserted = true;
                    break;
                }
            }
            if !inserted {
                if is_dev {
                    lines.push(String::new());
                    lines.push("[dependency-groups]".to_string());
                    lines.push(format!("dev = [\"{spec}\"]"));
                } else {
                    lines.push(format!("dependencies = [\"{spec}\"]"));
                }
            }
            fs::write(&pyproject_path, lines.join("\n") + "\n").map_err(|e| ToolError::FileOp {
                path: pyproject_path.display().to_string(),
                source: e,
            })?;
            return Ok(());
        }

        let req_path = workspace_root.join("requirements.txt");
        let dep_line = format!("{}=={}", name, version);

        if req_path.exists() {
            let content = fs::read_to_string(&req_path).unwrap_or_default();
            let already_present = content
                .lines()
                .any(|l| Self::is_python_req_line_for(l, name));

            if !already_present {
                let updated = format!("{}\n{}\n", content.trim_end(), dep_line);
                fs::write(&req_path, updated).ok();
            }
        } else {
            fs::write(&req_path, format!("{}\n", dep_line)).ok();
        }

        Ok(())
    }

    fn add_to_flutter_manifest(
        workspace_root: &Path,
        name: &str,
        version: &str,
        is_dev: bool,
    ) -> Result<()> {
        let pubspec_path = workspace_root.join("pubspec.yaml");
        if !pubspec_path.exists() {
            return Ok(());
        }

        let content = fs::read_to_string(&pubspec_path).unwrap_or_default();
        let target_section = if is_dev {
            "dev_dependencies:"
        } else {
            "dependencies:"
        };
        let dep_line = format!("  {}: ^{}", name, version);
        let exact_dep_prefix = format!("  {}:", name);

        // Only match 2-space indented entries inside dependencies/dev_dependencies
        let mut in_dep_section = false;
        for line in content.lines() {
            if !line.starts_with(' ') && !line.trim().is_empty() && !line.trim().starts_with('#') {
                in_dep_section =
                    line.trim() == "dependencies:" || line.trim() == "dev_dependencies:";
                continue;
            }
            if in_dep_section && line.starts_with(&exact_dep_prefix) {
                return Ok(());
            }
        }

        let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        let mut inserted = false;

        for (i, line) in lines.iter().enumerate() {
            if line.trim() == target_section {
                lines.insert(i + 1, dep_line.clone());
                inserted = true;
                break;
            }
        }

        if !inserted {
            lines.push(target_section.to_string());
            lines.push(dep_line);
        }

        fs::write(&pubspec_path, lines.join("\n") + "\n").ok();
        Ok(())
    }

    fn add_to_kit_manifest(workspace_root: &Path, name: &str, is_dev: bool) -> Result<()> {
        let manifest_candidates = [
            workspace_root.join(crate::constants::MINIKIT_MANIFEST_FILE),
            workspace_root.join(crate::constants::MINICODE_MANIFEST_FILE),
        ];

        for manifest_path in &manifest_candidates {
            if manifest_path.exists() {
                let content = fs::read_to_string(manifest_path).unwrap_or_default();
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&content) {
                    let key = if is_dev { "dev_packages" } else { "packages" };
                    if val.get(key).is_none() {
                        val[key] = serde_json::json!([]);
                    }

                    if let Some(arr) = val.get_mut(key).and_then(|a| a.as_array_mut()) {
                        let name_val = serde_json::Value::String(name.to_string());
                        if !arr.contains(&name_val) {
                            arr.push(name_val);
                            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                                fs::write(manifest_path, pretty).ok();
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Removes a dependency safely from section-scoped workspace manifests and updates `minikit.json`.
    pub fn remove_from_project(
        &self,
        workspace_root: &Path,
        name: &str,
        runtime_opt: Option<&str>,
    ) -> Result<String> {
        let clean_name = Self::validate_pkg_name(name, "kit_remove")?;
        let runtime = runtime_opt
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| Self::detect_runtime(workspace_root));

        let mut removed = false;

        match Self::registry_id_for(&runtime) {
            "npm" => {
                let pkg_json_path = workspace_root.join("package.json");
                if pkg_json_path.exists() {
                    let content = fs::read_to_string(&pkg_json_path).unwrap_or_default();
                    if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&content) {
                        for key in &[
                            "dependencies",
                            "devDependencies",
                            "peerDependencies",
                            "optionalDependencies",
                        ] {
                            if let Some(map) = val.get_mut(key).and_then(|d| d.as_object_mut()) {
                                if map.remove(&clean_name).is_some() {
                                    removed = true;
                                }
                            }
                        }
                        if removed {
                            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                                fs::write(&pkg_json_path, pretty).ok();
                            }
                        }
                    }
                }
            }
            "cargo" => {
                let cargo_toml = workspace_root.join("Cargo.toml");
                if cargo_toml.exists() {
                    let content = fs::read_to_string(&cargo_toml).unwrap_or_default();
                    let mut out_lines: Vec<&str> = Vec::new();
                    let mut in_dep_section = false;
                    let mut skip_multiline_brace_depth: i32 = 0;

                    for line in content.lines() {
                        let trimmed = line.trim();
                        if skip_multiline_brace_depth > 0 {
                            for ch in trimmed.chars() {
                                if ch == '{' {
                                    skip_multiline_brace_depth += 1;
                                } else if ch == '}' {
                                    skip_multiline_brace_depth -= 1;
                                }
                            }
                            continue;
                        }
                        if trimmed.starts_with('[') && trimmed.ends_with(']') {
                            in_dep_section = trimmed == "[dependencies]"
                                || trimmed == "[dev-dependencies]"
                                || trimmed == "[build-dependencies]"
                                || trimmed.ends_with(".dependencies]")
                                || trimmed.ends_with(".dev-dependencies]");
                            out_lines.push(line);
                            continue;
                        }
                        if in_dep_section && Self::is_toml_key_line(trimmed, &clean_name) {
                            removed = true;
                            let opens = trimmed.chars().filter(|&c| c == '{').count() as i32;
                            let closes = trimmed.chars().filter(|&c| c == '}').count() as i32;
                            if opens > closes {
                                skip_multiline_brace_depth = opens - closes;
                            }
                            continue;
                        }
                        out_lines.push(line);
                    }
                    if removed {
                        fs::write(&cargo_toml, out_lines.join("\n") + "\n").ok();
                    }
                }
            }
            "pypi" => {
                let pyproject_path = workspace_root.join("pyproject.toml");
                if pyproject_path.exists() {
                    let content = fs::read_to_string(&pyproject_path).unwrap_or_default();
                    let mut py_removed = false;
                    let filtered: Vec<&str> = content
                        .lines()
                        .filter(|l| {
                            if Self::is_python_req_line_for(l, &clean_name) {
                                py_removed = true;
                                false
                            } else {
                                true
                            }
                        })
                        .collect();
                    if py_removed {
                        removed = true;
                        fs::write(&pyproject_path, filtered.join("\n") + "\n").ok();
                    }
                }
                let req_path = workspace_root.join("requirements.txt");
                if req_path.exists() {
                    let content = fs::read_to_string(&req_path).unwrap_or_default();
                    let mut req_removed = false;
                    let filtered: Vec<&str> = content
                        .lines()
                        .filter(|l| {
                            if Self::is_python_req_line_for(l, &clean_name) {
                                req_removed = true;
                                false
                            } else {
                                true
                            }
                        })
                        .collect();
                    if req_removed {
                        removed = true;
                        fs::write(&req_path, filtered.join("\n") + "\n").ok();
                    }
                }
            }
            "pub" => {
                let pubspec_path = workspace_root.join("pubspec.yaml");
                if pubspec_path.exists() {
                    let content = fs::read_to_string(&pubspec_path).unwrap_or_default();
                    let exact_dep_prefix = format!("  {}:", clean_name);
                    let mut out_lines: Vec<&str> = Vec::new();
                    let mut in_dep_section = false;
                    let mut skipping_nested = false;

                    for line in content.lines() {
                        if !line.starts_with(' ')
                            && !line.trim().is_empty()
                            && !line.trim().starts_with('#')
                        {
                            in_dep_section = line.trim() == "dependencies:"
                                || line.trim() == "dev_dependencies:";
                            skipping_nested = false;
                            out_lines.push(line);
                            continue;
                        }
                        if skipping_nested {
                            if line.starts_with("    ") || line.trim().is_empty() {
                                continue;
                            }
                            skipping_nested = false;
                        }
                        if in_dep_section && line.starts_with(&exact_dep_prefix) {
                            removed = true;
                            if line.trim_end().ends_with(':') {
                                skipping_nested = true;
                            }
                            continue;
                        }
                        out_lines.push(line);
                    }
                    if removed {
                        fs::write(&pubspec_path, out_lines.join("\n") + "\n").ok();
                    }
                }
            }
            "go" => {
                let go_mod_path = workspace_root.join("go.mod");
                if go_mod_path.exists() {
                    let content = fs::read_to_string(&go_mod_path).unwrap_or_default();
                    let lines: Vec<&str> = content.lines().collect();
                    let filtered: Vec<&str> = lines
                        .into_iter()
                        .filter(|l| {
                            let trimmed = l.trim();
                            if trimmed.starts_with("//") {
                                return true;
                            }
                            let without_req =
                                trimmed.strip_prefix("require").unwrap_or(trimmed).trim();
                            if let Some(rem_part) = without_req.strip_prefix(&clean_name) {
                                let rem = rem_part.trim_start();
                                if rem.is_empty() || rem.starts_with('v') || rem.starts_with('/') {
                                    removed = true;
                                    return false;
                                }
                            }
                            true
                        })
                        .collect();
                    if removed {
                        fs::write(&go_mod_path, filtered.join("\n") + "\n").ok();
                    }
                }
            }
            _ => {}
        }

        // Also clean up from minikit.json / minicode.json
        for manifest_path in [
            workspace_root.join(crate::constants::MINIKIT_MANIFEST_FILE),
            workspace_root.join(crate::constants::MINICODE_MANIFEST_FILE),
        ] {
            if manifest_path.exists() {
                let content = fs::read_to_string(&manifest_path).unwrap_or_default();
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&content) {
                    let mut file_modified = false;
                    for key in &["packages", "dev_packages"] {
                        if let Some(arr) = val.get_mut(key).and_then(|a| a.as_array_mut()) {
                            let orig_len = arr.len();
                            arr.retain(|x| x.as_str() != Some(clean_name.as_str()));
                            if arr.len() < orig_len {
                                removed = true;
                                file_modified = true;
                            }
                        }
                    }
                    if file_modified {
                        if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                            fs::write(&manifest_path, pretty).ok();
                        }
                    }
                }
            }
        }

        if removed {
            Ok(format!(
                "✔ Successfully removed package `{}` from {} workspace dependencies and updated manifest.",
                clean_name, runtime
            ))
        } else {
            Ok(format!(
                "ℹ Package `{}` was not found in {} project manifests.",
                clean_name, runtime
            ))
        }
    }

    /// Reads declared dependencies & version specifiers from workspace manifests for live freshness auditing.
    pub fn collect_declared_versions(workspace_root: &Path) -> Vec<(String, String, String)> {
        let mut out: Vec<(String, String, String)> = Vec::new();

        // 1. package.json
        let pkg_json = workspace_root.join("package.json");
        if let Ok(raw) = fs::read_to_string(&pkg_json) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                for (section, scope) in [("dependencies", "prod"), ("devDependencies", "dev")] {
                    if let Some(map) = val.get(section).and_then(|v| v.as_object()) {
                        for (k, v) in map {
                            if let Some(ver) = v.as_str() {
                                if !ver.starts_with("workspace:")
                                    && !ver.starts_with("file:")
                                    && !ver.starts_with("git")
                                {
                                    out.push((k.clone(), scope.to_string(), ver.to_string()));
                                }
                            }
                        }
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }

        // 2. Cargo.toml
        let cargo_toml = workspace_root.join("Cargo.toml");
        if let Ok(raw) = fs::read_to_string(&cargo_toml) {
            if let Ok(parsed) = raw.parse::<toml::Value>() {
                for (section, scope) in [("dependencies", "prod"), ("dev-dependencies", "dev")] {
                    if let Some(tbl) = parsed.get(section).and_then(|v| v.as_table()) {
                        for (k, v) in tbl {
                            let ver_opt = v.as_str().map(str::to_string).or_else(|| {
                                v.as_table()
                                    .and_then(|t| t.get("version"))
                                    .and_then(|sv| sv.as_str())
                                    .map(str::to_string)
                            });
                            if let Some(ver) = ver_opt {
                                out.push((k.clone(), scope.to_string(), ver));
                            }
                        }
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }

        // 3. pyproject.toml
        let pyproject = workspace_root.join("pyproject.toml");
        if let Ok(raw) = fs::read_to_string(&pyproject) {
            if let Ok(parsed) = raw.parse::<toml::Value>() {
                if let Some(deps) = parsed
                    .get("project")
                    .and_then(|p| p.get("dependencies"))
                    .and_then(|d| d.as_array())
                {
                    for item in deps {
                        if let Some(s) = item.as_str() {
                            if let Some((pkg, ver)) = split_python_spec(s) {
                                out.push((pkg, "prod".to_string(), ver));
                            }
                        }
                    }
                }
                if let Some(dev_deps) = parsed
                    .get("dependency-groups")
                    .and_then(|g| g.get("dev"))
                    .and_then(|d| d.as_array())
                {
                    for item in dev_deps {
                        if let Some(s) = item.as_str() {
                            if let Some((pkg, ver)) = split_python_spec(s) {
                                out.push((pkg, "dev".to_string(), ver));
                            }
                        }
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }

        // 4. requirements.txt
        let reqs = workspace_root.join("requirements.txt");
        if let Ok(raw) = fs::read_to_string(&reqs) {
            for line in raw.lines() {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') || t.starts_with('-') {
                    continue;
                }
                if let Some((pkg, ver)) = split_python_spec(t) {
                    out.push((pkg, "prod".to_string(), ver));
                }
            }
            if !out.is_empty() {
                return out;
            }
        }

        // 5. pubspec.yaml
        let pubspec = workspace_root.join("pubspec.yaml");
        if let Ok(raw) = fs::read_to_string(&pubspec) {
            let mut scope: Option<&str> = None;
            for line in raw.lines() {
                if !line.starts_with(' ')
                    && !line.trim().is_empty()
                    && !line.trim().starts_with('#')
                {
                    scope = match line.trim() {
                        "dependencies:" => Some("prod"),
                        "dev_dependencies:" => Some("dev"),
                        _ => None,
                    };
                    continue;
                }
                if let Some(sc) = scope {
                    if line.starts_with("  ") && !line.starts_with("    ") {
                        if let Some((k, v)) = line.trim().split_once(':') {
                            let ver = v.trim();
                            if !ver.is_empty() && !ver.starts_with('#') && k != "flutter" {
                                out.push((k.trim().to_string(), sc.to_string(), ver.to_string()));
                            }
                        }
                    }
                }
            }
        }

        out
    }

    /// Concurrently audits declared workspace dependencies against live upstream registries (`kit_outdated`).
    pub async fn audit_outdated(&self, workspace_root: &Path) -> Result<OutdatedAuditReport> {
        let runtime = Self::detect_runtime(workspace_root);
        let package_manager = Self::detect_package_manager(workspace_root);
        let declared = Self::collect_declared_versions(workspace_root);
        let limited: Vec<(String, String, String)> = declared.into_iter().take(40).collect();

        let futs = limited.into_iter().map(|(name, scope, current)| {
            let reg = runtime.clone();
            async move {
                let latest_res = self.fetch_latest_version_matching(&name, &reg, None).await;
                let (latest, drift) = match latest_res {
                    Ok(latest_ver) => {
                        let d = classify_semver_drift(&current, &latest_ver);
                        (latest_ver, d)
                    }
                    Err(_) => ("(unavailable)".to_string(), VersionDrift::Unknown),
                };
                OutdatedPkgEntry {
                    name,
                    scope,
                    current,
                    latest,
                    drift,
                }
            }
        });

        let entries: Vec<OutdatedPkgEntry> =
            tokio::time::timeout(Duration::from_secs(12), futures::future::join_all(futs))
                .await
                .unwrap_or_default();

        let checked_count = entries.len();
        let outdated_count = entries
            .iter()
            .filter(|e| {
                matches!(
                    e.drift,
                    VersionDrift::Patch | VersionDrift::Minor | VersionDrift::Major
                )
            })
            .count();

        Ok(OutdatedAuditReport {
            runtime,
            package_manager,
            checked_count,
            outdated_count,
            entries,
        })
    }

    /// Formats an `OutdatedAuditReport` as a scannable Markdown table.
    #[must_use]
    pub fn format_outdated_markdown(report: &OutdatedAuditReport) -> String {
        if report.checked_count == 0 {
            return format!(
                "📦 **MiniKit Dependency Freshness Audit** (`{}` / `{}`)\n\nNo versioned dependencies found in workspace manifests.",
                report.runtime, report.package_manager
            );
        }
        let mut out = format!(
            "📦 **MiniKit Live Dependency Freshness Audit** (`{}` / `{}`)\n\
             • Checked: **{}** | Outdated: **{}**\n\n\
             | Package | Scope | Current | Latest | Drift |\n\
             | :--- | :---: | :--- | :--- | :---: |\n",
            report.runtime, report.package_manager, report.checked_count, report.outdated_count
        );
        for e in &report.entries {
            out.push_str(&format!(
                "| `{}` | {} | `{}` | `{}` | **{}** |\n",
                e.name,
                e.scope,
                e.current,
                e.latest,
                e.drift.badge()
            ));
        }
        out
    }
}

fn split_python_spec(raw: &str) -> Option<(String, String)> {
    let clean = raw.split('#').next()?.split(';').next()?.trim();
    if clean.is_empty() {
        return None;
    }
    let op_idx = clean.find(['=', '>', '<', '~', '!']);
    let (pkg_raw, ver_raw) = match op_idx {
        Some(idx) => (&clean[..idx], clean[idx..].trim()),
        None => (clean, "*"),
    };
    let pkg = pkg_raw.split('[').next()?.trim();
    if pkg.is_empty() {
        return None;
    }
    Some((pkg.to_string(), ver_raw.to_string()))
}

pub(crate) fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw
        .trim()
        .trim_start_matches(['^', '~', '=', '>', '<', 'v', ' '])
        .split([' ', ',', '-', '+'])
        .next()?;
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    Some((major, minor, patch))
}

#[must_use]
pub fn classify_semver_drift(current: &str, latest: &str) -> VersionDrift {
    let (Some((cmaj, cmin, cpat)), Some((lmaj, lmin, lpat))) =
        (parse_semver_tuple(current), parse_semver_tuple(latest))
    else {
        return VersionDrift::Unknown;
    };
    if lmaj > cmaj {
        VersionDrift::Major
    } else if lmaj == cmaj && lmin > cmin {
        VersionDrift::Minor
    } else if lmaj == cmaj && lmin == cmin && lpat > cpat {
        VersionDrift::Patch
    } else {
        VersionDrift::UpToDate
    }
}

// ── JSON Response Deserialization Models ─────────────────────────────────

#[derive(Deserialize, Default)]
struct NpmResponse {
    #[serde(rename = "dist-tags")]
    dist_tags: HashMap<String, String>,
    versions: HashMap<String, NpmVersion>,
}

#[derive(Deserialize, Default, Clone)]
struct NpmVersion {
    version: Option<String>,
    description: Option<String>,
    homepage: Option<String>,
    license: Option<String>,
    repository: Option<NpmRepo>,
}

#[derive(Deserialize, Default, Clone)]
struct NpmRepo {
    url: Option<String>,
}

#[derive(Deserialize)]
struct PyPIResponse {
    info: PyPIInfo,
}

#[derive(Deserialize)]
struct PyPIInfo {
    name: String,
    version: String,
    summary: Option<String>,
    home_page: Option<String>,
    license: Option<String>,
    project_urls: Option<HashMap<String, String>>,
}

#[derive(Deserialize)]
struct CargoResponse {
    #[serde(rename = "crate")]
    crate_data: CargoCrate,
}

#[derive(Deserialize)]
struct CargoCrate {
    name: String,
    max_version: String,
    #[serde(default)]
    max_stable_version: Option<String>,
    description: Option<String>,
    homepage: Option<String>,
    repository: Option<String>,
    license: Option<String>,
}

#[derive(Deserialize)]
struct PubResponse {
    latest: PubVersion,
}

#[derive(Deserialize)]
struct PubVersion {
    pubspec: PubPubspec,
}

#[derive(Deserialize)]
struct PubPubspec {
    name: String,
    version: String,
    description: Option<String>,
    homepage: Option<String>,
}

#[derive(Deserialize)]
struct GoProxyLatest {
    #[serde(rename = "Version")]
    version: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_detect_runtime_and_package_manager_distinction() {
        let temp = TempDir::new().unwrap();
        assert_eq!(PkgRegistry::detect_runtime(temp.path()), "npm");
        assert_eq!(PkgRegistry::detect_package_manager(temp.path()), "npm");

        fs::write(temp.path().join("bun.lock"), "").unwrap();
        assert_eq!(PkgRegistry::detect_runtime(temp.path()), "npm");
        assert_eq!(PkgRegistry::detect_package_manager(temp.path()), "bun");

        let py_dir = TempDir::new().unwrap();
        fs::write(
            py_dir.path().join("pyproject.toml"),
            "[project]\nname='x'\n",
        )
        .unwrap();
        assert_eq!(PkgRegistry::detect_runtime(py_dir.path()), "pypi");
        assert_eq!(PkgRegistry::detect_package_manager(py_dir.path()), "uv");

        let rs_dir = TempDir::new().unwrap();
        fs::write(rs_dir.path().join("Cargo.toml"), "[package]").unwrap();
        assert_eq!(PkgRegistry::detect_runtime(rs_dir.path()), "cargo");
        assert_eq!(PkgRegistry::detect_package_manager(rs_dir.path()), "cargo");
    }

    #[test]
    fn test_add_and_remove_scoped_cargo_and_pyproject_manifests() {
        let temp = TempDir::new().unwrap();
        let cargo_toml = temp.path().join("Cargo.toml");
        fs::write(
            &cargo_toml,
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\ntracing-log = \"0.2\"\n",
        )
        .unwrap();

        // Adding `log` must NOT falsely collide with `tracing-log`!
        PkgRegistry::add_to_cargo_manifest(temp.path(), "log", "0.4.22", false).unwrap();
        let content = fs::read_to_string(&cargo_toml).unwrap();
        assert!(content.contains("log = \"0.4.22\""));

        // Removing a package named `name` must NOT corrupt `[package].name`!
        let reg = PkgRegistry::new();
        let _ = reg
            .remove_from_project(temp.path(), "name", Some("cargo"))
            .unwrap();
        let after = fs::read_to_string(&cargo_toml).unwrap();
        assert!(after.contains("name = \"demo\""));

        // pyproject.toml add & remove
        let py_dir = TempDir::new().unwrap();
        fs::write(
            py_dir.path().join("pyproject.toml"),
            "[project]\nname = \"api\"\ndependencies = [\n    \"fastapi>=0.115.0\",\n]\n",
        )
        .unwrap();
        PkgRegistry::add_to_python_manifest(py_dir.path(), "httpx", "0.28.1", false).unwrap();
        let py_after = fs::read_to_string(py_dir.path().join("pyproject.toml")).unwrap();
        assert!(py_after.contains("\"httpx>=0.28.1\""));
        let _ = reg
            .remove_from_project(py_dir.path(), "httpx", Some("pypi"))
            .unwrap();
        let py_removed = fs::read_to_string(py_dir.path().join("pyproject.toml")).unwrap();
        assert!(!py_removed.contains("httpx"));
    }

    #[test]
    fn test_semver_drift_and_option_injection_guard() {
        assert_eq!(
            classify_semver_drift("^1.2.3", "2.0.0"),
            VersionDrift::Major
        );
        assert_eq!(
            classify_semver_drift("^1.2.3", "1.4.0"),
            VersionDrift::Minor
        );
        assert_eq!(
            classify_semver_drift("^1.2.3", "1.2.9"),
            VersionDrift::Patch
        );
        assert_eq!(
            classify_semver_drift("^1.2.3", "1.2.3"),
            VersionDrift::UpToDate
        );
        assert!(PkgRegistry::validate_pkg_name("--evil-flag", "kit_add").is_err());
        assert!(PkgRegistry::validate_pkg_name("foo;rm -rf /", "kit_add").is_err());
        assert_eq!(
            PkgRegistry::encode_npm_package_path("@tailwindcss/vite"),
            "@tailwindcss%2Fvite"
        );
    }
}
