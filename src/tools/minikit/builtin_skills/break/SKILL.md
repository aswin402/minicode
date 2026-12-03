---
name: "break"
description: "Rapid worst-case component stress-test harness workflow (jakubkrehel/skills): mounts one untouched component on a single-column scratch route across hostile production scenarios (60-char unbreakable strings, empty/overflow counts, narrow widths, RTL, missing media), inspects once in browser, annotates breaks inline, and reports Scenario/Observed/Owner."
category: "testing"
kind: "workflow"
globs: []
triggers: ["break", "stress test component", "break component", "worst-case ui scenarios", "overflow stress test", "ui edge case harness"]
allowed_tools: ["read_file", "write_file", "patch_file", "grep_search", "browser_navigate", "browser_screenshot", "ask_user"]
always_apply: false
---

# Component Worst-Case Stress-Test Harness (`jakubkrehel/skills`)

Rapidly isolate **one untouched component** on a single-column scratch page under every hostile scenario it can encounter in production — build, inspect once, mark visible breaks directly on the page, and report in minutes.

## 5-Step Stress-Test Protocol
1. **Scope Exactly One Component**: Target a single component (e.g., text input, user row, metric card) and summarize its props, slots, states, and target container in one sentence.
2. **Infer Realistic Hostile Scenarios from Actual Props**:
   - Stress ONLY axes the component actually accepts (state dropped axes in one line):
     - **Text / Copy**: empty string, 1-word label, 60-character unbreakable token/URL, multi-paragraph overflow, German/long translation expansion, RTL (`dir="rtl"`) & mixed bidi text.
     - **Quantities**: `0` items, `1` item, `50+` items, huge formatted numbers (`$9,999,999.99`, `999,999+`).
     - **Media & States**: missing/broken image, ultra-wide/tall aspect ratio, loading, disabled, error, focused.
     - **Containers**: fixed narrow box (`280px` / `320px`), wide box (`1200px`), constrained height.
3. **Build a Minimal Single-Column Harness Route**:
   - Import the real, untouched component into an isolated scratch route (use `"use client"` in Next.js App Router so fixture props never drop across RSC boundaries).
   - Render each scenario vertically in a single column with a plain short label and fixed-width wrapper per scenario — add ZERO custom fonts, theme overrides, or live production state.
4. **Look Once & Annotate Visible Breaks**:
   - Load the harness route once in `MiniBrowse` (`browser_navigate`, `browser_screenshot`) and skim top-to-bottom for **observed** visual breaks (*"60-char string escapes card right edge"*, never speculative guesses or taste preferences).
   - Add a crisp one-line break note under each failing scenario's label on the harness page in one edit so the page stands on its own as a visual report.
5. **Report & Leave Up Until Cleanup**:
   - Output a `Scenario | Observed | Owner` table (broken scenarios first, mapping each break to its owning `better-*` skill — *"Everything survived"* is a complete result). Do not auto-fix unless asked; delete the scratch route and fixtures cleanly when the user confirms they are done.
