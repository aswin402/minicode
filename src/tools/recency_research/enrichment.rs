//! Phase-2 Top-Comment Enrichment for Hacker News and Reddit threads.
//!
//! After initial ranking, fetches the top community comments on the highest-ranked HN/Reddit
//! signals in parallel (`join_all`) with strict timeouts so the briefing surfaces real hands-on
//! caveats, benchmarks, and consensus from discussion threads rather than titles alone.

use crate::constants::WEB_USER_AGENT;
use crate::tools::recency_research::sources::{clean_inline_text, strip_simple_html_tags};
use crate::tools::recency_research::types::ConvergedSignal;
use futures::future::join_all;
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;

const ENRICH_TIMEOUT_SECS: u64 = 5;
const MAX_ENRICHED_SIGNALS: usize = 3;
const MAX_COMMENTS_PER_SIGNAL: usize = 3;
const MAX_COMMENT_CHARS: usize = 200;

fn enrich_http_client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(WEB_USER_AGENT)
                .timeout(Duration::from_secs(ENRICH_TIMEOUT_SECS))
                .build()
                .ok()
        })
        .as_ref()
}

/// Enriches up to the top 3 ranked signals with top HN / Reddit thread comments in parallel.
pub async fn enrich_top_signals(signals: &mut [ConvergedSignal]) {
    let targets: Vec<(usize, Option<String>, Option<String>)> = signals
        .iter()
        .enumerate()
        .filter(|(_, s)| s.hn_object_id.is_some() || s.reddit_permalink.is_some())
        .take(MAX_ENRICHED_SIGNALS)
        .map(|(idx, s)| (idx, s.hn_object_id.clone(), s.reddit_permalink.clone()))
        .collect();

    if targets.is_empty() {
        return;
    }

    let futs = targets.into_iter().map(|(idx, hn_id, rd_link)| async move {
        let mut comments = Vec::new();
        if let Some(id) = hn_id {
            if let Ok(hn_c) = fetch_hn_comments(&id, MAX_COMMENTS_PER_SIGNAL).await {
                comments.extend(hn_c);
            }
        }
        if comments.len() < MAX_COMMENTS_PER_SIGNAL {
            if let Some(permalink) = rd_link {
                let remaining = MAX_COMMENTS_PER_SIGNAL - comments.len();
                if let Ok(rd_c) = fetch_reddit_comments(&permalink, remaining).await {
                    comments.extend(rd_c);
                }
            }
        }
        (idx, comments)
    });

    for (idx, comments) in join_all(futs).await {
        if let Some(sig) = signals.get_mut(idx) {
            sig.community_highlights = comments;
        }
    }
}

async fn fetch_hn_comments(object_id: &str, max_comments: usize) -> Result<Vec<String>, String> {
    let clean_id = object_id.trim();
    if clean_id.is_empty() || !clean_id.chars().all(|c| c.is_ascii_digit()) {
        return Ok(Vec::new());
    }
    let client = enrich_http_client().ok_or_else(|| "HTTP client unavailable".to_string())?;
    let url = format!("https://hn.algolia.com/api/v1/items/{clean_id}");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("HN item fetch failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HN item HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("HN item JSON decode failed: {e}"))?;
    Ok(parse_hn_top_comments(&body, max_comments))
}

async fn fetch_reddit_comments(
    permalink: &str,
    max_comments: usize,
) -> Result<Vec<String>, String> {
    let trimmed = permalink.trim();
    if !trimmed.starts_with("/r/") {
        return Ok(Vec::new());
    }
    let client = enrich_http_client().ok_or_else(|| "HTTP client unavailable".to_string())?;
    let clean_link = trimmed.trim_end_matches('/');
    let url = format!("https://www.reddit.com{clean_link}.json");
    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .query(&[("limit", "6"), ("sort", "top"), ("raw_json", "1")])
        .send()
        .await
        .map_err(|e| format!("Reddit thread fetch failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Reddit thread HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Reddit thread JSON decode failed: {e}"))?;
    Ok(parse_reddit_top_comments(&body, max_comments))
}

/// Pure offline-testable parser extracting top non-empty child comments from an HN Algolia item.
#[must_use]
pub fn parse_hn_top_comments(root: &Value, max_comments: usize) -> Vec<String> {
    let Some(children) = root.get("children").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut ranked: Vec<(usize, String, String)> = Vec::new();
    for child in children {
        let Some(raw_text) = child.get("text").and_then(Value::as_str) else {
            continue;
        };
        let cleaned = clean_inline_text(&strip_simple_html_tags(raw_text), MAX_COMMENT_CHARS);
        if cleaned.len() < 24 {
            continue;
        }
        let author = child
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("hn-user")
            .trim()
            .to_string();
        let child_replies = child
            .get("children")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        ranked.push((child_replies, author, cleaned));
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.2.len().cmp(&a.2.len())));
    ranked
        .into_iter()
        .take(max_comments)
        .map(|(_, author, text)| format!("HN @{author}: \"{text}\""))
        .collect()
}

/// Pure offline-testable parser extracting top non-bot comments from a Reddit thread JSON array.
#[must_use]
pub fn parse_reddit_top_comments(root: &Value, max_comments: usize) -> Vec<String> {
    let Some(listings) = root.as_array() else {
        return Vec::new();
    };
    let Some(children) = listings
        .get(1)
        .and_then(|c| c.get("data"))
        .and_then(|d| d.get("children"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    let mut ranked: Vec<(i64, String, String)> = Vec::new();
    for child in children {
        if child.get("kind").and_then(Value::as_str) != Some("t1") {
            continue;
        }
        let Some(data) = child.get("data") else {
            continue;
        };
        let author = data
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if author.is_empty()
            || author.eq_ignore_ascii_case("AutoModerator")
            || author == "[deleted]"
        {
            continue;
        }
        let body = data.get("body").and_then(Value::as_str).unwrap_or_default();
        let cleaned = clean_inline_text(body, MAX_COMMENT_CHARS);
        if cleaned.len() < 24 || cleaned == "[removed]" || cleaned == "[deleted]" {
            continue;
        }
        let score = data.get("score").and_then(Value::as_i64).unwrap_or(0);
        ranked.push((score, author.to_string(), cleaned));
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.2.len().cmp(&a.2.len())));
    ranked
        .into_iter()
        .take(max_comments)
        .map(|(score, author, text)| format!("Reddit u/{author} ({score} pts): \"{text}\""))
        .collect()
}
