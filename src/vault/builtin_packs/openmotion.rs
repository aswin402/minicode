//! Native built-in HTML-as-Video & Agentic Motion Studio skill pack from `nexu-io/openmotion`.
//!
//! Enables programmatic motion graphics, `Motion.md` shot-sheet storyboards, reference-video
//! recreation, playable browser games, and deterministic frame-accurate rendering using
//! standard HTML/CSS/JS + GSAP timelines and `MiniBrowse` visual verification.

use crate::vault::builtin::BuiltinSkillDef;

pub const OPENMOTION_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "openmotion",
        content: r#"---
name: "openmotion"
description: "Full-stack agentic HTML/CSS/JS video & motion studio (nexu-io/openmotion): Motion.md shot-sheet storyboards, deterministic scene timing, brand-kit motion graphics, and MP4 export pipelines."
category: "creative"
kind: "workflow"
globs: ["Motion.md", "**/Motion.md"]
triggers: ["openmotion", "motion.md", "code video", "html video", "motion graphics", "promo video", "shorts video", "reels video", "video studio", "programmatic video"]
allowed_tools: ["write_file", "patch_file", "read_file", "exec_cmd", "browser_navigate", "browser_screenshot", "browser_eval"]
always_apply: false
---

# OpenMotion — HTML/CSS/JS Agentic Video Studio (`nexu-io/openmotion`)

Author editable, deterministic motion graphics and promo videos directly in HTML, CSS, JavaScript, and GSAP timelines driven by a human-readable `Motion.md` blueprint.

## Core Architecture
1. **`Motion.md` Single Source of Truth**: Before coding scenes, maintain a `Motion.md` file specifying:
   - Canvas & delivery spec (`1920x1080` 16:9 YouTube/Launch, `1080x1920` 9:16 Shorts/Reels/TikTok, or `1080x1080` 1:1, target FPS `30`/`60`, total duration).
   - Brand tokens (ground, surface, ink, accent, display/body/mono fonts, logo asset paths).
   - Shot-by-shot table (`Shot #`, `Time Range`, `Visual Elements`, `Copy`, `Motion Curve & Transition`, `Audio/SFX Cue`).
2. **Deterministic Clock (Zero Wall-Clock Drift)**:
   - Drive every scene from a single master timeline (`gsap.timeline({ paused: true })` or explicit `renderAt(seconds)`) exposing `window.__seekTo(t)` and `window.__duration` so both live preview playback and headless frame-by-frame MP4 capture render identically.
   - Never tie video cuts to non-deterministic `setTimeout` or unseeded `Math.random()`.
3. **Visual Frame QA**: Preview key timestamps (`0.5s`, scene transitions, end card) in `MiniBrowse` (`browser_eval("window.__seekTo(t)")` + `browser_screenshot`) to verify typography legibility, safe margins, and zero overlap before exporting video frames.

