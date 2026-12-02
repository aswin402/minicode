//! Native built-in GreenSock Animation Platform (`greensock/gsap-skills`) skill pack.
//!
//! Complements the core `gsap` (`gsap-core`) skill in [`crate::vault::builtin`] with the
//! remaining 7 official modular GSAP skill specifications so MiniVault auto-activates the
//! exact animation manual on demand via stack set-inclusion + BM25F.

use crate::vault::builtin::BuiltinSkillDef;

pub const GSAP_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "gsap-timeline",
        content: r#"---
name: "gsap-timeline"
description: "GSAP timeline sequencing, labels, relative position parameters, nested timeline factories, and playback control (greensock/gsap-skills)."
category: "ui-styling"
kind: "reference"
globs: ["*gsap*.*", "**/animations/**/*.ts", "**/animations/**/*.tsx"]
triggers: ["gsap-timeline", "gsap timeline", "timeline labels", "position parameter", "nested timeline", "choreography", "sequence animation"]
always_apply: false
---

# GSAP Timeline Choreography (`greensock/gsap-skills`)

## Core Invariants
1. **Single Timeline Over Timers**: Chain related entrance/exit steps in one `gsap.timeline({ defaults: { ease: "power3.out", duration: 0.6 } })` instead of staggered `setTimeout` calls or disconnected `delay:` offsets.
2. **Relative Position Parameters**: Anchor steps using relative syntax rather than brittle absolute timestamps:
   - `"<"` starts simultaneously with the previous tween; `"<0.15"` starts 0.15s after the previous tween begins.
   - `"-=0.25"` overlaps the previous tween's end by 0.25s; `"+=0.2"` inserts a 0.2s gap.
   - Use named labels (`tl.addLabel("heroReady")`, then `"heroReady+=0.1"`) for multi-branch scenes.
3. **Composable Factory Functions**: Build complex scenes from small pure functions that return child timelines (`master.add(introTl()).add(cardsTl(), "-=0.2")`), never mutating shared global timelines.
4. **Reusable Playback Control**: Create interaction timelines `paused: true` and drive them via `.play()`, `.reverse()`, `.timeScale()`, or `.progress()` instead of recreating tweens on every hover/click.

