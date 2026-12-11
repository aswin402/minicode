//! Deterministic parser for Mermaid `sequenceDiagram`.

use super::unquote;
use crate::ui::diagrams::ir::{SeqArrowKind, SeqStep, SequenceDiagram};
use std::collections::HashMap;

struct SeqBuilder {
    participants: Vec<(String, String)>,
    id_map: HashMap<String, usize>,
    steps: Vec<SeqStep>,
}

impl SeqBuilder {
    fn new() -> Self {
        Self {
            participants: Vec::new(),
            id_map: HashMap::new(),
            steps: Vec::new(),
        }
    }

    fn ensure_participant(&mut self, id: &str, display: Option<String>) -> usize {
        let key = id.trim().to_string();
        if let Some(&idx) = self.id_map.get(&key) {
            if let Some(lbl) = display {
                if !lbl.is_empty() {
                    self.participants[idx].1 = lbl;
                }
            }
            return idx;
        }
        let idx = self.participants.len();
        let label = display
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| key.clone());
        self.participants.push((key.clone(), label));
        self.id_map.insert(key, idx);
        idx
    }
}

#[must_use]
pub fn parse_sequence(lines: &[&str]) -> Option<SequenceDiagram> {
    let mut sb = SeqBuilder::new();

    for &raw in lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();

        if lower == "autonumber"
            || lower.starts_with("activate ")
            || lower.starts_with("deactivate ")
            || lower.starts_with("title ")
        {
            continue;
        }

        // Participant / Actor declarations: `participant A as Alice`
        if let Some(rest) =
            strip_prefix_ci(trimmed, "participant ").or_else(|| strip_prefix_ci(trimmed, "actor "))
        {
            if let Some((id, label)) = split_as_alias(rest) {
                sb.ensure_participant(id, Some(unquote(label)));
            } else {
                sb.ensure_participant(rest, None);
            }
            continue;
        }

        // Control blocks (`loop`, `alt`, `opt`, `par`, `critical`, `rect`, `else`, `end`)
        if lower == "end" {
            sb.steps.push(SeqStep::BlockEnd);
            continue;
        }
        if let Some(rest) = strip_prefix_ci(trimmed, "else") {
            sb.steps.push(SeqStep::BlockElse {
                label: rest.trim().to_string(),
            });
            continue;
        }
        if let Some((kind, label)) = parse_block_start(trimmed) {
            sb.steps.push(SeqStep::BlockStart {
                kind: kind.to_string(),
                label: label.to_string(),
            });
            continue;
        }

        // Notes: `Note over A,B: text` or `Note right of A: text`
        if let Some(rest) = strip_prefix_ci(trimmed, "note ") {
            if let Some((target_part, note_text)) = rest.split_once(':') {
                let target_clean = target_part
                    .trim()
                    .strip_prefix("over ")
                    .or_else(|| target_part.trim().strip_prefix("right of "))
                    .or_else(|| target_part.trim().strip_prefix("left of "))
                    .unwrap_or(target_part.trim());
                let over: Vec<usize> = target_clean
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|id| sb.ensure_participant(id, None))
                    .collect();
                if !over.is_empty() {
                    sb.steps.push(SeqStep::Note {
                        over,
                        text: unquote(note_text),
                    });
                }
            }
            continue;
        }

        // Message arrows: `Alice->>Bob: Hello`
        if let Some((from_raw, arrow, to_raw, text)) = parse_seq_message(trimmed) {
            let from = sb.ensure_participant(from_raw, None);
            let to = sb.ensure_participant(to_raw, None);
            sb.steps.push(SeqStep::Message {
                from,
                to,
                text,
                arrow,
            });
        }
    }

    if sb.participants.is_empty() {
        return None;
    }
    Some(SequenceDiagram {
        participants: sb.participants,
        steps: sb.steps,
    })
}

fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let head = line.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&line[prefix.len()..])
    } else {
        None
    }
}

fn split_as_alias(rest: &str) -> Option<(&str, &str)> {
    let lower = rest.to_ascii_lowercase();
    let pos = lower.rfind(" as ")?;
    Some((rest[..pos].trim(), rest[pos + 4..].trim()))
}

fn parse_block_start(line: &str) -> Option<(&'static str, &str)> {
    for (kw, canonical) in [
        ("loop", "loop"),
        ("alt", "alt"),
        ("opt", "opt"),
        ("par", "par"),
        ("critical", "critical"),
        ("break", "break"),
    ] {
        if let Some(rest) = strip_prefix_ci(line, kw) {
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                return Some((canonical, rest.trim()));
            }
        }
    }
    None
}

fn parse_seq_message(line: &str) -> Option<(&str, SeqArrowKind, &str, String)> {
    let (route_part, text_part) = line
        .split_once(':')
        .map_or((line, ""), |(l, r)| (l.trim(), r.trim()));

    const ARROWS: &[(&str, SeqArrowKind)] = &[
        ("-->>", SeqArrowKind::DashedArrow),
        ("->>", SeqArrowKind::SolidArrow),
        ("--x", SeqArrowKind::DashedArrow),
        ("-x", SeqArrowKind::SolidArrow),
        ("--)", SeqArrowKind::DashedArrow),
        ("-)", SeqArrowKind::SolidArrow),
        ("-->", SeqArrowKind::DashedLine),
        ("->", SeqArrowKind::SolidLine),
    ];

    for &(tok, kind) in ARROWS {
        if let Some(pos) = route_part.find(tok) {
            let from = route_part[..pos].trim();
            let to_raw = route_part[pos + tok.len()..].trim();
            // Strip optional Mermaid activation `+` / `-` markers (`A->>+B`)
            let to = to_raw.trim_start_matches(['+', '-']).trim();
            if !from.is_empty() && !to.is_empty() {
                return Some((from, kind, to, unquote(text_part)));
            }
        }
    }
    None
}
