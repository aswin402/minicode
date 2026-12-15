//! Native UI Taste, Combinatorial Art Direction Dealer & Anti-Slop Linter.
//!
//! Distills `leonxlnx/taste-skill` v2.1 into zero-dependency native Rust:
//! 1. **Surface Classification (`UiSurfaceKind`)**: Automatically distinguishes scrolled
//!    **Pages** (landing, marketing, portfolio, editorial) from worked-in **App Screens**
//!    (dashboards, analytics, admin consoles, workbenches, tools).
//! 2. **Combinatorial Art Direction Dealer (`deal_art_direction`)**: Deals concrete,
//!    non-generic art directions with paired typography scales, ground/ink/accent rules,
//!    section composition blueprints, and the "One Live Interactive Thing" mandate,
//!    persisted per workspace in `.minicode/taste_direction.json` with automatic rotation.
//! 3. **Static Source UI Anti-Slop Linter (`lint_ui_source`)**: Scans `.html`, `.css`,
//!    `.scss`, `.jsx`, `.tsx`, `.vue`, `.svelte`, and `.astro` files for banned and warned
//!    AI-slop tells (`lorem`, `placeholder-data`, `gradient-text`, `ai-purple`,
//!    `claude-palette`, `decorative-numbering`, `eyebrow-pill`, `stock-ai-copy`,
//!    `generic-cta`, `transition-all`).

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

static DIRECTION_ROTATION_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Distinguishes scrolled editorial/marketing Pages from worked-in product App Screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiSurfaceKind {
    /// Scrolled marketing, landing, portfolio, documentation, or showcase page.
    Page,
    /// Worked-in product interface: dashboard, admin console, workspace, analytics, or tool.
    AppScreen,
}

impl UiSurfaceKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Page => "Scrolled Page (Landing / Editorial / Showcase)",
            Self::AppScreen => "Worked-In App Screen (Dashboard / Workbench / Tool)",
        }
    }
}

/// Tunable 1–10 aesthetic control dials from `leonxlnx/taste-skill`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TasteDials {
    /// `DESIGN_VARIANCE` (`1..=10`): `1-3` symmetrical/predictable, `4-7` balanced editorial asymmetry, `8-10` experimental kinetic layout.
    pub design_variance: u8,
    /// `MOTION_INTENSITY` (`1..=10`): `1-3` crisp micro-hovers only, `4-6` calm spring/entrance polish, `7-10` choreographed scroll/physics motion.
    pub motion_intensity: u8,
    /// `VISUAL_DENSITY` (`1..=10`): `1-3` gallery whitespace, `4-6` balanced SaaS rhythm, `7-10` high-density operational cockpit/tabular workbench.
    pub visual_density: u8,
}

impl Default for TasteDials {
    fn default() -> Self {
        Self {
            design_variance: 6,
            motion_intensity: 5,
            visual_density: 5,
        }
    }
}

impl TasteDials {
    /// Derives default dials calibrated from surface kind & optional trade/industry cue.
    #[must_use]
    pub fn calibrated(
        surface: UiSurfaceKind,
        trade_note: Option<&str>,
        variance: Option<u8>,
        motion: Option<u8>,
        density: Option<u8>,
    ) -> Self {
        let mut base = match surface {
            UiSurfaceKind::Page => Self {
                design_variance: 7,
                motion_intensity: 6,
                visual_density: 4,
            },
            UiSurfaceKind::AppScreen => Self {
                design_variance: 3,
                motion_intensity: 3,
                visual_density: 8,
            },
        };
        if let Some(note) = trade_note {
            if note.starts_with("Fintech") || note.starts_with("Healthcare") {
                base.design_variance = base.design_variance.min(4);
                base.motion_intensity = base.motion_intensity.min(4);
            } else if note.starts_with("Creative") {
                base.design_variance = base.design_variance.max(8);
                base.motion_intensity = base.motion_intensity.max(7);
            } else if note.starts_with("Editorial") {
                base.motion_intensity = base.motion_intensity.min(4);
                base.visual_density = base.visual_density.min(5);
            }
        }
        Self {
            design_variance: variance.unwrap_or(base.design_variance).clamp(1, 10),
            motion_intensity: motion.unwrap_or(base.motion_intensity).clamp(1, 10),
            visual_density: density.unwrap_or(base.visual_density).clamp(1, 10),
        }
    }

    /// Formats deterministic numerical constraints derived from the 3 dials.
    #[must_use]
    pub fn format_summary(self) -> String {
        let layout_rule = match self.design_variance {
            1..=3 => "symmetric grid & predictable navigation rhythm",
            4..=7 => "intentional asymmetric 5/7 or 8/4 splits with balanced negative space",
            _ => "expressive editorial / bento asymmetry anchored by strict outer margin symmetry",
        };
        let motion_rule = match self.motion_intensity {
            1..=3 => "subtle 140–200ms hover/focus transitions only (zero scroll choreography)",
            4..=6 => "restrained GPU entrances + tactile springs (`design_motion`) honoring reduced-motion",
            _ => "choreographed scroll/spring sequences (`design_motion` / GSAP / Motion) strictly on transform/opacity",
        };
        let density_rule = match self.visual_density {
            1..=3 => "generous editorial breathing room (`>= 96px` section rhythm, spacious padding)",
            4..=6 => "balanced SaaS spacing (`64–88px` bands, `20–24px` card padding)",
            _ => "high-density tabular workbench (`12–16px` gutters, compact headers, `tabular-nums`)",
        };
        format!(
            "DESIGN_VARIANCE={}/10 ({layout_rule}) | MOTION_INTENSITY={}/10 ({motion_rule}) | VISUAL_DENSITY={}/10 ({density_rule})",
            self.design_variance, self.motion_intensity, self.visual_density
        )
    }
}

/// A concrete, non-generic art direction brief dealt automatically for UI work.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtDirectionBrief {
    pub id: String,
    pub name: String,
    pub surface_kind: UiSurfaceKind,
    #[serde(default)]
    pub dials: TasteDials,
    pub thesis: String,
    pub typography_scale: String,
    pub surface_and_color: String,
    pub layout_blueprint: String,
    pub live_interactive_signature: String,
}

/// Static template for curated art directions.
struct DirectionTemplate {
    id: &'static str,
    name: &'static str,
    surface_kind: UiSurfaceKind,
    thesis: &'static str,
    typography_scale: &'static str,
    surface_and_color: &'static str,
    layout_blueprint: &'static str,
    live_interactive_signature: &'static str,
}

