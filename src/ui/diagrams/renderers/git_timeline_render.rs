//! Native TUI renderers for Mermaid `gitGraph` (multi-lane branch rails) and `timeline` diagrams.

use super::graph_render::truncate_display;
use super::RenderedDiagram;
use crate::ui::diagrams::canvas::CellRole;
use crate::ui::diagrams::ir::{GitGraphDiagram, TimelineDiagram};
use crate::ui::theme::Theme;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

#[must_use]
pub fn render_git_graph(
    gg: &GitGraphDiagram,
    theme: &Theme,
    max_width: usize,
    ascii: bool,
) -> RenderedDiagram {
    let branch_count = gg.branches.len().max(1);
    let mut out: Vec<Line<'static>> = Vec::new();

    // 1. Branch legend header row
    let mut legend_spans: Vec<Span<'static>> = vec![Span::raw("  ")];
    let dot = if ascii { "*" } else { "●" };
    for (idx, name) in gg.branches.iter().enumerate() {
        if idx > 0 {
            legend_spans.push(Span::raw("  "));
        }
        legend_spans.push(Span::styled(
            format!("{dot} {name}"),
            CellRole::ChartSeries(idx as u8)
                .style(theme)
                .add_modifier(Modifier::BOLD),
        ));
    }
    out.push(Line::from(legend_spans));

    // Track which branches have already seen at least one commit so lanes open cleanly
    let mut opened = vec![false; branch_count];
    opened[0] = true;

    let rail = if ascii { "|" } else { "│" };
    let hbar = if ascii { "-" } else { "─" };
    let commit_norm = if ascii { "o" } else { "●" };
    let commit_hi = if ascii { "@" } else { "◆" };
    let commit_merge = if ascii { "M" } else { "◎" };
    let label_budget = max_width
        .saturating_sub(branch_count * 3 + 16)
        .clamp(14, 52);

    for commit in &gg.commits {
        let lane = commit.branch.min(branch_count - 1);
        let just_branched = !opened[lane];
        opened[lane] = true;

        // If a new branch lane forks or a merge connects two lanes, emit a compact transition row
        if just_branched && lane > 0 {
            let mut fork_spans: Vec<Span<'static>> = vec![Span::raw("  ")];
            for (col, &is_open) in opened.iter().enumerate() {
                let s = CellRole::ChartSeries(col as u8).style(theme);
                if col == 0 {
                    let g = if ascii { "|-" } else { "├─" };
                    fork_spans.push(Span::styled(format!("{g}{hbar}"), s));
                } else if col < lane {
                    let g = if is_open {
                        if ascii {
                            "+--"
                        } else {
                            "┼──"
                        }
                    } else if ascii {
                        "---"
                    } else {
                        "───"
                    };
                    fork_spans.push(Span::styled(g.to_string(), s));
                } else if col == lane {
                    let g = if ascii { "+  " } else { "╮  " };
                    fork_spans.push(Span::styled(g.to_string(), s));
                } else {
                    fork_spans.push(Span::raw("   "));
                }
            }
            out.push(Line::from(fork_spans));
        }

        let mut row: Vec<Span<'static>> = vec![Span::raw("  ")];
        let merge_src = commit.merge_from.filter(|&m| m != lane && m < branch_count);

        for (col, &is_open) in opened.iter().enumerate() {
            let col_style = CellRole::ChartSeries(col as u8).style(theme);
            if col == lane {
                let glyph = if merge_src.is_some() {
                    commit_merge
                } else if commit.highlight {
                    commit_hi
                } else {
                    commit_norm
                };
                let connector = if let Some(ms) = merge_src {
                    if ms > lane {
                        format!("{hbar}{hbar}")
                    } else {
                        "  ".to_string()
                    }
                } else {
                    "  ".to_string()
                };
                row.push(Span::styled(
                    format!("{glyph}{connector}"),
                    col_style.add_modifier(Modifier::BOLD),
                ));
            } else if let Some(ms) = merge_src {
                let (lo, hi) = if lane < ms { (lane, ms) } else { (ms, lane) };
                if col == ms {
                    let g = if ms > lane {
                        if ascii {
                            "-+ "
                        } else {
                            "─╯ "
                        }
                    } else if ascii {
                        "+--"
                    } else {
                        "╰──"
                    };
                    row.push(Span::styled(g.to_string(), col_style));
                } else if col > lo && col < hi {
                    let g = if is_open {
                        if ascii {
                            "+--"
                        } else {
                            "┼──"
                        }
                    } else if ascii {
                        "---"
                    } else {
                        "───"
                    };
                    row.push(Span::styled(g.to_string(), col_style));
                } else if is_open {
                    row.push(Span::styled(format!("{rail}  "), col_style));
                } else {
                    row.push(Span::raw("   "));
                }
            } else if is_open {
                row.push(Span::styled(format!("{rail}  "), col_style));
            } else {
                row.push(Span::raw("   "));
            }
        }

        // Commit metadata: ID + branch name + optional tag badge
        let id_text = truncate_display(&commit.id, label_budget);
        row.push(Span::styled(
            id_text,
            Style::default()
                .fg(theme.text_primary)
                .add_modifier(if commit.highlight {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
        ));
        row.push(Span::styled(
            format!(" ({})", gg.branches[lane]),
            CellRole::ChartSeries(lane as u8).style(theme),
        ));
        if let Some(ref tag) = commit.tag {
            row.push(Span::styled(
                format!(" [{tag}]"),
                Style::default()
                    .fg(theme.warning)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        out.push(Line::from(row));
    }

    RenderedDiagram {
        lines: out,
        reflowed: false,
    }
}

#[must_use]
pub fn render_timeline(
    tl: &TimelineDiagram,
    theme: &Theme,
    max_width: usize,
    ascii: bool,
) -> RenderedDiagram {
    let mut out: Vec<Line<'static>> = Vec::new();
    let usable = max_width.saturating_sub(10).clamp(20, 76);

    if let Some(ref title) = tl.title {
        out.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(
                title.clone(),
                Style::default()
                    .fg(theme.text_primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
    }

    let node_ch = if ascii { "*" } else { "●" };
    let rail = if ascii { "|" } else { "│" };
    let mid_arm = if ascii { "|-" } else { "├─" };
    let end_arm = if ascii { "`-" } else { "└─" };
    let hbar = if ascii { "--" } else { "──" };

    for (sec_idx, (sec_title, periods)) in tl.sections.iter().enumerate() {
        let sec_style = CellRole::ChartSeries(sec_idx as u8)
            .style(theme)
            .add_modifier(Modifier::BOLD);
        if let Some(ref st) = sec_title {
            if !out.is_empty() {
                out.push(Line::from(String::new()));
            }
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(format!("[{st}]"), sec_style),
            ]));
        }

        for (p_idx, period) in periods.iter().enumerate() {
            let is_last_period = p_idx + 1 == periods.len();
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(format!("{node_ch}{hbar} "), sec_style),
                Span::styled(
                    truncate_display(&period.label, usable),
                    Style::default()
                        .fg(theme.text_primary)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));

            for (e_idx, ev) in period.events.iter().enumerate() {
                let arm = if e_idx + 1 == period.events.len() {
                    end_arm
                } else {
                    mid_arm
                };
                let outer_rail = if is_last_period { " " } else { rail };
                out.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(
                        format!("{outer_rail}   {arm} "),
                        Style::default().fg(theme.border),
                    ),
                    Span::styled(
                        truncate_display(ev, usable.saturating_sub(6)),
                        Style::default().fg(theme.text_primary),
                    ),
                ]));
            }
        }
    }

    RenderedDiagram {
        lines: out,
        reflowed: false,
    }
}
