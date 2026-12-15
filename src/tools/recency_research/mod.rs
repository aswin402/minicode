//! Native Pure-Rust Recency & Community-Signal Research Engine (`last30days`-inspired).
//!
//! Fans out in parallel across zero-config public developer/community/academic/market connectors
//! (Hacker News, Reddit, GitHub, arXiv, Polymarket, and Web search), enforces a strict sliding
//! recency window, merges cross-platform duplicates with information enrichment, applies an
//! information-theoretic Entity Grounding Gate + log-scaled engagement + half-life decay +
//! cross-source convergence boost, and wraps results in `wrap_untrusted_web_output`.

pub mod dedup;
pub mod enrichment;
pub mod history;
pub mod ranking;
pub mod sources;
pub mod types;

#[cfg(test)]
mod tests;

use crate::error::{Result, ToolError};
use chrono::{DateTime, Utc};
use dedup::{deduplicate_and_converge, format_source_badges};
use futures::future::join_all;
use history::SightingLedger;
use ranking::rank_signal_clusters;
use sources::fetch_source;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
pub use types::{
    ConvergedSignal, RawSignalItem, RecencyBriefing, RecencyOptions, ResearchSourceKind,
    SignalDelta, SourceDescriptor, SOURCE_DESCRIPTORS,
};

const BRIEFING_CACHE_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_BRIEFING_CACHE_ENTRIES: usize = 48;

type BriefingCacheKey = (String, u32, usize, Vec<ResearchSourceKind>);
static BRIEFING_CACHE: Mutex<Option<HashMap<BriefingCacheKey, (Instant, String)>>> =
    Mutex::new(None);

/// Orchestrates parallel recency-weighted research and returns an untrusted-wrapped Markdown brief.
pub struct RecencyResearchEngine;

impl RecencyResearchEngine {
    /// Runs a live multi-source recency research pass with Phase-2 comment enrichment,
    /// persistent sighting delta tracking, and bounded TTL caching.
    pub async fn research_markdown(query: &str, options: RecencyOptions) -> Result<String> {
        Self::research_markdown_in(None, query, options).await
    }

    /// Workspace-aware recency research pass persisting topic sighting deltas under
    /// `<workspace>/.minicode/research/sightings.json`.
    pub async fn research_markdown_in(
        workspace_root: Option<&Path>,
        query: &str,
        options: RecencyOptions,
    ) -> Result<String> {
        let query_trimmed = query.trim();
        if query_trimmed.is_empty() {
            return Err(ToolError::InvalidArguments {
                name: "search_web".to_string(),
                reason: "Query string cannot be empty".to_string(),
            }
            .into());
        }

        let opts = options.normalized();
        let mut sorted_sources = opts.sources.clone();
        sorted_sources.sort();
        sorted_sources.dedup();

        let cache_key: BriefingCacheKey = (
            query_trimmed.to_ascii_lowercase(),
            opts.window_days,
            opts.max_results,
            sorted_sources.clone(),
        );

        if let Ok(mut guard) = BRIEFING_CACHE.lock() {
            let cache = guard.get_or_insert_with(HashMap::new);
            if let Some((ts, cached)) = cache.get(&cache_key) {
                if ts.elapsed() < BRIEFING_CACHE_TTL {
                    return Ok(format!("ℹ [Cached Recency Briefing]\n\n{cached}"));
                }
            }
        }

        let now_epoch = Utc::now().timestamp();
        let futures_vec = sorted_sources.iter().copied().map(|src| async move {
            let res = fetch_source(src, query_trimmed, opts.window_days, now_epoch).await;
            (src, res)
        });
        let outcomes = join_all(futures_vec).await;

        let mut all_raw: Vec<RawSignalItem> = Vec::new();
        let mut source_counts: Vec<(ResearchSourceKind, usize)> = Vec::new();
        let mut source_errors: Vec<(ResearchSourceKind, String)> = Vec::new();

        for (src, outcome) in outcomes {
            match outcome {
                Ok(items) => {
                    source_counts.push((src, items.len()));
                    all_raw.extend(items);
                }
                Err(err) => {
                    tracing::debug!(source = src.descriptor().slug, error = %err, "Recency source partial failure");
                    source_counts.push((src, 0));
                    source_errors.push((src, err));
                }
            }
        }

        let mut briefing = Self::synthesize_briefing(
            query_trimmed,
            all_raw,
            source_counts,
            source_errors,
            opts.window_days,
            now_epoch,
            opts.max_results,
        );

        // Phase-2: enrich top HN & Reddit signals with actual top community comments in parallel
        enrichment::enrich_top_signals(&mut briefing.signals).await;

        // Phase-3: annotate [NEW] / [RISING] deltas against persistent on-disk sighting ledger
        let mut ledger = SightingLedger::load(workspace_root);
        let (had_prior, new_count) =
            ledger.annotate_and_update(query_trimmed, &mut briefing.signals, now_epoch);
        briefing.had_prior_history = had_prior;
        briefing.new_since_last_check = new_count;
        if !briefing.signals.is_empty() {
            let _ = ledger.save(workspace_root);
        }

        let markdown = Self::format_briefing(&briefing);
        let wrapped = crate::tools::browser::guard::wrap_untrusted_web_output(
            &format!("recency-research://{}", query_trimmed),
            &markdown,
        );

        if !briefing.signals.is_empty() {
            if let Ok(mut guard) = BRIEFING_CACHE.lock() {
                let cache = guard.get_or_insert_with(HashMap::new);
                if cache.len() >= MAX_BRIEFING_CACHE_ENTRIES {
                    cache.retain(|_, (ts, _)| ts.elapsed() < BRIEFING_CACHE_TTL);
                }
                cache.insert(cache_key, (Instant::now(), wrapped.clone()));
            }
        }

        Ok(wrapped)
    }

