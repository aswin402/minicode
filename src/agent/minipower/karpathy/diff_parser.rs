//! Deterministic linear state-machine parser for unified git diffs.
//!
//! Extracts per-file added/removed/substantive line counts and exact 1-based post-edit
//! changed line intervals from `@@ -old_s,old_n +new_s,new_n @@` hunk headers (zero regex).

use std::ops::RangeInclusive;

/// Parsed per-file diff statistics and exact 1-based post-edit changed line intervals.
#[derive(Debug, Default)]
pub(crate) struct ParsedFileDiff {
    pub path: String,
    pub added: usize,
    pub removed: usize,
    pub substantive_changes: usize,
    pub substantive_added: usize,
    pub changed_ranges: Vec<RangeInclusive<usize>>,
    pub fallback_source: String,
}

fn is_comment_or_whitespace_line(content: &str) -> bool {
    let trimmed = content.trim();
    trimmed.is_empty()
        || trimmed.starts_with("//")
        || trimmed.starts_with('#')
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with("*/")
        || trimmed.starts_with("<!--")
}

/// Parses `@@ -a,b +new_start[,new_count] @@` without regex, returning `new_start` (1-based).
fn parse_hunk_new_start(header: &str) -> Option<usize> {
    let plus_pos = header.find('+')?;
    let after_plus = &header[plus_pos + 1..];
    let digits: String = after_plus
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<usize>().ok().filter(|&n| n > 0)
}

fn push_changed_line(ranges: &mut Vec<RangeInclusive<usize>>, line: usize) {
    if let Some(last) = ranges.last_mut() {
        if line == *last.end() + 1 || line == *last.end() {
            *last = *last.start()..=line;
            return;
        }
    }
    ranges.push(line..=line);
}

#[must_use]
pub(crate) fn overlaps_changed(
    start_line: usize,
    end_line: usize,
    ranges: &[RangeInclusive<usize>],
) -> bool {
    if ranges.is_empty() {
        return false;
    }
    ranges
        .iter()
        .any(|r| start_line <= *r.end() && end_line >= *r.start())
}

/// Deterministic linear state-machine parser for unified git diffs.
#[must_use]
pub(crate) fn parse_unified_diff(unified_diff: &str) -> Vec<ParsedFileDiff> {
    let mut files: Vec<ParsedFileDiff> = Vec::new();
    let mut current_idx: Option<usize> = None;
    let mut current_new_line: usize = 1;

    for line in unified_diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let b_path = rest
                .split_whitespace()
                .nth(1)
                .map(|s| s.trim_start_matches("b/").to_string())
                .unwrap_or_default();
            if !b_path.is_empty() {
                files.push(ParsedFileDiff {
                    path: b_path,
                    ..ParsedFileDiff::default()
                });
                current_idx = Some(files.len() - 1);
                current_new_line = 1;
            } else {
                current_idx = None;
            }
            continue;
        }
        if line.starts_with("+++ ") || line.starts_with("--- ") {
            continue;
        }
        if line.starts_with("@@ ") {
            if let Some(start) = parse_hunk_new_start(line) {
                current_new_line = start;
            }
            continue;
        }
        let Some(idx) = current_idx else {
            continue;
        };
        if let Some(body) = line.strip_prefix('+') {
            let entry = &mut files[idx];
            entry.added += 1;
            push_changed_line(&mut entry.changed_ranges, current_new_line);
            current_new_line += 1;
            entry.fallback_source.push_str(body);
            entry.fallback_source.push('\n');
            if !is_comment_or_whitespace_line(body) {
                entry.substantive_changes += 1;
                entry.substantive_added += 1;
            }
        } else if let Some(body) = line.strip_prefix('-') {
            let entry = &mut files[idx];
            entry.removed += 1;
            if !is_comment_or_whitespace_line(body) {
                entry.substantive_changes += 1;
            }
        } else if let Some(body) = line.strip_prefix(' ') {
            let entry = &mut files[idx];
            current_new_line += 1;
            entry.fallback_source.push_str(body);
            entry.fallback_source.push('\n');
        }
    }

    files
}
