//! Dependency Vulnerability Analyzer (`SC4` via OSV.dev with 24h Local Cache & Offline Fallback).
//!
//! Deterministically extracts pinned `(ecosystem, name, version)` packages from skill dependency
//! manifests (`package.json`, `requirements.txt`, `Cargo.toml`) without regexes, queries
//! `https://api.osv.dev/v1/querybatch` when network is available, caches results locally for 24h,
//! and gracefully degrades offline without blocking scans.

use super::{FindingCategory, FindingSeverity, SkillFinding};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const OSV_QUERYBATCH_URL: &str = "https://api.osv.dev/v1/querybatch";
const OSV_CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const OSV_HTTP_TIMEOUT_SECS: u64 = 5;
const MAX_PACKAGES_PER_SCAN: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PinnedDependency {
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedOsvEntry {
    checked_at_unix: u64,
    vuln_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct OsvCacheStore {
    entries: HashMap<String, CachedOsvEntry>,
}

#[derive(Debug, Deserialize)]
struct OsvBatchResponse {
    #[serde(default)]
    results: Vec<OsvBatchResult>,
}

#[derive(Debug, Deserialize)]
struct OsvBatchResult {
    #[serde(default)]
    vulns: Vec<OsvVulnRef>,
}

#[derive(Debug, Deserialize)]
struct OsvVulnRef {
    id: String,
}

/// Extracts pinned dependencies from a manifest file (`package.json`, `requirements.txt`, `Cargo.toml`).
#[must_use]
pub fn extract_pinned_dependencies(rel_path: &str, content: &str) -> Vec<PinnedDependency> {
    let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    match file_name {
        "package.json" => parse_package_json_deps(rel_path, content),
        "requirements.txt" => parse_requirements_txt_deps(rel_path, content),
        "Cargo.toml" => parse_cargo_toml_deps(rel_path, content),
        _ => Vec::new(),
    }
}

fn parse_package_json_deps(rel_path: &str, content: &str) -> Vec<PinnedDependency> {
    let mut deps = Vec::new();
    let Ok(root) = serde_json::from_str::<serde_json::Value>(content) else {
        return deps;
    };
    for section in ["dependencies", "devDependencies", "optionalDependencies"] {
        if let Some(obj) = root.get(section).and_then(|v| v.as_object()) {
            for (pkg, raw_ver) in obj {
                if let Some(ver) = raw_ver.as_str().and_then(normalize_semver_version) {
                    deps.push(PinnedDependency {
                        ecosystem: "npm",
                        name: pkg.clone(),
                        version: ver,
                        file: rel_path.to_string(),
                        line: 1,
                    });
                }
            }
        }
    }
    deps
}

fn parse_requirements_txt_deps(rel_path: &str, content: &str) -> Vec<PinnedDependency> {
    let mut deps = Vec::new();
    for (idx, raw_line) in content.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('-') {
            continue;
        }
        // Only query exact pinned versions (`pkg==1.2.3`) to avoid speculative false positives
        if let Some((pkg_part, ver_part)) = line.split_once("==") {
            let pkg = pkg_part.split(['[', ';', ' ']).next().unwrap_or("").trim();
            let ver = ver_part.split([';', ' ', ',']).next().unwrap_or("").trim();
            if !pkg.is_empty() && is_concrete_version(ver) {
                deps.push(PinnedDependency {
                    ecosystem: "PyPI",
                    name: pkg.to_string(),
                    version: ver.to_string(),
                    file: rel_path.to_string(),
                    line: idx + 1,
                });
            }
        }
    }
    deps
}

fn parse_cargo_toml_deps(rel_path: &str, content: &str) -> Vec<PinnedDependency> {
    let mut deps = Vec::new();
    let Ok(parsed) = toml::from_str::<toml::Value>(content) else {
        return deps;
    };
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(tbl) = parsed.get(section).and_then(|v| v.as_table()) {
            for (pkg, spec) in tbl {
                let raw_ver = match spec {
                    toml::Value::String(s) => Some(s.as_str()),
                    toml::Value::Table(t) => t.get("version").and_then(|v| v.as_str()),
                    _ => None,
                };
                if let Some(ver) = raw_ver.and_then(normalize_semver_version) {
                    deps.push(PinnedDependency {
                        ecosystem: "crates.io",
                        name: pkg.clone(),
                        version: ver,
                        file: rel_path.to_string(),
                        line: 1,
                    });
                }
            }
        }
    }
    deps
}

