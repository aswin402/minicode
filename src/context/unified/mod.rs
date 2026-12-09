//! Unified Context Fabric (`mc://` VFS, Merkle L0/L1/L2 Tiers, Cross-Repo Global Store,
//! Associative Relation Graph + PPR + Ebbinghaus Hotness, Observable Retrieval Trajectories with
//! Online Hedge Weight Calibration, and Session-End 6-Category Memory Consolidation).

pub mod consolidation;
pub mod global_store;
pub mod relations;
pub mod tiers;
pub mod trajectory;
pub mod vfs;

use crate::context::doc_tree::{
    drilldown_markdown_section, parse_markdown_doc_tree, render_markdown_page_index,
};
use crate::context::search::lexical::{score_bm25f_batch, tokenize_terms, Bm25FieldDoc};
use crate::vault::VaultStore;
use chrono::Utc;
use consolidation::{MemoryVfsMount, SessionVfsMount};
use global_store::{repo_fingerprint, GlobalContextMount, GlobalContextStore, RecallWebMount};
use relations::{PprExpansionHit, RelationGraphStore};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tiers::{
    estimate_tokens, merkle_hash_bytes, textrank_extract, WorkspaceTierMount, L0_MAX_CHARS,
};
use trajectory::{
    CandidateTrace, PrunedCandidate, RetrievalTrajectory, StoreWeightCalibrator, TrajectoryLedger,
};
use vfs::{
    ContextMount, ContextTier, ContextVfsRouter, StableIdRegistry, VfsEntry, VfsEntryKind,
    VfsReadResult, VfsSearchHit, MC_SCHEME,
};

/// [`ContextMount`] exposing project `.minicode/wiki/` (OKF v0.2) and `brain/pages/` at `mc://wiki`.
pub struct WikiVfsMount {
    workspace_root: PathBuf,
}

impl WikiVfsMount {
    #[must_use]
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
        }
    }

    fn collect_wiki_docs(&self) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        for (prefix, root) in [
            ("wiki", self.workspace_root.join(".minicode").join("wiki")),
            ("brain", self.workspace_root.join("brain").join("pages")),
        ] {
            if !root.exists() {
                continue;
            }
            if let Ok(rd) = fs::read_dir(&root) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("md") {
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            let key = if prefix == "wiki" {
                                stem.to_string()
                            } else {
                                format!("brain/{stem}")
                            };
                            out.push((key, path));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }
}

impl ContextMount for WikiVfsMount {
    fn mount_prefix(&self) -> &str {
        "wiki"
    }

    fn list(&self, _rel_path: &str) -> Vec<VfsEntry> {
        self.collect_wiki_docs()
            .into_iter()
            .filter_map(|(key, path)| {
                let raw = fs::read_to_string(&path).ok()?;
                let l0 = textrank_extract(&raw, L0_MAX_CHARS);
                Some(VfsEntry {
                    uri: format!("{MC_SCHEME}wiki/{key}"),
                    stable_id: None,
                    name: key,
                    kind: VfsEntryKind::Document,
                    l0_abstract: l0,
                    estimated_tokens: estimate_tokens(&raw),
                    content_hash: Some(merkle_hash_bytes(raw.as_bytes())),
                })
            })
            .collect()
    }

    fn stat(&self, rel_path: &str) -> Option<VfsEntry> {
        let key = rel_path.trim_matches('/').trim_end_matches(".md");
        self.list("").into_iter().find(|e| e.name == key)
    }

    fn read(
        &self,
        rel_path: &str,
        tier: ContextTier,
        fragment: Option<&str>,
    ) -> Option<VfsReadResult> {
        let key = rel_path.trim_matches('/').trim_end_matches(".md");
        let (_, path) = self
            .collect_wiki_docs()
            .into_iter()
            .find(|(k, _)| k == key)?;
        let raw = fs::read_to_string(&path).ok()?;
        let content = match tier {
            ContextTier::L0 => textrank_extract(&raw, L0_MAX_CHARS),
            ContextTier::L1 => render_markdown_page_index(key, &raw),
            ContextTier::L2 => fragment
                .and_then(|f| drilldown_markdown_section(&path, key, f))
                .unwrap_or(raw.clone()),
        };
        Some(VfsReadResult {
            uri: format!("{MC_SCHEME}wiki/{key}"),
            stable_id: None,
            tier,
            estimated_tokens: estimate_tokens(&content),
            content,
            has_deeper_tier: tier != ContextTier::L2,
            content_hash: Some(merkle_hash_bytes(raw.as_bytes())),
        })
    }

