---
name: "unprompted"
description: "Art-directed 40-rule anti-slop web design specification & Delivery Gate (mocasus/unprompted): U-01..U-40 3-tier craft rules, 6 WCAG-verified industry archetypes (Atelier, Ledger, Press, Instrument, Nordic, Brutalist), during-build vs after-audit approval modes, Tailwind v4/shadcn token export, and hue-preserving WCAG 2.2 contrast discipline."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["unprompted", "unprompted gate", "u-01", "slop-audit", "design archetype", "atelier archetype", "ledger archetype", "instrument archetype", "nordic archetype", "brutalist archetype", "wcag 2.2 contrast"]
allowed_tools: ["design_system", "design_audit", "browser_navigate", "browser_qa_audit", "browser_screenshot", "read_file", "write_file", "patch_file", "power_verify"]
always_apply: false
---

# Art-Directed Craft & 40-Rule Delivery Gate (`mocasus/unprompted`)

Eliminate statistical-average AI frontends through explicit visual direction, numbered mechanical rules (`U-01`–`U-40`), and a mandatory closing Delivery Gate.

## 1. Visual Direction Hierarchy & 6 WCAG-Verified Archetypes
1. Always ground in workspace **`DESIGN.md`** first (or extract tokens from a user-supplied reference URL).
2. If no `DESIGN.md` exists, choose one concrete domain archetype (emitting CSS variables, Tailwind v4 `@theme`, and shadcn tokens with **90% calibrated tinted neutral / <= 10% single decisive accent** — avoid raw `#fff`/`#000` glare or muddy `#0f172a` slate soup):
   - **Atelier** — warm tactile craft, serif display, editorial whitespace
   - **Ledger** — dense financial/tabular clarity, crisp hairlines, `tabular-nums`
   - **Press** — publication hierarchy, strong typographic contrast, `55ch–68ch` measure
   - **Instrument** — precision technical/developer telemetry, mono labels, 1px rules
   - **Nordic** — quiet architectural minimalism, restrained luminance steps
   - **Brutalist** — raw high-contrast geometric structure, zero soft shadows

## 2. Core Craft Rules (`U-01`–`U-40`)
- **Tier 1 Hard Blockers (`FAIL` immediately)**:
  - `U-01..U-04`: Zero default indigo/purple/pink AI gradients, zero `bg-clip-text text-transparent` rainbow headings, zero decorative `blur-2xl`/`blur-3xl` glow orbs, zero `[Sparkle Pill -> Centered Gradient H1 -> 2 Buttons -> 3 Icon Cards]` templates.
  - `U-05..U-08`: Zero invented metrics (`"10,000+ teams"`), zero hype copy (`Supercharge`, `Unleash`, `Seamlessly`, `Revolutionize`, `Elevate your`), zero decorative emoji crutches (`✨🚀⚡`), zero `Lorem ipsum`/`Acme Corp`.
  - `U-09..U-12`: WCAG 2.2 `>= 4.5:1` body contrast (fix via hue-preserving lightness/chroma shifts), native `<button>`/`<a href>` with `:focus-visible`, zero horizontal overflow (`320px`–`1920px+`), and `DESIGN.md` alignment.
- **Tier 2 Structural Craft**:
  - `U-13..U-18`: Escape identical card grids; max 1 `backdrop-blur` (sticky nav or modal); tight display tracking (`-0.02em` to `-0.04em`, leading `1.0–1.12`); `55ch–68ch` prose measure; `font-variant-numeric: tabular-nums` on all prices/metrics/tables.
  - `U-19..U-28`: Zero rubbery `hover:scale-105`/`110`; `@media (prefers-reduced-motion: reduce)`; explicit persistent `<label>` on every input; `>= 44x44px` mobile touch targets; responsive data reflow `< 640px`; concrete verb-object button microcopy (never `"Get Started"`/`"Learn More"`); zero AI cadence (`"Not just X, it's Y"`) or ASCII banner comments (`// === ... ===`).

## 3. Operating Modes & Closing Delivery Gate
- **Build Mode (`during`)**: Apply rules during generation and close every substantive UI turn with a concise **Delivery Gate** report citing `design_audit(action="gate")` + `design_audit(action="contrast")` + live viewport checks.
- **Audit Mode (`after`)**: Report exact `[U-xx] file:line` defects first, wait for user approval before bulk rewrites, apply surgical fixes, and re-verify to `GATE: PASS`.
