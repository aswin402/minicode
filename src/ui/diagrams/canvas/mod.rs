//! 2D Character-Cell Canvas & Braille Sub-Pixel Plotter for native TUI diagrams.

pub mod braille;
pub mod grid;

pub use braille::BrailleCanvas;
pub use grid::{CardinalDir, CellRole, StyledCanvas};
