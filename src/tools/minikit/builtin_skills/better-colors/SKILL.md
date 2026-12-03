---
name: "better-colors"
description: "Perceptual color system & contrast standards (jakubkrehel/skills): OKLCH ramps with tightened 50-200 steps, primitive vs semantic role tokens, >=15 deg hue separation, single filled primary action, measured rendered-pair contrast, oklab/oklch gradients, sRGB fallbacks for P3, and dark-mode chroma tuning."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["better-colors", "color system audit", "oklch ramp", "semantic color tokens", "measured contrast", "p3 color gamut", "dark mode chroma", "oklab gradient"]
allowed_tools: ["design_system", "design_audit", "read_file", "patch_file"]
always_apply: false
---

# Perceptual Color Systems & Measured Contrast (`jakubkrehel/skills`)

Build and audit color systems mathematically — **never guess contrast ratios or pick perceptual ramps purely by eye**. Use `design_audit(action="contrast", fg="...", bg="...")` to compute exact WCAG ratios.

## Core Color System Invariants
1. **Match Notation & Prune Unused Ramps**: Reuse the project's existing notation (never scatter stray `oklch()` inside a hex codebase unless migrating). For greenfield systems default to `oklch()`. Ship one neutral ramp, one accent ramp, and only the status ramps actually rendered.
2. **Two-Tier Tokens (Primitives vs. Semantic Roles)**:
   - Primitives name raw ramp steps (`--blue-600`) and are NEVER referenced directly inside components.
   - Semantic tokens name the job (`--color-text-secondary`, `--color-bg-surface`, `--color-accent-solid` — never hue/component names like `--color-blue-button`) and point to primitives so dark/high-contrast themes rebind cleanly. Never borrow a `border` token for text or vice versa.
3. **Perceptual Ramp Geometry**:
   - Hold constant OKLCH hue across a ramp, peak chroma mid-ramp, scale chroma proportionally to each hue's own gamut maximum, and tighten light steps (`50–200`) to `~0.04–0.05` OKLCH `L` increments.
   - **Dark Mode Is Not Inverted Light Mode**: Lower accent chroma, widen dark-end steps, pick ONE switching mechanism (`.dark` class OR `prefers-color-scheme`, never both), and remeasure every pair.
   - Declare an sRGB fallback BEFORE vivid P3 colors inside `@media (color-gamut: p3)`.
4. **Meaning, Hierarchy & Rendered Contrast**:
   - Keep distinct semantic meanings (e.g., brand accent vs danger/status) `>= 15°` apart in OKLCH hue, and never rely on color alone without an icon or label.
   - Fill **one primary action per view** (color on background, not colored text on neutral buttons) while peers stay neutral.
   - Measure text against the **actual rendered background** (accounting for alpha `/50`, `rgba`, `color-mix`, or background imagery; note `text-white` on Tailwind `500` fails `4.5:1` for most hues). Fix failing contrast by shifting **lightness (`L`)**, not hue.
   - Interpolate gradients `in oklab` by default (`in oklch` when a two-hue gradient turns muddy gray in the middle).
