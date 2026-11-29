//! Bi-temporal architectural memory tracking system (inspired by Graphiti & Semantica).
//!
//! Tracks architectural invariants, dependencies, decisions, and component relationships with explicit
//! event-time validity (`valid_at` / `invalid_at`), transaction-time ingestion (`recorded_at`),
//! provenance (`FactProvenance`), and supersession chains (`superseded_by`) to prevent stale
//! architectural hallucinations.

use crate::context::graph::{CodeGraph, EdgeConfidence, EdgeKind, GraphAnalytics, SymbolKind};
use crate::error::Result;
use petgraph::visit::EdgeRef;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Relationship cardinality semantics for bi-temporal supersession (eliminates predicate string guessing).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FactCardinality {
    /// Functional relationship: a new `object` for `(subject, predicate)` supersedes the active fact.
    #[default]
    SingleValued,
    /// Set-valued graph edge: multiple distinct `object` values coexist for `(subject, predicate)`.
    MultiValued,
}

/// Origin provenance class for a bi-temporal architectural fact.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FactProvenance {
    /// Derived deterministically from Tree-sitter `CodeGraph` AST edges / analytics.
    AstGraph,
    /// Recorded via `record_decision` / Living Decision Ledger (`D1..DN`).
    Decision,
    /// Synchronized from Core / Progressive memory facts.
    Memory,
    /// Explicit manual or runtime assertion.
    #[default]
    Manual,
}

impl FactProvenance {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AstGraph => "ast_graph",
            Self::Decision => "decision",
            Self::Memory => "memory",
            Self::Manual => "manual",
        }
    }

    /// Higher priority facts are ranked first in bounded prompt context injection.
    #[must_use]
    pub const fn prompt_priority(self) -> u8 {
        match self {
            Self::Decision => 4,
            Self::Manual => 3,
            Self::Memory => 2,
            Self::AstGraph => 1,
        }
    }
}

/// A bi-temporal architectural fact recording relationships between codebase components.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TemporalFact {
    /// Stable unique identifier (e.g. "tf-9f2a1b4c") for supersession chains.
    #[serde(default)]
    pub id: String,
    /// Subject component, struct, or module (e.g. "AgentLoop", "src/app.rs")
    pub subject: String,
    /// Relationship predicate (e.g. "imports", "implements", "decided", "chokepoint_dominates")
    pub predicate: String,
    /// Target component, trait, or decision value (e.g. "ToolRegistry", "Provider")
    pub object: String,
    /// Event-time start: RFC3339 timestamp when this relationship became valid in the codebase
    pub valid_at: String,
    /// Event-time end: RFC3339 timestamp when invalidated/superseded (`None` if currently valid)
    pub invalid_at: Option<String>,
    /// Transaction-time: RFC3339 timestamp when ingested into `TemporalMemoryStore`
    #[serde(default)]
    pub recorded_at: String,
    /// Origin provenance class (`ast_graph`, `decision`, `memory`, `manual`)
    #[serde(default)]
    pub provenance: FactProvenance,
    /// Optional provenance anchor (e.g. `"D1"`, `"exact_import"`, `"dominator"`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_ref: Option<String>,
    /// Optional ID of the replacement `TemporalFact` that superseded this fact
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    /// Source file path where this architectural fact was discovered or declared
    pub source_file: String,
    /// Confidence score (0.0 - 1.0)
    pub confidence: f64,
}

impl TemporalFact {
    /// Checks if the fact is currently valid (i.e. has not been invalidated)
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.invalid_at.is_none()
    }

    /// Checks whether this fact was valid at a historical point-in-time `as_of_rfc3339`
    /// (`valid_at <= as_of` and `invalid_at.is_none_or(|inv| as_of < inv)`).
    #[must_use]
    pub fn is_valid_at(&self, as_of_rfc3339: &str) -> bool {
        if let (Ok(as_of), Ok(valid)) = (
            chrono::DateTime::parse_from_rfc3339(as_of_rfc3339),
            chrono::DateTime::parse_from_rfc3339(&self.valid_at),
        ) {
            if valid > as_of {
                return false;
            }
            if let Some(ref inv_str) = self.invalid_at {
                if let Ok(inv) = chrono::DateTime::parse_from_rfc3339(inv_str) {
                    return as_of < inv;
                }
            }
            return true;
        }
        // Fallback to lexicographic RFC3339 comparison
        if self.valid_at.as_str() > as_of_rfc3339 {
            return false;
        }
        match self.invalid_at.as_deref() {
            Some(inv) => as_of_rfc3339 < inv,
            None => true,
        }
    }
}

