//! Native built-in `pbakaus/impeccable` Core Design Steering, Critique & Audit skill pack.
//!
//! Pairs directly with `minicode`'s native `design_audit` (`gate`, `contrast`, `steer`, `waive`),
//! `design_system` (`list_presets`, `apply_preset`, `extract_tokens`, `find_photos`),
//! `design_motion`, and `MiniBrowse` multi-viewport verification so `impeccable` operates as a
//! core subsystem alongside `MiniPower` — with zero `/commands`.

use crate::vault::builtin::BuiltinSkillDef;

pub const IMPECCABLE_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "impeccable",
        content: r##"---
name: "impeccable"
description: "Core frontend design steering, critique, and P0-P3 finish-gate discipline (pbakaus/impeccable): replaces vague 'make it pop' requests with structured engineering playbooks, WCAG 2.1 verification, and anti-slop gates."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["impeccable", "design critique", "design audit", "ui polish", "make it bolder", "make it quieter", "distill ui", "harden ui", "normalize tokens", "extract design tokens", "wcag contrast", "design finish gate"]
allowed_tools: ["design_audit", "design_system", "design_motion", "browser_navigate", "browser_screenshot", "browser_inspect_dom", "read_file", "patch_file"]
always_apply: false
---

# Impeccable Core Design Steering & Quality Gate (`pbakaus/impeccable`)

Use `minicode`'s native core design tools instead of guessing aesthetics:

## Core Tool Loop (Automatic, Zero Slash Commands)
1. **Ground the Design System First**: Check root `DESIGN.md` (or apply one of 18 offline WCAG-verified presets via `design_system(action="apply_preset", preset="linear"|"vercel"|"stripe"|"claude"|..., write=true)` or deal a trade-aware art direction via `design_system(action="deal")`).
2. **Steer Intentionally**: Pull the exact playbook via `design_audit(action="steer", mode="<mode>")` across all 18 modes (`audit`, `critique`, `polish`, `bolder`, `quieter`, `distill`, `clarify`, `delight`, `harden`, `optimize`, `normalize`, `extract`, `typeset`, `layout`, `colorize`, `animate`, `adapt`, `overdrive`).
3. **Verify Contrast & Finish Gate Before Shipping**:
   - Check foreground/background pairs via `design_audit(action="contrast", fg="#...", bg="#...")` (`>= 4.5:1` AA normal, `>= 7.0:1` AAA primary ink).
   - Run `design_audit(action="gate")` and fix every `P0-BLOCKING` and `P1-MAJOR` defect until `GATE: PASS` (max 5 reasoned waivers via `action="waive"`).
   - Inspect live desktop (`1440px`), tablet (`768px`), and mobile (`390px`) layout via `MiniBrowse`.

