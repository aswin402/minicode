//! Single source of truth for the MiniCode geometric `M` brand mark, edge-to-edge traveling
//! theme-gradient animations, progress bars, and ANSI/Ratatui renderers.
//!
//! Eliminates all duplicated logos and hardcoded ANSI color escapes across:
//! - TUI welcome screen (`src/ui/welcome.rs`)
//! - Post-welcome conversation timeline header (`src/ui/view.rs`)
//! - Interactive startup Update Available modal (`src/ui/modals/update_prompt.rs`)
//! - CLI `minicode --version` banner & live animated `minicode update` (`src/main.rs`)

use crate::ui::animation::{lerp_color, render_preview_spinner, SpinnerStyle};
use crate::ui::theme::Theme;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::fmt::Write as _;
use std::sync::OnceLock;
use std::time::Instant;

/// Canonical 3-line sculpted geometric `M` monogram (13 terminal columns wide on every row).
pub const BRAND_M_GLYPH: [&str; 3] = ["████▄   ▄████", "████▀███▀████", "███   ▀   ███"];

/// Exact visual width in terminal cells of [`BRAND_M_GLYPH`].
pub const BRAND_M_WIDTH: usize = 13;
/// Standard horizontal gap between the `M` monogram and lockup text.
pub const BRAND_LOCKUP_GAP: usize = 3;
/// Canonical brand wordmark.
pub const BRAND_NAME: &str = "MiniCode";
/// Canonical tagline.
pub const BRAND_SLOGAN: &str = "Build better, with AI";
/// Full cycle duration (ms) for one seamless edge-to-edge theme color sweep across the logo.
pub const BRAND_WAVE_PERIOD_MS: f32 = 3200.0;

/// Monotonic elapsed milliseconds since the process first rendered the brand wave, keeping
/// phase seamless across Welcome -> Timeline Header -> Modals without resetting on redraws.
#[must_use]
pub fn wave_elapsed_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Renders the canonical 3-line geometric `M` lockup (`left_pad` + `M` + gap + `right_rows[i]`)
/// as Ratatui [`Line`]s, shared across welcome screen, timeline header, update modal, and CLI.
#[must_use]
pub fn render_lockup_lines(
    left_pad: &str,
    theme: &Theme,
    elapsed_ms: u64,
    right_rows: [Vec<Span<'static>>; 3],
) -> Vec<Line<'static>> {
    let total_span_w = (BRAND_M_WIDTH + BRAND_LOCKUP_GAP + BRAND_NAME.len()) as f32;
    let gap = " ".repeat(BRAND_LOCKUP_GAP);
    right_rows
        .into_iter()
        .enumerate()
        .map(|(row_idx, right_spans)| {
            let mut line_spans = Vec::with_capacity(BRAND_M_WIDTH + right_spans.len() + 2);
            if !left_pad.is_empty() {
                line_spans.push(Span::raw(left_pad.to_string()));
            }
            line_spans.extend(render_m_row(row_idx, total_span_w, theme, elapsed_ms));
            line_spans.push(Span::raw(gap.clone()));
            line_spans.extend(right_spans);
            Line::from(line_spans)
        })
        .collect()
}

/// Maps a live [`crate::update::UpdateProgress`] stage to its canonical `(percent, label)`
/// so both the TUI update modal and CLI `minicode update` stay in lockstep.
#[must_use]
pub fn describe_update_progress(ev: &crate::update::UpdateProgress) -> Option<(u8, String)> {
    match ev {
        crate::update::UpdateProgress::BackingUp(msg) => Some((18, msg.clone())),
        crate::update::UpdateProgress::Downloading(msg) => Some((48, msg.clone())),
        crate::update::UpdateProgress::VerifyingChecksum => {
            Some((72, "Verifying SHA-256 integrity checksum...".to_string()))
        }
        crate::update::UpdateProgress::Extracting => {
            Some((86, "Extracting & smoke-testing new binaries...".to_string()))
        }
        crate::update::UpdateProgress::Installing => Some((
            96,
            "Atomically swapping binaries & preparing restart...".to_string(),
        )),
        crate::update::UpdateProgress::Complete { .. }
        | crate::update::UpdateProgress::Failed(_) => None,
    }
}

