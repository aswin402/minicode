//! Merkle-Invalidated Bottom-Up L0 / L1 / L2 Hierarchical Context Summarizer.
//!
//! Computes progressive-disclosure tiers across arbitrary workspace files and directories using
//! zero LLM calls and zero hardcoded file-extension whitelists:
//! - **L0 Abstract (~80–120 tokens):** Extractive TextRank sentence centrality (TF-IDF cosine
//!   graph + damped Power Iteration + MMR deduplication) combined with Tree-sitter public symbols
//!   or Markdown `PageIndex` titles.
//! - **L1 Overview (~800–1,800 tokens):** Structured structural outline (`PageIndex` heading tree
//!   for Markdown/OKF, Tree-sitter API signatures for code, rolled-up child index for directories).
//! - **L2 Detail:** Full verbatim file or exact `#Heading` / `#Symbol` slice loaded on demand.
//! - **Merkle Invalidation:** Every leaf and directory tracks a deterministic 64-bit SHA-256
//!   Merkle hash (`H(sorted(child_name:child_hash))`) wired into [`WorkspaceIndexBus`] via
//!   [`IndexConsumer::ContextTiers`] so only dirty subtrees recompute bottom-up.

use crate::context::ast::repomap::RepoMapExtractor;
use crate::context::budget::ccr_cache::sha256_digest;
use crate::context::doc_tree::{
    drilldown_markdown_section, parse_markdown_doc_tree, render_markdown_page_index,
};
use crate::context::search::index_bus::{FileMutationOp, IndexConsumer, WorkspaceIndexBus};
use crate::context::search::lexical::{
    normalize_morph_stem, score_bm25f_batch, sniff_utf8_text_bytes, sorensen_dice_bigrams,
    tokenize_terms, Bm25FieldDoc,
};
use crate::context::unified::vfs::{
    ContextMount, ContextTier, VfsEntry, VfsEntryKind, VfsReadResult, VfsSearchHit, MC_SCHEME,
};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

/// Target character budget for L0 abstracts (~100 tokens).
pub const L0_MAX_CHARS: usize = 420;
/// Target character budget for L1 structural overviews (~1,500 tokens).
pub const L1_MAX_CHARS: usize = 6_000;
/// Maximum file byte size summarized directly (files above this use bounded head-window sampling).
const MAX_SUMMARY_BYTES: usize = 256 * 1024;
/// Maximum sentences fed into $O(S^2)$ TextRank graph so per-file synthesis stays sub-millisecond.
const MAX_TEXTRANK_SENTENCES: usize = 48;

