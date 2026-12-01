//! Tier-2 Zero-LLM Catalog Semantic Overlap, Intra-Skill Redundancy & Routing Precision/Recall/F1
//! (`NVIDIA/SkillEvaluator` Tier 2, implemented natively in Rust with Smooth IDF TF-IDF Cosine).
//!
//! Runs 100% offline in milliseconds with zero API calls and zero regexes:
//! - Inter-skill overlap: Sparse TF-IDF cosine similarity over Robertson–Sparck Jones Smooth IDF
//!   blended with trigger/glob Jaccard overlap across the live skill catalog.
//! - Intra-skill redundancy: `pulldown-cmark` heading section splitting + pairwise TF-IDF cosine
//!   similarity to expose repetitive paragraphs wasting context budget.
//! - Routing F1: Executes positive/negative prompt probes directly against `SkillCorpusIndex`
//!   (the exact live BM25F skill router) to measure Precision, Recall, and F1 deterministically.

use crate::vault::models::VaultSkill;
use crate::vault::ranking::{tokenize_with_stems, SkillCorpusIndex};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Minimum combined inter-skill overlap score reported as a warning.
pub const INTER_SKILL_OVERLAP_WARN: f64 = 0.38;
/// Combined inter-skill overlap score indicating high duplication or routing conflict.
pub const INTER_SKILL_OVERLAP_HIGH: f64 = 0.62;
/// Pairwise section TF-IDF cosine threshold flagging intra-skill repetition.
pub const INTRA_SECTION_REDUNDANCY_THRESHOLD: f64 = 0.55;

/// Detected overlap between the target skill and another skill in the catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InterSkillOverlap {
    pub other_skill: String,
    pub content_cosine: f64,
    pub trigger_jaccard: f64,
    pub combined_score: f64,
    pub shared_triggers: Vec<String>,
    pub severity: String,
}

/// Detected duplicate or near-duplicate sections inside a single `SKILL.md`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntraSectionRedundancy {
    pub section_a: String,
    pub section_b: String,
    pub cosine_similarity: f64,
}

/// Zero-LLM BM25F routing precision/recall/F1 evaluation against positive & negative probes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutingEvalReport {
    pub source: String,
    pub positive_total: usize,
    pub negative_total: usize,
    pub true_positives: usize,
    pub false_negatives: usize,
    pub false_positives: usize,
    pub true_negatives: usize,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
    pub missed_prompts: Vec<String>,
    pub spurious_prompts: Vec<String>,
}

/// Complete Tier-2 distinctiveness, redundancy, and routing report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tier2OverlapReport {
    pub skill_name: String,
    pub catalog_size: usize,
    pub max_inter_skill_overlap: f64,
    pub max_intra_section_redundancy: f64,
    pub inter_skill_overlaps: Vec<InterSkillOverlap>,
    pub intra_section_redundancies: Vec<IntraSectionRedundancy>,
    pub routing: RoutingEvalReport,
}

/// A parsed Markdown section `(heading_title, body_text)` extracted via `pulldown-cmark`.
#[derive(Debug, Clone)]
pub struct MarkdownSection {
    pub heading: String,
    pub body: String,
    pub raw_block: String,
}

/// Splits Markdown instructions cleanly by heading boundaries using `pulldown-cmark` byte offsets.
#[must_use]
pub fn split_markdown_sections(markdown: &str) -> Vec<MarkdownSection> {
    let mut heading_starts: Vec<(usize, String)> = Vec::new();
    let mut in_heading = false;
    let mut current_start = 0usize;
    let mut current_title = String::new();

    for (event, range) in Parser::new(markdown).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { .. }) => {
                in_heading = true;
                current_start = range.start;
                current_title.clear();
            }
            Event::Text(t) | Event::Code(t) if in_heading => {
                current_title.push_str(&t);
            }
            Event::End(TagEnd::Heading(_)) if in_heading => {
                in_heading = false;
                heading_starts.push((current_start, current_title.trim().to_string()));
            }
            _ => {}
        }
    }

    if heading_starts.is_empty() {
        return vec![MarkdownSection {
            heading: "(Document Body)".to_string(),
            body: markdown.trim().to_string(),
            raw_block: markdown.to_string(),
        }];
    }

    let mut sections = Vec::with_capacity(heading_starts.len());
    for (idx, (start, title)) in heading_starts.iter().enumerate() {
        let end = heading_starts
            .get(idx + 1)
            .map(|(next_start, _)| *next_start)
            .unwrap_or(markdown.len());
        let raw_block = markdown[*start..end].to_string();
        let body = raw_block
            .split_once('\n')
            .map(|(_, rest)| rest.trim().to_string())
            .unwrap_or_default();
        sections.push(MarkdownSection {
            heading: title.clone(),
            body,
            raw_block,
        });
    }
    sections
}

