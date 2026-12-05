use crate::context::episodic::EpisodicMemory;
use crate::context::graph::CodeGraph;
use crate::context::hybrid::{HybridHit, HybridIndex};
use crate::context::quantize::{PolarQuant2Fixed, QueryLut2Bit};
use crate::context::semantic::SemanticIndex;
use crate::context::wiki::WikiManager;
use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

/// Declarative multiplicative OKF v0.2 trust-tier priors for wiki knowledge fusion.
const OKF_TRUST_PRIOR_TABLE: &[(&str, f32)] = &[
    ("human-reviewed", 1.25),
    ("machine-confirmed", 1.12),
    ("unverified", 1.00),
];

/// Individual ranked code declaration or snippet match.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FusedCodeHit {
    pub file_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub snippet: String,
    pub symbol_name: Option<String>,
    pub symbol_kind: Option<String>,
    pub pagerank_score: f64,
    pub fused_score: f64,
    pub match_sources: Vec<String>,
}

/// AST call-graph connectivity and caller/callee context for a matched symbol.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FusedCallGraphNode {
    pub symbol: String,
    pub file_path: String,
    pub incoming_callers: Vec<String>,
    pub outgoing_callees: Vec<String>,
}

/// Relevant architectural wiki document or decision record.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FusedWikiHit {
    pub topic: String,
    pub title: String,
    pub relevance_score: f32,
    pub snippet: String,
}

/// Relevant cross-session episodic memory of past solved tasks or lessons.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FusedEpisodeHit {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub relevance_score: f32,
    pub code_references: Vec<String>,
}

/// Synthesized, multi-modal knowledge package returned by `hybrid_retrieve`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FusedKnowledgeBundle {
    pub query: String,
    pub primary_code_matches: Vec<FusedCodeHit>,
    pub call_graph_context: Vec<FusedCallGraphNode>,
    pub wiki_insights: Vec<FusedWikiHit>,
    pub episodic_memories: Vec<FusedEpisodeHit>,
    #[serde(default)]
    pub associative_links: Vec<crate::context::unified::relations::PprExpansionHit>,
    pub total_candidates_evaluated: usize,
    pub retrieval_duration_ms: u64,
}

/// Multi-Modal Knowledge Fusion Engine uniting AST CodeGraph, BM25, Semantic Embeddings,
/// Architectural Wiki, and Episodic Memory.
pub struct KnowledgeFusionEngine;

