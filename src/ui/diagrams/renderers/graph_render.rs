//! Flowchart, State, Class, and ER diagram renderer using Sugiyama layout + A* orthogonal routing.

use super::RenderedDiagram;
use crate::ui::diagrams::canvas::grid::{BIT_DOWN, BIT_LEFT, BIT_RIGHT, BIT_UP};
use crate::ui::diagrams::canvas::{CardinalDir, CellRole, StyledCanvas};
use crate::ui::diagrams::ir::{
    CompartmentBox, CompartmentDiagram, EdgeArrow, EdgeStyle, FlowDirection, FlowchartDiagram,
    NodeShape,
};
use crate::ui::diagrams::layout::{compute_layered_layout, route_edges_orthogonal, NodeRect};
use crate::ui::theme::Theme;
use unicode_width::UnicodeWidthStr;

#[must_use]
pub fn render_flowchart(
    fc: &FlowchartDiagram,
    theme: &Theme,
    max_width: usize,
    ascii: bool,
) -> RenderedDiagram {
    let max_label_w = (max_width / 3).clamp(14, 28);
    let mut wrapped_labels: Vec<Vec<String>> = Vec::with_capacity(fc.nodes.len());
    let mut sizes: Vec<(usize, usize)> = Vec::with_capacity(fc.nodes.len());

    for node in &fc.nodes {
        match node.shape {
            NodeShape::StartPseudo | NodeShape::EndPseudo => {
                wrapped_labels.push(Vec::new());
                sizes.push((5, 3));
            }
            _ => {
                let lines = wrap_label(&node.label, max_label_w);
                let text_w = lines
                    .iter()
                    .map(|l| UnicodeWidthStr::width(l.as_str()))
                    .max()
                    .unwrap_or(2);
                let w = (text_w + 4).max(7);
                let h = lines.len() + 2;
                wrapped_labels.push(lines);
                sizes.push((w, h));
            }
        }
    }

    let edge_pairs: Vec<(usize, usize)> = fc.edges.iter().map(|e| (e.from, e.to)).collect();
    let has_subgraphs = fc.subgraphs.iter().any(|s| !s.node_indices.is_empty());
    let layout = compute_layered_layout(
        &sizes,
        &edge_pairs,
        fc.direction,
        max_width.saturating_sub(4),
        has_subgraphs,
    );

    let mut canvas = StyledCanvas::new(layout.canvas_width, layout.canvas_height, ascii);

    // 1. Subgraph containers first (behind nodes and edges)
    for sg in &fc.subgraphs {
        draw_subgraph_container(&mut canvas, &sg.title, &sg.node_indices, &layout.rects);
    }

    // 2. Node boxes
    for (idx, node) in fc.nodes.iter().enumerate() {
        let r = layout.rects[idx];
        canvas.draw_node_box(r.x, r.y, r.w, r.h, &wrapped_labels[idx], node.shape);
    }

    // 3. Orthogonal A* edges + junction tees + arrowheads + labels
    let routed = route_edges_orthogonal(
        &layout.rects,
        &edge_pairs,
        layout.effective_direction,
        layout.canvas_width,
        layout.canvas_height,
    );
    for re in &routed {
        let edge = &fc.edges[re.edge_index];
        if edge.style == EdgeStyle::Invisible {
            continue;
        }
        draw_routed_edge(
            &mut canvas,
            re,
            edge.style,
            edge.arrow,
            edge.label.as_deref(),
            &layout.rects,
        );
    }

    RenderedDiagram {
        lines: canvas.to_ratatui_lines(theme, "  "),
        reflowed: layout.reflowed_to_vertical,
    }
}

