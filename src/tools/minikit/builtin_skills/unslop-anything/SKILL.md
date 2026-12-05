---
name: "unslop-anything"
description: "Multi-stack Web + Mobile UI/UX AI-slop detector & refactoring doctor (erkamyaman/unslop-anything): 6 modes (review read-only, treat, style material-you/ios-native/monochrome/editorial, scan, chart, follow-up), .unslop-anything/chart.md brand-exemption contract, evidence-not-verdict verification, and native design_audit(action='unslop')."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["unslop-anything", "unslop", "remove ui slop", "ai slop audit", "review my app ui", "mobile ui audit", "24-point ui score", "dead buttons", "ui doctor", "unslop chart"]
allowed_tools: ["design_audit", "design_system", "browser_navigate", "browser_qa_audit", "browser_screenshot", "read_file", "write_file", "patch_file", "power_verify"]
always_apply: false
---

# Multi-Stack UI/UX Unslop Doctor (`erkamyaman/unslop-anything`)

Prioritize **real user pain** (dead controls, missing loading/empty/error states, broken touch targets, disabled zoom, keyboard overlap, unvirtualized lists, swallowed errors) over purely cosmetic tropes across Web (React/Next/Vue/Svelte/Astro/HTML/CSS/Tailwind/templates) and Mobile (SwiftUI/UIKit/Jetpack Compose/Android XML/React Native/Expo/Flutter/Ionic).

## 6 Operating Modes
- **`scan`**: Fast static triage via `design_audit(action="unslop")` (no screenshots, no edits).
- **`review` / `follow-up`**: Strictly **read-only diagnostic** — zero code edits; `follow-up` compares current state against prior baseline.
- **`treat`**: Diagnose, refactor shared components using native platform primitives, and verify via `design_audit(action="unslop")` + live `MiniBrowse` QA + `power_verify`.
- **`style <preset>`**: Full treatment adopting one named native preset while preserving the project's brand accent:
  - `material-you` (Material 3 tonal surfaces & native elevation)
  - `ios-native` (Apple HIG grouped inset chrome & typography)
  - `monochrome` (high-density neutral developer tool aesthetic)
  - `editorial` (serif/reading-first publication hierarchy)
- **`chart`**: Create or update **`.unslop-anything/chart.md`** documenting the app's top user tasks and **explicitly approved brand choices** (e.g., intentional brand purple gradient) so future audits respect them without false flags, then stop.

## Evidence-Not-Verdict Audit & Treatment Loop
1. **Load Chart & Scan**: Read `.unslop-anything/chart.md` if present, then run `design_audit(action="unslop")` + `design_audit(action="gate")`.
2. **Verify Every Hit in Context**: Treat every static hit (clickable `<div>`, disabled viewport zoom, missing `alt`, emoji-as-icon, cards-in-cards, invented `"Trusted by 10,000+"` stats, `blur-3xl` glow orbs, lazy `"Something went wrong"` errors, dead handlers, missing SafeArea/focus rings) as *evidence* — open the file and confirm it is a real defect before reporting or editing.
3. **Fix User Pain First, Then Craft**: Wire broken handlers, real loading/empty/retry error states, keyboard/focus/touch-target ergonomics (`>= 44px`), and semantic tokens before visual polish.
4. **Verify**: Re-run `design_audit(action="unslop")` until `CRAFTED` (`>= 20/24`), verify desktop (`1440px`) + mobile (`390px`) via `MiniBrowse`, and pass `power_verify`.