## Anti-Patterns
- Never attach a `ScrollTrigger` to a child tween nested inside a parent timeline (triggers belong only on the root timeline or standalone `ScrollTrigger.create()`).
- Never duplicate identical `duration`/`ease` fields across 10 consecutive `.to()` calls; configure `defaults` on the timeline.
"#,
    },
    BuiltinSkillDef {
        name: "gsap-scrolltrigger",
        content: r#"---
name: "gsap-scrolltrigger"
description: "GSAP ScrollTrigger rules for scrub vs toggleActions, pinning architecture, horizontal scroll containerAnimation, refresh dynamics, and cleanup (greensock/gsap-skills)."
category: "ui-styling"
kind: "reference"
globs: ["*gsap*.*", "**/animations/**/*.ts", "**/animations/**/*.tsx"]
triggers: ["gsap-scrolltrigger", "scrolltrigger", "scroll trigger", "scrub", "toggleActions", "pinSpacing", "containerAnimation", "scroll animation", "pinned section"]
always_apply: false
---

# GSAP ScrollTrigger Engineering Rules (`greensock/gsap-skills`)

## Strict Invariants
1. **Explicit Registration**: Register once at module initialization via `gsap.registerPlugin(ScrollTrigger)` before constructing any trigger or timeline.
2. **Scrub vs `toggleActions` Mutual Exclusion**:
   - Use `scrub: true` or numeric smoothing (`scrub: 0.8`) for continuous scroll-linked motion.
   - Use `toggleActions: "play none none reverse"` for discrete threshold triggers.
   - **NEVER** combine `scrub` and `toggleActions` on the same ScrollTrigger instance.
3. **Pinning Architecture**:
   - When `pin: true` (or `pin: sectionEl`), animate the **inner child elements**, NEVER the pinned wrapper itself (transforming the pinned element breaks pin-spacer geometry).
   - Keep `pinSpacing: true` (default) unless intentionally building overlapping stacked panels.
   - Call `ScrollTrigger.sort()` if pinned triggers are created out of DOM order.
4. **Fake Horizontal Scroll**: Use `ease: "none"` on the horizontal translation tween and pass that tween as `containerAnimation` to nested triggers inside horizontal panels.
5. **Dynamic Layout Refresh & Production Hygiene**:
   - Call `ScrollTrigger.refresh()` after async fonts (`document.fonts.ready`), image loads, accordions, or dynamic height changes.
   - Always remove `markers: true` before finalizing code.
   - Use `fastScrollEnd: true` and `preventOverlaps: true` on rapid-scroll marketing pages to prevent stacked entrance collisions.

## Anti-Patterns
- Never place a `scrollTrigger` config inside a nested child tween of a timeline — bind `scrollTrigger` strictly to the root `gsap.timeline({ scrollTrigger: ... })` or `ScrollTrigger.create(...)`.
- Never use `window.addEventListener("scroll", ...)` alongside ScrollTrigger when `onUpdate: (self) => self.progress` suffices.
"#,
    },
    BuiltinSkillDef {
        name: "gsap-react",
        content: r#"---
name: "gsap-react"
description: "Official @gsap/react useGSAP hook, container scoping, contextSafe event handlers, and React 19 StrictMode cleanup invariants (greensock/gsap-skills)."
category: "ui-styling"
kind: "reference"
globs: ["*gsap*.*", "**/animations/**/*.tsx"]
triggers: ["gsap-react", "useGSAP", "@gsap/react", "contextSafe", "react gsap", "gsap strictmode", "gsap cleanup react"]
always_apply: false
---

# GSAP + React Integration (`greensock/gsap-skills`)

## Core Invariants
1. **Always Use `useGSAP()` from `@gsap/react`**:
   - Register `gsap.registerPlugin(useGSAP)` alongside any plugins (`ScrollTrigger`, `Flip`, etc.).
   - Wrap all component mount animations in `useGSAP(() => { ... }, { scope: containerRef, dependencies: [...] })` so GSAP automatically creates and reverts a `gsap.context()` on unmount and React 18/19 StrictMode double-invocation.
2. **Scoped Selector Ergonomics**: Pass `{ scope: containerRef }` to `useGSAP` so string selectors (`".card"`, `"[data-anim='hero']"`) match exclusively inside the component subtree without managing arrays of refs.
3. **Wrap Event-Driven Tweens with `contextSafe`**:
   - Tweens triggered inside `onClick`, `onPointerEnter`, or async handlers run outside the initial `useGSAP` execution window and will NOT auto-revert unless wrapped:
   - `const { contextSafe } = useGSAP({ scope: containerRef });`
   - `const onToggle = contextSafe(() => { gsap.to(".drawer", { x: 0, duration: 0.35 }); });`
4. **StrictMode `gsap.from()` Safety**: Never run raw `gsap.from()` inside an uncleaned `useEffect` — React StrictMode runs the effect twice and locks elements at the `from` opacity (`0`). `useGSAP()` (or `gsap.context().revert()`) eliminates this completely.
5. **Responsive & Reduced Motion**: Combine `useGSAP` with `gsap.matchMedia()` inside the hook so desktop-only parallax/pinning cleanly reverts on mobile viewports and honors `(prefers-reduced-motion: reduce)`.

## Anti-Patterns
- Never mutate DOM styles directly via `ref.current.style` for properties animated by GSAP; use `gsap.set()` so GSAP's transform cache stays consistent.
- Never forget `revertOnUpdate: true` when re-running a `useGSAP` hook whose `dependencies` rebuild timelines or ScrollTriggers.
"#,
    },
    BuiltinSkillDef {
        name: "gsap-frameworks",
        content: r#"---
name: "gsap-frameworks"
description: "GSAP lifecycle scoping and gsap.context() cleanup patterns for Vue 3, Nuxt, Svelte 5, SvelteKit, and Astro view transitions (greensock/gsap-skills)."
category: "ui-styling"
kind: "reference"
globs: ["*gsap*.*", "**/animations/**/*.vue", "**/animations/**/*.svelte"]
triggers: ["gsap-frameworks", "gsap vue", "gsap nuxt", "gsap svelte", "gsap astro", "gsap.context", "onMounted gsap", "onMount gsap"]
always_apply: false
---

# GSAP Non-React Framework Lifecycles (`greensock/gsap-skills`)

## Core Invariants
1. **Universal `gsap.context(fn, rootEl)` Scoping**: Every framework component must bind all tweens, timelines, and ScrollTriggers inside a scoped `gsap.context()` and call `ctx.revert()` during teardown so route transitions leave zero orphaned triggers or inline styles.
2. **Vue 3 / Nuxt**:
   - Initialize `ctx = gsap.context(() => { ... }, rootRef.value)` inside `onMounted` (never during SSR setup; guard plugin registration with `if (import.meta.client)` in Nuxt).
   - Call `ctx?.revert()` inside `onUnmounted`.
3. **Svelte / SvelteKit**:
   - Run `const ctx = gsap.context(() => { ... }, rootEl); return () => ctx.revert();` inside `onMount` (or Svelte 5 `$effect(() => { const ctx = gsap.context(...); return () => ctx.revert(); })`).
4. **Astro & View Transitions**:
   - Bind initialization to `astro:page-load` and teardown `ctx.revert()` on `astro:before-swap` so MPA soft navigations cleanly reset ScrollTrigger measurements.

## Anti-Patterns
- Never reference `window`, `document`, or register DOM-dependent plugins at top-level module scope in SSR bundles without client guards.
- Never rely on `gsap.killTweensOf("*")` globally; always revert only the component's own `gsap.context()`.
"#,
    },
    BuiltinSkillDef {
        name: "gsap-plugins",
        content: r##"---
name: "gsap-plugins"
description: "GSAP free plugin suite registration and patterns: Flip, SplitText, ScrollSmoother, Draggable, Observer, MorphSVG, DrawSVG, and ScrollToPlugin (greensock/gsap-skills)."
category: "ui-styling"
kind: "reference"
globs: ["*gsap*.*", "**/animations/**/*.ts", "**/animations/**/*.tsx"]
triggers: ["gsap-plugins", "Flip.getState", "SplitText", "ScrollSmoother", "Draggable", "MorphSVG", "DrawSVG", "ScrollToPlugin", "gsap.registerPlugin", "Observer"]
always_apply: false
---

# GSAP Official Plugin Suite (`greensock/gsap-skills`)

All GSAP plugins (including SplitText, Flip, ScrollSmoother, MorphSVG, DrawSVG, Draggable, Observer, and InertiaPlugin) are 100% free under the standard GSAP license. Always call `gsap.registerPlugin(...)` once before use.

## Plugin Patterns
1. **Flip (Layout & Reparenting Transitions)**:
   - Strictly follow the 3-step sequence: `const state = Flip.getState(".item");` → apply DOM/class/grid/React state change → `Flip.from(state, { duration: 0.5, ease: "power2.inOut", stagger: 0.04, absolute: true })`.
2. **SplitText (Kinetic Typography)**:
   - Wait for `document.fonts.ready` before splitting lines to avoid wrong line breaks.
   - Use `autoSplit: true` + `onSplit(self)` when wrapping responsive headlines so resize reflows rebuild cleanly, and preserve accessibility (`aria-label` on parent, `aria-hidden` on split spans).
3. **ScrollSmoother**:
   - Requires fixed outer `#smooth-wrapper` and inner `#smooth-content` containers; keep `position: fixed` elements outside `#smooth-content`.
4. **Draggable & Observer**:
   - Pair `Draggable.create(el, { type: "x", bounds, inertia: true })` for physical drag/carousel controls; use `Observer.create()` for wheel/touch/pointer intent gestures without hijacking native scroll unnecessarily.
5. **SVG Plugins (`MorphSVG`, `DrawSVG`)**:
   - Use explicit SVG `fill="none"` (NEVER `fill="transparent"` — GSAP cannot reliably interpolate `"transparent"` across SVG attributes).
   - Pair `DrawSVG` strokes with explicit `stroke` and `stroke-width`.
6. **ScrollToPlugin**: Use `gsap.to(window, { scrollTo: { y: "#section", offsetY: 72 }, duration: 0.7, ease: "power2.out" })` with `autoKill: true` so user scrolling immediately yields control.
"##,
    },
    BuiltinSkillDef {
        name: "gsap-performance",
        content: r#"---
name: "gsap-performance"
description: "High-frame-rate GSAP performance optimization: GPU transforms, quickTo/quickSetter pointer tracking, overwrite auto, avoiding layout thrashing (greensock/gsap-skills)."
category: "ui-styling"
kind: "reference"
globs: ["*gsap*.*", "**/animations/**/*.ts", "**/animations/**/*.tsx"]
triggers: ["gsap-performance", "quickTo", "quickSetter", "layout thrashing", "60fps", "jank", "overwrite auto", "lagSmoothing", "force3D", "pointermove gsap"]
always_apply: false
---

# GSAP Performance & Frame-Rate Hygiene (`greensock/gsap-skills`)

## Core Invariants
1. **Compositor-Only Properties**: Animate `x`, `y`, `xPercent`, `yPercent`, `scale`, `rotation`, and `autoAlpha`/`opacity`. Never animate layout-triggering CSS properties (`width`, `height`, `top`, `left`, `margin`, `padding`, `border-width`) during high-frequency tweens or scroll scrubs — use `Flip` plugin if layout geometry must change.
2. **High-Frequency Input (`quickTo` & `quickSetter`)**:
   - For `pointermove`, magnetic buttons, or custom cursors, create `const xTo = gsap.quickTo(el, "x", { duration: 0.3, ease: "power3" })` once outside the listener and call `xTo(e.clientX)` per event — NEVER spawn a new `gsap.to()` on every mousemove frame.
   - For zero-easing frame-locked updates, use `gsap.quickSetter(el, "x", "px")`.
3. **Conflict Prevention (`overwrite: "auto"`)**: Set `overwrite: "auto"` on interactive hover/focus/toggle tweens so rapid pointer entry/exit never creates competing tweens fighting over the same property.
4. **Filter & Layer Restraint**: Avoid animating heavy `filter: blur(...)`, `backdrop-filter`, or large `box-shadow` spreads on every scroll frame. Reserve `will-change: transform` strictly for actively animating elements (too many promoted layers exhaust GPU memory).
5. **Respect Reduced Motion**: Wrap non-essential motion in `gsap.matchMedia().add("(prefers-reduced-motion: no-preference)", ...)` so accessibility preferences short-circuit animations with zero wasted frames.
"#,
    },
    BuiltinSkillDef {
        name: "gsap-utils",
        content: r#"---
name: "gsap-utils"
description: "GSAP utility functions (clamp, mapRange, interpolate, snap, wrap, random, distribute, pipe, toArray, selector) for clean animation math (greensock/gsap-skills)."
category: "ui-styling"
kind: "reference"
globs: ["*gsap*.*", "**/animations/**/*.ts", "**/animations/**/*.tsx"]
triggers: ["gsap-utils", "gsap.utils", "mapRange", "gsap clamp", "gsap interpolate", "gsap snap", "gsap wrap", "gsap pipe", "gsap distribute", "gsap toArray"]
always_apply: false
---

# GSAP Built-In Math & DOM Utilities (`greensock/gsap-skills`)

Prefer GSAP's battle-tested composable utilities over hand-rolled math or brittle `Array.from(document.querySelectorAll(...))` boilerplate.

## High-Value Utilities
1. **Range & Value Mapping**:
   - `gsap.utils.clamp(min, max, value)` — constrains values cleanly (curried when 3rd arg omitted).
   - `gsap.utils.mapRange(inMin, inMax, outMin, outMax, value)` — maps scroll progress or pointer coordinates into target transform ranges.
   - `gsap.utils.normalize(min, max, value)` — converts arbitrary range into `0..1` progress.
   - `gsap.utils.interpolate(start, end, progress)` — interpolates numbers, colors, strings with units, or objects.
2. **Snapping, Cycling & Randomness**:
   - `gsap.utils.snap(incrementOrArray, value)` — snaps carousel/slider positions to steps or discrete stops.
   - `gsap.utils.wrap(arrayOrMin, max)` / `gsap.utils.wrapYoyo(...)` — cycles infinitely through palette arrays or indices.
   - `gsap.utils.random(min, max, snapIncrement, returnFunction)` — deterministic stepped random values for organic stagger motion.
3. **Functional Composition (`pipe`)**:
   - Chain curried transforms into a single reusable function:
   - `const mapPointer = gsap.utils.pipe(gsap.utils.clamp(0, window.innerWidth), gsap.utils.mapRange(0, window.innerWidth, -24, 24), gsap.utils.snap(1));`
4. **Scoped DOM Selection**:
   - `gsap.utils.toArray<HTMLElement>(".panel", containerRef.current)` — returns a real typed array for `.forEach(...)`.
   - `const q = gsap.utils.selector(containerRef);` — creates a scoped query helper for component subtrees.
"#,
    },
];
