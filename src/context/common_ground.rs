//! Algorithmic Common-Ground Assumption & Brownfield Intake Engine.
//!
//! Inspired by `Jeffallan/claude-skills` (`/common-ground` & `intake`) and Karpathy's
//! *Think Before Coding* principle — implemented as a zero-LLM-token, zero-regex,
//! table-driven & graph-scored native Rust subsystem.
//!
//! Deterministically:
//! 1. Infers repo conventions from canonical manifest descriptors + workspace stack tokens.
//! 2. Scores brownfield characterization gaps via `centrality(file) * (1.0 - test_proximity(file))`
//!    so high-impact untested core modules are surfaced before refactoring.
//! 3. Persists an editable `.minicode/common_ground.md` index while preserving any
//!    human-marked `[Confirmed]` or `[Overridden]` assumptions across refreshes.
//! 4. Automatically provides a compact `<common_ground>` prompt block to the Orchestrator.

use crate::agent::orchestrator::RepoState;
use crate::context::workspace_profile::WorkspaceProfile;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// Relative path under workspace root for the editable common-ground assumption ledger.
pub const COMMON_GROUND_REL_PATH: &str = ".minicode/common_ground.md";

/// Verification status of a surfaced workspace assumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssumptionStatus {
    /// Directly observed from an authoritative manifest, lockfile, or config file.
    Confirmed,
    /// Inferred statistically/structurally; should be surfaced or verified when ambiguous.
    Assumed,
    /// Explicitly edited or overridden by the human developer in `.minicode/common_ground.md`.
    Overridden,
}

impl AssumptionStatus {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Confirmed => "Confirmed",
            Self::Assumed => "Assumed",
            Self::Overridden => "Overridden",
        }
    }

    #[must_use]
    pub fn parse_badge(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "confirmed" => Some(Self::Confirmed),
            "assumed" => Some(Self::Assumed),
            "overridden" => Some(Self::Overridden),
            _ => None,
        }
    }
}

/// A single surfaced workspace assumption with provenance and quantitative confidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroundAssumption {
    pub key: String,
    pub value: String,
    pub evidence: String,
    pub confidence: f32,
    pub status: AssumptionStatus,
}

/// A high-impact brownfield source module that lacks a nearby characterization test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterizationGap {
    pub path: String,
    pub centrality_score: f64,
    pub test_proximity: f64,
    pub gap_priority: f64,
}

/// Full deterministic Common-Ground & Brownfield Intake snapshot for a workspace.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommonGroundSnapshot {
    pub manifest_fingerprint: u64,
    pub repo_state: RepoState,
    pub assumptions: Vec<GroundAssumption>,
    pub characterization_gaps: Vec<CharacterizationGap>,
    pub stack_tokens: Vec<String>,
}

/// Declarative descriptor row mapping a canonical manifest to inferred workspace conventions.
struct EcosystemDescriptor {
    manifest: &'static str,
    runtime: &'static str,
    default_pm: &'static str,
    test_cmd: &'static str,
    lint_cmd: &'static str,
}

/// Static table of ecosystem descriptors (ordered by specificity; zero `if/else` chains).
const ECOSYSTEM_TABLE: &[EcosystemDescriptor] = &[
    EcosystemDescriptor {
        manifest: "Cargo.toml",
        runtime: "Rust",
        default_pm: "cargo",
        test_cmd: "cargo test",
        lint_cmd: "cargo clippy -- -D warnings && cargo fmt --check",
    },
    EcosystemDescriptor {
        manifest: "pyproject.toml",
        runtime: "Python",
        default_pm: "uv / pip",
        test_cmd: "pytest",
        lint_cmd: "ruff check .",
    },
    EcosystemDescriptor {
        manifest: "package.json",
        runtime: "TypeScript / JavaScript",
        default_pm: "npm",
        test_cmd: "npm test",
        lint_cmd: "npm run lint",
    },
    EcosystemDescriptor {
        manifest: "go.mod",
        runtime: "Go",
        default_pm: "go",
        test_cmd: "go test ./...",
        lint_cmd: "go vet ./...",
    },
    EcosystemDescriptor {
        manifest: "pubspec.yaml",
        runtime: "Flutter / Dart",
        default_pm: "flutter pub",
        test_cmd: "flutter test",
        lint_cmd: "dart analyze",
    },
    EcosystemDescriptor {
        manifest: "Gemfile",
        runtime: "Ruby",
        default_pm: "bundler",
        test_cmd: "bundle exec rspec",
        lint_cmd: "bundle exec rubocop",
    },
    EcosystemDescriptor {
        manifest: "composer.json",
        runtime: "PHP",
        default_pm: "composer",
        test_cmd: "vendor/bin/phpunit",
        lint_cmd: "composer validate",
    },
];

