---
name: "ui-taste"
description: "Empirical live-measured UI reference workflow (rob1-alt/ui-taste): selects 1-to-3 real-world reference families with explicit helps/hurts risk tradeoffs, grounds typography/spacing/buttons in measured browser metrics, enforces art-direction image slots (never hallucinated illustrations; public-domain Met/Cleveland fallback), and verifies desktop+mobile 44px touch targets & zero overflow."
category: "ui-styling"
kind: "workflow"
globs: []
triggers: ["ui-taste", "ui taste", "uitaste", "reference family", "empirical ui reference", "art direction slots", "pricing page taste", "404 page taste", "status page taste", "changelog page taste", "museum artwork fallback"]
allowed_tools: ["design_system", "design_audit", "block_palettes", "block_search", "browser_navigate", "browser_eval", "browser_qa_audit", "browser_screenshot", "read_file", "write_file", "patch_file"]
always_apply: false
---

# Empirical UI Taste & Live-Measured References (`rob1-alt/ui-taste`)

Ground visual decisions in **real, measured production benchmarks** and browser-computed geometry rather than vague style adjectives or generic AI defaults (cream ground + random italic serif + pill badges + 3-column emoji icon grids + fake metric rows).

## 4-Step Empirical Taste Workflow
1. **Step 1 — Context & Page-Type Benchmarking**:
   - Classify the exact page archetype (`landing`, `pricing` [3/4-tier], `dashboard`, `docs`, `404`, `status`, `changelog`, `careers`, `app screen`) and structural pattern (`split hero`, `photo hero`, `bento`, `mono labels`, `editorial serif`, `dark technical`).
   - If the user provides a reference URL, inspect it in `MiniBrowse` (`browser_navigate` + `browser_eval`) at desktop (`1440x900`) and mobile (`390x844`) to measure real `getComputedStyle` typography scales, line heights, header height, button padding/height, surface hexes, and section spacing.
2. **Step 2 — 1-to-3 Reference Family Selection + Risk Tradeoff Brief**:
   - Before writing UI code, select **1 to 3 concrete reference families** and state explicitly for each:
     - **Helps by:** the exact structural/typographic/rhythm strength borrowed for this product.
     - **Risks hurting by:** where blindly copying that reference would clash with this product's audience, density, or brand (preventing cargo-cult cloning).
3. **Step 3 — Execution, Rhythm & Art-Direction Image Slots**:
   - **Deliberate Left-Aligned Grids & Alternating Rhythm**: Prefer crisp left-aligned composition on explicit columns over centering every block; alternate section silhouettes and visual density rather than repeating identical 3-column card rows.
   - **Macro vs Micro Spacing**: Maintain unmistakably larger macro-spacing between sections than micro-spacing inside component groups.
   - **Real Art Direction (Zero Hallucinated Assets)**: Never invent fake SVG illustrations, fake product stats, or stock clichés. Define explicit **image slots** (aspect ratio, tonal register, subject brief, veil/contrast treatment). When user assets exist, match container aspect ratios and tune dark/light scrims to guarantee text contrast. When real editorial artwork is needed with no supplied asset, prefer curated public-domain works (e.g., The Metropolitan Museum of Art or Cleveland Museum of Art open-access collections) with proper attribution.
4. **Step 4 — Live Desktop + Mobile Browser Verification**:
   - Inspect the rendered app via `MiniBrowse` at both desktop (`1440px`) and mobile (`390px`) to confirm: zero horizontal overflow (`scrollWidth <= innerWidth`), interactive mobile targets `>= 44x44px`, computed body contrast `>= 4.5:1`, zero broken images, and visual alignment matching your Reference Tradeoff Brief.
