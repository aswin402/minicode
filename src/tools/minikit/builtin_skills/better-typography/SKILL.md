---
name: "better-typography"
description: "Measured web typography standards (jakubkrehel/skills): weight >=400 below 18px, CSS properties over raw OpenType tags, unitless role line-heights (1.1/1.2-1.3/1.5-1.6), 60-75ch measure, text-wrap balance/pretty, tabular-nums, 16px mobile inputs, text-box trim, root font-smoothing, and lang/dir/bdi."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["better-typography", "typography audit", "line-height by role", "tabular-nums", "text-wrap balance", "ios 16px input zoom", "60-75 characters measure", "text-box trim", "font-variant-numeric"]
allowed_tools: ["design_audit", "read_file", "patch_file"]
always_apply: false
---

# Measured Web Typography Standards (`jakubkrehel/skills`)

Apply exact typographic mechanics in the project's existing styling system without unsolicited typeface swaps.

## Exact Measured Rules
1. **Weights, Faces & Properties**:
   - Max 2–3 font families; pair for clear contrast (e.g., serif display + sans body, never two near-identical sans-serifs).
   - Below `18px`, ALWAYS use weight `400` or heavier; reserve `100–300` light weights for `>= 28px` display sizes. Load every face used so browsers never faux-synthesize bold/italic.
   - Prefer standard CSS properties over raw OpenType tags (`font-weight: 650`, `font-variant-numeric: tabular-nums`, `font-optical-sizing: auto`) so fallbacks stay intact.
2. **Scale, Line-Height, Tracking & Measure**:
   - Pair every semantic role (`text-body-sm`, etc.) with size + unitless line-height + weight; heading sizes descend with heading level.
   - **Unitless Line-Height**: Display `1.1`, headings `1.2–1.3`, body `1.5–1.6`, any text wrapping `>= 3` lines needs `>= 1.4`. Never use fixed `px` line-heights.
   - **Tracking in `em`**: Headings `>= 24px` take `-0.01em` to `-0.02em`; uppercase labels `<= 14px` take `0.05em`; body stays `0`; never set `font-kerning: none`.
   - **Measure & Floors**: Cap long-form prose at `60–75ch`; start body at `16px` (`1rem`), inputs/menus at `14px`, captions at `13px`, rarely below `12px`, sized in `rem` to respect user zoom.
3. **Wrapping, Figures, Punctuation & Mobile Inputs**:
   - `text-wrap: balance` on headings/short blurbs (`<= 6` lines); `text-wrap: pretty` on paragraphs; `overflow-wrap: break-word` for long URLs/IDs; `white-space: nowrap` on badges; `text-align: start` for UI text.
   - Apply `font-variant-numeric: tabular-nums` to timers, counters, prices, and numeric table columns (leave prose figures proportional).
   - Store natural case and style via `text-transform`; use real typographic punctuation (curly quotes, en dashes, `…`, `&nbsp;`) in rendered copy (straight quotes in code).
   - **Prevent iOS Input Zoom**: Keep mobile `<input>` text at `>= 16px` (`text-base sm:text-sm` or `16px` + `transform: scale()`).
   - **Polish & Bidi**: Set `text-underline-position: from-font`, apply `-webkit-font-smoothing: antialiased` once on `:root`, use `text-box: trim-both cap alphabetic` progressively in tight badges/buttons, set `lang`/`dir`, and wrap mixed-direction inline tokens in `<bdi>`.
