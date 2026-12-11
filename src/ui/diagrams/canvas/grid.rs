//! 2D Character-Cell Canvas with 4-bit Directional Connectivity Bitmask Junctions.
//!
//! Instead of brittle `if/else` corner matching, every cell stores a 4-bit connectivity
//! bitmask (`UP=1 | RIGHT=2 | DOWN=4 | LEFT=8`) resolved through an exact 16-entry
//! Unicode / ASCII junction table (`─ │ ╭ ╮ ╰ ╯ ├ ┤ ┬ ┴ ┼`).

use crate::ui::diagrams::ir::NodeShape;
use crate::ui::theme::Theme;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

pub const BIT_UP: u8 = 0b0001;
pub const BIT_RIGHT: u8 = 0b0010;
pub const BIT_DOWN: u8 = 0b0100;
pub const BIT_LEFT: u8 = 0b1000;

/// Exact 16-entry lookup table mapping `UP(1)|RIGHT(2)|DOWN(4)|LEFT(8)` to rounded Unicode box glyphs.
const UNICODE_JUNCTIONS: [char; 16] = [
    ' ', '╵', '╶', '╰', '╷', '│', '╭', '├', '╴', '╯', '─', '┴', '╮', '┤', '┬', '┼',
];

/// Pure-ASCII 16-entry lookup table for `OutputStyle::Ascii`.
const ASCII_JUNCTIONS: [char; 16] = [
    ' ', '|', '-', '+', '|', '|', '+', '+', '-', '+', '-', '+', '+', '+', '+', '+',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardinalDir {
    Up,
    Right,
    Down,
    Left,
}

impl CardinalDir {
    #[must_use]
    pub const fn arrow_glyph(self, ascii: bool) -> char {
        if ascii {
            match self {
                Self::Up => '^',
                Self::Right => '>',
                Self::Down => 'v',
                Self::Left => '<',
            }
        } else {
            match self {
                Self::Up => '▲',
                Self::Right => '▶',
                Self::Down => '▼',
                Self::Left => '◀',
            }
        }
    }
}

/// Semantic visual role mapped dynamically to `Theme` colors at emission time (zero hardcoded hex).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CellRole {
    #[default]
    Empty,
    NodeBorder,
    NodeAccent,
    NodeDecision,
    NodeDatabase,
    NodeLabel,
    SubgraphBorder,
    SubgraphTitle,
    EdgeLine,
    EdgeArrow,
    EdgeLabel,
    ChartAxis,
    ChartSeries(u8),
    Muted,
}