#[must_use]
pub fn render_compartment(
    comp: &CompartmentDiagram,
    theme: &Theme,
    max_width: usize,
    ascii: bool,
) -> RenderedDiagram {
    let max_inner_w = (max_width / 2).clamp(18, 36);
    let mut sizes = Vec::with_capacity(comp.boxes.len());

    for b in &comp.boxes {
        let title_w = UnicodeWidthStr::width(b.title.as_str());
        let field_w = b
            .fields
            .iter()
            .map(|f| UnicodeWidthStr::width(f.as_str()).min(max_inner_w))
            .max()
            .unwrap_or(0);
        let method_w = b
            .methods
            .iter()
            .map(|m| UnicodeWidthStr::width(m.as_str()).min(max_inner_w))
            .max()
            .unwrap_or(0);
        let inner_w = title_w.max(field_w).max(method_w).clamp(10, max_inner_w);
        let w = inner_w + 4;
        // Top border + title + bottom border + optional compartments with divider rows
        let mut h = 3usize;
        if !b.fields.is_empty() {
            h += 1 + b.fields.len();
        }
        if !b.methods.is_empty() {
            h += 1 + b.methods.len();
        }
        sizes.push((w, h));
    }

    let edge_pairs: Vec<(usize, usize)> = comp.relations.iter().map(|r| (r.from, r.to)).collect();
    let layout = compute_layered_layout(
        &sizes,
        &edge_pairs,
        FlowDirection::TopDown,
        max_width.saturating_sub(4),
        false,
    );

    let mut canvas = StyledCanvas::new(layout.canvas_width, layout.canvas_height, ascii);

    for (idx, b) in comp.boxes.iter().enumerate() {
        draw_compartment_box(&mut canvas, layout.rects[idx], b, max_inner_w);
    }

    let routed = route_edges_orthogonal(
        &layout.rects,
        &edge_pairs,
        layout.effective_direction,
        layout.canvas_width,
        layout.canvas_height,
    );
    for re in &routed {
        let rel = &comp.relations[re.edge_index];
        draw_routed_edge(
            &mut canvas,
            re,
            rel.style,
            rel.arrow,
            rel.label.as_deref(),
            &layout.rects,
        );
    }

    RenderedDiagram {
        lines: canvas.to_ratatui_lines(theme, "  "),
        reflowed: layout.reflowed_to_vertical,
    }
}

fn draw_compartment_box(
    canvas: &mut StyledCanvas,
    r: NodeRect,
    b: &CompartmentBox,
    max_inner_w: usize,
) {
    canvas.draw_frame(r.x, r.y, r.w, r.h, CellRole::NodeBorder);
    let inner_w = r.w.saturating_sub(2);
    let title = truncate_display(&b.title, inner_w);
    let t_pad = inner_w.saturating_sub(UnicodeWidthStr::width(title.as_str())) / 2;
    canvas.put_text(r.x + 1 + t_pad, r.y + 1, &title, CellRole::NodeLabel);

    let mut cy = r.y + 2;
    if !b.fields.is_empty() {
        canvas.draw_ortho_segment(r.x, cy, r.right(), cy, false, CellRole::NodeBorder);
        cy += 1;
        for f in &b.fields {
            let line = truncate_display(f, max_inner_w.min(inner_w.saturating_sub(2)));
            canvas.put_text(r.x + 2, cy, &line, CellRole::NodeDatabase);
            cy += 1;
        }
    }
    if !b.methods.is_empty() {
        canvas.draw_ortho_segment(r.x, cy, r.right(), cy, false, CellRole::NodeBorder);
        cy += 1;
        for m in &b.methods {
            let line = truncate_display(m, max_inner_w.min(inner_w.saturating_sub(2)));
            canvas.put_text(r.x + 2, cy, &line, CellRole::Muted);
            cy += 1;
        }
    }
}

fn draw_subgraph_container(
    canvas: &mut StyledCanvas,
    title: &str,
    members: &[usize],
    rects: &[NodeRect],
) {
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0usize;
    let mut max_y = 0usize;

    for &idx in members {
        if let Some(r) = rects.get(idx) {
            min_x = min_x.min(r.x);
            min_y = min_y.min(r.y);
            max_x = max_x.max(r.right());
            max_y = max_y.max(r.bottom());
        }
    }
    if min_x == usize::MAX {
        return;
    }

    let sx = min_x.saturating_sub(2);
    let sy = min_y.saturating_sub(2);
    let ex = (max_x + 2).min(canvas.width().saturating_sub(1));
    let ey = (max_y + 1).min(canvas.height().saturating_sub(1));
    let w = ex.saturating_sub(sx) + 1;
    let h = ey.saturating_sub(sy) + 1;
    canvas.draw_frame(sx, sy, w, h, CellRole::SubgraphBorder);

    if !title.is_empty() && w > 6 {
        let lbl = format!(" {} ", truncate_display(title, w.saturating_sub(4)));
        canvas.put_text(sx + 2, sy, &lbl, CellRole::SubgraphTitle);
    }
}

