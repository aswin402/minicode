//! Observable Retrieval Trajectory Ledger & Online Multiplicative Weights (Hedge) Store Calibrator.
//!
//! Replaces opaque black-box context injection and static hardcoded store weights with:
//! 1. **Observable Retrieval Trajectories (`.minicode/context/trajectories.jsonl`):** Records every
//!    query's decomposed terms, queried stores, per-candidate score breakdown (`BM25F`, `PPR`,
//!    `hotness`, calibrated `store_weight`), L0/L1/L2 token cost, and pruned candidates.
//! 2. **Self-Calibrating Store Fusion Weights (`.minicode/context/store_weights.json`):** Uses the
//!    Arora–Hazan–Kale **Multiplicative Weights Update (Hedge)** algorithm driven by post-turn
//!    utilization feedback (which injected `mc://` URIs the agent actually read/cited/acted upon),
//!    bounded cleanly to `[0.35, 2.50]` and mean-normalized to `1.0`.

use crate::context::unified::vfs::ContextTier;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Minimum and maximum calibrated multiplicative weight per store (prevents starvation or runaway).
const MIN_STORE_WEIGHT: f64 = 0.35;
const MAX_STORE_WEIGHT: f64 = 2.50;
/// Hedge learning rate $\eta$ balancing responsiveness and stability.
const HEDGE_ETA: f64 = 0.15;
/// Rolling cap of retained trajectory records on disk.
const MAX_STORED_TRAJECTORIES: usize = 100;

/// Score decomposition for one selected candidate inside a [`RetrievalTrajectory`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CandidateTrace {
    pub uri: String,
    pub store: String,
    pub tier: ContextTier,
    pub raw_score: f64,
    pub store_weight: f64,
    pub hotness_bonus: f64,
    pub ppr_score: f64,
    pub final_score: f64,
    pub estimated_tokens: usize,
}

/// Candidate dropped during ranking or budget enforcement (for retrieval debugging).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PrunedCandidate {
    pub uri: String,
    pub store: String,
    pub score: f64,
    pub reason: String,
}

/// Complete observable audit trace for a single retrieval / context-assembly pass.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RetrievalTrajectory {
    pub trace_id: String,
    pub timestamp: String,
    pub query: String,
    pub decomposed_terms: Vec<String>,
    pub stores_queried: Vec<String>,
    pub selected: Vec<CandidateTrace>,
    pub pruned: Vec<PrunedCandidate>,
    pub ppr_discovered: Vec<String>,
    pub total_tokens_injected: usize,
    pub duration_ms: u64,
    #[serde(default)]
    pub utilized_uris: Vec<String>,
}

/// Online Multiplicative Weights (Hedge) calibrator learning per-store authority from post-turn usage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreWeightCalibrator {
    pub weights: BTreeMap<String, f64>,
    pub updates_applied: u64,
    pub updated_at: String,
}

impl Default for StoreWeightCalibrator {
    fn default() -> Self {
        let mut weights = BTreeMap::new();
        for store in [
            "workspace",
            "wiki",
            "global",
            "global/web",
            "memory",
            "skills",
            "sessions",
        ] {
            weights.insert(store.to_string(), 1.0);
        }
        Self {
            weights,
            updates_applied: 0,
            updated_at: Utc::now().to_rfc3339(),
        }
    }
}

