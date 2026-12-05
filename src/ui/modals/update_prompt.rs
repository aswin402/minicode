//! Interactive startup self-update prompt modal (`Update Now` / `Later` / `Skip`).
//!
//! Shares the unified geometric `M` crest, edge-to-edge traveling theme wave, gradient progress bar
//! (`crate::ui::brand`), and user's configured `SpinnerStyle` (`crate::ui::animation`).

use crate::ui::animation::{render_preview_spinner, SpinnerStyle};
use crate::ui::brand::{
    render_brand_title, render_lockup_lines, render_tui_progress_bar, wave_elapsed_ms,
    BRAND_LOCKUP_GAP, BRAND_M_WIDTH, BRAND_NAME,
};
use crate::ui::layout_utils::centered_rect_exact;
use crate::ui::theme::Theme;
use crate::update::{ReleaseInfo, CURRENT_VERSION};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;
use std::time::Instant;

/// Lifecycle state of the update modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateModalPhase {
    Prompt,
    Running {
        stage_label: String,
        progress_pct: u8,
        started_at: Instant,
    },
    Failed {
        message: String,
    },
}

/// Interactive state for the `UpdatePrompt` modal.
#[derive(Debug, Clone)]
pub struct UpdatePromptModalState {
    pub release: ReleaseInfo,
    /// `0` = Update Now, `1` = Later, `2` = Skip this version.
    pub selected_action: usize,
    pub phase: UpdateModalPhase,
    pub spinner_style: SpinnerStyle,
}

impl UpdatePromptModalState {
    #[must_use]
    pub fn new(release: ReleaseInfo, spinner_style: SpinnerStyle) -> Self {
        Self {
            release,
            selected_action: 0,
            phase: UpdateModalPhase::Prompt,
            spinner_style,
        }
    }
}