const PAGE_DIRECTIONS: &[DirectionTemplate] = &[
    DirectionTemplate {
        id: "live_interface_hero",
        name: "Live Interface Crop & Technical Ledger",
        surface_kind: UiSurfaceKind::Page,
        thesis: "Lead with a crisp 2-line statement of what the product does, anchored immediately by a live, interactive `data-ui` product fragment with real domain data.",
        typography_scale: "Hero H1: `clamp(2.4rem, 4.8vw, 4.2rem)`, line-height `1.04`, tracking `-0.03em`, max 2 lines (<= 10 words). Section H2: `clamp(1.6rem, 2.8vw, 2.4rem)`. Technical readouts in `ui-monospace` with `tabular-nums`.",
        surface_and_color: "85% quiet primary ground + 10% elevated surface (`1px solid` hairline border at 8-12% ink opacity) + <= 5% single high-signal accent hue on primary CTA and active states.",
        layout_blueprint: "1) Top bar (`height: 60px`, brand + 3 nav links + 1 CTA) -> 2) Split or stacked Hero (2-line H1 + 1-sentence subcopy + primary action + live `data-ui` console/preview) -> 3) Asymmetric 2-column capability ledger -> 4) Interactive specification/comparison table -> 5) Focused closing action.",
        live_interactive_signature: "Include ONE live interactive product fragment (`data-ui=\"true\"`) in the hero or primary section (e.g., interactive command/pipeline runner, live latency/pricing calculator, or switchable real-data inspector) with numbers that genuinely add up.",
    },
    DirectionTemplate {
        id: "swiss_spec_sheet",
        name: "Swiss Technical Spec Sheet & Hairline Grid",
        surface_kind: UiSurfaceKind::Page,
        thesis: "Treat the page like a precision engineering datasheet: exposed `1px` structural grid hairlines, monospace coordinates, zero decorative pills, and tangible interactive benchmarks.",
        typography_scale: "Hero H1: `clamp(2.5rem, 5.2vw, 4.5rem)`, line-height `1.0`, tracking `-0.035em`, max 2 lines. Labels & metrics: `0.78rem` uppercase monospace (`letter-spacing: 0.06em`, `font-variant-numeric: tabular-nums`).",
        surface_and_color: "High-contrast architectural ground (either deep carbon `#0B0C10` with `#F3F4F6` ink, or archival paper `#F6F5F0` with `#121316` ink) and a single international-orange, emerald, or cobalt technical accent.",
        layout_blueprint: "1) Exposed hairline header grid -> 2) Full-frame asymmetric Hero cell (60% headline + action, 40% live telemetry/spec readout) -> 3) 3-column architectural matrix with shared borders (no floating card shadows) -> 4) Live interactive benchmark/configurator -> 5) Minimal colophon footer.",
        live_interactive_signature: "Embed a live interactive configurator, benchmark slider, or toggleable architecture matrix where switching modes updates real computed metrics in `tabular-nums`.",
    },
    DirectionTemplate {
        id: "monumental_editorial",
        name: "Name as Monument & Editorial Split",
        surface_kind: UiSurfaceKind::Page,
        thesis: "Contrast monumental display typography with quiet, generous negative space and one tactile interactive showcase — vary section rhythms openly across full-bleed bands, borderless editorial splits, and crisp typographic ledgers instead of boxing every section in identical cards.",
        typography_scale: "Display H1: `clamp(3.0rem, 6.8vw, 5.8rem)`, line-height `0.96`, tracking `-0.04em`, max 2 lines. Choose a characterful display + body pairing (`Instrument Serif` / `Fraunces` / `Bricolage Grotesque` / `Syne` + `Geist` / `IBM Plex Sans` / `DM Sans`) — never default to `Space Grotesk` + `Inter`. Body copy constrained to `55ch-65ch` measure at `1.05rem` (`line-height: 1.65`).",
        surface_and_color: "Warm stone/alabaster or deep obsidian ground with solid opaque fixed headers (`>= 95%`), zero stock dark-grid+glow overlays, zero gradient text, solid high-contrast ink, and one restrained editorial accent.",
        layout_blueprint: "1) Minimal opaque header -> 2) Monumental 2-line title + concise lead paragraph + primary CTA on left, live interactive artifact on right -> 3) Alternating borderless 5/7 and 7/5 editorial feature bands (at most 1-2 bordered card containers across the whole page, never uniform boxed grids) -> 4) Typographic ledger / real proof band -> 5) Closing CTA.",
        live_interactive_signature: "Provide an interactive live preview switcher, interactive workflow stepper, or live filterable showcase with authentic domain content and intentional GPU motion choreography (`design_motion` / `motion` / `gsap`).",
    },
    DirectionTemplate {
        id: "kinetic_bento_workbench",
        name: "Asymmetric Bento Workbench & Live Micro-Tool",
        surface_kind: UiSurfaceKind::Page,
        thesis: "Organize capabilities into an asymmetric multi-span bento grid where every cell shows a real interface state or interactive control rather than stock marketing prose.",
        typography_scale: "Hero H1: `clamp(2.3rem, 4.5vw, 3.8rem)`, line-height `1.06`, tracking `-0.03em`, max 2 lines. Card titles `1.125rem` (`font-weight: 600`), body `0.925rem`.",
        surface_and_color: "Layered surface hierarchy (`--bg`, `--surface-1`, `--surface-2`) with crisp `1px` borders, equal outer viewport margins, and equal row heights across sibling cells.",
        layout_blueprint: "1) Compact top nav -> 2) Focused 2-line Hero + immediate action bar -> 3) Asymmetric 12-column Bento Grid (8-col live interactive workbench cell + 4-col telemetry cell; followed by 4-col + 8-col cells with matched bottom edges) -> 4) Interactive FAQ / spec accordion -> 5) Footer.",
        live_interactive_signature: "Make the primary 8-column bento cell a live interactive micro-tool (live search/filter, interactive code/state sandbox, or real-time estimator).",
    },
];