/// Builds a Smooth-IDF TF-IDF sparse vector `HashMap<stem_hash, weight>` for a text given corpus `df` and `doc_count`.
fn build_tfidf_vector(text: &str, df: &HashMap<u64, usize>, doc_count: usize) -> HashMap<u64, f64> {
    let mut tf: HashMap<u64, usize> = HashMap::new();
    for (raw, h) in tokenize_with_stems(text) {
        if raw.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        *tf.entry(h).or_insert(0) += 1;
    }
    let n = doc_count.max(1) as f64;
    tf.into_iter()
        .map(|(h, count)| {
            let d = *df.get(&h).unwrap_or(&0) as f64;
            let idf = ((n + 1.0) / (d + 1.0)).ln() + 1.0;
            let w = (1.0 + (count as f64).ln()) * idf;
            (h, w)
        })
        .collect()
}

fn sparse_cosine(a: &HashMap<u64, f64>, b: &HashMap<u64, f64>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut dot = 0.0_f64;
    for (k, &va) in small {
        if let Some(&vb) = large.get(k) {
            dot += va * vb;
        }
    }
    if dot <= 0.0 {
        return 0.0;
    }
    let norm_a = a.values().map(|v| v * v).sum::<f64>().sqrt();
    let norm_b = b.values().map(|v| v * v).sum::<f64>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        0.0
    } else {
        (dot / (norm_a * norm_b)).clamp(0.0, 1.0)
    }
}

fn skill_trigger_set(skill: &VaultSkill) -> HashSet<String> {
    let mut set: HashSet<String> = skill
        .frontmatter
        .triggers
        .iter()
        .chain(skill.frontmatter.globs.iter())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.len() >= 2 && s != "*" && s != "**/*")
        .collect();
    for seg in skill.name.to_ascii_lowercase().split(['-', '_']) {
        if seg.len() >= 3 {
            set.insert(seg.to_string());
        }
    }
    set
}

fn skill_corpus_text(skill: &VaultSkill) -> String {
    format!(
        "{} {} {} {}",
        skill.name,
        skill.description,
        skill.frontmatter.triggers.join(" "),
        skill.instructions
    )
}