fn normalize_semver_version(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_start_matches(['^', '~', '=', 'v', 'V', ' ']);
    if trimmed.is_empty()
        || trimmed.contains('*')
        || trimmed.contains('x')
        || trimmed.contains('X')
        || trimmed.contains("||")
        || trimmed.contains(' ')
    {
        return None;
    }
    let clean = trimmed.split(['+', ',']).next().unwrap_or("").trim();
    is_concrete_version(clean).then(|| clean.to_string())
}

fn is_concrete_version(s: &str) -> bool {
    !s.is_empty()
        && s.contains('.')
        && s.bytes().next().is_some_and(|b| b.is_ascii_digit())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn cache_path_for(workspace_root: &Path) -> PathBuf {
    workspace_root
        .join(".minicode")
        .join("vault")
        .join("osv_cache.json")
}

fn load_osv_cache(path: &Path) -> OsvCacheStore {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_osv_cache(path: &Path, cache: &OsvCacheStore) {
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    if let Ok(json) = serde_json::to_string_pretty(cache) {
        let _ = std::fs::write(path, json);
    }
}

/// Checks pinned dependencies against OSV.dev (with 24h local cache and graceful offline fallback),
/// returning `SC4` findings for packages with known vulnerability advisories.
pub async fn check_dependencies_osv(
    deps: &[PinnedDependency],
    workspace_root: &Path,
) -> Vec<SkillFinding> {
    if deps.is_empty() {
        return Vec::new();
    }

    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let cache_path = cache_path_for(workspace_root);
    let mut cache = load_osv_cache(&cache_path);
    let capped: Vec<&PinnedDependency> = deps.iter().take(MAX_PACKAGES_PER_SCAN).collect();

    let mut uncached: Vec<&PinnedDependency> = Vec::new();
    let mut resolved_vulns: HashMap<String, Vec<String>> = HashMap::new();

    for dep in &capped {
        let key = format!("{}:{}@{}", dep.ecosystem, dep.name, dep.version);
        if let Some(entry) = cache.entries.get(&key) {
            if now_unix.saturating_sub(entry.checked_at_unix) <= OSV_CACHE_TTL_SECS {
                resolved_vulns.insert(key, entry.vuln_ids.clone());
                continue;
            }
        }
        uncached.push(dep);
    }

    if !uncached.is_empty() {
        let queries: Vec<serde_json::Value> = uncached
            .iter()
            .map(|d| {
                serde_json::json!({
                    "version": d.version,
                    "package": {
                        "name": d.name,
                        "ecosystem": d.ecosystem
                    }
                })
            })
            .collect();

        if let Ok(client) = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(OSV_HTTP_TIMEOUT_SECS))
            .build()
        {
            if let Ok(resp) = client
                .post(OSV_QUERYBATCH_URL)
                .json(&serde_json::json!({ "queries": queries }))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(batch) = resp.json::<OsvBatchResponse>().await {
                        let mut cache_dirty = false;
                        for (dep, result) in uncached.iter().zip(batch.results) {
                            let key = format!("{}:{}@{}", dep.ecosystem, dep.name, dep.version);
                            let ids: Vec<String> =
                                result.vulns.into_iter().map(|v| v.id).take(6).collect();
                            cache.entries.insert(
                                key.clone(),
                                CachedOsvEntry {
                                    checked_at_unix: now_unix,
                                    vuln_ids: ids.clone(),
                                },
                            );
                            resolved_vulns.insert(key, ids);
                            cache_dirty = true;
                        }
                        if cache_dirty {
                            save_osv_cache(&cache_path, &cache);
                        }
                    }
                }
            }
        }
    }

    let mut findings = Vec::new();
    for dep in capped {
        let key = format!("{}:{}@{}", dep.ecosystem, dep.name, dep.version);
        if let Some(vuln_ids) = resolved_vulns.get(&key) {
            if !vuln_ids.is_empty() {
                findings.push(SkillFinding::new(
                    "SC4",
                    FindingCategory::SupplyChain,
                    FindingSeverity::High,
                    0.95,
                    &dep.file,
                    dep.line,
                    "Known Vulnerable Dependency (OSV.dev Advisory)",
                    &format!(
                        "Dependency `{}@{}` ({}) matches {} known OSV vulnerability advisory(ies).",
                        dep.name,
                        dep.version,
                        dep.ecosystem,
                        vuln_ids.len()
                    ),
                    format!("{}@{}: [{}]", dep.name, dep.version, vuln_ids.join(", ")),
                    "Upgrade the dependency to a patched version or remove it from the skill bundle.",
                ));
            }
        }
    }
    findings
}
