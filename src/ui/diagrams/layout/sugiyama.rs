//! Sugiyama Hierarchical Graph Layout + Pele-style Responsive Viewport Reflow.
//!
//! Pipeline:
//! 1. Three-color DFS cycle breaking (reverses back-edges without mutating logical edge direction).
//! 2. Kahn's topological longest-path rank assignment in O(V + E).
//! 3. Four-sweep barycenter crossing minimization (deterministic tie-breaking).
//! 4. Exact coordinate assignment with automatic horizontal -> vertical reflow when wider than `max_width`.

use crate::ui::diagrams::ir::FlowDirection;
use std::collections::VecDeque;

const NODE_H_GAP: usize = 4;
const NODE_V_GAP: usize = 3;
const OUTER_PAD_X: usize = 2;
const OUTER_PAD_Y: usize = 1;

#[derive(Debug, Clone, Copy)]
pub struct NodeRect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl NodeRect {
    #[must_use]
    pub const fn cx(self) -> usize {
        self.x + self.w / 2
    }

    #[must_use]
    pub const fn cy(self) -> usize {
        self.y + self.h / 2
    }

    #[must_use]
    pub const fn right(self) -> usize {
        self.x + self.w.saturating_sub(1)
    }

    #[must_use]
    pub const fn bottom(self) -> usize {
        self.y + self.h.saturating_sub(1)
    }
}

#[derive(Debug, Clone)]
pub struct LayeredLayout {
    pub effective_direction: FlowDirection,
    pub rects: Vec<NodeRect>,
    pub canvas_width: usize,
    pub canvas_height: usize,
    pub reflowed_to_vertical: bool,
}

/// Computes a deterministic Sugiyama layered layout for `node_sizes` and directed `edges`,
/// automatically reflowing horizontal `LR`/`RL` layouts to `TopDown` if they exceed `max_width`.
#[must_use]
pub fn compute_layered_layout(
    node_sizes: &[(usize, usize)],
    edges: &[(usize, usize)],
    desired_dir: FlowDirection,
    max_width: usize,
    extra_pad_for_subgraphs: bool,
) -> LayeredLayout {
    let n = node_sizes.len();
    if n == 0 {
        return LayeredLayout {
            effective_direction: desired_dir,
            rects: Vec::new(),
            canvas_width: 1,
            canvas_height: 1,
            reflowed_to_vertical: false,
        };
    }

    let dag_edges = break_cycles_dfs(n, edges);
    let ranks = assign_longest_path_ranks(n, &dag_edges);
    let max_rank = ranks.iter().copied().max().unwrap_or(0);

    // Group nodes into rank layers and run 4 alternating barycenter crossing-reduction sweeps.
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); max_rank + 1];
    for (node, &r) in ranks.iter().enumerate() {
        layers[r].push(node);
    }
    reduce_crossings_barycenter(n, &dag_edges, &mut layers);

    let pad_x = OUTER_PAD_X + usize::from(extra_pad_for_subgraphs) * 2;
    let pad_y = OUTER_PAD_Y + usize::from(extra_pad_for_subgraphs) * 2;

    let first = place_layers(&layers, node_sizes, desired_dir, pad_x, pad_y);
    if desired_dir.is_horizontal() && first.canvas_width > max_width {
        let mut vert = place_layers(&layers, node_sizes, FlowDirection::TopDown, pad_x, pad_y);
        vert.reflowed_to_vertical = true;
        return vert;
    }
    first
}

/// Breaks directed cycles via 3-color DFS (0 = unvisited, 1 = active stack, 2 = finished),
/// reversing back-edges and dropping self-loops so rank assignment operates on a strict DAG.
fn break_cycles_dfs(n: usize, edges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(u, v) in edges {
        if u < n && v < n && u != v {
            adj[u].push(v);
        }
    }

    let mut color = vec![0u8; n];
    let mut reversed_pairs: Vec<(usize, usize)> = Vec::new();

    for start in 0..n {
        if color[start] != 0 {
            continue;
        }
        // Iterative DFS stack: (node, next_edge_index)
        let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
        color[start] = 1;

        while let Some((u, idx)) = stack.last_mut() {
            let u_val = *u;
            if *idx < adj[u_val].len() {
                let v = adj[u_val][*idx];
                *idx += 1;
                match color[v] {
                    0 => {
                        color[v] = 1;
                        stack.push((v, 0));
                    }
                    1 => {
                        // Back-edge creating a cycle: mark for reversal
                        reversed_pairs.push((u_val, v));
                    }
                    _ => {}
                }
            } else {
                color[u_val] = 2;
                stack.pop();
            }
        }
    }

    let mut dag = Vec::with_capacity(edges.len());
    for &(u, v) in edges {
        if u >= n || v >= n || u == v {
            continue;
        }
        if reversed_pairs.contains(&(u, v)) {
            dag.push((v, u));
        } else {
            dag.push((u, v));
        }
    }
    dag
}

/// Longest-path topological rank assignment (`Kahn` queue in O(V + E)).
fn assign_longest_path_ranks(n: usize, dag_edges: &[(usize, usize)]) -> Vec<usize> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    for &(u, v) in dag_edges {
        adj[u].push(v);
        indeg[v] += 1;
    }

    let mut queue = VecDeque::new();
    for (u, &d) in indeg.iter().enumerate() {
        if d == 0 {
            queue.push_back(u);
        }
    }

    let mut rank = vec![0usize; n];
    while let Some(u) = queue.pop_front() {
        for &v in &adj[u] {
            if rank[u] + 1 > rank[v] {
                rank[v] = rank[u] + 1;
            }
            indeg[v] = indeg[v].saturating_sub(1);
            if indeg[v] == 0 {
                queue.push_back(v);
            }
        }
    }
    rank
}

