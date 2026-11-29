//! Pure-Rust Graph Analytics Engine over `petgraph::DiGraph` (`CodeGraph`).
//!
//! Provides zero-LLM-token architectural intelligence inspired by `gortex`, `code-review-graph`,
//! `codebase-memory-mcp`, and `petgraph`:
//! - **Louvain Modularity Community Detection**: clusters workspace files into functional domains
//!   weighted by `EdgeConfidence`.
//! - **Auto-Traced Critical Execution Flows**: detects repository entrypoints and traces highest-value
//!   call chains ranked by PageRank + edge confidence + cross-community reach.
//! - **Shortest & Top-K Call Paths (`from -> to`)**: finds exact symbol-to-symbol or file-to-file
//!   call paths via BFS + `petgraph::algo::all_simple_paths`.
//! - **Dominator Chokepoints & Condensation DAG**: uses `petgraph::algo::dominators::simple_fast`
//!   and `petgraph::algo::condensation` to reveal single-point-of-failure gatekeepers and cyclic super-nodes.
//! - **Structured Symbol Filtering**: deterministic structural queries by kind, path, degree, and confidence.

use crate::context::graph::{CodeGraph, EdgeConfidence, EdgeKind, RouteDirection, SymbolKind};
use petgraph::algo::condensation;
use petgraph::algo::dominators::simple_fast;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;
use petgraph::Direction;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

/// A functional codebase community discovered by confidence-weighted Louvain modularity optimization.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CodeCommunity {
    pub id: usize,
    pub label: String,
    pub files: Vec<String>,
    pub top_symbols: Vec<String>,
    pub internal_edges: usize,
    pub external_edges: usize,
    pub cohesion: f64,
    pub total_pagerank: f64,
}

/// One step along an auto-traced execution flow or call path.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlowStep {
    pub symbol: String,
    pub qualified_name: String,
    pub file_path: String,
    pub line: usize,
    pub confidence: EdgeConfidence,
}

/// A critical execution flow traced from an auto-detected entrypoint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExecutionFlow {
    pub entrypoint: String,
    pub file_path: String,
    pub steps: Vec<FlowStep>,
    pub communities_crossed: Vec<String>,
    pub criticality_score: f64,
}

/// A directed call path connecting a source symbol/file to a target symbol/file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CallPathResult {
    pub hops: usize,
    pub avg_confidence: f64,
    pub steps: Vec<FlowStep>,
}

/// An architectural chokepoint identified via `petgraph::algo::dominators::simple_fast`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChokepointNode {
    pub symbol: String,
    pub qualified_name: String,
    pub file_path: String,
    pub line: usize,
    pub dominated_count: usize,
    pub in_degree: usize,
    pub out_degree: usize,
    pub pagerank: f64,
}

/// Condensed DAG super-node summary (`petgraph::algo::condensation`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CondensationSummary {
    pub total_file_nodes: usize,
    pub condensed_scc_count: usize,
    pub cyclic_clusters: Vec<Vec<String>>,
}

/// Declarative filter parameters for structural symbol queries over `CodeGraph`.
#[derive(Debug, Clone, Default)]
pub struct SymbolFilterQuery {
    pub kind: Option<String>,
    pub path_contains: Option<String>,
    pub min_in_degree: usize,
    pub min_out_degree: usize,
    pub min_confidence: Option<EdgeConfidence>,
    pub limit: usize,
}

/// One symbol hit from `filter_symbols`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SymbolFilterMatch {
    pub qualified_name: String,
    pub kind: String,
    pub file_path: String,
    pub line: usize,
    pub in_degree: usize,
    pub out_degree: usize,
    pub pagerank: f64,
}

/// Diff-level community and execution-flow context attached to `diff_impact`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DiffGraphSummary {
    pub impacted_communities: Vec<(String, usize, usize)>, // (label, touched_files, total_files)
    pub impacted_flows: Vec<String>,
}

/// One extracted HTTP route site (either a backend definition or a client call).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RouteEndpointRef {
    pub method: String,
    pub normalized_path: String,
    pub raw_path: String,
    pub file_path: String,
    pub line: usize,
    pub symbol: Option<String>,
}

/// A verified cross-language HTTP call -> backend handler link.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RouteLink {
    pub method: String,
    pub normalized_path: String,
    pub caller_file: String,
    pub caller_line: usize,
    pub caller_symbol: Option<String>,
    pub handler_file: String,
    pub handler_line: usize,
    pub handler_symbol: Option<String>,
    pub exact_method_match: bool,
}

/// Cross-language polyglot HTTP API route audit report (`graph_query(action="routes")`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RouteMapReport {
    pub linked_routes: Vec<RouteLink>,
    pub orphaned_handlers: Vec<RouteEndpointRef>,
    pub dangling_calls: Vec<RouteEndpointRef>,
}

pub struct GraphAnalytics;

impl GraphAnalytics {
    fn rel_path_str(path: &Path, workspace_root: &Path) -> String {
        path.strip_prefix(workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    /// Structural test-file check over normalized path components and file stem boundaries.
    fn is_test_path(rel: &str) -> bool {
        let mut components = rel.split('/');
        let file_name = components.next_back().unwrap_or("");
        if components.any(|dir| {
            let d = dir.to_ascii_lowercase();
            matches!(
                d.as_str(),
                "test" | "tests" | "__tests__" | "spec" | "specs"
            )
        }) {
            return true;
        }
        let stem = Path::new(file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        stem.starts_with("test_")
            || stem.ends_with("_test")
            || stem.ends_with("_spec")
            || stem.ends_with(".test")
            || stem.ends_with(".spec")
    }

    fn derive_community_label(files: &[String], top_symbols: &[String]) -> String {
        if files.is_empty() {
            return "misc".to_string();
        }
        let split_dirs: Vec<Vec<&str>> = files
            .iter()
            .map(|f| {
                let mut parts: Vec<&str> = f.split('/').collect();
                if parts.len() > 1 {
                    parts.pop();
                }
                parts
            })
            .collect();

        let mut common = Vec::new();
        if let Some(first) = split_dirs.first() {
            for (i, seg) in first.iter().enumerate() {
                if split_dirs.iter().all(|d| d.get(i) == Some(seg)) {
                    common.push(*seg);
                } else {
                    break;
                }
            }
        }

        let dir_label = if !common.is_empty() {
            common.join("/")
        } else {
            // Most frequent parent directory in this cluster
            let mut freq: BTreeMap<String, usize> = BTreeMap::new();
            for f in files {
                let parent = f
                    .rsplit_once('/')
                    .map(|(p, _)| p.to_string())
                    .unwrap_or_else(|| "root".to_string());
                *freq.entry(parent).or_default() += 1;
            }
            freq.into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map(|(k, _)| k)
                .unwrap_or_else(|| "root".to_string())
        };

        if let Some(lead_sym) = top_symbols.first() {
            format!("{} ({})", dir_label, lead_sym)
        } else {
            dir_label
        }
    }

    /// Detects functional file communities via confidence-weighted Louvain modularity optimization.
    #[must_use]
    pub fn detect_communities(graph: &CodeGraph, workspace_root: &Path) -> Vec<CodeCommunity> {
        let pg = graph.graph();
        let mut rel_files: Vec<String> = pg
            .node_indices()
            .filter_map(|idx| pg.node_weight(idx))
            .filter(|n| n.kind == SymbolKind::File)
            .map(|n| Self::rel_path_str(&n.file_path, workspace_root))
            .collect();
        rel_files.sort();
        rel_files.dedup();

        let n = rel_files.len();
        if n == 0 {
            return Vec::new();
        }
        let file_to_id: HashMap<String, usize> = rel_files
            .iter()
            .enumerate()
            .map(|(i, f)| (f.clone(), i))
            .collect();

        // Build undirected confidence-weighted file adjacency matrix from all cross-file edges
        let mut adj: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); n];
        let mut raw_edge_counts: Vec<BTreeMap<usize, usize>> = vec![BTreeMap::new(); n];
        for edge in pg.edge_references() {
            if *edge.weight() == EdgeKind::Contains {
                continue;
            }
            let (Some(src_w), Some(dst_w)) =
                (pg.node_weight(edge.source()), pg.node_weight(edge.target()))
            else {
                continue;
            };
            let src_rel = Self::rel_path_str(&src_w.file_path, workspace_root);
            let dst_rel = Self::rel_path_str(&dst_w.file_path, workspace_root);
            let (Some(&u), Some(&v)) = (file_to_id.get(&src_rel), file_to_id.get(&dst_rel)) else {
                continue;
            };
            if u == v {
                continue;
            }
            let w = graph.edge_confidence(edge.source(), edge.target()).weight();
            *adj[u].entry(v).or_default() += w;
            *adj[v].entry(u).or_default() += w;
            *raw_edge_counts[u].entry(v).or_default() += 1;
            *raw_edge_counts[v].entry(u).or_default() += 1;
        }

        let k: Vec<f64> = adj.iter().map(|nbrs| nbrs.values().sum::<f64>()).collect();
        let two_m: f64 = k.iter().sum();

        // Phase 1 Louvain greedy modularity optimization (deterministic node order)
        let mut comm: Vec<usize> = (0..n).collect();
        if two_m > 0.0 {
            let mut sigma_tot: Vec<f64> = k.clone();
            const MAX_PASSES: usize = 20;
            const EPSILON: f64 = 1e-5;

            for _ in 0..MAX_PASSES {
                let mut moved_any = false;
                for i in 0..n {
                    if k[i] <= 0.0 {
                        continue;
                    }
                    let cur_c = comm[i];
                    sigma_tot[cur_c] = (sigma_tot[cur_c] - k[i]).max(0.0);

                    let mut cand_weights: BTreeMap<usize, f64> = BTreeMap::new();
                    cand_weights.insert(cur_c, 0.0);
                    for (&nbr, &w) in &adj[i] {
                        *cand_weights.entry(comm[nbr]).or_default() += w;
                    }

                    let mut best_c = cur_c;
                    let mut best_gain = -1.0_f64;
                    for (c, k_i_in) in cand_weights {
                        let gain = (k_i_in / two_m) - (sigma_tot[c] * k[i]) / (two_m * two_m);
                        if gain > best_gain + EPSILON
                            || ((gain - best_gain).abs() <= EPSILON && c < best_c)
                        {
                            best_gain = gain;
                            best_c = c;
                        }
                    }

                    comm[i] = best_c;
                    sigma_tot[best_c] += k[i];
                    if best_c != cur_c {
                        moved_any = true;
                    }
                }
                if !moved_any {
                    break;
                }
            }
        }

        // Group isolated zero-degree files by parent directory so disconnected utility files
        // don't fragment into dozens of 1-file communities.
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for i in 0..n {
            if k[i] <= 0.0 {
                let dir = rel_files[i]
                    .rsplit_once('/')
                    .map(|(d, _)| d.to_string())
                    .unwrap_or_else(|| "root".to_string());
                groups.entry(format!("iso:{}", dir)).or_default().push(i);
            } else {
                groups.entry(format!("c:{}", comm[i])).or_default().push(i);
            }
        }

        let symbol_ranks = graph.compute_symbol_pagerank(&[]);
        let mut file_ranks: HashMap<String, f64> = HashMap::new();
        let mut file_top_syms: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        for (sym, score) in symbol_ranks {
            let rel = Self::rel_path_str(&sym.file_path, workspace_root);
            *file_ranks.entry(rel.clone()).or_default() += score;
            if sym.kind != SymbolKind::File {
                file_top_syms
                    .entry(rel)
                    .or_default()
                    .push((sym.name, score));
            }
        }

        let mut communities = Vec::with_capacity(groups.len());
        for (_, member_ids) in groups {
            let member_set: HashSet<usize> = member_ids.iter().copied().collect();
            let mut files: Vec<String> = member_ids
                .iter()
                .map(|&idx| rel_files[idx].clone())
                .collect();
            files.sort();

            let mut internal_double = 0usize;
            let mut external = 0usize;
            for &u in &member_ids {
                for (&v, &cnt) in &raw_edge_counts[u] {
                    if member_set.contains(&v) {
                        internal_double += cnt;
                    } else {
                        external += cnt;
                    }
                }
            }
            let internal = internal_double / 2;
            let denom = internal + external;
            let cohesion = if denom > 0 {
                internal as f64 / denom as f64
            } else {
                1.0
            };

            let mut total_pagerank = 0.0;
            let mut sym_pool: Vec<(String, f64)> = Vec::new();
            for f in &files {
                total_pagerank += file_ranks.get(f).copied().unwrap_or(0.0);
                if let Some(syms) = file_top_syms.get(f) {
                    sym_pool.extend(syms.iter().cloned());
                }
            }
            sym_pool.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let mut top_symbols = Vec::new();
            for (name, _) in sym_pool {
                if !top_symbols.contains(&name) {
                    top_symbols.push(name);
                    if top_symbols.len() >= 5 {
                        break;
                    }
                }
            }
            let label = Self::derive_community_label(&files, &top_symbols);

            communities.push(CodeCommunity {
                id: 0,
                label,
                files,
                top_symbols,
                internal_edges: internal,
                external_edges: external,
                cohesion,
                total_pagerank,
            });
        }

        communities.sort_by(|a, b| {
            b.total_pagerank
                .partial_cmp(&a.total_pagerank)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.files.len().cmp(&a.files.len()))
                .then_with(|| a.label.cmp(&b.label))
        });
        for (idx, c) in communities.iter_mut().enumerate() {
            c.id = idx + 1;
        }
        communities
    }

