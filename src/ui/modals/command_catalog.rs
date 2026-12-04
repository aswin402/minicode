//! Command palette & slash commands catalog modal rendering.

use crate::constants::{
    COMMAND_CATALOG_HEIGHT_PCT, COMMAND_CATALOG_WIDTH_PCT, COMMAND_NAME_DISPLAY_COLS,
};
use crate::ui::layout_utils::centered_rect;
use crate::ui::modals::common::compute_scroll_offset;
use crate::ui::theme::Theme;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone)]
pub struct CommandCatalogItem {
    pub name: &'static str,
    pub category: &'static str,
    pub shortcut: &'static str,
    pub description: &'static str,
    pub example: &'static str,
}

pub const COMMAND_CATALOG_ITEMS: &[CommandCatalogItem] = &[
    CommandCatalogItem {
        name: "/goal",
        category: "Agent & Automation",
        shortcut: "",
        description:
            "Inspect, manage, or execute the active Goal Anchor and Living Execution Ledger",
        example: "/goal | /goal add <item> | /goal done <id> | /goal reset | /goal run <prompt>",
    },
    CommandCatalogItem {
        name: "/todo",
        category: "Agent & Automation",
        shortcut: "F8",
        description: "Inspect active milestone tasks and project roadmap in interactive DAG modal",
        example: "/todo | F8",
    },
    CommandCatalogItem {
        name: "/diff",
        category: "Code & Inspection",
        shortcut: "Ctrl+D",
        description: "View git changes (unstaged working tree or --cached staged)",
        example: "/diff | /diff --cached",
    },
    CommandCatalogItem {
        name: "/undo",
        category: "History & Sessions",
        shortcut: "Ctrl+U",
        description: "Revert all file modifications from previous turn",
        example: "/undo",
    },
    CommandCatalogItem {
        name: "/unlock",
        category: "History & Sessions",
        shortcut: "",
        description: "Clear the brainstorm planning write-guard (re-enable source edits & commands)",
        example: "/unlock",
    },
    CommandCatalogItem {
        name: "/blocks",
        category: "Workflows & Scaffolding",
        shortcut: "F6",
        description: "Browse, preview, and inject UI components, palettes, gradients & templates",
        example: "/blocks | /miniblocks",
    },
    CommandCatalogItem {
        name: "/tasks",
        category: "Agent & Automation",
        shortcut: "F7",
        description:
            "Background Tasks: inspect, manage, and supervise running dev servers, subagents, builds & ports",
        example: "/tasks | /tasks stop <id>",
    },
    CommandCatalogItem {
        name: "/review",
        category: "Code & Inspection",
        shortcut: "Ctrl+R",
        description: "Comprehensive code quality, security & architectural review",
        example: "/review",
    },
    CommandCatalogItem {
        name: "/doctor",
        category: "Code & Inspection",
        shortcut: "",
        description:
            "Universal multi-stack native Rust health doctor (0–100 score, AST/security/dead-code scan & .minicode/minidoctor/NEEDEDFIX.md)",
        example: "/doctor | /doctor --diff main | /doctor fix | /doctor --score",
    },
    CommandCatalogItem {
        name: "/doctor-style",
        category: "Display & Aesthetics",
        shortcut: "",
        description:
            "Customize MiniDoctor modal & inline timeline card style (10 styles: aura, nerdfont, kaomoji, emoji, ascii, posh, flutter, minimal, cyber, compact)",
        example: "/doctor-style | /doctor-style cyber | /doctor-style kaomoji",
    },
    CommandCatalogItem {
        name: "/doctor-anim",
        category: "Display & Aesthetics",
        shortcut: "",
        description:
            "Customize MiniDoctor live working animation in the timeline (pulse, radar, orbit, kaomoji, blocks, ascii)",
        example: "/doctor-anim | /doctor-anim radar | /doctor-anim kaomoji",
    },
    CommandCatalogItem {
        name: "/sticky-prompt",
        category: "Display & Aesthetics",
        shortcut: "",
        description:
            "Customize the pinned sticky prompt header style on scroll (accent_rail, clean_rule, rounded_card, compact_pill, cyber_hud, posh_ribbon, minimal_ghost, double_frame, bracket_tag, hidden)",
        example: "/sticky-prompt | /sticky-prompt rounded_card | /sticky-prompt cyber_hud",
    },
    CommandCatalogItem {
        name: "/copy",
        category: "Display & Aesthetics",
        shortcut: "Ctrl+Y",
        description: "Copy latest AI response or entire chat to system clipboard",
        example: "/copy | /copy all",
    },
    CommandCatalogItem {
        name: "/resume",
        category: "History & Sessions",
        shortcut: "Ctrl+H",
        description: "Browse & resume past workspace sessions, or resume by ID",
        example: "/resume | /resume <session_id> | /resume last",
    },
    CommandCatalogItem {
        name: "/new",
        category: "History & Sessions",
        shortcut: "Ctrl+N",
        description: "Start fresh session & reset conversation timeline",
        example: "/new",
    },
    CommandCatalogItem {
        name: "/clear",
        category: "Display & Aesthetics",
        shortcut: "",
        description: "Clear conversation timeline display",
        example: "/clear",
    },
    CommandCatalogItem {
        name: "/model",
        category: "Config & Runtime",
        shortcut: "Ctrl+L",
        description: "Switch active LLM model interactively from live provider list",
        example: "/model",
    },
    CommandCatalogItem {
        name: "/theme",
        category: "Display & Aesthetics",
        shortcut: "",
        description: "Switch TUI color theme, animation & todo layout style interactively",
        example: "/theme | /theme catppuccin",
    },
    CommandCatalogItem {
        name: "/settings",
        category: "Config & Runtime",
        shortcut: "F3",
        description: "Interactive settings modal: providers, API keys, models, autonomy & probes",
        example: "/settings | /settings autonomy | /settings probes",
    },
    CommandCatalogItem {
        name: "/stack",
        category: "Workflows & Scaffolding",
        shortcut: "",
        description: "Interactive multi-runtime stack wizard & template scaffolder (MiniKit)",
        example: "/stack nextjs | /stack react-vite",
    },
    CommandCatalogItem {
        name: "/skills",
        category: "Workflows & Scaffolding",
        shortcut: "",
        description: "Explore, search, and load domain skills and bundles into the active project",
        example: "/skills | /skills bundle list | /skills load <name>",
    },
    CommandCatalogItem {
        name: "/terminal",
        category: "Config & Runtime",
        shortcut: "Ctrl+T",
        description: "Toggle embedded persistent PTY shell terminal drawer",
        example: "/terminal",
    },
    CommandCatalogItem {
        name: "/context",
        category: "Code & Inspection",
        shortcut: "Ctrl+X",
        description: "Interactive context breakdown, zone allocations & KV-cache telemetry",
        example: "/context | /ctx | /kv | /cache",
    },
    CommandCatalogItem {
        name: "/help",
        category: "Discovery & Help",
        shortcut: "F1",
        description: "Display help cheatsheet & keyboard shortcuts modal",
        example: "/help",
    },
    CommandCatalogItem {
        name: "/commands",
        category: "Discovery & Help",
        shortcut: "",
        description: "Interactive catalog of all available slash commands & keybindings",
        example: "/commands",
    },
    CommandCatalogItem {
        name: "/exit",
        category: "Discovery & Help",
        shortcut: "Ctrl+C",
        description: "Quit minicode interactive session cleanly",
        example: "/exit",
    },
];