impl KnowledgeFusionEngine {
    /// Retrieves and synthesizes multi-modal context for a query across code, graph, wiki, and memory.
    pub fn retrieve(
        workspace_root: &Path,
        query: &str,
        limit: usize,
        include_graph: bool,
        include_wiki: bool,
        include_memory: bool,
    ) -> Result<FusedKnowledgeBundle> {
        let start = Instant::now();
        let query_trimmed = query.trim();

        // 1. Query cached incremental HybridIndex (BM25 + Dense Semantic + PageRank)
        let hybrid_index = HybridIndex::get_or_build_cached(workspace_root)
            .unwrap_or_else(|_| std::sync::Arc::new(HybridIndex::new()));
        let raw_hits: Vec<HybridHit> = hybrid_index.search(query_trimmed, limit, true);
        let total_candidates_evaluated = raw_hits.len();

        let primary_code_matches: Vec<FusedCodeHit> = raw_hits
            .into_iter()
            .map(|hit| FusedCodeHit {
                file_path: hit.file_path,
                start_line: hit.start_line,
                end_line: hit.end_line,
                snippet: hit.snippet,
                symbol_name: hit.symbol_name,
                symbol_kind: hit.symbol_kind,
                pagerank_score: hit.pagerank_score,
                fused_score: hit.combined_score,
                match_sources: hit.match_sources,
            })
            .collect();

        // 2. Query AST Call Graph Topology for top matching symbols
        let mut call_graph_context = Vec::new();
        if include_graph {
            if let Ok(graph) = CodeGraph::get_or_build_cached(workspace_root) {
                let mut inspected_symbols = HashSet::new();
                for code_hit in &primary_code_matches {
                    if let Some(ref sym) = code_hit.symbol_name {
                        if inspected_symbols.insert(sym.clone()) {
                            let (callers, callees) =
                                Self::extract_call_topology(&graph, sym, workspace_root);
                            if !callers.is_empty() || !callees.is_empty() {
                                call_graph_context.push(FusedCallGraphNode {
                                    symbol: sym.clone(),
                                    file_path: code_hit.file_path.clone(),
                                    incoming_callers: callers,
                                    outgoing_callees: callees,
                                });
                            }
                        }
                    }
                }
            }
        }

        // 3. Query Workspace Architectural Wiki Entries
        let mut wiki_insights = Vec::new();
        if include_wiki {
            wiki_insights = Self::retrieve_wiki_insights(workspace_root, query_trimmed, 3);
        }

        // 4. Query Persistent Episodic Memories
        let mut episodic_memories = Vec::new();
        if include_memory {
            if let Ok(mem) = EpisodicMemory::load(workspace_root) {
                let scored = mem.search(query_trimmed, 3);
                for sc in scored {
                    episodic_memories.push(FusedEpisodeHit {
                        id: sc.item.id,
                        title: sc.item.title,
                        summary: sc.item.summary,
                        relevance_score: sc.score,
                        code_references: sc.item.code_references,
                    });
                }
            }
        }

        // 5. Cross-Store Associative Relation Expansion (Personalized PageRank + Ebbinghaus Hotness)
        let mut ppr_seeds: Vec<(String, f64)> = primary_code_matches
            .iter()
            .take(5)
            .map(|hit| {
                (
                    format!(
                        "{}workspace/{}",
                        crate::context::unified::vfs::MC_SCHEME,
                        hit.file_path.trim_start_matches("./").replace('\\', "/")
                    ),
                    hit.fused_score.max(0.05),
                )
            })
            .collect();
        for w in wiki_insights.iter().take(2) {
            ppr_seeds.push((
                format!(
                    "{}wiki/{}",
                    crate::context::unified::vfs::MC_SCHEME,
                    w.topic
                ),
                (w.relevance_score as f64).max(0.05),
            ));
        }
        let associative_links =
            crate::context::unified::relations::RelationGraphStore::load(workspace_root)
                .expand_ppr(&ppr_seeds, 4, chrono::Utc::now().timestamp());

        let retrieval_duration_ms = start.elapsed().as_millis() as u64;

        Ok(FusedKnowledgeBundle {
            query: query_trimmed.to_string(),
            primary_code_matches,
            call_graph_context,
            wiki_insights,
            episodic_memories,
            associative_links,
            total_candidates_evaluated,
            retrieval_duration_ms,
        })
    }

    /// Extracts incoming callers and outgoing callees for a given symbol from the CodeGraph.
    fn extract_call_topology(
        graph: &CodeGraph,
        symbol_name: &str,
        _workspace_root: &Path,
    ) -> (Vec<String>, Vec<String>) {
        let mut callers = Vec::new();
        let mut callees = Vec::new();

        if let Some(nodes) = graph.name_to_nodes().get(symbol_name) {
            for &idx in nodes {
                // Incoming callers
                for neighbor in graph
                    .graph()
                    .neighbors_directed(idx, petgraph::Direction::Incoming)
                {
                    if let Some(node) = graph.graph().node_weight(neighbor) {
                        if !callers.contains(&node.name) && node.name != symbol_name {
                            callers.push(node.name.clone());
                        }
                    }
                }
                // Outgoing callees
                for neighbor in graph
                    .graph()
                    .neighbors_directed(idx, petgraph::Direction::Outgoing)
                {
                    if let Some(node) = graph.graph().node_weight(neighbor) {
                        if !callees.contains(&node.name) && node.name != symbol_name {
                            callees.push(node.name.clone());
                        }
                    }
                }
            }
        }

        (callers, callees)
    }