    /// Pure graph-theoretic entrypoint discovery (zero naming heuristics):
    /// 1. True DAG sources (`in_degree == 0 && out_degree > 0`).
    /// 2. Root SCCs of the symbol condensation DAG (`petgraph::algo::condensation` with 0 incoming
    ///    inter-SCC edges) — selects the highest-PageRank representative of cyclic entrypoints.
    /// 3. External network boundary handlers anchored to `RouteDirection::Defines` HTTP routes.
    /// 4. Language-spec binary entrypoint `main`.
    fn detect_structural_entrypoints(
        graph: &CodeGraph,
        workspace_root: &Path,
        pagerank_map: &HashMap<String, f64>,
    ) -> Vec<(NodeIndex, f64)> {
        let pg = graph.graph();

        // Collect symbols directly attached to backend HTTP route definitions (external entrypoints)
        let mut route_handler_nodes: HashSet<NodeIndex> = HashSet::new();
        for (file_path, shard) in graph.file_shards() {
            for ep in &shard.route_endpoints {
                if ep.direction != RouteDirection::Defines {
                    continue;
                }
                let mut best: Option<(NodeIndex, usize)> = None;
                for idx in pg.node_indices() {
                    let Some(w) = pg.node_weight(idx) else {
                        continue;
                    };
                    if w.kind == SymbolKind::File || &w.file_path != file_path {
                        continue;
                    }
                    if w.start_line <= ep.line && ep.line <= w.end_line {
                        let span = w.end_line.saturating_sub(w.start_line);
                        if best.is_none_or(|(_, b)| span < b) {
                            best = Some((idx, span));
                        }
                    } else if w.start_line > ep.line && w.start_line <= ep.line + 3 {
                        let dist = w.start_line - ep.line;
                        if best.is_none_or(|(_, b)| dist < b) {
                            best = Some((idx, dist));
                        }
                    }
                }
                if let Some((idx, _)) = best {
                    route_handler_nodes.insert(idx);
                }
            }
        }

        // Build non-test symbol call subgraph and condense via Tarjan SCCs
        let mut sym_graph: DiGraph<NodeIndex, ()> = DiGraph::new();
        let mut orig_to_sub: HashMap<NodeIndex, NodeIndex> = HashMap::new();
        for idx in pg.node_indices() {
            let Some(node) = pg.node_weight(idx) else {
                continue;
            };
            if node.kind == SymbolKind::File {
                continue;
            }
            let rel = Self::rel_path_str(&node.file_path, workspace_root);
            if Self::is_test_path(&rel) {
                continue;
            }
            let sub = sym_graph.add_node(idx);
            orig_to_sub.insert(idx, sub);
        }

        for edge in pg.edge_references() {
            if !matches!(
                edge.weight(),
                EdgeKind::Calls | EdgeKind::References | EdgeKind::Implements | EdgeKind::HttpRoute
            ) {
                continue;
            }
            if let (Some(&u), Some(&v)) = (
                orig_to_sub.get(&edge.source()),
                orig_to_sub.get(&edge.target()),
            ) {
                if u != v && !sym_graph.contains_edge(u, v) {
                    sym_graph.add_edge(u, v, ());
                }
            }
        }

        let dag = condensation(sym_graph.clone(), true);
        let mut root_candidates: HashSet<NodeIndex> = HashSet::new();

        // Root SCCs in condensation DAG (0 incoming inter-SCC edges)
        for scc_idx in dag.node_indices() {
            let scc_in = dag.neighbors_directed(scc_idx, Direction::Incoming).count();
            if scc_in > 0 {
                continue;
            }
            let Some(members) = dag.node_weight(scc_idx) else {
                continue;
            };
            if members.len() == 1 {
                let orig = members[0];
                let out_deg = orig_to_sub
                    .get(&orig)
                    .map(|&sub| {
                        sym_graph
                            .neighbors_directed(sub, Direction::Outgoing)
                            .count()
                    })
                    .unwrap_or(0);
                if out_deg > 0 {
                    root_candidates.insert(orig);
                }
            } else if members.len() > 1 {
                // Cyclic root SCC: pick `main` if present, else highest-PageRank member
                let lead = members.iter().copied().max_by(|&a, &b| {
                    let a_main = pg.node_weight(a).is_some_and(|n| n.name == "main");
                    let b_main = pg.node_weight(b).is_some_and(|n| n.name == "main");
                    let a_pr = pg
                        .node_weight(a)
                        .and_then(|n| pagerank_map.get(&n.qualified_name))
                        .copied()
                        .unwrap_or(0.0);
                    let b_pr = pg
                        .node_weight(b)
                        .and_then(|n| pagerank_map.get(&n.qualified_name))
                        .copied()
                        .unwrap_or(0.0);
                    a_main
                        .cmp(&b_main)
                        .then_with(|| a_pr.partial_cmp(&b_pr).unwrap_or(std::cmp::Ordering::Equal))
                });
                if let Some(orig) = lead {
                    root_candidates.insert(orig);
                }
            }
        }

        // Also include universal binary `main` and external HTTP route handlers with outgoing calls
        for (&orig, &sub) in &orig_to_sub {
            let out_deg = sym_graph
                .neighbors_directed(sub, Direction::Outgoing)
                .count();
            if out_deg == 0 {
                continue;
            }
            let is_main = pg.node_weight(orig).is_some_and(|n| n.name == "main");
            if is_main || route_handler_nodes.contains(&orig) {
                root_candidates.insert(orig);
            }
        }

        let mut scored: Vec<(NodeIndex, f64)> = root_candidates
            .into_iter()
            .filter_map(|orig| {
                let node = pg.node_weight(orig)?;
                let sub = *orig_to_sub.get(&orig)?;
                let out_deg = sym_graph
                    .neighbors_directed(sub, Direction::Outgoing)
                    .count();
                let pr = pagerank_map
                    .get(&node.qualified_name)
                    .copied()
                    .unwrap_or(0.0);
                let boundary_bonus = if node.name == "main" || route_handler_nodes.contains(&orig) {
                    2.0
                } else {
                    1.0
                };
                let score = boundary_bonus * ((out_deg as f64).ln_1p() + pr * 100.0);
                Some((orig, score))
            })
            .collect();

        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored
    }

