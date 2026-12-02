//! Native Rust Three-Stream Skill Seeker (`yusufkaraaslan/Skill_Seekers` parity).
//!
//! Zero LLM tokens, zero regexes, pure AST/graph/set algorithms:
//! - **Stream 1 (AST Code & Test Mining):** Extracts public API symbols via Tree-sitter
//!   (`RepoMapExtractor`), detects architectural patterns via structural descriptor tables,
//!   and mines real API usage examples from workspace test suites by intersecting AST-called
//!   identifiers with the public symbol set.
//! - **Stream 2 (Manifest & Common-Ground Signals):** Computes stack tokens, manifest
//!   fingerprints, and verified workspace conventions via [`CommonGroundEngine`].
//! - **Stream 3 (Docs-vs-Code Conflict Detection & Non-Destructive Archiving):** Audits doc
//!   citations against the live AST, emits a lean Tier-1 `SKILL.md` with a `## Reference Routing Table`
//!   plus Tier-2 `references/*.md` files, and archives removed-framework skills to
//!   `.minicode/skills/.archived/<UTC-timestamp>/` instead of deleting them.

pub mod conflicts;
pub mod export;

use crate::context::ast::repomap::RepoMapExtractor;
use crate::context::common_ground::{
    compute_manifest_fingerprint, is_test_path, CommonGroundEngine,
};
use crate::vault::evaluator::SkillEvaluatorEngine;
use crate::vault::models::{parse_skill_markdown, sanitize_skill_name, SkillScope, VaultSkill};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// Persisted seeker state used for framework diffing and automatic manifest-drift detection.
pub const SEEKER_MANIFEST_REL_PATH: &str = ".minicode/vault/seeker_manifest.json";

/// Structural AST pattern rule (matched purely on AST symbol names/kinds — zero regex).
struct PatternRule {
    name: &'static str,
    description: &'static str,
    name_suffixes: &'static [&'static str],
    required_kinds: &'static [&'static str],
}