    /// Scans the workspace `.minicode/wiki` OKF bundle recursively for concepts matching the query,
    /// weighting results by OKF v0.2 `trust_tier` and freshness (`stale_after` / `status`).
    fn retrieve_wiki_insights(
        workspace_root: &Path,
        query: &str,
        max_results: usize,
    ) -> Vec<FusedWikiHit> {
        let wiki_dir = WikiManager::wiki_dir(workspace_root);
        let docs_dir = crate::tools::minikit::resolve_docs_dir(workspace_root);
        let mut bundle_roots = Vec::new();
        if wiki_dir.exists() {
            bundle_roots.push(wiki_dir);
        }
        if docs_dir.exists() {
            bundle_roots.push(docs_dir);
        }
        if bundle_roots.is_empty() {
            return Vec::new();
        }

        let query_vec = SemanticIndex::embed(query);
        let query_lut = QueryLut2Bit::from_f32_query(&query_vec);

        struct RawWikiCandidate {
            topic: String,
            base_title: String,
            display_title: String,
            body: String,
            snippet: String,
            sem_sim: f32,
            trust_prior: f32,
        }

        let mut candidates: Vec<RawWikiCandidate> = Vec::new();

        for dir in bundle_roots {
            let mut md_files = Vec::new();
            collect_wiki_md_files(&dir, &mut md_files);
            md_files.sort();

            for path in md_files {
                let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if fname == "index.md" || fname == "log.md" {
                    continue;
                }
                let topic = path
                    .strip_prefix(&dir)
                    .unwrap_or(&path)
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', "/");

                if let Ok(content) = fs::read_to_string(&path) {
                    let (fm_opt, body) = crate::context::okf::OkfDocument::parse(&content)
                        .unwrap_or((None, &content));

                    let base_title = fm_opt
                        .as_ref()
                        .and_then(|f| f.title.clone())
                        .or_else(|| {
                            body.lines()
                                .find(|l| l.starts_with("# "))
                                .map(|l| l.trim_start_matches("# ").trim().to_string())
                        })
                        .unwrap_or_else(|| topic.clone());

                    let (display_title, trust_prior) = if let Some(ref fm) = fm_opt {
                        let tier = crate::context::okf::trust_tier(fm);
                        let stale = crate::context::okf::is_stale(fm, None);
                        let deprecated = fm.status.as_deref() == Some("deprecated");
                        let base_prior = OKF_TRUST_PRIOR_TABLE
                            .iter()
                            .find_map(|&(k, mult)| (k == tier).then_some(mult))
                            .unwrap_or(1.0);
                        let freshness_decay = if stale || deprecated { 0.75 } else { 1.0 };
                        let stale_tag = if stale { ", STALE" } else { "" };
                        (
                            format!(
                                "{} [{} | {}{}]",
                                base_title, fm.concept_type, tier, stale_tag
                            ),
                            base_prior * freshness_decay,
                        )
                    } else {
                        (base_title.clone(), 1.0)
                    };

                    let doc_vec = SemanticIndex::embed(&content);
                    let sem_sim = PolarQuant2Fixed::from_f32_with_wht(&doc_vec)
                        .score_with_lut(&query_lut)
                        .max(0.0);

                    let snippet = body
                        .lines()
                        .filter(|l| {
                            !l.starts_with('#') && !l.starts_with("---") && !l.trim().is_empty()
                        })
                        .take(2)
                        .collect::<Vec<&str>>()
                        .join(" ");

                    candidates.push(RawWikiCandidate {
                        topic,
                        base_title,
                        display_title,
                        body: body.to_string(),
                        snippet,
                        sem_sim,
                        trust_prior,
                    });
                }
            }
        }

        if candidates.is_empty() {
            return Vec::new();
        }

        // Compute multi-field BM25F lexical scores across (title, topic, body)
        let field_triples: Vec<[(&str, f32); 3]> = candidates
            .iter()
            .map(|c| {
                [
                    (c.base_title.as_str(), 3.0),
                    (c.topic.as_str(), 2.0),
                    (c.body.as_str(), 1.0),
                ]
            })
            .collect();
        let bm25_docs: Vec<crate::context::search::lexical::Bm25FieldDoc<'_>> = field_triples
            .iter()
            .map(|fields| crate::context::search::lexical::Bm25FieldDoc { fields })
            .collect();
        let bm25_scores = crate::context::search::lexical::score_bm25f_batch(query, &bm25_docs);

        // Derive semantic and BM25 rank permutations for Reciprocal Rank Fusion (RRF)
        let n = candidates.len();
        let mut sem_order: Vec<usize> = (0..n).collect();
        sem_order.sort_by(|&a, &b| candidates[b].sem_sim.total_cmp(&candidates[a].sem_sim));
        let mut sem_ranks = vec![0usize; n];
        for (rank, &idx) in sem_order.iter().enumerate() {
            sem_ranks[idx] = rank;
        }

        let mut bm25_order: Vec<usize> = (0..n).collect();
        bm25_order.sort_by(|&a, &b| bm25_scores[b].total_cmp(&bm25_scores[a]));
        let mut bm25_ranks = vec![0usize; n];
        for (rank, &idx) in bm25_order.iter().enumerate() {
            bm25_ranks[idx] = rank;
        }

        let mut hits: Vec<FusedWikiHit> = candidates
            .into_iter()
            .enumerate()
            .filter_map(|(idx, cand)| {
                let bm25 = bm25_scores[idx];
                if cand.sem_sim <= 0.12 && bm25 <= 0.0 {
                    return None;
                }
                // RRF (scaled to ~1.0 at rank 0 via k=60 -> 30.5x) + calibrated BM25/semantic energy
                let rrf = crate::context::search::lexical::reciprocal_rank_fusion(
                    &[(sem_ranks[idx], 1.0), (bm25_ranks[idx], 1.0)],
                    60.0,
                ) * 15.25;
                let lexical_sat = bm25 / (bm25 + 2.0);
                let relevance_score =
                    (0.45 * rrf + 0.30 * cand.sem_sim + 0.25 * lexical_sat) * cand.trust_prior;
                Some(FusedWikiHit {
                    topic: cand.topic,
                    title: cand.display_title,
                    relevance_score,
                    snippet: cand.snippet,
                })
            })
            .collect();

        hits.sort_by(|a, b| {
            b.relevance_score
                .total_cmp(&a.relevance_score)
                .then_with(|| a.topic.cmp(&b.topic))
        });
        hits.truncate(max_results);
        hits
    }
}