    /// Auto-detects entrypoints via graph topology (DAG sources, root SCCs, HTTP handlers, `main`)
    /// and traces top critical execution flows across `CodeGraph`.
    #[must_use]
    pub fn trace_execution_flows(
        graph: &CodeGraph,
        workspace_root: &Path,
        target_filter: Option<&str>,
        max_flows: usize,
        max_depth: usize,
    ) -> Vec<ExecutionFlow> {
        let pg = graph.graph();
        let depth_cap = max_depth.clamp(2, 10);
        let flow_cap = max_flows.clamp(1, 25);

        let communities = Self::detect_communities(graph, workspace_root);
        let mut file_to_comm: HashMap<String, String> = HashMap::new();
        for c in &communities {
            for f in &c.files {
                file_to_comm.insert(f.clone(), c.label.clone());
            }
        }

        let pagerank_map: HashMap<String, f64> = graph
            .compute_symbol_pagerank(&[])
            .into_iter()
            .map(|(n, s)| (n.qualified_name, s))
            .collect();

        let candidates = Self::detect_structural_entrypoints(graph, workspace_root, &pagerank_map);

        let filter_lower = target_filter.map(|s| s.to_ascii_lowercase());
        let mut flows = Vec::new();

        for (entry_idx, entry_score) in candidates.into_iter().take(flow_cap * 3) {
            let Some(entry_node) = pg.node_weight(entry_idx) else {
                continue;
            };
            let mut visited = HashSet::new();
            visited.insert(entry_idx);

            let mut steps = vec![FlowStep {
                symbol: entry_node.name.clone(),
                qualified_name: entry_node.qualified_name.clone(),
                file_path: Self::rel_path_str(&entry_node.file_path, workspace_root),
                line: entry_node.start_line,
                confidence: EdgeConfidence::Structural,
            }];

            let mut curr = entry_idx;
            for _ in 1..depth_cap {
                let mut best_next: Option<(NodeIndex, EdgeConfidence, f64)> = None;
                for edge in pg.edges_directed(curr, Direction::Outgoing) {
                    if !matches!(
                        edge.weight(),
                        EdgeKind::Calls
                            | EdgeKind::References
                            | EdgeKind::Implements
                            | EdgeKind::HttpRoute
                    ) {
                        continue;
                    }
                    let tgt = edge.target();
                    if visited.contains(&tgt) {
                        continue;
                    }
                    let Some(t_node) = pg.node_weight(tgt) else {
                        continue;
                    };
                    if t_node.kind == SymbolKind::File {
                        continue;
                    }
                    let conf = graph.edge_confidence(curr, tgt);
                    let pr = pagerank_map
                        .get(&t_node.qualified_name)
                        .copied()
                        .unwrap_or(0.0);
                    let unvisited_out_fan = pg
                        .edges_directed(tgt, Direction::Outgoing)
                        .filter(|e| {
                            *e.weight() != EdgeKind::Contains
                                && !visited.contains(&e.target())
                                && pg
                                    .node_weight(e.target())
                                    .is_some_and(|w| w.kind != SymbolKind::File)
                        })
                        .count();
                    // Penalize dead-end back-edge traps (nodes whose only outgoing edges return to `visited`)
                    let back_edges_only = unvisited_out_fan == 0
                        && pg.edges_directed(tgt, Direction::Outgoing).any(|e| {
                            *e.weight() != EdgeKind::Contains && visited.contains(&e.target())
                        });
                    let progress_factor = if back_edges_only { 0.25 } else { 1.0 };
                    let step_score = conf.weight()
                        * progress_factor
                        * (1.0 + pr * 50.0 + (unvisited_out_fan as f64).ln_1p());
                    if best_next.is_none_or(|(_, _, bs)| step_score > bs) {
                        best_next = Some((tgt, conf, step_score));
                    }
                }
                let Some((next_idx, conf, _)) = best_next else {
                    break;
                };
                visited.insert(next_idx);
                if let Some(next_node) = pg.node_weight(next_idx) {
                    steps.push(FlowStep {
                        symbol: next_node.name.clone(),
                        qualified_name: next_node.qualified_name.clone(),
                        file_path: Self::rel_path_str(&next_node.file_path, workspace_root),
                        line: next_node.start_line,
                        confidence: conf,
                    });
                }
                curr = next_idx;
            }

            if steps.len() < 2 {
                continue;
            }
            if let Some(ref flt) = filter_lower {
                let matched = steps.iter().any(|st| {
                    st.symbol.to_ascii_lowercase().contains(flt)
                        || st.file_path.to_ascii_lowercase().contains(flt)
                        || st.qualified_name.to_ascii_lowercase().contains(flt)
                });
                if !matched {
                    continue;
                }
            }

            let mut communities_crossed = Vec::new();
            for st in &steps {
                if let Some(label) = file_to_comm.get(&st.file_path) {
                    if !communities_crossed.contains(label) {
                        communities_crossed.push(label.clone());
                    }
                }
            }

            let avg_conf = steps
                .iter()
                .skip(1)
                .map(|s| s.confidence.weight())
                .sum::<f64>()
                / (steps.len().saturating_sub(1).max(1) as f64);
            let criticality_score =
                entry_score * avg_conf * (1.0 + 0.25 * communities_crossed.len() as f64);

            flows.push(ExecutionFlow {
                entrypoint: entry_node.qualified_name.clone(),
                file_path: Self::rel_path_str(&entry_node.file_path, workspace_root),
                steps,
                communities_crossed,
                criticality_score,
            });
            if flows.len() >= flow_cap {
                break;
            }
        }

        flows.sort_by(|a, b| {
            b.criticality_score
                .partial_cmp(&a.criticality_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        flows
    }

    fn resolve_query_nodes(
        graph: &CodeGraph,
        query: &str,
        workspace_root: &Path,
    ) -> Vec<NodeIndex> {
        let pg = graph.graph();
        let q_trim = query.trim();
        let q_lower = q_trim.to_ascii_lowercase();

        // 1. Exact qualified_name match
        let exact_qual: Vec<NodeIndex> = pg
            .node_indices()
            .filter(|&idx| {
                pg.node_weight(idx)
                    .is_some_and(|n| n.qualified_name.eq_ignore_ascii_case(q_trim))
            })
            .collect();
        if !exact_qual.is_empty() {
            return exact_qual;
        }

        // 2. Exact non-file symbol name match
        let exact_sym: Vec<NodeIndex> = pg
            .node_indices()
            .filter(|&idx| {
                pg.node_weight(idx)
                    .is_some_and(|n| n.kind != SymbolKind::File && n.name == q_trim)
            })
            .collect();
        if !exact_sym.is_empty() {
            return exact_sym;
        }

        // 3. Relative file path suffix match -> File node
        let file_nodes: Vec<NodeIndex> = pg
            .node_indices()
            .filter(|&idx| {
                pg.node_weight(idx).is_some_and(|n| {
                    n.kind == SymbolKind::File
                        && Self::rel_path_str(&n.file_path, workspace_root)
                            .to_ascii_lowercase()
                            .ends_with(&q_lower)
                })
            })
            .collect();
        if !file_nodes.is_empty() {
            return file_nodes;
        }

        // 4. Case-insensitive symbol substring match (bounded)
        pg.node_indices()
            .filter(|&idx| {
                pg.node_weight(idx).is_some_and(|n| {
                    n.kind != SymbolKind::File && n.name.to_ascii_lowercase().contains(&q_lower)
                })
            })
            .take(8)
            .collect()
    }

    /// Finds shortest and top-K simple call paths between `from` and `to` (bounded BFS + path ranking).
    #[must_use]
    pub fn find_call_paths(
        graph: &CodeGraph,
        workspace_root: &Path,
        from: &str,
        to: &str,
        max_depth: usize,
        max_paths: usize,
    ) -> Vec<CallPathResult> {
        let pg = graph.graph();
        let depth_cap = max_depth.clamp(1, 8);
        let path_cap = max_paths.clamp(1, 10);

        let starts = Self::resolve_query_nodes(graph, from, workspace_root);
        let goals: HashSet<NodeIndex> = Self::resolve_query_nodes(graph, to, workspace_root)
            .into_iter()
            .collect();
        if starts.is_empty() || goals.is_empty() {
            return Vec::new();
        }

        let mut results: Vec<CallPathResult> = Vec::new();
        let mut seen_sigs: HashSet<Vec<NodeIndex>> = HashSet::new();

        // Bounded shortest-first BFS over simple paths
        let mut queue: VecDeque<Vec<NodeIndex>> = VecDeque::new();
        for s in starts {
            queue.push_back(vec![s]);
        }

        const MAX_EXPANSIONS: usize = 4_000;
        let mut expansions = 0usize;

        while let Some(path) = queue.pop_front() {
            if expansions >= MAX_EXPANSIONS || results.len() >= path_cap * 3 {
                break;
            }
            let curr = *path.last().unwrap_or(&NodeIndex::new(0));
            if path.len() > 1 && goals.contains(&curr) {
                if seen_sigs.insert(path.clone()) {
                    let mut steps = Vec::with_capacity(path.len());
                    let mut conf_sum = 0.0;
                    for (i, &idx) in path.iter().enumerate() {
                        if let Some(node) = pg.node_weight(idx) {
                            let conf = if i == 0 {
                                EdgeConfidence::Structural
                            } else {
                                let c = graph.edge_confidence(path[i - 1], idx);
                                conf_sum += c.weight();
                                c
                            };
                            steps.push(FlowStep {
                                symbol: node.name.clone(),
                                qualified_name: node.qualified_name.clone(),
                                file_path: Self::rel_path_str(&node.file_path, workspace_root),
                                line: node.start_line,
                                confidence: conf,
                            });
                        }
                    }
                    let hops = path.len().saturating_sub(1);
                    results.push(CallPathResult {
                        hops,
                        avg_confidence: conf_sum / (hops.max(1) as f64),
                        steps,
                    });
                }
                continue;
            }
            if path.len() > depth_cap {
                continue;
            }
            expansions += 1;

            let mut neighbors: Vec<(NodeIndex, EdgeConfidence)> = pg
                .edges_directed(curr, Direction::Outgoing)
                .filter(|e| *e.weight() != EdgeKind::Contains && !path.contains(&e.target()))
                .map(|e| (e.target(), graph.edge_confidence(curr, e.target())))
                .collect();
            // Explore highest-confidence edges first
            neighbors.sort_by(|a, b| b.1.cmp(&a.1));

            for (next_idx, _) in neighbors {
                let mut next_path = path.clone();
                next_path.push(next_idx);
                queue.push_back(next_path);
            }
        }

        results.sort_by(|a, b| {
            a.hops.cmp(&b.hops).then_with(|| {
                b.avg_confidence
                    .partial_cmp(&a.avg_confidence)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        results.truncate(path_cap);
        results
    }

    /// Computes architectural chokepoints using `petgraph::algo::dominators::simple_fast` over
    /// the symbol call graph rooted at detected entrypoints (or a caller-specified `entrypoint`).
    #[must_use]
    pub fn find_chokepoints(
        graph: &CodeGraph,
        workspace_root: &Path,
        entrypoint: Option<&str>,
        limit: usize,
    ) -> Vec<ChokepointNode> {
        let pg = graph.graph();
        let max_items = limit.clamp(1, 30);

        let mut sym_graph: DiGraph<Option<NodeIndex>, ()> = DiGraph::new();
        let vroot = sym_graph.add_node(None);
        let mut orig_to_sub: HashMap<NodeIndex, NodeIndex> = HashMap::new();

        for idx in pg.node_indices() {
            if let Some(w) = pg.node_weight(idx) {
                if w.kind != SymbolKind::File {
                    let sub_idx = sym_graph.add_node(Some(idx));
                    orig_to_sub.insert(idx, sub_idx);
                }
            }
        }
        for edge in pg.edge_references() {
            if *edge.weight() == EdgeKind::Contains {
                continue;
            }
            if let (Some(&u), Some(&v)) = (
                orig_to_sub.get(&edge.source()),
                orig_to_sub.get(&edge.target()),
            ) {
                if u != v {
                    sym_graph.add_edge(u, v, ());
                }
            }
        }

        let pr_map: HashMap<String, f64> = graph
            .compute_symbol_pagerank(&[])
            .into_iter()
            .map(|(n, s)| (n.qualified_name, s))
            .collect();

        // Attach virtual root to explicit entrypoint or structural graph entrypoints (sources + root SCCs)
        let roots: Vec<NodeIndex> = if let Some(ep) = entrypoint {
            Self::resolve_query_nodes(graph, ep, workspace_root)
                .into_iter()
                .filter_map(|orig| orig_to_sub.get(&orig).copied())
                .collect()
        } else {
            Self::detect_structural_entrypoints(graph, workspace_root, &pr_map)
                .into_iter()
                .filter_map(|(orig, _)| orig_to_sub.get(&orig).copied())
                .collect()
        };

        if roots.is_empty() {
            return Vec::new();
        }
        for r in roots {
            sym_graph.add_edge(vroot, r, ());
        }

        let doms = simple_fast(&sym_graph, vroot);
        let mut dominated_counts: HashMap<NodeIndex, usize> = HashMap::new();
        for sub_idx in sym_graph.node_indices() {
            if sub_idx == vroot {
                continue;
            }
            if let Some(strict_doms) = doms.strict_dominators(sub_idx) {
                for d in strict_doms {
                    if d != vroot {
                        *dominated_counts.entry(d).or_default() += 1;
                    }
                }
            }
        }

        let mut chokepoints: Vec<ChokepointNode> = dominated_counts
            .into_iter()
            .filter_map(|(sub_idx, dom_count)| {
                let orig = (*sym_graph.node_weight(sub_idx)?)?;
                let node = pg.node_weight(orig)?;
                let in_deg = pg
                    .edges_directed(orig, Direction::Incoming)
                    .filter(|e| *e.weight() != EdgeKind::Contains)
                    .count();
                let out_deg = pg
                    .edges_directed(orig, Direction::Outgoing)
                    .filter(|e| *e.weight() != EdgeKind::Contains)
                    .count();
                Some(ChokepointNode {
                    symbol: node.name.clone(),
                    qualified_name: node.qualified_name.clone(),
                    file_path: Self::rel_path_str(&node.file_path, workspace_root),
                    line: node.start_line,
                    dominated_count: dom_count,
                    in_degree: in_deg,
                    out_degree: out_deg,
                    pagerank: pr_map.get(&node.qualified_name).copied().unwrap_or(0.0),
                })
            })
            .collect();

        chokepoints.sort_by(|a, b| {
            b.dominated_count
                .cmp(&a.dominated_count)
                .then_with(|| {
                    b.pagerank
                        .partial_cmp(&a.pagerank)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.qualified_name.cmp(&b.qualified_name))
        });
        chokepoints.truncate(max_items);
        chokepoints
    }

    /// Condenses the file dependency graph into an acyclic SCC super-node DAG via `petgraph::algo::condensation`.
    #[must_use]
    pub fn module_condensation_dag(
        graph: &CodeGraph,
        workspace_root: &Path,
    ) -> CondensationSummary {
        let pg = graph.graph();
        let mut file_graph: DiGraph<String, ()> = DiGraph::new();
        let mut orig_to_f: HashMap<NodeIndex, NodeIndex> = HashMap::new();
        for idx in pg.node_indices() {
            if let Some(w) = pg.node_weight(idx) {
                if w.kind == SymbolKind::File {
                    let rel = Self::rel_path_str(&w.file_path, workspace_root);
                    let fidx = file_graph.add_node(rel);
                    orig_to_f.insert(idx, fidx);
                }
            }
        }
        for edge in pg.edge_references() {
            if let (Some(&u), Some(&v)) =
                (orig_to_f.get(&edge.source()), orig_to_f.get(&edge.target()))
            {
                if u != v && !file_graph.contains_edge(u, v) {
                    file_graph.add_edge(u, v, ());
                }
            }
        }

        let total_file_nodes = file_graph.node_count();
        let dag = condensation(file_graph, true);
        let condensed_scc_count = dag.node_count();
        let mut cyclic_clusters = Vec::new();
        for idx in dag.node_indices() {
            if let Some(members) = dag.node_weight(idx) {
                if members.len() > 1 {
                    let mut sorted = members.clone();
                    sorted.sort();
                    cyclic_clusters.push(sorted);
                }
            }
        }
        cyclic_clusters.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));

        CondensationSummary {
            total_file_nodes,
            condensed_scc_count,
            cyclic_clusters,
        }
    }

    /// Executes a deterministic structural symbol query over `CodeGraph`.
    #[must_use]
    pub fn filter_symbols(
        graph: &CodeGraph,
        workspace_root: &Path,
        query: &SymbolFilterQuery,
    ) -> Vec<SymbolFilterMatch> {
        let pg = graph.graph();
        let limit = if query.limit == 0 {
            25
        } else {
            query.limit.clamp(1, 100)
        };
        let kind_filter = query.kind.as_deref().map(|k| k.to_ascii_lowercase());
        let path_filter = query
            .path_contains
            .as_deref()
            .map(|p| p.to_ascii_lowercase());

        let pr_map: HashMap<String, f64> = graph
            .compute_symbol_pagerank(&[])
            .into_iter()
            .map(|(n, s)| (n.qualified_name, s))
            .collect();

        let mut matches = Vec::new();
        for idx in pg.node_indices() {
            let Some(node) = pg.node_weight(idx) else {
                continue;
            };
            if node.kind == SymbolKind::File {
                continue;
            }
            if let Some(ref kf) = kind_filter {
                if node.kind.as_str() != kf.as_str() {
                    continue;
                }
            }
            let rel = Self::rel_path_str(&node.file_path, workspace_root);
            if let Some(ref pf) = path_filter {
                if !rel.to_ascii_lowercase().contains(pf) {
                    continue;
                }
            }
            let in_degree = pg
                .edges_directed(idx, Direction::Incoming)
                .filter(|e| {
                    *e.weight() != EdgeKind::Contains
                        && query
                            .min_confidence
                            .is_none_or(|min_c| graph.edge_confidence(e.source(), idx) >= min_c)
                })
                .count();
            let out_degree = pg
                .edges_directed(idx, Direction::Outgoing)
                .filter(|e| {
                    *e.weight() != EdgeKind::Contains
                        && query
                            .min_confidence
                            .is_none_or(|min_c| graph.edge_confidence(idx, e.target()) >= min_c)
                })
                .count();
            if in_degree < query.min_in_degree || out_degree < query.min_out_degree {
                continue;
            }
            matches.push(SymbolFilterMatch {
                qualified_name: node.qualified_name.clone(),
                kind: node.kind.as_str().to_string(),
                file_path: rel,
                line: node.start_line,
                in_degree,
                out_degree,
                pagerank: pr_map.get(&node.qualified_name).copied().unwrap_or(0.0),
            });
        }

        matches.sort_by(|a, b| {
            b.pagerank
                .partial_cmp(&a.pagerank)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.in_degree.cmp(&a.in_degree))
                .then_with(|| a.qualified_name.cmp(&b.qualified_name))
        });
        matches.truncate(limit);
        matches
    }

    /// Summarizes which Louvain communities and critical execution flows are touched by `modified_files`.
    #[must_use]
    pub fn summarize_diff_communities_and_flows(
        graph: &CodeGraph,
        workspace_root: &Path,
        modified_files: &[String],
    ) -> DiffGraphSummary {
        let norm_set: HashSet<String> = modified_files
            .iter()
            .map(|f| f.trim_start_matches("./").replace('\\', "/"))
            .collect();
        if norm_set.is_empty() {
            return DiffGraphSummary::default();
        }

        let communities = Self::detect_communities(graph, workspace_root);
        let mut impacted_communities = Vec::new();
        for c in &communities {
            let touched = c.files.iter().filter(|f| norm_set.contains(*f)).count();
            if touched > 0 {
                impacted_communities.push((c.label.clone(), touched, c.files.len()));
            }
        }

        let flows = Self::trace_execution_flows(graph, workspace_root, None, 12, 6);
        let mut impacted_flows = Vec::new();
        for flow in flows {
            if flow.steps.iter().any(|s| norm_set.contains(&s.file_path)) {
                let chain: Vec<&str> = flow.steps.iter().map(|s| s.symbol.as_str()).collect();
                impacted_flows.push(format!("`{}` (`{}`)", chain.join(" -> "), flow.file_path));
                if impacted_flows.len() >= 5 {
                    break;
                }
            }
        }

        DiffGraphSummary {
            impacted_communities,
            impacted_flows,
        }
    }

    /// Formats Louvain communities + condensation cycle summary into concise Markdown.
    #[must_use]
    pub fn format_communities_markdown(
        communities: &[CodeCommunity],
        condensation: &CondensationSummary,
        limit: usize,
    ) -> String {
        if communities.is_empty() {
            return "### 🧩 Architectural Communities\n\nNo indexed source files found in CodeGraph.".to_string();
        }
        let cap = limit.clamp(1, 30);
        let mut out = format!(
            "### 🧩 CodeGraph Architectural Communities ({} detected via Louvain modularity)\n\n",
            communities.len()
        );
        out.push_str("| # | Community | Files | Cohesion | Top Symbols |\n");
        out.push_str("| :---: | :--- | :---: | :---: | :--- |\n");
        for c in communities.iter().take(cap) {
            out.push_str(&format!(
                "| {} | `{}` | {} | {:.0}% ({} in / {} out) | `{}` |\n",
                c.id,
                c.label,
                c.files.len(),
                c.cohesion * 100.0,
                c.internal_edges,
                c.external_edges,
                if c.top_symbols.is_empty() {
                    "—".to_string()
                } else {
                    c.top_symbols.join("`, `")
                }
            ));
        }
        out.push_str(&format!(
            "\n- **Condensation DAG**: {} files collapsed into {} acyclic SCC super-nodes ({} circular cluster(s)).\n",
            condensation.total_file_nodes,
            condensation.condensed_scc_count,
            condensation.cyclic_clusters.len()
        ));
        for cluster in condensation.cyclic_clusters.iter().take(4) {
            out.push_str(&format!("  - 🔄 Cycle: `{}`\n", cluster.join(" <-> ")));
        }
        out
    }

    /// Formats auto-traced execution flows into concise Markdown.
    #[must_use]
    pub fn format_flows_markdown(flows: &[ExecutionFlow]) -> String {
        if flows.is_empty() {
            return "### ⚡ Critical Execution Flows\n\nNo multi-hop execution flows detected from workspace entrypoints.".to_string();
        }
        let mut out = format!(
            "### ⚡ Auto-Traced Critical Execution Flows ({} flows)\n\n",
            flows.len()
        );
        for (i, flow) in flows.iter().enumerate() {
            let chain: Vec<String> = flow
                .steps
                .iter()
                .enumerate()
                .map(|(s_idx, st)| {
                    if s_idx == 0 {
                        format!("`{}` ({}:{})", st.symbol, st.file_path, st.line)
                    } else {
                        format!(
                            "-[{}]-> `{}` ({}:{})",
                            st.confidence.as_str(),
                            st.symbol,
                            st.file_path,
                            st.line
                        )
                    }
                })
                .collect();
            out.push_str(&format!(
                "{}. **Score {:.2}** | Communities: `{}`\n   {}\n",
                i + 1,
                flow.criticality_score,
                if flow.communities_crossed.is_empty() {
                    "—".to_string()
                } else {
                    flow.communities_crossed.join("`, `")
                },
                chain.join(" ")
            ));
        }
        out
    }

    /// Formats shortest/top-K call paths into concise Markdown.
    #[must_use]
    pub fn format_paths_markdown(from: &str, to: &str, paths: &[CallPathResult]) -> String {
        if paths.is_empty() {
            return format!(
                "### 🛣️ Call Paths: `{}` -> `{}`\n\nNo directed call/dependency path found within max depth.",
                from, to
            );
        }
        let mut out = format!(
            "### 🛣️ Call Paths: `{}` -> `{}` ({} path(s))\n\n",
            from,
            to,
            paths.len()
        );
        for (i, p) in paths.iter().enumerate() {
            let chain: Vec<String> = p
                .steps
                .iter()
                .enumerate()
                .map(|(s_idx, st)| {
                    if s_idx == 0 {
                        format!("`{}` (`{}:{}`)", st.symbol, st.file_path, st.line)
                    } else {
                        format!(
                            "-[{}]-> `{}` (`{}:{}`)",
                            st.confidence.as_str(),
                            st.symbol,
                            st.file_path,
                            st.line
                        )
                    }
                })
                .collect();
            out.push_str(&format!(
                "{}. **{} hop(s)** (avg confidence `{:.2}`): {}\n",
                i + 1,
                p.hops,
                p.avg_confidence,
                chain.join(" ")
            ));
        }
        out
    }

    /// Formats dominator chokepoints into concise Markdown.
    #[must_use]
    pub fn format_chokepoints_markdown(chokepoints: &[ChokepointNode]) -> String {
        if chokepoints.is_empty() {
            return "### 🎯 Architectural Chokepoints (Dominator Tree)\n\nNo multi-hop dominator chokepoints detected from workspace entrypoints.".to_string();
        }
        let mut out = format!(
            "### 🎯 Architectural Chokepoints ({} dominators via Lengauer-Tarjan `simple_fast`)\n\n",
            chokepoints.len()
        );
        out.push_str("| Symbol | Location | Strictly Dominates | In / Out | PageRank |\n");
        out.push_str("| :--- | :--- | :---: | :---: | :---: |\n");
        for cp in chokepoints {
            out.push_str(&format!(
                "| `{}` | `{}:{}` | **{}** nodes | {} / {} | {:.4} |\n",
                cp.symbol,
                cp.file_path,
                cp.line,
                cp.dominated_count,
                cp.in_degree,
                cp.out_degree,
                cp.pagerank
            ));
        }
        out
    }

    /// Formats filtered structural symbols into concise Markdown.
    #[must_use]
    pub fn format_filter_markdown(matches: &[SymbolFilterMatch]) -> String {
        if matches.is_empty() {
            return "### 🔎 Filtered CodeGraph Symbols\n\nNo symbols matched the requested structural filters.".to_string();
        }
        let mut out = format!(
            "### 🔎 Filtered CodeGraph Symbols ({} match(es))\n\n",
            matches.len()
        );
        out.push_str("| Symbol | Kind | Location | In / Out | PageRank |\n");
        out.push_str("| :--- | :---: | :--- | :---: | :---: |\n");
        for m in matches {
            out.push_str(&format!(
                "| `{}` | `{}` | `{}:{}` | {} / {} | {:.4} |\n",
                m.qualified_name,
                m.kind,
                m.file_path,
                m.line,
                m.in_degree,
                m.out_degree,
                m.pagerank
            ));
        }
        out
    }

    /// Cross-joins CodeGraph structure, bi-temporal architectural facts, decision provenance
    /// records, progressive memory evolution, and episodic learnings for a file, symbol, or topic.
    #[must_use]
    pub fn format_provenance_markdown(
        graph: &CodeGraph,
        workspace_root: &Path,
        target: &str,
        limit: usize,
    ) -> String {
        let cap = limit.clamp(1, 20);
        let target_trimmed = target.trim();
        let heading_label = if target_trimmed.is_empty() {
            "Workspace Overview"
        } else {
            target_trimmed
        };
        let mut out = format!(
            "### 🧬 Unified Knowledge Provenance: `{}`\n\n",
            heading_label
        );

        // 1. CodeGraph structural anchor (symbols, communities, high-confidence edges)
        if !target_trimmed.is_empty() {
            let pg = graph.graph();
            let resolved = Self::resolve_query_nodes(graph, target_trimmed, workspace_root);
            if !resolved.is_empty() {
                let communities = Self::detect_communities(graph, workspace_root);
                let mut file_to_comm: HashMap<String, String> = HashMap::new();
                for c in &communities {
                    for f in &c.files {
                        file_to_comm.insert(f.clone(), c.label.clone());
                    }
                }
                out.push_str("#### 1. Structural Graph Anchor\n");
                for &idx in resolved.iter().take(cap.min(5)) {
                    if let Some(node) = pg.node_weight(idx) {
                        let rel = Self::rel_path_str(&node.file_path, workspace_root);
                        let comm = file_to_comm
                            .get(&rel)
                            .map(String::as_str)
                            .unwrap_or("unclustered");
                        let callers: Vec<String> = pg
                            .edges_directed(idx, Direction::Incoming)
                            .filter(|e| *e.weight() != EdgeKind::Contains)
                            .filter_map(|e| {
                                let w = pg.node_weight(e.source())?;
                                let conf = graph.edge_confidence(e.source(), idx);
                                Some(format!("`{}` [{}]", w.name, conf.as_str()))
                            })
                            .take(5)
                            .collect();
                        let callees: Vec<String> = pg
                            .edges_directed(idx, Direction::Outgoing)
                            .filter(|e| *e.weight() != EdgeKind::Contains)
                            .filter_map(|e| {
                                let w = pg.node_weight(e.target())?;
                                let conf = graph.edge_confidence(idx, e.target());
                                Some(format!("`{}` [{}]", w.name, conf.as_str()))
                            })
                            .take(5)
                            .collect();
                        out.push_str(&format!(
                            "- **`{}`** (`{}` at `{}:{}`) | Community: `{}`\n  - Callers: {} | Callees: {}\n",
                            node.qualified_name,
                            node.kind.as_str(),
                            rel,
                            node.start_line,
                            comm,
                            if callers.is_empty() {
                                "none".to_string()
                            } else {
                                callers.join(", ")
                            },
                            if callees.is_empty() {
                                "none".to_string()
                            } else {
                                callees.join(", ")
                            }
                        ));
                    }
                }
                out.push('\n');
            }
        }

        // 2. Bi-Temporal Architectural Facts (active + superseded)
        let mut temp_store =
            crate::context::temporal_memory::TemporalMemoryStore::load_or_default(workspace_root);
        if temp_store.facts.is_empty() && graph.graph().node_count() > 0 {
            let _ = temp_store.reconcile_ast_facts(graph, workspace_root, None);
        }
        let target_opt = (!target_trimmed.is_empty()).then_some(target_trimmed);
        let temp_facts = temp_store.query_matching(target_opt, true, cap);
        out.push_str(&format!(
            "#### 2. Bi-Temporal Facts ({} match(es))\n",
            temp_facts.len()
        ));
        if temp_facts.is_empty() {
            out.push_str("- *No bi-temporal architectural facts linked to this target.*\n\n");
        } else {
            for f in temp_facts {
                let badge = if f.is_valid() { "ACTIVE" } else { "SUPERSEDED" };
                let valid_short = f.valid_at.get(..19).unwrap_or(&f.valid_at);
                let prov = match f.provenance_ref.as_deref() {
                    Some(r) if !r.is_empty() => format!("{}:{}", f.provenance.as_str(), r),
                    _ => f.provenance.as_str().to_string(),
                };
                out.push_str(&format!(
                    "- [{} | `{}` | `{}`] `{}` **{}** `{}` (source: `{}`)\n",
                    badge, prov, valid_short, f.subject, f.predicate, f.object, f.source_file
                ));
            }
            out.push('\n');
        }

        // 3. Decision Provenance Ledger (`.minicode/decisions.jsonl`)
        let decisions = crate::context::decision_record::DecisionLogger::query_by_target(
            workspace_root,
            target_trimmed,
            cap,
        );
        out.push_str(&format!(
            "#### 3. Decision Ledger Provenance ({} record(s))\n",
            decisions.len()
        ));
        if decisions.is_empty() {
            out.push_str(
                "- *No structured architectural decision records linked to this target.*\n\n",
            );
        } else {
            for dec in decisions {
                let alts = if dec.alternatives_considered.is_empty() {
                    String::new()
                } else {
                    format!(
                        " | Rejected: `{}`",
                        dec.alternatives_considered.join("`, `")
                    )
                };
                out.push_str(&format!(
                    "- **[{}]** `{}` -> {} *(Rationale: {}){}\n",
                    dec.id, dec.intent, dec.decision, dec.rationale, alts
                ));
            }
            out.push('\n');
        }

        // 4. Progressive Memory & Superseded History
        let prog_mem =
            crate::context::memory::progressive_memory::ProgressiveMemory::load(workspace_root);
        let (active_mem, superseded_mem) = prog_mem.query_with_history(target_trimmed, cap);
        out.push_str(&format!(
            "#### 4. Progressive Memory Evolution ({} active, {} superseded)\n",
            active_mem.len(),
            superseded_mem.len()
        ));
        if active_mem.is_empty() && superseded_mem.is_empty() {
            out.push_str("- *No progressive memory facts linked to this target.*\n\n");
        } else {
            for m in active_mem {
                out.push_str(&format!(
                    "- [ACTIVE {}] `{}`: {}\n",
                    m.tier.badge(),
                    m.key,
                    m.value
                ));
            }
            for s in superseded_mem {
                let inv = s
                    .invalid_at
                    .as_deref()
                    .and_then(|t| t.get(..19))
                    .unwrap_or("superseded");
                out.push_str(&format!(
                    "- [SUPERSEDED @ `{}`] `{}`: {}\n",
                    inv, s.key, s.value
                ));
            }
            out.push('\n');
        }

        // 5. Episodic Learnings (`.minicode/episodic_memory.json`)
        let episodes_mem = crate::context::memory::episodic::EpisodicMemory::load(workspace_root)
            .unwrap_or_default();
        let ep_hits = episodes_mem.find_by_reference(target_trimmed, cap.min(5));
        out.push_str(&format!(
            "#### 5. Historical Episodic Learnings ({} match(es))\n",
            ep_hits.len()
        ));
        if ep_hits.is_empty() {
            out.push_str("- *No episodic memories linked to this target.*\n");
        } else {
            for ep in ep_hits {
                out.push_str(&format!(
                    "- **{}** (`{}`): {} *(Refs: {})*\n",
                    ep.title,
                    ep.id,
                    ep.summary,
                    if ep.code_references.is_empty() {
                        "none".to_string()
                    } else {
                        ep.code_references.join(", ")
                    }
                ));
            }
        }

        out
    }

    /// Analyzes cross-language HTTP API routes across all indexed shards, identifying
    /// verified Frontend -> Backend links, orphaned backend handlers, and dangling client calls.
    #[must_use]
    pub fn analyze_routes(
        graph: &CodeGraph,
        workspace_root: &Path,
        target_filter: Option<&str>,
    ) -> RouteMapReport {
        let filter_lower = target_filter.map(|t| t.trim().to_ascii_lowercase());
        let mut defs: Vec<RouteEndpointRef> = Vec::new();
        let mut calls: Vec<RouteEndpointRef> = Vec::new();

        let mut sorted_shards: Vec<(&std::path::PathBuf, &crate::context::graph::FileAstShard)> =
            graph.file_shards().iter().collect();
        sorted_shards.sort_by(|a, b| a.0.cmp(b.0));

        let find_sym = |file: &Path, line: usize| -> Option<String> {
            let pg = graph.graph();
            let mut enclosing: Option<(String, usize)> = None;
            let mut next_after: Option<(String, usize)> = None;
            for idx in pg.node_indices() {
                let Some(w) = pg.node_weight(idx) else {
                    continue;
                };
                if w.kind == SymbolKind::File || w.file_path != file {
                    continue;
                }
                if w.start_line <= line && line <= w.end_line {
                    let span = w.end_line.saturating_sub(w.start_line);
                    if enclosing.as_ref().is_none_or(|(_, b)| span < *b) {
                        enclosing = Some((w.name.clone(), span));
                    }
                } else if w.start_line > line && w.start_line <= line + 3 {
                    let dist = w.start_line - line;
                    if next_after.as_ref().is_none_or(|(_, b)| dist < *b) {
                        next_after = Some((w.name.clone(), dist));
                    }
                }
            }
            enclosing.or(next_after).map(|(n, _)| n)
        };

        for (file_path, shard) in sorted_shards {
            let rel = Self::rel_path_str(file_path, workspace_root);
            for ep in &shard.route_endpoints {
                let sym = find_sym(file_path, ep.line);
                let ep_ref = RouteEndpointRef {
                    method: ep.method.clone(),
                    normalized_path: ep.normalized_path.clone(),
                    raw_path: ep.raw_path.clone(),
                    file_path: rel.clone(),
                    line: ep.line,
                    symbol: sym,
                };
                match ep.direction {
                    RouteDirection::Defines => defs.push(ep_ref),
                    RouteDirection::Calls => calls.push(ep_ref),
                }
            }
        }

        let mut matched_def_indices: HashSet<usize> = HashSet::new();
        let mut linked_routes = Vec::new();
        let mut dangling_calls = Vec::new();

        for call in &calls {
            let mut matched_any = false;
            for (d_idx, def) in defs.iter().enumerate() {
                if def.normalized_path != call.normalized_path {
                    continue;
                }
                let exact_method = call.method == def.method;
                let compat = exact_method || call.method == "ANY" || def.method == "ANY";
                if !compat {
                    continue;
                }
                matched_any = true;
                matched_def_indices.insert(d_idx);
                let display_method = if call.method != "ANY" {
                    call.method.clone()
                } else {
                    def.method.clone()
                };
                linked_routes.push(RouteLink {
                    method: display_method,
                    normalized_path: call.normalized_path.clone(),
                    caller_file: call.file_path.clone(),
                    caller_line: call.line,
                    caller_symbol: call.symbol.clone(),
                    handler_file: def.file_path.clone(),
                    handler_line: def.line,
                    handler_symbol: def.symbol.clone(),
                    exact_method_match: exact_method,
                });
            }
            if !matched_any {
                dangling_calls.push(call.clone());
            }
        }

        let mut orphaned_handlers = Vec::new();
        for (d_idx, def) in defs.into_iter().enumerate() {
            if !matched_def_indices.contains(&d_idx) {
                orphaned_handlers.push(def);
            }
        }

        if let Some(ref flt) = filter_lower {
            if !flt.is_empty() {
                linked_routes.retain(|r| {
                    r.normalized_path.to_ascii_lowercase().contains(flt)
                        || r.caller_file.to_ascii_lowercase().contains(flt)
                        || r.handler_file.to_ascii_lowercase().contains(flt)
                        || r.caller_symbol
                            .as_deref()
                            .is_some_and(|s| s.to_ascii_lowercase().contains(flt))
                        || r.handler_symbol
                            .as_deref()
                            .is_some_and(|s| s.to_ascii_lowercase().contains(flt))
                });
                orphaned_handlers.retain(|r| {
                    r.normalized_path.to_ascii_lowercase().contains(flt)
                        || r.file_path.to_ascii_lowercase().contains(flt)
                        || r.symbol
                            .as_deref()
                            .is_some_and(|s| s.to_ascii_lowercase().contains(flt))
                });
                dangling_calls.retain(|r| {
                    r.normalized_path.to_ascii_lowercase().contains(flt)
                        || r.file_path.to_ascii_lowercase().contains(flt)
                        || r.symbol
                            .as_deref()
                            .is_some_and(|s| s.to_ascii_lowercase().contains(flt))
                });
            }
        }

        RouteMapReport {
            linked_routes,
            orphaned_handlers,
            dangling_calls,
        }
    }

    /// Formats the cross-language polyglot HTTP API route map into concise Markdown.
    #[must_use]
    pub fn format_routes_markdown(report: &RouteMapReport, limit: usize) -> String {
        let cap = limit.clamp(1, 50);
        if report.linked_routes.is_empty()
            && report.orphaned_handlers.is_empty()
            && report.dangling_calls.is_empty()
        {
            return "### 🌐 Cross-Language HTTP API Route Map\n\nNo HTTP route definitions or client calls detected in indexed source files.".to_string();
        }
        let mut out = format!(
            "### 🌐 Cross-Language HTTP API Route Map ({} linked, {} orphaned handler(s), {} dangling call(s))\n\n",
            report.linked_routes.len(),
            report.orphaned_handlers.len(),
            report.dangling_calls.len()
        );
        if !report.linked_routes.is_empty() {
            out.push_str("#### ✅ Linked Frontend -> Backend Routes\n");
            out.push_str("| Method | Route | Caller | Handler |\n");
            out.push_str("| :---: | :--- | :--- | :--- |\n");
            for r in report.linked_routes.iter().take(cap) {
                let caller_lbl = match r.caller_symbol.as_deref() {
                    Some(s) => format!("`{}` (`{}:{}`)", s, r.caller_file, r.caller_line),
                    None => format!("`{}:{}`", r.caller_file, r.caller_line),
                };
                let handler_lbl = match r.handler_symbol.as_deref() {
                    Some(s) => format!("`{}` (`{}:{}`)", s, r.handler_file, r.handler_line),
                    None => format!("`{}:{}`", r.handler_file, r.handler_line),
                };
                out.push_str(&format!(
                    "| `{}` | `{}` | {} | {} |\n",
                    r.method, r.normalized_path, caller_lbl, handler_lbl
                ));
            }
            out.push('\n');
        }
        if !report.dangling_calls.is_empty() {
            out.push_str("#### ⚠️ Dangling Client Calls (No Matching Backend Handler Found)\n");
            for c in report.dangling_calls.iter().take(cap) {
                let sym = c
                    .symbol
                    .as_deref()
                    .map(|s| format!(" in `{}`", s))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "- `{} {}` at `{}:{}`{}\n",
                    c.method, c.raw_path, c.file_path, c.line, sym
                ));
            }
            out.push('\n');
        }
        if !report.orphaned_handlers.is_empty() {
            out.push_str("#### 🧭 Uncalled Backend Route Handlers\n");
            for h in report.orphaned_handlers.iter().take(cap) {
                let sym = h
                    .symbol
                    .as_deref()
                    .map(|s| format!(" (`{}`)", s))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "- `{} {}` at `{}:{}`{}\n",
                    h.method, h.raw_path, h.file_path, h.line, sym
                ));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::graph_store::GraphStore;
    use petgraph::visit::EdgeRef;

    fn make_temp_ws(prefix: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("{}_{}", prefix, uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_import_scoped_resolution_disambiguates_duplicate_symbols() {
        let ws = make_temp_ws("minicode_graph_imports");
        std::fs::create_dir_all(ws.join("alpha")).unwrap();
        std::fs::create_dir_all(ws.join("beta")).unwrap();

        std::fs::write(ws.join("alpha/render.rs"), "pub fn render() -> i32 { 1 }\n").unwrap();
        std::fs::write(ws.join("beta/render.rs"), "pub fn render() -> i32 { 2 }\n").unwrap();
        std::fs::write(
            ws.join("app.rs"),
            "use crate::alpha::render::render;\npub fn main() { let _ = render(); }\n",
        )
        .unwrap();

        let graph = CodeGraph::load_or_build(&ws).unwrap();
        let pg = graph.graph();

        let main_idx = pg
            .node_indices()
            .find(|&i| pg.node_weight(i).is_some_and(|n| n.name == "main"))
            .expect("main symbol indexed");

        let called_targets: Vec<(String, EdgeConfidence)> = pg
            .edges_directed(main_idx, Direction::Outgoing)
            .filter(|e| *e.weight() == EdgeKind::Calls)
            .filter_map(|e| {
                let w = pg.node_weight(e.target())?;
                let rel = w
                    .file_path
                    .strip_prefix(&ws)
                    .unwrap_or(&w.file_path)
                    .to_string_lossy()
                    .replace('\\', "/");
                Some((rel, graph.edge_confidence(e.source(), e.target())))
            })
            .collect();

        assert!(
            called_targets
                .iter()
                .any(|(rel, conf)| rel == "alpha/render.rs" && *conf == EdgeConfidence::ExactImport),
            "Expected ExactImport call edge to alpha/render.rs, got {:?}",
            called_targets
        );
        assert!(
            !called_targets
                .iter()
                .any(|(rel, _)| rel == "beta/render.rs"),
            "Import-scoped resolution must NOT link to unimported beta/render.rs, got {:?}",
            called_targets
        );

        // File-level EdgeKind::Imports edge should also exist with ExactImport confidence
        let has_import_edge = pg.edge_references().any(|e| {
            *e.weight() == EdgeKind::Imports
                && graph.edge_confidence(e.source(), e.target()) == EdgeConfidence::ExactImport
        });
        assert!(
            has_import_edge,
            "Expected file-level ExactImport Imports edge"
        );

        std::fs::remove_dir_all(&ws).ok();
    }

    #[test]
    fn test_structural_hash_memoization_skips_relink_on_comment_edit() {
        let ws = make_temp_ws("minicode_graph_memo");
        std::fs::write(ws.join("helper.rs"), "pub fn compute_val() -> i32 { 42 }\n").unwrap();
        std::fs::write(ws.join("extra.rs"), "pub fn extra_step() -> i32 { 7 }\n").unwrap();
        std::fs::write(
            ws.join("lib.rs"),
            "use crate::helper::compute_val;\npub fn entry() -> i32 { compute_val() }\n",
        )
        .unwrap();

        let mut graph = CodeGraph::load_or_build(&ws).unwrap();

        // 1. Append a trailing comment outside symbol bodies -> content_hash changes, structural_hash unchanged
        std::fs::write(
            ws.join("lib.rs"),
            "use crate::helper::compute_val;\npub fn entry() -> i32 { compute_val() }\n// formatting/doc note\n",
        )
        .unwrap();

        let stats_noop = graph.incremental_update(&ws).unwrap();
        assert_eq!(stats_noop.files_reparsed, 1);
        assert_eq!(stats_noop.structural_changes, 0);
        assert_eq!(stats_noop.edges_rebuilt, 0);

        // 2. Add a real call to extra_step -> structural_hash changes and edges rebuild
        std::fs::write(
            ws.join("lib.rs"),
            "use crate::helper::compute_val;\nuse crate::extra::extra_step;\npub fn entry() -> i32 { compute_val() + extra_step() }\n",
        )
        .unwrap();

        let stats_real = graph.incremental_update(&ws).unwrap();
        assert_eq!(stats_real.files_reparsed, 1);
        assert_eq!(stats_real.structural_changes, 1);
        assert!(stats_real.edges_rebuilt > 0);

        std::fs::remove_dir_all(&ws).ok();
    }

    #[test]
    fn test_louvain_communities_and_condensation_dag() {
        let ws = make_temp_ws("minicode_graph_louvain");
        std::fs::create_dir_all(ws.join("auth")).unwrap();
        std::fs::create_dir_all(ws.join("billing")).unwrap();

        std::fs::write(
            ws.join("auth/login.rs"),
            "use crate::auth::token::issue_token;\nuse crate::auth::session::open_session;\npub fn login() { issue_token(); open_session(); }\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("auth/token.rs"),
            "use crate::auth::session::open_session;\npub fn issue_token() { open_session(); }\n",
        )
        .unwrap();
        std::fs::write(ws.join("auth/session.rs"), "pub fn open_session() {}\n").unwrap();

        std::fs::write(
            ws.join("billing/invoice.rs"),
            "use crate::billing::tax::calc_tax;\nuse crate::billing::ledger::record_entry;\npub fn build_invoice() { calc_tax(); record_entry(); }\n",
        )
        .unwrap();
        std::fs::write(ws.join("billing/tax.rs"), "pub fn calc_tax() {}\n").unwrap();
        std::fs::write(
            ws.join("billing/ledger.rs"),
            "use crate::billing::invoice::build_invoice;\npub fn record_entry() { let _ = build_invoice; }\n",
        )
        .unwrap();

        let graph = CodeGraph::load_or_build(&ws).unwrap();
        let communities = GraphAnalytics::detect_communities(&graph, &ws);
        assert!(
            communities.len() >= 2,
            "Expected at least 2 communities (auth & billing), got {:?}",
            communities
        );

        let auth_comm = communities
            .iter()
            .find(|c| c.files.iter().any(|f| f == "auth/login.rs"))
            .expect("auth community");
        assert!(auth_comm.files.iter().any(|f| f == "auth/token.rs"));
        assert!(auth_comm.files.iter().any(|f| f == "auth/session.rs"));
        assert!(!auth_comm.files.iter().any(|f| f.starts_with("billing/")));

        let condensation = GraphAnalytics::module_condensation_dag(&graph, &ws);
        assert_eq!(condensation.total_file_nodes, 6);
        assert!(
            condensation
                .cyclic_clusters
                .iter()
                .any(|c| c.contains(&"billing/invoice.rs".to_string())
                    && c.contains(&"billing/ledger.rs".to_string())),
            "Expected cyclic SCC between invoice.rs and ledger.rs, got {:?}",
            condensation.cyclic_clusters
        );

        std::fs::remove_dir_all(&ws).ok();
    }

    #[test]
    fn test_flows_paths_chokepoints_filter_and_snapshot_roundtrip() {
        let ws = make_temp_ws("minicode_graph_analytics");
        std::fs::write(
            ws.join("main.rs"),
            "use crate::router::dispatch_req;\npub fn main() { dispatch_req(); }\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("router.rs"),
            "use crate::gate::run_auth_gate;\npub fn dispatch_req() { run_auth_gate(); }\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("gate.rs"),
            "use crate::store::fetch_profile;\nuse crate::store::write_audit;\npub fn run_auth_gate() { fetch_profile(); write_audit(); }\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("store.rs"),
            "pub fn fetch_profile() {}\npub fn write_audit() {}\n",
        )
        .unwrap();

        let graph = CodeGraph::load_or_build(&ws).unwrap();

        // 1. Auto-traced execution flows
        let flows = GraphAnalytics::trace_execution_flows(&graph, &ws, None, 5, 6);
        assert!(!flows.is_empty(), "Expected at least one execution flow");
        assert!(
            flows
                .iter()
                .any(|f| f.steps.iter().any(|s| s.symbol == "main")
                    && f.steps.iter().any(|s| s.symbol == "run_auth_gate")),
            "Expected main -> ... -> run_auth_gate flow, got {:?}",
            flows
        );

        // 2. Shortest call path
        let paths = GraphAnalytics::find_call_paths(&graph, &ws, "main", "fetch_profile", 6, 3);
        assert!(!paths.is_empty(), "Expected path main -> fetch_profile");
        assert_eq!(paths[0].hops, 3);
        assert!(paths[0].avg_confidence >= 0.9);
        let step_names: Vec<&str> = paths[0].steps.iter().map(|s| s.symbol.as_str()).collect();
        assert_eq!(
            step_names,
            vec!["main", "dispatch_req", "run_auth_gate", "fetch_profile"]
        );

        // 3. Dominator chokepoints
        let chokepoints = GraphAnalytics::find_chokepoints(&graph, &ws, Some("main"), 5);
        assert!(
            chokepoints
                .iter()
                .any(|c| c.symbol == "run_auth_gate" && c.dominated_count >= 2),
            "Expected run_auth_gate to dominate at least 2 leaves, got {:?}",
            chokepoints
        );

        // 4. Structured symbol filter
        let filtered = GraphAnalytics::filter_symbols(
            &graph,
            &ws,
            &SymbolFilterQuery {
                kind: Some("function".to_string()),
                path_contains: Some("gate.rs".to_string()),
                min_in_degree: 1,
                min_out_degree: 2,
                min_confidence: Some(EdgeConfidence::ExactImport),
                limit: 10,
            },
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].file_path, "gate.rs");

        // 5. Diff community & flow summary
        let diff_sum = GraphAnalytics::summarize_diff_communities_and_flows(
            &graph,
            &ws,
            &["gate.rs".to_string()],
        );
        assert!(!diff_sum.impacted_communities.is_empty());
        assert!(!diff_sum.impacted_flows.is_empty());

        // 6. Snapshot save/load roundtrip preserves edge_confidences
        let created = GraphStore::create_snapshot(&graph, &ws);
        GraphStore::save_snapshot(&created, &ws).unwrap();
        let snap = GraphStore::load_snapshot(&ws)
            .unwrap()
            .expect("snapshot saved");
        assert_eq!(snap.edges.len(), snap.edge_confidences.len());
        let mut restored = CodeGraph::new();
        restored.restore_from_snapshot(snap).unwrap();
        assert_eq!(
            restored.edge_confidences().len(),
            graph.edge_confidences().len()
        );
        assert!(restored
            .edge_confidences()
            .values()
            .any(|&c| c == EdgeConfidence::ExactImport));

        std::fs::remove_dir_all(&ws).ok();
    }

    #[test]
    fn test_scc_root_entrypoint_detection_for_cyclic_graph_without_named_entry() {
        let ws = make_temp_ws("minicode_scc_root_entry");
        std::fs::write(
            ws.join("engine.rs"),
            r#"
pub fn tick_loop() {
    poll_events();
}
pub fn poll_events() {
    tick_loop();
    process_event();
}
pub fn process_event() {}
"#,
        )
        .unwrap();

        let graph = CodeGraph::load_or_build(&ws).unwrap();
        let flows = GraphAnalytics::trace_execution_flows(&graph, &ws, None, 5, 5);
        assert!(
            !flows.is_empty(),
            "Tarjan SCC condensation must detect cyclic root SCC without relying on hardcoded names"
        );
        assert!(
            flows
                .iter()
                .any(|f| f.steps.iter().any(|s| s.symbol == "process_event")),
            "Expected cyclic root flow reaching process_event, got {:?}",
            flows
        );

        std::fs::remove_dir_all(&ws).ok();
    }
}
