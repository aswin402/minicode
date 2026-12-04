use crate::constants::{
    COMMAND_PALETTE_HEIGHT, COMMAND_PALETTE_MAX_WIDTH, COMMAND_PALETTE_MIN_WIDTH,
    COMMAND_PALETTE_WIDTH_PCT, COMPACT_MENU_MAX_ROWS, DEFAULT_INPUT_PLACEHOLDER,
    GBOARD_STRIP_MAX_CHIPS, INTELLISENSE_MAX_POPUP_ITEMS, INTELLISENSE_POPUP_MAX_WIDTH,
    INTELLISENSE_POPUP_MIN_WIDTH,
};
use crate::ui::intellisense::{
    extract_first_ghost_word, parse_at_mention_query, CompletionCandidate, IntellisenseEngine,
    MentionFilter, MenuStyle, PromptHistory, TriggerKind, TriggerToken,
};
use crate::ui::prompt_corpus::is_slash_command_input;
use crate::ui::theme::Theme;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;
use tui_textarea::TextArea;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Categories for organizing palette commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandCategory {
    All,
    System,
    Intelligence,
    Tools,
}

impl CommandCategory {
    pub fn all() -> &'static [CommandCategory] {
        &[
            CommandCategory::All,
            CommandCategory::System,
            CommandCategory::Intelligence,
            CommandCategory::Tools,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            CommandCategory::All => "All",
            CommandCategory::System => "System",
            CommandCategory::Intelligence => "Intelligence",
            CommandCategory::Tools => "Tools",
        }
    }
}

/// A command item displayed in the floating spotlight palette.
#[derive(Debug, Clone, Copy)]
pub struct PaletteCommand {
    pub slash_name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub category: CommandCategory,
    pub shortcut: Option<&'static str>,
}

pub const PALETTE_COMMANDS: &[PaletteCommand] = &[
    // System Commands
    PaletteCommand {
        slash_name: "/commands",
        title: "Command Catalog",
        description: "Interactive catalog of all slash commands & shortcuts",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/resume",
        title: "Resume Session",
        description: "Browse & reload past workspace sessions",
        category: CommandCategory::System,
        shortcut: Some("Ctrl+H"),
    },
    PaletteCommand {
        slash_name: "/new",
        title: "New Session",
        description: "Start fresh session & reset conversation",
        category: CommandCategory::System,
        shortcut: Some("Ctrl+N"),
    },
    PaletteCommand {
        slash_name: "/model",
        title: "Switch Model",
        description: "Choose AI model or provider interactively",
        category: CommandCategory::System,
        shortcut: Some("Ctrl+L"),
    },
    PaletteCommand {
        slash_name: "/fav",
        title: "Favorite Models",
        description: "Open saved favorite models across providers (/fav, /fav add, /fav rm)",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/temp",
        title: "Effort / Temp Level",
        description:
            "Cycle or set low / medium / high effort & temperature (/temp low|medium|high)",
        category: CommandCategory::System,
        shortcut: Some("Shift+Tab"),
    },
    PaletteCommand {
        slash_name: "/caveman",
        title: "Caveman Mode",
        description: "Open Caveman Mode settings (enable/disable and select lite, full, or ultra)",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/settings",
        title: "Settings & Providers",
        description: "Interactive settings modal: providers, API keys, models & autonomy",
        category: CommandCategory::System,
        shortcut: Some("F3"),
    },
    PaletteCommand {
        slash_name: "/theme",
        title: "Theme Selector",
        description: "Switch TUI color theme, animation & todo layout style",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/menu",
        title: "Intellisense Menu Style",
        description:
            "Select autocomplete & command menu style (minimal, ascii, icons, emoji, kaomoji, compact)",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/clear",
        title: "Clear Timeline",
        description: "Clear active conversation timeline messages",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/help",
        title: "Help & Shortcuts",
        description: "Interactive keyboard shortcuts cheatsheet",
        category: CommandCategory::System,
        shortcut: Some("F1"),
    },
    PaletteCommand {
        slash_name: "/exit",
        title: "Exit minicode",
        description: "Quit minicode interactive session cleanly",
        category: CommandCategory::System,
        shortcut: Some("Ctrl+C"),
    },
    // Intelligence Commands
    PaletteCommand {
        slash_name: "/goal",
        title: "Autonomous Goal",
        description: "Open Goal Anchor & Living Execution Ledger dialog",
        category: CommandCategory::Intelligence,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/todo",
        title: "Todo & Milestone DAG",
        description: "Inspect active milestone tasks and project roadmap modal",
        category: CommandCategory::Intelligence,
        shortcut: Some("F8"),
    },
    PaletteCommand {
        slash_name: "/review",
        title: "Code Review",
        description: "Open interactive Code Review & Security Audit dialog",
        category: CommandCategory::Intelligence,
        shortcut: Some("Ctrl+R"),
    },
    PaletteCommand {
        slash_name: "/doctor",
        title: "MiniDoctor Health Scan",
        description: "Universal native Rust stack doctor (0-100 score, AST/security/dead-code & .minicode/minidoctor/NEEDEDFIX.md)",
        category: CommandCategory::Intelligence,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/doctor-style",
        title: "MiniDoctor UI Style",
        description: "Switch /doctor & inline MiniDoctor card style (aura, nerdfont, kaomoji, emoji, ascii, posh, flutter, minimal, cyber, compact)",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/doctor-anim",
        title: "MiniDoctor Working Animation",
        description: "Switch MiniDoctor live scanning animation (pulse, radar, orbit, kaomoji, blocks, ascii)",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/sticky-prompt",
        title: "Sticky Prompt Style",
        description: "Switch pinned scroll prompt header style (accent_rail, clean_rule, rounded_card, compact_pill, cyber_hud, posh_ribbon, minimal_ghost, double_frame, bracket_tag, hidden)",
        category: CommandCategory::System,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/context",
        title: "Context Inspector",
        description: "Interactive context breakdown, zone allocations & KV-cache",
        category: CommandCategory::Intelligence,
        shortcut: Some("Ctrl+X"),
    },
    // Tools Commands
    PaletteCommand {
        slash_name: "/diff",
        title: "Git Diff Viewer",
        description: "Interactive split/unified git diff viewer & staging",
        category: CommandCategory::Tools,
        shortcut: Some("Ctrl+D"),
    },
    PaletteCommand {
        slash_name: "/undo",
        title: "Undo Changes",
        description: "Revert file modifications from previous turn",
        category: CommandCategory::Tools,
        shortcut: Some("Ctrl+U"),
    },
    PaletteCommand {
        slash_name: "/blocks",
        title: "MiniBlocks Warehouse",
        description: "Browse, preview, and inject UI components, palettes & templates",
        category: CommandCategory::Tools,
        shortcut: Some("F6"),
    },
    PaletteCommand {
        slash_name: "/stack",
        title: "Scaffold Stack",
        description: "Interactive MiniKit multi-runtime stack wizard",
        category: CommandCategory::Tools,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/skills",
        title: "Domain Skills",
        description: "Browse domain-specific skills, bundles & architectural patterns",
        category: CommandCategory::Tools,
        shortcut: None,
    },
    PaletteCommand {
        slash_name: "/terminal",
        title: "Toggle Terminal",
        description: "Toggle embedded persistent PTY shell terminal drawer",
        category: CommandCategory::Tools,
        shortcut: Some("Ctrl+T"),
    },
    PaletteCommand {
        slash_name: "/copy",
        title: "Copy Transcript",
        description: "Copy latest response or whole transcript to clipboard",
        category: CommandCategory::Tools,
        shortcut: Some("Ctrl+Y"),
    },
    PaletteCommand {
        slash_name: "/tasks",
        title: "Background Tasks",
        description: "Inspect and manage running dev servers, background tasks & ports",
        category: CommandCategory::Tools,
        shortcut: Some("F7"),
    },
];

/// A collapsed block representing a multiline paste (> 5 lines).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastedBlock {
    pub id: usize,
    pub placeholder: String,
    pub full_text: String,
    pub line_count: usize,
}

/// An attached image pasted into the input dock (`[img 1]`, `[img 2]`, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastedImage {
    pub id: usize,
    pub placeholder: String,
    pub file_path: String,
    pub media_type: String,
    pub ext: String,
    pub dimensions: Option<(u32, u32)>,
    pub size_bytes: usize,
}

/// Prompt submission containing both the visual display version (with placeholders)
/// and the full version (with placeholders expanded back to the original text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptSubmission {
    pub display: String,
    pub full: String,
}

pub struct InputDock<'a> {
    pub textarea: TextArea<'a>,
    pub slash_selected_index: usize,
    pub category_index: usize,
    pub last_width: std::cell::Cell<u16>,
    pub last_render_area: std::cell::Cell<Option<Rect>>,
    pub pasted_blocks: Vec<PastedBlock>,
    pub next_block_id: usize,
    pub pasted_images: Vec<PastedImage>,
    pub next_image_id: usize,
    pub history: PromptHistory,
    pub intellisense: IntellisenseEngine,
    pub menu_style: MenuStyle,
    pub box_style: crate::config::InputBoxStyle,
    pub workspace_root: Option<std::path::PathBuf>,
    pub slash_usage_counts: std::collections::HashMap<String, u32>,
}

