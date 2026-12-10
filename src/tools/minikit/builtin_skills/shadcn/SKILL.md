---
name: "shadcn"
description: "Official shadcn/ui component architecture & CLI workflow (shadcn-ui/shadcn): inspects components.json and project setup first, installs and composes Radix/Base UI primitives via CLI, enforces semantic CSS variables (bg-primary/text-muted-foreground), cn() merging, and data-slot styling."
version: "1.0.0"
author: "minicode (inspired by shadcn-ui/shadcn)"
category: "ui-styling"
domain: "frontend"
kind: "reference"
aliases: ["shadcn-ui", "shadcn-cli", "components-json"]
globs: ["components.json"]
triggers: ["shadcn", "shadcn/ui", "shadcn-ui", "components.json", "radix primitives", "base ui shadcn", "data-slot", "shadcn add", "shadcn info"]
allowed_tools: ["read_file", "patch_file", "write_file", "exec_cmd", "design_system"]
---

# Official `shadcn/ui` Component Architecture (`shadcn-ui/shadcn`)

Discover project context first and compose accessible, maintainable interfaces from local `shadcn/ui` source primitives styled exclusively with semantic tokens.

## 1. Inspect Project Context Before Generating UI
- Always read `components.json` (and inspect `package.json` / Tailwind CSS setup) first to verify the exact style preset, RSC flag, TypeScript path aliases (`@/components/ui`, `@/lib/utils`), icon library (`lucide-react` / `@tabler/icons-react`), and primitive base (Radix UI vs Base UI).
- Check which primitives are already installed under `components/ui/` before adding new ones; install missing official primitives cleanly via the project's package runner rather than hand-coding fragile custom dialogs, popovers, selects, or comboboxes.

## 2. Semantic Token & Composition Discipline
- **Semantic Tokens Only**: Style components with semantic Tailwind theme variables (`bg-background`, `text-foreground`, `bg-card`, `bg-primary`, `text-primary-foreground`, `bg-muted`, `text-muted-foreground`, `border-border`, `ring-ring`, `bg-destructive`) instead of hardcoded color literals (`bg-blue-600`, `text-gray-500`).
- **Composable Primitives**: Build complex flows (settings pages, data tables, command palettes, sidebars) by composing `Card`, `Tabs`, `Dialog`/`Sheet`, `Form`/`Field`, `Badge`, and `Separator` cleanly with `cn()` class merging and `data-slot` attributes preserved.
- **No Unnecessary Rewrites**: Preserve exported component APIs, accessibility attributes, and `cva` variant patterns when customizing primitives in `components/ui/`.
