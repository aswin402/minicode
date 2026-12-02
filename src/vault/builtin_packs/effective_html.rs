//! Native built-in Effective HTML artifact skill pack from `plannotator/effective-html`.
//!
//! Turns the browser into an immediate visual review, prototyping, and diagramming surface
//! via self-contained single-file HTML/CSS/JS artifacts with zero build steps.

use crate::vault::builtin::BuiltinSkillDef;

pub const EFFECTIVE_HTML_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "html",
        content: r#"---
name: "html"
description: "Create useful, self-contained single-file HTML artifacts (explainers, wireframes, interactive prototypes, roadmaps, architecture diagrams, one-pagers) with zero build steps (plannotator/effective-html)."
category: "frontend"
kind: "workflow"
globs: []
triggers: ["effective-html", "single-file html", "html artifact", "html explainer", "html report", "visual artifact", "standalone html", "browser artifact"]
allowed_tools: ["write_file", "patch_file", "browser_navigate", "browser_screenshot", "browser_inspect_dom", "browser_qa_audit"]
always_apply: false
---

# Effective Single-File HTML Artifacts (`plannotator/effective-html`)

Use the browser as a direct design, architecture, and communication surface whenever a visual artifact explains structure, flows, or trade-offs faster than walls of Markdown.

## Core Invariants
1. **Self-Contained & Zero-Build**: Emit a single `.html` file with inline `<style>` and `<script>` that opens cleanly directly in any browser (no bundler required; graceful fallback system fonts).
2. **Match Fidelity to the Question — Then Stop**:
   - Structure/navigation question → low-fidelity `html-wireframe`.
   - Interaction/flow question → single-flow `html-prototype`.
   - System/architecture relationship → SVG-first `html-diagram`.
   - Sequence/rollout roadmap → `html-plan`.
   - Fast executive/team share → `one-pager` or `big-pics-little-words`.
   - Stop building the moment the artifact answers the actual question.
3. **Responsive, Accessible & Printable**: Use semantic HTML (`<main>`, `<section>`, `<nav>`, `<figure>`), readable line lengths (`55ch–70ch`), keyboard focus visibility, high contrast (`>= 4.5:1`), and clean desktop + mobile reflow.
4. **Visual Self-Check**: Verify rendered layout in `MiniBrowse` (`browser_navigate` + `browser_screenshot` / `browser_inspect_dom` / `browser_qa_audit`) when visual correctness matters so zero elements clip, collide, or overflow horizontally.