/// Computes a deterministic 16-hex-character (64-bit) SHA-256 Merkle hash fingerprint.
#[must_use]
pub fn merkle_hash_bytes(bytes: &[u8]) -> String {
    let digest = sha256_digest(bytes);
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

#[inline]
#[must_use]
pub fn estimate_tokens(text: &str) -> usize {
    text.len().div_ceil(4).max(1)
}

fn truncate_clean(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        return collapsed;
    }
    let mut out = String::new();
    for word in collapsed.split_whitespace() {
        let next = if out.is_empty() {
            word.chars().count()
        } else {
            out.chars().count() + 1 + word.chars().count()
        };
        if next + 1 > max_chars {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        collapsed
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect::<String>()
            + "…"
    } else {
        out.push('…');
        out
    }
}

/// Splits natural-language prose into candidate sentences while skipping fenced code blocks and
/// YAML frontmatter boundaries.
fn split_prose_sentences(content: &str) -> Vec<String> {
    let mut in_fence = false;
    let mut in_frontmatter = false;
    let mut prose_lines: Vec<&str> = Vec::new();

    for (idx, raw_line) in content.lines().enumerate() {
        let trimmed = raw_line.trim();
        if idx == 0 && trimmed == "---" {
            in_frontmatter = true;
            continue;
        }
        if in_frontmatter {
            if trimmed == "---" {
                in_frontmatter = false;
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || trimmed.is_empty() {
            continue;
        }
        // Strip leading markdown decoration without hardcoded keyword lists
        let cleaned = trimmed
            .trim_start_matches('#')
            .trim_start_matches('>')
            .trim_start_matches(['-', '*', '+'])
            .trim();
        if cleaned.chars().filter(|c| c.is_alphanumeric()).count() >= 12 {
            prose_lines.push(cleaned);
        }
        if prose_lines.len() >= MAX_TEXTRANK_SENTENCES * 2 {
            break;
        }
    }

    let mut sentences = Vec::new();
    for line in prose_lines {
        let mut start = 0usize;
        for (idx, ch) in line.char_indices() {
            if matches!(ch, '.' | '!' | '?') {
                let end = idx + ch.len_utf8();
                let next_ok = line[end..].chars().next().is_none_or(char::is_whitespace);
                if next_ok {
                    let seg = line[start..end].trim();
                    if seg.chars().count() >= 18 {
                        sentences.push(seg.to_string());
                    }
                    start = end;
                }
            }
        }
        let tail = line[start..].trim();
        if tail.chars().count() >= 18 {
            sentences.push(tail.to_string());
        }
        if sentences.len() >= MAX_TEXTRANK_SENTENCES {
            sentences.truncate(MAX_TEXTRANK_SENTENCES);
            break;
        }
    }
    sentences
}

/// Pure-Rust extractive **TextRank / LexRank** summarizer:
/// 1. Builds TF-IDF weighted term vectors per sentence (normalized morphological stems).
/// 2. Constructs the undirected cosine-similarity sentence graph.
/// 3. Runs damped Power Iteration ($d = 0.85$, 12 iterations) to obtain sentence centrality.
/// 4. Applies **Maximal Marginal Relevance (MMR)** using Sørensen–Dice bigrams (`> 0.65` penalty)
///    and restores document order within `max_chars`.
#[must_use]
pub fn textrank_extract(content: &str, max_chars: usize) -> String {
    let sentences = split_prose_sentences(content);
    if sentences.is_empty() {
        return truncate_clean(content, max_chars);
    }
    if sentences.len() == 1 {
        return truncate_clean(&sentences[0], max_chars);
    }

    let n = sentences.len();
    let mut df: HashMap<String, usize> = HashMap::new();
    let mut sent_tfs: Vec<HashMap<String, f32>> = Vec::with_capacity(n);

    for s in &sentences {
        let mut tf: HashMap<String, f32> = HashMap::new();
        for tok in tokenize_terms(s) {
            let stem = normalize_morph_stem(&tok).to_string();
            *tf.entry(stem).or_insert(0.0) += 1.0;
        }
        for stem in tf.keys() {
            *df.entry(stem.clone()).or_insert(0) += 1;
        }
        sent_tfs.push(tf);
    }

    // TF-IDF normalized sparse vectors
    let mut tfidf_vecs: Vec<HashMap<String, f32>> = Vec::with_capacity(n);
    for tf in &sent_tfs {
        let mut vec_map: HashMap<String, f32> = HashMap::with_capacity(tf.len());
        let mut norm_sq = 0.0f32;
        for (stem, &count) in tf {
            let doc_freq = *df.get(stem).unwrap_or(&1) as f32;
            let idf = (1.0 + (n as f32 + 1.0) / (doc_freq + 1.0)).ln();
            let w = (1.0 + count.ln()) * idf;
            norm_sq += w * w;
            vec_map.insert(stem.clone(), w);
        }
        let norm = norm_sq.sqrt().max(1e-6);
        for val in vec_map.values_mut() {
            *val /= norm;
        }
        tfidf_vecs.push(vec_map);
    }

    // Cosine similarity adjacency matrix
    let mut adj = vec![0.0f32; n * n];
    let mut row_sums = vec![0.0f32; n];
    for i in 0..n {
        for j in (i + 1)..n {
            let (small, large) = if tfidf_vecs[i].len() <= tfidf_vecs[j].len() {
                (&tfidf_vecs[i], &tfidf_vecs[j])
            } else {
                (&tfidf_vecs[j], &tfidf_vecs[i])
            };
            let mut dot = 0.0f32;
            for (k, &v) in small {
                if let Some(&u) = large.get(k) {
                    dot += v * u;
                }
            }
            if dot > 0.05 {
                adj[i * n + j] = dot;
                adj[j * n + i] = dot;
                row_sums[i] += dot;
                row_sums[j] += dot;
            }
        }
    }

    // Damped Power Iteration (PageRank on sentence similarity graph)
    let d = 0.85f32;
    let mut scores = vec![1.0f32 / (n as f32); n];
    let mut next = vec![0.0f32; n];
    for _ in 0..12 {
        let teleport = (1.0 - d) / (n as f32);
        for i in 0..n {
            let mut acc = 0.0f32;
            for j in 0..n {
                let w = adj[j * n + i];
                if w > 0.0 && row_sums[j] > 0.0 {
                    acc += scores[j] * (w / row_sums[j]);
                }
            }
            next[i] = teleport + d * acc;
        }
        std::mem::swap(&mut scores, &mut next);
    }

    // Mild positional decay prior so lead thesis sentences break symmetry naturally
    let mut ranked: Vec<(usize, f32)> = scores
        .into_iter()
        .enumerate()
        .map(|(idx, s)| (idx, s * (1.0 + 0.15 / (1.0 + idx as f32))))
        .collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    // Greedy MMR selection (suppress near-duplicate sentences)
    let mut selected_indices: Vec<usize> = Vec::new();
    let mut used_chars = 0usize;
    for (idx, _score) in ranked {
        let cand = &sentences[idx];
        let is_redundant = selected_indices
            .iter()
            .any(|&chosen| sorensen_dice_bigrams(cand, &sentences[chosen]) > 0.65);
        if is_redundant {
            continue;
        }
        let add_len = cand.chars().count() + usize::from(!selected_indices.is_empty());
        if !selected_indices.is_empty() && used_chars + add_len > max_chars {
            continue;
        }
        selected_indices.push(idx);
        used_chars += add_len;
        if used_chars + 24 >= max_chars {
            break;
        }
    }

    selected_indices.sort_unstable();
    let joined = selected_indices
        .into_iter()
        .map(|i| sentences[i].as_str())
        .collect::<Vec<_>>()
        .join(" ");
    truncate_clean(&joined, max_chars)
}

/// Cached L0/L1/Merkle summary node for a single file or directory inside [`MerkleTierTree`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TierNode {
    /// Normalized workspace-relative path (`""` for root directory).
    pub rel_path: String,
    pub is_dir: bool,
    pub merkle_hash: String,
    pub l0_abstract: String,
    pub l1_overview: String,
    pub raw_tokens: usize,
    pub child_count: usize,
    /// Immediate child relative paths (populated for directories).
    pub children: Vec<String>,
}

/// Extracts L0 (~100 tok) and L1 (~1,500 tok) summaries for one UTF-8 file using Tree-sitter AST,
/// Markdown `PageIndex`, or TextRank — zero LLM calls, zero hardcoded extension whitelists.
#[must_use]
pub fn summarize_file_content(
    rel_path: &str,
    content: &str,
    extractor: &RepoMapExtractor,
) -> (String, String) {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // 1. Tree-sitter AST-supported source code
    if RepoMapExtractor::supports_extension(&ext) {
        if let Ok(symbols) = extractor.extract_symbols_from_str(&ext, content) {
            let defs: Vec<_> = symbols.iter().filter(|s| s.kind != "import").collect();
            if !defs.is_empty() {
                let module_doc = extract_module_header_doc(content);
                let top_names: Vec<&str> = defs.iter().take(10).map(|s| s.name.as_str()).collect();
                let l0_raw = if module_doc.is_empty() {
                    format!(
                        "{rel_path}: {} symbols ({})",
                        defs.len(),
                        top_names.join(", ")
                    )
                } else {
                    format!("{module_doc} [symbols: {}]", top_names.join(", "))
                };
                let l0 = truncate_clean(&l0_raw, L0_MAX_CHARS);

                let mut l1 = String::new();
                let _ = writeln!(
                    l1,
                    "# {rel_path} (L1 AST Overview — {} symbols)",
                    defs.len()
                );
                if !module_doc.is_empty() {
                    let _ = writeln!(l1, "> {module_doc}");
                }
                for sym in defs {
                    let line_entry = match sym.doc_comment.as_deref() {
                        Some(doc) if !doc.trim().is_empty() => format!(
                            "- [L{}-L{}] `{}` — {}\n",
                            sym.line_number,
                            sym.end_line,
                            sym.signature,
                            truncate_clean(doc, 110)
                        ),
                        _ => format!(
                            "- [L{}-L{}] `{}`\n",
                            sym.line_number, sym.end_line, sym.signature
                        ),
                    };
                    if l1.len() + line_entry.len() > L1_MAX_CHARS {
                        let _ = writeln!(l1, "… (truncated at L1 budget; read L2 for full source)");
                        break;
                    }
                    l1.push_str(&line_entry);
                }
                return (l0, l1);
            }
        }
    }

    // 2. Markdown / OKF structural documents (detected structurally via heading AST)
    let doc_tree = parse_markdown_doc_tree(content);
    if !doc_tree.sections.is_empty() || doc_tree.okf_header.is_some() {
        let lead_title = doc_tree
            .sections
            .first()
            .map(|s| s.title.as_str())
            .unwrap_or(rel_path);
        let tr = textrank_extract(content, L0_MAX_CHARS.saturating_sub(lead_title.len() + 6));
        let l0 = if tr
            .to_ascii_lowercase()
            .contains(&lead_title.to_ascii_lowercase())
        {
            truncate_clean(&tr, L0_MAX_CHARS)
        } else {
            truncate_clean(&format!("{lead_title}: {tr}"), L0_MAX_CHARS)
        };
        let mut l1 = render_markdown_page_index(rel_path, content);
        if l1.chars().count() > L1_MAX_CHARS {
            let cut = l1
                .char_indices()
                .nth(L1_MAX_CHARS)
                .map(|(i, _)| i)
                .unwrap_or(l1.len());
            l1.truncate(cut);
            l1.push_str("\n… (truncated at L1 budget; use L2 or #Heading fragment)");
        }
        return (l0, l1);
    }

    // 3. General UTF-8 documents/configs: extractive TextRank L0 + bounded structural L1
    let l0 = textrank_extract(content, L0_MAX_CHARS);
    let mut l1 = String::new();
    let _ = writeln!(l1, "# {rel_path} (L1 Overview)");
    let _ = writeln!(l1, "Summary: {l0}\n");
    for (idx, line) in content.lines().enumerate() {
        let entry = format!("{:>4} | {line}\n", idx + 1);
        if l1.len() + entry.len() > L1_MAX_CHARS {
            let _ = writeln!(l1, "… (truncated at L1 budget; read L2 for complete file)");
            break;
        }
        l1.push_str(&entry);
    }
    (l0, l1)
}

fn extract_module_header_doc(content: &str) -> String {
    let mut doc_parts = Vec::new();
    for line in content.lines().take(24) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !doc_parts.is_empty() {
                break;
            }
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("//!")
            .or_else(|| trimmed.strip_prefix("///"))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            let clean = rest.trim();
            if !clean.is_empty() {
                doc_parts.push(clean);
            }
        } else if doc_parts.is_empty() && trimmed.starts_with("\"\"\"") {
            let clean = trimmed.trim_matches('"').trim();
            if !clean.is_empty() {
                doc_parts.push(clean);
            }
        } else {
            break;
        }
    }
    truncate_clean(&doc_parts.join(" "), 220)
}

