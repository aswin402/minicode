//! Deterministic parsers for Mermaid `xychart-beta` and `pie` data visualizations.

use super::unquote;
use crate::ui::diagrams::ir::{PieChartDiagram, XyChartDiagram};

#[must_use]
pub fn parse_xychart(lines: &[&str]) -> Option<XyChartDiagram> {
    let mut title = None;
    let mut x_labels = Vec::new();
    let mut y_label = None;
    let mut bars = Vec::new();
    let mut lines_series = Vec::new();

    for &raw in lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(trimmed, "title ") {
            title = Some(unquote(rest));
        } else if let Some(rest) = strip_prefix_ci(trimmed, "x-axis ") {
            if let Some(list) = extract_bracket_list(rest) {
                x_labels = list.into_iter().map(|s| unquote(&s)).collect();
            }
        } else if let Some(rest) = strip_prefix_ci(trimmed, "y-axis ") {
            if let Some(quoted) = extract_first_quoted(rest) {
                y_label = Some(quoted);
            } else {
                let first = rest.split_whitespace().next().unwrap_or("");
                if !first.is_empty() && first.parse::<f64>().is_err() {
                    y_label = Some(unquote(first));
                }
            }
        } else if let Some(rest) = strip_prefix_ci(trimmed, "bar ") {
            if let Some(list) = extract_bracket_list(rest) {
                bars = list
                    .iter()
                    .filter_map(|s| s.trim().parse::<f64>().ok())
                    .collect();
            }
        } else if let Some(rest) = strip_prefix_ci(trimmed, "line ") {
            if let Some(list) = extract_bracket_list(rest) {
                lines_series = list
                    .iter()
                    .filter_map(|s| s.trim().parse::<f64>().ok())
                    .collect();
            }
        }
    }

    if bars.is_empty() && lines_series.is_empty() {
        return None;
    }
    Some(XyChartDiagram {
        title,
        x_labels,
        y_label,
        bars,
        lines: lines_series,
    })
}

#[must_use]
pub fn parse_pie(header: &str, lines: &[&str]) -> Option<PieChartDiagram> {
    let mut title = None;
    if let Some(pos) = header.to_ascii_lowercase().find("title ") {
        let t = unquote(&header[pos + 6..]);
        if !t.is_empty() {
            title = Some(t);
        }
    }

    let mut slices = Vec::new();
    for &raw in lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(trimmed, "title ") {
            title = Some(unquote(rest));
            continue;
        }
        if let Some((lhs, rhs)) = trimmed.split_once(':') {
            if let Ok(val) = rhs.trim().parse::<f64>() {
                if val.is_finite() && val > 0.0 {
                    slices.push((unquote(lhs), val));
                }
            }
        }
    }

    if slices.is_empty() {
        return None;
    }
    Some(PieChartDiagram { title, slices })
}

fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let head = line.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&line[prefix.len()..])
    } else {
        None
    }
}

fn extract_bracket_list(s: &str) -> Option<Vec<String>> {
    let open = s.find('[')?;
    let close = s.rfind(']')?;
    if close <= open {
        return None;
    }
    let inner = &s[open + 1..close];
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for ch in inner.chars() {
        match ch {
            '"' => {
                in_q = !in_q;
                cur.push(ch);
            }
            ',' if !in_q => {
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    items.push(t);
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let t = cur.trim().to_string();
    if !t.is_empty() {
        items.push(t);
    }
    Some(items)
}

fn extract_first_quoted(s: &str) -> Option<String> {
    let start = s.find('"')?;
    let rest = &s[start + 1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}
