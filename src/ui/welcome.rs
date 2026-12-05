//! Minimalist Zen Spotlight welcome screen rendering.
//!
//! Renders the initial start screen when the conversation timeline is empty, featuring:
//! - Animated ASCII winged stag logo (`assets/stag_ascii.txt`) with an edge-to-edge
//!   traveling gradient wave driven by the active [`Theme`] palette
//! - Crisp centered brand title, slogan, and version strip
//! - Centered hero input dock
//! - Bottom workspace, git branch, background tasks, and active model edge bar

use crate::ui::animation::lerp_color;
use crate::ui::input::InputDock;
use crate::ui::theme::Theme;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;
use std::path::Path;
use std::sync::OnceLock;

/// Raw inverted ASCII artwork supplied for the minicode TUI welcome logo.
const RAW_STAG_ASCII: &str = include_str!("../../assets/stag_ascii.txt");
/// Ordered ASCII luminance ramp (`' '` = empty, `'@'` = densest ink).
const ASCII_RAMP: &[u8] = b" .:-=+*#%@";
/// Full cycle duration (ms) for one edge-to-edge theme color sweep across the ASCII logo.
const WAVE_PERIOD_MS: f32 = 4200.0;

/// Pre-parsed, luminance-inverted, tightly cropped bitmap of `assets/stag_ascii.txt`.
struct AsciiStagBitmap {
    width: usize,
    height: usize,
    /// Row-major ink intensity in `0.0..=1.0` (`0.0` = transparent background, `1.0` = deepest ink).
    intensities: Vec<f32>,
}

impl AsciiStagBitmap {
    fn global() -> &'static Self {
        static CACHE: OnceLock<AsciiStagBitmap> = OnceLock::new();
        CACHE.get_or_init(Self::parse_embedded)
    }

    fn parse_embedded() -> Self {
        let lines: Vec<&str> = RAW_STAG_ASCII.lines().collect();
        let src_h = lines.len();
        let src_w = lines.iter().map(|l| l.len()).max().unwrap_or(0);
        if src_h == 0 || src_w == 0 {
            return Self {
                width: 0,
                height: 0,
                intensities: Vec::new(),
            };
        }

        let char_intensity = |b: u8| -> f32 {
            // Source file is inverted (`@` = white background, `' '` = darkest ink)
            let rank = ASCII_RAMP
                .iter()
                .position(|&c| c == b)
                .unwrap_or(ASCII_RAMP.len() - 1);
            1.0 - (rank as f32 / (ASCII_RAMP.len() - 1) as f32)
        };

        let mut min_x = src_w;
        let mut max_x = 0usize;
        let mut min_y = src_h;
        let mut max_y = 0usize;

        let mut full = vec![0.0_f32; src_w * src_h];
        for (y, line) in lines.iter().enumerate() {
            let bytes = line.as_bytes();
            for x in 0..src_w {
                let val = if x < bytes.len() {
                    char_intensity(bytes[x])
                } else {
                    0.0
                };
                full[y * src_w + x] = val;
                if val > 0.15 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }

        if min_x > max_x || min_y > max_y {
            return Self {
                width: 0,
                height: 0,
                intensities: Vec::new(),
            };
        }

        let width = max_x - min_x + 1;
        let height = max_y - min_y + 1;
        let mut intensities = Vec::with_capacity(width * height);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                intensities.push(full[y * src_w + x]);
            }
        }

        Self {
            width,
            height,
            intensities,
        }
    }

    /// Downsamples the bitmap into `(target_w, target_h)` terminal cells using max-blended
    /// area averaging so fine antler & wingtip details remain crisp, coloring each cell
    /// with a smooth edge-to-edge traveling theme wave.
    fn render_animated_lines(
        &self,
        target_w: usize,
        target_h: usize,
        theme: &Theme,
        elapsed_ms: u64,
    ) -> Vec<Line<'static>> {
        if self.width == 0 || self.height == 0 || target_w == 0 || target_h == 0 {
            return Vec::new();
        }

        let time_phase = (elapsed_ms as f32) / WAVE_PERIOD_MS;
        let mut lines = Vec::with_capacity(target_h);
        let max_ramp_idx = ASCII_RAMP.len() - 1;

        for r in 0..target_h {
            let sy0 = (r * self.height) / target_h;
            let sy1 = (((r + 1) * self.height) / target_h)
                .max(sy0 + 1)
                .min(self.height);
            let ny = r as f32 / (target_h.max(1) as f32);

            let mut spans: Vec<Span<'static>> = Vec::with_capacity(target_w);
            let mut blank_run = 0usize;

            for c in 0..target_w {
                let sx0 = (c * self.width) / target_w;
                let sx1 = (((c + 1) * self.width) / target_w)
                    .max(sx0 + 1)
                    .min(self.width);

                let mut sum = 0.0_f32;
                let mut peak = 0.0_f32;
                let mut count = 0usize;
                for y in sy0..sy1 {
                    let row_off = y * self.width;
                    for x in sx0..sx1 {
                        let v = self.intensities[row_off + x];
                        sum += v;
                        if v > peak {
                            peak = v;
                        }
                        count += 1;
                    }
                }
                let mean = if count > 0 { sum / (count as f32) } else { 0.0 };
                let blended = 0.65 * mean + 0.35 * peak;

                if blended < 0.16 {
                    blank_run += 1;
                    continue;
                }

                if blank_run > 0 {
                    spans.push(Span::raw(" ".repeat(blank_run)));
                    blank_run = 0;
                }

                let norm = ((blended - 0.12) / 0.88).clamp(0.0, 1.0).powf(0.85);
                let ramp_idx =
                    ((norm * (max_ramp_idx as f32)).round() as usize).clamp(1, max_ramp_idx);
                let glyph = char::from(ASCII_RAMP[ramp_idx]).to_string();

                let nx = c as f32 / (target_w.max(1) as f32);
                // Diagonal left-to-right wave sweeping seamlessly across the theme palette
                let wave_phase = (nx * 0.88 + ny * 0.18) - time_phase;
                let fg = sample_theme_wave(theme, wave_phase, norm);
                let style = if norm >= 0.78 {
                    Style::default().fg(fg).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(fg)
                };
                spans.push(Span::styled(glyph, style));
            }

            lines.push(Line::from(spans));
        }

        lines
    }
}

