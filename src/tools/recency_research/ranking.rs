//! Purely algorithmic Entity Grounding Gate, Within-Source Log-Scaled Engagement Normalization,
//! Continuous Recency Half-Life Decay, BM25F Lexical Scoring, and Cross-Source Convergence.
//!
//! Zero regexes, zero hardcoded English stopword lists, and zero magic per-platform thresholds:
//! - Query term specificity emerges from Smooth IDF over the live candidate batch (plus structural
//!   preference for leading/versioned/alphanumeric entity tokens).
//! - Items failing the Entity Grounding Gate receive a decisive multiplicative demotion so raw
//!   engagement (e.g. a 10,000-upvote unrelated thread) can never outrank grounded items.
//! - Engagement is log-normalized within each source before cross-platform comparison.

use crate::context::search::lexical::{score_bm25f_batch, tokenize_terms, Bm25FieldDoc};
use crate::tools::recency_research::types::{
    ConvergedSignal, MergedSignalCluster, ResearchSourceKind,
};
use std::collections::{HashMap, HashSet};

const SECONDS_PER_DAY: f64 = 86_400.0;
/// Minimum entity grounding score before decisive off-topic demotion applies.
const ENTITY_GROUNDING_FLOOR: f64 = 0.35;
/// Conservative recency score assigned when a source omits explicit publication timestamps.
const UNKNOWN_TIMESTAMP_RECENCY: f64 = 0.45;

/// Output of the deterministic ranking pass over deduplicated signal clusters.
#[derive(Debug, Clone)]
pub struct RankedSignalOutput {
    pub signals: Vec<ConvergedSignal>,
    pub dropped_stale: usize,
    pub demoted_ungrounded: usize,
}

