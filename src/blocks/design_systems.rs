//! Native `VoltAgent/awesome-design-md` & Google Stitch Design System Core Engine.
//!
//! Provides zero-network embedded brand `DESIGN.md` presets (18 flagship design systems),
//! exact WCAG 2.1 sRGB relative luminance & contrast ratio math with automatic lightness-ramp
//! remediation, Tailwind v4 `@theme` / CSS `:root` emission, and lexical workspace token extraction
//! (`Impeccable extract` / `DESIGN.md` drift auditing) — zero regex, zero panics.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// WCAG 2.1 conformance classification for a foreground/background color pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WcagLevel {
    Fail,
    AaLarge,
    AaNormal,
    Aaa,
}

impl WcagLevel {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Fail => "FAIL (< 3.0:1)",
            Self::AaLarge => "AA Large (>= 3.0:1)",
            Self::AaNormal => "AA Normal (>= 4.5:1)",
            Self::Aaa => "AAA (>= 7.0:1)",
        }
    }

    #[must_use]
    pub const fn passes_normal_text(self) -> bool {
        matches!(self, Self::AaNormal | Self::Aaa)
    }
}

/// Result of a WCAG 2.1 contrast check between two hex colors.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WcagContrastReport {
    pub fg_hex: String,
    pub bg_hex: String,
    pub ratio: f64,
    pub level: WcagLevel,
    pub suggested_fg: Option<String>,
}

/// Curated offline `VoltAgent/awesome-design-md` brand design system preset.
#[derive(Debug, Clone, Copy)]
pub struct BrandDesignPreset {
    pub slug: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub mood: &'static str,
    pub ground: &'static str,
    pub surface: &'static str,
    pub border: &'static str,
    pub ink: &'static str,
    pub ink_muted: &'static str,
    pub accent: &'static str,
    pub accent_ink: &'static str,
    pub font_display: &'static str,
    pub font_sans: &'static str,
    pub font_mono: &'static str,
    pub radius_sm: &'static str,
    pub radius_md: &'static str,
    pub radius_lg: &'static str,
    pub elevation_rule: &'static str,
    pub component_idiom: &'static str,
}

