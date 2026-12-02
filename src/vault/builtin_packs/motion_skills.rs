//! Native built-in `iart-ai/motion-skills` Core Motion Design, Kinetic Typography,
//! Data Animation, Explainer Video, WebGL Shaders, Manim & Seamless Loop skill pack.
//!
//! Pairs directly with `minicode`'s native Rust `design_motion` physics/safe-area/loop engine
//! (`src/blocks/motion.rs`), `gsap` 8-module suite, and `openmotion` video studio.

use crate::vault::builtin::BuiltinSkillDef;

pub const MOTION_SKILLS_PACK: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "motion-design-fundamentals",
        content: r#"---
name: "motion-design-fundamentals"
description: "Core motion design discipline (iart-ai/motion-skills): Disney 12 animation principles for UI and video, natural spring/easing curves, duration hierarchy, stagger math, reduced motion, and routing to specialized motion crafts."
category: "creative"
kind: "workflow"
globs: []
triggers: ["motion-skills", "motion-design-fundamentals", "motion design", "easing curve", "spring physics", "stagger timing", "animation principles", "choreography", "micro-motion"]
allowed_tools: ["design_motion", "design_audit", "browser_navigate", "browser_screenshot", "patch_file"]
always_apply: false
---

# Motion Design Fundamentals (`iart-ai/motion-skills`)

Use `design_motion(action="spring"|"curves"|"safe_area"|"loop_math")` to ground every animation in real physics and exact timing math rather than arbitrary `duration: 0.5, ease: "linear"` defaults.

## Core Motion Invariants
1. **Natural Curves Over Linear Robotics**:
   - Entrances decelerate smoothly (`expo.out` / `cubic-bezier(0.16, 1, 0.3, 1)`).
   - Exits accelerate cleanly and run **~35% faster** than entrances (`120–180ms`, `power2.in`).
   - Reserve `linear` strictly for continuous scroll scrubs, spinners, and seamless phase loops.
2. **Duration & Stagger Hierarchy**:
   - Micro-feedback (button/toggle): `140–200ms`. Modals/drawers: `240–340ms`. Hero/editorial reveals: `500–750ms`.
   - Keep list staggers tight (`35–55ms` per item) and cap the total stagger span at `<= 380ms` so the last item never arrives lazily.
3. **Compositor-Only & Reduced Motion**: Animate `transform` (`x`, `y`, `scale`, `rotate`) and `opacity` exclusively; always pair with `@media (prefers-reduced-motion: reduce)` or `gsap.matchMedia()` so motion-sensitive users see instant clean state transitions.