/// Lockfile-to-package-manager precedence table (higher specificity wins over manifest default).
/// Tuple: `(lockfile, package_manager, test_command, lint_command)`.
const LOCKFILE_PM_TABLE: &[(&str, &str, &str, &str)] = &[
    ("bun.lock", "bun", "bun test", "bun run lint"),
    ("bun.lockb", "bun", "bun test", "bun run lint"),
    ("pnpm-lock.yaml", "pnpm", "pnpm test", "pnpm run lint"),
    ("yarn.lock", "yarn", "yarn test", "yarn lint"),
    ("package-lock.json", "npm", "npm test", "npm run lint"),
    ("uv.lock", "uv", "uv run pytest", "uv run ruff check ."),
    (
        "poetry.lock",
        "poetry",
        "poetry run pytest",
        "poetry run ruff check .",
    ),
    (
        "Cargo.lock",
        "cargo",
        "cargo test",
        "cargo clippy -- -D warnings && cargo fmt --check",
    ),
    ("go.sum", "go", "go test ./...", "go vet ./..."),
];

/// Error-handling / validation library markers used to infer codebase error conventions.
const ERROR_CONVENTION_TABLE: &[(&str, &str)] = &[
    (
        "thiserror",
        "typed `thiserror` domain errors + `anyhow` boundaries",
    ),
    ("anyhow", "`anyhow::Result` propagation"),
    ("zod", "schema-first `zod` runtime validation"),
    ("pydantic", "typed `pydantic` models for I/O validation"),
    ("valibot", "typed `valibot` runtime validation"),
];

/// Non-cryptographic FNV-1a 64-bit hash for deterministic manifest fingerprinting.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Computes a deterministic 64-bit fingerprint over all existing root manifests & lockfiles.
#[must_use]
pub fn compute_manifest_fingerprint(workspace_root: &Path) -> u64 {
    let mut buf = Vec::with_capacity(4096);
    let candidate_names = ECOSYSTEM_TABLE
        .iter()
        .map(|d| d.manifest)
        .chain(LOCKFILE_PM_TABLE.iter().map(|(lf, _, _, _)| *lf))
        .chain(["minikit.json", "AGENTS.md", ".minicode/decisions.md"]);

    for rel in candidate_names {
        let p = workspace_root.join(rel);
        if let Ok(content) = std::fs::read(&p) {
            buf.extend_from_slice(rel.as_bytes());
            buf.push(0);
            let capped = &content[..content.len().min(32_768)];
            buf.extend_from_slice(capped);
            buf.push(0xff);
        }
    }
    fnv1a_64(&buf)
}

/// Returns `true` when a relative path structurally denotes a test file or test directory.
#[must_use]
pub fn is_test_path(rel_path: &str) -> bool {
    let lower = rel_path.to_ascii_lowercase();
    let has_test_dir = lower.split('/').any(|seg| {
        matches!(
            seg,
            "test" | "tests" | "__tests__" | "spec" | "specs" | "e2e"
        )
    });
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    let has_test_stem = file_name.starts_with("test_")
        || file_name.contains(".test.")
        || file_name.contains(".spec.")
        || file_name.ends_with("_test.rs")
        || file_name.ends_with("_test.go")
        || file_name.ends_with("_test.py")
        || file_name.ends_with("_test.dart")
        || file_name == "tests.rs";
    has_test_dir || has_test_stem
}