    fn search(&self, query: &str, limit: usize) -> Vec<VfsSearchHit> {
        let docs: Vec<(String, String, String)> = self
            .collect_wiki_docs()
            .into_iter()
            .filter_map(|(key, path)| {
                let raw = fs::read_to_string(&path).ok()?;
                let tree = parse_markdown_doc_tree(&raw);
                let title = tree
                    .sections
                    .first()
                    .map(|s| s.title.clone())
                    .unwrap_or_else(|| key.clone());
                Some((key, title, raw))
            })
            .collect();
        if docs.is_empty() {
            return Vec::new();
        }
        let field_vecs: Vec<[(&str, f32); 3]> = docs
            .iter()
            .map(|(k, title, body)| {
                [
                    (k.as_str(), 2.5),
                    (title.as_str(), 3.0),
                    (body.as_str(), 1.2),
                ]
            })
            .collect();
        let bm_docs: Vec<Bm25FieldDoc<'_>> = field_vecs
            .iter()
            .map(|f| Bm25FieldDoc {
                fields: f.as_slice(),
            })
            .collect();
        let scores = score_bm25f_batch(query, &bm_docs);

        let mut hits: Vec<VfsSearchHit> = docs
            .into_iter()
            .zip(scores)
            .filter(|(_, s)| *s > 0.0)
            .map(|((key, title, body), score)| VfsSearchHit {
                uri: format!("{MC_SCHEME}wiki/{key}"),
                stable_id: None,
                store: "wiki".to_string(),
                title,
                l0_abstract: textrank_extract(&body, 220),
                score,
                kind: VfsEntryKind::Document,
            })
            .collect();
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits.truncate(limit);
        hits
    }
}

/// [`ContextMount`] exposing [`MiniVault`] skills as first-class `mc://skills/<name>` URIs.
pub struct SkillsVfsMount {
    workspace_root: PathBuf,
}

impl SkillsVfsMount {
    #[must_use]
    pub fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
        }
    }
}

impl ContextMount for SkillsVfsMount {
    fn mount_prefix(&self) -> &str {
        "skills"
    }

    fn list(&self, _rel_path: &str) -> Vec<VfsEntry> {
        let vault = VaultStore::new(&self.workspace_root);
        vault
            .list_all_skills()
            .into_iter()
            .map(|skill| VfsEntry {
                uri: format!("{MC_SCHEME}skills/{}", skill.name),
                stable_id: None,
                name: skill.name,
                kind: VfsEntryKind::Skill,
                l0_abstract: skill.description,
                estimated_tokens: estimate_tokens(&skill.instructions),
                content_hash: Some(merkle_hash_bytes(skill.raw_content.as_bytes())),
            })
            .collect()
    }

    fn stat(&self, rel_path: &str) -> Option<VfsEntry> {
        let name = rel_path.trim_matches('/');
        let vault = VaultStore::new(&self.workspace_root);
        let skill = vault.get_skill(name).ok()?;
        Some(VfsEntry {
            uri: format!("{MC_SCHEME}skills/{}", skill.name),
            stable_id: None,
            name: skill.name,
            kind: VfsEntryKind::Skill,
            l0_abstract: skill.description,
            estimated_tokens: estimate_tokens(&skill.instructions),
            content_hash: Some(merkle_hash_bytes(skill.raw_content.as_bytes())),
        })
    }

