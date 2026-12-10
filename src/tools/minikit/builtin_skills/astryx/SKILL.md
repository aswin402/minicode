---
name: "astryx"
description: "Meta Astryx open-source design system for React 19 & StyleX (meta/astryx): @astryxdesign/core accessible primitives, @astryxdesign/cli scaffolding, semantic StyleX design tokens, brand theming & dark mode, and high semantic-token-ratio component composition."
version: "1.0.0"
author: "minicode (inspired by meta/astryx)"
category: "frontend"
domain: "frontend"
kind: "reference"
aliases: ["astryxdesign", "meta-astryx", "stylex-astryx"]
globs: ["**/astryx*.config.*", "**/*stylex*"]
triggers: ["astryx", "meta/astryx", "@astryxdesign/core", "@astryxdesign/cli", "stylex design system", "astryx tokens", "semantic token ratio"]
allowed_tools: ["read_file", "patch_file", "write_file", "exec_cmd", "design_system"]
---

# Meta Astryx Design System (`meta/astryx`)

Build accessible, brand-themable React 19 applications with **Astryx** (`@astryxdesign/core` + StyleX) using semantic design tokens and zero ad-hoc styling drift.

## 1. Setup & Agent Context Bootstrapping
- Prefer official `@astryxdesign/cli` scaffolding and inspect existing Astryx configuration, theme definitions, and generated component docs before authoring custom primitives.
- Compose screens out of `@astryxdesign/core` accessible primitives and page templates rather than rebuilding dialogs, focus traps, popovers, or form controls from scratch.

## 2. Semantic StyleX Token Discipline
- Author custom overrides exclusively via **StyleX** (`stylex.create`, `stylex.props`) bound to Astryx semantic tokens (surface, text, border, spacing, radius, elevation, motion) rather than hardcoded hex colors, magic pixel offsets, or raw inline `style={{}}` hacks.
- Maximize **semantic token ratio** and minimize **decisions per element**: rely on component variants and theme tokens so dark mode, high-contrast themes, and brand swaps propagate automatically with zero per-component overrides.

## 3. Accessibility, Theming & Quality Verification
- Preserve keyboard navigation, ARIA roles, roving focus, and WCAG contrast guarantees built into `@astryxdesign/core` when composing custom layouts.
- Verify both light and dark themes plus responsive viewports via `MiniBrowse` (`browser_qa_audit`) and ensure zero raw un-tokenized color/spacing leaks remain in StyleX blocks.