/// Evaluates Tier-2 catalog semantic overlap, intra-skill redundancy, and zero-LLM BM25F Routing F1.
#[must_use]
pub fn evaluate_tier2_overlap(
    target: &VaultSkill,
    catalog: &[VaultSkill],
    workspace_root: &Path,
    positive_prompts: &[String],
    negative_prompts: &[String],
) -> Tier2OverlapReport {
    // 1. Build corpus DF over catalog + target
    let mut all_skills: Vec<VaultSkill> = catalog.to_vec();
    if !all_skills
        .iter()
        .any(|s| s.name.eq_ignore_ascii_case(&target.name))
    {
        all_skills.push(target.clone());
    }

    let mut df: HashMap<u64, usize> = HashMap::new();
    let mut texts: Vec<String> = Vec::with_capacity(all_skills.len());
    for s in &all_skills {
        let txt = skill_corpus_text(s);
        let unique: HashSet<u64> = tokenize_with_stems(&txt)
            .into_iter()
            .map(|(_, h)| h)
            .collect();
        for h in unique {
            *df.entry(h).or_insert(0) += 1;
        }
        texts.push(txt);
    }

    let doc_count = all_skills.len();
    let target_text = skill_corpus_text(target);
    let target_vec = build_tfidf_vector(&target_text, &df, doc_count);
    let target_triggers = skill_trigger_set(target);

    // 2. Inter-skill overlap detection (also captures maximally orthogonal skills for zero-hardcoding negative probes)
    let mut inter_overlaps = Vec::new();
    let mut orthogonal_candidates: Vec<(f64, &VaultSkill)> = Vec::new();
    let mut max_inter = 0.0_f64;

    for (s, txt) in all_skills.iter().zip(texts.iter()) {
        if s.name.eq_ignore_ascii_case(&target.name) {
            continue;
        }
        let other_vec = build_tfidf_vector(txt, &df, doc_count);
        let content_cos = sparse_cosine(&target_vec, &other_vec);
        let other_triggers = skill_trigger_set(s);
        let shared: Vec<String> = target_triggers
            .intersection(&other_triggers)
            .cloned()
            .collect();
        let union_len = target_triggers.union(&other_triggers).count();
        let trig_jaccard = if union_len == 0 {
            0.0
        } else {
            shared.len() as f64 / union_len as f64
        };
        let combined = (0.65 * content_cos + 0.35 * trig_jaccard).clamp(0.0, 1.0);
        if combined > max_inter {
            max_inter = combined;
        }
        if combined < 0.05 && shared.is_empty() && !s.description.trim().is_empty() {
            orthogonal_candidates.push((combined, s));
        }
        if combined >= INTER_SKILL_OVERLAP_WARN {
            let mut sorted_shared = shared;
            sorted_shared.sort();
            inter_overlaps.push(InterSkillOverlap {
                other_skill: s.name.clone(),
                content_cosine: round3(content_cos),
                trigger_jaccard: round3(trig_jaccard),
                combined_score: round3(combined),
                shared_triggers: sorted_shared,
                severity: if combined >= INTER_SKILL_OVERLAP_HIGH {
                    "high".to_string()
                } else {
                    "warning".to_string()
                },
            });
        }
    }

    inter_overlaps.sort_by(|a, b| {
        b.combined_score
            .partial_cmp(&a.combined_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.other_skill.cmp(&b.other_skill))
    });
    inter_overlaps.truncate(8);

    // 3. Intra-skill section redundancy via pulldown-cmark heading sections
    let sections = split_markdown_sections(&target.instructions);
    let mut intra_redundancies = Vec::new();
    let mut max_intra = 0.0_f64;

    if sections.len() >= 2 {
        let mut sec_df: HashMap<u64, usize> = HashMap::new();
        let sec_tokens: Vec<Vec<(String, u64)>> = sections
            .iter()
            .map(|sec| tokenize_with_stems(&sec.body))
            .collect();
        for toks in &sec_tokens {
            let uniq: HashSet<u64> = toks.iter().map(|(_, h)| *h).collect();
            for h in uniq {
                *sec_df.entry(h).or_insert(0) += 1;
            }
        }
        let sec_vecs: Vec<HashMap<u64, f64>> = sections
            .iter()
            .map(|sec| build_tfidf_vector(&sec.body, &sec_df, sections.len()))
            .collect();

        for i in 0..sections.len() {
            if sec_tokens[i].len() < 10 {
                continue;
            }
            for j in (i + 1)..sections.len() {
                if sec_tokens[j].len() < 10 {
                    continue;
                }
                let sim = sparse_cosine(&sec_vecs[i], &sec_vecs[j]);
                if sim > max_intra {
                    max_intra = sim;
                }
                if sim >= INTRA_SECTION_REDUNDANCY_THRESHOLD {
                    intra_redundancies.push(IntraSectionRedundancy {
                        section_a: sections[i].heading.clone(),
                        section_b: sections[j].heading.clone(),
                        cosine_similarity: round3(sim),
                    });
                }
            }
        }
        intra_redundancies.sort_by(|a, b| {
            b.cosine_similarity
                .partial_cmp(&a.cosine_similarity)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    // 4. Zero-LLM BM25F Routing Precision/Recall/F1 (orthogonal catalog skills supply zero-hardcode negative probes)
    orthogonal_candidates.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.name.cmp(&b.1.name))
    });
    let orthogonal_neg_probes: Vec<String> = orthogonal_candidates
        .into_iter()
        .take(3)
        .map(|(_, s)| format!("Help with {}: {}", s.name, s.description))
        .collect();

    let routing = evaluate_routing_probes(
        target,
        &all_skills,
        workspace_root,
        positive_prompts,
        negative_prompts,
        &orthogonal_neg_probes,
    );

    Tier2OverlapReport {
        skill_name: target.name.clone(),
        catalog_size: all_skills.len(),
        max_inter_skill_overlap: round3(max_inter),
        max_intra_section_redundancy: round3(max_intra),
        inter_skill_overlaps: inter_overlaps,
        intra_section_redundancies: intra_redundancies,
        routing,
    }
}

