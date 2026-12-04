//! Theme switcher and streaming configuration modals rendering.

use crate::constants::THEME_NAME_DISPLAY_COLS;
use crate::ui::modals::common::compute_scroll_offset;
use crate::ui::theme::{Theme, ThemeInfo};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;
use std::sync::OnceLock;
use std::time::Instant;
use unicode_width::UnicodeWidthStr;

/// Monotonic millisecond clock anchored at first modal render so live animation previews
/// advance smoothly without system-clock jumps or floating-point epoch truncation.
fn preview_clock_millis() -> u64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars <= 3 {
        s.chars().take(max_chars).collect()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

#[derive(Debug, Clone)]
pub struct StylePreviewOption {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub preview: &'static [&'static str],
}

pub type TodoStyleOption = StylePreviewOption;
pub type SwarmStyleOption = StylePreviewOption;
pub type ToastStyleOption = StylePreviewOption;
pub type ToastSymbolOption = StylePreviewOption;
pub type ActivityStyleOption = StylePreviewOption;
pub type MenuStyleOption = StylePreviewOption;
pub type InputBoxStyleOption = StylePreviewOption;
pub type StatusBarStyleOption = StylePreviewOption;
pub type ContextMeterStyleOption = StylePreviewOption;
pub type ModeBarStyleOption = StylePreviewOption;
pub type ActivityHintStyleOption = StylePreviewOption;
pub type ToolCardStyleOption = StylePreviewOption;
pub type ToolIconStyleOption = StylePreviewOption;
pub type OutputFrameStyleOption = StylePreviewOption;
pub type OutputStyleOption = StylePreviewOption;
pub type OutputBadgeStyleOption = StylePreviewOption;
pub type TurnSummaryStyleOption = StylePreviewOption;
pub type DoctorStyleOption = StylePreviewOption;
pub type StickyPromptStyleOption = StylePreviewOption;