    fn read(
        &self,
        rel_path: &str,
        tier: ContextTier,
        fragment: Option<&str>,
    ) -> Option<VfsReadResult> {
        let name = rel_path.trim_matches('/');
        let vault = VaultStore::new(&self.workspace_root);
        let skill = vault.get_skill(name).ok()?;
        let content = if let Some(sec_q) = fragment.filter(|f| !f.trim().is_empty()) {
            crate::vault::compiler::SkillCompiler::select_section_from_skill(
                &self.workspace_root,
                &skill,
                sec_q,
            )
            .map(|(h, body)| format!("# {} # {}\n\n{}", skill.name, h, body))
            .unwrap_or_else(|| skill.raw_content.clone())
        } else {
            match tier {
                ContextTier::L0 => format!(
                    "{} [{} · {}]: {}",
                    skill.name,
                    skill.kind().as_str(),
                    skill.scope.as_str(),
                    skill.description
                ),
                ContextTier::L1 => render_markdown_page_index(&skill.name, &skill.instructions),
                ContextTier::L2 => skill.raw_content.clone(),
            }
        };
        Some(VfsReadResult {
            uri: format!("{MC_SCHEME}skills/{}", skill.name),
            stable_id: None,
            tier,
            estimated_tokens: estimate_tokens(&content),
            content,
            has_deeper_tier: tier != ContextTier::L2 && fragment.is_none(),
            content_hash: Some(merkle_hash_bytes(skill.raw_content.as_bytes())),
        })
    }

    fn search(&self, query: &str, limit: usize) -> Vec<VfsSearchHit> {
        let vault = VaultStore::new(&self.workspace_root);
        let matches = vault.search_skills(query);
        matches
            .into_iter()
            .take(limit)
            .enumerate()
            .map(|(rank, skill)| VfsSearchHit {
                uri: format!("{MC_SCHEME}skills/{}", skill.name),
                stable_id: None,
                store: "skills".to_string(),
                title: skill.name,
                l0_abstract: skill.description,
                score: 1.0 / (1.0 + 0.15 * rank as f32),
                kind: VfsEntryKind::Skill,
            })
            .collect()
    }
}

/// Result of a unified, trajectory-logged cross-store retrieval pass.
#[derive(Debug, Clone)]
pub struct UnifiedRetrievalOutcome {
    pub hits: Vec<(VfsSearchHit, f64)>,
    pub ppr_neighbors: Vec<PprExpansionHit>,
    pub trajectory: RetrievalTrajectory,
}

/// High-level facade assembling all 7 `mc://` mounts, associative PPR expansion, Ebbinghaus
/// hotness, and Hedge-calibrated trajectory logging for both tools and autonomous orchestrator use.
pub struct UnifiedContextEngine;

impl UnifiedContextEngine {
    /// Builds a [`ContextVfsRouter`] wired with all 7 standard `mc://` namespaces.
    #[must_use]
    pub fn build_router(
        workspace_root: &Path,
        global_store: GlobalContextStore,
    ) -> ContextVfsRouter {
        let reg_path = StableIdRegistry::workspace_registry_path(workspace_root);
        let ids = StableIdRegistry::load(&reg_path);
        let mut router = ContextVfsRouter::new(ids);

        router.register_mount(Arc::new(WorkspaceTierMount::new(workspace_root)));
        router.register_mount(Arc::new(WikiVfsMount::new(workspace_root)));
        router.register_mount(Arc::new(GlobalContextMount::new(
            global_store,
            Some(workspace_root),
        )));
        router.register_mount(Arc::new(RecallWebMount::new(workspace_root)));
        router.register_mount(Arc::new(MemoryVfsMount::new(workspace_root)));
        router.register_mount(Arc::new(SkillsVfsMount::new(workspace_root)));
        router.register_mount(Arc::new(SessionVfsMount::new(workspace_root)));
        router
    }