/// Samples a seamless 4-stop cyclic gradient across the active theme's accent palette.
#[must_use]
pub fn sample_theme_wave(theme: &Theme, phase: f32, density: f32) -> Color {
    let stops = [
        theme.brand_accent,
        theme.highlight,
        theme.info,
        theme.success,
        theme.brand_accent,
    ];
    let p = phase.rem_euclid(1.0) * 4.0;
    let idx = (p.floor() as usize).min(3);
    let frac = p - (idx as f32);
    let base = lerp_color(stops[idx], stops[idx + 1], frac);
    if density >= 0.72 {
        lerp_color(
            base,
            theme.text_primary,
            ((density - 0.72) * 0.75).clamp(0.0, 0.28),
        )
    } else if density < 0.35 {
        lerp_color(theme.muted, base, (density / 0.35).clamp(0.35, 1.0))
    } else {
        base
    }
}

/// Context parameters required for rendering the welcome screen.
pub struct WelcomeContext<'a> {
    pub workspace: &'a Path,
    pub provider: &'a str,
    pub model: &'a str,
    /// Monotonic animation clock in milliseconds driving the edge-to-edge theme color wave.
    pub elapsed_ms: u64,
}

/// Helper formatting provider name to readable Title Case.
fn title_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

/// Helper normalizing model name for clean header display.
fn format_model_name(model: &str) -> String {
    let name = model.split('/').next_back().unwrap_or(model);
    if name.chars().any(|c| c.is_ascii_uppercase()) {
        name.to_string()
    } else {
        name.split('-')
            .map(title_case)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Renders an animated traveling-gradient title span for `"MiniCode"`.
fn animated_brand_spans(theme: &Theme, elapsed_ms: u64) -> Vec<Span<'static>> {
    let title = "MiniCode";
    let len = title.chars().count().max(1) as f32;
    let t = (elapsed_ms as f32) / WAVE_PERIOD_MS;
    title
        .chars()
        .enumerate()
        .map(|(i, ch)| {
            let fg = sample_theme_wave(theme, (i as f32 / len) * 0.65 - t, 0.85);
            Span::styled(
                ch.to_string(),
                Style::default().fg(fg).add_modifier(Modifier::BOLD),
            )
        })
        .collect()
}

/// Renders the Zen Spotlight welcome screen with the animated ASCII winged stag mascot.
pub fn render_welcome_screen(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    ctx: &WelcomeContext<'_>,
    input_dock: &mut InputDock,
) -> Rect {
    // 1. Fill entire background with theme's primary background
    let bg_block = Block::default()
        .borders(Borders::NONE)
        .style(Style::default().bg(theme.bg_primary));
    frame.render_widget(bg_block, area);

    let input_height = input_dock.required_height();

    // Fallback for extremely constrained terminal dimensions
    if area.height < 10 || area.width < 30 {
        let fallback_input = Rect {
            x: area.x,
            y: area.y + area.height.saturating_sub(input_height) / 2,
            width: area.width,
            height: input_height.min(area.height),
        };
        input_dock.render(frame, fallback_input, theme);
        return fallback_input;
    }

    let version_str = format!("minicode v{}", env!("CARGO_PKG_VERSION"));
    let slogan = "Build better, with AI";

    // Decide whether we have room for the full animated winged stag ASCII crest
    let avail_for_art = area.height.saturating_sub(input_height.saturating_add(7));
    let use_ascii_crest = avail_for_art >= 8 && area.width >= 38;

    let (centered_input_rect, bottom_bar_rect) = if use_ascii_crest {
        let art_h = avail_for_art.clamp(8, 19);
        let bitmap = AsciiStagBitmap::global();
        let aspect = if bitmap.height > 0 {
            bitmap.width as f32 / bitmap.height as f32
        } else {
            1.55
        };
        let art_w =
            ((art_h as f32 * aspect).round() as u16).clamp(16, area.width.saturating_sub(4));

        let vert_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(1),               // 0: Top spacer
                Constraint::Length(art_h),        // 1: Animated ASCII winged stag logo
                Constraint::Length(1),            // 2: Brand + slogan + version subtitle
                Constraint::Length(1),            // 3: Breathing spacer
                Constraint::Length(input_height), // 4: Centered Dynamic Input Dock
                Constraint::Min(1),               // 5: Bottom spacer
                Constraint::Length(1),            // 6: Bottom Edge Bar
            ])
            .split(area);

        // Render centered animated ASCII winged stag
        let art_lines = bitmap.render_animated_lines(
            usize::from(art_w),
            usize::from(art_h),
            theme,
            ctx.elapsed_ms,
        );
        let art_x = vert_chunks[1].x + vert_chunks[1].width.saturating_sub(art_w) / 2;
        let art_rect = Rect {
            x: art_x,
            y: vert_chunks[1].y,
            width: art_w.min(vert_chunks[1].width),
            height: art_h,
        };
        frame.render_widget(Paragraph::new(art_lines), art_rect);

        // Render animated brand lockup subtitle directly below crest
        let mut sub_spans = animated_brand_spans(theme, ctx.elapsed_ms);
        sub_spans.push(Span::styled("  ·  ", Style::default().fg(theme.border)));
        sub_spans.push(Span::styled(slogan, Style::default().fg(theme.muted)));
        sub_spans.push(Span::styled("  ·  ", Style::default().fg(theme.border)));
        sub_spans.push(Span::styled(version_str, Style::default().fg(theme.muted)));
        frame.render_widget(
            Paragraph::new(Line::from(sub_spans)).alignment(Alignment::Center),
            vert_chunks[2],
        );

        let input_width = (vert_chunks[4].width * 65 / 100)
            .clamp(40, 74)
            .min(vert_chunks[4].width);
        let input_x = vert_chunks[4].x + (vert_chunks[4].width.saturating_sub(input_width)) / 2;
        let input_rect = Rect {
            x: input_x,
            y: vert_chunks[4].y,
            width: input_width,
            height: vert_chunks[4].height,
        };
        input_dock.render(frame, input_rect, theme);
        (input_rect, vert_chunks[6])
    } else {
        // Compact 3-line wave-colored fallback for short panes (< 18 rows)
        let vert_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(1),               // 0: Top spacer
                Constraint::Length(3),            // 1: Compact brand lockup
                Constraint::Length(1),            // 2: Spacer
                Constraint::Length(input_height), // 3: Centered Input Dock
                Constraint::Min(1),               // 4: Bottom spacer
                Constraint::Length(1),            // 5: Bottom Edge Bar
            ])
            .split(area);

        let t = (ctx.elapsed_ms as f32) / WAVE_PERIOD_MS;
        let left_col = sample_theme_wave(theme, -t, 0.85);
        let right_col = sample_theme_wave(theme, 0.35 - t, 0.85);

        let max_text_len = slogan.chars().count().max(version_str.chars().count());
        let lockup_width = (15 + max_text_len) as u16;
        let lockup_area = if vert_chunks[1].width > lockup_width {
            let offset_x = (vert_chunks[1].width - lockup_width) / 2;
            Rect {
                x: vert_chunks[1].x + offset_x,
                y: vert_chunks[1].y,
                width: lockup_width,
                height: 3,
            }
        } else {
            vert_chunks[1]
        };

        let mut line1_spans = vec![
            Span::styled("████", Style::default().fg(left_col)),
            Span::raw("    "),
            Span::styled("████", Style::default().fg(right_col)),
            Span::raw("   "),
        ];
        line1_spans.extend(animated_brand_spans(theme, ctx.elapsed_ms));

        let line2 = Line::from(vec![
            Span::styled("████", Style::default().fg(left_col)),
            Span::raw("    "),
            Span::styled("████", Style::default().fg(right_col)),
            Span::raw("   "),
            Span::styled(slogan, Style::default().fg(theme.muted)),
        ]);

        let line3 = Line::from(vec![
            Span::styled("██  ", Style::default().fg(left_col)),
            Span::raw("    "),
            Span::styled("  ██", Style::default().fg(right_col)),
            Span::raw("   "),
            Span::styled(version_str, Style::default().fg(theme.muted)),
        ]);

        frame.render_widget(
            Paragraph::new(vec![Line::from(line1_spans), line2, line3]),
            lockup_area,
        );

        let input_width = (vert_chunks[3].width * 65 / 100)
            .clamp(40, 74)
            .min(vert_chunks[3].width);
        let input_x = vert_chunks[3].x + (vert_chunks[3].width.saturating_sub(input_width)) / 2;
        let input_rect = Rect {
            x: input_x,
            y: vert_chunks[3].y,
            width: input_width,
            height: vert_chunks[3].height,
        };
        input_dock.render(frame, input_rect, theme);
        (input_rect, vert_chunks[5])
    };

    // Bottom Edge Bar: path:branch (left) ... provider model (right)
    let display_path = if let Some(ref home) = dirs::home_dir() {
        if let Ok(rel) = ctx.workspace.strip_prefix(home) {
            format!("~/{}", rel.display())
        } else {
            ctx.workspace.display().to_string()
        }
    } else {
        ctx.workspace.display().to_string()
    };

    let git_info = crate::ui::status::StatusWidgets::get_git_branch(ctx.workspace)
        .map(|b| format!(":{}", b))
        .unwrap_or_default();

    let full_path_str = format!("{}{}", display_path, git_info);
    let mut left_spans = vec![
        Span::raw(" "),
        Span::styled(full_path_str, Style::default().fg(theme.muted)),
    ];

    let (task_count, task_mem_mb, task_cpu_pct) =
        crate::dev::registry::get_global_dev_registry().get_telemetry_snapshot();
    if task_count > 0 {
        let mem_str = if task_mem_mb < 10.0 {
            format!("{:.1}MB", task_mem_mb)
        } else {
            format!("{:.0}MB", task_mem_mb)
        };
        left_spans.push(Span::styled(" · ", Style::default().fg(theme.muted)));
        left_spans.push(Span::styled(
            format!("tasks:{} ({} · {:.1}%)", task_count, mem_str, task_cpu_pct),
            Style::default()
                .fg(theme.success)
                .add_modifier(Modifier::BOLD),
        ));
        left_spans.push(Span::styled(" [F7]", Style::default().fg(theme.muted)));
    }

    let provider_display = title_case(ctx.provider);
    let model_display = format_model_name(ctx.model);
    let model_str = if provider_display.is_empty() {
        model_display
    } else {
        format!("{} {}", provider_display, model_display)
    };
    let bot_right = Span::styled(model_str, Style::default().fg(theme.muted));

    let bl_width = (left_spans
        .iter()
        .map(|s| s.content.chars().count())
        .sum::<usize>()
        + 1) as u16;
    let br_width = (bot_right.content.chars().count() + 2) as u16;

    if area.width >= bl_width + br_width {
        let bot_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(bl_width),
                Constraint::Min(1),
                Constraint::Length(br_width),
            ])
            .split(bottom_bar_rect);

        frame.render_widget(Paragraph::new(Line::from(left_spans)), bot_chunks[0]);
        frame.render_widget(
            Paragraph::new(Line::from(vec![bot_right, Span::raw(" ")])).alignment(Alignment::Right),
            bot_chunks[2],
        );
    }

    centered_input_rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use tempfile::tempdir;

    #[test]
    fn test_ascii_stag_bitmap_parses_and_animates_wave_across_edges() {
        let bmp = AsciiStagBitmap::global();
        assert!(bmp.width > 100 && bmp.height > 80);

        let theme = Theme::default();
        let frame0 = bmp.render_animated_lines(26, 16, &theme, 0);
        let frame1 = bmp.render_animated_lines(26, 16, &theme, 1500);
        assert_eq!(frame0.len(), 16);
        assert_eq!(frame1.len(), 16);

        // Verify color wave actually shifts across time on non-empty cells
        let first_fg = |lines: &[Line<'_>]| -> Option<Color> {
            lines
                .iter()
                .flat_map(|l| l.spans.iter())
                .find(|s| !s.content.trim().is_empty())
                .and_then(|s| s.style.fg)
        };
        let c0 = first_fg(&frame0).expect("rendered stag cell at t=0");
        let c1 = first_fg(&frame1).expect("rendered stag cell at t=1500");
        assert_ne!(c0, c1, "Theme color wave should travel smoothly over time");
    }

    #[test]
    fn test_render_welcome_screen_standard_size() {
        let theme = Theme::default();
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();

        let dir = tempdir().unwrap();
        let mut input_dock = InputDock::new();
        let ctx = WelcomeContext {
            workspace: dir.path(),
            provider: "minimax",
            model: "MiniMax-M2.7",
            elapsed_ms: 420,
        };

        terminal
            .draw(|f| {
                let area = f.area();
                let rect = render_welcome_screen(f, area, &theme, &ctx, &mut input_dock);
                assert!(rect.width > 0);
                assert!(rect.height == 3);
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        let mut rendered = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                rendered.push_str(buffer[(x, y)].symbol());
            }
            rendered.push('\n');
        }

        // Logo lockup includes animated stag + brand + slogan + version
        assert!(rendered.contains("MiniCode"));
        assert!(rendered.contains("Build better, with AI"));
        assert!(rendered.contains("minicode v"));
        // Model is rendered in bottom-right corner
        assert!(rendered.contains("Minimax MiniMax-M2.7"));
        // Top header and ready status are removed
        assert!(!rendered.contains("AI Coding Assistant"));
        assert!(!rendered.contains("READY"));
    }

    #[test]
    fn test_render_welcome_screen_compact_size() {
        let theme = Theme::default();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();

        let dir = tempdir().unwrap();
        let mut input_dock = InputDock::new();
        let ctx = WelcomeContext {
            workspace: dir.path(),
            provider: "anthropic",
            model: "claude-3-7-sonnet",
            elapsed_ms: 900,
        };

        terminal
            .draw(|f| {
                let area = f.area();
                let rect = render_welcome_screen(f, area, &theme, &ctx, &mut input_dock);
                assert!(rect.width > 0);
                assert!(rect.height == 3);
            })
            .unwrap();
    }

    #[test]
    fn test_render_welcome_screen_tiny_size() {
        let theme = Theme::default();
        let backend = TestBackend::new(25, 8);
        let mut terminal = Terminal::new(backend).unwrap();

        let dir = tempdir().unwrap();
        let mut input_dock = InputDock::new();
        let ctx = WelcomeContext {
            workspace: dir.path(),
            provider: "openai",
            model: "gpt-4o",
            elapsed_ms: 0,
        };

        terminal
            .draw(|f| {
                let area = f.area();
                let rect = render_welcome_screen(f, area, &theme, &ctx, &mut input_dock);
                assert!(rect.width > 0);
            })
            .unwrap();
    }
}