## Reference Routing Table
| Artifact Need / Signal | Load Specialized Built-In Skill (`vault_show`) |
| --- | --- |
| Low-fidelity layout, hierarchy & navigation testing | `html-wireframe` |
| Clickable interactive flow with realistic states | `html-prototype` |
| Visual project roadmap, milestones & rollout plan | `html-plan` |
| SVG architecture, sequence, process, or state diagrams | `html-diagram` |
| Oversized visual explainer with minimal words | `big-pics-little-words` |
| Single-page team brief (Claim -> Evidence -> Action) | `one-pager` |
| Visual palette, typography & layout direction for HTML | `design-artifact` |
"#,
    },
    BuiltinSkillDef {
        name: "html-wireframe",
        content: r#"---
name: "html-wireframe"
description: "Intentionally low-fidelity grayscale HTML wireframes for testing page hierarchy, information architecture, content priority, and navigation flows before visual polish (plannotator/effective-html)."
category: "frontend"
kind: "reference"
globs: []
triggers: ["html-wireframe", "wireframe", "low-fidelity", "lo-fi mockup", "layout skeleton", "information architecture", "screen structure"]
always_apply: false
---

# Low-Fidelity HTML Wireframes (`plannotator/effective-html`)

## Core Invariants
1. **Keep It Intentionally Unfinished**: Restrict styling strictly to neutral grayscale (`#ffffff`, `#f4f4f5`, `#d4d4d8`, `#52525b`, `#18181b`), crisp `1px` dashed/solid structural borders, and system sans/monospace fonts. Visual polish distracts reviewers from structural flaws.
2. **Real Domain Labels, Never Lorem Ipsum**: Fill headings, navigation items, buttons, and table columns with authentic task-specific labels so reviewers can evaluate information scent and hierarchy honestly.
3. **Annotate Content & Flow Intent**: Use quiet numbered callout notes or an optional toggleable annotation drawer explaining what each zone must accomplish, empty states, and primary user path.
4. **Strict Boundary**: Do NOT add gradients, shadows, brand palettes, photos, or elaborate animations. Once layout hierarchy is approved, graduate to `html-prototype` or `design-taste-frontend`.
"#,
    },
    BuiltinSkillDef {
        name: "html-prototype",
        content: r#"---
name: "html-prototype"
description: "Single-file interactive HTML prototypes implementing one credible end-to-end user flow with realistic state transitions, keyboard/mouse handling, and edge states (plannotator/effective-html)."
category: "frontend"
kind: "reference"
globs: []
triggers: ["html-prototype", "interactive prototype", "clickable prototype", "ui prototype", "mock flow", "stateful prototype"]
always_apply: false
---

# Interactive Single-File HTML Prototypes (`plannotator/effective-html`)

## Core Invariants
1. **Implement One Credible Flow End-to-End**: Focus deeply on the single user journey being tested (e.g., filter → inspect → confirm → undo) rather than faking 12 dead sidebar tabs.
2. **Real Client State Machine**: Drive UI rendering from a clean vanilla JS state object (`render()`) supporting real mouse + keyboard interaction (`Enter`, `Escape`, arrow navigation, form validation, optimistic updates).
3. **Surface Non-Happy States**: Include a subtle floating prototype state switcher (bottom corner) letting reviewers inspect `Normal`, `Empty`, `Loading`, and `Error` states in one click.
4. **Self-Contained Realism**: Seed deterministic realistic mock fixtures directly inline so the prototype works completely offline with zero broken external API calls.
"#,
    },
    BuiltinSkillDef {
        name: "html-plan",
        content: r#"---
name: "html-plan"
description: "Visual single-file HTML project roadmaps, rollout sequences, dependency phases, and implementation plans preserving explicit source commitments (plannotator/effective-html)."
category: "planning"
kind: "reference"
globs: []
triggers: ["html-plan", "visual plan", "html roadmap", "rollout plan", "implementation timeline", "milestone view"]
always_apply: false
---

# Visual HTML Implementation Plans & Roadmaps (`plannotator/effective-html`)

## Core Invariants
1. **Preserve Source Commitments Faithfully**: Never silently invent deadlines, drop constraints, or alter scope from the source spec/PRD. Flag open questions and assumptions visually with explicit status badges (`Confirmed`, `Assumed`, `Open Decision`).
2. **Sequence, Dependencies & Gates**: Visualize phases in clear chronological/dependency bands showing parallel tracks, blocking prerequisites, verification gates (`tests`, `migrations`, `rollout checks`), and rollback triggers.
3. **Interactive Clarity**: Provide lightweight filter toggles (by owner/layer/phase or risk level) and collapsible task details so executives scan the top-line sequence in 10 seconds while engineers drill into exact files and invariants.
"#,
    },
    BuiltinSkillDef {
        name: "html-diagram",
        content: r#"---
name: "html-diagram"
description: "SVG-first self-contained HTML architecture, sequence, process, state-machine, and system hierarchy diagrams with clean visual routing and zero label collisions (plannotator/effective-html)."
category: "architecture"
kind: "reference"
globs: []
triggers: ["html-diagram", "architecture diagram", "svg diagram", "sequence diagram", "state diagram", "system diagram", "flow diagram", "visual diagram"]
always_apply: false
---

# SVG-First HTML Architecture & System Diagrams (`plannotator/effective-html`)

## Core Invariants
1. **Choose Geometry Matching the Relationship**:
   - Request/response over time → vertical swimlane **Sequence Diagram**.
   - Lifecycle transitions & guards → **State Machine** with explicit entry/terminal nodes.
   - Ownership & trust boundaries → layered **C4 / Architecture Map** with dashed boundary frames.
   - Multi-step branching workflow → left-to-right or top-to-bottom **DAG Flowchart**.
2. **Clean SVG Engineering**: Use explicit `viewBox`, deterministic grid coordinates, `<marker>` arrowheads, orthogonal or smooth cubic paths (`M ... C ...`), generous node padding (`>= 16px`), and explicit label halos so arrows NEVER cross unreadably through text.
3. **Interactive Inspection**: Add click/hover node highlighting (dimming unrelated edges, showing a crisp detail inspector panel with file paths, protocols, or invariants) plus an explicit legend explaining colors and line styles (sync solid vs async dashed).
"#,
    },
    BuiltinSkillDef {
        name: "big-pics-little-words",
        content: r#"---
name: "big-pics-little-words"
description: "Visual-first HTML explainers anchored by oversized diagrams, stark metric anchors, and razor-sharp minimal copy that pass the 3-second squint test (plannotator/effective-html)."
category: "docs"
kind: "reference"
globs: []
triggers: ["big-pics-little-words", "visual explainer", "squint test", "minimal text html", "infographic html", "diagram explainer"]
always_apply: false
---

# Big Pics, Little Words (`plannotator/effective-html`)

## Core Invariants
1. **Pass the 3-Second Squint Test**: If you blur your eyes looking at the page, the single core takeaway, visual anchor, and reading path must still be unmistakable.
2. **Lead With the Visual, Cut Prose by 70%**: Allocate `>= 60%` of each section's area to a crisp SVG diagram, before/after comparison, annotated UI crop, or large tabular metric — limit accompanying copy to one punchy headline (`<= 8 words`) plus 1–2 concrete sentences.
3. **One Concept Per Viewport Band**: Never cram three diagrams and four paragraphs into one dense card. Give each conceptual step breathing room and consistent visual grammar (same color/shape semantics from top to bottom).
"#,
    },
    BuiltinSkillDef {
        name: "one-pager",
        content: r#"---
name: "one-pager"
description: "Single-page HTML team briefs and idea summaries structured into Claim Zone, Evidence Zone, and Action Zone for fast stakeholder alignment (plannotator/effective-html)."
category: "docs"
kind: "reference"
globs: []
triggers: ["one-pager", "one pager", "executive summary html", "team brief", "recap page", "proposal one-pager"]
always_apply: false
---

# High-Signal HTML One-Pagers (`plannotator/effective-html`)

## 3-Zone Architecture
1. **Top — Claim Zone**: One crisp headline stating the proposal, outcome, or decision, paired with a 1-sentence context line and explicit metadata strip (status, owner, date, scope).
2. **Middle — Evidence / Core Zone**: Scannable structured proof — key numbers (`tabular-nums`), before/after comparison, compact visual diagram, or crisp 3-row problem/solution matrix. Zero multi-paragraph walls of text.
3. **Bottom — Action Zone**: Explicit next steps, decision requested from the reader, concrete owners/dates, and links to deeper source artifacts.
4. **Print & Screen Ready**: Constrain max-width (`960px–1100px`), ensure `@media print` fits cleanly onto 1–2 pages without splitting tables or cards awkwardly.
"#,
    },
    BuiltinSkillDef {
        name: "design-artifact",
        content: r#"---
name: "design-artifact"
description: "Creative direction, typography pairing, color tokens, and layout craft for standalone HTML artifacts without imposing a repetitive house style (plannotator/effective-html)."
category: "ui-styling"
kind: "reference"
globs: []
triggers: ["design-artifact", "html styling", "html typography", "html visual direction", "html theme", "artifact aesthetics"]
always_apply: false
---

# Creative Direction for Standalone HTML Artifacts (`plannotator/effective-html`)

## Core Invariants
1. **Tailor Visual Voice to Subject Matter**: Choose a tone matching the content (archival editorial paper for technical writing, deep precision slate for systems telemetry, crisp Swiss grid for specifications) rather than cloning one generic template across every artifact.
2. **Tokenized CSS Custom Properties**: Define `:root` tokens (`--bg`, `--surface`, `--ink`, `--ink-muted`, `--border`, `--accent`, `--radius`, `--font-display`, `--font-sans`, `--font-mono`) so contrast and spacing remain consistent throughout the document.
3. **Typographic Hierarchy & Rhythm**: Pair at most 2 complementary font families, keep tight tracking on large display headings (`-0.02em` to `-0.035em`), use `tabular-nums` on every metric/table column, and enforce an 8px spacing scale (`8/16/24/32/48/64px`).
"#,
    },
];