pub fn render_update_prompt(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &UpdatePromptModalState,
) {
    let width = 66u16.min(area.width.saturating_sub(2));
    let height = 18u16.min(area.height.saturating_sub(2));
    if width < 32 || height < 10 {
        return;
    }

    let popup_area = centered_rect_exact(width, height, area);
    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .title(Line::from(vec![Span::styled(
            " ◈ Update Available ",
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD),
        )]))
        .title_alignment(Alignment::Left)
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme.brand_accent))
        .style(Style::default().bg(theme.bg_elevated));

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // 0: Animated unified M lockup + version jump
            Constraint::Length(1), // 1: Divider
            Constraint::Min(4),    // 2: Release notes / live progress bar + spinner / error
            Constraint::Length(1), // 3: Spacer
            Constraint::Length(1), // 4: Action buttons
            Constraint::Length(1), // 5: Key hint footer
        ])
        .split(inner);

    // 0. Unified animated geometric M crest + version jump (centered)
    let elapsed_ms = wave_elapsed_ms();
    let total_span_w = (BRAND_M_WIDTH + BRAND_LOCKUP_GAP + BRAND_NAME.len()) as f32;

    let mut row0_right = render_brand_title(
        BRAND_M_WIDTH + BRAND_LOCKUP_GAP,
        total_span_w,
        theme,
        elapsed_ms,
    );
    row0_right.push(Span::styled("  Update", Style::default().fg(theme.muted)));

    let row1_right = vec![
        Span::styled(
            format!("v{CURRENT_VERSION}"),
            Style::default().fg(theme.muted),
        ),
        Span::styled("  →  ", Style::default().fg(theme.info)),
        Span::styled(
            format!("v{}", state.release.version),
            Style::default()
                .fg(theme.success)
                .add_modifier(Modifier::BOLD),
        ),
    ];

    let row2_right = vec![Span::styled(
        "Auto-backup · SHA-256 verified · Seamless restart",
        Style::default().fg(theme.muted),
    )];

    let lockup_lines =
        render_lockup_lines("", theme, elapsed_ms, [row0_right, row1_right, row2_right]);
    let lockup_w = 58u16.min(chunks[0].width);
    let lockup_x = chunks[0].x + chunks[0].width.saturating_sub(lockup_w) / 2;
    let lockup_rect = Rect {
        x: lockup_x,
        y: chunks[0].y,
        width: lockup_w,
        height: 3,
    };
    frame.render_widget(Paragraph::new(lockup_lines), lockup_rect);

    // 1. Subtle themed divider
    let div_w = chunks[1].width.saturating_sub(4) as usize;
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "─".repeat(div_w),
            Style::default().fg(theme.border),
        )))
        .alignment(Alignment::Center),
        chunks[1],
    );

    match &state.phase {
        UpdateModalPhase::Prompt => {
            let notes_lines: Vec<Line<'_>> = state
                .release
                .notes_summary
                .lines()
                .take(4)
                .map(|l| {
                    Line::from(vec![
                        Span::styled("  • ", Style::default().fg(theme.brand_accent)),
                        Span::styled(l.to_string(), Style::default().fg(theme.text_primary)),
                    ])
                })
                .collect();
            frame.render_widget(
                Paragraph::new(notes_lines).wrap(Wrap { trim: true }),
                chunks[2],
            );

            let btn = |label: &str, selected: bool, accent: ratatui::style::Color| -> Span<'_> {
                if selected {
                    Span::styled(
                        format!("  {label}  "),
                        Style::default()
                            .bg(accent)
                            .fg(theme.bg_primary)
                            .add_modifier(Modifier::BOLD),
                    )
                } else {
                    Span::styled(
                        format!("  {label}  "),
                        Style::default().bg(theme.bg_primary).fg(theme.text_primary),
                    )
                }
            };

            let skip_label = format!("Skip v{}", state.release.version);
            let buttons = Line::from(vec![
                btn("↑ Update Now", state.selected_action == 0, theme.success),
                Span::raw("  "),
                btn("Later", state.selected_action == 1, theme.brand_accent),
                Span::raw("  "),
                btn(&skip_label, state.selected_action == 2, theme.muted),
            ]);
            frame.render_widget(
                Paragraph::new(buttons).alignment(Alignment::Center),
                chunks[4],
            );

            let hint = Line::from(vec![Span::styled(
                "←/→ select · Enter confirm · [u] update · [l/Esc] later · [s] skip",
                Style::default().fg(theme.muted),
            )]);
            frame.render_widget(Paragraph::new(hint).alignment(Alignment::Center), chunks[5]);
        }
        UpdateModalPhase::Running {
            stage_label,
            progress_pct,
            started_at,
        } => {
            let run_ms = started_at.elapsed().as_millis() as u64;
            let mut stage_spans = render_preview_spinner(state.spinner_style, run_ms, theme);
            stage_spans.push(Span::styled(
                stage_label.clone(),
                Style::default()
                    .fg(theme.text_primary)
                    .add_modifier(Modifier::BOLD),
            ));

            let bar_spans = render_tui_progress_bar(theme, *progress_pct, 32, run_ms);

            let progress = Paragraph::new(vec![
                Line::raw(""),
                Line::from(stage_spans),
                Line::raw(""),
                Line::from(bar_spans),
            ])
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true });
            frame.render_widget(progress, chunks[2]);

            let hint = Line::from(vec![Span::styled(
                "Updating safely — minicode will restart automatically...",
                Style::default().fg(theme.muted),
            )]);
            frame.render_widget(Paragraph::new(hint).alignment(Alignment::Center), chunks[5]);
        }
        UpdateModalPhase::Failed { message } => {
            let err_p = Paragraph::new(Line::from(vec![
                Span::styled(
                    "✗ ",
                    Style::default()
                        .fg(theme.destructive)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(message.clone(), Style::default().fg(theme.destructive)),
            ]))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true });
            frame.render_widget(err_p, chunks[2]);

            let close_btn = Line::from(vec![Span::styled(
                "  Close (Enter / Esc)  ",
                Style::default()
                    .bg(theme.brand_accent)
                    .fg(theme.bg_primary)
                    .add_modifier(Modifier::BOLD),
            )]);
            frame.render_widget(
                Paragraph::new(close_btn).alignment(Alignment::Center),
                chunks[4],
            );

            let hint = Line::from(vec![Span::styled(
                "Your previous binary & data backup remain untouched.",
                Style::default().fg(theme.muted),
            )]);
            frame.render_widget(Paragraph::new(hint).alignment(Alignment::Center), chunks[5]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn test_render_update_prompt_shows_brand_m_versions_and_actions() {
        let theme = Theme::default();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();

        let state = UpdatePromptModalState::new(
            ReleaseInfo {
                tag_name: "v0.7.1".to_string(),
                version: "0.7.1".to_string(),
                release_url: "https://github.com/aswin402/minicode/releases/tag/v0.7.1".to_string(),
                notes_summary: "Unified animated M logo across TUI and updater.".to_string(),
                asset_name: "minicode-x86_64-unknown-linux-gnu.tar.gz".to_string(),
                asset_download_url: "https://example.com/minicode.tar.gz".to_string(),
                checksum_url: None,
                published_at: "2026-12-05T00:00:00Z".to_string(),
            },
            SpinnerStyle::BrailleWave,
        );

        terminal
            .draw(|f| {
                render_update_prompt(f, f.area(), &theme, &state);
            })
            .unwrap();

        let buf = terminal.backend().buffer();
        let mut rendered = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                rendered.push_str(buf[(x, y)].symbol());
            }
            rendered.push('\n');
        }
        assert!(rendered.contains("████▄   ▄████"));
        assert!(rendered.contains("Update Available"));
        assert!(rendered.contains("v0.7.1"));
        assert!(rendered.contains("Update Now"));
        assert!(rendered.contains("Later"));
    }
}
