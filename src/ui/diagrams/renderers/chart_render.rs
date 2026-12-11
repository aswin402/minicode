//! High-resolution XY Bar/Braille-Line Chart and Proportional Pie Chart TUI renderers.

use super::graph_render::truncate_display;
use super::RenderedDiagram;
use crate::ui::diagrams::canvas::{BrailleCanvas, CellRole};
use crate::ui::diagrams::ir::{PieChartDiagram, XyChartDiagram};
use crate::ui::theme::Theme;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

const BAR_BLOCKS_UNICODE: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

#[must_use]
pub fn render_xychart(
    xy: &XyChartDiagram,
    theme: &Theme,
    max_width: usize,
    ascii: bool,
) -> RenderedDiagram {
    let n = xy.bars.len().max(xy.lines.len()).max(xy.x_labels.len());
    if n == 0 {
        return RenderedDiagram {
            lines: Vec::new(),
            reflowed: false,
        };
    }

    let mut min_v = 0.0_f64;
    let mut max_v = 1.0_f64;
    for &v in xy.bars.iter().chain(xy.lines.iter()) {
        if v < min_v {
            min_v = v;
        }
        if v > max_v {
            max_v = v;
        }
    }
    let span = (max_v - min_v).max(1e-6);

    let y_tick_w = 8usize;
    let chart_h = 8usize;
    let avail_w = max_width.saturating_sub(y_tick_w + 6).max(16);
    let slot_w = (avail_w / n).clamp(3, 8);
    let plot_w = slot_w * n;

    let mut out: Vec<Line<'static>> = Vec::new();
    if let Some(ref title) = xy.title {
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
    if let Some(ref y_lbl) = xy.y_label {
        out.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(y_lbl.clone(), Style::default().fg(theme.muted)),
        ]));
    }

    // Prepare 2×4 Braille overlay canvas when a `line` series is present
    let mut braille = BrailleCanvas::new(plot_w, chart_h);
    if !xy.lines.is_empty() {
        let ph = braille.pixel_height().saturating_sub(1);
        let mut pts = Vec::with_capacity(xy.lines.len());
        for (i, &val) in xy.lines.iter().enumerate() {
            let norm = ((val - min_v) / span).clamp(0.0, 1.0);
            let px = (i * slot_w + slot_w / 2) * 2;
            let py = ph.saturating_sub((norm * ph as f64).round() as usize);
            pts.push((px, py));
        }
        for pair in pts.windows(2) {
            braille.draw_line(pair[0].0, pair[0].1, pair[1].0, pair[1].1);
        }
        if pts.len() == 1 {
            braille.set_pixel(pts[0].0, pts[0].1);
        }
    }

    let axis_char = if ascii { '|' } else { '│' };
    let bar_style = CellRole::ChartSeries(0).style(theme);
    let line_style = CellRole::ChartSeries(1).style(theme);
    let axis_style = CellRole::ChartAxis.style(theme);

    for row in 0..chart_h {
        let tick_lbl = if row == 0 {
            format_compact_num(max_v)
        } else if row == chart_h / 2 {
            format_compact_num(min_v + span * 0.5)
        } else if row == chart_h - 1 {
            format_compact_num(min_v)
        } else {
            String::new()
        };

        let mut spans = vec![
            Span::styled(
                format!("  {:>width$} ", tick_lbl, width = y_tick_w),
                Style::default().fg(theme.muted),
            ),
            Span::styled(axis_char.to_string(), axis_style),
        ];

        for col in 0..plot_w {
            let slot_idx = col / slot_w;
            let in_slot = col % slot_w;
            let b_ch = braille.cell_char(col, row, ascii);
            if b_ch != ' ' {
                spans.push(Span::styled(b_ch.to_string(), line_style));
                continue;
            }
            if let Some(&bval) = xy.bars.get(slot_idx) {
                let is_bar_col = in_slot >= 1 && in_slot < slot_w.saturating_sub(1).max(2);
                if is_bar_col {
                    let norm = ((bval - min_v) / span).clamp(0.0, 1.0);
                    let total_eighths = (norm * (chart_h * 8) as f64).round() as usize;
                    let row_from_bottom = chart_h - 1 - row;
                    let cell_base = row_from_bottom * 8;
                    if total_eighths > cell_base {
                        let fill = (total_eighths - cell_base).min(8);
                        let glyph = if ascii {
                            '#'
                        } else {
                            BAR_BLOCKS_UNICODE[fill - 1]
                        };
                        spans.push(Span::styled(glyph.to_string(), bar_style));
                        continue;
                    }
                }
            }
            spans.push(Span::raw(" "));
        }
        out.push(Line::from(spans));
    }

    // X-axis baseline
    let corner = if ascii { '+' } else { '└' };
    let hbar = if ascii { '-' } else { '─' };
    out.push(Line::from(vec![
        Span::raw(format!("  {:>width$} ", "", width = y_tick_w)),
        Span::styled(
            format!("{}{}", corner, hbar.to_string().repeat(plot_w)),
            axis_style,
        ),
    ]));

    // X-axis category labels aligned to each bar/point slot
    let mut x_row = format!("  {:>width$}  ", "", width = y_tick_w);
    for i in 0..n {
        let lbl = xy
            .x_labels
            .get(i)
            .map(|s| truncate_display(s, slot_w.saturating_sub(1).max(1)))
            .unwrap_or_else(|| format!("{}", i + 1));
        let lw = UnicodeWidthStr::width(lbl.as_str());
        let left_p = slot_w.saturating_sub(lw) / 2;
        let right_p = slot_w.saturating_sub(lw + left_p);
        x_row.push_str(&" ".repeat(left_p));
        x_row.push_str(&lbl);
        x_row.push_str(&" ".repeat(right_p));
    }
    out.push(Line::from(Span::styled(
        x_row,
        Style::default().fg(theme.text_primary),
    )));

    // Legend row when both bar and line series are present
    if !xy.bars.is_empty() && !xy.lines.is_empty() {
        let bar_icon = if ascii { "#" } else { "█" };
        let line_icon = if ascii { "*" } else { "⣿" };
        out.push(Line::from(vec![
            Span::raw(format!("  {:>width$}  ", "", width = y_tick_w)),
            Span::styled(format!("{bar_icon} bar"), bar_style),
            Span::raw("   "),
            Span::styled(format!("{line_icon} line"), line_style),
        ]));
    }

    RenderedDiagram {
        lines: out,
        reflowed: false,
    }
}

