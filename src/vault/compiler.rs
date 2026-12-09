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
            score_bm25f_batch(query, &docs)
        };

        let raw_rel: Vec<(f64, f64)> = candidates
            .iter()
            .zip(bm25_scores)
            .map(|(c, bm25)| {
                let parent_prior = 1.0 / (1.0 + 0.14 * (c.parent_rank as f64));
                let util_prior = utility_opt
                    .map(|u| u.multiplier_for(&c.section_key))
                    .unwrap_or(1.0);
                // When query terms hit the section, BM25F dominates; otherwise preserve a smooth
                // lead-section fallback for explicitly requested `load_skills` so they never drop to 0.
                let base_signal = if bm25 > 0.0 {
                    (bm25 as f64) + 0.25 * parent_prior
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
        let mut chosen_indices: Vec<usize> = Vec::new();
        let mut remaining: Vec<usize> = (0..candidates.len()).collect();
        let mut suppressed_duplicates = 0usize;
        let mut chars_used = 0usize;
        let mut deferred_pointers = Vec::new();

        while !remaining.is_empty() && chosen_indices.len() < max_sections {
            let mut best_pos: Option<usize> = None;
            let mut best_mmr = f64::NEG_INFINITY;
            let mut dup_positions: Vec<usize> = Vec::new();

            for (pos, &idx) in remaining.iter().enumerate() {
                let norm_rel = raw_rel[idx].0 / max_rel;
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
            if raw_rel[idx].0 > 0.25 * max_rel {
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
            let domain = canonical_domain_family(skill.category());
            *counts.entry(domain.to_string()).or_insert(0) += 1;
        }
        let total = skills.len() as f64;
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
                    domain: canonical_domain_family(skills[rep_idx].category()).to_string(),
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
}

/// Maps fine-grained vault categories to orthogonal engineering domain families.
#[must_use]
pub fn canonical_domain_family(category: &str) -> &'static str {
    match category.trim().to_ascii_lowercase().as_str() {
        "frontend" | "ui-styling" | "creative" | "design" | "mobile" => "frontend",
        "backend" | "api" | "database" | "systems" | "rust" | "python" => "backend",
        "security" | "audit" => "security",
        "testing" | "frontend-e2e" | "quality" | "debugging" => "testing",
        "devops" | "cloud" | "infra" | "git" => "devops",
        "architecture" | "planning" | "docs" | "orchestrator" => "architecture",
        _ => "general",
    }
}

#[must_use]
pub fn domain_to_minipub_role(domain: &str) -> Option<&'static str> {
    match domain {
        "frontend" => Some("frontend"),
        "backend" => Some("backend"),
        "security" => Some("security"),
        "testing" => Some("tester"),
        "architecture" => Some("architect"),
        "devops" => Some("coder"),
        _ => None,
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
}
