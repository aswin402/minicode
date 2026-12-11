//! Deterministic zero-regex parsers for Mermaid `gitGraph` and `timeline` diagrams.

use super::unquote;
use crate::ui::diagrams::ir::{GitCommit, GitGraphDiagram, TimelineDiagram, TimelinePeriod};
use std::collections::HashMap;

#[must_use]
pub fn parse_git_graph(lines: &[&str]) -> Option<GitGraphDiagram> {
    let mut branches = vec!["main".to_string()];
    let mut branch_map: HashMap<String, usize> = HashMap::new();
    branch_map.insert("main".to_string(), 0);
    let mut active_branch = 0usize;
    let mut commits: Vec<GitCommit> = Vec::new();
    let mut auto_id = 0usize;

    let ensure_branch = |name: &str,
                         branches: &mut Vec<String>,
                         branch_map: &mut HashMap<String, usize>|
     -> usize {
        let clean = unquote(name);
        if let Some(&idx) = branch_map.get(&clean) {
            return idx;
        }
        let idx = branches.len();
        branches.push(clean.clone());
        branch_map.insert(clean, idx);
        idx
    };

    for &raw in lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();

        if let Some(rest) = strip_prefix_ci(trimmed, "branch ") {
            let name = rest.split_whitespace().next().unwrap_or("");
            if !name.is_empty() {
                active_branch = ensure_branch(name, &mut branches, &mut branch_map);
            }
        } else if let Some(rest) =
            strip_prefix_ci(trimmed, "checkout ").or_else(|| strip_prefix_ci(trimmed, "switch "))
        {
            let name = rest.split_whitespace().next().unwrap_or("");
            if !name.is_empty() {
                active_branch = ensure_branch(name, &mut branches, &mut branch_map);
            }
        } else if let Some(rest) = strip_prefix_ci(trimmed, "merge ") {
            let src_name = rest.split_whitespace().next().unwrap_or("");
            if !src_name.is_empty() {
                let src_idx = ensure_branch(src_name, &mut branches, &mut branch_map);
                let tag = extract_kv_attr(rest, "tag");
                let custom_id = extract_kv_attr(rest, "id");
                let id = custom_id.unwrap_or_else(|| format!("merge {}", branches[src_idx]));
                commits.push(GitCommit {
                    id,
                    branch: active_branch,
                    tag,
                    merge_from: Some(src_idx),
                    highlight: false,
                });
            }
        } else if lower == "commit"
            || lower.starts_with("commit ")
            || lower.starts_with("cherry-pick ")
        {
            let is_cherry = lower.starts_with("cherry-pick ");
            auto_id += 1;
            let custom_id = extract_kv_attr(trimmed, "id");
            let tag = extract_kv_attr(trimmed, "tag");
            let commit_type = extract_kv_attr(trimmed, "type")
                .map(|s| s.to_ascii_uppercase())
                .unwrap_or_default();
            let id = match custom_id {
                Some(s) if is_cherry => format!("cherry-pick {s}"),
                Some(s) => s,
                None => format!("c{auto_id}"),
            };
            commits.push(GitCommit {
                id,
                branch: active_branch,
                tag,
                merge_from: None,
                highlight: commit_type == "HIGHLIGHT" || commit_type == "REVERSE",
            });
        }
    }

    if commits.is_empty() {
        return None;
    }
    Some(GitGraphDiagram { branches, commits })
}

#[must_use]
pub fn parse_timeline(lines: &[&str]) -> Option<TimelineDiagram> {
    let mut title = None;
    let mut sections: Vec<(Option<String>, Vec<TimelinePeriod>)> = Vec::new();

    for &raw in lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = strip_prefix_ci(trimmed, "title ") {
            title = Some(unquote(rest));
            continue;
        }
        if let Some(rest) = strip_prefix_ci(trimmed, "section ") {
            sections.push((Some(unquote(rest)), Vec::new()));
            continue;
        }
        if sections.is_empty() {
            sections.push((None, Vec::new()));
        }

        // Indented continuation event line starting with `:` attaches to previous period
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            let ev = unquote(after_colon);
            if !ev.is_empty() {
                if let Some((_, periods)) = sections.last_mut() {
                    if let Some(last_p) = periods.last_mut() {
                        last_p.events.push(ev);
                        continue;
                    }
                }
            }
        }

        let parts: Vec<String> = trimmed
            .split(':')
            .map(unquote)
            .filter(|s| !s.is_empty())
            .collect();
        if let Some((first, rest)) = parts.split_first() {
            if let Some((_, periods)) = sections.last_mut() {
                periods.push(TimelinePeriod {
                    label: first.clone(),
                    events: rest.to_vec(),
                });
            }
        }
    }

    let has_any = sections.iter().any(|(_, ps)| !ps.is_empty());
    if !has_any {
        return None;
    }
    Some(TimelineDiagram { title, sections })
}

fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let head = line.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&line[prefix.len()..])
    } else {
        None
    }
}

/// Extracts `key: "value"` or `key: VALUE` attributes from a `gitGraph` command without regex.
fn extract_kv_attr(line: &str, key: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let needle = format!("{}:", key.to_ascii_lowercase());
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let abs = search_from + rel;
        let boundary_ok = abs == 0
            || line.as_bytes()[abs - 1].is_ascii_whitespace()
            || line.as_bytes()[abs - 1] == b',';
        if boundary_ok {
            let after = line[abs + needle.len()..].trim_start();
            if let Some(rest) = after.strip_prefix('"') {
                let end = rest.find('"')?;
                return Some(rest[..end].to_string());
            }
            let tok = after.split_whitespace().next()?;
            return Some(unquote(tok));
        }
        search_from = abs + needle.len();
    }
    None
}
