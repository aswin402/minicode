---
name: "better-motion"
description: "Exact-value UI motion & interaction physics standards (jakubkrehel/skills): frequency-based motion gating, size-scaled durations (150/250/350-450ms), zero-bounce duration springs, trigger-origin scaling, 0.96 press scale, 100ms infrequent staggers, contextual icon cross-fade, unique layoutId, AnimatePresence modes, and ResizeObserver height animation."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["better-motion", "ui motion values", "press scale 0.96", "spring bounce 0", "icon cross-fade", "transform-origin trigger", "animate height ResizeObserver", "AnimatePresence mode", "high-frequency motion"]
allowed_tools: ["design_motion", "design_audit", "read_file", "patch_file"]
always_apply: false
---

# Exact-Value Interface Motion (`jakubkrehel/skills`)

First ask whether an element should move at all — **removing noisy animation is a valid fix**. Always leave a persistent static cue (color, icon, label) alongside motion and respect `prefers-reduced-motion` (`better-accessibility`).

## Frequency, Timing & Physics Rules
1. **Frequency Gating**: Keystrokes, table row hovers, and tab body swaps change instantly (or `<= 150ms` opacity/background). High-frequency menus (context menus, command palettes) skip opening animations and animate only on close; reserve expressive motion for infrequent moments (first load, success, empty states).
2. **Transitions/Springs Over Keyframes**: Use CSS transitions or motion-library springs for interactive states so mid-flight reversals retarget smoothly; reserve `@keyframes` for one-shot sequences.
3. **Duration Follows Element Size (Faster Exits)**:
   - Tooltips / small elements: `150ms` enter
   - Dropdowns / menus: `250ms` enter (`150ms` exit)
   - Modals / drawers / panels: `350ms–450ms` enter (shorter exit)
4. **Easing & Zero-Bounce Duration Springs**:
   - Enters/exits/state changes use `ease-out`; continuous loops use `linear`; never use springs for pure color/opacity fades.
   - Physical objects (sheets, morphs, drags, sliders) use `{ type: "spring", duration: 0.3, bounce: 0 }` (`0.3` small swaps, `0.4` tab indicators, `0.45` drawers) — CSS fallback: `cubic-bezier(0.2, 0, 0, 1)`. Share surface springs via `MotionConfig`.
5. **Scale, Origin & Travel Distance**:
   - Popovers/tooltips enter from `0.96–0.97` with `transform-origin` anchored at the trigger; modals enter from `0.98–0.99` and exit to `0.99`.
   - Travel distances: text swap `4px`, page transition `8px`, dropdowns/tooltips `8–32px`, side sheets up to `70%` of self dimension.
   - **Press Scale**: Active buttons scale to `0.96` over `150ms` `ease-out` (never on disabled buttons; support a `static` opt-out).
6. **Staggers, Exits, Icon Swaps & Layout**:
   - Infrequent semantic entrances stagger by `100ms` (`opacity`, `4px` blur, `12px` `translateY`, `300ms` `ease-out`); exits run `150ms` (`4px` blur, `-12px` `translateY`).
   - State-swap `AnimatePresence` sets `initial={false}` so mount does not animate; pick `sync` (distinct spots), `wait` (sequential swap), or `popLayout` (in-place cross-fade) with changing `key`.
   - Contextual icon swaps (play/pause, copy/copied): scale `0.25 -> 1`, opacity `0 -> 1`, blur `4px -> 0px` over `0.3s` spring (or `300ms` `cubic-bezier(0.2, 0, 0, 1)`).
   - Give every shared-element pair a unique `layoutId` (omit `initial`/`exit` on `layoutId` elements; pass differing `borderRadius` via `animate`). Animate dynamic container height by measuring an inner wrapper with `ResizeObserver`.
