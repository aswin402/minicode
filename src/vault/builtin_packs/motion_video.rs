//! Native built-in Motion (`motiondivision/ai-kit`), Remotion (`remotion-dev/skills`),
//! and LottieFiles (`LottieFiles/motion-design-skill`) skill pack.
//!
//! All skills are `kind: "reference"` so they fold cleanly out of unrelated static prompts
//! while auto-activating via exact stack-token detection (`motion`, `framer-motion`,
//! `remotion`, `lottie`/`dotlottie`) and BM25F on-demand retrieval.

use crate::vault::builtin::BuiltinSkillDef;

pub const MOTION_VIDEO_PACK_SKILLS: &[BuiltinSkillDef] = &[
    // =========================================================================
    // 1. motiondivision/ai-kit (Motion / Framer Motion)
    // =========================================================================
    BuiltinSkillDef {
        name: "motion",
        content: r#"---
name: "motion"
description: "Official Motion (formerly Framer Motion) engineering standards (motiondivision/ai-kit): modern motion/react imports, AnimatePresence exits, layout/layoutId shared transitions, LazyMotion bundle trimming, MotionConfig reducedMotion, and 120fps useScroll."
category: "ui-styling"
kind: "reference"
globs: ["*motion*.*"]
triggers: ["motion", "motion/react", "framer-motion", "framer motion", "AnimatePresence", "LazyMotion", "MotionConfig", "layoutId", "useScroll", "useTransform", "motion-ai"]
allowed_tools: ["design_motion", "design_audit", "read_file", "patch_file"]
always_apply: false
---

# Motion (`motion/react`) Engineering Standards (`motiondivision/ai-kit`)

## Core Invariants
1. **Modern Import Path (`motion/react`)**: Always import from `"motion/react"` (or `"motion/react-client"` for Next.js RSC boundaries) — migrate legacy `"framer-motion"` imports whenever upgrading or authoring new components.
2. **Exit Animations (`AnimatePresence`)**:
   - Components using `exit={{ ... }}` MUST be **direct** children of `<AnimatePresence>` with a unique, stable `key` (never array index for dynamic lists).
   - Use `mode="wait"` for sequential tab/route swaps or `mode="popLayout"` so exiting items detach from layout flow without snapping siblings.
3. **Layout & Shared-Element Morphs (`layout` / `layoutId`)**:
   - Never animate CSS `width`, `height`, or `top`/`left` directly — apply `layout` (or `layout="position"`) so Motion computes FLIP transforms on the GPU.
   - Assign globally unique `layoutId` strings per active tree (wrap independent widgets in `<LayoutGroup id="...">` so tabs/cards don't cross-morph unintentionally).
4. **Bundle Optimization (`LazyMotion`)**: In production React apps, wrap the tree in `<LazyMotion features={domAnimation} strict>` and use lightweight `<m.div>` components (`~4.6KB` vs full `motion`).
5. **Accessibility (`MotionConfig`)**: Wrap the app root in `<MotionConfig reducedMotion="user">` so vestibular preferences automatically flatten transform motion while keeping opacity/color clarity.
6. **120fps Scroll & Spring Physics**: Combine `useScroll({ target, offset })` + `useTransform` (bound directly to `style={{ y, opacity }}` via `MotionValue`, never triggering React re-renders per scroll tick) and calibrate springs with `design_motion(action="spring")`.
"#,
    },
    // =========================================================================
    // 2. remotion-dev/skills (Remotion React Video Framework — Hub + 5 Modules)
    // =========================================================================
    BuiltinSkillDef {
        name: "remotion",
        content: r#"---
name: "remotion"
description: "Official Remotion programmatic React video standards (remotion-dev/skills): deterministic useCurrentFrame() rendering, clamped interpolate(), spring(), Sequence time-shifting, staticFile(), and strict no-CSS-transition invariant."
category: "creative"
kind: "reference"
globs: ["remotion.config.*", "**/remotion/**/*.tsx", "**/remotion/**/*.ts"]
triggers: ["remotion", "remotion-best-practices", "useCurrentFrame", "useVideoConfig", "create-video", "remotion studio", "remotion composition", "AbsoluteFill"]
allowed_tools: ["design_motion", "read_file", "write_file", "patch_file", "exec_cmd"]
always_apply: false
---

# Remotion Programmatic Video Standards (`remotion-dev/skills`)

Remotion renders video frames deterministically as a **pure function of `frame`** across parallel Chromium workers.

## Non-Negotiable Invariants
1. **Zero CSS Transitions or Keyframe Animations**: NEVER use CSS `transition`, `@keyframes`, Tailwind `animate-*`, `setTimeout`, or `requestAnimationFrame` to drive motion — headless frame capture produces flickering, desynced frames. Drive **100% of visual state** from `useCurrentFrame()` and `useVideoConfig()`.
2. **Clamped `interpolate()`**: Always specify `{ extrapolateLeft: "clamp", extrapolateRight: "clamp" }` on `interpolate(frame, [start, end], [from, to], ...)` so values never overshoot into negative opacity or off-screen drift before/after the active window.
3. **Physics via `spring()`**: Use `spring({ frame, fps, config: { damping: 200 } })` (smooth non-bouncy) or `{ damping: 12, stiffness: 200 }` (tactile pop) and map its `0..1` curve through `interpolate()` for pixel/degree targets.
4. **Scene Isolation via `<Sequence>` & `<Series>`**: Wrap scenes in `<Sequence from={startFrame} durationInFrames={len}>` so child components cleanly read local `useCurrentFrame()` starting at `0` instead of fragile global-frame subtraction.
5. **Deterministic Assets & Randomness**: Always reference `public/` media through `staticFile("path/file.png")` (never relative `../../public/...` paths) and use Remotion's seeded `random("seed-key")` instead of `Math.random()`.

## Reference Routing Table
| Remotion Need / Signal | Load Specialized Built-In Skill (`vault_show`) |
| --- | --- |
| Compositions, `<Series>`, fonts, audio & `<TransitionSeries>` | `remotion-markup` |
| CLI rendering, codecs, stills, `calculateMetadata` & Studio | `remotion-render` |
| Word-level TikTok/Shorts subtitles (`@remotion/captions`) | `remotion-captions` |
| Frame-locked Mapbox/MapLibre 3D flyovers & animated routes | `remotion-maps` |
| Server-side / Lambda / SaaS programmatic render pipelines | `remotion-saas` |
"#,
    },
    BuiltinSkillDef {
        name: "remotion-markup",
        content: r#"---
name: "remotion-markup"
description: "Remotion React composition markup, layout, fonts, audio envelopes, and scene transitions (remotion-dev/skills)."
category: "creative"
kind: "reference"
globs: ["remotion.config.*", "**/remotion/**/*.tsx"]
triggers: ["remotion-markup", "TransitionSeries", "AbsoluteFill", "remotion fonts", "remotion audio", "delayRender", "OffthreadVideo"]
allowed_tools: ["design_motion", "patch_file"]
always_apply: false
---

# Remotion Markup, Media, Fonts & Transitions (`remotion-dev/skills`)

## Invariants
1. **Layering & Sequencing**: Compose full-frame layers with `<AbsoluteFill>`, sequential scenes with `<Series>` (or `<TransitionSeries>` from `@remotion/transitions` using `linearTiming` / `springTiming`), and keep `interpolate()` calls inline in style props for clear studio inspection.
2. **Deterministic Fonts & Async Data**: Load Google Fonts via `@remotion/google-fonts` (`loadFont()`) or block frame capture with `delayRender()` / `continueRender(handle)` until custom assets/fonts finish loading — never risk fallback-font flashes on frame 0.
3. **Video & Audio Elements**: Prefer `<OffthreadVideo>` (or `@remotion/media`) over plain HTML `<video>` for frame-accurate seeking during headless renders; shape `<Audio>` volume smoothly with a frame callback `volume={(f) => interpolate(f, [0, 15], [0, 1], { extrapolateRight: "clamp" })}`.
"#,
    },
    BuiltinSkillDef {
        name: "remotion-render",
        content: r#"---
name: "remotion-render"
description: "Remotion CLI rendering, codecs, stills, dynamic calculateMetadata sizing, and Remotion Studio preview workflows (remotion-dev/skills)."
category: "creative"
kind: "reference"
globs: ["remotion.config.*"]
triggers: ["remotion-render", "remotion-studio", "npx remotion render", "npx remotion still", "calculateMetadata", "remotion codec", "yuv420p"]
allowed_tools: ["exec_cmd", "read_file"]
always_apply: false
---

# Remotion Studio & Production Rendering (`remotion-dev/skills`)

## Invariants
1. **Dynamic Composition Dimensions (`calculateMetadata`)**: Compute exact `durationInFrames`, `width`, `height`, and `fps` dynamically from input props or audio duration via `calculateMetadata` on `<Composition>` rather than hardcoding stale frame counts.
2. **Universal Playback Codecs**: Export standard web/social MP4 with `--codec=h264 --pixel-format=yuv420p` (`--crf=18` for crisp typography), or transparent overlays with `--codec=prores --prores-profile=4444` / `--codec=vp8` WebM.
3. **Fast Pre-Render Still Verification**: Before rendering a 60-second video, capture keyframe PNG stills at critical timestamps via `npx remotion still <Entry> <CompositionId> out/check.png --frame=<N>` to verify layout, fonts, and safe margins in seconds.
"#,
    },
    BuiltinSkillDef {
        name: "remotion-captions",
        content: r#"---
name: "remotion-captions"
description: "Remotion word-level captions & active-word subtitle synchronization (remotion-dev/skills): @remotion/captions, createTikTokStyleCaptions, safe-area clearance, and high-contrast readability."
category: "creative"
kind: "reference"
globs: ["**/remotion/**/*.tsx"]
triggers: ["remotion-captions", "createTikTokStyleCaptions", "@remotion/captions", "word-level captions", "remotion subtitles", "animated captions"]
allowed_tools: ["design_motion", "patch_file"]
always_apply: false
---

# Remotion Synchronized Captions (`remotion-dev/skills`)

## Invariants
1. **Structured Caption Pipeline**: Store transcripts as `@remotion/captions` `Caption[]` (`text`, `startMs`, `endMs`, `timestampMs`) and group pages cleanly with `createTikTokStyleCaptions({ captions, combineTokensWithinMilliseconds: 1200 })`.
2. **Exact Millisecond-to-Frame Sync**: Compute current time `currentMs = (frame / fps) * 1000` inside each caption `<Sequence>` so active-word highlight styling flips with zero drift across 24/30/60fps compositions.
3. **Platform Safe-Area Placement**: Anchor captions above the bottom UI chrome (`design_motion(action="safe_area", format="9:16")` → keep captions above `bottom >= 380px` on 1080x1920 Shorts/Reels/TikTok) with crisp stroke/pill contrast (`>= 7:1`).
"#,
    },
    BuiltinSkillDef {
        name: "remotion-maps",
        content: r#"---
name: "remotion-maps"
description: "Remotion deterministic geographic map animations (remotion-dev/skills): Mapbox/MapLibre camera flyovers, delayRender tile synchronization, animated GeoJSON/SVG route reveals, and 3D markers."
category: "creative"
kind: "reference"
globs: ["**/remotion/**/*.tsx"]
triggers: ["remotion-maps", "remotion mapbox", "map flyover video", "animated map route", "maplibre remotion", "3d map animation"]
allowed_tools: ["design_motion", "patch_file"]
always_apply: false
---

# Remotion Map & Route Flyovers (`remotion-dev/skills`)

## Invariants
1. **Tile-Ready Frame Gating**: Wrap every frame's map camera update (`map.jumpTo({ center, zoom, pitch, bearing })`) inside a `delayRender()` handle resolved on `map.once("idle", () => continueRender(handle))` so headless renders never capture blurry unloaded tiles.
2. **Never Use Imperative `flyTo()`**: `map.flyTo()` runs on real wall-clock time; always interpolate camera `[lng, lat]`, `zoom`, `pitch`, and `bearing` deterministically from `useCurrentFrame()` and call `map.jumpTo(...)` synchronously.
3. **Smooth Route Progression**: Interpolate GeoJSON `LineString` progress along arc-length distance (e.g. `@turf/along` / cumulative segment length) rather than raw vertex index so marker speed remains constant across uneven vertices.
"#,
    },
    BuiltinSkillDef {
        name: "remotion-saas",
        content: r#"---
name: "remotion-saas"
description: "Remotion SaaS & server-side video architecture (remotion-dev/skills): Zod inputProps schemas, @remotion/player live previews, Lambda/Cloud Run render workers, progress webhooks, and idempotent caching."
category: "creative"
kind: "reference"
globs: ["remotion.config.*"]
triggers: ["remotion-saas", "remotion lambda", "@remotion/player", "remotion server render", "programmatic video pipeline", "remotion inputProps"]
allowed_tools: ["read_file", "patch_file"]
always_apply: false
---

# Remotion SaaS & Programmatic Pipeline Architecture (`remotion-dev/skills`)

## Invariants
1. **Shared Zod `inputProps` Contract**: Define one strict Zod schema shared between the web app `<Player>` preview, API validation layer, and Remotion `<Composition schema={...}>` so preview and server render never diverge.
2. **Idempotent Render Jobs**: Hash `(compositionId, templateVersion, canonicalInputProps)` as a cache/idempotency key so duplicate user clicks return the existing CDN artifact instead of burning redundant cloud render invocations.
3. **Async Worker Boundaries**: Enqueue renders asynchronously, stream structured progress (`0..100%`) via polling/SSE/webhooks, enforce per-tenant duration/concurrency quotas, and validate external media URLs against SSRF before passing them to render workers.
"#,
    },
    // =========================================================================
    // 3. LottieFiles/motion-design-skill (Philosophy-First Motion + dotLottie)
    // =========================================================================
    BuiltinSkillDef {
        name: "lottie-motion-design",
        content: r#"---
name: "lottie-motion-design"
description: "Universal philosophy-first motion direction & dotLottie integration (LottieFiles/motion-design-skill): motion personalities, Disney UI principles, element-type duration table (80-600ms), 8-step quality checklist, and @lottiefiles/dotlottie-react."
category: "creative"
kind: "reference"
globs: ["*.lottie", "**/lottie/**/*.json"]
triggers: ["lottie", "lottiefiles", "dotlottie", "motion-design-skill", "motion personality", "8-step motion checklist", "lottie animation", "dotlottie-react"]
allowed_tools: ["design_motion", "design_audit", "read_file", "patch_file"]
always_apply: false
---

# Universal Motion Direction & Lottie Craft (`LottieFiles/motion-design-skill`)

Think like a motion director **before** choosing CSS, Motion, GSAP, or Lottie.

## 1. Choose One Cohesive Motion Personality Per Product
- **Snappy / Utilitarian** (dev tools, productivity): fast ease-out (`120–200ms`), zero bounce, crisp spatial shifts.
- **Fluid / Editorial** (reading, fintech, SaaS): smooth exponential deceleration (`280–550ms`), subtle opacity + small `12–20px` translates.
- **Playful / Expressive** (consumer, onboarding, badges): calibrated underdamped springs (`design_motion(action="spring")`), tasteful anticipation & follow-through.
- **Calm / Spatial** (media, ambient, spatial UI): slow parallax, soft depth transitions, restrained chrome.

## 2. Element-Type Duration Lookup Table
| Element Type | Target Duration | Easing Direction |
| --- | --- | --- |
| Tooltips, micro-badges, focus rings | `80–120ms` | Fast ease-out |
| Buttons, toggles, checkboxes, tabs | `120–180ms` | Snappy ease-out / crisp spring |
| Dropdowns, popovers, card hovers | `180–260ms` | Smooth ease-out |
| Modals, drawers, side sheets | `240–360ms` | Decelerate in; `~35%` faster out |
| Full page / view transitions | `350–550ms` | Exponential ease-out |
| Illustrated hero / onboarding Lottie | `600–1200ms` | Choreographed multi-layer beats |

## 3. Production Lottie / dotLottie Integration
- Prefer compressed **`.lottie`** (dotLottie) archives with `@lottiefiles/dotlottie-react` / `@lottiefiles/dotlottie-web` over multi-hundred-KB raw `.json` files.
- Lazy-load below-the-fold Lottie players, pause automatically when off-screen (`IntersectionObserver`), and render a clean static final frame when `(prefers-reduced-motion: reduce)` matches.

## 4. Mandatory 8-Step Motion Quality Checklist
1. **Emotional Intent**: Does this motion reinforce trust, clarity, or feedback — not decoration?
2. **Personality Lock**: Does speed/overshoot match the product's single motion personality?
3. **Focal Hierarchy**: Does only ONE primary subject lead the eye per beat?
4. **Layer Separation**: Are background, container, and content staggered intentionally (`30–50ms`)?
5. **Spatial Continuity**: Do elements enter from and return to logical origins?
6. **Exit Asymmetry**: Are exits ~35% faster than entrances?
7. **Reduced Motion**: Does `prefers-reduced-motion: reduce` degrade gracefully without breaking state?
8. **Compositor Budget**: Are only GPU properties (`transform`, `opacity`) animated at 60fps+?
"#,
    },
];
