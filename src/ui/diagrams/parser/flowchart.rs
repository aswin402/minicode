//! Deterministic parser for Mermaid `flowchart` / `graph` and `stateDiagram-v2`.

use super::{split_statements, unquote};
use crate::ui::diagrams::ir::{
    EdgeArrow, EdgeStyle, FlowDirection, FlowchartDiagram, GraphEdge, GraphNode, NodeShape,
    Subgraph,
};
use std::collections::HashMap;

struct GraphBuilder {
    nodes: Vec<GraphNode>,
    id_map: HashMap<String, usize>,
    edges: Vec<GraphEdge>,
    subgraphs: Vec<Subgraph>,
    active_subgraph: Vec<usize>,
    state_pseudo_counter: usize,
}

impl GraphBuilder {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            id_map: HashMap::new(),
            edges: Vec::new(),
            subgraphs: Vec::new(),
            active_subgraph: Vec::new(),
            state_pseudo_counter: 0,
        }
    }

    fn upsert_node(&mut self, id: &str, label: Option<String>, shape: Option<NodeShape>) -> usize {
        let key = id.trim().to_string();
        if let Some(&idx) = self.id_map.get(&key) {
            if let Some(lbl) = label {
                if !lbl.is_empty() {
                    self.nodes[idx].label = lbl;
                }
            }
            if let Some(sh) = shape {
                self.nodes[idx].shape = sh;
            }
            if self.nodes[idx].subgraph.is_none() {
                if let Some(&sg) = self.active_subgraph.last() {
                    self.nodes[idx].subgraph = Some(sg);
                    if !self.subgraphs[sg].node_indices.contains(&idx) {
                        self.subgraphs[sg].node_indices.push(idx);
                    }
                }
            }
            return idx;
        }

        let idx = self.nodes.len();
        let sg = self.active_subgraph.last().copied();
        if let Some(sg_idx) = sg {
            self.subgraphs[sg_idx].node_indices.push(idx);
        }
        self.nodes.push(GraphNode {
            id: key.clone(),
            label: label
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| key.clone()),
            shape: shape.unwrap_or(NodeShape::Rect),
            subgraph: sg,
        });
        self.id_map.insert(key, idx);
        idx
    }

    fn add_pseudo_state(&mut self, is_end: bool) -> usize {
        self.state_pseudo_counter += 1;
        let id = if is_end {
            format!("__end_{}", self.state_pseudo_counter)
        } else {
            format!("__start_{}", self.state_pseudo_counter)
        };
        let shape = if is_end {
            NodeShape::EndPseudo
        } else {
            NodeShape::StartPseudo
        };
        self.upsert_node(&id, Some(String::new()), Some(shape))
    }
}

#[derive(Debug, Clone)]
struct EdgeMatch {
    start: usize,
    end: usize,
    style: EdgeStyle,
    arrow: EdgeArrow,
    label: Option<String>,
}

