use super::dedup::{canonicalize_url, deduplicate_and_converge};
use super::enrichment::{parse_hn_top_comments, parse_reddit_top_comments};
use super::history::SightingLedger;
use super::sources::{
    parse_arxiv_atom, parse_bluesky_json, parse_devto_json, parse_github_issues_json,
    parse_github_repos_json, parse_hn_json, parse_lobsters_json, parse_polymarket_json,
    parse_reddit_json,
};
use super::{RawSignalItem, RecencyResearchEngine, ResearchSourceKind, SignalDelta};
use serde_json::json;

const NOW_EPOCH: i64 = 1_760_000_000; // Deterministic fixed test clock

fn raw_item(
    source: ResearchSourceKind,
    title: &str,
    url: &str,
    snippet: &str,
    published_epoch: Option<i64>,
    primary: f64,
    secondary: f64,
    metric_label: &str,
) -> RawSignalItem {
    RawSignalItem {
        source,
        title: title.to_string(),
        url: url.to_string(),
        snippet: snippet.to_string(),
        author: None,
        community: Some(source.descriptor().label.to_string()),
        published_epoch,
        engagement_primary: primary,
        engagement_secondary: secondary,
        metric_label: metric_label.to_string(),
        hn_object_id: None,
        reddit_permalink: None,
    }
}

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
    let web_thin = raw_item(
        ResearchSourceKind::Web,
        "Tokio 1.50 releases zero-copy io_uring runtime",
        "https://tokio.rs/blog/2026-io-uring?utm_source=search",
        "Short web snippet.",
        None,
        0.0,
        0.0,
        "web baseline",
    );
    let mut hn_rich = raw_item(
        ResearchSourceKind::HackerNews,
        "Tokio 1.50 releases zero-copy io_uring runtime",
        "https://www.tokio.rs/blog/2026-io-uring/",
        "Detailed HN thread discussing production latency benchmarks and zero-copy io_uring buffers in Tokio 1.50.",
        Some(NOW_EPOCH - 2 * 86_400),
        420.0,
        185.0,
        "420 pts · 185 comments",
    );
    hn_rich.author = Some("carllerche".to_string());
    hn_rich.hn_object_id = Some("998877".to_string());

    let mut reddit_mirror = raw_item(
        ResearchSourceKind::Reddit,
        "Tokio 1.50 releases zero-copy io_uring runtime!",
        "https://www.reddit.com/r/rust/comments/xyz/tokio_150_io_uring/",
        "Benchmarks on Linux 6.12 show 28% lower p99 tail latency.",
        Some(NOW_EPOCH - 86_400),
        310.0,
        92.0,
        "310 pts (97% up) · 92 comments",
    );
    reddit_mirror.reddit_permalink = Some("/r/rust/comments/xyz/tokio_150_io_uring/".to_string());

    let (clusters, merged) = deduplicate_and_converge(vec![web_thin, hn_rich, reddit_mirror]);
    assert_eq!(merged, 2);
    assert_eq!(clusters.len(), 1);
    let c = &clusters[0];
    assert_eq!(c.sources.len(), 3);
    assert_eq!(c.hn_object_id.as_deref(), Some("998877"));
    assert_eq!(
        c.reddit_permalink.as_deref(),
        Some("/r/rust/comments/xyz/tokio_150_io_uring/")
    );
    assert_eq!(c.representative.published_epoch, Some(NOW_EPOCH - 86_400));
    assert!(c
        .representative
        .snippet
        .contains("production latency benchmarks"));
    assert!(!c.alternate_urls.is_empty());
}