/// 18 embedded real-world design systems distilled from `VoltAgent/awesome-design-md`.
pub const BRAND_DESIGN_PRESETS: &[BrandDesignPreset] = &[
    BrandDesignPreset {
        slug: "linear",
        name: "Linear",
        category: "developer-tools",
        mood: "Precision dark-mode obsidian chrome with whisper-quiet 1px hairlines and surgical keyboard density",
        ground: "#08090A",
        surface: "#111317",
        border: "#22252C",
        ink: "#F7F8F8",
        ink_muted: "#8A8F98",
        accent: "#5E6AD2",
        accent_ink: "#FFFFFF",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "8px",
        radius_lg: "12px",
        elevation_rule: "Flat dark luminance ladder (#08090A -> #111317 -> #181B21) with 1px inner top highlight; avoid muddy drop shadows.",
        component_idiom: "Compact 28-32px interactive rows, 6px semantic status dots, monospace issue IDs in tabular-nums, keyboard shortcut badges.",
    },
    BrandDesignPreset {
        slug: "vercel",
        name: "Vercel",
        category: "developer-tools",
        mood: "Stark architectural monochrome with exposed 1px engineering grid lines and razor-sharp Geist typography",
        ground: "#000000",
        surface: "#0A0A0A",
        border: "#262626",
        ink: "#FAFAFA",
        ink_muted: "#A1A1AA",
        accent: "#0070F3",
        accent_ink: "#FFFFFF",
        font_display: "Geist, Inter, ui-sans-serif, sans-serif",
        font_sans: "Geist, Inter, ui-sans-serif, sans-serif",
        font_mono: "Geist Mono, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "6px",
        radius_lg: "10px",
        elevation_rule: "Zero drop shadows on dark canvas; separate regions via exposed 1px hairline grid intersections and crisp black/white pill CTAs.",
        component_idiom: "High-contrast inverted primary button (#FAFAFA bg / #000000 text), terminal deploy logs, hairline metric matrices.",
    },
    BrandDesignPreset {
        slug: "stripe",
        name: "Stripe",
        category: "fintech",
        mood: "Crisp daylight financial clarity with generous negative space, razor-sharp typography, and restrained indigo-cobalt accents",
        ground: "#FFFFFF",
        surface: "#F6F9FC",
        border: "#E3E8EE",
        ink: "#0A2540",
        ink_muted: "#425466",
        accent: "#635BFF",
        accent_ink: "#FFFFFF",
        font_display: "Sohne, Inter, ui-sans-serif, sans-serif",
        font_sans: "Sohne, Inter, ui-sans-serif, sans-serif",
        font_mono: "Source Code Pro, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "8px",
        radius_lg: "12px",
        elevation_rule: "Subtle layered daylight elevation (0 2px 5px rgba(10,37,64,0.06)) paired with 1px cool-slate borders and clean diagonal/grid bands.",
        component_idiom: "Live interactive checkout/API preview widgets, right-aligned currency columns in tabular-nums, tight -0.03em display headlines.",
    },
    BrandDesignPreset {
        slug: "claude",
        name: "Claude Editorial",
        category: "ai-editorial",
        mood: "Warm archival paper ground with literary serif display headlines, calm ink contrast, and tactile clay restraint",
        ground: "#FAF9F5",
        surface: "#F0EEE6",
        border: "#E2DFD5",
        ink: "#141413",
        ink_muted: "#5E5D59",
        accent: "#B4532A",
        accent_ink: "#FFFFFF",
        font_display: "Newsreader, Georgia, ui-serif, serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "6px",
        radius_md: "10px",
        radius_lg: "16px",
        elevation_rule: "Warm paper tonal steps (#FAF9F5 -> #F0EEE6) with subtle 1px sand borders; zero neon glow or harsh pure-black shadows.",
        component_idiom: "60ch editorial reading measure, serif/sans typographic contrast, generous whitespace, calm inline prompt/artifact cards.",
    },
    BrandDesignPreset {
        slug: "raycast",
        name: "Raycast",
        category: "developer-tools",
        mood: "Tactile dark-glass launcher aesthetic with crisp keycap affordances and vivid coral-crimson primary signal",
        ground: "#0D0D10",
        surface: "#17171C",
        border: "#2B2B33",
        ink: "#F4F4F6",
        ink_muted: "#9A9AA6",
        accent: "#CC3333",
        accent_ink: "#FFFFFF",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "6px",
        radius_md: "10px",
        radius_lg: "14px",
        elevation_rule: "Translucent dark panels with 1px top bezel sheen (rgba(255,255,255,0.08)) and crisp keycap inset borders.",
        component_idiom: "Command-palette search inputs, keyboard shortcut <kbd> chips, scannable action lists with instant filter highlights.",
    },
    BrandDesignPreset {
        slug: "supabase",
        name: "Supabase",
        category: "developer-tools",
        mood: "Engineering dark console grounded in charcoal neutrals and disciplined emerald green database accents",
        ground: "#121212",
        surface: "#1C1C1C",
        border: "#2E2E2E",
        ink: "#EDEDED",
        ink_muted: "#A0A0A0",
        accent: "#1A7F52",
        accent_ink: "#FFFFFF",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "Source Code Pro, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "6px",
        radius_lg: "10px",
        elevation_rule: "Low-glare matte charcoal tiers (#121212 -> #1C1C1C -> #232323) bounded by crisp 1px #2E2E2E lines.",
        component_idiom: "SQL/table editors, schema badges, copyable CLI snippets, restrained emerald focus rings and status pills.",
    },
    BrandDesignPreset {
        slug: "figma",
        name: "Figma",
        category: "creative-tools",
        mood: "Clean studio canvas balancing pure neutral chrome against vibrant geometric tool accents and crisp vector precision",
        ground: "#FFFFFF",
        surface: "#F5F5F5",
        border: "#E0E0E0",
        ink: "#1E1E1E",
        ink_muted: "#595959",
        accent: "#0B63E5",
        accent_ink: "#FFFFFF",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "8px",
        radius_lg: "12px",
        elevation_rule: "Crisp neutral tool panels with subtle 1px dividers and floating inspector popovers.",
        component_idiom: "Compact property inspectors, bounding-box selection outlines, multiplayer cursor tags, crisp icon+label toolbars.",
    },
    BrandDesignPreset {
        slug: "apple",
        name: "Apple HIG",
        category: "consumer-hardware",
        mood: "Ultra-clean spacious minimalism with monumental display headlines, optical alignment, and quiet system blue",
        ground: "#FFFFFF",
        surface: "#F5F5F7",
        border: "#D2D2D7",
        ink: "#1D1D1F",
        ink_muted: "#515154",
        accent: "#0066CC",
        accent_ink: "#FFFFFF",
        font_display: "-apple-system, BlinkMacSystemFont, Inter, sans-serif",
        font_sans: "-apple-system, BlinkMacSystemFont, Inter, sans-serif",
        font_mono: "SF Mono, ui-monospace, monospace",
        radius_sm: "8px",
        radius_md: "14px",
        radius_lg: "22px",
        elevation_rule: "Large seamless tonal surfaces (#FFFFFF / #F5F5F7) with concentric nested radii and generous vertical breathing room.",
        component_idiom: "Full-bleed product photography or live hardware/UI frames, centered 2-line display headlines, pill CTAs, clean spec grids.",
    },
    BrandDesignPreset {
        slug: "notion",
        name: "Notion",
        category: "productivity",
        mood: "Warm approachable document canvas with crisp ink typography, subtle warm-gray blocks, and utilitarian clarity",
        ground: "#FFFFFF",
        surface: "#F7F6F3",
        border: "#E6E4DF",
        ink: "#2F3437",
        ink_muted: "#6B6A66",
        accent: "#1B6EC2",
        accent_ink: "#FFFFFF",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "IA Writer Mono, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "6px",
        radius_lg: "10px",
        elevation_rule: "Flat document-first hierarchy using warm tinted callouts (#F7F6F3) and hairline dividers rather than heavy cards.",
        component_idiom: "Inline property rows, toggleable blocks, clean database table/board views, minimalist monochrome icons.",
    },
    BrandDesignPreset {
        slug: "cursor",
        name: "Cursor",
        category: "developer-tools",
        mood: "Dark IDE precision with high-contrast monochrome surfaces, code-first showcases, and restrained steel-blue signals",
        ground: "#0A0A0C",
        surface: "#141418",
        border: "#27272E",
        ink: "#F4F4F5",
        ink_muted: "#9494A0",
        accent: "#2563EB",
        accent_ink: "#FFFFFF",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "8px",
        radius_lg: "12px",
        elevation_rule: "Deep matte editor ground with crisp 1px borders and interactive diff/code preview frames.",
        component_idiom: "Split-pane code diff previews, inline command bars, crisp benchmark comparison ledgers.",
    },
    BrandDesignPreset {
        slug: "resend",
        name: "Resend",
        category: "developer-tools",
        mood: "Refined pitch-black developer craft with subtle radial sheen, crisp borders, and luminous monochrome typography",
        ground: "#000000",
        surface: "#0F0F11",
        border: "#242428",
        ink: "#FAFAFA",
        ink_muted: "#9999A1",
        accent: "#10B981",
        accent_ink: "#041F15",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "6px",
        radius_md: "8px",
        radius_lg: "14px",
        elevation_rule: "Pure black canvas with delicate 1px hairline containers and live code/API playground tabs.",
        component_idiom: "Multi-language SDK code switchers, live delivery event logs, crisp status badges.",
    },
    BrandDesignPreset {
        slug: "mintlify",
        name: "Mintlify",
        category: "documentation",
        mood: "Airy modern documentation system with crisp legibility, balanced 3-column reading flow, and fresh emerald accents",
        ground: "#FFFFFF",
        surface: "#F8FAFC",
        border: "#E2E8F0",
        ink: "#0F172A",
        ink_muted: "#475569",
        accent: "#0B7A5F",
        accent_ink: "#FFFFFF",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "6px",
        radius_md: "10px",
        radius_lg: "14px",
        elevation_rule: "Clean daylight background with subtle tinted callout panels and generous vertical spacing between headings.",
        component_idiom: "Left sidebar tree + central 65ch prose + right sticky TOC, interactive API try-it drawers, copyable code blocks.",
    },
    BrandDesignPreset {
        slug: "warp",
        name: "Warp",
        category: "developer-tools",
        mood: "Modern terminal craft with structured command blocks, high-legibility dark slate, and crisp cyan/teal accents",
        ground: "#0B0E14",
        surface: "#131822",
        border: "#242C3D",
        ink: "#F1F5F9",
        ink_muted: "#94A3B8",
        accent: "#0EA5E9",
        accent_ink: "#041624",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "8px",
        radius_lg: "12px",
        elevation_rule: "Structured dark-navy terminal block containers with crisp left status indicator rails.",
        component_idiom: "Grouped command/output blocks, inline exit-code chips, latency badges in tabular-nums.",
    },
    BrandDesignPreset {
        slug: "cal",
        name: "Cal.com",
        category: "productivity",
        mood: "Confident Swiss-inspired daylight minimalism using bold monochrome hierarchy and clean geometric grids",
        ground: "#F4F4F4",
        surface: "#FFFFFF",
        border: "#DCDCDC",
        ink: "#111111",
        ink_muted: "#525252",
        accent: "#111111",
        accent_ink: "#FFFFFF",
        font_display: "Cal Sans, Inter, ui-sans-serif, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "6px",
        radius_md: "10px",
        radius_lg: "16px",
        elevation_rule: "Crisp white elevated surfaces over #F4F4F4 ground with sharp 1px neutral borders and bold black action buttons.",
        component_idiom: "Interactive calendar/slot pickers, clean toggle switches, crisp monochrome navigation rails.",
    },
    BrandDesignPreset {
        slug: "replicate",
        name: "Replicate",
        category: "ai-infrastructure",
        mood: "Raw brutalist-editorial engineering datasheet with stark black-and-white contrast, monospace metadata, and zero ornament",
        ground: "#FFFFFF",
        surface: "#F5F5F5",
        border: "#1A1A1A",
        ink: "#000000",
        ink_muted: "#525252",
        accent: "#000000",
        accent_ink: "#FFFFFF",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "0px",
        radius_md: "2px",
        radius_lg: "4px",
        elevation_rule: "Sharp zero-radius architectural borders (#1A1A1A / #D4D4D4) and raw utilitarian contrast; zero decorative gradients.",
        component_idiom: "Live model input/output sandboxes, raw JSON/cURL tabs, monospace run latency and hardware counters.",
    },
    BrandDesignPreset {
        slug: "runway",
        name: "Runway",
        category: "creative-media",
        mood: "Cinema-grade dark gallery canvas letting full-bleed motion media and editorial typography command attention",
        ground: "#09090B",
        surface: "#141417",
        border: "#27272A",
        ink: "#FAFAFA",
        ink_muted: "#A1A1AA",
        accent: "#FAFAFA",
        accent_ink: "#09090B",
        font_display: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_sans: "Inter, ui-sans-serif, system-ui, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "8px",
        radius_lg: "12px",
        elevation_rule: "Quiet cinema-black ground so visual frames pop without competing chrome or colorful widgets.",
        component_idiom: "Edge-to-edge media timelines, minimal translucent HUD controls, stark editorial captions.",
    },
    BrandDesignPreset {
        slug: "airbnb",
        name: "Airbnb",
        category: "consumer-marketplace",
        mood: "Warm human-centered daylight hospitality with photography-first cards, generous tap targets, and signature coral accent",
        ground: "#FFFFFF",
        surface: "#F7F7F7",
        border: "#DDDDDD",
        ink: "#222222",
        ink_muted: "#5E5E5E",
        accent: "#D90B38",
        accent_ink: "#FFFFFF",
        font_display: "Plus Jakarta Sans, Inter, ui-sans-serif, sans-serif",
        font_sans: "Plus Jakarta Sans, Inter, ui-sans-serif, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "8px",
        radius_md: "12px",
        radius_lg: "20px",
        elevation_rule: "Clean daylight canvas with soft tactile pill controls (0 2px 8px rgba(0,0,0,0.08)) and uniform 4:3 photography grids.",
        component_idiom: "Pill search bars, clean filter chips, photography-led listing grids with concise price/rating metadata.",
    },
    BrandDesignPreset {
        slug: "spotify",
        name: "Spotify",
        category: "consumer-media",
        mood: "High-energy dark entertainment canvas with bold geometric display type, rounded cover grids, and vivid green playback signals",
        ground: "#121212",
        surface: "#181818",
        border: "#2A2A2A",
        ink: "#FFFFFF",
        ink_muted: "#B3B3B3",
        accent: "#1DB954",
        accent_ink: "#000000",
        font_display: "Plus Jakarta Sans, Inter, ui-sans-serif, sans-serif",
        font_sans: "Plus Jakarta Sans, Inter, ui-sans-serif, sans-serif",
        font_mono: "JetBrains Mono, ui-monospace, monospace",
        radius_sm: "4px",
        radius_md: "8px",
        radius_lg: "9999px",
        elevation_rule: "Dark matte base (#121212) with subtle surface hover elevation (#181818 -> #282828) and pill primary controls.",
        component_idiom: "Sticky playback/control bar, square artwork cards with hover action triggers, crisp filter pills.",
    },
];

