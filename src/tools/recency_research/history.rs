//! Persistent On-Disk Sighting Ledger & Cross-Run Delta Tracker (`last30days` watchlist parity).
//!
//! Persists a compact bounded JSON ledger under `.minicode/research/sightings.json` (or
//! `~/.cache/minicode/research/sightings.json` when no workspace is passed) so repeat research
//! runs automatically flag `[NEW]` signals and `[RISING +Δ]` engagement movers since the last check.

use crate::tools::recency_research::types::{ConvergedSignal, SignalDelta};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_TRACKED_TOPICS: usize = 48;
const MAX_SIGHTINGS_PER_TOPIC: usize = 64;
const RISING_RATIO_THRESHOLD: f64 = 1.20;
const RISING_MIN_DELTA: f64 = 10.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SightingRecord {
    pub first_seen_epoch: i64,
    pub last_seen_epoch: i64,
    pub best_engagement: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TopicSightingBucket {
    pub last_checked_epoch: i64,
    pub sightings: BTreeMap<String, SightingRecord>,
}

/// Bounded persistent sighting ledger across research topics.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SightingLedger {
    pub topics: BTreeMap<String, TopicSightingBucket>,
}

impl SightingLedger {
    /// Resolves `.minicode/research/sightings.json` inside `workspace_root` (or cache dir fallback).
    #[must_use]
    pub fn ledger_path(workspace_root: Option<&Path>) -> PathBuf {
        if let Some(root) = workspace_root {
            return root
                .join(".minicode")
                .join("research")
                .join("sightings.json");
        }
        if let Some(cache) = dirs::cache_dir() {
            return cache
                .join("minicode")
                .join("research")
                .join("sightings.json");
        }
        PathBuf::from(".minicode/research/sightings.json")
    }

    #[must_use]
    pub fn load(workspace_root: Option<&Path>) -> Self {
        let path = Self::ledger_path(workspace_root);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, workspace_root: Option<&Path>) -> std::io::Result<()> {
        let path = Self::ledger_path(workspace_root);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, payload)?;
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            std::fs::write(
                &path,
                serde_json::to_string_pretty(self).unwrap_or_default(),
            )?;
        }
        Ok(())
    }

    /// Annotates `signals` with `SignalDelta` (`New` / `Rising` / `Seen`), updates the topic bucket,
    /// prunes stale entries within bounds, and returns `(had_prior_history, new_count)`.
    pub fn annotate_and_update(
        &mut self,
        query: &str,
        signals: &mut [ConvergedSignal],
        now_epoch: i64,
    ) -> (bool, usize) {
        let topic_key = normalize_topic_key(query);
        let had_prior_history = self
            .topics
            .get(&topic_key)
            .is_some_and(|b| !b.sightings.is_empty());
        let bucket = self.topics.entry(topic_key).or_default();

        let mut new_count = 0usize;
        for sig in signals.iter_mut() {
            let eng = sig.raw_engagement_peak.max(0.0);
            if let Some(prev) = bucket.sightings.get_mut(&sig.canonical_url) {
                let delta = eng - prev.best_engagement;
                let status = if delta >= RISING_MIN_DELTA
                    && (prev.best_engagement <= 0.0
                        || eng >= prev.best_engagement * RISING_RATIO_THRESHOLD)
                {
                    SignalDelta::Rising {
                        delta_engagement: delta,
                    }
                } else {
                    SignalDelta::Seen
                };
                prev.last_seen_epoch = now_epoch;
                if eng > prev.best_engagement {
                    prev.best_engagement = eng;
                }
                sig.delta_status = Some(status);
            } else {
                new_count += 1;
                bucket.sightings.insert(
                    sig.canonical_url.clone(),
                    SightingRecord {
                        first_seen_epoch: now_epoch,
                        last_seen_epoch: now_epoch,
                        best_engagement: eng,
                    },
                );
                sig.delta_status = Some(SignalDelta::New);
            }
        }
        bucket.last_checked_epoch = now_epoch;

        // Enforce per-topic sighting bound by evicting oldest sightings
        if bucket.sightings.len() > MAX_SIGHTINGS_PER_TOPIC {
            let mut order: Vec<(i64, String)> = bucket
                .sightings
                .iter()
                .map(|(k, v)| (v.last_seen_epoch, k.clone()))
                .collect();
            order.sort_by_key(|(ts, _)| *ts);
            let remove_n = bucket.sightings.len() - MAX_SIGHTINGS_PER_TOPIC;
            for (_, old_k) in order.into_iter().take(remove_n) {
                bucket.sightings.remove(&old_k);
            }
        }

        // Enforce global topic bound
        if self.topics.len() > MAX_TRACKED_TOPICS {
            let mut topic_order: Vec<(i64, String)> = self
                .topics
                .iter()
                .map(|(k, b)| (b.last_checked_epoch, k.clone()))
                .collect();
            topic_order.sort_by_key(|(ts, _)| *ts);
            let remove_n = self.topics.len() - MAX_TRACKED_TOPICS;
            for (_, old_t) in topic_order.into_iter().take(remove_n) {
                self.topics.remove(&old_t);
            }
        }

        (had_prior_history, new_count)
    }
}

fn normalize_topic_key(query: &str) -> String {
    let mut toks: Vec<String> = query
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    toks.sort();
    toks.dedup();
    toks.join("_")
}