#[test]
fn test_entity_grounding_gate_crushes_viral_off_topic_and_enforces_stale_cutoff() {
    let grounded_modest = raw_item(
        ResearchSourceKind::HackerNews,
        "Ratatui 0.30 immediate-mode layout benchmark findings",
        "https://example.org/ratatui-030",
        "Practical migration guide and frame-time benchmarks for Ratatui 0.30 TUI apps.",
        Some(NOW_EPOCH - 3 * 86_400),
        45.0,
        18.0,
        "45 pts · 18 comments",
    );
    let viral_off_topic = raw_item(
        ResearchSourceKind::HackerNews,
        "Show HN: New recipe manager for sourdough bread baking",
        "https://example.org/sourdough",
        "Best open-source kitchen planner with hydration calculator and timers.",
        Some(NOW_EPOCH - 86_400),
        12_000.0,
        950.0,
        "12000 pts · 950 comments",
    );
    let stale_item = raw_item(
        ResearchSourceKind::HackerNews,
        "Ratatui 0.20 old announcement",
        "https://example.org/ratatui-old",
        "Released 95 days ago.",
        Some(NOW_EPOCH - 95 * 86_400),
        900.0,
        200.0,
        "900 pts · 200 comments",
    );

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
    assert!(briefing.signals[0].title.contains("Ratatui 0.30"));
    assert!(briefing.signals[0].final_score > briefing.signals[1].final_score * 3.0);

    let md = RecencyResearchEngine::format_briefing(&briefing);
    assert!(md.contains("Recent Community & Developer Signal Briefing"));
    assert!(md.contains("1 stale dropped"));
    assert!(md.contains("1 off-topic demoted"));
}

#[test]
fn test_all_eight_platform_parsers_and_phase2_comment_enrichment_offline() {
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
    assert_eq!(hn[0].hn_object_id.as_deref(), Some("4242"));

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
    assert_eq!(
        reddit[0].reddit_permalink.as_deref(),
        Some("/r/rust/comments/123/cargo_builds/")
    );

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

    let bsky = parse_bluesky_json(&json!({
        "posts": [{
            "uri": "at://did:plc:abc/app.bsky.feed.post/3kxyz",
            "author": { "handle": "rustdev.bsky.social" },
            "record": {
                "text": "Forge zero-LLVM codegen cut our incremental test compile from 45s to 4s!",
                "createdAt": "2026-10-04T15:00:00Z"
            },
            "likeCount": 140,
            "repostCount": 32,
            "replyCount": 19
        }]
    }));
    assert_eq!(bsky.len(), 1);
    assert_eq!(
        bsky[0].url,
        "https://bsky.app/profile/rustdev.bsky.social/post/3kxyz"
    );
    assert_eq!(bsky[0].source, ResearchSourceKind::Bluesky);

    let lob = parse_lobsters_json(&json!([{
        "title": "Writing a zero-LLVM Rust backend from MIR",
        "url": "https://example.org/zero-llvm-mir",
        "score": 92,
        "comment_count": 41,
        "tags": ["rust", "compilers"],
        "created_at": "2026-10-03T11:00:00Z",
        "submitter_user": "compiler_hacker"
    }]));
    assert_eq!(lob.len(), 1);
    assert_eq!(lob[0].source, ResearchSourceKind::Lobsters);
    assert!(lob[0].snippet.contains("rust, compilers"));

    let devto = parse_devto_json(&json!([{
        "title": "Shipping Ratatui diagrams without Kitty or Sixel",
        "url": "https://dev.to/aswin/ratatui-diagrams",
        "description": "4-bit bitmask junctions and 2x4 Braille charts in pure Rust.",
        "positive_reactions_count": 115,
        "comments_count": 14,
        "published_timestamp": "2026-10-02T08:00:00Z",
        "user": { "username": "aswin" }
    }]));
    assert_eq!(devto.len(), 1);
    assert_eq!(devto[0].source, ResearchSourceKind::DevTo);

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

    // Phase-2 HN & Reddit top-comment enrichment parsers
    let hn_comments = parse_hn_top_comments(
        &json!({
            "children": [
                {
                    "author": "perf_eng",
                    "text": "<p>We tested this in prod for two weeks and saw <b>35% lower memory</b> on musl containers.</p>",
                    "children": [{}, {}, {}]
                },
                {
                    "author": "short",
                    "text": "Cool!",
                    "children": []
                }
            ]
        }),
        3,
    );
    assert_eq!(hn_comments.len(), 1);
    assert!(hn_comments[0].contains("HN @perf_eng"));
    assert!(hn_comments[0].contains("35% lower memory"));

    let rd_comments = parse_reddit_top_comments(
        &json!([
            {},
            {
                "data": {
                    "children": [
                        {
                            "kind": "t1",
                            "data": {
                                "author": "AutoModerator",
                                "body": "Reminder to read the sidebar rules before posting here.",
                                "score": 999
                            }
                        },
                        {
                            "kind": "t1",
                            "data": {
                                "author": "systems_dev",
                                "body": "The shared build store works great with git worktrees on Btrfs reflinks.",
                                "score": 87
                            }
                        }
                    ]
                }
            }
        ]),
        3,
    );
    assert_eq!(rd_comments.len(), 1);
    assert!(rd_comments[0].contains("Reddit u/systems_dev (87 pts)"));
    assert!(rd_comments[0].contains("Btrfs reflinks"));
}