## Reference Routing Table
| Design Job / Signal | Load Specialized Built-In Skill (`vault_show`) |
| --- | --- |
| P0-P3 technical a11y, WCAG, performance & token audit | `impeccable-audit` |
| Design-director UX heuristic critique (Nielsen's 10) | `impeccable-critique` |
| All 16 steering modes (bolder, quieter, distill, polish, overdrive, etc.) | `impeccable-steer` |
| Extract hardcoded styles into `DESIGN.md` & `@theme` tokens | `impeccable-extract` |
| Edge-case, empty/error state, i18n/RTL & keyboard hardening | `impeccable-harden` |
"##,
    },
    BuiltinSkillDef {
        name: "impeccable-audit",
        content: r#"---
name: "impeccable-audit"
description: "Technical P0-P3 frontend audit workflow (pbakaus/impeccable): automated Finish Gate (design_audit), WCAG 2.1 contrast math, semantic a11y, reduced-motion, CLS performance, and multi-viewport verification."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["impeccable-audit", "frontend audit", "a11y audit", "accessibility audit", "wcag audit", "ui quality gate", "design_audit gate"]
allowed_tools: ["design_audit", "design_system", "browser_navigate", "browser_inspect_dom", "browser_screenshot"]
always_apply: false
---

# Impeccable Technical Audit (`pbakaus/impeccable`)

## P0 → P3 Audit Sequence
1. **Run Deterministic Finish Gate**: Call `design_audit(action="gate")` to scan all UI source files + `DESIGN.md` contrast & drift.
2. **Resolve P0 Blocking Defects First**:
   - Missing `alt` on `<img>`, non-semantic `<div onClick>` lacking keyboard/role, placeholder copy (`Lorem ipsum`), `bg-clip-text` slop, and WCAG contrast `< 4.5:1` (`design_audit(action="contrast")`).
3. **Resolve P1 Major Defects**:
   - Stripped focus outlines (`outline-none` without `focus-visible:`), `transition-all`, layout-thrashing animations, missing `@media (prefers-reduced-motion: reduce)`, and stock AI hype copy.
4. **Live Browser Check**: Verify `1440px`, `768px`, and `390px` viewports in `MiniBrowse` (`>= 44x44px` tap targets, zero horizontal overflow, clean heading hierarchy `h1 -> h2 -> h3`).
"#,
    },
    BuiltinSkillDef {
        name: "impeccable-critique",
        content: r#"---
name: "impeccable-critique"
description: "Design-director UX heuristic critique (pbakaus/impeccable): Nielsen's 10 usability heuristics, 3-second squint test, cognitive load reduction, and ranked P0-P3 actionable redesign notes."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["impeccable-critique", "ux critique", "heuristic review", "nielsen heuristics", "usability review", "design director review", "cognitive load"]
allowed_tools: ["design_audit", "browser_screenshot", "browser_inspect_dom", "read_file"]
always_apply: false
---

# Impeccable Design-Director Critique (`pbakaus/impeccable`)

## Critique Framework
1. **3-Second Squint & First-Viewport Test**: Can a first-time user identify what this product does, what state it is in, and the single primary action within 3 seconds?
2. **Nielsen's Core Heuristics Audit**:
   - Visibility of system status (loading, saving, active filters, sync freshness).
   - Match between UI terminology and real user domain concepts (zero internal DB jargon).
   - User control, reversible actions (`Undo` / `Cancel`), and error prevention before destructive steps.
   - Recognition over recall (clear labels, visible units, inline contextual affordances).
3. **Ranked Actionable Output (`P0 → P3`)**: Never give vague praise or abstract adjectives — cite exact components/selectors, explain the user friction mechanism, and specify the concrete structural fix.
"#,
    },
    BuiltinSkillDef {
        name: "impeccable-steer",
        content: r#"---
name: "impeccable-steer"
description: "All 16 Impeccable refinement and enhancement steering playbooks (polish, bolder, quieter, distill, clarify, delight, harden, optimize, normalize, extract, typeset, layout, colorize, animate, adapt, overdrive)."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["impeccable-steer", "bolder", "quieter", "distill", "clarify copy", "delight", "normalize", "typeset", "colorize", "overdrive", "steer ui"]
allowed_tools: ["design_audit", "design_system", "design_motion", "patch_file"]
always_apply: false
---

# Impeccable 16-Mode Steering Playbooks (`pbakaus/impeccable`)

Call `design_audit(action="steer", mode="<mode>")` to load the workspace-grounded checklist for the exact transformation requested:
- **Refinement**: `polish` (final optical & state sweep), `bolder` (stronger display scale & focal contrast), `quieter` (strip heavy shadows/badges, calm chrome), `distill` (remove low-value clutter to core utility), `harden` (edge cases, empty/error states, i18n/RTL).
- **Enhancement**: `clarify` (outcome-driven microcopy), `delight` (crisp GPU micro-interactions via `design_motion`), `optimize` (zero CLS & compositor-only motion), `normalize` (align rogue tokens to `DESIGN.md`), `extract` (harvest tokens into `DESIGN.md` + `@theme`), `typeset` (fluid type scale & `tabular-nums`), `layout` (grid symmetry & matched card heights), `colorize` (85/10/5 WCAG-verified palette), `animate` (natural curves & reduced motion), `adapt` (desktop/tablet/mobile reflow), `overdrive` (flagship bespoke WebGL/motion showcase).
"#,
    },
    BuiltinSkillDef {
        name: "impeccable-extract",
        content: r#"---
name: "impeccable-extract"
description: "Extract rogue hardcoded colors, font stacks, radii, and repeated UI patterns into a single source-of-truth DESIGN.md and Tailwind v4 @theme token system (pbakaus/impeccable)."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["impeccable-extract", "extract tokens", "consolidate styles", "hardcoded colors", "design system extraction", "normalize css variables"]
allowed_tools: ["design_system", "design_audit", "read_file", "write_file", "patch_file"]
always_apply: false
---

# Impeccable Token & System Extraction (`pbakaus/impeccable`)

## Protocol
1. **Inventory Live Styles**: Run `design_system(action="extract_tokens")` to gather exact frequency counts of every hex color, CSS variable, and font stack across workspace UI files.
2. **Cluster & Semanticize**: Merge near-duplicate grays/accents into a lean semantic token ladder (`--bg`, `--surface`, `--border`, `--ink`, `--ink-muted`, `--accent`, `--accent-ink`) verified via `design_audit(action="contrast")`.
3. **Write Single Source of Truth**: Persist the 9-section specification in `DESIGN.md` and declare matching `:root` / Tailwind v4 `@theme` variables in the root stylesheet, then migrate hardcoded component literals to semantic tokens and confirm zero drift with `design_audit(action="gate")`.
"#,
    },
    BuiltinSkillDef {
        name: "impeccable-harden",
        content: r#"---
name: "impeccable-harden"
description: "Production UI resilience hardening (pbakaus/impeccable): empty/loading/error/offline states, long-string truncation, i18n/RTL logical properties, dialog focus traps, and 44px touch targets."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["impeccable-harden", "harden ui", "empty states", "rtl layout", "i18n overflow", "focus trap", "touch targets", "ui edge cases"]
allowed_tools: ["design_audit", "read_file", "patch_file", "browser_inspect_dom"]
always_apply: false
---

# Impeccable Production UI Hardening (`pbakaus/impeccable`)

## Resilience Checklist
1. **All 5 Interface States**: Every async view must handle `loading` (dimension-matched skeleton, zero CLS), `empty` (clear next action), `error` (plain cause + `Retry`), `partial/degraded`, and `populated` cleanly.
2. **String & Data Extremes**: Guard flex/grid children with `min-w-0`, apply `truncate` or `break-words` on user-supplied names/URLs, format large numbers cleanly with `tabular-nums`, and prevent double-submission while mutations are in flight.
3. **i18n & RTL Safety**: Prefer CSS logical spacing/alignment (`ms-*`, `me-*`, `ps-*`, `pe-*`, `text-start`) and allow `+35%` text expansion in buttons/tabs without clipping.
4. **Keyboard & Touch Ergonomics**: Trap focus inside modals (`Escape` closes and restores trigger focus), keep `:focus-visible` outlines crisp, and enforce `>= 44x44px` interactive targets on touch viewports.
"#,
    },
];