fn evaluate_routing_probes(
    target: &VaultSkill,
    catalog: &[VaultSkill],
    workspace_root: &Path,
    declared_pos: &[String],
    declared_neg: &[String],
    orthogonal_neg_probes: &[String],
) -> RoutingEvalReport {
    let (source, pos_probes, neg_probes) = if !declared_pos.is_empty() || !declared_neg.is_empty() {
        (
            "evals.toml".to_string(),
            declared_pos.to_vec(),
            declared_neg.to_vec(),
        )
    } else {
        // Synthesize domain-agnostic probes dynamically from target metadata + maximally orthogonal catalog skills
        let mut auto_pos = Vec::new();
        auto_pos.push(format!(
            "Please help with {} {}",
            target.name, target.description
        ));
        for trig in target.frontmatter.triggers.iter().take(3) {
            auto_pos.push(format!("Fix an issue involving {}", trig));
        }
        (
            "catalog-orthogonal".to_string(),
            auto_pos,
            orthogonal_neg_probes.to_vec(),
        )
    };

    let corpus = SkillCorpusIndex::build(catalog);
    let empty_files: Vec<String> = Vec::new();
    let empty_stack: HashSet<String> = HashSet::new();
    let empty_exclude: HashSet<String> = HashSet::new();
    let target_lower = target.name.to_ascii_lowercase();

    let is_routed = |prompt: &str| -> bool {
        let part = corpus.partition_turn_skills(
            workspace_root,
            &empty_stack,
            None,
            Some(prompt),
            None,
            &empty_files,
            &empty_exclude,
            None,
            None,
            None,
            crate::constants::VAULT_MAX_INLINE_SKILL_CHARS,
            crate::constants::VAULT_DYNAMIC_LEVEL2_BUDGET_CHARS,
        );
        part.inline_skills
            .iter()
            .chain(part.candidate_slate.iter())
            .any(|c| c.skill.name.to_ascii_lowercase() == target_lower)
    };

    let mut tp = 0usize;
    let mut fn_count = 0usize;
    let mut fp = 0usize;
    let mut tn = 0usize;
    let mut missed_prompts = Vec::new();
    let mut spurious_prompts = Vec::new();

    for p in &pos_probes {
        if is_routed(p) {
            tp += 1;
        } else {
            fn_count += 1;
            missed_prompts.push(p.clone());
        }
    }
    for n in &neg_probes {
        if is_routed(n) {
            fp += 1;
            spurious_prompts.push(n.clone());
        } else {
            tn += 1;
        }
    }

    let precision = if tp + fp == 0 {
        1.0
    } else {
        tp as f64 / (tp + fp) as f64
    };
    let recall = if tp + fn_count == 0 {
        1.0
    } else {
        tp as f64 / (tp + fn_count) as f64
    };
    let f1 = if precision + recall == 0.0 {
        0.0
    } else {
        2.0 * precision * recall / (precision + recall)
    };

    RoutingEvalReport {
        source,
        positive_total: pos_probes.len(),
        negative_total: neg_probes.len(),
        true_positives: tp,
        false_negatives: fn_count,
        false_positives: fp,
        true_negatives: tn,
        precision: round3(precision),
        recall: round3(recall),
        f1: round3(f1),
        missed_prompts,
        spurious_prompts,
    }
}

#[inline]
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