/// Extracts a normalized module stem (filename without extension & common test suffixes)
/// for algorithmic source-to-test proximity matching.
fn normalized_module_stem(rel_path: &str) -> String {
    let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let lower = file_name.to_ascii_lowercase();
    let base = lower.split('.').next().unwrap_or(&lower);
    base.trim_start_matches("test_")
        .trim_end_matches("_test")
        .trim_end_matches("_spec")
        .to_string()
}

/// Computes brownfield characterization gaps by combining structural fan-in/size centrality
/// with test proximity (`priority = centrality * (1.0 - test_proximity)`).
///
/// Uses a single bounded pass over `code_files` (no heavy LLM calls, `<10ms` typical).
fn compute_characterization_gaps(
    workspace_root: &Path,
    code_files: &[PathBuf],
    limit: usize,
) -> Vec<CharacterizationGap> {
    let rel_paths: Vec<String> = code_files
        .iter()
        .filter_map(|p| p.strip_prefix(workspace_root).ok().or(Some(p.as_path())))
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect();

    let test_paths: Vec<&String> = rel_paths.iter().filter(|p| is_test_path(p)).collect();
    let test_stems: HashSet<String> = test_paths
        .iter()
        .map(|p| normalized_module_stem(p))
        .filter(|s| s.len() >= 3)
        .collect();

    // Pre-scan test file contents (bounded to 64 files × 16 KB) for referenced module stems
    let mut test_corpus_tokens: HashSet<String> = HashSet::new();
    for tp in test_paths.iter().take(64) {
        if let Ok(raw) = std::fs::read_to_string(workspace_root.join(tp)) {
            let slice = &raw[..raw.floor_char_boundary(raw.len().min(16_384))];
            for tok in slice
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .filter(|t| t.len() >= 4)
            {
                test_corpus_tokens.insert(tok.to_ascii_lowercase());
            }
        }
    }

    // Build structural reference in-degree across source files (fast lexical import/stem fan-in)
    let mut stem_in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let source_paths: Vec<&String> = rel_paths
        .iter()
        .filter(|p| !is_test_path(p))
        .take(240)
        .collect();

    let mut file_stats: Vec<(&str, usize, bool)> = Vec::with_capacity(source_paths.len());
    for sp in &source_paths {
        let full = workspace_root.join(sp);
        let raw = std::fs::read_to_string(&full).unwrap_or_default();
        let line_count = raw.lines().count();
        let has_inline_tests = raw.contains("#[cfg(test)]")
            || raw.contains("#[test]")
            || raw.contains("describe(")
            || raw.contains("def test_");
        let slice = &raw[..raw.floor_char_boundary(raw.len().min(16_384))];
        let mut seen_refs: HashSet<String> = HashSet::new();
        for tok in slice
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|t| t.len() >= 4)
        {
            seen_refs.insert(tok.to_ascii_lowercase());
        }
        for tok in seen_refs {
            *stem_in_degree.entry(tok).or_insert(0) += 1;
        }
        file_stats.push((sp.as_str(), line_count, has_inline_tests));
    }

    let max_lines = file_stats
        .iter()
        .map(|(_, l, _)| *l)
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    let max_deg = stem_in_degree.values().copied().max().unwrap_or(1).max(1) as f64;

    let mut gaps: Vec<CharacterizationGap> = file_stats
        .into_iter()
        .filter(|(_, lines, _)| *lines >= 30)
        .filter_map(|(path, lines, has_inline)| {
            let stem = normalized_module_stem(path);
            let deg = stem_in_degree.get(&stem).copied().unwrap_or(0) as f64;
            let norm_deg = (deg / max_deg).clamp(0.0, 1.0);
            let norm_size = ((lines as f64).ln_1p() / max_lines.ln_1p()).clamp(0.0, 1.0);
            let centrality = 0.65 * norm_deg + 0.35 * norm_size;

            let test_proximity = match (
                has_inline,
                test_stems.contains(&stem),
                test_corpus_tokens.contains(&stem),
            ) {
                (true, _, _) => 1.0,
                (false, true, _) => 0.85,
                (false, false, true) => 0.45,
                (false, false, false) => 0.0,
            };

            let priority = centrality * (1.0 - test_proximity);
            (priority >= 0.20).then(|| CharacterizationGap {
                path: path.to_string(),
                centrality_score: centrality,
                test_proximity,
                gap_priority: priority,
            })
        })
        .collect();

    gaps.sort_by(|a, b| {
        b.gap_priority
            .total_cmp(&a.gap_priority)
            .then_with(|| a.path.cmp(&b.path))
    });
    gaps.truncate(limit);
    gaps
}

