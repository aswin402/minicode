---
name: "hallmark"
description: "Anti-AI-slop web design skill (Nutlope/hallmark v2.0): non-negotiable 16-rule Floor (token-only colors/fonts, zero transition:all, zero fake metrics/eyebrows/purple gradients, 1280x800 hero fold, 80-word screen cap), job-driven anatomy, thematic diversity so consecutive pages never converge, hero-first build, plus redesign and audit modes."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["hallmark", "hallmark redesign", "hallmark audit", "nutlope hallmark", "look designed not generated", "the floor", "anti-slop page", "hero first build", "job anatomy"]
allowed_tools: ["design_system", "design_audit", "design_motion", "browser_navigate", "browser_qa_audit", "browser_screenshot", "read_file", "write_file", "patch_file", "ask_user"]
always_apply: false
---

# Hallmark — Designed, Not Generated (`Nutlope/hallmark` v2.0)

Build new web pages (or run explicit `hallmark redesign` / `hallmark audit` passes) with a hard anti-slop Floor, job-driven anatomy, and distinct visual material so consecutive pages never converge into identical SaaS templates.

## The Non-Negotiable Floor (Zero Waivers)
1. **Tokens Only**: Declare every color and font family in `:root` (or theme block); zero literal hex/font-family values past the token block (`design_system`).
2. **Compositor-Only Motion**: Never `transition: all`; never animate `width`, `height`, `top`, or `left`.
3. **Typography Restraint**: Never place a single italic word inside a roman display heading; heads stay one weight and one color; body `>= 16px`; max 2 font families (3 only with a deliberate outlier role).
4. **Zero Horizontal Overflow**: Set `overflow-x: clip` on `html` and `body` (never `overflow-x: hidden`, never `width: 100vw`).
5. **Grid & Wrap Safety**: Image-bearing grid tracks use `minmax(0, 1fr)`; display headings carry `overflow-wrap: break-word; min-width: 0`.
6. **Instant Keyboard Focus**: Every interactive element has an instant `:focus-visible` indicator.
7. **Accessible Motion & Progressive Content**: Provide `@media (prefers-reduced-motion: reduce)` fallbacks and keep content visible without JS.
8. **Zero Fabricated Proof**: Never invent metrics, testimonials, logo walls, or case-study counts not supplied by the user/project.
9. **Zero Eyebrows / Tracked Caps / Glue Decor**: Never add tiny uppercase tracked eyebrow pills, middle-dot-joined metadata strings, arrows glued to link text, or decorative status dots.
10. **Zero AI Visual Clichés**: Never purple-to-blue gradients, card-inside-a-card nesting, emojis as UI icons, or hand-drawn fake OS/browser frames.
11. **1280×800 Hero Fold & Word Budget**: Headline (`<= 7` words), one sentence (`<= 12` words), and primary CTA all fit inside `1280×800` without scrolling; ~80 words max per screen (`<= 450` visible words total on landing pages).
12. **Capped Centered Container & Page Invariants**: At `1920px`, gutters grow while measure and grids stay capped; one primary button style, one container width, one radius per nesting level, never more centered heading groups than left-aligned ones.

## 5-Stage Build Workflow
1. **Pre-Flight**: Check for root `DESIGN.md` (overrides everything), existing project tokens/framework, or a live product URL/app to capture real screenshots.
2. **Clarify Material Once (When Missing)**: Ask once (via `ask_user` if interactive) for (a) **Material** (real screenshots, photos, numbers, quotes), (b) **Audience**, (c) **Primary Job** (subscribe, book, buy, try, sign up), and (d) **Tone** (extreme direction — never *"clean and modern"*). Never fabricate missing facts.
3. **Shape, Direction & Picks Block**: Derive section anatomy from the visitor's actual job (not generic 3-card metrics + newsletter bands), commit to one distinct visual direction/preset (`design_system(action="list")`) and one memorable **Signature** on screen 1, and state the compact Picks summary once.
4. **Hero-First Build**: Build tokens, nav, and hero first, visually inspect at `1280×800` via `MiniBrowse` (`browser_screenshot`) before building remaining sections. Show the real product or credited photography (<= 1/3 of below-hero sections, never two photo-led sections back-to-back).
5. **Audit Sweep & Finish Review**: Run `design_audit(action="gate")`, `design_audit(action="unslop")`, `design_audit(action="checklist")`, and multi-viewport `browser_qa_audit` (`1440px` + `390px`) until zero Floor failures remain. For `redesign`, preserve 100% of existing copy, routes, and interactive wiring; for `audit`, output a read-only findings report without editing files.
