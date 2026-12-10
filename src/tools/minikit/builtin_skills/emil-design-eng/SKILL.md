---
name: "emil-design-eng"
description: "Design engineering craft & interaction physics canon (emilkowalski/skills): custom cubic-bezier tokens (--ease-out quint, --ease-in-out, --ease-drawer), <300ms timing budgets, spring-vs-bezier interruptibility rules, 1:1 gesture tracking, and zero layout shift."
version: "1.0.0"
author: "minicode (inspired by emilkowalski/skills)"
category: "ui-styling"
domain: "frontend"
kind: "workflow"
aliases: ["emilkowalski", "fix-layout-shift", "gestures", "emil-skills"]
triggers: ["emil-design-eng", "emilkowalski", "emil kowalski", "cubic-bezier(0.23, 1, 0.32, 1)", "fix-layout-shift", "interruptible animation", "1:1 gesture tracking", "300ms rule"]
allowed_tools: ["read_file", "patch_file", "design_motion", "design_audit"]
---

# Design Engineering Craft (`emilkowalski/skills`)

Treat motion, micro-interactions, and layout stability as core engineering invariants rather than decorative afterthoughts.

## 1. Custom Easing Tokens (Replace Weak CSS Defaults)
- **Never use `ease-in` for UI entrances or interactive responses**—starting slowly adds perceived latency right when the user acts.
- **Default to strong `ease-out`** for entrances, popovers, dropdowns, and exits:
  `--ease-out: cubic-bezier(0.23, 1, 0.32, 1);`
- **Use `ease-in-out` only for elements already on screen moving or morphing position**:
  `--ease-in-out: cubic-bezier(0.77, 0, 0.175, 1);`
- **Use iOS-style drawer physics for sheets and panels**:
  `--ease-drawer: cubic-bezier(0.32, 0.72, 0, 1);`

## 2. The 300ms Speed Budget & Spring vs Bezier
- Keep frequent UI transitions fast and snappy:
  - Micro-feedback (buttons, switches, press scales): `100ms–150ms`
  - Menus, tooltips, popovers, dropdowns: `150ms–250ms`
  - Large surfaces (modals, drawers, sheets): `250ms–400ms`
- **Choose Cubic-Bezier** for short, deterministic, non-gesture transitions (opacity, color, small popovers).
- **Choose Spring Physics** whenever an interaction is gesture-driven, interruptible mid-flight, or must inherit pointer velocity (draggable sheets, re-tappable toggles, shared-layout tabs).

## 3. 1:1 Gestures & Zero Layout Shift (`fix-layout-shift`)
- Draggable controls must track the pointer 1:1 with zero lag, apply subtle rubber-band resistance past boundaries, and project release velocity cleanly into the settling spring.
- Eliminate Cumulative Layout Shift (CLS): reserve explicit aspect ratios (`aspect-ratio`) for media, stabilize dynamic numbers with `font-variant-numeric: tabular-nums`, avoid late-loading webfont reflows, and animate only GPU-composited `transform` and `opacity` (never `top`/`left`/`width`/`height` on hot paths).
