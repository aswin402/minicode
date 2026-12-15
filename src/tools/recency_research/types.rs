//! Core algebraic types and declarative source descriptors for the native
//! Recency & Community-Signal Research Engine (`last30days`-inspired, zero hardcoding).

use serde::{Deserialize, Serialize};

/// Supported community, developer, academic, market, and web signal sources (9 zero-config sources).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResearchSourceKind {
    HackerNews,
    Reddit,
    GitHub,
    Bluesky,
    Lobsters,
    DevTo,
    Arxiv,
    Polymarket,
    Web,
}

/// Declarative descriptor for a single research source (eliminates parallel `if/else` chains).
#[derive(Debug, Clone, Copy)]
pub struct SourceDescriptor {
    pub kind: ResearchSourceKind,
    pub slug: &'static str,
    pub label: &'static str,
    /// Engagement signal credibility prior relative to unverified SEO web snippets.
    pub signal_prior: f64,
    /// Multiplier applied to `window_days` (e.g. preprints move slower than social threads).
    pub window_multiplier: f64,
}

/// Single source of truth for all 9 supported sources and their relative signal priors.
pub const SOURCE_DESCRIPTORS: &[SourceDescriptor] = &[
    SourceDescriptor {
        kind: ResearchSourceKind::HackerNews,
        slug: "hn",
        label: "Hacker News",
        signal_prior: 1.00,
        window_multiplier: 1.0,
    },
    SourceDescriptor {
        kind: ResearchSourceKind::Reddit,
        slug: "reddit",
        label: "Reddit",
        signal_prior: 0.98,
        window_multiplier: 1.0,
    },
    SourceDescriptor {
        kind: ResearchSourceKind::GitHub,
        slug: "github",
        label: "GitHub",
        signal_prior: 1.02,
        window_multiplier: 1.0,
    },
    SourceDescriptor {
        kind: ResearchSourceKind::Bluesky,
        slug: "bluesky",
        label: "Bluesky",
        signal_prior: 0.96,
        window_multiplier: 1.0,
    },
    SourceDescriptor {
        kind: ResearchSourceKind::Lobsters,
        slug: "lobsters",
        label: "Lobste.rs",
        signal_prior: 1.01,
        window_multiplier: 1.0,
    },
    SourceDescriptor {
        kind: ResearchSourceKind::DevTo,
        slug: "devto",
        label: "Dev.to",
        signal_prior: 0.90,
        window_multiplier: 1.0,
    },
    SourceDescriptor {
        kind: ResearchSourceKind::Arxiv,
        slug: "arxiv",
        label: "arXiv",
        signal_prior: 0.94,
        window_multiplier: 3.0,
    },
    SourceDescriptor {
        kind: ResearchSourceKind::Polymarket,
        slug: "polymarket",
        label: "Polymarket",
        signal_prior: 0.96,
        window_multiplier: 1.5,
    },
    SourceDescriptor {
        kind: ResearchSourceKind::Web,
        slug: "web",
        label: "Web",
        signal_prior: 0.72,
        window_multiplier: 1.0,
    },
];

impl ResearchSourceKind {
    /// Returns the declarative metadata descriptor for this source.
    #[must_use]
    pub fn descriptor(self) -> &'static SourceDescriptor {
        SOURCE_DESCRIPTORS
            .iter()
            .find(|d| d.kind == self)
            .unwrap_or(&SOURCE_DESCRIPTORS[0])
    }

    /// Parses a source selector slug (`"hn"`, `"reddit"`, `"github"`, `"bluesky"`, `"lobsters"`, etc.).
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        let lower = raw.trim().to_ascii_lowercase();
        match lower.as_str() {
            "hn" | "hackernews" | "hacker_news" | "hacker-news" => Some(Self::HackerNews),
            "reddit" | "rd" => Some(Self::Reddit),
            "github" | "gh" => Some(Self::GitHub),
            "bluesky" | "bsky" => Some(Self::Bluesky),
            "lobsters" | "lobste.rs" => Some(Self::Lobsters),
            "devto" | "dev.to" | "dev" => Some(Self::DevTo),
            "arxiv" | "papers" => Some(Self::Arxiv),
            "polymarket" | "markets" => Some(Self::Polymarket),
            "web" | "search" => Some(Self::Web),
            _ => None,
        }
    }

    /// Default parallel source suite for zero-config recency research.
    #[must_use]
    pub fn default_suite() -> Vec<Self> {
        SOURCE_DESCRIPTORS.iter().map(|d| d.kind).collect()
    }
}

/// Configuration options for a recency-weighted multi-source research pass.
#[derive(Debug, Clone)]
pub struct RecencyOptions {
    /// Sliding recency window in days (`1..=90`, default `30`).
    pub window_days: u32,
    /// Maximum converged signals to surface in the final briefing (`1..=25`, default `10`).
    pub max_results: usize,
    /// Active source connectors to query in parallel.
    pub sources: Vec<ResearchSourceKind>,
}