impl CellRole {
    #[must_use]
    pub fn style(self, theme: &Theme) -> Style {
        match self {
            Self::Empty => Style::default(),
            Self::NodeBorder => Style::default().fg(theme.info),
            Self::NodeAccent => Style::default().fg(theme.brand_accent),
            Self::NodeDecision => Style::default().fg(theme.warning),
            Self::NodeDatabase => Style::default().fg(theme.success),
            Self::NodeLabel => Style::default()
                .fg(theme.text_primary)
                .add_modifier(Modifier::BOLD),
            Self::SubgraphBorder => Style::default().fg(theme.border),
            Self::SubgraphTitle => Style::default()
                .fg(theme.highlight)
                .add_modifier(Modifier::BOLD),
            Self::EdgeLine => Style::default().fg(theme.muted),
            Self::EdgeArrow => Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD),
            Self::EdgeLabel => Style::default().fg(theme.warning),
            Self::ChartAxis => Style::default().fg(theme.border),
            Self::ChartSeries(idx) => {
                let palette: [Color; 5] = [
                    theme.brand_accent,
                    theme.success,
                    theme.info,
                    theme.warning,
                    theme.highlight,
                ];
                Style::default().fg(palette[(idx as usize) % palette.len()])
            }
            Self::Muted => Style::default().fg(theme.muted),
        }
    }

    #[must_use]
    pub const fn border_for_shape(shape: NodeShape) -> Self {
        match shape {
            NodeShape::Diamond => Self::NodeDecision,
            NodeShape::Database => Self::NodeDatabase,
            NodeShape::Stadium
            | NodeShape::Circle
            | NodeShape::StartPseudo
            | NodeShape::EndPseudo => Self::NodeAccent,
            NodeShape::Rect | NodeShape::Rounded | NodeShape::Subroutine => Self::NodeBorder,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct CanvasCell {
    ch: char,
    mask: u8,
    dotted: bool,
    role: CellRole,
    /// When true, explicit text/glyph takes precedence over bitmask resolution.
    explicit: bool,
}

/// 2D character-cell drawing surface supporting algebraic junction merging and semantic theming.
pub struct StyledCanvas {
    width: usize,
    height: usize,
    ascii: bool,
    cells: Vec<CanvasCell>,
}

impl StyledCanvas {
    #[must_use]
    pub fn new(width: usize, height: usize, ascii: bool) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            ascii,
            cells: vec![
                CanvasCell {
                    ch: ' ',
                    mask: 0,
                    dotted: false,
                    role: CellRole::Empty,
                    explicit: false,
                };
                w.saturating_mul(h)
            ],
        }
    }

    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> usize {
        self.height
    }

    #[inline]
    fn idx(&self, x: usize, y: usize) -> Option<usize> {
        if x < self.width && y < self.height {
            Some(y * self.width + x)
        } else {
            None
        }
    }

    /// Merges directional connectivity bits into `(x, y)` without overwriting explicit text cells.
    pub fn merge_bits(&mut self, x: usize, y: usize, bits: u8, dotted: bool, role: CellRole) {
        let Some(i) = self.idx(x, y) else {
            return;
        };
        let cell = &mut self.cells[i];
        if cell.explicit {
            return;
        }
        cell.mask |= bits;
        if cell.role == CellRole::Empty || cell.role == CellRole::EdgeLine {
            cell.role = role;
        }
        if !dotted {
            cell.dotted = false;
        } else if cell.mask == bits {
            cell.dotted = true;
        }
    }

    /// Places a literal styled glyph at `(x, y)` (overriding bitmask geometry).
    pub fn put_char(&mut self, x: usize, y: usize, ch: char, role: CellRole) {
        let Some(i) = self.idx(x, y) else {
            return;
        };
        self.cells[i] = CanvasCell {
            ch,
            mask: 0,
            dotted: false,
            role,
            explicit: true,
        };
    }

    /// Writes a display-width-aware string starting at `(x, y)`.
    pub fn put_text(&mut self, x: usize, y: usize, text: &str, role: CellRole) {
        let mut cx = x;
        for ch in text.chars() {
            if cx >= self.width {
                break;
            }
            let w = ch.width().unwrap_or(1);
            if w == 0 {
                continue;
            }
            self.put_char(cx, y, ch, role);
            // Clear trailing cell for wide CJK/emoji chars so column alignment stays exact.
            if w == 2 && cx + 1 < self.width {
                if let Some(next_i) = self.idx(cx + 1, y) {
                    self.cells[next_i] = CanvasCell {
                        ch: '\0',
                        mask: 0,
                        dotted: false,
                        role,
                        explicit: true,
                    };
                }
            }
            cx += w;
        }
    }

    /// Draws an orthogonal line segment between `(x0, y0)` and `(x1, y1)` using bitmask merging.
    pub fn draw_ortho_segment(
        &mut self,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        dotted: bool,
        role: CellRole,
    ) {
        if x0 == x1 && y0 == y1 {
            return;
        }
        if y0 == y1 {
            let (lo, hi) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
            for x in lo..=hi {
                let mut bits = 0;
                if x > lo {
                    bits |= BIT_LEFT;
                }
                if x < hi {
                    bits |= BIT_RIGHT;
                }
                self.merge_bits(x, y0, bits, dotted, role);
            }
        } else if x0 == x1 {
            let (lo, hi) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
            for y in lo..=hi {
                let mut bits = 0;
                if y > lo {
                    bits |= BIT_UP;
                }
                if y < hi {
                    bits |= BIT_DOWN;
                }
                self.merge_bits(x0, y, bits, dotted, role);
            }
        }
    }

    /// Draws a rectangular box frame using the connectivity bitmask so edges merge cleanly into borders.
    pub fn draw_frame(&mut self, x: usize, y: usize, w: usize, h: usize, role: CellRole) {
        if w < 2 || h < 2 {
            return;
        }
        let x2 = x + w - 1;
        let y2 = y + h - 1;
        self.draw_ortho_segment(x, y, x2, y, false, role);
        self.draw_ortho_segment(x, y2, x2, y2, false, role);
        self.draw_ortho_segment(x, y, x, y2, false, role);
        self.draw_ortho_segment(x2, y, x2, y2, false, role);
    }

    /// Draws a semantic node box with shape-specific visual signifiers and centered multi-line label.
    pub fn draw_node_box(
        &mut self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        label_lines: &[String],
        shape: NodeShape,
    ) {
        let border_role = CellRole::border_for_shape(shape);
        match shape {
            NodeShape::StartPseudo => {
                let cx = x + w / 2;
                let cy = y + h / 2;
                let sym = if self.ascii { "(*)" } else { " ● " };
                self.put_text(cx.saturating_sub(1), cy, sym, border_role);
                return;
            }
            NodeShape::EndPseudo => {
                let cx = x + w / 2;
                let cy = y + h / 2;
                let sym = if self.ascii { "(o)" } else { " ◉ " };
                self.put_text(cx.saturating_sub(1), cy, sym, border_role);
                return;
            }
            _ => {
                self.draw_frame(x, y, w, h, border_role);
            }
        }

        let x2 = x + w - 1;
        let y2 = y + h - 1;
        // Apply crisp shape accents without breaking edge junctions on top/bottom/side centers
        if !self.ascii {
            match shape {
                NodeShape::Diamond => {
                    self.put_char(x, y + h / 2, '‹', border_role);
                    self.put_char(x2, y + h / 2, '›', border_role);
                    if w >= 5 {
                        self.put_char(x + 1, y, '◇', border_role);
                    }
                }
                NodeShape::Database => {
                    for bx in (x + 1)..x2 {
                        self.put_char(bx, y, '═', border_role);
                        self.put_char(bx, y2, '═', border_role);
                    }
                }
                NodeShape::Subroutine => {
                    for by in (y + 1)..y2 {
                        self.put_char(x, by, '║', border_role);
                        self.put_char(x2, by, '║', border_role);
                    }
                }
                NodeShape::Stadium | NodeShape::Circle => {
                    self.put_char(x, y + h / 2, '(', border_role);
                    self.put_char(x2, y + h / 2, ')', border_role);
                }
                NodeShape::Rect | NodeShape::Rounded => {}
                NodeShape::StartPseudo | NodeShape::EndPseudo => {}
            }
        }

        let inner_w = w.saturating_sub(2);
        let text_start_y = y + 1 + (h.saturating_sub(2).saturating_sub(label_lines.len())) / 2;
        for (idx, line) in label_lines.iter().enumerate() {
            let cy = text_start_y + idx;
            if cy >= y2 {
                break;
            }
            let vis_w = unicode_width::UnicodeWidthStr::width(line.as_str());
            let pad = inner_w.saturating_sub(vis_w) / 2;
            self.put_text(x + 1 + pad, cy, line, CellRole::NodeLabel);
        }
    }

    /// Places a directional arrowhead at `(x, y)`.
    pub fn put_arrow(&mut self, x: usize, y: usize, dir: CardinalDir, role: CellRole) {
        self.put_char(x, y, dir.arrow_glyph(self.ascii), role);
    }

    fn resolve_cell_char(&self, cell: &CanvasCell) -> char {
        if cell.explicit {
            return cell.ch;
        }
        if cell.mask == 0 {
            return ' ';
        }
        let table = if self.ascii {
            &ASCII_JUNCTIONS
        } else {
            &UNICODE_JUNCTIONS
        };
        let glyph = table[(cell.mask & 0x0F) as usize];
        if cell.dotted && !self.ascii {
            match glyph {
                '─' => '╌',
                '│' => '┆',
                other => other,
            }
        } else if cell.dotted && self.ascii {
            match glyph {
                '-' => '.',
                '|' => ':',
                other => other,
            }
        } else {
            glyph
        }
    }

    /// Emits trimmed, run-length-batched themed Ratatui lines (`Vec<Line<'static>>`).
    #[must_use]
    pub fn to_ratatui_lines(&self, theme: &Theme, indent: &str) -> Vec<Line<'static>> {
        let mut out = Vec::with_capacity(self.height);
        for y in 0..self.height {
            // Find rightmost non-empty column on this row to avoid trailing whitespace padding
            let mut last_non_blank = 0usize;
            for x in 0..self.width {
                let cell = &self.cells[y * self.width + x];
                let ch = self.resolve_cell_char(cell);
                if ch != ' ' && ch != '\0' {
                    last_non_blank = x + 1;
                }
            }
            if last_non_blank == 0 {
                out.push(Line::from(String::new()));
                continue;
            }

            let mut spans: Vec<Span<'static>> = Vec::new();
            if !indent.is_empty() {
                spans.push(Span::raw(indent.to_string()));
            }
            let mut run_text = String::new();
            let mut run_role: Option<CellRole> = None;

            for x in 0..last_non_blank {
                let cell = &self.cells[y * self.width + x];
                let ch = self.resolve_cell_char(cell);
                if ch == '\0' {
                    continue;
                }
                let eff_role = if ch == ' ' {
                    CellRole::Empty
                } else {
                    cell.role
                };
                if run_role == Some(eff_role) {
                    run_text.push(ch);
                } else {
                    if let Some(prev) = run_role {
                        if !run_text.is_empty() {
                            spans.push(Span::styled(
                                std::mem::take(&mut run_text),
                                prev.style(theme),
                            ));
                        }
                    }
                    run_role = Some(eff_role);
                    run_text.push(ch);
                }
            }
            if let Some(prev) = run_role {
                if !run_text.is_empty() {
                    spans.push(Span::styled(run_text, prev.style(theme)));
                }
            }
            out.push(Line::from(spans));
        }

        // Trim leading and trailing blank rows cleanly
        while out
            .last()
            .is_some_and(|l| l.spans.iter().all(|s| s.content.trim().is_empty()))
        {
            out.pop();
        }
        out
    }
}
