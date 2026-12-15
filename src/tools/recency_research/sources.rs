//! Pure-Rust parallel source connectors and offline-testable parsers for the Recency &
//! Community-Signal Research Engine (zero regexes, zero external runtimes, zero cookie scraping).
//!
//! Supported zero-config public endpoints:
//! - Hacker News Algolia Search API (`hn.algolia.com`)
//! - Reddit public search JSON (`www.reddit.com/search.json`)
//! - GitHub REST repository & issue search API (`api.github.com`, optional `GITHUB_TOKEN`)
//! - arXiv Atom XML API (`export.arxiv.org/api/query`, parsed via `doc_convert::xml`)
//! - Polymarket Gamma public market API (`gamma-api.polymarket.com/markets`)
//! - Native `WebSearchService` baseline layer

use crate::constants::WEB_USER_AGENT;
use crate::context::doc_convert::xml::parse_xml_tree;
use crate::tools::recency_research::types::{RawSignalItem, ResearchSourceKind};
use crate::tools::web_search::WebSearchService;
use chrono::DateTime;
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;

const SOURCE_TIMEOUT_SECS: u64 = 8;
const PER_SOURCE_FETCH_LIMIT: usize = 12;
const MAX_SNIPPET_CHARS: usize = 280;

fn recency_http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(WEB_USER_AGENT)
                .timeout(Duration::from_secs(SOURCE_TIMEOUT_SECS))
                .build()
                .map_err(|e| format!("Failed to initialize HTTP client: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Fetches raw signals from a single source connector within the requested sliding window.
pub async fn fetch_source(
    source: ResearchSourceKind,
    query: &str,
    window_days: u32,
    now_epoch: i64,
) -> Result<Vec<RawSignalItem>, String> {
    match source {
        ResearchSourceKind::HackerNews => fetch_hn(query, window_days, now_epoch).await,
        ResearchSourceKind::Reddit => fetch_reddit(query, window_days).await,
        ResearchSourceKind::GitHub => fetch_github(query, window_days, now_epoch).await,
        ResearchSourceKind::Bluesky => fetch_bluesky(query).await,
        ResearchSourceKind::Lobsters => fetch_lobsters(query).await,
        ResearchSourceKind::DevTo => fetch_devto(query, window_days).await,
        ResearchSourceKind::Arxiv => fetch_arxiv(query).await,
        ResearchSourceKind::Polymarket => fetch_polymarket(query).await,
        ResearchSourceKind::Web => fetch_web(query).await,
    }
}

async fn fetch_hn(
    query: &str,
    window_days: u32,
    now_epoch: i64,
) -> Result<Vec<RawSignalItem>, String> {
    let client = recency_http_client()?;
    let min_epoch = now_epoch.saturating_sub(i64::from(window_days) * 86_400);
    let numeric_filter = format!("created_at_i>{min_epoch}");
    let hits_per_page = PER_SOURCE_FETCH_LIMIT.to_string();

    let resp = client
        .get("https://hn.algolia.com/api/v1/search")
        .query(&[
            ("query", query),
            ("tags", "story"),
            ("numericFilters", numeric_filter.as_str()),
            ("hitsPerPage", hits_per_page.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("HN request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HN returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("HN JSON decode failed: {e}"))?;
    Ok(parse_hn_json(&body))
}

async fn fetch_reddit(query: &str, window_days: u32) -> Result<Vec<RawSignalItem>, String> {
    let client = recency_http_client()?;
    let reddit_window = if window_days <= 1 {
        "day"
    } else if window_days <= 7 {
        "week"
    } else if window_days <= 31 {
        "month"
    } else {
        "year"
    };
    let limit = PER_SOURCE_FETCH_LIMIT.to_string();

    let resp = client
        .get("https://www.reddit.com/search.json")
        .header("Accept", "application/json")
        .query(&[
            ("q", query),
            ("sort", "relevance"),
            ("t", reddit_window),
            ("limit", limit.as_str()),
            ("raw_json", "1"),
        ])
        .send()
        .await
        .map_err(|e| format!("Reddit request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Reddit returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Reddit JSON decode failed: {e}"))?;
    Ok(parse_reddit_json(&body))
}

async fn fetch_github(
    query: &str,
    window_days: u32,
    now_epoch: i64,
) -> Result<Vec<RawSignalItem>, String> {
    let client = recency_http_client()?;
    let cutoff = now_epoch.saturating_sub(i64::from(window_days) * 86_400);
    let cutoff_date = DateTime::from_timestamp(cutoff, 0)
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "2024-01-01".to_string());
    let repo_q = format!("{query} pushed:>={cutoff_date}");
    let issue_q = format!("{query} updated:>={cutoff_date}");
    let per_page = (PER_SOURCE_FETCH_LIMIT / 2).max(4).to_string();

    let mut repo_req = client
        .get("https://api.github.com/search/repositories")
        .header("Accept", "application/vnd.github+json")
        .query(&[
            ("q", repo_q.as_str()),
            ("sort", "stars"),
            ("order", "desc"),
            ("per_page", per_page.as_str()),
        ]);
    let mut issue_req = client
        .get("https://api.github.com/search/issues")
        .header("Accept", "application/vnd.github+json")
        .query(&[
            ("q", issue_q.as_str()),
            ("sort", "comments"),
            ("order", "desc"),
            ("per_page", per_page.as_str()),
        ]);

    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        let tok = token.trim();
        if !tok.is_empty() {
            let bearer = format!("Bearer {tok}");
            repo_req = repo_req.header("Authorization", &bearer);
            issue_req = issue_req.header("Authorization", &bearer);
        }
    }

    let (repo_res, issue_res) = tokio::join!(repo_req.send(), issue_req.send());
    let mut items = Vec::new();
    let mut last_err: Option<String> = None;

    match repo_res {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(val) = resp.json::<Value>().await {
                items.extend(parse_github_repos_json(&val));
            }
        }
        Ok(resp) => last_err = Some(format!("GitHub repos HTTP {}", resp.status())),
        Err(e) => last_err = Some(format!("GitHub repos request failed: {e}")),
    }

    match issue_res {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(val) = resp.json::<Value>().await {
                items.extend(parse_github_issues_json(&val));
            }
        }
        Ok(resp) => {
            if last_err.is_none() {
                last_err = Some(format!("GitHub issues HTTP {}", resp.status()));
            }
        }
        Err(e) => {
            if last_err.is_none() {
                last_err = Some(format!("GitHub issues request failed: {e}"));
            }
        }
    }

    if items.is_empty() {
        if let Some(err) = last_err {
            return Err(err);
        }
    }
    Ok(items)
}

async fn fetch_bluesky(query: &str) -> Result<Vec<RawSignalItem>, String> {
    let client = recency_http_client()?;
    let limit = PER_SOURCE_FETCH_LIMIT.to_string();
    let resp = client
        .get("https://public.api.bsky.app/xrpc/app.bsky.feed.searchPosts")
        .header("Accept", "application/json")
        .query(&[("q", query), ("sort", "top"), ("limit", limit.as_str())])
        .send()
        .await
        .map_err(|e| format!("Bluesky request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Bluesky returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Bluesky JSON decode failed: {e}"))?;
    Ok(parse_bluesky_json(&body))
}

async fn fetch_lobsters(query: &str) -> Result<Vec<RawSignalItem>, String> {
    let client = recency_http_client()?;
    let resp = client
        .get("https://lobste.rs/search.json")
        .header("Accept", "application/json")
        .query(&[("q", query), ("what", "stories"), ("order", "relevance")])
        .send()
        .await
        .map_err(|e| format!("Lobste.rs request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Lobste.rs returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Lobste.rs JSON decode failed: {e}"))?;
    Ok(parse_lobsters_json(&body))
}

async fn fetch_devto(query: &str, window_days: u32) -> Result<Vec<RawSignalItem>, String> {
    let client = recency_http_client()?;
    let top_days = window_days.clamp(1, 90).to_string();
    let primary_tag = query
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find(|t| t.len() >= 2)
        .unwrap_or("programming")
        .to_ascii_lowercase();
    let per_page = PER_SOURCE_FETCH_LIMIT.to_string();
    let resp = client
        .get("https://dev.to/api/articles")
        .header("Accept", "application/json")
        .query(&[
            ("tag", primary_tag.as_str()),
            ("top", top_days.as_str()),
            ("per_page", per_page.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("Dev.to request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Dev.to returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Dev.to JSON decode failed: {e}"))?;
    Ok(parse_devto_json(&body))
}

async fn fetch_arxiv(query: &str) -> Result<Vec<RawSignalItem>, String> {
    let client = recency_http_client()?;
    let search_q = format!("all:{query}");
    let max_res = (PER_SOURCE_FETCH_LIMIT / 2).max(5).to_string();

    let resp = client
        .get("https://export.arxiv.org/api/query")
        .query(&[
            ("search_query", search_q.as_str()),
            ("sortBy", "submittedDate"),
            ("sortOrder", "descending"),
            ("max_results", max_res.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("arXiv request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("arXiv returned HTTP {}", resp.status()));
    }
    let xml = resp
        .text()
        .await
        .map_err(|e| format!("arXiv body read failed: {e}"))?;
    Ok(parse_arxiv_atom(&xml))
}

async fn fetch_polymarket(query: &str) -> Result<Vec<RawSignalItem>, String> {
    let client = recency_http_client()?;
    let limit = PER_SOURCE_FETCH_LIMIT.to_string();

    let resp = client
        .get("https://gamma-api.polymarket.com/public-search")
        .header("Accept", "application/json")
        .query(&[("q", query), ("limit_per_type", limit.as_str())])
        .send()
        .await
        .map_err(|e| format!("Polymarket request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Polymarket returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Polymarket JSON decode failed: {e}"))?;
    Ok(parse_polymarket_json(&body))
}

async fn fetch_web(query: &str) -> Result<Vec<RawSignalItem>, String> {
    let results = WebSearchService::search_structured(query, 8)
        .await
        .map_err(|e| format!("Web search failed: {e}"))?;
    Ok(results
        .into_iter()
        .map(|r| RawSignalItem {
            source: ResearchSourceKind::Web,
            title: clean_inline_text(&r.title, 180),
            url: r.url,
            snippet: clean_inline_text(&r.snippet, MAX_SNIPPET_CHARS),
            author: None,
            community: None,
            published_epoch: None,
            engagement_primary: 0.0,
            engagement_secondary: 0.0,
            metric_label: "web baseline".to_string(),
            hn_object_id: None,
            reddit_permalink: None,
        })
        .collect())
}

// ============================================================================
// Pure Offline-Testable Platform Parsers (Zero Regex, Zero Unwrap)
// ============================================================================

/// Parses Hacker News Algolia `v1/search` JSON response.
#[must_use]
pub fn parse_hn_json(root: &Value) -> Vec<RawSignalItem> {
    let Some(hits) = root.get("hits").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(hits.len());
    for hit in hits {
        let title = hit
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let object_id = hit
            .get("objectID")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let url = hit
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("https://news.ycombinator.com/item?id={object_id}"));
        if title.is_empty() || url.is_empty() {
            continue;
        }
        let points = hit.get("points").and_then(Value::as_f64).unwrap_or(0.0);
        let comments = hit
            .get("num_comments")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let author = hit
            .get("author")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let published_epoch = hit.get("created_at_i").and_then(Value::as_i64).or_else(|| {
            hit.get("created_at")
                .and_then(Value::as_str)
                .and_then(parse_iso_timestamp)
        });
        let story_text = hit
            .get("story_text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let snippet = if story_text.trim().is_empty() {
            format!(
                "HN discussion ({} pts, {} comments)",
                points as u64, comments as u64
            )
        } else {
            clean_inline_text(&strip_simple_html_tags(story_text), MAX_SNIPPET_CHARS)
        };
        out.push(RawSignalItem {
            source: ResearchSourceKind::HackerNews,
            title: clean_inline_text(title, 180),
            url,
            snippet,
            author,
            community: Some("Hacker News".to_string()),
            published_epoch,
            engagement_primary: points,
            engagement_secondary: comments,
            metric_label: format!("{} pts · {} comments", points as u64, comments as u64),
            hn_object_id: (!object_id.is_empty()).then(|| object_id.to_string()),
            reddit_permalink: None,
        });
    }
    out
}

/// Parses Reddit `/search.json` Listing JSON response.
#[must_use]
pub fn parse_reddit_json(root: &Value) -> Vec<RawSignalItem> {
    let Some(children) = root
        .get("data")
        .and_then(|d| d.get("children"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(children.len());
    for child in children {
        let Some(data) = child.get("data") else {
            continue;
        };
        let title = data
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let permalink = data
            .get("permalink")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let url = if !permalink.is_empty() {
            format!("https://www.reddit.com{permalink}")
        } else {
            data.get("url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        if title.is_empty() || url.is_empty() {
            continue;
        }
        let score = data.get("score").and_then(Value::as_f64).unwrap_or(0.0);
        let comments = data
            .get("num_comments")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let upvote_ratio = data
            .get("upvote_ratio")
            .and_then(Value::as_f64)
            .unwrap_or(0.75)
            .clamp(0.1, 1.0);
        let subreddit = data
            .get("subreddit_name_prefixed")
            .and_then(Value::as_str)
            .or_else(|| data.get("subreddit").and_then(Value::as_str))
            .map(|s| {
                if s.starts_with("r/") {
                    s.to_string()
                } else {
                    format!("r/{s}")
                }
            });
        let author = data
            .get("author")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "[deleted]")
            .map(|s| format!("u/{s}"));
        let published_epoch = data
            .get("created_utc")
            .and_then(Value::as_f64)
            .map(|t| t as i64);
        let selftext = data
            .get("selftext")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let snippet = if selftext.trim().is_empty() {
            format!(
                "{} ({} upvotes, {} comments)",
                subreddit.as_deref().unwrap_or("Reddit"),
                score as i64,
                comments as u64
            )
        } else {
            clean_inline_text(selftext, MAX_SNIPPET_CHARS)
        };
        out.push(RawSignalItem {
            source: ResearchSourceKind::Reddit,
            title: clean_inline_text(title, 180),
            url,
            snippet,
            author,
            community: subreddit,
            published_epoch,
            engagement_primary: score.max(0.0) * upvote_ratio,
            engagement_secondary: comments,
            metric_label: format!(
                "{} pts ({:.0}% up) · {} comments",
                score as i64,
                upvote_ratio * 100.0,
                comments as u64
            ),
            hn_object_id: None,
            reddit_permalink: (!permalink.is_empty()).then(|| permalink.to_string()),
        });
    }
    out
}

/// Parses GitHub `/search/repositories` JSON response.
#[must_use]
pub fn parse_github_repos_json(root: &Value) -> Vec<RawSignalItem> {
    let Some(items) = root.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let full_name = item
            .get("full_name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let url = item
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if full_name.is_empty() || url.is_empty() {
            continue;
        }
        let desc = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let stars = item
            .get("stargazers_count")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let forks = item
            .get("forks_count")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let lang = item
            .get("language")
            .and_then(Value::as_str)
            .map(str::to_string);
        let published_epoch = item
            .get("pushed_at")
            .or_else(|| item.get("updated_at"))
            .and_then(Value::as_str)
            .and_then(parse_iso_timestamp);
        out.push(RawSignalItem {
            source: ResearchSourceKind::GitHub,
            title: clean_inline_text(full_name, 160),
            url: url.to_string(),
            snippet: clean_inline_text(desc, MAX_SNIPPET_CHARS),
            author: item
                .get("owner")
                .and_then(|o| o.get("login"))
                .and_then(Value::as_str)
                .map(str::to_string),
            community: lang.map(|l| format!("GitHub/{l}")),
            published_epoch,
            engagement_primary: stars,
            engagement_secondary: forks,
            metric_label: format!("{} ★ · {} forks", stars as u64, forks as u64),
            hn_object_id: None,
            reddit_permalink: None,
        });
    }
    out
}

/// Parses GitHub `/search/issues` JSON response.
#[must_use]
pub fn parse_github_issues_json(root: &Value) -> Vec<RawSignalItem> {
    let Some(items) = root.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let url = item
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if title.is_empty() || url.is_empty() {
            continue;
        }
        let reactions = item
            .get("reactions")
            .and_then(|r| r.get("total_count"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let comments = item.get("comments").and_then(Value::as_f64).unwrap_or(0.0);
        let body = item.get("body").and_then(Value::as_str).unwrap_or_default();
        let published_epoch = item
            .get("updated_at")
            .or_else(|| item.get("created_at"))
            .and_then(Value::as_str)
            .and_then(parse_iso_timestamp);
        out.push(RawSignalItem {
            source: ResearchSourceKind::GitHub,
            title: clean_inline_text(title, 180),
            url: url.to_string(),
            snippet: clean_inline_text(body, MAX_SNIPPET_CHARS),
            author: item
                .get("user")
                .and_then(|u| u.get("login"))
                .and_then(Value::as_str)
                .map(str::to_string),
            community: Some("GitHub Issue/PR".to_string()),
            published_epoch,
            engagement_primary: reactions,
            engagement_secondary: comments,
            metric_label: format!(
                "{} reactions · {} comments",
                reactions as u64, comments as u64
            ),
            hn_object_id: None,
            reddit_permalink: None,
        });
    }
    out
}

/// Parses arXiv Atom XML response using `minicode`'s zero-regex `doc_convert::xml` DOM parser.
#[must_use]
pub fn parse_arxiv_atom(xml: &str) -> Vec<RawSignalItem> {
    let Some(root) = parse_xml_tree(xml) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in root.child_elements("entry") {
        let title = entry
            .first_child("title")
            .map(|n| clean_inline_text(&n.collect_text(), 180))
            .unwrap_or_default();
        let url = entry
            .first_child("id")
            .map(|n| n.collect_text().trim().to_string())
            .unwrap_or_default();
        if title.is_empty() || url.is_empty() {
            continue;
        }
        let summary = entry
            .first_child("summary")
            .map(|n| clean_inline_text(&n.collect_text(), MAX_SNIPPET_CHARS))
            .unwrap_or_default();
        let published_epoch = entry
            .first_child("published")
            .or_else(|| entry.first_child("updated"))
            .and_then(|n| parse_iso_timestamp(n.collect_text().trim()));
        let first_author = entry
            .first_child("author")
            .and_then(|a| a.first_child("name"))
            .map(|n| clean_inline_text(&n.collect_text(), 80));
        let category = entry
            .first_child("primary_category")
            .and_then(|c| c.attr("term"))
            .map(|c| format!("arXiv:{c}"));
        out.push(RawSignalItem {
            source: ResearchSourceKind::Arxiv,
            title,
            url,
            snippet: summary,
            author: first_author,
            community: category.or_else(|| Some("arXiv".to_string())),
            published_epoch,
            engagement_primary: 10.0,
            engagement_secondary: 0.0,
            metric_label: "recent preprint".to_string(),
            hn_object_id: None,
            reddit_permalink: None,
        });
    }
    out
}

/// Parses Polymarket Gamma `public-search` JSON response (events + nested markets).
#[must_use]
pub fn parse_polymarket_json(root: &Value) -> Vec<RawSignalItem> {
    let Some(events) = root.get("events").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ev in events {
        let title = ev
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let slug = ev
            .get("slug")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if title.is_empty() || slug.is_empty() {
            continue;
        }
        let url = format!("https://polymarket.com/event/{slug}");
        let volume = json_as_f64(ev.get("volume"));
        let liquidity = json_as_f64(ev.get("liquidity"));
        let published_epoch = ev
            .get("updatedAt")
            .or_else(|| ev.get("createdAt"))
            .and_then(Value::as_str)
            .and_then(parse_iso_timestamp);
        let desc = ev
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        out.push(RawSignalItem {
            source: ResearchSourceKind::Polymarket,
            title: clean_inline_text(title, 180),
            url,
            snippet: clean_inline_text(desc, MAX_SNIPPET_CHARS),
            author: None,
            community: Some("Polymarket".to_string()),
            published_epoch,
            engagement_primary: volume,
            engagement_secondary: liquidity,
            metric_label: format!(
                "${} vol · ${} liq",
                format_compact_usd(volume),
                format_compact_usd(liquidity)
            ),
            hn_object_id: None,
            reddit_permalink: None,
        });
    }
    out
}

/// Parses Bluesky ATProto `app.bsky.feed.searchPosts` JSON response.
#[must_use]
pub fn parse_bluesky_json(root: &Value) -> Vec<RawSignalItem> {
    let Some(posts) = root.get("posts").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(posts.len());
    for post in posts {
        let handle = post
            .get("author")
            .and_then(|a| a.get("handle"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let uri = post
            .get("uri")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let text = post
            .get("record")
            .and_then(|r| r.get("text"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if text.is_empty() || handle.is_empty() {
            continue;
        }
        let rkey = uri.rsplit('/').next().unwrap_or_default();
        let url = if !rkey.is_empty() {
            format!("https://bsky.app/profile/{handle}/post/{rkey}")
        } else {
            format!("https://bsky.app/profile/{handle}")
        };
        let likes = post.get("likeCount").and_then(Value::as_f64).unwrap_or(0.0);
        let reposts = post
            .get("repostCount")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let replies = post
            .get("replyCount")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let published_epoch = post
            .get("record")
            .and_then(|r| r.get("createdAt"))
            .or_else(|| post.get("indexedAt"))
            .and_then(Value::as_str)
            .and_then(parse_iso_timestamp);
        let title_line = text.lines().next().unwrap_or(text);
        out.push(RawSignalItem {
            source: ResearchSourceKind::Bluesky,
            title: clean_inline_text(title_line, 140),
            url,
            snippet: clean_inline_text(text, MAX_SNIPPET_CHARS),
            author: Some(format!("@{handle}")),
            community: Some("Bluesky".to_string()),
            published_epoch,
            engagement_primary: likes + reposts * 2.0,
            engagement_secondary: replies,
            metric_label: format!(
                "{} likes · {} reposts · {} replies",
                likes as u64, reposts as u64, replies as u64
            ),
            hn_object_id: None,
            reddit_permalink: None,
        });
    }
    out
}

/// Parses Lobste.rs `/search.json` response (accepts either array or `{ "results": [...] }`).
#[must_use]
pub fn parse_lobsters_json(root: &Value) -> Vec<RawSignalItem> {
    let arr_opt = root
        .as_array()
        .or_else(|| root.get("results").and_then(Value::as_array));
    let Some(stories) = arr_opt else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(stories.len());
    for story in stories {
        let title = story
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let url = story
            .get("url")
            .and_then(Value::as_str)
            .filter(|u| !u.trim().is_empty())
            .or_else(|| story.get("comments_url").and_then(Value::as_str))
            .unwrap_or_default()
            .trim();
        if title.is_empty() || url.is_empty() {
            continue;
        }
        let score = story.get("score").and_then(Value::as_f64).unwrap_or(0.0);
        let comments = story
            .get("comment_count")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let tags: Vec<&str> = story
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let desc = story
            .get("description_plain")
            .or_else(|| story.get("description"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let snippet = if desc.trim().is_empty() {
            if tags.is_empty() {
                format!(
                    "Lobste.rs story ({} pts, {} comments)",
                    score as u64, comments as u64
                )
            } else {
                format!(
                    "Tags: {} ({} pts, {} comments)",
                    tags.join(", "),
                    score as u64,
                    comments as u64
                )
            }
        } else {
            clean_inline_text(desc, MAX_SNIPPET_CHARS)
        };
        let published_epoch = story
            .get("created_at")
            .and_then(Value::as_str)
            .and_then(parse_iso_timestamp);
        let author = story
            .get("submitter_user")
            .and_then(|u| {
                u.as_str()
                    .or_else(|| u.get("username").and_then(Value::as_str))
            })
            .map(str::to_string);
        out.push(RawSignalItem {
            source: ResearchSourceKind::Lobsters,
            title: clean_inline_text(title, 180),
            url: url.to_string(),
            snippet,
            author,
            community: Some("Lobste.rs".to_string()),
            published_epoch,
            engagement_primary: score,
            engagement_secondary: comments,
            metric_label: format!("{} pts · {} comments", score as u64, comments as u64),
            hn_object_id: None,
            reddit_permalink: None,
        });
    }
    out
}

/// Parses Dev.to `/api/articles` JSON array response.
#[must_use]
pub fn parse_devto_json(root: &Value) -> Vec<RawSignalItem> {
    let Some(articles) = root.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(articles.len());
    for art in articles {
        let title = art
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let url = art
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if title.is_empty() || url.is_empty() {
            continue;
        }
        let desc = art
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let reactions = art
            .get("positive_reactions_count")
            .or_else(|| art.get("public_reactions_count"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let comments = art
            .get("comments_count")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let published_epoch = art
            .get("published_timestamp")
            .or_else(|| art.get("published_at"))
            .and_then(Value::as_str)
            .and_then(parse_iso_timestamp);
        let author = art
            .get("user")
            .and_then(|u| u.get("username").or_else(|| u.get("name")))
            .and_then(Value::as_str)
            .map(str::to_string);
        out.push(RawSignalItem {
            source: ResearchSourceKind::DevTo,
            title: clean_inline_text(title, 180),
            url: url.to_string(),
            snippet: clean_inline_text(desc, MAX_SNIPPET_CHARS),
            author,
            community: Some("Dev.to".to_string()),
            published_epoch,
            engagement_primary: reactions,
            engagement_secondary: comments,
            metric_label: format!(
                "{} reactions · {} comments",
                reactions as u64, comments as u64
            ),
            hn_object_id: None,
            reddit_permalink: None,
        });
    }
    out
}

fn json_as_f64(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn format_compact_usd(val: f64) -> String {
    if val >= 1_000_000.0 {
        format!("{:.1}M", val / 1_000_000.0)
    } else if val >= 1_000.0 {
        format!("{:.1}k", val / 1_000.0)
    } else {
        format!("{:.0}", val.max(0.0))
    }
}

fn parse_iso_timestamp(raw: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(raw.trim())
        .ok()
        .map(|dt| dt.timestamp())
}

/// Strips inline HTML tags via a single-pass finite state machine (zero regex).
pub(crate) fn strip_simple_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

pub(crate) fn clean_inline_text(raw: &str, max_chars: usize) -> String {
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut iter = collapsed.chars();
    let truncated: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{}...", truncated.trim_end())
    } else {
        truncated
    }
}