#[derive(Debug, Clone, Copy)]
pub struct VisibilityToggleOption {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

pub static INPUT_BOX_STYLE_OPTIONS: &[InputBoxStyleOption] = &[
    InputBoxStyleOption {
        id: "rounded",
        name: "Rounded Card",
        description: "Clean rounded border frame ╭──╮ / │ › … │ / ╰──╯",
        preview: &[],
    },
    InputBoxStyleOption {
        id: "left_bar",
        name: "Left Accent Rail (Default)",
        description: "Sleek thick left accent spine ┃ on elevated surface, open top/right/bottom",
        preview: &[],
    },
    InputBoxStyleOption {
        id: "split_bar",
        name: "Split Vertical Bars",
        description: "OpenCode-style vertical accent rails ┃ … ┃ with zero horizontal borders",
        preview: &[],
    },
    InputBoxStyleOption {
        id: "top_bottom",
        name: "Top & Bottom Rules",
        description: "Minimalist horizontal hairlines ─── above and below with open sides",
        preview: &[],
    },
    InputBoxStyleOption {
        id: "square",
        name: "Square Architectural Box",
        description: "Crisp 90-degree sharp square frame ┌──┐ / │ › … │ / └──┘",
        preview: &[],
    },
    InputBoxStyleOption {
        id: "double",
        name: "Double-Line Frame",
        description: "Bold classic double-ruled box ╔══╗ / ║ › … ║ / ╚══╝",
        preview: &[],
    },
    InputBoxStyleOption {
        id: "minimal",
        name: "Borderless Elevated",
        description: "Ultra-clean borderless surface with quiet vertical breathing room",
        preview: &[],
    },
    InputBoxStyleOption {
        id: "underline",
        name: "Accent Underline",
        description: "Open elevated input anchored by a single bottom accent hairline",
        preview: &[],
    },
];

pub static STATUS_BAR_STYLE_OPTIONS: &[StatusBarStyleOption] = &[
    StatusBarStyleOption {
        id: "classic",
        name: "Classic Dot & Pipe",
        description: "provider/model · effort | path · git:branch · badges",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "posh_pure",
        name: "Oh My Posh: Pure Minimal",
        description: "Airy Starship/Pure typography: model  effort  path on ⎇ branch (Unicode)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "posh_slash",
        name: "Oh My Posh: Clean Slash (Default)",
        description: "Minimalist hairline slash flow: model / effort / path / ⎇ branch (Unicode)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "posh_velvet",
        name: "Oh My Posh: Velvet Chips",
        description: "Soft theme-tinted flat chips with crisp left accent rail ▎ (Unicode)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "pills",
        name: "Oh My Posh: Soft Tinted Pills",
        description: "Velvety per-segment theme-blended pill chips with clean gaps (Unicode)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "posh_bubbles",
        name: "Oh My Posh: Bubbles Capsules",
        description: "Rounded … capsule pills inspired by Catppuccin & Bubbles (Nerd Font)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "powerline",
        name: "Oh My Posh: Powerline Ribbon",
        description: "Seamless color-blended contiguous ribbon with  transitions (Nerd Font)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "posh_slant",
        name: "Oh My Posh: Diagonal Slant",
        description: "Contiguous diagonal ribbon with smooth  cuts between segments (Nerd Font)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "posh_diamond",
        name: "Oh My Posh: Diamond Badges",
        description: "Spaced pointed  …  badges inspired by Atomic theme (Nerd Font)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "compact",
        name: "Compact Terse",
        description: "Short model name, abbreviated effort (lo/med/hi), and repo basename",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "minimal",
        name: "Minimalist Airy",
        description: "Quiet whitespace separation with zero divider punctuation",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "brackets",
        name: "Bracketed CLI Tags",
        description: "Structured [provider/model] [effort] [path] [git:branch] badges",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "icons",
        name: "Unicode Technical Icons (⎇ ◈ ⚡ ⌂)",
        description:
            "Universal 1-cell Unicode glyphs (◈ model · ⚡ effort │ ⌂ path · ⎇ main) — zero boxes",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "symbol_bubbles",
        name: "Oh My Posh: Bubbles + Symbols (⎇ ◈)",
        description:
            "Rounded … capsules with universal Unicode symbols (◈ ⚡ ⌂ ⎇) — zero boxes in any font",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "symbol_powerline",
        name: "Oh My Posh: Powerline + Symbols (⎇ ◈)",
        description:
            "Seamless  ribbon with universal Unicode symbols (◈ ⚡ ⌂ ⎇) — zero boxes in any font",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "emoji",
        name: "Expressive Emoji (🧠 ⚡ 📁 🌿)",
        description: "Full-color status bar emojis (🧠 model · ⚡ effort │ 📁 path · 🌿 branch)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "kaomoji",
        name: "Kaomoji Expressions ((◈_◈) / (•‿•))",
        description: "Playful Japanese kaomoji telemetry per segment",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "ascii",
        name: "Pure 7-bit ASCII ([model] | [git])",
        description:
            "Strict 7-bit ASCII bracketed segments with pipe dividers for universal terminals",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "nerd_icons",
        name: "Nerd Font: Clean Codicons (Nerd Font)",
        description: "Collision-free Nerd Font Codicon/FA glyphs per segment (requires Nerd Font)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "nerd_bubbles",
        name: "Nerd Font: Bubbles + Icons (Nerd Font)",
        description:
            "Oh My Posh … capsules with collision-free Codicons inside (requires Nerd Font)",
        preview: &[],
    },
    StatusBarStyleOption {
        id: "nerd_powerline",
        name: "Nerd Font: Powerline + Icons (Nerd Font)",
        description:
            "Oh My Posh  ribbon with collision-free Codicons per segment (requires Nerd Font)",
        preview: &[],
    },
];

pub static STATUS_BAR_INHERIT_OPTION: StatusBarStyleOption = StatusBarStyleOption {
    id: "inherit",
    name: "Inherit (Follow Global Style)",
    description: "Use the global 'All' Status Bar style without a custom override",
    preview: &[],
};

pub fn status_bar_options_for_target(
    target: crate::ui::modals::StatusBarTarget,
) -> Vec<StatusBarStyleOption> {
    if target == crate::ui::modals::StatusBarTarget::All {
        STATUS_BAR_STYLE_OPTIONS.to_vec()
    } else {
        let mut out = Vec::with_capacity(STATUS_BAR_STYLE_OPTIONS.len() + 1);
        out.push(STATUS_BAR_INHERIT_OPTION.clone());
        out.extend_from_slice(STATUS_BAR_STYLE_OPTIONS);
        out
    }
}

pub fn active_status_style_for_target(
    target: crate::ui::modals::StatusBarTarget,
    ui: &crate::config::UiConfig,
) -> String {
    use crate::ui::modals::StatusBarTarget;
    match target {
        StatusBarTarget::All => ui.status_bar_style_enum().as_str().to_string(),
        StatusBarTarget::Model => ui
            .status_model_style_override()
            .map(|s| s.as_str())
            .unwrap_or("inherit")
            .to_string(),
        StatusBarTarget::Effort => ui
            .status_effort_style_override()
            .map(|s| s.as_str())
            .unwrap_or("inherit")
            .to_string(),
        StatusBarTarget::Path => ui
            .status_path_style_override()
            .map(|s| s.as_str())
            .unwrap_or("inherit")
            .to_string(),
        StatusBarTarget::Git => ui
            .status_git_style_override()
            .map(|s| s.as_str())
            .unwrap_or("inherit")
            .to_string(),
        StatusBarTarget::Badges => ui
            .status_badges_style_override()
            .map(|s| s.as_str())
            .unwrap_or("inherit")
            .to_string(),
    }
}

pub fn set_status_style_for_target(
    target: crate::ui::modals::StatusBarTarget,
    style_id: &str,
    ui: &mut crate::config::UiConfig,
) {
    use crate::ui::modals::StatusBarTarget;
    match target {
        StatusBarTarget::All => ui.status_bar_style = style_id.to_string(),
        StatusBarTarget::Model => ui.status_model_style = style_id.to_string(),
        StatusBarTarget::Effort => ui.status_effort_style = style_id.to_string(),
        StatusBarTarget::Path => ui.status_path_style = style_id.to_string(),
        StatusBarTarget::Git => ui.status_git_style = style_id.to_string(),
        StatusBarTarget::Badges => ui.status_badges_style = style_id.to_string(),
    }
}

pub static CONTEXT_METER_STYLE_OPTIONS: &[ContextMeterStyleOption] = &[
    ContextMeterStyleOption {
        id: "compact",
        name: "Compact Readout (Default)",
        description: "Clean numeric readout: kv (99%) • 212.7k / 1M",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "circle",
        name: "Pie Circle Ring (○◔◑◕●)",
        description: "Progressive circular pie gauge with percentage: ● kv 98% · ◔ 21%",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "bar",
        name: "Block Progress Bar ([██░░░░░░])",
        description: "10-cell crisp bracketed progress bar with percentage",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "blocks",
        name: "Shaded Density Blocks (█▓▒░)",
        description: "Smooth sub-cell shaded block fill meter with percentage",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "braille",
        name: "Braille Micro-Meter (⣿⣦⣀⣀)",
        description: "High-resolution 24-step braille fill gauge with percentage",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "percent",
        name: "Percentage Only (ctx 21%)",
        description: "Clean minimal percentage readout without raw token numbers",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "pills",
        name: "Elevated Pill Badges",
        description: "Distinct elevated pill chips: kv 98% and ◔ 21%",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "minimal",
        name: "Ultra-Minimal",
        description: "Tightest possible numeric footprint: 99% kv · 212.7k/1M",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "gauge",
        name: "Thin Line Gauge (━━────────)",
        description: "Sleek horizontal rule meter with bold percentage label",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "symbol_circle",
        name: "Unicode Symbols + Pie (◈ 98% • ⌘ ◔)",
        description: "Universal 1-cell Unicode symbols with pie gauge — zero boxes in any font",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "symbol_bar",
        name: "Unicode Symbols + Bar (◈ 98% • ⌘ [██])",
        description: "Universal 1-cell Unicode symbols with sleek progress bar — zero boxes",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "emoji_bar",
        name: "Emoji + Bar (⚡ 98% • 🧠 [██░░])",
        description: "Expressive cache & brain emojis paired with block progress bar",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "kaomoji",
        name: "Kaomoji Meter ((•‿•) 98% · (◉_◉) 21%)",
        description: "Mood-aware kaomoji faces reacting to context utilization thresholds",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "ascii_bar",
        name: "Pure ASCII Bar (kv 98% | [##......])",
        description: "Strict 7-bit ASCII hash-and-dot meter with zero Unicode glyphs",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "nerd_icons",
        name: "Nerd Font: Codicons + Pie (Nerd Font)",
        description:
            "Collision-free Nerd Font Codicon cache & chip icons with pie ring (requires Nerd Font)",
        preview: &[],
    },
    ContextMeterStyleOption {
        id: "nerd_bar",
        name: "Nerd Font: Codicons + Bar (Nerd Font)",
        description:
            "Collision-free Nerd Font Codicon icons with block progress bar (requires Nerd Font)",
        preview: &[],
    },
];

pub static MODE_BAR_STYLE_OPTIONS: &[ModeBarStyleOption] = &[
    ModeBarStyleOption {
        id: "classic",
        name: "Classic Piped Strip",
        description: "· ponytail:full | caveman:full | streaming",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "posh_pure",
        name: "Oh My Posh: Pure Minimal",
        description: "Quiet indicator dots & soft labels: • ponytail·full  • stream (Unicode)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "posh_slash",
        name: "Oh My Posh: Clean Slash",
        description: "Minimal hairline slashes: ponytail·full / caveman·full / stream (Unicode)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "posh_velvet",
        name: "Oh My Posh: Velvet Chips",
        description: "Soft theme-tinted chips with thin accent rail ▎ (Unicode)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "pills",
        name: "Oh My Posh: Soft Tinted Pills",
        description: "Velvety per-mode tinted pill chips with clean gaps (Unicode)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "posh_bubbles",
        name: "Oh My Posh: Bubbles Capsules",
        description: "Rounded ponytail·full stream capsules (Nerd Font)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "posh_powerline",
        name: "Oh My Posh: Right Powerline",
        description: "Right-aligned seamless ribbon with  transitions (Nerd Font)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "posh_slant",
        name: "Oh My Posh: Right Slant (Default)",
        description: "Right-aligned diagonal slant ribbon with  transitions (Nerd Font)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "dots",
        name: "Status LED Dots (● / ○)",
        description: "Filled active dots ● and hollow inactive dots ○ per mode",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "compact",
        name: "Compact Short Tags",
        description: "Ultra-terse abbreviations: pt:full · cm:full · strm",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "minimal",
        name: "Minimal Spaced",
        description: "Clean open typography without pipes or leading dots",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "brackets",
        name: "Bracketed Tags ([ponytail:full])",
        description: "Structured CLI bracket tags around each active mode",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "icons",
        name: "Unicode Technical Symbols (✦ ◈ ▸)",
        description: "Universal 1-cell Unicode symbols (✦ ponytail·full · ◈ caveman·full · ▸ stream) — zero boxes",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "symbol_bubbles",
        name: "Oh My Posh: Bubbles + Symbols (✦ ◈ ▸)",
        description: "Rounded … capsules with universal Unicode symbols (✦ ◈ ▸) — zero boxes in any font",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "symbol_powerline",
        name: "Oh My Posh: Powerline + Symbols (✦ ◈)",
        description: "Right-aligned  Powerline ribbon with universal Unicode symbols — zero boxes",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "emoji",
        name: "Expressive Emoji (✨ 🔥 ⚡)",
        description: "Full-color mode emojis: ✨ ponytail·full · 🔥 caveman·full · ⚡ stream",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "kaomoji",
        name: "Kaomoji Expressions ((✧_✧) (ง•_•)ง)",
        description: "Expressive Japanese kaomoji faces per active mode",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "ascii",
        name: "Pure 7-bit ASCII (* | # | >)",
        description: "Strict 7-bit ASCII mode strip: * ponytail:full | # caveman:full | > streaming",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "nerd_icons",
        name: "Nerd Font: Clean Codicons (Nerd Font)",
        description: "Collision-free Nerd Font Codicon mode glyphs (requires Nerd Font)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "nerd_bubbles",
        name: "Nerd Font: Bubbles + Icons (Nerd Font)",
        description: "Oh My Posh … capsules with collision-free Codicons (requires Nerd Font)",
        preview: &[],
    },
    ModeBarStyleOption {
        id: "hidden",
        name: "Hidden (Hide Entire Strip)",
        description: "Completely hides the ponytail / caveman / streaming mode strip",
        preview: &[],
    },
];

pub static ACTIVITY_HINT_STYLE_OPTIONS: &[ActivityHintStyleOption] = &[
    ActivityHintStyleOption {
        id: "classic",
        name: "Classic Hint (Default)",
        description: "(6.3s · esc to cancel) or (6.3s • esc to interrupt)",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "timer_only",
        name: "Timer Only (Hide 'esc' Text)",
        description: "Clean elapsed seconds (6.3s) without the interrupt hint text",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "minimal",
        name: "Minimal Inline (6.3s · esc)",
        description: "Compact unparenthesized timer with subtle esc indicator",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "pill",
        name: "Bracket Pill ([6.3s | esc])",
        description: "Crisp bracketed telemetry badge with bold elapsed seconds",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "bracket",
        name: "Angle Badge (⟨6.3s · ⎋ interrupt⟩)",
        description: "Architectural angle-bracket indicator with escape glyph ⎋",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "dot",
        name: "Dot Trail (· 6.3s · esc to stop)",
        description: "Accent dot separator with quiet stop reminder",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "compact",
        name: "Bare Seconds (6.3s)",
        description: "Ultra-minimal elapsed timer with zero brackets or hint text",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "symbols",
        name: "Unicode Symbols (◷ 6.3s · ⎋ cancel)",
        description: "Universal 1-cell clock & escape glyphs — crisp in every terminal font",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "emoji",
        name: "Expressive Emoji (⏱ 6.3s · 🛑 esc)",
        description: "Stopwatch and stop-sign emojis for elapsed time and interrupt hint",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "kaomoji",
        name: "Kaomoji Timer ((•_•) 6.3s · esc)",
        description: "Playful kaomoji face alongside live elapsed seconds",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "ascii",
        name: "Pure 7-bit ASCII ((6.3s | esc))",
        description: "Strict 7-bit ASCII timer and interrupt reminder",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "nerdfont",
        name: "Nerd Font Codicon Clock (Nerd Font)",
        description:
            "Collision-free Nerd Font Codicon clock glyph + elapsed seconds (requires Nerd Font)",
        preview: &[],
    },
    ActivityHintStyleOption {
        id: "hidden",
        name: "Hidden (No Timer or Hint)",
        description: "Completely hides both elapsed timer and esc interrupt hint",
        preview: &[],
    },
];

pub static TOOL_CARD_STYLE_OPTIONS: &[ToolCardStyleOption] = &[
    ToolCardStyleOption {
        id: "classic",
        name: "Classic Tree (Default)",
        description: "Clean inline tree (`• Bash cmd` / `  │ out` / `  └ ✓ completed (48ms)`)",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "rounded_card",
        name: "Rounded Card Frame (╭─ … ─╮)",
        description: "Full rounded card container with right-aligned status & timing pill",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "square_card",
        name: "Square Architectural Card (┌─ … ─┐)",
        description: "Crisp 90-degree bordered box card with status badge in top rule",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "left_rail",
        name: "Left Accent Rail Card (┃)",
        description:
            "Tinted elevated card with thick semantic left rail ┃ and right-aligned status",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "split_bar",
        name: "OpenCode Split-Bar Card (┃ … ┃)",
        description: "Dual vertical accent rails on elevated surface with zero horizontal borders",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "posh_pill",
        name: "Oh My Posh: Header Pill (▎ Bash )",
        description: "Soft theme-tinted tool pill header, crisp ▎ gutter, and tinted status pill",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "posh_bubbles",
        name: "Oh My Posh: Bubbles Capsule (Bash)",
        description: "Rounded Oh My Posh capsule header & footer pills with clean │ output gutter",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "compact",
        name: "Compact Inline (Dense)",
        description: "Single-line header with inline timing badge + quiet indented output",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "minimal",
        name: "Minimalist Hairline (── Bash ──)",
        description: "Subtle horizontal rule header with borderless indented output",
        preview: &[],
    },
    ToolCardStyleOption {
        id: "brackets",
        name: "CLI Telemetry Block ([BASH])",
        description: "Developer CLI bracket header `[BASH]` with `>` output lines & `[OK · 48ms]`",
        preview: &[],
    },
];

pub static TOOL_ICON_STYLE_OPTIONS: &[ToolIconStyleOption] = &[
    ToolIconStyleOption {
        id: "minimal",
        name: "1. Minimal Clean (`•` / `✓` / `✗`)",
        description: "Ultra-clean minimal bullet and checkmark indicators",
        preview: &[],
    },
    ToolIconStyleOption {
        id: "symbols",
        name: "2. Semantic Unicode (`❯` `⊕` `✎` `±` `≡` `◎` `☑` `✚` · Default)",
        description: "Matched 1-cell Unicode icons (❯ Shell, ⊕ Web, ✎ Write, ± Patch, ≡ Read, ◎ Search, ☑ Plan, ⎇ Git, ⬡ Swarm, ✚ Doctor) — zero boxes",
        preview: &[],
    },
    ToolIconStyleOption {
        id: "ascii",
        name: "3. Pure 7-bit ASCII (`$` `@` `+` `~` `[OK]`)",
        description: "Strict 7-bit ASCII semantic prefixes ($ Bash, @ Web, + Write, ~ Edit, [OK])",
        preview: &[],
    },
    ToolIconStyleOption {
        id: "emoji",
        name: "4. Expressive Emoji (`⚡` `🌐` `📝` `🔧` `✅`)",
        description: "Full-color category emojis for Bash, Browser, Files, Search, Plans, and Subagents",
        preview: &[],
    },
    ToolIconStyleOption {
        id: "kaomoji",
        name: "5. Kaomoji Expressions (`(ง°_°)ง` `( °o°)`)",
        description: "Expressive Japanese kaomoji faces per tool category and completion status",
        preview: &[],
    },
    ToolIconStyleOption {
        id: "nerdfont",
        name: "6. Nerd Font: Codicons (VS Code · Auto Zero-Box)",
        description: "Collision-free VS Code Codicons per tool & thought header (auto zero-box fallback)",
        preview: &[],
    },
    ToolIconStyleOption {
        id: "openmono",
        name: "7. OpenMono Nerd: 1-Cell Octicons (openmono.com)",
        description: "Strict 1-cell GitHub Octicons tuned for OpenMono Nerd (diff, terminal, globe, pulse, sparkles)",
        preview: &[],
    },
    ToolIconStyleOption {
        id: "nerd_material",
        name: "8. Nerd Font: Material Design (MDI v3 · Auto Zero-Box)",
        description: "Expressive Material Design icons (stethoscope, robot, console, web, wrench, magnify)",
        preview: &[],
    },
    ToolIconStyleOption {
        id: "none",
        name: "9. No Icons (Pure Typography)",
        description: "Zero leading bullets or symbols — clean pure text headers",
        preview: &[],
    },
];

pub static OUTPUT_FRAME_STYLE_OPTIONS: &[OutputFrameStyleOption] = &[
    OutputFrameStyleOption {
        id: "none",
        name: "None (Clean Stream)",
        description: "No top divider or frame — seamless borderless prose stream",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "open_rounded",
        name: "Open Rounded Frame (╭─ ✦ minicode ─╮ / ╰──╯)",
        description: "Open-sided rounded top & bottom brackets with clean indented body (spotless copy-paste)",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "open_rounded_minimal",
        name: "Open Rounded Minimal (╭────╮ / ╰────╯)",
        description: "Label-free open-sided rounded top & bottom brackets around indented output",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "open_rounded_nerd",
        name: "Open Rounded + Nerd Font Icon",
        description: "Open-sided rounded frame with auto-detecting Nerd Font badge (zero-box fallback)",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "open_rounded_emoji",
        name: "Open Rounded + Emoji (╭─ ✨ minicode ─╮)",
        description: "Open-sided rounded top & bottom brackets with expressive sparkle badge",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "open_square",
        name: "Open Square Architectural (┌─ minicode ─┐)",
        description: "Crisp 90-degree open-sided top & bottom architectural brackets",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "open_double",
        name: "Open Double Bracket (╔═ minicode ═╗)",
        description: "Bold double-ruled open-sided top & bottom response frame",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "open_top_only",
        name: "Open Top Cap Only (╭─ ✦ minicode ─╮)",
        description: "Rounded open top header bracket with open bottom — airy stream separation",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "full_card",
        name: "Full Rounded Card (╭──╮ / │ … │ / ╰──╯)",
        description: "Complete 4-sided enclosed rounded card container around each response",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "left_rail",
        name: "Left Accent Spine (┃ ✦ minicode)",
        description: "Linear/Notion-style continuous left vertical rail with zero horizontal clutter",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "full_rule",
        name: "Full Hairline Rule (──────────────)",
        description: "Clean full-width single horizontal hairline separating each response",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "medium_rule",
        name: "Medium Balanced Rule (──────────)",
        description: "Half-width centered-proportion horizontal hairline above each response",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "short_rule",
        name: "Minimal Short Rule (──────)",
        description: "Quiet 14-column minimalist divider hairline above each response",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "labeled_rule",
        name: "Labeled Hairline (── minicode ─────)",
        description: "Minimalist inline 'minicode' label embedded in a full-width top hairline",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "gradient_rule",
        name: "Gradient Fade Rule (━━━━───┈┈┈)",
        description: "Smooth theme-accent to border color gradient hairline above each response",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "posh_pill",
        name: "Oh My Posh: Capsule Pill (✦ minicode ── · Default)",
        description: "Rounded Oh My Posh capsule header badge with trailing hairline rule",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "posh_powerline",
        name: "Oh My Posh: Powerline Ribbon ( minicode  ─)",
        description: "Angled Powerline header ribbon with trailing hairline rule",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "dashed_rule",
        name: "Dashed Hairline Rule (╌╌╌╌╌╌╌╌╌╌)",
        description: "Subtle full-width dashed horizontal separator above each response",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "dotted_rule",
        name: "Editorial Dotted Rule (┈┈┈┈┈┈┈┈┈┈)",
        description: "Ultra-light Report-Skill dotted hairline above each response",
        preview: &[],
    },
    OutputFrameStyleOption {
        id: "ascii_frame",
        name: "ASCII Open Frame (+-- minicode ---+)",
        description: "Pure 7-bit ASCII open-sided top & bottom response frame for max portability",
        preview: &[],
    },
];

pub static OUTPUT_STYLE_OPTIONS: &[OutputStyleOption] = &[
    OutputStyleOption {
        id: "default",
        name: "Default (Aura Current + Callouts)",
        description:
            "Current minicode Markdown styling upgraded with > [!TIP] callouts & checklists",
        preview: &[],
    },
    OutputStyleOption {
        id: "minimal",
        name: "Minimal (Linear / Vercel Editorial)",
        description:
            "Borderless left-rail code blocks, booktabs hairline tables, auto right-aligned metrics",
        preview: &[],
    },
    OutputStyleOption {
        id: "editorial",
        name: "Editorial Report (Report-Skill)",
        description:
            "Double-underlined H1, hairline H2, thick callout strips, booktabs numeric tables",
        preview: &[],
    },
    OutputStyleOption {
        id: "workspace",
        name: "Workspace Doc (Notion / README)",
        description:
            "Rounded code cards, rounded tables, roadmap checklists & structured H1–H3 ladder",
        preview: &[],
    },
    OutputStyleOption {
        id: "posh",
        name: "Oh My Posh (Pills & Powerline)",
        description:
            "Capsule H1 pills, powerline H2 banners, capsule code tags & tinted callout pills",
        preview: &[],
    },
    OutputStyleOption {
        id: "nerdfont",
        name: "Nerd Font Icons (Auto Zero-Box)",
        description:
            "Nerd Font Codicons on headings, code blocks, callouts & checklists (zero-box fallback)",
        preview: &[],
    },
    OutputStyleOption {
        id: "symbols",
        name: "Unicode Technical Symbols (◈ ▸ ⌘ ✦)",
        description:
            "Universal 1-cell Unicode glyphs across headings, code headers, callouts & bullets",
        preview: &[],
    },
    OutputStyleOption {
        id: "emoji",
        name: "Emoji Expressive (📌 💻 💡 ⚠️ ✅)",
        description:
            "Full-color emojis on headings, code headers, callouts & completion checklists",
        preview: &[],
    },
    OutputStyleOption {
        id: "kaomoji",
        name: "Kaomoji Playful ((✦‿✦) (✧ω✧))",
        description:
            "Friendly kaomoji expressions on headings & callouts with clean code and tables",
        preview: &[],
    },
    OutputStyleOption {
        id: "ascii",
        name: "ASCII Classic (=== / +---+ / [x])",
        description: "Strict 7-bit ASCII headings, tables, code fences, callouts & checklists",
        preview: &[],
    },
];

pub static OUTPUT_BADGE_STYLE_OPTIONS: &[OutputBadgeStyleOption] = &[
    OutputBadgeStyleOption {
        id: "sparkle",
        name: "Sparkle (`✦` Default)",
        description: "Crisp 1-cell Unicode sparkle `✦` before `minicode` (zero-box universal)",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "diamond",
        name: "Unicode Diamond (`◈`)",
        description: "Clean architectural 1-cell diamond `◈` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "bot_symbol",
        name: "Geometric Bot (`❖`)",
        description: "Minimal geometric 1-cell assistant marker `❖` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "bolt",
        name: "Technical Bolt (`⚡`)",
        description: "High-energy lightning badge `⚡` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "nerdfont",
        name: "Nerd Font Bot Icon (Auto Zero-Box)",
        description:
            "Auto-detecting Nerd Font Codicon robot (zero-box `❖` fallback if no Nerd Font)",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "nerdfont_sparkle",
        name: "Nerd Font Sparkle (Auto Zero-Box)",
        description:
            "Auto-detecting Nerd Font sparkle icon (zero-box `★` fallback if no Nerd Font)",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "emoji_sparkle",
        name: "Emoji Sparkle (`✨`)",
        description: "Expressive sparkle emoji `✨` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "emoji_robot",
        name: "Emoji Robot (`🤖`)",
        description: "Expressive robot emoji `🤖` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "emoji_paw",
        name: "Emoji Paw (`🐾` Catppuccin Style)",
        description: "Cute paw-print emoji `🐾` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "emoji_rocket",
        name: "Emoji Rocket (`🚀`)",
        description: "Launch rocket emoji `🚀` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "ascii",
        name: "ASCII Chevron (`>`)",
        description: "Strict 7-bit ASCII prompt chevron `>` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "ascii_star",
        name: "ASCII Asterisk (`*`)",
        description: "Strict 7-bit ASCII star `*` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "kaomoji",
        name: "Kaomoji Smile (`(•‿•)`)",
        description: "Friendly calm static kaomoji `(•‿•)` before `minicode`",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "kaomoji_animated",
        name: "Animated Kaomoji (`(•‿•)` ↔ `(✧‿✧)`)",
        description:
            "Live blinking & smiling kaomoji while streaming; rests warmly on `(•‿•)` when idle",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "kaomoji_cat",
        name: "Animated Cat Kaomoji (`(=^･ω･^=)`)",
        description:
            "Playful animated blinking cat kaomoji while streaming; rests gently when idle",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "sparkle_animated",
        name: "Animated Sparkle Pulse (`✦` `✧` `✶` `✷`)",
        description: "Subtle 1-cell pulsing Unicode star animation while streaming",
        preview: &[],
    },
    OutputBadgeStyleOption {
        id: "none",
        name: "None (Pure `minicode` Text)",
        description: "Zero leading badge icon — pure clean `minicode` typography",
        preview: &[],
    },
];

pub static TURN_SUMMARY_STYLE_OPTIONS: &[TurnSummaryStyleOption] = &[
    TurnSummaryStyleOption {
        id: "minimal",
        name: "Minimal Quiet (`12.4k tokens · 18.4s`)",
        description: "Subtle muted token count and total turn time with clean breathing room",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "compact",
        name: "Compact Ultra-Tight (`12.4k · 18.4s`)",
        description: "Ultra-dense numeric readout for minimal visual footprint",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "detailed",
        name: "Detailed Accent (`tokens 12.4k · time 18.4s` Default)",
        description: "Explicit labeled metrics with bold semantic theme accents",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "symbols",
        name: "Unicode Symbols (`◈ 12.4k tok · ◷ 18.4s`)",
        description: "Universal 1-cell technical icons for tokens, elapsed time, tools & KV",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "nerdfont",
        name: "Nerd Font Icons (Auto Zero-Box)",
        description:
            "Auto-detecting Nerd Font Codicons for tokens, clock & tools (zero-box fallback)",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "posh_pill",
        name: "Oh My Posh: Capsule Pills (`◈ 12.4k tok`)",
        description: "Rounded Oh My Posh tinted capsule pills for each turn metric",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "posh_powerline",
        name: "Oh My Posh: Powerline Ribbon (` 12.4k tok `)",
        description: "Angled Powerline telemetry segments at the end of each task turn",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "brackets",
        name: "CLI Brackets (`[12.4k tok | 18.4s]`)",
        description: "Developer terminal bracket readout with color-coded metrics",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "emoji",
        name: "Emoji Expressive (`🪙 12.4k tok · ⏱ 18.4s`)",
        description: "Full-color emojis for tokens, time, tools, KV cache & cost",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "kaomoji",
        name: "Kaomoji Friendly (`(•‿•) 12.4k tok · 18.4s`)",
        description: "Friendly kaomoji sign-off beside total turn tokens and elapsed time",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "dotted",
        name: "Editorial Dotted (`· 12.4k tokens · 18.4s ·`)",
        description: "Quiet publication-style dotted end-of-turn telemetry line",
        preview: &[],
    },
    TurnSummaryStyleOption {
        id: "ascii",
        name: "ASCII Classic (`12.4k tok | 18.4s`)",
        description: "Pure 7-bit ASCII pipe-separated metrics for maximum portability",
        preview: &[],
    },
];

pub static DOCTOR_STYLE_OPTIONS: &[DoctorStyleOption] = &[
    DoctorStyleOption {
        id: "aura",
        name: "Aura Rounded (Default)",
        description: "Rounded hero score card, smooth gauge bar, sparkline & detail drawer",
        preview: &[],
    },
    DoctorStyleOption {
        id: "nerdfont",
        name: "Nerd Font Codicons (Auto Zero-Box)",
        description:
            "Auto-detecting Codicon headers & severity glyphs with zero-box Unicode fallback",
        preview: &[],
    },
    DoctorStyleOption {
        id: "kaomoji",
        name: "Expressive Kaomoji (`(•‿•)` / `(×_×)`)",
        description: "Score-reactive Kaomoji mood faces & playful diagnostic markers",
        preview: &[],
    },
    DoctorStyleOption {
        id: "emoji",
        name: "Semantic Emoji (`🩺` / `💚` / `🚨`)",
        description:
            "Colorful stethoscope header, traffic-light score faces & emoji severity icons",
        preview: &[],
    },
    DoctorStyleOption {
        id: "ascii",
        name: "Pure 7-bit ASCII (`+--+` / `[CRIT]`)",
        description: "100% pure 7-bit ASCII borders, `=`/`-` gauge & bracket tags for any terminal",
        preview: &[],
    },
    DoctorStyleOption {
        id: "posh",
        name: "Oh My Posh Capsule (`92/100 (A)`)",
        description: "Rounded Powerline capsule badges with thick left accent rail",
        preview: &[],
    },
    DoctorStyleOption {
        id: "flutter",
        name: "Flutter Doctor Classic (`█`/`░` Box)",
        description: "High-contrast flutter_doctor-inspired bordered score box & block fill bar",
        preview: &[],
    },
    DoctorStyleOption {
        id: "minimal",
        name: "Clean Minimalist (Borderless)",
        description: "Open hairline rules without heavy box chrome for maximum breathing room",
        preview: &[],
    },
    DoctorStyleOption {
        id: "cyber",
        name: "Cyber Neon HUD (`╔═══╗` / `▰▱`)",
        description: "Double-line sci-fi HUD frames with segmented telemetry blocks",
        preview: &[],
    },
    DoctorStyleOption {
        id: "compact",
        name: "Compact High-Density",
        description: "Slim 3-line hero banner dedicating maximum rows to diagnostics",
        preview: &[],
    },
];

pub static STICKY_PROMPT_STYLE_OPTIONS: &[StickyPromptStyleOption] = &[
    StickyPromptStyleOption {
        id: "accent_rail",
        name: "Accent Rail (Default)",
        description:
            "Elevated surface with thick left accent rail `┃`, formatted markdown & full-width hairline",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "clean_rule",
        name: "Clean Rule",
        description: "Open canvas with `›` chevron, bold inline markdown & full-width bottom rule",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "rounded_card",
        name: "Rounded Card (`╭─ Prompt ─╮`)",
        description: "Sleek rounded box header with embedded `+N lines` counter badge in top rail",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "compact_pill",
        name: "Compact 1-Line",
        description: "Ultra-lean single-row sticky bar maximizing vertical timeline viewport",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "cyber_hud",
        name: "Cyber HUD (`◢ PROMPT ▸`)",
        description: "Sci-fi telemetry strip on elevated surface with angled corners & badge",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "posh_ribbon",
        name: "Oh My Posh Ribbon",
        description: "Inverted accent `PROMPT` pill with chevron & dedicated `+N lines` chip",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "minimal_ghost",
        name: "Minimal Ghost",
        description: "Ultra-quiet borderless top strip with gentle muted text and zero dividers",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "double_frame",
        name: "Double Frame (`║` / `═══`)",
        description: "Architectural double-line vertical rails and full-width double bottom rule",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "bracket_tag",
        name: "Bracket Tag (`[prompt]`)",
        description: "Monospace CLI `[prompt]` tag with dotted full-width hairline separator",
        preview: &[],
    },
    StickyPromptStyleOption {
        id: "hidden",
        name: "Hidden (Off)",
        description: "Disable the sticky prompt banner completely when scrolling up",
        preview: &[],
    },
];

pub static VISIBILITY_TOGGLE_OPTIONS: &[VisibilityToggleOption] = &[
    VisibilityToggleOption {
        id: "thought_tokens",
        group: "Inline",
        name: "Thought Token Usage",
        description: "Show estimated tokens inline on '• Thought for 0.9s · 342 tokens'",
    },
    VisibilityToggleOption {
        id: "kv_cache",
        group: "Context",
        name: "KV Cache Hit Rate",
        description: "Show prompt KV cache badge ('kv (99%)') in bottom-right status bar",
    },
    VisibilityToggleOption {
        id: "context_meter",
        group: "Context",
        name: "Context Occupancy Meter",
        description: "Show active context token meter ('212.7k / 1M') in bottom-right bar",
    },
    VisibilityToggleOption {
        id: "show_cost",
        group: "Context",
        name: "Session Cost ($ USD)",
        description: "Show estimated cumulative session spend beside the context meter",
    },
    VisibilityToggleOption {
        id: "ponytail_badge",
        group: "Modes",
        name: "Ponytail Mode Badge",
        description: "Show 'ponytail:full / off' indicator in the mode strip above input",
    },
    VisibilityToggleOption {
        id: "caveman_badge",
        group: "Modes",
        name: "Caveman Mode Badge",
        description: "Show 'caveman:full / off' indicator in the mode strip above input",
    },
    VisibilityToggleOption {
        id: "streaming_badge",
        group: "Modes",
        name: "Streaming Mode Badge",
        description: "Show 'streaming' indicator in the mode strip above input",
    },
    VisibilityToggleOption {
        id: "status_model",
        group: "Status",
        name: "Provider & Model Name",
        description: "Show 'provider/model' label in the bottom-left status bar",
    },
    VisibilityToggleOption {
        id: "status_effort",
        group: "Status",
        name: "Effort / Reasoning Level",
        description: "Show 'low / medium / high' effort level in the bottom-left bar",
    },
    VisibilityToggleOption {
        id: "status_path",
        group: "Status",
        name: "Workspace Directory Path",
        description: "Show current project path ('~/.../repo') in the bottom-left bar",
    },
    VisibilityToggleOption {
        id: "status_git",
        group: "Status",
        name: "Git Branch Badge",
        description: "Show 'git:main' branch indicator in the bottom-left status bar",
    },
    VisibilityToggleOption {
        id: "status_badges",
        group: "Status",
        name: "MCP / Swarm / Tasks Badges",
        description: "Show active MCP servers, MiniPub swarm, and background task telemetry",
    },
    VisibilityToggleOption {
        id: "interrupt_hint",
        group: "Activity",
        name: "Timer & Interrupt Hint",
        description: "Show '(6.3s • esc to interrupt)' next to the live activity spinner",
    },
    VisibilityToggleOption {
        id: "nerd_font_pua",
        group: "Icons",
        name: "Force Nerd Font PUA Glyphs",
        description: "Force raw Nerd Font Codicons (OFF = auto-detect & zero-box Unicode fallback)",
    },
    VisibilityToggleOption {
        id: "turn_summary",
        group: "TurnEnd",
        name: "Turn Summary Footer",
        description: "Show end-of-turn summary footer (tokens & time) below completed tasks",
    },
    VisibilityToggleOption {
        id: "turn_tokens",
        group: "TurnEnd",
        name: "Turn Total Tokens",
        description: "Show total tokens consumed by the completed task turn ('12.4k tokens')",
    },
    VisibilityToggleOption {
        id: "turn_duration",
        group: "TurnEnd",
        name: "Turn Total Time",
        description: "Show total wall-clock elapsed time taken by the completed task ('18.4s')",
    },
    VisibilityToggleOption {
        id: "turn_tools",
        group: "TurnEnd",
        name: "Turn Tool Calls Count",
        description: "Show how many tool calls ran during the task turn ('4 tools')",
    },
    VisibilityToggleOption {
        id: "turn_cost",
        group: "TurnEnd",
        name: "Turn Cost ($ USD)",
        description: "Show estimated USD spend for that single task turn ('$0.014')",
    },
    VisibilityToggleOption {
        id: "turn_model",
        group: "TurnEnd",
        name: "Turn Model Name",
        description: "Show the model name inside the end-of-turn summary footer",
    },
    VisibilityToggleOption {
        id: "turn_kv_cache",
        group: "TurnEnd",
        name: "Turn KV Cache %",
        description: "Show turn-level prompt KV cache hit rate ('kv 92%') in the summary footer",
    },
    VisibilityToggleOption {
        id: "doctor_inline_card",
        group: "Doctor",
        name: "Inline Doctor Timeline Card",
        description:
            "Render animated MiniDoctor scanning card & score gauge inline when project_doctor runs",
    },
    VisibilityToggleOption {
        id: "doctor_inline_findings",
        group: "Doctor",
        name: "Inline Doctor Top Findings",
        description:
            "Show top priority CRIT/ERR/WARN findings preview inside the inline MiniDoctor card",
    },
    VisibilityToggleOption {
        id: "doctor_sparkline",
        group: "Doctor",
        name: "Doctor Trend Sparkline",
        description: "Show historical score sparkline ('▁▃▅▆▇█') & score delta in /doctor",
    },
    VisibilityToggleOption {
        id: "doctor_subscores",
        group: "Doctor",
        name: "Doctor Dimension Scores",
        description: "Show Correctness/Security/Perf/Arch/Maint sub-scores inside /doctor hero",
    },
    VisibilityToggleOption {
        id: "doctor_detail_drawer",
        group: "Doctor",
        name: "Doctor Detail Drawer",
        description: "Show bottom Why/Fix/Snippet detail panel inside /doctor (hide for more rows)",
    },
    VisibilityToggleOption {
        id: "doctor_animate_reveal",
        group: "Doctor",
        name: "Doctor Score Reveal Anim",
        description:
            "Animate smooth ease-out Health Score count-up & gauge fill when /doctor completes",
    },
    VisibilityToggleOption {
        id: "sticky_prompt",
        group: "Header",
        name: "Sticky Prompt Header",
        description: "Pin the active user prompt at the top of the timeline while scrolling",
    },
];

pub fn visibility_toggle_is_enabled(id: &str, ui: &crate::config::UiConfig) -> bool {
    match id {
        "sticky_prompt" => {
            ui.effective_sticky_prompt_style() != crate::config::StickyPromptStyle::Hidden
        }
        "thought_tokens" => ui.show_thought_tokens,
        "kv_cache" => ui.show_kv_cache,
        "context_meter" => ui.show_context_meter,
        "show_cost" => ui.show_cost,
        "ponytail_badge" => ui.show_ponytail_badge,
        "caveman_badge" => ui.show_caveman_badge,
        "streaming_badge" => ui.show_streaming_badge,
        "status_model" => ui.show_status_model,
        "status_effort" => ui.show_status_effort,
        "status_path" => ui.show_status_path,
        "status_git" => ui.show_status_git,
        "status_badges" => ui.show_status_badges,
        "interrupt_hint" => ui.show_interrupt_hint,
        "nerd_font_pua" => ui.nerd_font_pua,
        "turn_summary" => ui.show_turn_summary,
        "turn_tokens" => ui.show_turn_tokens,
        "turn_duration" => ui.show_turn_duration,
        "turn_tools" => ui.show_turn_tools,
        "turn_cost" => ui.show_turn_cost,
        "turn_model" => ui.show_turn_model,
        "turn_kv_cache" => ui.show_turn_kv_cache,
        "doctor_inline_card" => ui.show_doctor_inline_card,
        "doctor_inline_findings" => ui.show_doctor_inline_findings,
        "doctor_sparkline" => ui.show_doctor_sparkline,
        "doctor_subscores" => ui.show_doctor_subscores,
        "doctor_detail_drawer" => ui.show_doctor_detail_drawer,
        "doctor_animate_reveal" => ui.doctor_animate_reveal,
        _ => true,
    }
}

pub fn toggle_visibility_option(
    id: &str,
    ui: &mut crate::config::UiConfig,
) -> Option<(&'static str, bool)> {
    if id == "sticky_prompt" {
        let was_shown =
            ui.effective_sticky_prompt_style() != crate::config::StickyPromptStyle::Hidden;
        if was_shown {
            ui.show_sticky_prompt = false;
            return Some(("Sticky Prompt Header", false));
        }
        ui.show_sticky_prompt = true;
        if ui.sticky_prompt_style_enum() == crate::config::StickyPromptStyle::Hidden {
            ui.sticky_prompt_style = "accent_rail".to_string();
        }
        return Some(("Sticky Prompt Header", true));
    }
    let field = match id {
        "thought_tokens" => (&mut ui.show_thought_tokens, "Thought Token Usage"),
        "kv_cache" => (&mut ui.show_kv_cache, "KV Cache Indicator"),
        "context_meter" => (&mut ui.show_context_meter, "Context Occupancy Meter"),
        "show_cost" => (&mut ui.show_cost, "Session Cost Readout"),
        "ponytail_badge" => (&mut ui.show_ponytail_badge, "Ponytail Mode Badge"),
        "caveman_badge" => (&mut ui.show_caveman_badge, "Caveman Mode Badge"),
        "streaming_badge" => (&mut ui.show_streaming_badge, "Streaming Mode Badge"),
        "status_model" => (&mut ui.show_status_model, "Provider & Model Name"),
        "status_effort" => (&mut ui.show_status_effort, "Effort / Reasoning Level"),
        "status_path" => (&mut ui.show_status_path, "Workspace Directory Path"),
        "status_git" => (&mut ui.show_status_git, "Git Branch Badge"),
        "status_badges" => (&mut ui.show_status_badges, "MCP / Swarm / Tasks Badges"),
        "interrupt_hint" => (&mut ui.show_interrupt_hint, "Timer & Interrupt Hint"),
        "nerd_font_pua" => (&mut ui.nerd_font_pua, "Force Nerd Font PUA Glyphs"),
        "turn_summary" => (&mut ui.show_turn_summary, "Turn Summary Footer"),
        "turn_tokens" => (&mut ui.show_turn_tokens, "Turn Total Tokens"),
        "turn_duration" => (&mut ui.show_turn_duration, "Turn Total Time"),
        "turn_tools" => (&mut ui.show_turn_tools, "Turn Tool Calls Count"),
        "turn_cost" => (&mut ui.show_turn_cost, "Turn Cost ($ USD)"),
        "turn_model" => (&mut ui.show_turn_model, "Turn Model Name"),
        "turn_kv_cache" => (&mut ui.show_turn_kv_cache, "Turn KV Cache %"),
        "doctor_inline_card" => (
            &mut ui.show_doctor_inline_card,
            "Inline Doctor Timeline Card",
        ),
        "doctor_inline_findings" => (
            &mut ui.show_doctor_inline_findings,
            "Inline Doctor Top Findings",
        ),
        "doctor_sparkline" => (&mut ui.show_doctor_sparkline, "Doctor Trend Sparkline"),
        "doctor_subscores" => (&mut ui.show_doctor_subscores, "Doctor Dimension Scores"),
        "doctor_detail_drawer" => (&mut ui.show_doctor_detail_drawer, "Doctor Detail Drawer"),
        "doctor_animate_reveal" => (&mut ui.doctor_animate_reveal, "Doctor Score Reveal Anim"),
        _ => return None,
    };
    *field.0 = !*field.0;
    Some((field.1, *field.0))
}

pub static TODO_STYLE_OPTIONS: &[TodoStyleOption] = &[
    TodoStyleOption {
        id: "tree",
        name: "Tree (Oh My Pi)",
        description: "Branch connectors with status icons (Default)",
        preview: &[
            "TODO",
            "└── Plan · 1/3",
            "    ├── ✓ T1: Scaffolding and project structure setup",
            "    ├── > T2: Form validation logic and interactive UI",
            "    └── ○ T3: End-to-end verification and documentation",
        ],
    },
    TodoStyleOption {
        id: "card",
        name: "Card Container",
        description: "Rounded boxed card container with milestone badge",
        preview: &[
            "╭── ◆ TODO · 1/3 Tasks Completed ───────────────── [Phase 142] ──╮",
            "│ └── Tasks                                                      │",
            "│     ├── ✓ T1: Scaffolding and project structure setup          │",
            "│     ├── > T2: Form validation logic and interactive UI         │",
            "│     └── ○ T3: End-to-end verification and documentation        │",
            "╰────────────────────────────────────────────────────────────────╯",
        ],
    },
    TodoStyleOption {
        id: "rail",
        name: "Rail Accent",
        description: "Left accent rail bar with clean compact task list",
        preview: &[
            "▎ ◆ TODO · 1/3 Completed · [Phase 142]",
            "▎   ✓ T1: Scaffolding and project structure setup",
            "▎   > T2: Form validation logic and interactive UI",
            "▎   ○ T3: End-to-end verification and documentation",
        ],
    },
    TodoStyleOption {
        id: "minimal",
        name: "Minimalist Rule",
        description: "Minimalist rule header with indented step list",
        preview: &[
            "◆ TODO · 1/3 Completed ───────────────────────────── [Phase 142]",
            "   ✓ T1: Scaffolding and project structure setup",
            "   > T2: Form validation logic and interactive UI",
            "   ○ T3: End-to-end verification and documentation",
        ],
    },
    TodoStyleOption {
        id: "checklist",
        name: "Markdown Checklist",
        description: "Developer-native [x] / [>] / [ ] checkbox list",
        preview: &[
            "◆ CHECKLIST · 1/3 Done · [Phase 142]",
            "  [x] T1: Scaffolding and project structure setup",
            "  [>] T2: Form validation logic and interactive UI",
            "  [ ] T3: End-to-end verification and documentation",
        ],
    },
    TodoStyleOption {
        id: "pipeline",
        name: "Stepper Pipeline",
        description: "Connected ●── / ◈── / ○── stage nodes with vertical rail",
        preview: &[
            "◈ PIPELINE · Step 1/3 · Phase 142",
            "  ●── T1: Scaffolding and project structure setup",
            "  ◈── T2: Form validation logic and interactive UI",
            "  ○── T3: End-to-end verification and documentation",
        ],
    },
    TodoStyleOption {
        id: "nerdfont",
        name: "Nerd Font Codicons",
        description: "Auto-detecting Nerd Font task icons on left accent rail (zero-box fallback)",
        preview: &[],
    },
    TodoStyleOption {
        id: "kaomoji",
        name: "Kaomoji Expressive",
        description: "Playful kaomoji task faces (•‿•) done, (ง°_°)ง active, (・_・) pending",
        preview: &[],
    },
    TodoStyleOption {
        id: "emoji",
        name: "Emoji Expressive",
        description: "Full-color status emojis (📋 TODO, ✅ done, 🚀 active, ⏳ pending)",
        preview: &[],
    },
    TodoStyleOption {
        id: "ascii",
        name: "ASCII Classic",
        description: "Pure 7-bit ASCII boxed todo frame (+-- TODO --+ / [x] / [>] / [ ])",
        preview: &[],
    },
    TodoStyleOption {
        id: "posh",
        name: "Oh My Posh Capsule",
        description: "Rounded Oh My Posh header pill (✦ TODO) with accent left rail",
        preview: &[],
    },
];

pub static SWARM_STYLE_OPTIONS: &[SwarmStyleOption] = &[
    SwarmStyleOption {
        id: "stylish",
        name: "Minimal + Stylish (Neo-Nordic)",
        description: "Thin borders, stylish accent badges, micro-meters (Default)",
        preview: &[
            "┌── ◆ SWARM FLIGHT DECK ───────── swarm_finance ── [01:24] ──┐",
            "│ ❯ t1_calc    [RUNNING] ━╾────── 65%  turn 3  14.2k tokens │",
            "│ ❯ t2_form    [RUNNING] ━╾──── 50%    turn 2  11.8k tokens │",
            "├── ◈ MESSAGE BUS ──────────────────────────────── 3 msgs ─┤",
            "│ 20:38:49 t2 ──▸ t1 [QUERY]    \"What return types?\"       │",
            "│ 20:39:04 t1 ──▸ t2 [CONTRACT] \"ROISummary, Dataclass\"     │",
            "└─ [Tab] Switch   [Space] Logs   [k] Kill   [q] Close ──────┘",
        ],
    },
    SwarmStyleOption {
        id: "gitgraph",
        name: "Minimal + GitGraph Pipeline",
        description: "Topological branch DAG nodes with inline comms",
        preview: &[
            "● [HEAD: main] Swarm Orchestrator (Wave 1: Active)",
            "├─┬─● [t1_calc] ◆ Running (42s) · patch_file(\"calc.py\")",
            "│ │ │  └──◈ [query_interface] t2 ──▸ t1: \"Return types?\"",
            "│ │ │  └──◈ [publish_contract] t1 ──▸ t2: \"ROISummary\"",
            "│ └─● [t2_form] ◆ Running (38s) · exec_cmd(\"pytest\")",
            "├───● [auto-merge] Wave 1 Synchronization Barrier",
            "└───○ [t3_tests] ◷ Pending (Wave 2) · QA Integration",
        ],
    },
    SwarmStyleOption {
        id: "modern",
        name: "Clean Modernist (Floating Cards)",
        description: "Rounded boxed cards with pill badges and status dots",
        preview: &[
            "╭─ [Worker 1] t1_calc ────────╮ ╭─ [Worker 2] t2_form ────────╮",
            "│ ◆ RUNNING  Turn 3/5         │ │ ◆ RUNNING  Turn 2/5         │",
            "│ patch_file(calculator.py)   │ │ exec_cmd(pytest formatter)   │",
            "│ [████████████░░░░] 65%      │ │ [██████████░░░░░░] 50%       │",
            "╰─────────────────────────────╯ ╰──────────────────────────────╯",
        ],
    },
    SwarmStyleOption {
        id: "minimal",
        name: "Ultra-Minimalist (Whitespace Tree)",
        description: "Zero-border clean whitespace with muted guide lines",
        preview: &[
            "WAVE 1  PARALLEL CONCURRENCY (2 WORKERS)",
            "│",
            "├─ ◆ t1_calculator_core  (Financial Calculator)",
            "│    tool › patch_file(\"calculator.py\")",
            "├─ ◆ t2_formatter_core   (Financial Formatter)",
            "│    tool › exec_cmd(\"pytest formatter.py\")",
            "└─ ○ t3_tests (QA) — waiting on Wave 1",
        ],
    },
    SwarmStyleOption {
        id: "cockpit",
        name: "High-Density Cockpit (3-Column Split)",
        description: "3-column flight deck: Workers, Message Bus, Live Logs",
        preview: &[
            "┌── SWARM COCKPIT ────────────────────────────── 2 Workers Active ┐",
            "│ ▸ [t1] Calc Engine  │ 20:38:49 t2 ──? t1 │ 12 | @dataclass     │",
            "│   Tool: patch_file  │ \"Need schema\"      │ 13 | class Amort:   │",
            "│   Dur: 42s · 14.2k  │ 20:39:04 t1 ──! t2 │ 14 |   principal    │",
            "│ ▸ [t2] Formatter    │ \"ROISummary\"       │ [test] passed       │",
            "└─────────────────────┴────────────────────┴─────────────────────┘",
        ],
    },
    SwarmStyleOption {
        id: "nerdfont",
        name: "Nerd Font Flight Deck (Auto Zero-Box)",
        description:
            "Rounded flight deck with Nerd Font Codicons for bots, CPU & bus (zero-box fallback)",
        preview: &[],
    },
    SwarmStyleOption {
        id: "kaomoji",
        name: "Kaomoji Squad Deck ((◉_◉) / (ง°_°)ง)",
        description: "Expressive kaomoji worker states, moods & playful message bus",
        preview: &[],
    },
    SwarmStyleOption {
        id: "emoji",
        name: "Emoji Mission Control (🤖 / 🚀 / 💬)",
        description: "Full-color emojis across worker fleet, live logs & inter-worker bus",
        preview: &[],
    },
    SwarmStyleOption {
        id: "ascii",
        name: "ASCII Classic Telemetry (+--+ / [RUN])",
        description:
            "Strict 7-bit ASCII borders, status tags & progress meters for max portability",
        preview: &[],
    },
    SwarmStyleOption {
        id: "posh",
        name: "Oh My Posh Capsule Deck (❖ SWARM)",
        description: "Rounded Oh My Posh header & status pills with sleek left accent gutter",
        preview: &[],
    },
];

pub const TOAST_STYLE_OPTIONS: &[ToastStyleOption] = &[
    ToastStyleOption {
        id: "opencode",
        name: "OpenCode Split-Bar",
        description: "Thick left & right vertical accent bars (┃…┃) with breathing room and zero horizontal borders",
        preview: &[
            "┃                                          ┃",
            "┃  ✓ Subagent Completed                27s ┃",
            "┃    \"Security Auditor\" finished           ┃",
            "┃                                          ┃",
        ],
    },
    ToastStyleOption {
        id: "rounded",
        name: "Clean Rounded Card",
        description: "Minimalist rounded border (╭─╮…╰─╯) with crisp typography and zero progress bar clutter",
        preview: &[
            "╭──────────────────────────────────────────╮",
            "│  ✓ Subagent Completed                27s │",
            "│    \"Security Auditor\" finished           │",
            "╰──────────────────────────────────────────╯",
        ],
    },
    ToastStyleOption {
        id: "rounded_padded",
        name: "Spacious Rounded Card",
        description: "Rounded card (╭─╮…╰─╯) with top and bottom breathing rows matching OpenCode's vertical rhythm",
        preview: &[
            "╭──────────────────────────────────────────╮",
            "│                                          │",
            "│  ✓ Subagent Completed                27s │",
            "│    \"Security Auditor\" finished           │",
            "│                                          │",
            "╰──────────────────────────────────────────╯",
        ],
    },
    ToastStyleOption {
        id: "bracket",
        name: "Square Corner-Bracket Frame",
        description: "Architectural corner brackets (┌─ … ─┐ / └─ … ─┘) with vertical side rails",
        preview: &[
            "┌─                                        ─┐",
            "│  ✓ Subagent Completed                27s │",
            "│    \"Security Auditor\" finished           │",
            "└─                                        ─┘",
        ],
    },
    ToastStyleOption {
        id: "left_bar",
        name: "Minimal Left Accent Bar (Default)",
        description: "Ultra-clean single left spine (┃) on an elevated card with open top, right, and bottom",
        preview: &[
            "┃                                           ",
            "┃  ✓ Subagent Completed                27s  ",
            "┃    \"Security Auditor\" finished            ",
            "┃                                           ",
        ],
    },
    ToastStyleOption {
        id: "cradle_round",
        name: "Asymmetric Half-Top Cradle (Rounded)",
        description: "Partial top overhang (╭────), full left spine (│), and full bottom baseline (╰────────)",
        preview: &[
            "╭──────────────────                         ",
            "│  ✓ Subagent Completed                27s  ",
            "│    \"Security Auditor\" finished            ",
            "╰───────────────────────────────────────────",
        ],
    },
    ToastStyleOption {
        id: "cradle_square",
        name: "Asymmetric Half-Top Cradle (Square)",
        description: "Sharp square partial top overhang (┌────), left spine (│), and full bottom baseline (└────────)",
        preview: &[
            "┌──────────────────                         ",
            "│  ✓ Subagent Completed                27s  ",
            "│    \"Security Auditor\" finished            ",
            "└───────────────────────────────────────────",
        ],
    },
    ToastStyleOption {
        id: "l_round",
        name: "Asymmetric L-Frame (Rounded)",
        description: "Open top and right — vertical left spine meeting a full bottom baseline at a rounded corner (╰────)",
        preview: &[
            "│  ✓ Subagent Completed                27s  ",
            "│    \"Security Auditor\" finished            ",
            "╰───────────────────────────────────────────",
        ],
    },
    ToastStyleOption {
        id: "l_square",
        name: "Asymmetric L-Frame (Square)",
        description: "Open top and right — vertical left spine meeting a full bottom baseline at a sharp corner (└────)",
        preview: &[
            "│  ✓ Subagent Completed                27s  ",
            "│    \"Security Auditor\" finished            ",
            "└───────────────────────────────────────────",
        ],
    },
    ToastStyleOption {
        id: "nerdfont",
        name: "Nerd Font Capsule Card (Auto Zero-Box)",
        description: "Rounded card with auto-detecting Nerd Font Codicon status & clock icons",
        preview: &[],
    },
    ToastStyleOption {
        id: "kaomoji",
        name: "Kaomoji Open Bracket (╭─ (•‿•) ─╮)",
        description: "Open-sided rounded bracket toast with expressive kaomoji embedded in the top rule",
        preview: &[],
    },
    ToastStyleOption {
        id: "emoji",
        name: "Emoji Rounded Banner (✅ / 🤖 / 📋)",
        description: "Rounded toast card with full-color category emojis on elevated surface",
        preview: &[],
    },
    ToastStyleOption {
        id: "ascii",
        name: "ASCII Classic Box (+--+ / | [OK] |)",
        description: "Pure 7-bit ASCII toast frame with bracketed [OK]/[ERR] tags for raw terminals",
        preview: &[],
    },
    ToastStyleOption {
        id: "posh_pill",
        name: "Oh My Posh Pill Rail (┃ … 27s)",
        description: "Thick semantic left spine with rounded Oh My Posh timing/status capsule pill",
        preview: &[],
    },
];

pub static ACTIVITY_STYLE_OPTIONS: &[ActivityStyleOption] = &[
    ActivityStyleOption {
        id: "action_detail",
        name: "Style 1: Action | Tool · Target",
        description: "Clean Thinking..., then Action... | tool_name · target during work",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Writing... | write_file · src/components/Hero.tsx (18.4s · esc to cancel)",
            "▰▱ Editing... | patch_file · src/ui/view.rs (9.2s · esc to cancel)",
            "▰▱ Running... | exec_cmd · cargo check -j 1 (24.0s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "action_tool",
        name: "Style 2: Action | Tool Name (Minimal)",
        description: "Ultra-minimal: Action... | tool_name without file or command paths",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Writing... | write_file (18.4s · esc to cancel)",
            "▰▱ Editing... | patch_file (9.2s · esc to cancel)",
            "▰▱ Running... | exec_cmd (24.0s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "hermes_trail",
        name: "Style 3: Hermes State + Action Trail",
        description: "Working... | <action target> + Thinking... | after <tool> · step N",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Working... | writing src/components/Hero.tsx (18.4s · esc to cancel)",
            "▰▱ Working... | running cargo check -j 1 (24.0s · esc to cancel)",
            "▰▱ Thinking... | after write_file · step 2 (26.1s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "classic",
        name: "Classic (Original UI · Default)",
        description: "Single shimmering phase label without tool pipe (Generating...)",
        preview: &[
            "▰▱ Thinking... (4.2s • esc to interrupt)",
            "▰▱ Editing files... (18.4s • esc to interrupt)",
            "▰▱ Running command... (24.0s • esc to interrupt)",
        ],
    },
    ActivityStyleOption {
        id: "emoji_detail",
        name: "Emoji + Style 1 (Action | Emoji Tool · Target)",
        description: "Clean Thinking..., then Action... | <emoji> tool_name · target after pipe",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Writing... | 📝  write_file · src/components/Hero.tsx (18.4s · esc to cancel)",
            "▰▱ Editing... | 🔧  patch_file · src/ui/view.rs (9.2s · esc to cancel)",
            "▰▱ Running... | 🚀  exec_cmd · cargo check -j 1 (24.0s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "emoji_tool",
        name: "Emoji + Style 2 (Action | Emoji Tool Name)",
        description: "Clean Thinking..., then Action... | <emoji> tool_name after pipe",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Writing... | 📝  write_file (18.4s · esc to cancel)",
            "▰▱ Editing... | 🔧  patch_file (9.2s · esc to cancel)",
            "▰▱ Running... | 🚀  exec_cmd (24.0s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "emoji_trail",
        name: "Emoji + Style 3 (Hermes Trail after |)",
        description: "Clean Thinking..., then Working... | <emoji> <action target> after pipe",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Working... | 📝  writing src/components/Hero.tsx (18.4s · esc to cancel)",
            "▰▱ Working... | 🚀  running cargo check -j 1 (24.0s · esc to cancel)",
            "▰▱ Thinking... | 💭  after write_file · step 2 (26.1s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "kaomoji_detail",
        name: "Kaomoji + Style 1 (Action | Kaomoji Tool · Target)",
        description: "Clean Thinking..., then Action... | <kaomoji> tool_name · target after pipe",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Writing... | ( ▸_▸)◈  write_file · src/components/Hero.tsx (18.4s · esc to cancel)",
            "▰▱ Editing... | (⌐▪_▪)  patch_file · src/ui/view.rs (9.2s · esc to cancel)",
            "▰▱ Running... | (ง°_°)ง  exec_cmd · cargo check -j 1 (24.0s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "kaomoji_tool",
        name: "Kaomoji + Style 2 (Action | Kaomoji Tool Name)",
        description: "Clean Thinking..., then Action... | <kaomoji> tool_name after pipe",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Writing... | ( ▸_▸)◈  write_file (18.4s · esc to cancel)",
            "▰▱ Editing... | (⌐▪_▪)  patch_file (9.2s · esc to cancel)",
            "▰▱ Running... | (ง°_°)ง  exec_cmd (24.0s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "kaomoji_trail",
        name: "Kaomoji + Style 3 (Hermes Trail after |)",
        description: "Clean Thinking..., then Working... | <kaomoji> <action target> after pipe",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Working... | ( ▸_▸)◈  writing src/components/Hero.tsx (18.4s · esc to cancel)",
            "▰▱ Working... | (ง°_°)ง  running cargo check -j 1 (24.0s · esc to cancel)",
            "▰▱ Thinking... | ( ._.)  after write_file · step 2 (26.1s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "compact_badge",
        name: "Style 4: Compact Pill Badge ([tool] target)",
        description: "Bracketed tool pill badge after pipe: Action... | [tool_name] target",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Writing... | [write_file] src/components/Hero.tsx (18.4s · esc to cancel)",
            "▰▱ Editing... | [patch_file] src/ui/view.rs (9.2s · esc to cancel)",
            "▰▱ Running... | [exec_cmd] cargo check -j 1 (24.0s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "cyber_arrow",
        name: "Style 5: Cyber Telemetry Arrow (▸ tool ──▸ target)",
        description:
            "Directional pipeline telemetry after pipe: Action... | ▸ tool_name ──▸ target",
        preview: &[
            "▰▱ Thinking... (4.2s · esc to cancel)",
            "▰▱ Writing... | ▸ write_file ──▸ src/components/Hero.tsx (18.4s · esc to cancel)",
            "▰▱ Editing... | ▸ patch_file ──▸ src/ui/view.rs (9.2s · esc to cancel)",
            "▰▱ Running... | ▸ exec_cmd ──▸ cargo check -j 1 (24.0s · esc to cancel)",
        ],
    },
    ActivityStyleOption {
        id: "sym_detail",
        name: "Unicode Symbols + Style 1 (Action | ✎ Tool · Target)",
        description: "Universal 1-cell Unicode icons (✦ ✎ ⚙ ⌖ ◎ ❯ ⎇) after pipe — zero boxes in any font",
        preview: &[],
    },
    ActivityStyleOption {
        id: "sym_tool",
        name: "Unicode Symbols + Style 2 (Action | ✎ Tool Name)",
        description: "Minimal universal 1-cell Unicode symbol + tool name after pipe — zero boxes",
        preview: &[],
    },
    ActivityStyleOption {
        id: "sym_trail",
        name: "Unicode Symbols + Style 3 (Hermes Trail + ✎)",
        description: "Hermes trail with universal 1-cell Unicode action symbol after pipe",
        preview: &[],
    },
    ActivityStyleOption {
        id: "ascii_detail",
        name: "Pure ASCII + Style 1 (Action | [+] Tool · Target)",
        description: "Strict 7-bit ASCII action tags ([$], [+], [~], [?], [@]) after pipe",
        preview: &[],
    },
    ActivityStyleOption {
        id: "ascii_tool",
        name: "Pure ASCII + Style 2 (Action | [+] Tool Name)",
        description: "Minimal 7-bit ASCII action tag + tool name without paths",
        preview: &[],
    },
    ActivityStyleOption {
        id: "nf_detail",
        name: "Nerd Font + Style 1 (Codicon Tool · Target)",
        description: "Collision-free Nerd Font Codicon icon after pipe: Action... | icon tool · target (Nerd Font)",
        preview: &[],
    },
    ActivityStyleOption {
        id: "nf_tool",
        name: "Nerd Font + Style 2 (Codicon Tool Name)",
        description: "Minimal collision-free Nerd Font Codicon + tool name after pipe (Nerd Font)",
        preview: &[],
    },
    ActivityStyleOption {
        id: "nf_trail",
        name: "Nerd Font + Style 3 (Hermes Trail + Codicon)",
        description: "Hermes trail with collision-free Nerd Font Codicon after pipe (Nerd Font)",
        preview: &[],
    },
];

pub static TOAST_SYMBOL_OPTIONS: &[ToastSymbolOption] = &[
    ToastSymbolOption {
        id: "ascii",
        name: "1. Clean ASCII (`@` `#` `*` `✓`)",
        description: "Strict 1-cell ASCII / minimal operator glyphs for zero cell-width drift",
        preview: &[
            "* Skill Loaded       · `frontend-design`                  Loaded",
            "@ MiniPub Spawned    · worker_1: Audit auth flow          Branch",
            "# Plan Step Complete · Next: \"HeroSection.tsx\"            2/8 · 25%",
            "✓ Turn Completed     · Finished in 4.2s (3 tools)         4.2s",
        ],
    },
    ToastSymbolOption {
        id: "geometric",
        name: "2. Geometric Unicode (`◉` `◆` `✦` `◈`)",
        description: "Crisp geometric Unicode indicators for modern nerd/monospace fonts",
        preview: &[
            "✦ Skill Loaded       · `frontend-design`                  Loaded",
            "◉ MiniPub Spawned    · worker_1: Audit auth flow          Branch",
            "◆ Plan Step Complete · Next: \"HeroSection.tsx\"            2/8 · 25%",
            "✓ Turn Completed     · Finished in 4.2s (3 tools)         4.2s",
        ],
    },
    ToastSymbolOption {
        id: "emoji",
        name: "3. Expressive Emoji (`🧠` `🤖` `📋` `✅`)",
        description: "Full-color status emojis for skills, subagents, tasks, and alerts",
        preview: &[
            "🧠 Skill Loaded       · `frontend-design`                  Loaded",
            "🤖 MiniPub Spawned    · worker_1: Audit auth flow          Branch",
            "📋 Plan Step Complete · Next: \"HeroSection.tsx\"            2/8 · 25%",
            "✅ Turn Completed     · Finished in 4.2s (3 tools)         4.2s",
        ],
    },
    ToastSymbolOption {
        id: "kaomoji",
        name: "4. Kaomoji Badges (`(✧_✧)` `(◉_◉)` `(ง•_•)ง`)",
        description: "Expressive mini Japanese kaomoji faces for each toast category",
        preview: &[
            "(✧_✧) Skill Loaded       · `frontend-design`              Loaded",
            "(◉_◉) MiniPub Spawned    · worker_1: Audit auth flow      Branch",
            "(ง•_•)ง Plan Step Complete · Next: \"HeroSection.tsx\"      2/8 · 25%",
            "(•‿•) Turn Completed     · Finished in 4.2s (3 tools)     4.2s",
        ],
    },
    ToastSymbolOption {
        id: "cyber",
        name: "5. Cyber / Nerd (`✧` `❖` `⚙` `⚡` · Default)",
        description: "High-contrast technical & directional operator symbols (Default)",
        preview: &[
            "✧ Skill Loaded       · `frontend-design`                  Loaded",
            "❖ MiniPub Spawned    · worker_1: Audit auth flow          Branch",
            "⚙ Plan Step Complete · Next: \"HeroSection.tsx\"            2/8 · 25%",
            "✔ Turn Completed     · Finished in 4.2s (3 tools)         4.2s",
        ],
    },
    ToastSymbolOption {
        id: "bracket",
        name: "6. Bracketed Tags (`[SKL]` `[BOT]` `[TSK]` `[OK]`)",
        description: "Structured CLI badge tags for ultra-clear semantic categorization",
        preview: &[
            "[SKL] Skill Loaded       · `frontend-design`              Loaded",
            "[BOT] MiniPub Spawned    · worker_1: Audit auth flow      Branch",
            "[TSK] Plan Step Complete · Next: \"HeroSection.tsx\"        2/8 · 25%",
            "[OK]  Turn Completed     · Finished in 4.2s (3 tools)     4.2s",
        ],
    },
    ToastSymbolOption {
        id: "technical",
        name: "7. Unicode Technical Symbols (`⎇` `◈` `❖` `⚡`)",
        description:
            "Universal 1-cell technical symbols (⎇ task, ❖ subagent, ⚡ skill, ◈ info) — zero boxes",
        preview: &[],
    },
    ToastSymbolOption {
        id: "nerdfont",
        name: "8. Nerd Font Codicons (Nerd Font)",
        description: "Collision-free Nerd Font Codicons vector icons (requires Nerd Font)",
        preview: &[],
    },
];

pub static MENU_STYLE_OPTIONS: &[MenuStyleOption] = &[
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[0].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[0].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[0].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[0].preview,
    },
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[1].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[1].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[1].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[1].preview,
    },
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[2].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[2].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[2].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[2].preview,
    },
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[3].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[3].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[3].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[3].preview,
    },
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[4].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[4].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[4].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[4].preview,
    },
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[5].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[5].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[5].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[5].preview,
    },
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[6].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[6].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[6].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[6].preview,
    },
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[7].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[7].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[7].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[7].preview,
    },
    MenuStyleOption {
        id: crate::ui::intellisense::MENU_STYLE_SPECS[8].id,
        name: crate::ui::intellisense::MENU_STYLE_SPECS[8].name,
        description: crate::ui::intellisense::MENU_STYLE_SPECS[8].description,
        preview: crate::ui::intellisense::MENU_STYLE_SPECS[8].preview,
    },
];

