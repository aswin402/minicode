---
name: "beautiful-shadows"
description: "Multi-layered neutral elevation shadow system & glass depth craft (MengTo/Skills): replaces blunt default Tailwind shadows with optically calibrated multi-stop sm/md/lg shadow utilities, single-elevation-per-state discipline, and crisp dark-mode surface borders."
version: "1.0.0"
author: "minicode (inspired by MengTo/Skills)"
category: "ui-styling"
domain: "frontend"
kind: "reference"
aliases: ["mengto-skills", "mengto", "layered-shadows"]
triggers: ["beautiful-shadows", "beautiful shadows", "mengto", "multi-layered shadow", "elevation shadow", "tailwind shadow utility", "glass dark mode depth"]
allowed_tools: ["read_file", "patch_file", "design_system"]
---

# Beautiful Multi-Layered Shadows & Depth (`MengTo/Skills`)

Replace harsh, single-stop default shadows (`shadow-sm`, `shadow-md`, `shadow-lg`) with optically calibrated multi-layered neutral shadows that create natural light falloff across SaaS interfaces.

## 1. Calibrated Multi-Layer Tailwind Shadow Tiers
- **Beautiful `sm` (compact cards, inputs, pills, quiet interactive surfaces)**:
  `shadow-[0px_2px_3px_-1px_rgba(0,0,0,0.1),0px_1px_0px_0px_rgba(25,28,33,0.02),0px_0px_0px_1px_rgba(25,28,33,0.08)]`
- **Beautiful `md` (standard cards, popovers, dropdowns, elevated panels)**:
  `shadow-[0px_0px_0px_1px_rgba(0,0,0,0.06),0px_1px_1px_-0.5px_rgba(0,0,0,0.06),0px_3px_3px_-1.5px_rgba(0,0,0,0.06),0px_6px_6px_-3px_rgba(0,0,0,0.06),0px_12px_12px_-6px_rgba(0,0,0,0.06),0px_24px_24px_-12px_rgba(0,0,0,0.06)]`
- **Beautiful `lg` (hero showcases, feature callouts, modals, floating overlays)**:
  `shadow-[0_2.8px_2.2px_rgba(0,0,0,0.034),0_6.7px_5.3px_rgba(0,0,0,0.048),0_12.5px_10px_rgba(0,0,0,0.06),0_22.3px_17.9px_rgba(0,0,0,0.072),0_41.8px_33.4px_rgba(0,0,0,0.086),0_100px_80px_rgba(0,0,0,0.12)]`

## 2. Elevation & Surface Discipline
- **One Tier per State**: Assign one clear elevation tier per component state; only step up one level (`sm` -> `md`) when an explicit hover/focus lift communicates interactivity.
- **No Mixed Scales or Colored Glows**: Never mix default Tailwind `shadow-*` presets with custom layered shadows on sibling components, never stack multiple shadow classes on one element, and keep shadows strictly neutral (avoid neon colored drop-shadow glows).
- **Dark-Mode Adaptation**: On dark backgrounds where drop shadows lose contrast, pair subtle elevation shadows with a `1px` crisp top-edge specular highlight (`inset 0 1px 0 rgba(255,255,255,0.08)`) and progressive surface luminance steps rather than heavier black blur.