/// Samples a seamless 4-stop cyclic gradient across the active [`Theme`]'s accent palette
/// (`brand_accent -> highlight -> info -> success -> brand_accent`) with an optional
/// specular crest sheen.
#[must_use]
pub fn sample_theme_wave(theme: &Theme, phase: f32, highlight_boost: f32) -> Color {
    let stops = [
        theme.brand_accent,
        theme.highlight,
        theme.info,
        theme.success,
        theme.brand_accent,
    ];
    let wrapped = phase.rem_euclid(1.0);
    let scaled = wrapped * 4.0;
    let idx = (scaled.floor() as usize).min(3);
    let frac = scaled - (idx as f32);
    let base = lerp_color(stops[idx], stops[idx + 1], frac);

    if highlight_boost > 0.0 {
        let sheen = ((wrapped * std::f32::consts::TAU).cos() * 0.5 + 0.5).powf(4.0);
        lerp_color(
            base,
            theme.text_primary,
            (sheen * highlight_boost).clamp(0.0, 0.35),
        )
    } else {
        base
    }
}

/// Renders one row (`0..3`) of the geometric `M` monogram as Ratatui spans with per-cell
/// edge-to-edge traveling theme wave colors.
#[must_use]
pub fn render_m_row(
    row_idx: usize,
    total_span_w: f32,
    theme: &Theme,
    elapsed_ms: u64,
) -> Vec<Span<'static>> {
    let row_str = BRAND_M_GLYPH[row_idx.min(BRAND_M_GLYPH.len() - 1)];
    let t = (elapsed_ms as f32) / BRAND_WAVE_PERIOD_MS;
    let ny = (row_idx as f32) / 3.0;
    let denom = total_span_w.max(1.0);

    let mut spans = Vec::with_capacity(row_str.chars().count());
    let mut blank_run = 0usize;

    for (col, ch) in row_str.chars().enumerate() {
        if ch == ' ' {
            blank_run += 1;
            continue;
        }
        if blank_run > 0 {
            spans.push(Span::raw(" ".repeat(blank_run)));
            blank_run = 0;
        }
        let nx = (col as f32) / denom;
        let phase = (nx * 0.90 + ny * 0.14) - t;
        let fg = sample_theme_wave(theme, phase, 0.28);
        spans.push(Span::styled(ch.to_string(), Style::default().fg(fg)));
    }
    if blank_run > 0 {
        spans.push(Span::raw(" ".repeat(blank_run)));
    }
    spans
}

/// Renders `"MiniCode"` continuing the exact same traveling color wave seamlessly past the `M`.
#[must_use]
pub fn render_brand_title(
    start_col: usize,
    total_span_w: f32,
    theme: &Theme,
    elapsed_ms: u64,
) -> Vec<Span<'static>> {
    let t = (elapsed_ms as f32) / BRAND_WAVE_PERIOD_MS;
    let denom = total_span_w.max(1.0);
    BRAND_NAME
        .chars()
        .enumerate()
        .map(|(i, ch)| {
            let nx = ((start_col + i) as f32) / denom;
            let phase = (nx * 0.90) - t;
            let fg = sample_theme_wave(theme, phase, 0.32);
            Span::styled(
                ch.to_string(),
                Style::default().fg(fg).add_modifier(Modifier::BOLD),
            )
        })
        .collect()
}

/// Renders a live animated theme-gradient progress bar as Ratatui spans (`width` cells, `pct` in `0..=100`).
#[must_use]
pub fn render_tui_progress_bar(
    theme: &Theme,
    pct: u8,
    width: usize,
    elapsed_ms: u64,
) -> Vec<Span<'static>> {
    let pct_clamped = pct.min(100) as usize;
    let w = width.max(8);
    let filled = (pct_clamped * w).div_ceil(100).min(w);
    let t = (elapsed_ms as f32) / 2200.0;

    let mut spans = Vec::with_capacity(w + 2);
    for i in 0..w {
        if i < filled {
            let nx = (i as f32) / (w as f32);
            let fg = sample_theme_wave(theme, nx * 0.85 - t, 0.25);
            spans.push(Span::styled("█", Style::default().fg(fg)));
        } else {
            spans.push(Span::styled("░", Style::default().fg(theme.border)));
        }
    }
    spans.push(Span::styled(
        format!("  {:>3}%", pct_clamped),
        Style::default()
            .fg(theme.text_primary)
            .add_modifier(Modifier::BOLD),
    ));
    spans
}

/// Detects whether ANSI truecolor output is enabled for CLI banners/progress.
#[must_use]
pub fn ansi_colors_enabled() -> bool {
    std::env::var_os("NO_COLOR").is_none()
}

