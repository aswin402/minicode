//! Native Pure-Rust Visual Diagram & Mermaid Engine for `minicode`'s Ratatui TUI.
//!
//! Inspired by `lukilabs/beautiful-mermaid`, `wevm/ondine`, and `obsidianmd/pele`:
//! - Compiler pipeline: Deterministic Parser (zero regex) → Typed `DiagramIr` → Sugiyama + A*
//!   Layout with Pele-style responsive `LR -> TD` reflow → 4-bit Bitmask Unicode/ASCII & Braille Canvas.
//! - Sub-millisecond rendering with bounded FNV-1a cache so 60fps TUI scroll/redraws cost ~0 µs.
//! - Zero external runtimes, zero heavy dependencies, and 100% `Theme` & `OutputStyle::Ascii` native.

pub mod canvas;
pub mod ir;
pub mod layout;
pub mod parser;
pub mod renderers;

use crate::config::OutputStyle;
use crate::constants::{FNV_OFFSET_BASIS, FNV_PRIME};
use crate::ui::theme::Theme;
use indexmap::IndexMap;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::sync::{Mutex, OnceLock};

const DIAGRAM_CACHE_CAPACITY: usize = 64;

fn diagram_cache() -> &'static Mutex<IndexMap<u64, Vec<Line<'static>>>> {
    static CACHE: OnceLock<Mutex<IndexMap<u64, Vec<Line<'static>>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(IndexMap::with_capacity(DIAGRAM_CACHE_CAPACITY)))
}

/// Returns true when a Markdown code-fence language tag should be rendered visually in the TUI.
#[must_use]
pub fn is_visual_fence_lang(lang: &str) -> bool {
    let norm = lang.trim().to_ascii_lowercase();
    matches!(norm.as_str(), "mermaid" | "mmd")
}

/// Renders a compact, flicker-free streaming indicator while an unclosed Mermaid fence is arriving.
#[must_use]
pub fn render_streaming_placeholder(
    lang: &str,
    line_count: usize,
    theme: &Theme,
    style: OutputStyle,
) -> Line<'static> {
    let ascii = matches!(style, OutputStyle::Ascii);
    let badge = if ascii { "*" } else { "◈" };
    let border = if ascii { "+-" } else { "╭─" };
    let tag = if lang.trim().is_empty() {
        "mermaid"
    } else {
        lang.trim()
    };
    Line::from(vec![
        Span::styled(format!("  {border} "), Style::default().fg(theme.border)),
        Span::styled(
            format!("{badge} {tag}"),
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" · rendering visual ({line_count} lines)…"),
            Style::default().fg(theme.muted),
        ),
    ])
}

/// Compiles and renders a Mermaid visual block into themed Ratatui `Vec<Line<'static>>`.
/// Returns `None` if the syntax is unsupported or invalid so `MarkdownRenderer` falls back cleanly.
#[must_use]
pub fn render_visual_block(
    lang: &str,
    source: &str,
    theme: &Theme,
    max_width: usize,
    style: OutputStyle,
) -> Option<Vec<Line<'static>>> {
    if !is_visual_fence_lang(lang) || source.trim().is_empty() {
        return None;
    }

    let ascii = matches!(style, OutputStyle::Ascii);
    let cache_key = compute_cache_key(source, theme, max_width, ascii);
    if let Ok(guard) = diagram_cache().lock() {
        if let Some(cached) = guard.get(&cache_key) {
            return Some(cached.clone());
        }
    }

    let ir = parser::parse_mermaid(source)?;
    let rendered = renderers::render_ir(&ir, theme, max_width, ascii);
    if rendered.lines.is_empty() {
        return None;
    }

    let mut out = Vec::with_capacity(rendered.lines.len() + 2);
    let badge = if ascii { "*" } else { "◈" };
    let top_l = if ascii { "+-" } else { "╭─" };
    let bot_l = if ascii { "+-" } else { "╰─" };
    let hbar = if ascii { "-" } else { "─" };
    let reflow_note = if rendered.reflowed {
        " · auto-fit"
    } else {
        ""
    };
    let header_title = format!(" {badge} {} diagram{reflow_note} ", ir.kind_badge());
    let rule_len = max_width
        .saturating_sub(header_title.chars().count() + 8)
        .clamp(4, 36);

    out.push(Line::from(vec![
        Span::styled(format!("  {top_l}"), Style::default().fg(theme.border)),
        Span::styled(
            header_title,
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(hbar.repeat(rule_len), Style::default().fg(theme.border)),
    ]));
    out.extend(rendered.lines);
    out.push(Line::from(vec![Span::styled(
        format!("  {bot_l}{}", hbar.repeat(rule_len + 12)),
        Style::default().fg(theme.border),
    )]));

    if let Ok(mut guard) = diagram_cache().lock() {
        if guard.len() >= DIAGRAM_CACHE_CAPACITY {
            guard.shift_remove_index(0);
        }
        guard.insert(cache_key, out.clone());
    }

    Some(out)
}

fn fnv_mix(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

fn mix_color(hash: &mut u64, c: Color) {
    match c {
        Color::Rgb(r, g, b) => fnv_mix(hash, &[1, r, g, b]),
        Color::Indexed(i) => fnv_mix(hash, &[2, i]),
        _ => fnv_mix(hash, &[0]),
    }
}

fn compute_cache_key(source: &str, theme: &Theme, max_width: usize, ascii: bool) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    fnv_mix(&mut h, source.as_bytes());
    fnv_mix(&mut h, &max_width.to_le_bytes());
    fnv_mix(&mut h, &[u8::from(ascii)]);
    mix_color(&mut h, theme.brand_accent);
    mix_color(&mut h, theme.info);
    mix_color(&mut h, theme.success);
    mix_color(&mut h, theme.warning);
    mix_color(&mut h, theme.text_primary);
    mix_color(&mut h, theme.border);
    h
}

#[cfg(test)]
mod tests;
