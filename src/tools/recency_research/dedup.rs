//! URL canonicalization and information-enriching cross-source deduplication.
//!
//! When the same link or topic appears across Hacker News, Reddit, GitHub, and Web search:
//! 1. Tracking parameters and mobile/www host prefixes are stripped via `url::Url` (zero regex).
//! 2. Exact canonical-URL matches and high-similarity title clusters (stem Jaccard + Sørensen–Dice
//!    bigrams) are merged into a single [`MergedSignalCluster`].
//! 3. Instead of blindly keeping the first hit, merging preserves the richer metadata/excerpt and
//!    retains every corroborating source so cross-platform convergence boosts ranking cleanly.

use crate::context::search::lexical::sorensen_dice_bigrams;
use crate::tools::recency_research::types::{
    MergedSignalCluster, RawSignalItem, ResearchSourceKind,
};
use crate::vault::ranking::jaccard_stem_similarity;
use std::collections::HashMap;
use url::Url;

/// Tracking/attribution query parameters stripped during URL canonicalization.
const TRACKING_EXACT_PARAMS: &[&str] = &[
    "fbclid", "gclid", "igshid", "mc_cid", "mc_eid", "ref", "ref_src", "ref_url", "si", "source",
    "spm", "feature",
];

/// Host prefixes stripped during canonical URL comparison (`www.foo.com` == `foo.com`).
const STRIPPABLE_HOST_PREFIXES: &[&str] = &["www.", "old.", "m.", "mobile."];

/// Thresholds for near-duplicate cross-source title clustering.
const TITLE_JACCARD_MERGE_THRESHOLD: f64 = 0.64;
const TITLE_BIGRAM_MERGE_THRESHOLD: f32 = 0.72;

/// Canonicalizes an HTTP(S) URL for deterministic cross-source deduplication (zero regex).
#[must_use]
pub fn canonicalize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let Ok(parsed) = Url::parse(trimmed) else {
        return trimmed.trim_end_matches('/').to_ascii_lowercase();
    };

    let Some(raw_host) = parsed.host_str() else {
        return trimmed.trim_end_matches('/').to_ascii_lowercase();
    };

    let mut host = raw_host.to_ascii_lowercase();
    for prefix in STRIPPABLE_HOST_PREFIXES {
        if let Some(stripped) = host.strip_prefix(prefix) {
            if stripped.contains('.') {
                host = stripped.to_string();
                break;
            }
        }
    }

    let path = parsed.path().trim_end_matches('/');
    let mut kept_params: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| {
            let kl = k.to_ascii_lowercase();
            !kl.starts_with("utm_") && !TRACKING_EXACT_PARAMS.contains(&kl.as_str())
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    kept_params.sort();

    let mut out = format!("{host}{path}");
    if !kept_params.is_empty() {
        out.push('?');
        for (idx, (k, v)) in kept_params.iter().enumerate() {
            if idx > 0 {
                out.push('&');
            }
            out.push_str(k);
            if !v.is_empty() {
                out.push('=');
                out.push_str(v);
            }
        }
    }
    out
}

/// Deduplicates raw items by exact canonical URL and near-duplicate cross-source titles,
/// returning `(merged_clusters, duplicate_count_removed)`.
#[must_use]
pub fn deduplicate_and_converge(items: Vec<RawSignalItem>) -> (Vec<MergedSignalCluster>, usize) {
    let mut clusters: Vec<MergedSignalCluster> = Vec::with_capacity(items.len());
    let mut url_to_cluster: HashMap<String, usize> = HashMap::with_capacity(items.len());
    let mut merged_duplicates = 0usize;

    for item in items {
        let canon = canonicalize_url(&item.url);

        // 1. O(1) exact canonical-URL match
        if let Some(&idx) = url_to_cluster.get(&canon) {
            merge_into_cluster(&mut clusters[idx], item);
            merged_duplicates += 1;
            continue;
        }

        // 2. Near-duplicate title clustering across sources (same story posted on HN + Reddit + Web)
        let matching_idx = clusters.iter().position(|existing| {
            titles_near_duplicate(&existing.representative.title, &item.title)
        });

        if let Some(idx) = matching_idx {
            url_to_cluster.insert(canon, idx);
            merge_into_cluster(&mut clusters[idx], item);
            merged_duplicates += 1;
        } else {
            let idx = clusters.len();
            let raw_eng = item.raw_engagement();
            let src = item.source;
            let hn_object_id = item.hn_object_id.clone();
            let reddit_permalink = item.reddit_permalink.clone();
            let metric_labels = if item.metric_label.trim().is_empty() {
                Vec::new()
            } else {
                vec![format!(
                    "{}: {}",
                    src.descriptor().label,
                    item.metric_label.trim()
                )]
            };
            clusters.push(MergedSignalCluster {
                canonical_url: canon.clone(),
                representative: item,
                sources: vec![src],
                alternate_urls: Vec::new(),
                metric_labels,
                per_source_engagement: vec![(src, raw_eng)],
                hn_object_id,
                reddit_permalink,
            });
            url_to_cluster.insert(canon, idx);
        }
    }

    (clusters, merged_duplicates)
}