/// Extracts an exact `#Symbol` or `#Lstart-Lend` slice from a file for L2 targeted drilldown.
fn slice_file_fragment(
    abs_path: &Path,
    rel_path: &str,
    content: &str,
    fragment: &str,
    extractor: &RepoMapExtractor,
) -> Option<String> {
    let frag = fragment.trim();
    if frag.is_empty() {
        return None;
    }

    // Try line range `L10-L40` or `10-40`
    let stripped = frag.trim_start_matches(['L', 'l']);
    if let Some((a, b)) = stripped.split_once('-') {
        let b_clean = b.trim_start_matches(['L', 'l']);
        if let (Ok(start), Ok(end)) = (a.parse::<usize>(), b_clean.parse::<usize>()) {
            if start >= 1 && end >= start {
                let lines: Vec<&str> = content.lines().collect();
                let lo = start.saturating_sub(1).min(lines.len());
                let hi = end.min(lines.len());
                let mut out = format!("# {rel_path} [L{start}-L{hi}]\n");
                for (offset, line) in lines[lo..hi].iter().enumerate() {
                    let _ = writeln!(out, "{:>4} | {line}", lo + offset + 1);
                }
                return Some(out);
            }
        }
    }

    // Try Tree-sitter symbol match
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if RepoMapExtractor::supports_extension(&ext) {
        if let Ok(symbols) = extractor.extract_symbols_from_str(&ext, content) {
            let q_lower = frag.to_ascii_lowercase();
            if let Some(sym) = symbols
                .iter()
                .find(|s| s.name.to_ascii_lowercase() == q_lower)
                .or_else(|| {
                    symbols
                        .iter()
                        .find(|s| s.name.to_ascii_lowercase().contains(&q_lower))
                })
            {
                let lines: Vec<&str> = content.lines().collect();
                let lo = sym.line_number.saturating_sub(1).min(lines.len());
                let hi = sym.end_line.min(lines.len());
                let mut out = format!(
                    "# {rel_path}#{} [L{}-L{}]\n",
                    sym.name, sym.line_number, sym.end_line
                );
                for (offset, line) in lines[lo..hi].iter().enumerate() {
                    let _ = writeln!(out, "{:>4} | {line}", lo + offset + 1);
                }
                return Some(out);
            }
        }
    }

    // Fallback to Markdown PageIndex heading drilldown
    drilldown_markdown_section(abs_path, rel_path, frag)
}

