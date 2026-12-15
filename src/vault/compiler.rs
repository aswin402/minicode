//! Section-Level MMR Skill Compiler, Orthogonal Candidate Deduplicator, and ACE Per-Section
//! Utility Tracker.
//!
//! Replaces whole-body skill dumps and blind 1,200-char prefix truncation with a pure-Rust
//! information-theoretic compilation pipeline (zero hardcoding, zero regex, zero `/commands`):
//! 1. Splits candidate `SKILL.md` bodies into atomic `## Section` units via `pulldown-cmark`.
//! 2. Scores every section against the task query via multi-field BM25F × parent-skill prior ×
//!    per-section ACE Beta-Bernoulli utility posterior (`.minicode/vault/section_utility.json`).
//! 3. Selects a budget-bounded, non-redundant set of sections via **Maximal Marginal Relevance
//!    (MMR)** with TF-IDF cosine + Sørensen–Dice bigram overlap suppression, eliminating duplicate
//!    rules across overlapping skills (e.g. 11 overlapping frontend/anti-slop skills).
//! 4. Deduplicates runtime candidate slates for semantic orthogonality and computes task
//!    domain-spread entropy to mathematically gate single-agent vs multi-MiniPub execution.

use crate::context::search::lexical::{
    normalize_morph_stem, score_bm25f_batch, sorensen_dice_bigrams, tokenize_terms, Bm25FieldDoc,
};
use crate::vault::evaluator::overlap::split_markdown_sections;
use crate::vault::models::VaultSkill;
use crate::vault::ranking::{fnv1a64, RankedSkillCandidate};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// MMR relevance vs diversity trade-off ($\lambda = 0.72$ favors task fit while penalizing clones).
const MMR_LAMBDA: f64 = 0.72;
/// Hard semantic redundancy ceiling between any two selected skill sections.
const SECTION_COSINE_DUP_CUTOFF: f64 = 0.52;
const SECTION_BIGRAM_DUP_CUTOFF: f32 = 0.62;
/// Pairwise overlap threshold for keeping `candidate_slate` skills semantically orthogonal.
const SLATE_COSINE_OVERLAP_CUTOFF: f64 = 0.42;

/// ACE-style per-section execution utility record persisted in `.minicode/vault/section_utility.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SectionUtilityStats {
    pub helpful: u32,
    pub harmful: u32,
    pub invocations: u32,
    pub last_used_epoch: i64,
}

impl SectionUtilityStats {
    /// Smooth Beta-Bernoulli posterior utility in `(0.0, 1.0)`:
    /// `Beta(2, 1)` prior (`0.667`) rises smoothly on clean passes and drops sharply on failures.
    #[must_use]
    pub fn posterior_utility(&self) -> f64 {
        let h = self.helpful as f64;
        let b = self.harmful as f64;
        (2.0 + h) / (3.0 + h + 2.0 * b)
    }

    /// Continuous multiplicative ranking prior in `[0.65, 1.35]` (neutral ~1.12 on unseen section).
    #[must_use]
    pub fn rank_multiplier(&self) -> f64 {
        0.65 + 0.70 * self.posterior_utility()
    }

    #[must_use]
    pub fn is_harmful(&self) -> bool {
        self.invocations >= 3 && self.posterior_utility() < 0.40
    }
}

/// Persistent per-section ACE utility table mapping `"<skill>#<heading>" -> SectionUtilityStats`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SectionUtilityStore {
    pub sections: BTreeMap<String, SectionUtilityStats>,
}

impl SectionUtilityStore {
    #[must_use]
    pub fn store_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("vault")
            .join("section_utility.json")
    }

    #[must_use]
    pub fn load(workspace_root: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(Self::store_path(workspace_root)) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, workspace_root: &Path) -> std::io::Result<()> {
        let path = Self::store_path(workspace_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, payload)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    #[must_use]
    pub fn multiplier_for(&self, section_key: &str) -> f64 {
        self.sections
            .get(section_key)
            .map(SectionUtilityStats::rank_multiplier)
            .unwrap_or(1.0)
    }

    /// Records clean-pass (`helpful = true`) or verification-failure (`helpful = false`) feedback
    /// onto every compiled section active during the turn.
    pub fn record_outcome(&mut self, section_keys: &[String], helpful: bool) {
        let now = Utc::now().timestamp();
        for key in section_keys {
            if key.trim().is_empty() {
                continue;
            }
            let entry = self.sections.entry(key.clone()).or_default();
            entry.invocations = entry.invocations.saturating_add(1);
            entry.last_used_epoch = now;
            if helpful {
                entry.helpful = entry.helpful.saturating_add(1);
            } else {
                entry.harmful = entry.harmful.saturating_add(1);
            }
        }
    }

    /// Returns section keys whose empirical utility has degraded below the pruning threshold.
    #[must_use]
    pub fn degraded_sections(&self) -> Vec<(String, f64)> {
        let mut out: Vec<(String, f64)> = self
            .sections
            .iter()
            .filter(|(_, st)| st.is_harmful())
            .map(|(k, st)| (k.clone(), st.posterior_utility()))
            .collect();
        out.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        out
    }
}

/// Returns the workspace-scoped path storing section keys compiled into the latest turn prompt.
#[must_use]
pub fn last_compiled_sections_path(workspace_root: &Path) -> PathBuf {
    workspace_root
        .join(".minicode")
        .join("vault")
        .join("last_compiled_sections.json")
}

/// Persists the section keys compiled into the current turn's prompt atomically.
pub fn save_last_compiled_sections(workspace_root: &Path, section_keys: &[String]) {
    let path = last_compiled_sections_path(workspace_root);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(encoded) = serde_json::to_string(section_keys) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &encoded).is_ok() {
            let _ = fs::rename(&tmp, &path);
        } else {
            let _ = fs::write(&path, encoded);
        }
    }
}

/// Loads the section keys compiled into the most recent turn prompt, if present.
#[must_use]
pub fn load_last_compiled_sections(workspace_root: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(last_compiled_sections_path(workspace_root)) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Appends newly compiled mid-turn section keys (e.g. post-scaffold or post-plan) into
/// `last_compiled_sections.json` without clobbering Turn-1 compiled section attribution.
pub fn append_last_compiled_sections(workspace_root: &Path, extra_keys: &[String]) {
    if extra_keys.is_empty() {
        return;
    }
    let mut existing = load_last_compiled_sections(workspace_root);
    let mut changed = false;
    for key in extra_keys {
        if !key.trim().is_empty() && !existing.iter().any(|k| k.eq_ignore_ascii_case(key)) {
            existing.push(key.clone());
            changed = true;
        }
    }
    if changed {
        save_last_compiled_sections(workspace_root, &existing);
    }
}

/// One atomic `## Section` extracted from a `SKILL.md` document.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompiledSection {
    pub skill_name: String,
    pub skill_category: String,
    pub heading: String,
    pub section_key: String,
    pub body: String,
    pub relevance_score: f64,
    pub utility_prior: f64,
    pub estimated_tokens: usize,
}

