//! Native built-in UI Taste & Anti-Slop skill pack from `leonxlnx/taste-skill`.
//!
//! Complements `minicode`'s native Rust Taste v2.1 dealer & linter (`src/blocks/taste.rs`),
//! `GitReviewer` UI checks, and `MiniBrowse` geometry assertions (`headline-lines`, `lopsided`,
//! `off-centre`, `blank-gap`, `edge-text`, `ragged-row`) with on-demand aesthetic guidance.

use crate::vault::builtin::BuiltinSkillDef;

pub const TASTE_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "design-taste-frontend",
        content: r#"---
name: "design-taste-frontend"
description: "High-craft anti-slop frontend design discipline (leonxlnx/taste-skill v2.1): surface classification (Page vs App Screen), art direction commitment, live interactive product fragments, real imagery, and browser geometry finish-gates."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["design-taste-frontend", "taste-skill", "taste skill", "anti-slop", "anti slop", "landing page design", "company website", "dashboard ui", "premium frontend", "ui taste"]
allowed_tools: ["design_audit", "design_system", "design_motion", "browser_navigate", "browser_screenshot", "browser_inspect_dom", "browser_qa_audit", "power_review", "read_file", "write_file", "patch_file"]
always_apply: false
---

# Frontend Taste & Anti-Slop Discipline (`leonxlnx/taste-skill` v2.1)

Pairs directly with `minicode`'s native `<taste_art_direction>` dealer & 1–10 Taste Dials (`src/blocks/taste.rs` via `design_system(action="deal", variance=1..10, motion=1..10, density=1..10)`), `design_audit(action="gate"|"checklist")`, and `MiniBrowse` geometry finish-gates.

## 1. Classify Surface, Dial Aesthetics (1–10) & Commit to Art Direction
- Tune or accept the auto-calibrated **Taste Dials** (`DESIGN_VARIANCE`, `MOTION_INTENSITY`, `VISUAL_DENSITY` on `1..=10`) via `design_system(action="deal", ...)` before building sections.
- **Scrolled Pages (Landing / Marketing / Portfolio / Showcase)**: Commit to the dealt `<taste_art_direction>` palette, typography scale, and layout rhythm. Include **one live interactive product fragment (`data-ui="true"`)** with authentic domain data whose numbers genuinely add up.
- **Worked-In App Screens (Dashboards / Consoles / Workbenches)**: Prioritize calm information density, keyboard speed, quiet `1px` borders, `tabular-nums` + right-aligned numeric columns, working search/filter/sort/inspector state, and max 3 data points per summary card.

## 2. Hard Anti-Slop Bans (Enforced by `GitReviewer`)
- **Zero Gradient-Text & Default AI Palettes**: Never use `bg-clip-text text-transparent` headings, unrequested indigo/violet gradients (`#6366f1`/`#8b5cf6`), or cloned default terracotta (`#d97757`). Use 85% quiet ground + 10% elevated surface + <= 5% single intentional accent.
- **Zero Decorative Boilerplate**: No `01 / 02 / 03` feature number badges, no repetitive `.eyebrow` pill badges above every section heading, no 3 identical icon-in-a-circle feature cards, and no `transition-all` (transition explicit properties only).
- **Zero Placeholder / Stock AI Copy**: Never write `Lorem ipsum`, `Acme Corp`, `John Doe`, or buzzwords (*Unleash, Supercharge, Seamlessly, Game-changer, Elevate, Revolutionize*). Use concrete domain specifics and real licensed photography (e.g. Wikimedia Commons / CC0) or live interactive DOM components rather than fake placeholder boxes.

## 3. Mandatory Browser Geometry Finish Gate
Verify rendered output via `MiniBrowse` (`browser_qa_audit` + `browser_inspect_dom` + `browser_screenshot`) across desktop & mobile viewports, ensuring:
- Primary `<h1>` is visible above the fold and wraps `<= 2` lines (`<= 10` words).
- Zero lopsided sections (`>= 42%` empty horizontal void), asymmetric outer margins, blank vertical gaps (`>= 45%` vh), ragged card row bottom heights (`> 24px` delta), edge-pressed text (`< 10px`), or horizontal overflow.

