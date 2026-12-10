---
name: "apple-design"
description: "Apple WWDC fluid interface and motion engineering for web & apps (emilkowalski/apple-design): continuous spring interruption, velocity inheritance, iOS sheet/drawer curves, tactile press feedback, rubber-band overscroll, and concentric nested radii."
version: "1.0.0"
author: "minicode (inspired by emilkowalski/skills)"
category: "motion-creative"
domain: "motion-creative"
kind: "workflow"
aliases: ["apple-fluid-interfaces", "wwdc-motion"]
triggers: ["apple-design", "apple design", "fluid interfaces", "dynamic island spring", "ios drawer curve", "velocity inheritance", "rubber banding", "concentric radius"]
allowed_tools: ["read_file", "patch_file", "design_motion", "design_system"]
---

# Apple Fluid Interface Craft (`emilkowalski/apple-design`)

Translate Apple's WWDC fluid interface principles into responsive web and native-feel applications where every gesture feels physically grounded and immediately redirectable.

## 1. Fluid Motion & Continuous Interruption
- **Always Redirectable**: Users should never have to wait for an animation to finish before acting again. Drive stateful sheets, cards, and Dynamic-Island-style morphs with velocity-preserving springs so mid-flight retargeting stays seamless.
- **Velocity Projection**: When a user flicks a drawer, carousel, or swipeable card, project its release velocity to determine the target detent—never ignore flick momentum with a fixed distance threshold alone.
- **iOS Sheet & Drawer Curve**: For CSS-driven drawers and modals, use `cubic-bezier(0.32, 0.72, 0, 1)` with subtle background scale-down and dimmed scrim for clear spatial layering.

## 2. Tactile Physics & Spatial Coherence
- **Tactile Press Feedback**: Apply subtle, immediate press feedback (`scale(0.97)` on buttons/cards over `100ms–140ms`) without bouncy overshoot on utilitarian controls.
- **Rubber-Band Boundaries**: Apply damped asymptotic resistance when dragging past min/max scroll or sheet limits so edges feel soft rather than dead.
- **Spatial Continuity**: Elements should emerge from and collapse back toward the control that summoned them (`transform-origin` anchored to trigger geometry), maintaining clear spatial memory across views.

## 3. Concentric Geometry & Material Hierarchy
- Match nested corner radii mathematically (`innerRadius = max(0, outerRadius - padding)`) so cards, badges, and media sit harmoniously inside containers.
- Layer translucent materials (`backdrop-filter: blur(...) saturate(180%)`) sparingly with crisp hairline borders (`1px solid rgba(...)`) and verified text legibility across dynamic backgrounds.