fn titles_near_duplicate(a: &str, b: &str) -> bool {
    let a_trim = a.trim();
    let b_trim = b.trim();
    if a_trim.len() < 12 || b_trim.len() < 12 {
        return a_trim.eq_ignore_ascii_case(b_trim);
    }
    let jaccard = jaccard_stem_similarity(a_trim, b_trim);
    if jaccard >= TITLE_JACCARD_MERGE_THRESHOLD {
        return true;
    }
    let bigram = sorensen_dice_bigrams(a_trim, b_trim);
    bigram >= TITLE_BIGRAM_MERGE_THRESHOLD && jaccard >= 0.45
}

/// Information-enriching merge: preserves the richer copy while aggregating all sources & metrics.
fn merge_into_cluster(cluster: &mut MergedSignalCluster, incoming: RawSignalItem) {
    let incoming_src = incoming.source;
    let incoming_eng = incoming.raw_engagement();

    if !cluster.sources.contains(&incoming_src) {
        cluster.sources.push(incoming_src);
        cluster.sources.sort();
    }

    if let Some((_, best)) = cluster
        .per_source_engagement
        .iter_mut()
        .find(|(s, _)| *s == incoming_src)
    {
        if incoming_eng > *best {
            *best = incoming_eng;
        }
    } else {
        cluster
            .per_source_engagement
            .push((incoming_src, incoming_eng));
    }

    if !incoming.metric_label.trim().is_empty() {
        let labeled = format!(
            "{}: {}",
            incoming_src.descriptor().label,
            incoming.metric_label.trim()
        );
        if !cluster.metric_labels.contains(&labeled) {
            cluster.metric_labels.push(labeled);
        }
    }

    if cluster.hn_object_id.is_none() {
        cluster.hn_object_id = incoming.hn_object_id.clone();
    }
    if cluster.reddit_permalink.is_none() {
        cluster.reddit_permalink = incoming.reddit_permalink.clone();
    }

    // Preserve secondary URL if distinct from representative
    if incoming.url != cluster.representative.url && !cluster.alternate_urls.contains(&incoming.url)
    {
        cluster.alternate_urls.push(incoming.url.clone());
    }

    // Prefer the fresher valid timestamp when both exist, or fill a missing timestamp
    let freshest_epoch = match (
        cluster.representative.published_epoch,
        incoming.published_epoch,
    ) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };

    // Information enrichment: promote incoming as representative if it carries richer context
    // or strictly higher source credibility when richness is tied.
    let incoming_richness = incoming.richness_score();
    let existing_richness = cluster.representative.richness_score();
    let incoming_better = incoming_richness > existing_richness
        || (incoming_richness == existing_richness
            && incoming_src.descriptor().signal_prior
                > cluster.representative.source.descriptor().signal_prior);

    if incoming_better {
        let old_url = cluster.representative.url.clone();
        let old_snippet = cluster.representative.snippet.clone();
        let old_author = cluster.representative.author.clone();
        let old_community = cluster.representative.community.clone();

        cluster.representative = incoming;
        if cluster.representative.snippet.len() < old_snippet.len() {
            cluster.representative.snippet = old_snippet;
        }
        if cluster.representative.author.is_none() {
            cluster.representative.author = old_author;
        }
        if cluster.representative.community.is_none() {
            cluster.representative.community = old_community;
        }
        if old_url != cluster.representative.url && !cluster.alternate_urls.contains(&old_url) {
            cluster.alternate_urls.push(old_url);
        }
    } else {
        if cluster.representative.snippet.len() < incoming.snippet.len() {
            cluster.representative.snippet = incoming.snippet;
        }
        if cluster.representative.author.is_none() {
            cluster.representative.author = incoming.author;
        }
        if cluster.representative.community.is_none() {
            cluster.representative.community = incoming.community;
        }
    }

    cluster.representative.published_epoch = freshest_epoch;
}

/// Formats a compact corroboration badge when multiple platforms confirm the same signal.
#[must_use]
pub fn format_source_badges(sources: &[ResearchSourceKind]) -> String {
    sources
        .iter()
        .map(|s| s.descriptor().label)
        .collect::<Vec<_>>()
        .join(" + ")
}
