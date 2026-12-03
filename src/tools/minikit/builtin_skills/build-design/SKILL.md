---
name: "build-design"
description: "Faithful Figma-or-mockup-to-code implementation workflow (jakubkrehel/skills): reads exact values from source design first, maps strictly onto existing project tokens and components (asking before >2px rounding or new tokens), implements only drawn frames/states with zero drive-by diffs, and verifies side-by-side at every breakpoint."
category: "frontend"
kind: "workflow"
globs: []
triggers: ["build-design", "build design", "figma to code", "implement figma", "build from mockup", "match design screenshot", "implement design frame"]
allowed_tools: ["read_file", "write_file", "patch_file", "grep_search", "browser_navigate", "browser_screenshot", "design_system", "ask_user", "power_verify"]
always_apply: false
---

# Faithful Design-to-Code Implementation (`jakubkrehel/skills`)

Turn a Figma frame or design image into production code that **faithfully matches the source design** using the project's existing tokens and components. The design decides — do not inject unsolicited restyling, extra states, or drive-by refactors.

## 5-Step Fidelity Workflow
1. **Read the Design at Its Source**:
   - When given a Figma link, inspect any connected Figma MCP/tools first before saying Figma is unavailable; never fabricate exact Figma values from guesswork.
   - When given only a screenshot/image, state the assumed scale explicitly, treat pixel sizes as ratio estimates, and ask whether a Figma source link exists.
   - Scope strictly to the named frames (treating multi-width frames of the same screen as breakpoints of one piece) and collect exact values for spacing, size, radius, color, typography, and component instances.
2. **Map Strictly onto Existing Project Tokens & Components**:
   - Read the codebase's existing tokens and component library BEFORE writing code:
     - Bound variable / exact value → matching existing token.
     - Raw value with no exact token → nearest existing token (record as `Rounded` in report). Stop and ask via `ask_user` if rounding shifts spacing/size by `> 2px` or lands on a visibly different color step.
     - Existing component instance → reuse the project component + variant.
     - Component with no project equivalent or one-off layer group → inline plain markup (never invent stray arbitrary utilities like `w-[343px]`, raw `#hex` literals, or speculative new component files without approval).
   - Wire real existing data; render not-yet-built backend sections from props and disclose them under **Unwired**.
3. **Build Only What the Design Shows**:
   - Implement only the frames, breakpoints, and explicit states drawn in the design (do not invent unrequested loading/error branches — keep component defaults and list undrawn states under **Missing states**).
   - Leave untouched surrounding copy, icons, and files completely unchanged. If the design conflicts with an accessibility/contrast rule (`better-accessibility` / `better-colors`), build faithfully and flag the conflict in the report.
4. **Side-by-Side Visual Verification**:
   - Render the build via `MiniBrowse` (`browser_navigate`, `browser_screenshot`) at every frame width and compare element-by-element using objective metrics (*"Gap is 12px, design is 16px"*). Fix every mismatch you introduced and re-capture; never claim a match without inspecting the rendered build.
5. **Report & Stop**:
   - Deliver a concise `Element | Design | Built | Status` table (`Matches` / `Rounded to token` / `Deviates`), followed by non-empty lists for **Unwired**, **Missing states**, and **Domain conflicts**, plus the preview URL and verified widths.