#[test]
fn test_persistent_sighting_ledger_tracks_new_rising_and_seen_deltas() {
    let dir = tempfile::tempdir().expect("tempdir");
    let item1 = raw_item(
        ResearchSourceKind::HackerNews,
        "Forge Rust backend benchmarks",
        "https://example.org/forge-bench",
        "Compile speed benchmarks across real Rust workspaces.",
        Some(NOW_EPOCH - 86_400),
        100.0,
        20.0,
        "100 pts · 20 comments",
    );

    let mut run1 = RecencyResearchEngine::synthesize_briefing(
        "forge rust benchmarks",
        vec![item1.clone()],
        vec![(ResearchSourceKind::HackerNews, 1)],
        Vec::new(),
        30,
        NOW_EPOCH,
        5,
    );

    let mut ledger = SightingLedger::load(Some(dir.path()));
    let (had_prior_1, new_1) =
        ledger.annotate_and_update("forge rust benchmarks", &mut run1.signals, NOW_EPOCH);
    assert!(!had_prior_1);
    assert_eq!(new_1, 1);
    assert_eq!(run1.signals[0].delta_status, Some(SignalDelta::New));
    ledger.save(Some(dir.path())).expect("save ledger");

    // Second run: item1 grew sharply (+250 pts -> Rising), item2 is brand new (-> New)
    let mut item1_rising = item1;
    item1_rising.engagement_primary = 350.0;
    let item2_new = raw_item(
        ResearchSourceKind::Lobsters,
        "Forge worktree seed deep dive",
        "https://example.org/forge-worktree",
        "How CoW worktree seeding eliminates duplicate Rust rebuilds.",
        Some(NOW_EPOCH - 3_600),
        60.0,
        15.0,
        "60 pts · 15 comments",
    );

    let mut run2 = RecencyResearchEngine::synthesize_briefing(
        "forge rust benchmarks",
        vec![item1_rising, item2_new],
        vec![
            (ResearchSourceKind::HackerNews, 1),
            (ResearchSourceKind::Lobsters, 1),
        ],
        Vec::new(),
        30,
        NOW_EPOCH + 3600,
        5,
    );
    let mut ledger2 = SightingLedger::load(Some(dir.path()));
    let (had_prior_2, new_2) =
        ledger2.annotate_and_update("forge rust benchmarks", &mut run2.signals, NOW_EPOCH + 3600);
    run2.had_prior_history = had_prior_2;
    run2.new_since_last_check = new_2;

    assert!(had_prior_2);
    assert_eq!(new_2, 1);
    assert!(run2
        .signals
        .iter()
        .any(|s| matches!(s.delta_status, Some(SignalDelta::Rising { .. }))));
    assert!(run2
        .signals
        .iter()
        .any(|s| s.delta_status == Some(SignalDelta::New)));

    let md = RecencyResearchEngine::format_briefing(&run2);
    assert!(md.contains("Watchlist Delta"));
    assert!(md.contains("`[NEW]`"));
    assert!(md.contains("`[RISING +"));
}
