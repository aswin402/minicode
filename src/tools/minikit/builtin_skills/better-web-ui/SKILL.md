---
name: "better-web-ui"
description: "Production-grade web UI engineering workflow (aladicf/better-web-ui): 5-direction UI variation exploration (add-ui), perceptually uniform OKLCH functional colorization (colorize), and high-conversion accessible forms with spatial label coupling and non-blaming validation (forms)."
version: "1.0.0"
author: "minicode (inspired by aladicf/better-web-ui)"
category: "frontend"
domain: "frontend"
kind: "workflow"
aliases: ["add-ui", "colorize", "better-web-ui-forms"]
triggers: ["better-web-ui", "aladicf", "add-ui", "colorize", "form validation ux", "accessible forms", "5 ui variations", "spatial label grouping"]
allowed_tools: ["read_file", "patch_file", "write_file", "design_system", "design_audit"]
---

# Better Web UI Engineering (`aladicf/better-web-ui`)

Build distinctive, production-grade web interfaces using structured variation exploration, functional OKLCH colorization, and frictionless accessible forms.

## 1. Multi-Direction UI Exploration (`add-ui`)
- Inspect project context first (framework, CSS tokens, existing `.better-web-ui.md` or `DESIGN.md` conventions) so generated components fit the real codebase rather than introducing foreign styling.
- When exploring a key section (hero, pricing, onboarding, dashboard shell, navigation), articulate **3–5 structurally distinct layout directions** varying information architecture and visual hierarchy—not merely swapping background colors.
- Reject AI clichés: no unmotivated neon gradients, monotonous 3-column icon-card grids, or decorative glass blobs masking weak copy.

## 2. Functional OKLCH Colorization (`colorize`)
- Author palettes in perceptually uniform **OKLCH** so lightness and contrast curves stay predictable across light and dark themes.
- Reserve saturated accent hues exclusively for functional signals: primary actions, active navigation, focus rings, and validation states.
- Keep neutral surfaces tinted subtly toward one coherent hue temperature rather than mixing cool and warm grays accidentally.

## 3. High-Conversion Accessible Forms (`forms`)
- **Spatial Proximity**: Couple each `<label>` tightly to its `<input>` (`4px–6px` gap), separate fields within a group (`12px–16px`), and use generous breaks (`28px–36px`) between distinct logical groups (e.g., Account vs Billing). Never apply flat uniform spacing down a long form column.
- **Contextual Hints**: Place format expectations (e.g., `MM/YY`, password requirements) concisely inline via `aria-describedby` rather than long prose paragraphs or disappearing placeholder-only hints.
- **Non-Blaming Validation**: Write actionable recovery messages (*"Enter a valid email address like name@domain.com"*, never *"Invalid input"* or *"You made an error"*). Validate on blur / submit first, then clear errors live as the user corrects the field.
- **Predictable Submit States**: Keep primary submit actions discoverable; show inline progress indicators during submission and move focus cleanly to the first invalid field or error summary on failure.