const APP_DIRECTIONS: &[DirectionTemplate] = &[
    DirectionTemplate {
        id: "quiet_linear_panels",
        name: "Quiet Linear Panels & Tabular Precision",
        surface_kind: UiSurfaceKind::AppScreen,
        thesis: "A worked-in workspace prioritizes information density, scannable alignment, keyboard speed, and quiet chrome over marketing decoration.",
        typography_scale: "Page/View title: `1.125rem-1.25rem` (`font-weight: 600`). Table & panel body: `0.8125rem-0.875rem` (`13px-14px`). All numeric columns, timestamps, deltas, and IDs MUST use `font-variant-numeric: tabular-nums`.",
        surface_and_color: "Whisper-quiet `1px` structural borders, maximum 3 data points per summary card, status dots (`6px` circle) instead of oversized glowing badges, and semantic status colors reserved strictly for real alerts.",
        layout_blueprint: "1) Compact navigation rail (`200px-240px` desktop, collapsible drawer on `<768px`) -> 2) Utility header bar (breadcrumb/view title + live search/filter input + primary action) -> 3) 3-4 compact KPI strip cells (equal height, `tabular-nums`) -> 4) Primary interactive data table or split master-detail view with right-aligned numeric columns.",
        live_interactive_signature: "Wire real interactive state: working search/status filter, sortable table columns, selectable rows with a live detail/inspector pane, and functional create/edit action state.",
    },
    DirectionTemplate {
        id: "dense_telemetry_console",
        name: "High-Density Telemetry & Split Inspector Console",
        surface_kind: UiSurfaceKind::AppScreen,
        thesis: "Engineered for operational clarity: zero marketing hero banners, instant scannability, monospace metric precision, and live filtering.",
        typography_scale: "Header title `1.15rem`, panel headers `0.75rem` uppercase tracked monospace, data rows `13px` sans + `12.5px` monospace with `tabular-nums`.",
        surface_and_color: "Deep slate/obsidian or crisp daylight neutral surface, hairline dividers, high-contrast primary readouts, and restrained single-hue active selection state.",
        layout_blueprint: "1) Top command & environment bar -> 2) Time-range & status filter toolbar -> 3) Primary 2-pane split (live chart/timeline + structured event/resource table with right-aligned numbers) -> 4) Contextual slide-over or side inspector for the selected item.",
        live_interactive_signature: "Include interactive time-window/status filtering, row selection that updates the live inspector panel, and consistent totals that match the visible rows.",
    },
    DirectionTemplate {
        id: "warm_paper_ledger",
        name: "Daylight Ledger & Structured Operations Table",
        surface_kind: UiSurfaceKind::AppScreen,
        thesis: "Calm daylight-first workspace with crisp ink hierarchy, scannable ledger tables, right-aligned figures, and zero visual clutter.",
        typography_scale: "View heading `1.25rem` (`font-weight: 600`), table cells `0.875rem`, numeric figures right-aligned with `tabular-nums`.",
        surface_and_color: "Warm paper ground (`#FAF8F5` or `#F8FAFC`), pure surface cards (`#FFFFFF`), `1px solid` slate borders (`#E4E4E7`), carbon ink (`#18181B`), and one decisive accent hue.",
        layout_blueprint: "1) Left sidebar or clean top module switcher -> 2) Summary ledger bar (3-4 metrics max, equal height) -> 3) Filterable & searchable ledger table with sticky header and right-aligned numeric columns -> 4) Detail modal or inline row expansion.",
        live_interactive_signature: "Provide live category/status tabs, instant search filtering across rows, and dynamic summary totals computed directly from the active filtered dataset.",
    },
];

/// Classifies whether the current workspace/task targets a scrolled **Page** or a worked-in **App Screen**.
pub fn detect_ui_surface_kind(workspace_root: &Path, prompt: &str) -> UiSurfaceKind {
    let lower = prompt.to_ascii_lowercase();

    let app_cues = [
        "dashboard",
        "admin",
        "analytics",
        "console",
        "workbench",
        "kanban",
        "crm",
        "erp",
        "backoffice",
        "telemetry",
        "data table",
        "settings panel",
        "control panel",
        "billing portal",
        "inventory system",
        "issue tracker",
    ];
    let page_cues = [
        "landing page",
        "marketing page",
        "marketing site",
        "portfolio",
        "home page",
        "homepage",
        "waitlist",
        "product page",
        "agency site",
        "blog",
        "editorial",
        "showcase",
        "hero section",
    ];

    let has_page_cue = page_cues.iter().any(|k| lower.contains(k));
    let has_app_cue = app_cues.iter().any(|k| lower.contains(k));

    if has_app_cue && !has_page_cue {
        return UiSurfaceKind::AppScreen;
    }
    if has_page_cue {
        return UiSurfaceKind::Page;
    }

    // Check workspace files for dashboard/admin route conventions if prompt didn't specify
    if workspace_root.join("src/pages/Dashboard.tsx").is_file()
        || workspace_root
            .join("src/components/Dashboard.tsx")
            .is_file()
        || workspace_root.join("src/app/dashboard").is_dir()
    {
        return UiSurfaceKind::AppScreen;
    }

    UiSurfaceKind::Page
}

/// Trade/industry-specific visual tone hints (`leonxlnx/taste-skill` trade tailoring).
const TRADE_HINTS: &[(&str, &[&str], &str)] = &[
    (
        "devtools",
        &["cli", "sdk", "api", "compiler", "rust", "developer", "infra", "cloud", "database", "agent", "terminal", "code"],
        "Developer / Infrastructure Trade: crisp monospace metadata, live terminal/code/diff interactive fragment, exposed 1px structural hairlines.",
    ),
    (
        "fintech",
        &["fintech", "bank", "payment", "ledger", "invoice", "billing", "trading", "finance", "treasury", "crypto", "wallet"],
        "Fintech / Ledger Trade: daylight clarity or high-trust navy slate, right-aligned tabular-nums currency figures, zero playful fluff.",
    ),
    (
        "editorial",
        &["blog", "editorial", "magazine", "publishing", "journal", "docs", "documentation", "wiki", "newsletter", "book"],
        "Editorial / Publishing Trade: 55ch–65ch reading measure, warm archival paper or stark monochrome ink, refined serif/sans typographic contrast.",
    ),
    (
        "creative",
        &["studio", "agency", "portfolio", "motion", "video", "cinema", "design", "photography", "architecture", "3d"],
        "Creative / Media Trade: cinema-quiet canvas letting full-bleed visuals or interactive motion demos dominate with minimal chrome.",
    ),
    (
        "hospitality",
        &["cafe", "coffee", "restaurant", "hotel", "travel", "booking", "bakery", "food", "wellness", "spa", "shop", "store"],
        "Hospitality / Craft Trade: warm natural neutrals, real licensed photography (use `design_system(action=\"find_photos\")`), generous breathing room.",
    ),
    (
        "healthcare",
        &["health", "clinic", "medical", "patient", "care", "biotech", "pharma", "diagnostics", "therapy"],
        "Healthcare / Clinical Trade: high-legibility AAA daylight contrast, calm teal/slate restraint, accessible >= 44px controls, clear trust hierarchy.",
    ),
];

/// Infers a matching trade/industry tailoring note from prompt cues or explicit trade override.
#[must_use]
pub fn detect_trade_tailoring(prompt: &str, forced_trade: Option<&str>) -> Option<&'static str> {
    if let Some(t) = forced_trade.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = t.to_ascii_lowercase();
        if let Some((_, _, note)) = TRADE_HINTS.iter().find(|(id, _, _)| *id == lower) {
            return Some(*note);
        }
    }
    let lower_prompt = prompt.to_ascii_lowercase();
    TRADE_HINTS
        .iter()
        .find(|(_, cues, _)| cues.iter().any(|c| lower_prompt.contains(*c)))
        .map(|(_, _, note)| *note)
}

