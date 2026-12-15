use super::dedup::{canonicalize_url, deduplicate_and_converge};
use super::sources::{
    parse_arxiv_atom, parse_github_issues_json, parse_github_repos_json, parse_hn_json,
    parse_polymarket_json, parse_reddit_json,
};
use super::{RawSignalItem, RecencyResearchEngine, ResearchSourceKind};
use serde_json::json;

const NOW_EPOCH: i64 = 1_760_000_000; // Deterministic fixed test clock

#[test]
fn test_canonicalize_url_strips_tracking_www_and_fragments() {
    let a = canonicalize_url(
        "https://www.Example.com/blog/rust-2026/?utm_source=hn&ref=front&id=42#top",
    );
    let b = canonicalize_url("https://example.com/blog/rust-2026?id=42&fbclid=xyz123");
    assert_eq!(a, "example.com/blog/rust-2026?id=42");
    assert_eq!(a, b);

    let mobile = canonicalize_url("https://old.reddit.com/r/rust/comments/abc/?utm_medium=web");
    assert_eq!(mobile, "reddit.com/r/rust/comments/abc");
}

#[test]
fn test_dedup_enriches_metadata_and_preserves_cross_source_convergence() {
    let web_thin = RawSignalItem {
        source: ResearchSourceKind::Web,
        title: "Tokio 1.50 releases zero-copy io_uring runtime".to_string(),
        url: "https://tokio.rs/blog/2026-io-uring?utm_source=search".to_string(),
        snippet: "Short web snippet.".to_string(),
        author: None,
        community: None,
        published_epoch: None,
        engagement_primary: 0.0,
        engagement_secondary: 0.0,
        metric_label: "web baseline".to_string(),
    };
    let hn_rich = RawSignalItem {
        source: ResearchSourceKind::HackerNews,
        title: "Tokio 1.50 releases zero-copy io_uring runtime".to_string(),
        url: "https://www.tokio.rs/blog/2026-io-uring/".to_string(),
        snippet: "Detailed HN thread discussing production latency benchmarks and zero-copy io_uring buffers in Tokio 1.50.".to_string(),
        author: Some("carllerche".to_string()),
        community: Some("Hacker News".to_string()),
        published_epoch: Some(NOW_EPOCH - 2 * 86_400),
        engagement_primary: 420.0,
        engagement_secondary: 185.0,
        metric_label: "420 pts · 185 comments".to_string(),
    };
    let reddit_mirror = RawSignalItem {
        source: ResearchSourceKind::Reddit,
        title: "Tokio 1.50 releases zero-copy io_uring runtime!".to_string(),
        url: "https://www.reddit.com/r/rust/comments/xyz/tokio_150_io_uring/".to_string(),
        snippet: "Benchmarks on Linux 6.12 show 28% lower p99 tail latency.".to_string(),
        author: Some("u/rustacean".to_string()),
        community: Some("r/rust".to_string()),
        published_epoch: Some(NOW_EPOCH - 86_400),
        engagement_primary: 310.0,
        engagement_secondary: 92.0,
        metric_label: "310 pts (97% up) · 92 comments".to_string(),
    };

    let (clusters, merged) = deduplicate_and_converge(vec![web_thin, hn_rich, reddit_mirror]);
    assert_eq!(merged, 2);
    assert_eq!(clusters.len(), 1);
    let c = &clusters[0];
    assert_eq!(c.sources.len(), 3);
    assert!(c.sources.contains(&ResearchSourceKind::HackerNews));
    assert!(c.sources.contains(&ResearchSourceKind::Reddit));
    assert!(c.sources.contains(&ResearchSourceKind::Web));
    // Keeps fresher timestamp & richer snippet
    assert_eq!(c.representative.published_epoch, Some(NOW_EPOCH - 86_400));
    assert!(c
        .representative
        .snippet
        .contains("production latency benchmarks"));
    assert!(!c.alternate_urls.is_empty());
}

