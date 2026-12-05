//! Interactive startup self-update prompt modal (`Update Now` / `Later` / `Skip`).

use crate::ui::animation::BRAILLE_SPINNER_FRAMES;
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
}

impl UpdatePromptModalState {
    #[must_use]
    pub fn new(release: ReleaseInfo) -> Self {
        Self {
            release,
            selected_action: 0,
            phase: UpdateModalPhase::Prompt,
        }
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        matches!(self.phase, UpdateModalPhase::Running { .. })
    }
}

pub fn render_update_prompt(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    state: &UpdatePromptModalState,
) {
    let width = 64u16.min(area.width.saturating_sub(2));
    let height = 14u16.min(area.height.saturating_sub(2));
    if width < 28 || height < 8 {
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
            Constraint::Length(1), // 0: Version jump header
            Constraint::Length(1), // 1: Safety guarantee (backup + SHA-256)
            Constraint::Length(1), // 2: Spacer
            Constraint::Min(3),    // 3: Release notes / live progress / error
            Constraint::Length(1), // 4: Spacer
            Constraint::Length(1), // 5: Action buttons
            Constraint::Length(1), // 6: Key hint footer
        ])
        .split(inner);

    // 0. Version jump header
    let ver_line = Line::from(vec![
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
        Span::styled(
            "  is ready to install",
            Style::default().fg(theme.text_primary),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(ver_line).alignment(Alignment::Center),
        chunks[0],
    );

    // 1. Safety guarantee line
    let safety = Line::from(vec![Span::styled(
        "Auto-backs up config, vault & binary · SHA-256 verified · Seamless restart",
        Style::default().fg(theme.muted),
    )]);
    frame.render_widget(
        Paragraph::new(safety).alignment(Alignment::Center),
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
                chunks[3],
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
                chunks[5],
            );

            let hint = Line::from(vec![Span::styled(
                "←/→ select · Enter confirm · [u] update · [l/Esc] later · [s] skip",
                Style::default().fg(theme.muted),
            )]);
            frame.render_widget(Paragraph::new(hint).alignment(Alignment::Center), chunks[6]);
        }
        UpdateModalPhase::Running {
            stage_label,
            started_at,
        } => {
            let frame_idx =
                ((started_at.elapsed().as_millis() / 90) as usize) % BRAILLE_SPINNER_FRAMES.len();
            let spinner = BRAILLE_SPINNER_FRAMES[frame_idx];
            let progress = Paragraph::new(vec![
                Line::raw(""),
                Line::from(vec![
                    Span::styled(
                        format!("{spinner}  "),
                        Style::default().fg(theme.info).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        stage_label.clone(),
                        Style::default()
                            .fg(theme.text_primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
            ])
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true });
            frame.render_widget(progress, chunks[3]);

            let hint = Line::from(vec![Span::styled(
                "Updating safely in background — minicode will restart automatically...",
                Style::default().fg(theme.muted),
            )]);
            frame.render_widget(Paragraph::new(hint).alignment(Alignment::Center), chunks[6]);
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
            frame.render_widget(err_p, chunks[3]);

            let close_btn = Line::from(vec![Span::styled(
                "  Close (Enter / Esc)  ",
                Style::default()
                    .bg(theme.brand_accent)
                    .fg(theme.bg_primary)
                    .add_modifier(Modifier::BOLD),
            )]);
            frame.render_widget(
                Paragraph::new(close_btn).alignment(Alignment::Center),
                chunks[5],
            );

            let hint = Line::from(vec![Span::styled(
                "Your previous binary & data backup remain untouched.",
                Style::default().fg(theme.muted),
            )]);
            frame.render_widget(Paragraph::new(hint).alignment(Alignment::Center), chunks[6]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn test_render_update_prompt_shows_versions_and_actions() {
        let theme = Theme::default();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();

        let state = UpdatePromptModalState::new(ReleaseInfo {
            tag_name: "v0.7.0".to_string(),
            version: "0.7.0".to_string(),
            release_url: "https://github.com/aswin402/minicode/releases/tag/v0.7.0".to_string(),
            notes_summary: "Added animated stag logo and native self-updater.".to_string(),
            asset_name: "minicode-x86_64-unknown-linux-gnu.tar.gz".to_string(),
            asset_download_url: "https://example.com/minicode.tar.gz".to_string(),
            checksum_url: None,
            published_at: "2026-12-05T00:00:00Z".to_string(),
        });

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
        assert!(rendered.contains("Update Available"));
        assert!(rendered.contains("v0.7.0"));
        assert!(rendered.contains("Update Now"));
        assert!(rendered.contains("Later"));
    }
}
