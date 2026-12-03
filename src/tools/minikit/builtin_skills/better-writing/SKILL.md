---
name: "better-writing"
description: "Product interface copywriting & UX microcopy standards (jakubkrehel/skills): inventory existing i18n/strings first, one voice & vocabulary, stakes-calibrated tone, whole-sentence i18n + Intl formatting, verb-first buttons, descriptive links, ON-state toggle labels, actionable inline errors, undo over confirm, and forward-pointing empty states."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["better-writing", "ux writing", "microcopy", "interface copy", "button labels", "error message copy", "empty state copy", "destructive confirmation copy", "i18n copy"]
allowed_tools: ["read_file", "grep_search", "patch_file", "design_audit"]
always_apply: false
---

# Product UX Writing & Microcopy Standards (`jakubkrehel/skills`)

Write and audit UI copy so it matches the product's existing vocabulary, translates cleanly, and always tells people what to do next.

## Core Microcopy Invariants
1. **Inventory Existing Strings First**: Search locale files (`locales/`, `messages/`, `*.po`) and surrounding UI before authoring copy. Lock one noun per object (`project` OR `workspace`) and one verb per action (`Archive` everywhere, never *"Move to storage"* in a toast). Apply one capitalization policy per element type (default: sentence case).
2. **Match Tone to Stakes**:
   - Onboarding / success / empty states: warm, clear.
   - Routine settings & actions: neutral, minimal.
   - Errors & destructive confirmations: calm, plain, zero playfulness, zero *"Oops!"*, zero exclamation marks.
   - Security & irreversible data loss: serious, explicit.
3. **Direct, Translatable Sentences**:
   - Address the reader as *"you"* (avoid *"the user"* or deflective *"we"* in errors; avoid mixing *"My account"* beside *"Your settings"*).
   - **Build Strings Whole**: Never concatenate fragments around variables (`"You have " + n + " items"` breaks non-English word order and multi-form plurals). Use full ICU/i18n message templates with locale plural rules and `Intl` number/date/list formatters.
4. **Controls, Links & Toggles**:
   - **Verb-First Buttons**: *"Save draft"*, *"Delete project"* — never *"OK!"* or *"Let's go!"*. Icon-only `aria-label` names the action (*"Delete project"*), never the glyph (*"Trash icon"*).
   - **Self-Explanatory Links**: *"Read the billing docs"* or *"Learn more about exports"* — never *"Click here"* or repeated bare *"Learn more"*.
   - **ON-State Toggles**: Describe what happens when enabled (*"Send read receipts"*, never double-negative *"Don't send..."*). Link directly to referenced settings.
5. **Errors, Destructive Actions, Empty States & Placeholders**:
   - **Actionable Inline Errors**: Place next to the field and state how to fix without blame (*"Choose a password with at least 8 characters"*, *"Unable to save. Check your connection and try again."*). Show format requirements before input, not only on failure.
   - **Undo Beats Confirmation**: Act immediately with Undo for reversible frequent actions. Confirm only irreversible/shared/bulk destruction with a specific title (*"Delete 'Q3 report'?"*), explicit loss summary, and verb+object buttons (`Delete project` / `Cancel`, never `Yes` / `No`; require typing the name for workspaces/repos).
   - **Forward-Pointing Empty States**: Explain what belongs here + offer one clear next action (filtered empty states name the query + *"Clear filters"*). Placeholders show format examples (`name@example.com`), never instructions.
