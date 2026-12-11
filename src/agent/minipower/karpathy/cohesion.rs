//! `CodeGraph` undirected connected-component cohesion metric (LCOM) for single-file monolith auditing.

use crate::context::graph::{CodeGraph, SymbolKind};
use petgraph::graph::NodeIndex;
use petgraph::Direction;
use std::collections::{HashSet, VecDeque};
use std::path::Path;

/// Computes the number of undirected connected components (BFS / LCOM cohesion metric)
/// among a file's non-File, non-Import symbol nodes in `CodeGraph`.
#[must_use]
pub(crate) fn count_file_disconnected_symbol_clusters(
    graph: &CodeGraph,
    workspace_root: &Path,
    abs_file_path: &Path,
) -> usize {
    let rel_target = abs_file_path
        .strip_prefix(workspace_root)
        .unwrap_or(abs_file_path);
    let g = graph.graph();

    let file_nodes: HashSet<NodeIndex> = g
        .node_indices()
        .filter(|&idx| {
            g.node_weight(idx).is_some_and(|node| {
                node.kind != SymbolKind::File
                    && node.kind != SymbolKind::Import
                    && (node.file_path == abs_file_path
                        || node
                            .file_path
                            .strip_prefix(workspace_root)
                            .unwrap_or(&node.file_path)
                            == rel_target)
            })
        })
        .collect();

    if file_nodes.len() < 2 {
        return file_nodes.len();
    }

    let mut visited: HashSet<NodeIndex> = HashSet::with_capacity(file_nodes.len());
    let mut components = 0usize;

    for &start in &file_nodes {
        if !visited.insert(start) {
            continue;
        }
        components += 1;
        let mut queue = VecDeque::new();
        queue.push_back(start);

        while let Some(curr) = queue.pop_front() {
            for dir in [Direction::Outgoing, Direction::Incoming] {
                for neighbor in g.neighbors_directed(curr, dir) {
                    if file_nodes.contains(&neighbor) && visited.insert(neighbor) {
                        queue.push_back(neighbor);
                    }
                }
            }
        }
    }

    components
}