impl StoreWeightCalibrator {
    #[must_use]
    pub fn weights_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("context")
            .join("store_weights.json")
    }

    #[must_use]
    pub fn load(workspace_root: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(Self::weights_path(workspace_root)) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, workspace_root: &Path) -> std::io::Result<()> {
        let path = Self::weights_path(workspace_root);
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

    #[must_use]
    pub fn weight_for(&self, store: &str) -> f64 {
        self.weights.get(store).copied().unwrap_or(1.0)
    }

    /// Applies one Hedge update step from a turn's retrieval trajectory and observed utilized URIs:
    /// - For each store $s$ that contributed injected URIs:
    ///   - $\text{utility}_s = |\text{used}_s| / |\text{injected}_s| \in [0, 1]$
    ///   - $\text{loss}_s = 1 - \text{utility}_s$
    ///   - $w_s \leftarrow \text{clamp}\big(w_s \cdot \exp(-\eta \cdot \text{loss}_s), 0.35, 2.50\big)$
    /// - Re-normalizes active store weights to mean $1.0$.
    pub fn observe_utilization(
        &mut self,
        trajectory: &RetrievalTrajectory,
        utilized_uris: &[String],
    ) {
        if trajectory.selected.is_empty() {
            return;
        }
        let used_set: HashSet<&str> = utilized_uris.iter().map(String::as_str).collect();
        let mut per_store_counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for cand in &trajectory.selected {
            let entry = per_store_counts
                .entry(cand.store.as_str())
                .or_insert((0, 0));
            entry.0 += 1;
            if used_set.contains(cand.uri.as_str()) {
                entry.1 += 1;
            }
        }
        if per_store_counts.is_empty() {
            return;
        }

        for (store, (injected, used)) in per_store_counts {
            let utility = (used as f64) / (injected.max(1) as f64);
            let loss = 1.0 - utility;
            let w = self.weights.entry(store.to_string()).or_insert(1.0);
            *w = (*w * (-HEDGE_ETA * loss).exp()).clamp(MIN_STORE_WEIGHT, MAX_STORE_WEIGHT);
        }

        // Mean-normalize across all tracked stores so weights stay comparable across rounds
        let count = self.weights.len().max(1) as f64;
        let mean = self.weights.values().sum::<f64>() / count;
        if mean > 1e-6 {
            for val in self.weights.values_mut() {
                *val = (*val / mean).clamp(MIN_STORE_WEIGHT, MAX_STORE_WEIGHT);
            }
        }
        self.updates_applied = self.updates_applied.saturating_add(1);
        self.updated_at = Utc::now().to_rfc3339();
    }
}

/// Persistent rolling ledger of [`RetrievalTrajectory`] records.
pub struct TrajectoryLedger;