/// Persisted Merkle-invalidated hierarchical L0/L1/L2 summary tree for a workspace.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MerkleTierTree {
    pub nodes: BTreeMap<String, TierNode>,
}

static TIER_TREE_CACHE: OnceLock<RwLock<HashMap<PathBuf, Arc<MerkleTierTree>>>> = OnceLock::new();

impl MerkleTierTree {
    fn cache_lock() -> &'static RwLock<HashMap<PathBuf, Arc<MerkleTierTree>>> {
        TIER_TREE_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
    }

    /// Clears the in-memory workspace Merkle tier cache (invoked on bulk git checkouts).
    pub fn invalidate_cache() {
        if let Some(lock) = TIER_TREE_CACHE.get() {
            if let Ok(mut guard) = lock.write() {
                guard.clear();
            }
        }
    }

    #[must_use]
    pub fn cache_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("context")
            .join("tier_tree.json")
    }

    #[must_use]
    pub fn load_from_disk(workspace_root: &Path) -> Self {
        let path = Self::cache_path(workspace_root);
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save_to_disk(&self, workspace_root: &Path) -> std::io::Result<()> {
        let path = Self::cache_path(workspace_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_string(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, payload)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Returns a cached [`MerkleTierTree`] synchronized incrementally with [`WorkspaceIndexBus`].
    #[must_use]
    pub fn get_or_sync_cached(workspace_root: &Path) -> Arc<Self> {
        let canonical =
            fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
        let pending_deltas =
            WorkspaceIndexBus::drain_dirty(&canonical, IndexConsumer::ContextTiers);

        if let Ok(guard) = Self::cache_lock().read() {
            if let Some(existing) = guard.get(&canonical) {
                if pending_deltas.is_empty() {
                    return Arc::clone(existing);
                }
            }
        }

        let mut tree = {
            let from_mem = Self::cache_lock()
                .read()
                .ok()
                .and_then(|g| g.get(&canonical).map(|arc| (**arc).clone()));
            match from_mem {
                Some(t) => t,
                None => Self::load_from_disk(&canonical),
            }
        };

        if tree.nodes.is_empty() {
            tree.full_sync(&canonical);
        } else if !pending_deltas.is_empty() {
            tree.apply_deltas(&canonical, &pending_deltas);
        } else {
            // Loaded from disk on cold start — verify leaf hashes incrementally
            tree.full_sync(&canonical);
        }

        let _ = tree.save_to_disk(&canonical);
        let arc = Arc::new(tree);
        if let Ok(mut guard) = Self::cache_lock().write() {
            guard.insert(canonical, Arc::clone(&arc));
        }
        arc
    }

    /// Walks the workspace with `ignore::WalkBuilder`, skips unchanged files via Merkle leaf hash,
    /// and recomputes only dirty parent directories bottom-up.
    pub fn full_sync(&mut self, workspace_root: &Path) {
        let extractor = RepoMapExtractor::new();
        let mut live_files: BTreeSet<String> = BTreeSet::new();
        let mut dirty_dirs: BTreeSet<String> = BTreeSet::new();

        let walker = WalkBuilder::new(workspace_root)
            .hidden(true)
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true)
            .filter_entry(|entry| {
                let name = entry.file_name().to_string_lossy();
                name != ".git" && name != "target" && name != "node_modules" && name != ".minicode"
            })
            .build();

        for entry in walker.flatten() {
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(rel) = entry.path().strip_prefix(workspace_root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.is_empty() {
                continue;
            }
            live_files.insert(rel_str.clone());
            if self.update_leaf_if_changed(workspace_root, &rel_str, &extractor) {
                Self::mark_ancestors_dirty(&rel_str, &mut dirty_dirs);
            }
        }

        // Prune deleted files
        let stale_files: Vec<String> = self
            .nodes
            .iter()
            .filter(|(_, node)| !node.is_dir && !live_files.contains(&node.rel_path))
            .map(|(k, _)| k.clone())
            .collect();
        for stale in stale_files {
            self.nodes.remove(&stale);
            Self::mark_ancestors_dirty(&stale, &mut dirty_dirs);
        }

        if !self.nodes.contains_key("") {
            dirty_dirs.insert(String::new());
        }
        self.recompute_dirty_directories(&dirty_dirs);
    }

    /// Applies coalesced [`WorkspaceIndexBus`] deltas in $O(|\Delta| \cdot \text{depth})$ time,
    /// leaving all untouched subtrees completely unmodified.
    pub fn apply_deltas(&mut self, workspace_root: &Path, deltas: &[(String, FileMutationOp)]) {
        let extractor = RepoMapExtractor::new();
        let mut dirty_dirs: BTreeSet<String> = BTreeSet::new();

        for (rel_raw, op) in deltas {
            let rel = rel_raw.trim_start_matches("./").replace('\\', "/");
            if rel.is_empty() || rel.starts_with(".minicode/") || rel.starts_with(".git/") {
                continue;
            }
            match op {
                FileMutationOp::Delete => {
                    if self.nodes.remove(&rel).is_some() {
                        Self::mark_ancestors_dirty(&rel, &mut dirty_dirs);
                    }
                }
                FileMutationOp::Create | FileMutationOp::Modify => {
                    if self.update_leaf_if_changed(workspace_root, &rel, &extractor) {
                        Self::mark_ancestors_dirty(&rel, &mut dirty_dirs);
                    }
                }
            }
        }

        if !dirty_dirs.is_empty() {
            self.recompute_dirty_directories(&dirty_dirs);
        }
    }

    fn update_leaf_if_changed(
        &mut self,
        workspace_root: &Path,
        rel_path: &str,
        extractor: &RepoMapExtractor,
    ) -> bool {
        let abs = workspace_root.join(rel_path);
        let Ok(raw_bytes) = fs::read(&abs) else {
            return false;
        };
        if !sniff_utf8_text_bytes(&raw_bytes) {
            return false;
        }
        let hash = merkle_hash_bytes(&raw_bytes);
        if let Some(existing) = self.nodes.get(rel_path) {
            if !existing.is_dir && existing.merkle_hash == hash {
                return false;
            }
        }

        let slice_len = raw_bytes.len().min(MAX_SUMMARY_BYTES);
        let text = String::from_utf8_lossy(&raw_bytes[..slice_len]);
        let (l0, l1) = summarize_file_content(rel_path, &text, extractor);
        let raw_tokens = raw_bytes.len().div_ceil(4).max(1);

        self.nodes.insert(
            rel_path.to_string(),
            TierNode {
                rel_path: rel_path.to_string(),
                is_dir: false,
                merkle_hash: hash,
                l0_abstract: l0,
                l1_overview: l1,
                raw_tokens,
                child_count: 0,
                children: Vec::new(),
            },
        );
        true
    }

    fn mark_ancestors_dirty(rel_path: &str, dirty_dirs: &mut BTreeSet<String>) {
        dirty_dirs.insert(String::new());
        let mut cursor = rel_path;
        while let Some((parent, _)) = cursor.rsplit_once('/') {
            dirty_dirs.insert(parent.to_string());
            cursor = parent;
        }
    }

    fn parent_dir(rel_path: &str) -> String {
        match rel_path.rsplit_once('/') {
            Some((parent, _)) => parent.to_string(),
            None => String::new(),
        }
    }

    /// Recomputes dirty directories strictly bottom-up (deepest path depth first) so parent
    /// Merkle hashes and L0/L1 rollups always observe updated children.
    fn recompute_dirty_directories(&mut self, dirty_dirs: &BTreeSet<String>) {
        let mut ordered: Vec<String> = dirty_dirs.iter().cloned().collect();
        ordered.sort_by(|a, b| {
            let depth_a = if a.is_empty() {
                0
            } else {
                a.matches('/').count() + 1
            };
            let depth_b = if b.is_empty() {
                0
            } else {
                b.matches('/').count() + 1
            };
            depth_b.cmp(&depth_a).then_with(|| a.cmp(b))
        });

        for dir_path in ordered {
            let mut direct_children: Vec<String> = self
                .nodes
                .keys()
                .filter(|k| !k.is_empty() && Self::parent_dir(k) == dir_path)
                .cloned()
                .collect();
            direct_children.sort();

            if direct_children.is_empty() && !dir_path.is_empty() {
                self.nodes.remove(&dir_path);
                continue;
            }

            let mut merkle_input = String::new();
            let mut total_tokens = 0usize;
            let mut child_summaries: Vec<(usize, String, bool, String)> =
                Vec::with_capacity(direct_children.len());

            for child_key in &direct_children {
                if let Some(child) = self.nodes.get(child_key) {
                    let name = child_key
                        .rsplit('/')
                        .next()
                        .unwrap_or(child_key.as_str())
                        .to_string();
                    let _ = writeln!(merkle_input, "{name}:{}", child.merkle_hash);
                    total_tokens = total_tokens.saturating_add(child.raw_tokens);
                    child_summaries.push((
                        child.raw_tokens,
                        name,
                        child.is_dir,
                        child.l0_abstract.clone(),
                    ));
                }
            }

            let dir_hash = merkle_hash_bytes(merkle_input.as_bytes());
            let label = if dir_path.is_empty() {
                "workspace root".to_string()
            } else {
                dir_path.clone()
            };

            // L0 Directory Abstract: top children ranked by information volume
            let mut by_weight = child_summaries.clone();
            by_weight.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let top_highlights: Vec<String> = by_weight
                .iter()
                .take(5)
                .map(|(_, name, is_dir, _)| {
                    if *is_dir {
                        format!("{name}/")
                    } else {
                        name.clone()
                    }
                })
                .collect();
            let l0_raw = format!(
                "{label} ({} items, ~{} tok): {}",
                direct_children.len(),
                total_tokens,
                top_highlights.join(", ")
            );
            let l0 = truncate_clean(&l0_raw, L0_MAX_CHARS);

            // L1 Directory Overview: structured manifest of immediate children with L0 abstracts
            let mut l1 = String::new();
            let _ = writeln!(
                l1,
                "# {label}/ (L1 Directory Overview — {} entries, ~{} tok)",
                direct_children.len(),
                total_tokens
            );
            for (tok, name, is_dir, child_l0) in &child_summaries {
                let kind_tag = if *is_dir { "[dir] " } else { "[file]" };
                let line = format!(
                    "- {kind_tag} `{name}` (~{tok} tok) — {}\n",
                    truncate_clean(child_l0, 140)
                );
                if l1.len() + line.len() > L1_MAX_CHARS {
                    let _ = writeln!(
                        l1,
                        "… ({} total entries; list or read specific child)",
                        direct_children.len()
                    );
                    break;
                }
                l1.push_str(&line);
            }

            self.nodes.insert(
                dir_path.clone(),
                TierNode {
                    rel_path: dir_path,
                    is_dir: true,
                    merkle_hash: dir_hash,
                    l0_abstract: l0,
                    l1_overview: l1,
                    raw_tokens: total_tokens,
                    child_count: direct_children.len(),
                    children: direct_children,
                },
            );
        }
    }
}

/// [`ContextMount`] mounting the workspace Merkle L0/L1/L2 tree at `mc://workspace`.
pub struct WorkspaceTierMount {
    workspace_root: PathBuf,
}

impl WorkspaceTierMount {
    #[must_use]
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
        }
    }

    fn uri_for(rel_path: &str) -> String {
        if rel_path.is_empty() {
            format!("{MC_SCHEME}workspace")
        } else {
            format!("{MC_SCHEME}workspace/{rel_path}")
        }
    }

    fn node_to_entry(node: &TierNode) -> VfsEntry {
        let name = if node.rel_path.is_empty() {
            "workspace".to_string()
        } else {
            node.rel_path
                .rsplit('/')
                .next()
                .unwrap_or(node.rel_path.as_str())
                .to_string()
        };
        VfsEntry {
            uri: Self::uri_for(&node.rel_path),
            stable_id: None,
            name,
            kind: if node.is_dir {
                VfsEntryKind::Directory
            } else {
                VfsEntryKind::Document
            },
            l0_abstract: node.l0_abstract.clone(),
            estimated_tokens: node.raw_tokens,
            content_hash: Some(node.merkle_hash.clone()),
        }
    }
}