/// Deals (or loads the persisted workspace) `ArtDirectionBrief` for the given workspace and prompt.
pub fn deal_art_direction(workspace_root: &Path, prompt: &str) -> ArtDirectionBrief {
    deal_art_direction_with_options(workspace_root, prompt, None, None, false)
}

/// Deals an `ArtDirectionBrief` with optional explicit surface kind, trade tailoring, or forced rotation.
pub fn deal_art_direction_with_options(
    workspace_root: &Path,
    prompt: &str,
    forced_surface: Option<UiSurfaceKind>,
    forced_trade: Option<&str>,
    rotate: bool,
) -> ArtDirectionBrief {
    deal_art_direction_with_dials(
        workspace_root,
        prompt,
        forced_surface,
        forced_trade,
        None,
        None,
        None,
        rotate,
    )
}

/// Deals an `ArtDirectionBrief` with full optional `taste-skill` numeric dials (`variance`, `motion`, `density` in `1..=10`).
#[allow(clippy::too_many_arguments)]
pub fn deal_art_direction_with_dials(
    workspace_root: &Path,
    prompt: &str,
    forced_surface: Option<UiSurfaceKind>,
    forced_trade: Option<&str>,
    variance: Option<u8>,
    motion: Option<u8>,
    density: Option<u8>,
    rotate: bool,
) -> ArtDirectionBrief {
    let surface_kind =
        forced_surface.unwrap_or_else(|| detect_ui_surface_kind(workspace_root, prompt));
    let persist_path = workspace_root.join(".minicode/taste_direction.json");
    let custom_dials = variance.is_some() || motion.is_some() || density.is_some();

    // Reuse persisted art direction for this workspace if surface kind matches and no rotation/dial override requested
    if !rotate && !custom_dials {
        if let Ok(raw) = std::fs::read_to_string(&persist_path) {
            if let Ok(existing) = serde_json::from_str::<ArtDirectionBrief>(&raw) {
                if existing.surface_kind == surface_kind {
                    return existing;
                }
            }
        }
    }

    let pool = match surface_kind {
        UiSurfaceKind::Page => PAGE_DIRECTIONS,
        UiSurfaceKind::AppScreen => APP_DIRECTIONS,
    };

    // Deterministic hash of workspace path + rotation counter so consecutive workspaces get fresh directions
    let ws_hash = workspace_root
        .to_string_lossy()
        .bytes()
        .fold(0usize, |acc, b| {
            acc.wrapping_mul(31).wrapping_add(b as usize)
        });
    let seq = DIRECTION_ROTATION_COUNTER.fetch_add(1, Ordering::Relaxed);
    let idx = (ws_hash.wrapping_add(seq)) % pool.len();
    let tpl = &pool[idx];

    let trade_note = detect_trade_tailoring(prompt, forced_trade);
    let dials = TasteDials::calibrated(surface_kind, trade_note, variance, motion, density);
    let thesis = match trade_note {
        Some(note) => format!("{} {note}", tpl.thesis),
        None => tpl.thesis.to_string(),
    };

    let brief = ArtDirectionBrief {
        id: tpl.id.to_string(),
        name: tpl.name.to_string(),
        surface_kind: tpl.surface_kind,
        dials,
        thesis,
        typography_scale: tpl.typography_scale.to_string(),
        surface_and_color: tpl.surface_and_color.to_string(),
        layout_blueprint: tpl.layout_blueprint.to_string(),
        live_interactive_signature: tpl.live_interactive_signature.to_string(),
    };

    if workspace_root.exists() {
        let minicode_dir = workspace_root.join(".minicode");
        if std::fs::create_dir_all(&minicode_dir).is_ok() {
            if let Ok(json_str) = serde_json::to_string_pretty(&brief) {
                let _ = std::fs::write(&persist_path, json_str);
            }
        }
    }

    brief
}

impl ArtDirectionBrief {
    /// Formats the dealt art direction and `taste-skill` v2.1 house rules for prompt injection.
    pub fn format_prompt_block(&self) -> String {
        format!(
            "<taste_art_direction id=\"{id}\" surface=\"{surface}\">\n\
             \x20 Dealt Direction: **{name}** ({surface_label})\n\
             \x20 Taste Dials: {dials}\n\
             \x20 Thesis: {thesis}\n\
             \x20 Typography & Scale: {typo}\n\
             \x20 Surface & Color Proportions: {color}\n\
             \x20 Layout Blueprint: {layout}\n\
             \x20 Mandatory Live Interactive Thing: {live}\n\
             \x20 Core UI Taste & Anti-Slop Invariants (Enforced by Unified `design_audit(action=\"gate\")` + Unslop 24-pt Doctor + Browser Probe):\n\
             \x20   1. **Ground Before Styling (`design_system` / `block_palettes` / `block_search`)**: Treat this brief as your starting thesis — inspect `design_system(action=\"list_presets\"|\"apply_preset\")`, `block_palettes`, `block_search`, and `design_motion` before writing root CSS or components from scratch.\n\
             \x20   2. **Page vs. App Screen & Varied Section Rhythm**: Never put a marketing hero banner inside a worked-in App Screen; never build a Landing Page without one live interactive product fragment (`data-ui=\"true\"`). Never wrap every section in identical nested bordered cards (`uniform-card-fatigue`) — alternate open borderless bands, typographic splits, shared-hairline ledgers, and 1-2 contained showcases.\n\
             \x20   3. **Headline Discipline & Header Integrity**: Hero `<h1>` MUST be <= 2 rendered lines (<= 10 words) and visible in the first viewport (`top < innerHeight`). Fixed/sticky headers MUST use opaque or `>= 95%` ground (`bg-ground/95`) so scrolled headlines never bleed through. Keep equal left/right outer margins and equal sibling card heights.\n\
             \x20   4. **Banned AI-Slop Tells**: Zero commodity `Space Grotesk` + `Inter` defaults, zero dark repeating CSS grid + radial glow backdrops, zero fake 3-dot macOS window chrome, zero `bg-clip-text text-transparent` gradient headings, zero unrequested AI-purple (`#6366f1`/`#8b5cf6`) or cloned terracotta (`#d97757`), zero decorative `01/02/03` eyebrow pills, zero `Lorem ipsum`/fake stats/stock hype copy, and zero `transition-all`.\n\
             \x20   5. **Intentional Motion & 3-Viewport Verification**: For `MOTION_INTENSITY >= 5`, use real choreographed motion (`design_motion`, `motion`, or `gsap` / `react-vite-gsap`) strictly on compositor properties (`transform`/`opacity`) with `prefers-reduced-motion`. Verify `1440px`, `768px`, and `390px` viewports and pass unified `design_audit(action=\"gate\")`.\n\
             </taste_art_direction>",
            id = self.id,
            surface = match self.surface_kind {
                UiSurfaceKind::Page => "page",
                UiSurfaceKind::AppScreen => "app_screen",
            },
            name = self.name,
            surface_label = self.surface_kind.label(),
            dials = self.dials.format_summary(),
            thesis = self.thesis,
            typo = self.typography_scale,
            color = self.surface_and_color,
            layout = self.layout_blueprint,
            live = self.live_interactive_signature,
        )
    }
}