## Reference Routing Table
| Motion Task / Signal | Load Specialized Built-In Skill (`vault_show`) |
| --- | --- |
| Original creative direction, narrative arc & Motion.md storyboard | `openmotion-director` |
| Safe-area layouts, kinetic typography & brand motion systems | `openmotion-design` |
| Tweaking copy/timing/colors & MP4 export on existing motion project | `openmotion-production` |
| Deconstructing a reference video into editable Motion.md + code | `openmotion-recreate` |
| Playable browser games & interactive simulation templates | `openmotion-game` |
"#,
    },
    BuiltinSkillDef {
        name: "openmotion-director",
        content: r#"---
name: "openmotion-director"
description: "Macro creative direction for OpenMotion videos (nexu-io/openmotion): narrative pacing, audiovisual hook beats, shot choreography, transition continuity, and Motion.md storyboarding."
category: "creative"
kind: "reference"
globs: []
triggers: ["openmotion-director", "video storyboard", "shot list", "video pacing", "motion choreography", "launch video script", "audiovisual timing"]
always_apply: false
---

# OpenMotion Creative Director (`nexu-io/openmotion`)

## Directing Invariants
1. **Earn Attention in the First 2 Seconds**: Open Shot 1 with a bold visual state change or stark problem statement — never burn 3 seconds on a slow blank logo fade-in.
2. **Rhythm & Contrast**: Alternate beat lengths (punchy `1.2–1.8s` kinetic impact cuts vs `2.8–4.0s` product UI focus holds) and pair motion intensity with audio/beat cues so every cut feels deliberate.
3. **Motivated Transitions**: Connect adjacent shots via shared geometry, scale-through zoom, directional wipe, or match-cut typography (`Flip` / shared focal anchor) rather than random unrelated crossfades.
4. **Lock `Motion.md` First**: Finalize shot order, exact durations, on-screen copy (`<= 7` words per kinetic title card), and asset slots in `Motion.md` before building scene HTML/JS.
"#,
    },
    BuiltinSkillDef {
        name: "openmotion-design",
        content: r#"---
name: "openmotion-design"
description: "OpenMotion visual & layout design system (nexu-io/openmotion): 16:9 and 9:16 platform safe zones, kinetic typography scale, brand kit token locking, and crisp SVG/DOM scenes."
category: "creative"
kind: "reference"
globs: []
triggers: ["openmotion-design", "video safe area", "9:16 shorts layout", "kinetic typography", "motion brand kit", "video frame design"]
always_apply: false
---

# OpenMotion Visual & Safe-Area Design (`nexu-io/openmotion`)

## Frame Design Invariants
1. **Strict Platform Safe Zones**:
   - **16:9 (`1920x1080`)**: Keep all titles and primary UI inside an `8%` horizontal / `8%` vertical safe margin (`>= 150px` left/right, `>= 86px` top/bottom).
   - **9:16 Vertical (`1080x1920` Shorts/Reels/TikTok)**: Reserve top `220px`, bottom `360px` (captions/handle chrome), and right `140px` (like/share stack) clear of essential text or CTAs.
2. **Oversized Broadcast Readability**: Design for phone screens at arm's length — primary kinetic headlines `72–140px` (`font-weight: 700–800`, tight `-0.03em` tracking), supporting labels `>= 32px`, high foreground/background contrast (`>= 7:1` preferred).
3. **Tokenized Brand Kit**: Isolate `--om-bg`, `--om-surface`, `--om-ink`, `--om-accent`, `--om-font-display`, and `--om-font-mono` in one root stylesheet so re-skinning a template for a new brand takes one config change.
"#,
    },
    BuiltinSkillDef {
        name: "openmotion-production",
        content: r#"---
name: "openmotion-production"
description: "OpenMotion production execution (nexu-io/openmotion): surgical edits to existing Motion.md scenes, timeline scrubbing hooks, audio/asset swaps, frame QA, and FFmpeg MP4 export hygiene."
category: "creative"
kind: "reference"
globs: ["Motion.md", "**/Motion.md"]
triggers: ["openmotion-production", "render mp4", "export video", "ffmpeg frames", "timeline scrub", "tweak scene timing", "swap video assets"]
always_apply: false
---

# OpenMotion Production & Export Execution (`nexu-io/openmotion`)

Use when working inside an **existing** editable motion project where creative direction is already locked.

## Execution Invariants
1. **Surgical Scene Edits**: Change only the requested copy, accent token, timing offset, or asset path without rewriting unrelated shots or breaking `Motion.md` shot indices.
2. **Frame-Accurate Scrubbing Contract**: Ensure the player exposes `window.__seekTo(seconds)` (seeking master GSAP/CSS animation clock and flushing layout synchronously) and `window.__meta = { width, height, fps, duration }`.
3. **Clean Export Pipeline**:
   - Capture deterministic PNG/JPEG frame sequences at exact `frame / fps` timestamps (no realtime screen-recording frame drops), then mux with `ffmpeg -framerate <fps> -i frame_%05d.png` + optional audio track using `yuv420p` and `-movflags +faststart` for universal playback compatibility.
   - Verify first frame, mid-transition frame, and final frame visually before declaring export complete.
"#,
    },
    BuiltinSkillDef {
        name: "openmotion-recreate",
        content: r#"---
name: "openmotion-recreate"
description: "Reference-video reverse-engineering workflow (nexu-io/openmotion): break down reference clips into Motion.md shot timings, easing curves, and layouts, then rebuild as editable brand-customized code."
category: "creative"
kind: "reference"
globs: []
triggers: ["openmotion-recreate", "recreate video", "clone video style", "reverse engineer video", "reference video to code", "template to video", "video to template"]
always_apply: false
---

# OpenMotion Reference Recreation & Template Adaptation (`nexu-io/openmotion`)

## 4-Step Recreation Workflow
1. **Deconstruct Reference Structure**: Break the reference clip or template down into exact shot timestamps, camera/scale trajectories, typography treatments, easing profiles (`power3.out`, `expo.inOut`, elastic bounce), and transition mechanics.
2. **Capture in Parameterized `Motion.md`**: Document the structural skeleton independently of the original video's copy and brand so every text slot, color token, and media asset is parameterized.
3. **Rebuild in Clean Code With User's Brand**: Implement each shot in modular HTML/CSS/JS + GSAP populated strictly with the user's own copy, palette, typography, and assets (never ship third-party trademarked logos or placeholder text).
4. **Side-by-Side Keyframe Check**: Inspect key timestamps across every shot via `MiniBrowse` to confirm pacing, alignment, and legibility match the intended energy.
"#,
    },
    BuiltinSkillDef {
        name: "openmotion-game",
        content: r#"---
name: "openmotion-game"
description: "Playable browser game & interactive simulation studio (nexu-io/openmotion): fixed-timestep rAF loop, decoupled state vs Canvas/SVG/DOM renderer, responsive input, and tactile motion feedback."
category: "creative"
kind: "reference"
globs: []
triggers: ["openmotion-game", "browser game", "html5 game", "canvas game", "playable game", "game loop", "arcade game", "interactive simulation"]
always_apply: false
---

# OpenMotion Playable Browser Game Studio (`nexu-io/openmotion`)

## Core Architecture
1. **Decouple Simulation From Rendering**: Keep pure game state and `update(dt)` physics/rules separate from `render(ctx, state)` so mechanics are deterministic, pauseable, and trivially testable.
2. **Clamped Fixed-Timestep Loop**: Clamp `dt = Math.min((now - last) / 1000, 0.05)` inside `requestAnimationFrame` (using an accumulator for physics steps) so background tab switches never teleport entities through walls.
3. **Explicit Game State Machine**: Model `title` → `playing` → `paused` → `gameover` cleanly with instant zero-reload `reset()`, live score/high-score (`localStorage`), and crisp responsive scaling (`devicePixelRatio`-aware `<canvas>`).
4. **Input & Game Feel**: Support both keyboard (`WASD` / Arrows / `Space` / `P`) and pointer/touch controls, prevent default page scrolling on game keys, and add restrained tactile feedback (hit-stop, subtle screen shake, particle bursts, sound toggle muted by default until interaction).
"#,
    },
];
