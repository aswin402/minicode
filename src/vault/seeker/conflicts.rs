//! Deterministic Docs-vs-Code Conflict Detector (`Skill_Seekers` parity in pure Rust).
//!
//! Zero regexes, zero LLM tokens:
//! 1. Lexically scans inline backticked spans outside fenced code blocks in Markdown docs/skills.
//! 2. Classifies citations algebraically (`FilePath` vs `CodeSymbol`).
//! 3. Computes exact set difference against the live workspace file index (`ignore::WalkBuilder`)
//!    and live Tree-sitter AST symbol table (`RepoMapExtractor`).
//! 4. Ranks nearest valid replacements via Levenshtein edit distance.

use crate::context::ast::repomap::RepoMapExtractor;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// Known source/config/doc extensions considered authoritative for file-path citation checks.
const TRACKED_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "dart", "java", "kt", "rb", "php",
    "c", "cc", "cpp", "h", "hpp", "toml", "json", "yaml", "yml", "md", "css", "scss", "html",
    "sql", "sh",
];

/// Algebraic classification of a docs-vs-code contradiction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    MissingFilePath,
    MissingSymbol,
}

impl ConflictKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MissingFilePath => "missing_file_path",
            Self::MissingSymbol => "missing_symbol",
        }
    }
}

/// A concrete, line-anchored contradiction between a documentation file and the live codebase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocCodeConflict {
    pub doc_file: String,
    pub line: usize,
    pub kind: ConflictKind,
    pub cited: String,
    pub suggestion: Option<String>,
}

/// Aggregated report returned by [`DocsCodeConflictDetector::scan`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConflictReport {
    pub docs_scanned: usize,
    pub code_files_indexed: usize,
    pub symbols_indexed: usize,
    pub conflicts: Vec<DocCodeConflict>,
}

impl ConflictReport {
    #[must_use]
    pub fn format_markdown(&self) -> String {
        if self.conflicts.is_empty() {
            return format!(
                "✅ **Docs-vs-Code Conflict Check Clean** ({} doc(s) verified against {} source file(s), {} AST symbols — 0 conflicts).\n",
                self.docs_scanned, self.code_files_indexed, self.symbols_indexed
            );
        }
        let mut out = format!(
            "⚠️ **Docs-vs-Code Conflicts Detected ({})** ({} doc(s) vs {} source file(s), {} AST symbols)\n\n\
             | Doc Location | Kind | Cited Reference | Nearest Real Match |\n\
             | :--- | :--- | :--- | :--- |\n",
            self.conflicts.len(),
            self.docs_scanned,
            self.code_files_indexed,
            self.symbols_indexed
        );
        for c in self.conflicts.iter().take(40) {
            let sug = c
                .suggestion
                .as_deref()
                .map(|s| format!("`{s}`"))
                .unwrap_or_else(|| "—".to_string());
            out.push_str(&format!(
                "| `{}:{}` | `{}` | `{}` | {} |\n",
                c.doc_file,
                c.line,
                c.kind.label(),
                c.cited.replace('|', "\\|"),
                sug
            ));
        }
        out
    }
}

/// Character-level inline backtick span extractor that skips triple-backtick fenced blocks.
fn extract_inline_code_spans(md: &str) -> Vec<(usize, String)> {
    let mut spans = Vec::new();
    let mut in_fence = false;

    for (line_idx, raw_line) in md.lines().enumerate() {
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let bytes = raw_line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                let tick_count = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                let content_start = i + tick_count;
                // Find matching closing run of `tick_count` backticks on this line
                let mut j = content_start;
                let mut found_end = None;
                while j < bytes.len() {
                    if bytes[j] == b'`' {
                        let run = bytes[j..].iter().take_while(|&&b| b == b'`').count();
                        if run == tick_count {
                            found_end = Some(j);
                            break;
                        }
                        j += run;
                        continue;
                    }
                    j += 1;
                }
                if let Some(end) = found_end {
                    let span = raw_line[content_start..end].trim();
                    if !span.is_empty() && span.len() <= 140 {
                        spans.push((line_idx + 1, span.to_string()));
                    }
                    i = end + tick_count;
                    continue;
                }
                i = content_start;
                continue;
            }
            i += 1;
        }
    }
    spans
}

/// Pure structural classification of an inline code span (zero regex).
#[derive(Debug, PartialEq, Eq)]
enum CitationCandidate {
    FilePath(String),
    ScopedSymbol(String),
    Ignore,
}