    /// Runs unified cross-store search weighted by self-calibrating Hedge store weights +
    /// Ebbinghaus hotness + Personalized PageRank associative expansion, recording an auditable
    /// [`RetrievalTrajectory`] in `.minicode/context/trajectories.jsonl`.
    #[must_use]
    pub fn retrieve_with_trajectory(
        workspace_root: &Path,
        global_store: GlobalContextStore,
        query: &str,
        scope_uri: Option<&str>,
        limit: usize,
        token_budget: usize,
    ) -> UnifiedRetrievalOutcome {
        let started = Instant::now();
        let mut router = Self::build_router(workspace_root, global_store);
        let calibrator = StoreWeightCalibrator::load(workspace_root);
        let mut relations = RelationGraphStore::load(workspace_root);
        let now_epoch = Utc::now().timestamp();

        let raw_hits = router
            .search(query, scope_uri, limit.saturating_mul(3).max(12))
            .unwrap_or_default();

        let mut stores_queried: Vec<String> = raw_hits
            .iter()
            .map(|h| h.store.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        stores_queried.sort();

        // Re-score each candidate with calibrated Hedge store weight × (1 + 0.35 * hotness)
        let mut scored: Vec<(VfsSearchHit, f64, f64, f64)> = raw_hits
            .into_iter()
            .map(|hit| {
                let w = calibrator.weight_for(&hit.store);
                let h = relations.hotness_score(&hit.uri, now_epoch);
                let final_s = (hit.score as f64) * w * (1.0 + 0.35 * h);
                (hit, w, h, final_s)
            })
            .collect();
        scored.sort_by(|a, b| {
            b.3.partial_cmp(&a.3)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.uri.cmp(&b.0.uri))
        });

        let mut selected_hits: Vec<(VfsSearchHit, f64)> = Vec::new();
        let mut selected_traces: Vec<CandidateTrace> = Vec::new();
        let mut pruned: Vec<PrunedCandidate> = Vec::new();
        let mut tokens_used = 0usize;

        for (hit, w, h, final_s) in scored {
            let est_tok = estimate_tokens(&hit.l0_abstract).saturating_add(14);
            if selected_hits.len() >= limit {
                pruned.push(PrunedCandidate {
                    uri: hit.uri,
                    store: hit.store,
                    score: final_s,
                    reason: "limit_cap".to_string(),
                });
                continue;
            }
            if tokens_used + est_tok > token_budget && !selected_hits.is_empty() {
                pruned.push(PrunedCandidate {
                    uri: hit.uri,
                    store: hit.store,
                    score: final_s,
                    reason: "budget_cap".to_string(),
                });
                continue;
            }
            tokens_used += est_tok;
            selected_traces.push(CandidateTrace {
                uri: hit.uri.clone(),
                store: hit.store.clone(),
                tier: ContextTier::L0,
                raw_score: hit.score as f64,
                store_weight: w,
                hotness_bonus: h,
                ppr_score: 0.0,
                final_score: final_s,
                estimated_tokens: est_tok,
            });
            selected_hits.push((hit, final_s));
        }

        // Personalized PageRank associative neighbor discovery seeded from top hits
        let ppr_seeds: Vec<(String, f64)> = selected_hits
            .iter()
            .take(5)
            .map(|(h, s)| (h.uri.clone(), *s))
            .collect();
        let ppr_neighbors = relations.expand_ppr(&ppr_seeds, 4, now_epoch);
        let ppr_discovered: Vec<String> = ppr_neighbors.iter().map(|n| n.uri.clone()).collect();

        // Record passive retrieval access for Ebbinghaus hotness tracking
        for (hit, _) in &selected_hits {
            relations.record_access(&hit.uri);
        }
        let _ = relations.save(workspace_root);
        let _ = router
            .registry()
            .save(&StableIdRegistry::workspace_registry_path(workspace_root));

        let trace_seed = format!(
            "{}:{}:{}",
            query,
            Utc::now().timestamp_nanos_opt().unwrap_or(0),
            selected_hits.len()
        );
        let trajectory = RetrievalTrajectory {
            trace_id: format!("tr-{}", &merkle_hash_bytes(trace_seed.as_bytes())[..10]),
            timestamp: Utc::now().to_rfc3339(),
            query: query.to_string(),
            decomposed_terms: tokenize_terms(query),
            stores_queried,
            selected: selected_traces,
            pruned,
            ppr_discovered,
            total_tokens_injected: tokens_used,
            duration_ms: started.elapsed().as_millis() as u64,
            utilized_uris: Vec::new(),
        };
        let _ = TrajectoryLedger::record(workspace_root, &trajectory);

        UnifiedRetrievalOutcome {
            hits: selected_hits,
            ppr_neighbors,
            trajectory,
        }
    }