impl TrajectoryLedger {
    #[must_use]
    pub fn ledger_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("context")
            .join("trajectories.jsonl")
    }

    #[must_use]
    pub fn load_recent(workspace_root: &Path, limit: usize) -> Vec<RetrievalTrajectory> {
        let Ok(raw) = fs::read_to_string(Self::ledger_path(workspace_root)) else {
            return Vec::new();
        };
        let mut all: Vec<RetrievalTrajectory> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<RetrievalTrajectory>(line).ok())
            .collect();
        if all.len() > limit {
            all = all.split_off(all.len() - limit);
        }
        all
    }

    /// Appends `trajectory` atomically while enforcing the rolling [`MAX_STORED_TRAJECTORIES`] bound.
    pub fn record(workspace_root: &Path, trajectory: &RetrievalTrajectory) -> std::io::Result<()> {
        let path = Self::ledger_path(workspace_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut items =
            Self::load_recent(workspace_root, MAX_STORED_TRAJECTORIES.saturating_sub(1));
        items.push(trajectory.clone());

        let mut buf = String::new();
        for item in &items {
            if let Ok(line) = serde_json::to_string(item) {
                buf.push_str(&line);
                buf.push('\n');
            }
        }
        let tmp = path.with_extension("jsonl.tmp");
        fs::write(&tmp, buf)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Records post-turn utilization feedback onto the latest matching trajectory and updates
    /// [`StoreWeightCalibrator`] in one closed-loop call.
    pub fn record_feedback(
        workspace_root: &Path,
        trace_id: Option<&str>,
        utilized_uris: &[String],
    ) -> std::io::Result<bool> {
        let mut items = Self::load_recent(workspace_root, MAX_STORED_TRAJECTORIES);
        let target_idx = match trace_id {
            Some(id) => items.iter().rposition(|t| t.trace_id == id),
            None => items.len().checked_sub(1),
        };
        let Some(idx) = target_idx else {
            return Ok(false);
        };

        items[idx].utilized_uris = utilized_uris.to_vec();
        let mut calibrator = StoreWeightCalibrator::load(workspace_root);
        calibrator.observe_utilization(&items[idx], utilized_uris);
        calibrator.save(workspace_root)?;

        let path = Self::ledger_path(workspace_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut buf = String::new();
        for item in &items {
            if let Ok(line) = serde_json::to_string(item) {
                buf.push_str(&line);
                buf.push('\n');
            }
        }
        let tmp = path.with_extension("jsonl.tmp");
        fs::write(&tmp, buf)?;
        fs::rename(&tmp, &path)?;
        Ok(true)
    }

    /// Renders an explainable human/agent report of recent retrieval trajectories & store weights.
    #[must_use]
    pub fn format_trace_report(workspace_root: &Path, limit: usize) -> String {
        let traces = Self::load_recent(workspace_root, limit.max(1));
        let calibrator = StoreWeightCalibrator::load(workspace_root);
        let mut out = String::new();
        let _ = writeln!(
            out,
            "# Retrieval Trajectory & Calibrated Store Weights ({} Hedge updates)",
            calibrator.updates_applied
        );
        let weights_line: Vec<String> = calibrator
            .weights
            .iter()
            .map(|(k, v)| format!("{k}={v:.2}"))
            .collect();
        let _ = writeln!(out, "Store weights: {}\n", weights_line.join(" · "));

        if traces.is_empty() {
            out.push_str("No retrieval trajectories recorded yet.\n");
            return out;
        }
        for trace in traces.iter().rev() {
            let _ = writeln!(
                out,
                "## Trace `{}` ({}ms, ~{} tok injected) — query: \"{}\"",
                trace.trace_id, trace.duration_ms, trace.total_tokens_injected, trace.query
            );
            let _ = writeln!(
                out,
                "- Stores queried: {} | PPR discovered: {} | Utilized: {}",
                trace.stores_queried.join(", "),
                trace.ppr_discovered.len(),
                trace.utilized_uris.len()
            );
            for cand in trace.selected.iter().take(6) {
                let _ = writeln!(
                    out,
                    "  - [{}] `{}` (score={:.3}: raw={:.2}×w={:.2} + hot={:.2} + ppr={:.2}, ~{} tok)",
                    cand.tier.as_str().to_uppercase(),
                    cand.uri,
                    cand.final_score,
                    cand.raw_score,
                    cand.store_weight,
                    cand.hotness_bonus,
                    cand.ppr_score,
                    cand.estimated_tokens
                );
            }
            if !trace.pruned.is_empty() {
                let _ = writeln!(out, "  - Pruned ({}):", trace.pruned.len());
                for p in trace.pruned.iter().take(3) {
                    let _ = writeln!(
                        out,
                        "    - `{}` (score={:.3}, reason={})",
                        p.uri, p.score, p.reason
                    );
                }
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hedge_calibrator_boosts_utilized_store_and_dampens_unused_store() {
        let mut cal = StoreWeightCalibrator::default();
        let trace = RetrievalTrajectory {
            trace_id: "tr-1".to_string(),
            timestamp: Utc::now().to_rfc3339(),
            query: "auth token rotation".to_string(),
            decomposed_terms: vec!["auth".into(), "token".into(), "rotation".into()],
            stores_queried: vec!["global".into(), "sessions".into()],
            selected: vec![
                CandidateTrace {
                    uri: "mc://global/adrs/jwt.md".into(),
                    store: "global".into(),
                    tier: ContextTier::L0,
                    raw_score: 2.0,
                    store_weight: 1.0,
                    hotness_bonus: 0.1,
                    ppr_score: 0.0,
                    final_score: 2.1,
                    estimated_tokens: 90,
                },
                CandidateTrace {
                    uri: "mc://sessions/s-old".into(),
                    store: "sessions".into(),
                    tier: ContextTier::L0,
                    raw_score: 1.2,
                    store_weight: 1.0,
                    hotness_bonus: 0.0,
                    ppr_score: 0.0,
                    final_score: 1.2,
                    estimated_tokens: 80,
                },
            ],
            pruned: Vec::new(),
            ppr_discovered: Vec::new(),
            total_tokens_injected: 170,
            duration_ms: 4,
            utilized_uris: Vec::new(),
        };

        for _ in 0..5 {
            cal.observe_utilization(&trace, &["mc://global/adrs/jwt.md".to_string()]);
        }
        assert!(cal.weight_for("global") > cal.weight_for("sessions"));
        assert!(cal.weight_for("sessions") >= MIN_STORE_WEIGHT);
        assert!(cal.weight_for("global") <= MAX_STORE_WEIGHT);
    }
}
