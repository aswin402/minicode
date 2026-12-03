---
name: "scroll-world"
description: "Immersive scroll-scrubbed 3D camera fly-through landing page workflow (oso95/scroll-world): brand & camera-architecture interview (Fly-Through Diorama, Continuous Walkthrough, or Locked Isometric Glide), N stills -> N dives -> N-1 frame-identical seam connectors, optional native 9:16 mobile chain, and portable vanilla JS scroll-scrub engine."
category: "creative"
kind: "workflow"
globs: []
triggers: ["scroll-world", "scroll world", "scroll-scrubbed 3d", "fly through world", "diorama landing", "scroll cinematic", "video scrub landing", "apple scroll video", "seam rule"]
allowed_tools: ["ask_user", "design_motion", "design_system", "read_file", "write_file", "patch_file", "exec_cmd", "browser_navigate", "browser_screenshot"]
always_apply: false
---

# Scroll-Scrubbed 3D Fly-Through Landing Pages (`oso95/scroll-world`)

Build Apple-style landing pages where **scroll position deterministically scrubs pre-rendered camera motion** flying continuously through cohesive scenes with **zero visible cuts**.

## 1. Interview & Creative Spec (Before Rendering Anything)
1. **Subject (Open-Ended)**: Let the user state the brand/product/story in their own words (never force a fabricated industry list).
2. **Brand Kit & Shared Style Preamble**: Lock 4–6 named hex colors, brand name, tone, and ONE verbatim **style preamble** (e.g., *"soft matte low-poly clay diorama, isometric, tilt-shift miniature, warm natural light"*, papercraft, photoreal architectural, or neon night) reused identically across every scene prompt to prevent style drift.
3. **Camera Architecture (`CAMERA`)**: Confirm feel explicitly:
   - **Fly-Through Diorama (Architecture B — default for miniatures)**: Camera dives into a scene, pulls up/out, and arcs to the next scene.
   - **Continuous Walkthrough (Architecture A — default for photoreal)**: Forward-only gliding path straight through each scene into the next without reversing.
   - **Locked Isometric Glide**: Fixed camera angle while the world glides smoothly past (calmest and cheapest to re-roll).
4. **Story Journey (`N = 5..7` Scenes)**: Map the brand's value chain into ordered scenes (each with scene subject, headline, 1-line body, and final hero/CTA beat).
5. **Desktop-Only vs. Native 9:16 Mobile & Cost Estimate**: Always ask whether to generate a parallel native `9:16` portrait chain (~2× render budget; never silently center-crop desktop video as "mobile") and confirm render backend/budget (`N` stills + `2N-1` clips) before launching paid video/image jobs.

## 2. The Seam Rule (Frame-Identical Continuity)
The #1 failure mode is a visible jump/pop between clips. Enforce strict frame-locking across the 3-piece chain (`N` stills → `N` dive clips → `N-1` connectors):
1. Generate all `N` stills from a **single consistent image model/source** (mixing sources introduces color/grain shifts).
2. Generate each dive clip conditioned on its exact scene still as `--start-image`.
3. Extract the **exact last frame** of clip `i` and **exact first frame** of clip `i+1` via `ffmpeg` (`-sseof` / frame index verified with `ffprobe`), then generate connector `i -> i+1` conditioned on BOTH exact start and end boundary frames.
4. Encode scrub-optimized web video with dense keyframes (`-g 1` or very short GOP, H.264 `yuv420p`, `-movflags +faststart`, zero audio track `-an`) so reverse and forward seeking stays instant without decoder stalls.

## 3. Portable Vanilla JS Scroll-Scrub Engine & Hardening
- Keep the scrub engine framework-agnostic (mounts cleanly into plain HTML, React/Next.js, Vue, or Svelte) so any site can adopt it.
- Map normalized scroll progress (`0.0..=1.0`) across the active clip chain with **RAF seek-coalescing** (never stack overlapping `video.currentTime = ...` seeks faster than `seeked` resolves), iOS Safari video priming on first pointer/touch gesture, poster stills for instant first paint, safe-area HUD typography overlays, and `@media (prefers-reduced-motion: reduce)` fallback showing static high-res scene stills with crisp section scroll.
- Visually verify scroll positions (`0%`, seam boundaries, `50%`, `100%`) at desktop and mobile viewports via `MiniBrowse` (`browser_screenshot`).