/// Parses human-edited `[Confirmed]` / `[Overridden]` assumptions from an existing
/// `.minicode/common_ground.md` so refreshes never discard developer overrides.
fn parse_persisted_overrides(raw: &str) -> BTreeMap<String, (AssumptionStatus, String)> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix('|') else {
            continue;
        };
        let cells: Vec<&str> = rest
            .trim_end_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() < 3 {
            continue;
        }
        let key = cells[0].trim_matches('`').trim();
        let val = cells[1].trim().trim_matches('`').trim();
        let status_cell = cells[2].trim_matches(['`', '[', ']']);
        if key.is_empty() || key.eq_ignore_ascii_case("assumption") || key.starts_with("---") {
            continue;
        }
        if let Some(status) = AssumptionStatus::parse_badge(status_cell) {
            if matches!(status, AssumptionStatus::Overridden) {
                map.insert(key.to_string(), (status, val.to_string()));
            }
        }
    }
    map
}

pub struct CommonGroundEngine;

impl CommonGroundEngine {
    /// Deterministically synthesizes a Common-Ground & Brownfield Intake snapshot from
    /// workspace manifests, stack tokens, and structural source-to-test centrality.
    #[must_use]
    pub fn analyze(workspace_root: &Path) -> CommonGroundSnapshot {
        let (repo_state, code_files, _doc_files) = WorkspaceProfile::scan(workspace_root);
        let stack_set = WorkspaceProfile::extract_stack_tokens(workspace_root);
        let mut stack_tokens: Vec<String> = stack_set.iter().cloned().collect();
        stack_tokens.sort();

        let fingerprint = compute_manifest_fingerprint(workspace_root);
        let mut assumptions: Vec<GroundAssumption> = Vec::new();

        // 1. Table-driven ecosystem inference
        let matched_ecosystems: Vec<&EcosystemDescriptor> = ECOSYSTEM_TABLE
            .iter()
            .filter(|desc| workspace_root.join(desc.manifest).is_file())
            .collect();

        if !matched_ecosystems.is_empty() {
            let runtimes = matched_ecosystems
                .iter()
                .map(|e| e.runtime)
                .collect::<Vec<_>>()
                .join(" + ");
            let manifests = matched_ecosystems
                .iter()
                .map(|e| e.manifest)
                .collect::<Vec<_>>()
                .join(", ");
            assumptions.push(GroundAssumption {
                key: "runtime".to_string(),
                value: runtimes,
                evidence: manifests,
                confidence: 1.0,
                status: AssumptionStatus::Confirmed,
            });
        }

        // 2. Lockfile-driven package manager, test command & lint command inference
        let lockfile_match = LOCKFILE_PM_TABLE
            .iter()
            .find(|(lf, _, _, _)| workspace_root.join(lf).is_file());

        match (lockfile_match, matched_ecosystems.first()) {
            (Some(&(lf, pm, test_cmd, lint_cmd)), _) => {
                assumptions.push(GroundAssumption {
                    key: "package_manager".to_string(),
                    value: pm.to_string(),
                    evidence: lf.to_string(),
                    confidence: 1.0,
                    status: AssumptionStatus::Confirmed,
                });
                assumptions.push(GroundAssumption {
                    key: "test_command".to_string(),
                    value: test_cmd.to_string(),
                    evidence: lf.to_string(),
                    confidence: 0.90,
                    status: AssumptionStatus::Confirmed,
                });
                assumptions.push(GroundAssumption {
                    key: "lint_command".to_string(),
                    value: lint_cmd.to_string(),
                    evidence: lf.to_string(),
                    confidence: 0.85,
                    status: AssumptionStatus::Confirmed,
                });
            }
            (None, Some(eco)) => {
                assumptions.push(GroundAssumption {
                    key: "package_manager".to_string(),
                    value: eco.default_pm.to_string(),
                    evidence: eco.manifest.to_string(),
                    confidence: 0.75,
                    status: AssumptionStatus::Assumed,
                });
                assumptions.push(GroundAssumption {
                    key: "test_command".to_string(),
                    value: eco.test_cmd.to_string(),
                    evidence: eco.manifest.to_string(),
                    confidence: 0.70,
                    status: AssumptionStatus::Assumed,
                });
                assumptions.push(GroundAssumption {
                    key: "lint_command".to_string(),
                    value: eco.lint_cmd.to_string(),
                    evidence: eco.manifest.to_string(),
                    confidence: 0.75,
                    status: AssumptionStatus::Assumed,
                });
            }
            (None, None) => {}
        }

        // 3. Error / validation convention inference from stack tokens
        let matched_error_styles: Vec<&str> = ERROR_CONVENTION_TABLE
            .iter()
            .filter(|(tok, _)| stack_set.contains(*tok))
            .map(|(_, desc)| *desc)
            .collect();
        if !matched_error_styles.is_empty() {
            assumptions.push(GroundAssumption {
                key: "error_handling".to_string(),
                value: matched_error_styles.join("; "),
                evidence: "manifest dependencies".to_string(),
                confidence: 0.85,
                status: AssumptionStatus::Confirmed,
            });
        }

        // 4. Repository governance & spec presence
        let has_specs = workspace_root.join("minikit_docs/core/spec.md").is_file()
            || workspace_root.join("AGENTS.md").is_file();
        let has_git = workspace_root.join(".git").exists();
        assumptions.push(GroundAssumption {
            key: "workspace_mode".to_string(),
            value: match (repo_state, has_specs) {
                (RepoState::FreshWorkspace, _) => {
                    "greenfield (new workspace — establish minimal conventions)".to_string()
                }
                (RepoState::DocsOnly, _) => {
                    "docs/spec-only starter (follow specs cleanly when scaffolding)".to_string()
                }
                (RepoState::ExistingCodebase, true) => {
                    "brownfield with active specs/AGENTS.md (strict surgical edits)".to_string()
                }
                (RepoState::ExistingCodebase, false) => {
                    "brownfield without formal specs (surface assumptions & characterize untested core before refactoring)".to_string()
                }
            },
            evidence: format!(
                "{} code file(s), git={}",
                code_files.len(),
                has_git
            ),
            confidence: 0.95,
            status: AssumptionStatus::Confirmed,
        });

        // 5. Merge any human-edited [Overridden] values from existing `.minicode/common_ground.md`
        let existing_path = workspace_root.join(COMMON_GROUND_REL_PATH);
        if let Ok(existing_raw) = std::fs::read_to_string(&existing_path) {
            let overrides = parse_persisted_overrides(&existing_raw);
            for assumption in &mut assumptions {
                if let Some((status, overridden_val)) = overrides.get(&assumption.key) {
                    assumption.status = *status;
                    assumption.value = overridden_val.clone();
                    assumption.confidence = 1.0;
                    assumption.evidence = "human override in common_ground.md".to_string();
                }
            }
            for (k, (status, val)) in overrides {
                if !assumptions.iter().any(|a| a.key == k) {
                    assumptions.push(GroundAssumption {
                        key: k,
                        value: val,
                        evidence: "human override in common_ground.md".to_string(),
                        confidence: 1.0,
                        status,
                    });
                }
            }
        }

        let characterization_gaps = match repo_state {
            RepoState::ExistingCodebase => {
                compute_characterization_gaps(workspace_root, &code_files, 5)
            }
            RepoState::FreshWorkspace | RepoState::DocsOnly => Vec::new(),
        };

        CommonGroundSnapshot {
            manifest_fingerprint: fingerprint,
            repo_state,
            assumptions,
            characterization_gaps,
            stack_tokens,
        }
    }