/// Parses `flowchart TD` / `graph LR` bodies cleanly without regex.
#[must_use]
pub fn parse_flowchart(header: &str, lines: &[&str]) -> Option<FlowchartDiagram> {
    let dir = header
        .split_whitespace()
        .nth(1)
        .and_then(FlowDirection::parse_token)
        .unwrap_or(FlowDirection::TopDown);

    let mut gb = GraphBuilder::new();
    for raw_line in lines {
        for stmt in split_statements(raw_line) {
            let trimmed = stmt.trim();
            if trimmed.is_empty() || is_ignored_directive(trimmed) {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if let Some(rest) = strip_keyword_ci(trimmed, "subgraph") {
                let title = parse_subgraph_title(rest);
                let sg_idx = gb.subgraphs.len();
                gb.subgraphs.push(Subgraph {
                    title,
                    node_indices: Vec::new(),
                });
                gb.active_subgraph.push(sg_idx);
                continue;
            }
            if lower == "end" {
                gb.active_subgraph.pop();
                continue;
            }
            parse_flowchart_statement(trimmed, &mut gb);
        }
    }

    if gb.nodes.is_empty() {
        return None;
    }
    Some(FlowchartDiagram {
        kind_label: "flowchart",
        direction: dir,
        nodes: gb.nodes,
        edges: gb.edges,
        subgraphs: gb.subgraphs,
    })
}

/// Parses `stateDiagram` / `stateDiagram-v2` into the unified `FlowchartDiagram` IR.
#[must_use]
pub fn parse_state_diagram(lines: &[&str]) -> Option<FlowchartDiagram> {
    let mut dir = FlowDirection::TopDown;
    let mut gb = GraphBuilder::new();

    for raw_line in lines {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || is_ignored_directive(trimmed) {
            continue;
        }
        if let Some(rest) = strip_keyword_ci(trimmed, "direction") {
            if let Some(d) = FlowDirection::parse_token(rest) {
                dir = d;
            }
            continue;
        }
        if trimmed == "}" || trimmed.eq_ignore_ascii_case("end") {
            gb.active_subgraph.pop();
            continue;
        }
        if let Some(rest) = strip_keyword_ci(trimmed, "state") {
            if let Some(open_brace) = rest.find('{') {
                let title = unquote(rest[..open_brace].trim());
                let sg_idx = gb.subgraphs.len();
                gb.subgraphs.push(Subgraph {
                    title,
                    node_indices: Vec::new(),
                });
                gb.active_subgraph.push(sg_idx);
                continue;
            }
            // `state "Human Label" as s1`
            if let Some((left, right)) = split_as_alias(rest) {
                gb.upsert_node(right, Some(unquote(left)), Some(NodeShape::Rounded));
                continue;
            }
        }
        if trimmed.to_ascii_lowercase().starts_with("note ") {
            continue;
        }

        // Transition: `A --> B : optional label`
        if let Some(arrow_pos) = trimmed.find("-->") {
            let lhs = trimmed[..arrow_pos].trim();
            let rhs_full = trimmed[arrow_pos + 3..].trim();
            let (rhs, label) = if let Some((target, lbl)) = rhs_full.split_once(':') {
                (target.trim(), Some(unquote(lbl)))
            } else {
                (rhs_full, None)
            };
            let from = if lhs == "[*]" {
                gb.add_pseudo_state(false)
            } else {
                gb.upsert_node(lhs, None, Some(NodeShape::Rounded))
            };
            let to = if rhs == "[*]" {
                gb.add_pseudo_state(true)
            } else {
                gb.upsert_node(rhs, None, Some(NodeShape::Rounded))
            };
            gb.edges.push(GraphEdge {
                from,
                to,
                label: label.filter(|s| !s.is_empty()),
                style: EdgeStyle::Solid,
                arrow: EdgeArrow::Forward,
            });
        } else if let Some((state_id, desc)) = trimmed.split_once(':') {
            let sid = state_id.trim();
            if !sid.is_empty() && !sid.contains(' ') {
                gb.upsert_node(sid, Some(unquote(desc)), Some(NodeShape::Rounded));
            }
        }
    }

    if gb.nodes.is_empty() {
        return None;
    }
    Some(FlowchartDiagram {
        kind_label: "state",
        direction: dir,
        nodes: gb.nodes,
        edges: gb.edges,
        subgraphs: gb.subgraphs,
    })
}

fn is_ignored_directive(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.starts_with("classdef ")
        || lower.starts_with("style ")
        || lower.starts_with("class ")
        || lower.starts_with("linkstyle ")
        || lower.starts_with("click ")
        || lower.starts_with("acc")
}

fn strip_keyword_ci<'a>(line: &'a str, kw: &str) -> Option<&'a str> {
    let prefix = line.get(..kw.len())?;
    if !prefix.eq_ignore_ascii_case(kw) {
        return None;
    }
    let rest = &line[kw.len()..];
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

fn parse_subgraph_title(rest: &str) -> String {
    if let Some(open) = rest.find('[') {
        if let Some(close) = rest.rfind(']') {
            if close > open {
                return unquote(&rest[open + 1..close]);
            }
        }
    }
    unquote(rest)
}

fn split_as_alias(rest: &str) -> Option<(&str, &str)> {
    let lower = rest.to_ascii_lowercase();
    let pos = lower.rfind(" as ")?;
    Some((rest[..pos].trim(), rest[pos + 4..].trim()))
}

fn parse_flowchart_statement(stmt: &str, gb: &mut GraphBuilder) {
    // Split chained edges: `A --> B -. label .-> C`
    let mut segments: Vec<(&str, Option<EdgeMatch>)> = Vec::new();
    let mut cursor = 0usize;

    while cursor < stmt.len() {
        if let Some(em) = find_next_edge(stmt, cursor) {
            let lhs = stmt[cursor..em.start].trim();
            cursor = em.end;
            segments.push((lhs, Some(em)));
        } else {
            let rem = stmt[cursor..].trim();
            if !rem.is_empty() {
                segments.push((rem, None));
            }
            break;
        }
    }

    if segments.len() == 1 && segments[0].1.is_none() {
        for group in split_ampersand_outside_brackets(segments[0].0) {
            let _ = parse_and_register_node(group, gb);
        }
        return;
    }

    for i in 0..segments.len().saturating_sub(1) {
        let (lhs_raw, ref maybe_edge) = segments[i];
        let (rhs_raw, _) = segments[i + 1];
        let Some(em) = maybe_edge else {
            continue;
        };
        let from_nodes: Vec<usize> = split_ampersand_outside_brackets(lhs_raw)
            .into_iter()
            .filter_map(|s| parse_and_register_node(s, gb))
            .collect();
        let to_nodes: Vec<usize> = split_ampersand_outside_brackets(rhs_raw)
            .into_iter()
            .filter_map(|s| parse_and_register_node(s, gb))
            .collect();

        for &u in &from_nodes {
            for &v in &to_nodes {
                gb.edges.push(GraphEdge {
                    from: u,
                    to: v,
                    label: em.label.clone(),
                    style: em.style,
                    arrow: em.arrow,
                });
            }
        }
    }
}