/// Converts a Ratatui [`Color`] into an ANSI foreground escape code (empty when `NO_COLOR` is set).
#[must_use]
pub fn ansi_fg(color: Color) -> String {
    if !ansi_colors_enabled() {
        return String::new();
    }
    match color {
        Color::Rgb(r, g, b) => format!("\x1b[38;2;{r};{g};{b}m"),
        Color::Indexed(i) => format!("\x1b[38;5;{i}m"),
        Color::Black => "\x1b[30m".to_string(),
        Color::Red => "\x1b[31m".to_string(),
        Color::Green => "\x1b[32m".to_string(),
        Color::Yellow => "\x1b[33m".to_string(),
        Color::Blue => "\x1b[34m".to_string(),
        Color::Magenta => "\x1b[35m".to_string(),
        Color::Cyan => "\x1b[36m".to_string(),
        Color::Gray | Color::White => "\x1b[37m".to_string(),
        Color::DarkGray => "\x1b[90m".to_string(),
        Color::LightRed => "\x1b[91m".to_string(),
        Color::LightGreen => "\x1b[92m".to_string(),
        Color::LightYellow => "\x1b[93m".to_string(),
        Color::LightBlue => "\x1b[94m".to_string(),
        Color::LightMagenta => "\x1b[95m".to_string(),
        Color::LightCyan => "\x1b[96m".to_string(),
        Color::Reset => "\x1b[0m".to_string(),
    }
}