/// Parses `#RGB` or `#RRGGBB` into `(r, g, b)` without regexes or panics.
#[must_use]
pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    let bytes = clean.as_bytes();
    match bytes.len() {
        3 => {
            let r = hex_nibble(bytes[0])?;
            let g = hex_nibble(bytes[1])?;
            let b = hex_nibble(bytes[2])?;
            Some(((r << 4) | r, (g << 4) | g, (b << 4) | b))
        }
        6 => {
            let r = (hex_nibble(bytes[0])? << 4) | hex_nibble(bytes[1])?;
            let g = (hex_nibble(bytes[2])? << 4) | hex_nibble(bytes[3])?;
            let b = (hex_nibble(bytes[4])? << 4) | hex_nibble(bytes[5])?;
            Some((r, g, b))
        }
        _ => None,
    }
}

#[inline]
const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Computes exact WCAG 2.1 relative luminance in `[0.0, 1.0]` using sRGB linearization.
#[must_use]
pub fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    let lin = |channel: u8| -> f64 {
        let s = f64::from(channel) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// Computes the WCAG 2.1 contrast ratio (`1.0..=21.0`) between two hex colors.
#[must_use]
pub fn wcag_contrast_ratio(fg_hex: &str, bg_hex: &str) -> Option<f64> {
    let (fr, fg, fb) = parse_hex_rgb(fg_hex)?;
    let (br, bg, bb) = parse_hex_rgb(bg_hex)?;
    let l1 = relative_luminance(fr, fg, fb);
    let l2 = relative_luminance(br, bg, bb);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Some((hi + 0.05) / (lo + 0.05))
}

/// Classifies a contrast ratio into WCAG 2.1 compliance tiers.
#[must_use]
pub fn classify_wcag(ratio: f64) -> WcagLevel {
    if ratio >= 7.0 {
        WcagLevel::Aaa
    } else if ratio >= 4.5 {
        WcagLevel::AaNormal
    } else if ratio >= 3.0 {
        WcagLevel::AaLarge
    } else {
        WcagLevel::Fail
    }
}

/// Evaluates foreground/background contrast and, if below `target_ratio` (default 4.5),
/// computes the nearest lightness-adjusted compliant hex color via binary search toward white or black.
#[must_use]
pub fn check_wcag_contrast(fg_hex: &str, bg_hex: &str) -> Option<WcagContrastReport> {
    let ratio = wcag_contrast_ratio(fg_hex, bg_hex)?;
    let level = classify_wcag(ratio);
    let suggested_fg = if level.passes_normal_text() {
        None
    } else {
        suggest_compliant_hex(fg_hex, bg_hex, 4.5)
    };
    Some(WcagContrastReport {
        fg_hex: normalize_hex(fg_hex)?,
        bg_hex: normalize_hex(bg_hex)?,
        ratio: (ratio * 100.0).round() / 100.0,
        level,
        suggested_fg,
    })
}

fn normalize_hex(hex: &str) -> Option<String> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    Some(format!("#{r:02X}{g:02X}{b:02X}"))
}