pub fn render_command_catalog(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    filtered_indices: &[usize],
    selected_index: usize,
    filter: &str,
) {
    let popup_area = centered_rect(COMMAND_CATALOG_WIDTH_PCT, COMMAND_CATALOG_HEIGHT_PCT, area);
    frame.render_widget(Clear, popup_area);

    let root_block = Block::default()
        .title(" ◈ minicode Slash Commands & Autonomous Intent Catalog ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_style(
            Style::default()
                .fg(theme.brand_accent)
                .bg(theme.bg_elevated),
        )
        .style(Style::default().bg(theme.bg_elevated));

    let inner_area = root_block.inner(popup_area);
    frame.render_widget(root_block, popup_area);

    let v_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(crate::constants::MODAL_SEARCH_INPUT_HEIGHT),
            Constraint::Min(8),
            Constraint::Length(1),
        ])
        .split(inner_area);

    // Search Bar
    let selected_index = selected_index.min(filtered_indices.len().saturating_sub(1));
    let count_badge = format!(
        " [{}/{}] ",
        if filtered_indices.is_empty() {
            0
        } else {
            selected_index + 1
        },
        filtered_indices.len()
    );
    let search_block = Block::default()
        .title(" ◈ Filter Commands ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.brand_accent))
        .style(Style::default().bg(theme.bg_elevated));

    let search_p = Paragraph::new(Line::from(vec![
        Span::styled(
            "❯ ",
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            filter,
            Style::default()
                .fg(theme.text_primary)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("█", Style::default().fg(theme.brand_accent)),
        Span::styled(
            format!(
                "{:>width$}",
                count_badge,
                width =
                    (v_chunks[0].width as usize).saturating_sub(UnicodeWidthStr::width(filter) + 5)
            ),
            Style::default().fg(theme.muted),
        ),
    ]))
    .block(search_block);
    frame.render_widget(search_p, v_chunks[0]);

    // Split into [Left List (42%), Right Details (58%)]
    let h_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(crate::constants::MODAL_SPLIT_PRIMARY_PERCENT),
            Constraint::Percentage(crate::constants::MODAL_SPLIT_SECONDARY_PERCENT),
        ])
        .split(v_chunks[1]);

    let list_block = Block::default()
        .title(" Commands ")
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(theme.bg_elevated));

    let mut list_lines = Vec::new();
    let max_visible = (h_chunks[0].height as usize).saturating_sub(2).max(1);
    let scroll_offset = compute_scroll_offset(selected_index, max_visible);

    for (idx_rel, &item_idx) in filtered_indices
        .iter()
        .skip(scroll_offset)
        .take(max_visible)
        .enumerate()
    {
        let real_idx = scroll_offset + idx_rel;
        let item = &COMMAND_CATALOG_ITEMS[item_idx];
        let is_selected = real_idx == selected_index;

        let cursor = if is_selected { "▸ " } else { "  " };
        let name_style = if is_selected {
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.text_primary)
        };

        let shortcut_style = Style::default().fg(theme.warning);
        let shortcut_str = if item.shortcut.is_empty() {
            String::new()
        } else {
            format!(" [{}]", item.shortcut)
        };

        list_lines.push(Line::from(vec![
            Span::styled(
                cursor,
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{:<width$}", item.name, width = COMMAND_NAME_DISPLAY_COLS),
                name_style,
            ),
            Span::styled(shortcut_str, shortcut_style),
        ]));
    }

    if filtered_indices.is_empty() {
        list_lines.push(Line::from(Span::styled(
            "  No matching commands found",
            Style::default().fg(theme.muted),
        )));
    }

    let left_p = Paragraph::new(list_lines).block(list_block);
    frame.render_widget(left_p, h_chunks[0]);

    // Right Details Pane
    let mut detail_lines = Vec::new();
    if let Some(&selected_item_idx) = filtered_indices.get(selected_index) {
        let cmd = &COMMAND_CATALOG_ITEMS[selected_item_idx];

        detail_lines.push(Line::from(vec![
            Span::styled(
                cmd.name,
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  •  {}", cmd.category),
                Style::default().fg(theme.muted),
            ),
        ]));
        detail_lines.push(Line::from(""));

        if !cmd.shortcut.is_empty() {
            detail_lines.push(Line::from(vec![
                Span::styled(
                    "◆ Shortcut: ",
                    Style::default()
                        .fg(theme.warning)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(cmd.shortcut, Style::default().fg(theme.text_primary)),
            ]));
            detail_lines.push(Line::from(""));
        }

        detail_lines.push(Line::from(vec![Span::styled(
            "◈ Description:",
            Style::default()
                .fg(theme.success)
                .add_modifier(Modifier::BOLD),
        )]));
        detail_lines.push(Line::from(vec![Span::styled(
            format!("  {}", cmd.description),
            Style::default().fg(theme.text_primary),
        )]));
        detail_lines.push(Line::from(""));

        detail_lines.push(Line::from(vec![Span::styled(
            "◈ Usage Example:",
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD),
        )]));
        detail_lines.push(Line::from(vec![Span::styled(
            format!("  {}", cmd.example),
            Style::default()
                .fg(theme.muted)
                .add_modifier(Modifier::ITALIC),
        )]));
        detail_lines.push(Line::from(""));

        detail_lines.push(Line::from(vec![Span::styled(
            "◉ Autonomous Intent Routing:",
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD),
        )]));
        detail_lines.push(Line::from(vec![Span::styled(
            "  You can type natural language in the prompt dock. minicode's",
            Style::default().fg(theme.muted),
        )]));
        detail_lines.push(Line::from(vec![Span::styled(
            "  intent router will recognize and trigger this workflow automatically.",
            Style::default().fg(theme.muted),
        )]));
    }

    let right_p = Paragraph::new(detail_lines);
    frame.render_widget(right_p, h_chunks[1]);

    let footer = Line::from(vec![
        Span::styled("  Type ", Style::default().fg(theme.brand_accent)),
        Span::styled("filter   ", Style::default().fg(theme.muted)),
        Span::styled("↑/↓ ", Style::default().fg(theme.brand_accent)),
        Span::styled("navigate   ", Style::default().fg(theme.muted)),
        Span::styled("Enter ", Style::default().fg(theme.brand_accent)),
        Span::styled("open command   ", Style::default().fg(theme.muted)),
        Span::styled("Esc ", Style::default().fg(theme.brand_accent)),
        Span::styled("← back", Style::default().fg(theme.muted)),
    ]);
    frame.render_widget(Paragraph::new(footer), v_chunks[2]);
}