#[test]
fn test_entity_grounding_gate_crushes_viral_off_topic_and_enforces_stale_cutoff() {
    let grounded_modest = RawSignalItem {
        source: ResearchSourceKind::HackerNews,
        title: "Ratatui 0.30 immediate-mode layout benchmark findings".to_string(),
        url: "https://example.org/ratatui-030".to_string(),
        snippet: "Practical migration guide and frame-time benchmarks for Ratatui 0.30 TUI apps."
            .to_string(),
        author: Some("dev1".to_string()),
        community: Some("Hacker News".to_string()),
        published_epoch: Some(NOW_EPOCH - 3 * 86_400),
        engagement_primary: 45.0,
        engagement_secondary: 18.0,
        metric_label: "45 pts · 18 comments".to_string(),
    };
    let viral_off_topic = RawSignalItem {
        source: ResearchSourceKind::HackerNews,
        title: "Show HN: New recipe manager for sourdough bread baking".to_string(),
        url: "https://example.org/sourdough".to_string(),
        snippet: "Best open-source kitchen planner with hydration calculator and timers."
            .to_string(),
        author: Some("baker".to_string()),
        community: Some("Hacker News".to_string()),
        published_epoch: Some(NOW_EPOCH - 86_400),
        engagement_primary: 12_000.0,
        engagement_secondary: 950.0,
        metric_label: "12000 pts · 950 comments".to_string(),
    };
    let stale_item = RawSignalItem {
        source: ResearchSourceKind::HackerNews,
        title: "Ratatui 0.20 old announcement".to_string(),
        url: "https://example.org/ratatui-old".to_string(),
        snippet: "Released 95 days ago.".to_string(),
        author: None,
        community: Some("Hacker News".to_string()),
        published_epoch: Some(NOW_EPOCH - 95 * 86_400),
        engagement_primary: 900.0,
        engagement_secondary: 200.0,
        metric_label: "900 pts · 200 comments".to_string(),
    };

    let briefing = RecencyResearchEngine::synthesize_briefing(
        "ratatui 0.30 layout benchmarks",
        vec![viral_off_topic, stale_item, grounded_modest],
        vec![(ResearchSourceKind::HackerNews, 3)],
        Vec::new(),
        30,
        NOW_EPOCH,
        5,
    );

    assert_eq!(briefing.dropped_stale, 1);
    assert_eq!(briefing.demoted_ungrounded, 1);
    assert_eq!(briefing.signals.len(), 2);
    assert!(
        briefing.signals[0].title.contains("Ratatui 0.30"),
        "grounded item must outrank viral off-topic post: {:?}",
        briefing.signals
    );
    assert!(briefing.signals[0].final_score > briefing.signals[1].final_score * 3.0);

    let md = RecencyResearchEngine::format_briefing(&briefing);
    assert!(md.contains("Recent Community & Developer Signal Briefing"));
    assert!(md.contains("1 stale dropped"));
    assert!(md.contains("1 off-topic demoted"));
}

#[test]
fn test_all_five_platform_parsers_offline() {
    let hn = parse_hn_json(&json!({
        "hits": [{
            "objectID": "4242",
            "title": "Rust 1.90 released",
            "url": "https://blog.rust-lang.org/rust-1.90",
            "points": 512,
            "num_comments": 210,
            "author": "nikomatsakis",
            "created_at_i": NOW_EPOCH - 7200
        }]
    }));
    assert_eq!(hn.len(), 1);
    assert_eq!(hn[0].engagement_primary, 512.0);
    assert_eq!(hn[0].published_epoch, Some(NOW_EPOCH - 7200));

    let reddit = parse_reddit_json(&json!({
        "data": {
            "children": [{
                "data": {
                    "title": "Hands-on review of Cargo workspace builds",
                    "permalink": "/r/rust/comments/123/cargo_builds/",
                    "score": 180,
                    "num_comments": 64,
                    "upvote_ratio": 0.95,
                    "subreddit": "rust",
                    "author": "ferris_dev",
                    "created_utc": (NOW_EPOCH - 86_400) as f64,
                    "selftext": "Measured 40% faster incremental builds."
                }
            }]
        }
    }));
    assert_eq!(reddit.len(), 1);
    assert_eq!(reddit[0].community.as_deref(), Some("r/rust"));
    assert!(reddit[0].url.starts_with("https://www.reddit.com/r/rust/"));

    let gh_repos = parse_github_repos_json(&json!({
        "items": [{
            "full_name": "ratatui/ratatui",
            "html_url": "https://github.com/ratatui/ratatui",
            "description": "Rust library to cook up terminal user interfaces",
            "stargazers_count": 15000,
            "forks_count": 500,
            "language": "Rust",
            "pushed_at": "2026-10-01T12:00:00Z",
            "owner": { "login": "ratatui" }
        }]
    }));
    assert_eq!(gh_repos.len(), 1);
    assert_eq!(gh_repos[0].engagement_primary, 15000.0);

    let gh_issues = parse_github_issues_json(&json!({
        "items": [{
            "title": "Support zero-copy rendering in terminal backend",
            "html_url": "https://github.com/ratatui/ratatui/issues/999",
            "body": "Proposal for zero-copy cell buffers.",
            "comments": 24,
            "reactions": { "total_count": 38 },
            "updated_at": "2026-10-02T09:30:00Z",
            "user": { "login": "aswin" }
        }]
    }));
    assert_eq!(gh_issues.len(), 1);
    assert_eq!(gh_issues[0].engagement_primary, 38.0);

    let arxiv_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom">
      <entry>
        <id>http://arxiv.org/abs/2605.23904v1</id>
        <title>SkillOpt: Bounded Text-Space Skill Optimization</title>
        <summary>We present bounded text-space updates for autonomous agents.</summary>
        <published>2026-09-20T18:00:00Z</published>
        <author><name>Jane Researcher</name></author>
        <arxiv:primary_category term="cs.AI" />
      </entry>
    </feed>"#;
    let papers = parse_arxiv_atom(arxiv_xml);
    assert_eq!(papers.len(), 1);
    assert_eq!(papers[0].community.as_deref(), Some("arXiv:cs.AI"));
    assert!(papers[0].published_epoch.is_some());

    let poly = parse_polymarket_json(&json!({
        "events": [{
            "title": "Will Rust enter TIOBE top 10 in 2026?",
            "slug": "rust-tiobe-top-10-2026",
            "description": "Resolves YES if Rust ranks in top 10.",
            "volume": "245000.5",
            "liquidity": 48000,
            "updatedAt": "2026-10-05T10:00:00Z"
        }]
    }));
    assert_eq!(poly.len(), 1);
    assert_eq!(
        poly[0].url,
        "https://polymarket.com/event/rust-tiobe-top-10-2026"
    );
    assert!(poly[0].metric_label.contains("$245.0k vol"));
}
