//! Session-End 6-Category Bi-Temporal Memory Consolidation, Semantic Dedup / Supersession,
//! Append-Only `memory_diff.jsonl` Audit Trail, and Searchable Session Transcript Index.
//!
//! Inspired by `volcengine/OpenViking`'s `session.commit()` + `memory_diff.json` while staying
//! 100% pure Rust, deterministic, and zero-`/command`:
//! 1. **6 Typed Memory Categories:** `Profile`, `Preference`, `Entity`, `Event`, `Case`, `Pattern`
//!    mounted uniformly at `mc://memory/<category>/<id>`.
//! 2. **Algebraic Similarity & Cardinality Resolution:** Combines 128-D subword embedding cosine,
//!    Sørensen–Dice bigram overlap, and `(subject, predicate)` functional cardinality to decide
//!    `Skip`, `Merge`, `Supersede` (bi-temporal `invalid_at` + `superseded_by`), or `Create`,
//!    recording every transition into `.minicode/context/memory_diff.jsonl` and syncing triples
//!    into [`TemporalMemoryStore`] and [`RelationGraphStore`].
//! 3. **Full-Text + Semantic Session Transcript Index (`mc://sessions/<id>`):** Indexes past
//!    `.minicode/sessions/*.jsonl` transcripts with TextRank L0/L1 summaries and hybrid
//!    BM25F + 128-D cosine RRF search so the orchestrator autonomously recalls prior sessions.

use crate::context::search::lexical::{
    reciprocal_rank_fusion, score_bm25f_batch, sorensen_dice_bigrams, Bm25FieldDoc,
};
use crate::context::search::semantic::SemanticIndex;
use crate::context::temporal_memory::{FactCardinality, FactProvenance, TemporalMemoryStore};
use crate::context::unified::relations::{RelationGraphStore, RelationKind};
use crate::context::unified::tiers::{
    estimate_tokens, merkle_hash_bytes, textrank_extract, L0_MAX_CHARS,
};
use crate::context::unified::vfs::{
    ContextMount, ContextTier, VfsEntry, VfsEntryKind, VfsReadResult, VfsSearchHit, MC_SCHEME,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Six durable long-term memory categories inspired by OpenViking's structured memory taxonomy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryCategory {
    /// Core developer / workspace identity & runtime environment traits.
    Profile,
    /// Persistent coding style, formatting, tooling, and workflow preferences.
    Preference,
    /// Important components, services, crates, APIs, and domain entities.
    Entity,
    /// Chronological architectural milestones, migrations, and shipped decisions.
    Event,
    /// Concrete solved engineering problems (symptom -> root cause -> verified fix).
    Case,
    /// Reusable design, debugging, or verification patterns validated across tasks.
    Pattern,
}

impl MemoryCategory {
    pub const ALL: [Self; 6] = [
        Self::Profile,
        Self::Preference,
        Self::Entity,
        Self::Event,
        Self::Case,
        Self::Pattern,
    ];

    #[must_use]
    pub const fn folder_name(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Preference => "preferences",
            Self::Entity => "entities",
            Self::Event => "events",
            Self::Case => "cases",
            Self::Pattern => "patterns",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "profile" => Some(Self::Profile),
            "preference" | "preferences" => Some(Self::Preference),
            "entity" | "entities" => Some(Self::Entity),
            "event" | "events" => Some(Self::Event),
            "case" | "cases" => Some(Self::Case),
            "pattern" | "patterns" => Some(Self::Pattern),
            _ => None,
        }
    }

    /// Functional single-valued categories supersede prior active entries on matching `(subject, predicate)`.
    #[must_use]
    pub const fn cardinality(self) -> FactCardinality {
        match self {
            Self::Profile | Self::Preference => FactCardinality::SingleValued,
            Self::Entity | Self::Event | Self::Case | Self::Pattern => FactCardinality::MultiValued,
        }
    }
}

/// Candidate memory submitted for consolidation and deduplication.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCandidate {
    pub category: MemoryCategory,
    pub subject: String,
    pub predicate: String,
    pub statement: String,
    pub source_session_id: String,
    #[serde(default)]
    pub evidence_uris: Vec<String>,
    pub confidence: f64,
}

/// Persisted consolidated memory record with bi-temporal validity & Bayesian reinforcement count.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConsolidatedMemory {
    pub id: String,
    pub category: MemoryCategory,
    pub subject: String,
    pub predicate: String,
    pub statement: String,
    pub l0_abstract: String,
    pub valid_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalid_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    pub reinforcement_count: u32,
    pub confidence: f64,
    pub source_sessions: Vec<String>,
    pub evidence_uris: Vec<String>,
    pub updated_at: String,
    #[serde(default)]
    pub vector: Vec<f32>,
}

impl ConsolidatedMemory {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.invalid_at.is_none()
    }

    #[must_use]
    pub fn mc_uri(&self) -> String {
        format!(
            "{MC_SCHEME}memory/{}/{}",
            self.category.folder_name(),
            self.id
        )
    }
}

/// Action taken by [`MemoryConsolidator`] during algebraic similarity × cardinality resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryDiffAction {
    Create,
    Merge,
    Supersede,
    Skip,
}

/// Single auditable entry appended to `.minicode/context/memory_diff.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryDiffRecord {
    pub diff_id: String,
    pub session_id: String,
    pub timestamp: String,
    pub action: MemoryDiffAction,
    pub category: MemoryCategory,
    pub memory_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related_memory_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_statement: Option<String>,
    pub after_statement: String,
    pub similarity_score: f32,
}

/// Summary of one consolidation pass.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsolidationSummary {
    pub created: usize,
    pub merged: usize,
    pub superseded: usize,
    pub skipped: usize,
}

/// Persisted 6-category consolidated memory store + `memory_diff.jsonl` writer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConsolidatedMemoryStore {
    pub memories: Vec<ConsolidatedMemory>,
}

