//! Native built-in Editorial Diagram Design (`cathrynlavery/diagram-design`),
//! Editable Draw.io Architecture (`Agents365-ai/drawio-skill`), and
//! Consistent Animated SVG Icon Craft (`kubai087/kubai-icons`) skill pack.

use crate::vault::builtin::BuiltinSkillDef;

pub const DIAGRAMS_ICONS_PACK_SKILLS: &[BuiltinSkillDef] = &[
    // =========================================================================
    // 1. cathrynlavery/diagram-design (Editorial Publication SVG Diagrams)
    // =========================================================================
    BuiltinSkillDef {
        name: "diagram-design",
        content: r#"---
name: "diagram-design"
description: "Editorial publication-quality self-contained HTML+SVG diagrams (cathrynlavery/diagram-design): zero Mermaid slop, zero muddy shadows, 50+ topologies (architecture, sequence, ERD, Sankey, swimlanes, quadrants), brand-matched palettes, and clean SVG routing."
category: "architecture"
kind: "reference"
globs: []
triggers: ["diagram-design", "editorial diagram", "publication diagram", "no mermaid slop", "svg diagram", "sankey diagram", "swimlane diagram", "quadrant diagram", "gantt svg", "visual explainer diagram"]
allowed_tools: ["design_system", "design_audit", "write_file", "patch_file", "browser_navigate", "browser_screenshot"]
always_apply: false
---

# Editorial Diagram Design (`cathrynlavery/diagram-design`)

Create publication-grade, self-contained HTML + inline SVG diagrams — **no muddy drop shadows, no generic Mermaid slop, no colliding arrows**.

## Core Craft Invariants
1. **Pick the Exact Topology for the Information**:
   - Processes & branching logic → left-to-right **Flowchart** or role-banded **Swimlane**.
   - Time-ordered calls & protocols → vertical **Sequence Diagram** with crisp activation bars.
   - Proportional flows & budgets → smooth **Sankey Diagram** with proportional ribbon widths.
   - Strategic trade-offs → 2×2 **Quadrant** or **Comparison Matrix**.
   - Systems & ownership → layered **Architecture / C4 Diagram** with dashed boundary groups and data-store cylinders.
   - Schedules & schemas → crisp **Timeline / Gantt** or **Entity-Relationship Diagram (ERD)**.
2. **Editorial Visual System (No Shadows, No Clutter)**:
   - Inherit workspace `DESIGN.md` tokens (or pick a crisp daylight archival ground `#FAF9F5` / `#FFFFFF` with `#141413` ink, 1–2 muted semantic fills, and `1.25px` structural strokes).
   - Pair clean sans-serif titles with monospace labels (`tabular-nums` for metrics/latencies); keep node labels concise (`<= 4` words title + optional 1-line subtitle).
3. **Collision-Free SVG Geometry**:
   - Lay out nodes on an explicit `20px` coordinate grid with generous breathing room (`>= 48px` gaps between nodes, `>= 16px` inner node padding).
   - Route connectors orthogonally or via smooth cubic Bezier curves with explicit `<marker>` arrowheads and solid background-colored label pills (`rx="4"`) so edge labels NEVER collide with lines.
   - Include a crisp title, 1-line subtitle, compact legend (solid = sync, dashed = async/optional), and verify the rendered diagram via `MiniBrowse` (`browser_screenshot`) before delivering.
"#,
    },
    // =========================================================================
    // 2. Agents365-ai/drawio-skill (Native Editable `.drawio` mxGraph XML)
    // =========================================================================
    BuiltinSkillDef {
        name: "drawio-diagram",
        content: r#"---
name: "drawio-diagram"
description: "Generate, modify, and audit native editable .drawio (diagrams.net) mxGraph XML architecture models (Agents365-ai/drawio-skill): valid mxfile/mxGraphModel structure, orthogonal corridor routing, nested containers/VPCs, cloud/K8s/UML/ERD/C4 shapes, and layout-preserving diffs."
category: "architecture"
kind: "reference"
globs: ["*.drawio", "*.drawio.xml", "*.drawio.svg"]
triggers: ["drawio", "draw.io", "drawio-skill", "diagrams.net", "mxfile", "mxGraphModel", "editable architecture diagram", "cloud diagram", "erd drawio", "uml drawio", "c4 drawio"]
allowed_tools: ["read_file", "write_file", "patch_file", "code_explore", "grep_search", "exec_cmd"]
always_apply: false
---

# Editable `.drawio` Architecture Diagrams (`Agents365-ai/drawio-skill`)

Generate clean, natively editable **diagrams.net (`.drawio`)** XML grounded directly in the workspace codebase, Terraform/Kubernetes manifests, SQL schemas, or OpenAPI contracts.

## 1. Strict Valid mxGraph XML Skeleton
Every `.drawio` file MUST preserve the canonical hierarchy and mandatory root cells (`id="0"` and `id="1"`):
```xml
<mxfile host="app.diagrams.net">
  <diagram id="arch-1" name="System Architecture">
    <mxGraphModel dx="1422" dy="794" grid="1" gridSize="10" guides="1" tooltips="1" connect="1" arrows="1" fold="1" page="1" pageScale="1" pageWidth="1600" pageHeight="1000">
      <root>
        <mxCell id="0" />
        <mxCell id="1" parent="0" />
        <!-- vertices (vertex="1") and edges (edge="1") with unique stable IDs -->
      </root>
    </mxGraphModel>
  </diagram>
</mxfile>
```

## 2. Grid-Snapped Geometry & Nested Containers
- Snap every `x`, `y`, `width`, `height` in `<mxGeometry>` to multiples of `10` (prefer `20px` spacing multiples) with generous horizontal/vertical clearance (`>= 60px` between sibling boxes, `>= 40px` padding inside containers).
- Use `container="1"` parent cells for VPCs, Kubernetes namespaces, bounded contexts, and swimlanes — remember child `<mxGeometry x="..." y="...">` coordinates are **relative to their parent container's top-left corner**!
- Always XML-escape text values (`&amp;`, `&lt;`, `&gt;`, `&quot;`) and set `whiteSpace=wrap;html=1;` on node styles so labels wrap cleanly inside boxes instead of overflowing.

## 3. Orthogonal Routing Without Crossings
- Style edges with `edgeStyle=orthogonalEdgeStyle;rounded=1;orthogonalLoop=1;jettySize=auto;html=1;` and specify explicit `exitX`/`exitY`/`entryX`/`entryY` anchor ports (`0.0`, `0.5`, `1.0`) when multiple connectors share a face so lines never stack on top of each other.
- Differentiate sync calls (solid stroke), async events/queues (dashed stroke `dashed=1;dashPattern=6 4;`), and data stores (`shape=cylinder3;`).
- **Incremental Updates**: When editing an existing `.drawio` file, preserve existing cell IDs and untouched manual coordinates; only insert/shift modified nodes cleanly.
"#,
    },
    // =========================================================================
    // 3. kubai087/kubai-icons (Consistent Layered & Animated SVG Icon Craft)
    // =========================================================================
    BuiltinSkillDef {
        name: "kubai-icons",
        content: r#"---
name: "kubai-icons"
description: "Consistent functional & animated SVG icon design system (kubai087/kubai-icons): strict 24x24 optical grid, uniform stroke geometry, semantic multi-layer duotone/line anatomy, GPU hover micro-motion, and React/Vue/vanilla SVG ergonomics."
category: "ui-styling"
kind: "reference"
globs: ["**/icons/**/*.svg", "**/icons/**/*.tsx", "**/icons/**/*.vue"]
triggers: ["kubai-icons", "kubai icons", "custom svg icon", "animated svg icon", "layered icon", "duotone icon", "hover icon", "icon system", "draw svg icon", "functional icons"]
allowed_tools: ["design_motion", "design_audit", "write_file", "patch_file", "browser_screenshot"]
always_apply: false
---

# Consistent Functional & Animated SVG Icon Craft (`kubai087/kubai-icons`)

Author cohesive, pixel-crisp functional icons (static line, duotone, or interactive hover-animated) that look drawn by one product designer rather than mismatched clips.

## 1. Strict Geometric Grid & Optical Consistency
- **Canonical Canvas**: Always use `viewBox="0 0 24 24"`, explicit `fill="none"`, and constrain primary artwork inside the `2..=22` live area (`2px` optical padding so rounded strokes and hover motion never clip at viewport edges).
- **Optical Balance**: Give circles slightly wider bounds (`r=9` → `18px`), squares slightly tighter (`16x16`), and diagonal strokes balanced mass so every icon reads with equal visual weight side by side.
- **Uniform Stroke System**: Standardize on `stroke="currentColor"`, `strokeWidth="1.75"` (or `"2"` across the entire icon set — never mix `1px` and `2.5px` strokes), `strokeLinecap="round"`, and `strokeLinejoin="round"`.

## 2. Layered Anatomy & Dynamic Hover Motion
- Structure dynamic/duotone icons into clean semantic `<g>` layers:
  1. **Base Frame / Silhouette**: stable structural anchor.
  2. **Duotone Accent Fill** (optional): `fill="currentColor" fillOpacity="0.14"` for subtle depth without extra color tokens.
  3. **Kinetic Accent Part** (e.g., bell clapper, arrow tip, gear tooth, checkmark stroke): isolated in its own `<g className="icon-part">` with `transform-box: fill-box; transform-origin: center;`.
- Drive hover micro-motion strictly via compositor CSS transforms (`translate`, `rotate`, `scale`) or `stroke-dashoffset` (`180–260ms`, `design_motion(action="curves")` snappy ease-out), gated under `@media (prefers-reduced-motion: reduce)`.

## 3. Accessibility & Component Ergonomics
- Support `size = 24`, `strokeWidth`, and `className` props with `{...props}` pass-through in React/Vue icon wrappers.
- Decorative icons paired with visible text MUST set `aria-hidden="true" focusable="false"`; standalone icon-only buttons MUST supply an accessible `aria-label` on the parent `<button>`.
"#,
    },
];
