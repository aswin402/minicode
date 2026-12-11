//! Deterministic parsers for Mermaid `classDiagram` and `erDiagram` into unified `CompartmentDiagram` IR.

use super::unquote;
use crate::ui::diagrams::ir::{
    BoxRelation, CompartmentBox, CompartmentDiagram, EdgeArrow, EdgeStyle,
};
use std::collections::HashMap;

struct CompartmentBuilder {
    boxes: Vec<CompartmentBox>,
    id_map: HashMap<String, usize>,
    relations: Vec<BoxRelation>,
}

impl CompartmentBuilder {
    fn new() -> Self {
        Self {
            boxes: Vec::new(),
            id_map: HashMap::new(),
            relations: Vec::new(),
        }
    }

    fn ensure_box(&mut self, id: &str) -> usize {
        let clean = unquote(id);
        if let Some(&idx) = self.id_map.get(&clean) {
            return idx;
        }
        let idx = self.boxes.len();
        self.boxes.push(CompartmentBox {
            id: clean.clone(),
            title: clean.clone(),
            fields: Vec::new(),
            methods: Vec::new(),
        });
        self.id_map.insert(clean, idx);
        idx
    }
}

#[must_use]
pub fn parse_class_diagram(lines: &[&str]) -> Option<CompartmentDiagram> {
    let mut cb = CompartmentBuilder::new();
    let mut active_box: Option<usize> = None;

    for &raw in lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.to_ascii_lowercase().starts_with("direction ") {
            continue;
        }

        if let Some(b_idx) = active_box {
            if trimmed == "}" {
                active_box = None;
                continue;
            }
            push_class_member(&mut cb.boxes[b_idx], trimmed);
            continue;
        }

        if let Some(rest) = strip_prefix_ci(trimmed, "class ") {
            let name_part = rest.trim_end_matches('{').trim();
            let name = name_part.split_whitespace().next().unwrap_or(name_part);
            if !name.is_empty() {
                let idx = cb.ensure_box(name);
                if trimmed.ends_with('{') {
                    active_box = Some(idx);
                }
            }
            continue;
        }

        if let Some((lhs, style, arrow, rhs, label)) = parse_class_relation(trimmed) {
            let from = cb.ensure_box(lhs);
            let to = cb.ensure_box(rhs);
            cb.relations.push(BoxRelation {
                from,
                to,
                label,
                style,
                arrow,
            });
            continue;
        }

        // Single-line member syntax: `ClassName : +method()`
        if let Some((cls, member)) = trimmed.split_once(':') {
            let cname = cls.trim();
            if !cname.is_empty() && !cname.contains(' ') {
                let idx = cb.ensure_box(cname);
                push_class_member(&mut cb.boxes[idx], member.trim());
            }
        }
    }

    if cb.boxes.is_empty() {
        return None;
    }
    Some(CompartmentDiagram {
        kind_label: "class",
        boxes: cb.boxes,
        relations: cb.relations,
    })
}

#[must_use]
pub fn parse_er_diagram(lines: &[&str]) -> Option<CompartmentDiagram> {
    let mut cb = CompartmentBuilder::new();
    let mut active_entity: Option<usize> = None;

    for &raw in lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(e_idx) = active_entity {
            if trimmed == "}" {
                active_entity = None;
                continue;
            }
            // Compact attribute line: `string email UK "comment"` -> `email: string [UK]`
            let tokens: Vec<&str> = trimmed.split_whitespace().collect();
            let formatted = match tokens.as_slice() {
                [ty, name, key, ..] if !key.starts_with('"') => format!("{name}: {ty} [{key}]"),
                [ty, name, ..] => format!("{name}: {ty}"),
                _ => trimmed.to_string(),
            };
            cb.boxes[e_idx].fields.push(formatted);
            continue;
        }

        if let Some(head) = trimmed.strip_suffix('{') {
            let entity = head.trim();
            if !entity.is_empty() {
                let idx = cb.ensure_box(entity);
                active_entity = Some(idx);
            }
            continue;
        }

        if let Some((lhs, style, rhs, label)) = parse_er_relation(trimmed) {
            let from = cb.ensure_box(lhs);
            let to = cb.ensure_box(rhs);
            cb.relations.push(BoxRelation {
                from,
                to,
                label,
                style,
                arrow: EdgeArrow::None,
            });
        }
    }

    if cb.boxes.is_empty() {
        return None;
    }
    Some(CompartmentDiagram {
        kind_label: "er",
        boxes: cb.boxes,
        relations: cb.relations,
    })
}

