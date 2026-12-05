---
name: "wireframe-ui"
description: "IDE-native low-fidelity React/Tailwind wireframing with ~85% production code reuse (aguiarsc/wireframe-ui): structure-first layout prototyping using calibrated <Text> and <Media> placeholder primitives + wireframe.css (zero Lorem Ipsum, zero premature color bikeshedding), followed by in-place progressive replacement into production UI."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["wireframe-ui", "wireframe ui", "wireframe in ide", "low-fidelity wireframe", "wireframe prototype", "mock up screen", "sketch layout first", "promote wireframe", "text-free wireframe"]
allowed_tools: ["block_search", "block_scaffold", "design_audit", "read_file", "write_file", "patch_file", "browser_navigate", "browser_screenshot", "ask_user"]
always_apply: false
---

# IDE-Native Wireframe-First Prototyping (`aguiarsc/wireframe-ui`)

Eliminate throwaway Figma sketches and premature color/copy bikeshedding: wireframe directly in real, responsive React/Tailwind/shadcn components so **~85% of layout, grid, and interactive shell code survives directly into production**.

## Phase 1 — Structure-First Wireframing (Zero Lorem Ipsum)
1. **Isolate Wireframe Tokens (`wireframe.css`)**:
   - Apply neutral grayscale/sketch wireframe styling via a single removable stylesheet (`wireframe.css`) so switching to final design tokens later is a 1-line import swap.
2. **Use Calibrated Structural Placeholders (Never Fake Copy or Fake Images)**:
   - Replace unfinalized headings/paragraphs with a lightweight **`<WireframeText width="sm|md|lg|full" lines={n} />`** bar primitive (matching final line-height and measure) — zero `"Lorem ipsum"` or invented marketing copy.
   - Replace unfinalized imagery/charts with **`<WireframeMedia aspect="16/9|4/3|1/1" label="..." />`** containers preserving exact aspect ratios and responsive bounds.
   - Keep **real interactive primitives and layout shells** (`<Card>`, `<Tabs>`, `<Dialog>`, `<Table>`, `<Input>`, `<Button>`, CSS Grid/Flex splits, sticky headers, navigation drawers) so information architecture, responsive stacking, and user flows can be clicked and verified live in `MiniBrowse`.
3. **Approve Information Architecture First**:
   - Present desktop (`1440px`) and mobile (`390px`) wireframe views for layout/hierarchy sign-off before investing in final typography, color tokens, or photography.

## Phase 2 — In-Place Progressive Production Promotion
1. **Swap Placeholders Without Rewriting Containers**:
   - Replace `<WireframeText />` in-place with real semantic headings (`<h1>`/`<h2>`), bound data, or final copy.
   - Replace `<WireframeMedia />` in-place with real `<img>`/optimized media (`alt`, `aspect-ratio`, `loading="lazy"`) or real interactive charts/components.
2. **Promote Design System & Verify Zero Leftover Stubs**:
   - Remove `@import ".../wireframe.css"` and apply the workspace `DESIGN.md` / Tailwind v4 `@theme` palette and typography tokens.
   - Run `design_audit(action="unslop")` + `design_audit(action="gate")` to guarantee **zero** remaining `wireframe.css` imports, `<WireframeText`, or `<WireframeMedia` stubs before shipping.