/// Severity of a static UI anti-slop lint finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TasteLintSeverity {
    /// Hard anti-slop rule violation (`BANNED` in `taste-skill` v2.1).
    Banned,
    /// High-signal taste/layout warning (`WARN` in `taste-skill` v2.1).
    Warn,
}

impl TasteLintSeverity {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::Banned => "BANNED",
            Self::Warn => "WARN",
        }
    }
}

/// A single finding produced by `lint_ui_source`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TasteLintFinding {
    pub rule_id: &'static str,
    pub severity: TasteLintSeverity,
    pub line: usize,
    pub message: String,
    pub fix_hint: &'static str,
}

/// Returns true if `path` is a UI/frontend source file subject to `taste-skill` linting.
pub fn is_ui_source_file(path: &str) -> bool {
    let norm = path.replace('\\', "/");
    if norm.contains("node_modules/")
        || norm.contains("dist/")
        || norm.contains("build/")
        || norm.contains(".minicode/")
        || norm.contains("test")
        || norm.contains("spec.")
    {
        return false;
    }
    let ext = Path::new(&norm)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "html" | "htm" | "css" | "scss" | "jsx" | "tsx" | "vue" | "svelte" | "astro"
    )
}

/// Scans a UI source file (`.html`, `.css`, `.jsx`, `.tsx`, `.vue`, `.svelte`, `.astro`)
/// for `leonxlnx/taste-skill` v2.1 anti-slop tells.
pub fn lint_ui_source(path: &str, content: &str) -> Vec<TasteLintFinding> {
    if !is_ui_source_file(path) {
        return Vec::new();
    }

    let mut findings = Vec::new();
    let mut in_code_or_pre = false;
    let mut in_block_comment = false;
    let mut seen_rules: std::collections::HashSet<&'static str> = std::collections::HashSet::new();

    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_component_module = matches!(ext.as_str(), "tsx" | "jsx" | "vue" | "svelte");
    let total_lines = content.lines().count();
    if is_component_module && total_lines > crate::constants::UI_COMPONENT_MAX_LINES {
        seen_rules.insert("component-modularity");
        findings.push(TasteLintFinding {
            rule_id: "component-modularity",
            severity: TasteLintSeverity::Warn,
            line: crate::constants::UI_COMPONENT_MAX_LINES + 1,
            message: format!(
                "Component file `{}` has {} lines (exceeds `DESIGN.md` modularity budget of `<{}` lines).",
                path,
                total_lines,
                crate::constants::UI_COMPONENT_MAX_LINES
            ),
            fix_hint: "Split monolithic page/component files into focused sub-components under `src/components/`.",
        });
    }

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.contains("taste-skill-ignore") {
            continue;
        }

        let lower = trimmed.to_ascii_lowercase();

        // Track multi-line block comments
        if in_block_comment {
            if lower.contains("*/") || lower.contains("-->") {
                in_block_comment = false;
            }
            continue;
        }
        if (lower.starts_with("/*") && !lower.contains("*/"))
            || (lower.starts_with("<!--") && !lower.contains("-->"))
        {
            in_block_comment = true;
            continue;
        }
        if trimmed.starts_with("//")
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
            || trimmed.starts_with("{/*")
            || trimmed.starts_with("<!--")
        {
            continue;
        }

        // Track <pre> / <code> blocks so code samples aren't flagged as UI copy
        if lower.contains("<pre") || lower.contains("<code") {
            in_code_or_pre = true;
        }
        if in_code_or_pre {
            if lower.contains("</pre>") || lower.contains("</code>") {
                in_code_or_pre = false;
            }
            continue;
        }

        // 1. BANNED: Lorem ipsum & fake placeholder data
        if !seen_rules.contains("placeholder-data")
            && (lower.contains("lorem ipsum")
                || lower.contains("dolor sit amet")
                || lower.contains("consectetur adipiscing")
                || lower.contains("john doe")
                || lower.contains("jane doe")
                || lower.contains("acme corp")
                || lower.contains("user@example.com"))
        {
            seen_rules.insert("placeholder-data");
            findings.push(TasteLintFinding {
                rule_id: "placeholder-data",
                severity: TasteLintSeverity::Banned,
                line: line_no,
                message: "Placeholder text (`Lorem ipsum`, `John Doe`, `Acme Corp`, `example.com`) detected.".to_string(),
                fix_hint: "Write specific, believable domain copy and realistic product names/numbers that add up.",
            });
        }

        // 2. BANNED: Gradient text (`bg-clip-text` + `text-transparent` or `background-clip: text`)
        if !seen_rules.contains("gradient-text")
            && ((lower.contains("bg-clip-text") && lower.contains("text-transparent"))
                || lower.contains("background-clip: text")
                || lower.contains("-webkit-background-clip: text"))
        {
            seen_rules.insert("gradient-text");
            findings.push(TasteLintFinding {
                rule_id: "gradient-text",
                severity: TasteLintSeverity::Banned,
                line: line_no,
                message: "Gradient-clipped text (`bg-clip-text` / `background-clip: text`) is an overused AI-slop tell.".to_string(),
                fix_hint: "Use solid high-contrast ink for headings; if emphasis is needed, color a single keyword with a solid accent token.",
            });
        }

        // 3. WARN: CSS & motion footguns (`transition-all` / `transition: all`)
        if !seen_rules.contains("transition-all")
            && (contains_class_token(&lower, "transition-all")
                || lower.contains("transition: all")
                || lower.contains("transition:all"))
        {
            seen_rules.insert("transition-all");
            findings.push(TasteLintFinding {
                rule_id: "transition-all",
                severity: TasteLintSeverity::Warn,
                line: line_no,
                message: "`transition-all` / `transition: all` animates layout properties (`width`, `height`, `padding`) and causes jank.".to_string(),
                fix_hint: "Specify exact properties (`transition-colors`, `transition-transform`, `transition-opacity`, or `transition: transform 200ms ease, opacity 200ms ease`).",
            });
        }

        // 4. BANNED (Impeccable A11y P0): `<img>` missing `alt` attribute on single-line tag
        if !seen_rules.contains("img-missing-alt")
            && lower.contains("<img ")
            && lower.contains('>')
            && !lower.contains("alt=")
        {
            seen_rules.insert("img-missing-alt");
            findings.push(TasteLintFinding {
                rule_id: "img-missing-alt",
                severity: TasteLintSeverity::Banned,
                line: line_no,
                message: "`<img>` element is missing an `alt` attribute (WCAG 1.1.1 blocker)."
                    .to_string(),
                fix_hint: "Add descriptive `alt=\"...\"` text, or `alt=\"\"` if purely decorative.",
            });
        }

        // 5. BANNED (Impeccable A11y P0): Clickable `<div>` / `<span>` without `role=` or keyboard support
        if !seen_rules.contains("div-click-handler")
            && (lower.contains("<div ") || lower.contains("<span "))
            && lower.contains("onclick=")
            && !lower.contains("role=")
            && !lower.contains("tabindex=")
        {
            seen_rules.insert("div-click-handler");
            findings.push(TasteLintFinding {
                rule_id: "div-click-handler",
                severity: TasteLintSeverity::Banned,
                line: line_no,
                message: "Non-interactive `<div>`/`<span>` has `onClick` without semantic `role` or keyboard `tabIndex`.".to_string(),
                fix_hint: "Replace with a native `<button type=\"button\">` (or add `role=\"button\"`, `tabIndex={0}`, and `onKeyDown`).",
            });
        }

        // 6. WARN (Impeccable A11y P1): Removing focus outline without a `focus-visible:` replacement
        if !seen_rules.contains("outline-none-no-focus")
            && (contains_class_token(&lower, "outline-none")
                || lower.contains("outline: none")
                || lower.contains("outline: 0"))
            && !lower.contains("focus-visible:")
            && !lower.contains("focus:ring")
            && !lower.contains(":focus-visible")
        {
            seen_rules.insert("outline-none-no-focus");
            findings.push(TasteLintFinding {
                rule_id: "outline-none-no-focus",
                severity: TasteLintSeverity::Warn,
                line: line_no,
                message: "Focus outline removed (`outline-none`) without a visible `:focus-visible` indicator.".to_string(),
                fix_hint: "Pair with `focus-visible:ring-2 focus-visible:ring-offset-2` (or CSS `:focus-visible`) so keyboard navigation stays visible.",
            });
        }

        // 7. WARN (Motion-Skills P1): Animating layout-thrashing properties inside GSAP tweens
        if !seen_rules.contains("layout-thrashing-animation")
            && (lower.contains("gsap.to(")
                || lower.contains("gsap.from(")
                || lower.contains("gsap.fromto("))
            && ["width:", "height:", "top:", "left:", "margin:", "padding:"]
                .iter()
                .any(|prop| lower.contains(prop))
        {
            seen_rules.insert("layout-thrashing-animation");
            findings.push(TasteLintFinding {
                rule_id: "layout-thrashing-animation",
                severity: TasteLintSeverity::Warn,
                line: line_no,
                message: "GSAP tween animates layout-thrashing CSS properties (`width`/`height`/`top`/`left`/`margin`/`padding`).".to_string(),
                fix_hint: "Animate compositor-only transforms (`x`, `y`, `scale`, `autoAlpha`) or use GSAP `Flip` plugin for layout geometry transitions.",
            });
        }

        // 8. WARN (Header Bleed P1): Fixed/sticky `<header>` with low-opacity translucent bg (`<= 88%`)
        if !seen_rules.contains("header-translucent-bleed")
            && (lower.contains("<header") || lower.contains("<nav"))
            && (contains_class_token(&lower, "fixed") || contains_class_token(&lower, "sticky"))
            && has_low_opacity_bg_utility(&lower)
        {
            seen_rules.insert("header-translucent-bleed");
            findings.push(TasteLintFinding {
                rule_id: "header-translucent-bleed",
                severity: TasteLintSeverity::Warn,
                line: line_no,
                message: "Fixed/sticky header uses a low-opacity translucent background (`<= 88%`), letting scrolled headlines visibly bleed behind navigation links.".to_string(),
                fix_hint: "Raise header surface opacity to `>= /95` or solid ground (`bg-ground/95` / `bg-ground`) so scrolled text never collides with nav items.",
            });
        }
    }

    let lower_full = content.to_ascii_lowercase();

    // 9. WARN (Typography Anti-Slop P1): Overused AI-template `Space Grotesk` + `Inter` font pairing
    let is_stylesheet = matches!(ext.as_str(), "css" | "scss");
    let is_font_host = is_stylesheet || matches!(ext.as_str(), "html" | "htm");
    if is_font_host && !seen_rules.contains("ai-commodity-font") {
        let has_space_grotesk =
            lower_full.contains("space-grotesk") || lower_full.contains("space grotesk");
        let has_inter = lower_full.contains("/inter'")
            || lower_full.contains("/inter\"")
            || lower_full.contains("'inter")
            || lower_full.contains("\"inter")
            || lower_full.contains("family=inter");
        if has_space_grotesk && has_inter {
            let line = lower_full
                .find("space-grotesk")
                .or_else(|| lower_full.find("space grotesk"))
                .map_or(1, |pos| content[..pos].lines().count().max(1));
            seen_rules.insert("ai-commodity-font");
            findings.push(TasteLintFinding {
                rule_id: "ai-commodity-font",
                severity: TasteLintSeverity::Warn,
                line,
                message: "Overused AI-template font pairing (`Space Grotesk` + `Inter`) detected.".to_string(),
                fix_hint: "Adopt a distinctive non-commodity pairing (e.g. `Instrument Serif` / `Bricolage Grotesque` / `Fraunces` / `Syne` + `Geist` / `IBM Plex Sans` / `DM Sans`) via `design_system(action=\"list_presets\")`.",
            });
        }
    }

    // 10. WARN (Dark-Mode Grid+Glow Anti-Slop P1): Stock dark repeating CSS grid + radial glow orb
    if is_stylesheet && !seen_rules.contains("ai-dark-grid-glow") {
        let is_dark_sheet = lower_full.contains("color-scheme: dark")
            || lower_full.contains("#090a")
            || lower_full.contains("#0a0a")
            || lower_full.contains("#0b0c")
            || lower_full.contains("#0505")
            || lower_full.contains("#0708");
        let has_repeating_css_grid = lower_full.contains("linear-gradient(")
            && lower_full.contains("to right")
            && lower_full.contains("to bottom")
            && lower_full.contains("background-size:");
        let has_radial_glow = lower_full.contains("radial-gradient(");
        if is_dark_sheet && has_repeating_css_grid && has_radial_glow {
            let line = lower_full
                .find("linear-gradient(")
                .map_or(1, |pos| content[..pos].lines().count().max(1));
            seen_rules.insert("ai-dark-grid-glow");
            findings.push(TasteLintFinding {
                rule_id: "ai-dark-grid-glow",
                severity: TasteLintSeverity::Warn,
                line,
                message: "Stock dark-mode AI landing template backdrop (repeating 1px CSS grid + radial glow) detected.".to_string(),
                fix_hint: "Build visual distinction through typography scale, luminance contrast, open negative space, and real interactive product visuals rather than a generic dark grid + glow overlay.",
            });
        }
    }

    // 11. WARN (Fake Window Chrome P2): Decorative 3-dot macOS window dots inside mock frames
    if is_component_module && !seen_rules.contains("fake-window-dots") {
        let lines_vec: Vec<&str> = content.lines().collect();
        for win_start in 0..lines_vec.len() {
            let win_end = (win_start + 7).min(lines_vec.len());
            let mut dot_spans = 0usize;
            for raw in &lines_vec[win_start..win_end] {
                let low = raw.to_ascii_lowercase();
                let is_tiny_circle = low.contains("rounded-full")
                    && (contains_class_token(&low, "h-2")
                        || contains_class_token(&low, "h-2.5")
                        || contains_class_token(&low, "h-3")
                        || contains_class_token(&low, "size-2")
                        || contains_class_token(&low, "size-2.5")
                        || contains_class_token(&low, "size-3"))
                    && (low.contains("<span") || low.contains("<div"));
                if is_tiny_circle {
                    dot_spans += 1;
                }
            }
            if dot_spans >= 3 {
                seen_rules.insert("fake-window-dots");
                findings.push(TasteLintFinding {
                    rule_id: "fake-window-dots",
                    severity: TasteLintSeverity::Warn,
                    line: win_start + 1,
                    message: "Decorative 3-dot macOS window chrome (`rounded-full` dot trio) detected inside a mock frame.".to_string(),
                    fix_hint: "Replace cliché 3-dot window chrome with authentic domain metadata (session ID, status indicator, or command bar).",
                });
                break;
            }
        }
    }

    // 12. WARN (Motion-Skills / Impeccable A11y): Stylesheets defining `@keyframes` without `prefers-reduced-motion`
    if is_stylesheet && !seen_rules.contains("missing-reduced-motion") {
        if let Some(kf_pos) = lower_full.find("@keyframes") {
            if !lower_full.contains("prefers-reduced-motion") {
                let kf_line = content[..kf_pos].lines().count().max(1);
                findings.push(TasteLintFinding {
                    rule_id: "missing-reduced-motion",
                    severity: TasteLintSeverity::Warn,
                    line: kf_line,
                    message: "Stylesheet defines `@keyframes` animations without a `@media (prefers-reduced-motion: reduce)` guard.".to_string(),
                    fix_hint: "Add `@media (prefers-reduced-motion: reduce) { ... }` to disable or shorten non-essential motion.",
                });
            }
        }
    }

    findings
}