/// Converts a slice of Ratatui [`Span`]s directly into a truecolor ANSI string (or plain text under `NO_COLOR`),
/// allowing CLI commands to share the exact same Ratatui logo, spinner, and progress bar renderers.
#[must_use]
pub fn spans_to_ansi(spans: &[Span<'_>]) -> String {
    let use_color = ansi_colors_enabled();
    let mut out = String::new();
    for span in spans {
        if use_color {
            let bold = span.style.add_modifier.contains(Modifier::BOLD);
            if bold {
                out.push_str("\x1b[1m");
            }
            if let Some(fg) = span.style.fg {
                out.push_str(&ansi_fg(fg));
            }
            out.push_str(&span.content);
            if bold || span.style.fg.is_some() {
                out.push_str("\x1b[0m");
            }
        } else {
            out.push_str(&span.content);
        }
    }
    out
}

/// Renders the 3-line geometric `M` lockup with up to 3 styled right-hand lines into ANSI text.
#[must_use]
pub fn render_ansi_lockup(
    theme: &Theme,
    elapsed_ms: u64,
    right_rows: [Vec<Span<'static>>; 3],
) -> String {
    let mut out = String::new();
    for line in render_lockup_lines("  ", theme, elapsed_ms, right_rows) {
        out.push_str(&spans_to_ansi(&line.spans));
        out.push('\n');
    }
    out
}

/// Renders one live CLI spinner + gradient progress bar line using the user's active [`Theme`]
/// and configured [`SpinnerStyle`] (zero hardcoded colors or duplicated spinner frames).
#[must_use]
pub fn render_ansi_update_progress_line(
    theme: &Theme,
    spinner_style: SpinnerStyle,
    pct: u8,
    stage_label: &str,
    elapsed_ms: u64,
) -> String {
    let mut spans = Vec::new();
    spans.push(Span::raw("  "));
    spans.extend(render_preview_spinner(spinner_style, elapsed_ms, theme));
    spans.extend(render_tui_progress_bar(theme, pct, 24, elapsed_ms));
    spans.push(Span::styled("  ", Style::default()));
    spans.push(Span::styled(
        stage_label.to_string(),
        Style::default().fg(theme.text_primary),
    ));
    spans_to_ansi(&spans)
}

/// Resolves the user's active [`Theme`] and [`SpinnerStyle`] from disk configuration,
/// falling back cleanly to `Aura Dark Plus` + `BrailleWave` defaults.
#[must_use]
pub fn load_active_theme_and_spinner() -> (Theme, SpinnerStyle) {
    let cfg = std::env::current_dir()
        .ok()
        .map(|cwd| crate::config::Config::load_for_workspace(&cwd))
        .unwrap_or_default();
    let theme = Theme::detect(&cfg.ui.theme);
    let spinner = SpinnerStyle::from_id(&cfg.ui.animation);
    (theme, spinner)
}

/// Builds the themed `minicode --version` banner from the single canonical `M` crest
/// and the user's active configured [`Theme`] (zero hardcoded ANSI hexes).
#[must_use]
pub fn render_version_banner() -> String {
    let (theme, _) = load_active_theme_and_spinner();
    let total_span_w = (BRAND_M_WIDTH + BRAND_LOCKUP_GAP + BRAND_NAME.len()) as f32;

    let mut row0 = render_brand_title(BRAND_M_WIDTH + BRAND_LOCKUP_GAP, total_span_w, &theme, 0);
    row0.push(Span::styled(
        format!(" v{}", env!("CARGO_PKG_VERSION")),
        Style::default().fg(theme.muted),
    ));
    let row1 = vec![Span::styled(
        BRAND_SLOGAN.to_string(),
        Style::default().fg(theme.muted),
    )];
    let row2 = vec![Span::styled(
        env!("CARGO_PKG_DESCRIPTION").to_string(),
        Style::default().fg(theme.info),
    )];

    let mut out = String::from("\n");
    out.push_str(&render_ansi_lockup(&theme, 0, [row0, row1, row2]));

    let meta_rows = [
        ("Repository", env!("CARGO_PKG_REPOSITORY"), theme.info),
        ("Author    ", env!("CARGO_PKG_AUTHORS"), theme.warning),
        ("Runtime   ", "Pure Rust (Tokio + Rustls)", theme.success),
        ("License   ", env!("CARGO_PKG_LICENSE"), theme.brand_accent),
    ];
    out.push('\n');
    for (label, value, accent) in meta_rows {
        let line = spans_to_ansi(&[
            Span::styled(format!("  • {label}"), Style::default().fg(accent)),
            Span::styled(" : ", Style::default().fg(theme.muted)),
            Span::styled(value.to_string(), Style::default().fg(theme.text_primary)),
        ]);
        let _ = writeln!(out, "{line}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_brand_m_glyph_has_uniform_width_and_wave_shifts() {
        for row in BRAND_M_GLYPH {
            assert_eq!(row.chars().count(), BRAND_M_WIDTH);
        }
        let theme = Theme::default();
        let r0 = render_m_row(0, 24.0, &theme, 0);
        let r1 = render_m_row(0, 24.0, &theme, 1000);
        let first_fg = |spans: &[Span<'_>]| {
            spans
                .iter()
                .find(|s| !s.content.trim().is_empty())
                .and_then(|s| s.style.fg)
        };
        assert_ne!(first_fg(&r0), first_fg(&r1));
    }

    fn strip_ansi(input: &str) -> String {
        let mut out = String::with_capacity(input.len());
        let mut chars = input.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' && chars.peek() == Some(&'[') {
                let _ = chars.next();
                for c in chars.by_ref() {
                    if c == 'm' {
                        break;
                    }
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn test_version_banner_contains_canonical_m_and_metadata() {
        let banner = render_version_banner();
        let plain = strip_ansi(&banner);
        assert!(plain.contains("████▄   ▄████"));
        assert!(plain.contains("████▀███▀████"));
        assert!(plain.contains("███   ▀   ███"));
        assert!(plain.contains(BRAND_NAME));
        assert!(plain.contains(env!("CARGO_PKG_VERSION")));
        assert!(plain.contains(BRAND_SLOGAN));
    }

    #[test]
    fn test_describe_update_progress_maps_all_active_stages() {
        use crate::update::UpdateProgress;
        assert_eq!(
            describe_update_progress(&UpdateProgress::BackingUp("backup".into())),
            Some((18, "backup".into()))
        );
        assert_eq!(
            describe_update_progress(&UpdateProgress::Downloading("dl".into())),
            Some((48, "dl".into()))
        );
        assert_eq!(
            describe_update_progress(&UpdateProgress::VerifyingChecksum).map(|(p, _)| p),
            Some(72)
        );
        assert_eq!(
            describe_update_progress(&UpdateProgress::Extracting).map(|(p, _)| p),
            Some(86)
        );
        assert_eq!(
            describe_update_progress(&UpdateProgress::Installing).map(|(p, _)| p),
            Some(96)
        );
        assert!(describe_update_progress(&UpdateProgress::Failed("err".into())).is_none());
    }

    #[test]
    fn test_progress_bar_renders_percentage_and_blocks() {
        let theme = Theme::default();
        let line = render_ansi_update_progress_line(
            &theme,
            SpinnerStyle::BrailleWave,
            50,
            "Downloading...",
            300,
        );
        assert!(line.contains("50%"));
        assert!(line.contains("Downloading..."));
        assert!(line.contains('█'));
        assert!(line.contains('░'));
    }
}