impl ContextMount for WorkspaceTierMount {
    fn mount_prefix(&self) -> &str {
        "workspace"
    }

    fn list(&self, rel_path: &str) -> Vec<VfsEntry> {
        let tree = MerkleTierTree::get_or_sync_cached(&self.workspace_root);
        let key = rel_path.trim_matches('/');
        let Some(node) = tree.nodes.get(key) else {
            return Vec::new();
        };
        if !node.is_dir {
            return vec![Self::node_to_entry(node)];
        }
        node.children
            .iter()
            .filter_map(|child_key| tree.nodes.get(child_key).map(Self::node_to_entry))
            .collect()
    }

    fn stat(&self, rel_path: &str) -> Option<VfsEntry> {
        let tree = MerkleTierTree::get_or_sync_cached(&self.workspace_root);
        let key = rel_path.trim_matches('/');
        tree.nodes.get(key).map(Self::node_to_entry)
    }

    fn read(
        &self,
        rel_path: &str,
        tier: ContextTier,
        fragment: Option<&str>,
    ) -> Option<VfsReadResult> {
        let tree = MerkleTierTree::get_or_sync_cached(&self.workspace_root);
        let key = rel_path.trim_matches('/');
        let node = tree.nodes.get(key)?;
        let uri = Self::uri_for(&node.rel_path);

        match tier {
            ContextTier::L0 => Some(VfsReadResult {
                uri,
                stable_id: None,
                tier: ContextTier::L0,
                content: node.l0_abstract.clone(),
                estimated_tokens: estimate_tokens(&node.l0_abstract),
                has_deeper_tier: true,
                content_hash: Some(node.merkle_hash.clone()),
            }),
            ContextTier::L1 => Some(VfsReadResult {
                uri,
                stable_id: None,
                tier: ContextTier::L1,
                content: node.l1_overview.clone(),
                estimated_tokens: estimate_tokens(&node.l1_overview),
                has_deeper_tier: !node.is_dir,
                content_hash: Some(node.merkle_hash.clone()),
            }),
            ContextTier::L2 => {
                if node.is_dir {
                    return Some(VfsReadResult {
                        uri,
                        stable_id: None,
                        tier: ContextTier::L1,
                        content: node.l1_overview.clone(),
                        estimated_tokens: estimate_tokens(&node.l1_overview),
                        has_deeper_tier: false,
                        content_hash: Some(node.merkle_hash.clone()),
                    });
                }
                let abs = self.workspace_root.join(&node.rel_path);
                let raw = fs::read_to_string(&abs).ok()?;
                let body = if let Some(frag) = fragment {
                    let extractor = RepoMapExtractor::new();
                    slice_file_fragment(&abs, &node.rel_path, &raw, frag, &extractor).unwrap_or(raw)
                } else {
                    raw
                };
                Some(VfsReadResult {
                    uri,
                    stable_id: None,
                    tier: ContextTier::L2,
                    estimated_tokens: estimate_tokens(&body),
                    content: body,
                    has_deeper_tier: false,
                    content_hash: Some(node.merkle_hash.clone()),
                })
            }
        }
    }