/// Formats UI anti-slop lint findings as a compact post-write feedback block for `write_file` / `patch_file`.
pub fn format_post_write_taste_notice(path: &str, content: &str) -> Option<String> {
    let findings = lint_ui_source(path, content);
    if findings.is_empty() {
        return None;
    }

    let mut lines = Vec::new();
    for f in findings.iter().take(4) {
        lines.push(format!(
            "- [{} `{}` at L{}]: {} Fix: {}",
            f.severity.badge(),
            f.rule_id,
            f.line,
            f.message,
            f.fix_hint
        ));
    }

    Some(format!(
        "\n\n<ui-taste-lint file=\"{}\">\n{}\n</ui-taste-lint>\nRefine these UI taste / anti-slop tells so the interface looks human-crafted and intentional.",
        path,
        lines.join("\n")
    ))
}

/// Checks whether `package.json` declares `@fontsource/*` or `@fontsource-variable/*` dependencies
/// that have not been imported in any app entrypoint or global stylesheet (`src/main.tsx`,
/// `src/index.css`, `src/App.tsx`, `index.html`, etc.) when writing a root CSS or entrypoint file.
pub fn check_unimported_fontsource_packages(
    workspace_root: &Path,
    relative_path: &str,
) -> Option<String> {
    let norm = relative_path.trim_start_matches("./").replace('\\', "/");
    let base = Path::new(&norm)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if !matches!(
        base,
        "index.css"
            | "globals.css"
            | "app.css"
            | "styles.css"
            | "main.tsx"
            | "main.jsx"
            | "main.ts"
            | "App.tsx"
            | "App.jsx"
            | "layout.tsx"
    ) {
        return None;
    }

    let pkg_raw = std::fs::read_to_string(workspace_root.join("package.json")).ok()?;
    let pkg_json: serde_json::Value = serde_json::from_str(&pkg_raw).ok()?;
    let mut font_pkgs: Vec<String> = Vec::new();
    for section in ["dependencies", "devDependencies"] {
        if let Some(obj) = pkg_json.get(section).and_then(|v| v.as_object()) {
            for key in obj.keys() {
                if (key.starts_with("@fontsource/") || key.starts_with("@fontsource-variable/"))
                    && !font_pkgs.contains(key)
                {
                    font_pkgs.push(key.clone());
                }
            }
        }
    }
    if font_pkgs.is_empty() {
        return None;
    }
    font_pkgs.sort();

    const ENTRY_FILES: &[&str] = &[
        "src/main.tsx",
        "src/main.jsx",
        "src/main.ts",
        "src/index.tsx",
        "src/index.jsx",
        "src/index.css",
        "src/styles.css",
        "src/app.css",
        "src/App.tsx",
        "src/App.jsx",
        "src/App.css",
        "src/app/layout.tsx",
        "src/app/globals.css",
        "app/layout.tsx",
        "app/globals.css",
        "index.html",
    ];

    let mut combined_sources = String::new();
    for cand in ENTRY_FILES {
        if let Ok(text) = std::fs::read_to_string(workspace_root.join(cand)) {
            combined_sources.push_str(&text);
            combined_sources.push('\n');
        }
    }
    if !ENTRY_FILES.iter().any(|c| *c == norm) {
        if let Ok(text) = std::fs::read_to_string(workspace_root.join(&norm)) {
            combined_sources.push_str(&text);
        }
    }

    let missing: Vec<&str> = font_pkgs
        .iter()
        .map(String::as_str)
        .filter(|pkg| !combined_sources.contains(*pkg))
        .collect();
    if missing.is_empty() {
        return None;
    }

    let missing_list = missing
        .iter()
        .map(|p| format!("`{p}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let first_pkg = missing[0];
    Some(format!(
        "\n\n<ui-taste-lint file=\"{path}\">\n- [WARN `unimported-fontsource` at L1]: Installed font package(s) {missing_list} in `package.json` are not imported in `src/main.tsx` or `src/index.css`, so custom `--font-*` families will fall back to OS fonts. Fix: Add `import '{first_pkg}';` in `src/main.tsx` (or `@import '{first_pkg}';` at the top of `src/index.css`) for every installed `@fontsource*` package.\n</ui-taste-lint>",
        path = relative_path,
        missing_list = missing_list,
        first_pkg = first_pkg,
    ))
}

fn contains_class_token(lower_line: &str, token: &str) -> bool {
    lower_line
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .any(|t| t == token)
}

/// Detects Tailwind translucent background utilities (`bg-<token>/<nn>`) whose opacity is `<= 88%`
/// (e.g. `bg-ground/85`, `bg-black/70`), where scrolled headings visibly bleed through fixed headers.
fn has_low_opacity_bg_utility(lower_line: &str) -> bool {
    for raw_tok in lower_line.split(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '{' | '}' | '(' | ')' | ',' | ';')
    }) {
        let tok = raw_tok.rsplit(':').next().unwrap_or(raw_tok);
        if let Some(rest) = tok.strip_prefix("bg-") {
            if let Some((_, alpha_str)) = rest.rsplit_once('/') {
                if let Ok(alpha) = alpha_str.parse::<u32>() {
                    if alpha <= 88 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_ui_surface_kind_distinguishes_page_and_app() {
        let tmp = std::env::temp_dir();
        assert_eq!(
            detect_ui_surface_kind(
                &tmp,
                "Build a SaaS analytics dashboard with telemetry tables"
            ),
            UiSurfaceKind::AppScreen
        );
        assert_eq!(
            detect_ui_surface_kind(&tmp, "Create a modern landing page for our developer CLI"),
            UiSurfaceKind::Page
        );
    }

    #[test]
    fn test_deal_art_direction_formats_prompt_block() {
        let tmp =
            std::env::temp_dir().join(format!("minicode_taste_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();

        let brief = deal_art_direction(&tmp, "Create a landing page for minicode");
        assert_eq!(brief.surface_kind, UiSurfaceKind::Page);
        let block = brief.format_prompt_block();
        assert!(block.contains("<taste_art_direction"));
        assert!(block.contains("Mandatory Live Interactive Thing:"));
        assert!(block.contains("Headline Discipline"));

        // Verify persistence in .minicode/taste_direction.json
        let brief_again = deal_art_direction(&tmp, "Update hero section on the landing page");
        assert_eq!(brief.id, brief_again.id);

        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn test_lint_ui_source_detects_banned_and_warn_tells() {
        let bad_tsx = r#"
export function HeroSection() {
  return (
    <section className="bg-slate-950">
      <span className="eyebrow">01</span>
      <h1 className="bg-gradient-to-r from-indigo-500 via-purple-500 to-pink-500 bg-clip-text text-transparent">
        Supercharge your workflow with Acme Corp
      </h1>
      <p>Lorem ipsum dolor sit amet, consectetur adipiscing elit.</p>
      <button className="transition-all">Learn More</button>
    </section>
  );
}
"#;
        let findings = lint_ui_source("src/components/HeroSection.tsx", bad_tsx);
        let ids: Vec<&str> = findings.iter().map(|f| f.rule_id).collect();
        assert!(ids.contains(&"gradient-text"));
        assert!(ids.contains(&"placeholder-data"));
        assert!(ids.contains(&"transition-all"));
        // Arbitrary palettes, number badges, and copy are no longer hardcoded-banned
        assert!(!ids.contains(&"ai-purple-palette"));
        assert!(!ids.contains(&"decorative-numbering"));
        assert!(!ids.contains(&"eyebrow-pill"));

        let notice = format_post_write_taste_notice("src/components/HeroSection.tsx", bad_tsx);
        assert!(notice.is_some());
        assert!(notice
            .unwrap()
            .contains("<ui-taste-lint file=\"src/components/HeroSection.tsx\">"));
    }

    #[test]
    fn test_lint_ui_source_flags_oversized_component_files() {
        let oversized = (0..210)
            .map(|i| format!("export const line_{i} = {i};"))
            .collect::<Vec<_>>()
            .join("\n");
        let findings = lint_ui_source("src/pages/HomePage.tsx", &oversized);
        assert!(findings.iter().any(|f| f.rule_id == "component-modularity"));
    }

    #[test]
    fn test_lint_ui_source_ignores_clean_crafted_ui_and_non_ui_files() {
        let clean_tsx = r#"
export function TelemetryPanel() {
  return (
    <section className="border border-zinc-800 bg-zinc-950 p-6">
      <h1 className="text-3xl font-semibold tracking-tight text-zinc-100">
        Deterministic AST Code Graph
      </h1>
      <button className="transition-colors hover:bg-emerald-500">
        Inspect Blast Radius
      </button>
    </section>
  );
}
"#;
        assert!(lint_ui_source("src/components/TelemetryPanel.tsx", clean_tsx).is_empty());
        assert!(lint_ui_source("src/main.rs", "fn main() { /* lorem ipsum */ }").is_empty());
    }

    #[test]
    fn test_minitest60_unimported_fontsource_taste_lint() {
        let tmp = std::env::temp_dir().join(format!(
            "minicode_taste_fontsource_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(tmp.join("src")).unwrap();
        std::fs::write(
            tmp.join("package.json"),
            r#"{
              "name": "minitest60",
              "dependencies": {
                "@fontsource-variable/inter": "^5.2.8",
                "@fontsource-variable/jetbrains-mono": "^5.2.8",
                "@fontsource-variable/space-grotesk": "^5.2.10",
                "react": "^19.0.0"
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("src/main.tsx"),
            "import './index.css';\nconsole.log('boot');\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("src/index.css"),
            "@import 'tailwindcss';\n:root { --font-heading: 'Space Grotesk Variable', sans-serif; }\n",
        )
        .unwrap();

        let warn = check_unimported_fontsource_packages(&tmp, "src/index.css")
            .expect("must warn when @fontsource packages are unimported");
        assert!(warn.contains("unimported-fontsource"));
        assert!(warn.contains("@fontsource-variable/inter"));
        assert!(warn.contains("@fontsource-variable/jetbrains-mono"));
        assert!(warn.contains("@fontsource-variable/space-grotesk"));

        std::fs::write(
            tmp.join("src/main.tsx"),
            "import '@fontsource-variable/inter';\nimport '@fontsource-variable/jetbrains-mono';\nimport '@fontsource-variable/space-grotesk';\nimport './index.css';\n",
        )
        .unwrap();
        assert!(check_unimported_fontsource_packages(&tmp, "src/index.css").is_none());

        std::fs::remove_dir_all(&tmp).ok();
    }
}