fn draw_routed_edge(
    canvas: &mut StyledCanvas,
    re: &crate::ui::diagrams::layout::RoutedEdge,
    style: EdgeStyle,
    arrow: EdgeArrow,
    label: Option<&str>,
    rects: &[NodeRect],
) {
    let dotted = style == EdgeStyle::Dotted;
    let line_role = match style {
        EdgeStyle::Thick => CellRole::NodeAccent,
        _ => CellRole::EdgeLine,
    };

    // Merge clean junction tee into the source box border
    let exit_bit = match re.start_dir {
        CardinalDir::Up => BIT_UP,
        CardinalDir::Right => BIT_RIGHT,
        CardinalDir::Down => BIT_DOWN,
        CardinalDir::Left => BIT_LEFT,
    };
    canvas.merge_bits(
        re.source_port.0,
        re.source_port.1,
        exit_bit,
        dotted,
        line_role,
    );

    for pair in re.points.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        canvas.draw_ortho_segment(x0, y0, x1, y1, dotted, line_role);
    }

    // Also link source_port directly to first waypoint so there's zero gap
    if let Some(&(fx, fy)) = re.points.first() {
        canvas.draw_ortho_segment(
            re.source_port.0,
            re.source_port.1,
            fx,
            fy,
            dotted,
            line_role,
        );
    }

    // Place directional arrowheads cleanly
    match arrow {
        EdgeArrow::Forward => {
            canvas.put_arrow(
                re.target_arrow_pos.0,
                re.target_arrow_pos.1,
                re.end_dir,
                CellRole::EdgeArrow,
            );
        }
        EdgeArrow::Both => {
            canvas.put_arrow(
                re.target_arrow_pos.0,
                re.target_arrow_pos.1,
                re.end_dir,
                CellRole::EdgeArrow,
            );
            if let Some(&(sx, sy)) = re.points.first() {
                let rev = match re.start_dir {
                    CardinalDir::Up => CardinalDir::Down,
                    CardinalDir::Down => CardinalDir::Up,
                    CardinalDir::Left => CardinalDir::Right,
                    CardinalDir::Right => CardinalDir::Left,
                };
                canvas.put_arrow(sx, sy, rev, CellRole::EdgeArrow);
            }
        }
        EdgeArrow::None => {}
    }

    // Place centered edge label along midpoint of path if it doesn't collide with any node box
    if let Some(lbl) = label.filter(|l| !l.trim().is_empty()) {
        if let Some(&(mx, my)) = re.points.get(re.points.len() / 2) {
            let short = truncate_display(lbl.trim(), 20);
            let lw = UnicodeWidthStr::width(short.as_str());
            let start_x = mx.saturating_sub(lw / 2);
            let collides = rects.iter().any(|r| {
                my >= r.y && my <= r.bottom() && start_x <= r.right() && start_x + lw >= r.x
            });
            if !collides {
                canvas.put_text(start_x, my, &short, CellRole::EdgeLabel);
            }
        }
    }
}

pub(crate) fn wrap_label(label: &str, max_w: usize) -> Vec<String> {
    let clean = label.trim();
    if clean.is_empty() {
        return vec![String::new()];
    }
    if UnicodeWidthStr::width(clean) <= max_w {
        return vec![clean.to_string()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in clean.split_whitespace() {
        let word_w = UnicodeWidthStr::width(word);
        let cur_w = UnicodeWidthStr::width(current.as_str());
        if cur_w == 0 {
            current.push_str(&truncate_display(word, max_w));
        } else if cur_w + 1 + word_w <= max_w {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(&truncate_display(word, max_w));
            if lines.len() >= 3 {
                break;
            }
        }
    }
    if !current.is_empty() && lines.len() < 4 {
        lines.push(current);
    }
    lines
}

pub(crate) fn truncate_display(s: &str, max_w: usize) -> String {
    if UnicodeWidthStr::width(s) <= max_w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0usize;
    let budget = max_w.saturating_sub(1);
    for ch in s.chars() {
        let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
        if used + cw > budget {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push('…');
    out
}