const PATTERN_RULES: &[PatternRule] = &[
    PatternRule {
        name: "Builder",
        description: "Fluent construction separating configuration from execution",
        name_suffixes: &["Builder", "Options", "Config"],
        required_kinds: &["struct", "class", "interface"],
    },
    PatternRule {
        name: "Strategy / Trait Dispatch",
        description: "Polymorphic behavioral abstraction via traits/interfaces",
        name_suffixes: &[
            "Adaptor", "Adapter", "Strategy", "Provider", "Backend", "Driver",
        ],
        required_kinds: &["trait", "interface", "class", "struct"],
    },
    PatternRule {
        name: "Registry / Factory",
        description: "Centralized catalog & dynamic dispatch over typed implementations",
        name_suffixes: &["Registry", "Factory", "Catalog", "Dispatcher", "Router"],
        required_kinds: &["struct", "class", "enum", "fn", "function"],
    },
    PatternRule {
        name: "Middleware / Pipeline",
        description: "Composable request/tool interception stages",
        name_suffixes: &["Middleware", "Pipeline", "Interceptor", "Filter", "Guard"],
        required_kinds: &["struct", "trait", "class", "interface"],
    },
    PatternRule {
        name: "State Machine / Store",
        description: "Explicit state transitions & persistent repository stores",
        name_suffixes: &["State", "Store", "Engine", "Manager", "Ledger"],
        required_kinds: &["enum", "struct", "class"],
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedPattern {
    pub name: String,
    pub description: String,
    pub evidence_symbols: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinedTestExample {
    pub file: String,
    pub symbol_hits: Vec<String>,
    pub snippet: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SeekerManifest {
    pub manifest_fingerprint: u64,
    pub stack_tokens: Vec<String>,
    pub generated_slugs: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestDrift {
    pub previous_fingerprint: u64,
    pub current_fingerprint: u64,
    pub added_tokens: Vec<String>,
    pub removed_tokens: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeekerReport {
    pub project_slug: String,
    pub manifest_fingerprint: u64,
    pub source_files_analyzed: usize,
    pub public_symbols_extracted: usize,
    pub patterns: Vec<DetectedPattern>,
    pub test_examples: Vec<MinedTestExample>,
    pub conflicts_found: usize,
    pub written_skill_dir: Option<PathBuf>,
    pub archived_slugs: Vec<String>,
    pub quality_score: Option<u32>,
}

impl SeekerReport {
    #[must_use]
    pub fn format_markdown(&self) -> String {
        let mut out = format!(
            "🧭 **Skill Seeker Three-Stream Synthesis** (`{}`)\n\
             • **AST Stream:** {} source file(s), {} symbols, {} pattern(s), {} test-mined usage example(s)\n\
             • **Docs-vs-Code Conflicts:** {}\n\
             • **Manifest Fingerprint:** `{:016x}`\n",
            self.project_slug,
            self.source_files_analyzed,
            self.public_symbols_extracted,
            self.patterns.len(),
            self.test_examples.len(),
            self.conflicts_found,
            self.manifest_fingerprint
        );
        if let Some(ref dir) = self.written_skill_dir {
            out.push_str(&format!(
                "• **Emitted Skill Package:** `{}`\n",
                dir.display()
            ));
        }
        if let Some(q) = self.quality_score {
            out.push_str(&format!("• **SkillEvaluator Quality Score:** {q}/100\n"));
        }
        if !self.archived_slugs.is_empty() {
            out.push_str(&format!(
                "• **Archived Removed Skills:** `{}` (`.minicode/skills/.archived/`)\n",
                self.archived_slugs.join("`, `")
            ));
        }
        if !self.patterns.is_empty() {
            out.push_str("\n### Detected Architectural Patterns\n");
            for p in &self.patterns {
                out.push_str(&format!(
                    "- **{}** — {} (`{}`)\n",
                    p.name,
                    p.description,
                    p.evidence_symbols.join("`, `")
                ));
            }
        }
        out
    }
}

pub struct SkillSeeker;

impl SkillSeeker {
    /// Checks in `<2ms` (0 LLM tokens) whether workspace manifests/dependencies drifted
    /// relative to the last recorded `seeker_manifest.json`.
    #[must_use]
    pub fn detect_manifest_drift(workspace_root: &Path) -> Option<ManifestDrift> {
        let manifest_path = workspace_root.join(SEEKER_MANIFEST_REL_PATH);
        let raw = std::fs::read_to_string(&manifest_path).ok()?;
        let prev: SeekerManifest = serde_json::from_str(&raw).ok()?;
        let current_fp = compute_manifest_fingerprint(workspace_root);
        if current_fp == prev.manifest_fingerprint {
            return None;
        }
        let prev_set: BTreeSet<String> = prev.stack_tokens.into_iter().collect();
        let curr_set: BTreeSet<String> =
            crate::context::workspace_profile::WorkspaceProfile::extract_stack_tokens(
                workspace_root,
            )
            .into_iter()
            .collect();
        let added_tokens: Vec<String> = curr_set.difference(&prev_set).cloned().collect();
        let removed_tokens: Vec<String> = prev_set.difference(&curr_set).cloned().collect();
        Some(ManifestDrift {
            previous_fingerprint: prev.manifest_fingerprint,
            current_fingerprint: current_fp,
            added_tokens,
            removed_tokens,
        })
    }

    /// Runs the Three-Stream AST + Test-Mining + Docs-Conflict pipeline.
    /// When `apply` is `true`, writes a lean Tier-1 `SKILL.md` with a `## Reference Routing Table`
    /// plus Tier-2 `references/*.md` files, and archives any obsolete seeker-generated skills.
    pub fn seek(workspace_root: &Path, apply: bool) -> Result<SeekerReport, String> {
        let cg = CommonGroundEngine::analyze(workspace_root);
        let project_name = workspace_root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("workspace");
        let project_slug = sanitize_skill_name(&format!("{project_name}-codebase"));

        let extractor = RepoMapExtractor::new();
        let mut public_symbols: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new(); // file -> [(kind, name)]
        let mut all_symbol_names: HashSet<String> = HashSet::new();
        let mut pattern_hits: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
        let mut test_candidates: Vec<(String, String, String)> = Vec::new(); // (rel, ext, content)

        let walker = WalkBuilder::new(workspace_root)
            .hidden(false)
            .git_ignore(true)
            .max_depth(Some(8))
            .build();

        let mut source_files_analyzed = 0usize;
        let mut bytes_budget = 384 * 1024usize;

        for entry in walker.flatten() {
            if bytes_budget == 0 || source_files_analyzed >= 220 {
                break;
            }
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(rel) = entry.path().strip_prefix(workspace_root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.starts_with(".git/")
                || rel_str.starts_with(".minicode/")
                || rel_str.starts_with("target/")
                || rel_str.starts_with("node_modules/")
            {
                continue;
            }
            let ext = rel
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if !RepoMapExtractor::supports_extension(&ext) {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let slice_len = content.len().min(bytes_budget).min(24_576);
            let slice = &content[..content.floor_char_boundary(slice_len)];
            bytes_budget = bytes_budget.saturating_sub(slice.len());
            source_files_analyzed += 1;

            if is_test_path(&rel_str) || slice.contains("#[cfg(test)]") {
                if test_candidates.len() < 40 {
                    test_candidates.push((rel_str.clone(), ext.clone(), slice.to_string()));
                }
                if is_test_path(&rel_str) {
                    continue;
                }
            }

            if let Ok(syms) = extractor.extract_symbols_from_str(&ext, slice) {
                let mut file_syms = Vec::new();
                for s in syms {
                    if s.name.len() < 3 {
                        continue;
                    }
                    all_symbol_names.insert(s.name.clone());
                    let kind_low = s.kind.to_ascii_lowercase();
                    for rule in PATTERN_RULES {
                        let kind_ok = rule.required_kinds.iter().any(|rk| kind_low.contains(rk));
                        let suffix_ok = rule.name_suffixes.iter().any(|suf| s.name.ends_with(suf));
                        if kind_ok && suffix_ok {
                            pattern_hits
                                .entry(rule.name)
                                .or_default()
                                .insert(format!("{} ({})", s.name, rel_str));
                        }
                    }
                    if file_syms.len() < 16 {
                        file_syms.push((s.kind, s.name));
                    }
                }
                if !file_syms.is_empty() {
                    public_symbols.insert(rel_str, file_syms);
                }
            }
        }

        // Assemble detected architectural patterns sorted by evidence count descending
        let mut patterns: Vec<DetectedPattern> = PATTERN_RULES
            .iter()
            .filter_map(|rule| {
                let hits = pattern_hits.get(rule.name)?;
                (!hits.is_empty()).then(|| DetectedPattern {
                    name: rule.name.to_string(),
                    description: rule.description.to_string(),
                    evidence_symbols: hits.iter().take(6).cloned().collect(),
                })
            })
            .collect();
        patterns.sort_by(|a, b| b.evidence_symbols.len().cmp(&a.evidence_symbols.len()));

        // Mine grounded API usage snippets from test files by intersecting AST-called symbols with public symbols
        let mut test_examples: Vec<MinedTestExample> = test_candidates
            .iter()
            .filter_map(|(rel, ext, src)| {
                let called = extractor.extract_called_identifiers_ast(ext, src);
                let mut hits: Vec<String> = called
                    .into_iter()
                    .filter(|id| all_symbol_names.contains(id) && id.len() >= 4)
                    .collect();
                hits.sort();
                hits.dedup();
                if hits.is_empty() {
                    return None;
                }
                let snippet = extract_compact_test_snippet(src, &hits, 24);
                (!snippet.is_empty()).then(|| MinedTestExample {
                    file: rel.clone(),
                    symbol_hits: hits.into_iter().take(6).collect(),
                    snippet,
                })
            })
            .collect();
        test_examples.sort_by(|a, b| {
            b.symbol_hits
                .len()
                .cmp(&a.symbol_hits.len())
                .then_with(|| a.file.cmp(&b.file))
        });
        test_examples.truncate(6);

        // Stream 3: Docs-vs-Code Conflict Scan
        let conflict_report = conflicts::DocsCodeConflictDetector::scan(workspace_root, None);

        let mut written_skill_dir = None;
        let mut archived_slugs = Vec::new();
        let mut quality_score = None;

        if apply {
            let skill_dir = workspace_root.join(".minicode/skills").join(&project_slug);
            let refs_dir = skill_dir.join("references");
            std::fs::create_dir_all(&refs_dir).map_err(|e| e.to_string())?;

            // Tier-2 Reference 1: API & Architectural Patterns
            let mut api_md = format!("# {project_name} — Public API & Architectural Patterns\n\n");
            if !patterns.is_empty() {
                api_md.push_str("## Detected Structural Patterns\n\n");
                for p in &patterns {
                    api_md.push_str(&format!(
                        "- **{}**: {} — `{}`\n",
                        p.name,
                        p.description,
                        p.evidence_symbols.join("`, `")
                    ));
                }
                api_md.push('\n');
            }
            api_md.push_str("## Key Module Symbols\n\n");
            for (file, syms) in public_symbols.iter().take(24) {
                let formatted = syms
                    .iter()
                    .take(8)
                    .map(|(k, n)| format!("{k} `{n}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                api_md.push_str(&format!("- `{file}`: {formatted}\n"));
            }
            std::fs::write(refs_dir.join("api-patterns.md"), &api_md).map_err(|e| e.to_string())?;

            // Tier-2 Reference 2: Test-Mined Usage Examples
            let mut examples_md = format!("# {project_name} — Grounded Test Usage Examples\n\n");
            if test_examples.is_empty() {
                examples_md.push_str("No test-to-public-API intersections mined yet.\n");
            } else {
                for ex in &test_examples {
                    examples_md.push_str(&format!(
                        "## `{}` (exercises `{}`)\n\n```\n{}\n```\n\n",
                        ex.file,
                        ex.symbol_hits.join("`, `"),
                        ex.snippet
                    ));
                }
            }
            std::fs::write(refs_dir.join("test-examples.md"), &examples_md)
                .map_err(|e| e.to_string())?;

            // Tier-2 Reference 3: Docs-vs-Code Conflicts (if any)
            let has_conflicts = !conflict_report.conflicts.is_empty();
            if has_conflicts {
                std::fs::write(
                    refs_dir.join("conflicts.md"),
                    conflict_report.format_markdown(),
                )
                .map_err(|e| e.to_string())?;
            }

            // Tier-1 Lean SKILL.md (~60–90 lines) with Jeffallan-style Reference Routing Table
            let stack_preview = cg
                .stack_tokens
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let trigger_list: Vec<String> = std::iter::once(project_name.to_ascii_lowercase())
                .chain(cg.stack_tokens.iter().take(6).cloned())
                .collect();
            let triggers_yaml = trigger_list
                .iter()
                .map(|t| format!("\"{}\"", t.replace('"', "")))
                .collect::<Vec<_>>()
                .join(", ");
            let mut skill_md = format!(
                "---\n\
                 name: \"{project_slug}\"\n\
                 description: \"Use when modifying, extending, or debugging the `{project_name}` codebase ({stack_preview}) — summarizes verified repo conventions, structural patterns, and test-mined API usage.\"\n\
                 category: \"architecture\"\n\
                 kind: \"reference\"\n\
                 triggers: [{triggers_yaml}]\n\
                 always_apply: false\n\
                 ---\n\n\
                 # {project_name} Codebase Skill\n\n\
                 ## Core Conventions (Verified from Manifests)\n"
            );
            for a in cg.assumptions.iter().take(5) {
                skill_md.push_str(&format!(
                    "- **{}**: {} (`{}`)\n",
                    a.key,
                    a.value,
                    a.status.badge()
                ));
            }
            skill_md.push_str(
                "\n## Reference Routing Table\n\n\
                 | When you need... | Load Reference |\n\
                 | :--- | :--- |\n\
                 | Public API symbols, module boundaries, or detected architecture patterns | `references/api-patterns.md` |\n\
                 | Real usage snippets and test patterns mined from the workspace test suite | `references/test-examples.md` |\n",
            );
            if has_conflicts {
                skill_md.push_str(
                    "| Docs-vs-code contradictions, broken paths, or renamed symbols to fix | `references/conflicts.md` |\n",
                );
            }
            skill_md.push_str(
                "\n## Operating Rules\n\
                 1. Load only the specific `references/*.md` entry needed via `vault_show(name=\"",
            );
            skill_md.push_str(&project_slug);
            skill_md.push_str(
                "\", file_path=\"references/...\")`.\n\
                 2. Match existing error-handling, test-runner, and architectural patterns before introducing new abstractions.\n\
                 3. Re-run `vault_seek(action=\"scan\", apply=true)` after major dependency or structural shifts.\n",
            );

            let skill_path = skill_dir.join("SKILL.md");
            std::fs::write(&skill_path, &skill_md).map_err(|e| e.to_string())?;

            // Evaluate emitted skill deterministically with SkillEvaluator (Tier 1)
            let (fm, instructions) = parse_skill_markdown(&skill_md, &project_slug);
            let parsed = VaultSkill {
                name: fm.name.clone(),
                description: fm.description.clone(),
                scope: SkillScope::Project,
                frontmatter: fm,
                instructions,
                raw_content: skill_md.clone(),
                path: Some(skill_path.clone()),
                is_active_in_project: true,
            };
            let eval = SkillEvaluatorEngine::evaluate_skill_static(
                &parsed,
                std::slice::from_ref(&parsed),
                workspace_root,
            );
            quality_score = Some(u32::from(eval.tier1_quality.quality_score));

            // Non-destructive archiving of obsolete seeker-generated slugs (`prev_slugs \ current_slugs`)
            let manifest_path = workspace_root.join(SEEKER_MANIFEST_REL_PATH);
            let prev_slugs: BTreeSet<String> = std::fs::read_to_string(&manifest_path)
                .ok()
                .and_then(|r| serde_json::from_str::<SeekerManifest>(&r).ok())
                .map(|m| m.generated_slugs.into_iter().collect())
                .unwrap_or_default();
            let curr_slugs: BTreeSet<String> = [project_slug.clone()].into_iter().collect();

            let ts = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
            for obsolete in prev_slugs.difference(&curr_slugs) {
                let src_dir = workspace_root.join(".minicode/skills").join(obsolete);
                if src_dir.is_dir() {
                    let archive_dir = workspace_root
                        .join(".minicode/skills/.archived")
                        .join(&ts)
                        .join(obsolete);
                    if let Some(parent) = archive_dir.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if std::fs::rename(&src_dir, &archive_dir).is_ok() {
                        archived_slugs.push(obsolete.clone());
                    }
                }
            }

            let new_manifest = SeekerManifest {
                manifest_fingerprint: cg.manifest_fingerprint,
                stack_tokens: cg.stack_tokens,
                generated_slugs: curr_slugs.into_iter().collect(),
                updated_at: chrono::Utc::now().to_rfc3339(),
            };
            if let Some(parent) = manifest_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&new_manifest) {
                let _ = std::fs::write(&manifest_path, json);
            }

            written_skill_dir = Some(skill_dir);
        }

        Ok(SeekerReport {
            project_slug,
            manifest_fingerprint: cg.manifest_fingerprint,
            source_files_analyzed,
            public_symbols_extracted: all_symbol_names.len(),
            patterns,
            test_examples,
            conflicts_found: conflict_report.conflicts.len(),
            written_skill_dir,
            archived_slugs,
            quality_score,
        })
    }
}

/// Extracts a concise window around the first test function referencing one of `symbol_hits`.
fn extract_compact_test_snippet(src: &str, symbol_hits: &[String], max_lines: usize) -> String {
    let lines: Vec<&str> = src.lines().collect();
    let hit_line = lines
        .iter()
        .enumerate()
        .find(|(_, line)| symbol_hits.iter().any(|h| line.contains(h.as_str())))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let start = hit_line.saturating_sub(4);
    let end = (start + max_lines).min(lines.len());
    lines[start..end].join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_skill_seeker_mines_ast_patterns_tests_and_detects_manifest_drift() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"acme\"\nversion = \"0.1.0\"\n[dependencies]\nserde = \"1\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(
            root.join("src/registry.rs"),
            "pub struct ToolRegistry;\npub struct RequestBuilder;\nimpl ToolRegistry {\n    pub fn resolve_handler(&self) -> usize { 42 }\n}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("tests/registry_test.rs"),
            "#[test]\nfn test_resolves() {\n    let r = ToolRegistry;\n    assert_eq!(r.resolve_handler(), 42);\n}\n",
        )
        .unwrap();

        let report = SkillSeeker::seek(root, true).expect("seek apply");
        assert!(report.public_symbols_extracted >= 2);
        assert!(
            report
                .patterns
                .iter()
                .any(|p| p.name.contains("Registry") || p.name.contains("Builder")),
            "Expected Builder/Registry AST pattern detection: {:?}",
            report.patterns
        );
        assert!(
            !report.test_examples.is_empty(),
            "Expected mined test usage snippet exercising resolve_handler"
        );
        let skill_dir = report.written_skill_dir.expect("skill written");
        assert!(skill_dir.join("SKILL.md").is_file());
        assert!(skill_dir.join("references/api-patterns.md").is_file());
        assert!(skill_dir.join("references/test-examples.md").is_file());
        let skill_md = std::fs::read_to_string(skill_dir.join("SKILL.md")).unwrap();
        assert!(skill_md.contains("## Reference Routing Table"));

        // Initially zero manifest drift
        assert!(SkillSeeker::detect_manifest_drift(root).is_none());

        // Mutating Cargo.toml triggers automatic manifest drift detection
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"acme\"\nversion = \"0.1.0\"\n[dependencies]\nserde = \"1\"\ntokio = \"1\"\n",
        )
        .unwrap();
        let drift = SkillSeeker::detect_manifest_drift(root).expect("drift detected");
        assert!(drift.added_tokens.iter().any(|t| t == "tokio"));
    }
}