    fn search(&self, query: &str, limit: usize) -> Vec<VfsSearchHit> {
        let tree = MerkleTierTree::get_or_sync_cached(&self.workspace_root);
        let nodes: Vec<&TierNode> = tree
            .nodes
            .values()
            .filter(|n| !n.rel_path.is_empty())
            .collect();
        if nodes.is_empty() {
            return Vec::new();
        }

        let field_vecs: Vec<[(&str, f32); 3]> = nodes
            .iter()
            .map(|n| {
                [
                    (n.rel_path.as_str(), 3.0),
                    (n.l0_abstract.as_str(), 2.0),
                    (n.l1_overview.as_str(), 1.0),
                ]
            })
            .collect();
        let docs: Vec<Bm25FieldDoc<'_>> = field_vecs
            .iter()
            .map(|f| Bm25FieldDoc {
                fields: f.as_slice(),
            })
            .collect();
        let scores = score_bm25f_batch(query, &docs);

        let mut hits: Vec<VfsSearchHit> = nodes
            .into_iter()
            .zip(scores)
            .filter(|(_, s)| *s > 0.0)
            .map(|(n, score)| VfsSearchHit {
                uri: Self::uri_for(&n.rel_path),
                stable_id: None,
                store: "workspace".to_string(),
                title: n.rel_path.clone(),
                l0_abstract: n.l0_abstract.clone(),
                score,
                kind: if n.is_dir {
                    VfsEntryKind::Directory
                } else {
                    VfsEntryKind::Document
                },
            })
            .collect();
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.uri.cmp(&b.uri))
        });
        hits.truncate(limit);
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::unified::vfs::{ContextVfsRouter, StableIdRegistry};

    #[test]
    fn test_textrank_selects_central_non_redundant_sentences() {
        let doc = "Merkle trees accelerate incremental workspace indexing by hashing subtrees. \
                   When one Rust file changes, only ancestor directory hashes recompute bottom-up. \
                   Merkle trees accelerate incremental workspace indexing by hashing subtrees fast. \
                   Unrelated weather notes about sunny beaches appear once in isolation. \
                   Subtree hashing keeps L0 abstracts and L1 overviews synchronized with zero LLM calls.";
        let summary = textrank_extract(doc, 220);
        assert!(summary.contains("Merkle"));
        assert!(!summary.contains("sunny beaches"));
        assert!(summary.chars().count() <= 220);
    }

    #[test]
    fn test_merkle_tree_incremental_delta_preserves_untouched_sibling_hash() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        fs::create_dir_all(root.join("src/auth")).expect("mkdir auth");
        fs::create_dir_all(root.join("src/billing")).expect("mkdir billing");
        fs::write(
            root.join("src/auth/jwt.rs"),
            "//! JWT token verifier.\npub fn verify_jwt(token: &str) -> bool { !token.is_empty() }\n",
        )
        .expect("write jwt");
        fs::write(
            root.join("src/billing/invoice.rs"),
            "//! Invoice ledger.\npub fn total_cents(items: &[u64]) -> u64 { items.iter().sum() }\n",
        )
        .expect("write invoice");

        let mut tree = MerkleTierTree::default();
        tree.full_sync(root);

        let billing_hash_before = tree
            .nodes
            .get("src/billing")
            .expect("billing dir")
            .merkle_hash
            .clone();
        let auth_hash_before = tree
            .nodes
            .get("src/auth")
            .expect("auth dir")
            .merkle_hash
            .clone();
        let root_hash_before = tree.nodes.get("").expect("root").merkle_hash.clone();

        // Mutate ONLY src/auth/jwt.rs and apply incremental delta
        fs::write(
            root.join("src/auth/jwt.rs"),
            "//! JWT token verifier v2.\npub fn verify_jwt(token: &str) -> bool { token.len() > 8 }\npub fn rotate_key() {}\n",
        )
        .expect("rewrite jwt");
        tree.apply_deltas(
            root,
            &[("src/auth/jwt.rs".to_string(), FileMutationOp::Modify)],
        );

        assert_eq!(
            tree.nodes.get("src/billing").expect("billing").merkle_hash,
            billing_hash_before,
            "untouched sibling subtree Merkle hash must remain bit-identical"
        );
        assert_ne!(
            tree.nodes.get("src/auth").expect("auth").merkle_hash,
            auth_hash_before
        );
        assert_ne!(
            tree.nodes.get("").expect("root").merkle_hash,
            root_hash_before
        );

        // Verify progressive disclosure L0 <= L1 <= L2 and #Symbol fragment drilldown via VFS
        MerkleTierTree::invalidate_cache();
        let mut router = ContextVfsRouter::new(StableIdRegistry::new());
        router.register_mount(Arc::new(WorkspaceTierMount::new(root)));

        let l0 = router
            .read("mc://workspace/src/auth/jwt.rs", ContextTier::L0)
            .expect("l0")
            .expect("some");
        let l1 = router
            .read("mc://workspace/src/auth/jwt.rs", ContextTier::L1)
            .expect("l1")
            .expect("some");
        let frag = router
            .read("mc://workspace/src/auth/jwt.rs#rotate_key", ContextTier::L2)
            .expect("l2 frag")
            .expect("some");
        assert!(l0.content.contains("verify_jwt"));
        assert!(l1.content.contains("rotate_key"));
        assert!(frag.content.contains("pub fn rotate_key()"));
    }
}
