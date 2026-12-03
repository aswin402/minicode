---
name: "better-layout"
description: "Spatial structure, responsive & RTL layout standards (jakubkrehel/skills): group with space (>=2x outer gap), shared edges, logical CSS properties for RTL mirroring, DOM-matched visual order, <=3 secondary actions, scroll-edge cues, viewport-fit=cover + safe-area insets, minmax(0,1fr)/100dvh, @container queries, and i18n text-growth resilience."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["better-layout", "layout audit", "logical css properties", "rtl layout", "container queries", "scroll-padding-block-start", "minmax(0, 1fr)", "group with space", "i18n text expansion"]
allowed_tools: ["design_audit", "browser_qa_audit", "browser_screenshot", "read_file", "patch_file"]
always_apply: false
---

# Resilient Layout, Grouping & RTL Structure (`jakubkrehel/skills`)

Design spatial structure that holds up across resizing, `320px` viewports, `200%` zoom, long translations (e.g., German), and `dir="rtl"` mirroring.

## Structural Layout Rules
1. **Group With Space First, Dividers Last**: Establish hierarchy via whitespace first, subtle background surfaces second, hairline dividers last. Keep the gap between groups `>= 2×` the gap inside a group (`8px` inside → `>= 16px` between).
2. **Controls Distinct & Shared Alignment Edges**: Give interactive controls clear visual affordances (shape, border, underline, toolbar zone) distinct from static copy. Align elements onto a small set of shared edges with consistent nesting steps (`16px` default).
3. **DOM Order Matches Visual Order**: Lead rows with identifying info and trail metadata/actions. Never scramble reading/tab order using CSS `order`, `flex-direction: row-reverse`, or arbitrary grid placement.
4. **Action Density & Hidden-Content Cues**: Keep one primary action per view; collapse `> 3` secondary actions into a menu. Give every horizontally scrollable or collapsed region a visible cue (`16–32px` peek of the next item or explicit disclosure control) and provide a keyboard-reachable way to read truncated values.
5. **Clearance & Edge Bleed**: Leave `>= 12px` between bordered controls and `>= 24px` between borderless icon/text controls. Inset content buttons inside mobile margins (`~16px`). Let backgrounds/media bleed to edges while text/controls respect `env(safe-area-inset-*)` (requires `viewport-fit=cover` in `<meta name="viewport">`). Set `scroll-padding-block-start` equal to any sticky header height.
6. **Logical Properties for RTL Mirroring**: Default to `margin-inline-start`, `padding-inline-end`, `inset-inline-start`, `float: inline-start`, and `text-align: start`. Reserve physical `left`/`right` only for physical safe-area insets (with explicit `[dir="rtl"]` overrides for `translateX` / `background-position`).
7. **Responsive & i18n Growth Resilience**:
   - Derive breakpoints from where content actually breaks and prefer `@container` (`container-type: inline-size` on definite-width wrappers) inside reusable components.
   - Always use `minmax(0, 1fr)` on grid tracks and `min-width: 0` on flex children; use `width: 100%` (never `100vw`); use `100dvh` (never rigid `100vh`); size text containers with `max-width`/`min-height` (never fixed `height` or rigid `width`) so translated strings expand without clipping.
