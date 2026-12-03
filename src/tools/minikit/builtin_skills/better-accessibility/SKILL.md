---
name: "better-accessibility"
description: "WCAG 2.2 Level A/AA accessibility review & remediation standards (jakubkrehel/skills): keyboard-only + screen-reader two-walk audit, native elements first, :focus-visible (3:1 + sticky-chrome clearance), APG key maps & roving tabindex, <dialog>/inert focus traps, 24x24/44x44 hit targets, validate-on-submit, stable live regions, reduced motion, and 200% zoom/320px reflow."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["better-accessibility", "wcag 2.2", "a11y audit", "keyboard accessibility", "screen reader audit", "focus-visible", "roving tabindex", "aria-live", "24x24 target", "320px reflow"]
allowed_tools: ["design_audit", "browser_qa_audit", "browser_inspect_dom", "read_file", "patch_file"]
always_apply: false
---

# WCAG 2.2 Accessibility Engineering (`jakubkrehel/skills`)

Perform two mental/live walks on every interactive surface: (1) **Keyboard-only** (complete every flow without a mouse) and (2) **Screen-reader** (every control exposes an accurate name, role, and state). Cite exact WCAG 2.2 Level A/AA criteria for every finding.

## Non-Negotiable WCAG 2.2 Invariants
1. **First Rule of ARIA (Native Elements First)**: Use `<button>` for actions, `<a href>` for navigation (supporting Cmd/Ctrl/middle-click), `<dialog>.showModal()` for modals — never `<div onClick>`. Use native `disabled` when unavailable (reserve `aria-disabled="true"` only when focus must remain, explicitly blocking handlers).
2. **Visible Focus & Sticky-Chrome Clearance (1.4.11, 2.4.11)**:
   - Style `:focus-visible` (never bare `:focus`, never `outline: none` without a verified `>= 3:1` replacement against every adjacent color and forced-colors support).
   - Ensure focused elements never scroll behind sticky headers/footers (`scroll-padding-block-start`).
3. **Full Keyboard & Focus Management**:
   - Implement ARIA APG maps (`Escape` closes overlays, arrows navigate composite widgets via roving `tabindex="0"/"-1"` or `aria-activedescendant`, zero positive `tabindex`).
   - Trap focus inside modals (`<dialog>` or `inert` background + `role="dialog" aria-modal="true"`), move focus inside on open, restore to trigger on close, and update `document.title` + move focus to `<main>`/`<h1>` on SPA route changes.
4. **Targets, Forms & Errors (2.5.7, 2.5.8)**:
   - Minimum `24×24px` AA hit area (`44×44px` touch / `40×40px` desktop when density allows) without overlapping hit zones; add `pointer-events: none` to decorative glows; provide single-pointer button/menu alternatives for every drag interaction.
   - Pair every input with `<label for>` (placeholders are never labels), valid `autocomplete`/`name`/`inputmode`, and never block paste.
   - **Validate on Submit** (never lock submit behind `disabled={!isValid}` except explicit type-to-confirm destructive dialogs); mark failing fields `aria-invalid="true"` + `aria-describedby`, and focus the first invalid field.
5. **Accessible Names, Contrast, Motion & Live Regions**:
   - Icon-only buttons need verb-first `aria-label`; decorative elements get `aria-hidden="true"` (never on focusable nodes) and `alt=""` on decorative `<img>`.
   - Contrast minimums (`better-colors` measures): `4.5:1` body text (1.4.3), `3:1` large text (`>=24px` or `18.67px` bold) & UI component boundaries (1.4.11); never convey status by color alone (1.4.1).
   - Gate transform/blur/scale animations under `@media (prefers-reduced-motion: no-preference)`, provide visible pause controls for >5s motion/auto-updates (2.2.2), and render persistent empty `role="status"` / `role="alert"` containers BEFORE injecting dynamic text.
   - Survive `200%` text resize (1.4.4) and `320px` reflow without horizontal scroll (1.4.10); never set `user-scalable=no` or `maximum-scale=1`.
