//! Chronological lane renderer for Mermaid `sequenceDiagram`.

use super::graph_render::truncate_display;
use super::RenderedDiagram;
use crate::ui::diagrams::canvas::{CardinalDir, CellRole, StyledCanvas};
use crate::ui::diagrams::ir::{NodeShape, SeqArrowKind, SeqStep, SequenceDiagram};
use crate::ui::theme::Theme;
use unicode_width::UnicodeWidthStr;

#[must_use]
pub fn render_sequence(
    seq: &SequenceDiagram,
    theme: &Theme,
    max_width: usize,
    ascii: bool,
) -> RenderedDiagram {
    let p_count = seq.participants.len();
    if p_count == 0 {
        return RenderedDiagram {
            lines: Vec::new(),
            reflowed: false,
        };
    }

    let usable_w = max_width.saturating_sub(4).max(32);
    let max_box_w = (usable_w / p_count).clamp(9, 22);

    // 1. Measure participant boxes and horizontal center X coordinates
    let mut box_widths = Vec::with_capacity(p_count);
    let mut labels = Vec::with_capacity(p_count);
    for (_, disp) in &seq.participants {
        let short = truncate_display(disp, max_box_w.saturating_sub(4));
        let w = (UnicodeWidthStr::width(short.as_str()) + 4).clamp(7, max_box_w);
        box_widths.push(w);
        labels.push(short);
    }

    let min_gap = if p_count > 1 {
        let sum_boxes: usize = box_widths.iter().sum();
        let spare = usable_w.saturating_sub(sum_boxes + 4);
        (spare / (p_count - 1)).clamp(4, 14)
    } else {
        4
    };

    let mut box_xs = Vec::with_capacity(p_count);
    let mut centers = Vec::with_capacity(p_count);
    let mut cur_x = 2usize;
    for &w in &box_widths {
        box_xs.push(cur_x);
        centers.push(cur_x + w / 2);
        cur_x += w + min_gap;
    }
    let canvas_w = cur_x.saturating_sub(min_gap) + 8;

    // 2. Pre-calculate vertical height across steps
    let mut total_h = 4usize; // top header boxes (3) + 1 breathing row
    for step in &seq.steps {
        total_h += match step {
            SeqStep::Message { from, to, .. } => {
                if from == to {
                    4
                } else {
                    3
                }
            }
            SeqStep::Note { .. } => 3,
            SeqStep::BlockStart { .. } | SeqStep::BlockElse { .. } => 2,
            SeqStep::BlockEnd => 2,
        };
    }
    let mirror_footer = total_h >= 16;
    if mirror_footer {
        total_h += 4;
    } else {
        total_h += 1;
    }

    let mut canvas = StyledCanvas::new(canvas_w, total_h, ascii);

    // 3. Draw vertical lifelines first so arrows/notes/headers layer cleanly over them
    let lifeline_start_y = 3usize;
    let lifeline_end_y = if mirror_footer {
        total_h.saturating_sub(4)
    } else {
        total_h.saturating_sub(1)
    };
    for &cx in &centers {
        canvas.draw_ortho_segment(
            cx,
            lifeline_start_y,
            cx,
            lifeline_end_y,
            true,
            CellRole::Muted,
        );
    }

    // 4. Draw participant header boxes (and footer mirrors on tall diagrams)
    for i in 0..p_count {
        canvas.draw_node_box(
            box_xs[i],
            0,
            box_widths[i],
            3,
            std::slice::from_ref(&labels[i]),
            NodeShape::Rounded,
        );
        if mirror_footer {
            canvas.draw_node_box(
                box_xs[i],
                total_h - 3,
                box_widths[i],
                3,
                std::slice::from_ref(&labels[i]),
                NodeShape::Rounded,
            );
        }
    }

    // 5. Render steps chronologically
    let mut cur_y = 4usize;
    let mut block_stack: Vec<(usize, usize)> = Vec::new(); // (start_y, indent_level)

    for step in &seq.steps {
        match step {
            SeqStep::Message {
                from,
                to,
                text,
                arrow,
            } => {
                let dotted = matches!(arrow, SeqArrowKind::DashedArrow | SeqArrowKind::DashedLine);
                let has_head =
                    matches!(arrow, SeqArrowKind::SolidArrow | SeqArrowKind::DashedArrow);
                let x_from = centers[*from];
                let x_to = centers[*to];

                if from == to {
                    // Self-call loop extending cleanly to the right of lifeline
                    let loop_x = (x_from + 6).min(canvas_w.saturating_sub(2));
                    if !text.is_empty() {
                        let lbl = truncate_display(text, canvas_w.saturating_sub(x_from + 3));
                        canvas.put_text(x_from + 2, cur_y, &lbl, CellRole::EdgeLabel);
                    }
                    canvas.draw_ortho_segment(
                        x_from,
                        cur_y + 1,
                        loop_x,
                        cur_y + 1,
                        dotted,
                        CellRole::EdgeLine,
                    );
                    canvas.draw_ortho_segment(
                        loop_x,
                        cur_y + 1,
                        loop_x,
                        cur_y + 2,
                        dotted,
                        CellRole::EdgeLine,
                    );
                    canvas.draw_ortho_segment(
                        x_from + 1,
                        cur_y + 2,
                        loop_x,
                        cur_y + 2,
                        dotted,
                        CellRole::EdgeLine,
                    );
                    if has_head {
                        canvas.put_arrow(
                            x_from + 1,
                            cur_y + 2,
                            CardinalDir::Left,
                            CellRole::EdgeArrow,
                        );
                    }
                    cur_y += 4;
                } else {
                    let (lo, hi) = if x_from < x_to {
                        (x_from, x_to)
                    } else {
                        (x_to, x_from)
                    };
                    let span_w = hi.saturating_sub(lo);
                    if !text.is_empty() && span_w > 2 {
                        let lbl = truncate_display(text, span_w.saturating_sub(2));
                        let lw = UnicodeWidthStr::width(lbl.as_str());
                        let lx = lo + 1 + span_w.saturating_sub(lw + 2) / 2;
                        canvas.put_text(lx, cur_y, &lbl, CellRole::EdgeLabel);
                    }
                    let arrow_y = cur_y + 1;
                    canvas.draw_ortho_segment(lo, arrow_y, hi, arrow_y, dotted, CellRole::EdgeLine);
                    if has_head {
                        if x_from < x_to {
                            canvas.put_arrow(
                                hi.saturating_sub(1),
                                arrow_y,
                                CardinalDir::Right,
                                CellRole::EdgeArrow,
                            );
                        } else {
                            canvas.put_arrow(
                                lo + 1,
                                arrow_y,
                                CardinalDir::Left,
                                CellRole::EdgeArrow,
                            );
                        }
                    }
                    cur_y += 3;
                }
            }
            SeqStep::Note { over, text } => {
                let lo_x = over
                    .iter()
                    .filter_map(|&i| centers.get(i).copied())
                    .min()
                    .unwrap_or(2);
                let hi_x = over
                    .iter()
                    .filter_map(|&i| centers.get(i).copied())
                    .max()
                    .unwrap_or(lo_x);
                let mid = (lo_x + hi_x) / 2;
                let short = truncate_display(text, canvas_w.saturating_sub(6).min(36));
                let nw = UnicodeWidthStr::width(short.as_str()) + 4;
                let nx = mid
                    .saturating_sub(nw / 2)
                    .max(1)
                    .min(canvas_w.saturating_sub(nw));
                canvas.draw_node_box(nx, cur_y, nw, 3, &[short], NodeShape::Diamond);
                cur_y += 3;
            }
            SeqStep::BlockStart { kind, label } => {
                let depth = block_stack.len();
                let bx = depth.min(2);
                let bw = canvas_w.saturating_sub(bx * 2 + 2);
                let header = if label.is_empty() {
                    format!(" [{}] ", kind)
                } else {
                    format!(
                        " [{}] {} ",
                        kind,
                        truncate_display(label, bw.saturating_sub(12))
                    )
                };
                canvas.draw_ortho_segment(
                    bx,
                    cur_y,
                    bx + bw.saturating_sub(1),
                    cur_y,
                    true,
                    CellRole::SubgraphBorder,
                );
                canvas.put_text(bx + 2, cur_y, &header, CellRole::SubgraphTitle);
                block_stack.push((cur_y, bx));
                cur_y += 2;
            }
            SeqStep::BlockElse { label } => {
                let bx = block_stack.last().map_or(0, |&(_, x)| x);
                let bw = canvas_w.saturating_sub(bx * 2 + 2);
                canvas.draw_ortho_segment(
                    bx,
                    cur_y,
                    bx + bw.saturating_sub(1),
                    cur_y,
                    true,
                    CellRole::SubgraphBorder,
                );
                let tag = if label.is_empty() {
                    " [else] ".to_string()
                } else {
                    format!(
                        " [else] {} ",
                        truncate_display(label, bw.saturating_sub(12))
                    )
                };
                canvas.put_text(bx + 2, cur_y, &tag, CellRole::SubgraphTitle);
                cur_y += 2;
            }
            SeqStep::BlockEnd => {
                if let Some((start_y, bx)) = block_stack.pop() {
                    let bw = canvas_w.saturating_sub(bx * 2 + 2);
                    let ex = bx + bw.saturating_sub(1);
                    canvas.draw_ortho_segment(
                        bx,
                        start_y,
                        bx,
                        cur_y,
                        true,
                        CellRole::SubgraphBorder,
                    );
                    canvas.draw_ortho_segment(
                        ex,
                        start_y,
                        ex,
                        cur_y,
                        true,
                        CellRole::SubgraphBorder,
                    );
                    canvas.draw_ortho_segment(bx, cur_y, ex, cur_y, true, CellRole::SubgraphBorder);
                }
                cur_y += 2;
            }
        }
    }

    RenderedDiagram {
        lines: canvas.to_ratatui_lines(theme, "  "),
        reflowed: false,
    }
}
