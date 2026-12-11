//! Specialized diagram renderers emitting themed `Ratatui` lines from typed `DiagramIr`.

pub mod chart_render;
pub mod git_timeline_render;
pub mod graph_render;
pub mod sequence_render;

use crate::ui::diagrams::ir::DiagramIr;
use crate::ui::theme::Theme;
use ratatui::text::Line;

pub struct RenderedDiagram {
    pub lines: Vec<Line<'static>>,
    pub reflowed: bool,
}

#[must_use]
pub fn render_ir(ir: &DiagramIr, theme: &Theme, max_width: usize, ascii: bool) -> RenderedDiagram {
    match ir {
        DiagramIr::Flowchart(fc) => graph_render::render_flowchart(fc, theme, max_width, ascii),
        DiagramIr::Sequence(seq) => sequence_render::render_sequence(seq, theme, max_width, ascii),
        DiagramIr::Compartment(comp) => {
            graph_render::render_compartment(comp, theme, max_width, ascii)
        }
        DiagramIr::XyChart(xy) => chart_render::render_xychart(xy, theme, max_width, ascii),
        DiagramIr::Pie(pie) => chart_render::render_pie(pie, theme, max_width, ascii),
        DiagramIr::GitGraph(gg) => {
            git_timeline_render::render_git_graph(gg, theme, max_width, ascii)
        }
        DiagramIr::Timeline(tl) => {
            git_timeline_render::render_timeline(tl, theme, max_width, ascii)
        }
    }
}