pub struct ThemeSelectContext<'a> {
    pub themes: &'a [ThemeInfo],
    pub animations: &'a [crate::ui::animation::AnimationOption],
    pub todo_styles: &'a [TodoStyleOption],
    pub swarm_styles: &'a [SwarmStyleOption],
    pub toast_styles: &'a [ToastStyleOption],
    pub toast_symbols: &'a [ToastSymbolOption],
    pub activity_styles: &'a [ActivityStyleOption],
    pub menu_styles: &'a [MenuStyleOption],
    pub input_box_styles: &'a [InputBoxStyleOption],
    pub status_bar_styles: &'a [StatusBarStyleOption],
    pub context_meter_styles: &'a [ContextMeterStyleOption],
    pub mode_bar_styles: &'a [ModeBarStyleOption],
    pub activity_hint_styles: &'a [ActivityHintStyleOption],
    pub tool_card_styles: &'a [ToolCardStyleOption],
    pub tool_icon_styles: &'a [ToolIconStyleOption],
    pub output_frame_styles: &'a [OutputFrameStyleOption],
    pub output_styles: &'a [OutputStyleOption],
    pub output_badge_styles: &'a [OutputBadgeStyleOption],
    pub turn_summary_styles: &'a [TurnSummaryStyleOption],
    pub doctor_styles: &'a [DoctorStyleOption],
    pub sticky_prompt_styles: &'a [StickyPromptStyleOption],
    pub active_tab: crate::ui::modals::ThemeModalTab,
    pub theme_selected_index: usize,
    pub animation_selected_index: usize,
    pub todo_style_selected_index: usize,
    pub swarm_style_selected_index: usize,
    pub toast_style_selected_index: usize,
    pub toast_symbol_selected_index: usize,
    pub activity_style_selected_index: usize,
    pub menu_style_selected_index: usize,
    pub input_box_style_selected_index: usize,
    pub status_bar_style_selected_index: usize,
    pub status_bar_target: crate::ui::modals::StatusBarTarget,
    pub context_meter_style_selected_index: usize,
    pub mode_bar_style_selected_index: usize,
    pub activity_hint_style_selected_index: usize,
    pub tool_card_style_selected_index: usize,
    pub tool_icon_style_selected_index: usize,
    pub output_frame_style_selected_index: usize,
    pub output_style_selected_index: usize,
    pub output_badge_style_selected_index: usize,
    pub turn_summary_style_selected_index: usize,
    pub doctor_style_selected_index: usize,
    pub sticky_prompt_style_selected_index: usize,
    pub visibility_selected_index: usize,
    pub active_theme_id: &'a str,
    pub active_animation_id: &'a str,
    pub active_todo_style: &'a str,
    pub active_swarm_style: &'a str,
    pub active_toast_style: &'a str,
    pub active_toast_symbols: &'a str,
    pub active_activity_style: &'a str,
    pub active_menu_style: &'a str,
    pub ui_prefs: &'a crate::config::UiConfig,
    pub parent_label: Option<&'a str>,
}