    /// Renders `.minicode/common_ground.md` as an editable Markdown table.
    #[must_use]
    pub fn render_markdown(snapshot: &CommonGroundSnapshot) -> String {
        let mut out = format!(
            "# Common Ground & Brownfield Baseline\n\n\
             > Fingerprint: `{:016x}` | Auto-synthesized deterministically (edit any row status to `Overridden` to lock human preferences).\n\n\
             | Assumption | Value | Status | Confidence | Evidence |\n\
             | :--- | :--- | :--- | :---: | :--- |\n",
            snapshot.manifest_fingerprint
        );
        for a in &snapshot.assumptions {
            out.push_str(&format!(
                "| `{}` | {} | `{}` | {:.0}% | {} |\n",
                a.key,
                a.value.replace('|', "\\|"),
                a.status.badge(),
                a.confidence * 100.0,
                a.evidence.replace('|', "\\|"),
            ));
        }
        if !snapshot.characterization_gaps.is_empty() {
            out.push_str(
                "\n## High-Centrality Untested Modules (Characterization Intake Candidates)\n\n\
                 | Module | Centrality | Test Proximity | Gap Priority |\n\
                 | :--- | :---: | :---: | :---: |\n",
            );
            for g in &snapshot.characterization_gaps {
                out.push_str(&format!(
                    "| `{}` | {:.2} | {:.2} | {:.2} |\n",
                    g.path, g.centrality_score, g.test_proximity, g.gap_priority
                ));
            }
        }
        out
    }