/// Four alternating barycenter sweeps to minimize edge crossings between adjacent layers.
fn reduce_crossings_barycenter(n: usize, dag_edges: &[(usize, usize)], layers: &mut [Vec<usize>]) {
    if layers.len() <= 1 {
        return;
    }
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(u, v) in dag_edges {
        succs[u].push(v);
        preds[v].push(u);
    }

    let mut pos = vec![0usize; n];
    let update_positions = |layers: &[Vec<usize>], pos: &mut [usize]| {
        for layer in layers {
            for (slot, &node) in layer.iter().enumerate() {
                pos[node] = slot;
            }
        }
    };

    for _sweep in 0..2 {
        // Forward sweep (layer r ordered by predecessors in layer r - 1)
        update_positions(layers, &mut pos);
        for layer in layers.iter_mut().skip(1) {
            layer.sort_by(|&a, &b| {
                let ba = barycenter(&preds[a], &pos, a);
                let bb = barycenter(&preds[b], &pos, b);
                ba.total_cmp(&bb).then_with(|| a.cmp(&b))
            });
        }
        // Backward sweep (layer r ordered by successors in layer r + 1)
        update_positions(layers, &mut pos);
        for layer in layers.iter_mut().rev().skip(1) {
            layer.sort_by(|&a, &b| {
                let ba = barycenter(&succs[a], &pos, a);
                let bb = barycenter(&succs[b], &pos, b);
                ba.total_cmp(&bb).then_with(|| a.cmp(&b))
            });
        }
    }
}

fn barycenter(neighbors: &[usize], pos: &[usize], fallback: usize) -> f64 {
    if neighbors.is_empty() {
        return fallback as f64;
    }
    let sum: usize = neighbors.iter().map(|&nb| pos[nb]).sum();
    (sum as f64) / (neighbors.len() as f64)
}

fn place_layers(
    layers: &[Vec<usize>],
    node_sizes: &[(usize, usize)],
    dir: FlowDirection,
    pad_x: usize,
    pad_y: usize,
) -> LayeredLayout {
    let n = node_sizes.len();
    let mut rects = vec![
        NodeRect {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        };
        n
    ];

    let ordered_indices: Vec<usize> = match dir {
        FlowDirection::TopDown | FlowDirection::LeftRight => (0..layers.len()).collect(),
        FlowDirection::BottomTop | FlowDirection::RightLeft => (0..layers.len()).rev().collect(),
    };

    if dir.is_horizontal() {
        // Each layer is a vertical column; find max column height to vertically center shorter columns
        let col_heights: Vec<usize> = ordered_indices
            .iter()
            .map(|&li| {
                let layer = &layers[li];
                let sum_h: usize = layer.iter().map(|&u| node_sizes[u].1).sum();
                sum_h + layer.len().saturating_sub(1) * NODE_V_GAP
            })
            .collect();
        let max_col_h = col_heights.iter().copied().max().unwrap_or(1);

        let mut cur_x = pad_x;
        for (col_pos, &li) in ordered_indices.iter().enumerate() {
            let layer = &layers[li];
            let col_w = layer.iter().map(|&u| node_sizes[u].0).max().unwrap_or(1);
            let mut cur_y = pad_y + max_col_h.saturating_sub(col_heights[col_pos]) / 2;

            for &u in layer {
                let (w, h) = node_sizes[u];
                let x_off = col_w.saturating_sub(w) / 2;
                rects[u] = NodeRect {
                    x: cur_x + x_off,
                    y: cur_y,
                    w,
                    h,
                };
                cur_y += h + NODE_V_GAP;
            }
            cur_x += col_w + NODE_H_GAP + 2;
        }
        let canvas_width = cur_x.saturating_sub(NODE_H_GAP + 2) + pad_x + 2;
        let canvas_height = max_col_h + pad_y * 2 + 2;
        LayeredLayout {
            effective_direction: dir,
            rects,
            canvas_width,
            canvas_height,
            reflowed_to_vertical: false,
        }
    } else {
        // Each layer is a horizontal row; center narrower rows inside the widest row
        let row_widths: Vec<usize> = ordered_indices
            .iter()
            .map(|&li| {
                let layer = &layers[li];
                let sum_w: usize = layer.iter().map(|&u| node_sizes[u].0).sum();
                sum_w + layer.len().saturating_sub(1) * NODE_H_GAP
            })
            .collect();
        let max_row_w = row_widths.iter().copied().max().unwrap_or(1);

        let mut cur_y = pad_y;
        for (row_pos, &li) in ordered_indices.iter().enumerate() {
            let layer = &layers[li];
            let row_h = layer.iter().map(|&u| node_sizes[u].1).max().unwrap_or(1);
            let mut cur_x = pad_x + max_row_w.saturating_sub(row_widths[row_pos]) / 2;

            for &u in layer {
                let (w, h) = node_sizes[u];
                let y_off = row_h.saturating_sub(h) / 2;
                rects[u] = NodeRect {
                    x: cur_x,
                    y: cur_y + y_off,
                    w,
                    h,
                };
                cur_x += w + NODE_H_GAP;
            }
            cur_y += row_h + NODE_V_GAP;
        }
        let canvas_width = max_row_w + pad_x * 2 + 2;
        let canvas_height = cur_y.saturating_sub(NODE_V_GAP) + pad_y + 1;
        LayeredLayout {
            effective_direction: dir,
            rects,
            canvas_width,
            canvas_height,
            reflowed_to_vertical: false,
        }
    }
}
