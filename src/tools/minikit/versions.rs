//! 3-Tier Dynamic Package Version & Per-Scaffold Token Resolution Engine for MiniKit.
//!
//! Eliminates hardcoded package versions scattered across built-in stack templates:
//! - Tier 1: Native package manager resolution when installing (`bun`/`pnpm`/`npm`/`yarn`/`uv`/`cargo`/`flutter`/`go`)
//! - Tier 2: Concurrent live upstream registry resolution (`PkgRegistry`) with 24h local disk cache
//! - Tier 3: Single-source offline Last-Known-Good (`templates/lkg_versions.toml`) fallback
//!
//! Template placeholder syntax supported in any stack file:
//! - `{{pkg:<name>}}`                -> caret range (`^X.Y.Z` for npm/pub, `>=X.Y.Z` for pypi, `X.Y` for cargo)
//! - `{{pkg:<name>:<compat_major>}}` -> constrained to major (e.g. `{{pkg:eslint:^9}}`, `{{pkg:react:^19}}`)
//! - `{{pkg_raw:<name>}}`            -> bare version string (`X.Y.Z`) without prefix
//! - `{{pkg_raw:<name>:<major>}}`    -> bare version constrained to major
//! - `{{project_name}}`              -> display name of destination directory
//! - `{{project_slug}}`              -> lowercase kebab-case safe package name
//! - `{{project_ident}}`             -> lowercase snake_case safe Python/Dart/Rust identifier
//! - `{{jwt_secret}}`                -> fresh per-scaffold 64-hex random secret
//! - `{{db_password}}`               -> fresh per-scaffold 32-hex random password (shared across `.env` & compose)
//! - `{{year}}`                      -> current UTC year

use crate::tools::minikit::pkg::PkgRegistry;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LKG_VERSIONS_TOML: &str = include_str!("templates/lkg_versions.toml");
const VERSION_CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const LIVE_RESOLVE_BUDGET_SECS: u64 = 4;

#[derive(Debug, Default, Deserialize)]
struct LkgCatalog {
    #[serde(default)]
    npm: HashMap<String, String>,
    #[serde(default)]
    pypi: HashMap<String, String>,
    #[serde(default)]
    cargo: HashMap<String, String>,
    #[serde(default)]
    #[serde(rename = "pub")]
    pub_dev: HashMap<String, String>,
    #[serde(default)]
    go: HashMap<String, String>,
    #[serde(default)]
    infra: HashMap<String, String>,
}

static LKG_CATALOG: OnceLock<LkgCatalog> = OnceLock::new();

fn lkg_catalog() -> &'static LkgCatalog {
    LKG_CATALOG.get_or_init(|| toml::from_str::<LkgCatalog>(LKG_VERSIONS_TOML).unwrap_or_default())
}

/// Returns the single-source offline LKG version for `(registry_id, pkg_name)` if cataloged.
#[must_use]
pub fn lkg_version(registry_id: &str, pkg_name: &str) -> Option<&'static str> {
    let cat = lkg_catalog();
    let map = match registry_id {
        "npm" | "bun" | "node" | "pnpm" | "yarn" => &cat.npm,
        "pypi" | "python" | "uv" | "pip" => &cat.pypi,
        "cargo" | "rust" => &cat.cargo,
        "pub" | "flutter" | "dart" => &cat.pub_dev,
        "go" | "golang" => &cat.go,
        "infra" => &cat.infra,
        _ => return None,
    };
    map.get(pkg_name).map(String::as_str)
}

