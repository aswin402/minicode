//! Orthogonal A* Grid Pathfinder for clean, obstacle-avoiding Mermaid edge routing.
//!
//! Computes shortest orthogonal paths around node bounding boxes using a min-heap A* search
//! with turn/bend penalty (+6) and soft overlap penalty (+4) so edges stay straight, avoid
//! cutting through boxes, and spread apart cleanly.

use super::sugiyama::NodeRect;
use crate::ui::diagrams::canvas::CardinalDir;
use crate::ui::diagrams::ir::FlowDirection;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

const STEP_COST: u32 = 2;
const BEND_PENALTY: u32 = 6;
const EDGE_OVERLAP_PENALTY: u32 = 4;
const MAX_ASTAR_EXPANSIONS: usize = 12_000;

#[derive(Debug, Clone)]
pub struct RoutedEdge {
    pub edge_index: usize,
    /// Ordered orthogonal grid waypoints `(x, y)` from source exit to target entry.
    pub points: Vec<(usize, usize)>,
    /// Final arrival direction into target node border (for arrowhead orientation).
    pub end_dir: CardinalDir,
    /// Initial departure direction from source node border (for bidirectional arrows).
    pub start_dir: CardinalDir,
    /// Anchor cell `(x, y)` on the source box border to merge a junction tee.
    pub source_port: (usize, usize),
    /// Anchor cell `(x, y)` adjacent to the target box border for the arrowhead.
    pub target_arrow_pos: (usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AStarState {
    f_score: u32,
    g_score: u32,
    x: usize,
    y: usize,
    dir: u8, // 0=Up, 1=Right, 2=Down, 3=Left, 4=None
}

impl Ord for AStarState {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_score
            .cmp(&self.f_score)
            .then_with(|| other.g_score.cmp(&self.g_score))
    }
}

impl PartialOrd for AStarState {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Routes all directed edges around `rects` on a `(width x height)` character grid.
#[must_use]
pub fn route_edges_orthogonal(
    rects: &[NodeRect],
    edges: &[(usize, usize)],
    dir: FlowDirection,
    width: usize,
    height: usize,
) -> Vec<RoutedEdge> {
    let w = width.max(2);
    let h = height.max(2);
    let total = w * h;

    // Obstacle grid: true inside any node's bounding box
    let mut blocked = vec![false; total];
    for r in rects {
        for y in r.y..=r.bottom().min(h - 1) {
            for x in r.x..=r.right().min(w - 1) {
                blocked[y * w + x] = true;
            }
        }
    }

    // Soft usage count so subsequent edges prefer empty channels when equal-length paths exist
    let mut edge_usage = vec![0u8; total];
    let mut routed = Vec::with_capacity(edges.len());

    for (edge_index, &(from, to)) in edges.iter().enumerate() {
        if from >= rects.len() || to >= rects.len() {
            continue;
        }
        let src = rects[from];
        let dst = rects[to];

        // Self-loop: neat 3-segment loop on the right side of the box
        if from == to {
            let rx = (src.right() + 2).min(w - 1);
            let y1 = src.y + 1.min(src.h.saturating_sub(1));
            let y2 = src.bottom().saturating_sub(1).max(y1);
            let pts = vec![
                (src.right() + 1, y1),
                (rx, y1),
                (rx, y2),
                (src.right() + 1, y2),
            ];
            routed.push(RoutedEdge {
                edge_index,
                points: pts,
                end_dir: CardinalDir::Left,
                start_dir: CardinalDir::Right,
                source_port: (src.right(), y1),
                target_arrow_pos: (src.right() + 1, y2),
            });
            continue;
        }

        let ports = choose_ports(src, dst, dir, w, h);

        let path = astar_path(
            ports.start_cell,
            ports.target_arrow_pos,
            w,
            h,
            &blocked,
            &edge_usage,
        )
        .unwrap_or_else(|| manhattan_fallback(ports.start_cell, ports.target_arrow_pos, dir));

        for &(px, py) in &path {
            if px < w && py < h {
                edge_usage[py * w + px] = edge_usage[py * w + px].saturating_add(1);
            }
        }

        let final_dir = infer_arrival_dir(&path, dst, ports.end_dir);
        routed.push(RoutedEdge {
            edge_index,
            points: path,
            end_dir: final_dir,
            start_dir: ports.start_dir,
            source_port: ports.source_port,
            target_arrow_pos: ports.target_arrow_pos,
        });
    }

    routed
}

#[derive(Debug, Clone, Copy)]
struct EdgePorts {
    source_port: (usize, usize),
    start_cell: (usize, usize),
    start_dir: CardinalDir,
    target_arrow_pos: (usize, usize),
    end_dir: CardinalDir,
}

fn choose_ports(src: NodeRect, dst: NodeRect, dir: FlowDirection, w: usize, h: usize) -> EdgePorts {
    if dir.is_horizontal() {
        if dst.cx() >= src.cx() {
            let sx = src.right();
            let sy = src.cy();
            let tx = dst.x.saturating_sub(1);
            let ty = dst.cy();
            EdgePorts {
                source_port: (sx, sy),
                start_cell: ((sx + 1).min(w - 1), sy),
                start_dir: CardinalDir::Right,
                target_arrow_pos: (tx, ty),
                end_dir: CardinalDir::Right,
            }
        } else {
            // Back-edge flowing right-to-left: exit bottom/top cleanly
            let sx = src.cx();
            let sy = src.bottom();
            let tx = dst.cx();
            let ty = (dst.bottom() + 1).min(h - 1);
            EdgePorts {
                source_port: (sx, sy),
                start_cell: (sx, (sy + 1).min(h - 1)),
                start_dir: CardinalDir::Down,
                target_arrow_pos: (tx, ty),
                end_dir: CardinalDir::Up,
            }
        }
    } else if dst.cy() >= src.cy() {
        let sx = src.cx();
        let sy = src.bottom();
        let tx = dst.cx();
        let ty = dst.y.saturating_sub(1);
        EdgePorts {
            source_port: (sx, sy),
            start_cell: (sx, (sy + 1).min(h - 1)),
            start_dir: CardinalDir::Down,
            target_arrow_pos: (tx, ty),
            end_dir: CardinalDir::Down,
        }
    } else {
        // Back-edge flowing bottom-to-top: route cleanly around the right side
        let sx = src.right();
        let sy = src.cy();
        let tx = (dst.right() + 1).min(w - 1);
        let ty = dst.cy();
        EdgePorts {
            source_port: (sx, sy),
            start_cell: ((sx + 1).min(w - 1), sy),
            start_dir: CardinalDir::Right,
            target_arrow_pos: (tx, ty),
            end_dir: CardinalDir::Left,
        }
    }
}

fn astar_path(
    start: (usize, usize),
    goal: (usize, usize),
    w: usize,
    h: usize,
    blocked: &[bool],
    edge_usage: &[u8],
) -> Option<Vec<(usize, usize)>> {
    if start == goal {
        return Some(vec![start]);
    }
    let total = w * h;
    let mut best_g = vec![u32::MAX; total];
    let mut parent = vec![usize::MAX; total];
    let mut heap = BinaryHeap::new();

    let s_idx = start.1 * w + start.0;
    let g_idx = goal.1 * w + goal.0;
    best_g[s_idx] = 0;
    heap.push(AStarState {
        f_score: manhattan(start, goal) * STEP_COST,
        g_score: 0,
        x: start.0,
        y: start.1,
        dir: 4,
    });

    const DIRS: [(isize, isize, u8); 4] = [(0, -1, 0), (1, 0, 1), (0, 1, 2), (-1, 0, 3)];
    let mut expansions = 0usize;

    while let Some(cur) = heap.pop() {
        let c_idx = cur.y * w + cur.x;
        if c_idx == g_idx {
            let mut rev = Vec::new();
            let mut trace = g_idx;
            while trace != usize::MAX {
                rev.push((trace % w, trace / w));
                if trace == s_idx {
                    break;
                }
                trace = parent[trace];
            }
            rev.reverse();
            return Some(rev);
        }
        if cur.g_score > best_g[c_idx] {
            continue;
        }
        expansions += 1;
        if expansions > MAX_ASTAR_EXPANSIONS {
            return None;
        }

        for (dx, dy, next_dir) in DIRS {
            let nx = cur.x as isize + dx;
            let ny = cur.y as isize + dy;
            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                continue;
            }
            let nx = nx as usize;
            let ny = ny as usize;
            let n_idx = ny * w + nx;
            if blocked[n_idx] && n_idx != g_idx {
                continue;
            }
            let bend = if cur.dir != 4 && cur.dir != next_dir {
                BEND_PENALTY
            } else {
                0
            };
            let overlap = u32::from(edge_usage[n_idx]) * EDGE_OVERLAP_PENALTY;
            let next_g = cur.g_score.saturating_add(STEP_COST + bend + overlap);
            if next_g < best_g[n_idx] {
                best_g[n_idx] = next_g;
                parent[n_idx] = c_idx;
                let h_val = manhattan((nx, ny), goal) * STEP_COST;
                heap.push(AStarState {
                    f_score: next_g.saturating_add(h_val),
                    g_score: next_g,
                    x: nx,
                    y: ny,
                    dir: next_dir,
                });
            }
        }
    }
    None
}

fn manhattan(a: (usize, usize), b: (usize, usize)) -> u32 {
    (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as u32
}

fn manhattan_fallback(
    start: (usize, usize),
    goal: (usize, usize),
    dir: FlowDirection,
) -> Vec<(usize, usize)> {
    if start.0 == goal.0 || start.1 == goal.1 {
        return vec![start, goal];
    }
    if dir.is_horizontal() {
        let mid_x = (start.0 + goal.0) / 2;
        vec![start, (mid_x, start.1), (mid_x, goal.1), goal]
    } else {
        let mid_y = (start.1 + goal.1) / 2;
        vec![start, (start.0, mid_y), (goal.0, mid_y), goal]
    }
}

fn infer_arrival_dir(
    path: &[(usize, usize)],
    dst: NodeRect,
    default_dir: CardinalDir,
) -> CardinalDir {
    let Some(&(gx, gy)) = path.last() else {
        return default_dir;
    };
    if gy + 1 == dst.y {
        CardinalDir::Down
    } else if gy == dst.bottom() + 1 {
        CardinalDir::Up
    } else if gx + 1 == dst.x {
        CardinalDir::Right
    } else if gx == dst.right() + 1 {
        CardinalDir::Left
    } else {
        default_dir
    }
}