/// Finds the closest lightness-shifted foreground hex meeting `min_ratio` against `bg_hex`.
#[must_use]
pub fn suggest_compliant_hex(fg_hex: &str, bg_hex: &str, min_ratio: f64) -> Option<String> {
    let (fr, fg, fb) = parse_hex_rgb(fg_hex)?;
    let (br, bg, bb) = parse_hex_rgb(bg_hex)?;
    let bg_lum = relative_luminance(br, bg, bb);

    // Move toward white on dark backgrounds, or toward black on light backgrounds
    let target: (f64, f64, f64) = if bg_lum < 0.179 {
        (255.0, 255.0, 255.0)
    } else {
        (0.0, 0.0, 0.0)
    };

    let blend = |t: f64| -> (u8, u8, u8) {
        let r = (f64::from(fr) + (target.0 - f64::from(fr)) * t)
            .round()
            .clamp(0.0, 255.0) as u8;
        let g = (f64::from(fg) + (target.1 - f64::from(fg)) * t)
            .round()
            .clamp(0.0, 255.0) as u8;
        let b = (f64::from(fb) + (target.2 - f64::from(fb)) * t)
            .round()
            .clamp(0.0, 255.0) as u8;
        (r, g, b)
    };

    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    let mut best: Option<(u8, u8, u8)> = None;
    for _ in 0..16 {
        let mid = (lo + hi) * 0.5;
        let (r, g, b) = blend(mid);
        let l = relative_luminance(r, g, b);
        let (hi_l, lo_l) = if l >= bg_lum {
            (l, bg_lum)
        } else {
            (bg_lum, l)
        };
        let ratio = (hi_l + 0.05) / (lo_l + 0.05);
        if ratio >= min_ratio {
            best = Some((r, g, b));
            hi = mid;
        } else {
            lo = mid;
        }
    }
    best.map(|(r, g, b)| format!("#{r:02X}{g:02X}{b:02X}"))
}

