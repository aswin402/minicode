//! Unified Cross-Store Associative Relation Graph (`petgraph::DiGraph`),
//! Smooth Ebbinghaus Half-Life Hotness, and Personalized PageRank (PPR) Expansion.
//!
//! Bridges isolated knowledge silos (`mc://workspace/`, `mc://wiki/`, `mc://global/`,
//! `mc://memory/`, `mc://skills/`, `mc://sessions/`) via typed associative links so retrieving
//! one artifact (e.g. a Rust module) automatically surfaces causally linked ADRs, past solved
//! episodes, Bayesian gotchas, and skills — without ad-hoc score multipliers.

use chrono::Utc;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

/// Typed directed semantic relationship between two `mc://` context URIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    /// Target artifact was synthesized or distilled from source (e.g. memory <- session).
    DerivedFrom,
    /// Source explicitly replaces/invalidates target (bi-temporal supersession).
    Supersedes,
    /// Source episode/pattern/skill resolved an issue in target module/error.
    Solves,
    /// Explicit `[[wikilink]]`, ADR citation, or manifest reference.
    References,
    /// Automatically learned Hebbian association from co-retrieval & co-use in the same turn.
    CoRetrievedWith,
}

impl RelationKind {
    /// Base transition conductance weight for Personalized PageRank random walks.
    #[must_use]
    pub const fn base_conductance(self) -> f64 {
        match self {
            Self::Solves => 1.00,
            Self::Supersedes => 0.95,
            Self::DerivedFrom => 0.90,
            Self::References => 0.75,
            Self::CoRetrievedWith => 0.60,
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "derived_from" | "derived" => Some(Self::DerivedFrom),
            "supersedes" | "replaces" => Some(Self::Supersedes),
            "solves" | "fixes" => Some(Self::Solves),
            "references" | "links" | "mentions" => Some(Self::References),
            "co_retrieved_with" | "co_used" => Some(Self::CoRetrievedWith),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DerivedFrom => "derived_from",
            Self::Supersedes => "supersedes",
            Self::Solves => "solves",
            Self::References => "references",
            Self::CoRetrievedWith => "co_retrieved_with",
        }
    }
}

/// Directed weighted associative link persisted in `.minicode/context/relations.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RelationLink {
    pub from_uri: String,
    pub to_uri: String,
    pub kind: RelationKind,
    pub weight: f64,
    pub updated_at: i64,
}

/// Usage frequency and Ebbinghaus retention metadata for a single `mc://` context URI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HotnessStats {
    pub active_count: u64,
    pub last_accessed_epoch: i64,
    pub base_half_life_days: f64,
}

impl Default for HotnessStats {
    fn default() -> Self {
        Self {
            active_count: 0,
            last_accessed_epoch: Utc::now().timestamp(),
            base_half_life_days: 14.0,
        }
    }
}

impl HotnessStats {
    /// Computes smooth Ebbinghaus half-life hotness in `[0.0, 1.0)`:
    /// $$H(u, t) = \big(2\sigma(\ln(1 + c_u)) - 1\big) \cdot 2^{-\Delta t_{\text{days}} / \tau_{\text{eff}}(c_u)}$$
    /// where $\tau_{\text{eff}}(c) = \tau_0 (1 + 0.35 \ln(1 + c))$ strengthens retention as items
    /// prove repeatedly useful.
    #[must_use]
    pub fn hotness_at(&self, now_epoch: i64) -> f64 {
        if self.active_count == 0 {
            return 0.0;
        }
        let log_freq = (1.0 + self.active_count as f64).ln();
        let sigmoid = 1.0 / (1.0 + (-log_freq).exp());
        let freq_factor = (2.0 * sigmoid - 1.0).clamp(0.0, 1.0);

        let elapsed_secs = (now_epoch - self.last_accessed_epoch).max(0) as f64;
        let elapsed_days = elapsed_secs / 86_400.0;
        let eff_half_life = (self.base_half_life_days * (1.0 + 0.35 * log_freq)).max(1.0);
        let decay = 0.5_f64.powf(elapsed_days / eff_half_life);
        (freq_factor * decay).clamp(0.0, 1.0)
    }
}

/// Associative neighbor discovered via Personalized PageRank seeded from primary retrieval hits.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PprExpansionHit {
    pub uri: String,
    pub ppr_score: f64,
    pub hotness: f64,
    pub via_kind: RelationKind,
    pub seed_uri: String,
}

/// Persistent cross-store associative relation graph + Ebbinghaus hotness tracker.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RelationGraphStore {
    pub links: Vec<RelationLink>,
    pub hotness: BTreeMap<String, HotnessStats>,
}

impl RelationGraphStore {
    #[must_use]
    pub fn store_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("context")
            .join("relations.json")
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