#[must_use]
pub fn render_pie(
    pie: &PieChartDiagram,
    theme: &Theme,
    max_width: usize,
    ascii: bool,
) -> RenderedDiagram {
    let total: f64 = pie.slices.iter().map(|(_, v)| *v).sum();
    if total <= 0.0 {
        return RenderedDiagram {
            lines: Vec::new(),
            reflowed: false,
        };
    }

    let mut out = Vec::new();
    if let Some(ref title) = pie.title {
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

    // 1. Full-width proportional segmented bar strip
    let strip_w = max_width.saturating_sub(8).clamp(20, 56);
    let block_ch = if ascii { "#" } else { "█" };
    let mut strip_spans: Vec<Span<'static>> = vec![Span::raw("  ")];
    let mut used = 0usize;
    for (idx, (_, val)) in pie.slices.iter().enumerate() {
        let remaining_slices = pie.slices.len() - 1 - idx;
        let w = if remaining_slices == 0 {
            strip_w.saturating_sub(used)
        } else {
            (((*val / total) * strip_w as f64).round() as usize)
                .max(1)
                .min(strip_w.saturating_sub(used + remaining_slices))
        };
        used += w;
        if w > 0 {
            strip_spans.push(Span::styled(
                block_ch.repeat(w),
                CellRole::ChartSeries(idx as u8).style(theme),
            ));
        }
    }
    out.push(Line::from(strip_spans));
    out.push(Line::from(String::new()));

    // 2. Aligned percentage legend with colored swatch bullets
    let max_lbl_w = pie
        .slices
        .iter()
        .map(|(l, _)| UnicodeWidthStr::width(l.as_str()))
        .max()
        .unwrap_or(8)
        .min(max_width.saturating_sub(24).max(10));
    let bullet = if ascii { "*" } else { "●" };

    for (idx, (label, val)) in pie.slices.iter().enumerate() {
        let pct = (*val / total) * 100.0;
        let short = truncate_display(label, max_lbl_w);
        let pad = max_lbl_w.saturating_sub(UnicodeWidthStr::width(short.as_str()));
        out.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(
                format!("{bullet} "),
                CellRole::ChartSeries(idx as u8).style(theme),
            ),
            Span::styled(
                format!("{short}{}", " ".repeat(pad)),
                Style::default().fg(theme.text_primary),
            ),
            Span::styled(
                format!("  {:>5.1}%  ({})", pct, format_compact_num(*val)),
                Style::default().fg(theme.muted),
            ),
        ]));
    }

    RenderedDiagram {
        lines: out,
        reflowed: false,
    }
}

fn format_compact_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{:.1}", v)
    }
}