## Reference Routing Table
| Design Goal / Signal | Load Specialized Built-In Skill (`vault_show`) |
| --- | --- |
| Monochrome editorial / Swiss minimalist UI | `minimalist-ui` |
| Upgrading an existing app UI without regressions | `redesign-existing-projects` |
| Flagship launch visual craft & motion polish | `high-end-visual-design` |
"#,
    },
    BuiltinSkillDef {
        name: "minimalist-ui",
        content: r#"---
name: "minimalist-ui"
description: "Editorial minimalist UI house style (leonxlnx/taste-skill): warm monochrome or archival slate palettes, serif/sans or mono/sans pairings, flat 1px hairline grids, and strict restraint."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["minimalist-ui", "minimalist ui", "editorial ui", "swiss minimalist", "monochrome ui", "quiet ui", "flat bento"]
always_apply: false
---

# Minimalist Editorial UI Direction (`leonxlnx/taste-skill`)

## Core Invariants
1. **Monochrome Restraint**: Build 92%+ of the canvas from a refined neutral scale (warm alabaster `#F7F6F2` + carbon `#141413`, or deep obsidian `#0B0C0E` + chalk `#F2F3F5`) with a single deliberate accent token reserved strictly for primary actions and active indicators.
2. **Hairline Structure Over Shadows**: Replace heavy drop shadows, glass blur, and nested cards-inside-cards with crisp `1px solid` structural hairlines, aligned columns, and generous negative space.
3. **Editorial Typography**: Contrast expressive display headings (crisp geometric sans or refined editorial serif with tight `-0.03em` tracking) against calm body copy (`55ch–65ch` measure) and `tabular-nums` monospace metadata.
4. **Element Budget**: Limit each viewport band to one focal message and at most 3–4 cleanly aligned sibling units with matched row heights (`h-full flex flex-col justify-between`).
"#,
    },
    BuiltinSkillDef {
        name: "redesign-existing-projects",
        content: r#"---
name: "redesign-existing-projects"
description: "Safe UI/UX redesign workflow for existing web apps (leonxlnx/taste-skill): baseline screenshot audit, preserve routes and state logic, upgrade design tokens & spacing incrementally, and verify zero regressions."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["redesign-existing-projects", "redesign existing", "ui overhaul", "modernize ui", "refresh frontend", "upgrade ui", "visual redesign"]
always_apply: false
---

# Redesigning Existing Projects Safely (`leonxlnx/taste-skill`)

## 4-Step Zero-Regression Redesign Protocol
1. **Baseline Visual & Functional Audit**: Inspect current routes, components, and rendered screenshots (`MiniBrowse`) first; catalog exact layout defects (inconsistent spacing, weak contrast, cramped tables, dated chrome) and list every interactive handler, form, and API call that MUST remain intact.
2. **Foundation Tokens Before Component Rewrites**: Establish unified CSS variables / Tailwind v4 `@theme` tokens (surface ladder, ink contrast tiers, spacing scale, type scale, single accent) so visual upgrades propagate consistently across the app.
3. **Surgical Layout Elevation**:
   - Preserve component props, state hooks, URL routes, and accessibility labels while upgrading shell navigation, header hierarchy, table alignment (`tabular-nums`), and empty/loading/error states.
   - Strip accumulated visual clutter (redundant wrapper cards, competing button variants, noisy badges) before adding anything new.
4. **Before/After Verification**: Run typecheck, build, existing tests, and `MiniBrowse` desktop + mobile visual checks to prove upgraded aesthetics with zero broken user flows.
"#,
    },
    BuiltinSkillDef {
        name: "high-end-visual-design",
        content: r#"---
name: "high-end-visual-design"
description: "Flagship high-end visual craft (leonxlnx/taste-skill): optical alignment, fluid clamp typography, authentic depth/lighting hierarchy, bespoke data-ui showcases, and restrained GPU micro-motion."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["high-end-visual-design", "high-end visual", "awwwards", "flagship landing", "visual polish", "craft ui", "optical alignment", "micro-interactions"]
always_apply: false
---

# High-End Visual Craft Standards (`leonxlnx/taste-skill`)

## Core Invariants
1. **Optical Alignment & Proportion**: Align icon baselines optically with text cap-heights, nest inner border radii concentrically (`innerRadius = outerRadius - padding`), and maintain symmetric outer viewport margins across every section.
2. **Fluid Proportional Type Scale**: Use `clamp()` display sizing with tighter line-height (`0.96–1.08`) and negative tracking (`-0.025em` to `-0.04em`) on large headings, transitioning to comfortable `1.55–1.65` line-height on body prose.
3. **Intentional Depth & Materiality**: Differentiate elevation cleanly via subtle luminance steps (`--bg` → `--surface-1` → `--surface-2`) and `1px` edge highlights (`rgba(255,255,255,0.08)` on dark / `rgba(0,0,0,0.08)` on light) rather than muddy heavy box-shadows.
4. **Purposeful Motion Only**: Animate compositor properties (`transform`, `opacity`) with fast crisp eases (`180–320ms` for interactive feedback, `500–700ms` for entrance choreography via `gsap`), honoring `(prefers-reduced-motion: reduce)` everywhere.
"#,
    },
];