/// Finds an embedded brand preset by exact slug, normalized alias, or name substring.
#[must_use]
pub fn find_brand_preset(query: &str) -> Option<&'static BrandDesignPreset> {
    let clean = query
        .trim()
        .to_ascii_lowercase()
        .trim_end_matches(".app")
        .trim_end_matches(".com")
        .to_string();
    BRAND_DESIGN_PRESETS
        .iter()
        .find(|p| p.slug == clean || p.name.eq_ignore_ascii_case(&clean))
        .or_else(|| {
            BRAND_DESIGN_PRESETS.iter().find(|p| {
                p.slug.contains(&clean)
                    || p.name.to_ascii_lowercase().contains(&clean)
                    || p.category.contains(&clean)
            })
        })
}

/// Searches embedded presets by keyword across slug, name, category, and mood.
#[must_use]
pub fn search_brand_presets(query: Option<&str>) -> Vec<&'static BrandDesignPreset> {
    let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) else {
        return BRAND_DESIGN_PRESETS.iter().collect();
    };
    let terms: Vec<String> = q
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|t| t.len() >= 2)
        .map(str::to_string)
        .collect();
    if terms.is_empty() {
        return BRAND_DESIGN_PRESETS.iter().collect();
    }
    BRAND_DESIGN_PRESETS
        .iter()
        .filter(|p| {
            let hay = format!(
                "{} {} {} {}",
                p.slug,
                p.name.to_ascii_lowercase(),
                p.category,
                p.mood.to_ascii_lowercase()
            );
            terms.iter().any(|t| hay.contains(t.as_str()))
        })
        .collect()
}