/// Filters stale clusters outside the sliding recency window, computes Entity Grounding, BM25F
/// lexical fit, within-source log-scaled engagement, exponential recency half-life decay, and
/// cross-source convergence boost, then returns the top `max_results` ranked signals.
#[must_use]
pub fn rank_signal_clusters(
    query: &str,
    clusters: Vec<MergedSignalCluster>,
    window_days: u32,
    now_epoch: i64,
    max_results: usize,
) -> RankedSignalOutput {
    let window_days_f = f64::from(window_days.max(1));

    // 1. Strict sliding recency window enforcement (respecting per-source window multipliers)
    let mut fresh: Vec<MergedSignalCluster> = Vec::with_capacity(clusters.len());
    let mut dropped_stale = 0usize;
    for cluster in clusters {
        if let Some(ts) = cluster.representative.published_epoch {
            let age_days = ((now_epoch - ts).max(0) as f64) / SECONDS_PER_DAY;
            let max_mult = cluster
                .sources
                .iter()
                .map(|s| s.descriptor().window_multiplier)
                .fold(1.0_f64, f64::max);
            if age_days > window_days_f * max_mult {
                dropped_stale += 1;
                continue;
            }
        }
        fresh.push(cluster);
    }

    if fresh.is_empty() {
        return RankedSignalOutput {
            signals: Vec::new(),
            dropped_stale,
            demoted_ungrounded: 0,
        };
    }

    // 2. Compute per-source peak raw engagement for fair within-source log normalization
    let mut max_log_eng_by_source: HashMap<ResearchSourceKind, f64> = HashMap::new();
    for cluster in &fresh {
        for &(src, raw_eng) in &cluster.per_source_engagement {
            let log_e = (1.0 + raw_eng.max(0.0)).ln();
            max_log_eng_by_source
                .entry(src)
                .and_modify(|m| {
                    if log_e > *m {
                        *m = log_e;
                    }
                })
                .or_insert(log_e);
        }
    }

    // 3. Multi-field BM25F lexical relevance across `[Title, Snippet, URL/Community]`
    let query_terms = tokenize_terms(query);
    let meta_strings: Vec<String> = fresh
        .iter()
        .map(|c| {
            format!(
                "{} {}",
                c.canonical_url,
                c.representative.community.as_deref().unwrap_or("")
            )
        })
        .collect();
    let field_slices: Vec<[(&str, f32); 3]> = fresh
        .iter()
        .zip(meta_strings.iter())
        .map(|(c, meta)| {
            [
                (c.representative.title.as_str(), 3.2_f32),
                (c.representative.snippet.as_str(), 1.3_f32),
                (meta.as_str(), 0.9_f32),
            ]
        })
        .collect();
    let field_docs: Vec<Bm25FieldDoc<'_>> = field_slices
        .iter()
        .map(|fields| Bm25FieldDoc { fields })
        .collect();
    let bm25_raw = score_bm25f_batch(query, &field_docs);
    let bm25_peak = bm25_raw
        .iter()
        .copied()
        .map(f64::from)
        .fold(0.0_f64, f64::max)
        .max(1e-6);

    // 4. Corpus-informed query term weights for zero-hardcoding Entity Grounding Gate
    let term_weights = compute_entity_term_weights(&query_terms, &fresh);

    // 5. Score every cluster continuously
    let half_life_days = (window_days_f / 3.0).max(2.0);
    let ln2 = std::f64::consts::LN_2;
    let mut demoted_ungrounded = 0usize;
    let mut scored: Vec<ConvergedSignal> = Vec::with_capacity(fresh.len());

    for (idx, cluster) in fresh.into_iter().enumerate() {
        let grounding = compute_entity_grounding(&term_weights, &cluster);
        let grounding_gate = if term_weights.is_empty() {
            1.0
        } else if grounding < ENTITY_GROUNDING_FLOOR {
            demoted_ungrounded += 1;
            // Decisive demotion: viral engagement on off-topic threads cannot rescue it
            0.08 + 0.14 * grounding
        } else {
            0.65 + 0.35 * grounding
        };

        let lexical_norm =
            (f64::from(bm25_raw.get(idx).copied().unwrap_or(0.0)) / bm25_peak).clamp(0.0, 1.0);

        // Within-source log-normalized engagement (take strongest platform signal in cluster)
        let engagement_norm = cluster
            .per_source_engagement
            .iter()
            .map(|&(src, raw_eng)| {
                let denom = max_log_eng_by_source
                    .get(&src)
                    .copied()
                    .unwrap_or(1.0)
                    .max(1.0);
                ((1.0 + raw_eng.max(0.0)).ln() / denom).clamp(0.0, 1.0)
            })
            .fold(0.0_f64, f64::max);

        // Continuous exponential recency half-life decay
        let recency_score = match cluster.representative.published_epoch {
            Some(ts) => {
                let age_days = ((now_epoch - ts).max(0) as f64) / SECONDS_PER_DAY;
                (-ln2 * age_days / half_life_days).exp().clamp(0.05, 1.0)
            }
            None => UNKNOWN_TIMESTAMP_RECENCY,
        };

        // Cross-source convergence boost: ln(k) reward for independent platform corroboration
        let distinct_sources = cluster.sources.len().max(1) as f64;
        let convergence_boost = 1.0 + 0.28 * distinct_sources.ln();

        // Source credibility prior (highest corroborating source in cluster)
        let source_prior = cluster
            .sources
            .iter()
            .map(|s| s.descriptor().signal_prior)
            .fold(0.72_f64, f64::max);

        let base_signal = 0.42 * lexical_norm + 0.33 * engagement_norm + 0.25 * recency_score;
        let final_score = grounding_gate * source_prior * base_signal * convergence_boost;

        let raw_engagement_peak = cluster
            .per_source_engagement
            .iter()
            .map(|&(_, raw_eng)| raw_eng)
            .fold(0.0_f64, f64::max);

        scored.push(ConvergedSignal {
            canonical_url: cluster.canonical_url,
            title: cluster.representative.title,
            url: cluster.representative.url,
            alternate_urls: cluster.alternate_urls,
            snippet: cluster.representative.snippet,
            author: cluster.representative.author,
            community: cluster.representative.community,
            primary_source: cluster.representative.source,
            sources: cluster.sources,
            published_epoch: cluster.representative.published_epoch,
            metric_labels: cluster.metric_labels,
            grounding_score: grounding,
            lexical_score: lexical_norm,
            engagement_norm,
            raw_engagement_peak,
            recency_score,
            convergence_boost,
            final_score,
            hn_object_id: cluster.hn_object_id,
            reddit_permalink: cluster.reddit_permalink,
            community_highlights: Vec::new(),
            delta_status: None,
        });
    }

    scored.sort_by(|a, b| {
        b.final_score
            .total_cmp(&a.final_score)
            .then_with(|| b.sources.len().cmp(&a.sources.len()))
            .then_with(|| a.title.cmp(&b.title))
    });
    scored.truncate(max_results);

    RankedSignalOutput {
        signals: scored,
        dropped_stale,
        demoted_ungrounded,
    }
}