fn push_class_member(b: &mut CompartmentBox, member: &str) {
    let clean = member.trim();
    if clean.is_empty() {
        return;
    }
    if clean.contains('(') && clean.contains(')') {
        b.methods.push(clean.to_string());
    } else {
        b.fields.push(clean.to_string());
    }
}

fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let head = line.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&line[prefix.len()..])
    } else {
        None
    }
}

fn parse_class_relation(line: &str) -> Option<(&str, EdgeStyle, EdgeArrow, &str, Option<String>)> {
    let (expr, lbl) = line
        .split_once(':')
        .map_or((line, None), |(l, r)| (l.trim(), Some(unquote(r))));

    const OPS: &[(&str, EdgeStyle, EdgeArrow, bool)] = &[
        ("<|--", EdgeStyle::Solid, EdgeArrow::Forward, true),
        ("--|>", EdgeStyle::Solid, EdgeArrow::Forward, false),
        ("<|..", EdgeStyle::Dotted, EdgeArrow::Forward, true),
        ("..|>", EdgeStyle::Dotted, EdgeArrow::Forward, false),
        ("*--", EdgeStyle::Solid, EdgeArrow::Forward, false),
        ("--*", EdgeStyle::Solid, EdgeArrow::Forward, true),
        ("o--", EdgeStyle::Solid, EdgeArrow::Forward, false),
        ("--o", EdgeStyle::Solid, EdgeArrow::Forward, true),
        ("-->", EdgeStyle::Solid, EdgeArrow::Forward, false),
        ("<--", EdgeStyle::Solid, EdgeArrow::Forward, true),
        ("..>", EdgeStyle::Dotted, EdgeArrow::Forward, false),
        ("<..", EdgeStyle::Dotted, EdgeArrow::Forward, true),
        ("--", EdgeStyle::Solid, EdgeArrow::None, false),
        ("..", EdgeStyle::Dotted, EdgeArrow::None, false),
    ];

    for &(op, style, arrow, reverse) in OPS {
        if let Some(pos) = expr.find(op) {
            let left_raw = expr[..pos].trim();
            let right_raw = expr[pos + op.len()..].trim();
            let lhs = left_raw.split_whitespace().next()?;
            let rhs = right_raw.split_whitespace().last()?;
            let clean_lbl = lbl.filter(|s| !s.is_empty());
            return if reverse {
                Some((rhs, style, arrow, lhs, clean_lbl))
            } else {
                Some((lhs, style, arrow, rhs, clean_lbl))
            };
        }
    }
    None
}

/// Structurally parses ER crow's-foot relations (`ENTITY1 <card>--<card> ENTITY2 : label`)
/// without enumerating all cardinality combinations.
fn parse_er_relation(line: &str) -> Option<(&str, EdgeStyle, &str, Option<String>)> {
    let (expr, lbl) = line
        .split_once(':')
        .map_or((line, None), |(l, r)| (l.trim(), Some(unquote(r))));
    let tokens: Vec<&str> = expr.split_whitespace().collect();
    if tokens.len() < 3 {
        return None;
    }
    let rel_tok = tokens[1];
    let style = if rel_tok.contains("--") {
        EdgeStyle::Solid
    } else if rel_tok.contains("..") {
        EdgeStyle::Dotted
    } else {
        return None;
    };
    let is_er_glyph = |c: char| matches!(c, '|' | 'o' | '{' | '}' | '-' | '.');
    if !rel_tok.chars().all(is_er_glyph) {
        return None;
    }
    let lhs = tokens[0];
    let rhs = tokens[2];
    let card_lbl = match lbl.filter(|s| !s.is_empty()) {
        Some(text) => Some(format!("{rel_tok} {text}")),
        None => Some(rel_tok.to_string()),
    };
    Some((lhs, style, rhs, card_lbl))
}