/// Renders a complete 9-section Google Stitch / `VoltAgent/awesome-design-md` `DESIGN.md`
/// with structured YAML frontmatter tokens and verified WCAG 2.1 contrast ratios.
#[must_use]
pub fn render_brand_design_md(p: &BrandDesignPreset) -> String {
    let ink_ratio = wcag_contrast_ratio(p.ink, p.ground).unwrap_or(0.0);
    let muted_ratio = wcag_contrast_ratio(p.ink_muted, p.ground).unwrap_or(0.0);
    let accent_ratio = wcag_contrast_ratio(p.accent_ink, p.accent).unwrap_or(0.0);

    format!(
        "---\n\
name: \"{name}\"\n\
slug: \"{slug}\"\n\
description: \"{mood}\"\n\
colors:\n\
  ground: \"{ground}\"\n\
  surface: \"{surface}\"\n\
  border: \"{border}\"\n\
  ink: \"{ink}\"\n\
  ink_muted: \"{ink_muted}\"\n\
  accent: \"{accent}\"\n\
  accent_ink: \"{accent_ink}\"\n\
typography:\n\
  display: \"{font_display}\"\n\
  sans: \"{font_sans}\"\n\
  mono: \"{font_mono}\"\n\
rounded:\n\
  sm: \"{r_sm}\"\n\
  md: \"{r_md}\"\n\
  lg: \"{r_lg}\"\n\
---\n\n\
# Design System Specification: {name} (`DESIGN.md`)\n\n\
> Generated natively via `minicode` (`VoltAgent/awesome-design-md` & Google Stitch 9-Section Standard).\n\n\
## 1. Visual Theme & Atmosphere\n\
{mood}.\n\n\
## 2. Color Palette & Roles (WCAG 2.1 Verified)\n\
| Token | Hex | Role | Contrast |\n\
| --- | --- | --- | --- |\n\
| `--bg` | `{ground}` | Primary canvas ground (85% visual share) | Base |\n\
| `--surface` | `{surface}` | Elevated cards, drawers, and panels (10% share) | Surface |\n\
| `--border` | `{border}` | Hairline `1px solid` structural dividers | Border |\n\
| `--ink` | `{ink}` | Primary headings and body copy | `{ink_ratio:.2}:1` ({ink_lvl}) |\n\
| `--ink-muted` | `{ink_muted}` | Secondary metadata, labels, and captions | `{muted_ratio:.2}:1` ({muted_lvl}) |\n\
| `--accent` | `{accent}` | Primary CTA, active indicators, focus rings (<= 5% share) | Accent |\n\
| `--accent-ink` | `{accent_ink}` | Text/icons rendered on `--accent` | `{accent_ratio:.2}:1` ({accent_lvl}) |\n\n\
## 3. Typography Rules\n\
- **Display**: `{font_display}` — Hero `<h1>` `clamp(2.25rem, 4.6vw, 4.25rem)`, `line-height: 1.04`, `letter-spacing: -0.03em`, max 2 lines (`<= 10` words).\n\
- **Body**: `{font_sans}` — `1rem` (`16px`) on pages or `0.875rem` (`14px`) in dense app screens, `line-height: 1.55–1.65`, prose measure `55ch–65ch`.\n\
- **Monospace & Numerals**: `{font_mono}` with `font-variant-numeric: tabular-nums` on every KPI, price, latency, timestamp, and numeric table column.\n\n\
## 4. Component Stylings\n\
{idiom}\n\n\
## 5. Layout Principles\n\
- Enforce symmetric outer horizontal margins (`px-6 md:px-12`) and an 8px spacing rhythm (`8/16/24/32/48/64px`).\n\
- Keep sibling grid cards equal height (`h-full flex flex-col justify-between`) with zero lopsided horizontal voids (`< 42%`).\n\
- Include one live interactive `data-ui=\"true\"` product fragment on marketing/landing pages.\n\n\
## 6. Depth & Elevation\n\
{elevation}\n\
- Radii ladder: `--radius-sm: {r_sm}`, `--radius-md: {r_md}`, `--radius-lg: {r_lg}` (keep inner radii concentric: `inner = outer - padding`).\n\n\
## 7. Do's and Don'ts (Anti-Slop Contract)\n\
- **Do**: Reference semantic CSS variables (`var(--bg)`, `var(--ink)`, `var(--accent)`) everywhere instead of scattering hardcoded hex colors.\n\
- **Do**: Verify rendered desktop (`1440px`), tablet (`768px`), and mobile (`390px`) layout plus `design_audit(action=\"gate\")` before shipping.\n\
- **Don't**: Use `bg-clip-text` gradient headings, unrequested AI-purple gradients, `Lorem ipsum`, stock buzzwords, `01/02/03` decorative badges, or `transition-all`.\n\n\
## 8. Responsive Behavior\n\
- Mobile (`390px`): single-column flow, `>= 16px` horizontal viewport padding, `>= 44x44px` touch targets, zero horizontal overflow.\n\
- Tablet (`768px`): collapse side rails into clean drawers; preserve 2-column balanced grids.\n\
- Desktop (`1440px`): max content width `1200px–1320px` centered cleanly.\n\n\
## 9. Agent Prompt Guide & CSS Tokens\n\
```css\n\
{tokens}\n\
```\n",
        name = p.name,
        slug = p.slug,
        mood = p.mood,
        ground = p.ground,
        surface = p.surface,
        border = p.border,
        ink = p.ink,
        ink_muted = p.ink_muted,
        accent = p.accent,
        accent_ink = p.accent_ink,
        font_display = p.font_display,
        font_sans = p.font_sans,
        font_mono = p.font_mono,
        r_sm = p.radius_sm,
        r_md = p.radius_md,
        r_lg = p.radius_lg,
        ink_ratio = ink_ratio,
        ink_lvl = classify_wcag(ink_ratio).label(),
        muted_ratio = muted_ratio,
        muted_lvl = classify_wcag(muted_ratio).label(),
        accent_ratio = accent_ratio,
        accent_lvl = classify_wcag(accent_ratio).label(),
        idiom = p.component_idiom,
        elevation = p.elevation_rule,
        tokens = render_brand_css_tokens(p),
    )
}

