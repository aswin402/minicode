---
name: "unslop-anything"
description: "Core multi-stack Web + Mobile UI/UX AI-slop detector & refactoring doctor (erkamyaman/unslop-anything): 24-point 8-dimension static audit via design_audit(action='unslop') covering dead buttons, missing loading/empty/error states, placeholders, AI visual clichés, a11y focus, mobile SafeArea, and swallowed errors."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["unslop-anything", "unslop", "remove ui slop", "ai slop audit", "review my app ui", "mobile ui audit", "24-point ui score", "dead buttons", "ui doctor"]
allowed_tools: ["design_audit", "design_system", "browser_navigate", "browser_qa_audit", "browser_screenshot", "read_file", "patch_file", "power_verify"]
always_apply: false
---

# Multi-Stack UI/UX Unslop Doctor (`erkamyaman/unslop-anything`)

Backed natively by `minicode`'s zero-dependency Web (React/Next/Vue/Svelte/HTML/CSS) + Mobile (SwiftUI/Jetpack Compose/Flutter/React Native) 24-point scanner: **`design_audit(action="unslop")`**.

## Audit & Treatment Workflow
1. **Run the 24-Point Multi-Stack Audit**: Call `design_audit(action="unslop")` alongside `design_audit(action="gate")` to score all **8 user-pain & craft dimensions** (`3 pts` each -> `/24`):
   1. Dead Controls & Stub Handlers (`onClick={() => {}}`, `onPressed: () {}`)
   2. Missing Loading / Empty / Error Feedback States
   3. Placeholder & Fake Demo Copy (`Lorem ipsum`, `Acme Corp`, `Coming soon...`)
   4. AI Visual & Motion Clichés (`bg-clip-text text-transparent`, `transition-all`, oversized glow blobs)
   5. Accessibility & Focus Integrity (`outline-none` without `focus-visible`, missing labels/alt)
   6. Hardcoded Inline Color Sprawl vs Semantic Tokens (`DESIGN.md` / `ThemeData`)
   7. Mobile SafeArea & Responsive Geometry (`100vh` traps, missing `SafeArea`/`SafeAreaView`)
   8. Silent Swallowed Errors (`catch {}`, `.catch(() => {})`)
2. **Treat Real User Pain First**: Wire working handlers, visible error + Retry states, empty states, and SafeArea/keyboard ergonomics before cosmetic polish.
3. **Verify Treatment**: Re-run `design_audit(action="unslop")` until `>= 20/24` (`CRAFTED`), verify live viewports via `MiniBrowse` on web apps, and confirm builds/tests pass via `power_verify`.
