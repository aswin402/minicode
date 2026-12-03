---
name: "better-ui"
description: "Exact-value UI surface & icon polish standards (jakubkrehel/skills): concentric border radius (outer = inner + padding + border), optical alignment nudges, layered elevation shadows + forced-colors transparent border, oklch(0 0 0 / 0.1) inset image outlines, @media (hover: hover), overscroll-behavior: contain, and currentColor weight-matched icons."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["better-ui", "ui polish", "concentric border radius", "optical alignment", "image outline", "layered shadows", "overscroll-behavior", "icon stroke weight", "hover capability"]
allowed_tools: ["design_audit", "read_file", "patch_file", "browser_screenshot"]
always_apply: false
---

# Exact-Value UI Surface & Icon Polish (`jakubkrehel/skills`)

Apply exact surface and icon craft once interaction and accessibility are sound. Preserve deliberate project-wide style choices; flag inconsistencies where the same detail is implemented two different ways.

## Exact Surface & Icon Rules
1. **Concentric Nested Border Radius**: Where nested surfaces share an even inset (`<= 24px` padding), set `outer_radius = inner_radius + padding + border_width` (never apply identical `rounded-lg` to both parent card and padded child). Beyond `24px` or asymmetric padding, treat layers as separate surfaces with their own radius tokens.
2. **Optical Alignment**: When geometric centering looks visually off, nudge by eye: trim `2px` padding on a button's icon side, shift play triangles slightly toward their point, and balance asymmetric icon viewBoxes directly inside the SVG.
3. **Shadows for Elevation, Borders for Structure**: Use layered transparent `box-shadow` rings for depth; keep structural borders on dividers, table cells, selected states, and form inputs (`>= 3:1` non-text contrast). Always pair shadow-only rings with `border: 1px solid transparent` so Windows Forced-Colors mode still renders an edge.
4. **Pure Black/White Inset Image Outlines**: Give content photographs/images a `1px` inset outline using `oklch(0 0 0 / 0.1)` (`outline-black/10`) in light mode and `oklch(1 0 0 / 0.1)` (`dark:outline-white/10`) in dark mode — never tinted slate/zinc/accent outlines that leave colored edge fringes. Skip transparent logos/illustrations.
5. **Hover Gating & Tap Highlight**: Gate hover-only states inside `@media (hover: hover)` (Tailwind v4 compiles `hover:` this way automatically; plain CSS and Tailwind v3 do not) so touch taps never latch stuck hover styling. Add `-webkit-tap-highlight-color: transparent` on custom pressed controls.
6. **Contain Overlay Scroll**: Add `overscroll-behavior: contain` to every scrollable dialog, drawer, menu, and side panel so scroll momentum never bleeds to the page behind.
7. **Icons — Single SVG, Weight-Matched Strokes, RTL Mirroring**: Track adjacent text weight (`1.5px` stroke at 400 up to `2.5px` at 700), stick to one icon library per surface, color via `currentColor` (outline default, filled active — never hardcoded `#hex` or duplicate assets), and mirror only directional icons under `dir="rtl"`.
