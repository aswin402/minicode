---
name: "design-review"
description: "Senior-level numerical UI craft critique (superfuture/design-review): audits layouts against hard quantitative specs (WCAG AA/AAA contrast, line-height, 60-75ch measure, >=44px tap targets, <300ms motion, spacing rhythm) and outputs a prioritized P0-P3 fix list."
version: "1.0.0"
author: "minicode (inspired by superfuture/design-review)"
category: "ui-styling"
domain: "frontend"
kind: "workflow"
aliases: ["superfuture-design-review", "superfuture"]
triggers: ["design-review", "superfuture", "superfuture/design-review", "senior design critique", "quantitative ui audit", "tap target audit", "p0 p3 design review"]
allowed_tools: ["read_file", "design_audit", "browser_qa_audit", "browser_screenshot"]
---

# Senior Quantitative Design Review (`superfuture/design-review`)

Deliver an opinionated, senior-level design critique grounded in hard measurable thresholds rather than vague aesthetic platitudes.

## 1. Quantitative Craft Checklist
Audit every rendered view and its underlying tokens/CSS against strict numerical specs:
- **Contrast**: Body text `>= 4.5:1` (WCAG AA), large headings / UI icons / focus rings `>= 3.0:1`, critical primary copy targeting `7.0:1` where feasible.
- **Typography & Measure**: Body copy `15px–18px` (`16px` minimum on mobile inputs to prevent iOS zoom), line-height `1.45–1.65` for prose and `1.05–1.2` for display headings, reading line measure constrained to `60ch–75ch`.
- **Touch & Pointer Ergonomics**: Interactive hit targets at least `44px × 44px` on touch devices (`32px–36px` minimum on dense desktop toolbars) with clear `:focus-visible` states.
- **Spacing Rhythm & Motion**: Consistent 4px/8px spatial rhythm with clear visual grouping (outer gaps `>= 2×` inner gaps), and UI transitions strictly under `300ms` with `ease-out` or springs.

## 2. Prioritized Actionable Report Format
Group findings strictly by severity so fixes land in impact order:
1. **P0 — Blocking**: Broken layout/overflow, illegible contrast, inaccessible keyboard/focus traps, clipped controls.
2. **P1 — High-Impact Hierarchy**: Weak primary CTA focal point, cramped grouping, misaligned visual grid, inconsistent token usage.
3. **P2 — Polish**: Micro-interaction easing, optical alignment, tabular numerals, hover/empty-state completeness.
- Cite the exact file/component, observed metric vs target spec, and the minimal concrete code fix for every item.