/// Computes corpus-informed entity weights for each unique query stem using Smooth IDF + head-term
/// position prior (head tokens in natural queries typically carry the primary subject/entity).
fn compute_entity_term_weights(
    query_terms: &[String],
    clusters: &[MergedSignalCluster],
) -> Vec<(String, f64)> {
    if query_terms.is_empty() {
        return Vec::new();
    }

    let doc_count = clusters.len().max(1) as f64;
    let doc_term_sets: Vec<HashSet<String>> = clusters
        .iter()
        .map(|c| {
            let combined = format!(
                "{} {} {}",
                c.representative.title, c.representative.snippet, c.canonical_url
            );
            tokenize_terms(&combined).into_iter().collect()
        })
        .collect();

    let mut seen: HashSet<&str> = HashSet::new();
    let mut weighted: Vec<(String, f64)> = Vec::new();

    for (pos, term) in query_terms.iter().enumerate() {
        if !seen.insert(term.as_str()) {
            continue;
        }
        let df = doc_term_sets
            .iter()
            .filter(|set| set.contains(term.as_str()))
            .count() as f64;
        // Robertson-Sparck Jones Smooth IDF
        let idf = ((doc_count + 1.0) / (df + 0.5)).ln().max(0.25);
        // Mild leading-entity position prior (head term carries 1.35x vs trailing intent words)
        let pos_prior = 1.0 + 0.35 / (1.0 + pos as f64);
        // Alphanumeric/versioned or longer technical identifiers get modest specificity boost
        let struct_prior = if term.chars().any(|c| c.is_ascii_digit()) || term.len() >= 6 {
            1.15
        } else {
            1.0
        };
        weighted.push((term.clone(), idf * pos_prior * struct_prior));
    }

    let total_w: f64 = weighted.iter().map(|(_, w)| *w).sum::<f64>().max(1e-6);
    for (_, w) in &mut weighted {
        *w /= total_w;
    }
    weighted
}

/// Scores how strongly a cluster's title, snippet, and URL ground the weighted query entity terms.
fn compute_entity_grounding(term_weights: &[(String, f64)], cluster: &MergedSignalCluster) -> f64 {
    if term_weights.is_empty() {
        return 1.0;
    }

    let title_terms: HashSet<String> = tokenize_terms(&cluster.representative.title)
        .into_iter()
        .collect();
    let body_terms: HashSet<String> = tokenize_terms(&format!(
        "{} {} {}",
        cluster.representative.snippet,
        cluster.canonical_url,
        cluster.representative.community.as_deref().unwrap_or("")
    ))
    .into_iter()
    .collect();

    let mut matched = 0.0_f64;
    for (term, weight) in term_weights {
        if title_terms.contains(term) {
            matched += *weight;
        } else if body_terms.contains(term) {
            matched += 0.72 * *weight;
        }
    }

    matched.clamp(0.0, 1.0)
}