/// Budget-bounded, MMR-deduplicated task skill brief compiled on the fly across candidate skills.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompiledSkillBrief {
    pub selected_sections: Vec<CompiledSection>,
    pub included_skills: Vec<String>,
    /// Compact `"skill#Heading"` pointers for relevant sections omitted due to budget.
    pub deferred_pointers: Vec<String>,
    pub suppressed_duplicates: usize,
    pub total_chars: usize,
    pub estimated_tokens: usize,
}

impl CompiledSkillBrief {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.selected_sections.is_empty()
    }

    /// Canonical keys of all selected sections (used for post-turn ACE utility attribution).
    #[must_use]
    pub fn section_keys(&self) -> Vec<String> {
        self.selected_sections
            .iter()
            .map(|s| s.section_key.clone())
            .collect()
    }

    /// Formats the compiled brief cleanly for prompt injection into the orchestrator or a MiniPub.
    #[must_use]
    pub fn format_block(&self, xml_tag: &str, heading_line: &str) -> String {
        if self.selected_sections.is_empty() {
            return String::new();
        }
        let mut out = format!("<{xml_tag}>\n{heading_line}");
        if self.suppressed_duplicates > 0 {
            let _ = writeln!(
                out,
                "  [Section Compiler: {} non-redundant sections from {} skills · {} overlapping duplicate sections suppressed · ~{} tok]",
                self.selected_sections.len(),
                self.included_skills.len(),
                self.suppressed_duplicates,
                self.estimated_tokens
            );
        } else {
            let _ = writeln!(
                out,
                "  [Section Compiler: {} sections from {} skills · ~{} tok]",
                self.selected_sections.len(),
                self.included_skills.len(),
                self.estimated_tokens
            );
        }

        for sec in &self.selected_sections {
            let _ = writeln!(
                out,
                "\n### [{} # {}] (cat: {} | score: {:.2})",
                sec.skill_name, sec.heading, sec.skill_category, sec.relevance_score
            );
            for line in sec.body.lines() {
                let t = line.trim();
                if !t.is_empty() && !t.starts_with("---") {
                    let _ = writeln!(out, "  {t}");
                }
            }
        }

        if !self.deferred_pointers.is_empty() {
            let _ = writeln!(
                out,
                "\n  Additional sections on demand (`vault_show(name=\"<skill>\", section=\"<heading>\")`): {}",
                self.deferred_pointers
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        let _ = write!(out, "</{xml_tag}>");
        out
    }
}

/// Connected cluster of semantically overlapping skills discovered via TF-IDF cosine graph BFS.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkillOverlapCluster {
    pub canonical_representative: String,
    pub members: Vec<String>,
    pub max_pairwise_cosine: f64,
    pub domain: String,
}

/// Domain-spread analysis quantifying whether a task is single-domain (1x single orchestrator)
/// or multi-domain (benefits from domain-isolated MiniPub specialist teams).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TaskDomainSpread {
    pub distinct_domains: Vec<String>,
    pub shannon_entropy: f64,
    pub recommends_specialist_team: bool,
    pub recommended_roles: Vec<String>,
}

struct SectionCandidate {
    skill_name: String,
    skill_category: String,
    heading: String,
    section_key: String,
    body: String,
    parent_rank: usize,
    stem_vec: HashMap<u64, f64>,
}

fn build_normalized_stem_vec(
    text: &str,
    df: &HashMap<u64, usize>,
    total_docs: usize,
) -> HashMap<u64, f64> {
    let mut tf: HashMap<u64, usize> = HashMap::new();
    for tok in tokenize_terms(text) {
        let stem = normalize_morph_stem(&tok);
        if stem.len() >= 2 {
            *tf.entry(fnv1a64(stem.as_bytes())).or_insert(0) += 1;
        }
    }
    let n = total_docs.max(1) as f64;
    let mut vec_map: HashMap<u64, f64> = HashMap::with_capacity(tf.len());
    let mut norm_sq = 0.0f64;
    for (h, count) in tf {
        let d = *df.get(&h).unwrap_or(&0) as f64;
        let idf = ((n + 1.0) / (d + 1.0)).ln() + 1.0;
        let w = (1.0 + (count as f64).ln()) * idf;
        norm_sq += w * w;
        vec_map.insert(h, w);
    }
    let norm = norm_sq.sqrt().max(1e-6);
    for val in vec_map.values_mut() {
        *val /= norm;
    }
    vec_map
}

fn cosine_sparse(a: &HashMap<u64, f64>, b: &HashMap<u64, f64>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut dot = 0.0f64;
    for (k, &v) in small {
        if let Some(&u) = large.get(k) {
            dot += v * u;
        }
    }
    dot.clamp(0.0, 1.0)
}

/// Core pure-Rust section-level MMR skill compiler & candidate orthogonality engine.
pub struct SkillCompiler;