    /// Autonomous, noise-gated L0 context block injected into the orchestrator at turn start
    /// (`WorkflowRouter`) — surfaces matching cross-repo global docs, 6-category memories,
    /// historical sessions, and PPR associative neighbors ONLY when genuine signal exists.
    #[must_use]
    pub fn build_autonomous_orchestrator_block(
        workspace_root: &Path,
        user_query: &str,
        token_budget: usize,
    ) -> Option<String> {
        let q = user_query.trim();
        if q.len() < 8 {
            return None;
        }
        let global_store = GlobalContextStore::default_global();
        let repo_fp = repo_fingerprint(workspace_root);
        let global_hits = global_store.select_for_prompt(q, Some(&repo_fp), 3);

        let mem_store = consolidation::ConsolidatedMemoryStore::load(workspace_root);
        let mem_hits: Vec<_> = mem_store
            .search(q, None, 3)
            .into_iter()
            .filter(|(_, s)| *s >= 0.015)
            .collect();

        let mut sess_idx = consolidation::SessionSearchIndex::load(workspace_root);
        let _ = sess_idx.sync_from_disk(workspace_root);
        let sess_hits: Vec<_> = sess_idx
            .search(q, 2)
            .into_iter()
            .filter(|(_, s)| *s >= 0.016)
            .collect();

        // Seed associative PPR from any workspace/memory/global hits
        let mut ppr_seeds: Vec<(String, f64)> = Vec::new();
        for (doc, s) in &global_hits {
            ppr_seeds.push((doc.uri.clone(), *s as f64));
        }
        for (mem, s) in &mem_hits {
            ppr_seeds.push((mem.mc_uri(), *s as f64));
        }
        let relations = RelationGraphStore::load(workspace_root);
        let ppr_hits = relations.expand_ppr(&ppr_seeds, 3, Utc::now().timestamp());

        if global_hits.is_empty()
            && mem_hits.is_empty()
            && sess_hits.is_empty()
            && ppr_hits.is_empty()
        {
            return None;
        }

        let mut out = String::from(
            "<unified_context_l0 note=\"Auto-surfaced L0 abstracts across mc:// namespaces. Escalate via context_fs(action='read', uri='mc://...', tier='l1'|'l2') only when needed.\">\n",
        );
        let mut used_tokens = estimate_tokens(&out);
        let mut traces = Vec::new();

        for (doc, score) in &global_hits {
            let line = format!(
                "- [global] `{}` (`{}`) — {}\n",
                doc.uri, doc.stable_id, doc.l0_abstract
            );
            let t = estimate_tokens(&line);
            if used_tokens + t > token_budget {
                break;
            }
            used_tokens += t;
            out.push_str(&line);
            traces.push(CandidateTrace {
                uri: doc.uri.clone(),
                store: "global".to_string(),
                tier: ContextTier::L0,
                raw_score: *score as f64,
                store_weight: 1.0,
                hotness_bonus: 0.0,
                ppr_score: 0.0,
                final_score: *score as f64,
                estimated_tokens: t,
            });
        }

        for (mem, score) in &mem_hits {
            let line = format!(
                "- [memory:{}] `{}` — **{}** {}: {}\n",
                mem.category.folder_name(),
                mem.mc_uri(),
                mem.subject,
                mem.predicate,
                mem.l0_abstract
            );
            let t = estimate_tokens(&line);
            if used_tokens + t > token_budget {
                break;
            }
            used_tokens += t;
            out.push_str(&line);
            traces.push(CandidateTrace {
                uri: mem.mc_uri(),
                store: "memory".to_string(),
                tier: ContextTier::L0,
                raw_score: *score as f64,
                store_weight: 1.0,
                hotness_bonus: 0.0,
                ppr_score: 0.0,
                final_score: *score as f64,
                estimated_tokens: t,
            });
        }

        for (sess, score) in &sess_hits {
            let uri = format!("{MC_SCHEME}sessions/{}", sess.session_id);
            let line = format!("- [session] `{uri}` — {}\n", sess.l0_abstract);
            let t = estimate_tokens(&line);
            if used_tokens + t > token_budget {
                break;
            }
            used_tokens += t;
            out.push_str(&line);
            traces.push(CandidateTrace {
                uri,
                store: "sessions".to_string(),
                tier: ContextTier::L0,
                raw_score: *score as f64,
                store_weight: 1.0,
                hotness_bonus: 0.0,
                ppr_score: 0.0,
                final_score: *score as f64,
                estimated_tokens: t,
            });
        }

        for ppr in &ppr_hits {
            let line = format!(
                "- [linked:{}] `{}` (via `{}`, ppr={:.2})\n",
                ppr.via_kind.as_str(),
                ppr.uri,
                ppr.seed_uri,
                ppr.ppr_score
            );
            let t = estimate_tokens(&line);
            if used_tokens + t > token_budget {
                break;
            }
            used_tokens += t;
            out.push_str(&line);
        }

        out.push_str("</unified_context_l0>");

        // Persist observable trajectory for autonomous orchestrator injection too
        let trace_seed = format!("auto:{q}:{}", Utc::now().timestamp_nanos_opt().unwrap_or(0));
        let trace = RetrievalTrajectory {
            trace_id: format!("tr-{}", &merkle_hash_bytes(trace_seed.as_bytes())[..10]),
            timestamp: Utc::now().to_rfc3339(),
            query: q.to_string(),
            decomposed_terms: tokenize_terms(q),
            stores_queried: vec!["global".into(), "memory".into(), "sessions".into()],
            selected: traces,
            pruned: Vec::new(),
            ppr_discovered: ppr_hits.into_iter().map(|p| p.uri).collect(),
            total_tokens_injected: used_tokens,
            duration_ms: 0,
            utilized_uris: Vec::new(),
        };
        let _ = TrajectoryLedger::record(workspace_root, &trace);

        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use consolidation::{ConsolidatedMemoryStore, MemoryCandidate, MemoryCategory};

    #[test]
    fn test_unified_engine_retrieves_across_mounts_runs_ppr_and_records_trajectory() {
        let ws = tempfile::tempdir().expect("ws");
        let global_dir = tempfile::tempdir().expect("global");
        fs::create_dir_all(ws.path().join("src")).expect("mkdir");
        fs::write(
            ws.path().join("src/retry.rs"),
            "//! Exponential backoff retry policy.\npub fn retry_backoff(attempt: u32) -> u64 { 1u64 << attempt.min(6) }\n",
        )
        .expect("write retry");

        let gstore = GlobalContextStore::at_dir(global_dir.path());
        let gdoc = gstore
            .upsert_doc(
                "runbooks/retry_policy.md",
                "# Distributed Retry Policy\n\nAlways apply jittered exponential backoff with bounded max attempts.",
                &["retry".into(), "resilience".into()],
                Some(&repo_fingerprint(ws.path())),
            )
            .expect("upsert global");

        let mut mstore = ConsolidatedMemoryStore::default();
        let _ = mstore
            .consolidate_batch(
                ws.path(),
                &[MemoryCandidate {
                    category: MemoryCategory::Pattern,
                    subject: "retry_backoff".into(),
                    predicate: "requires".into(),
                    statement: "Cap retry shifts at 6 to prevent u64 overflow in backoff math."
                        .into(),
                    source_session_id: "sess-retry-1".into(),
                    evidence_uris: vec!["mc://workspace/src/retry.rs".into()],
                    confidence: 0.92,
                }],
            )
            .expect("consolidate");

        let mut rels = RelationGraphStore::load(ws.path());
        rels.add_link(
            "mc://workspace/src/retry.rs",
            &gdoc.uri,
            relations::RelationKind::References,
        );
        rels.save(ws.path()).expect("save rels");

        tiers::MerkleTierTree::invalidate_cache();
        let outcome = UnifiedContextEngine::retrieve_with_trajectory(
            ws.path(),
            gstore,
            "exponential backoff retry overflow",
            None,
            6,
            600,
        );
        assert!(!outcome.hits.is_empty());
        assert!(!outcome.trajectory.selected.is_empty());

        // Verify trajectory was persisted on disk & Hedge feedback updates store weights
        let recent = TrajectoryLedger::load_recent(ws.path(), 5);
        assert_eq!(recent.len(), 1);
        let used = vec![outcome.hits[0].0.uri.clone()];
        let updated =
            TrajectoryLedger::record_feedback(ws.path(), Some(&outcome.trajectory.trace_id), &used)
                .expect("feedback");
        assert!(updated);
    }
}
