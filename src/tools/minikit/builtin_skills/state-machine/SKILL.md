---
name: "state-machine"
description: "Interactive component state workbench workflow (jakubkrehel/skills): enumerates every code-reachable Data/Account/Feature state of one component, mounts the untouched real component on a removable throwaway route with product-shaped fixtures and a grouped ?__state= switcher, verifies every state in browser, and deletes cleanly in one step."
category: "frontend"
kind: "workflow"
globs: []
triggers: ["state-machine", "component state workbench", "preview all component states", "state switcher page", "mock all states", "work on empty loading error states"]
allowed_tools: ["read_file", "write_file", "patch_file", "grep_search", "browser_navigate", "browser_screenshot", "ask_user"]
always_apply: false
---

# Component State Workbench (`jakubkrehel/skills`)

Mount **one real, untouched production component** on a self-contained throwaway scratch route where every code-reachable state is one click away behind a `?__state=` switcher — then delete the entire scratch folder cleanly when finished.

## 6-Step Workbench Protocol
1. **Scope Exactly One Component**: Target a single component (e.g., billing card, audit log table, network panel). If given a whole page, list its components and ask which one to workbench.
2. **Enumerate Code-Reachable States Only**:
   - Inspect the component and its data hooks for actual branches across:
     - **Data**: loading, empty, error, single item, typical dataset, long/paginated dataset, partial resolution, stale refetching.
     - **Account**: plan tiers, roles/permissions (owner vs member).
     - **Feature**: feature flags, trial limits, locked/disabled states.
   - Never add branches to fake unreachable states (list missing design states separately). Name states in product vocabulary (`empty`, `enterprise`, `member-no-access`), grouped under meaningful headings; combine axes only where the code genuinely branches on the combination.
3. **Mount Untouched Component in One Removable Folder**:
   - Create a single isolated scratch route folder (e.g., `/states/<component>`) importing the real component so it inherits production layout, fonts, global styles, and providers automatically. Add `"use client"` in Next.js App Router so fixture data never drops across RSC boundaries.
   - Render one instance at production width; keep route, fixtures, and switcher self-contained in that one folder for single-step deletion.
4. **Feed Realistic Product-Shaped Fixtures at the Data Boundary**:
   - Supply state via (1) component props or (2) existing query-cache/mock-provider seams without modifying the component (ask before adding any new seam).
   - Use realistic product copy, dates, amounts, and item counts — never 3 rows of *"Test item"*. Hold loading/pending states frozen indefinitely rather than auto-resolving on a timer.
5. **Add an Unstyled Grouped `?__state=` Switcher**:
   - Mount a grouped list beside the component (or `<select>` above when space is tight) synced to `?__state=<slug>` so every state is deep-linkable. Keep switcher chrome visually outside the product's design tokens so it never reads as part of the UI.
6. **Verify Every State & Clean Up on Request**:
   - Open the route in `MiniBrowse` (`browser_navigate`, `browser_screenshot`) and flip through every state to prove fixtures actually render (no live cache overwrite or blank regions). Re-check all states after every visual edit.
   - When the user says they are done, delete the scratch folder cleanly and grep to verify zero stray routes or fixture imports remain.