impl<'a> Default for InputDock<'a> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> InputDock<'a> {
    fn new_configured_textarea(lines: Vec<String>) -> TextArea<'a> {
        let mut textarea = if lines.is_empty() {
            TextArea::default()
        } else {
            TextArea::new(lines)
        };
        textarea.set_placeholder_text(DEFAULT_INPUT_PLACEHOLDER);
        textarea.set_cursor_line_style(Style::default());
        textarea
    }

    pub fn new() -> Self {
        Self {
            textarea: Self::new_configured_textarea(Vec::new()),
            slash_selected_index: 0,
            category_index: 0,
            last_width: std::cell::Cell::new(80),
            last_render_area: std::cell::Cell::new(None),
            pasted_blocks: Vec::new(),
            next_block_id: 1,
            pasted_images: Vec::new(),
            next_image_id: 1,
            history: PromptHistory::new(),
            intellisense: IntellisenseEngine::new(),
            menu_style: MenuStyle::default(),
            box_style: crate::config::InputBoxStyle::default(),
            workspace_root: None,
            slash_usage_counts: std::collections::HashMap::new(),
        }
    }

    /// Initializes the input dock bound to a workspace root, preloading persistent prompt history.
    pub fn new_with_workspace(workspace_root: &std::path::Path) -> Self {
        let mut dock = Self::new();
        dock.set_workspace_root(workspace_root);
        dock
    }

    /// Initializes the input dock bound to both a workspace root and an explicit global corpus directory.
    pub fn new_with_global_corpus(
        workspace_root: &std::path::Path,
        global_corpus_dir: &std::path::Path,
    ) -> Self {
        let mut dock = Self::new();
        dock.workspace_root = Some(workspace_root.to_path_buf());
        dock.history
            .load_with_global_dir(workspace_root, Some(global_corpus_dir.to_path_buf()));
        dock
    }

    /// Binds the workspace root and loads workspace + global conversational prompt history.
    pub fn set_workspace_root(&mut self, workspace_root: &std::path::Path) {
        self.workspace_root = Some(workspace_root.to_path_buf());
        self.history.load_from_workspace(workspace_root);
    }

    /// Replaces the textarea contents with `text`, resets history navigation cursor, and positions the cursor at EOL.
    pub fn set_text(&mut self, text: &str) {
        self.history.reset_navigation();
        self.set_text_preserving_history_cursor(text);
    }

    fn set_text_preserving_history_cursor(&mut self, text: &str) {
        let lines: Vec<String> = if text.is_empty() {
            Vec::new()
        } else {
            text.split('\n').map(str::to_string).collect()
        };
        let last_row = lines.len().saturating_sub(1);
        let last_col = lines.last().map_or(0, |l| l.chars().count());
        let mut ta = Self::new_configured_textarea(lines);
        ta.move_cursor(tui_textarea::CursorMove::Jump(
            last_row as u16,
            last_col as u16,
        ));
        self.textarea = ta;
        self.auto_wrap();
    }

    /// Returns the required dynamic height for the input dock (border top + lines + border bottom)
    pub fn required_height(&self) -> u16 {
        let num_lines = self.textarea.lines().len().clamp(1, 5);
        (num_lines as u16) + 2
    }

    /// Automatically wraps lines that exceed the visible input dock width
    pub fn auto_wrap(&mut self) {
        if self.has_active_slash_query() {
            return;
        }

        let width = self.last_width.get();
        // Leave 2 cols for cursor buffer and safety
        let max_width = (width.saturating_sub(2) as usize).max(20);

        let (mut cursor_row, mut cursor_col) = self.textarea.cursor();
        let mut lines = self.textarea.lines().to_vec();
        if lines.is_empty() {
            return;
        }

        let mut changed = false;
        let mut r = 0;
        while r < lines.len() {
            let line_width = UnicodeWidthStr::width(lines[r].as_str());
            if line_width > max_width {
                let current = &lines[r];

                // Find the last space at or before max_width chars, ignoring spaces inside bracketed blocks '[...]'
                let mut current_w = 0;
                let mut last_space_char_idx = None;
                let mut in_bracket = false;

                for (char_idx, ch) in current.chars().enumerate() {
                    if ch == '[' {
                        in_bracket = true;
                    } else if ch == ']' {
                        in_bracket = false;
                    }

                    current_w += UnicodeWidthChar::width(ch).unwrap_or(1);
                    if ch == ' ' && !in_bracket && current_w <= max_width {
                        last_space_char_idx = Some(char_idx);
                    }
                    if current_w > max_width {
                        break;
                    }
                }

                let char_break = match last_space_char_idx {
                    Some(idx) => idx,
                    None => {
                        // If no space outside brackets, check if a bracket started before max_width to break before it
                        let mut bracket_start_idx = None;
                        for (char_idx, ch) in current.chars().enumerate() {
                            if ch == '[' && char_idx > 0 {
                                bracket_start_idx = Some(char_idx);
                            }
                        }
                        if let Some(b_idx) = bracket_start_idx {
                            b_idx
                        } else {
                            // Hard break at max_width
                            let mut w = 0;
                            let mut hard_idx = 0;
                            for (char_idx, ch) in current.chars().enumerate() {
                                let cw = UnicodeWidthChar::width(ch).unwrap_or(1);
                                if w + cw > max_width {
                                    break;
                                }
                                w += cw;
                                hard_idx = char_idx + 1;
                            }
                            hard_idx.max(1)
                        }
                    }
                };

                let char_vec: Vec<char> = current.chars().collect();
                let first_part: String = char_vec[..char_break].iter().collect();
                let rest_start = if char_break < char_vec.len() && char_vec[char_break] == ' ' {
                    char_break + 1
                } else {
                    char_break
                };
                let second_part: String = char_vec[rest_start..].iter().collect();

                lines[r] = first_part;
                if r + 1 < lines.len() {
                    lines[r + 1] = if second_part.is_empty() {
                        lines[r + 1].clone()
                    } else {
                        format!("{} {}", second_part, lines[r + 1])
                    };
                } else {
                    lines.push(second_part);
                }

                // Adjust cursor if cursor was on this row
                if cursor_row == r {
                    if cursor_col > char_break {
                        cursor_row = r + 1;
                        cursor_col = cursor_col.saturating_sub(rest_start);
                    }
                } else if cursor_row > r {
                    cursor_row += 1;
                }

                changed = true;
            }
            r += 1;
        }

        if changed {
            let mut new_ta = Self::new_configured_textarea(lines);
            new_ta.move_cursor(tui_textarea::CursorMove::Jump(
                cursor_row as u16,
                cursor_col as u16,
            ));
            self.textarea = new_ta;
        }
    }

    /// Resets the input dock textarea to an empty prompt state
    pub fn reset(&mut self) {
        self.textarea = Self::new_configured_textarea(Vec::new());
        self.slash_selected_index = 0;
        self.intellisense.selected_index = 0;
        self.intellisense.mention_filter = MentionFilter::All;
        self.intellisense.dismissed_for_query = None;
        self.intellisense.popup_explicitly_focused = false;
        self.history.reset_navigation();
        self.pasted_blocks.clear();
        self.next_block_id = 1;
        self.pasted_images.clear();
        self.next_image_id = 1;
    }

    /// Returns the full text in the input dock (joining lines with newline)
    pub fn get_text(&self) -> String {
        self.textarea.lines().join("\n")
    }

    /// Checks whether the input dock has no user text typed into it
    pub fn is_empty(&self) -> bool {
        self.textarea.lines().iter().all(|l| l.trim().is_empty())
    }

    /// Persists an image into `.minicode/attachments/` and inserts `[img N]` into the textarea
    pub fn attach_image_bytes(
        &mut self,
        bytes: &[u8],
        media_type: &str,
        ext: &str,
        dimensions: Option<(u32, u32)>,
        workspace_root: &std::path::Path,
    ) -> Result<PastedImage, String> {
        let img_id = self.next_image_id;
        self.next_image_id += 1;

        let attach_dir = workspace_root.join(".minicode").join("attachments");
        std::fs::create_dir_all(&attach_dir)
            .map_err(|e| format!("Failed to create .minicode/attachments: {}", e))?;

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let filename = format!("img_{}_{}.{}", ts, img_id, ext);
        let full_path = attach_dir.join(&filename);
        std::fs::write(&full_path, bytes)
            .map_err(|e| format!("Failed to save pasted image: {}", e))?;

        let rel_path = format!(".minicode/attachments/{}", filename);
        let placeholder = format!("[img {}]", img_id);

        let pasted = PastedImage {
            id: img_id,
            placeholder: placeholder.clone(),
            file_path: rel_path,
            media_type: media_type.to_string(),
            ext: ext.to_string(),
            dimensions,
            size_bytes: bytes.len(),
        };

        self.pasted_images.push(pasted.clone());
        self.textarea.insert_str(&placeholder);
        self.textarea.insert_str(" ");
        self.auto_wrap();

        Ok(pasted)
    }

    /// Attaches an existing image file from disk and inserts `[img N]` into the textarea
    pub fn attach_image_path(
        &mut self,
        path: &std::path::Path,
        workspace_root: &std::path::Path,
    ) -> Result<PastedImage, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("Failed to read image '{}': {}", path.display(), e))?;
        let (media_type, ext, dimensions) = crate::ui::clipboard::inspect_image_bytes(&bytes)
            .ok_or_else(|| {
                format!(
                    "File '{}' is not a valid PNG, JPEG, GIF, or WebP image",
                    path.display()
                )
            })?;
        self.attach_image_bytes(&bytes, media_type, ext, dimensions, workspace_root)
    }

    /// Reads the OS clipboard (`Ctrl+V` / `Alt+V`).
    /// - If the clipboard holds an image (or copied image file URI), saves it and inserts `[img N]`.
    /// - If the clipboard holds text, delegates to `handle_paste_with_workspace`.
    pub fn handle_clipboard_paste(
        &mut self,
        workspace_root: &std::path::Path,
    ) -> Option<PastedImage> {
        match crate::ui::clipboard::read_from_clipboard(workspace_root)? {
            crate::ui::clipboard::ClipboardPasteResult::Image {
                bytes,
                media_type,
                ext,
                dimensions,
                ..
            } => self
                .attach_image_bytes(&bytes, &media_type, &ext, dimensions, workspace_root)
                .ok(),
            crate::ui::clipboard::ClipboardPasteResult::Text(text) => {
                self.handle_paste_with_workspace(&text, Some(workspace_root))
            }
        }
    }

    /// Handles bracketed paste events with optional workspace root for image path / drag-and-drop detection.
    pub fn handle_paste_with_workspace(
        &mut self,
        text: &str,
        workspace_root: Option<&std::path::Path>,
    ) -> Option<PastedImage> {
        if text.is_empty() {
            return None;
        }

        if let Some(root) = workspace_root {
            if let Some(img_path) = crate::ui::clipboard::resolve_pasted_image_path(text, root) {
                if let Ok(pasted_img) = self.attach_image_path(&img_path, root) {
                    return Some(pasted_img);
                }
            }
        }

        self.handle_paste(text);
        None
    }

    /// Handles bracketed paste events.
    /// - If <= 5 lines: pastes full content directly into the textarea (dock height adjusts dynamically up to 5 lines).
    /// - If > 5 lines: collapses into a clean preview placeholder: `[<preview words> ..... +<line_count> lines]`,
    ///   storing the raw full text in `pasted_blocks` to be expanded on submission.
    pub fn handle_paste(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }

        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let line_count = normalized.lines().count();

        if line_count <= 5 {
            // Paste directly into the textarea
            let parts: Vec<&str> = normalized.split('\n').collect();
            for (i, part) in parts.iter().enumerate() {
                if i > 0 {
                    self.textarea.insert_newline();
                }
                self.textarea.insert_str(part);
            }
            self.auto_wrap();
        } else {
            // Collapse into a preview placeholder
            let first_non_empty = normalized
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("snippet");
            let trimmed = first_non_empty.trim();
            let preview = if trimmed.chars().count() > 24 {
                let s: String = trimmed.chars().take(24).collect();
                format!("{}…", s.trim_end())
            } else {
                trimmed.to_string()
            };

            let block_id = self.next_block_id;
            self.next_block_id += 1;

            let placeholder = format!("[{} ..... +{} lines]", preview, line_count);

            self.pasted_blocks.push(PastedBlock {
                id: block_id,
                placeholder: placeholder.clone(),
                full_text: normalized,
                line_count,
            });

            self.textarea.insert_str(&placeholder);
            self.textarea.insert_str(" ");
            self.auto_wrap();
        }
    }

    /// Synchronizes `pasted_images` and `pasted_blocks` with current textarea text so removed `[img N]` tokens clean up their state.
    pub fn sync_pasted_placeholders(&mut self) {
        let current = self.get_text();
        self.pasted_images
            .retain(|img| current.contains(&img.placeholder));
        if self.pasted_images.is_empty() {
            self.next_image_id = 1;
        }
        self.pasted_blocks
            .retain(|blk| current.contains(&blk.placeholder));
        if self.pasted_blocks.is_empty() {
            self.next_block_id = 1;
        }
    }

    /// Atomically deletes an entire `[img N]` (or `[... +N lines]`) token if the cursor is right at its end when Backspace is pressed.
    fn try_atomic_backspace_placeholder(&mut self) -> bool {
        let (row, col) = self.textarea.cursor();
        let lines = self.textarea.lines();
        let Some(line) = lines.get(row) else {
            return false;
        };
        let chars: Vec<char> = line.chars().collect();
        if col == 0 || col > chars.len() {
            return false;
        }
        let prefix: String = chars[..col].iter().collect();

        // Check if cursor is right after `[img N]` / `[... +N lines]` or followed by a single space
        let (check_prefix, extra_space_chars) = match prefix.strip_suffix(' ') {
            Some(stripped) => (stripped, 1usize),
            None => (prefix.as_str(), 0usize),
        };
        let matched_len = self
            .pasted_images
            .iter()
            .map(|img| img.placeholder.as_str())
            .chain(
                self.pasted_blocks
                    .iter()
                    .map(|blk| blk.placeholder.as_str()),
            )
            .find(|ph| check_prefix.ends_with(ph))
            .map(|ph| ph.chars().count() + extra_space_chars);

        if let Some(del_chars) = matched_len {
            for _ in 0..del_chars {
                self.textarea.delete_char();
            }
            self.sync_pasted_placeholders();
            return true;
        }
        false
    }

    /// Resolves the typed text against any collapsed paste blocks, attached `[img N]` images,
    /// and `@`-mentioned project images & AST symbols (`<attached_images>` + `<mentioned_symbols>`).
    /// Returns `PromptSubmission { display, full }`.
    pub fn resolve_submission(&self, text: &str) -> PromptSubmission {
        let display = text.trim().to_string();
        let mut full = display.clone();

        for block in &self.pasted_blocks {
            if let Some(pos) = full.find(&block.placeholder) {
                full.replace_range(pos..pos + block.placeholder.len(), &block.full_text);
            }
        }

        let active_images: Vec<&PastedImage> = self
            .pasted_images
            .iter()
            .filter(|img| display.contains(&img.placeholder))
            .collect();

        let resolved_mentions = self
            .intellisense
            .resolve_prompt_mentions_readonly(&display, self.workspace_root.as_deref());

        if !active_images.is_empty() || !resolved_mentions.images.is_empty() {
            let mut img_block = String::from("\n\n<attached_images>\n");
            let mut seen_paths = std::collections::HashSet::new();
            for img in &active_images {
                seen_paths.insert(img.file_path.to_lowercase());
                let kb = (img.size_bytes.max(1024) / 1024).max(1);
                let dim_str = img
                    .dimensions
                    .map(|(w, h)| format!("{}x{}, ", w, h))
                    .unwrap_or_default();
                img_block.push_str(&format!(
                    "- {}: path=\"{}\" ({}{}, {} KB)\n",
                    img.placeholder, img.file_path, dim_str, img.media_type, kb
                ));
            }
            for mentioned_img in &resolved_mentions.images {
                if seen_paths.insert(mentioned_img.rel_path.to_lowercase()) {
                    let kb = (mentioned_img.size_bytes.max(1024) / 1024).max(1);
                    let dim_str = mentioned_img
                        .dimensions
                        .map(|(w, h)| format!("{}x{}, ", w, h))
                        .unwrap_or_default();
                    img_block.push_str(&format!(
                        "- @{}: path=\"{}\" ({}{}, {} KB)\n",
                        mentioned_img.rel_path,
                        mentioned_img.rel_path,
                        dim_str,
                        mentioned_img.media_type,
                        kb
                    ));
                }
            }
            img_block.push_str("</attached_images>");
            full.push_str(&img_block);
        }

        if !resolved_mentions.symbols.is_empty() {
            let mut sym_block = String::from("\n\n<mentioned_symbols>\n");
            for sym in &resolved_mentions.symbols {
                let sig_part = if sym.signature.is_empty() {
                    String::new()
                } else {
                    format!(" — `{}`", sym.signature)
                };
                sym_block.push_str(&format!(
                    "- {}: {} in `{}` (lines {}-{}){}\n",
                    sym.insert_token,
                    sym.kind_badge,
                    sym.rel_file,
                    sym.start_line,
                    sym.end_line,
                    sig_part
                ));
            }
            sym_block.push_str("</mentioned_symbols>");
            full.push_str(&sym_block);
        }

        PromptSubmission { display, full }
    }

    /// Checks if the input starts with '/' and is actively triggering the command palette.
    ///
    /// Suppressed whenever the user is navigating prompt history (`self.history.cursor.is_some()`)
    /// so `Up`/`Down` recall can never be trapped inside the `/` menu.
    pub fn has_active_slash_query(&self) -> bool {
        if self.history.cursor.is_some() {
            return false;
        }
        let lines = self.textarea.lines();
        if lines.len() > 1 {
            return false;
        }
        if let Some(first_line) = lines.first() {
            let trimmed = first_line.trim();
            if trimmed == "/" {
                return true;
            }
            is_slash_command_input(trimmed) && !trimmed.contains(' ')
        } else {
            false
        }
    }

    /// Returns matching slash command candidates filtered by search query and active category
    pub fn matching_palette_commands(&self) -> Vec<&'static PaletteCommand> {
        let lines = self.textarea.lines();
        let query = if let Some(first_line) = lines.first() {
            let trimmed = first_line.trim();
            if let Some(stripped) = trimmed.strip_prefix('/') {
                stripped.to_lowercase()
            } else {
                return Vec::new();
            }
        } else {
            return Vec::new();
        };

        let selected_category =
            CommandCategory::all()[self.category_index % CommandCategory::all().len()];

        let mut results: Vec<&'static PaletteCommand> = PALETTE_COMMANDS
            .iter()
            .filter(|cmd| {
                // Category filter
                let matches_category = match selected_category {
                    CommandCategory::All => true,
                    cat => cmd.category == cat,
                };

                if !matches_category {
                    return false;
                }

                // Query filter
                if query.is_empty() {
                    return true;
                }

                let name = cmd.slash_name.trim_start_matches('/');
                contains_ascii_case_insensitive(name, &query)
                    || contains_ascii_case_insensitive(cmd.title, &query)
                    || contains_ascii_case_insensitive(cmd.description, &query)
                    || cmd
                        .shortcut
                        .is_some_and(|s| contains_ascii_case_insensitive(s, &query))
            })
            .collect();

        if !query.is_empty() {
            results.sort_by_key(|cmd| {
                let name = cmd.slash_name.trim_start_matches('/');
                let usage = self
                    .slash_usage_counts
                    .get(cmd.slash_name)
                    .copied()
                    .unwrap_or(0);
                let tier = if name.eq_ignore_ascii_case(&query) {
                    0
                } else if starts_with_ascii_case_insensitive(name, &query) {
                    1
                } else if starts_with_ascii_case_insensitive(cmd.title, &query) {
                    2
                } else if contains_ascii_case_insensitive(name, &query) {
                    3
                } else if contains_ascii_case_insensitive(cmd.title, &query) {
                    4
                } else if contains_ascii_case_insensitive(cmd.description, &query) {
                    5
                } else {
                    6
                };
                (tier, std::cmp::Reverse(usage))
            });
        } else if !self.slash_usage_counts.is_empty() {
            results.sort_by_key(|cmd| {
                std::cmp::Reverse(
                    self.slash_usage_counts
                        .get(cmd.slash_name)
                        .copied()
                        .unwrap_or(0),
                )
            });
        }

        results
    }

    /// Returns the currently selected palette command candidate
    #[allow(dead_code)]
    pub fn selected_palette_command(&self) -> Option<&'static PaletteCommand> {
        let matches = self.matching_palette_commands();
        matches
            .get(
                self.slash_selected_index
                    .min(matches.len().saturating_sub(1)),
            )
            .copied()
    }

    fn clamp_slash_selection(&mut self) {
        if self.has_active_slash_query() {
            let count = self.matching_palette_commands().len();
            if self.slash_selected_index >= count {
                self.slash_selected_index = count.saturating_sub(1);
            }
        } else {
            self.slash_selected_index = 0;
        }
    }

    /// Cycles the active category (Tab / BackTab)
    pub fn cycle_category(&mut self, forward: bool) {
        let total = CommandCategory::all().len();
        if total == 0 {
            return;
        }
        if forward {
            self.category_index = (self.category_index + 1) % total;
        } else if self.category_index == 0 {
            self.category_index = total.saturating_sub(1);
        } else {
            self.category_index = self.category_index.saturating_sub(1);
        }
        self.slash_selected_index = 0;
    }

    /// Returns the active contextual or code-like intellisense trigger at the cursor.
    ///
    /// Suppressed while `/` slash command palette is open or while actively stepping through
    /// recalled prompt history (`self.history.cursor.is_some()`).
    #[must_use]
    pub fn active_intellisense_trigger(&self) -> Option<TriggerToken> {
        if self.has_active_slash_query() || self.history.cursor.is_some() {
            return None;
        }
        let (row, col) = self.textarea.cursor();
        let line = self.textarea.lines().get(row)?;
        IntellisenseEngine::extract_trigger(line, col, row)
    }

    /// Returns ranked completion candidates for the active intellisense trigger.
    pub fn matching_intellisense_candidates(&mut self) -> Vec<CompletionCandidate> {
        let Some(trigger) = self.active_intellisense_trigger() else {
            return Vec::new();
        };
        self.intellisense.query_candidates_with_history(
            &trigger,
            self.workspace_root.as_deref(),
            Some(&self.history),
        )
    }

    /// Returns `true` if either the `/` command palette or an explicit/focused intellisense popup is open.
    ///
    /// Ambient `PromptFlow` suggestions render non-blockingly on the 1-line Gboard dock strip
    /// and do NOT count as a modal overlay unless explicitly focused via `Alt+Down`/`Alt+Up`/`Ctrl+Space`.
    pub fn has_any_overlay_open(&mut self) -> bool {
        if self.has_active_slash_query() {
            return true;
        }
        let Some(trig) = self.active_intellisense_trigger() else {
            return false;
        };
        if !trig.kind.is_explicit() && !self.intellisense.popup_explicitly_focused {
            return false;
        }
        !self.matching_intellisense_candidates().is_empty()
    }

    /// Replaces the trigger token under the cursor with the currently selected intellisense candidate.
    pub fn accept_selected_intellisense(&mut self) -> Option<TriggerKind> {
        let idx = self.intellisense.selected_index;
        self.accept_intellisense_at(idx)
    }

    /// Replaces the trigger token under the cursor with the candidate at `target_index` (e.g. `Alt+1..3` Gboard chip).
    pub fn accept_intellisense_at(&mut self, target_index: usize) -> Option<TriggerKind> {
        let trigger = self.active_intellisense_trigger()?;
        let candidates = self.intellisense.query_candidates_with_history(
            &trigger,
            self.workspace_root.as_deref(),
            Some(&self.history),
        );
        if candidates.is_empty() {
            return None;
        }
        let idx = target_index.min(candidates.len().saturating_sub(1));
        let chosen = &candidates[idx];

        let (row, _) = self.textarea.cursor();
        let mut lines = self.textarea.lines().to_vec();
        let line = lines.get_mut(row)?;
        let chars: Vec<char> = line.chars().collect();
        let start = trigger.replace_start_col.min(chars.len());
        let end = trigger.replace_end_col.min(chars.len());

        let before: String = chars[..start].iter().collect();
        let after: String = chars[end..].iter().collect();
        let new_col = start + chosen.insert_text.chars().count();
        *line = format!("{before}{}{after}", chosen.insert_text);

        let mut new_ta = Self::new_configured_textarea(lines);
        new_ta.move_cursor(tui_textarea::CursorMove::Jump(row as u16, new_col as u16));
        self.textarea = new_ta;
        self.history.reset_navigation();
        self.intellisense.selected_index = 0;
        self.intellisense.dismissed_for_query = None;
        self.intellisense.popup_explicitly_focused = false;
        self.auto_wrap();
        Some(trigger.kind)
    }

    /// Computes the inline dimmed ghost-text completion suffix at the current cursor position.
    pub fn current_ghost_hint(&mut self) -> Option<String> {
        let (row, col) = self.textarea.cursor();
        let line = self.textarea.lines().get(row)?.clone();
        let top_slash = self
            .matching_palette_commands()
            .first()
            .map(|c| c.slash_name);
        let ws = self.workspace_root.clone();
        self.intellisense.compute_ghost_hint(
            &line,
            col,
            row,
            &self.history,
            ws.as_deref(),
            top_slash,
        )
    }

    /// Accepts either the full inline ghost suffix (`single_word_only == false`)
    /// or only its first word segment (`single_word_only == true`).
    pub fn accept_ghost_hint(&mut self, single_word_only: bool) -> bool {
        let Some(ghost) = self.current_ghost_hint() else {
            return false;
        };
        let to_insert = if single_word_only {
            extract_first_ghost_word(&ghost)
        } else {
            ghost.as_str()
        };
        if to_insert.is_empty() {
            return false;
        }
        self.textarea.insert_str(to_insert);
        self.history.reset_navigation();
        self.intellisense.popup_explicitly_focused = false;
        self.clamp_slash_selection();
        self.auto_wrap();
        true
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<PromptSubmission> {
        // Only process KeyPress / KeyRepeat events (ignore KeyRelease)
        if key.kind == KeyEventKind::Release {
            return None;
        }

        let is_slash_open = self.has_active_slash_query();

        // Handle Escape to dismiss command palette immediately
        if is_slash_open && key.code == KeyCode::Esc {
            self.reset();
            return None;
        }

        // Handle Tab to cycle categories or autocomplete
        if is_slash_open && key.code == KeyCode::Tab {
            self.cycle_category(true);
            return None;
        }
        if is_slash_open && key.code == KeyCode::BackTab {
            self.cycle_category(false);
            return None;
        }

        let matching = if is_slash_open {
            self.matching_palette_commands()
        } else {
            Vec::new()
        };

        // Handle Up/Down arrow navigation across palette commands
        if is_slash_open && !matching.is_empty() {
            if key.code == KeyCode::Up {
                self.slash_selected_index = self.slash_selected_index.saturating_sub(1);
                return None;
            }
            if key.code == KeyCode::Down {
                if self.slash_selected_index + 1 < matching.len() {
                    self.slash_selected_index += 1;
                }
                return None;
            }
        }

        // Handle Explicit (`@`, `#`, `$`, `/cmd <arg>`) & Ambient Gboard (`PromptFlow`) Intellisense
        let active_trig = self.active_intellisense_trigger();
        let intellisense_cands = if !is_slash_open && active_trig.is_some() {
            self.matching_intellisense_candidates()
        } else {
            Vec::new()
        };
        if let (Some(trig), false) = (active_trig.as_ref(), intellisense_cands.is_empty()) {
            let is_explicit = trig.kind.is_explicit();
            let popup_open = is_explicit || self.intellisense.popup_explicitly_focused;
            let cand_len = intellisense_cands.len();
            let move_popup_up = |st: &mut crate::ui::intellisense::IntellisenseEngine| {
                st.popup_explicitly_focused = true;
                st.selected_index = if st.selected_index == 0 {
                    cand_len.saturating_sub(1)
                } else {
                    st.selected_index - 1
                };
            };
            let move_popup_down = |st: &mut crate::ui::intellisense::IntellisenseEngine| {
                st.popup_explicitly_focused = true;
                st.selected_index = (st.selected_index + 1) % cand_len;
            };
            match (key.code, key.modifiers) {
                (KeyCode::Esc, _) if popup_open => {
                    self.intellisense.dismissed_for_query = Some(format!(
                        "{:?}:{}:{:?}",
                        trig.kind, trig.query, self.intellisense.mention_filter
                    ));
                    self.intellisense.popup_explicitly_focused = false;
                    return None;
                }
                // `Shift+Tab` (`BackTab`) inside `@` mentions cycles `All -> Files -> Functions -> Types -> Images`
                (KeyCode::BackTab, _) if matches!(trig.kind, TriggerKind::AtMention) => {
                    self.intellisense.cycle_mention_filter(true);
                    return None;
                }
                // Gboard Ribbon Direct Chip Hotkeys (`Alt+1`, `Alt+2`, `Alt+3`)
                (KeyCode::Char(ch @ ('1' | '2' | '3')), m) if m.contains(KeyModifiers::ALT) => {
                    let chip_idx = (ch as usize) - ('1' as usize);
                    if chip_idx < cand_len {
                        self.accept_intellisense_at(chip_idx);
                    }
                    return None;
                }
                // `Ctrl+Space` explicitly opens/focuses the suggestion popup
                (KeyCode::Char(' '), KeyModifiers::CONTROL) => {
                    self.intellisense.popup_explicitly_focused = true;
                    return None;
                }
                (KeyCode::Up, m)
                    if m.contains(KeyModifiers::ALT) || m.contains(KeyModifiers::CONTROL) =>
                {
                    if self.intellisense.popup_explicitly_focused || is_explicit {
                        move_popup_up(&mut self.intellisense);
                    } else {
                        self.intellisense.popup_explicitly_focused = true;
                        self.intellisense.selected_index = cand_len.saturating_sub(1);
                    }
                    return None;
                }
                (KeyCode::Down, m)
                    if m.contains(KeyModifiers::ALT) || m.contains(KeyModifiers::CONTROL) =>
                {
                    if self.intellisense.popup_explicitly_focused || is_explicit {
                        move_popup_down(&mut self.intellisense);
                    } else {
                        self.intellisense.popup_explicitly_focused = true;
                        self.intellisense.selected_index = usize::from(cand_len > 1);
                    }
                    return None;
                }
                (KeyCode::Char('p') | KeyCode::Char('P'), KeyModifiers::CONTROL)
                | (KeyCode::Char('k') | KeyCode::Char('K'), KeyModifiers::ALT)
                | (KeyCode::BackTab, _)
                    if popup_open =>
                {
                    move_popup_up(&mut self.intellisense);
                    return None;
                }
                (KeyCode::Char('n') | KeyCode::Char('N'), KeyModifiers::CONTROL)
                | (KeyCode::Char('j') | KeyCode::Char('J'), KeyModifiers::ALT) => {
                    move_popup_down(&mut self.intellisense);
                    return None;
                }
                // Plain Up/Down ONLY navigate when an explicit (`@`, `#`, `$`, `/arg`) or `Alt`-focused popup is open!
                // Ambient `PromptFlow` NEVER hijacks plain Up/Down from prompt history!
                (KeyCode::Up, KeyModifiers::NONE) if popup_open => {
                    move_popup_up(&mut self.intellisense);
                    return None;
                }
                (KeyCode::Down, KeyModifiers::NONE) if popup_open => {
                    move_popup_down(&mut self.intellisense);
                    return None;
                }
                (KeyCode::Tab, KeyModifiers::NONE) if popup_open => {
                    self.accept_selected_intellisense();
                    return None;
                }
                (KeyCode::Enter, KeyModifiers::NONE) if popup_open => {
                    if let Some(kind) = self.accept_selected_intellisense() {
                        if !matches!(kind, TriggerKind::SlashArg { .. }) {
                            return None;
                        }
                    }
                }
                _ => {}
            }
        }

        // Prefix/Omnibox-filtered history recall via `Alt+Up` when no popup consumed it
        if !is_slash_open
            && key.code == KeyCode::Up
            && key.modifiers.contains(KeyModifiers::ALT)
            && !self.history.entries.is_empty()
        {
            let current = self.get_text();
            if let Some(recalled) = self.history.navigate_up_prefix(&current) {
                self.set_text_preserving_history_cursor(&recalled);
            }
            return None;
        }

        // Handle Inline Ghost-Text Acceptance (`Tab`, `Right` at EOL, `Ctrl+Right`/`Alt+Right`/`Alt+F` 1-word)
        let (cursor_row, cursor_col) = self.textarea.cursor();
        let line_len = self
            .textarea
            .lines()
            .get(cursor_row)
            .map_or(0, |l| l.chars().count());
        let at_eol = cursor_col >= line_len;

        if !is_slash_open
            && key.code == KeyCode::Tab
            && key.modifiers == KeyModifiers::NONE
            && self.accept_ghost_hint(false)
        {
            return None;
        }
        if at_eol
            && key.code == KeyCode::Right
            && (key.modifiers.contains(KeyModifiers::CONTROL)
                || key.modifiers.contains(KeyModifiers::ALT))
            && self.accept_ghost_hint(true)
        {
            return None;
        }
        if at_eol
            && (key.code == KeyCode::Char('f') || key.code == KeyCode::Char('F'))
            && key.modifiers.contains(KeyModifiers::ALT)
            && self.accept_ghost_hint(true)
        {
            return None;
        }
        if at_eol
            && key.code == KeyCode::Right
            && key.modifiers == KeyModifiers::NONE
            && self.accept_ghost_hint(false)
        {
            return None;
        }

        // Handle Up / Down Prompt History Navigation
        let num_lines = self.textarea.lines().len().max(1);
        if !is_slash_open
            && key.code == KeyCode::Up
            && key.modifiers == KeyModifiers::NONE
            && (cursor_row == 0 || self.history.cursor.is_some())
            && !self.history.entries.is_empty()
        {
            let current = self.get_text();
            if let Some(recalled) = self.history.navigate_up(&current) {
                self.set_text_preserving_history_cursor(&recalled);
            }
            return None;
        }
        if !is_slash_open
            && key.code == KeyCode::Down
            && key.modifiers == KeyModifiers::NONE
            && self.history.cursor.is_some()
        {
            if let Some(recalled) = self.history.navigate_down() {
                self.set_text_preserving_history_cursor(&recalled);
            }
            return None;
        }
        if !is_slash_open
            && key.code == KeyCode::Down
            && key.modifiers == KeyModifiers::NONE
            && self.history.cursor.is_none()
            && (cursor_row + 1 >= num_lines || num_lines == 1)
        {
            return None;
        }

        match (key.code, key.modifiers) {
            // Fast word / path-segment deletion (`Ctrl+W` or `Alt+Backspace`)
            (KeyCode::Char('w'), KeyModifiers::CONTROL)
            | (KeyCode::Backspace, KeyModifiers::ALT) => {
                self.textarea.delete_word();
                self.sync_pasted_placeholders();
                self.history.reset_navigation();
                self.intellisense.popup_explicitly_focused = false;
                self.clamp_slash_selection();
                self.auto_wrap();
                None
            }
            // Clear from cursor to start of line (`Ctrl+U`)
            (KeyCode::Char('u'), KeyModifiers::CONTROL) => {
                self.textarea.delete_line_by_head();
                self.sync_pasted_placeholders();
                self.history.reset_navigation();
                self.intellisense.popup_explicitly_focused = false;
                self.clamp_slash_selection();
                self.auto_wrap();
                None
            }
            // Atomic Backspace for `[img N]` and `[... +N lines]` placeholders
            (KeyCode::Backspace, KeyModifiers::NONE) => {
                if !self.try_atomic_backspace_placeholder() {
                    self.textarea.input(key);
                    self.sync_pasted_placeholders();
                }
                self.history.reset_navigation();
                self.intellisense.dismissed_for_query = None;
                self.intellisense.popup_explicitly_focused = false;
                self.clamp_slash_selection();
                self.auto_wrap();
                None
            }
            // Shift+Enter, Alt+Enter, Ctrl+Enter insert a newline
            (KeyCode::Enter, m)
                if m.contains(KeyModifiers::SHIFT)
                    || m.contains(KeyModifiers::ALT)
                    || m.contains(KeyModifiers::CONTROL) =>
            {
                self.textarea.insert_newline();
                self.history.reset_navigation();
                self.intellisense.popup_explicitly_focused = false;
                self.auto_wrap();
                None
            }
            // Insert newline on Ctrl+J
            (KeyCode::Char('j'), KeyModifiers::CONTROL) => {
                self.textarea.insert_newline();
                self.history.reset_navigation();
                self.intellisense.popup_explicitly_focused = false;
                self.auto_wrap();
                None
            }
            // Submit prompt on plain Enter
            (KeyCode::Enter, _) => {
                let text = self.textarea.lines().join("\n");
                let trimmed = text.trim().to_string();

                // If user typed an exact or prefix slash command with palette open,
                // resolve to the highlighted or exact slash command
                let final_prompt = if is_slash_open && !matching.is_empty() {
                    if let Some(exact_cmd) = matching.iter().find(|cmd| cmd.slash_name == trimmed) {
                        exact_cmd.slash_name.to_string()
                    } else {
                        let idx = self
                            .slash_selected_index
                            .min(matching.len().saturating_sub(1));
                        matching[idx].slash_name.to_string()
                    }
                } else {
                    trimmed
                };

                if !final_prompt.is_empty() {
                    let ws = self.workspace_root.clone();
                    let is_cmd = is_slash_open || is_slash_command_input(&final_prompt);
                    let submission = if is_cmd {
                        let cmd_key = final_prompt
                            .split_whitespace()
                            .next()
                            .unwrap_or(&final_prompt)
                            .to_string();
                        *self.slash_usage_counts.entry(cmd_key).or_insert(0) += 1;
                        PromptSubmission {
                            display: final_prompt.clone(),
                            full: final_prompt,
                        }
                    } else {
                        if final_prompt.contains('@') {
                            self.intellisense.ensure_indexed(ws.as_deref());
                        }
                        let sub = self.resolve_submission(&final_prompt);
                        self.history.record(&sub.full, ws.as_deref());
                        sub
                    };
                    self.reset();
                    Some(submission)
                } else {
                    None
                }
            }
            _ => {
                let is_text_mutation = matches!(
                    key.code,
                    KeyCode::Char(_)
                        | KeyCode::Backspace
                        | KeyCode::Delete
                        | KeyCode::Tab
                        | KeyCode::Enter
                );
                self.textarea.input(key);
                self.sync_pasted_placeholders();
                if is_text_mutation {
                    self.history.reset_navigation();
                }
                self.intellisense.selected_index = 0;
                self.intellisense.dismissed_for_query = None;
                self.intellisense.popup_explicitly_focused = false;
                self.clamp_slash_selection();
                self.auto_wrap();
                None
            }
        }
    }

    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        self.last_render_area.set(Some(area));

        // Build non-intrusive 1-line Gboard suggestion ribbon on the dock top border during ambient `PromptFlow`
        let gboard_title = if !self.has_active_slash_query()
            && !self.intellisense.popup_explicitly_focused
        {
            if let Some(trig) = self.active_intellisense_trigger() {
                if matches!(trig.kind, TriggerKind::PromptFlow { .. }) {
                    let cands = self.intellisense.query_candidates_with_history(
                        &trig,
                        self.workspace_root.as_deref(),
                        Some(&self.history),
                    );
                    build_gboard_ribbon_title(&cands, area.width.saturating_sub(4) as usize, theme)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let inner_area = match self.box_style {
            crate::config::InputBoxStyle::Rounded
            | crate::config::InputBoxStyle::Square
            | crate::config::InputBoxStyle::Double => {
                let border_type = match self.box_style {
                    crate::config::InputBoxStyle::Square => ratatui::widgets::BorderType::Plain,
                    crate::config::InputBoxStyle::Double => ratatui::widgets::BorderType::Double,
                    _ => ratatui::widgets::BorderType::Rounded,
                };
                let mut block = Block::default()
                    .borders(Borders::ALL)
                    .border_type(border_type)
                    .border_style(Style::default().fg(theme.border).bg(theme.bg_input))
                    .style(Style::default().bg(theme.bg_input));
                if let Some(ribbon_line) = gboard_title {
                    block = block.title(ribbon_line);
                }
                let inner = block.inner(area);
                frame.render_widget(block, area);
                inner
            }
            crate::config::InputBoxStyle::TopBottom => {
                let mut block = Block::default()
                    .borders(Borders::TOP | Borders::BOTTOM)
                    .border_type(ratatui::widgets::BorderType::Plain)
                    .border_style(Style::default().fg(theme.border).bg(theme.bg_input))
                    .style(Style::default().bg(theme.bg_input));
                if let Some(ribbon_line) = gboard_title {
                    block = block.title(ribbon_line);
                }
                let inner = block.inner(area);
                frame.render_widget(block, area);
                Rect::new(
                    inner.x.saturating_add(1),
                    inner.y,
                    inner.width.saturating_sub(2),
                    inner.height,
                )
            }
            crate::config::InputBoxStyle::LeftBar | crate::config::InputBoxStyle::SplitBar => {
                let is_split = self.box_style == crate::config::InputBoxStyle::SplitBar;
                frame.render_widget(
                    Block::default().style(Style::default().bg(theme.bg_input)),
                    area,
                );
                let left_rail_style = Style::default().fg(theme.brand_accent).bg(theme.bg_input);
                let right_rail_style = Style::default().fg(theme.border).bg(theme.bg_input);
                for row in 0..area.height {
                    let y = area.y + row;
                    frame.render_widget(
                        Paragraph::new(Span::styled("┃", left_rail_style)),
                        Rect::new(area.x, y, 1, 1),
                    );
                    if is_split && area.width >= 3 {
                        frame.render_widget(
                            Paragraph::new(Span::styled("┃", right_rail_style)),
                            Rect::new(area.x + area.width - 1, y, 1, 1),
                        );
                    }
                }
                if let Some(ribbon_line) = gboard_title {
                    if area.width > 3 && area.height >= 2 {
                        let rx = area.x.saturating_add(2);
                        let rw = area.width.saturating_sub(if is_split { 4 } else { 3 });
                        frame.render_widget(
                            Paragraph::new(ribbon_line).style(Style::default().bg(theme.bg_input)),
                            Rect::new(rx, area.y, rw, 1),
                        );
                    }
                }
                let pad_right = if is_split { 2 } else { 1 };
                let top_inset = u16::from(area.height >= 3);
                let bot_inset = u16::from(area.height >= 3);
                Rect::new(
                    area.x.saturating_add(2),
                    area.y.saturating_add(top_inset),
                    area.width.saturating_sub(2 + pad_right),
                    area.height.saturating_sub(top_inset + bot_inset).max(1),
                )
            }
            crate::config::InputBoxStyle::Minimal => {
                frame.render_widget(
                    Block::default().style(Style::default().bg(theme.bg_input)),
                    area,
                );
                if let Some(ribbon_line) = gboard_title {
                    if area.width > 2 && area.height >= 2 {
                        frame.render_widget(
                            Paragraph::new(ribbon_line).style(Style::default().bg(theme.bg_input)),
                            Rect::new(area.x + 1, area.y, area.width.saturating_sub(2), 1),
                        );
                    }
                }
                let inset_v = u16::from(area.height >= 3);
                Rect::new(
                    area.x.saturating_add(1),
                    area.y.saturating_add(inset_v),
                    area.width.saturating_sub(2),
                    area.height.saturating_sub(inset_v * 2).max(1),
                )
            }
            crate::config::InputBoxStyle::Underline => {
                let block = Block::default()
                    .borders(Borders::BOTTOM)
                    .border_type(ratatui::widgets::BorderType::Plain)
                    .border_style(Style::default().fg(theme.brand_accent).bg(theme.bg_input))
                    .style(Style::default().bg(theme.bg_input));
                let inner = block.inner(area);
                frame.render_widget(block, area);
                if let Some(ribbon_line) = gboard_title {
                    if inner.width > 2 && inner.height >= 2 {
                        frame.render_widget(
                            Paragraph::new(ribbon_line).style(Style::default().bg(theme.bg_input)),
                            Rect::new(inner.x + 1, inner.y, inner.width.saturating_sub(2), 1),
                        );
                    }
                }
                let top_pad = u16::from(inner.height >= 2);
                Rect::new(
                    inner.x.saturating_add(1),
                    inner.y.saturating_add(top_pad),
                    inner.width.saturating_sub(2),
                    inner.height.saturating_sub(top_pad).max(1),
                )
            }
        };

        // Subdivide inner area to render prefix ("› " / "- ") and text editor inline
        let input_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(2), // "› " on line 1, "- " on continuation lines
                Constraint::Min(1),    // TextArea input
            ])
            .split(inner_area);

        self.last_width.set(input_chunks[1].width);

        let view_height = inner_area.height as usize;
        let cursor_row = self.textarea.cursor().0;
        let scroll_row = crate::ui::layout_utils::compute_scroll_offset(cursor_row, view_height);

        let mut prefix_lines = Vec::with_capacity(view_height.max(1));
        for i in 0..view_height.max(1) {
            let actual_line_idx = scroll_row + i;
            if actual_line_idx == 0 {
                prefix_lines.push(Line::from(vec![Span::styled(
                    "› ",
                    Style::default()
                        .fg(theme.brand_accent)
                        .bg(theme.bg_input)
                        .add_modifier(Modifier::BOLD),
                )]));
            } else {
                prefix_lines.push(Line::from(vec![Span::styled(
                    "- ",
                    Style::default()
                        .fg(theme.muted)
                        .bg(theme.bg_input)
                        .add_modifier(Modifier::BOLD),
                )]));
            }
        }
        let prompt_widget = Paragraph::new(prefix_lines).style(Style::default().bg(theme.bg_input));
        frame.render_widget(prompt_widget, input_chunks[0]);

        self.textarea
            .set_style(Style::default().fg(theme.text_primary).bg(theme.bg_input));
        self.textarea
            .set_cursor_style(Style::default().fg(theme.bg_primary).bg(theme.brand_accent));
        // Explicitly disable underline on cursor line
        self.textarea
            .set_cursor_line_style(Style::default().bg(theme.bg_input));
        self.textarea
            .set_placeholder_style(Style::default().fg(theme.muted).bg(theme.bg_input));
        self.textarea
            .set_placeholder_text(DEFAULT_INPUT_PLACEHOLDER);
        self.textarea.set_block(
            Block::default()
                .borders(Borders::NONE)
                .style(Style::default().bg(theme.bg_input)),
        );

        frame.render_widget(&self.textarea, input_chunks[1]);

        // Render inline Fish/Reedline-style dimmed ghost text immediately after the cursor
        if let Some(ghost) = self.current_ghost_hint() {
            let (c_row, _) = self.textarea.cursor();
            let vis_row = c_row.saturating_sub(scroll_row);
            if vis_row < view_height {
                let current_line = self.textarea.lines().get(c_row).map_or("", String::as_str);
                let line_w = UnicodeWidthStr::width(current_line) as u16;
                let text_area_rect = input_chunks[1];
                if line_w < text_area_rect.width {
                    let ghost_x = text_area_rect.x + line_w;
                    let ghost_y = text_area_rect.y + vis_row as u16;
                    let avail_w = text_area_rect.width.saturating_sub(line_w);
                    let mut chars = ghost.chars();
                    if let Some(first_ch) = chars.next() {
                        let first_str = first_ch.to_string();
                        let rest_str: String = chars.collect();
                        let ghost_line = Line::from(vec![
                            Span::styled(
                                first_str,
                                Style::default().fg(theme.bg_primary).bg(theme.brand_accent),
                            ),
                            Span::styled(
                                rest_str,
                                Style::default()
                                    .fg(theme.muted)
                                    .bg(theme.bg_input)
                                    .add_modifier(Modifier::ITALIC),
                            ),
                        ]);
                        let ghost_rect = Rect::new(ghost_x, ghost_y, avail_w, 1);
                        frame.render_widget(Paragraph::new(ghost_line), ghost_rect);
                    }
                }
            }
        }
    }

    /// Renders a live theme-colored preview of an `InputBoxStyle` for the `/theme` selector modal.
    pub fn render_box_preview(
        style: crate::config::InputBoxStyle,
        width: usize,
        theme: &Theme,
    ) -> Vec<Line<'static>> {
        let w = width.clamp(38, 66);
        let inner_w = w.saturating_sub(2);
        let placeholder = "Ask MiniCode to do anything...";
        let prompt_len = 2 + placeholder.len();
        let bg = Style::default().bg(theme.bg_input);
        let border_st = Style::default().fg(theme.border).bg(theme.bg_input);
        let accent_rail = Style::default().fg(theme.brand_accent).bg(theme.bg_input);
        let prompt_st = Style::default()
            .fg(theme.brand_accent)
            .bg(theme.bg_input)
            .add_modifier(Modifier::BOLD);
        let cursor_st = Style::default().fg(theme.bg_primary).bg(theme.brand_accent);
        let text_st = Style::default().fg(theme.muted).bg(theme.bg_input);

        let make_content_spans = |pad_left: usize, pad_right: usize| -> Vec<Span<'static>> {
            let content_w = w.saturating_sub(pad_left + pad_right);
            let trail = content_w.saturating_sub(prompt_len);
            let mut chars = placeholder.chars();
            let first = chars.next().map(|c| c.to_string()).unwrap_or_default();
            let rest: String = chars.collect();
            vec![
                Span::styled("› ", prompt_st),
                Span::styled(first, cursor_st),
                Span::styled(rest, text_st),
                Span::styled(" ".repeat(trail), bg),
            ]
        };

        match style {
            crate::config::InputBoxStyle::Rounded => {
                let mut mid = vec![Span::styled("│", border_st)];
                mid.extend(make_content_spans(1, 1));
                mid.push(Span::styled("│", border_st));
                vec![
                    Line::from(Span::styled(
                        format!("╭{}╮", "─".repeat(inner_w)),
                        border_st,
                    )),
                    Line::from(mid),
                    Line::from(Span::styled(
                        format!("╰{}╯", "─".repeat(inner_w)),
                        border_st,
                    )),
                ]
            }
            crate::config::InputBoxStyle::Square => {
                let mut mid = vec![Span::styled("│", border_st)];
                mid.extend(make_content_spans(1, 1));
                mid.push(Span::styled("│", border_st));
                vec![
                    Line::from(Span::styled(
                        format!("┌{}┐", "─".repeat(inner_w)),
                        border_st,
                    )),
                    Line::from(mid),
                    Line::from(Span::styled(
                        format!("└{}┘", "─".repeat(inner_w)),
                        border_st,
                    )),
                ]
            }
            crate::config::InputBoxStyle::Double => {
                let mut mid = vec![Span::styled("║", border_st)];
                mid.extend(make_content_spans(1, 1));
                mid.push(Span::styled("║", border_st));
                vec![
                    Line::from(Span::styled(
                        format!("╔{}╗", "═".repeat(inner_w)),
                        border_st,
                    )),
                    Line::from(mid),
                    Line::from(Span::styled(
                        format!("╚{}╝", "═".repeat(inner_w)),
                        border_st,
                    )),
                ]
            }
            crate::config::InputBoxStyle::TopBottom => {
                let mut mid = vec![Span::styled(" ", bg)];
                mid.extend(make_content_spans(1, 1));
                mid.push(Span::styled(" ", bg));
                vec![
                    Line::from(Span::styled("─".repeat(w), border_st)),
                    Line::from(mid),
                    Line::from(Span::styled("─".repeat(w), border_st)),
                ]
            }
            crate::config::InputBoxStyle::LeftBar => {
                let mut mid = vec![Span::styled("┃", accent_rail), Span::styled(" ", bg)];
                mid.extend(make_content_spans(2, 1));
                mid.push(Span::styled(" ", bg));
                vec![
                    Line::from(vec![
                        Span::styled("┃", accent_rail),
                        Span::styled(" ".repeat(w.saturating_sub(1)), bg),
                    ]),
                    Line::from(mid),
                    Line::from(vec![
                        Span::styled("┃", accent_rail),
                        Span::styled(" ".repeat(w.saturating_sub(1)), bg),
                    ]),
                ]
            }
            crate::config::InputBoxStyle::SplitBar => {
                let mut mid = vec![Span::styled("┃", accent_rail), Span::styled(" ", bg)];
                mid.extend(make_content_spans(2, 2));
                mid.push(Span::styled(" ", bg));
                mid.push(Span::styled("┃", border_st));
                vec![
                    Line::from(vec![
                        Span::styled("┃", accent_rail),
                        Span::styled(" ".repeat(inner_w), bg),
                        Span::styled("┃", border_st),
                    ]),
                    Line::from(mid),
                    Line::from(vec![
                        Span::styled("┃", accent_rail),
                        Span::styled(" ".repeat(inner_w), bg),
                        Span::styled("┃", border_st),
                    ]),
                ]
            }
            crate::config::InputBoxStyle::Minimal => {
                let mut mid = vec![Span::styled(" ", bg)];
                mid.extend(make_content_spans(1, 1));
                mid.push(Span::styled(" ", bg));
                vec![
                    Line::from(Span::styled(" ".repeat(w), bg)),
                    Line::from(mid),
                    Line::from(Span::styled(" ".repeat(w), bg)),
                ]
            }
            crate::config::InputBoxStyle::Underline => {
                let mut mid = vec![Span::styled(" ", bg)];
                mid.extend(make_content_spans(1, 1));
                mid.push(Span::styled(" ", bg));
                vec![
                    Line::from(Span::styled(" ".repeat(w), bg)),
                    Line::from(mid),
                    Line::from(Span::styled("─".repeat(w), accent_rail)),
                ]
            }
        }
    }

    /// Renders the Contextual & AI Code/Prompt Intellisense Popup (`@file`, `#symbol`, `$skill`, `/cmd <arg>`, `CodePrompt`)
    /// anchored directly above the input dock using the active declarative `MenuStyle` specification.
    pub fn render_intellisense_popup(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        const BORDER_TYPES: [ratatui::widgets::BorderType; 4] = [
            ratatui::widgets::BorderType::Rounded,
            ratatui::widgets::BorderType::Plain,
            ratatui::widgets::BorderType::Double,
            ratatui::widgets::BorderType::Rounded,
        ];
        const MAX_ROWS_BY_MODE: [u16; 4] = [
            INTELLISENSE_MAX_POPUP_ITEMS as u16,
            INTELLISENSE_MAX_POPUP_ITEMS as u16,
            INTELLISENSE_MAX_POPUP_ITEMS as u16,
            COMPACT_MENU_MAX_ROWS,
        ];
        const CHROME_ROWS_BY_MODE: [u16; 4] = [2, 2, 2, 0];
        const BORDERS_BY_MODE: [Borders; 4] =
            [Borders::ALL, Borders::ALL, Borders::ALL, Borders::NONE];

        let Some(trigger) = self.active_intellisense_trigger() else {
            return;
        };
        if !trigger.kind.is_explicit() && !self.intellisense.popup_explicitly_focused {
            return;
        }
        let candidates = self.intellisense.query_candidates_with_history(
            &trigger,
            self.workspace_root.as_deref(),
            Some(&self.history),
        );
        if candidates.is_empty() {
            return;
        }

        let spec = self.menu_style.spec();
        let mode_idx = spec.border_mode as usize;
        let max_rows = MAX_ROWS_BY_MODE[mode_idx];
        let chrome_rows = CHROME_ROWS_BY_MODE[mode_idx];

        let anchor = self.last_render_area.get().unwrap_or(area);
        let list_rows = (candidates.len() as u16).clamp(1, max_rows);
        let popup_height =
            (list_rows + chrome_rows).min(area.height.saturating_sub(2).max(1 + chrome_rows));
        let popup_width = anchor
            .width
            .clamp(INTELLISENSE_POPUP_MIN_WIDTH, INTELLISENSE_POPUP_MAX_WIDTH)
            .min(area.width);

        let x = anchor.x.min(area.width.saturating_sub(popup_width));
        let y = anchor.y.checked_sub(popup_height).unwrap_or_else(|| {
            anchor
                .y
                .saturating_add(anchor.height)
                .min(area.height.saturating_sub(popup_height))
        });
        let popup_area = Rect::new(x, y, popup_width, popup_height);

        frame.render_widget(Clear, popup_area);

        let hint_text = spec.key_hints[usize::from(trigger.kind.is_explicit())];
        let mut title_spans = vec![Span::styled(
            trigger.kind.badge_for_dynamic(self.menu_style),
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD),
        )];
        if matches!(trigger.kind, TriggerKind::AtMention) {
            let (scoped_override, _) = parse_at_mention_query(&trigger.query);
            let active_f = scoped_override.unwrap_or(self.intellisense.mention_filter);
            for facet in MentionFilter::all() {
                let is_active = *facet == active_f;
                let pill = if is_active {
                    format!("◉ {} ", facet.label())
                } else {
                    format!("○ {} ", facet.label())
                };
                let style = if is_active {
                    Style::default()
                        .fg(theme.brand_accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.muted)
                };
                title_spans.push(Span::styled(pill, style));
            }
            title_spans.push(Span::styled("[⇧Tab] ", Style::default().fg(theme.muted)));
        } else {
            title_spans.push(Span::styled(hint_text, Style::default().fg(theme.muted)));
        }

        let outer_block = Block::default()
            .title(Line::from(title_spans))
            .borders(BORDERS_BY_MODE[mode_idx])
            .border_type(BORDER_TYPES[mode_idx])
            .border_style(Style::default().fg(theme.brand_accent))
            .style(Style::default().bg(theme.bg_elevated));

        let inner_area = outer_block.inner(popup_area);
        frame.render_widget(outer_block, popup_area);

        let selected_idx = self
            .intellisense
            .selected_index
            .min(candidates.len().saturating_sub(1));
        let inner_w = inner_area.width as usize;
        let mut item_lines = Vec::with_capacity(candidates.len());

        for (idx, cand) in candidates
            .iter()
            .take(inner_area.height as usize)
            .enumerate()
        {
            let is_selected = idx == selected_idx;
            let left_text = cand.format_left(self.menu_style, is_selected);
            let right_text = cand.format_right(self.menu_style);
            let left_w = UnicodeWidthStr::width(left_text.as_str());
            let right_w = UnicodeWidthStr::width(right_text.as_str());
            let pad_len = inner_w.saturating_sub(left_w + right_w + 2);
            let padding = " ".repeat(pad_len);

            if is_selected {
                let row_str = format!("{left_text}{padding}{right_text} ");
                let row_w = UnicodeWidthStr::width(row_str.as_str());
                let trail = " ".repeat(inner_w.saturating_sub(row_w));
                item_lines.push(Line::from(vec![Span::styled(
                    format!("{row_str}{trail}"),
                    Style::default()
                        .bg(theme.brand_accent)
                        .fg(theme.bg_primary)
                        .add_modifier(Modifier::BOLD),
                )]));
            } else {
                item_lines.push(Line::from(vec![
                    Span::styled(left_text, Style::default().fg(theme.text_primary)),
                    Span::raw(padding),
                    Span::styled(right_text, Style::default().fg(theme.muted)),
                    Span::raw(" "),
                ]));
            }
        }

        frame.render_widget(Paragraph::new(item_lines), inner_area);
    }

    /// Renders the Clean Floating Spotlight Command Palette or Contextual Intellisense Popup
    pub fn render_slash_palette(&mut self, frame: &mut Frame, area: Rect, theme: &Theme) {
        const PALETTE_BORDER_TYPES: [ratatui::widgets::BorderType; 4] = [
            ratatui::widgets::BorderType::Rounded,
            ratatui::widgets::BorderType::Plain,
            ratatui::widgets::BorderType::Double,
            ratatui::widgets::BorderType::Rounded,
        ];
        const PALETTE_DIVIDER_CHARS: [&str; 4] = ["─", "-", "═", "─"];

        if !self.has_active_slash_query() {
            self.render_intellisense_popup(frame, area, theme);
            return;
        }

        let spec = self.menu_style.spec();
        let mode_idx = spec.border_mode as usize;
        let (_, unsel_prefix, sel_prefix) = spec.palette_chrome;
        let palette_title = self.menu_style.palette_title_dynamic();
        let row_prefixes = [unsel_prefix, sel_prefix];

        let matches = self.matching_palette_commands();

        // Modal dimensions (responsive spotlight centered on screen)
        let width = ((area.width as u32 * COMMAND_PALETTE_WIDTH_PCT as u32 / 100) as u16)
            .clamp(COMMAND_PALETTE_MIN_WIDTH, COMMAND_PALETTE_MAX_WIDTH);
        let height = COMMAND_PALETTE_HEIGHT;

        let x = area.x + (area.width.saturating_sub(width)) / 2;
        let y = area.y + (area.height.saturating_sub(height)) / 3; // Position in upper-middle
        let popup_area = Rect::new(x, y, width.min(area.width), height.min(area.height));

        frame.render_widget(Clear, popup_area);

        // Build Title Bar with Category Radio Tabs on right
        let current_cat_idx = self.category_index % CommandCategory::all().len();
        let mut title_spans = vec![
            Span::styled(
                palette_title,
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("[Tab] ", Style::default().fg(theme.muted)),
        ];

        for (idx, cat) in CommandCategory::all().iter().enumerate() {
            let is_active = idx == current_cat_idx;
            if is_active {
                title_spans.push(Span::styled(
                    format!("◉ {} ", cat.label()),
                    Style::default()
                        .fg(theme.brand_accent)
                        .add_modifier(Modifier::BOLD),
                ));
            } else {
                title_spans.push(Span::styled(
                    format!("○ {} ", cat.label()),
                    Style::default().fg(theme.muted),
                ));
            }
        }
        title_spans.push(Span::raw(" "));

        let outer_block = Block::default()
            .title(Line::from(title_spans))
            .borders(Borders::ALL)
            .border_type(PALETTE_BORDER_TYPES[mode_idx])
            .border_style(Style::default().fg(theme.brand_accent))
            .style(Style::default().bg(theme.bg_elevated));

        let inner_area = outer_block.inner(popup_area);
        frame.render_widget(outer_block, popup_area);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // Search row: › /search█
                Constraint::Length(1), // Divider
                Constraint::Min(4),    // Commands list
            ])
            .split(inner_area);

        // 1. Search Query Row
        let typed_text = self.textarea.lines().first().cloned().unwrap_or_default();
        let search_line = Line::from(vec![
            Span::styled(
                "  › ",
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if typed_text.is_empty() {
                    "/"
                } else {
                    &typed_text
                },
                Style::default()
                    .fg(theme.text_primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("█", Style::default().fg(theme.brand_accent)),
        ]);
        frame.render_widget(Paragraph::new(search_line), chunks[0]);

        // Top Divider
        let divider = Paragraph::new(Line::from(vec![Span::styled(
            PALETTE_DIVIDER_CHARS[mode_idx].repeat(inner_area.width as usize),
            Style::default().fg(theme.border),
        )]));
        frame.render_widget(divider, chunks[1]);

        // 2. Command Items List
        let list_height = chunks[2].height as usize;
        let selected_idx = self
            .slash_selected_index
            .min(matches.len().saturating_sub(1));

        // Viewport windowing calculation for smooth scrolling
        let scroll_offset =
            crate::ui::layout_utils::compute_scroll_offset(selected_idx, list_height);

        let mut item_lines = Vec::new();
        let inner_width = inner_area.width as usize;

        if matches.is_empty() {
            item_lines.push(Line::from(vec![Span::styled(
                "   No matching commands found",
                Style::default().fg(theme.muted),
            )]));
        } else {
            for (i, cmd) in matches
                .iter()
                .skip(scroll_offset)
                .take(list_height)
                .enumerate()
            {
                let actual_idx = scroll_offset + i;
                let is_selected = actual_idx == selected_idx;
                let shortcut_str = cmd.shortcut.unwrap_or("");

                let prefix = row_prefixes[usize::from(is_selected)];
                let left_content = format!("{}{}", prefix, cmd.title);
                let left_width = UnicodeWidthStr::width(left_content.as_str());
                let shortcut_width = UnicodeWidthStr::width(shortcut_str);

                // Right-aligned shortcut badge using display width
                let avail_space = inner_width.saturating_sub(left_width + shortcut_width + 2);
                let padding = " ".repeat(avail_space);

                if is_selected {
                    let line_str = format!("{}{}{}", left_content, padding, shortcut_str);
                    let current_width = UnicodeWidthStr::width(line_str.as_str());
                    let trailing_spaces = " ".repeat(inner_width.saturating_sub(current_width));
                    let full_padded = format!("{}{}", line_str, trailing_spaces);
                    item_lines.push(Line::from(vec![Span::styled(
                        full_padded,
                        Style::default()
                            .bg(theme.brand_accent)
                            .fg(theme.bg_primary)
                            .add_modifier(Modifier::BOLD),
                    )]));
                } else {
                    let mut spans = vec![
                        Span::styled(left_content, Style::default().fg(theme.text_primary)),
                        Span::raw(padding),
                    ];
                    if !shortcut_str.is_empty() {
                        spans.push(Span::styled(shortcut_str, Style::default().fg(theme.muted)));
                    }
                    spans.push(Span::raw(" "));
                    item_lines.push(Line::from(spans));
                }
            }
        }

        let list_p = Paragraph::new(item_lines);
        frame.render_widget(list_p, chunks[2]);
    }
}

