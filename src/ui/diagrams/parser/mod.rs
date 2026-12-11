//! Deterministic, zero-regex Mermaid parser dispatcher.

pub mod chart;
pub mod class_er;
pub mod flowchart;
pub mod git_timeline;
pub mod sequence;

use crate::ui::diagrams::ir::DiagramIr;

/// Strips `%%` comments outside quoted strings and trims surrounding whitespace.
pub(crate) fn strip_mermaid_comment(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_double = !in_double,
            b'%' if !in_double && i + 1 < bytes.len() && bytes[i + 1] == b'%' => {
                return raw[..i].trim();
            }
            _ => {}
        }
        i += 1;
    }
    raw.trim()
}

/// Strips matching outer double or single quotes from a label token.
pub(crate) fn unquote(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1]
            .replace("<br/>", " ")
            .replace("<br>", " ")
            .trim()
            .to_string()
    } else {
        t.replace("<br/>", " ")
            .replace("<br>", " ")
            .trim()
            .to_string()
    }
}

/// Splits a line on `;` outside double quotes or bracket pairs.
pub(crate) fn split_statements(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut in_quote = false;
    let mut depth: usize = 0;
    let mut start = 0usize;

    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_quote = !in_quote,
            '[' | '(' | '{' if !in_quote => depth += 1,
            ']' | ')' | '}' if !in_quote => depth = depth.saturating_sub(1),
            ';' if !in_quote && depth == 0 => {
                let slice = line[start..idx].trim();
                if !slice.is_empty() {
                    parts.push(slice);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = line[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// Parses a Mermaid source block into a typed [`DiagramIr`], returning `None` if unsupported or empty.
#[must_use]
pub fn parse_mermaid(source: &str) -> Option<DiagramIr> {
    let clean_lines: Vec<&str> = source
        .lines()
        .map(strip_mermaid_comment)
        .filter(|l| !l.is_empty())
        .collect();
    let (&header, body) = clean_lines.split_first()?;
    let first_word = header
        .split(|c: char| c.is_whitespace() || c == ':' || c == ';')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    match first_word.as_str() {
        "flowchart" | "graph" => flowchart::parse_flowchart(header, body).map(DiagramIr::Flowchart),
        "statediagram" | "statediagram-v2" => {
            flowchart::parse_state_diagram(body).map(DiagramIr::Flowchart)
        }
        "sequencediagram" => sequence::parse_sequence(body).map(DiagramIr::Sequence),
        "classdiagram" => class_er::parse_class_diagram(body).map(DiagramIr::Compartment),
        "erdiagram" => class_er::parse_er_diagram(body).map(DiagramIr::Compartment),
        "xychart-beta" | "xychart" => chart::parse_xychart(body).map(DiagramIr::XyChart),
        "pie" => chart::parse_pie(header, body).map(DiagramIr::Pie),
        "gitgraph" => git_timeline::parse_git_graph(body).map(DiagramIr::GitGraph),
        "timeline" => git_timeline::parse_timeline(body).map(DiagramIr::Timeline),
        _ => None,
    }
}