fn collect_wiki_md_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.starts_with('.') && name != "raw" {
                collect_wiki_md_files(&p, out);
            }
        } else if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("md") {
            out.push(p);
        }
    }
}

/// Formats a `FusedKnowledgeBundle` into an LLM-ready markdown knowledge briefing.
pub fn format_fused_bundle(bundle: &FusedKnowledgeBundle) -> String {
    let mut out = format!(
        "### 🌐 Multi-Modal Knowledge Retrieval: \"{}\"\n\
         *[Duration: {}ms | Evaluated: {} candidates across CodeGraph, Semantic Vectors, Wiki, & Memory]*\n\n",
        bundle.query, bundle.retrieval_duration_ms, bundle.total_candidates_evaluated
    );

    // 1. Primary Code Matches
    out.push_str("#### 📌 Primary Code Declarations & Snippets\n");
    if bundle.primary_code_matches.is_empty() {
        out.push_str("*No direct code declarations matched query.*\n\n");
    } else {
        for (i, hit) in bundle.primary_code_matches.iter().enumerate() {
            let sym_info = match (&hit.symbol_name, &hit.symbol_kind) {
                (Some(name), Some(kind)) => format!(" (`{} {}`)", kind, name),
                (Some(name), None) => format!(" (`{}`)", name),
                _ => String::new(),
            };
            out.push_str(&format!(
                "{}. **{}:{}-{}**{} — *Score: {:.4} | Sources: {} | PageRank: {:.3}*\n",
                i + 1,
                hit.file_path,
                hit.start_line,
                hit.end_line,
                sym_info,
                hit.fused_score,
                hit.match_sources.join(", "),
                hit.pagerank_score
            ));
            if !hit.snippet.is_empty() {
                out.push_str("   ```\n");
                for line in hit.snippet.lines().take(4) {
                    out.push_str(&format!("   {}\n", line));
                }
                out.push_str("   ```\n");
            }
        }
        out.push('\n');
    }

    // 2. Call Graph Topology
    if !bundle.call_graph_context.is_empty() {
        out.push_str("#### 🕸️ Call Graph & Dependency Topology\n");
        for node in &bundle.call_graph_context {
            out.push_str(&format!("• **`{}`** (`{}`)\n", node.symbol, node.file_path));
            if !node.incoming_callers.is_empty() {
                out.push_str(&format!(
                    "  - *Callers ({}):* {}\n",
                    node.incoming_callers.len(),
                    node.incoming_callers.join(", ")
                ));
            }
            if !node.outgoing_callees.is_empty() {
                out.push_str(&format!(
                    "  - *Callees ({}):* {}\n",
                    node.outgoing_callees.len(),
                    node.outgoing_callees.join(", ")
                ));
            }
        }
        out.push('\n');
    }

    // 3. Architectural Wiki Insights
    if !bundle.wiki_insights.is_empty() {
        out.push_str("#### 📖 Architectural Wiki & Governance Invariants\n");
        for wiki in &bundle.wiki_insights {
            out.push_str(&format!(
                "• **{}** (Topic: `{}` | Relevance: {:.0}%)\n",
                wiki.title,
                wiki.topic,
                wiki.relevance_score * 100.0
            ));
            if !wiki.snippet.is_empty() {
                out.push_str(&format!("  > {}\n", wiki.snippet));
            }
        }
        out.push('\n');
    }

    // 4. Episodic Memories
    if !bundle.episodic_memories.is_empty() {
        out.push_str("#### 🧠 Cross-Session Episodic Memory & Prior Lessons\n");
        for ep in &bundle.episodic_memories {
            out.push_str(&format!(
                "• **{}** (`{}` | Relevance: {:.0}%)\n",
                ep.title,
                ep.id,
                ep.relevance_score * 100.0
            ));
            out.push_str(&format!("  {}\n", ep.summary));
            if !ep.code_references.is_empty() {
                out.push_str(&format!(
                    "  *Referenced files:* {}\n",
                    ep.code_references.join(", ")
                ));
            }
        }
        out.push('\n');
    }

    // 5. Cross-Store Associative PPR Links (ADRs, Cases, Global Context, Sessions)
    if !bundle.associative_links.is_empty() {
        out.push_str("#### 🔗 Associative Cross-Store Links (PPR + Ebbinghaus Hotness)\n");
        for link in &bundle.associative_links {
            out.push_str(&format!(
                "• `{}` (via `{}` ← `{}` | PPR: {:.3} | Hotness: {:.2})\n",
                link.uri,
                link.via_kind.as_str(),
                link.seed_uri,
                link.ppr_score,
                link.hotness
            ));
        }
        out.push('\n');
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fusion_bundle_format_empty() {
        let bundle = FusedKnowledgeBundle {
            query: "test query".to_string(),
            primary_code_matches: Vec::new(),
            call_graph_context: Vec::new(),
            wiki_insights: Vec::new(),
            episodic_memories: Vec::new(),
            associative_links: Vec::new(),
            total_candidates_evaluated: 0,
            retrieval_duration_ms: 12,
        };

        let formatted = format_fused_bundle(&bundle);
        assert!(formatted.contains("test query"));
        assert!(formatted.contains("Primary Code Declarations"));
    }

    #[test]
    fn test_fusion_bundle_format_rich() {
        let bundle = FusedKnowledgeBundle {
            query: "transaction rollback".to_string(),
            primary_code_matches: vec![FusedCodeHit {
                file_path: "src/session/transaction.rs".to_string(),
                start_line: 50,
                end_line: 75,
                snippet: "pub fn rollback(&mut self) -> Result<()>".to_string(),
                symbol_name: Some("rollback".to_string()),
                symbol_kind: Some("fn".to_string()),
                pagerank_score: 0.042,
                fused_score: 0.098,
                match_sources: vec!["bm25".to_string(), "vector".to_string()],
            }],
            call_graph_context: vec![FusedCallGraphNode {
                symbol: "rollback".to_string(),
                file_path: "src/session/transaction.rs".to_string(),
                incoming_callers: vec!["rollback_transaction".to_string()],
                outgoing_callees: vec!["restore_snapshot".to_string()],
            }],
            wiki_insights: vec![FusedWikiHit {
                topic: "transactions".to_string(),
                title: "Atomic Transactions".to_string(),
                relevance_score: 0.85,
                snippet: "All mutations are checkpointed in write-ahead log.".to_string(),
            }],
            episodic_memories: vec![FusedEpisodeHit {
                id: "ep-001".to_string(),
                title: "Fixed Rollback TOCTOU".to_string(),
                summary: "Ensured target dirs exist before atomic restore.".to_string(),
                relevance_score: 0.79,
                code_references: vec!["src/session/transaction.rs".to_string()],
            }],
            associative_links: Vec::new(),
            total_candidates_evaluated: 15,
            retrieval_duration_ms: 25,
        };

        let formatted = format_fused_bundle(&bundle);
        assert!(formatted.contains("transaction rollback"));
        assert!(formatted.contains("src/session/transaction.rs"));
        assert!(formatted.contains("Call Graph"));
        assert!(formatted.contains("Atomic Transactions"));
        assert!(formatted.contains("Fixed Rollback TOCTOU"));
    }
}