impl Default for RecencyOptions {
    fn default() -> Self {
        Self {
            window_days: 30,
            max_results: 10,
            sources: ResearchSourceKind::default_suite(),
        }
    }
}

impl RecencyOptions {
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.window_days = self.window_days.clamp(1, 90);
        self.max_results = self.max_results.clamp(1, 25);
        if self.sources.is_empty() {
            self.sources = ResearchSourceKind::default_suite();
        }
        self
    }
}

/// A raw unranked item returned by an individual source connector.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawSignalItem {
    pub source: ResearchSourceKind,
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub author: Option<String>,
    pub community: Option<String>,
    /// Unix timestamp in seconds when published or last materially updated.
    pub published_epoch: Option<i64>,
    /// Primary engagement metric (e.g. upvotes, HN points, GitHub stars, Bluesky likes).
    pub engagement_primary: f64,
    /// Secondary discussion/density metric (e.g. comment count, reposts, reactions, liquidity).
    pub engagement_secondary: f64,
    /// Human-readable metric tag (e.g. `"412 pts · 189 comments"`).
    pub metric_label: String,
    /// Optional Hacker News Algolia `objectID` for Phase-2 top-comment enrichment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hn_object_id: Option<String>,
    /// Optional Reddit thread permalink (`/r/.../comments/...`) for Phase-2 top-comment enrichment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reddit_permalink: Option<String>,
}

impl RawSignalItem {
    /// Composite raw engagement used before log-scaled within-source normalization.
    #[inline]
    #[must_use]
    pub fn raw_engagement(&self) -> f64 {
        self.engagement_primary.max(0.0) + 1.5 * self.engagement_secondary.max(0.0)
    }

    /// Approximate richness score used to pick the most informative copy during deduplication.
    #[inline]
    #[must_use]
    pub fn richness_score(&self) -> usize {
        self.snippet.len()
            + self.title.len()
            + usize::from(self.published_epoch.is_some()) * 40
            + usize::from(self.author.is_some()) * 20
            + usize::from(self.community.is_some()) * 20
            + usize::from(self.raw_engagement() > 0.0) * 60
    }
}

/// Cross-run sighting delta classification persisted in `.minicode/research/sightings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SignalDelta {
    /// First time this URL/signal appeared for this topic query.
    New,
    /// Previously seen signal whose raw engagement grew materially since the last check.
    Rising { delta_engagement: f64 },
    /// Previously seen signal with stable engagement.
    Seen,
}

/// Deduplicated cluster of one or more corroborating items across platforms.
#[derive(Debug, Clone)]
pub struct MergedSignalCluster {
    pub canonical_url: String,
    pub representative: RawSignalItem,
    pub sources: Vec<ResearchSourceKind>,
    pub alternate_urls: Vec<String>,
    pub metric_labels: Vec<String>,
    /// Peak within-source engagement retained per source for fair normalization.
    pub per_source_engagement: Vec<(ResearchSourceKind, f64)>,
    pub hn_object_id: Option<String>,
    pub reddit_permalink: Option<String>,
}

/// Final ranked, entity-grounded, recency-decayed, cross-source converged signal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvergedSignal {
    pub canonical_url: String,
    pub title: String,
    pub url: String,
    pub alternate_urls: Vec<String>,
    pub snippet: String,
    pub author: Option<String>,
    pub community: Option<String>,
    pub primary_source: ResearchSourceKind,
    pub sources: Vec<ResearchSourceKind>,
    pub published_epoch: Option<i64>,
    pub metric_labels: Vec<String>,
    pub grounding_score: f64,
    pub lexical_score: f64,
    pub engagement_norm: f64,
    pub raw_engagement_peak: f64,
    pub recency_score: f64,
    pub convergence_boost: f64,
    pub final_score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hn_object_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reddit_permalink: Option<String>,
    /// Phase-2 enriched top community comments from HN / Reddit threads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub community_highlights: Vec<String>,
    /// Cross-run sighting delta status when persistent topic history is active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_status: Option<SignalDelta>,
}

/// Complete output of a recency-weighted multi-source research pass.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecencyBriefing {
    pub query: String,
    pub window_days: u32,
    pub now_epoch: i64,
    pub fetched_total: usize,
    pub dropped_stale: usize,
    pub merged_duplicates: usize,
    pub demoted_ungrounded: usize,
    pub new_since_last_check: usize,
    pub had_prior_history: bool,
    pub source_counts: Vec<(ResearchSourceKind, usize)>,
    pub source_errors: Vec<(ResearchSourceKind, String)>,
    pub signals: Vec<ConvergedSignal>,
}