    /// Pure deterministic synthesis pipeline (offline-testable without network calls).
    #[must_use]
    pub fn synthesize_briefing(
        query: &str,
        raw_items: Vec<RawSignalItem>,
        source_counts: Vec<(ResearchSourceKind, usize)>,
        source_errors: Vec<(ResearchSourceKind, String)>,
        window_days: u32,
        now_epoch: i64,
        max_results: usize,
    ) -> RecencyBriefing {
        let fetched_total = raw_items.len();
        let (clusters, merged_duplicates) = deduplicate_and_converge(raw_items);
        let ranked = rank_signal_clusters(query, clusters, window_days, now_epoch, max_results);

        RecencyBriefing {
            query: query.to_string(),
            window_days,
            now_epoch,
            fetched_total,
            dropped_stale: ranked.dropped_stale,
            merged_duplicates,
            demoted_ungrounded: ranked.demoted_ungrounded,
            new_since_last_check: 0,
            had_prior_history: false,
            source_counts,
            source_errors,
            signals: ranked.signals,
        }
    }

    /// Renders a structured, citation-backed Markdown briefing with convergence & recency telemetry.
    #[must_use]
    pub fn format_briefing(brief: &RecencyBriefing) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "### Recent Community & Developer Signal Briefing: \"{}\" (last {} days)",
            brief.query, brief.window_days
        );

        let src_summary: Vec<String> = brief
            .source_counts
            .iter()
            .map(|(src, n)| format!("{} ({})", src.descriptor().label, n))
            .collect();
        let _ = writeln!(
            out,
            "- **Sources queried**: {}",
            if src_summary.is_empty() {
                "none".to_string()
            } else {
                src_summary.join(" · ")
            }
        );
        let _ = writeln!(
            out,
            "- **Pipeline**: {} fetched → {} converged duplicates merged · {} stale dropped · {} off-topic demoted",
            brief.fetched_total,
            brief.merged_duplicates,
            brief.dropped_stale,
            brief.demoted_ungrounded
        );
        if brief.had_prior_history {
            let _ = writeln!(
                out,
                "- **Watchlist Delta**: {} new signal(s) since last check",
                brief.new_since_last_check
            );
        }
        out.push('\n');

        if brief.signals.is_empty() {
            out.push_str("No grounded recent signals matched within the selected time window.\n");
        } else {
            for (idx, sig) in brief.signals.iter().enumerate() {
                let badges = format_source_badges(&sig.sources);
                let age_tag = format_age_tag(sig.published_epoch, brief.now_epoch);
                let convergence_tag = if sig.sources.len() >= 2 {
                    format!(" · **Converged ({} sources)**", sig.sources.len())
                } else {
                    String::new()
                };
                let delta_tag = match &sig.delta_status {
                    Some(SignalDelta::New) if brief.had_prior_history => " `[NEW]`".to_string(),
                    Some(SignalDelta::Rising { delta_engagement }) => {
                        format!(" `[RISING +{:.0}]`", delta_engagement)
                    }
                    _ => String::new(),
                };
                let _ = writeln!(
                    out,
                    "{}. **[{}]({})**{}",
                    idx + 1,
                    sig.title,
                    sig.url,
                    delta_tag
                );
                let _ = writeln!(
                    out,
                    "   - **Signal**: `{}`{} · {} · score `{:.2}` (grounding `{:.2}`, engagement `{:.2}`, recency `{:.2}`)",
                    badges,
                    convergence_tag,
                    age_tag,
                    sig.final_score,
                    sig.grounding_score,
                    sig.engagement_norm,
                    sig.recency_score
                );
                if !sig.metric_labels.is_empty() {
                    let _ = writeln!(out, "   - **Metrics**: {}", sig.metric_labels.join(" | "));
                }
                if !sig.snippet.trim().is_empty() {
                    let _ = writeln!(out, "   - {}", sig.snippet.trim());
                }
                if !sig.community_highlights.is_empty() {
                    let _ = writeln!(out, "   - **Community Highlights**:");
                    for comment in &sig.community_highlights {
                        let _ = writeln!(out, "     - {comment}");
                    }
                }
                if !sig.alternate_urls.is_empty() {
                    let alt_links: Vec<String> = sig
                        .alternate_urls
                        .iter()
                        .take(3)
                        .enumerate()
                        .map(|(i, u)| format!("[corroboration {}]({})", i + 1, u))
                        .collect();
                    let _ = writeln!(out, "   - **Also discussed**: {}", alt_links.join(", "));
                }
                out.push('\n');
            }
        }

        if !brief.source_errors.is_empty() {
            let errs: Vec<String> = brief
                .source_errors
                .iter()
                .map(|(s, e)| format!("{}: {}", s.descriptor().label, e))
                .collect();
            let _ = writeln!(out, "_Partial source notices: {}_", errs.join("; "));
        }

        out
    }
}

fn format_age_tag(published_epoch: Option<i64>, now_epoch: i64) -> String {
    let Some(ts) = published_epoch else {
        return "date unknown".to_string();
    };
    let delta_secs = (now_epoch - ts).max(0);
    let date_str = DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let days = delta_secs / 86_400;
    let rel = if days == 0 {
        let hours = (delta_secs / 3_600).max(1);
        format!("{hours}h ago")
    } else if days == 1 {
        "1d ago".to_string()
    } else {
        format!("{days}d ago")
    };
    if date_str.is_empty() {
        rel
    } else {
        format!("{date_str} ({rel})")
    }
}
