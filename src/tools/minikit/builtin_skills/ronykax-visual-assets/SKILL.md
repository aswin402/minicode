---
name: "ronykax-visual-assets"
description: "Cohesive SVG icon sets, custom SVG stickers, and OKLCH shadcn themes (ronykax/skills): draws product-matched SVG icon libraries logged in ICONS.md/icons.yaml (draw-icons), hand-crafted SVG stickers (make-stickers), and contrast-verified OKLCH shadcn/ui themes (shadcn-theme)."
version: "1.0.0"
author: "minicode (inspired by ronykax/skills)"
category: "ui-styling"
domain: "frontend"
kind: "reference"
aliases: ["draw-icons", "make-stickers", "shadcn-theme", "ronykax"]
triggers: ["ronykax", "draw-icons", "draw icons", "make-stickers", "svg stickers", "shadcn-theme", "custom svg icon set", "icons.md", "oklch shadcn theme"]
allowed_tools: ["read_file", "write_file", "patch_file", "design_system"]
---

# Product-Matched Visual Assets & Themes (`ronykax/skills`)

Craft cohesive custom SVG icons, expressive SVG stickers, and perceptually balanced OKLCH `shadcn/ui` themes that match an application's exact brand identity.

## 1. Custom Product-Matched Icon Sets (`draw-icons`)
- Audit the app's typography weight, corner radius, and visual mood before drawing any icon so stroke weights, terminals, and geometry align seamlessly with surrounding UI.
- Lock a single strict geometric contract across the entire icon family: fixed `viewBox="0 0 24 24"`, consistent live-area padding (`2px` inset), uniform `stroke-width` (`1.5` or `1.75`), consistent `stroke-linecap` / `stroke-linejoin`, and `currentColor` inheritance.
- Persist the icon system specification in `ICONS.md` (or `icons.yaml`) documenting grid rules, style mode (outline, solid, duotone, pixel), optical sizing offsets, and every symbol's semantic meaning so future icons stay visually unified.

## 2. Hand-Crafted SVG Stickers (`make-stickers`)
- Design expressive die-cut SVG stickers for empty states, onboarding moments, and editorial accents using clean vector paths, a subtle outer die-cut contour (`#ffffff` / surface-matched stroke), and restrained layered shadows.
- Keep sticker palettes locked to 3–5 harmonious brand tones and optimize coordinates so SVGs stay lightweight and crisp at any DPI.

## 3. OKLCH `shadcn/ui` Theme Generation (`shadcn-theme`)
- Generate complete light and dark `:root` / `.dark` CSS custom property sets (`--background`, `--foreground`, `--card`, `--popover`, `--primary`, `--secondary`, `--muted`, `--accent`, `--destructive`, `--border`, `--input`, `--ring`, `--chart-1..5`) in **OKLCH**.
- Pair every foreground/background token with verified WCAG AA contrast (`>= 4.5:1` for text, `>= 3:1` for interactive borders and focus rings) and preserve chroma balance when inverting into dark mode.
