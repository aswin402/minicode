---
name: "improve-animations"
description: "Focused UI animation audit and retrofit playbook (emilkowalski/improve-animations): audits existing transitions to remove sluggish ease-in curves, cap durations under 300ms, make state changes interruptible mid-flight, animate GPU-composited properties only, and honor prefers-reduced-motion."
version: "1.0.0"
author: "minicode (inspired by emilkowalski/skills)"
category: "motion-creative"
domain: "motion-creative"
kind: "workflow"
aliases: ["review-animations", "animate-audit"]
triggers: ["improve-animations", "improve animations", "review animations", "audit animations", "choppy transition", "sluggish animation", "prefers-reduced-motion", "interruptible transition"]
allowed_tools: ["read_file", "patch_file", "design_motion", "browser_qa_audit"]
---

# Improve & Audit UI Animations (`emilkowalski/improve-animations`)

Audit existing interfaces to eliminate sluggish, distracting, or janky motion and replace it with crisp, responsive, interruptible transitions.

## 1. Remove Bad Curves & Over-Long Durations
- Search CSS and component code for `ease-in`, `linear` (on non-looping UI controls), generic `transition: all`, and durations above `300ms` on everyday interactions.
- Replace `transition: all` with explicit property lists (`transition: transform 180ms var(--ease-out), opacity 180ms var(--ease-out)`) so unrelated layout changes never animate unintentionally.
- Never animate keyboard-heavy or high-frequency workflows (command palettes, rapid tab switching, list typing) in ways that slow power users down.

## 2. Make Every Transition Interruptible & Compositor-Safe
- Verify rapid double-taps, hover-in/hover-out, and mid-flight open/close reversals: transitions must smoothly reverse from their current visual state instead of snapping or replaying from zero.
- Animate strictly `transform`, `opacity`, and `clip-path` rather than layout-triggering properties (`height`, `margin`, `top`, `left`), and set `transform-origin` intentionally (e.g., popovers scaling from their trigger edge at `scale(0.96)` -> `1`).
- Skip entrance animations on elements already visible on initial page load unless explicitly choreographed.

## 3. Accessibility & Reduced Motion Gate
- Wrap non-essential translational/scaling motion in `@media (prefers-reduced-motion: reduce)`—fall back to instant transitions or brief cross-fades (`opacity` only) while preserving functional feedback.