fn classify_span(raw: &str) -> CitationCandidate {
    let s = raw.trim().trim_matches(['\'', '"', ',', ';']);
    // Exclude URLs, template placeholders, shell invocations, glob patterns, and hidden runtime dirs
    if s.is_empty()
        || s.contains(' ')
        || s.contains("://")
        || s.contains('<')
        || s.contains('>')
        || s.contains('{')
        || s.contains('}')
        || s.contains('*')
        || s.contains('?')
        || s.contains('$')
        || s.starts_with("http")
        || s.starts_with('/')
        || s.starts_with('~')
        || s.starts_with('.')
        || s.starts_with('-')
    {
        return CitationCandidate::Ignore;
    }

    // 1. Relative workspace file path (`src/foo/bar.rs`, `crates/x/src/lib.rs:42`)
    let path_part = s
        .split_once(':')
        .filter(|(_, tail)| {
            tail.chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == 'L')
        })
        .map_or(s, |(head, _)| head);

    if path_part.contains('/') && !path_part.contains("::") {
        let normalized = path_part.trim_start_matches("./").trim_end_matches('/');
        let has_known_ext = normalized
            .rsplit('/')
            .next()
            .and_then(|f| f.rsplit_once('.'))
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .is_some_and(|ext| TRACKED_EXTENSIONS.contains(&ext.as_str()));
        if has_known_ext && !normalized.starts_with("tmp/") {
            return CitationCandidate::FilePath(normalized.to_string());
        }
        return CitationCandidate::Ignore;
    }

    // 2. Qualified or callable code symbol (`TypeName::method`, `TypeName::method()`, `my_func()`)
    if let Some((prefix, suffix)) = s.rsplit_once("::") {
        let sym = suffix.trim_end_matches("()");
        let valid_prefix = !prefix.is_empty()
            && prefix
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':');
        let valid_sym = sym.len() >= 3
            && sym
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && sym.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if valid_prefix && valid_sym && !prefix.starts_with("std") && !prefix.starts_with("core") {
            return CitationCandidate::ScopedSymbol(sym.to_string());
        }
    }

    CitationCandidate::Ignore
}

/// Classic Wagner-Fischer Levenshtein edit distance with O(min(m, n)) space.
#[must_use]
pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    if a_chars.is_empty() {
        return b_chars.len();
    }
    if b_chars.is_empty() {
        return a_chars.len();
    }
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0usize; b_chars.len() + 1];

    for (i, &ac) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b_chars.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b_chars.len()]
}