fn split_ampersand_outside_brackets(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_q = false;
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '"' => in_q = !in_q,
            '[' | '(' | '{' if !in_q => depth += 1,
            ']' | ')' | '}' if !in_q => depth = depth.saturating_sub(1),
            '&' if !in_q && depth == 0 => {
                let piece = s[start..idx].trim();
                if !piece.is_empty() {
                    out.push(piece);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

/// Scans `stmt[from..]` outside quotes/brackets for the next Mermaid edge operator + optional label.
fn find_next_edge(stmt: &str, from: usize) -> Option<EdgeMatch> {
    let bytes = stmt.as_bytes();
    let mut in_q = false;
    let mut depth = 0usize;
    let mut i = from;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_q = !in_q;
            i += 1;
            continue;
        }
        if !in_q {
            if matches!(b, b'[' | b'(' | b'{') {
                depth += 1;
                i += 1;
                continue;
            }
            if matches!(b, b']' | b')' | b'}') {
                depth = depth.saturating_sub(1);
                i += 1;
                continue;
            }
            if depth == 0 {
                if let Some(em) = match_edge_at(stmt, i) {
                    return Some(em);
                }
            }
        }
        i += 1;
    }
    None
}

fn match_edge_at(stmt: &str, pos: usize) -> Option<EdgeMatch> {
    let rest = &stmt[pos..];

    // 1. Inline text connectors: `-- label -->`, `-. label .->`, `== label ==>`
    for (open, close, style, arrow) in [
        ("-- ", " -->", EdgeStyle::Solid, EdgeArrow::Forward),
        ("-. ", " .->", EdgeStyle::Dotted, EdgeArrow::Forward),
        ("== ", " ==>", EdgeStyle::Thick, EdgeArrow::Forward),
        ("-- ", " ---", EdgeStyle::Solid, EdgeArrow::None),
    ] {
        if let Some(after_open) = rest.strip_prefix(open) {
            if let Some(close_rel) = after_open.find(close) {
                let label = unquote(&after_open[..close_rel]);
                return Some(EdgeMatch {
                    start: pos,
                    end: pos + open.len() + close_rel + close.len(),
                    style,
                    arrow,
                    label: (!label.is_empty()).then_some(label),
                });
            }
        }
    }

    // 2. Direct arrow tokens (longest match first) + optional `|label|` suffix
    const TOKENS: &[(&str, EdgeStyle, EdgeArrow)] = &[
        ("<-->", EdgeStyle::Solid, EdgeArrow::Both),
        ("<-.->", EdgeStyle::Dotted, EdgeArrow::Both),
        ("<==>", EdgeStyle::Thick, EdgeArrow::Both),
        ("-.->", EdgeStyle::Dotted, EdgeArrow::Forward),
        ("-.-", EdgeStyle::Dotted, EdgeArrow::None),
        ("-->", EdgeStyle::Solid, EdgeArrow::Forward),
        ("---", EdgeStyle::Solid, EdgeArrow::None),
        ("==>", EdgeStyle::Thick, EdgeArrow::Forward),
        ("===", EdgeStyle::Thick, EdgeArrow::None),
        ("~~~", EdgeStyle::Invisible, EdgeArrow::None),
    ];

    for &(tok, style, arrow) in TOKENS {
        if rest.starts_with(tok) {
            let mut end = pos + tok.len();
            let after = stmt[end..].trim_start();
            let ws_skip = stmt[end..].len() - after.len();
            let mut label = None;
            if let Some(after_pipe) = after.strip_prefix('|') {
                if let Some(close_pipe) = after_pipe.find('|') {
                    let lbl = unquote(&after_pipe[..close_pipe]);
                    if !lbl.is_empty() {
                        label = Some(lbl);
                    }
                    end += ws_skip + 1 + close_pipe + 1;
                }
            }
            return Some(EdgeMatch {
                start: pos,
                end,
                style,
                arrow,
                label,
            });
        }
    }
    None
}

fn parse_and_register_node(raw: &str, gb: &mut GraphBuilder) -> Option<usize> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip optional `:::className` styling suffix
    let trimmed = trimmed.split(":::").next().unwrap_or(trimmed).trim();

    let delim_pos = trimmed.find(['[', '(', '{']);
    let Some(idx) = delim_pos else {
        let id = trimmed.split_whitespace().next()?;
        return Some(gb.upsert_node(id, None, None));
    };

    let id = trimmed[..idx].trim();
    if id.is_empty() {
        return None;
    }
    let spec = trimmed[idx..].trim();

    const SHAPE_DELIMS: &[(&str, &str, NodeShape)] = &[
        ("([", "])", NodeShape::Stadium),
        ("[(", ")]", NodeShape::Database),
        ("[[", "]]", NodeShape::Subroutine),
        ("((", "))", NodeShape::Circle),
        ("{{", "}}", NodeShape::Diamond),
        ("[", "]", NodeShape::Rect),
        ("(", ")", NodeShape::Rounded),
        ("{", "}", NodeShape::Diamond),
    ];

    for &(open, close, shape) in SHAPE_DELIMS {
        if let Some(inner) = spec.strip_prefix(open).and_then(|s| s.strip_suffix(close)) {
            return Some(gb.upsert_node(id, Some(unquote(inner)), Some(shape)));
        }
    }

    Some(gb.upsert_node(id, None, None))
}