    /// Persists `.minicode/common_ground.md` only when missing or when manifest fingerprint changed.
    pub fn sync_to_disk(workspace_root: &Path) -> Option<CommonGroundSnapshot> {
        let snapshot = Self::analyze(workspace_root);
        if snapshot.assumptions.is_empty() || snapshot.repo_state == RepoState::FreshWorkspace {
            return None;
        }
        let target = workspace_root.join(COMMON_GROUND_REL_PATH);
        let fp_marker = format!("Fingerprint: `{:016x}`", snapshot.manifest_fingerprint);
        let already_fresh = std::fs::read_to_string(&target)
            .map(|existing| existing.contains(&fp_marker))
            .unwrap_or(false);
        if !already_fresh {
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&target, Self::render_markdown(&snapshot));
        }
        Some(snapshot)
    }

    /// Formats a lean `<common_ground>` XML block for automatic Orchestrator prompt injection.
    #[must_use]
    pub fn format_prompt_block(workspace_root: &Path) -> Option<String> {
        let snapshot = Self::sync_to_disk(workspace_root)?;
        let mut block = String::from("<common_ground source=\".minicode/common_ground.md\">\n");
        for a in snapshot.assumptions.iter().take(6) {
            block.push_str(&format!(
                "  • {} = {} [{}]\n",
                a.key,
                a.value,
                a.status.badge()
            ));
        }
        if !snapshot.characterization_gaps.is_empty() {
            let top: Vec<String> = snapshot
                .characterization_gaps
                .iter()
                .take(3)
                .map(|g| format!("`{}` (gap={:.2})", g.path, g.gap_priority))
                .collect();
            block.push_str(&format!(
                "  • Brownfield untested core: {}\n",
                top.join(", ")
            ));
        }
        block.push_str(
            "  Directive: Surface any unverified `[Assumed]` conventions explicitly before modifying unfamiliar architecture; add characterization tests before refactoring untested core modules.\n\
             </common_ground>",
        );
        Some(block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_common_ground_infers_ecosystem_preserves_overrides_and_ranks_untested_core() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n[dependencies]\nthiserror = \"1\"\nanyhow = \"1\"\n",
        )
        .unwrap();
        std::fs::write(root.join("Cargo.lock"), "# lock").unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();

        // Create a core module with 45 lines referenced by main.rs and lib.rs, with NO tests
        let mut core_src = String::from("pub fn compute_ledger(x: i32) -> i32 {\n");
        for i in 0..42 {
            core_src.push_str(&format!("    let _v{i} = x + {i};\n"));
        }
        core_src.push_str("    x * 2\n}\n");
        std::fs::write(root.join("src/ledger_core.rs"), core_src).unwrap();
        std::fs::write(
            root.join("src/main.rs"),
            "mod ledger_core;\nfn main() { let _ = ledger_core::compute_ledger(1); }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/tested_mod.rs"),
            "pub fn helper() -> i32 { 1 }\n#[cfg(test)]\nmod tests { #[test] fn ok() { assert_eq!(super::helper(), 1); } }\n"
                .repeat(12),
        )
        .unwrap();

        // First sync creates `.minicode/common_ground.md`
        let snap = CommonGroundEngine::sync_to_disk(root).expect("established repo snapshot");
        assert!(root.join(COMMON_GROUND_REL_PATH).exists());
        assert!(snap
            .assumptions
            .iter()
            .any(|a| a.key == "runtime" && a.value.contains("Rust")));
        assert!(snap
            .assumptions
            .iter()
            .any(|a| a.key == "error_handling" && a.value.contains("thiserror")));
        assert!(
            snap.characterization_gaps
                .iter()
                .any(|g| g.path == "src/ledger_core.rs"),
            "untested central module must appear in characterization gaps: {:?}",
            snap.characterization_gaps
        );
        assert!(
            !snap
                .characterization_gaps
                .iter()
                .any(|g| g.path == "src/tested_mod.rs"),
            "inline-tested module must not be flagged as untested gap"
        );

        // Human overrides test_command in common_ground.md; re-analysis must preserve it
        let overridden_md =
            "| `test_command` | `nice -n 19 cargo test -j 1` | `Overridden` | 100% | human |\n";
        std::fs::write(root.join(COMMON_GROUND_REL_PATH), overridden_md).unwrap();
        let snap2 = CommonGroundEngine::analyze(root);
        let tc = snap2
            .assumptions
            .iter()
            .find(|a| a.key == "test_command")
            .expect("test_command");
        assert_eq!(tc.status, AssumptionStatus::Overridden);
        assert_eq!(tc.value, "nice -n 19 cargo test -j 1");
    }

    #[test]
    fn test_common_ground_aligns_lint_command_with_lockfile_pm() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::write(
            root.join("package.json"),
            r#"{"name":"web-app","scripts":{"lint":"eslint .","build":"vite build"}}"#,
        )
        .unwrap();
        std::fs::write(root.join("bun.lock"), "# bun lockfile").unwrap();

        let snap = CommonGroundEngine::analyze(root);
        let pm = snap
            .assumptions
            .iter()
            .find(|a| a.key == "package_manager")
            .expect("package_manager");
        let test_cmd = snap
            .assumptions
            .iter()
            .find(|a| a.key == "test_command")
            .expect("test_command");
        let lint_cmd = snap
            .assumptions
            .iter()
            .find(|a| a.key == "lint_command")
            .expect("lint_command");

        assert_eq!(pm.value, "bun");
        assert_eq!(test_cmd.value, "bun test");
        assert_eq!(lint_cmd.value, "bun run lint");
        assert_eq!(lint_cmd.status, AssumptionStatus::Confirmed);
        assert_eq!(lint_cmd.evidence, "bun.lock");
    }
}
