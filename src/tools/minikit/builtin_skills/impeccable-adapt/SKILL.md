---
name: "impeccable-adapt"
description: "Adaptive responsive layout, device ergonomics & resilient state engineering (pbakaus/adapt): restructures interfaces cleanly across mobile/tablet/desktop viewports, container queries, touch vs pointer inputs, loading skeletons, and graceful empty/first-run states."
version: "1.0.0"
author: "minicode (inspired by pbakaus/impeccable adapt)"
category: "ui-styling"
domain: "frontend"
kind: "workflow"
aliases: ["pbakaus-adapt", "adapt-layout"]
triggers: ["impeccable-adapt", "pbakaus/adapt", "adaptive layout", "responsive adaptation", "container queries adapt", "empty state design", "first-run state", "touch vs pointer"]
allowed_tools: ["read_file", "patch_file", "design_audit", "browser_qa_audit"]
---

# Adaptive Responsive & Resilient State Craft (`pbakaus/adapt`)

Adapt interfaces thoughtfully across screens, input modalities, network conditions, and data states rather than merely shrinking desktop layouts onto mobile viewports.

## 1. Structural Cross-Device Adaptation
- **Reflow by Task, Not Shrink-to-Fit**: Transform dense multi-column desktop tables into scannable stacked cards or master-detail panes on narrow viewports; move deep top navigation into ergonomic bottom bars or focused sheets on mobile.
- **Component-Driven Responsiveness**: Prefer CSS `@container` queries and intrinsic grids (`repeat(auto-fit, minmax(min(260px, 100%), 1fr))`) so reusable cards adapt cleanly whether placed in a narrow sidebar or a full-width stage.
- **Input Modality Awareness**: Use `@media (hover: hover)` / `@media (pointer: coarse)` so touch users never depend on hover-only actions, and guarantee safe-area insets (`env(safe-area-inset-*)`) and `100dvh` viewport stability.

## 2. Loading, Empty & First-Run Resilience
- **Skeleton Parity**: Match skeleton placeholder geometry closely to loaded content so layout never jumps when data resolves.
- **Purposeful Empty & First-Run States**: Never leave blank white rectangles—explain what belongs in the space and provide one clear primary action to populate or configure it.
- **Graceful Degradation**: Handle slow connections, partial failures, and long localized strings cleanly with inline retry controls and zero horizontal scroll at `320px`.
