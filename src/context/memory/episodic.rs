use crate::context::semantic::SemanticIndex;
use crate::error::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// An individual episodic memory record representing a solved problem or architectural learning.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EpisodicItem {
    pub id: String,
    pub session_id: String,
    pub timestamp: String,
    pub title: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub code_references: Vec<String>,
    pub vector: Vec<f32>,
    /// Event-time start when this episodic learning became valid
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_at: Option<String>,
    /// Optional event-time end if this learning was later invalidated/superseded
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalid_at: Option<String>,
}

/// A scored search result from episodic memory recall.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScoredEpisode {
    pub item: EpisodicItem,
    pub score: f32,
}

/// Maximum persisted episodes retained in `.minicode/episodic_memory.json`.
pub const MAX_EPISODIC_ITEMS: usize = 120;

/// Persistent Episodic Vector Memory for cross-session knowledge recall.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EpisodicMemory {
    pub episodes: Vec<EpisodicItem>,
}

impl EpisodicMemory {
    pub fn new() -> Self {
        Self {
            episodes: Vec::new(),
        }
    }

    /// Records a new session episode, embedding its content into a dense vector.
    pub fn record_episode(
        &mut self,
        title: &str,
        summary: &str,
        tags: Vec<String>,
        code_references: Vec<String>,
        session_id: &str,
    ) -> String {
        let redactor = crate::sandbox::redact::SecretRedactor::global();
        let clean_title = redactor.redact(title);
        let clean_summary = redactor.redact(summary);
        let id = format!("ep-{}", uuid::Uuid::new_v4().simple());
        let full_text = format!("{} {} {}", clean_title, clean_summary, tags.join(" "));
        let vector = SemanticIndex::embed(&full_text);

        let now = Utc::now().to_rfc3339();
        let item = EpisodicItem {
            id: id.clone(),
            session_id: session_id.to_string(),
            timestamp: now.clone(),
            title: clean_title,
            summary: clean_summary,
            tags,
            code_references,
            vector,
            valid_at: Some(now),
            invalid_at: None,
        };

        self.episodes.push(item);
        if self.episodes.len() > MAX_EPISODIC_ITEMS {
            let drain_n = self.episodes.len() - MAX_EPISODIC_ITEMS;
            self.episodes.drain(0..drain_n);
        }
        id
    }

