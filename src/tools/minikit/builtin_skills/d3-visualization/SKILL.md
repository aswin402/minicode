---
name: "d3-visualization"
description: "Interactive D3.js data visualization engineering (ComposioHQ/awesome-claude-skills): modern .join() data binding, responsive SVG viewBox/ResizeObserver, accessible colorblind-safe scales, tabular-nums axes, keyboard/hover tooltips, and Canvas fallback for >5k points."
category: "frontend"
kind: "reference"
globs: ["*d3*.ts", "*d3*.tsx", "*d3*.js", "**/charts/**/*.tsx"]
triggers: ["d3-visualization", "d3.js", "d3js", "d3 chart", "data visualization", "force graph", "choropleth", "treemap", "svg chart", "interactive chart"]
allowed_tools: ["design_system", "design_audit", "write_file", "patch_file", "browser_navigate", "browser_screenshot"]
always_apply: false
---

# Interactive D3.js Data Visualization Standards (`ComposioHQ/awesome-claude-skills`)

## Invariants
1. **Modern Data Joins & Pure React/Vue Boundaries**:
   - In imperative D3 code, always use the unified `selection.join(enter => ..., update => ..., exit => ...)` pattern with explicit key functions (`d => d.id`) rather than legacy `.enter().append()` leaks.
   - In React/Vue/Svelte apps, prefer letting the framework render SVG elements while using D3 strictly for pure math (`d3-scale`, `d3-shape`, `d3-array`, `d3-hierarchy`, `d3-geo`), reserving `useRef` + `d3.select` for `d3-zoom`, `d3-brush`, or `d3-force`.
2. **Responsive Geometry & Typography**:
   - Drive container sizing via `ResizeObserver` or explicit `viewBox="0 0 width height"`, reserve consistent margin conventions (`{ top, right, bottom, left }`) so axis labels never clip, and style every numeric tick/tooltip with `font-variant-numeric: tabular-nums`.
3. **Accessibility, Contrast & Scale Performance**:
   - Choose colorblind-safe, high-contrast palettes (`>= 4.5:1` for text labels, `>= 3:1` for data marks), add `<title>`/`<desc>` or `aria-label` summaries, and provide keyboard-focusable hover/tooltip targets.
   - Switch from SVG DOM nodes to HTML5 `<canvas>` (with quadtree hit-testing via `d3-quadtree`) whenever rendering `> 3,000–5,000` simultaneous marks to keep zoom/pan at 60fps.
4. **Visual Verification**: Inspect rendered desktop + mobile chart layouts via `MiniBrowse` (`browser_screenshot`) to verify zero overlapping ticks, clipped legends, or empty domains.