#[inline]
fn starts_with_ascii_case_insensitive(haystack: &str, prefix_lower: &str) -> bool {
    haystack
        .get(..prefix_lower.len())
        .is_some_and(|sub| sub.eq_ignore_ascii_case(prefix_lower))
}

#[inline]
fn contains_ascii_case_insensitive(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.len() < needle_lower.len() {
        return false;
    }
    haystack
        .as_bytes()
        .windows(needle_lower.len())
        .any(|w| w.eq_ignore_ascii_case(needle_lower.as_bytes()))
}

/// Builds a width-bounded 1-line Gboard-style suggestion ribbon for the `InputDock` top border.
fn build_gboard_ribbon_title<'a>(
    candidates: &[CompletionCandidate],
    max_cols: usize,
    theme: &Theme,
) -> Option<Line<'a>> {
    if candidates.is_empty() || max_cols < 20 {
        return None;
    }
    const SHORTCUTS: [&str; 3] = ["[Tab]", "[Alt+2]", "[Alt+3]"];
    let mut spans: Vec<Span<'a>> = Vec::new();
    let mut used_cols = 0usize;

    for (idx, cand) in candidates.iter().take(GBOARD_STRIP_MAX_CHIPS).enumerate() {
        let label_raw = cand.insert_text.trim();
        if label_raw.is_empty() {
            continue;
        }
        let max_chip_chars = if idx == 0 { 32 } else { 22 };
        let short_label: String = if label_raw.chars().count() > max_chip_chars {
            let head: String = label_raw
                .chars()
                .take(max_chip_chars.saturating_sub(1))
                .collect();
            format!("{}…", head.trim_end())
        } else {
            label_raw.to_string()
        };

        let key_badge = SHORTCUTS.get(idx).copied().unwrap_or("");
        let sep = if spans.is_empty() { " " } else { " · " };
        let seg_width = UnicodeWidthStr::width(sep)
            + UnicodeWidthStr::width(short_label.as_str())
            + 1
            + UnicodeWidthStr::width(key_badge)
            + 1;
        if used_cols + seg_width > max_cols {
            break;
        }
        used_cols += seg_width;

        spans.push(Span::styled(sep, Style::default().fg(theme.muted)));
        spans.push(Span::styled(
            short_label,
            if idx == 0 {
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.text_primary)
            },
        ));
        spans.push(Span::styled(
            format!(" {key_badge}"),
            Style::default().fg(theme.muted),
        ));
    }

    if spans.is_empty() {
        return None;
    }
    spans.push(Span::raw(" "));
    Some(Line::from(spans))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_matching_palette_commands_filtering() {
        let mut dock = InputDock::new();
        dock.textarea.insert_str("/mod");
        let matches = dock.matching_palette_commands();
        assert!(matches.iter().any(|c| c.title == "Switch Model"));

        let mut dock2 = InputDock::new();
        dock2.textarea.insert_str("/rev");
        let matches2 = dock2.matching_palette_commands();
        assert!(matches2.iter().any(|c| c.title == "Code Review"));
    }

    #[test]
    fn test_category_cycling() {
        let mut dock = InputDock::new();
        assert_eq!(dock.category_index, 0);
        dock.cycle_category(true);
        assert_eq!(dock.category_index, 1);
        dock.cycle_category(false);
        assert_eq!(dock.category_index, 0);
    }

    #[test]
    fn test_required_height() {
        let mut dock = InputDock::new();
        assert_eq!(dock.required_height(), 3); // 1 line + 2 borders

        dock.textarea.insert_newline();
        assert_eq!(dock.required_height(), 4); // 2 lines + 2 borders

        dock.textarea.insert_newline();
        assert_eq!(dock.required_height(), 5); // 3 lines + 2 borders

        dock.reset();
        assert_eq!(dock.required_height(), 3);
    }

    #[test]
    fn test_auto_wrap() {
        let mut dock = InputDock::new();
        // Set visible width to 24 (max_width will be (24-2) = 22)
        dock.last_width.set(24);
        dock.textarea
            .insert_str("This is a long sentence that wraps");
        dock.auto_wrap();

        let lines = dock.textarea.lines();
        assert!(lines.len() >= 2);
        assert_eq!(lines[0], "This is a long");
        assert_eq!(lines[1], "sentence that wraps");
        assert_eq!(dock.required_height(), 4);
    }

    #[test]
    fn test_short_paste_lte_5_lines() {
        let mut dock = InputDock::new();
        let short_paste = "line 1\nline 2\nline 3";
        dock.handle_paste(short_paste);

        // Should not create collapsed block for <= 5 lines
        assert!(dock.pasted_blocks.is_empty());
        assert_eq!(dock.textarea.lines().len(), 3);
        assert_eq!(dock.required_height(), 5); // 3 lines + 2 borders

        let submission = dock.resolve_submission(&dock.textarea.lines().join("\n"));
        assert_eq!(submission.display, "line 1\nline 2\nline 3");
        assert_eq!(submission.full, "line 1\nline 2\nline 3");
    }

    #[test]
    fn test_long_paste_gt_5_lines_collapses_to_preview() {
        let mut dock = InputDock::new();
        let long_code = "\
fn calculate_hash(data: &[u8]) -> u64 {
    let mut hash: u64 = 0x12345678;
    for &byte in data {
        hash = hash.rotate_left(5) ^ (byte as u64);
        hash = hash.wrapping_mul(0x5bd1e995);
    }
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0x1b873593);
    hash ^= hash >> 13;
    hash
}";
        let lines_count = long_code.lines().count();
        assert_eq!(lines_count, 11);

        dock.handle_paste(long_code);

        // Must create a single collapsed block
        assert_eq!(dock.pasted_blocks.len(), 1);
        let block = &dock.pasted_blocks[0];
        assert_eq!(block.line_count, 11);
        assert!(block.placeholder.contains("..... +11 lines]"));
        assert!(block.placeholder.starts_with("[fn calculate_hash"));

        // Textarea should contain placeholder, not raw 11 lines
        let ta_text = dock.textarea.lines().join("\n");
        assert!(ta_text.contains(&block.placeholder));

        // Now user types instructions after the placeholder
        dock.textarea.insert_str("please optimize this function");

        let current_text = dock.textarea.lines().join("\n");
        let submission = dock.resolve_submission(&current_text);

        // Display keeps the clean preview
        assert!(submission.display.contains(&block.placeholder));
        assert!(submission.display.contains("please optimize this function"));

        // Full submission contains the actual uncompressed 11 lines of code!
        assert!(submission
            .full
            .contains("fn calculate_hash(data: &[u8]) -> u64 {"));
        assert!(submission.full.contains("please optimize this function"));
        assert!(!submission.full.contains(&block.placeholder));
    }

    #[test]
    fn test_shift_enter_inserts_newline_and_plain_enter_submits() {
        let mut dock = InputDock::new();
        dock.textarea.insert_str("line 1");

        // Shift+Enter should insert newline, not submit
        let shift_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT);
        let res = dock.handle_key(shift_enter);
        assert!(res.is_none());
        assert_eq!(dock.textarea.lines().len(), 2);

        dock.textarea.insert_str("line 2");

        // Plain Enter should submit both lines
        let plain_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        let res = dock.handle_key(plain_enter);
        assert!(res.is_some());
        let submission = res.unwrap();
        assert_eq!(submission.display, "line 1\nline 2");
        assert_eq!(submission.full, "line 1\nline 2");

        // Dock should be cleanly reset
        assert_eq!(dock.textarea.lines().len(), 1);
        assert_eq!(dock.textarea.lines()[0], "");
    }

    #[test]
    fn test_height_capped_at_5_lines() {
        let mut dock = InputDock::new();
        for i in 1..=20 {
            if i > 1 {
                dock.textarea.insert_newline();
            }
            dock.textarea.insert_str(&format!("Line {}", i));
        }
        assert_eq!(dock.textarea.lines().len(), 20);
        // Required height is capped at 5 lines + 2 borders = 7
        assert_eq!(dock.required_height(), 7);
    }

    #[test]
    fn test_palette_commands_include_settings() {
        let mut dock = InputDock::new();
        dock.textarea.insert_str("/set");

        assert!(dock.has_active_slash_query());
        let matches = dock.matching_palette_commands();
        assert!(!matches.is_empty(), "Should match /settings on /set");
        assert!(
            matches.iter().any(|cmd| cmd.slash_name == "/settings"),
            "Expected /settings in matching palette commands"
        );

        let enter_key = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        let submission = dock.handle_key(enter_key).expect("submit slash command");
        assert_eq!(submission.full, "/settings");
    }

    #[test]
    fn test_image_paste_placeholders_and_atomic_backspace() {
        let dir = tempfile::tempdir().unwrap();
        let mut dock = InputDock::new();

        let png_bytes: [u8; 32] = [
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H',
            b'D', b'R', 0x00, 0x00, 0x05, 0x00, // 1280
            0x00, 0x00, 0x02, 0xD0, // 720
            0x08, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];

        // 1. First image paste -> `[img 1] `
        let img1 = dock
            .attach_image_bytes(
                &png_bytes,
                "image/png",
                "png",
                Some((1280, 720)),
                dir.path(),
            )
            .unwrap();
        assert_eq!(img1.placeholder, "[img 1]");
        assert_eq!(dock.get_text(), "[img 1] ");
        assert_eq!(dock.pasted_images.len(), 1);

        // 2. Second image paste via drag-and-drop file path -> `[img 2] `
        let second_file = dir.path().join("screen2.png");
        std::fs::write(&second_file, png_bytes).unwrap();
        let img2 = dock
            .handle_paste_with_workspace(&second_file.to_string_lossy(), Some(dir.path()))
            .unwrap();
        assert_eq!(img2.placeholder, "[img 2]");
        assert_eq!(dock.get_text(), "[img 1] [img 2] ");
        assert_eq!(dock.pasted_images.len(), 2);

        // 3. Pressing Backspace once right after `[img 2] ` deletes the entire `[img 2] ` atomically!
        let backspace = KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE);
        dock.handle_key(backspace);
        assert_eq!(dock.get_text(), "[img 1] ");
        assert_eq!(dock.pasted_images.len(), 1);
        assert_eq!(dock.pasted_images[0].placeholder, "[img 1]");

        // 4. Paste another image and type prompt text -> submits clean display + `<attached_images>`
        let img3 = dock
            .attach_image_bytes(
                &png_bytes,
                "image/png",
                "png",
                Some((1280, 720)),
                dir.path(),
            )
            .unwrap();
        assert_eq!(img3.placeholder, "[img 3]");
        dock.textarea.insert_str("Compare these two screenshots");

        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        let sub = dock.handle_key(enter).unwrap();
        assert_eq!(sub.display, "[img 1] [img 3] Compare these two screenshots");
        assert!(sub.full.contains("<attached_images>"));
        assert!(sub
            .full
            .contains("- [img 1]: path=\".minicode/attachments/"));
        assert!(sub
            .full
            .contains("- [img 3]: path=\".minicode/attachments/"));
        assert!(sub.full.contains("(1280x720, image/png,"));
    }

    #[test]
    fn test_history_up_down_and_ghost_hint_acceptance() {
        let dir = tempfile::tempdir().unwrap();
        let mut dock = InputDock::new_with_workspace(dir.path());

        dock.set_text("cargo test --lib");
        let _ = dock.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        dock.set_text("fix the navbar alignment");
        let _ = dock.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        // 1. Pressing Up recalls newest prompt ("fix the navbar alignment")
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "fix the navbar alignment");

        // Pressing Up again recalls older prompt ("cargo test --lib")
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "cargo test --lib");

        // Pressing Down twice returns to empty draft
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "fix the navbar alignment");
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "");

        // 2. Typing "fix" produces inline ghost hint " the navbar alignment"
        dock.set_text("fix");
        assert_eq!(
            dock.current_ghost_hint().as_deref(),
            Some(" the navbar alignment")
        );

        // Ctrl+Right accepts single word " the"
        dock.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL));
        assert_eq!(dock.get_text(), "fix the");

        // Right arrow at EOL accepts the rest of the ghost hint (" navbar alignment")
        dock.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "fix the navbar alignment");
    }

    #[test]
    fn test_file_symbol_and_slash_arg_intellisense_completion() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(
            dir.path().join("src/engine.rs"),
            "pub struct QuantumRouter {}\npub fn route_packet() {}\n",
        )
        .unwrap();

        let mut dock = InputDock::new_with_workspace(dir.path());

        // 1. `@eng` -> Tab completes `@src/engine.rs `
        dock.set_text("inspect @eng");
        assert!(dock.has_any_overlay_open());
        dock.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "inspect @src/engine.rs ");

        // 2. Unified `@Quantum` -> Enter completes `@QuantumRouter ` without prematurely submitting
        dock.set_text("refactor @Quantum");
        assert!(dock.has_any_overlay_open());
        let sub = dock.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(sub.is_none());
        assert_eq!(dock.get_text(), "refactor @QuantumRouter ");

        // 3. `#Quantum` backward-compatible alias -> Enter completes `#QuantumRouter `
        dock.set_text("refactor #Quantum");
        let sub_hash = dock.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(sub_hash.is_none());
        assert_eq!(dock.get_text(), "refactor #QuantumRouter ");

        // 4. `/caveman ul` -> Tab completes `/caveman ultra`
        dock.set_text("/caveman ul");
        dock.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "/caveman ultra");

        // 5. Ambient `PromptFlow`: renders non-blockingly (`has_any_overlay_open() == false`) while
        // `Tab` completes the Gboard/Omnibox inline ghost continuation (`"so whats next"`),
        // and bare prose NEVER injects raw code symbols (`QuantumRouter`) without `@`!
        dock.set_text("so wh");
        assert!(!dock.has_any_overlay_open());
        dock.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "so whats next");

        dock.set_text("refactor Quantum");
        assert!(!dock
            .matching_intellisense_candidates()
            .iter()
            .any(|c| c.insert_text.contains("QuantumRouter")));
    }

    #[test]
    fn test_hii_then_so_whats_up_up_down_history_navigation_bug_fix() {
        let dir = tempfile::tempdir().unwrap();
        let mut dock = InputDock::new_with_workspace(dir.path());

        // 1. User submits "hii"
        dock.set_text("hii");
        let sub1 = dock
            .handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("submit hii");
        assert_eq!(sub1.display, "hii");

        // 2. User submits "so whats"
        dock.set_text("so whats");
        let sub2 = dock
            .handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("submit so whats");
        assert_eq!(sub2.display, "so whats");

        // 3. Press Up -> recalls "so whats"
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "so whats");

        // 4. Press Up -> recalls "hii"
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "hii");

        // 5. Press Up again at oldest entry -> stays at "hii" without resetting history cursor
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "hii");

        // 6. Press Down -> must step back to newer prompt "so whats"!
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "so whats");

        // 7. Press Down again -> returns to empty live draft ""
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "");

        // 8. Also test when "so whats" is typed as an unsubmitted draft, then Up -> "so whats" / "hii", Up again, then Down -> restores unsubmitted draft!
        dock.set_text("unsubmitted draft");
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "so whats");
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "hii");
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "hii");
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "so whats");
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "unsubmitted draft");
    }

    #[test]
    fn test_render_intellisense_popup_all_menu_styles() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let dir = tempfile::tempdir().unwrap();
        let mut dock = InputDock::new_with_workspace(dir.path());
        dock.set_text("so wh");
        let theme = Theme::default();
        let backend = TestBackend::new(100, 24);
        let mut terminal = Terminal::new(backend).unwrap();

        for spec in &crate::ui::intellisense::MENU_STYLE_SPECS {
            dock.menu_style = spec.style;
            terminal
                .draw(|f| {
                    let area = f.area();
                    dock.render(f, Rect::new(0, 18, 100, 3), &theme);
                    dock.render_slash_palette(f, area, &theme);
                })
                .unwrap();
        }
    }

    #[test]
    fn test_alt_up_down_and_plain_down_intellisense_navigation() {
        let dir = tempfile::tempdir().unwrap();
        let mut dock = InputDock::new_with_workspace(dir.path());
        dock.set_text("so whats ");

        let cands = dock.matching_intellisense_candidates();
        assert!(cands.len() >= 2);
        assert_eq!(dock.intellisense.selected_index, 0);

        // Alt+Down focuses popup and moves to index 1
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::ALT));
        assert!(dock.intellisense.popup_explicitly_focused);
        assert_eq!(dock.intellisense.selected_index, 1);

        // Alt+Up moves back to index 0
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
        assert_eq!(dock.intellisense.selected_index, 0);

        // Alt+Up at index 0 wraps to last candidate
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
        assert_eq!(dock.intellisense.selected_index, cands.len() - 1);

        // Alt+Down at last candidate wraps back to index 0
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::ALT));
        assert_eq!(dock.intellisense.selected_index, 0);

        // Once explicitly focused via Alt, Plain Down moves to index 1 and Tab completes candidate[1]
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(dock.intellisense.selected_index, 1);
        let expected_token = cands[1].insert_text.clone();
        dock.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert!(dock.get_text().contains(expected_token.trim()));
    }

    #[test]
    fn test_slash_commands_never_pollute_or_trap_up_down_prompt_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut dock = InputDock::new_with_workspace(dir.path());

        // 1. User submits a real conversational prompt
        dock.set_text("analyze our tui input box system");
        let sub_prompt = dock
            .handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("submit prompt");
        assert_eq!(sub_prompt.display, "analyze our tui input box system");

        // 2. User runs `/settings` and `/caveman ultra` afterwards
        dock.set_text("/settings");
        let sub_cmd1 = dock
            .handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("submit /settings");
        assert_eq!(sub_cmd1.full, "/settings");

        dock.set_text("/caveman ultra");
        let sub_cmd2 = dock
            .handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("submit /caveman ultra");
        assert_eq!(sub_cmd2.full, "/caveman ultra");

        // 3. User presses Up once -> immediately gets "analyze our tui input box system" (never "/settings"!)
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "analyze our tui input box system");
        assert!(!dock.has_active_slash_query());

        // 4. Even while typing mid-sentence with ambient Gboard suggestions active, pressing Up recalls history!
        dock.set_text("update the ");
        assert!(!dock.matching_intellisense_candidates().is_empty());
        dock.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "analyze our tui input box system");
        dock.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(dock.get_text(), "update the ");
    }

    #[test]
    fn test_unified_at_mentions_files_functions_types_images_and_auto_grounding() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::create_dir_all(dir.path().join("public")).unwrap();
        std::fs::write(
            dir.path().join("src/auth.ts"),
            "export class SessionGuard {\n  validateToken(): boolean { return true; }\n}\nexport function verifyHeader(): boolean {\n  return true;\n}\n",
        )
        .unwrap();
        let png_bytes: [u8; 32] = [
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H',
            b'D', b'R', 0x00, 0x00, 0x05, 0xA0, // 1440
            0x00, 0x00, 0x03, 0x84, // 900
            0x08, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        std::fs::write(dir.path().join("public/banner.png"), png_bytes).unwrap();

        let mut dock = InputDock::new_with_workspace(dir.path());

        // 1. Shift+Tab (`BackTab`) inside `@` cycles `All -> Files -> Functions -> Types -> Images`
        dock.set_text("check @");
        assert_eq!(dock.intellisense.mention_filter, MentionFilter::All);
        dock.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert_eq!(dock.intellisense.mention_filter, MentionFilter::Files);
        dock.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert_eq!(dock.intellisense.mention_filter, MentionFilter::Functions);
        let fn_cands = dock.matching_intellisense_candidates();
        assert!(fn_cands.iter().any(|c| c.insert_text == "@verifyHeader "));

        // 2. Submitting a prompt mentioning `@SessionGuard`, `@verifyHeader`, and `@public/banner.png`
        // keeps `display` clean while auto-attaching `<attached_images>` + `<mentioned_symbols>`!
        dock.set_text("align @SessionGuard and @verifyHeader with @public/banner.png");
        let sub = dock
            .handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .expect("submit @ mentions");
        assert_eq!(
            sub.display,
            "align @SessionGuard and @verifyHeader with @public/banner.png"
        );
        assert!(sub.full.contains("<attached_images>"));
        assert!(sub
            .full
            .contains("- @public/banner.png: path=\"public/banner.png\" (1440x900, image/png,"));
        assert!(sub.full.contains("<mentioned_symbols>"));
        assert!(sub.full.contains("@SessionGuard: class in `src/auth.ts`"));
        assert!(sub.full.contains("@verifyHeader: fn in `src/auth.ts`"));
    }

    #[test]
    fn test_global_corpus_gboard_continuity_and_chip_hotkeys() {
        let global_dir = tempfile::tempdir().unwrap();
        let ws1 = tempfile::tempdir().unwrap();
        let ws2 = tempfile::tempdir().unwrap();

        // Record prompts in Workspace 1
        {
            let mut dock1 = InputDock::new_with_global_corpus(ws1.path(), global_dir.path());
            dock1.set_text("update the changelog and push to main");
            let _ = dock1.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            dock1.set_text("update the documentation and run tests");
            let _ = dock1.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        }

        // Open fresh Workspace 2 -> global Gboard continuity + `Alt+2` chip selection work immediately!
        let mut dock2 = InputDock::new_with_global_corpus(ws2.path(), global_dir.path());
        dock2.set_text("update the ");
        let cands = dock2.matching_intellisense_candidates();
        assert!(cands.len() >= 2);

        // `Alt+2` selects the second Gboard ribbon chip directly
        let second_insert = cands[1].insert_text.clone();
        dock2.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT));
        assert!(dock2.get_text().contains(second_insert.trim()));
    }

    #[test]
    fn test_all_input_box_styles_render_and_preview_cleanly() {
        use crate::config::InputBoxStyle;
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let theme = Theme::aura_dark();
        let all_styles = [
            InputBoxStyle::Rounded,
            InputBoxStyle::LeftBar,
            InputBoxStyle::SplitBar,
            InputBoxStyle::TopBottom,
            InputBoxStyle::Square,
            InputBoxStyle::Double,
            InputBoxStyle::Minimal,
            InputBoxStyle::Underline,
        ];

        for style in all_styles {
            let mut dock = InputDock::new();
            dock.box_style = style;
            assert_eq!(dock.required_height(), 3);

            let backend = TestBackend::new(60, 3);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|f| {
                    dock.render(f, f.area(), &theme);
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
            assert!(
                rendered.contains("› "),
                "Style {:?} must render prompt prefix:\n{}",
                style,
                rendered
            );

            let preview = InputDock::render_box_preview(style, 54, &theme);
            assert_eq!(preview.len(), 3, "Preview for {:?} must be 3 rows", style);
        }
    }
}
