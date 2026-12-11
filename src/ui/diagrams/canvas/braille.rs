//! High-resolution 2×4 Unicode Braille sub-pixel canvas (`U+2800..U+28FF`)
//! for crisp line charts and sparklines inside standard terminal character cells.

/// ISO/Unicode Braille dot bit positions indexed as `[sub_y 0..4][sub_x 0..2]`.
const DOT_BITS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// 2×4 sub-pixel canvas backed by a flat byte grid (`cell_width * cell_height`).
pub struct BrailleCanvas {
    cell_width: usize,
    cell_height: usize,
    dots: Vec<u8>,
}

impl BrailleCanvas {
    #[must_use]
    pub fn new(cell_width: usize, cell_height: usize) -> Self {
        let cw = cell_width.max(1);
        let ch = cell_height.max(1);
        Self {
            cell_width: cw,
            cell_height: ch,
            dots: vec![0u8; cw.saturating_mul(ch)],
        }
    }

    #[must_use]
    pub const fn pixel_width(&self) -> usize {
        self.cell_width * 2
    }

    #[must_use]
    pub const fn pixel_height(&self) -> usize {
        self.cell_height * 4
    }

    /// Turns on sub-pixel `(px, py)` (0-indexed from top-left).
    pub fn set_pixel(&mut self, px: usize, py: usize) {
        let cx = px / 2;
        let cy = py / 4;
        if cx >= self.cell_width || cy >= self.cell_height {
            return;
        }
        let bit = DOT_BITS[py % 4][px % 2];
        self.dots[cy * self.cell_width + cx] |= bit;
    }

    /// Integer Bresenham line rasterizer on the 2×4 sub-pixel grid.
    pub fn draw_line(&mut self, x0: usize, y0: usize, x1: usize, y1: usize) {
        let mut x = x0 as isize;
        let mut y = y0 as isize;
        let tx = x1 as isize;
        let ty = y1 as isize;

        let dx = (tx - x).abs();
        let sx: isize = if x < tx { 1 } else { -1 };
        let dy = -(ty - y).abs();
        let sy: isize = if y < ty { 1 } else { -1 };
        let mut err = dx + dy;

        loop {
            if x >= 0 && y >= 0 {
                self.set_pixel(x as usize, y as usize);
            }
            if x == tx && y == ty {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Renders cell `(cx, cy)` to its Braille Unicode character (or ASCII fallback `*`/`·`/` `).
    #[must_use]
    pub fn cell_char(&self, cx: usize, cy: usize, ascii: bool) -> char {
        if cx >= self.cell_width || cy >= self.cell_height {
            return ' ';
        }
        let bits = self.dots[cy * self.cell_width + cx];
        if bits == 0 {
            return ' ';
        }
        if ascii {
            if bits.count_ones() >= 3 {
                '*'
            } else {
                '.'
            }
        } else {
            char::from_u32(0x2800 + u32::from(bits)).unwrap_or(' ')
        }
    }
}