impl ConsolidatedMemoryStore {
    #[must_use]
    pub fn store_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("context")
            .join("memories.json")
    }

    #[must_use]
    pub fn diff_log_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("context")
            .join("memory_diff.jsonl")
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

    /// Loads the most recent `limit` audit entries from `.minicode/context/memory_diff.jsonl`.
    #[must_use]
    pub fn load_recent_diffs(workspace_root: &Path, limit: usize) -> Vec<MemoryDiffRecord> {
        let Ok(raw) = fs::read_to_string(Self::diff_log_path(workspace_root)) else {
            return Vec::new();
        };
        let mut diffs: Vec<MemoryDiffRecord> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<MemoryDiffRecord>(line).ok())
            .collect();
        if diffs.len() > limit {
            diffs = diffs.split_off(diffs.len() - limit);
        }
        diffs
    }

    fn append_diffs(workspace_root: &Path, diffs: &[MemoryDiffRecord]) -> std::io::Result<()> {
        if diffs.is_empty() {
            return Ok(());
        }
        let path = Self::diff_log_path(workspace_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        use std::io::Write as _;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        for d in diffs {
            if let Ok(line) = serde_json::to_string(d) {
                writeln!(file, "{line}")?;
            }
        }
        Ok(())
    }

    /// Consolidates a batch of [`MemoryCandidate`]s using hybrid semantic+lexical similarity
    /// and functional cardinality, persisting memories, `memory_diff.jsonl`, temporal triples,
    /// and cross-store associative relation links atomically.
    pub fn consolidate_batch(
        &mut self,
        workspace_root: &Path,
        candidates: &[MemoryCandidate],
    ) -> std::io::Result<(ConsolidationSummary, Vec<MemoryDiffRecord>)> {
        let mut summary = ConsolidationSummary::default();
        let mut diffs = Vec::new();
        let mut relations = RelationGraphStore::load(workspace_root);
        let mut temporal = TemporalMemoryStore::load_or_default(workspace_root);
        let now = Utc::now().to_rfc3339();

        for cand in candidates {
            let stmt = cand.statement.trim();
            let subj = cand.subject.trim();
            let pred = cand.predicate.trim();
            if stmt.is_empty() || subj.is_empty() || pred.is_empty() {
                continue;
            }
            let cand_vec = SemanticIndex::embed(stmt);
            let norm_subj = subj.to_ascii_lowercase();
            let norm_pred = pred.to_ascii_lowercase();

            // Find best active match in the same category
            let mut best_match: Option<(usize, f32, bool)> = None;
            for (idx, existing) in self.memories.iter().enumerate() {
                if !existing.is_active() || existing.category != cand.category {
                    continue;
                }
                let triple_match = existing.subject.to_ascii_lowercase() == norm_subj
                    && existing.predicate.to_ascii_lowercase() == norm_pred;
                let vec_sim = if existing.vector.len() == cand_vec.len() {
                    SemanticIndex::cosine_similarity(&cand_vec, &existing.vector)
                } else {
                    0.0
                };
                let lex_sim = sorensen_dice_bigrams(stmt, &existing.statement);
                let combined = (0.45 * vec_sim + 0.55 * lex_sim).clamp(0.0, 1.0);
                let replace_best = match best_match {
                    None => true,
                    Some((_, best_sim, best_triple)) => {
                        (triple_match && !best_triple)
                            || (triple_match == best_triple && combined > best_sim)
                    }
                };
                if replace_best {
                    best_match = Some((idx, combined, triple_match));
                }
            }

            let diff_seed = format!("{}:{}:{}:{}", cand.source_session_id, subj, pred, now);
            let diff_id = format!("md-{}", &merkle_hash_bytes(diff_seed.as_bytes())[..10]);

            match best_match {
                // 1. High-similarity duplicate -> Skip or Merge new evidence
                Some((idx, sim, _)) if sim >= 0.84 => {
                    let existing = &mut self.memories[idx];
                    let prev_evidence_len = existing.evidence_uris.len();
                    for uri in &cand.evidence_uris {
                        if !existing.evidence_uris.contains(uri) {
                            existing.evidence_uris.push(uri.clone());
                        }
                    }
                    if !cand.source_session_id.is_empty()
                        && !existing.source_sessions.contains(&cand.source_session_id)
                    {
                        existing
                            .source_sessions
                            .push(cand.source_session_id.clone());
                    }

                    let action = if existing.evidence_uris.len() > prev_evidence_len {
                        existing.reinforcement_count =
                            existing.reinforcement_count.saturating_add(1);
                        let r = existing.reinforcement_count as f64;
                        existing.confidence = ((2.0 + r) / (3.0 + r)).clamp(0.5, 0.99);
                        existing.updated_at = now.clone();
                        summary.merged += 1;
                        MemoryDiffAction::Merge
                    } else {
                        summary.skipped += 1;
                        MemoryDiffAction::Skip
                    };

                    let mem_uri = existing.mc_uri();
                    for uri in &cand.evidence_uris {
                        relations.add_link(&mem_uri, uri, RelationKind::DerivedFrom);
                    }
                    diffs.push(MemoryDiffRecord {
                        diff_id,
                        session_id: cand.source_session_id.clone(),
                        timestamp: now.clone(),
                        action,
                        category: cand.category,
                        memory_id: existing.id.clone(),
                        related_memory_id: None,
                        before_statement: Some(existing.statement.clone()),
                        after_statement: existing.statement.clone(),
                        similarity_score: sim,
                    });
                }

                // 2. Functional single-valued contradiction on exact (subject, predicate) -> Supersede!
                Some((idx, sim, true))
                    if cand.category.cardinality() == FactCardinality::SingleValued =>
                {
                    let new_id = format!(
                        "mem-{}",
                        &merkle_hash_bytes(format!("{subj}:{pred}:{stmt}:{now}").as_bytes())[..10]
                    );
                    let old_id = self.memories[idx].id.clone();
                    let old_stmt = self.memories[idx].statement.clone();
                    let old_uri = self.memories[idx].mc_uri();

                    self.memories[idx].invalid_at = Some(now.clone());
                    self.memories[idx].superseded_by = Some(new_id.clone());
                    self.memories[idx].updated_at = now.clone();

                    let new_mem = ConsolidatedMemory {
                        id: new_id.clone(),
                        category: cand.category,
                        subject: subj.to_string(),
                        predicate: pred.to_string(),
                        statement: stmt.to_string(),
                        l0_abstract: textrank_extract(stmt, 220),
                        valid_at: now.clone(),
                        invalid_at: None,
                        superseded_by: None,
                        reinforcement_count: 1,
                        confidence: cand.confidence.clamp(0.4, 0.98),
                        source_sessions: vec![cand.source_session_id.clone()],
                        evidence_uris: cand.evidence_uris.clone(),
                        updated_at: now.clone(),
                        vector: cand_vec,
                    };
                    let new_uri = new_mem.mc_uri();
                    relations.add_link(&new_uri, &old_uri, RelationKind::Supersedes);
                    for uri in &cand.evidence_uris {
                        relations.add_link(&new_uri, uri, RelationKind::DerivedFrom);
                    }
                    let _ = temporal.record_fact_with_provenance(
                        subj,
                        pred,
                        stmt,
                        &new_uri,
                        FactProvenance::Memory,
                        Some(new_id.clone()),
                        new_mem.confidence,
                        FactCardinality::SingleValued,
                    );
                    self.memories.push(new_mem);
                    summary.superseded += 1;
                    diffs.push(MemoryDiffRecord {
                        diff_id,
                        session_id: cand.source_session_id.clone(),
                        timestamp: now.clone(),
                        action: MemoryDiffAction::Supersede,
                        category: cand.category,
                        memory_id: new_id,
                        related_memory_id: Some(old_id),
                        before_statement: Some(old_stmt),
                        after_statement: stmt.to_string(),
                        similarity_score: sim,
                    });
                }

                // 3. Moderate similarity on same topic -> Merge complementary details
                Some((idx, sim, _)) if sim >= 0.58 => {
                    let existing = &mut self.memories[idx];
                    let before = existing.statement.clone();
                    let combined_text = format!("{} {}", existing.statement, stmt);
                    let merged_stmt = textrank_extract(&combined_text, 480);
                    existing.statement = merged_stmt.clone();
                    existing.l0_abstract = textrank_extract(&merged_stmt, 220);
                    existing.vector = SemanticIndex::embed(&merged_stmt);
                    existing.reinforcement_count = existing.reinforcement_count.saturating_add(1);
                    let r = existing.reinforcement_count as f64;
                    existing.confidence = ((2.0 + r) / (3.0 + r)).clamp(0.5, 0.99);
                    existing.updated_at = now.clone();
                    if !cand.source_session_id.is_empty()
                        && !existing.source_sessions.contains(&cand.source_session_id)
                    {
                        existing
                            .source_sessions
                            .push(cand.source_session_id.clone());
                    }
                    for uri in &cand.evidence_uris {
                        if !existing.evidence_uris.contains(uri) {
                            existing.evidence_uris.push(uri.clone());
                        }
                    }
                    let mem_uri = existing.mc_uri();
                    for uri in &cand.evidence_uris {
                        relations.add_link(&mem_uri, uri, RelationKind::DerivedFrom);
                    }
                    summary.merged += 1;
                    diffs.push(MemoryDiffRecord {
                        diff_id,
                        session_id: cand.source_session_id.clone(),
                        timestamp: now.clone(),
                        action: MemoryDiffAction::Merge,
                        category: cand.category,
                        memory_id: existing.id.clone(),
                        related_memory_id: None,
                        before_statement: Some(before),
                        after_statement: merged_stmt,
                        similarity_score: sim,
                    });
                }

                // 4. Novel memory -> Create
                _ => {
                    let new_id = format!(
                        "mem-{}",
                        &merkle_hash_bytes(format!("{subj}:{pred}:{stmt}:{now}").as_bytes())[..10]
                    );
                    let new_mem = ConsolidatedMemory {
                        id: new_id.clone(),
                        category: cand.category,
                        subject: subj.to_string(),
                        predicate: pred.to_string(),
                        statement: stmt.to_string(),
                        l0_abstract: textrank_extract(stmt, 220),
                        valid_at: now.clone(),
                        invalid_at: None,
                        superseded_by: None,
                        reinforcement_count: 1,
                        confidence: cand.confidence.clamp(0.4, 0.98),
                        source_sessions: vec![cand.source_session_id.clone()],
                        evidence_uris: cand.evidence_uris.clone(),
                        updated_at: now.clone(),
                        vector: cand_vec,
                    };
                    let new_uri = new_mem.mc_uri();
                    let rel_kind = match cand.category {
                        MemoryCategory::Case => RelationKind::Solves,
                        _ => RelationKind::DerivedFrom,
                    };
                    for uri in &cand.evidence_uris {
                        relations.add_link(&new_uri, uri, rel_kind);
                    }
                    if !cand.source_session_id.is_empty() {
                        let sess_uri = format!("{MC_SCHEME}sessions/{}", cand.source_session_id);
                        relations.add_link(&new_uri, &sess_uri, RelationKind::DerivedFrom);
                    }
                    let _ = temporal.record_fact_with_provenance(
                        subj,
                        pred,
                        stmt,
                        &new_uri,
                        FactProvenance::Memory,
                        Some(new_id.clone()),
                        new_mem.confidence,
                        cand.category.cardinality(),
                    );
                    self.memories.push(new_mem);
                    summary.created += 1;
                    diffs.push(MemoryDiffRecord {
                        diff_id,
                        session_id: cand.source_session_id.clone(),
                        timestamp: now.clone(),
                        action: MemoryDiffAction::Create,
                        category: cand.category,
                        memory_id: new_id,
                        related_memory_id: None,
                        before_statement: None,
                        after_statement: stmt.to_string(),
                        similarity_score: 0.0,
                    });
                }
            }
        }

        // Bounded capacity retention (keep active + newest archived up to 600 records)
        if self.memories.len() > 600 {
            self.memories.sort_by(|a, b| {
                b.is_active()
                    .cmp(&a.is_active())
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
            });
            self.memories.truncate(600);
        }

        self.save(workspace_root)?;
        Self::append_diffs(workspace_root, &diffs)?;
        let _ = relations.save(workspace_root);
        let _ = temporal.save(workspace_root);
        Ok((summary, diffs))
    }

    /// Hybrid BM25F + 128-D cosine RRF search over active consolidated memories.
    #[must_use]
    pub fn search(
        &self,
        query: &str,
        category: Option<MemoryCategory>,
        limit: usize,
    ) -> Vec<(&ConsolidatedMemory, f32)> {
        let active: Vec<&ConsolidatedMemory> = self
            .memories
            .iter()
            .filter(|m| m.is_active() && category.is_none_or(|c| m.category == c))
            .collect();
        if active.is_empty() || query.trim().is_empty() {
            return Vec::new();
        }

        let field_vecs: Vec<[(&str, f32); 3]> = active
            .iter()
            .map(|m| {
                [
                    (m.subject.as_str(), 2.5),
                    (m.predicate.as_str(), 1.5),
                    (m.statement.as_str(), 2.0),
                ]
            })
            .collect();
        let docs: Vec<Bm25FieldDoc<'_>> = field_vecs
            .iter()
            .map(|f| Bm25FieldDoc {
                fields: f.as_slice(),
            })
            .collect();
        let bm25_scores = score_bm25f_batch(query, &docs);

        let qvec = SemanticIndex::embed(query);
        let vec_scores: Vec<f32> = active
            .iter()
            .map(|m| {
                if m.vector.len() == qvec.len() {
                    SemanticIndex::cosine_similarity(&qvec, &m.vector)
                } else {
                    0.0
                }
            })
            .collect();

        // Rank indices for RRF
        let mut lex_order: Vec<usize> = (0..active.len())
            .filter(|&i| bm25_scores[i] > 0.0)
            .collect();
        lex_order.sort_by(|&a, &b| {
            bm25_scores[b]
                .partial_cmp(&bm25_scores[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let lex_rank: HashMap<usize, usize> = lex_order
            .into_iter()
            .enumerate()
            .map(|(r, i)| (i, r))
            .collect();

        let mut vec_order: Vec<usize> = (0..active.len())
            .filter(|&i| vec_scores[i] > 0.12)
            .collect();
        vec_order.sort_by(|&a, &b| {
            vec_scores[b]
                .partial_cmp(&vec_scores[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let vec_rank: HashMap<usize, usize> = vec_order
            .into_iter()
            .enumerate()
            .map(|(r, i)| (i, r))
            .collect();

        let mut fused: Vec<(&ConsolidatedMemory, f32)> = (0..active.len())
            .filter_map(|i| {
                let mut ranks = Vec::with_capacity(2);
                if let Some(&r) = lex_rank.get(&i) {
                    ranks.push((r, 1.0));
                }
                if let Some(&r) = vec_rank.get(&i) {
                    ranks.push((r, 0.85));
                }
                if ranks.is_empty() {
                    return None;
                }
                let rrf = reciprocal_rank_fusion(&ranks, 60.0);
                let conf_mult = (0.75 + 0.5 * active[i].confidence) as f32;
                Some((active[i], rrf * conf_mult))
            })
            .collect();

        fused.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.id.cmp(&b.0.id))
        });
        fused.truncate(limit);
        fused
    }
}

/// [`ContextMount`] exposing consolidated 6-category memories at `mc://memory`.
pub struct MemoryVfsMount {
    workspace_root: PathBuf,
}

impl MemoryVfsMount {
    #[must_use]
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
        }
    }
}

impl ContextMount for MemoryVfsMount {
    fn mount_prefix(&self) -> &str {
        "memory"
    }

    fn list(&self, rel_path: &str) -> Vec<VfsEntry> {
        let store = ConsolidatedMemoryStore::load(&self.workspace_root);
        let key = rel_path.trim_matches('/');
        if key.is_empty() {
            return MemoryCategory::ALL
                .iter()
                .map(|&cat| {
                    let count = store
                        .memories
                        .iter()
                        .filter(|m| m.is_active() && m.category == cat)
                        .count();
                    let folder = cat.folder_name();
                    VfsEntry {
                        uri: format!("{MC_SCHEME}memory/{folder}"),
                        stable_id: None,
                        name: folder.to_string(),
                        kind: VfsEntryKind::Directory,
                        l0_abstract: format!("{count} active {folder} memories"),
                        estimated_tokens: count * 40,
                        content_hash: None,
                    }
                })
                .collect();
        }

        let Some(cat) = MemoryCategory::parse(key) else {
            return Vec::new();
        };
        store
            .memories
            .iter()
            .filter(|m| m.is_active() && m.category == cat)
            .map(|m| VfsEntry {
                uri: m.mc_uri(),
                stable_id: None,
                name: format!("{} · {}", m.subject, m.predicate),
                kind: VfsEntryKind::Memory,
                l0_abstract: m.l0_abstract.clone(),
                estimated_tokens: estimate_tokens(&m.statement),
                content_hash: Some(merkle_hash_bytes(m.statement.as_bytes())),
            })
            .collect()
    }

    fn stat(&self, rel_path: &str) -> Option<VfsEntry> {
        let store = ConsolidatedMemoryStore::load(&self.workspace_root);
        let key = rel_path.trim_matches('/');
        if let Some((cat_str, mem_id)) = key.split_once('/') {
            let cat = MemoryCategory::parse(cat_str)?;
            let m = store
                .memories
                .iter()
                .find(|m| m.category == cat && m.id == mem_id)?;
            return Some(VfsEntry {
                uri: m.mc_uri(),
                stable_id: None,
                name: format!("{} · {}", m.subject, m.predicate),
                kind: VfsEntryKind::Memory,
                l0_abstract: m.l0_abstract.clone(),
                estimated_tokens: estimate_tokens(&m.statement),
                content_hash: Some(merkle_hash_bytes(m.statement.as_bytes())),
            });
        }
        if key.is_empty() || MemoryCategory::parse(key).is_some() {
            return Some(VfsEntry {
                uri: if key.is_empty() {
                    format!("{MC_SCHEME}memory")
                } else {
                    format!("{MC_SCHEME}memory/{key}")
                },
                stable_id: None,
                name: if key.is_empty() {
                    "memory".to_string()
                } else {
                    key.to_string()
                },
                kind: VfsEntryKind::Directory,
                l0_abstract: format!(
                    "Consolidated 6-category memory store ({} active)",
                    store.memories.iter().filter(|m| m.is_active()).count()
                ),
                estimated_tokens: store.memories.len() * 40,
                content_hash: None,
            });
        }
        None
    }

    fn read(
        &self,
        rel_path: &str,
        tier: ContextTier,
        _fragment: Option<&str>,
    ) -> Option<VfsReadResult> {
        let store = ConsolidatedMemoryStore::load(&self.workspace_root);
        let key = rel_path.trim_matches('/');
        if let Some((cat_str, mem_id)) = key.split_once('/') {
            let cat = MemoryCategory::parse(cat_str)?;
            let m = store
                .memories
                .iter()
                .find(|m| m.category == cat && m.id == mem_id)?;
            let content = match tier {
                ContextTier::L0 => format!(
                    "[{}] {} {}: {}",
                    cat.folder_name(),
                    m.subject,
                    m.predicate,
                    m.l0_abstract
                ),
                ContextTier::L1 | ContextTier::L2 => {
                    let mut out = format!(
                        "# {} ({})\nSubject: {}\nPredicate: {}\nConfidence: {:.2} (reinforced {}x)\nValid since: {}\n",
                        m.id,
                        cat.folder_name(),
                        m.subject,
                        m.predicate,
                        m.confidence,
                        m.reinforcement_count,
                        m.valid_at
                    );
                    if let Some(ref inv) = m.invalid_at {
                        let _ = writeln!(out, "Superseded at: {inv} (by {:?})", m.superseded_by);
                    }
                    let _ = writeln!(out, "\n{}\n", m.statement);
                    if !m.evidence_uris.is_empty() {
                        let _ = writeln!(out, "Evidence: {}", m.evidence_uris.join(", "));
                    }
                    out
                }
            };
            return Some(VfsReadResult {
                uri: m.mc_uri(),
                stable_id: None,
                tier,
                estimated_tokens: estimate_tokens(&content),
                content,
                has_deeper_tier: tier == ContextTier::L0,
                content_hash: Some(merkle_hash_bytes(m.statement.as_bytes())),
            });
        }

        let cat_filter = MemoryCategory::parse(key);
        let active: Vec<&ConsolidatedMemory> = store
            .memories
            .iter()
            .filter(|m| m.is_active() && cat_filter.is_none_or(|c| m.category == c))
            .collect();
        let mut out = format!("# Memory Overview ({} active records)\n", active.len());
        for m in active
            .iter()
            .take(if tier == ContextTier::L0 { 6 } else { 30 })
        {
            let _ = writeln!(
                out,
                "- `{}` [{:.2}] **{}** {}: {}",
                m.mc_uri(),
                m.confidence,
                m.subject,
                m.predicate,
                m.l0_abstract
            );
        }
        Some(VfsReadResult {
            uri: if key.is_empty() {
                format!("{MC_SCHEME}memory")
            } else {
                format!("{MC_SCHEME}memory/{key}")
            },
            stable_id: None,
            tier,
            estimated_tokens: estimate_tokens(&out),
            content: out,
            has_deeper_tier: tier == ContextTier::L0,
            content_hash: None,
        })
    }

    fn search(&self, query: &str, limit: usize) -> Vec<VfsSearchHit> {
        let store = ConsolidatedMemoryStore::load(&self.workspace_root);
        store
            .search(query, None, limit)
            .into_iter()
            .map(|(m, score)| VfsSearchHit {
                uri: m.mc_uri(),
                stable_id: None,
                store: "memory".to_string(),
                title: format!("{} · {}", m.subject, m.predicate),
                l0_abstract: m.l0_abstract.clone(),
                score,
                kind: VfsEntryKind::Memory,
            })
            .collect()
    }
}

/// Compact indexed summary of one historical `.minicode/sessions/<id>.jsonl` transcript.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IndexedSessionSummary {
    pub session_id: String,
    pub updated_at: String,
    pub file_hash: String,
    pub turn_count: usize,
    pub l0_abstract: String,
    pub l1_overview: String,
    pub files_touched: Vec<String>,
    pub vector: Vec<f32>,
}

/// Full-text BM25F + 128-D semantic RRF index over past `.minicode/sessions/*.jsonl` transcripts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionSearchIndex {
    pub sessions: BTreeMap<String, IndexedSessionSummary>,
}

impl SessionSearchIndex {
    #[must_use]
    pub fn index_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(".minicode")
            .join("context")
            .join("session_index.json")
    }

    #[must_use]
    pub fn load(workspace_root: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(Self::index_path(workspace_root)) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, workspace_root: &Path) -> std::io::Result<()> {
        let path = Self::index_path(workspace_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_string(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, payload)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Incrementally scans `.minicode/sessions/*.jsonl`, skipping transcripts whose file hash is unchanged.
    pub fn sync_from_disk(&mut self, workspace_root: &Path) -> usize {
        let sessions_dir = workspace_root.join(".minicode").join("sessions");
        let Ok(read_dir) = fs::read_dir(&sessions_dir) else {
            return 0;
        };
        let mut updated = 0usize;
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let Some(session_id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let hash = merkle_hash_bytes(&bytes);
            if self
                .sessions
                .get(session_id)
                .is_some_and(|existing| existing.file_hash == hash)
            {
                continue;
            }
            if let Some(summary) = summarize_session_jsonl(session_id, &bytes, &hash) {
                self.sessions.insert(session_id.to_string(), summary);
                updated += 1;
            }
        }
        if updated > 0 {
            let _ = self.save(workspace_root);
        }
        updated
    }

    /// Directly indexes a live session snapshot at `SessionEnd` / `PreCompact`.
    pub fn index_session_snapshot(
        &mut self,
        workspace_root: &Path,
        session_id: &str,
        prompts: &[String],
        modified_files: &[String],
        decisions: &[String],
    ) {
        if session_id.trim().is_empty() {
            return;
        }
        let mut combined = String::new();
        for p in prompts {
            let _ = writeln!(combined, "Prompt: {p}");
        }
        for d in decisions {
            let _ = writeln!(combined, "Decision: {d}");
        }
        if !modified_files.is_empty() {
            let _ = writeln!(combined, "Modified: {}", modified_files.join(", "));
        }
        let l0 = textrank_extract(&combined, L0_MAX_CHARS);
        let hash = merkle_hash_bytes(combined.as_bytes());
        let vector = SemanticIndex::embed(&combined);

        let entry = IndexedSessionSummary {
            session_id: session_id.to_string(),
            updated_at: Utc::now().to_rfc3339(),
            file_hash: hash,
            turn_count: prompts.len().max(1),
            l0_abstract: l0,
            l1_overview: combined.chars().take(4_000).collect(),
            files_touched: modified_files.to_vec(),
            vector,
        };
        self.sessions.insert(session_id.to_string(), entry);
        let _ = self.save(workspace_root);
    }

    /// Hybrid BM25F + 128-D cosine RRF search over all indexed past sessions.
    #[must_use]
    pub fn search(&self, query: &str, limit: usize) -> Vec<(&IndexedSessionSummary, f32)> {
        let items: Vec<&IndexedSessionSummary> = self.sessions.values().collect();
        if items.is_empty() || query.trim().is_empty() {
            return Vec::new();
        }
        let files_joined: Vec<String> = items.iter().map(|s| s.files_touched.join(" ")).collect();
        let field_vecs: Vec<[(&str, f32); 3]> = items
            .iter()
            .zip(&files_joined)
            .map(|(s, files)| {
                [
                    (s.l0_abstract.as_str(), 2.5),
                    (files.as_str(), 2.0),
                    (s.l1_overview.as_str(), 1.2),
                ]
            })
            .collect();
        let docs: Vec<Bm25FieldDoc<'_>> = field_vecs
            .iter()
            .map(|f| Bm25FieldDoc {
                fields: f.as_slice(),
            })
            .collect();
        let bm25_scores = score_bm25f_batch(query, &docs);
        let qvec = SemanticIndex::embed(query);

        let mut lex_order: Vec<usize> =
            (0..items.len()).filter(|&i| bm25_scores[i] > 0.0).collect();
        lex_order.sort_by(|&a, &b| {
            bm25_scores[b]
                .partial_cmp(&bm25_scores[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let lex_rank: HashMap<usize, usize> = lex_order
            .into_iter()
            .enumerate()
            .map(|(r, i)| (i, r))
            .collect();

        let vec_scores: Vec<f32> = items
            .iter()
            .map(|s| {
                if s.vector.len() == qvec.len() {
                    SemanticIndex::cosine_similarity(&qvec, &s.vector)
                } else {
                    0.0
                }
            })
            .collect();
        let mut vec_order: Vec<usize> =
            (0..items.len()).filter(|&i| vec_scores[i] > 0.14).collect();
        vec_order.sort_by(|&a, &b| {
            vec_scores[b]
                .partial_cmp(&vec_scores[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let vec_rank: HashMap<usize, usize> = vec_order
            .into_iter()
            .enumerate()
            .map(|(r, i)| (i, r))
            .collect();

        let mut hits: Vec<(&IndexedSessionSummary, f32)> = (0..items.len())
            .filter_map(|i| {
                let mut ranks = Vec::with_capacity(2);
                if let Some(&r) = lex_rank.get(&i) {
                    ranks.push((r, 1.0));
                }
                if let Some(&r) = vec_rank.get(&i) {
                    ranks.push((r, 0.8));
                }
                if ranks.is_empty() {
                    return None;
                }
                Some((items[i], reciprocal_rank_fusion(&ranks, 60.0)))
            })
            .collect();

        hits.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.0.updated_at.cmp(&a.0.updated_at))
        });
        hits.truncate(limit);
        hits
    }
}

fn summarize_session_jsonl(
    session_id: &str,
    bytes: &[u8],
    file_hash: &str,
) -> Option<IndexedSessionSummary> {
    let text = String::from_utf8_lossy(bytes);
    let mut prompts: Vec<String> = Vec::new();
    let mut files: BTreeSet<String> = BTreeSet::new();
    let mut assistant_chunks: Vec<String> = Vec::new();

    for line in text.lines() {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let Some(obj) = val.as_object() {
            if let Some(um) = obj
                .get("UserMessage")
                .and_then(|v| v.get("content"))
                .and_then(|v| v.as_str())
            {
                let cleaned = um.trim();
                if !cleaned.is_empty() {
                    prompts.push(cleaned.chars().take(280).collect());
                }
            } else if let Some(td) = obj
                .get("TextDelta")
                .and_then(|v| v.get("delta"))
                .and_then(|v| v.as_str())
            {
                if assistant_chunks.len() < 40 && !td.trim().is_empty() {
                    assistant_chunks.push(td.chars().take(220).collect());
                }
            } else if let Some(tc) = obj.get("ToolCallStart") {
                if let Some(args) = tc.get("arguments") {
                    for key in ["path", "file_path", "target_file"] {
                        if let Some(p) = args.get(key).and_then(|v| v.as_str()) {
                            let norm = p.trim().replace('\\', "/");
                            if !norm.is_empty() && norm.len() < 180 {
                                files.insert(norm);
                            }
                        }
                    }
                }
            }
        }
    }

    if prompts.is_empty() && assistant_chunks.is_empty() {
        return None;
    }

    let mut overview = format!("# Session {session_id} ({} prompts)\n", prompts.len());
    for (i, p) in prompts.iter().take(8).enumerate() {
        let _ = writeln!(overview, "{}. {}", i + 1, p);
    }
    if !files.is_empty() {
        let touched: Vec<&String> = files.iter().take(20).collect();
        let _ = writeln!(
            overview,
            "\nFiles touched: {}",
            touched
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !assistant_chunks.is_empty() {
        let joined = assistant_chunks.join(" ");
        let _ = writeln!(overview, "\nHighlights: {}", textrank_extract(&joined, 600));
    }

    let l0 = textrank_extract(&overview, L0_MAX_CHARS);
    let vector = SemanticIndex::embed(&overview);
    Some(IndexedSessionSummary {
        session_id: session_id.to_string(),
        updated_at: Utc::now().to_rfc3339(),
        file_hash: file_hash.to_string(),
        turn_count: prompts.len().max(1),
        l0_abstract: l0,
        l1_overview: overview.chars().take(4_500).collect(),
        files_touched: files.into_iter().collect(),
        vector,
    })
}

/// [`ContextMount`] exposing indexed historical sessions at `mc://sessions`.
pub struct SessionVfsMount {
    workspace_root: PathBuf,
}

impl SessionVfsMount {
    #[must_use]
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
        }
    }
}

impl ContextMount for SessionVfsMount {
    fn mount_prefix(&self) -> &str {
        "sessions"
    }

    fn list(&self, _rel_path: &str) -> Vec<VfsEntry> {
        let mut idx = SessionSearchIndex::load(&self.workspace_root);
        let _ = idx.sync_from_disk(&self.workspace_root);
        idx.sessions
            .values()
            .map(|s| VfsEntry {
                uri: format!("{MC_SCHEME}sessions/{}", s.session_id),
                stable_id: None,
                name: s.session_id.clone(),
                kind: VfsEntryKind::Session,
                l0_abstract: s.l0_abstract.clone(),
                estimated_tokens: estimate_tokens(&s.l1_overview),
                content_hash: Some(s.file_hash.clone()),
            })
            .collect()
    }

    fn stat(&self, rel_path: &str) -> Option<VfsEntry> {
        let mut idx = SessionSearchIndex::load(&self.workspace_root);
        let _ = idx.sync_from_disk(&self.workspace_root);
        let key = rel_path.trim_matches('/');
        if key.is_empty() {
            return Some(VfsEntry {
                uri: format!("{MC_SCHEME}sessions"),
                stable_id: None,
                name: "sessions".to_string(),
                kind: VfsEntryKind::Directory,
                l0_abstract: format!("{} indexed past sessions", idx.sessions.len()),
                estimated_tokens: idx.sessions.len() * 80,
                content_hash: None,
            });
        }
        let s = idx.sessions.get(key)?;
        Some(VfsEntry {
            uri: format!("{MC_SCHEME}sessions/{}", s.session_id),
            stable_id: None,
            name: s.session_id.clone(),
            kind: VfsEntryKind::Session,
            l0_abstract: s.l0_abstract.clone(),
            estimated_tokens: estimate_tokens(&s.l1_overview),
            content_hash: Some(s.file_hash.clone()),
        })
    }

    fn read(
        &self,
        rel_path: &str,
        tier: ContextTier,
        _fragment: Option<&str>,
    ) -> Option<VfsReadResult> {
        let mut idx = SessionSearchIndex::load(&self.workspace_root);
        let _ = idx.sync_from_disk(&self.workspace_root);
        let key = rel_path.trim_matches('/');
        let s = idx.sessions.get(key)?;
        let content = match tier {
            ContextTier::L0 => s.l0_abstract.clone(),
            ContextTier::L1 => s.l1_overview.clone(),
            ContextTier::L2 => {
                let raw_path = self
                    .workspace_root
                    .join(".minicode")
                    .join("sessions")
                    .join(format!("{}.jsonl", s.session_id));
                fs::read_to_string(&raw_path).unwrap_or_else(|_| s.l1_overview.clone())
            }
        };
        Some(VfsReadResult {
            uri: format!("{MC_SCHEME}sessions/{}", s.session_id),
            stable_id: None,
            tier,
            estimated_tokens: estimate_tokens(&content),
            content,
            has_deeper_tier: tier != ContextTier::L2,
            content_hash: Some(s.file_hash.clone()),
        })
    }

    fn search(&self, query: &str, limit: usize) -> Vec<VfsSearchHit> {
        let mut idx = SessionSearchIndex::load(&self.workspace_root);
        let _ = idx.sync_from_disk(&self.workspace_root);
        idx.search(query, limit)
            .into_iter()
            .map(|(s, score)| VfsSearchHit {
                uri: format!("{MC_SCHEME}sessions/{}", s.session_id),
                stable_id: None,
                store: "sessions".to_string(),
                title: format!("Session {} ({} turns)", s.session_id, s.turn_count),
                l0_abstract: s.l0_abstract.clone(),
                score,
                kind: VfsEntryKind::Session,
            })
            .collect()
    }
}

/// Deterministic session-end consolidator extracting structured 6-category candidates from
/// verified session artifacts (decisions, modified files, solved problems, active facts) without
/// any regex or `/commands`.
pub fn consolidate_session_artifacts(
    workspace_root: &Path,
    session_id: &str,
    prompts: &[String],
    modified_files: &[String],
    decisions: &[String],
    tests_verified: bool,
) -> std::io::Result<ConsolidationSummary> {
    let mut candidates = Vec::new();
    let evidence_uris: Vec<String> = modified_files
        .iter()
        .take(12)
        .map(|f| {
            format!(
                "{MC_SCHEME}workspace/{}",
                f.trim_start_matches("./").replace('\\', "/")
            )
        })
        .collect();

    // 1. Verified modification turns distill into a reusable `Case` linked to the touched files
    if tests_verified && !modified_files.is_empty() {
        let goal = prompts
            .first()
            .map(|p| textrank_extract(p, 180))
            .unwrap_or_else(|| "Verified workspace change".to_string());
        let subject = modified_files
            .first()
            .cloned()
            .unwrap_or_else(|| "workspace".to_string());
        let statement = format!(
            "Resolved task '{}' via verified edits to {} ({}).",
            goal,
            modified_files
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
            if decisions.is_empty() {
                "tests verified clean".to_string()
            } else {
                decisions.first().cloned().unwrap_or_default()
            }
        );
        candidates.push(MemoryCandidate {
            category: MemoryCategory::Case,
            subject,
            predicate: "resolved_case".to_string(),
            statement,
            source_session_id: session_id.to_string(),
            evidence_uris: evidence_uris.clone(),
            confidence: 0.85,
        });
    }

    // 2. Explicit architectural decisions recorded in the session become `Event` memories
    for (idx, dec) in decisions.iter().take(6).enumerate() {
        let cleaned = dec.trim();
        if cleaned.len() < 12 {
            continue;
        }
        candidates.push(MemoryCandidate {
            category: MemoryCategory::Event,
            subject: format!("session:{session_id}:d{}", idx + 1),
            predicate: "decided".to_string(),
            statement: cleaned.to_string(),
            source_session_id: session_id.to_string(),
            evidence_uris: evidence_uris.clone(),
            confidence: 0.90,
        });
    }

    let mut store = ConsolidatedMemoryStore::load(workspace_root);
    let (summary, _diffs) = store.consolidate_batch(workspace_root, &candidates)?;

    // Also update the searchable session transcript index immediately
    let mut sess_idx = SessionSearchIndex::load(workspace_root);
    sess_idx.index_session_snapshot(
        workspace_root,
        session_id,
        prompts,
        modified_files,
        decisions,
    );

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_consolidator_deduplicates_merges_supersedes_and_logs_memory_diff() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        let mut store = ConsolidatedMemoryStore::default();

        // 1. Create initial single-valued preference
        let (s1, d1) = store
            .consolidate_batch(
                root,
                &[MemoryCandidate {
                    category: MemoryCategory::Preference,
                    subject: "rust_build".into(),
                    predicate: "parallel_jobs".into(),
                    statement: "Always build Rust workspace with cargo -j 1 and nice -n 19".into(),
                    source_session_id: "sess-1".into(),
                    evidence_uris: vec!["mc://workspace/AGENTS.md".into()],
                    confidence: 0.85,
                }],
            )
            .expect("create");
        assert_eq!(s1.created, 1);
        assert_eq!(d1[0].action, MemoryDiffAction::Create);

        // 2. Near-identical duplicate with no new evidence -> Skip
        let (s2, d2) = store
            .consolidate_batch(
                root,
                &[MemoryCandidate {
                    category: MemoryCategory::Preference,
                    subject: "rust_build".into(),
                    predicate: "parallel_jobs".into(),
                    statement: "Always build Rust workspace with cargo -j 1 and nice -n 19".into(),
                    source_session_id: "sess-1".into(),
                    evidence_uris: vec!["mc://workspace/AGENTS.md".into()],
                    confidence: 0.85,
                }],
            )
            .expect("skip");
        assert_eq!(s2.skipped, 1);
        assert_eq!(d2[0].action, MemoryDiffAction::Skip);

        // 3. Conflicting value for same single-valued (subject, predicate) -> Supersede!
        let (s3, d3) = store
            .consolidate_batch(
                root,
                &[MemoryCandidate {
                    category: MemoryCategory::Preference,
                    subject: "rust_build".into(),
                    predicate: "parallel_jobs".into(),
                    statement: "Switch to cargo -j 2 inside high-RAM CI runners".into(),
                    source_session_id: "sess-2".into(),
                    evidence_uris: vec!["mc://workspace/.github/workflows/ci.yml".into()],
                    confidence: 0.90,
                }],
            )
            .expect("supersede");
        assert_eq!(s3.superseded, 1);
        assert_eq!(d3[0].action, MemoryDiffAction::Supersede);
        assert!(d3[0].related_memory_id.is_some());

        // Active query returns only the newer superseding preference
        let hits = store.search("cargo parallel jobs", Some(MemoryCategory::Preference), 5);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].0.statement.contains("-j 2"));

        // Audit trail memory_diff.jsonl persisted all 3 transitions
        let diffs = ConsolidatedMemoryStore::load_recent_diffs(root, 10);
        assert_eq!(diffs.len(), 3);
    }

    #[test]
    fn test_session_transcript_search_indexes_jsonl_and_recalls_past_work() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        let sess_dir = root.join(".minicode/sessions");
        fs::create_dir_all(&sess_dir).expect("mkdir");
        let jsonl = concat!(
            "{\"UserMessage\":{\"content\":\"Fix the WebSocket heartbeat timeout race condition in minibrowse\"}}\n",
            "{\"ToolCallStart\":{\"name\":\"patch_file\",\"arguments\":{\"path\":\"crates/minibrowse/src/cdp.rs\"}}}\n",
            "{\"TextDelta\":{\"delta\":\"Added atomic reconnect lock and exponential backoff jitter to eliminate heartbeat race.\"}}\n"
        );
        fs::write(sess_dir.join("sess-ws-42.jsonl"), jsonl).expect("write jsonl");

        let mut idx = SessionSearchIndex::default();
        assert_eq!(idx.sync_from_disk(root), 1);

        let hits = idx.search("websocket heartbeat race minibrowse", 3);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.session_id, "sess-ws-42");
        assert!(hits[0]
            .0
            .files_touched
            .contains(&"crates/minibrowse/src/cdp.rs".to_string()));
    }
}
