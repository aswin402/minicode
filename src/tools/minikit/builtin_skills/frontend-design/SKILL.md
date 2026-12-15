---
name: frontend-design
description: "Create distinctive, production-grade frontend interfaces, web apps, landing pages, and dashboards with high aesthetic craft (anthropics/skills/frontend-design): committed visual direction, non-commodity typography, cohesive CSS-variable palettes, grid-breaking spatial composition, restrained high-impact motion, and zero AI slop."
kind: "workflow"
category: "frontend"
globs: ["**/*.tsx", "**/*.jsx", "**/*.html", "**/*.css", "**/*.vue", "**/*.svelte"]
triggers: ["frontend-design", "landing page", "frontend", "ui", "ux", "design", "css", "layout", "responsive", "website", "dashboard", "page", "distinctive ui"]
allowed_tools: ["design_system", "design_audit", "design_motion", "block_palettes", "block_search", "block_scaffold", "browser_navigate", "browser_screenshot", "browser_qa_audit", "read_file", "write_file", "patch_file"]
metadata:
  version: 3.0.0
  source: "anthropics/skills/skills/frontend-design/SKILL.md"
---

# Frontend Design & Distinctive Aesthetic Craft (`anthropics/skills`)

Create distinctive, memorable, production-grade frontend interfaces that avoid generic AI templates ("AI slop"). Implement real, working code with exceptional attention to aesthetic direction, typography, color cohesion, spatial composition, and visual craft.

---

## 1. Design Thinking Before Writing Code
Before generating markup or styles, understand the domain and commit to a **BOLD, intentional aesthetic direction**:
- **Purpose & Audience**: Name the exact problem this interface solves and who uses it every day.
- **Committed Tone**: Pick one concrete aesthetic register rather than bland corporate defaults — e.g., *brutally minimal*, *editorial/magazine*, *Swiss technical datasheet*, *retro-futuristic*, *organic/natural*, *luxury/refined*, *warm archival daylight*, or *industrial/utilitarian*.
- **Anchor Tokens First**: Ground in workspace `DESIGN.md`, apply one of 18 WCAG-verified presets via `design_system(action="apply_preset", ...)` or deal a trade-aware brief with `design_system(action="deal", variance=..., motion=..., density=...)`, and browse `block_palettes` / `block_search` for production-tested primitives.
- **Differentiation**: Decide the ONE unforgettable element or live interactive product fragment (`data-ui="true"`) someone will immediately remember.

---

## 2. Distinctive Typography (Never Commodity Defaults)
- **Reject Commodity AI Font Triplets**: Never default to overused AI-slop pairings (`Space Grotesk` + `Inter`, generic `Inter` + `Roboto`, `Arial`, or bare `system-ui`) unless explicitly mandated by an existing brand system.
- **Characterful Pairings**: Pair an expressive display font (`Instrument Serif`, `Fraunces`, `Newsreader`, `Bricolage Grotesque`, `Syne`, `Outfit`, `Plus Jakarta Sans`) with a refined readable body font (`Geist`, `IBM Plex Sans`, `DM Sans`, `Source Sans 3`, `Satoshi`) and a crisp monospace (`JetBrains Mono`, `IBM Plex Mono`, `Geist Mono`, `Fira Code`) for code, IDs, and metrics.
- **Scale, Tracking & Numerics**:
  - Hero Headline: `clamp(2.5rem, 5vw, 4.5rem)`, tight tracking (`-0.03em`), line-height `1.0–1.08`, max 2 rendered lines above the fold.
  - Body Copy: `1rem–1.125rem`, line-height `1.6–1.65`, constrained to `55ch–68ch` measure.
  - Always apply `font-variant-numeric: tabular-nums` to counters, pricing tables, metrics, and timestamps.

---

## 3. Color Cohesion, Atmospheric Depth & Spatial Composition
- **Dominant + Sharp Accent Discipline**: Build 85% quiet ground + 10% elevated surface (`1px` structural hairline border) + <= 5% single decisive accent via CSS custom properties (`:root` / Tailwind v4 `@theme`). Never reach for clichés like purple-on-white gradients or `bg-clip-text text-transparent` headings.
- **Unexpected Spatial Composition**: Break cookie-cutter 3-column icon-in-a-circle card grids with intentional asymmetry (`5/7` editorial splits, `8/4` bento layouts, hairline specification grids, generous negative space or controlled operational density) while preserving symmetric outer viewport margins and equal card heights per row.
- **Atmospheric Texture Over Flat Chrome**: Create depth via layered luminance steps, subtle CSS `radial-gradient` light pools, fine grid hairlines, or delicate noise/grain — never oversized `filter: blur(128px)` DOM blobs that cause repaint lag.
- **Fixed Navbar Clearance**: Always give hero sections sufficient top clearance (`pt-28` to `pt-36`) under sticky/fixed headers so content never collides with navigation.

---

## 4. Restrained, High-Impact Motion & Implementation Craft
- **One Orchestrated Moment Over Scattered Noise**: Focus motion budget on one high-impact entrance choreography (staggered reveals with `animation-delay` or `design_motion` RK4 springs) and crisp state feedback (`transform`, `opacity` only — never `transition-all`) rather than bouncing every card. Always honor `@media (prefers-reduced-motion: reduce)`.
- **Match Complexity to Vision**: Maximalist or creative briefs deserve bespoke interactive canvases and layered choreography; minimalist or utilitarian dashboards demand razor-sharp alignment, keyboard speed, and restraint.
- **Icon & Component Discipline**:
  - Use clean inline `<svg viewBox="0 0 24 24">` for brand logos (never import deprecated brand icons like `Github`/`Twitter`/`Linkedin` from `lucide-react`).
  - Keep components modular (`< ~200` lines per file) with real working interactive state (tabs, filters, toggles, calculators, drawers).
- **Mandatory Verification Gate**: Before shipping, run `design_audit(action="gate")`, `design_audit(action="checklist")`, and verify desktop (`1440px`) + mobile (`390px`) layouts in `MiniBrowse` (`browser_qa_audit` + `browser_screenshot`).