## Reference Routing Table
| Motion Craft / Signal | Load Specialized Built-In Skill (`vault_show`) |
| --- | --- |
| Kinetic headline reveals, word/line masking & reading pace | `kinetic-typography` |
| Animated charts, SVG strokes, tabular KPI counters | `data-animation` |
| Structured 30-90s explainer, diagram & isometric videos | `explainer-video` |
| Three.js, WebGL2 & GLSL shader motion + GPU disposal | `webgl-shaders` |
| Python Manim mathematical & technical code animations | `manim-animation` |
| Seamless zero-hiccup looping graphics & GIFs | `seamless-loop-motion` |
| Tactile UI springs, Flip & View Transitions API | `web-micro-interactions` |
"#,
    },
    BuiltinSkillDef {
        name: "kinetic-typography",
        content: r#"---
name: "kinetic-typography"
description: "Kinetic typography choreography (iart-ai/motion-skills): masked line/word reveals, optical reading-speed timing, safe-area legibility, variable-font axes, and accessible aria-label preservation."
category: "creative"
kind: "reference"
globs: []
triggers: ["kinetic-typography", "kinetic type", "text animation", "title reveal", "word stagger", "line mask reveal", "variable font animation"]
allowed_tools: ["design_motion", "browser_screenshot"]
always_apply: false
---

# Kinetic Typography Craft (`iart-ai/motion-skills`)

## Invariants
1. **Masked Line/Word Reveals**: Wrap split lines in `overflow: hidden` masks and translate inner spans (`yPercent: 105 -> 0`) with crisp deceleration (`expo.out`, `500–650ms`) rather than sloppy full-block fades.
2. **Reading-Speed Hold Budget**: Never cut away before viewers can read the frame — budget `>= 220ms` per word plus a `400ms` settling pause on video title cards, and keep kinetic cards `<= 7` words.
3. **Safe Areas & Accessibility**: Check pixel margins with `design_motion(action="safe_area", format="16:9"|"9:16")`, wait for `document.fonts.ready` before measuring line splits, and keep `aria-label` on the heading with `aria-hidden="true"` on decorative split spans.
"#,
    },
    BuiltinSkillDef {
        name: "data-animation",
        content: r#"---
name: "data-animation"
description: "Data visualization & infographic animation (iart-ai/motion-skills): tabular-nums counters, honest zero-baseline bar/area reveals, SVG stroke-dashoffset line drawing, and smooth state morphing."
category: "creative"
kind: "reference"
globs: []
triggers: ["data-animation", "animated chart", "counter animation", "infographic animation", "svg line draw", "stroke-dashoffset", "chart transition", "bar chart animation"]
allowed_tools: ["design_motion", "browser_screenshot"]
always_apply: false
---

# Data Visualization Animation (`iart-ai/motion-skills`)

## Invariants
1. **Honest Scales & Tabular Numerals**: Always animate bars/areas from the true axis baseline (never exaggerate growth with truncated baselines) and lock `font-variant-numeric: tabular-nums` on animated counters so digits never jitter horizontally.
2. **SVG Path Reveals (`stroke-dashoffset`)**: Measure exact path length via `path.getTotalLength()`, initialize `strokeDasharray = len` and `strokeDashoffset = len`, and animate `strokeDashoffset -> 0` with `expo.out` (`700–1000ms`).
3. **Choreographed Story Order**: Reveal axes and gridlines first (`200ms`), then primary data series (`650ms`, staggered `45ms` per bar/series), then highlight callout annotations (`250ms`) so viewers absorb the comparison cleanly.
"#,
    },
    BuiltinSkillDef {
        name: "explainer-video",
        content: r#"---
name: "explainer-video"
description: "Structured product & concept explainer videos (iart-ai/motion-skills): Hook-Pain-Mechanism-Proof-CTA pacing, diagram/whiteboard/isometric staging, beat-synced transitions, and safe-area compliance."
category: "creative"
kind: "reference"
globs: []
triggers: ["explainer-video", "explainer video", "diagram animation", "whiteboard animation", "isometric animation", "product walkthrough video", "concept video"]
allowed_tools: ["design_motion", "browser_screenshot"]
always_apply: false
---

# Explainer, Diagram & Isometric Video Choreography (`iart-ai/motion-skills`)

## 5-Act Pacing Blueprint (30–75s)
1. **Hook (`0–3s`)**: State the concrete problem visually in one stark focal frame.
2. **Friction (`3–12s`)**: Show the broken status quo via clean contrasting visual state.
3. **Mechanism (`12–32s`)**: Animate the system diagram step-by-step (highlight active node/edge, dim inactive paths, reveal one relationship per beat — never dump a 20-box diagram at once).
4. **Proof (`32–48s`)**: Transition into real interface/data evidence with `tabular-nums` results.
5. **Action (`48–55s`)**: Clean closing card anchored strictly inside `design_motion(action="safe_area")` title-safe bounds.
"#,
    },
    BuiltinSkillDef {
        name: "webgl-shaders",
        content: r#"---
name: "webgl-shaders"
description: "Three.js, WebGL2 & GLSL shader motion craft (iart-ai/motion-skills): capped devicePixelRatio, deterministic uTime uniforms, ResizeObserver sizing, complete GPU dispose cleanup, and reduced-motion static fallback."
category: "creative"
kind: "reference"
globs: ["*.glsl", "*.vert", "*.frag", "*.wgsl"]
triggers: ["webgl-shaders", "webgl", "three.js", "threejs", "glsl", "fragment shader", "vertex shader", "r3f", "react three fiber", "shader animation"]
allowed_tools: ["design_motion", "browser_screenshot", "browser_eval"]
always_apply: false
---

# WebGL, Three.js & GLSL Shader Animation (`iart-ai/motion-skills`)

## GPU & Lifecycle Invariants
1. **Thermal & Frame-Rate Budget**: Cap renderer pixel ratio at `Math.min(window.devicePixelRatio, 2)`, pause the `requestAnimationFrame` loop when `document.hidden` or off-screen (`IntersectionObserver`), and clamp frame `dt <= 0.05s`.
2. **Deterministic Shader Time & Seamless Loops**: Pass `uniform float uTime`, `uniform vec2 uResolution`, and normalized `uProgress` (`0..1`) cleanly; use periodic coordinates (`sin(TWO_PI * uProgress)`) for looping backgrounds.
3. **Zero GPU Memory Leaks**: On component unmount, cancel `rAF`, disconnect `ResizeObserver`, and explicitly call `.dispose()` on every `BufferGeometry`, `Material`, `Texture`, `RenderTarget`, and `WebGLRenderer`.
4. **Progressive Fallback**: Render a lightweight CSS/SVG static backdrop when WebGL context creation fails or `(prefers-reduced-motion: reduce)` is active.
"#,
    },
    BuiltinSkillDef {
        name: "manim-animation",
        content: r#"---
name: "manim-animation"
description: "Python Manim Community Edition mathematical & technical code animations (iart-ai/motion-skills): Scene composition, MathTex + TransformMatchingTex, ValueTracker + always_redraw, and clean camera framing."
category: "creative"
kind: "reference"
globs: []
triggers: ["manim-animation", "manim", "mathtex", "valuetracker", "always_redraw", "mathematical animation", "3blue1brown", "manim scene"]
allowed_tools: ["design_motion", "exec_cmd", "write_file", "patch_file"]
always_apply: false
---

# Manim Mathematical & Technical Animation (`iart-ai/motion-skills`)

## Core Invariants
1. **Declarative Layout Over Magic Coordinates**: Position objects relationally via `VGroup(...).arrange(DOWN, buff=0.45)`, `.next_to(anchor, RIGHT, buff=0.3)`, and `.to_edge(UP)` so elements never collide or clip outside the `14.22 x 8.0` Manim frame.
2. **Smooth Algebraic Morphs**: Use `TransformMatchingTex(eq1, eq2)` (with `substrings_to_isolate=[...]`) so shared symbols travel smoothly to their new positions instead of jarring `FadeOut`/`FadeIn` swaps.
3. **Reactive Parametric Motion**: Drive synchronized graphs, tangent lines, and numeric readouts from a single `t = ValueTracker(0)` paired with `always_redraw(...)` and `self.play(t.animate.set_value(1), run_time=2.5, rate_func=smooth)`.
4. **Iterative Preview Discipline**: Draft fast at `-pql` (480p15), verify zero text overlaps on exported frames, then render final delivery at `-pqh` (1080p60).
"#,
    },
    BuiltinSkillDef {
        name: "seamless-loop-motion",
        content: r#"---
name: "seamless-loop-motion"
description: "Mathematical zero-hiccup seamless looping animations (iart-ai/motion-skills): exact 0..N-1 frame closure, periodic phase functions, modulo conveyor belts, and noise torus sampling."
category: "creative"
kind: "reference"
globs: []
triggers: ["seamless-loop-motion", "seamless loop", "perfect loop", "looping animation", "looping gif", "infinite marquee", "loop math"]
allowed_tools: ["design_motion"]
always_apply: false
---

# Seamless Loop Motion Mathematics (`iart-ai/motion-skills`)

## Exact Loop Closure Rules
1. **Never Duplicate Frame 0**: Call `design_motion(action="loop_math", fps=..., duration_sec=..., item_count=...)` and render frames `0..=(total_frames - 1)` where normalized phase is `p = frame / total_frames` (`0.0 <= p < 1.0`). Rendering `0..=total_frames` creates a visible 2-frame stutter at the seam!
2. **C-Infinity Periodic Functions**: Drive cyclic coordinates via `theta = 2 * PI * p` (`cos(theta)`, `sin(theta)`) and sample 2D/3D procedural noise along a closed circle `(r * cos(theta), r * sin(theta))` so position AND velocity match identically across `p = 1 -> 0`.
3. **Infinite Marquees & Conveyor Belts**: Duplicate track content cleanly once (`width: 200%`), animate `xPercent: 0 -> -50` with `ease: "none"` (linear), and distribute staggered items by exact `phase_step = 2 * PI / N`.
"#,
    },
    BuiltinSkillDef {
        name: "web-micro-interactions",
        content: r#"---
name: "web-micro-interactions"
description: "Tactile web micro-interactions (iart-ai/motion-skills): RK4 spring physics via design_motion, CSS linear() easing, View Transitions API, Flip shared elements, and zero-jank GPU states."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["web-micro-interactions", "micro-interaction", "spring button", "view transitions", "tactile ui", "css linear easing", "hover animation"]
allowed_tools: ["design_motion", "design_audit", "patch_file"]
always_apply: false
---

# Tactile Web Micro-Interactions (`iart-ai/motion-skills`)

## Invariants
1. **Real Spring Curves in Pure CSS**: Call `design_motion(action="spring", stiffness=320, damping=24, mass=1.0)` to obtain exact `settle_ms` and a drop-in CSS `linear(...)` curve — zero JS runtime overhead required for tactile presses, toggles, and popovers.
2. **Immediate Direct-Manipulation Feedback**: Apply subtle active press compression (`active:scale-[0.98]`, `120–160ms`), smooth sliding active-tab indicators (shared layout / Flip), and crisp copy/save confirmation state transitions.
3. **Zero Layout Jank**: Never use `transition-all` or animate `height: auto` via layout ticks (use CSS Grid `grid-template-rows: 0fr -> 1fr` or `transform`/`opacity` + `View Transitions API` with graceful fallback).
"#,
    },
];