/// Renders the `/theme` customization workbench using the same Left Sidebar + Right Main Panel
/// architecture as `/settings` (`render_settings`), with a compact scrollable options table
/// and a dedicated bottom Live Preview panel so options are never clipped horizontally or vertically.
pub fn render_theme_select(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    ctx: &ThemeSelectContext<'_>,
) {
    let ThemeSelectContext {
        themes,
        animations,
        todo_styles,
        swarm_styles,
        toast_styles,
        toast_symbols,
        activity_styles,
        menu_styles,
        input_box_styles,
        status_bar_styles,
        context_meter_styles,
        mode_bar_styles,
        activity_hint_styles,
        tool_card_styles,
        tool_icon_styles,
        output_frame_styles,
        output_styles,
        output_badge_styles,
        turn_summary_styles,
        doctor_styles,
        sticky_prompt_styles,
        active_tab,
        theme_selected_index,
        animation_selected_index,
        todo_style_selected_index,
        swarm_style_selected_index,
        toast_style_selected_index,
        toast_symbol_selected_index,
        activity_style_selected_index,
        menu_style_selected_index,
        input_box_style_selected_index,
        status_bar_style_selected_index,
        status_bar_target,
        context_meter_style_selected_index,
        mode_bar_style_selected_index,
        activity_hint_style_selected_index,
        tool_card_style_selected_index,
        tool_icon_style_selected_index,
        output_frame_style_selected_index,
        output_style_selected_index,
        output_badge_style_selected_index,
        turn_summary_style_selected_index,
        doctor_style_selected_index,
        sticky_prompt_style_selected_index,
        visibility_selected_index,
        active_theme_id,
        active_animation_id,
        active_todo_style,
        active_swarm_style,
        active_toast_style,
        active_toast_symbols,
        active_activity_style,
        active_menu_style,
        ui_prefs,
        parent_label,
    } = *ctx;

    let popup_area = area;
    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .title(Line::from(vec![
            Span::styled(
                " MiniCode Appearance & Themes ",
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "── {} / {} ── [menu: {}] ",
                    active_theme_id, active_animation_id, active_menu_style
                ),
                Style::default().fg(theme.muted),
            ),
        ]))
        .title_alignment(Alignment::Left)
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme.border).bg(theme.bg_elevated))
        .style(Style::default().bg(theme.bg_elevated));

    let inner_area = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let outer_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(8), // 0: Main Split Body (Left Menu Bar | Right Customization Pane)
            Constraint::Length(1), // 1: Bottom Divider
            Constraint::Length(1), // 2: Footer Key Hints
        ])
        .split(inner_area);

    let body_area = outer_chunks[0];
    let sidebar_w = if body_area.width >= 90 {
        24
    } else if body_area.width >= 68 {
        20
    } else {
        16.min(body_area.width / 3)
    };

    let main_split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(sidebar_w), // 0: Left Menu Bar (Minimal Go-style Navigation)
            Constraint::Length(1),         // 1: Vertical Separator │
            Constraint::Min(20),           // 2: Right Main Panel
        ])
        .split(body_area);

    let sidebar_area = main_split[0];
    let sep_area = main_split[1];
    let right_area = main_split[2];

    // 1. Render Left Menu Bar (Minimal Go/Huh style: › active item, clean ACTIVE PROFILE summary below)
    let mut sidebar_lines: Vec<Line> = Vec::new();
    sidebar_lines.push(Line::from(""));
    sidebar_lines.push(Line::from(vec![Span::styled(
        "  APPEARANCE",
        Style::default()
            .fg(theme.muted)
            .add_modifier(Modifier::BOLD),
    )]));
    sidebar_lines.push(Line::from(""));

    let sb_inner_w = (sidebar_area.width as usize).saturating_sub(2).max(8);
    let all_tabs = crate::ui::modals::ThemeModalTab::all();
    let active_tab_idx = all_tabs.iter().position(|t| *t == active_tab).unwrap_or(0);
    let tab_avail = (body_area.height as usize).saturating_sub(3).max(1);
    let tab_visible_count = all_tabs.len().min(tab_avail);
    let tab_scroll = compute_scroll_offset(active_tab_idx, tab_visible_count);

    for tab in all_tabs.iter().skip(tab_scroll).take(tab_visible_count) {
        let is_active = *tab == active_tab;
        let raw_label = tab.sidebar_label();
        let prefix = if is_active { "  › " } else { "    " };
        let style = if is_active {
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.muted)
        };
        sidebar_lines.push(Line::from(vec![
            Span::styled(prefix, style),
            Span::styled(truncate_str(raw_label, sb_inner_w.saturating_sub(2)), style),
        ]));
    }

    // Add minimal Active Profile summary card in Left Sidebar if vertical space remains below the tabs
    let rem_rows = tab_avail.saturating_sub(tab_visible_count);
    if rem_rows >= 6 && sidebar_area.width >= 18 {
        let val_max_w = (sidebar_area.width as usize).saturating_sub(10).max(6);
        let max_profile_rows = rem_rows.saturating_sub(3);
        sidebar_lines.push(Line::from(""));
        sidebar_lines.push(Line::from(vec![Span::styled(
            format!("  {}", "─".repeat(sb_inner_w.saturating_sub(2))),
            Style::default().fg(theme.border),
        )]));
        sidebar_lines.push(Line::from(vec![Span::styled(
            "  ACTIVE PROFILE",
            Style::default()
                .fg(theme.muted)
                .add_modifier(Modifier::BOLD),
        )]));
        for (lbl, val) in [
            ("  theme ", active_theme_id),
            ("  anim  ", active_animation_id),
            ("  input ", ui_prefs.input_box_style.as_str()),
            ("  ctx   ", ui_prefs.context_meter_style.as_str()),
            ("  stat  ", ui_prefs.status_bar_style.as_str()),
            ("  modes ", ui_prefs.mode_bar_style.as_str()),
            ("  tools ", ui_prefs.tool_card_style.as_str()),
            ("  icons ", ui_prefs.tool_icon_style.as_str()),
            ("  frame ", ui_prefs.output_frame_style.as_str()),
            ("  out   ", ui_prefs.output_style.as_str()),
            ("  badge ", ui_prefs.output_badge_style.as_str()),
            ("  turn  ", ui_prefs.turn_summary_style.as_str()),
            ("  doc   ", ui_prefs.doctor_style.as_str()),
            ("  stick ", ui_prefs.sticky_prompt_style.as_str()),
            ("  hint  ", ui_prefs.activity_hint_style.as_str()),
            ("  todo  ", active_todo_style),
            ("  toast ", active_toast_style),
            ("  menu  ", active_menu_style),
        ]
        .into_iter()
        .take(max_profile_rows)
        {
            sidebar_lines.push(Line::from(vec![
                Span::styled(lbl, Style::default().fg(theme.muted)),
                Span::styled(
                    truncate_str(val, val_max_w),
                    Style::default().fg(theme.text_primary),
                ),
            ]));
        }
    }

    frame.render_widget(Paragraph::new(sidebar_lines), sidebar_area);

    // 2. Render Vertical Separator │ between Left Menu Bar and Right Panel
    let sep_lines: Vec<Line> = (0..sep_area.height)
        .map(|_| Line::from(vec![Span::styled("│", Style::default().fg(theme.border))]))
        .collect();
    frame.render_widget(Paragraph::new(sep_lines), sep_area);

    // 3. Render Right Main Panel for the Active Tab
    let (total_items, selected_idx) = match active_tab {
        crate::ui::modals::ThemeModalTab::Themes => (themes.len(), theme_selected_index),
        crate::ui::modals::ThemeModalTab::Animations => {
            (animations.len(), animation_selected_index)
        }
        crate::ui::modals::ThemeModalTab::TodoStyles => {
            (todo_styles.len(), todo_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::SwarmStyles => {
            (swarm_styles.len(), swarm_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::ToastStyles => {
            (toast_styles.len(), toast_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::ToastSymbols => {
            (toast_symbols.len(), toast_symbol_selected_index)
        }
        crate::ui::modals::ThemeModalTab::ActivityStyles => {
            (activity_styles.len(), activity_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::MenuStyles => {
            (menu_styles.len(), menu_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::InputBoxStyles => {
            (input_box_styles.len(), input_box_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::StatusBarStyles => (
            if status_bar_target == crate::ui::modals::StatusBarTarget::All {
                status_bar_styles.len()
            } else {
                status_bar_styles.len() + 1
            },
            status_bar_style_selected_index,
        ),
        crate::ui::modals::ThemeModalTab::ContextMeterStyles => (
            context_meter_styles.len(),
            context_meter_style_selected_index,
        ),
        crate::ui::modals::ThemeModalTab::ModeBarStyles => {
            (mode_bar_styles.len(), mode_bar_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::ActivityHintStyles => (
            activity_hint_styles.len(),
            activity_hint_style_selected_index,
        ),
        crate::ui::modals::ThemeModalTab::ToolCardStyles => {
            (tool_card_styles.len(), tool_card_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::ToolIconStyles => {
            (tool_icon_styles.len(), tool_icon_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::OutputFrameStyles => {
            (output_frame_styles.len(), output_frame_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::OutputStyles => {
            (output_styles.len(), output_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::OutputBadgeStyles => {
            (output_badge_styles.len(), output_badge_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::TurnSummaryStyles => {
            (turn_summary_styles.len(), turn_summary_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::DoctorStyles => {
            (doctor_styles.len(), doctor_style_selected_index)
        }
        crate::ui::modals::ThemeModalTab::StickyPromptStyles => (
            sticky_prompt_styles.len(),
            sticky_prompt_style_selected_index,
        ),
        crate::ui::modals::ThemeModalTab::Visibility => {
            (VISIBILITY_TOGGLE_OPTIONS.len(), visibility_selected_index)
        }
    };

    let mut content_lines: Vec<Line<'static>> = Vec::new();
    let (sec_title, sec_subtitle) = active_tab.section_header();
    let right_w = right_area.width as usize;

    content_lines.push(Line::from(""));
    content_lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(
            sec_title.to_string(),
            Style::default()
                .fg(theme.text_primary)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(
                "  ({}/{})",
                if total_items == 0 {
                    0
                } else {
                    selected_idx.min(total_items - 1) + 1
                },
                total_items
            ),
            Style::default().fg(theme.brand_accent),
        ),
    ]));
    content_lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(
            truncate_str(sec_subtitle, right_w.saturating_sub(4).max(20)),
            Style::default().fg(theme.muted),
        ),
    ]));
    content_lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled(
            "─".repeat(right_w.saturating_sub(4).max(10)),
            Style::default().fg(theme.border),
        ),
    ]));

    // Reserve 9 lines at the bottom of the right pane for the dedicated Live Preview box,
    // and 5 lines at the top for the section header, giving a roomy scrollable options table in the middle.
    let list_max_visible = (right_area.height as usize).saturating_sub(14).clamp(5, 14);
    let mut preview_title = String::new();
    let mut preview_lines: Vec<Line<'static>> = Vec::new();

    match active_tab {
        crate::ui::modals::ThemeModalTab::Themes => {
            let scroll_offset = compute_scroll_offset(theme_selected_index, list_max_visible);
            let visible_themes = themes.iter().skip(scroll_offset).take(list_max_visible);
            let desc_max_w = right_w.saturating_sub(THEME_NAME_DISPLAY_COLS + 32).max(16);

            for (idx_rel, t) in visible_themes.enumerate() {
                let idx = scroll_offset + idx_rel;
                let is_selected = idx == theme_selected_index;
                let is_active = t.id == active_theme_id
                    || (t.id == "aura" && matches!(active_theme_id, "auto" | "default" | "dark"));

                let cursor = if is_selected { "  › " } else { "    " };
                let title_style = if is_selected {
                    Style::default()
                        .fg(theme.brand_accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.text_primary)
                };

                let mut row_spans = vec![
                    Span::styled(
                        cursor,
                        Style::default()
                            .fg(theme.brand_accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("[{:>2}] ", idx + 1),
                        Style::default().fg(theme.muted),
                    ),
                    Span::styled(
                        format!(
                            "{:<width$}",
                            truncate_str(&t.name, THEME_NAME_DISPLAY_COLS),
                            width = THEME_NAME_DISPLAY_COLS
                        ),
                        title_style,
                    ),
                ];

                for c in &t.swatches {
                    row_spans.push(Span::styled(" ■", Style::default().fg(*c)));
                }

                if is_active {
                    row_spans.push(Span::styled(
                        "  [active] ",
                        Style::default()
                            .fg(theme.success)
                            .add_modifier(Modifier::BOLD),
                    ));
                } else {
                    row_spans.push(Span::raw("           "));
                }

                row_spans.push(Span::styled(
                    truncate_str(&t.description, desc_max_w),
                    if is_selected {
                        Style::default().fg(theme.text_primary)
                    } else {
                        Style::default().fg(theme.muted)
                    },
                ));

                content_lines.push(Line::from(row_spans));
            }

            if let Some(sel_theme) = themes.get(theme_selected_index) {
                preview_title = format!("{} ({})", sel_theme.name, sel_theme.id);
                let mut swatch_spans = vec![Span::styled(
                    "    Palette Swatches : ",
                    Style::default().fg(theme.muted),
                )];
                for c in &sel_theme.swatches {
                    swatch_spans.push(Span::styled("■■■ ", Style::default().fg(*c)));
                }
                preview_lines.push(Line::from(swatch_spans));
                preview_lines.push(Line::from(vec![
                    Span::styled("    Description      : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        sel_theme.description.clone(),
                        Style::default().fg(theme.text_primary),
                    ),
                ]));
                preview_lines.push(Line::from(vec![
                    Span::styled("    Sample Prompt    : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        "› ",
                        Style::default()
                            .fg(theme.brand_accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("refactor ", Style::default().fg(theme.text_primary)),
                    Span::styled(
                        "@src/ui/view.rs ",
                        Style::default().fg(theme.info).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("✔ Ready", Style::default().fg(theme.success)),
                ]));
            }
        }
        crate::ui::modals::ThemeModalTab::Animations => {
            let scroll_offset = compute_scroll_offset(animation_selected_index, list_max_visible);
            let visible_anims = animations.iter().skip(scroll_offset).take(list_max_visible);

            let millis = preview_clock_millis();
            let name_col_w = 26usize;
            let spinner_col_w = 10usize;
            let desc_max_w = right_w.saturating_sub(59).max(16);

            for (idx_rel, anim) in visible_anims.enumerate() {
                let idx = scroll_offset + idx_rel;
                let is_selected = idx == animation_selected_index;
                let is_active = anim.id == active_animation_id;

                let cursor = if is_selected { "  › " } else { "    " };
                let title_style = if is_selected {
                    Style::default()
                        .fg(theme.brand_accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.text_primary)
                };

                let mut row_spans = vec![
                    Span::styled(
                        cursor,
                        Style::default()
                            .fg(theme.brand_accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("[{:>2}] ", idx + 1),
                        Style::default().fg(theme.muted),
                    ),
                    Span::styled(
                        format!(
                            "{:<width$}  ",
                            truncate_str(anim.name, name_col_w),
                            width = name_col_w
                        ),
                        title_style,
                    ),
                ];

                let preview_spans =
                    crate::ui::animation::render_preview_spinner(anim.style, millis, theme);
                let spinner_w: usize = preview_spans
                    .iter()
                    .map(|s| UnicodeWidthStr::width(s.content.as_ref()))
                    .sum();
                row_spans.extend(preview_spans);
                if spinner_w < spinner_col_w {
                    row_spans.push(Span::raw(" ".repeat(spinner_col_w - spinner_w)));
                }

                if is_active {
                    row_spans.push(Span::styled(
                        "[active]  ",
                        Style::default()
                            .fg(theme.success)
                            .add_modifier(Modifier::BOLD),
                    ));
                } else {
                    row_spans.push(Span::raw("          "));
                }

                row_spans.push(Span::styled(
                    truncate_str(anim.description, desc_max_w),
                    if is_selected {
                        Style::default().fg(theme.text_primary)
                    } else {
                        Style::default().fg(theme.muted)
                    },
                ));

                content_lines.push(Line::from(row_spans));
            }

            if let Some(sel_anim) = animations.get(animation_selected_index) {
                preview_title = format!("{} ({})", sel_anim.name, sel_anim.id);
                let act_style =
                    crate::config::ActivityBarStyle::from_str_loose(active_activity_style);
                for (act, elapsed) in [
                    (crate::ui::animation::AgentActivity::Thinking, 4.2),
                    (
                        crate::ui::animation::AgentActivity::WritingFile {
                            tool: "write_file".to_string(),
                            path: "src/ui/modals/theme_select.rs".to_string(),
                        },
                        12.8,
                    ),
                    (
                        crate::ui::animation::AgentActivity::Debugging {
                            step: "cargo test -j 1".to_string(),
                        },
                        19.5,
                    ),
                ] {
                    let line = crate::ui::animation::render_live_activity_line_full(
                        &act,
                        sel_anim.style,
                        act_style,
                        ui_prefs.activity_hint_style_enum(),
                        ui_prefs.show_interrupt_hint,
                        millis,
                        elapsed,
                        theme,
                    );
                    let mut spans = vec![Span::raw("    ")];
                    spans.extend(line.spans);
                    preview_lines.push(Line::from(spans));
                }
            }
        }
        crate::ui::modals::ThemeModalTab::TodoStyles => {
            let demo_plan = crate::ui::view::LivePlanBlock {
                title: "Phase 142".to_string(),
                total_tasks: 3,
                completed_tasks: 1,
                active_task: Some("T2: Form validation logic and interactive UI".to_string()),
                tasks: vec![
                    crate::ui::view::LivePlanTaskItem {
                        title: "T1: Scaffolding and project structure setup".to_string(),
                        status: crate::ui::view::LivePlanTaskStatus::Completed,
                        sub_tasks: Vec::new(),
                    },
                    crate::ui::view::LivePlanTaskItem {
                        title: "T2: Form validation logic and interactive UI".to_string(),
                        status: crate::ui::view::LivePlanTaskStatus::InProgress,
                        sub_tasks: Vec::new(),
                    },
                    crate::ui::view::LivePlanTaskItem {
                        title: "T3: End-to-end verification and documentation".to_string(),
                        status: crate::ui::view::LivePlanTaskStatus::Pending,
                        sub_tasks: Vec::new(),
                    },
                ],
            };
            let preview_width = right_area.width.saturating_sub(8).max(44);
            let live_todo_preview = |style_id: &str| -> Vec<Line<'static>> {
                let cfg = crate::config::UiConfig {
                    todo_style: style_id.to_string(),
                    ..Default::default()
                };
                let style_enum = cfg.todo_style_enum();
                crate::ui::todo_widget::render_todo_widget(
                    &demo_plan,
                    style_enum,
                    preview_width,
                    theme,
                )
                .into_iter()
                .skip(1)
                .map(|line| {
                    Line::from(
                        line.spans
                            .into_iter()
                            .map(|s| Span::styled(s.content.into_owned(), s.style))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect()
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                todo_styles,
                todo_style_selected_index,
                active_todo_style,
                24,
                list_max_visible,
                right_w,
                theme,
                Some(&live_todo_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::SwarmStyles => {
            let live_swarm_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::config::SwarmDashboardStyle::from_str_loose(style_id);
                let dynamic = crate::ui::modals::swarm_deck::render_swarm_style_preview(st, theme);
                if !dynamic.is_empty() {
                    return dynamic;
                }
                SWARM_STYLE_OPTIONS
                    .iter()
                    .find(|o| o.id == style_id)
                    .map(|o| {
                        o.preview
                            .iter()
                            .map(|&l| {
                                Line::from(vec![Span::styled(
                                    format!("  {l}"),
                                    Style::default().fg(theme.text_primary),
                                )])
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                swarm_styles,
                swarm_style_selected_index,
                active_swarm_style,
                34,
                list_max_visible,
                right_w,
                theme,
                Some(&live_swarm_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::ToastStyles => {
            let active_sym = crate::config::ToastSymbolTheme::from_str_loose(active_toast_symbols);
            let live_toast_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::config::ToastStyle::from_str_loose(style_id);
                crate::ui::toast::ToastManager::render_style_preview(st, active_sym, theme)
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                toast_styles,
                toast_style_selected_index,
                active_toast_style,
                36,
                list_max_visible,
                right_w,
                theme,
                Some(&live_toast_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::ToastSymbols => {
            let demo_rows = [
                (
                    crate::ui::ToastKind::Skill,
                    "Skill Loaded      ",
                    "`frontend-design` — UI layout guidelines",
                    "Loaded",
                ),
                (
                    crate::ui::ToastKind::Subagent,
                    "MiniPub Spawned   ",
                    "worker_1: Audit authentication flow",
                    "Branch",
                ),
                (
                    crate::ui::ToastKind::Task,
                    "Plan Step Complete",
                    "Next: \"HeroSection.tsx\"",
                    "2/8 · 25%",
                ),
                (
                    crate::ui::ToastKind::Success,
                    "Turn Completed    ",
                    "Finished in 4.2s (3 tools invoked)",
                    "4.2s",
                ),
            ];
            let live_symbol_preview = |symbol_id: &str| -> Vec<Line<'static>> {
                let sym_theme = crate::config::ToastSymbolTheme::from_str_loose(symbol_id);
                demo_rows
                    .iter()
                    .map(|(kind, title, msg, badge)| {
                        let accent = kind.accent_color(theme);
                        let glyph = kind.glyph_for(sym_theme);
                        Line::from(vec![
                            Span::styled("┃ ", Style::default().fg(accent)),
                            Span::styled(
                                format!("{glyph} "),
                                Style::default().fg(accent).add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(
                                (*title).to_string(),
                                Style::default()
                                    .fg(theme.text_primary)
                                    .add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(
                                format!(" · {:<40} ", msg),
                                Style::default().fg(theme.muted),
                            ),
                            Span::styled((*badge).to_string(), Style::default().fg(accent)),
                        ])
                    })
                    .collect()
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                toast_symbols,
                toast_symbol_selected_index,
                active_toast_symbols,
                36,
                list_max_visible,
                right_w,
                theme,
                Some(&live_symbol_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::ActivityStyles => {
            let millis = preview_clock_millis();
            let active_spinner = crate::ui::animation::SpinnerStyle::from_id(active_animation_id);
            let demo_activities = [
                (crate::ui::animation::AgentActivity::Thinking, 4.2),
                (
                    crate::ui::animation::AgentActivity::WritingFile {
                        tool: "write_file".to_string(),
                        path: "src/components/Hero.tsx".to_string(),
                    },
                    18.4,
                ),
                (
                    crate::ui::animation::AgentActivity::EditingFile {
                        path: "src/ui/view.rs".to_string(),
                    },
                    9.2,
                ),
                (
                    crate::ui::animation::AgentActivity::Debugging {
                        step: "cargo check -j 1".to_string(),
                    },
                    24.0,
                ),
            ];
            let live_activity_preview = |style_id: &str| -> Vec<Line<'static>> {
                let style_enum = crate::config::ActivityBarStyle::from_str_loose(style_id);
                demo_activities
                    .iter()
                    .map(|(act, elapsed)| {
                        crate::ui::animation::render_live_activity_line_full(
                            act,
                            active_spinner,
                            style_enum,
                            ui_prefs.activity_hint_style_enum(),
                            ui_prefs.show_interrupt_hint,
                            millis,
                            *elapsed,
                            theme,
                        )
                    })
                    .collect()
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                activity_styles,
                activity_style_selected_index,
                active_activity_style,
                36,
                list_max_visible,
                right_w,
                theme,
                Some(&live_activity_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::MenuStyles => {
            let live_menu_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::ui::intellisense::MenuStyle::from_str_loose(style_id);
                st.live_preview_lines()
                    .into_iter()
                    .map(|l| Line::from(Span::styled(l, Style::default().fg(theme.info))))
                    .collect()
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                menu_styles,
                menu_style_selected_index,
                active_menu_style,
                36,
                list_max_visible,
                right_w,
                theme,
                Some(&live_menu_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::InputBoxStyles => {
            let box_preview_w = right_w.saturating_sub(8).clamp(38, 66);
            let live_box_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::config::InputBoxStyle::from_str_loose(style_id);
                crate::ui::input::InputDock::render_box_preview(st, box_preview_w, theme)
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                input_box_styles,
                input_box_style_selected_index,
                ui_prefs.input_box_style_enum().as_str(),
                26,
                list_max_visible,
                right_w,
                theme,
                Some(&live_box_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::StatusBarStyles => {
            use crate::ui::modals::StatusBarTarget;

            // Inline component selector strip: press `c` (or `[`/`]`) to style All or any single segment
            let mut target_spans = vec![Span::styled(
                "  Target [c]: ",
                Style::default().fg(theme.muted),
            )];
            for &tgt in StatusBarTarget::all() {
                let is_sel = tgt == status_bar_target;
                let has_override = match tgt {
                    StatusBarTarget::All => false,
                    StatusBarTarget::Model => ui_prefs.status_model_style_override().is_some(),
                    StatusBarTarget::Effort => ui_prefs.status_effort_style_override().is_some(),
                    StatusBarTarget::Path => ui_prefs.status_path_style_override().is_some(),
                    StatusBarTarget::Git => ui_prefs.status_git_style_override().is_some(),
                    StatusBarTarget::Badges => ui_prefs.status_badges_style_override().is_some(),
                };
                let lbl = if has_override {
                    format!("{}*", tgt.label())
                } else {
                    tgt.label().to_string()
                };
                if is_sel {
                    target_spans.push(Span::styled(
                        format!(" [{}] ", lbl),
                        Style::default()
                            .fg(theme.bg_primary)
                            .bg(theme.brand_accent)
                            .add_modifier(Modifier::BOLD),
                    ));
                } else {
                    target_spans.push(Span::styled(
                        format!(" {} ", lbl),
                        Style::default().fg(if has_override {
                            theme.info
                        } else {
                            theme.muted
                        }),
                    ));
                }
            }
            content_lines.push(Line::from(target_spans));

            let target_options = status_bar_options_for_target(status_bar_target);
            let active_for_target = active_status_style_for_target(status_bar_target, ui_prefs);
            let status_budget = right_w.saturating_sub(8).max(40);
            let live_status_preview = |style_id: &str| -> Vec<Line<'static>> {
                let mut preview_ui = ui_prefs.clone();
                set_status_style_for_target(status_bar_target, style_id, &mut preview_ui);
                let opts = crate::ui::status::StatusDisplayOptions::from_ui_config(&preview_ui);
                let line1 = crate::ui::status::StatusWidgets::render_status_left_spans_with_bg(
                    theme,
                    theme.bg_elevated,
                    "minimax",
                    "MiniMax-M3.1-Flash",
                    "medium",
                    "~/programming/minitest82",
                    Some("main"),
                    0,
                    0,
                    (0, 0.0, 0.0),
                    None,
                    status_budget,
                    &opts,
                );
                let line2 = crate::ui::status::StatusWidgets::render_status_left_spans_with_bg(
                    theme,
                    theme.bg_elevated,
                    "anthropic",
                    "claude-sonnet-4-6",
                    "high",
                    "~/projects/minicode",
                    Some("feat/ui"),
                    2,
                    1,
                    (3, 142.0, 12.0),
                    None,
                    status_budget,
                    &opts,
                );
                let mut out = Vec::new();
                if line1.is_empty() && line2.is_empty() {
                    out.push(Line::from(Span::styled(
                        "(all status bar segments hidden — enable in 22. Show / Hide)",
                        Style::default().fg(theme.muted),
                    )));
                } else {
                    out.push(Line::from(line1));
                    out.push(Line::from(String::new()));
                    out.push(Line::from(line2));
                }
                out
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                &target_options,
                status_bar_style_selected_index,
                &active_for_target,
                30,
                list_max_visible.saturating_sub(1).max(4),
                right_w,
                theme,
                Some(&live_status_preview),
            );
            if status_bar_target != StatusBarTarget::All {
                preview_title = format!("[{}] {}", status_bar_target.label(), preview_title);
            }
        }
        crate::ui::modals::ThemeModalTab::ContextMeterStyles => {
            let live_ctx_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::config::ContextMeterStyle::from_str_loose(style_id);
                let mut out = Vec::new();
                for (label, used, max, cached) in [
                    (
                        "Healthy (21%)  : ",
                        212_700usize,
                        1_000_000usize,
                        210_500usize,
                    ),
                    (
                        "Warning (72%)  : ",
                        720_000usize,
                        1_000_000usize,
                        604_800usize,
                    ),
                    (
                        "Critical (92%) : ",
                        920_000usize,
                        1_000_000usize,
                        598_000usize,
                    ),
                ] {
                    let mut spans = vec![Span::styled(label, Style::default().fg(theme.muted))];
                    let meter = crate::ui::status::StatusWidgets::render_context_meter_spans(
                        theme,
                        used,
                        max,
                        cached,
                        ui_prefs.show_cost,
                        0.042,
                        ui_prefs.show_kv_cache,
                        ui_prefs.show_context_meter,
                        st,
                    );
                    if meter.is_empty() {
                        spans.push(Span::styled(
                            "(hidden — enable in 22. Show / Hide)",
                            Style::default().fg(theme.muted),
                        ));
                    } else {
                        spans.extend(meter);
                    }
                    out.push(Line::from(spans));
                }
                out
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                context_meter_styles,
                context_meter_style_selected_index,
                ui_prefs.context_meter_style_enum().as_str(),
                32,
                list_max_visible,
                right_w,
                theme,
                Some(&live_ctx_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::ModeBarStyles => {
            let live_mode_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::config::ModeBarStyle::from_str_loose(style_id);
                let active_spans = crate::ui::status::StatusWidgets::render_mode_bar_spans_with_bg(
                    theme,
                    theme.bg_elevated,
                    true,
                    "full",
                    true,
                    "full",
                    true,
                    st,
                    ui_prefs.show_ponytail_badge,
                    ui_prefs.show_caveman_badge,
                    ui_prefs.show_streaming_badge,
                );
                let mixed_spans = crate::ui::status::StatusWidgets::render_mode_bar_spans_with_bg(
                    theme,
                    theme.bg_elevated,
                    false,
                    "full",
                    true,
                    "lite",
                    true,
                    st,
                    ui_prefs.show_ponytail_badge,
                    ui_prefs.show_caveman_badge,
                    ui_prefs.show_streaming_badge,
                );
                if active_spans.is_empty() {
                    vec![Line::from(Span::styled(
                        "(mode badge strip hidden)",
                        Style::default().fg(theme.muted),
                    ))]
                } else {
                    let mut l1 = vec![Span::styled("All ON : ", Style::default().fg(theme.muted))];
                    l1.extend(active_spans);
                    let mut l2 = vec![Span::styled("Mixed  : ", Style::default().fg(theme.muted))];
                    l2.extend(mixed_spans);
                    vec![Line::from(l1), Line::from(String::new()), Line::from(l2)]
                }
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                mode_bar_styles,
                mode_bar_style_selected_index,
                ui_prefs.mode_bar_style_enum().as_str(),
                30,
                list_max_visible,
                right_w,
                theme,
                Some(&live_mode_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::ActivityHintStyles => {
            let millis = preview_clock_millis();
            let active_spinner = crate::ui::animation::SpinnerStyle::from_id(active_animation_id);
            let act_style = crate::config::ActivityBarStyle::from_str_loose(active_activity_style);
            let demo_activities = [
                (crate::ui::animation::AgentActivity::Thinking, 6.3),
                (
                    crate::ui::animation::AgentActivity::WritingFile {
                        tool: "write_file".to_string(),
                        path: "src/ui/status.rs".to_string(),
                    },
                    14.8,
                ),
                (
                    crate::ui::animation::AgentActivity::Debugging {
                        step: "cargo test -j 1".to_string(),
                    },
                    22.4,
                ),
            ];
            let live_hint_preview = |style_id: &str| -> Vec<Line<'static>> {
                let hint_enum = crate::config::ActivityHintStyle::from_str_loose(style_id);
                demo_activities
                    .iter()
                    .map(|(act, elapsed)| {
                        crate::ui::animation::render_live_activity_line_full(
                            act,
                            active_spinner,
                            act_style,
                            hint_enum,
                            true,
                            millis,
                            *elapsed,
                            theme,
                        )
                    })
                    .collect()
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                activity_hint_styles,
                activity_hint_style_selected_index,
                ui_prefs.activity_hint_style_enum().as_str(),
                34,
                list_max_visible,
                right_w,
                theme,
                Some(&live_hint_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::ToolCardStyles => {
            let preview_w = right_w.saturating_sub(8).max(44);
            let active_icon = ui_prefs.tool_icon_style_enum();
            let live_card_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::config::ToolCardStyle::from_str_loose(style_id);
                crate::ui::view::tool_cards::render_tool_card_preview(
                    st,
                    active_icon,
                    preview_w,
                    theme,
                )
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                tool_card_styles,
                tool_card_style_selected_index,
                ui_prefs.tool_card_style_enum().as_str(),
                34,
                list_max_visible,
                right_w,
                theme,
                Some(&live_card_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::ToolIconStyles => {
            let preview_w = right_w.saturating_sub(8).max(44);
            let active_card = ui_prefs.tool_card_style_enum();
            let live_icon_preview = |style_id: &str| -> Vec<Line<'static>> {
                let ic = crate::config::ToolIconStyle::from_str_loose(style_id);
                crate::ui::view::tool_cards::render_tool_card_preview(
                    active_card,
                    ic,
                    preview_w,
                    theme,
                )
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                tool_icon_styles,
                tool_icon_style_selected_index,
                ui_prefs.tool_icon_style_enum().as_str(),
                38,
                list_max_visible,
                right_w,
                theme,
                Some(&live_icon_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::OutputFrameStyles => {
            let preview_w = right_w.saturating_sub(6).max(40);
            let active_out = ui_prefs.output_style_enum();
            let active_badge = ui_prefs.output_badge_style_enum();
            let anim_frame = (preview_clock_millis() / 320) as usize;
            let live_frame_preview = |style_id: &str| -> Vec<Line<'static>> {
                let fs = crate::config::OutputFrameStyle::from_str_loose(style_id);
                crate::ui::view::output_frames::render_output_frame_preview(
                    fs,
                    active_out,
                    active_badge,
                    anim_frame,
                    preview_w,
                    theme,
                )
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                output_frame_styles,
                output_frame_style_selected_index,
                ui_prefs.output_frame_style_enum().as_str(),
                38,
                list_max_visible,
                right_w,
                theme,
                Some(&live_frame_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::OutputStyles => {
            let preview_w = right_w.saturating_sub(6).max(40);
            let active_frame = ui_prefs.output_frame_style_enum();
            let active_badge = ui_prefs.output_badge_style_enum();
            let live_output_preview = |style_id: &str| -> Vec<Line<'static>> {
                let os = crate::config::OutputStyle::from_str_loose(style_id);
                crate::ui::view::output_frames::render_output_style_preview(
                    os,
                    active_frame,
                    active_badge,
                    0,
                    preview_w,
                    theme,
                )
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                output_styles,
                output_style_selected_index,
                ui_prefs.output_style_enum().as_str(),
                36,
                list_max_visible,
                right_w,
                theme,
                Some(&live_output_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::OutputBadgeStyles => {
            let preview_w = right_w.saturating_sub(6).max(40);
            let active_frame = ui_prefs.output_frame_style_enum();
            let anim_frame = (preview_clock_millis() / 320) as usize;
            let live_badge_preview = |style_id: &str| -> Vec<Line<'static>> {
                let bs = crate::config::OutputBadgeStyle::from_str_loose(style_id);
                crate::ui::view::output_frames::render_output_badge_preview(
                    bs,
                    active_frame,
                    anim_frame,
                    preview_w,
                    theme,
                )
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                output_badge_styles,
                output_badge_style_selected_index,
                ui_prefs.output_badge_style_enum().as_str(),
                36,
                list_max_visible,
                right_w,
                theme,
                Some(&live_badge_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::TurnSummaryStyles => {
            let active_pos = ui_prefs.turn_summary_position_enum();
            let mut pos_spans: Vec<Span<'static>> = vec![Span::styled(
                "  Placement [p]: ",
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            )];
            for pos in crate::config::TurnSummaryPosition::all() {
                let is_cur = *pos == active_pos;
                let lbl = format!(" {} ", pos.label());
                if is_cur {
                    pos_spans.push(Span::styled(
                        lbl,
                        Style::default()
                            .fg(theme.bg_primary)
                            .bg(theme.brand_accent)
                            .add_modifier(Modifier::BOLD),
                    ));
                } else {
                    pos_spans.push(Span::styled(lbl, Style::default().fg(theme.muted)));
                }
                pos_spans.push(Span::raw(" "));
            }
            content_lines.push(Line::from(pos_spans));
            content_lines.push(Line::from(""));

            let preview_w = right_w.saturating_sub(6).max(40);
            let active_frame = ui_prefs.output_frame_style_enum();
            let active_badge = ui_prefs.output_badge_style_enum();
            let base_summary_cfg = ui_prefs.turn_summary_config();
            let live_summary_preview = |style_id: &str| -> Vec<Line<'static>> {
                let mut cfg = base_summary_cfg;
                cfg.style = crate::config::TurnSummaryStyle::from_str_loose(style_id);
                crate::ui::view::output_frames::render_turn_summary_preview(
                    cfg,
                    active_frame,
                    active_badge,
                    preview_w,
                    theme,
                )
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                turn_summary_styles,
                turn_summary_style_selected_index,
                ui_prefs.turn_summary_style_enum().as_str(),
                38,
                list_max_visible.saturating_sub(2).max(4),
                right_w,
                theme,
                Some(&live_summary_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::DoctorStyles => {
            let active_anim = ui_prefs.doctor_anim_style_enum();
            let mut anim_spans = vec![Span::styled(
                "    Working Anim [a / [ ]]: ",
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            )];
            for &anim in crate::config::DoctorAnimStyle::all() {
                let is_cur = anim == active_anim;
                let lbl = format!(" {} ", anim.label());
                if is_cur {
                    anim_spans.push(Span::styled(
                        lbl,
                        Style::default()
                            .fg(theme.bg_primary)
                            .bg(theme.brand_accent)
                            .add_modifier(Modifier::BOLD),
                    ));
                } else {
                    anim_spans.push(Span::styled(lbl, Style::default().fg(theme.muted)));
                }
                anim_spans.push(Span::raw(" "));
            }
            content_lines.push(Line::from(anim_spans));
            content_lines.push(Line::from(""));

            let live_doctor_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::config::DoctorStyle::from_str_loose(style_id);
                crate::ui::view::doctor_card::render_doctor_inline_theme_preview(
                    st,
                    active_anim,
                    ui_prefs,
                    theme,
                )
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                doctor_styles,
                doctor_style_selected_index,
                ui_prefs.doctor_style_enum().as_str(),
                36,
                list_max_visible.saturating_sub(2).max(4),
                right_w,
                theme,
                Some(&live_doctor_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::StickyPromptStyles => {
            let preview_w = right_w.saturating_sub(6).max(32);
            let live_sticky_preview = |style_id: &str| -> Vec<Line<'static>> {
                let st = crate::config::StickyPromptStyle::from_str_loose(style_id);
                crate::ui::view::render_sticky_prompt_theme_preview(st, preview_w, theme)
            };
            render_style_preview_list(
                &mut content_lines,
                &mut preview_title,
                &mut preview_lines,
                sticky_prompt_styles,
                sticky_prompt_style_selected_index,
                ui_prefs.effective_sticky_prompt_style().as_str(),
                30,
                list_max_visible.saturating_sub(1).max(4),
                right_w,
                theme,
                Some(&live_sticky_preview),
            );
        }
        crate::ui::modals::ThemeModalTab::Visibility => {
            let scroll_offset = compute_scroll_offset(visibility_selected_index, list_max_visible);
            let name_w = 26usize;
            let desc_max_w = right_w.saturating_sub(name_w + 32).max(16);

            for (idx_rel, opt) in VISIBILITY_TOGGLE_OPTIONS
                .iter()
                .skip(scroll_offset)
                .take(list_max_visible)
                .enumerate()
            {
                let idx = scroll_offset + idx_rel;
                let is_selected = idx == visibility_selected_index;
                let is_on = visibility_toggle_is_enabled(opt.id, ui_prefs);

                let cursor = if is_selected { "  › " } else { "    " };
                let title_style = if is_selected {
                    Style::default()
                        .fg(theme.brand_accent)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.text_primary)
                };
                let badge = if is_on { "[shown]  " } else { "[hidden] " };
                let badge_style = if is_on {
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.warning)
                };

                content_lines.push(Line::from(vec![
                    Span::styled(
                        cursor,
                        Style::default()
                            .fg(theme.brand_accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("[{:>2}] ", idx + 1),
                        Style::default().fg(theme.muted),
                    ),
                    Span::styled(
                        format!("{:<8} ", format!("[{}]", opt.group)),
                        Style::default().fg(theme.info),
                    ),
                    Span::styled(
                        format!("{:<width$}", truncate_str(opt.name, name_w), width = name_w),
                        title_style,
                    ),
                    Span::raw(" "),
                    Span::styled(badge, badge_style),
                    Span::styled(
                        truncate_str(opt.description, desc_max_w),
                        if is_selected {
                            Style::default().fg(theme.text_primary)
                        } else {
                            Style::default().fg(theme.muted)
                        },
                    ),
                ]));
            }

            if let Some(sel) = VISIBILITY_TOGGLE_OPTIONS.get(visibility_selected_index) {
                let state_lbl = if visibility_toggle_is_enabled(sel.id, ui_prefs) {
                    "shown"
                } else {
                    "hidden"
                };
                preview_title = format!("{} ({})", sel.name, state_lbl);
            } else {
                preview_title = "Live TUI Composite".to_string();
            }

            // 4-line live composite preview reflecting ALL current visibility toggles & styles
            let mut thought_spans = vec![
                Span::styled("    Inline  : ", Style::default().fg(theme.muted)),
                Span::styled(
                    "• Thought for 0.9s",
                    Style::default()
                        .fg(theme.muted)
                        .add_modifier(Modifier::BOLD),
                ),
            ];
            if ui_prefs.show_thought_tokens {
                thought_spans.push(Span::styled(
                    " · 342 tokens",
                    Style::default().fg(theme.info),
                ));
            }
            preview_lines.push(Line::from(thought_spans));

            let millis = preview_clock_millis();
            let active_spinner = crate::ui::animation::SpinnerStyle::from_id(active_animation_id);
            let act_line = crate::ui::animation::render_live_activity_line_full(
                &crate::ui::animation::AgentActivity::Thinking,
                active_spinner,
                ui_prefs.activity_style_enum(),
                ui_prefs.activity_hint_style_enum(),
                ui_prefs.show_interrupt_hint,
                millis,
                6.3,
                theme,
            );
            let mode_spans = crate::ui::status::StatusWidgets::render_mode_bar_spans_with_bg(
                theme,
                theme.bg_elevated,
                true,
                "full",
                true,
                "full",
                true,
                ui_prefs.mode_bar_style_enum(),
                ui_prefs.show_ponytail_badge,
                ui_prefs.show_caveman_badge,
                ui_prefs.show_streaming_badge,
            );
            let mut act_row = vec![Span::styled(
                "    Bar     : ",
                Style::default().fg(theme.muted),
            )];
            act_row.extend(act_line.spans);
            if !mode_spans.is_empty() {
                act_row.push(Span::raw("   "));
                act_row.extend(mode_spans);
            }
            preview_lines.push(Line::from(act_row));

            let status_opts = crate::ui::status::StatusDisplayOptions::from_ui_config(ui_prefs);
            let left_spans = crate::ui::status::StatusWidgets::render_status_left_spans_with_bg(
                theme,
                theme.bg_elevated,
                "minimax",
                "MiniMax-M3.1-Flash",
                "medium",
                "~/minitest82",
                Some("main"),
                1,
                0,
                (0, 0.0, 0.0),
                None,
                right_w.saturating_sub(18).max(32),
                &status_opts,
            );
            let mut status_row = vec![Span::styled(
                "    Status  : ",
                Style::default().fg(theme.muted),
            )];
            if left_spans.is_empty() {
                status_row.push(Span::styled("(hidden)", Style::default().fg(theme.muted)));
            } else {
                status_row.extend(left_spans);
            }
            preview_lines.push(Line::from(status_row));

            let ctx_spans = crate::ui::status::StatusWidgets::render_context_meter_spans(
                theme,
                212_700,
                1_000_000,
                210_500,
                ui_prefs.show_cost,
                0.042,
                ui_prefs.show_kv_cache,
                ui_prefs.show_context_meter,
                ui_prefs.context_meter_style_enum(),
            );
            let mut ctx_row = vec![Span::styled(
                "    Context : ",
                Style::default().fg(theme.muted),
            )];
            if ctx_spans.is_empty() {
                ctx_row.push(Span::styled("(hidden)", Style::default().fg(theme.muted)));
            } else {
                ctx_row.extend(ctx_spans);
            }
            preview_lines.push(Line::from(ctx_row));
        }
    }

    // Dedicated Live Preview section below the compact options table
    if !preview_lines.is_empty() {
        content_lines.push(Line::from(""));
        let header_prefix = format!("  ── Live Preview: {} ", preview_title);
        let rule_rem = right_w
            .saturating_sub(header_prefix.chars().count() + 2)
            .max(4);
        content_lines.push(Line::from(vec![
            Span::styled(
                header_prefix,
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("─".repeat(rule_rem), Style::default().fg(theme.border)),
        ]));
        content_lines.extend(preview_lines);
        if preview_title.contains("Nerd Font") {
            let (badge, msg) = if crate::ui::icons::use_raw_nerd_font_pua() {
                (
                    "    Nerd Font: ",
                    "Native Codicon PUA glyphs active (toggle in 22. Show / Hide).",
                )
            } else {
                (
                    "    Auto-Fallback: ",
                    "No Nerd Font in terminal — using zero-box Unicode icons (set FiraMono Nerd Font or toggle 'Force Nerd Font PUA' in 22. Show / Hide).",
                )
            };
            content_lines.push(Line::from(vec![
                Span::styled(
                    badge,
                    Style::default().fg(theme.info).add_modifier(Modifier::BOLD),
                ),
                Span::styled(msg, Style::default().fg(theme.muted)),
            ]));
        }
    }

    frame.render_widget(Paragraph::new(content_lines), right_area);

    // 4. Bottom Divider above Footer
    let bot_divider = Paragraph::new(Line::from(vec![Span::styled(
        "─".repeat(inner_area.width as usize),
        Style::default().fg(theme.border),
    )]));
    frame.render_widget(bot_divider, outer_chunks[1]);

    // 5. Minimal Go-style Footer Key Hints (matching /settings)
    let back_hint = match parent_label {
        Some(parent) => format!("← back to {}", parent),
        None => "← back".to_string(),
    };
    let mut footer_spans = vec![
        Span::styled("  tab/←→/1-9 ", Style::default().fg(theme.brand_accent)),
        Span::styled("section   ", Style::default().fg(theme.muted)),
        Span::styled("↑/↓/j/k ", Style::default().fg(theme.brand_accent)),
        Span::styled("navigate   ", Style::default().fg(theme.muted)),
    ];
    if active_tab == crate::ui::modals::ThemeModalTab::StatusBarStyles {
        footer_spans.push(Span::styled(
            "c/[ ] ",
            Style::default().fg(theme.brand_accent),
        ));
        footer_spans.push(Span::styled(
            "component   ",
            Style::default().fg(theme.muted),
        ));
    } else if active_tab == crate::ui::modals::ThemeModalTab::TurnSummaryStyles {
        footer_spans.push(Span::styled(
            "p/[ ] ",
            Style::default().fg(theme.brand_accent),
        ));
        footer_spans.push(Span::styled(
            "placement   ",
            Style::default().fg(theme.muted),
        ));
    } else if active_tab == crate::ui::modals::ThemeModalTab::DoctorStyles {
        footer_spans.push(Span::styled(
            "a/[ ] ",
            Style::default().fg(theme.brand_accent),
        ));
        footer_spans.push(Span::styled(
            "animation   ",
            Style::default().fg(theme.muted),
        ));
    }
    footer_spans.extend(vec![
        Span::styled("enter/space ", Style::default().fg(theme.brand_accent)),
        Span::styled("apply/toggle (stay)   ", Style::default().fg(theme.muted)),
        Span::styled("esc/bksp ", Style::default().fg(theme.brand_accent)),
        Span::styled(back_hint, Style::default().fg(theme.muted)),
    ]);
    let footer_line = Line::from(footer_spans);
    frame.render_widget(Paragraph::new(footer_line), outer_chunks[2]);
}

type LiveStyleRenderer<'a> = dyn Fn(&str) -> Vec<Line<'static>> + 'a;

#[allow(clippy::too_many_arguments)]
fn render_style_preview_list(
    lines: &mut Vec<Line<'static>>,
    preview_title: &mut String,
    preview_lines: &mut Vec<Line<'static>>,
    options: &[StylePreviewOption],
    selected_index: usize,
    active_id: &str,
    name_width: usize,
    max_visible: usize,
    right_width: usize,
    theme: &Theme,
    live_renderer: Option<&LiveStyleRenderer<'_>>,
) {
    let scroll_offset = compute_scroll_offset(selected_index, max_visible);
    let desc_max_w = right_width.saturating_sub(name_width + 24).max(16);

    for (idx_rel, opt) in options
        .iter()
        .skip(scroll_offset)
        .take(max_visible)
        .enumerate()
    {
        let idx = scroll_offset + idx_rel;
        let is_selected = idx == selected_index;
        let is_active = opt.id == active_id;

        let cursor = if is_selected { "  › " } else { "    " };
        let title_style = if is_selected {
            Style::default()
                .fg(theme.brand_accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.text_primary)
        };

        let mut row_spans = vec![
            Span::styled(
                cursor,
                Style::default()
                    .fg(theme.brand_accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("[{:>2}] ", idx + 1),
                Style::default().fg(theme.muted),
            ),
            Span::styled(
                format!(
                    "{:<width$}",
                    truncate_str(opt.name, name_width),
                    width = name_width
                ),
                title_style,
            ),
        ];

        if is_active {
            row_spans.push(Span::styled(
                " [active]  ",
                Style::default()
                    .fg(theme.success)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            row_spans.push(Span::raw("           "));
        }

        row_spans.push(Span::styled(
            truncate_str(opt.description, desc_max_w),
            if is_selected {
                Style::default().fg(theme.text_primary)
            } else {
                Style::default().fg(theme.muted)
            },
        ));

        lines.push(Line::from(row_spans));
    }

    if let Some(sel_opt) = options.get(selected_index) {
        *preview_title = format!("{} ({})", sel_opt.name, sel_opt.id);
        match live_renderer {
            Some(render_fn) => {
                for rendered_line in render_fn(sel_opt.id) {
                    let mut spans = vec![Span::raw("    ")];
                    spans.extend(rendered_line.spans);
                    preview_lines.push(Line::from(spans));
                }
            }
            None => {
                for preview_line in sel_opt.preview {
                    preview_lines.push(Line::from(vec![
                        Span::raw("    "),
                        Span::styled((*preview_line).to_string(), Style::default().fg(theme.info)),
                    ]));
                }
            }
        }
    }
}

// Re-export for backward compatibility
#[allow(unused_imports)]
pub use super::streaming_select::render_streaming_select;

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn test_todo_style_options_completeness() {
        assert_eq!(TODO_STYLE_OPTIONS.len(), 11);
        let ids: Vec<&str> = TODO_STYLE_OPTIONS.iter().map(|s| s.id).collect();
        for expected in [
            "tree",
            "card",
            "rail",
            "minimal",
            "checklist",
            "pipeline",
            "nerdfont",
            "kaomoji",
            "emoji",
            "ascii",
            "posh",
        ] {
            assert!(ids.contains(&expected), "Missing todo style {expected}");
        }
    }

    #[test]
    fn test_swarm_style_options_completeness() {
        assert_eq!(SWARM_STYLE_OPTIONS.len(), 10);
        let ids: Vec<&str> = SWARM_STYLE_OPTIONS.iter().map(|s| s.id).collect();
        for expected in [
            "stylish", "gitgraph", "modern", "minimal", "cockpit", "nerdfont", "kaomoji", "emoji",
            "ascii", "posh",
        ] {
            assert!(ids.contains(&expected), "Missing swarm style {expected}");
        }
    }

    #[test]
    fn test_toast_style_options_completeness() {
        assert_eq!(TOAST_STYLE_OPTIONS.len(), 14);
        let ids: Vec<&str> = TOAST_STYLE_OPTIONS.iter().map(|s| s.id).collect();
        for expected in [
            "opencode",
            "rounded",
            "rounded_padded",
            "bracket",
            "left_bar",
            "cradle_round",
            "cradle_square",
            "l_round",
            "l_square",
            "nerdfont",
            "kaomoji",
            "emoji",
            "ascii",
            "posh_pill",
        ] {
            assert!(ids.contains(&expected), "Missing toast style {expected}");
        }
    }

    #[test]
    fn test_toast_symbol_options_completeness() {
        assert_eq!(TOAST_SYMBOL_OPTIONS.len(), 8);
        let ids: Vec<&str> = TOAST_SYMBOL_OPTIONS.iter().map(|s| s.id).collect();
        assert!(ids.contains(&"ascii"));
        assert!(ids.contains(&"geometric"));
        assert!(ids.contains(&"emoji"));
        assert!(ids.contains(&"kaomoji"));
        assert!(ids.contains(&"cyber"));
        assert!(ids.contains(&"bracket"));
        assert!(ids.contains(&"technical"));
        assert!(ids.contains(&"nerdfont"));
    }

    #[test]
    fn test_doctor_style_options_completeness() {
        assert_eq!(DOCTOR_STYLE_OPTIONS.len(), 10);
        let ids: Vec<&str> = DOCTOR_STYLE_OPTIONS.iter().map(|s| s.id).collect();
        for expected in [
            "aura", "nerdfont", "kaomoji", "emoji", "ascii", "posh", "flutter", "minimal", "cyber",
            "compact",
        ] {
            assert!(ids.contains(&expected), "Missing doctor style {expected}");
        }
    }

    #[test]
    fn test_sticky_prompt_style_options_completeness() {
        assert_eq!(STICKY_PROMPT_STYLE_OPTIONS.len(), 10);
        let ids: Vec<&str> = STICKY_PROMPT_STYLE_OPTIONS.iter().map(|s| s.id).collect();
        for expected in [
            "accent_rail",
            "clean_rule",
            "rounded_card",
            "compact_pill",
            "cyber_hud",
            "posh_ribbon",
            "minimal_ghost",
            "double_frame",
            "bracket_tag",
            "hidden",
        ] {
            assert!(
                ids.contains(&expected),
                "Missing sticky prompt style {expected}"
            );
        }
    }

    #[test]
    fn test_render_theme_select_swarm_and_toast_styles_tabs() {
        let backend = TestBackend::new(110, 34);
        let mut terminal = Terminal::new(backend).unwrap();
        let theme = Theme::default();
        let themes = Theme::list_themes();
        let animations = crate::ui::animation::ANIMATION_OPTIONS.to_vec();
        let ui_prefs = crate::config::UiConfig::default();

        for &tab in crate::ui::modals::ThemeModalTab::all() {
            let ctx = ThemeSelectContext {
                themes: &themes,
                animations: &animations,
                todo_styles: TODO_STYLE_OPTIONS,
                swarm_styles: SWARM_STYLE_OPTIONS,
                toast_styles: TOAST_STYLE_OPTIONS,
                toast_symbols: TOAST_SYMBOL_OPTIONS,
                activity_styles: ACTIVITY_STYLE_OPTIONS,
                menu_styles: MENU_STYLE_OPTIONS,
                input_box_styles: INPUT_BOX_STYLE_OPTIONS,
                status_bar_styles: STATUS_BAR_STYLE_OPTIONS,
                context_meter_styles: CONTEXT_METER_STYLE_OPTIONS,
                mode_bar_styles: MODE_BAR_STYLE_OPTIONS,
                activity_hint_styles: ACTIVITY_HINT_STYLE_OPTIONS,
                tool_card_styles: TOOL_CARD_STYLE_OPTIONS,
                tool_icon_styles: TOOL_ICON_STYLE_OPTIONS,
                output_frame_styles: OUTPUT_FRAME_STYLE_OPTIONS,
                output_styles: OUTPUT_STYLE_OPTIONS,
                output_badge_styles: OUTPUT_BADGE_STYLE_OPTIONS,
                turn_summary_styles: TURN_SUMMARY_STYLE_OPTIONS,
                doctor_styles: DOCTOR_STYLE_OPTIONS,
                sticky_prompt_styles: STICKY_PROMPT_STYLE_OPTIONS,
                active_tab: tab,
                theme_selected_index: 0,
                animation_selected_index: 0,
                todo_style_selected_index: 0,
                swarm_style_selected_index: 0,
                toast_style_selected_index: 0,
                toast_symbol_selected_index: 0,
                activity_style_selected_index: 0,
                menu_style_selected_index: 0,
                input_box_style_selected_index: 0,
                status_bar_style_selected_index: 0,
                status_bar_target: crate::ui::modals::StatusBarTarget::All,
                context_meter_style_selected_index: 0,
                mode_bar_style_selected_index: 0,
                activity_hint_style_selected_index: 0,
                tool_card_style_selected_index: 0,
                tool_icon_style_selected_index: 0,
                output_frame_style_selected_index: 0,
                output_style_selected_index: 0,
                output_badge_style_selected_index: 0,
                turn_summary_style_selected_index: 0,
                doctor_style_selected_index: 0,
                sticky_prompt_style_selected_index: 0,
                visibility_selected_index: 0,
                active_theme_id: "auto",
                active_animation_id: "dual_pillars",
                active_todo_style: "tree",
                active_swarm_style: "stylish",
                active_toast_style: "opencode",
                active_toast_symbols: "ascii",
                active_activity_style: "action_detail",
                active_menu_style: "minimal",
                ui_prefs: &ui_prefs,
                parent_label: Some("Commands"),
            };

            terminal
                .draw(|f| {
                    render_theme_select(f, f.area(), &theme, &ctx);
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
            assert!(rendered.contains("APPEARANCE"));
            assert!(rendered.contains("1. Themes"));
            assert!(rendered.contains("7. Activity Bar"));
            assert!(rendered.contains("8. Menu Styles"));
            assert!(rendered.contains("14. Tool Cards"));
            assert!(rendered.contains("15. Tool Icons"));
            assert!(rendered.contains("16. Output Frame"));
            assert!(rendered.contains("17. Output Style"));
            assert!(rendered.contains("18. Output Badge"));
            assert!(rendered.contains("19. Turn Summary"));
            assert!(rendered.contains("20. Doctor Styles"));
            assert!(rendered.contains("21. Sticky Prompt"));
            assert!(rendered.contains("22. Show / Hide"));
            assert!(rendered.contains("Live Preview:"));
        }
    }
}
