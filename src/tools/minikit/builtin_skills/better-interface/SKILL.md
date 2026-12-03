---
name: "better-interface"
description: "Cross-discipline interface review orchestrator (jakubkrehel/skills): routes a screen, flow, or interface across better-accessibility, better-layout, better-writing, better-typography, better-colors, better-ui, and better-motion, applies 13 automatic HIGH escalation triggers and the 5-rung Cheapest-Fix ladder, and returns one consolidated ranked report."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["better-interface", "better interface", "interface audit", "review screen", "review ui flow", "ranked interface report", "jakubkrehel", "interfaces.dev"]
allowed_tools: ["vault_show", "design_audit", "design_system", "design_motion", "browser_navigate", "browser_qa_audit", "browser_inspect_dom", "browser_screenshot", "read_file", "grep_search"]
always_apply: false
---

# Cross-Discipline Interface Review (`jakubkrehel/skills`)

Orchestrate a full evidence-based interface audit across all 7 domain skills and consolidate findings into **one ranked report** (read-only by default unless asked to implement fixes). For branch/PR/uncommitted diff reviews, route to `interface-review`.

## 1. Evidence Over Taste & Domain Order
1. **Resolve Scope & Project Idioms**: Name the exact screen/flow reviewed (including loading, empty, error, and 320px states). Read existing tokens, component libraries, and docs (`DESIGN.md`, `AGENTS.md`) — write every fix in the project's own styling system.
2. **Audit in Foundational Order** (load each domain skill via `vault_show`; mark any uninspected domain `Not reviewed`):
   1. `better-accessibility`
   2. `better-layout`
   3. `better-writing`
   4. `better-typography`
   5. `better-colors`
   6. `better-ui`
   7. `better-motion`
3. **Verify Runtime Claims**: Cite `path/to/file:line` for source findings and inspect rendered output in `MiniBrowse` (`browser_qa_audit`, `browser_screenshot`) whenever runtime rendering decides the verdict. Never report an unverified runtime guess as confirmed.

## 2. 13 Automatic `HIGH` Escalation Triggers (Exempt from Cap)
Any confirmed instance is `HIGH` on sight and never averaged down:
1. Interactive control lacking an accessible name.
2. Keyboard-reachable control lacking a visible `:focus-visible` indicator.
3. Pointer-reachable control/path unreachable by keyboard.
4. Motion or autoplay ignoring `prefers-reduced-motion`.
5. Content or control clipped/overlapped/unreachable at `320px` width or `200%` zoom.
6. Body or control text failing required WCAG contrast (`4.5:1` / `3:1`).
7. State or meaning carried by color alone.
8. Destructive action without confirmation, undo, or distinct treatment.
9. Truncated content with no way to reach the full text.
10. Control/content hidden past a scroll edge or disclosure with no visible cue.
11. Error message stating no recovery action.
12. Semantic color contradicting its meaning (e.g., danger hue on non-destructive action).
13. State change carried by motion alone with no persistent static cue.

## 3. The 5-Rung Cheapest-Fix Ladder
Always propose the earliest rung that resolves the defect:
1. **Delete** (redundant separator, noisy high-frequency animation, redundant ARIA, unused color ramp).
2. **Use the platform** (native `<button>`, `<dialog>`, `<a href>`, browser focus ring).
3. **Reuse project tokens/primitives** before inventing values.
4. **Correct the value** (exact radius, easing, gap, contrast step).
5. **Add** a new token, media query, or wrapper only when rungs 1–4 cannot solve it.

Consolidate shared-token/component root causes into one row listing all affected locations, cap the merged table at `<= 15` findings (triggers exempt), and close with Verification + Verdict.

## Reference Routing Table
| Need / Signal | Load Built-In Skill (`vault_show`) |
| --- | --- |
| Surface radius, optical alignment, shadows, icons | `better-ui` |
| Durations, springs, enters/exits, `layoutId` | `better-motion` |
| Type scale, line-height, wrapping, `tabular-nums` | `better-typography` |
| OKLCH ramps, semantic tokens, rendered contrast | `better-colors` |
| WCAG 2.2 keyboard, focus, ARIA, forms, zoom | `better-accessibility` |
| Spacing, logical RTL properties, container queries | `better-layout` |
| Interface copy, buttons, errors, empty states | `better-writing` |
| Branch/PR/diff UI regression audit | `interface-review` |
| Reverse-engineer a live effect or site stack | `explain-interface` |
| Faithful Figma/image-to-code implementation | `build-design` |
| Component state workbench / variants / stress test | `state-machine`, `variant`, `break` |