/// Returns an infrastructure version default (e.g. `go_version`, `python_version`, `setup_uv`).
#[must_use]
pub fn infra_default(key: &str, fallback: &'static str) -> &'static str {
    lkg_version("infra", key).unwrap_or(fallback)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedVersionEntry {
    version: String,
    fetched_epoch_secs: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct VersionDiskCache {
    #[serde(default)]
    entries: BTreeMap<String, CachedVersionEntry>,
}

fn cache_file_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| {
        h.join(".config")
            .join("minicode")
            .join("cache")
            .join("registry_versions.json")
    })
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_disk_cache() -> VersionDiskCache {
    let Some(path) = cache_file_path() else {
        return VersionDiskCache::default();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return VersionDiskCache::default();
    };
    serde_json::from_str::<VersionDiskCache>(&raw).unwrap_or_default()
}

fn save_disk_cache(cache: &VersionDiskCache) {
    let Some(path) = cache_file_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(encoded) = serde_json::to_string_pretty(cache) {
        let _ = fs::write(path, encoded);
    }
}

/// Per-scaffold rendering context: unique secrets, sanitized names, and resolved package versions.
#[derive(Debug, Clone)]
pub struct ScaffoldRenderContext {
    pub project_name: String,
    pub project_slug: String,
    pub project_ident: String,
    pub jwt_secret: String,
    pub db_password: String,
    pub year: String,
    pub registry_id: String,
    pub resolved_versions: HashMap<String, String>,
    pub live_count: usize,
    pub cached_count: usize,
    pub lkg_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct PackageTokenSpec {
    raw_token: String,
    pkg_name: String,
    compat_major: Option<u64>,
    bare: bool,
}

impl ScaffoldRenderContext {
    /// Sanitizes an arbitrary folder name into a valid npm/Cargo kebab-case slug.
    #[must_use]
    pub fn sanitize_slug(name: &str) -> String {
        let mut out = String::new();
        let mut last_dash = false;
        for c in name.trim().chars() {
            if c.is_ascii_alphanumeric() {
                out.push(c.to_ascii_lowercase());
                last_dash = false;
            } else if !last_dash && !out.is_empty() {
                out.push('-');
                last_dash = true;
            }
        }
        let trimmed = out.trim_matches('-');
        if trimmed.is_empty() || trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            if trimmed.is_empty() {
                "minikit-app".to_string()
            } else {
                format!("app-{trimmed}")
            }
        } else {
            trimmed.to_string()
        }
    }

    /// Sanitizes an arbitrary folder name into a valid Python/Dart/Rust snake_case identifier.
    #[must_use]
    pub fn sanitize_ident(name: &str) -> String {
        Self::sanitize_slug(name).replace('-', "_")
    }

    /// Parses all `{{pkg:...}}` and `{{pkg_raw:...}}` placeholders found across `contents`.
    fn collect_package_tokens<'a>(
        contents: impl IntoIterator<Item = &'a str>,
    ) -> BTreeSet<PackageTokenSpec> {
        let mut specs = BTreeSet::new();
        for text in contents {
            let mut rest = text;
            while let Some(open) = rest.find("{{pkg") {
                let after = &rest[open + 2..];
                let Some(close) = after.find("}}") else {
                    break;
                };
                let inner = &after[..close];
                let (bare, body_opt) = if let Some(b) = inner.strip_prefix("pkg_raw:") {
                    (true, Some(b))
                } else if let Some(b) = inner.strip_prefix("pkg:") {
                    (false, Some(b))
                } else {
                    (false, None)
                };
                if let Some(body) = body_opt {
                    let parts: Vec<&str> = body.split(':').collect();
                    let pkg_name = parts.first().copied().unwrap_or("").trim();
                    let compat_major = parts.get(1).and_then(|r| {
                        r.trim()
                            .trim_start_matches(['^', '~', '=', '>', '<'])
                            .split('.')
                            .next()
                            .and_then(|m| m.parse::<u64>().ok())
                    });
                    if !pkg_name.is_empty() {
                        specs.insert(PackageTokenSpec {
                            raw_token: format!("{{{{{inner}}}}}"),
                            pkg_name: pkg_name.to_string(),
                            compat_major,
                            bare,
                        });
                    }
                }
                rest = &after[close + 2..];
            }
        }
        specs
    }

    /// Formats a bare version string for the target ecosystem's manifest syntax.
    fn format_version_for_registry(registry_id: &str, version: &str, bare: bool) -> String {
        let clean = version
            .trim()
            .trim_start_matches(['^', '~', '=', '>', '<', 'v']);
        if bare {
            return clean.to_string();
        }
        match registry_id {
            "npm" | "pub" => format!("^{clean}"),
            "pypi" => format!(">={clean}"),
            "cargo" => clean.to_string(),
            "go" => format!("v{clean}"),
            _ => format!("^{clean}"),
        }
    }

    /// Builds a `ScaffoldRenderContext`, resolving all `{{pkg:...}}` placeholders via
    /// 24h local cache -> concurrent live registry (when `allow_network` is true) -> LKG fallback.
    pub async fn build<'a>(
        project_name: &str,
        runtime: &str,
        contents: impl IntoIterator<Item = &'a str>,
        allow_network: bool,
    ) -> Self {
        let registry_id = super::find_runtime_descriptor(runtime)
            .map(|d| d.registry_id)
            .unwrap_or("npm")
            .to_string();

        let specs = Self::collect_package_tokens(contents);
        let mut resolved_versions = HashMap::new();
        let mut live_count = 0usize;
        let mut cached_count = 0usize;
        let mut lkg_count = 0usize;

        if !specs.is_empty() {
            let now = now_epoch_secs();
            let mut disk_cache = load_disk_cache();
            let mut to_fetch: Vec<PackageTokenSpec> = Vec::new();

            for spec in &specs {
                let cache_key = format!(
                    "{}:{}:{}",
                    registry_id,
                    spec.pkg_name,
                    spec.compat_major
                        .map(|m| m.to_string())
                        .unwrap_or_else(|| "latest".to_string())
                );
                if let Some(hit) = disk_cache.entries.get(&cache_key) {
                    if now.saturating_sub(hit.fetched_epoch_secs) < VERSION_CACHE_TTL_SECS {
                        resolved_versions.insert(
                            spec.raw_token.clone(),
                            Self::format_version_for_registry(
                                &registry_id,
                                &hit.version,
                                spec.bare,
                            ),
                        );
                        cached_count += 1;
                        continue;
                    }
                }
                to_fetch.push(spec.clone());
            }

            // Concurrent Tier-2 live registry resolution with strict wall-clock budget
            let mut cache_dirty = false;
            if allow_network && !to_fetch.is_empty() {
                let registry = PkgRegistry::with_timeout(Duration::from_secs(3));
                let futs = to_fetch.iter().map(|spec| {
                    let reg_ref = &registry;
                    let reg_id = registry_id.as_str();
                    async move {
                        let fetched = reg_ref
                            .fetch_latest_version_matching(
                                &spec.pkg_name,
                                reg_id,
                                spec.compat_major,
                            )
                            .await;
                        (spec.clone(), fetched)
                    }
                });

                let results = tokio::time::timeout(
                    Duration::from_secs(LIVE_RESOLVE_BUDGET_SECS),
                    futures::future::join_all(futs),
                )
                .await
                .unwrap_or_default();

                for (spec, outcome) in results {
                    if let Ok(ver) = outcome {
                        let cache_key = format!(
                            "{}:{}:{}",
                            registry_id,
                            spec.pkg_name,
                            spec.compat_major
                                .map(|m| m.to_string())
                                .unwrap_or_else(|| "latest".to_string())
                        );
                        disk_cache.entries.insert(
                            cache_key,
                            CachedVersionEntry {
                                version: ver.clone(),
                                fetched_epoch_secs: now,
                            },
                        );
                        cache_dirty = true;
                        resolved_versions.insert(
                            spec.raw_token,
                            Self::format_version_for_registry(&registry_id, &ver, spec.bare),
                        );
                        live_count += 1;
                    }
                }
            }

            if cache_dirty {
                save_disk_cache(&disk_cache);
            }

            // Tier-3 single-source offline LKG fallback for any unresolved token
            for spec in &specs {
                if !resolved_versions.contains_key(&spec.raw_token) {
                    let lkg_raw = lkg_version(&registry_id, &spec.pkg_name)
                        .or_else(|| lkg_version("npm", &spec.pkg_name))
                        .unwrap_or("1.0.0");
                    let synthesized: String;
                    let fallback = match spec.compat_major {
                        Some(major)
                            if !lkg_raw
                                .trim_start_matches(['^', '~', 'v'])
                                .starts_with(&format!("{major}.")) =>
                        {
                            synthesized = format!("{major}.0.0");
                            synthesized.as_str()
                        }
                        _ => lkg_raw,
                    };
                    resolved_versions.insert(
                        spec.raw_token.clone(),
                        Self::format_version_for_registry(&registry_id, fallback, spec.bare),
                    );
                    lkg_count += 1;
                }
            }
        }

        let jwt_secret = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let db_password = uuid::Uuid::new_v4().simple().to_string();
        let year = chrono::Utc::now().format("%Y").to_string();

        Self {
            project_name: project_name.to_string(),
            project_slug: Self::sanitize_slug(project_name),
            project_ident: Self::sanitize_ident(project_name),
            jwt_secret,
            db_password,
            year,
            registry_id,
            resolved_versions,
            live_count,
            cached_count,
            lkg_count,
        }
    }

    /// Renders `{{project_slug}}` and `{{project_ident}}` tokens inside relative template file paths
    /// (e.g. `src/{{project_ident}}/cli.py`).
    #[must_use]
    pub fn render_rel_path(rel_path: &str, project_name: &str) -> String {
        if !rel_path.contains("{{") {
            return rel_path.to_string();
        }
        rel_path
            .replace("{{project_slug}}", &Self::sanitize_slug(project_name))
            .replace("{{project_ident}}", &Self::sanitize_ident(project_name))
    }

    /// Renders all dynamic template placeholders in `input` without mutating unrelated `{{...}}` syntax.
    #[must_use]
    pub fn render(&self, input: &str) -> String {
        if !input.contains("{{") {
            return input.to_string();
        }
        let mut out = input
            .replace("{{project_name}}", &self.project_name)
            .replace("{{project_slug}}", &self.project_slug)
            .replace("{{project_ident}}", &self.project_ident)
            .replace("{{jwt_secret}}", &self.jwt_secret)
            .replace("{{db_password}}", &self.db_password)
            .replace("{{year}}", &self.year);
        for (token, resolved) in &self.resolved_versions {
            if out.contains(token) {
                out = out.replace(token, resolved);
            }
        }
        out
    }

    /// Concise provenance summary for scaffold tool output.
    #[must_use]
    pub fn resolution_summary(&self) -> Option<String> {
        let total = self.live_count + self.cached_count + self.lkg_count;
        if total == 0 {
            return None;
        }
        Some(format!(
            "{} deps resolved ({} live registry, {} 24h cache, {} offline LKG)",
            total, self.live_count, self.cached_count, self.lkg_count
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_offline_lkg_resolution_and_unique_secrets_per_scaffold() {
        let tmpl_pkg = r#"{"name":"{{project_slug}}","dependencies":{"react":"{{pkg:react:^19}}","eslint":"{{pkg:eslint:^9}}"},"version":"{{pkg_raw:vite}}"}"#;
        let tmpl_env = "JWT_SECRET={{jwt_secret}}\nDB_PASS={{db_password}}\n";
        let tmpl_compose = "POSTGRES_PASSWORD={{db_password}}\n";

        let ctx1 = ScaffoldRenderContext::build(
            "My Cool App!",
            "bun",
            [tmpl_pkg, tmpl_env, tmpl_compose],
            false,
        )
        .await;
        let ctx2 = ScaffoldRenderContext::build(
            "My Cool App!",
            "bun",
            [tmpl_pkg, tmpl_env, tmpl_compose],
            false,
        )
        .await;

        let rendered_pkg = ctx1.render(tmpl_pkg);
        let parsed: serde_json::Value = serde_json::from_str(&rendered_pkg).expect("valid json");
        assert_eq!(parsed["name"], "my-cool-app");
        assert!(parsed["dependencies"]["react"]
            .as_str()
            .unwrap()
            .starts_with("^19."));
        assert!(parsed["dependencies"]["eslint"]
            .as_str()
            .unwrap()
            .starts_with("^9."));
        assert!(!parsed["version"].as_str().unwrap().starts_with('^'));

        // Same scaffold shares matching DB password between .env and docker-compose.yml
        let env1 = ctx1.render(tmpl_env);
        let compose1 = ctx1.render(tmpl_compose);
        assert!(env1.contains(&ctx1.db_password));
        assert!(compose1.contains(&ctx1.db_password));

        // Different scaffold runs generate unique secrets
        assert_ne!(ctx1.jwt_secret, ctx2.jwt_secret);
        assert_ne!(ctx1.db_password, ctx2.db_password);
    }

    #[test]
    fn test_lkg_catalog_loads_all_ecosystems() {
        assert!(lkg_version("npm", "react").is_some());
        assert!(lkg_version("pypi", "fastapi").is_some());
        assert!(lkg_version("cargo", "clap").is_some());
        assert!(lkg_version("pub", "flutter_riverpod").is_some());
        assert!(lkg_version("go", "github.com/gin-gonic/gin").is_some());
        assert_eq!(infra_default("go_version", "1.24"), "1.24");
    }
}
