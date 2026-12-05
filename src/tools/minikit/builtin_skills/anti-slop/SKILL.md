---
name: "anti-slop"
description: "Quality filter against generic AI slop across UI, copy, and code comments (miqdadbadjuber/anti-slop): 3-tier enforcement (Hard Gate HIGH, Purpose-Gate MEDIUM requiring functional rationale, Quality Locks LOW), DESIGN.md companion contract, Liveliness Toolkit (Energy/Rhythm/Motion), antislop-code comment cleanup, and mandatory 4-block Delivery Gate."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["anti-slop", "antislop", "antislop-ui", "antislop-code", "antislop-copywriting", "antislop-pixel", "strip ai comments", "remove slop comments", "delivery gate report", "liveliness toolkit"]
allowed_tools: ["design_audit", "design_system", "browser_qa_audit", "browser_screenshot", "read_file", "patch_file", "git_diff", "power_verify"]
always_apply: false
---

# Anti-Slop Quality Filter & Delivery Gate (`miqdadbadjuber/anti-slop`)

**Quality filter — NOT a style guide.** Strip formulaic AI habits across UI, copywriting, and code comments without imposing any single palette or flattening outputs into sterile gray.

## 1. Three Enforcement Tiers
1. **Tier 1 — Hard Gate (`HIGH`, zero exceptions, non-waivable)**:
   - Zero default AI blue-purple gradients or gradient-clipped rainbow headings unless explicitly mandated in `DESIGN.md`.
   - Zero fabricated statistics, fake dates, invented customer logos, or fake testimonials.
   - Zero horizontal overflow across desktop/tablet/mobile (`320px`–`1920px+`), valid WCAG contrast (`>= 4.5:1` body), keyboard-accessible native HTML semantics (`<button>` / `<a href>`), visible `:focus-visible` rings, and real verified assets.
   - Zero filler em-dash overuse, ALL-CAPS hype, or decorative emoji bullet lists in product copy.
2. **Tier 2 — Purpose-Gate (`MEDIUM`, explicit functional rationale required)**:
   - Gradients, glassmorphism (`backdrop-blur`), floating badge pills, icon grids, and card wrappers are permitted **only** when you state a concrete functional purpose (e.g., legibility over imagery, stateful grouping). Remove if purely decorative.
3. **Tier 3 — Quality Locks (`LOW`, cross-file consistency)**:
   - Uniform typography scale, border contrast, spacing rhythm, and interactive state feedback across every file in the project.

## 2. `DESIGN.md` & Liveliness Toolkit
- Treat workspace `DESIGN.md` as **authoritative data to apply**; if absent during UI work, flag output as an undirected draft or initialize a concrete system via `design_system`.
- Prevent sterile gray monotony using the **Liveliness Toolkit**: balance **Energy** (one decisive focal accent + contrast), **Rhythm** (alternating section geometry and density), and **Motion** (purposeful, GPU-composited, `prefers-reduced-motion`-safe transitions).

## 3. `antislop-code` (Diff Comment Cleanup)
- Strip mechanical AI comment narration that restates obvious code (`// Increment counter`, `// Return result`, `// === HELPERS ===` ASCII banners) **without changing executable logic**.
- **Preserve** public doc comments (`///`, JSDoc), `// SAFETY:` proofs, and `// WHY:` comments explaining non-obvious invariants or workarounds.

## 4. Mandatory 4-Block Delivery Gate
Before concluding UI/copy/code cleanup, run `design_audit(action="gate")` + `power_verify` and report a concise 4-block `PASS/FAIL` summary with verifiable evidence for every `PASS`:
- `[Hard Gate]` — contrast, overflow, semantics, honesty checks
- `[Purpose-Gate]` — justified decorative elements (or none)
- `[Liveliness]` — Energy / Rhythm / Motion check
- `[Quality Locks]` — cross-file token & comment hygiene