    /// Inserts or reinforces a directed associative link between two `mc://` URIs.
    pub fn add_link(&mut self, from_uri: &str, to_uri: &str, kind: RelationKind) {
        if from_uri.trim().is_empty() || to_uri.trim().is_empty() || from_uri == to_uri {
            return;
        }
        let now = Utc::now().timestamp();
        if let Some(existing) = self
            .links
            .iter_mut()
            .find(|l| l.from_uri == from_uri && l.to_uri == to_uri && l.kind == kind)
        {
            existing.weight = (existing.weight + 0.15).min(1.5);
            existing.updated_at = now;
            return;
        }
        self.links.push(RelationLink {
            from_uri: from_uri.to_string(),
            to_uri: to_uri.to_string(),
            kind,
            weight: kind.base_conductance(),
            updated_at: now,
        });
        // Bounded edge cap (retain strongest/freshest 4,000 edges)
        if self.links.len() > 4_000 {
            self.links.sort_by(|a, b| {
                b.weight
                    .partial_cmp(&a.weight)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
            });
            self.links.truncate(4_000);
        }
    }

    /// Records active usage of `uri`, bumping its Ebbinghaus `active_count` and timestamp.
    pub fn record_access(&mut self, uri: &str) {
        let now = Utc::now().timestamp();
        let entry = self.hotness.entry(uri.to_string()).or_default();
        entry.active_count = entry.active_count.saturating_add(1);
        entry.last_accessed_epoch = now;
    }

    /// Applies Hebbian reinforcement across URIs that were actively co-utilized in the same turn.
    pub fn reinforce_co_retrieval(&mut self, used_uris: &[String]) {
        for uri in used_uris {
            self.record_access(uri);
        }
        let cap = used_uris.len().min(8);
        for i in 0..cap {
            for j in (i + 1)..cap {
                self.add_link(&used_uris[i], &used_uris[j], RelationKind::CoRetrievedWith);
                self.add_link(&used_uris[j], &used_uris[i], RelationKind::CoRetrievedWith);
            }
        }
    }

    #[must_use]
    pub fn hotness_score(&self, uri: &str, now_epoch: i64) -> f64 {
        self.hotness
            .get(uri)
            .map(|s| s.hotness_at(now_epoch))
            .unwrap_or(0.0)
    }

    /// Lists all direct outgoing and incoming associative edges for `uri`.
    #[must_use]
    pub fn neighbors(&self, uri: &str) -> Vec<RelationLink> {
        self.links
            .iter()
            .filter(|l| l.from_uri == uri || l.to_uri == uri)
            .cloned()
            .collect()
    }