/// Emits drop-in Tailwind v4 `@theme` and CSS `:root` variables for a brand preset.
#[must_use]
pub fn render_brand_css_tokens(p: &BrandDesignPreset) -> String {
    format!(
        ":root {{\n\
  --bg: {ground};\n\
  --surface: {surface};\n\
  --border: {border};\n\
  --ink: {ink};\n\
  --ink-muted: {ink_muted};\n\
  --accent: {accent};\n\
  --accent-ink: {accent_ink};\n\
  --font-display: {font_display};\n\
  --font-sans: {font_sans};\n\
  --font-mono: {font_mono};\n\
  --radius-sm: {r_sm};\n\
  --radius-md: {r_md};\n\
  --radius-lg: {r_lg};\n\
}}\n\n\
@theme {{\n\
  --color-ground: {ground};\n\
  --color-surface: {surface};\n\
  --color-border: {border};\n\
  --color-ink: {ink};\n\
  --color-ink-muted: {ink_muted};\n\
  --color-accent: {accent};\n\
  --color-accent-ink: {accent_ink};\n\
}}",
        ground = p.ground,
        surface = p.surface,
        border = p.border,
        ink = p.ink,
        ink_muted = p.ink_muted,
        accent = p.accent,
        accent_ink = p.accent_ink,
        font_display = p.font_display,
        font_sans = p.font_sans,
        font_mono = p.font_mono,
        r_sm = p.radius_sm,
        r_md = p.radius_md,
        r_lg = p.radius_lg,
    )
}

/// Extracted tokens from an existing workspace's `DESIGN.md` (or `minikit_docs/core/design.md`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedDesignMdTokens {
    pub source_path: Option<String>,
    pub palette_hexes: BTreeSet<String>,
    pub ground_hex: Option<String>,
    pub ink_hex: Option<String>,
    pub ink_muted_hex: Option<String>,
    pub accent_hex: Option<String>,
    pub accent_ink_hex: Option<String>,
}