/// Summary delta produced when reconciling `CodeGraph` AST edges into `TemporalMemoryStore`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TemporalReconcileStats {
    pub added: usize,
    pub invalidated: usize,
    pub active_total: usize,
}

/// Store for persistent bi-temporal architectural facts in `.minicode/temporal_memory.json`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TemporalMemoryStore {
    pub facts: Vec<TemporalFact>,
}

impl TemporalMemoryStore {
    pub const MEMORY_DIR_NAME: &'static str = ".minicode";
    pub const MEMORY_FILE_NAME: &'static str = "temporal_memory.json";
    const MAX_STORED_FACTS: usize = 500;
    const MAX_ACTIVE_AST_FACTS: usize = 64;
    const MAX_PROMPT_CONTEXT_FACTS: usize = 16;

    /// Resolves canonical path to `.minicode/temporal_memory.json`
    pub fn file_path(workspace_root: &Path) -> PathBuf {
        workspace_root
            .join(Self::MEMORY_DIR_NAME)
            .join(Self::MEMORY_FILE_NAME)
    }

    /// Loads the temporal memory store from disk or returns an empty default store
    pub fn load_or_default(workspace_root: &Path) -> Self {
        let path = Self::file_path(workspace_root);
        if !path.exists() {
            return Self::default();
        }

        match std::fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed to read temporal memory; using default");
                Self::default()
            }
        }
    }

    /// Persists temporal memory store to `.minicode/temporal_memory.json` atomically
    pub fn save(&self, workspace_root: &Path) -> Result<()> {
        let dir = workspace_root.join(Self::MEMORY_DIR_NAME);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::warn!(path = %dir.display(), error = %e, "Failed to create .minicode directory");
        }

        let path = Self::file_path(workspace_root);
        let tmp_path = dir.join(format!(
            "{}.tmp.{}",
            Self::MEMORY_FILE_NAME,
            uuid::Uuid::new_v4()
        ));

        let json = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string());
        if let Ok(()) = std::fs::write(&tmp_path, json) {
            let _ = std::fs::rename(&tmp_path, &path);
        }

        Ok(())
    }

    fn next_fact_id() -> String {
        let simple = uuid::Uuid::new_v4().simple().to_string();
        format!("tf-{}", &simple[..8])
    }

    fn enforce_storage_cap(&mut self) {
        if self.facts.len() <= Self::MAX_STORED_FACTS {
            return;
        }
        // Evict oldest invalidated facts first so active facts are preserved.
        let overflow = self.facts.len() - Self::MAX_STORED_FACTS;
        let mut to_remove = overflow;
        let mut keep = Vec::with_capacity(Self::MAX_STORED_FACTS);
        for fact in self.facts.drain(..) {
            if to_remove > 0 && !fact.is_valid() {
                to_remove -= 1;
                continue;
            }
            keep.push(fact);
        }
        if keep.len() > Self::MAX_STORED_FACTS {
            let drain_n = keep.len() - Self::MAX_STORED_FACTS;
            keep.drain(0..drain_n);
        }
        self.facts = keep;
    }

    /// Records or updates a single-valued architectural fact with default `Manual` provenance.
    pub fn record_fact(&mut self, subject: &str, predicate: &str, object: &str, source_file: &str) {
        let _ = self.record_fact_with_provenance(
            subject,
            predicate,
            object,
            source_file,
            FactProvenance::Manual,
            None,
            1.0,
            FactCardinality::SingleValued,
        );
    }

    /// Records or supersedes a bi-temporal fact with explicit provenance, confidence, and cardinality.
    ///
    /// When `cardinality == FactCardinality::SingleValued`, changing `object` for an active
    /// `(subject, predicate)` automatically marks the prior fact with `invalid_at` and
    /// `superseded_by = Some(new_id)`.
    #[allow(clippy::too_many_arguments)]
    pub fn record_fact_with_provenance(
        &mut self,
        subject: &str,
        predicate: &str,
        object: &str,
        source_file: &str,
        provenance: FactProvenance,
        provenance_ref: Option<String>,
        confidence: f64,
        cardinality: FactCardinality,
    ) -> String {
        let now = chrono::Utc::now().to_rfc3339();
        let new_id = Self::next_fact_id();
        let multi_valued = cardinality == FactCardinality::MultiValued;

        for fact in &mut self.facts {
            if fact.is_valid()
                && fact.subject.eq_ignore_ascii_case(subject)
                && fact.predicate == predicate
            {
                if fact.object == object {
                    fact.source_file = source_file.to_string();
                    fact.confidence = confidence;
                    if provenance_ref.is_some() {
                        fact.provenance_ref = provenance_ref;
                    }
                    if fact.id.is_empty() {
                        fact.id = new_id;
                    }
                    return fact.id.clone();
                } else if !multi_valued {
                    fact.invalid_at = Some(now.clone());
                    fact.superseded_by = Some(new_id.clone());
                }
            }
        }

        self.facts.push(TemporalFact {
            id: new_id.clone(),
            subject: subject.to_string(),
            predicate: predicate.to_string(),
            object: object.to_string(),
            valid_at: now.clone(),
            invalid_at: None,
            recorded_at: now,
            provenance,
            provenance_ref,
            superseded_by: None,
            source_file: source_file.to_string(),
            confidence,
        });
        self.enforce_storage_cap();
        new_id
    }

    /// Invalidate active facts originating from a file that was modified.
    pub fn invalidate_facts_for_file(&mut self, file_path: &str) -> usize {
        self.invalidate_facts_for_file_filtered(file_path, None)
    }

    /// Invalidate active non-decision/non-AST manual facts originating from a modified file,
    /// preserving `Decision` rulings and allowing `reconcile_ast_facts` to diff AST edges cleanly.
    pub fn invalidate_manual_facts_for_file(&mut self, file_path: &str) -> usize {
        self.invalidate_facts_for_file_filtered(file_path, Some(FactProvenance::Manual))
    }

    fn invalidate_facts_for_file_filtered(
        &mut self,
        file_path: &str,
        only_provenance: Option<FactProvenance>,
    ) -> usize {
        let norm_target = file_path.trim_start_matches("./").replace('\\', "/");
        let now = chrono::Utc::now().to_rfc3339();
        let mut count = 0;
        for fact in &mut self.facts {
            if !fact.is_valid() {
                continue;
            }
            if let Some(prov) = only_provenance {
                if fact.provenance != prov {
                    continue;
                }
            }
            let norm_src = fact.source_file.trim_start_matches("./").replace('\\', "/");
            if norm_src == norm_target || norm_src.ends_with(&norm_target) {
                fact.invalid_at = Some(now.clone());
                count += 1;
            }
        }
        count
    }

    /// Reconciles high-signal `CodeGraph` AST invariants (`ExactImport` module edges, `Implements`
    /// bindings, and dominator chokepoints) into bi-temporal `AstGraph` facts.
    ///
    /// Unchanged facts keep their original `valid_at` timestamp; removed edges receive
    /// `invalid_at = Some(now)`; newly observed relationships are recorded with `valid_at = now`.
    pub fn reconcile_ast_facts(
        &mut self,
        graph: &CodeGraph,
        workspace_root: &Path,
        touched_files: Option<&[String]>,
    ) -> TemporalReconcileStats {
        let pg = graph.graph();
        let rel_path = |p: &Path| -> String {
            p.strip_prefix(workspace_root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/")
        };

        let touched_set: Option<HashSet<String>> = touched_files.map(|files| {
            files
                .iter()
                .map(|f| f.trim_start_matches("./").replace('\\', "/"))
                .collect()
        });

        let in_scope = |src_rel: &str| -> bool {
            match &touched_set {
                Some(set) => set.contains(src_rel),
                None => true,
            }
        };

        // Candidate AST triples: (subject, predicate, object, source_file, provenance_ref, confidence, cardinality)
        let mut desired: Vec<(
            String,
            &'static str,
            String,
            String,
            String,
            f64,
            FactCardinality,
        )> = Vec::new();
        let mut seen_keys: HashSet<(String, &'static str, String)> = HashSet::new();

        // 1. ExactImport file-level module dependencies + cross-language HTTP route edges
        for edge in pg.edge_references() {
            let (pred, prov_ref_override) = match *edge.weight() {
                EdgeKind::Imports => ("imports", None),
                EdgeKind::HttpRoute => ("calls_route", Some("http_route")),
                _ => continue,
            };
            let conf = graph.edge_confidence(edge.source(), edge.target());
            if *edge.weight() == EdgeKind::Imports && conf < EdgeConfidence::ExactImport {
                continue;
            }
            let (Some(src), Some(dst)) =
                (pg.node_weight(edge.source()), pg.node_weight(edge.target()))
            else {
                continue;
            };
            if *edge.weight() == EdgeKind::HttpRoute
                && (src.kind != SymbolKind::File || dst.kind != SymbolKind::File)
            {
                continue;
            }
            let src_rel = rel_path(&src.file_path);
            let dst_rel = rel_path(&dst.file_path);
            if src_rel == dst_rel || !in_scope(&src_rel) {
                continue;
            }
            let key = (src_rel.clone(), pred, dst_rel.clone());
            if seen_keys.insert(key) {
                desired.push((
                    src_rel.clone(),
                    pred,
                    dst_rel,
                    src_rel,
                    prov_ref_override.unwrap_or(conf.as_str()).to_string(),
                    conf.weight(),
                    FactCardinality::MultiValued,
                ));
            }
        }

        // 2. High-confidence trait/interface implementations (`EdgeKind::Implements`)
        for edge in pg.edge_references() {
            if *edge.weight() != EdgeKind::Implements {
                continue;
            }
            let conf = graph.edge_confidence(edge.source(), edge.target());
            if conf < EdgeConfidence::SameFile {
                continue;
            }
            let (Some(src), Some(dst)) =
                (pg.node_weight(edge.source()), pg.node_weight(edge.target()))
            else {
                continue;
            };
            if src.kind == SymbolKind::File || dst.kind == SymbolKind::File {
                continue;
            }
            let src_rel = rel_path(&src.file_path);
            if !in_scope(&src_rel) {
                continue;
            }
            let key = (src.name.clone(), "implements", dst.name.clone());
            if seen_keys.insert(key) {
                desired.push((
                    src.name.clone(),
                    "implements",
                    dst.name.clone(),
                    src_rel,
                    conf.as_str().to_string(),
                    conf.weight(),
                    FactCardinality::MultiValued,
                ));
            }
        }

        // 3. Top dominator chokepoints (global structural invariants, always refreshed on full sync
        //    or when touched files overlap a chokepoint)
        let chokepoints = GraphAnalytics::find_chokepoints(graph, workspace_root, None, 6);
        for cp in chokepoints {
            if cp.dominated_count < 2 {
                continue;
            }
            if !in_scope(&cp.file_path) && touched_set.is_some() {
                continue;
            }
            let obj = format!("{} downstream symbols", cp.dominated_count);
            let key = (cp.symbol.clone(), "chokepoint_dominates", obj.clone());
            if seen_keys.insert(key) {
                desired.push((
                    cp.symbol,
                    "chokepoint_dominates",
                    obj,
                    cp.file_path,
                    "dominator".to_string(),
                    0.95,
                    FactCardinality::SingleValued,
                ));
            }
        }

        // Deterministic ordering + tight active budget
        desired.sort_by(|a, b| {
            b.5.partial_cmp(&a.5)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
                .then_with(|| a.1.cmp(b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        desired.truncate(Self::MAX_ACTIVE_AST_FACTS);

        let desired_set: HashSet<(String, String, String)> = desired
            .iter()
            .map(|(s, p, o, _, _, _, _)| (s.clone(), (*p).to_string(), o.clone()))
            .collect();

        let now = chrono::Utc::now().to_rfc3339();
        let mut invalidated = 0usize;
        let mut already_active: HashSet<(String, String, String)> = HashSet::new();

        for fact in &mut self.facts {
            if !fact.is_valid() || fact.provenance != FactProvenance::AstGraph {
                continue;
            }
            let norm_src = fact.source_file.trim_start_matches("./").replace('\\', "/");
            if !in_scope(&norm_src) {
                continue;
            }
            let triple = (
                fact.subject.clone(),
                fact.predicate.clone(),
                fact.object.clone(),
            );
            if desired_set.contains(&triple) {
                already_active.insert(triple);
            } else {
                fact.invalid_at = Some(now.clone());
                invalidated += 1;
            }
        }

        let mut added = 0usize;
        for (subj, pred, obj, src_file, prov_ref, conf, card) in desired {
            let triple = (subj.clone(), pred.to_string(), obj.clone());
            if already_active.contains(&triple) {
                continue;
            }
            let _ = self.record_fact_with_provenance(
                &subj,
                pred,
                &obj,
                &src_file,
                FactProvenance::AstGraph,
                Some(prov_ref),
                conf,
                card,
            );
            added += 1;
        }

        self.enforce_storage_cap();
        let active_total = self.facts.iter().filter(|f| f.is_valid()).count();
        TemporalReconcileStats {
            added,
            invalidated,
            active_total,
        }
    }

    /// Query all currently valid facts, optionally filtered by subject
    pub fn query_valid_facts(&self, subject: Option<&str>) -> Vec<&TemporalFact> {
        self.facts
            .iter()
            .filter(|f| f.is_valid())
            .filter(|f| match subject {
                Some(s) => f.subject.eq_ignore_ascii_case(s),
                None => true,
            })
            .collect()
    }

    /// Point-in-time bi-temporal query: returns all facts valid at `as_of_rfc3339`,
    /// optionally filtered by subject/object/source substring `target`.
    #[must_use]
    pub fn query_as_of(&self, as_of_rfc3339: &str, target: Option<&str>) -> Vec<&TemporalFact> {
        let target_lower = target.map(|t| t.trim().to_ascii_lowercase());
        self.facts
            .iter()
            .filter(|f| f.is_valid_at(as_of_rfc3339))
            .filter(|f| match target_lower.as_deref() {
                Some(t) if !t.is_empty() => {
                    f.subject.to_ascii_lowercase().contains(t)
                        || f.object.to_ascii_lowercase().contains(t)
                        || f.source_file.to_ascii_lowercase().contains(t)
                }
                _ => true,
            })
            .collect()
    }

    /// Queries facts matching an optional subject/object/source filter, with optional invalidated history.
    #[must_use]
    pub fn query_matching(
        &self,
        target: Option<&str>,
        include_invalidated: bool,
        limit: usize,
    ) -> Vec<&TemporalFact> {
        let target_lower = target.map(|t| t.trim().to_ascii_lowercase());
        let cap = limit.clamp(1, 100);
        let mut hits: Vec<&TemporalFact> = self
            .facts
            .iter()
            .filter(|f| include_invalidated || f.is_valid())
            .filter(|f| match target_lower.as_deref() {
                Some(t) if !t.is_empty() => {
                    f.subject.to_ascii_lowercase().contains(t)
                        || f.object.to_ascii_lowercase().contains(t)
                        || f.source_file.to_ascii_lowercase().contains(t)
                        || f.provenance_ref
                            .as_deref()
                            .is_some_and(|r| r.to_ascii_lowercase().contains(t))
                }
                _ => true,
            })
            .collect();
        // Sort active first, then highest provenance priority, then newest valid_at
        hits.sort_by(|a, b| {
            b.is_valid()
                .cmp(&a.is_valid())
                .then_with(|| {
                    b.provenance
                        .prompt_priority()
                        .cmp(&a.provenance.prompt_priority())
                })
                .then_with(|| b.valid_at.cmp(&a.valid_at))
        });
        hits.truncate(cap);
        hits
    }

    /// Formats a bi-temporal fact timeline as concise Markdown for `graph_query(action="timeline")`.
    #[must_use]
    pub fn format_timeline_markdown(facts: &[&TemporalFact], subtitle: &str) -> String {
        if facts.is_empty() {
            return format!(
                "### ⏳ Bi-Temporal Knowledge Timeline ({})\n\nNo temporal facts matched this query.",
                subtitle
            );
        }
        let mut out = format!(
            "### ⏳ Bi-Temporal Knowledge Timeline ({} — {} fact(s))\n\n",
            subtitle,
            facts.len()
        );
        out.push_str("| Status | Fact | Provenance | Valid Window | Source |\n");
        out.push_str("| :---: | :--- | :---: | :--- | :--- |\n");
        for f in facts {
            let status = if f.is_valid() {
                "🟢 ACTIVE"
            } else {
                "⚪ INVALID"
            };
            let prov = match f.provenance_ref.as_deref() {
                Some(r) if !r.is_empty() => format!("`{}:{}`", f.provenance.as_str(), r),
                _ => format!("`{}`", f.provenance.as_str()),
            };
            let valid_short = f.valid_at.get(..19).unwrap_or(&f.valid_at);
            let window = match f.invalid_at.as_deref() {
                Some(inv) => {
                    let inv_short = inv.get(..19).unwrap_or(inv);
                    match f.superseded_by.as_deref() {
                        Some(rep) => format!(
                            "`{}` → `{}` (replaced by `{}`)",
                            valid_short, inv_short, rep
                        ),
                        None => format!("`{}` → `{}`", valid_short, inv_short),
                    }
                }
                None => format!("`{}` → `now`", valid_short),
            };
            out.push_str(&format!(
                "| {} | `{}` **{}** `{}` | {} | {} | `{}` |\n",
                status, f.subject, f.predicate, f.object, prov, window, f.source_file
            ));
        }
        out
    }

    /// Formats currently valid architectural facts into a compact, bounded markdown block
    /// for injection into the agent's reasoning context (prioritizing Decision/Manual facts).
    pub fn format_active_context(&self) -> String {
        let mut valid_facts = self.query_valid_facts(None);
        if valid_facts.is_empty() {
            return String::new();
        }
        valid_facts.sort_by(|a, b| {
            b.provenance
                .prompt_priority()
                .cmp(&a.provenance.prompt_priority())
                .then_with(|| {
                    b.confidence
                        .partial_cmp(&a.confidence)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| b.valid_at.cmp(&a.valid_at))
        });

        let total_valid = valid_facts.len();
        let shown = valid_facts.into_iter().take(Self::MAX_PROMPT_CONTEXT_FACTS);

        let mut out = String::from("<temporal_architecture_memory>\n");
        out.push_str("# Verified Active Architectural Invariants (Bi-Temporal Memory):\n");
        for fact in shown {
            let prov_badge = match fact.provenance_ref.as_deref() {
                Some(r) if !r.is_empty() => format!("[{}:{}]", fact.provenance.as_str(), r),
                _ => format!("[{}]", fact.provenance.as_str()),
            };
            out.push_str(&format!(
                "- {} `{}` {} `{}` (source: `{}`)\n",
                prov_badge, fact.subject, fact.predicate, fact.object, fact.source_file
            ));
        }
        if total_valid > Self::MAX_PROMPT_CONTEXT_FACTS {
            out.push_str(&format!(
                "- *(+{} more active facts; inspect via `graph_query(action=\"timeline\")`)*\n",
                total_valid - Self::MAX_PROMPT_CONTEXT_FACTS
            ));
        }
        out.push_str("</temporal_architecture_memory>\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_temporal_memory_evolution_and_invalidation() {
        let mut store = TemporalMemoryStore::default();
        store.record_fact("Config", "loaded_by", "RawConfig", "src/config/mod.rs");

        let valid = store.query_valid_facts(Some("Config"));
        assert_eq!(valid.len(), 1);
        assert_eq!(valid[0].object, "RawConfig");

        // Architectural change: Config is now loaded by DynamicConfig
        store.record_fact(
            "Config",
            "loaded_by",
            "DynamicConfig",
            "src/config/dynamic.rs",
        );

        let updated_valid = store.query_valid_facts(Some("Config"));
        assert_eq!(updated_valid.len(), 1);
        assert_eq!(updated_valid[0].object, "DynamicConfig");

        // Check total history: 2 facts, one invalidated with superseded_by link
        assert_eq!(store.facts.len(), 2);
        assert!(store.facts[0].invalid_at.is_some());
        assert_eq!(
            store.facts[0].superseded_by.as_deref(),
            Some(store.facts[1].id.as_str())
        );
        assert!(store.facts[1].invalid_at.is_none());

        // File-based invalidation
        let invalidated = store.invalidate_facts_for_file("src/config/dynamic.rs");
        assert_eq!(invalidated, 1);
        assert_eq!(store.query_valid_facts(Some("Config")).len(), 0);
    }

    #[test]
    fn test_bi_temporal_point_in_time_and_ast_reconciliation() {
        let ws =
            std::env::temp_dir().join(format!("minicode_temporal_ast_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("alpha.rs"), "pub fn compute_alpha() -> i32 { 1 }\n").unwrap();
        std::fs::write(ws.join("beta.rs"), "pub fn compute_beta() -> i32 { 2 }\n").unwrap();
        std::fs::write(
            ws.join("app.rs"),
            "use crate::alpha::compute_alpha;\npub fn main() { let _ = compute_alpha(); }\n",
        )
        .unwrap();

        let graph1 = CodeGraph::load_or_build(&ws).unwrap();
        let mut store = TemporalMemoryStore::default();
        let stats1 = store.reconcile_ast_facts(&graph1, &ws, None);
        assert!(stats1.added >= 1, "Expected ExactImport fact added");
        assert!(store
            .query_valid_facts(Some("app.rs"))
            .iter()
            .any(|f| f.predicate == "imports" && f.object == "alpha.rs"));

        // Reconciling unchanged graph must be idempotent (0 added, 0 invalidated)
        let stats_same = store.reconcile_ast_facts(&graph1, &ws, None);
        assert_eq!(stats_same.added, 0);
        assert_eq!(stats_same.invalidated, 0);

        // Capture timestamp before switching import from alpha.rs to beta.rs
        std::thread::sleep(std::time::Duration::from_millis(15));
        let mid_ts = chrono::Utc::now().to_rfc3339();
        std::thread::sleep(std::time::Duration::from_millis(15));

        std::fs::write(
            ws.join("app.rs"),
            "use crate::beta::compute_beta;\npub fn main() { let _ = compute_beta(); }\n",
        )
        .unwrap();
        let mut graph2 = graph1;
        graph2.incremental_update(&ws).unwrap();

        let stats2 = store.reconcile_ast_facts(&graph2, &ws, Some(&["app.rs".to_string()]));
        assert_eq!(stats2.added, 1);
        assert_eq!(stats2.invalidated, 1);

        // Current active state imports beta.rs only
        let now_facts = store.query_valid_facts(Some("app.rs"));
        assert!(now_facts.iter().any(|f| f.object == "beta.rs"));
        assert!(!now_facts.iter().any(|f| f.object == "alpha.rs"));

        // Point-in-time query at mid_ts recovers historical alpha.rs import!
        let past_facts = store.query_as_of(&mid_ts, Some("app.rs"));
        assert!(
            past_facts.iter().any(|f| f.object == "alpha.rs"),
            "Point-in-time query must recover historical alpha.rs fact, got {:?}",
            past_facts
        );
        assert!(!past_facts.iter().any(|f| f.object == "beta.rs"));

        std::fs::remove_dir_all(&ws).ok();
    }
}
