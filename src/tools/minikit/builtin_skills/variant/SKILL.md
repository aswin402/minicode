---
name: "variant"
description: "Multi-variant UI design exploration workflow (jakubkrehel/skills): builds 3 purposeful variants of one component along ONE primary axis (Structure, Density, Emphasis, Type, or Voice) clearing the accessibility floor, hosts them live in the real page behind a ?__variant= picker, presents unbiased tradeoffs, then promotes the winner and cleans up."
category: "frontend"
kind: "workflow"
globs: []
triggers: ["variant", "ui variants", "explore design variants", "3 variants of component", "variant picker", "compare ui options"]
allowed_tools: ["read_file", "write_file", "patch_file", "grep_search", "browser_navigate", "browser_screenshot", "design_system", "design_audit", "ask_user"]
always_apply: false
---

# Purposeful UI Variant Exploration (`jakubkrehel/skills`)

Build **three genuinely distinct answers** (5 only when requested) to a single UI brief, mounted full-size inside the real page behind a `?__variant=` switcher so the user compares real context and promotes one winner cleanly.

## 6-Step Variant Protocol
1. **Scope One UI Piece & Read the Ground**:
   - Focus on one concrete component (e.g., metric card, pricing header, command bar). Read the project's styling system, design tokens, component primitives, density, voice, and neighbouring chrome so every variant looks ready to ship tomorrow.
2. **Choose ONE Primary Axis (Never Mere Accent Tints)**:
   - Pick a single axis and place each variant at a clearly distinct position on it:
     - **Structure** (`better-layout`): grouping, column count, order, collapse behavior.
     - **Density** (`better-layout`): spacing scale and information density.
     - **Emphasis** (`better-colors`): where filled color anchors attention vs recedes.
     - **Type** (`better-typography`): scale steps, weight contrast, measure.
     - **Voice** (`better-writing`): labels, tone, and copy density.
   - Give every variant a descriptive directional name (`Quiet`, `Editorial`, `Dense` — never `Option A / B / C`).
3. **Clear the Non-Negotiable Accessibility Floor on Every Variant**:
   - Accessibility, keyboard reachability, `:focus-visible`, contrast, `prefers-reduced-motion`, `320px`/`200%` reflow, and recoverable errors are NEVER traded off as an axis — drop any direction that violates the `better-interface` floor.
4. **Host Full-Size in the Real Page Behind `?__variant=`**:
   - Render one full-size variant at a time in its real production slot with real neighbours and realistic product data (never scaled thumbnails, never *"Lorem ipsum"* or 3 fake rows).
   - Switch via `?__variant=<name>` using a grouped picker visibly outside the product's design system. Only the hosting page imports the temporary variants; nothing else may import from the harness.
5. **Verify & Present Unbiased Tradeoffs**:
   - Inspect every variant live in `MiniBrowse` (`browser_navigate`, `browser_screenshot`) at both desktop and mobile (`375px` / `1440px`) with clean console output.
   - Present a crisp `Variant | Axis position | Right when | Costs` table without biasing a favourite unless directly asked.
6. **Promote Winner & Delete Harness Cleanly**:
   - Once chosen, implement the winning direction cleanly using project conventions, delete all temporary variants + picker + hosting imports, and grep for `__variant` to verify zero leftover harness code.