    /// Runs damped **Personalized PageRank** ($\alpha = 0.65$, 6 power iterations) over the
    /// `petgraph::DiGraph` relation network seeded by primary retrieval hits `seeds`, tempered by
    /// each target node's Ebbinghaus hotness $H(v, t_{\text{now}})$.
    ///
    /// Returns the top `limit` *newly discovered* associative URIs not already in `seeds`.
    #[must_use]
    pub fn expand_ppr(
        &self,
        seeds: &[(String, f64)],
        limit: usize,
        now_epoch: i64,
    ) -> Vec<PprExpansionHit> {
        if seeds.is_empty() || self.links.is_empty() || limit == 0 {
            return Vec::new();
        }

        let mut graph: DiGraph<String, (RelationKind, f64)> = DiGraph::new();
        let mut idx_map: HashMap<String, NodeIndex> = HashMap::new();
        let mut get_node = |uri: &str, g: &mut DiGraph<String, (RelationKind, f64)>| -> NodeIndex {
            if let Some(&idx) = idx_map.get(uri) {
                idx
            } else {
                let idx = g.add_node(uri.to_string());
                idx_map.insert(uri.to_string(), idx);
                idx
            }
        };

        for link in &self.links {
            let u = get_node(&link.from_uri, &mut graph);
            let v = get_node(&link.to_uri, &mut graph);
            // Traverse bidirectionally with slight reverse attenuation so incoming links (e.g.
            // `episode --solves--> file.rs`) surface when querying `file.rs`!
            graph.add_edge(u, v, (link.kind, link.weight.max(0.05)));
            graph.add_edge(v, u, (link.kind, (link.weight * 0.85).max(0.05)));
        }

        let n = graph.node_count();
        if n == 0 {
            return Vec::new();
        }

        // Build normalized personalization vector `p` over seeds present in the graph
        let mut seed_indices: HashMap<NodeIndex, (String, f64)> = HashMap::new();
        let mut p = vec![0.0f64; n];
        let mut seed_sum = 0.0f64;
        for (uri, raw_score) in seeds {
            if let Some(&idx) = idx_map.get(uri) {
                let w = raw_score.max(0.01);
                p[idx.index()] += w;
                seed_sum += w;
                seed_indices.insert(idx, (uri.clone(), w));
            }
        }
        if seed_sum <= 0.0 {
            return Vec::new();
        }
        for val in &mut p {
            *val /= seed_sum;
        }

        // Precompute outgoing hotness-tempered transition sums
        let mut out_sums = vec![0.0f64; n];
        for node_idx in graph.node_indices() {
            let mut sum = 0.0f64;
            for edge in graph.edges(node_idx) {
                let target_uri = &graph[edge.target()];
                let h = self.hotness_score(target_uri, now_epoch);
                sum += edge.weight().1 * (1.0 + 0.5 * h);
            }
            out_sums[node_idx.index()] = sum;
        }

        // Power iteration: r^(k+1) = (1 - alpha) * p + alpha * M^T * r^(k)
        let alpha = 0.65f64;
        let mut rank = p.clone();
        let mut next = vec![0.0f64; n];
        for _ in 0..6 {
            for i in 0..n {
                next[i] = (1.0 - alpha) * p[i];
            }
            for node_idx in graph.node_indices() {
                let src = node_idx.index();
                let denom = out_sums[src];
                if denom <= 0.0 || rank[src] <= 0.0 {
                    continue;
                }
                for edge in graph.edges(node_idx) {
                    let dst = edge.target().index();
                    let target_uri = &graph[edge.target()];
                    let h = self.hotness_score(target_uri, now_epoch);
                    let prob = (edge.weight().1 * (1.0 + 0.5 * h)) / denom;
                    next[dst] += alpha * rank[src] * prob;
                }
            }
            std::mem::swap(&mut rank, &mut next);
        }

        // Collect top discovered non-seed associative neighbors with strongest explaining edge
        let mut hits = Vec::new();
        for node_idx in graph.node_indices() {
            if seed_indices.contains_key(&node_idx) {
                continue;
            }
            let score = rank[node_idx.index()];
            if score <= 1e-4 {
                continue;
            }
            let uri = graph[node_idx].clone();
            let hotness = self.hotness_score(&uri, now_epoch);

            // Identify primary seed explanation edge
            let (via_kind, seed_uri) = graph
                .edges(node_idx)
                .filter_map(|e| {
                    seed_indices
                        .get(&e.target())
                        .map(|(s_uri, _)| (e.weight().0, s_uri.clone(), e.weight().1))
                })
                .max_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(k, s, _)| (k, s))
                .unwrap_or_else(|| {
                    let fallback_seed = seeds.first().map(|(u, _)| u.clone()).unwrap_or_default();
                    (RelationKind::References, fallback_seed)
                });

            hits.push(PprExpansionHit {
                uri,
                ppr_score: score,
                hotness,
                via_kind,
                seed_uri,
            });
        }

        hits.sort_by(|a, b| {
            b.ppr_score
                .partial_cmp(&a.ppr_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.uri.cmp(&b.uri))
        });
        hits.truncate(limit);
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ebbinghaus_hotness_decays_smoothly_and_scales_with_reinforcement() {
        let t0 = 1_700_000_000i64;
        let cold = HotnessStats {
            active_count: 1,
            last_accessed_epoch: t0,
            base_half_life_days: 14.0,
        };
        let hot = HotnessStats {
            active_count: 25,
            last_accessed_epoch: t0,
            base_half_life_days: 14.0,
        };
        assert!(hot.hotness_at(t0) > cold.hotness_at(t0));
        // After 30 days, reinforced memory retains a larger fraction than a single-touch memory
        let t_later = t0 + 30 * 86_400;
        let cold_ratio = cold.hotness_at(t_later) / cold.hotness_at(t0);
        let hot_ratio = hot.hotness_at(t_later) / hot.hotness_at(t0);
        assert!(hot_ratio > cold_ratio);
    }

    #[test]
    fn test_ppr_expansion_surfaces_linked_adr_and_episode_from_code_seed() {
        let mut store = RelationGraphStore::default();
        store.add_link(
            "mc://memory/cases/ep-jwt-race",
            "mc://workspace/src/auth/jwt.rs",
            RelationKind::Solves,
        );
        store.add_link(
            "mc://workspace/src/auth/jwt.rs",
            "mc://global/adrs/jwt_rotation.md",
            RelationKind::References,
        );
        // Unrelated disconnected component
        store.add_link(
            "mc://workspace/src/ui/theme.rs",
            "mc://global/adrs/colors.md",
            RelationKind::References,
        );
        for _ in 0..5 {
            store.record_access("mc://memory/cases/ep-jwt-race");
        }

        let now = Utc::now().timestamp();
        let expanded = store.expand_ppr(
            &[("mc://workspace/src/auth/jwt.rs".to_string(), 1.0)],
            5,
            now,
        );
        assert_eq!(expanded.len(), 2);
        // Higher conductance (`Solves`) + hotness ranks the solved case ahead of generic reference
        assert_eq!(expanded[0].uri, "mc://memory/cases/ep-jwt-race");
        assert_eq!(expanded[1].uri, "mc://global/adrs/jwt_rotation.md");
    }
}