    /// Records or updates an episode in place when a recent episode (last 10 entries) has near-identical
    /// dense semantics (`cosine >= 0.88`) with overlapping code references or the same title.
    pub fn record_episode_deduped(
        &mut self,
        title: &str,
        summary: &str,
        tags: Vec<String>,
        code_references: Vec<String>,
        session_id: &str,
    ) -> String {
        let redactor = crate::sandbox::redact::SecretRedactor::global();
        let clean_title = redactor.redact(title).trim().to_string();
        let clean_summary = redactor.redact(summary).trim().to_string();
        let full_text = format!("{} {} {}", clean_title, clean_summary, tags.join(" "));
        let cand_vec = SemanticIndex::embed(&full_text);

        let recent_start = self.episodes.len().saturating_sub(10);
        let title_lower = clean_title.to_ascii_lowercase();
        let ref_set: HashSet<String> = code_references
            .iter()
            .map(|r| r.to_ascii_lowercase())
            .collect();

        if let Some(existing) = self.episodes[recent_start..].iter_mut().rev().find(|ep| {
            if ep.invalid_at.is_some() {
                return false;
            }
            if ep.title.trim().eq_ignore_ascii_case(&title_lower) {
                return true;
            }
            let sim = SemanticIndex::cosine_similarity(&cand_vec, &ep.vector);
            if sim < 0.88 {
                return false;
            }
            ref_set.is_empty()
                || ep
                    .code_references
                    .iter()
                    .any(|r| ref_set.contains(&r.to_ascii_lowercase()))
        }) {
            let now = Utc::now().to_rfc3339();
            existing.session_id = session_id.to_string();
            existing.timestamp = now;
            existing.title = clean_title;
            existing.summary = clean_summary;
            for t in tags {
                if !existing.tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                    existing.tags.push(t);
                }
            }
            for r in code_references {
                if !existing
                    .code_references
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&r))
                {
                    existing.code_references.push(r);
                }
            }
            existing.vector = cand_vec;
            return existing.id.clone();
        }

        self.record_episode(
            &clean_title,
            &clean_summary,
            tags,
            code_references,
            session_id,
        )
    }

    /// Formats up to `max_items` high-confidence recalled episodes (`score >= min_score`) as a
    /// compact `<past_session_episodes>` XML prompt block for turn-start context enrichment.
    #[must_use]
    pub fn format_recall_prompt_block(
        &self,
        query: &str,
        max_items: usize,
        min_score: f32,
    ) -> Option<String> {
        let trimmed = query.trim();
        if trimmed.len() < 8 || self.episodes.is_empty() || max_items == 0 {
            return None;
        }
        let hits: Vec<ScoredEpisode> = self
            .search(trimmed, max_items.saturating_mul(2))
            .into_iter()
            .filter(|h| h.item.invalid_at.is_none() && h.score >= min_score)
            .take(max_items)
            .collect();
        if hits.is_empty() {
            return None;
        }
        let mut out = String::from("<past_session_episodes>\n");
        out.push_str("  Relevant Solved Episodes from Previous Sessions in This Workspace:\n");
        for hit in hits {
            let files_part = if hit.item.code_references.is_empty() {
                String::new()
            } else {
                let sample: Vec<&str> = hit
                    .item
                    .code_references
                    .iter()
                    .take(4)
                    .map(String::as_str)
                    .collect();
                format!(" [files: {}]", sample.join(", "))
            };
            let compact_summary = crate::utils::strings::truncate_ellipsis(&hit.item.summary, 200);
            out.push_str(&format!(
                "  • {} ({:.0}% match){} — {}\n",
                hit.item.title,
                (hit.score * 100.0).clamp(0.0, 100.0),
                files_part,
                compact_summary
            ));
        }
        out.push_str("</past_session_episodes>");
        Some(out)
    }

    /// Finds historical episodes linked to a file path, symbol, tag, or topic (newest first).
    #[must_use]
    pub fn find_by_reference(&self, target: &str, limit: usize) -> Vec<&EpisodicItem> {
        let target_lower = target.trim().to_ascii_lowercase();
        let cap = limit.clamp(1, 20);
        self.episodes
            .iter()
            .rev()
            .filter(|ep| {
                if target_lower.is_empty() {
                    return true;
                }
                ep.code_references
                    .iter()
                    .any(|r| r.to_ascii_lowercase().contains(&target_lower))
                    || ep
                        .tags
                        .iter()
                        .any(|t| t.to_ascii_lowercase().contains(&target_lower))
                    || ep.title.to_ascii_lowercase().contains(&target_lower)
                    || ep.summary.to_ascii_lowercase().contains(&target_lower)
            })
            .take(cap)
            .collect()
    }

    /// Performs hybrid search (dense semantic similarity + keyword overlap).
    pub fn search(&self, query: &str, limit: usize) -> Vec<ScoredEpisode> {
        if self.episodes.is_empty() {
            return Vec::new();
        }

        let query_vec = SemanticIndex::embed(query);
        let query_lower = query.to_lowercase();
        let query_tokens: HashSet<&str> = query_lower
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|s| !s.is_empty())
            .collect();

        let mut scored: Vec<ScoredEpisode> = self
            .episodes
            .iter()
            .map(|item| {
                // 1. Semantic cosine similarity (0.0 to 1.0)
                let sem_score = SemanticIndex::cosine_similarity(&query_vec, &item.vector);

                // 2. Keyword overlap score
                let text_lower = format!("{} {} {}", item.title, item.summary, item.tags.join(" "))
                    .to_lowercase();
                let matching_tokens = query_tokens
                    .iter()
                    .filter(|&&t| text_lower.contains(t))
                    .count();
                let kw_score = if !query_tokens.is_empty() {
                    matching_tokens as f32 / query_tokens.len() as f32
                } else {
                    0.0
                };

                // 3. Hybrid weighted score
                let final_score = (0.7 * sem_score) + (0.3 * kw_score);

                ScoredEpisode {
                    item: item.clone(),
                    score: final_score,
                }
            })
            .collect();

        // Sort descending by score
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        scored.into_iter().take(limit).collect()
    }

    /// Persists episodic memory to `.minicode/episodic_memory.json`
    pub fn save(&self, workspace_root: &Path) -> Result<()> {
        let dir = workspace_root.join(".minicode");
        fs::create_dir_all(&dir)?;
        let path = dir.join("episodic_memory.json");
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// Loads episodic memory from `.minicode/episodic_memory.json`
    pub fn load(workspace_root: &Path) -> Result<Self> {
        let path = workspace_root
            .join(".minicode")
            .join("episodic_memory.json");
        if !path.exists() {
            return Ok(Self::new());
        }
        let content = fs::read_to_string(path)?;
        let mem: Self = serde_json::from_str(&content)?;
        Ok(mem)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_episodic_memory_record_and_search() {
        let mut memory = EpisodicMemory::new();

        memory.record_episode(
            "Fix Tree-sitter ABI Segfault",
            "Aligned all tree-sitter grammars to ABI version 14 in Cargo.toml.",
            vec!["tree-sitter".to_string(), "segfault".to_string()],
            vec!["Cargo.toml".to_string()],
            "sess-1",
        );

        memory.record_episode(
            "Fast Diff Compactor",
            "Folded large diff lines in git output to save LLM context window tokens.",
            vec!["git".to_string(), "compactor".to_string()],
            vec!["src/tools/compactor.rs".to_string()],
            "sess-2",
        );

        let results = memory.search("tree-sitter crash", 2);
        assert!(!results.is_empty());
        assert_eq!(results[0].item.title, "Fix Tree-sitter ABI Segfault");
        assert!(results[0].score > 0.3);
    }

    #[test]
    fn test_episodic_memory_save_and_load() {
        let dir = tempdir().unwrap();
        let mut memory = EpisodicMemory::new();

        memory.record_episode(
            "Architecture Review",
            "Actor-critic verification loop implemented.",
            vec!["critic".to_string()],
            vec!["src/agent/critic.rs".to_string()],
            "sess-3",
        );

        memory.save(dir.path()).unwrap();

        let loaded = EpisodicMemory::load(dir.path()).unwrap();
        assert_eq!(loaded.episodes.len(), 1);
        assert_eq!(loaded.episodes[0].title, "Architecture Review");
    }
}