impl SkillCompiler {
    /// Compiles a budget-bounded, non-redundant [`CompiledSkillBrief`] from candidate `skills`
    /// tailored to `query` via BM25F + ACE Beta-Bernoulli utility + Maximal Marginal Relevance.
    #[must_use]
    pub fn compile_brief(
        workspace_root: &Path,
        skills: &[VaultSkill],
        query: &str,
        max_chars: usize,
        max_sections: usize,
        utility_opt: Option<&SectionUtilityStore>,
    ) -> CompiledSkillBrief {
        if skills.is_empty() || max_chars == 0 || max_sections == 0 {
            return CompiledSkillBrief::default();
        }

        // 1. Parse all skills into atomic `## Section` units via `pulldown-cmark`
        let mut raw_sections: Vec<(String, String, String, String, usize)> = Vec::new();
        for (skill_rank, skill) in skills.iter().enumerate() {
            let rendered = skill.render_instructions(workspace_root);
            let trimmed = rendered.trim();
            if trimmed.is_empty() {
                continue;
            }
            for sec in split_markdown_sections(trimmed) {
                let body = if sec.body.trim().is_empty() {
                    sec.raw_block.trim().to_string()
                } else {
                    sec.body.trim().to_string()
                };
                if body.chars().count() < 24 {
                    continue;
                }
                raw_sections.push((
                    skill.name.clone(),
                    skill.category().to_string(),
                    sec.heading,
                    body,
                    skill_rank,
                ));
            }
        }
        if raw_sections.is_empty() {
            return CompiledSkillBrief::default();
        }

        // 2. Compute document frequency across all extracted sections for TF-IDF cosine MMR
        let mut df: HashMap<u64, usize> = HashMap::new();
        for (_, _, heading, body, _) in &raw_sections {
            let mut seen = BTreeSet::new();
            for tok in tokenize_terms(heading)
                .into_iter()
                .chain(tokenize_terms(body))
            {
                let stem = normalize_morph_stem(&tok);
                if stem.len() >= 2 {
                    seen.insert(fnv1a64(stem.as_bytes()));
                }
            }
            for h in seen {
                *df.entry(h).or_insert(0) += 1;
            }
        }

        let total_secs = raw_sections.len();
        let candidates: Vec<SectionCandidate> = raw_sections
            .into_iter()
            .map(|(skill_name, skill_category, heading, body, parent_rank)| {
                let section_key = format!("{}#{}", skill_name.to_ascii_lowercase(), heading);
                let combined = format!("{heading} {body}");
                let stem_vec = build_normalized_stem_vec(&combined, &df, total_secs);
                SectionCandidate {
                    skill_name,
                    skill_category,
                    heading,
                    section_key,
                    body,
                    parent_rank,
                    stem_vec,
                }
            })
            .collect();

        // 3. Score every section via multi-field BM25F × parent-skill rank prior × ACE utility prior
        let field_vecs: Vec<[(&str, f32); 3]> = candidates
            .iter()
            .map(|c| {
                [
                    (c.heading.as_str(), 3.2),
                    (c.body.as_str(), 1.8),
                    (c.skill_name.as_str(), 1.4),
                ]
            })
            .collect();
        let docs: Vec<Bm25FieldDoc<'_>> = field_vecs
            .iter()
            .map(|f| Bm25FieldDoc {
                fields: f.as_slice(),
            })
            .collect();
        let bm25_scores = if query.trim().is_empty() {
            vec![1.0f32; candidates.len()]
        } else {
            let mut scores = score_bm25f_batch(query, &docs);
            let q_lower = query.to_ascii_lowercase();
            // Boost exact bracketed member-slug tags (`## Heading [member-slug]`) when the user
            // explicitly names that absorbed specialty in the prompt.
            for (c, score) in candidates.iter().zip(scores.iter_mut()) {
                if let Some(open) = c.heading.rfind('[') {
                    if let Some(close) = c.heading[open + 1..].find(']') {
                        let tag = c.heading[open + 1..open + 1 + close]
                            .trim()
                            .to_ascii_lowercase();
                        if tag.len() >= 3
                            && (q_lower.contains(&tag) || q_lower.contains(&tag.replace('-', " ")))
                        {
                            *score += 4.5;
                        }
                    }
                }
            }
            scores
        };

        let max_bm25 = bm25_scores.iter().copied().fold(0.0f32, f32::max);
        let has_lexical_hits = !query.trim().is_empty() && max_bm25 > 0.0;

        let raw_rel: Vec<(f64, f64)> = candidates
            .iter()
            .zip(bm25_scores)
            .map(|(c, bm25)| {
                let parent_prior = 1.0 / (1.0 + 0.14 * (c.parent_rank as f64));
                let util_prior = utility_opt
                    .map(|u| u.multiplier_for(&c.section_key))
                    .unwrap_or(1.0);
                // Relevance-knee hygiene: once at least one section matches the query lexically
                // (`has_lexical_hits`), zero-hit sibling sections receive `0.0` so merged canonical
                // skills NEVER pad the prompt with unrelated sections just to fill the budget.
                // When no section matched lexically (e.g. explicit `load_skills` with an empty or
                // generic query), preserve a smooth lead-section fallback.
                let base_signal = if bm25 > 0.0 {
                    (bm25 as f64) + 0.25 * parent_prior
                } else if has_lexical_hits {
                    0.0
                } else {
                    0.20 * parent_prior
                };
                (base_signal * parent_prior * util_prior, util_prior)
            })
            .collect();

        let max_rel = raw_rel
            .iter()
            .map(|(r, _)| *r)
            .fold(0.0f64, f64::max)
            .max(1e-6);

        // 4. Greedy Maximal Marginal Relevance (MMR) selection with hard redundancy suppression
        //    and relevance-knee cutoff (prevents weak tail sections from diluting prompt focus).
        const TAIL_REL_KNEE: f64 = 0.25;
        let mut chosen_indices: Vec<usize> = Vec::new();
        let mut remaining: Vec<usize> = (0..candidates.len())
            .filter(|&i| !has_lexical_hits || raw_rel[i].0 > 0.0)
            .collect();
        let mut suppressed_duplicates = 0usize;
        let mut chars_used = 0usize;
        let mut deferred_pointers = Vec::new();

        while !remaining.is_empty() && chosen_indices.len() < max_sections {
            let mut best_pos: Option<usize> = None;
            let mut best_mmr = f64::NEG_INFINITY;
            let mut dup_positions: Vec<usize> = Vec::new();

            for (pos, &idx) in remaining.iter().enumerate() {
                let norm_rel = raw_rel[idx].0 / max_rel;
                if has_lexical_hits && !chosen_indices.is_empty() && norm_rel < TAIL_REL_KNEE {
                    continue;
                }
                let max_sim = chosen_indices
                    .iter()
                    .map(|&sel_idx| {
                        let cos =
                            cosine_sparse(&candidates[idx].stem_vec, &candidates[sel_idx].stem_vec);
                        let bg =
                            sorensen_dice_bigrams(&candidates[idx].body, &candidates[sel_idx].body)
                                as f64;
                        cos.max(bg)
                    })
                    .fold(0.0f64, f64::max);

                let is_dup = !chosen_indices.is_empty()
                    && (chosen_indices.iter().any(|&sel_idx| {
                        cosine_sparse(&candidates[idx].stem_vec, &candidates[sel_idx].stem_vec)
                            >= SECTION_COSINE_DUP_CUTOFF
                            || sorensen_dice_bigrams(
                                &candidates[idx].body,
                                &candidates[sel_idx].body,
                            ) >= SECTION_BIGRAM_DUP_CUTOFF
                    }));
                if is_dup {
                    dup_positions.push(pos);
                    continue;
                }

                let mmr = MMR_LAMBDA * norm_rel - (1.0 - MMR_LAMBDA) * max_sim;
                if mmr > best_mmr {
                    best_mmr = mmr;
                    best_pos = Some(pos);
                }
            }

            // Remove all detected redundant clones in descending position order
            if !dup_positions.is_empty() {
                suppressed_duplicates += dup_positions.len();
                for &p in dup_positions.iter().rev() {
                    remaining.remove(p);
                }
                // Recompute best_pos cleanly on the next iteration if indices shifted
                continue;
            }

            let Some(pos) = best_pos else {
                break;
            };
            let idx = remaining.remove(pos);
            let cand = &candidates[idx];
            let sec_chars = cand.body.len() + cand.heading.len() + 32;

            if chars_used + sec_chars > max_chars {
                if chosen_indices.is_empty() {
                    // Never return empty when the very first top section exceeds budget; trim cleanly once.
                    chosen_indices.push(idx);
                    chars_used = max_chars;
                } else {
                    deferred_pointers.push(format!("{}#{}", cand.skill_name, cand.heading));
                }
                continue;
            }

            chosen_indices.push(idx);
            chars_used += sec_chars;
        }

        // Capture a few extra high-relevance omitted section pointers for progressive drilldown
        remaining.sort_by(|&a, &b| {
            raw_rel[b]
                .0
                .partial_cmp(&raw_rel[a].0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for idx in remaining.into_iter().take(6) {
            if raw_rel[idx].0 > 0.15 * max_rel {
                let c = &candidates[idx];
                let ptr = format!("{}#{}", c.skill_name, c.heading);
                if !deferred_pointers.contains(&ptr) {
                    deferred_pointers.push(ptr);
                }
            }
        }

        let mut selected_sections = Vec::with_capacity(chosen_indices.len());
        let mut included_set = BTreeSet::new();
        let mut final_chars = 0usize;

        for idx in chosen_indices {
            let c = &candidates[idx];
            let body = if c.body.len() > max_chars && selected_sections.is_empty() {
                let cut = c.body.floor_char_boundary(max_chars.saturating_sub(40));
                format!("{}…", &c.body[..cut])
            } else {
                c.body.clone()
            };
            final_chars += body.len();
            included_set.insert(c.skill_name.clone());
            selected_sections.push(CompiledSection {
                skill_name: c.skill_name.clone(),
                skill_category: c.skill_category.clone(),
                heading: c.heading.clone(),
                section_key: c.section_key.clone(),
                estimated_tokens: body.len().div_ceil(4).max(1),
                body,
                relevance_score: raw_rel[idx].0,
                utility_prior: raw_rel[idx].1,
            });
        }

        CompiledSkillBrief {
            selected_sections,
            included_skills: included_set.into_iter().collect(),
            deferred_pointers,
            suppressed_duplicates,
            total_chars: final_chars,
            estimated_tokens: final_chars.div_ceil(4),
        }
    }

    /// Filters a ranked `candidate_slate` via pairwise TF-IDF cosine orthogonality so near-identical
    /// overlapping skills (e.g. multiple anti-slop frontend skills) cannot monopolize the slate.
    #[must_use]
    pub fn deduplicate_candidate_slate(
        candidates: Vec<RankedSkillCandidate>,
        max_keep: usize,
    ) -> Vec<RankedSkillCandidate> {
        if candidates.len() <= 1 || max_keep == 0 {
            return candidates.into_iter().take(max_keep).collect();
        }

        let previews: Vec<String> = candidates
            .iter()
            .map(|c| {
                let head: String = c.skill.instructions.chars().take(1_000).collect();
                format!("{} {} {}", c.skill.name, c.skill.description, head)
            })
            .collect();

        let mut df: HashMap<u64, usize> = HashMap::new();
        for text in &previews {
            let mut seen = BTreeSet::new();
            for tok in tokenize_terms(text) {
                let stem = normalize_morph_stem(&tok);
                if stem.len() >= 2 {
                    seen.insert(fnv1a64(stem.as_bytes()));
                }
            }
            for h in seen {
                *df.entry(h).or_insert(0) += 1;
            }
        }
        let n = previews.len();
        let vecs: Vec<HashMap<u64, f64>> = previews
            .iter()
            .map(|p| build_normalized_stem_vec(p, &df, n))
            .collect();

        let mut kept_indices: Vec<usize> = Vec::with_capacity(max_keep);
        for idx in 0..candidates.len() {
            if kept_indices.len() >= max_keep {
                break;
            }
            let overlaps = kept_indices
                .iter()
                .any(|&k| cosine_sparse(&vecs[idx], &vecs[k]) >= SLATE_COSINE_OVERLAP_CUTOFF);
            if !overlaps {
                kept_indices.push(idx);
            }
        }

        kept_indices
            .into_iter()
            .map(|i| candidates[i].clone())
            .collect()
    }

    /// Selects one exact or BM25F-best heading section from `skill` for `vault_show(section=...)`.
    #[must_use]
    pub fn select_section_from_skill(
        workspace_root: &Path,
        skill: &VaultSkill,
        section_query: &str,
    ) -> Option<(String, String)> {
        let q = section_query.trim();
        if q.is_empty() {
            return None;
        }
        let rendered = skill.render_instructions(workspace_root);
        let sections = split_markdown_sections(&rendered);
        if sections.is_empty() {
            return None;
        }

        let q_lower = q.to_ascii_lowercase();
        if let Some(exact) = sections
            .iter()
            .find(|s| s.heading.to_ascii_lowercase() == q_lower)
            .or_else(|| {
                sections
                    .iter()
                    .find(|s| s.heading.to_ascii_lowercase().contains(&q_lower))
            })
        {
            return Some((exact.heading.clone(), exact.raw_block.clone()));
        }

        let field_vecs: Vec<[(&str, f32); 2]> = sections
            .iter()
            .map(|s| [(s.heading.as_str(), 3.5), (s.body.as_str(), 1.0)])
            .collect();
        let docs: Vec<Bm25FieldDoc<'_>> = field_vecs
            .iter()
            .map(|f| Bm25FieldDoc {
                fields: f.as_slice(),
            })
            .collect();
        let scores = score_bm25f_batch(q, &docs);
        scores
            .into_iter()
            .enumerate()
            .filter(|(_, s)| *s > 0.0)
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(idx, _)| {
                (
                    sections[idx].heading.clone(),
                    sections[idx].raw_block.clone(),
                )
            })
    }

    /// Computes Shannon domain-spread entropy across matched skills to mathematically decide when
    /// a task spans 2+ orthogonal domains (justifying domain-isolated MiniPub teams) vs staying
    /// single-agent (1x token cost).
    #[must_use]
    pub fn compute_domain_spread(skills: &[VaultSkill]) -> TaskDomainSpread {
        if skills.is_empty() {
            return TaskDomainSpread::default();
        }
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for skill in skills {
            let domain = skill.domain_family();
            // Exclude cross-cutting process/communication skills (`workflow`, `general`) from
            // execution-domain entropy so e.g. `frontend-design` + `caveman` never triggers a
            // false multi-domain MiniPub team fan-out.
            if matches!(domain, "workflow" | "general") {
                continue;
            }
            *counts.entry(domain.to_string()).or_insert(0) += 1;
        }
        if counts.is_empty() {
            return TaskDomainSpread::default();
        }
        let total: f64 = counts.values().sum::<usize>() as f64;
        let entropy: f64 = counts
            .values()
            .map(|&c| {
                let p = (c as f64) / total;
                if p > 0.0 {
                    -p * p.log2()
                } else {
                    0.0
                }
            })
            .sum();

        let distinct_domains: Vec<String> = counts.keys().cloned().collect();
        let recommends_specialist_team = distinct_domains.len() >= 2 && entropy >= 0.85;
        let recommended_roles: Vec<String> = distinct_domains
            .iter()
            .filter_map(|d| domain_to_minipub_role(d).map(String::from))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        TaskDomainSpread {
            distinct_domains,
            shannon_entropy: entropy,
            recommends_specialist_team,
            recommended_roles,
        }
    }

    /// Discovers connected clusters of overlapping skills across any catalog via TF-IDF cosine
    /// graph BFS (zero hardcoded cluster names), picking the richest skill as canonical anchor.
    #[must_use]
    pub fn detect_overlap_clusters(
        skills: &[VaultSkill],
        cosine_threshold: f64,
    ) -> Vec<SkillOverlapCluster> {
        let n = skills.len();
        if n < 2 {
            return Vec::new();
        }
        let previews: Vec<String> = skills
            .iter()
            .map(|s| {
                let head: String = s.instructions.chars().take(1_200).collect();
                format!(
                    "{} {} {} {}",
                    s.name,
                    s.description,
                    s.frontmatter.triggers.join(" "),
                    head
                )
            })
            .collect();

        let mut df: HashMap<u64, usize> = HashMap::new();
        for text in &previews {
            let mut seen = BTreeSet::new();
            for tok in tokenize_terms(text) {
                let stem = normalize_morph_stem(&tok);
                if stem.len() >= 2 {
                    seen.insert(fnv1a64(stem.as_bytes()));
                }
            }
            for h in seen {
                *df.entry(h).or_insert(0) += 1;
            }
        }
        let vecs: Vec<HashMap<u64, f64>> = previews
            .iter()
            .map(|p| build_normalized_stem_vec(p, &df, n))
            .collect();

        let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for i in 0..n {
            for j in (i + 1)..n {
                let sim = cosine_sparse(&vecs[i], &vecs[j]);
                if sim >= cosine_threshold {
                    adj[i].push((j, sim));
                    adj[j].push((i, sim));
                }
            }
        }

        let mut visited = vec![false; n];
        let mut clusters = Vec::new();
        for start in 0..n {
            if visited[start] || adj[start].is_empty() {
                continue;
            }
            let mut queue = std::collections::VecDeque::new();
            let mut comp = Vec::new();
            let mut max_sim = 0.0f64;
            visited[start] = true;
            queue.push_back(start);

            while let Some(u) = queue.pop_front() {
                comp.push(u);
                for &(v, sim) in &adj[u] {
                    if sim > max_sim {
                        max_sim = sim;
                    }
                    if !visited[v] {
                        visited[v] = true;
                        queue.push_back(v);
                    }
                }
            }

            if comp.len() >= 2 {
                let rep_idx = *comp
                    .iter()
                    .max_by_key(|&&i| (adj[i].len(), skills[i].instructions.len()))
                    .unwrap_or(&comp[0]);
                let mut members: Vec<String> =
                    comp.iter().map(|&i| skills[i].name.clone()).collect();
                members.sort();
                clusters.push(SkillOverlapCluster {
                    canonical_representative: skills[rep_idx].name.clone(),
                    members,
                    max_pairwise_cosine: max_sim,
                    domain: skills[rep_idx].domain_family().to_string(),
                });
            }
        }

        clusters.sort_by(|a, b| {
            b.members.len().cmp(&a.members.len()).then_with(|| {
                b.max_pairwise_cosine
                    .partial_cmp(&a.max_pairwise_cosine)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        clusters
    }

    /// Algorithmically merges a family of related skills into ONE clean, section-structured
    /// canonical `VaultSkill`, deduplicating overlapping `## Sections` via TF-IDF cosine +
    /// Sørensen–Dice bigram overlap while preserving every member's unique sections and producing
    /// an exact `alias -> section_heading` routing table.
    #[must_use]
    pub fn merge_skill_family(
        spec: &CanonicalFamilySpec<'_>,
        members: &[VaultSkill],
    ) -> Option<MergedSkillFamily> {
        if members.is_empty() {
            return None;
        }

        let primary = &members[0];
        let canonical_lower = spec.canonical_name.trim().to_ascii_lowercase();

        // 1. Collect all atomic sections across all family members
        struct RawMemberSection {
            member_slug: String,
            heading: String,
            body: String,
            member_allowed_tools: Vec<String>,
        }

        let mut raw_sections: Vec<RawMemberSection> = Vec::new();
        for (member_idx, member) in members.iter().enumerate() {
            let is_primary = member_idx == 0;
            let member_slug = member.name.trim().to_ascii_lowercase();
            let member_tools = member.frontmatter.allowed_tools.clone();
            let parsed = split_markdown_sections(&member.instructions);
            if parsed.is_empty() {
                let body = member.instructions.trim().to_string();
                if !body.is_empty() {
                    let heading = if is_primary {
                        "Overview".to_string()
                    } else {
                        format!("{} [{}]", member.name, member_slug)
                    };
                    raw_sections.push(RawMemberSection {
                        member_slug,
                        heading,
                        body,
                        member_allowed_tools: member_tools,
                    });
                }
            } else {
                for sec in parsed {
                    let body = sec.body.trim().to_string();
                    if body.len() < 12 {
                        continue;
                    }
                    let clean_h = sec.heading.trim();
                    let heading = if is_primary && member_slug == canonical_lower {
                        if clean_h.is_empty() || clean_h.eq_ignore_ascii_case("Overview") {
                            format!("{} — Overview", member.name)
                        } else {
                            clean_h.to_string()
                        }
                    } else if clean_h.is_empty() {
                        format!("{} [{}]", member.name, member_slug)
                    } else {
                        format!("{} [{}]", clean_h, member_slug)
                    };
                    raw_sections.push(RawMemberSection {
                        member_slug: member_slug.clone(),
                        heading,
                        body,
                        member_allowed_tools: member_tools.clone(),
                    });
                }
            }
        }

        if raw_sections.is_empty() {
            return None;
        }

        // 2. Build corpus TF-IDF vectors over all family sections for algorithmic deduplication
        let n = raw_sections.len();
        let mut df: HashMap<u64, usize> = HashMap::new();
        for s in &raw_sections {
            let mut seen = BTreeSet::new();
            for tok in tokenize_terms(&s.body) {
                let stem = normalize_morph_stem(&tok);
                if stem.len() >= 2 {
                    seen.insert(fnv1a64(stem.as_bytes()));
                }
            }
            for h in seen {
                *df.entry(h).or_insert(0) += 1;
            }
        }
        let vecs: Vec<HashMap<u64, f64>> = raw_sections
            .iter()
            .map(|s| build_normalized_stem_vec(&s.body, &df, n))
            .collect();

        // 3. Deduplicate clone/boilerplate sections while guaranteeing every absorbed member
        //    retains at least one anchor heading for alias -> section lookup.
        let mut kept_indices: Vec<usize> = Vec::new();
        let mut kept_member_counts: HashMap<String, usize> = HashMap::new();
        let mut alias_sections: BTreeMap<String, String> = BTreeMap::new();
        let mut duplicate_sections_merged = 0usize;

        for idx in 0..raw_sections.len() {
            let cand = &raw_sections[idx];
            let member_already_represented = kept_member_counts
                .get(&cand.member_slug)
                .copied()
                .unwrap_or(0)
                > 0;

            let mut dup_of: Option<usize> = None;
            for &k_idx in &kept_indices {
                let cos = cosine_sparse(&vecs[idx], &vecs[k_idx]);
                if cos >= SECTION_COSINE_DUP_CUTOFF
                    || sorensen_dice_bigrams(&cand.body, &raw_sections[k_idx].body)
                        >= SECTION_BIGRAM_DUP_CUTOFF
                {
                    dup_of = Some(k_idx);
                    break;
                }
            }

            if let Some(existing_idx) = dup_of {
                if cand.member_slug != canonical_lower
                    && !alias_sections.contains_key(&cand.member_slug)
                {
                    alias_sections.insert(
                        cand.member_slug.clone(),
                        raw_sections[existing_idx].heading.clone(),
                    );
                }
                if member_already_represented
                    || cosine_sparse(&vecs[idx], &vecs[existing_idx]) >= 0.72
                {
                    duplicate_sections_merged += 1;
                    continue;
                }
            }

            kept_indices.push(idx);
            *kept_member_counts
                .entry(cand.member_slug.clone())
                .or_insert(0) += 1;
            if cand.member_slug != canonical_lower
                && !alias_sections.contains_key(&cand.member_slug)
            {
                alias_sections.insert(cand.member_slug.clone(), cand.heading.clone());
            }
        }

        // Also map member-declared aliases (e.g. `draw-icons`, `add-ui`, `shadcn-theme`) directly
        // to the exact kept section mentioning them, or fall back to their parent member's anchor.
        for member in members {
            let m_slug = member.name.trim().to_ascii_lowercase();
            let member_anchor = alias_sections.get(&m_slug).cloned();
            for alias in &member.frontmatter.aliases {
                let al = alias.trim().to_ascii_lowercase();
                if al.is_empty() || al == canonical_lower || alias_sections.contains_key(&al) {
                    continue;
                }
                let direct_heading = kept_indices
                    .iter()
                    .map(|&i| &raw_sections[i])
                    .find(|s| {
                        s.member_slug == m_slug && s.heading.to_ascii_lowercase().contains(&al)
                    })
                    .map(|s| s.heading.clone());
                if let Some(h) = direct_heading.or_else(|| member_anchor.clone()) {
                    alias_sections.insert(al, h);
                }
            }
        }

        // 4. Assemble clean section-structured markdown body & per-section allowed_tools map
        let mut merged_body = String::new();
        let mut section_allowed_tools: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let _ = writeln!(merged_body, "# {}\n", spec.canonical_name);
        let _ = writeln!(merged_body, "{}\n", spec.description.trim());
        for &idx in &kept_indices {
            let sec = &raw_sections[idx];
            let _ = writeln!(merged_body, "## {}\n", sec.heading);
            let _ = writeln!(merged_body, "{}\n", sec.body.trim());
            if !sec.member_allowed_tools.is_empty() {
                let entry = section_allowed_tools
                    .entry(sec.heading.clone())
                    .or_default();
                for tool in &sec.member_allowed_tools {
                    let trimmed = tool.trim();
                    if !trimmed.is_empty()
                        && !entry
                            .iter()
                            .any(|existing| existing.eq_ignore_ascii_case(trimmed))
                    {
                        entry.push(trimmed.to_string());
                    }
                }
            }
        }

        // 5. Merge metadata cleanly across all members
        let mut triggers: Vec<String> = Vec::new();
        let mut aliases: Vec<String> = Vec::new();
        let mut globs: Vec<String> = Vec::new();
        let mut allowed_tools: Vec<String> = Vec::new();
        let mut after_tools: Vec<String> = Vec::new();
        let mut enrichments: Vec<String> = Vec::new();

        let push_unique = |vec: &mut Vec<String>, val: &str| {
            let trimmed = val.trim();
            if !trimmed.is_empty() && !vec.iter().any(|x| x.eq_ignore_ascii_case(trimmed)) {
                vec.push(trimmed.to_string());
            }
        };

        for member in members {
            let m_slug = member.name.trim().to_ascii_lowercase();
            if m_slug != canonical_lower {
                push_unique(&mut aliases, &m_slug);
                push_unique(&mut triggers, &m_slug);
            }
            for a in &member.frontmatter.aliases {
                let al = a.trim().to_ascii_lowercase();
                if al != canonical_lower {
                    push_unique(&mut aliases, &al);
                    push_unique(&mut triggers, &al);
                }
            }
            for t in &member.frontmatter.triggers {
                push_unique(&mut triggers, t);
            }
            for g in &member.frontmatter.globs {
                push_unique(&mut globs, g);
            }
            for tool in &member.frontmatter.allowed_tools {
                push_unique(&mut allowed_tools, tool);
            }
            for tool in &member.frontmatter.after_tools {
                push_unique(&mut after_tools, tool);
            }
            for e in &member.frontmatter.enrichments {
                push_unique(&mut enrichments, e);
            }
        }

        let when_repo_state = if members
            .iter()
            .all(|m| !m.frontmatter.when_repo_state.is_empty())
        {
            let mut merged = Vec::new();
            for m in members {
                for s in &m.frontmatter.when_repo_state {
                    push_unique(&mut merged, s);
                }
            }
            merged
        } else {
            Vec::new()
        };
        let requires_tools = if members
            .iter()
            .all(|m| !m.frontmatter.requires_tools.is_empty())
        {
            primary.frontmatter.requires_tools.clone()
        } else {
            Vec::new()
        };
        let fallback_for_tools = if members
            .iter()
            .all(|m| !m.frontmatter.fallback_for_tools.is_empty())
        {
            primary.frontmatter.fallback_for_tools.clone()
        } else {
            Vec::new()
        };
        let context = if members
            .iter()
            .all(|m| m.frontmatter.context_mode() == crate::vault::models::SkillContextMode::Fork)
        {
            primary.frontmatter.context.clone()
        } else {
            None
        };
        let agent = if context.is_some() {
            primary.frontmatter.agent.clone()
        } else {
            None
        };

        let fm = crate::vault::models::SkillFrontmatter {
            name: canonical_lower.clone(),
            description: spec.description.trim().to_string(),
            version: primary.frontmatter.version.clone(),
            author: primary
                .frontmatter
                .author
                .clone()
                .or_else(|| Some("minicode".to_string())),
            category: Some(spec.category.to_string()),
            domain: Some(spec.domain.to_string()),
            kind: Some(
                spec.kind_override
                    .unwrap_or_else(|| primary.kind().as_str())
                    .to_string(),
            ),
            aliases,
            section_allowed_tools,
            globs,
            triggers,
            always_apply: primary.frontmatter.always_apply,
            allowed_tools,
            when_repo_state,
            after_tools,
            requires_tools,
            fallback_for_tools,
            enrichments,
            context,
            agent,
        };
        let instructions = merged_body.trim().to_string();
        let raw_content = crate::vault::models::format_skill_markdown(&fm, &instructions);
        let skill = VaultSkill {
            name: canonical_lower,
            description: fm.description.clone(),
            scope: primary.scope,
            frontmatter: fm,
            instructions,
            raw_content,
            path: primary.path.clone(),
            is_active_in_project: members.iter().any(|m| m.is_active_in_project),
        };

        Some(MergedSkillFamily {
            skill,
            alias_sections: alias_sections.into_iter().collect(),
            sections_kept: kept_indices.len(),
            duplicate_sections_merged,
        })
    }
}

/// Specification for consolidating a family of overlapping skills into one canonical skill.
#[derive(Debug, Clone, Copy)]
pub struct CanonicalFamilySpec<'a> {
    pub canonical_name: &'a str,
    pub domain: &'a str,
    pub category: &'a str,
    pub description: &'a str,
    pub kind_override: Option<&'a str>,
}

/// Output of [`SkillCompiler::merge_skill_family`] including the deduplicated canonical skill and
/// exact `alias -> section_heading` routing map.
#[derive(Debug, Clone)]
pub struct MergedSkillFamily {
    pub skill: VaultSkill,
    pub alias_sections: Vec<(String, String)>,
    pub sections_kept: usize,
    pub duplicate_sections_merged: usize,
}

/// The 12 canonical orthogonal engineering domains covering the entire MiniVault catalog with
/// zero catch-all buckets and zero unmapped `"general"` leaks.
pub const CANONICAL_DOMAINS: [&str; 12] = [
    "frontend",
    "motion-creative",
    "mobile",
    "backend",
    "data-ml",
    "testing",
    "security",
    "devops",
    "browser-web",
    "architecture",
    "docs",
    "workflow",
];

/// Maps fine-grained vault categories to the 12 canonical orthogonal engineering domain families.
#[must_use]
pub fn canonical_domain_family(category: &str) -> &'static str {
    match category.trim().to_ascii_lowercase().as_str() {
        "frontend" | "ui-styling" | "design" => "frontend",
        "motion-creative" | "creative" | "motion" | "video" | "animation" => "motion-creative",
        "mobile" | "ios" | "android" | "flutter" => "mobile",
        "backend" | "api" | "api-architecture" | "database" | "systems" | "runtime"
        | "language" | "rust" | "python" => "backend",
        "data-ml" | "ai" | "ml" | "llm" => "data-ml",
        "testing" | "frontend-e2e" | "quality" | "quality-review" | "debugging" => "testing",
        "security" | "audit" => "security",
        "devops" | "cloud" | "infra" | "infrastructure" | "git" => "devops",
        "browser-web" | "browser" => "browser-web",
        "architecture" | "planning" => "architecture",
        "docs" | "documentation" | "writing" => "docs",
        "workflow" | "orchestrator" | "efficiency" => "workflow",
        _ => "general",
    }
}

/// Maps a canonical skill domain to its default `MiniPub` specialist role slug.
#[must_use]
pub fn domain_to_minipub_role(domain: &str) -> Option<&'static str> {
    match domain {
        "frontend" | "mobile" => Some("frontend"),
        "motion-creative" => Some("designer"),
        "backend" | "data-ml" => Some("backend"),
        "security" => Some("security"),
        "testing" => Some("tester"),
        "devops" => Some("coder"),
        "browser-web" => Some("scout"),
        "docs" => Some("content_writer"),
        "architecture" | "workflow" => Some("architect"),
        _ => None,
    }
}

/// Returns `true` when a skill's canonical domain is compatible with a `MiniPub` role's domain
/// family (e.g., `frontend` workers accept `frontend`, `motion-creative`, and `mobile`, while
/// staying isolated from `backend`, `data-ml`, `devops`, and `security`).
#[must_use]
pub fn domain_matches_role_family(skill_domain: &str, role_domain: &str) -> bool {
    if role_domain == "general" || skill_domain == "general" {
        return true;
    }
    match role_domain {
        "frontend" => matches!(skill_domain, "frontend" | "motion-creative" | "mobile"),
        "backend" => matches!(skill_domain, "backend" | "data-ml"),
        "architecture" => matches!(skill_domain, "architecture" | "workflow" | "docs"),
        other => skill_domain == other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::models::{SkillFrontmatter, SkillScope};

    fn make_skill(name: &str, category: &str, desc: &str, instructions: &str) -> VaultSkill {
        VaultSkill {
            name: name.to_string(),
            description: desc.to_string(),
            scope: SkillScope::Builtin,
            frontmatter: SkillFrontmatter {
                name: name.to_string(),
                description: desc.to_string(),
                category: Some(category.to_string()),
                ..Default::default()
            },
            instructions: instructions.to_string(),
            raw_content: instructions.to_string(),
            path: None,
            is_active_in_project: true,
        }
    }

    #[test]
    fn test_mmr_compiler_suppresses_overlapping_frontend_sections_and_keeps_unique_rules() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let s1 = make_skill(
            "frontend-design",
            "ui-styling",
            "High-craft frontend visual design",
            "## Typography Hierarchy\nUse bold display headings with tight tracking and clear visual contrast scale across sections.\n\n## Motion Curves\nUse spring physics with natural deceleration and avoid linear easing transitions on interactive panels.\n",
        );
        let s2 = make_skill(
            "design-taste-frontend",
            "ui-styling",
            "Frontend design taste rules",
            "## Typography Rules\nUse bold display headings with tight tracking and clear visual contrast scale across sections.\n\n## Accessibility Contrast\nEnforce WCAG AA 4.5:1 foreground contrast ratios and visible focus rings on every interactive control.\n",
        );

        let brief = SkillCompiler::compile_brief(
            tmp.path(),
            &[s1, s2],
            "typography visual hierarchy accessibility contrast focus rings",
            2_500,
            6,
            None,
        );

        assert!(
            brief.suppressed_duplicates >= 1,
            "duplicate typography section across overlapping skills must be suppressed"
        );
        let headings: Vec<&str> = brief
            .selected_sections
            .iter()
            .map(|s| s.heading.as_str())
            .collect();
        assert!(headings.iter().any(|h| h.contains("Typography")));
        assert!(headings.iter().any(|h| h.contains("Accessibility")));
    }

    #[test]
    fn test_section_utility_beta_posterior_boosts_helpful_and_flags_harmful() {
        let mut store = SectionUtilityStore::default();
        store.record_outcome(&["ui#good".into()], true);
        store.record_outcome(&["ui#good".into()], true);
        store.record_outcome(&["ui#good".into()], true);

        for _ in 0..4 {
            store.record_outcome(&["ui#bad".into()], false);
        }

        assert!(store.multiplier_for("ui#good") > store.multiplier_for("ui#bad"));
        let degraded = store.degraded_sections();
        assert_eq!(degraded.len(), 1);
        assert_eq!(degraded[0].0, "ui#bad");
    }

    #[test]
    fn test_domain_spread_gates_single_domain_vs_multi_domain_specialist_teams() {
        let ui1 = make_skill(
            "s1",
            "frontend",
            "react",
            "## UI\nBuild components cleanly.",
        );
        let ui2 = make_skill(
            "s2",
            "ui-styling",
            "css",
            "## CSS\nUse semantic design tokens.",
        );
        let single = SkillCompiler::compute_domain_spread(&[ui1.clone(), ui2]);
        assert!(!single.recommends_specialist_team);
        assert_eq!(single.distinct_domains, vec!["frontend"]);

        let api = make_skill(
            "s3",
            "backend",
            "sql",
            "## API\nValidate payloads atomically.",
        );
        let sec = make_skill("s4", "security", "auth", "## Auth\nVerify JWT signatures.");
        let multi = SkillCompiler::compute_domain_spread(&[ui1, api, sec]);
        assert!(multi.recommends_specialist_team);
        assert!(multi.recommended_roles.contains(&"frontend".to_string()));
        assert!(multi.recommended_roles.contains(&"backend".to_string()));
        assert!(multi.recommended_roles.contains(&"security".to_string()));
    }

    #[test]
    fn test_overlap_cluster_detector_groups_duplicate_frontend_skills_and_isolates_backend() {
        let f1 = make_skill(
            "frontend-design",
            "ui-styling",
            "Anti-slop landing page typography layout design system",
            "Use deliberate display typography, visual hierarchy, spacing scales, and anti-slop landing page layout grids.",
        );
        let f2 = make_skill(
            "ui-taste",
            "ui-styling",
            "Anti-slop landing page typography layout visual design",
            "Use deliberate display typography, visual hierarchy, spacing scales, and anti-slop landing page layout grids.",
        );
        let b1 = make_skill(
            "postgres-migrations",
            "database",
            "PostgreSQL transactional schema DDL migrations",
            "Wrap ALTER TABLE statements in transactional locks with lock_timeout and CONCURRENTLY indexes.",
        );

        let clusters = SkillCompiler::detect_overlap_clusters(&[f1, f2, b1], 0.55);
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].domain, "frontend");
        assert!(clusters[0].members.contains(&"frontend-design".to_string()));
        assert!(clusters[0].members.contains(&"ui-taste".to_string()));
        assert!(!clusters[0]
            .members
            .contains(&"postgres-migrations".to_string()));
    }

    #[test]
    fn test_compile_brief_relevance_knee_drops_zero_hit_padding_and_keeps_fallback() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let hub = make_skill(
            "better-interface",
            "ui-styling",
            "Multi-section UI hub",
            "## WCAG Accessibility [better-accessibility]\nEnforce WCAG 2.2 keyboard roving tabindex, visible focus rings, and 320px reflow.\n\n## Print Typography [better-typography]\nMaintain 60-75ch line measure and tabular numbers on invoices.\n\n## Audio Waveform Sync [audio-sync]\nAlign PCM frame buffers with WebAudio clock timestamps cleanly.\n\n## Shader Lighting [webgl-shaders]\nCompile GLSL fragment shaders with normal mapping and Fresnel specular.\n",
        );

        let focused = SkillCompiler::compile_brief(
            tmp.path(),
            std::slice::from_ref(&hub),
            "Audit WCAG 2.2 keyboard roving tabindex focus rings",
            4_500,
            6,
            None,
        );
        assert_eq!(
            focused.selected_sections.len(),
            1,
            "Relevance knee must not pad zero-hit sibling sections, got: {:?}",
            focused
                .selected_sections
                .iter()
                .map(|s| &s.heading)
                .collect::<Vec<_>>()
        );
        assert!(focused.selected_sections[0]
            .heading
            .contains("Accessibility"));

        // Explicit empty query keeps graceful lead-section fallback
        let fallback = SkillCompiler::compile_brief(tmp.path(), &[hub], "", 4_500, 2, None);
        assert!(!fallback.selected_sections.is_empty());
    }

    #[test]
    fn test_workflow_domain_excluded_from_entropy_while_mobile_and_motion_trigger_split() {
        let fe = make_skill(
            "frontend-design",
            "frontend",
            "web ui",
            "## UI\nDesign tokens.",
        );
        let caveman = make_skill("caveman", "efficiency", "terse", "## Mode\nBe concise.");
        let with_workflow = SkillCompiler::compute_domain_spread(&[fe.clone(), caveman]);
        assert!(
            !with_workflow.recommends_specialist_team,
            "Meta workflow skills must never trigger false multi-domain MiniPub fan-out: {:?}",
            with_workflow
        );
        assert_eq!(with_workflow.distinct_domains, vec!["frontend"]);

        let mobile = make_skill("flutter", "mobile", "dart", "## Mobile\nWidget trees.");
        let motion = make_skill("remotion", "creative", "video", "## Video\nFrame timeline.");
        let cross = SkillCompiler::compute_domain_spread(&[fe, mobile, motion]);
        assert!(cross.recommends_specialist_team);
        assert_eq!(cross.distinct_domains.len(), 3);
        assert!(cross.recommended_roles.contains(&"frontend".to_string()));
        assert!(cross.recommended_roles.contains(&"designer".to_string()));
    }
}