/// Finds the closest valid candidate by normalized Levenshtein similarity (`>= 0.65`).
fn nearest_match<'a>(needle: &str, candidates: impl Iterator<Item = &'a str>) -> Option<String> {
    let needle_low = needle.to_ascii_lowercase();
    let mut best: Option<(f64, &'a str)> = None;
    for cand in candidates {
        let cand_low = cand.to_ascii_lowercase();
        let max_len = needle_low
            .chars()
            .count()
            .max(cand_low.chars().count())
            .max(1);
        let len_diff = needle_low
            .chars()
            .count()
            .abs_diff(cand_low.chars().count());
        // Prune candidates whose length difference alone precludes >= 0.65 similarity
        if (len_diff as f64) / (max_len as f64) > 0.35 {
            continue;
        }
        let dist = levenshtein_distance(&needle_low, &cand_low);
        let sim = 1.0 - (dist as f64) / (max_len as f64);
        if sim >= 0.65 && best.is_none_or(|(b_sim, _)| sim > b_sim) {
            best = Some((sim, cand));
        }
    }
    best.map(|(_, s)| s.to_string())
}

pub struct DocsCodeConflictDetector;

impl DocsCodeConflictDetector {
    /// Scans `doc_paths` (or all workspace Markdown docs when `doc_paths` is `None`) against
    /// the live workspace file tree and Tree-sitter AST symbol table.
    #[must_use]
    pub fn scan(workspace_root: &Path, doc_paths: Option<&[String]>) -> ConflictReport {
        let mut real_paths: HashSet<String> = HashSet::new();
        let mut discovered_docs: Vec<String> = Vec::new();
        let mut code_files: Vec<String> = Vec::new();

        let walker = WalkBuilder::new(workspace_root)
            .hidden(false)
            .git_ignore(true)
            .max_depth(Some(8))
            .build();

        for entry in walker.flatten() {
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(rel) = entry.path().strip_prefix(workspace_root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.starts_with(".git/")
                || rel_str.starts_with("target/")
                || rel_str.starts_with("node_modules/")
            {
                continue;
            }
            real_paths.insert(rel_str.clone());

            let ext = rel
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();

            if ext == "md"
                && !rel_str.starts_with(".minicode/plan/")
                && !rel_str.starts_with(".minicode/sdd/")
                && !rel_str.starts_with(".minicode/notepads/")
                && !rel_str.starts_with(".minicode/logs/")
                && !rel_str.contains("/.archived/")
            {
                discovered_docs.push(rel_str.clone());
            } else if RepoMapExtractor::supports_extension(&ext) && code_files.len() < 320 {
                code_files.push(rel_str);
            }
        }

        // Index AST symbols across bounded workspace source files
        let extractor = RepoMapExtractor::new();
        let mut real_symbols: HashSet<String> = HashSet::new();
        let mut total_bytes_read = 0usize;
        const MAX_INDEX_BYTES: usize = 768 * 1024;

        for rel_code in &code_files {
            if total_bytes_read >= MAX_INDEX_BYTES {
                break;
            }
            let full = workspace_root.join(rel_code);
            let ext = full
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            if let Ok(content) = std::fs::read_to_string(&full) {
                total_bytes_read = total_bytes_read.saturating_add(content.len());
                if let Ok(syms) = extractor.extract_symbols_from_str(ext, &content) {
                    for s in syms {
                        real_symbols.insert(s.name);
                    }
                }
            }
        }

        let target_docs: Vec<String> = match doc_paths {
            Some(explicit) => explicit
                .iter()
                .map(|p| p.trim_start_matches("./").replace('\\', "/"))
                .filter(|p| p.ends_with(".md") && workspace_root.join(p).is_file())
                .collect(),
            None => discovered_docs,
        };

        let mut seen_key: HashSet<(String, String)> = HashSet::new();
        let mut conflicts = Vec::new();
        // Only run symbol verification when we actually indexed symbols from the repo
        let check_symbols = !real_symbols.is_empty();
        // Map basenames to full relative paths so short doc references like `src/foo.rs` can resolve cleanly
        let mut suffix_paths: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        let mut repo_code_exts: HashSet<String> = HashSet::new();
        for p in &real_paths {
            if let Some(base) = p.rsplit('/').next() {
                suffix_paths
                    .entry(base.to_string())
                    .or_default()
                    .push(p.as_str());
            }
            if let Some(ext) = Path::new(p).extension().and_then(|e| e.to_str()) {
                repo_code_exts.insert(ext.to_ascii_lowercase());
            }
        }

        for doc_rel in &target_docs {
            let Ok(md) = std::fs::read_to_string(workspace_root.join(doc_rel)) else {
                continue;
            };
            let md_lines: Vec<&str> = md.lines().collect();
            for (line_no, span) in extract_inline_code_spans(&md) {
                match classify_span(&span) {
                    CitationCandidate::FilePath(path_cand) => {
                        let exists_exact = real_paths.contains(&path_cand)
                            || workspace_root.join(&path_cand).exists();
                        // Also allow directory-prefixed monorepo paths (e.g. `crates/x/src/lib.rs` cited as `src/lib.rs`)
                        let exists_suffix = !exists_exact
                            && path_cand
                                .rsplit('/')
                                .next()
                                .and_then(|b| suffix_paths.get(b))
                                .is_some_and(|list| {
                                    list.iter()
                                        .any(|full| full.ends_with(&format!("/{path_cand}")))
                                });
                        // Ignore external/upstream provenance references (e.g. a landing page README
                        // citing upstream `src/constants.rs` or a foreign-ecosystem extension absent
                        // from the entire repository).
                        let line_lower = md_lines
                            .get(line_no.saturating_sub(1))
                            .copied()
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        let is_external_provenance = line_lower.contains("upstream")
                            || line_lower.contains("github.com/")
                            || line_lower.contains("https://")
                            || line_lower.contains("http://")
                            || line_lower.contains("source repo");
                        let is_foreign_ecosystem_ext = !repo_code_exts.is_empty()
                            && Path::new(&path_cand)
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(str::to_ascii_lowercase)
                                .is_some_and(|ext| {
                                    RepoMapExtractor::supports_extension(&ext)
                                        && !repo_code_exts.contains(&ext)
                                });
                        if !exists_exact
                            && !exists_suffix
                            && !is_external_provenance
                            && !is_foreign_ecosystem_ext
                            && seen_key.insert((doc_rel.clone(), path_cand.clone()))
                        {
                            let suggestion =
                                nearest_match(&path_cand, real_paths.iter().map(String::as_str));
                            conflicts.push(DocCodeConflict {
                                doc_file: doc_rel.clone(),
                                line: line_no,
                                kind: ConflictKind::MissingFilePath,
                                cited: path_cand,
                                suggestion,
                            });
                        }
                    }
                    CitationCandidate::ScopedSymbol(sym_cand) if check_symbols => {
                        if !real_symbols.contains(&sym_cand)
                            && seen_key.insert((doc_rel.clone(), sym_cand.clone()))
                        {
                            let suggestion =
                                nearest_match(&sym_cand, real_symbols.iter().map(String::as_str));
                            // Only flag qualified symbols when a near-match exists in the repo OR
                            // the doc itself cites other real repo paths (avoids flagging external stdlib/crate types)
                            if suggestion.is_some() {
                                conflicts.push(DocCodeConflict {
                                    doc_file: doc_rel.clone(),
                                    line: line_no,
                                    kind: ConflictKind::MissingSymbol,
                                    cited: sym_cand,
                                    suggestion,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        ConflictReport {
            docs_scanned: target_docs.len(),
            code_files_indexed: code_files.len(),
            symbols_indexed: real_symbols.len(),
            conflicts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_conflict_detector_catches_stale_paths_and_renamed_symbols_with_suggestions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join("src/auth")).unwrap();
        std::fs::write(
            root.join("src/auth/token_service.rs"),
            "pub struct TokenService;\nimpl TokenService {\n    pub fn verify_access_token(&self) -> bool { true }\n}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("README.md"),
            "# Demo\n\n\
             See `src/auth/token_service.rs` (real) and `src/auth/token_servce.rs` (typo).\n\
             Calls `TokenService::verify_acess_token()`.\n\
             ```bash\n\
             echo `fake/inside/fenced_block.rs`\n\
             ```\n",
        )
        .unwrap();

        let report = DocsCodeConflictDetector::scan(root, None);
        assert_eq!(report.docs_scanned, 1);
        assert!(report.symbols_indexed >= 2);
        assert!(
            report
                .conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::MissingFilePath
                    && c.cited == "src/auth/token_servce.rs"
                    && c.suggestion.as_deref() == Some("src/auth/token_service.rs")),
            "Expected typo path conflict with exact suggestion: {:?}",
            report.conflicts
        );
        assert!(
            report
                .conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::MissingSymbol
                    && c.cited == "verify_acess_token"
                    && c.suggestion.as_deref() == Some("verify_access_token")),
            "Expected renamed symbol conflict with exact suggestion: {:?}",
            report.conflicts
        );
        assert!(
            !report
                .conflicts
                .iter()
                .any(|c| c.cited.contains("fenced_block.rs")),
            "Fenced code blocks must be ignored"
        );
    }

    #[test]
    fn test_minitest7_conflict_detector_ignores_upstream_and_foreign_ecosystem_citations() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join("src/components")).unwrap();
        std::fs::write(
            root.join("src/components/Hero.tsx"),
            "export function Hero() { return <section>minicode</section>; }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("README.md"),
            "# minicode Landing Page\n\n\
             Facts verified against upstream `src/constants.rs` and https://github.com/aswin402/minicode (`src/agent/loop.rs`).\n\
             Local UI entry lives in `src/components/Hero.tsx` (exists) and `src/components/MissingCard.tsx` (typo).\n",
        )
        .unwrap();

        let report = DocsCodeConflictDetector::scan(root, None);
        assert!(
            !report
                .conflicts
                .iter()
                .any(|c| c.cited == "src/constants.rs" || c.cited == "src/agent/loop.rs"),
            "Upstream / foreign-ecosystem citations in README.md must not produce blocking MissingFilePath findings: {:?}",
            report.conflicts
        );
        assert!(
            report
                .conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::MissingFilePath
                    && c.cited == "src/components/MissingCard.tsx"),
            "Genuine missing local TS/TSX file citations must still be flagged: {:?}",
            report.conflicts
        );
    }
}