/// Parses declared hex colors and key roles from `DESIGN.md` / `minikit_docs/core/design.md`.
#[must_use]
pub fn parse_workspace_design_md(workspace_root: &Path) -> ParsedDesignMdTokens {
    let candidates = [
        workspace_root.join("DESIGN.md"),
        workspace_root.join("design.md"),
        workspace_root.join("minikit_docs/core/design.md"),
    ];
    let Some((path, raw)) = candidates
        .into_iter()
        .find_map(|p| std::fs::read_to_string(&p).ok().map(|text| (p, text)))
    else {
        return ParsedDesignMdTokens::default();
    };

    let rel = path
        .strip_prefix(workspace_root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");

    let mut out = ParsedDesignMdTokens {
        source_path: Some(rel),
        ..Default::default()
    };

    for line in raw.lines() {
        let lower = line.to_ascii_lowercase();
        let hexes = extract_hex_colors_in_line(line);
        for h in &hexes {
            out.palette_hexes.insert(h.clone());
        }
        let Some(first_hex) = hexes.first() else {
            continue;
        };
        if out.ground_hex.is_none()
            && (lower.contains("ground:") || lower.contains("canvas:") || lower.contains("--bg:"))
        {
            out.ground_hex = Some(first_hex.clone());
        } else if out.ink_muted_hex.is_none()
            && (lower.contains("ink_muted:")
                || lower.contains("--ink-muted:")
                || lower.contains("muted:"))
        {
            out.ink_muted_hex = Some(first_hex.clone());
        } else if out.ink_hex.is_none()
            && (lower.contains("ink:") || lower.contains("--ink:") || lower.contains("--text:"))
        {
            out.ink_hex = Some(first_hex.clone());
        } else if out.accent_ink_hex.is_none()
            && (lower.contains("accent_ink:") || lower.contains("--accent-ink:"))
        {
            out.accent_ink_hex = Some(first_hex.clone());
        } else if out.accent_hex.is_none()
            && (lower.contains("accent:")
                || lower.contains("primary:")
                || lower.contains("--accent:"))
        {
            out.accent_hex = Some(first_hex.clone());
        }
    }

    out
}

/// Pure lexical scanner extracting normalized `#RRGGBB` hex literals from a single line (zero regex).
#[must_use]
pub fn extract_hex_colors_in_line(line: &str) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut results = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_hexdigit() {
                end += 1;
            }
            let len = end - start;
            let boundary_ok =
                end == bytes.len() || !bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_';
            if boundary_ok && (len == 3 || len == 6) {
                if let Some(norm) = normalize_hex(&line[i..end]) {
                    results.push(norm);
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    results
}

/// Summary of extracted visual tokens across workspace UI source files (`Impeccable extract`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedWorkspaceTokens {
    pub files_scanned: usize,
    pub hex_counts: BTreeMap<String, usize>,
    pub css_variables: BTreeSet<String>,
    pub font_families: BTreeSet<String>,
    pub design_md_path: Option<String>,
    pub undocumented_hexes: Vec<String>,
}

/// Walks workspace UI/CSS files via `ignore::WalkBuilder` and inventories colors, CSS variables,
/// font families, and hex colors missing from `DESIGN.md`.
#[must_use]
pub fn extract_workspace_design_tokens(workspace_root: &Path) -> ExtractedWorkspaceTokens {
    let design_md = parse_workspace_design_md(workspace_root);
    let mut hex_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut css_variables: BTreeSet<String> = BTreeSet::new();
    let mut font_families: BTreeSet<String> = BTreeSet::new();
    let mut files_scanned = 0usize;

    let walker = ignore::WalkBuilder::new(workspace_root)
        .hidden(true)
        .git_ignore(true)
        .max_depth(Some(8))
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if !crate::blocks::taste::is_ui_source_file(&rel) {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        files_scanned += 1;
        for line in content.lines() {
            for hex in extract_hex_colors_in_line(line) {
                *hex_counts.entry(hex).or_insert(0) += 1;
            }
            // Extract declared CSS custom properties (`--foo-bar:`)
            if let Some(idx) = line.find("--") {
                let rest = &line[idx..];
                if let Some((var_name, _)) = rest.split_once(':') {
                    let clean = var_name.trim();
                    if clean.len() >= 3
                        && clean
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                    {
                        css_variables.insert(clean.to_string());
                    }
                }
            }
            // Extract `font-family:` values
            let lower = line.to_ascii_lowercase();
            if let Some(pos) = lower.find("font-family:") {
                let raw_val = &line[pos + "font-family:".len()..];
                let val = raw_val
                    .split([';', '}'])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !val.is_empty() && val.len() <= 120 {
                    font_families.insert(val);
                }
            }
        }
    }

    let undocumented_hexes: Vec<String> = if design_md.palette_hexes.is_empty() {
        Vec::new()
    } else {
        hex_counts
            .keys()
            .filter(|h| !design_md.palette_hexes.contains(*h))
            .cloned()
            .collect()
    };

    ExtractedWorkspaceTokens {
        files_scanned,
        hex_counts,
        css_variables,
        font_families,
        design_md_path: design_md.source_path,
        undocumented_hexes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wcag_contrast_math_and_compliant_suggestion() {
        // Pure black on pure white == 21:1 AAA
        let bw = check_wcag_contrast("#000000", "#FFFFFF").expect("bw");
        assert!((bw.ratio - 21.0).abs() < 0.05);
        assert_eq!(bw.level, WcagLevel::Aaa);
        assert!(bw.suggested_fg.is_none());

        // Low-contrast gray on white fails and yields an AA-compliant suggestion
        let bad = check_wcag_contrast("#CCCCCC", "#FFFFFF").expect("bad");
        assert_eq!(bad.level, WcagLevel::Fail);
        let fix = bad.suggested_fg.expect("suggested compliant hex");
        let fixed_ratio = wcag_contrast_ratio(&fix, "#FFFFFF").expect("fixed");
        assert!(
            fixed_ratio >= 4.5,
            "Suggested color {fix} must meet WCAG AA >= 4.5, got {fixed_ratio}"
        );
    }

    #[test]
    fn test_all_18_brand_presets_meet_wcag_aa_primary_ink_and_render_9_sections() {
        assert_eq!(BRAND_DESIGN_PRESETS.len(), 18);
        for p in BRAND_DESIGN_PRESETS {
            let ink_ratio = wcag_contrast_ratio(p.ink, p.ground)
                .unwrap_or_else(|| panic!("invalid hex in preset {}", p.slug));
            assert!(
                ink_ratio >= 7.0,
                "Preset '{}' primary ink contrast should be AAA (>= 7.0), got {:.2}",
                p.slug,
                ink_ratio
            );
            let muted_ratio = wcag_contrast_ratio(p.ink_muted, p.ground)
                .unwrap_or_else(|| panic!("invalid muted hex in preset {}", p.slug));
            assert!(
                muted_ratio >= 4.5,
                "Preset '{}' muted ink contrast must meet AA (>= 4.5), got {:.2}",
                p.slug,
                muted_ratio
            );
            let accent_ratio = wcag_contrast_ratio(p.accent_ink, p.accent)
                .unwrap_or_else(|| panic!("invalid accent hex in preset {}", p.slug));
            assert!(
                accent_ratio >= 4.5,
                "Preset '{}' accent ink contrast must meet AA (>= 4.5), got {:.2}",
                p.slug,
                accent_ratio
            );

            let md = render_brand_design_md(p);
            assert!(md.contains("## 1. Visual Theme & Atmosphere"));
            assert!(md.contains("## 9. Agent Prompt Guide & CSS Tokens"));
            assert!(md.contains("@theme {"));
        }

        assert_eq!(find_brand_preset("linear.app").unwrap().slug, "linear");
        assert_eq!(find_brand_preset("cal.com").unwrap().slug, "cal");
    }

    #[test]
    fn test_extract_workspace_design_tokens_detects_undocumented_hexes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let linear = find_brand_preset("linear").expect("linear");
        std::fs::write(dir.path().join("DESIGN.md"), render_brand_design_md(linear)).unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(
            dir.path().join("src/App.css"),
            ":root { --card-bg: #111317; --rogue: #FF00AA; }\nbody { font-family: Inter, sans-serif; }\n",
        )
        .unwrap();

        let extracted = extract_workspace_design_tokens(dir.path());
        assert_eq!(extracted.files_scanned, 1);
        assert!(extracted.css_variables.contains("--card-bg"));
        assert!(extracted.hex_counts.contains_key("#111317"));
        assert!(extracted
            .undocumented_hexes
            .contains(&"#FF00AA".to_string()));
        assert!(!extracted
            .undocumented_hexes
            .contains(&"#111317".to_string()));
    }
}
