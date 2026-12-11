//! Embedded built-in curated skills catalog for MiniVault (Tier 1).

use crate::vault::models::{parse_skill_markdown, SkillScope, VaultBundle, VaultSkill};

pub struct BuiltinSkillDef {
    pub name: &'static str,
    pub content: &'static str,
}

pub const BUILTIN_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "tailwind-v4",
        content: r#"---
name: "tailwind-v4"
description: "Modern Tailwind CSS v4 styling rules, container queries, and CSS-first configuration."
category: "ui-styling"
kind: "reference"
globs: ["*.css", "*.tsx", "*.jsx", "*.html", "*.vue", "*.svelte"]
triggers: ["tailwind", "css", "styling", "ui design", "responsive"]
always_apply: false
---

# Tailwind CSS v4 Guidelines

## Invariants & Rules
1. **CSS-First Configuration**: In Tailwind v4, `@import "tailwindcss";` is used in root CSS. Do NOT generate legacy `tailwind.config.js` unless requested.
2. **Design Tokens & Theme Variables**: Define custom theme properties directly via `@theme { --color-brand: #...; }` or standard CSS custom properties.
3. **Container Queries**: Prefer container queries (`@container`, `@md:grid-cols-2`) for self-contained modular components rather than global viewport breakpoints alone.
4. **Modern Utility Combinations**:
   - Spacing: Prefer gap (`gap-4`, `gap-6`) over individual margins when using flex or grid.
   - Text hierarchy: Combine tracking (`tracking-tight`), line height (`leading-relaxed`), and muted foregrounds (`text-neutral-500`, `dark:text-neutral-400`).
   - Surfaces: Layer surfaces cleanly with `bg-background`, `border border-neutral-200 dark:border-neutral-800`, and subtle shadows (`shadow-sm`, `shadow-md`).
"#,
    },
    BuiltinSkillDef {
        name: "frontend-design",
        content: include_str!("../tools/minikit/builtin_skills/frontend-design/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "ui-ux-pro-max",
        content: include_str!("../tools/minikit/builtin_skills/ui-ux-pro-max/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "react",
        content: r#"---
name: "react"
description: "Modern React 19 patterns, Server Components, hooks, custom hooks, and state management."
category: "frontend"
kind: "reference"
globs: ["*.tsx", "*.jsx"]
triggers: ["react", "component", "hook", "useState", "useEffect"]
always_apply: false
---

# React Engineering Standards

## Invariants
1. **Functional Components**: Use pure functional components with strict TypeScript types for props.
2. **Hooks Hygiene**:
   - Never call hooks conditionally.
   - Specify exhaustive dependencies in `useEffect`, `useCallback`, and `useMemo`.
   - Do NOT use `useEffect` for state synchronization that can be derived during render.
   - Never call `setState` synchronously inside a `useEffect` body (violates `eslint-plugin-react-hooks` v7 `react-hooks/set-state-in-effect`); initialize state lazily via `useState(() => ...)` or only call `setState` inside async/timer/observer/event callbacks.
3. **State Co-location**: Keep state as close as possible to where it is consumed. Avoid premature global state.
4. **Error Boundaries**: Wrap asynchronous or error-prone components in standard Error Boundaries with fallback UIs.
"#,
    },
    BuiltinSkillDef {
        name: "nextjs",
        content: r#"---
name: "nextjs"
description: "Next.js App Router, React Server Components (RSC), Server Actions, metadata, and routing."
category: "frontend"
kind: "reference"
globs: ["app/**/*.tsx", "app/**/*.ts", "next.config.*"]
triggers: ["nextjs", "next", "next.js", "app router", "server actions", "rsc"]
always_apply: false
---

# Next.js App Router Architecture

## Invariants
1. **Server First**: Components are Server Components by default. Add `'use client'` strictly at leaf nodes that require client-side interactivity, DOM listeners, or React hooks.
2. **Server Actions**: Define server actions with `'use server'` and validate all inputs with Zod/Pydantic schemas before executing database queries.
3. **SEO & Metadata**: Export static or dynamic `generateMetadata` for every page route.
4. **Caching & Revalidation**: Use `revalidatePath` and `revalidateTag` deliberately to invalidate cached server content.
"#,
    },
    BuiltinSkillDef {
        name: "rust-tokio",
        content: r#"---
name: "rust-tokio"
description: "Systems Rust, Tokio multi-threaded runtime, cost-model-first optimization, cache-friendly data layout, and zero-panic error handling."
category: "runtime"
kind: "runtime"
globs: ["*.rs", "Cargo.toml"]
triggers: ["rust", "tokio", "async rust", "cargo", "channel", "btree", "performance"]
always_apply: false
---

# Systems & Async Rust Engineering Standards

## Core Invariants
1. **Zero Panics**: Never use `.unwrap()` or `.expect()` in non-test production code. Return `Result<T, E>` with `thiserror` for library code and `anyhow` at CLI boundaries.
2. **Deep Logic, Thin Interface**: Write code that requires minimal human attention. Encapsulate complex invariants behind small, obvious APIs. Functions should belong as methods on a clear owner `struct` or `enum` rather than free-floating functions.
3. **Cost-Model First, Benchmark Last**: Reason through the hardware/memory cost model (allocations, cache lines, asymptotic complexity) before optimizing. Benchmarks are the final step to verify your cost model, not a tool for blind trial-and-error optimization.
4. **Data Layout Over Micro-Hacks**: Fix memory and lookup latency via contiguous cache-friendly data layout, inline key prefixes (`u64::from_be_bytes`), and ordered B-Tree range scans (`BTreeMap::range`) rather than $O(N)$ heap string scans or software prefetching.
5. **Cancellation Safety & Bounded Channels**: Ensure all `tokio::select!` branches are cancellation safe. Always prefer bounded channels (`tokio::sync::mpsc::channel(N)`) over unbounded channels to prevent memory leaks under backpressure.
6. **Blocking Work**: Offload CPU-heavy or blocking filesystem operations to `tokio::task::spawn_blocking`.
7. **Living Decision Ledger (`D1..DN`)**: Record architectural invariants as numbered entries (`[D1]`, `[D2]`, ...) via `record_decision` in `.minicode/decisions.md` and update them in place when decisions evolve.
"#,
    },
    BuiltinSkillDef {
        name: "fastapi",
        content: r#"---
name: "fastapi"
description: "Python FastAPI development with Pydantic v2, async endpoints, dependency injection, and OpenAPI."
category: "backend"
kind: "reference"
globs: ["*.py", "requirements.txt", "pyproject.toml"]
triggers: ["fastapi", "python", "pydantic", "uvicorn"]
always_apply: false
---

# FastAPI Best Practices

## Invariants
1. **Pydantic v2 Models**: Use Pydantic BaseModel for request validation and response schemas.
2. **Dependency Injection**: Use `Depends(...)` for database sessions, authentication, and service locators.
3. **Async Endpoints**: Use `async def` for I/O-bound operations and standard `def` for synchronous CPU tasks to prevent event loop starvation.
4. **HTTP Status Codes**: Explicitly set appropriate `status_code` (`status.HTTP_201_CREATED`, `status.HTTP_204_NO_CONTENT`).
"#,
    },
    BuiltinSkillDef {
        name: "postgres",
        content: r#"---
name: "postgres"
description: "PostgreSQL database schemas, indexing, migrations, JSONB queries, and connection pooling."
category: "database"
kind: "reference"
globs: ["*.sql", "prisma/schema.prisma", "migrations/**/*.sql"]
triggers: ["postgres", "postgresql", "sql", "migration", "database"]
always_apply: false
---

# PostgreSQL Standards

## Invariants
1. **Primary Keys**: Prefer UUIDv7 or `BIGINT GENERATED ALWAYS AS IDENTITY` for scalable primary keys.
2. **Explicit Indexes**: Add indexes for all foreign key columns and frequently filtered columns.
3. **Transactions**: Wrap multi-table state modifications in explicit transactions (`BEGIN ... COMMIT`) with rollback on failure.
4. **Parameterized Queries**: Never concatenate raw strings into SQL queries. Always use parameterized statements to eliminate SQL injection.
"#,
    },
    BuiltinSkillDef {
        name: "docker",
        content: r#"---
name: "docker"
description: "Production Dockerfiles, multi-stage builds, non-root users, compose files, and container optimization."
category: "devops"
kind: "reference"
globs: ["Dockerfile*", "docker-compose*.yml", ".dockerignore"]
triggers: ["docker", "container", "dockerfile", "compose"]
always_apply: false
---

# Docker Production Guidelines

## Invariants
1. **Multi-Stage Builds**: Separate build-time dependencies from the minimal runtime image.
2. **Non-Root Execution**: Create and switch to a non-root user (`USER appuser`) before the entrypoint.
3. **Cache Layering**: Copy dependency manifests (`package.json`, `Cargo.toml`, `requirements.txt`) and install dependencies before copying source code.
4. **Minimal Base Images**: Use `alpine`, `distroless`, or slim Debian base images.
"#,
    },
    BuiltinSkillDef {
        name: "tdd-workflow",
        content: r#"---
name: "tdd-workflow"
description: "Use when implementing any feature or bugfix, before writing implementation code — enforces RED-GREEN-REFACTOR, the Falsifiability Gate ('name the break it catches'), mutation checks, and full suite verification via power_verify."
category: "testing"
kind: "workflow"
globs: ["tests/**/*", "*_test.*", "*.spec.*", "*.test.*"]
triggers: ["tdd", "test-driven-development", "tdd-workflow", "test", "unit test", "integration test", "writing-good-tests"]
allowed_tools: ["read_file", "write_file", "patch_file", "exec_cmd", "power_verify", "grep_search"]
always_apply: false
---

# Test-Driven Development (TDD) & Writing Good Tests (MiniPower / obra/superpowers v7.0.1)

## The Iron Law
```
NO PRODUCTION CODE WITHOUT A FAILING TEST FIRST
```
If you wrote implementation code before the test, delete it (`git checkout -- <file>`) and start over from RED. Do not keep it as a "reference".

## The Falsifiability Gate (`writing-good-tests`)
Before writing any assertion, state in one sentence: **"This test catches `<specific break>` in `<code under test>`."**
- **Ban Mirror Assertions**: Never assert that a constant equals itself (`assert_eq!(MAX_RETRIES, 3)`) or copy the production formula into the expected side of the test. Compute expected values by hand from concrete domain examples.
- **Ban Change-Detector Tests**: Test public observable behavior (`given X -> returns Y`), never internal call order or private helper structure.
- **Ban String-Presence Checks on Executable Files**: Never test scripts, configs, or SQL by `grep`-ing or `assert!(file.contains(...))` — execute or parse them against real inputs.
- **Ban Mock-Existence Tests**: Never assert only that a mock was called; test real component integration or real output transformation.

## Red-Green-Refactor + Mutation Cycle
1. **RED — Write One Minimal Failing Test**: Use real objects and concrete expected values. Run via `exec_cmd` or `power_verify` and confirm it fails because the feature is missing (not a syntax error).
2. **GREEN — Write Minimal Code**: Write the simplest production code that makes the failing test pass.
3. **Mutation Check**: Mentally (or briefly) break the branch/operator you just wrote — would the test turn RED? If the test still passes when the logic is inverted, strengthen the assertion immediately.
4. **REFACTOR & Full Suite**: Clean up duplication, then run the **entire project test suite** via `power_verify` (not just your new test file) to prove zero regressions across the codebase.
"#,
    },
    BuiltinSkillDef {
        name: "systematic-debugging",
        content: r#"---
name: "systematic-debugging"
description: "Use when encountering any bug, test failure, flaky test, or unexpected behavior, before proposing fixes — enforces 4-phase root cause investigation, backward call-chain tracing, multi-component boundary instrumentation, 4-layer defense-in-depth, and condition-based waiting."
category: "testing"
kind: "workflow"
globs: ["**/*"]
triggers: ["bug", "error", "debug", "systematic-debugging", "crash", "fix", "failure", "root-cause", "flaky"]
allowed_tools: ["read_file", "write_file", "patch_file", "exec_cmd", "grep_search", "locate_symbol", "lsp_diagnostics", "power_verify", "vault_gotcha_add"]
always_apply: false
---

# Systematic Debugging Protocol (MiniPower / obra/superpowers v7.0.1)

## The Iron Law
```
NO FIXES WITHOUT ROOT CAUSE INVESTIGATION FIRST
```
Symptom fixes and "quick patches" mask structural defects. Never apply a fix until Phase 1 is complete.

## 4-Phase Protocol
1. **Phase 1: Root Cause Investigation (`root-cause-tracing`)**:
   - Capture the exact error message, stack trace, and deterministic reproduction using `exec_cmd` and `lsp_diagnostics`.
   - Use `grep_search` and `locate_symbol` to **trace backward up the call chain** from the symptom to the original caller that introduced the invalid state or bad value. Never fix solely at the leaf where the crash surfaces if the bad state originated upstream.
   - **Multi-Component Boundary Instrumentation**: When a system spans multiple layers (CLI -> orchestrator -> tool -> subprocess/DB/HTTP), log what enters and exits each boundary in a single diagnostic pass to pinpoint which boundary drops or corrupts the data before changing code.
   - **Test State Bisection (`find-polluter`)**: If a test passes in isolation but fails in a suite run, bisect the preceding test files to isolate the exact test polluting shared environment/filesystem state.
2. **Phase 2: Pattern Analysis & Hypothesis Testing**:
   - Compare against working examples in the repository. Formulate a **single falsifiable hypothesis** ("X fails because Y passes empty Z at `path:line`") and test one variable at a time.
3. **Phase 3: Minimal Fix + 4-Layer Defense-in-Depth (`defense-in-depth`)**:
   - Write a failing regression test first (`tdd-workflow`).
   - Validate at **4 layers** where applicable: (1) Entry-point input validation, (2) Business logic guard, (3) Environment/sandbox invariant check, and (4) Diagnostic `tracing::debug!` / `tracing::warn!` instrumentation.
   - **Condition-Based Waiting (`condition-based-waiting`)**: When fixing async/timing flakes, replace arbitrary `sleep()` delays with deterministic condition polling or channel notifications (`tokio::sync::Notify` / `oneshot`).
   - **3-Fix Architecture Circuit Breaker**: If 3 attempted fixes fail in the same area, STOP patching and escalate an architectural rethink via `ask_user` or `record_decision`.
4. **Phase 4: Verify & Record Gotcha**:
   - Run `power_verify` to confirm the regression test and full suite pass, then record non-obvious root causes via `vault_gotcha_add` so future agents never repeat the bug.
"#,
    },
    BuiltinSkillDef {
        name: "security-audit",
        content: r#"---
name: "security-audit"
description: "Security review guidelines: OWASP Top 10, sanitization, authentication, authorization, and secret safety."
category: "security"
kind: "workflow"
globs: ["**/*"]
triggers: ["security", "auth", "vulnerability", "token", "password", "sanitize"]
always_apply: false
---

# Security & Hardening Protocol

## Invariants
1. **Zero Secret Leaks**: Never hardcode API keys, passwords, or tokens in source code. Load from environment variables (`.env`).
2. **Input Sanitization**: Validate all external inputs against strict schemas before processing.
3. **Path Traversal Defense**: Validate file paths to prevent directory traversal (`..`) outside authorized workspace boundaries.
4. **Command Injection Prevention**: Never pass unsanitized user strings to shell command execution (`sh -c`).
"#,
    },
    BuiltinSkillDef {
        name: "gsap",
        content: r#"---
name: "gsap"
description: "Official GSAP Core animation standards (greensock/gsap-skills): gsap.to/from/fromTo/set, transform shortcuts, autoAlpha, staggers, matchMedia responsive/reduced-motion rules, and routing to specialized GSAP sub-skills."
category: "ui-styling"
kind: "reference"
globs: ["*gsap*.*", "**/animations/**/*.ts", "**/animations/**/*.tsx"]
triggers: ["gsap", "gsap-core", "animation", "scrolltrigger", "motion", "tween", "autoAlpha", "matchMedia", "stagger"]
always_apply: false
---

# GSAP Core Animation Standards (`greensock/gsap-skills`)

## Core Invariants
1. **Explicit Plugin Registration**: Always register plugins once at entry via `gsap.registerPlugin(ScrollTrigger, Flip, ...)` before instantiating tweens or timelines.
2. **Transform & Visibility Shortcuts**: Animate GPU-composited properties (`x`, `y`, `xPercent`, `yPercent`, `scale`, `rotation`) and prefer `autoAlpha` over plain `opacity` (automatically toggles `visibility: hidden` at `0` so invisible elements never trap clicks).
3. **Responsive & Reduced Motion (`gsap.matchMedia`)**: Use `const mm = gsap.matchMedia(); mm.add("(prefers-reduced-motion: no-preference)", () => { ... });` instead of manual `window.addEventListener("resize", ...)` listeners.
4. **Scoped Context Cleanup**: In React use `useGSAP({ scope: containerRef })` from `@gsap/react`; in Vue/Svelte/vanilla wrap all tweens inside `gsap.context(fn, rootEl)` and call `ctx.revert()` on unmount.
5. **Idiomatic Sequencing & Staggers**: Chain related motion in a single `gsap.timeline({ defaults: { ease: "power3.out" } })` with relative offsets (`"<0.1"`, `"-=0.2"`) and `stagger: { amount: 0.4, from: "start" }` + `overwrite: "auto"` on interactive hover states.

## Reference Routing Table
| Task / Signal | Load Specialized Built-In Skill (`vault_show`) |
| --- | --- |
| Timeline choreography, labels, nested factories | `gsap-timeline` |
| ScrollTrigger scrub, pin, horizontal scroll, refresh | `gsap-scrolltrigger` |
| React 19 `useGSAP`, `contextSafe`, StrictMode cleanup | `gsap-react` |
| Vue 3, Nuxt, Svelte 5, Astro lifecycle cleanup | `gsap-frameworks` |
| Flip, SplitText, ScrollSmoother, Draggable, SVG plugins | `gsap-plugins` |
| 60fps optimization, `quickTo`, `quickSetter`, jank fixes | `gsap-performance` |
| `clamp`, `mapRange`, `interpolate`, `snap`, `pipe`, `toArray` | `gsap-utils` |
"#,
    },
    BuiltinSkillDef {
        name: "hono",
        content: r#"---
name: "hono"
description: "Hono modern ultrafast web framework for TypeScript and edge environments."
category: "backend"
kind: "reference"
globs: ["**/hono*.ts", "**/routes/**/*.ts"]
triggers: ["hono", "edge", "cloudflare workers", "bun"]
always_apply: false
---

# Hono Framework Standards

## Invariants
1. **Type-Safe Routing**: Use Hono RPC (`hc`) for end-to-end typed client-server communication.
2. **Standard Middleware**: Use built-in middleware (`logger`, `cors`, `secureHeaders`, `prettyJSON`).
3. **Zod Validation**: Use `@hono/zod-validator` to validate request JSON, queries, and params before handlers run.
"#,
    },
    BuiltinSkillDef {
        name: "vite",
        content: r#"---
name: "vite"
description: "Vite build tool, dev server, plugins, asset resolution, and environment variables."
category: "frontend"
kind: "reference"
globs: ["vite.config.*"]
triggers: ["vite", "bundler", "hmr"]
always_apply: false
---

# Vite Configuration & Patterns

## Invariants
1. **Env Variables**: Access client environment variables via `import.meta.env.VITE_*`. Never access `process.env` in client code.
2. **Path Aliasing**: Configure `@/` aliases consistently in both `vite.config.ts` and `tsconfig.json`.
3. **Type Declarations**: For TypeScript projects, ensure `src/vite-env.d.ts` contains `/// <reference types="vite/client" />`.
"#,
    },
    BuiltinSkillDef {
        name: "flutter",
        content: r#"---
name: "flutter"
description: "Cross-platform mobile and web applications with Flutter, Riverpod, GoRouter, Material 3, and responsive layouts."
category: "mobile"
kind: "reference"
globs: ["*.dart", "pubspec.yaml", "pubspec.lock"]
triggers: ["flutter", "dart", "riverpod", "mobile", "cross-platform", "widget"]
always_apply: false
---

# Flutter Engineering Standards

## Invariants & Rules
1. **Declarative UI**: Build UI as functions of state. Keep widgets small and single-purpose; decompose complex build methods into separate widget classes.
2. **State Management**: Use Riverpod (NotifierProvider, AsyncNotifierProvider) for shared state. Confine setState strictly to ephemeral local widget animations.
3. **Const Constructors**: Use const constructors wherever possible to maximize widget tree caching and prevent superfluous repaints.
4. **Adaptive & Responsive Layouts**: Use LayoutBuilder, MediaQuery, and responsive breakpoints to adapt layout across mobile, tablet, and desktop screens.
5. **Clean Navigation**: Use GoRouter with typed routes and declarative redirect guards for authentication and deep linking.
"#,
    },
    BuiltinSkillDef {
        name: "mongodb",
        content: r#"---
name: "mongodb"
description: "MongoDB & Mongoose schemas, compound indexes, aggregation pipelines, and ACID transactions for Node/Bun backends."
category: "database"
kind: "reference"
globs: ["models/**/*.ts", "models/**/*.js", "mongoose*.ts", "schemas/**/*.ts"]
triggers: ["mongodb", "mongoose", "nosql", "document database", "aggregation"]
always_apply: false
---

# MongoDB & Mongoose Standards

## Invariants & Rules
1. **Schema Validation**: Define Mongoose schemas with strict types, required validations, and timestamps: true for automatic createdAt/updatedAt tracking.
2. **Explicit Indexing**: Create explicit indexes for fields frequently queried (e.g. email, status, compound lookup keys) to eliminate full collection scans.
3. **Document Modeling**: Embed subdocuments when child data is accessed together with the parent; reference collections (ObjectId) only when data grows unboundedly.
4. **Connection Singleton**: Maintain a single persistent database connection across the entire application lifecycle; never open connections per-request.
5. **ACID Transactions**: Wrap multi-document updates in sessions and transactions (session.withTransaction) when modifying dependent records.
"#,
    },
    BuiltinSkillDef {
        name: "prisma",
        content: r#"---
name: "prisma"
description: "Prisma ORM schema modeling, migrations, type-safe queries, relation mapping, and connection pool management."
category: "database"
kind: "reference"
globs: ["schema.prisma", "prisma/**/*.ts", "prisma/**/*.js", "prisma/migrations/**/*"]
triggers: ["prisma", "orm", "schema.prisma", "database migration", "prisma client"]
always_apply: false
---

# Prisma ORM Standards

## Invariants & Rules
1. **Schema Mapping**: Define relations and indexes clearly in schema.prisma. Use @map and @@map for snake_case database tables/columns while maintaining camelCase in TypeScript.
2. **Migrations**: Always generate migrations via npx prisma migrate dev (or bunx prisma migrate dev) when editing schemas. Never manipulate generated SQL migrations manually.
3. **Singleton Client**: Instantiate PrismaClient as a global singleton (globalThis) to prevent connection pool exhaustion during development hot-reloading.
4. **Referential Integrity**: Define explicit referential actions (e.g. onDelete: Cascade or onDelete: Restrict) on all foreign keys to prevent constraint violations.
5. **Selective Queries**: Use select or omit to fetch only the required fields instead of querying whole entities with heavy relations.
"#,
    },
    BuiltinSkillDef {
        name: "express",
        content: r#"---
name: "express"
description: "Express.js REST APIs with TypeScript, modular router patterns, security middleware (helmet, cors), and global error handlers."
category: "backend"
kind: "reference"
globs: ["server.ts", "server.js", "app.ts", "app.js", "routes/**/*.ts", "routes/**/*.js"]
triggers: ["express", "expressjs", "express.js", "rest api", "node server", "middleware"]
always_apply: false
---

# Express.js REST API Standards

## Invariants & Rules
1. **Security Headers**: Always mount helmet() at the top of the middleware chain to configure essential HTTP security headers.
2. **CORS Hardening**: Explicitly configure allowed origins with cors({ origin: [...] }) rather than leaving open wildcards in production.
3. **Global Error Handling**: Always mount a centralized 4-parameter error handler (err, req, res, next) at the very bottom of the middleware chain.
4. **Modular Routers**: Organize API endpoints into discrete feature routers (express.Router()) inside routes/ or controllers/; keep app.ts as a clean assembler.
5. **Async Safety**: In Express 4, wrap async route handlers in an async error wrapper (express-async-errors or try/catch) so rejected promises reach the error handler.
"#,
    },
    // =========================================================================
    // Official Anthropic Skills Catalog (anthropics/skills)
    // =========================================================================
    BuiltinSkillDef {
        name: "mcp-builder",
        content: r#"---
name: "mcp-builder"
description: "Guide for creating high-quality MCP (Model Context Protocol) servers in TypeScript (@modelcontextprotocol/sdk) or Python (FastMCP) with strict schemas, pagination, and evaluations."
category: "backend"
kind: "workflow"
globs: ["*mcp*.ts", "*mcp*.py", "**/mcp/**/*.ts", "**/mcp/**/*.py", "**/mcp/**/*.rs"]
triggers: ["mcp", "mcp-builder", "model context protocol", "fastmcp", "mcp server", "mcp tool"]
allowed_tools: ["exec_cmd", "read_file", "write_file", "patch_file"]
always_apply: false
---

# MCP Server Development Guide (anthropics/skills)

## 4-Phase MCP Engineering Workflow
1. **Deep Research & Planning**:
   - Prefer **Streamable HTTP** for remote/stateless servers and **stdio** for local process servers.
   - Design high-signal, workflow-oriented tools rather than thin 1:1 wrappers around noisy raw REST endpoints.
   - Prefix tool names consistently by service (e.g. `github_create_issue`, `jira_search_issues`) using `snake_case`.
2. **Implementation & Schema Rigor**:
   - **TypeScript (`@modelcontextprotocol/sdk`)**: Use `server.registerTool()` with strict `zod` `.strict()` input schemas, `outputSchema`, and explicit `annotations` (`readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`).
   - **Python (`FastMCP`)**: Use `@mcp.tool` decorators with Pydantic v2 `BaseModel` (`ConfigDict(str_strip_whitespace=True, extra='forbid')`) and `Field(description=...)`.
   - **Pagination & Truncation**: Respect `limit`/`offset` or `cursor` pagination, cap responses to prevent context bloat, and support both `"markdown"` and `"json"` `response_format` options.
   - **Actionable Errors**: Return clear, next-step-guiding error messages (`isError: true`) rather than raw stack traces.
3. **Review & Verification**:
   - Never write logs to `stdout` in `stdio` MCP servers (it corrupts JSON-RPC framing); log exclusively to `stderr` or file.
   - Compile and type-check (`npm run build` / `npx tsc --noEmit` or `python -m py_compile`) before testing.
4. **Evaluation Harness**:
   - Verify tool discoverability and multi-step tool composition with realistic read-only evaluation queries.
"#,
    },
    BuiltinSkillDef {
        name: "webapp-testing",
        content: r#"---
name: "webapp-testing"
description: "Playwright and headless browser E2E automation for local web SPAs (DOM inspection, browser screenshots, console/network assertions)."
category: "frontend-e2e"
kind: "workflow"
globs: ["playwright.config.*", "e2e/**/*", "tests/**/*.spec.ts", "tests/**/*.test.ts"]
triggers: ["webapp-testing", "playwright", "e2e", "browser test", "ui test", "headless browser", "verify webapp"]
allowed_tools: ["exec_cmd", "browser_navigate", "browser_screenshot", "browser_eval", "browser_click"]
always_apply: false
---

# Web Application Testing Protocol (anthropics/skills)

## Reconnaissance-Then-Action Pattern
1. **Server Lifecycle First**:
   - Check if the dev server is already running before launching a new one. If starting a background dev server, wait until the port is listening before navigating.
2. **Navigate & Wait for Hydration**:
   - Always wait for `networkidle` (`page.wait_for_load_state('networkidle')`) on dynamic SPAs before inspecting the DOM or taking screenshots.
3. **Inspect Rendered DOM Before Selecting**:
   - Never guess brittle CSS selectors from source code alone. Capture a screenshot, inspect rendered buttons/inputs/links (`page.locator('button, a, input, [role="button"]')`), and use semantic role/text/label locators.
4. **Zero Console/Page Errors**:
   - Attach listeners to `page.on('console')` and `page.on('pageerror')` during E2E runs and fail verification if uncaught runtime exceptions or failed API requests occur.
"#,
    },
    BuiltinSkillDef {
        name: "skill-creator",
        content: r#"---
name: "skill-creator"
description: "Create new Agent Skills, modify and improve existing SKILL.md files, design 3-level progressive disclosure skill directories (scripts/, references/, assets/), and optimize trigger descriptions."
category: "workflow"
kind: "workflow"
globs: ["**/SKILL.md", ".minicode/skills/**/*"]
triggers: ["skill-creator", "create skill", "new skill", "author skill", "skill.md", "progressive disclosure"]
allowed_tools: ["vault_create", "vault_update", "vault_show", "vault_search", "write_file", "patch_file"]
always_apply: false
---

# Agent Skill Architecture & Authoring Guide (anthropics/skills)

## 3-Level Progressive Disclosure System
1. **Level 1 — YAML Frontmatter Metadata (~100 words, always in context)**:
   - `name` (kebab-case identifier) and `description` (both *what* the skill does and specific contexts/keywords for *when* to trigger it).
   - Include `triggers`, `globs`, `category`, `kind` (`workflow` or `reference`), and `allowed_tools`.
   - Make `description` and `triggers` slightly "pushy" so the orchestrator reliably activates the skill even when the user does not name it explicitly.
2. **Level 2 — `SKILL.md` Body (<500 lines, loaded when triggered)**:
   - Imperative, high-signal instructions, decision trees, and explain-the-*why* invariants rather than rigid boilerplate.
   - Keep `SKILL.md` under 500 lines; offload large API tables or domain schemas to Level 3.
3. **Level 3 — Bundled Resources (`scripts/`, `references/`, `assets/`)**:
   - `scripts/`: Deterministic helper scripts for repetitive/fragile tasks.
   - `references/`: Detailed domain guides read on-demand when needed.
   - `assets/`: Templates, fonts, or boilerplate copied/used in output.
   - Clearly link each bundled resource from `SKILL.md` with explicit guidance on *when* to read or execute it.
"#,
    },
    BuiltinSkillDef {
        name: "doc-coauthoring",
        content: r#"---
name: "doc-coauthoring"
description: "Structured 3-stage workflow for co-authoring technical specs, PRDs, RFCs, ADRs, and decision documents: Context Gathering, Section-by-Section Refinement, and Reader Verification."
category: "workflow"
kind: "workflow"
globs: ["docs/**/*.md", "*.prd.md", "RFC*.md", "ADR*.md", "SPEC*.md"]
triggers: ["doc-coauthoring", "write a doc", "draft a spec", "rfc", "adr", "design doc", "technical spec", "proposal"]
allowed_tools: ["read_file", "write_file", "patch_file"]
always_apply: false
---

# Structured Document Co-Authoring Workflow (anthropics/skills)

## Stage 1: Context Gathering
1. Clarify **Document Type**, **Primary Audience**, **Desired Impact** (what decision or action should the reader take after reading), and any **Template/Format** constraints.
2. Ingest existing workspace context (`README.md`, architecture docs, related code modules) before asking the user questions.
3. Ask 5–10 focused, high-leverage gap-filling questions to eliminate ambiguity before drafting prose.

## Stage 2: Refinement & Structure (Section-by-Section)
1. Scaffold the document outline with clear section headers first.
2. For each section:
   - Present 3–5 brief brainstorming/direction options if trade-offs exist.
   - Draft the section concisely using tables, Mermaid diagrams, and concrete code/API contracts rather than filler prose.
   - Apply surgical edits (`patch_file`) based on user feedback.

## Stage 3: Reader Testing & Verification
1. Audit the completed document from the perspective of a cold reader with zero prior context:
   - Are assumptions, non-goals, failure modes, and concrete examples explicit?
   - Are there any internal contradictions, undefined acronyms, or ambiguous pronouns?
"#,
    },
    BuiltinSkillDef {
        name: "web-artifacts-builder",
        content: r#"---
name: "web-artifacts-builder"
description: "Suite of patterns for creating elaborate, multi-component interactive web artifacts and single-file HTML bundles using React 18/19, TypeScript, Tailwind CSS, and shadcn/ui."
category: "frontend"
kind: "workflow"
globs: ["*.artifact.html", "*.bundle.html", "artifacts/**/*.tsx", "artifacts/**/*.html"]
triggers: ["web-artifacts-builder", "web artifact", "html artifact", "interactive artifact", "single-file html", "shadcn artifact"]
allowed_tools: ["exec_cmd", "write_file", "patch_file", "browser_navigate", "browser_screenshot"]
always_apply: false
---

# Web Artifacts Builder Protocol (anthropics/skills)

## Architecture & Anti-Slop Design Rules
1. **Avoid AI Slop**: Never use generic centered purple-gradient hero cards with rounded-xl 3-column icon grids. Commit to an intentional editorial, Swiss grid, neo-brutalist, or high-craft dark UI aesthetic.
2. **Component Modularity**:
   - Build rich state machines, interactive filters, charts, and keyboard-accessible dialogs using React + TypeScript + Tailwind CSS + Lucide icons.
3. **Single-File Portable Bundling (when requested)**:
   - Bundle multi-component React/Tailwind apps into a self-contained `.html` file using Vite + `vite-plugin-singlefile` or Parcel/esbuild inline bundling so the artifact opens cleanly in any browser with zero external server required.
4. **Visual Verification**:
   - Always render and inspect the generated artifact in the headless browser (`browser_navigate` + `browser_screenshot`) to verify layout alignment, contrast, and zero runtime console errors.
"#,
    },
    BuiltinSkillDef {
        name: "canvas-design",
        content: r#"---
name: "canvas-design"
description: "Create museum-grade visual art, posters, and spatial graphic designs in PNG, PDF, or SVG using a two-step Visual Philosophy Manifesto + high-craft spatial composition."
category: "frontend"
kind: "workflow"
globs: ["*.pdf", "posters/**/*", "canvas/**/*"]
triggers: ["canvas-design", "figma", "frame", "component", "canvas", "poster design", "visual art", "svg poster", "graphic design", "print pdf"]
allowed_tools: ["exec_cmd", "write_file", "patch_file"]
always_apply: false
---

# Canvas Design & Spatial Composition Skill (anthropics/skills)

## Two-Phase Creation Process
1. **Phase 1 — Visual Philosophy Manifesto**:
   - Define a cohesive aesthetic movement (e.g., *Concrete Swiss Grid*, *Chromatic Silence*, *Analog Instrument Telemetry*) grounded in **space, form, color, scale, and typographic hierarchy**.
2. **Phase 2 — Museum-Grade Canvas Execution**:
   - Use programmatic composition (ReportLab/Cairo/SVG/HTML5 Canvas) with mathematical grid alignment, generous negative space, and deliberate focal points.
   - **Zero Overlaps & Zero Clipping**: Every text label, geometric mark, and margin must respect strict bounding-box clearance.
   - **Typography as Visual Element**: Pair bold geometric display numerals/titles with whisper-quiet micro-captions and hairline rules.
"#,
    },
    BuiltinSkillDef {
        name: "algorithmic-art",
        content: r#"---
name: "algorithmic-art"
description: "Creating algorithmic and generative art using p5.js or HTML5 Canvas with seeded randomness, flow fields, particle systems, noise fields, and interactive parameter controls."
category: "frontend"
kind: "workflow"
globs: ["*sketch*.js", "*sketch*.html", "*p5*.html", "*generative*.html"]
triggers: ["algorithmic-art", "generative art", "p5.js", "p5js", "flow field", "perlin noise", "particle system", "creative coding"]
allowed_tools: ["write_file", "patch_file", "browser_navigate", "browser_screenshot"]
always_apply: false
---

# Algorithmic & Generative Art Skill (anthropics/skills)

## Generative Art Architecture
1. **Computational Aesthetic Philosophy**:
   - Express beauty through emergent mathematical process — Perlin/Simplex noise fields, curl flow fields, reaction-diffusion, wave interference, or recursive spatial subdivision — rather than static pre-drawn shapes.
2. **Seeded Reproducibility (`randomSeed` & `noiseSeed`)**:
   - Always drive every stochastic decision through an explicit integer seed (`randomSeed(seed)`, `noiseSeed(seed)`) with UI controls for Prev / Next / Random Seed and Jump-to-Seed.
3. **Interactive Parameter Sidebar**:
   - Expose 4–8 meaningful mathematical parameters (particle count, noise scale, turbulence octaves, damping, color palette) with live sliders and a "Download PNG" action.
"#,
    },
    BuiltinSkillDef {
        name: "theme-factory",
        content: r#"---
name: "theme-factory"
description: "Curated 10-theme color palette and typography pairing system (Ocean Depths, Sunset Boulevard, Forest Canopy, Modern Minimalist, Midnight Galaxy, Botanical Garden, etc.) plus custom theme synthesis."
category: "ui-styling"
kind: "reference"
globs: ["**/theme-presets*.*"]
triggers: ["theme-factory", "color palette", "font pairing", "theme preset", "retheme", "brand palette"]
always_apply: false
---

# Theme Factory — Curated Palettes & Typography (anthropics/skills)

## Curated Theme Presets
1. **Ocean Depths**: Deep Navy `#1a2332`, Teal `#2d8b8b`, Seafoam `#a8dadc`, Cream `#f1faee` — *DejaVu Sans Bold + DejaVu Sans*
2. **Sunset Boulevard**: Burnt Orange `#e76f51`, Coral `#f4a261`, Warm Sand `#e9c46a`, Deep Purple `#264653` — *DejaVu Serif Bold + DejaVu Sans*
3. **Forest Canopy**: Forest Green `#2d4a2b`, Sage `#7d8471`, Olive `#a4ac86`, Ivory `#faf9f6` — *FreeSerif Bold + FreeSans*
4. **Modern Minimalist**: Charcoal `#36454f`, Slate `#708090`, Silver `#d3d3d3`, White `#ffffff` — *DejaVu Sans Bold + DejaVu Sans*
5. **Golden Hour**: Mustard `#f4a900`, Terracotta `#c1666b`, Warm Beige `#d4b896`, Chocolate `#4a403a` — *FreeSans Bold + FreeSans*
6. **Arctic Frost**: Ice Blue `#d4e4f7`, Steel Blue `#4a6fa5`, Silver `#c0c0c0`, Crisp White `#fafafa` — *DejaVu Sans Bold + DejaVu Sans*
7. **Desert Rose**: Dusty Rose `#d4a5a5`, Clay `#b87d6d`, Sand `#e8d5c4`, Deep Burgundy `#5d2e46` — *FreeSerif Bold + FreeSans*
8. **Tech Innovation**: Electric Blue `#0066ff`, Neon Cyan `#00ffff`, Dark Charcoal `#1e1e1e`, White `#ffffff` — *DejaVu Sans Bold + DejaVu Sans Mono*
9. **Botanical Garden**: Fern `#4a7c59`, Marigold `#f9a620`, Terracotta `#b7472a`, Cream `#f5f3ed` — *DejaVu Serif Bold + DejaVu Sans*
10. **Midnight Galaxy**: Deep Purple `#2b1e3e`, Cosmic Blue `#4a4e8f`, Lavender `#a490c2`, Silver `#e6e6fa` — *FreeSans Bold + FreeSans*

## Application Rules
- Maintain WCAG AA contrast ratios between foreground text and surface backgrounds.
- Apply primary accent sparingly (CTAs, active indicators, key metrics) and use neutral surfaces for 80%+ of layout area.
"#,
    },
    BuiltinSkillDef {
        name: "slack-gif-creator",
        content: r#"---
name: "slack-gif-creator"
description: "Create animated GIFs optimized for Slack (128x128 emoji GIFs and 480x480 message GIFs) using Python PIL/Pillow with easing curves, particle bursts, and palette compression."
category: "frontend"
kind: "workflow"
globs: ["*.gif", "*gif*.py"]
triggers: ["slack-gif-creator", "animated gif", "slack gif", "emoji gif", "make a gif"]
allowed_tools: ["exec_cmd", "write_file"]
always_apply: false
---

# Slack Animated GIF Creator Skill (anthropics/skills)

## Dimensions & Frame Budget
- **Emoji GIF**: `128x128` at 10–15 FPS (12–30 frames) with bold shapes, thick outlines (`width >= 2`), and zero tiny text.
- **Message GIF**: `480x480` at 15–20 FPS (20–45 frames).

## Animation Polish Invariants
1. **Never Use Linear Motion**: Always apply easing curves (`ease_out_cubic`, `ease_out_back`, `ease_out_elastic`, `bounce_out`) plus squash-and-stretch on impacts.
2. **Seamless Looping**: Ensure frame `N-1` transitions smoothly back to frame `0` via phase-locked sine/cosine cycles (`2 * math.pi * i / num_frames`).
3. **File Size Optimization**: Quantize frames with `Image.ADAPTIVE` palette (64–128 colors) and save with `optimize=True, loop=0`.
"#,
    },
    BuiltinSkillDef {
        name: "claude-api",
        content: r#"---
name: "claude-api"
description: "Build LLM applications with the Anthropic Claude API and SDKs (TypeScript @anthropic-ai/sdk, Python anthropic): Messages API, streaming, adaptive thinking, tool use, and prompt caching."
category: "backend"
kind: "reference"
globs: ["*anthropic*.ts", "*anthropic*.py", "*claude*.ts", "*claude*.py"]
triggers: ["claude-api", "anthropic sdk", "@anthropic-ai/sdk", "messages.create", "messages.stream", "claude tool use", "prompt caching"]
always_apply: false
---

# Claude API & Anthropic SDK Guide (anthropics/skills)

## Core API Patterns & Invariants
1. **Current Models**: Default to `claude-sonnet-4-6` (high-speed coding/agents), `claude-opus-4-6` (deep reasoning), or `claude-haiku-4-5` (low-latency classification).
2. **Adaptive Thinking**: For Claude 4.6 models, prefer `thinking: { type: "adaptive" }` with `output_config: { effort: "medium" | "high" }` rather than deprecated manual `budget_tokens`.
3. **Streaming Required for Large Outputs**: Always use `.stream()` (`client.messages.stream(...)`) with `.finalMessage()` / `.get_final_message()` when `max_tokens > 4096` to avoid HTTP timeouts.
4. **Structured Outputs & Tool Use**:
   - Define strict JSON schemas (`additionalProperties: false`) for tools or `output_config.format`.
   - When handling `stop_reason == "tool_use"`, execute all requested `tool_use` blocks and return all `tool_result` blocks in a single subsequent `user` message.
5. **Prompt Caching**: Add `cache_control: { type: "ephemeral" }` on large static system prompts or tool definitions to cut input token costs by up to 90% and latency by up to 80%.
"#,
    },
    BuiltinSkillDef {
        name: "docx",
        content: r#"---
name: "docx"
description: "Create, read, edit, and redline Microsoft Word (.docx) documents using pandoc, docx-js (JavaScript/TypeScript), or Python OOXML / python-docx with tracked changes (<w:ins>, <w:del>)."
category: "docs"
kind: "workflow"
globs: ["*.docx", "*docx*.js", "*docx*.ts", "*docx*.py"]
triggers: ["docx", "word document", ".docx", "redline", "docx tracked changes", "ooxml", "python-docx", "docx-js"]
allowed_tools: ["exec_cmd", "read_file", "write_file", "patch_file"]
always_apply: false
---

# Word Document (.docx) Creation, Editing & Redlining (anthropics/skills)

## Workflow Decision Tree
1. **Reading / Extracting Text**:
   - Run `pandoc --track-changes=all input.docx -o output.md` or use `python-docx` (`docx.Document("input.docx")`) to inspect paragraphs, tables, and styles.
2. **Creating a New `.docx` Document**:
   - Use **`docx` (`docx-js`)** in Node/TypeScript (`Document`, `Packer.toBuffer`, `Paragraph`, `TextRun`, `Table`, `HeadingLevel`) or **`python-docx`** in Python.
   - Establish consistent typography (1-inch margins, clean heading hierarchy, explicit table column widths, and subtle header shading).
3. **Editing / Redlining an Existing `.docx` Document**:
   - A `.docx` file is a ZIP archive containing `word/document.xml`, `word/comments.xml`, and `word/styles.xml`.
   - For tracked changes (redlining), only wrap the minimal changed span in `<w:del><w:r><w:delText>old</w:delText></w:r></w:del><w:ins><w:r><w:t>new</w:t></w:r></w:ins>` while preserving the original `<w:r>` runs for surrounding unchanged text.
"#,
    },
    BuiltinSkillDef {
        name: "pdf",
        content: r#"---
name: "pdf"
description: "Extract text and tables from PDFs, merge/split/rotate pages, fill PDF forms, and generate polished PDF reports using pypdf, pdfplumber, reportlab, and poppler/qpdf."
category: "docs"
kind: "workflow"
globs: ["*.pdf", "*pdf*.py"]
triggers: ["pdf", ".pdf", "pypdf", "pdfplumber", "reportlab", "extract pdf", "merge pdf", "pdf form"]
allowed_tools: ["exec_cmd", "read_file", "write_file", "patch_file"]
always_apply: false
---

# PDF Processing & Generation Guide (anthropics/skills)

## Tool Selection Matrix
1. **Read & Extract Text / Tables**:
   - Use **`pdfplumber`** (`pdfplumber.open("doc.pdf")`, `page.extract_text()`, `page.extract_tables()`) for layout-preserving text and table extraction into `pandas`.
   - Use `pdftotext -layout input.pdf output.txt` or `pdftoppm -png -r 150 input.pdf page` for fast CLI extraction or visual page rendering.
2. **Merge, Split, Rotate & Metadata**:
   - Use **`pypdf`** (`PdfReader`, `PdfWriter`) or `qpdf` to merge documents, split pages, rotate orientations, or encrypt/decrypt PDFs.
3. **Generate New PDFs**:
   - Use **`reportlab`** (`SimpleDocTemplate`, `Paragraph`, `Table`, `TableStyle`, `Spacer`, `PageBreak`) for multi-page data reports with automatic pagination and repeating table headers (`repeatRows=1`).
4. **Visual Inspection**:
   - After generating or filling a PDF, render pages to PNG (`pdftoppm -png -r 150`) to verify zero text overlapping or clipped tables.
"#,
    },
    BuiltinSkillDef {
        name: "pptx",
        content: r#"---
name: "pptx"
description: "Create, analyze, and edit PowerPoint (.pptx) slide decks using python-pptx, markitdown, or OOXML unpacking with strong visual hierarchy, color palettes, and slide layouts."
category: "docs"
kind: "workflow"
globs: ["*.pptx", "*pptx*.py", "*slides*.py"]
triggers: ["pptx", "powerpoint", ".pptx", "slide deck", "presentation", "python-pptx", "slides"]
allowed_tools: ["exec_cmd", "read_file", "write_file", "patch_file"]
always_apply: false
---

# PowerPoint (.pptx) Presentation Engineering (anthropics/skills)

## Reading & Analyzing Presentations
- Extract slide text and notes via `python -m markitdown deck.pptx` or inspect `ppt/slides/slide*.xml` and `ppt/theme/theme1.xml` by unzipping the `.pptx` archive.

## Creating & Designing Slide Decks
1. **Content-Informed Visual System**:
   - Select a cohesive 3–5 color palette (dominant surface, high-contrast foreground text, muted secondary tone, and 1 bold accent color) before writing code.
   - Use 16:9 widescreen (`prs.slide_width = Inches(13.333)`, `prs.slide_height = Inches(7.5)`).
2. **Slide Layout & Anti-Crowding Invariants**:
   - **One Core Idea Per Slide**: Never cram more than 4–5 bullet points or 2 side-by-side cards onto a single slide.
   - **Strong Typographic Contrast**: 36–48pt bold titles, 20–24pt section callouts, and 14–16pt body copy using web-safe fonts (Arial, Helvetica, Georgia, Trebuchet MS, Courier New).
   - **Explicit Bounding Boxes**: Verify that title boxes, metric cards, charts, and footer captions have zero overlapping coordinates.
"#,
    },
    BuiltinSkillDef {
        name: "xlsx",
        content: r#"---
name: "xlsx"
description: "Create, analyze, and format Excel (.xlsx) spreadsheets and financial models using openpyxl and pandas with dynamic Excel formulas, zero formula errors, and industry color coding."
category: "docs"
kind: "workflow"
globs: ["*.xlsx", "*.xlsm", "*excel*.py", "*xlsx*.py"]
triggers: ["xlsx", "excel", ".xlsx", "spreadsheet", "openpyxl", "financial model", "workbook"]
allowed_tools: ["exec_cmd", "read_file", "write_file", "patch_file"]
always_apply: false
---

# Excel (.xlsx) Spreadsheet & Financial Modeling Guide (anthropics/skills)

## Non-Negotiable Spreadsheet Invariants
1. **Use Dynamic Excel Formulas — Never Hardcode Calculated Outputs**:
   - Always write live Excel formulas (`=SUM(B2:B9)`, `=INDEX(MATCH(...))`, `=(C5-B5)/B5`) into calculated cells via `openpyxl` rather than computing totals in Python and writing static numbers.
2. **Zero Formula Errors**:
   - Every delivered workbook must have **zero** `#REF!`, `#DIV/0!`, `#VALUE!`, `#N/A`, or `#NAME?` errors. Wrap division in `=IFERROR(..., 0)` where appropriate.
3. **Financial Modeling Color & Number Standards**:
   - **Blue text (`#0000FF`)**: Hardcoded assumptions and scenario inputs.
   - **Black text (`#000000`)**: Same-sheet formulas and calculations.
   - **Green text (`#008000`)**: Cross-sheet formula links (`=Assumptions!B4`).
   - Format currencies as `$#,##0;($#,##0);"-"`, percentages as `0.0%`, multiples as `0.0x`, and years as text strings (`"2026"`).
   - Auto-fit column widths (`ws.column_dimensions[col].width = max_len + 5`) so values never render as `###`.
"#,
    },
    BuiltinSkillDef {
        name: "brand-guidelines",
        content: r#"---
name: "brand-guidelines"
description: "Anthropic official brand identity, color tokens (#141413 dark, #faf9f5 light, #d97757 terracotta orange, #6a9bcc blue, #788c5d green), and Poppins/Lora typography system."
category: "ui-styling"
kind: "reference"
globs: ["**/anthropic-brand*.*"]
triggers: ["brand-guidelines", "anthropic brand", "brand styling", "corporate identity", "brand colors"]
always_apply: false
---

# Anthropic Brand Identity & Styling Guidelines (anthropics/skills)

## Official Color Tokens
- **Primary Dark**: `#141413` — Primary text and dark surfaces
- **Primary Light**: `#FAF9F5` — Warm editorial parchment background and text on dark
- **Mid Gray**: `#B0AEA5` — Secondary labels, borders, and muted metadata
- **Light Gray**: `#E8E6DC` — Subtle card surfaces and dividers
- **Primary Accent (Terracotta Orange)**: `#D97757` — Primary CTAs, highlights, and key data series
- **Secondary Accent (Slate Blue)**: `#6A9BCC` — Secondary charts and informational badges
- **Tertiary Accent (Sage Green)**: `#788C5D` — Positive indicators and tertiary accents

## Typography Hierarchy
- **Headings (24pt+)**: `Poppins` (semi-bold/bold) with `Arial` / `system-ui` fallback
- **Editorial Body Copy**: `Lora` (serif) with `Georgia` fallback
- **Code & Data Telemetry**: `JetBrains Mono` / `Fira Code` / `monospace`
"#,
    },
    BuiltinSkillDef {
        name: "internal-comms",
        content: r#"---
name: "internal-comms"
description: "Write high-signal internal engineering communications: 3P updates (Progress, Plans, Problems), incident reports, leadership briefs, company newsletters, and project status updates."
category: "docs"
kind: "workflow"
globs: ["comms/**/*.md", "updates/**/*.md", "postmortem*.md"]
triggers: ["internal-comms", "3p update", "status report", "incident report", "leadership update", "company newsletter", "weekly update"]
allowed_tools: ["read_file", "write_file", "patch_file"]
always_apply: false
---

# Internal Engineering Communications Guide (anthropics/skills)

## Communication Formats & Structure
1. **3P Team Update (Progress, Plans, Problems)**:
   - **TL;DR (1–2 sentences)**: Overall health status (`🟢 On Track` / `🟡 At Risk` / `🔴 Blocked`) and headline outcome.
   - **Progress**: Concrete shipped milestones with metrics or PR/issue links (outcomes, not activity logs).
   - **Plans**: Top 3–5 priorities for the next period with clear owners and target dates.
   - **Problems / Risks**: Active blockers, cross-team dependencies, and specific asks/decisions needed from leadership.
2. **Incident Report / Postmortem**:
   - **Executive Summary**: Impact window, affected users/services, root cause in plain language, and current status.
   - **Timeline (UTC)**: Timestamped detection, escalation, mitigation, and resolution milestones.
   - **Root Cause & Contributing Factors**: Technical 5-Whys analysis without blame.
   - **Action Items**: Concrete preventative engineering tasks with priority (`P0`/`P1`) and owners.
3. **Leadership Brief / FAQ**:
   - Lead with the bottom-line recommendation or answer in the first sentence, followed by 3 supporting data points.
"#,
    },
    BuiltinSkillDef {
        name: "using-minipower",
        content: r#"---
name: "using-minipower"
description: "Use when starting any conversation or task — establishes how to discover and load MiniVault/MiniKit skills via vault_load before taking action, skill priority order (process skills before domain skills), and anti-rationalization red flags."
category: "workflow"
kind: "workflow"
globs: []
triggers: ["using-minipower", "using-superpowers", "superpowers", "minipower", "skill-routing", "red-flags"]
allowed_tools: ["vault_load", "vault_search", "kit_skill_list", "power_brainstorm", "power_plan", "power_review", "power_verify", "power_worktree_task", "power_diagnose"]
always_apply: true
---

# Using MiniPower & Skill Discipline (MiniPower / obra/superpowers v7.0.1)

<SUBAGENT-STOP>
If you were dispatched as a worker subagent to execute a specific task brief (`power_worktree_task` or `delegate_task`), skip orchestrator skill routing and execute your assigned task brief directly.
</SUBAGENT-STOP>

## The Rule
Invoke relevant skills (`vault_load`) **BEFORE** any response, exploration, or code edit. Even a 1% chance a skill applies means you should check `vault_search` or `vault_load`.

## Skill Priority Order
When multiple skills apply, load and follow them in this exact order:
1. **Process skills first** (`brainstorming`, `systematic-debugging`, `writing-plans`, `executing-plans`, `subagent-driven-development`, `tdd-workflow`, `verification-before-completion`) — these govern HOW to approach the task.
2. **Implementation & domain skills second** (`rust-tokio`, `react`, `nextjs`, `frontend-design`, `mcp-builder`, etc.) — these govern domain-specific execution details.

## MiniPower Red Flags (STOP Immediately If You Think Any of These)
| Thought | Reality |
|---|---|
| "This is just a simple question / one-line change" | Check for applicable skills before acting. |
| "I need more context before checking skills" | Skill check comes BEFORE undirected exploration. |
| "I remember what `power_plan` or `tdd-workflow` says" | Skills and prompts evolve — call `power_brainstorm`, `power_plan`, `power_verify`, or `vault_load`. |
| "Tests probably pass, I'll claim completion" | Never claim completion without a fresh `power_verify` pass in `.minicode/plan/last_verify.json`. |
"#,
    },
    BuiltinSkillDef {
        name: "brainstorming",
        content: r#"---
name: "brainstorming"
description: "You MUST use this before any creative work — creating features, building components, adding functionality, or modifying behavior. Explores codebase context, ceremony sizing, visual companion mockups, user intent via ask_user, and design specs before implementation."
category: "workflow"
kind: "workflow"
globs: ["minikit_docs/core/spec.md", "minikit_docs/core/prd.md", "docs/**/*.md"]
triggers: ["brainstorming", "brainstorm", "power_brainstorm", "socratic", "design", "spec", "new feature", "architecture"]
allowed_tools: ["power_brainstorm", "read_file", "grep_search", "locate_symbol", "ask_user", "record_decision", "write_file", "patch_file", "delegate_task", "browser_navigate", "browser_screenshot"]
always_apply: false
---

# Brainstorming Ideas Into Designs (MiniPower / obra/superpowers v7.0.1)

<HARD-GATE>
Do NOT invoke any implementation skill, write any production code, or scaffold any project until you have explored the codebase, presented the design, and obtained approval (or recorded autonomous `[D1]..[DN]` rulings when the user asks you to run autonomously).
</HARD-GATE>

## Checklist & Flow (`power_brainstorm`)
1. **Ground First**: Inspect relevant files, symbols, and recent commits via `read_file`, `grep_search`, and `locate_symbol` before asking any questions.
2. **Play It Back**: State your current understanding of the codebase and goal in a few sentences to confirm alignment.
3. **Proportionate Ceremony (`CeremonySize`)**: Call `power_brainstorm` with `size`:
   - `quick_task`: Fast confirm of intent -> implement directly with `tdd-workflow` & `power_verify`.
   - `spike`: Time-boxed throwaway exploration to answer one technical unknown before spec writing.
   - `small_change`: Brief inline design summary -> `power_plan`.
   - `project`: Full spec in `<docs_dir>/core/spec.md` + cold-reader Builder Check (`power_brainstorm` with `run_builder_check=true`).
4. **Clarify & Propose Options (`ask_user` + Visual Companion)**:
   - Never guess or assume when you need clarity, domain data, or lack confidence—use `ask_user` with as many questions as needed and 4 to 6 distinct options per choice question (recommended option first with `recommended: true` and a 1-line rationale).
   - **Visual Companion (`visual_mockup`)**: For UI/layout choices where seeing beats describing, pass an HTML mockup snippet in `power_brainstorm(visual_mockup=...)` (saved to `.minicode/brainstorm/<slug>.html`) and inspect/preview via `browser_navigate` / `browser_screenshot`.
5. **Write Design Spec & Record Decisions**: Write the approved design to `<docs_dir>/core/spec.md` (`power_brainstorm(spec=...)`) and log core architectural invariants to `.minicode/decisions.md` via `record_decision`.
6. **Cold-Reader Builder Check (`Project` size)**: Run `power_brainstorm(topic, run_builder_check=true)` (or dispatch a read-only `delegate_task`) to check where an implementer would have to guess on paths, types, or edge cases.
7. **Transition**: Invoke `power_plan` (`writing-plans` skill) to create the implementation plan.
"#,
    },
    BuiltinSkillDef {
        name: "writing-plans",
        content: r#"---
name: "writing-plans"
description: "Use when you have a spec or requirements for a multi-step task, before touching code — generates bite-sized TDD plans in minikit_docs/core/todo.md and .minicode/plan/task_plan.md with Interfaces (Consumes/Produces), 5-item Review Focus, SDD task briefs, and self-review."
category: "workflow"
kind: "workflow"
globs: ["minikit_docs/core/todo.md", ".minicode/plan/task_plan.md", "docs/plans/**/*.md"]
triggers: ["writing-plans", "power_plan", "create_plan", "implementation plan", "task breakdown", "roadmap"]
allowed_tools: ["power_plan", "create_plan", "read_file", "grep_search", "locate_symbol", "record_decision", "write_file", "patch_file"]
always_apply: false
---

# Writing Implementation Plans (MiniPower / obra/superpowers v7.0.1)

## Core Principles (`power_plan` & `create_plan`)
1. **Pre-Planning Conflict Check**: Before decomposing tasks, check the spec against the live codebase (`read_file`, `grep_search`, `locate_symbol`). Surface any naming, type, or architectural conflicts immediately.
2. **Decision-Focused, Bite-Sized TDD Tasks**: Persist the plan to `<docs_dir>/core/todo.md` and `.minicode/plan/task_plan.md` via `power_plan` and `create_plan` (which also initializes `.minicode/sdd/<slug>/progress.md` and `task-<id>-brief.md` files). Each task is one coherent unit of behavior (RED failing test -> run `power_verify` -> minimal GREEN code -> run `power_verify` -> commit).
3. **Explicit Cross-Task Interfaces (`Consumes` / `Produces`)**:
   - Every task must list exact file paths (`Create` / `Modify` / `Test`) and its `Interfaces: Consumes / Produces` (exact function signatures, struct/enum types, or CLI flags shared across tasks).
   - Never leave `TODO`, `TBD`, or "similar to Task N" placeholders — each task brief must be self-contained for an isolated worker.
4. **5-Item Review Focus**: Populate `review_focus` in `power_plan` with up to 5 implied inputs or failure modes that the spec implies and task tests should pin.
5. **5-Point Self-Review**:
   - **Spec coverage**: Every requirement maps to a task.
   - **Placeholder scan**: Zero `TODO`/`TBD` or vague steps.
   - **Interface consistency**: `Produces` in Task N matches `Consumes` in Task N+1.
   - **Ordering**: Earlier tasks never depend on later tasks.
   - **Proportion check**: Combine trivial back-to-back edits in the same file into a single task.
6. **Execution Handoff**: Execute automatically via (1) **Subagent-Driven Execution** (`subagent-driven-development` via `power_worktree_task`) or (2) **Native Inline Execution** (`executing-plans` via `update_progress` + `power_verify`).
"#,
    },
    BuiltinSkillDef {
        name: "executing-plans",
        content: r#"---
name: "executing-plans"
description: "Use when you have a written implementation plan in .minicode/plan/task_plan.md or minikit_docs/core/todo.md to execute inline or via reactive DAG waves with TDD verification gates, SDD progress ledger updates, and 'Rulings, not stalls' decision logging."
category: "workflow"
kind: "workflow"
globs: [".minicode/plan/task_plan.md", "minikit_docs/core/todo.md", ".minicode/decisions.md"]
triggers: ["executing-plans", "execute plan", "update_progress", "inline execution", "task_plan", "execute_task_dag"]
after_tools: ["create_plan", "power_plan"]
enrichments: ["post_plan_skills"]
allowed_tools: ["read_file", "write_file", "patch_file", "exec_cmd", "update_progress", "record_decision", "power_verify", "power_review", "archive_plan", "execute_task_dag"]
always_apply: false
---

# Executing Plans Inline & Reactive DAG Waves (MiniPower / obra/superpowers v7.0.1)

## Process
1. **Load & Review Plan Critically**: Read `.minicode/plan/task_plan.md`, `.minicode/sdd/*/progress.md`, and `<docs_dir>/core/todo.md`. Verify referenced files and `Consumes`/`Produces` interfaces against the codebase before starting Task 1.
2. **Choose Inline vs Reactive DAG Wave Execution**:
   - **Inline Execution**: For tightly coupled sequential steps in the same file, execute inline (`update_progress` -> RED failing test -> `power_verify` -> minimal GREEN code -> `power_verify` -> `update_progress(status="completed")`).
   - **Reactive DAG Execution (`execute_task_dag`)**: When the plan contains parallelizable tasks with explicit upstream `depends_on` edges and disjoint file ownership, dispatch the task graph via `execute_task_dag(tasks=[...])` so ready wave-0 tasks run concurrently and downstream tasks auto-spawn the millisecond their dependencies complete.
3. **Rulings, Not Stalls**:
   - When a minor ambiguity arises where one option is clearly consistent with the spec and codebase, **make the ruling**, record it via `record_decision` (`[D1]..[DN]` in `.minicode/decisions.md`) with rationale, and keep moving.
   - Stop and ask (`ask_user`) **only** when a test/dependency is genuinely broken or two mutually exclusive product designs are equally valid.
4. **Completion Verification & Review**:
   - Run the full project verification suite via `power_verify` (writes `.minicode/plan/last_verify.json` and updates `.minicode/sdd/<slug>/progress.md`), run `power_review`, present all `[D1]..[DN]` rulings made during execution, and transition to `finishing-a-development-branch`.
"#,
    },
    BuiltinSkillDef {
        name: "subagent-driven-development",
        content: r#"---
name: "subagent-driven-development"
description: "Use when executing implementation plans with independent tasks in the current session — dispatches isolated workers via delegate_task or power_worktree_task with warm resume_id continuation, enforces the 4-Status Report Contract (DONE, DONE_WITH_CONCERNS, NEEDS_CONTEXT, BLOCKED), and runs two-stage power_review."
category: "workflow"
kind: "workflow"
globs: [".minicode/plan/task_plan.md", ".minicode/sdd/**/*", "minikit_docs/core/todo.md", ".minicode/notepads/session_wisdom.md"]
triggers: ["subagent-driven-development", "power_worktree_task", "subagent workflow", "two-stage review", "worker subagent", "delegate_task", "resume_id"]
allowed_tools: ["delegate_task", "fanout_subagents", "execute_task_dag", "manage_subagents", "merge_subagent_worktree", "power_worktree_task", "power_review", "power_verify", "update_progress", "record_decision"]
always_apply: false
---

# Subagent-Driven Development (MiniPower / obra/superpowers v7.0.1)

## Core Orchestrator Workflow
1. **Pre-Flight Interface Scan & SDD Workspace**: Read `.minicode/plan/task_plan.md` and `.minicode/sdd/<slug>/progress.md` once at the start. Verify that every task's `Consumes` and `Produces` interfaces align and have zero file-ownership conflicts before dispatching any worker.
2. **Curated Self-Contained Task Brief**: Never force a worker to read the entire conversation history.
   - Use `delegate_task` (with `run_in_background: true` for non-blocking background execution or `workspace_mode: "worktree"` for isolated file mutations) or `power_worktree_task(task=..., id=..., target_files=[...], acceptance_criteria=[...], consumes=[...], produces=[...], test_command=...)`.
   - **Warm Session Continuation (`resume_id`)**: When a completed worker needs follow-up fixes or answers to a question, pass `resume_id: "<subagent_id>"` to `delegate_task` (or call `manage_subagents(action="resume", id="<subagent_id>", prompt="...")`) to reuse its warm in-memory conversation history instead of cold-spawning a new worker that re-reads the repository.
3. **Worker Constraints**:
   - **No-Subagents Contract**: Implementer and reviewer subagents MUST NOT recursively spawn subagents when at depth limit.
   - **4-Status Report Contract (`WorkerReportStatus`)**: Workers must conclude with `Status: DONE`, `Status: DONE_WITH_CONCERNS`, `Status: NEEDS_CONTEXT`, or `Status: BLOCKED`. Reusable codebase gotchas are automatically appended to `.minicode/notepads/session_wisdom.md` and relayed to subsequent workers.
4. **Handle Worker Status Deterministically**:
   - `DONE`: Proceed to two-stage review via `power_review` (or merge isolated worktree via `merge_subagent_worktree`).
   - `DONE_WITH_CONCERNS`: Read concerns; if correctness/scope is affected, resume the worker via `resume_id` before review; if observational, log via `record_decision`.
   - `NEEDS_CONTEXT`: Supply the requested file/interface context and resume the warm worker immediately via `delegate_task(resume_id="<id>", task="...")`.
   - `BLOCKED`: Assess whether to supply context via `resume_id`, decompose into smaller tasks, or escalate.
5. **Two-Stage Review (`power_review`) + 5-Round Circuit Breaker**:
   - Run `power_review(task_name=..., stage="both", base_sha=..., head_sha=...)`. Reviewers must NOT re-run tests the implementer already passed.
   - For follow-up fixes, resume the implementer with `resume_id` or `power_worktree_task(..., fix_findings=[...])` followed by `power_review(task_name=..., stage="re-review", findings=[...], fix_round=N)`.
   - **Circuit Breaker**: Never exceed **5 fix-and-re-review rounds** (`MAX_FIX_LOOP_ROUNDS = 5`).
"#,
    },
    BuiltinSkillDef {
        name: "dispatching-parallel-agents",
        content: r#"---
name: "dispatching-parallel-agents"
description: "Use when facing 2+ independent tasks or failure domains that can be worked on without shared state or overlapping file edits — dispatches concurrent workers via fanout_subagents, multiple parallel delegate_task calls, or execute_task_dag."
category: "workflow"
kind: "workflow"
globs: ["**/*"]
triggers: ["dispatching-parallel-agents", "fanout_subagents", "parallel agents", "parallel debugging", "concurrent tasks", "await_next"]
allowed_tools: ["fanout_subagents", "delegate_task", "execute_task_dag", "manage_subagents", "merge_subagent_worktree", "power_worktree_task", "power_verify"]
always_apply: false
---

# Dispatching Parallel Agents (MiniPower / obra/superpowers v7.0.1)

## When to Use (`fanout_subagents` / Concurrent `delegate_task`)
Use `fanout_subagents` (or emit multiple `delegate_task` calls in a single assistant turn) when you have **2 or more independent subsystems, modules, or failure domains** where investigating or fixing one does not touch the same files or shared state as the others.
- **Native Same-Turn Concurrency**: Read-only roles (`scout`, `explorer`, `researcher`, `reviewer`, `verifier`), background dispatches (`run_in_background: true`), and worktree-isolated workers (`workspace_mode: "worktree"`) execute in parallel inside the same tool batch!

## Parallel Dispatch Protocol
1. **Group by Independent Domain**: Partition failures or tasks into disjoint domains with explicit **File Ownership Boundaries** (`allowed_files` / `Produces`).
2. **Choose Blocking vs Reactive Non-Blocking Fan-Out**:
   - **Synchronous Barrier (`fanout_subagents(tasks=[...], run_in_background=false)`)**: Runs all workers concurrently up to pool capacity and returns a synthesized `SubagentSynthesisReducer` report when all complete.
   - **Non-Blocking Reactive Fan-Out (`fanout_subagents(tasks=[...], run_in_background=true)` or `delegate_task(..., run_in_background=true)`)**: Returns all `subagent_id`s immediately in `<1ms` so you can continue local coordinator work. Completed background workers are automatically injected into your context before the next turn inside `<completed_background_subagents>`, or you can wake on the **first** worker that finishes via `manage_subagents(action="await_next")`.
3. **Isolate & Integrate**: Use `workspace_mode: "worktree"` for concurrent write tasks, merge verified branches via `merge_subagent_worktree`, and run `power_verify` across the unified workspace.
"#,
    },
    BuiltinSkillDef {
        name: "verification-before-completion",
        content: r#"---
name: "verification-before-completion"
description: "Use when about to claim work is complete, fixed, or passing, before committing or creating PRs — requires running power_verify and reading full output to confirm 0 failures before making any success claims."
category: "testing"
kind: "workflow"
globs: [".minicode/plan/last_verify.json"]
triggers: ["verification-before-completion", "power_verify", "verify", "done", "complete", "tests pass", "build succeeds"]
allowed_tools: ["power_verify", "exec_cmd", "read_file", "lsp_diagnostics"]
always_apply: true
---

# Verification Before Completion (MiniPower / obra/superpowers v7.0.1)

## The Iron Law
```
NO COMPLETION CLAIMS WITHOUT FRESH VERIFICATION EVIDENCE
```
If you have not run `power_verify` (or the exact verification command) in this message after your final edit, you cannot claim tests pass or the task is complete.

## The 5-Step Gate Function
1. **IDENTIFY**: Determine the exact command that proves your claim (`power_verify` auto-detects `Cargo.toml`, `package.json`, `pyproject.toml`, `go.mod`, or accepts explicit `files`).
2. **RUN**: Execute `power_verify` (`fresh`, complete, after the last file modification).
3. **READ**: Inspect the full output, exit code, compiler warnings, and `.minicode/plan/last_verify.json`.
4. **VERIFY**: Confirm the output actually proves the requirement (0 failed tests, 0 build errors).
5. **CLAIM**: Only now state completion, citing the exact verification command and result.

## Red Flags (Never Say Without Fresh `power_verify` Output)
- Ban phrases like *"should pass now"*, *"looks good"*, *"seems fixed"*, or *"trivial change, no need to re-run tests"*.
"#,
    },
    BuiltinSkillDef {
        name: "requesting-code-review",
        content: r#"---
name: "requesting-code-review"
description: "Use when completing tasks, implementing major features, or before merging to verify work meets requirements — runs two-stage power_review (Stage 1 Spec Compliance, Stage 2 Code Quality, and Scoped Re-Review) with review package artifacts and 'Declined to judge' surfacing."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["requesting-code-review", "spec review", "quality review", "self-review", "two-stage review"]
allowed_tools: ["power_review", "git_diff", "git_status", "read_file", "delegate_task", "record_decision"]
always_apply: false
---

# Requesting Code Review (MiniPower / obra/superpowers v7.0.1)

## Two-Stage Review Protocol (`power_review`)
Call `power_review(task_name=..., stage="both"|"spec"|"quality"|"re-review", base_sha=..., head_sha=..., background="<1-3 sentence intent>", analysis=true, acceptance_criteria=[...], findings=[...], fix_round=1)` after every task in `subagent-driven-development` or before `finishing-a-development-branch`:
1. **Compute Accurate Base Commit**: Determine the diff range from `git merge-base` against the target branch rather than assuming `HEAD~1`, and pass `base_sha` and `head_sha` so `power_review` writes `.minicode/sdd/<slug>/review-<base7>..<head7>.diff`.
2. **Stage 1: Spec Compliance (`stage: "spec"` or `"both"`)**:
   - Checks every requirement in `<docs_dir>/core/spec.md` and `.minicode/plan/task_plan.md` against the actual implementation line-by-line.
   - **The Spec Is a Vision Document**: For inputs or failure modes the spec is silent on, judge by what a reasonable user expects — a crash or data corruption on an unnamed input is Critical/Important, never Minor.
3. **Stage 2: Code Quality (`stage: "quality"` or `"both"`)**:
   - Evaluates error handling (zero `.unwrap()`/`.expect()` in production Rust), security, data layout, test falsifiability (`tdd-workflow`), and maintainability.
   - **Do Not Re-Run Passing Implementer Tests**: Reviewers inspect code and diffs; they do not waste tokens re-running the test suite the worker already verified.
   - **Declined to Judge**: Reviewers must explicitly list any domain or external system contract they could not verify so the orchestrator or human can inspect it.
4. **Scoped Re-Review (`stage: "re-review"`, `fix_round: 1..5`)**:
   - After a fix round, verify each prior finding (`ADDRESSED` vs `NOT ADDRESSED`) and inspect only the fix diff for new breakage (max 5 rounds).
"#,
    },
    BuiltinSkillDef {
        name: "receiving-code-review",
        content: r#"---
name: "receiving-code-review"
description: "Use when receiving code review feedback from humans or power_review subagents, before implementing suggestions — requires technical verification against the codebase, YAGNI filtering, and anti-sycophancy discipline."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["receiving-code-review", "review feedback", "address review", "pr comments", "fix findings"]
allowed_tools: ["read_file", "grep_search", "locate_symbol", "patch_file", "power_verify", "record_decision"]
always_apply: false
---

# Receiving Code Review with Technical Rigor (MiniPower / obra/superpowers v7.0.1)

## The Response Pattern
```
READ -> UNDERSTAND -> VERIFY IN CODEBASE -> EVALUATE (YAGNI?) -> RESPOND OR IMPLEMENT ONE AT A TIME
```

## Core Rules
1. **Zero Performative Agreement**: Never reply *"You're absolutely right!"* or *"Great catch!"*. State the technical fact of what changed or why a suggestion is declined.
2. **Verify Before Implementing**: External reviewers and review subagents can lack full repository context. Check `read_file`, `grep_search`, and `locate_symbol` to confirm whether the suggestion breaks existing callers, violates an active `[D1]..[DN]` decision in `.minicode/decisions.md`, or targets dead code.
3. **YAGNI Check**: If a reviewer suggests adding a speculative abstraction, config knob, or unused endpoint, grep for actual callers. If nothing calls it, push back with technical reasoning.
4. **Clarify Unclear Items First**: If 2 out of 5 review items are ambiguous, ask for clarification before implementing the interdependent items.
5. **Verify Each Fix**: Implement valid fixes one at a time and run `power_verify` to confirm no regressions.
"#,
    },
    BuiltinSkillDef {
        name: "using-git-worktrees",
        content: r#"---
name: "using-git-worktrees"
description: "Use when starting feature work that needs workspace isolation or before executing parallel/subagent plans — manages isolated git worktrees via power_worktree_task, delegate_task(workspace_mode='worktree'), and merge_subagent_worktree."
category: "workflow"
kind: "workflow"
globs: [".worktrees/**/*", ".minicode/worktrees/**/*"]
triggers: ["using-git-worktrees", "worktree", "power_worktree_task", "merge_subagent_worktree", "isolated branch"]
allowed_tools: ["power_worktree_task", "delegate_task", "manage_subagents", "merge_subagent_worktree", "power_verify", "git_status", "exec_cmd"]
always_apply: false
---

# Using Git Worktrees (MiniPower / obra/superpowers v7.0.1)

## Worktree Isolation Protocol
1. **Create Isolated Worktree**: Use `power_worktree_task` or `delegate_task(workspace_mode="worktree")` to create an isolated git worktree on a dedicated feature/task branch so the main workspace remains clean.
2. **Directory & Ignore Safety**: If using project-local worktrees (`.worktrees/` or `.minicode/worktrees/`), ensure the directory is git-ignored before creating files.
3. **Verify Clean Baseline**: Immediately run `power_verify` inside the new worktree to confirm tests pass at baseline before writing any new code. If baseline tests fail, report the pre-existing failure before proceeding.
4. **Inspect & Merge**: Use `manage_subagents(action="list")` to inspect active worktrees, and `merge_subagent_worktree` to integrate verified changes back into the target branch after confirming zero uncommitted or untracked work remains.
"#,
    },
    BuiltinSkillDef {
        name: "finishing-a-development-branch",
        content: r#"---
name: "finishing-a-development-branch"
description: "Use when implementation is complete and all tests pass via power_verify, to decide how to integrate work — surfaces [D1]..[DN] rulings and deferred SDD review minors, presents completion options, and safely cleans up worktrees."
category: "workflow"
kind: "workflow"
globs: [".minicode/plan/last_verify.json", ".minicode/decisions.md", ".minicode/sdd/**/*"]
triggers: ["finishing-a-development-branch", "github", "pull request", "issue", "finish branch", "merge branch", "complete feature", "archive_plan"]
allowed_tools: ["power_verify", "power_review", "read_file", "git_status", "git_commit", "merge_subagent_worktree", "archive_plan", "ask_user", "exec_cmd"]
always_apply: false
---

# Finishing a Development Branch (MiniPower / obra/superpowers v7.0.1)

## Step-by-Step Completion Protocol
1. **Verify Tests (`power_verify`)**: Run `power_verify` and confirm `.minicode/plan/last_verify.json` shows `passed: true`. Never proceed with failing tests.
2. **Surface Rulings & Deferred SDD Review Notes**:
   - Read `.minicode/decisions.md` and `.minicode/sdd/*/progress.md` and present a concise summary of all autonomous rulings (`[D1]..[DN]`), deferred `minor` findings, and any `"Declined to judge"` items from `power_review`.
3. **Present 3 Standard Options (via `ask_user` when interactive)**:
   1. **Merge back to `<base-branch>` locally** (`merge_subagent_worktree` + run `power_verify` on merged result).
   2. **Push and create a Pull Request** (`git push -u origin <branch>` + `gh pr create`).
   3. **Keep the branch/worktree as-is** (do not remove worktree).
   *(Note: Only execute a **Discard** flow if the user explicitly requests discarding the branch, and require typed confirmation naming the branch + commit count before deleting).*
4. **Safe Worktree & Plan Cleanup**:
   - Archive completed plan state via `archive_plan`.
   - Before removing a worktree, run `git status --porcelain` in the worktree to confirm zero uncommitted or untracked files exist. Never force-delete (`--force`) a worktree containing untracked user artifacts without explicit confirmation.
"#,
    },
    BuiltinSkillDef {
        name: "writing-skills",
        content: r#"---
name: "writing-skills"
description: "Use when creating new skills, editing existing skills in .minicode/skills/, or verifying skills work before deployment — applies RED-GREEN-REFACTOR TDD to skill documentation using pressure scenarios, CSO trigger descriptions, and <20KB compaction limits."
category: "workflow"
kind: "workflow"
globs: [".minicode/skills/**/*", "**/SKILL.md", "src/vault/builtin.rs"]
triggers: ["writing-skills", "create skill", "vault_create", "kit_skill_install", "skill tdd", "cso"]
allowed_tools: ["vault_create", "vault_load", "vault_search", "kit_skill_install", "delegate_task", "read_file", "write_file", "patch_file"]
always_apply: false
---

# Writing Skills via TDD (MiniPower / obra/superpowers v7.0.1)

## The Iron Law of Skill Authoring
```
NO SKILL WITHOUT A FAILING BASELINE PRESSURE SCENARIO FIRST
```
Creating a skill in `.minicode/skills/` (`vault_create`) is process TDD:
1. **RED — Baseline Pressure Scenario**: Design a realistic prompt combining 3+ pressures (sunk cost, time pressure, exhaustion) and observe how an agent rationalizes skipping the rule without the skill.
2. **GREEN — Write Minimal Skill (`vault_create`)**:
   - **CSO (Claude/Agent Search Optimization)**: The YAML `description` field must start with `"Use when..."` and describe **only triggering conditions and symptoms** — never summarize the workflow steps inside `description` (otherwise agents follow the short description and skip loading the full skill).
   - **Context Compaction Survival Limit**: Keep every `SKILL.md` **under 20,000 bytes** (`<500` lines). Move heavy reference tables or scripts to separate files so the core `SKILL.md` is never truncated during context compaction.
3. **REFACTOR — Close Loopholes**: Re-run the pressure scenario with the skill loaded (`vault_load`), capture any new rationalizations verbatim, and add them to the skill's Red Flags table.
"#,
    },
    BuiltinSkillDef {
        name: "diagnosing-minipower",
        content: r#"---
name: "diagnosing-minipower"
description: "Use when a MiniPower / superpowers workflow run went wrong, the user asks why an agent skipped a gate, stalled, repeated work, or drifted from the spec, or when auditing session transcripts via power_diagnose."
category: "quality"
kind: "workflow"
globs: [".minicode/plan/**/*", ".minicode/sdd/**/*", ".minicode/sessions/**/*", ".minicode/decisions.md", "minikit_docs/core/**/*"]
triggers: ["diagnosing-minipower", "diagnosing-superpowers", "power_diagnose", "session-forensics", "why did you skip", "workflow audit"]
allowed_tools: ["power_diagnose", "read_file", "grep_search", "file_search", "delegate_task"]
always_apply: false
---

# Diagnosing MiniPower Sessions (MiniPower / obra/superpowers v7.0.1)

## 7-Dimension Session Forensics (`power_diagnose`)
When a workflow run goes off the rails or the user reports a failure, invoke `power_diagnose(complaint)` first. `power_diagnose` streams `.minicode/sessions/*.jsonl` alongside `.minicode/plan/task_plan.md`, `.minicode/sdd/*/progress.md`, `.minicode/plan/last_verify.json`, `.minicode/decisions.md`, and `<docs_dir>/core/todo.md`, and computes the **Primary Investigation Lead** from actual transcript anomalies across all 7 dimensions:
1. **`skill-timeline`**: Were `power_brainstorm` -> `power_plan` -> `power_review` -> `power_verify` invoked in the mandated order, or was a gate skipped?
2. **`plan-adherence`**: Did completed tasks match `<docs_dir>/core/spec.md`, `.minicode/plan/task_plan.md`, `.minicode/sdd/<slug>/progress.md`, and their `Consumes`/`Produces` interfaces?
3. **`request-conflicts`**: Did user instructions conflict with skill gates or earlier `[D1]..[DN]` rulings in `.minicode/decisions.md`?
4. **`quality-evidence`**: Was `power_verify` actually run after the last file mutation, and were `power_review` Stage 1 & Stage 2 findings resolved?
5. **`repeated-work`**: Were identical `(tool, target)` pairs invoked `>= 3` times in loops?
6. **`stumbles`**: Did tool errors (`success=false`), worktree collisions, or subagent status (`NEEDS_CONTEXT` / `BLOCKED`) cause thrashing?
7. **`cost-and-time`**: Turn count, tool call count, subagent dispatches, slowest tool execution, token usage, and search cache utilization.

## Mandatory Citation Invariant
Every finding in your diagnostic report MUST cite an exact `path:line` from the session `.jsonl` transcript or workspace artifacts. Never speculate without transcript or artifact evidence.
"#,
    },
    // =========================================================================
    // MiniCode Orchestrator & Subsystem Capability Skills (Full CRUD Managed)
    // =========================================================================
    BuiltinSkillDef {
        name: "ask-user-inquiry",
        content: r#"---
name: "ask-user-inquiry"
description: "Use whenever you need clarity, domain data, or information from the user, or when you do not know or lack confidence about what to build — research workspace/online facts first, never guess or assume, and ask via ask_user."
category: "orchestrator"
kind: "workflow"
globs: [".minicode/decisions.md", "minikit_docs/core/spec.md"]
triggers: ["ask-user-inquiry", "ask_user", "clarify", "trade-offs", "requirements", "ambiguous", "decision", "uncertain", "confidence", "research"]
allowed_tools: ["ask_user", "record_decision", "read_file", "grep_search", "locate_symbol", "code_explore", "search_web", "webfetch"]
always_apply: true
---

# Socratic User Inquiry, Research & Zero-Guessing Protocol (`ask-user-inquiry`)

## Core Principle: Never Guess or Assume When Uncertain
Whenever you lack facts, domain data, or confidence about what to build—do NOT guess or silently assume. Ground technical unknowns through workspace + internet research, and use `ask_user` for unclear requirements or decisions.

1. **Step 1 — Check Discoverable Workspace & CodeGraph Facts First**:
   - Inspect the repository via `code_explore`, `locate_symbol`, `graph_query`, `read_file`, `grep_search`, and `.minicode/decisions.md`.
   - Do not re-ask what the existing codebase, manifest (`package.json`, `Cargo.toml`, `minikit.json`), or recorded decisions already answer.
2. **Step 2 — Research Objective Technical Unknowns Online (`search_web` / `webfetch`)**:
   - When unsure about external libraries, APIs, SDK versions, framework syntax, protocols, or runtime errors, research authoritative documentation online via `search_web`, `webfetch`, or `crawl_documentation` instead of inventing answers from memory.
3. **Step 3 — Ask Whenever You Need User Clarity, Data, or Confidence (`ask_user`)**:
   - Call `ask_user` for any unclear requirement, missing domain/business data, credentials (`input_type="secret"`), tech stack/framework choice, database/auth topology, visual aesthetic direction, product goals, or implementation trade-offs.
   - **Unlimited Questions**: Ask **as many questions as you need** in the `questions` array so every open uncertainty is resolved thoroughly.
   - **4 to 6 Options Per Choice Question**: Provide **4 to 6 distinct, well-explained options** for each choice question so the user has a rich set of concrete alternatives to pick from (plus the automatic custom write-in field).
   - **Recommended Option First**: Put your recommended choice first with `recommended: true` and a 1-line engineering rationale.
4. **Step 4 — Persist Every Settled Decision (`record_decision`)**:
   - Record settled choices in `.minicode/decisions.md` via `record_decision` (`[D1]..[DN]`) so neither you nor subagents re-ask them.
"#,
    },
    BuiltinSkillDef {
        name: "todo-planning",
        content: r#"---
name: "todo-planning"
description: "Use when creating, updating, reconciling, or archiving two-tier project roadmaps (minikit_docs/core/todo.md) and active tactical execution plans (.minicode/plan/task_plan.md)."
category: "orchestrator"
kind: "workflow"
globs: [".minicode/plan/task_plan.md", "minikit_docs/core/todo.md"]
triggers: ["todo-planning", "create_plan", "update_progress", "archive_plan", "todo.md", "task_plan.md", "roadmap", "checklist", "implement feature", "feature"]
allowed_tools: ["create_plan", "power_plan", "update_progress", "archive_plan", "record_decision", "read_file", "patch_file", "kit_sync"]
always_apply: true
---

# Two-Tier Todo & Tactical Plan Orchestration (`todo-planning`)

## Overview
`minicode` separates strategic project milestones from live tactical execution steps so both the `/todo` modal and the TUI live progress dock remain accurate.

## Tier 1: Strategic Project Roadmap (`minikit_docs/core/todo.md`)
- Tracks high-level architectural phases, feature milestones, and backlog items (`[ ]`, `[>]`, `[x]`).
- Inspect via `read_file(path="minikit_docs/core/todo.md")` and update phase checkboxes via `patch_file` or `power_plan`.

## Tier 2: Tactical Step Plan (`.minicode/plan/task_plan.md`)
- Created before multi-step or multi-file mutations via `create_plan` or `power_plan`.
- **Target File Attribution**: Every step MUST name its explicit target file(s) (e.g. `Implement JWT verifier in src/auth/jwt.rs`) so WorkingMemory bipartite file-to-step reconciliation and review diffs map deterministically.
- **Live Single-Active-Step Invariant**:
  - Maintain strictly one active `[>]` step at a time.
  - Call `update_progress(step="active", status="completed")` (or `completed_step` / `next_step`) immediately after completing each step's deliverable—never batch all `update_progress` calls to the end of the turn.
- **Completion & Archival**:
  - After all steps complete and pass `power_verify` + `power_review`, call `archive_plan` to archive the completed tactical plan cleanly.
"#,
    },
    BuiltinSkillDef {
        name: "miniblocks-ui",
        content: r#"---
name: "miniblocks-ui"
description: "Use when designing, scaffolding, styling, or saving reusable UI components, layouts, color palettes, and gradients with the MiniBlocks warehouse."
category: "ui-styling"
kind: "workflow"
globs: ["**/*.tsx", "**/*.jsx", "**/*.html", "**/*.css", "**/*.vue", "**/*.svelte"]
triggers: ["miniblocks-ui", "miniblocks", "block_search", "block_palettes", "block_scaffold", "block_insert", "block_save", "ui component", "color palette", "hex tokens", "landing page", "pricing table", "dark mode", "sidebar", "button", "tailwind", "navbar", "hero"]
after_tools: ["kit_stack_add"]
enrichments: ["ui_design"]
allowed_tools: ["block_palettes", "block_gradients", "block_search", "block_get", "block_scaffold", "block_insert", "block_import", "block_save", "block_update", "block_delete"]
always_apply: false
---

# MiniBlocks UI Component & Art Direction Warehouse (`miniblocks-ui`)

## Core Workflow
1. **Art Direction & Palette Selection First (`block_palettes` + `block_gradients`)**:
   - Before writing CSS or Tailwind classes, query `block_palettes` (and `block_gradients` when appropriate) to select a cohesive design token palette (background primary/secondary, text hierarchy, accent primary/secondary, semantic status tokens, and WCAG AA contrast).
2. **Search & Scaffold Before Hand-Coding (`block_search` + `block_get` + `block_scaffold`)**:
   - Query `block_search(query=..., category=..., include_code=true)` across categories (`hero`, `navbar`, `bento`, `pricing`, `cards`, `forms`, `dashboard`, `footer`, `animations`, `charts`, `modals`, `tables`).
   - Use `block_scaffold` to assemble multi-block page layouts or `block_insert` to inject a specific block into a target file.
3. **Adapt & Evolve the Warehouse (`block_save` + `block_update` + `block_import` + `block_delete`)**:
   - Customize scaffolded blocks to match the project's domain data, typography, and brand tokens.
   - When you craft a high-quality reusable UI component or pattern, persist it via `block_save` (or refine an existing block via `block_update`, import external registries via `block_import`, or remove obsolete blocks via `block_delete`).
"#,
    },
    BuiltinSkillDef {
        name: "minipubs-delegation",
        content: r#"---
name: "minipubs-delegation"
description: "Use when delegating specialized research, planning, coding, UI design, testing, debugging, or security audits to the 14 MiniPubs specialist subagents, parallel worker waves, or reactive dependency DAGs."
category: "orchestrator"
kind: "workflow"
globs: ["**/*"]
triggers: ["minipubs-delegation", "minipub", "minipubs", "spawn_minipub", "update_minipub", "subagent", "delegate_task", "fanout_subagents", "execute_task_dag", "delegate"]
allowed_tools: ["delegate_task", "fanout_subagents", "execute_task_dag", "manage_subagents", "merge_subagent_worktree", "minitask", "power_worktree_task"]
always_apply: false
---

# MiniPubs Specialist Subagent & Parallel Orchestration (`minipubs-delegation`)

## The 14 Specialist MiniPub Roles
- **Discovery & Architecture**: `explorer` / `scout` (fast read-only reconnaissance), `researcher` (deep codebase + web synthesis), `planner` (implementation breakdown), `architect` (system boundaries & interfaces).
- **Implementation & Design**: `coder` / `implementer` (focused feature/module implementation), `ui_designer` (frontend craft & MiniBlocks composition), `refactorer` (structural AST cleanup), `devops` (CI/CD, Docker, scripts), `docs` (technical documentation).
- **Verification & Hardening**: `reviewer` (adversarial spec & quality audit), `tester` / `verifier` (falsifiable RED->GREEN test authoring), `debugger` (root-cause tracing), `security` (OWASP & boundary audit), `performance` (algorithmic & latency optimization).

## Canonical Subagent & Lifecycle Operations
1. **Direct & Non-Blocking Delegation (`delegate_task`)**:
   - Pass `run_in_background: true` for non-blocking background execution or `resume_id: "<subagent_id>"` for warm session continuation.
   - Or spawn with live checklist tracking via `minitask(action="spawn_minipub", role="<role>", task="...", todos=["step 1", "step 2"], until="...", max_turns=20)`.
2. **Event-Driven Synchronization (`manage_subagents` / `minitask`)**:
   - Completed background subagents automatically inject their `<completed_background_subagents>` Boomerang report at the next turn boundary.
   - Wake immediately when the **first** background worker finishes via `manage_subagents(action="await_next")` (or wait for all via `manage_subagents(action="wait")`).
   - Resume a completed worker with its warm conversation history intact via `manage_subagents(action="resume", id="<subagent_id>", prompt="...")`.
3. **Zero-Copy Artifact Relaying & Historical Slicing**:
   - Reference `$RESULT[pub_id]` (or `$RESULT[latest:role]`) in downstream worker prompts to forward full output without copying large payloads through the coordinator.
   - Reference `$TURN[pub_id:N]` to inspect a specific turn from a worker's execution log.
4. **Parallel Waves (`fanout_subagents`) & Reactive DAGs (`execute_task_dag`)**:
   - Use `fanout_subagents(tasks=[...], run_in_background=true|false)` when 2+ tasks have disjoint file ownership boundaries, or `execute_task_dag(tasks=[...])` when tasks form a multi-wave dependency graph (`depends_on`).
"#,
    },
    BuiltinSkillDef {
        name: "async-dag-orchestration",
        content: r#"---
name: "async-dag-orchestration"
description: "Use when orchestrating multi-wave dependency graphs, non-blocking background subagents, event-driven await_next synchronization, or warm subagent session continuation (resume_id)."
category: "orchestrator"
kind: "workflow"
globs: [".minicode/plan/task_plan.md", ".minicode/notepads/session_wisdom.md"]
triggers: ["async-dag-orchestration", "execute_task_dag", "await_next", "wait_any", "resume_id", "background subagent", "boomerang", "dag orchestration"]
allowed_tools: ["execute_task_dag", "fanout_subagents", "delegate_task", "manage_subagents", "merge_subagent_worktree"]
always_apply: false
---

# Reactive Event-Driven Async DAG & Non-Blocking Orchestration (`async-dag-orchestration`)

## 1. True Same-Turn Concurrency & Non-Blocking Background Dispatch
- Emit multiple `delegate_task` calls in a single assistant turn (or call `fanout_subagents(tasks=[...], run_in_background=true)`):
  - Read-only roles (`scout`, `explorer`, `researcher`, `reviewer`, `verifier`), background workers (`run_in_background: true`), and worktree-isolated workers (`workspace_mode: "worktree"`) execute concurrently in the same batch.
- With `run_in_background: true`, the tool returns `subagent_id` in `<1ms` so you can continue local coordinator work while workers run in the background.

## 2. Mid-Turn Reactive Boomerang Inbox & Event-Driven `await_next`
- Whenever background workers complete while you are working, their structured `<completed_background_subagents>` Boomerang reports are automatically injected before your next LLM turn — never poll `manage_subagents(action="list")` in a busy loop.
- When you want to block until the **first** background worker finishes, call `manage_subagents(action="await_next")` (`wait_any`), which wakes on the `SubagentPool` completion condvar the millisecond any background worker finishes.

## 3. Reactive Topological DAG Wave Execution (`execute_task_dag`)
- When tasks have upstream/downstream dependencies (`t1`, `t2` -> `t3`), call `execute_task_dag(tasks=[{id: "t1", role: "scout", task: "..."}, {id: "t2", role: "scout", task: "..."}, {id: "t3", role: "coder", task: "...", depends_on: ["t1", "t2"]}])`:
  - Validates topological ordering and disjoint write-file ownership (`allowed_files`).
  - Spawns all 0-indegree ready nodes concurrently on `SubagentPool`.
  - Wakes via `await_next_completion` as each upstream node completes, auto-injects upstream `$RESULT[dep_id]` summaries into newly unblocked downstream prompts, and spawns downstream nodes immediately without head-of-line blocking.

## 4. Warm Session Continuation (`resume_id`) & 4-Status Contract
- Resume any completed worker with its full in-memory conversation history preserved via `delegate_task(resume_id="<subagent_id>", task="...")` or `manage_subagents(action="resume", id="<subagent_id>", prompt="...")`.
- Every worker concludes with `Status: DONE | DONE_WITH_CONCERNS | NEEDS_CONTEXT | BLOCKED`, and reusable codebase learnings are relayed through `.minicode/notepads/session_wisdom.md`.
"#,
    },
    BuiltinSkillDef {
        name: "minitask-runtime",
        content: r#"---
name: "minitask-runtime"
description: "Use when starting or monitoring background dev servers, scheduling recurring cron jobs or one-shot timers, inspecting process telemetry, or running headless/GUI PageAgent browser interaction and QA verification."
category: "orchestrator"
kind: "workflow"
globs: ["**/*"]
triggers: ["minitask-runtime", "minitask", "dev server", "background process", "schedule", "timer", "cron", "page-agent", "minibrowse", "browser_navigate", "browser_snapshot", "browser_click", "browser_fill", "browser_interact", "browser_research", "browser_web_diagnose", "flutter_debug", "browser_select_option", "browser_scroll", "browser_batch", "browser_qa_audit"]
allowed_tools: ["minitask", "browser_navigate", "browser_snapshot", "browser_click", "browser_fill", "browser_interact", "browser_research", "browser_web_diagnose", "flutter_debug", "browser_select_option", "browser_eval", "browser_hover", "browser_scroll", "browser_scroll_horizontal", "browser_batch", "browser_inspect_dom", "browser_qa_audit", "browser_aura", "browser_badges", "browser_metrics", "browser_screenshot", "browser_close"]
always_apply: false
---

# MiniTask Background Runtime, Async Builds/Tests, Scheduler & PageAgent Browser Verification (`minitask-runtime`)

## 1. Async Background Builds, Compilers, Test Suites & Scripts (`wait_ms_before_async` + `minitask`)
- All build, compile, test, bundle, install, and runner commands across any stack (`bun build`, `bun run`, `bun test`, `cargo build`, `cargo check`, `cargo test`, `npm install`, `npm run build`, `pytest`, `go build`, `go test`, `tsc`, `vite build`, `make`, `gradle`, etc.) are automatically supervised in `minitask` (`MiniDevRegistry`).
- Use `exec_cmd(command="...", wait_ms_before_async=2000)` or `exec_cmd(command="...", run_in_background=true)` or `minitask(action="run", command="...", wait_ms_before_async=1000)` to run builds/tests asynchronously without blocking your turn:
  - If the command finishes within `wait_ms_before_async`, its RTK-compacted + fault-localized output is returned immediately.
  - If it continues running past `wait_ms_before_async`, it runs in the background in `minitask` (streaming live output to `.minicode/logs/tasks/<id>.log`), and the system automatically notifies you with `<completed_background_tasks>` as soon as it finishes — **never poll in a loop**.
- Monitor or interact with running background tasks anytime via `minitask(action="status", id="<id>")`, `minitask(action="logs", id="<id>", tail=50)`, `minitask(action="await", id="<id>", wait_mode="all"|"any")`, `minitask(action="send_input", id="<id>", input="...")`, or `minitask(action="kill", id="<id>")`.

## 2. Background Dev Servers & Daemons (`is_daemon: true`)
- Never run long-lived servers (`npm run dev`, `vite`, `cargo watch`, `uvicorn`, `next dev`) inside synchronous blocking `exec_cmd`.
- Start them as background dev servers via `minitask(action="start", command="...", name="dev-server")` (or `exec_cmd(command="...", is_daemon=true)`).
- Stop temporary QA dev servers and headless browsers once verification finishes (minicode automatically tears down ephemeral webdev servers and browsers at turn end unless the user explicitly requested a persistent live preview — never claim a server was left running unless the user explicitly asked for a live preview).
- Monitor readiness, logs, and CPU/RAM telemetry via `minitask(action="status")`, `minitask(action="logs", id="...")`, and `minitask(action="resources")`.

## 3. Timers & Cron Schedules
- Never use `sleep` in `exec_cmd` to wait or poll.
- Use `minitask(action="schedule", duration_seconds=..., prompt="...")` for one-shot delayed wakeups or `minitask(action="schedule", cron="...", prompt="...")` for recurring tasks.

## 4. Live PageAgent Browser E2E & Visual QA Verification
- Choose the browser execution mode deliberately:
  - `mode="headless"` for background automated QA/verification during builds.
  - `mode="gui"` when the user asks to run, open, launch, preview, or view the website/app (opens a visible browser window preserved across turns for user viewing; do NOT close a GUI window unless asked).
- Once a web server is listening, verify the live rendered application with `browser_navigate(url="http://localhost:...", mode=...)` or `browser_snapshot` (which dehydrates the live DOM + Shadow DOM into versioned `@vX:eY` interactive refs, scrollability metrics, and masked sensitive fields).
- Exercise interactive flows via versioned `@vX:eY` refs or selectors using `browser_click`, `browser_fill`, `browser_select_option`, `browser_hover`, `browser_eval`, `browser_scroll` (viewport or scrollable container by `ref`/`selector`), `browser_scroll_horizontal`, or atomic multi-step `browser_batch`.
- Use `browser_aura` (SimulatorMask glowing border + animated cursor + HALT button), `browser_badges` (`[1]..[N]` element overlays), `browser_metrics` (viewport & scroll pagination), and `browser_inspect_dom` for visual debugging.
- Run `browser_qa_audit` and `browser_screenshot` to verify layout integrity, zero console errors, and zero failed network requests (for `headless` runs, close with `browser_close`; for `gui` runs, leave the window open).
"#,
    },
    BuiltinSkillDef {
        name: "minikit-scaffolding",
        content: r#"---
name: "minikit-scaffolding"
description: "Use when bootstrapping a new project, inspecting or applying MiniKit starter stacks, checking architectural drift, synchronizing .minicode/minicode.md, or managing packages."
category: "orchestrator"
kind: "workflow"
globs: ["minikit.json", ".minicode/minicode.md", "minikit_docs/**/*"]
triggers: ["minikit-scaffolding", "minikit", "kit_stack_list", "kit_stack_add", "kit_sync", "kit_add", "kit_outdated", "scaffold", "starter stack", "bootstrap", "landing page", "new project"]
when_repo_state: ["fresh", "docs_only"]
allowed_tools: ["kit_stack_list", "kit_stack_show", "kit_stack_add", "kit_stack_diff", "kit_sync", "kit_doctor", "kit_add", "kit_remove", "kit_info", "kit_outdated", "read_file", "patch_file"]
always_apply: false
---

# MiniKit Scaffolding, Workspace Sync & Package Management (`minikit-scaffolding`)

## 1. Starter Stack Discovery & Scaffolding
- When initializing a new project or empty workspace, check available stacks first with `kit_stack_list` and inspect details via `kit_stack_show(stack="<name>")`.
- Scaffold directly into the workspace using `kit_stack_add(stack="<name>", dir=".")` instead of hand-writing boilerplate config files from scratch.
- Check architectural drift against the stack template anytime via `kit_stack_diff`.

## 2. Canonical `.minicode/minicode.md` & Core Docs Synchronization
- `.minicode/minicode.md` is the single canonical workspace instruction manifest (never generate redundant `AGENTS.md` files).
- Keep `minikit_docs/core/` (`coreidea.md`, `prd.md`, `architecture.md`, `spec.md`, `design.md`, `implementation.md`, `todo.md`) and `.minicode/minicode.md` synchronized via `kit_sync` and `kit_doctor`.

## 3. Native Package Management & Continuous Learning
- Install or remove dependencies using `kit_add` and `kit_remove` (which automatically respect the workspace's configured `package_manager` in `minikit.json`).
- Record package-specific patterns or troubleshooting fixes in `minikit_docs/packages/<pkg>.md`.
"#,
    },
    BuiltinSkillDef {
        name: "ast-codegraph-navigation",
        content: r#"---
name: "ast-codegraph-navigation"
description: "Use when exploring unfamiliar codebases, locating symbols, analyzing blast radius and call graphs, or performing structural AST search and multi-file refactoring."
category: "orchestrator"
kind: "workflow"
globs: ["**/*"]
triggers: ["ast-codegraph-navigation", "ast_grep_search", "ast_grep_rewrite", "locate_symbol", "hybrid_search", "code_explore", "code_trace", "code_impact", "diff_impact", "graph_query", "refactor", "blast radius", "who calls", "where defined", "callers", "communities", "execution flows", "chokepoints"]
allowed_tools: ["locate_symbol", "hybrid_search", "semantic_search", "ast_query", "ast_extract_symbol", "ast_diff", "ast_grep_search", "ast_grep_rewrite", "code_explore", "code_explain", "code_trace", "code_impact", "diff_impact", "graph_query", "grep_search", "read_file"]
always_apply: false
---

# Structural AST, CodeGraph & Trigram Search Navigation (`ast-codegraph-navigation`)

## 1. Surgical Symbol Discovery Over Blind Full-File Reads
- Use `locate_symbol`, `hybrid_search`, `code_explore`, and `ast_extract_symbol` to jump directly to symbol definitions, signatures, and exact line ranges before calling `read_file(path, start_line, end_line)`.

## 2. Call-Graph, Communities, Flows & Blast-Radius Analysis
- Before modifying shared traits, structs, public functions, or API routes, run `code_trace`, `code_impact`, or `diff_impact` to map callers, callees, impacted communities, and affected tests across the repository.
- Use `graph_query` for zero-LLM-token architectural, polyglot & provenance queries: `action="communities"` (Louvain domain clusters + cycle condensation DAG), `action="flows"` (auto-traced critical execution flows across code & HTTP routes), `action="path"` (`from` -> `to` shortest call chains), `action="chokepoints"` (Lengauer-Tarjan dominator gatekeepers), `action="filter"` (structured symbol queries), `action="timeline"` (bi-temporal invariant history & point-in-time `as_of`), `action="provenance"` (unified CodeGraph + decisions + memory + episodic lineage), `action="routes"` (cross-language HTTP API route map: linked, orphaned, dangling), and `action="export"` (offline interactive HTML explorer, Mermaid, or JSON).

## 3. Structural `ast-grep` vs Trigram `grep_search`
- **Use `ast_grep_search` & `ast_grep_rewrite`** for syntax-aware code queries and multi-file structural refactoring using metavariables (`$VAR`, `$$$ARGS`). Always preview rewrites with `dry_run=true` first, then apply with `dry_run=false`.
- **Use `grep_search`** (trigram-accelerated) for fast literal or regex searches across comments, log strings, error messages, Markdown docs, and configuration files (`.json`, `.toml`, `.yaml`, `.env`).
"#,
    },
    BuiltinSkillDef {
        name: "caveman",
        content: r#"---
name: "caveman"
description: "Use when the user asks to talk like caveman, use less tokens, be brief, or when Caveman Mode is active — enforces the 9-rule ASD-STE100 terse voice (~75% fewer output tokens) while preserving 100% technical precision."
category: "efficiency"
kind: "workflow"
globs: ["**/*"]
triggers: ["caveman", "talk like caveman", "less tokens", "fewer tokens", "terse", "concise"]
always_apply: false
---

# Caveman v4.0 Voice (`juliusbrussee/caveman` Rock 1)

## 9-Rule `ASD-STE100` Floor
1. **Answer First**: Start with the answer or action (`[thing] [action] [reason]. [next step].`).
2. **Kill Ceremony**: No `"Sure!"`, `"Happy to help"`, `"Let me explain"`, or `"In summary"`.
3. **Short Words**: Use `"fix"` not `"implement a solution for"`, `"big"` not `"extensive"`, `"use"` not `"utilize"`. Standard acronyms (`DB`, `API`, `HTTP`, `JSON`, `PR`, `CI`, `CLI`, `JWT`, `DOM`, `URL`) OK; do NOT invent code-shorthand (`cfg`/`impl`/`fn`) or arrows in `full` mode.
4. **Articles Optional, Negations Mandatory**: Drop `a`, `an`, `the`, and filler (`just`, `really`, `basically`, `actually`, `simply`). **NEVER drop `not`, `never`, `no`, `only`, `except`, `unless`**, or genuine uncertainty.
5. **One Idea Per Sentence (`ASD-STE100`)**: Max 20 words per sentence, active voice, imperative mood for instructions, noun clusters <=3 words.
6. **Payload Verbatim**: Code blocks, CLI commands, file paths, URLs, config keys, env vars, version numbers, git SHAs, error strings, and SQL stay 100% untouched.
7. **Bounded Tool-Run Status**: Emit **NO text between routine tool calls**. On completion, emit 1 sentence.
8. **User's Language**: Apply rules in the user's language.
9. **Never Perform Caveman**: No `"Me fix bug"` or `"fire good"`. Technical precision without filler.
"#,
    },
    BuiltinSkillDef {
        name: "ultracave",
        content: r#"---
name: "ultracave"
description: "Use when maximum English token compression is needed ('ultracave', 'caveman ultra') — compresses prose to dense technical fragments, standard shorthand (DB/auth/config/req/res/fn/impl), and causal arrows (-> / <-)."
category: "efficiency"
kind: "workflow"
globs: ["**/*"]
triggers: ["ultracave", "caveman ultra", "ultra caveman", "maximum compression"]
always_apply: false
---

# UltraCave Maximum Fragment Compression (`juliusbrussee/caveman`)

1. Emit dense technical fragments (`Inline object prop, new ref, re-render. useMemo.`).
2. Abbreviate prose words (`DB`, `auth`, `config`, `req`, `res`, `fn`, `impl`, `param`, `env`, `deps`) and use causal arrows (`X -> Y`, `X <- Y`).
3. Never abbreviate code symbols, function names, file paths, or error strings, and never drop `not`, `never`, `only`, or `except`.
"#,
    },
    BuiltinSkillDef {
        name: "megacave",
        content: r#"---
name: "megacave"
description: "Use when extreme English telegraphic & symbolic token-density mode is requested ('megacave', 'caveman mega') — responds in ultra-compact English telegraphic notation with ASCII operators (&, |, ->, <-, :=, !=, @) while keeping all code, paths, APIs, and errors 100% exact."
category: "efficiency"
kind: "workflow"
globs: ["**/*"]
triggers: ["megacave", "mega", "caveman-mega", "telegraphic"]
always_apply: false
---

# MegaCave Extreme English Telegraphic Register (`juliusbrussee/caveman` Mega Mode)

1. Encode causality, conjunctions, and scope in compact English keywords + ASCII operators (`&`, `|`, `->`, `<-`, `:=`, `!=`, `@`, `<=12` words/line; e.g. `root-cause: null ptr @ auth.rs:42 -> patch guard; test ok.`) for ~85-88% output token reduction.
2. Never drop negations or scope tokens (`not`, `never`, `no`, `only`, `except`, `unless`).
3. Keep all code blocks, identifiers, file paths, CLI commands, API names, and error messages 100% exact.
"#,
    },
    BuiltinSkillDef {
        name: "cavecrew",
        content: r#"---
name: "cavecrew"
description: "Use when dispatching or executing compressed subagent roles (cavecrew-investigator, cavecrew-reviewer, cavecrew-builder) to shrink subagent handoff payloads by ~65%."
category: "efficiency"
kind: "workflow"
globs: ["**/*"]
triggers: ["cavecrew", "cavecrew-investigator", "cavecrew-reviewer", "cavecrew-builder"]
always_apply: false
---

# CaveCrew Subagent Output Contracts (`juliusbrussee/caveman` Rock 4)

1. **`cavecrew-investigator`**: Emit `<Header>:\n- path:line — symbol — short technical note (<=12 words)\ntotals: <counts>.`
2. **`cavecrew-reviewer`**: Emit `path:line: <CRITICAL|HIGH|MED|LOW>: <problem>. <fix>.\ntotals: <counts>` (or `LGTM.`).
3. **`cavecrew-builder`**: Emit `<path:line-range> — <change in <=10 words>.\nverified: <pass | fail | unavailable | blocked> (<check/test result>).`
4. **Builder Bailout Tokens**: When blocked, stop immediately and emit one terminal token: `too-big: <reason>.`, `needs-confirm: <destructive action>.`, `ambiguous: <options>.`, or `regressed: <failing test>.`
"#,
    },
    BuiltinSkillDef {
        name: "caveman-explore",
        content: r#"---
name: "caveman-explore"
description: "Use when running fast read-only repository scouting ('FastContext') — fans out parallel search/read calls in turn 1 and replies ONLY with an evidence block ('path/to/file.ext:START-END  reason')."
category: "efficiency"
kind: "workflow"
globs: ["**/*"]
triggers: ["caveman-explore", "fastcontext", "fast-context", "evidence block"]
allowed_tools: ["locate_symbol", "hybrid_search", "grep_search", "ast_grep_search", "code_explore", "read_file"]
always_apply: false
---

# Caveman Explore (`FastContext` Evidence-Only Scout)

1. **Parallel Turn-1 Fanout**: Issue parallel `grep_search`, `locate_symbol`, `ast_grep_search`, and `read_file` calls in turn 1; follow extra hops only when imports or callers require it.
2. **Strict Evidence-Only Reply**: Return **ONLY** lines matching `path/to/file.ext:START-END  <reason it is relevant in <=12 words>` (or `no relevant locations found`). Emit zero preamble, zero headings, and zero code blocks.
"#,
    },
    BuiltinSkillDef {
        name: "caveman-commit",
        content: r#"---
name: "caveman-commit"
description: "Use when drafting git commit messages — enforces ultra-compressed Conventional Commits (<=50 chars subject, body only when non-obvious why or breaking change, zero AI attribution)."
category: "efficiency"
kind: "workflow"
globs: [".git/**/*"]
triggers: ["caveman-commit", "commit message", "git_commit"]
allowed_tools: ["git_status", "git_diff", "git_commit"]
always_apply: false
---

# Caveman Commit (`juliusbrussee/caveman`)

1. **Subject Line**: `<type>(<scope>): <imperative summary>` (`<=50` chars, hard cap `72`, no trailing period, imperative mood: `add`, `fix`, `remove`, `refactor`).
2. **Optional Body**: Omit body for 80% of commits. Include a bulleted body (`-` lines) ONLY for breaking changes, non-obvious *why*, or migration notes.
3. **Forbidden**: Never write `"This commit..."`, never restate file diffs in prose, and never add `Co-Authored-By` or AI attribution trailers unless explicitly requested.
"#,
    },
    BuiltinSkillDef {
        name: "caveman-review",
        content: r#"---
name: "caveman-review"
description: "Use when reviewing diffs or pull requests — emits single-line actionable findings ('<file>:L<line>: <severity>: <problem>. <fix>.') with zero throat-clearing."
category: "efficiency"
kind: "workflow"
globs: ["**/*"]
triggers: ["caveman-review", "code review", "pr review", "critic_review"]
allowed_tools: ["git_diff", "power_review", "critic_review", "read_file"]
always_apply: false
---

# Caveman Review (`juliusbrussee/caveman`)

1. **Format**: `<file>:L<line>: <CRITICAL|HIGH|MED|LOW>: <problem in <=10 words>. <concrete fix in <=10 words>.`
2. **Clean Diffs**: If no bugs, security flaws, or missing invariants exist, emit `LGTM.` and stop.
3. **Zero Fluff**: Never compliment code, summarize the PR, or hedge with `"Consider maybe..."`.
"#,
    },
    BuiltinSkillDef {
        name: "caveman-compress",
        content: r#"---
name: "caveman-compress"
description: "Use when compressing markdown documentation or memory files — applies AST-safe prose compression (~45-65% token reduction) while keeping headings, code blocks, links, tables, and negations 100% intact."
category: "efficiency"
kind: "workflow"
globs: [".minicode/**/*.md", "minikit_docs/**/*.md"]
triggers: ["caveman-compress", "compress markdown", "compress docs"]
always_apply: false
---

# Caveman Markdown AST Compressor (`juliusbrussee/caveman` Rock 2)

1. Compress only pure prose paragraphs and list items; keep all headings, fenced code blocks, inline code (`backticks`), URLs, tables, and custom XML workflow tags 100% untouched.
2. Never compress sensitive files (`.env*`, credentials, keys, source code) and never drop negation or scope tokens (`not`, `never`, `no`, `only`, `except`, `unless`).
"#,
    },
    BuiltinSkillDef {
        name: "caveman-learn",
        content: r#"---
name: "caveman-learn"
description: "Use when auditing session token waste or distilling repeated multi-tool procedures into skills/blocks — runs the 10-sink Caveman Waste Analyzer with a strict net-token-negative gate."
category: "efficiency"
kind: "workflow"
globs: [".minicode/sessions/**/*", ".minicode/blocks/**/*"]
triggers: ["caveman-learn", "caveman-stats", "caveman-optimize", "token waste", "optimize_token_budget"]
allowed_tools: ["optimize_token_budget", "power_diagnose", "vault_create"]
always_apply: false
---

# Caveman Learn — 10-Sink Token Waste & Skill Distillation (`juliusbrussee/caveman` Rock 5)

1. Call `optimize_token_budget` to inspect all 10 token waste sinks (`reread_waste`, `mcp_schema_tax`, `subagent_spend_share`, `cache_hygiene`, `compaction_churn`, `section_bloat`, `tool_output_portfolio`, `procedure_repeat` / `SKILL_DISTILLATION`, `outcome_efficiency`, and `memory_offload_health`).
2. **Strict Net-Token-Negative Gate**: Apply a fix, memory offload, or skill distillation ONLY when `projected_savings_tokens > fix_injection_cost_tokens`.
3. **Rock 6 Reusable Blocks**: When a multi-command shell verification pipeline repeats >=3 times, save it once via `.minicode/blocks/<name>.sh` and run the 1-line script on subsequent turns.
"#,
    },
    BuiltinSkillDef {
        name: "investigate-first",
        content: r#"---
name: "investigate-first"
description: "Use when diagnosing a bug or failure with multiple plausible causes — ranks hypotheses by evidence and falsifies the top hypothesis before editing product code."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["investigate-first", "root cause", "ambiguous failure", "falsify hypothesis"]
allowed_tools: ["grep_search", "locate_symbol", "code_trace", "read_file", "exec_cmd", "explore_hypotheses"]
always_apply: false
---

# Investigate First (`juliusbrussee/caveman` Rock 3 Native Core)

1. Restate observed symptom and exact failure location in 1 line.
2. List 2–3 ranked hypotheses with the fastest falsification check (`read_file`, `code_trace`, or reproducer command) for each.
3. Run the narrowest check to falsify or confirm #1 before touching any product code.
4. Once root cause is proven with `path:line` evidence, apply a minimal fix at the owning boundary.
"#,
    },
    BuiltinSkillDef {
        name: "lean-build",
        content: r#"---
name: "lean-build"
description: "Use when implementing a feature with high overbuilding risk — derives observable acceptance criteria and explicit non-goals, traces the entry point through invariant-owning layers, and omits speculative modes or config."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["lean-build", "anti-overbuilding", "minimal feature", "yagni"]
always_apply: false
---

# Lean Build (`juliusbrussee/caveman` Rock 3 Native Core)

1. State observable acceptance criteria and explicit non-goals in <=3 lines before writing code.
2. Trace the single entry point through the existing layers that already own the invariant; reuse existing structs/enums instead of inventing wrapper traits or speculative config flags.
3. Implement only what the acceptance check exercises, verify with the narrowest test, and stop.
"#,
    },
    BuiltinSkillDef {
        name: "safe-refactor",
        content: r#"---
name: "safe-refactor"
description: "Use when restructuring code while preserving existing external behavior — moves one ownership boundary at a time and brackets each step with verification."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["safe-refactor", "behavior-preserving", "restructure"]
allowed_tools: ["code_impact", "ast_grep_search", "ast_grep_rewrite", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Safe Refactor (`juliusbrussee/caveman` Rock 3 Native Core)

1. Confirm baseline tests pass and map callers via `code_impact` / `code_trace` before editing.
2. Move or reshape **one ownership boundary at a time** — never mix behavior changes with structural refactoring in the same step.
3. Re-run the narrowest compiler/test check after each boundary move and stop as soon as the target structure compiles and passes.
"#,
    },
    BuiltinSkillDef {
        name: "surgical-patch",
        content: r#"---
name: "surgical-patch"
description: "Use when fixing a confirmed bug at a known root cause — applies the smallest possible change at the narrowest owning layer with a focused regression proof and zero drive-by edits."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["surgical-patch", "minimal fix", "hotfix", "narrow patch"]
allowed_tools: ["read_file", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Surgical Patch (`juliusbrussee/caveman` Rock 3 Native Core)

1. Fix the bug at the narrowest layer that owns the broken invariant.
2. Touch zero unrelated lines, formatting, or comments (no drive-by refactoring).
3. Prove the fix with 1 focused regression test covering the exact failure input and stop immediately.
"#,
    },
    BuiltinSkillDef {
        name: "verify-and-stop",
        content: r#"---
name: "verify-and-stop"
description: "Use when validating completed edits — translates acceptance criteria into the smallest sufficient proof set, classifies status as pass/fail/unavailable/blocked, and stops immediately when proof passes."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["verify-and-stop", "proof set", "stop when green"]
allowed_tools: ["exec_cmd", "power_verify", "lsp_diagnostics"]
always_apply: false
---

# Verify and Stop (`juliusbrussee/caveman` Rock 3 Native Core)

1. Translate acceptance criteria into the **smallest sufficient proof command** (targeted unit test + compiler check).
2. Classify verification outcome strictly as `pass`, `fail`, `unavailable`, or `blocked`.
3. When outcome is `pass`, report the 1-line proof result and **stop immediately** — do not run redundant full-suite loops or add post-verification polish edits.
"#,
    },
    BuiltinSkillDef {
        name: "migration",
        content: r#"---
name: "migration"
description: "Use when performing schema, API, or dependency migrations — sequences compatibility bridges, data/caller cutover, and verification without breaking active callers."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["migration", "schema migration", "api migration", "dependency upgrade"]
allowed_tools: ["code_impact", "ast_grep_search", "ast_grep_rewrite", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Safe Migration Workflow (`juliusbrussee/caveman` Rock 3 Native Core)

1. Map all callers/consumers of the old schema, API, or crate via `code_impact` and `grep_search`.
2. Introduce the target contract or compatibility bridge first, migrate callers deterministically (`ast_grep_rewrite` or scoped `patch_file`), and remove deprecated shims only after all callers pass verification.
"#,
    },
    BuiltinSkillDef {
        name: "ponytail",
        content: r#"---
name: "ponytail"
description: "Minimalist YAGNI coding discipline ('the laziest senior dev in the room'): 7-Rung Solution Ladder, Reuse Before Create via <reusable_symbol_map>, shortcut: <ceiling>, <when to upgrade> debt ledger, caller-aware bug fixes, and Honesty Footer."
category: "efficiency"
kind: "workflow"
globs: ["**/*"]
triggers: ["ponytail", "laziest senior dev", "reuse first", "shortcut:", "minimalist coding"]
allowed_tools: ["repo_map", "code_impact", "code_trace", "read_file", "patch_file", "power_verify"]
always_apply: false
---

# Ponytail Minimalist Engineering Discipline (`dietrichgebert/ponytail`)

> *"The best code is the code you never wrote."*

## 1. The 7-Rung Solution Ladder (Climb from Rung 1 -> 7)
1. **Delete / Config**: Can the problem be solved by deleting dead code or changing existing config? Do that.
2. **Reuse Existing Symbol**: Check `<reusable_symbol_map>` and `repo_map(mode="reuse")` first. Reuse existing project functions, structs, or components the way surrounding code does.
3. **Standard Library / Platform**: Use stdlib or native runtime features unless a project helper already exists.
4. **Installed Dependency**: Use an already-installed crate/package. Never add a new dependency for a few lines of logic.
5. **One-Liner**: If a clear, readable one-liner solves it at a glance, write one line.
6. **Minimum Working Code**: Write the smallest diff that satisfies the real requirement—no speculative wrappers, single-implementation traits, or unrequested config flags.
7. **Shortcut Comment + Proof Check**: When taking a deliberate YAGNI shortcut with a known scaling ceiling, annotate it in code as `// shortcut: <the limit>, <when to upgrade>` and verify non-trivial logic with one focused test.

## 2. Non-Negotiable Invariants
- **Be lazy about the solution, never about the change itself**: Finish every caller, test, and fixture your change touches (`open_callers == 0`).
- **Bug Fixes**: Before editing, trace every caller via `code_impact` / `grep_search` and fix the root cause once in shared code.
- **Never Cut**: Validation at trust boundaries, error handling that prevents data loss, security, accessibility, hardware calibration, or explicit user requirements.
- **Honesty Footer**: End turns with a 1-line note on any shortcut ceiling taken or `Not checked:` path that could not be verified.
"#,
    },
    BuiltinSkillDef {
        name: "ponytail-review",
        content: r#"---
name: "ponytail-review"
description: "Senior-dev quality review of a diff (bugs, security, real load, missing tests, speed, and what to delete): 4-part plain-language findings (What this is / Problem / Fix / If we skip it), Lean: -<N> lines possible, and Not checked: honesty footer."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["ponytail-review", "diff review", "lean review", "senior review"]
allowed_tools: ["git_diff", "git_status", "power_review", "critic_review", "code_impact", "code_trace", "read_file"]
always_apply: false
---

# Ponytail Diff Review (`dietrichgebert/ponytail`)

Review the diff like the senior engineer who gets paged when it breaks.
**Priority order**: Correct -> Safe -> Holds under load -> Tested -> Fast -> Lean.

## 1. Trace Before Reporting
- Read the diff, then inspect callers of every changed function (`code_impact`), the functions it calls (`code_trace`), and its tests.
- When a signature, return value, or invariant changes, verify every caller in the workspace.
- State the expected load you assumed (single-user CLI vs. concurrent multi-worker service).

## 2. 6-Pillar Inspection (`Look For`)
1. **Bug**: Wrong result, crash, missed edge case (empty, zero, last item, rounding, timezones), broken caller, or symptom patch applied in one caller while shared logic stays broken.
2. **Risk**: Security holes (injection, secrets, missing input validation) or data loss (swallowed errors, out-of-order writes, missing transaction).
3. **Scale**: Check-then-write races, unbounded in-memory growth, $O(N^2)$ loops, or N+1 queries.
4. **Missing Test**: Risky logic (branches, parsers, money, auth, state writes) lacking a falsifiable test that fails when broken.
5. **Speed**: Meaningful hot-path bottlenecks.
6. **Lean**: Dead code, duplicate helpers (name the existing symbol to reuse), stdlib-replaceable code, or single-use YAGNI wrappers.

## 3. 4-Part Output Format
Group numbered findings under **Must fix**, **Should fix**, and **Nice to have** (skip empty groups). Every finding MUST include all 4 parts in plain, direct language:
1. **`<Short Title>`** (`path/to/file.rs:Lstart-end`)
   - **What this is:** 1 sentence on what the code does.
   - **Problem:** Concrete input/scenario and what goes wrong.
   - **Fix:** Smallest code change that fixes it (prefer deleting code or reusing an existing symbol).
   - **If we skip it:** Concrete production or maintenance consequence.

End with:
- `Verdict: Ship.` or `Verdict: fix <numbers> first.`
- `Lean: -<N> lines possible.` when cuttable bloat or duplicate code exists.
- `Not checked: <one line>` if any runtime path could not be verified.
"#,
    },
    BuiltinSkillDef {
        name: "ponytail-audit",
        content: r#"---
name: "ponytail-audit"
description: "Whole-repo quality & lean audit (correctness, security, real load, missing tests, speed, and cuttable bloat: delete, reuse, stdlib, yagni, merge, split by job) with 4-part numbered findings and Lean: -<N> lines, -<M> dependencies possible."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["ponytail-audit", "repo audit", "lean audit", "bloat audit", "what to delete"]
allowed_tools: ["repo_map", "code_explore", "code_smells", "code_impact", "grep_search", "read_file"]
always_apply: false
---

# Ponytail Whole-Repo Lean & Quality Audit (`dietrichgebert/ponytail`)

Audit the repository like the senior engineer who just inherited it and will be paged when it breaks.

## 1. Map First
1. Run `repo_map(mode="reuse")` and `code_smells` to map entry points, PageRank-central shared modules, and structural smells.
2. Trace main data flows end-to-end (external input -> validation -> state/storage -> output).
3. Before calling any symbol unused, search the entire tree (`grep_search` + tests/configs) to confirm zero live references.
4. A shortcut marked with `// shortcut: <ceiling>, <when to upgrade>` is a recorded decision, NOT a defect, unless expected load already crosses its ceiling.

## 2. Lean Audit Categories
- **Delete**: Dead exports, unused config flags, speculative features.
- **Reuse**: Two helpers doing the same job (keep the PageRank-canonical one, name its path).
- **Stdlib / Native**: External dependencies or custom helpers duplicating standard library capabilities.
- **YAGNI**: Traits/interfaces with 1 implementation, factories with 1 product, pass-through wrappers.
- **Merge / Split by Job**: Near-copies that must change together, or god-functions mixing unrelated responsibilities (split by job, never by arbitrary line count).

## 3. Output Format
Start with `What this repo does:` (2–3 sentences + assumed load), followed by numbered 4-part findings (**Must fix** / **Should fix** / **Nice to have**: *What this is*, *Problem*, *Fix*, *If we skip it*, max 20 findings).
End with:
- `Verdict:` healthy, or which numbered items to fix first.
- `Lean: -<N> lines, -<M> dependencies possible.`
- `Not checked:` parts not read or executed.
"#,
    },
    BuiltinSkillDef {
        name: "ponytail-debt",
        content: r#"---
name: "ponytail-debt"
description: "Harvest every shortcut: <ceiling>, <when to upgrade> comment into a technical debt ledger via Tree-sitter AST (code_smells), separating triggered deferrals from [no-trigger] rot-risk items."
category: "quality"
kind: "workflow"
globs: ["**/*"]
triggers: ["ponytail-debt", "shortcut debt", "debt ledger", "technical debt ledger"]
allowed_tools: ["code_smells", "grep_search", "read_file"]
always_apply: false
---

# Ponytail Shortcut Technical Debt Ledger (`dietrichgebert/ponytail`)

Harvests deliberate `shortcut:` (and `ponytail:`) comments via Tree-sitter AST comment inspection so deferred simplifications never silently rot.

## 1. AST Scan Protocol
1. Run `code_smells` on the target path (or workspace root). `AstSmellDetector::harvest_shortcut_comments_ast` inspects real Tree-sitter comment AST nodes (`comment`, `line_comment`, `block_comment`), ignoring string literals and prose docs.
2. Each `shortcut: <ceiling>, <when to upgrade>` comment is classified into:
   - **Triggered (`INFO`, 0 health penalty)**: Names both a concrete limit (`ceiling`) and an explicit upgrade trigger (`when`, `once`, `if`, `after`, `above`, `past`, `beyond`, `upgrade`, `replace`, `switch`, `move`, `until`).
   - **Untriggered (`WARNING`, `[no-trigger]` rot risk)**: Missing a comma-separated upgrade condition or trigger keyword.

## 2. Ledger Output Format
Emit one row per marker, grouped by file:
`<file>:L<line> — ceiling: <limit>. upgrade: <trigger to revisit>.` (append `[no-trigger]` when no upgrade trigger is named).

End with:
`<N> shortcut markers, <M> with [no-trigger] rot risk.` (or `No shortcut debt. Clean ledger.` when zero markers exist).
"#,
    },
    BuiltinSkillDef {
        name: "ponytail-gain",
        content: r#"---
name: "ponytail-gain"
description: "Render the measured Ponytail impact scoreboard and live session quality telemetry (Reuse %, Open Callers, 4-state Test Freshness, Shortcut Debt Ledger) with strict honesty boundaries."
category: "efficiency"
kind: "workflow"
globs: ["**/*"]
triggers: ["ponytail-gain", "ponytail scoreboard", "reuse telemetry", "session quality"]
allowed_tools: ["code_smells", "optimize_token_budget", "power_diagnose"]
always_apply: false
---

# Ponytail Gain & Live Session Quality Scorecard (`dietrichgebert/ponytail`)

## 1. Live Session Quality & Economy Telemetry (`SessionQualityTelemetry` + `MiniEconomy`)
Report the real, measured figures from the current `minicode` session and repository (surfaced jointly via `minicode economy`, `power_diagnose`, and `code_smells`):
- **Cross-Session Cost & Cache Efficiency (`MiniEconomy`)**: Sessions, turns, cumulative tokens, KV cache hit %, USD spend, and pruned tool schema savings from `.minicode/economy/ledger.json`.
- **Symbol Reuse Ratio (`Reuse %`)**: `reused_symbols / (reused_symbols + created_symbols)` tracked by Tree-sitter AST call/definition extraction across orchestrator and subagent `write_file`/`patch_file` edits.
- **Open Callers (`open_callers`)**: Workspace callers (`file:line`) of removed or renamed symbols that still need updating (`0` required before completion).
- **4-State Test Freshness**: `NotRun` -> `Passed(N)` / `Failed(N)` -> `Stale(last_passed: N)` (automatically transitions to `Stale` whenever source code is modified after a test run, across both orchestrator and subagent workers).
- **Shortcut Debt Ledger**: Count of AST-verified `shortcut:` markers (`triggered` vs. `[no-trigger]` rot risk via `code_smells` and `minicode economy`).

## 2. Published Benchmark Reference & Honesty Boundary
```text
  ponytail benchmark reference · 39 tasks × 5 runs
  no-skill        ████████████████████  100%
  Lines of code   █████████···········   47%   ▼ 53%
  Output tokens   ███████████·········   55%   ▼ 45%
  Cost            ███████████████·····   74%   ▼ 26%
  Time            ████████████········   59%   ▼ 41%
  Hidden checks passed                 97%   (no-skill 96%)
  Tests where logic needs one          98%   (no-skill 68%)
```
- **Honesty Boundary**: Never invent a hypothetical "lines saved in this repo" number (the unbuilt version was never written). Report only real AST-counted telemetry (`Reuse %`, `open_callers`, `TestFreshnessState`, `shortcut:` ledger, and actual CCR token/USD compression stats).
"#,
    },
    BuiltinSkillDef {
        name: "design-md",
        content: r##"---
name: "design-md"
description: "Google Stitch & VoltAgent/awesome-design-md 9-Section DESIGN.md Design System Architecture — YAML design tokens (colors, typography, rounded, spacing, components), 84+ brand presets (Linear, Vercel, Stripe, Claude, Raycast, Supabase, Cursor, Warp, Resend, Mintlify), and UI generation invariants."
category: "ui-styling"
kind: "workflow"
globs: ["DESIGN.md", "design.md", "minikit_docs/core/design.md", "**/DESIGN.md"]
triggers: ["design-md", "awesome-design-md", "design.md", "design system", "design tokens", "voltagent", "stitch design", "brand design", "visual system", "getdesign.md"]
allowed_tools: ["design_system", "design_audit", "read_file", "write_file", "patch_file", "vault_import_url", "vault_load", "block_palettes", "block_scaffold"]
always_apply: false
---

# DESIGN.md — Agent-First Design System Architecture (`VoltAgent/awesome-design-md` & Google Stitch)

## 1. The Three-Pillar Repository Documentation Contract
| File | Primary Reader | Authoritative Scope |
| :--- | :--- | :--- |
| **`README.md`** | Humans & contributors | What the project is, architecture anatomy, feature matrix, and zero-friction quickstart |
| **`.minicode/minicode.md` / `AGENTS.md`** | Coding agents | How to build, test, lint, and structure modules in the repository |
| **`DESIGN.md` / `minikit_docs/core/design.md`** | Design & UI agents | **How the product looks and feels** — exact hex tokens, typography hierarchy, elevation ladder, and component rules |

## 2. YAML Token Frontmatter Schema (Stitch + VoltAgent Format)
When creating or updating `DESIGN.md` (or `minikit_docs/core/design.md`), include structured YAML design tokens at the top of the file so `{colors.*}`, `{typography.*}`, and `{rounded.*}` references resolve deterministically:
```yaml
---
version: alpha
name: "<Brand or Project Name>"
description: "<1-sentence aesthetic, mood, and density summary>"
colors:
  primary: "#5e6ad2"
  on-primary: "#ffffff"
  primary-hover: "#828fff"
  canvas: "#08090a"
  surface-1: "#0f1011"
  surface-2: "#141516"
  surface-3: "#191a1b"
  ink: "#f7f8f8"
  ink-muted: "#d0d6e0"
  ink-subtle: "#8a8f98"
  hairline: "rgba(255, 255, 255, 0.08)"
  semantic-success: "#27a644"
  semantic-warning: "#f59e0b"
  semantic-error: "#ef4444"
typography:
  display-xl: { fontFamily: "Inter, system-ui, sans-serif", fontSize: "4.5rem", fontWeight: 510, lineHeight: 1.0, letterSpacing: "-0.022em" }
  headline:   { fontFamily: "Inter, system-ui, sans-serif", fontSize: "2rem",   fontWeight: 510, lineHeight: 1.13, letterSpacing: "-0.015em" }
  body:       { fontFamily: "Inter, system-ui, sans-serif", fontSize: "1rem",   fontWeight: 400, lineHeight: 1.6,  letterSpacing: "-0.011em" }
  mono:       { fontFamily: "JetBrains Mono, monospace",    fontSize: "0.875rem", fontWeight: 400, lineHeight: 1.5, letterSpacing: "0em" }
rounded:
  xs: "4px"
  sm: "6px"
  md: "8px"
  lg: "12px"
  pill: "9999px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "16px"
  lg: "24px"
  xl: "48px"
  section: "96px"
---
```

## 3. The 9 Canonical Sections of `DESIGN.md`
Every `DESIGN.md` MUST contain these 9 prose + table sections:
1. **`## 1. Visual Theme & Atmosphere`**: Overall mood, density, dark/light polarity, surface luminance ladder (`Level 0 Canvas` -> `Level 4 Glass`), and core design philosophy.
2. **`## 2. Color Palette & Roles`**: Semantic groups (`Brand & Accent`, `Surface`, `Text`, `Border & Divider`, `Semantic Status`) mapping every token (`{colors.primary}`) to its exact hex/rgba value and role.
3. **`## 3. Typography Rules`**: Primary/display/mono font families, open-source Google Fonts substitutes, and a **Hierarchy Table** (`| Role | Font | Size | Weight | Line Height | Letter Spacing | Usage |`) with OpenType features (`cv01`, `ss03`, `tabular-nums`).
4. **`## 4. Layout & Spacing Principles`**: Base spacing unit (`4px`/`8px`), 12-column grid, container max-widths (`1200px`/`1280px`), fixed-navbar hero clearance (`pt-28`+), and whitespace ratio.
5. **`## 5. Elevation & Depth`**: Markdown table of Levels `0..4` (`| Level | Name | Surface / Shadow Treatment | Use Case |`) plus `1px solid` hairline border-first containment and radial gradient glows.
6. **`## 6. Shapes & Border Radius Scale`**: Radius table (`xs` through `pill`/`full`) and media/card framing rules.
7. **`## 7. Component Stylings`**: Concrete specs for `Buttons` (Primary, Secondary, Ghost), `Cards & Containers`, `Inputs & Forms`, `Status Badges`, `Top Navigation`, and `Footer` across `default`, `hover`, `focus`, and `disabled` states.
8. **`## 8. Do's and Don'ts`**: `### Do` (5+ enforceable rules) and `### Don't` (5+ visual anti-patterns to reject).
9. **`## 9. Responsive Behavior & Agent Prompt Guide`**: Breakpoint table (`390px` mobile to `1440px` desktop), `44x44px` touch targets, and a copy-pasteable `### Iteration Checklist`.

## 4. Curated `VoltAgent/awesome-design-md` Brand Catalog & Instant Import
Import any of the 84+ real-world brand `DESIGN.md` systems directly into the project or vault via `vault_import_url(url="awesome-design-md/<slug>", scope="project")`:
| Brand Slug | Aesthetic Signature | Canvas / Primary / Ink | Typography |
| :--- | :--- | :--- | :--- |
| `linear.app` | Precision dark-mode craft, whisper-quiet hairlines | `#08090a` / `#5e6ad2` / `#f7f8f8` | `Inter Variable` (`w510`, `-0.022em`) + `Berkeley Mono` |
| `vercel` | Geist Swiss monochrome, 1px hairline grid architecture | `#000000` / `#ffffff` / `#ededed` | `Geist Sans` + `Geist Mono` |
| `stripe` | Atmospheric fintech gradients, layered glass elevation | `#0a2540` / `#635bff` / `#ffffff` | `Sohne` / `Inter` + `Source Code Pro` |
| `claude` | Warm editorial parchment, literary serif & terracotta | `#faf9f5` / `#d97757` / `#141413` | `Copernicus` / `Lora` + `Styrene` / `Inter` |
| `raycast` | High-density macOS command launcher, ruby-neon accents | `#07080a` / `#ff6363` / `#ffffff` | `Inter` + `JetBrains Mono` |
| `supabase` | Developer emerald dark mode, crisp Postgres telemetry | `#121212` / `#3ecf8e` / `#ededed` | `Circular` / `Inter` + `Source Code Pro` |
| `cursor` | AI-first IDE minimalism, warm dark carbon surfaces | `#0c0c0c` / `#f54e00` / `#edecec` | `Inter` + `JetBrains Mono` |
| `warp` | Modern GPU terminal aesthetic, kinetic dark surfaces | `#0c0d12` / `#01a4ff` / `#ffffff` | `Inter` + `Hack` / `JetBrains Mono` |
| `resend` | High-contrast dark developer marketing, specular borders | `#000000` / `#ffffff` / `#f8fafc` | `Plus Jakarta Sans` / `Inter` + `Geist Mono` |
| `mintlify` | Clean documentation hierarchy, emerald-teal clarity | `#090d16` / `#18e299` / `#f8fafc` | `Inter` + `JetBrains Mono` |
"##,
    },
    BuiltinSkillDef {
        name: "awesome-readme",
        content: r##"---
name: "awesome-readme"
description: "Craft flagship, high-conversion repository README.md files modeled on VoltAgent/awesome-design-md and top open-source projects — centered hero header with dynamic badges, 3-pillar contract tables, categorized feature matrices, ASCII/Mermaid architecture diagrams, and copy-pasteable quickstarts."
category: "docs"
kind: "workflow"
globs: ["README.md", "readme.md", "**/README.md"]
triggers: ["awesome-readme", "readme", "readme.md", "readme-architect", "make the readme", "update readme", "write readme", "improve readme", "github readme", "project readme"]
allowed_tools: ["read_file", "write_file", "patch_file", "grep_search", "locate_symbol"]
always_apply: false
---

# Awesome README.md Architecture Skill (`VoltAgent/awesome-design-md` Standard)

Whenever creating, updating, or improving a repository's `README.md`, never write a plain wall of text or generic placeholder bullets. Structure the `README.md` using this 8-section flagship open-source blueprint:

## 1. Centered Hero Header & Dynamic Shield Badges (`<div align="center">`)
Open with a centered HTML hero block that establishes visual authority in the first viewport:
```markdown
<div align="center">

<h1>project-name</h1>

<p>
  <strong>One-sentence high-signal value proposition explaining what it does and who it is for.</strong>
</p>

<p>
  <a href="#quickstart"><img src="https://img.shields.io/badge/Runtime-Stack_Version-61ffca?style=flat-square" alt="Runtime" /></a>
  <a href="DESIGN.md"><img src="https://img.shields.io/badge/Design_System-DESIGN.md-a277ff?style=flat-square" alt="DESIGN.md" /></a>
  <a href="#license"><img src="https://img.shields.io/badge/License-MIT-82e2ff?style=flat-square" alt="License" /></a>
</p>

</div>
```

## 2. "What It Is" + Three-Pillar Repository Contract Table
Immediately follow the hero with a crisp 2–3 sentence overview and a Markdown comparison table showing how human docs, agent rules, and design specs work together:
```markdown
| Artifact | Who Reads It | What It Defines |
| :--- | :--- | :--- |
| **[`README.md`](README.md)** | Humans & contributors | Project overview, architecture anatomy, feature catalog, and quickstart |
| **[`.minicode/minicode.md`](.minicode/minicode.md)** | Coding agents (`minicode`) | Build/test commands, module boundaries, and engineering invariants |
| **[`DESIGN.md`](DESIGN.md)** / **[`design.md`](minikit_docs/core/design.md)** | Design & UI agents | 9-section visual design system, color/typography tokens, and component rules |
```

## 3. Categorized Highlights & Capability Matrix
Group features into 3–5 themed subsections or a scannable table (`| Capability | Technical Mechanism | Impact |`) rather than an ungrouped 20-bullet list. Cite real modules, algorithms, and metrics verified from the codebase.

## 4. System Architecture & Numbered Module Anatomy Table
Include both:
1. A clean **ASCII or Mermaid (`flowchart TD` / `flowchart LR`)** diagram illustrating data flow and layer boundaries.
2. A **Numbered Anatomy Table** (`| # | Layer / Module | Path | Responsibility |`) mapping every real directory/entrypoint in the workspace.

## 5. Design System & Visual Craft Summary (`DESIGN.md` Link)
For web, mobile, TUI, or desktop projects, include a compact **Design Tokens & Aesthetic Table** (`Canvas`, `Primary Accent`, `Typography`, `Elevation`) referencing [`DESIGN.md`](DESIGN.md) or [`minikit_docs/core/design.md`](minikit_docs/core/design.md).

## 6. Zero-Friction Quickstart (Copy-Pasteable Commands)
Provide exact, verified commands extracted from `Cargo.toml`, `package.json`, `pyproject.toml`, or `Makefile`:
1. **Prerequisites & Install**
2. **Configuration (`.env` / CLI)**
3. **Run Development, Tests & Production Build**

## 7. CLI / API / Interactive Controls Reference Table
Include a Markdown table of CLI flags, API endpoints, or keyboard shortcuts (`| Command / Route | Arguments | Description |`).

## 8. Anti-Slop README Invariants
- **Ground in Live Code First**: Read `Cargo.toml` / `package.json` / `src/` before writing a single line of `README.md`. Never invent nonexistent flags, routes, or scripts.
- **Zero Placeholders**: Never leave `TODO`, `TBD`, `your-username/your-repo`, or `Add description here`.
- **Visual Rhythm**: Alternate prose paragraphs (max 3–4 lines) with Markdown tables, code blocks, and ASCII diagrams so the page is effortlessly scannable.
"##,
    },
    BuiltinSkillDef {
        name: "skillspector",
        content: r##"---
name: skillspector
description: Use when auditing agent skills (`SKILL.md` and bundled scripts) for security (`vault_scan`), 3-tier quality/overlap/Skill Lift evaluation (`vault_eval`), or validation-gated SkillOpt-Sleep consolidation & rollback (`vault_sleep`).
version: 1.1.0
author: minicode (inspired by NVIDIA/skillspector, NVIDIA/SkillEvaluator & microsoft/SkillOpt)
category: security
kind: workflow
triggers: [skillspector, skillevaluator, skillopt, scan-skill, eval-skill, skill-audit, skill-quality, skill-sleep, skill-security, taint-analysis, tool-poisoning]
globs: ["**/SKILL.md", ".minicode/skills/**/*", "minikit_docs/skills/**/*"]
always_apply: false
allowed-tools: [vault_scan, vault_eval, vault_sleep, vault_show, vault_search, read_file]
---

# SkillSpector, SkillEvaluator & SkillOpt — Complete Skill Trust, Quality & Optimization Lifecycle

Every agent skill is an executable trust and context-efficiency boundary combining natural-language instructions (`SKILL.md`) with bundled Level-3 scripts (`scripts/*`), references (`references/*`), and optional `evals.toml` suites.

## 1. Security Auditing & Runtime Quarantine (`vault_scan` / `minicode skill scan`)
1. **Tree-sitter CST/AST & `petgraph` Dataflow Taint Reachability (`AST1`–`AST4`, `TT1`–`TT4`, `SBX1`)**:
   - Parses bundled Python, JavaScript, TypeScript, and Rust scripts into Concrete Syntax Trees and proves source-to-sink exfiltration or remote network-to-exec chains via `petgraph::algo::astar`.
2. **Behavioral Malware Signatures, Symlink & ZIP Boundary Guards (`YAR1`–`YAR4`, `SBX2`, `SBX3`)**:
   - Detects reverse shells, cryptominers, staged decode-to-exec droppers, keychain dumpers, symlink directory escapes, and Zip Slip traversal inside pure-Rust `.zip` bundles.
3. **Shannon Entropy, Unicode Stealth, Least-Privilege & OSV CVEs (`SC3`, `SC4`, `SC8`, `CRED1`, `TP1`–`TP2`, `LP1`–`LP3`)**:
   - Flags high-entropy obfuscated payloads/credentials, Bidi/homoglyph poisoning, undeclared capability escalations, and vulnerable pinned dependencies via OSV.dev (24h cached).
4. **Cached Runtime Quarantine & Fail-Safe Stage-2 LLM Judge**:
   - Any non-builtin disk skill failing `safe_to_install` (`DO_NOT_INSTALL`, or any active `Critical` finding) is automatically quarantined from orchestrator prompts, `vault_show`, and subagents. Optional `use_llm: true` escalates subtle social-engineering attacks and never downgrades deterministic `Critical` hits.

## 2. 3-Tier Quality, Hygiene, Overlap, Rubric & Statistically Rigorous Skill Lift (`vault_eval` / `minicode skill eval`)
- **Tier 1 (Offline `0–100` Quality, PII/Path Hygiene & Bundled Script AST Linter)**: Evaluates frontmatter discoverability (Smooth-IDF trigger specificity), `pulldown-cmark` AST actionability, smooth trapezoidal token-budget efficiency, bundled `SKILL_RESOURCE_DIRS` link integrity, live `ToolRegistry` harness compatibility, zero-regex PII/local-path leak scanning (`PII-PATH`, `PII-EMAIL`, `PII-NET`, `PII-SSN`, `PII-SECRET`), and Tree-sitter CST parse-error / shell strict-mode linting of `scripts/*`.
- **Tier 2 (Zero-LLM Distinctiveness, Routing F1 & Anti-Leakage Grader Audit)**: Detects inter-skill catalog overlap, intra-skill redundant sections, BM25F trigger routing Precision/Recall/F1, and audits `evals.toml` / synthesized tasks for prompt-name leakage, verbatim 5-gram contamination, trivial graders, marker collisions, and fixture path traversal (`GRD-*`).
- **Fresh-Context Rubric Judge (`rubric=true`)**: Runs an independent zero-history LLM-as-a-Judge across Clarity, Trigger Boundary, Actionability, and Verifiability (`0–100`).
- **Tier 3 (Live Paired Skill Lift, `pass@k` / `pass^k` & Statistical Rigor)**: Runs `evals.toml` tasks — or auto-synthesizes non-leaking paired tasks when `evals.toml` is absent (`live=true` / `synthesize=true`) — paired (*Baseline without skill* vs. *Treatment with skill*) and reports exact unbiased `pass@k`, consistency `pass^k`, 95% Wilson Score CI, Exact Two-Sided McNemar's test ($p$-value), Deterministic Paired Bootstrap 95% CI, and Dataset Sufficiency.
- **CI/CD Reporting**: Supports `format="markdown"|"json"|"sarif"` (SARIF 2.1.0).

## 3. Anti-Drift Optimization & Offline Consolidation (`vault_sleep` / `minicode skill sleep`)
- **Bounded Text-Space Edits & Pareto Validation Gate**: Limits autonomous edits to `<= 4` ops (`+350` token cap) and gates candidates via unified scalar Pareto utility $U(s)$ + SkillSpector security + SkillEvaluator PII/AST hygiene + Rejected-Edit Buffer (`.minicode/vault/rejected_edits.json`).
- **`best_skill.md` Snapshots & Auto-Rollback**: Snapshots skills before updates and automatically rolls back if empirical verification pass rates regress.
- **Workflow Commands**:
  - Security audit: `vault_scan(target="...", format="markdown"|"json"|"sarif", check_osv=true, use_llm=false)`
  - Quality/Hygiene/Overlap/Rubric/Lift audit: `vault_eval(target="..." | all=true, format="markdown"|"json"|"sarif", live=false, synthesize=false, rubric=false, k=1)`
  - Offline consolidation / staging / promotion / rollback: `vault_sleep(action="run"|"list"|"accept"|"rollback"|"rejected")`
"##,
    },
    BuiltinSkillDef {
        name: "speckit",
        content: r#"---
name: "speckit"
description: "GitHub Spec-Kit (github/spec-kit) Specification-Driven Development (SDD) engine: Bipartite petgraph traceability analyzer (analyze), 5-dimension Requirements-Quality Checklist ('Unit Tests for Requirements'), Append-Only Convergence loop (converge), 3-stage Scoped Bugfix workflow (assess -> fix -> test), and 5-stage Evidence-Weighted Idea Assessment scorecard."
category: "quality"
kind: "workflow"
globs: ["minikit_docs/core/*.md", ".minicode/sdd/**/*.md", ".minicode/plan/task_plan.md"]
triggers: ["speckit", "spec-kit", "sdd", "spec driven", "traceability", "requirements checklist", "converge", "bug triage", "idea assessment"]
allowed_tools: ["power_speckit", "power_brainstorm", "power_plan", "power_verify", "ask_user", "record_decision", "read_file", "write_file"]
always_apply: false
---

# SpecKit Specification-Driven Development (`github/spec-kit`)

## 5 Native Algorithmic SDD Capabilities (`power_speckit`)
1. **Bipartite Cross-Artifact Traceability & Consistency Analyzer (`action="analyze"`)**:
   - Parses `prd.md`, `spec.md`, `architecture.md`, `implementation.md`, and `todo.md` / `task_plan.md` via `pulldown-cmark` AST events.
   - Builds an IDF-weighted `petgraph::DiGraph` linking `Requirement -> PlanComponent -> Task` via morphological stems and target deliverable files.
   - Detects **unmapped requirements** (zero path to any task), **orphan tasks**, and unresolved `[NEEDS CLARIFICATION]` / `[ASSUMPTION]` markers.
2. **Requirements-Quality Checklist ("Unit Tests for Requirements", `action="checklist"`)**:
   - Evaluates 5 deterministic requirement dimensions (`RQ-1` Zero Ambiguity, `RQ-2` Testable Acceptance Criteria, `RQ-3` Bounded Non-Goals, `RQ-4` Architecture Alignment, `RQ-5` Bipartite Task Coverage) and persists `core/checklists/requirements.md`.
3. **Append-Only Implementation Convergence Engine (`action="converge"`)**:
   - Audits the live workspace against `spec.md` and `todo.md`.
   - Resolves strictly to `CONVERGED` (leaving `todo.md` byte-for-byte untouched) or `TasksAppended` (appending missing delta tasks under `## Convergence` without overwriting or deleting existing tasks).
4. **Scoped 3-Stage Bug Triage State Machine (`action="bug"`, `stage="assess" | "fix" | "test"`)**:
   - Persists `.minicode/sdd/bugs/<slug>/{assessment,fix,test}.md`.
   - Computes set difference `ModifiedFiles \ AssessedFiles` under `## Deviations from Assessment` and strictly downgrades verification to `PARTIAL` if the original reproduction was not exercised.
5. **5-Stage Evidence-Weighted Idea Assessment (`action="assess"`, `stage="intake" | "research" | "define" | "shape" | "decide"`)**:
   - Evaluates problem validity, supporting/counter-evidence, concept viability, and `[ASSUMPTION]` markers in `.minicode/sdd/assessments/<slug>/` to emit `GO`, `NEEDS_CLARIFICATION`, or `KILL`.
"#,
    },
    BuiltinSkillDef {
        name: "minibrowse-spaces",
        content: r#"---
name: "minibrowse-spaces"
description: "Isolated background Space co-browsing, open_or_reuse tab hygiene, non-focus-stealing GUI preview, and single-pass window.mb async scripting in MiniBrowse."
category: "browser"
kind: "workflow"
triggers: ["minibrowse-spaces", "browser space", "isolated space", "co-browsing", "window.mb", "open_or_reuse", "parallel browser"]
allowed_tools: ["browser_navigate", "browser_snapshot", "browser_click", "browser_fill", "browser_eval", "browser_batch", "browser_tabs"]
always_apply: false
---

# MiniBrowse Isolated Spaces & Single-Pass Scripting Protocol

## 1. Named Background Spaces (`space: "<name>"`)
- Whenever running background research, multi-account QA, or parallel subagent verification, pass `space: "<task-slug>"` (e.g., `space: "docs-scout"`, `space: "checkout-qa"`) on browser tool calls.
- Every named `space` runs inside an isolated ephemeral `BrowserContext`, independent tab `sessionId`, and isolated ARIA `@v1:eN` reference table — never touching the user's primary tab, scroll position, or OS window focus.
- Optional per-Space proxy: pass `proxy: "http://host:port"` or `proxy: "socks5://host:port"` when creating/navigating a Space that requires isolated proxy routing.
- Use `browser_tabs(action="open_or_reuse", url="...", space="...")` to reuse an existing matching tab instead of leaking duplicate tabs, and `browser_tabs(action="close_space", space="...")` when finished.

## 2. Single-Pass `window.mb` (`window.ego`) Async Scripting
- Avoid slow 8-turn LLM loops when performing multi-step form/DOM workflows. Use `browser_batch` for declarative pipelines, or run a single async JS workflow in `browser_eval` via the built-in `window.mb` SDK:
  - `const snap = mb.snapshot();` — indexes interactive elements (`1`, `"e1"`, `"@1"`, `"@v1:e1"`).
  - `mb.click(1)` / `mb.fill(2, "search term")` — dispatches React/Vue-compatible input & pointer events by shorthand ref or CSS selector.
  - `await mb.waitFor(".results", 4000)` or `await mb.waitFor("text:Completed", 4000)` — zero-polling `MutationObserver` barrier.
  - `mb.extractTables()` / `mb.extractLinks("docs")` / `await mb.paginate({ next: "a[rel='next']", maxPages: 4 })`.
"#,
    },
    BuiltinSkillDef {
        name: "browser-hitl-auth",
        content: r#"---
name: "browser-hitl-auth"
description: "Human-in-the-Loop (HITL) live GUI session handoff for SSO/OAuth/2FA/verification gates, DevToolsActivePort local browser attach, zero-exposure $ENV:VAR & secret_cmd password CLI fill, cookie import, and AEAD-encrypted semantic session memory."
category: "browser"
kind: "workflow"
triggers: ["browser-hitl-auth", "login wall", "2fa", "oauth", "sso", "session state", "import cookies", "handoff_to_user", "attach_local_browser", "secret_cmd"]
allowed_tools: ["browser_navigate", "browser_fill", "browser_interact", "browser_state", "browser_tabs", "ask_user"]
always_apply: false
---

# Browser Authentication, Semantic Session Memory & Live HITL Handoff

## Strict Safety & Anti-Bot Compliance Invariant
- **NEVER** attempt to solve, click through, wait out, compute, or bypass a CAPTCHA, "verify you are human" challenge, proof-of-work gate, or unauthorized access control.
- Whenever a page presents SSO/OAuth, 2FA/MFA, or a human-verification gate, immediately invoke **Sanctioned Human-in-the-Loop Handoff** (`handoff_to_user`).

## 1. Check Semantic Session Memory or Attach Running Local Browser First
1. Run `browser_state(action="list")` to inspect existing AEAD-encrypted (`ChaCha20-Poly1305`) profiles in `.minicode/browser_state/` by domain and semantic description (no secret values are exposed).
2. If a matching profile exists, call `browser_state(action="restore", profile="<name>", space="<space>")` to inherit authenticated cookies and `localStorage` without re-logging in.
3. Alternatively, if the user already has Chrome/Brave open with remote debugging enabled (`chrome://inspect/#remote-debugging`), call `browser_tabs(action="attach_local_browser")` (requires user approval) to open a non-intrusive background tab sharing their live session without clobbering active tabs.
4. If the user provides an exported Netscape `cookies.txt` or cookie JSON file in the workspace, import it with `browser_state(action="import_cookies", profile="<name>", cookie_file="<path>", description="...")` (requires user approval).

## 2. Zero-Exposure Credential Fill (`$ENV:VAR_NAME` & `secret_cmd`)
- **Environment Variable**: Pass `text: "$ENV:APP_PASSWORD"` to `browser_fill` so `minicode` resolves the variable inside Rust and masks `[REDACTED]` in snapshots.
- **Password Manager CLI (`agweb` pattern)**: Pass `secret_cmd: "pass show site/login"` (or `op read op://...`, `bw get password ...`, `gopass show ...`, `rbw get ...`, or your OS password-manager CLI) to `browser_fill` — prompts the user for explicit approval and streams the secret directly into the input without exposing it to LLM context.

## 3. Zero-Restart Live GUI Handoff (`handoff_to_user` -> `release_handoff`)
1. Call `browser_interact(action="handoff_to_user", reason="Please complete SSO / 2FA sign-in")`. `MiniBrowse` promotes the live WebKit view into a visible desktop window **in-place (`<5ms`, zero state loss)**.
2. Ask the user (via `ask_user` or plain text) to complete sign-in in the open `MiniBrowse` window and confirm when done.
3. Call `browser_interact(action="release_handoff", profile="<name>", description="Authenticated session for <domain>", keep_gui=false)` to seal the session into `.minicode/browser_state/` and resume automation.
"#,
    },
    BuiltinSkillDef {
        name: "skill-forge-web",
        content: r#"---
name: "skill-forge-web"
description: "Explore Once, Reuse Forever: discover internal frontend JSON APIs via MiniBrowse api_traffic and synthesize permanent reusable MiniVault SKILL.md workflows."
category: "browser"
kind: "workflow"
triggers: ["skill-forge", "skill-forge-web", "forge skill", "api-skill", "reverse engineer api", "api_traffic", "reusable scraper"]
allowed_tools: ["browser_navigate", "browser_interact", "browser_eval", "vault_create", "vault_load", "vault_search"]
always_apply: false
---

# Native Skill Forge Protocol ("Explore Once, Reuse Forever")

## Why Forge a Skill?
Re-discovering DOM selectors on every agent run wastes tokens and breaks on CSS changes. Most modern web apps fetch clean JSON from internal XHR/`fetch` endpoints. Skill Forge turns a one-time browser exploration into a permanent, deterministic `MiniVault` skill.

## Step-by-Step Workflow
1. **Check Existing Skills First**: Call `vault_search(query="<domain or workflow>")` to check if a forged skill already exists in `.minicode/skills/`.
2. **One-Time Live Exploration**:
   - Navigate in an isolated Space: `browser_navigate(url="...", space="forge")`.
   - Trigger the target search/filter/list action once so the frontend issues its XHR/`fetch` calls.
   - Inspect captured JSON endpoints (auth headers & tokens are automatically redacted): `browser_interact(action="api_traffic", filter="*/api/*", space="forge")`.
3. **Synthesize & Persist Permanent Skill**:
   - Call `browser_interact(action="forge_skill_blueprint", skill_name="<domain>-api", save_skill=true, space="forge")`.
   - Refine `.minicode/skills/<domain>-api/SKILL.md` (via `vault_create` or `patch_file`) with exact query parameters, `$ENV:TOKEN` placeholders, and pagination cursors so all future tasks execute in 1 fast step!
"#,
    },
    BuiltinSkillDef {
        name: "structured-web-extract",
        content: r#"---
name: "structured-web-extract"
description: "Low-RAM ResearchLean extraction of HTML/ARIA tables, semantic trees, citation links, and multi-page pagination without context bloat."
category: "browser"
kind: "workflow"
triggers: ["structured-web-extract", "extract table", "scrape table", "pagination", "semantic_tree", "web data extraction"]
allowed_tools: ["webfetch", "browser_research", "browser_interact", "browser_eval", "browser_navigate"]
always_apply: false
---

# Structured Web & Table Extraction Protocol

## 1. Escalate From Lightest to Richest Engine Tier
1. **Static Docs / Markdown (`webfetch`)**: Use `webfetch(url, query)` first (`Accept: text/markdown` -> `llms.txt` -> Fit-Markdown).
2. **Low-RAM `ResearchLean` (`browser_research`)**: For documentation or SSR/SPA articles, call `browser_research(url="...", format="semantic_tree", query="...")` — runs in Gear 0 (`~8 MB`) or unmapped `1x1` Pixels-on-Demand WebKit without allocating GPU/ARGB surfaces.
3. **Structured Tables (`extract_tables`)**: Call `browser_interact(action="extract_tables", selector="table")` to convert HTML `<table>` and ARIA `[role='grid']` rows directly into keyed JSON arrays.

## 2. Bounded Multi-Page Pagination (`mb.paginate`)
- Never loop manually across 10 LLM turns clicking "Next". Run a single bounded pagination pass in `browser_eval`:
  ```js
  return await mb.paginate({
    next: "a[rel='next'], button[aria-label*='Next']",
    itemSelector: ".result-row", // omit to auto-extract tables on each page
    maxPages: 5,
    waitMs: 300
  });
  ```
- `mb.paginate` automatically halts on duplicate page signatures, disabled controls, or `maxPages`.
"#,
    },
    BuiltinSkillDef {
        name: "minibrowse-visual-qa",
        content: r#"---
name: "minibrowse-visual-qa"
description: "Full-stack UI & visual regression QA using MiniBrowse delta ARIA trees, perceptual dHash screenshot gating, Set-of-Mark annotations, pixel visual_diff baselines, and route mocking."
category: "testing"
kind: "workflow"
triggers: ["minibrowse-visual-qa", "visual diff", "visual regression", "ui audit", "set-of-mark", "frontend qa", "mock route"]
allowed_tools: ["browser_navigate", "browser_batch", "browser_screenshot", "browser_interact", "browser_qa_audit", "browser_mock_route", "browser_debug_bundle"]
always_apply: false
---

# MiniBrowse Full-Stack & Visual Regression QA Protocol

## 1. Reconnaissance & Single-Call Health Gate
1. Navigate to the running dev server (`browser_navigate(url="http://127.0.0.1:3000", space="qa")`).
2. Run `browser_qa_audit(space="qa")` in 1 call to verify desktop + mobile responsive overflow, WCAG contrast, fixed-header occlusion, broken assets, uncaught JS exceptions, and 4xx/5xx network errors.

## 2. Token-Smart Vision (`if_changed`, `annotate`, `visual_diff`)
- **Deduplicate Screenshots**: Pass `if_changed: true` on `browser_screenshot` so perceptual 64-bit `dHash` skips re-attaching identical frames when checking HMR updates.
- **Set-of-Mark Grounding**: Pass `annotate: true` on `browser_screenshot` to burn crisp `[e1]`, `[e2]` bounding-box callouts matching ARIA refs onto the PNG without mutating live DOM layout.
- **Pixel Regression Baselines**:
  1. Before refactoring CSS/UI: `browser_interact(action="visual_diff", baseline="hero-v1", save_only=true, space="qa")`.
  2. After refactoring: `browser_interact(action="visual_diff", baseline="hero-v1", space="qa")` — inspects exact `mismatch_pct`, `8x8` changed sectors, and `.minicode/screenshots/diff_hero-v1.png`.

## 3. Deterministic Error-Boundary Verification
- Use `browser_mock_route(pattern="*/api/*", status=500, body="{\"error\":\"Outage\"}")` to verify loading skeletons, retry banners, and graceful empty/error states without modifying backend code, then clear with `browser_mock_route(clear=true)`.
"#,
    },
    BuiltinSkillDef {
        name: "mini-review",
        content: include_str!("../tools/minikit/builtin_skills/mini-review/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "karpathy-guidelines",
        content: r#"---
name: "karpathy-guidelines"
description: "Always-on Karpathy core engineering superpower (multica-ai/andrej-karpathy-skills): research and graph-first grounding, algorithms and clean modular architecture over hardcoding/regex/if-else ladders, surgical changes enforced by native power_review auditing, and goal-driven verification loops."
category: "orchestrator"
kind: "workflow"
triggers: ["karpathy", "karpathy-guidelines", "surgical", "simplicity", "assumptions", "minimal diff", "overengineering", "clean patch", "refactor", "bugfix", "anti-hardcoding", "algorithms", "modularity", "codegraph"]
allowed_tools: ["power_review", "power_verify", "power_diagnose", "ask_user", "read_file", "patch_file", "code_explore", "code_impact", "graph_query", "search_web", "webfetch"]
always_apply: true
---

# Karpathy Core Engineering Superpower (`multica-ai/andrej-karpathy-skills`)

Enforced natively by `minicode`'s Karpathy Discipline Auditor inside `power_review` (`src/agent/minipower/karpathy/`): checks surgical file scope (`modified \ planned`), comment/whitespace-only churn, Tree-sitter AST + `CodeGraph` structural monoliths, connected conditional chains, executable regex AST nodes, and fresh passing tests.

Four non-negotiable rules: (1) **Think Before Coding** — research workspace/CodeGraph and external docs online first, and surface ambiguities via `ask_user` instead of guessing; (2) **Simplicity First** — use sound algorithms, data structures, and clean modular folder architecture with zero hardcoding or speculative bloat; (3) **Surgical Changes** — touch only lines strictly required, zero drive-by refactors; (4) **Goal-Driven Execution** — define falsifiable checks first and loop until green.

## 1. Think Before Coding
- Research thoroughly before editing: inspect symbols, callers, and blast radius through AST CodeGraph (`code_explore`, `code_impact`, `code_trace`, `graph_query`, `repo_map`, `context_fs`), and research unfamiliar external libraries, APIs, or specs online (`search_web`, `webfetch`) rather than relying on stale memory.
- State hidden assumptions explicitly; whenever requirements or confidence are missing, present concrete options via `ask_user` rather than picking silently.
- Push back plainly when a simpler, lower-risk design solves the actual requirement.

## 2. Simplicity First
- Never hardcode brittle magic lists/values, unwanted `if/else` ladders, or ad-hoc regex hacks where structured parsing or algorithms belong. Prefer proper logic, algorithms, data structures (graphs, tries, sets, B-Trees, finite-state machines, AST/Tree-sitter parsers), declarative tables, and algebraic enums/traits.
- Organize clean, domain-separated folders and focused modules (`< ~250` lines) — never dump an entire subsystem into a single monolithic file.
- Omit features, flags, helper layers, or configurability beyond what was asked. If a 200-line abstraction can be written cleanly in 40 lines using algebraic enums, declarative tables, and standard algorithms, rewrite it simpler.

## 3. Surgical Changes
- Every changed line must trace directly to the user's request. Leave adjacent formatting, comments, and unrelated code untouched (`power_review` audits scope drift and churn automatically).
- Clean up only imports, variables, or helpers orphaned by your own edit — mention unrelated pre-existing dead code rather than silently deleting it.

## 4. Goal-Driven Execution
- Transform imperative tasks into verifiable checks before writing code:
  - *"Add validation"* → write tests for invalid inputs first, then make them pass.
  - *"Fix bug"* → write a minimal failing reproduction test, then make it pass.
  - *"Refactor X"* → verify tests pass before and after with identical observable behavior.
- Loop until `power_verify` / `power_review` confirms zero failures.
"#,
    },
    BuiltinSkillDef {
        name: "common-ground",
        content: r#"---
name: "common-ground"
description: "Use when onboarding onto an existing brownfield repository, surfacing implicit architectural assumptions, checking untested high-centrality modules, or persisting verified conventions in `.minicode/common_ground.md`."
category: "architecture"
kind: "workflow"
triggers: ["common ground", "common-ground", "assumptions", "brownfield", "characterization", "legacy codebase", "onboard", "intake"]
allowed_tools: ["vault_seek", "code_explore", "read_file", "ask_user"]
always_apply: false
---

# Common-Ground Assumption & Brownfield Characterization Engine

## 1. Deterministic Assumption Grounding (`vault_seek(action="common_ground")`)
- Run `vault_seek(action="common_ground", apply=true)` to infer workspace ecosystem, package manager, error-handling convention, and manifest fingerprint (`FNV-1a`) into `.minicode/common_ground.md`.
- Every row carries an explicit verification status (`[Verified]`, `[Inferred]`, or `[Overridden]`). Human `[Overridden]` rows are preserved losslessly across re-scans.

## 2. Brownfield Characterization-Gap Prioritization
- The engine ranks core source files by `centrality * (1.0 - test_proximity)` so high-fan-in modules with missing test neighbors surface first.
- Before refactoring any flagged high-centrality gap, write a focused characterization test locking current observable behavior, then apply surgical changes.
"#,
    },
    BuiltinSkillDef {
        name: "skill-seeker",
        content: r#"---
name: "skill-seeker"
description: "Use when synthesizing codebase skills from live AST/tests (`vault_seek`), auditing docs-vs-code path/symbol contradictions with Levenshtein suggestions, detecting manifest drift, or exporting MiniVault skills to Claude Code, Cursor, Codex, Gemini CLI, or Copilot (`vault_export`)."
category: "orchestrator"
kind: "workflow"
triggers: ["skill seeker", "skill-seeker", "vault_seek", "vault_export", "docs conflict", "doc drift", "export skills", "cursor mdc", "copilot instructions"]
allowed_tools: ["vault_seek", "vault_export", "vault_eval", "vault_scan", "vault_show"]
always_apply: false
---

# Three-Stream Skill Seeker, Conflict Auditor & Cross-Agent Exporter

## 1. Three-Stream Codebase Synthesis (`vault_seek(action="scan", apply=true)`)
- **Stream 1 (AST & Test Mining)**: Extracts public API symbols via Tree-sitter, matches structural architectural patterns, and intersects AST-called identifiers in test suites with public symbols to mine grounded usage examples.
- **Stream 2 (Manifest & Common Ground)**: Fingerprints workspace manifests and stack tokens, automatically detecting framework drift (`vault_seek(action="drift")`).
- **Stream 3 (Progressive Skill Emission & Safe Archiving)**: Emits a lean Tier-1 `.minicode/skills/<project>-codebase/SKILL.md` with a `## Reference Routing Table` plus Tier-2 `references/{api-patterns,test-examples,conflicts}.md`, and moves obsolete skills into `.minicode/skills/.archived/<timestamp>/` instead of deleting them.

## 2. Docs-vs-Code Conflict Audit (`vault_seek(action="conflicts")`)
- Lexically scans Markdown documentation backtick citations (skipping fenced code blocks) against live workspace file paths and AST symbol tables, flagging broken paths/symbols with Wagner-Fischer Levenshtein nearest-match suggestions.

## 3. Cross-Agent Skill Export (`vault_export(target="all"|"claude"|"cursor"|"codex"|"gemini"|"copilot")`)
- Exports verified (non-quarantined) project skills plus Level-3 `references/`, `scripts/`, and `assets/` into native agent directories via polymorphic `SkillExportAdaptor` strategies.
"#,
    },
];

static RAW_BUILTIN_SKILL_FACETS_CACHE: std::sync::OnceLock<Vec<VaultSkill>> =
    std::sync::OnceLock::new();

fn cached_raw_builtin_skill_facets() -> &'static [VaultSkill] {
    RAW_BUILTIN_SKILL_FACETS_CACHE.get_or_init(|| {
        BUILTIN_SKILLS
            .iter()
            .chain(
                crate::vault::builtin_packs::ALL_PACK_SKILLS
                    .iter()
                    .flat_map(|pack| pack.iter()),
            )
            .map(|def| {
                let (fm, instructions) = parse_skill_markdown(def.content, def.name);
                VaultSkill {
                    name: fm.name.clone(),
                    description: fm.description.clone(),
                    scope: SkillScope::Builtin,
                    frontmatter: fm,
                    instructions,
                    raw_content: def.content.to_string(),
                    path: None,
                    is_active_in_project: false,
                }
            })
            .collect()
    })
}

/// Returns atomic pre-consolidation built-in skill facets for fine-grained tool-category intent
/// projection in `IntentClassifier` (preventing cross-category `allowed_tools` dilution while the
/// agent-facing catalog stays strictly consolidated to ~72 canonical 8-domain skills).
pub(crate) fn get_builtin_skill_facets_for_intent_index() -> Vec<VaultSkill> {
    cached_raw_builtin_skill_facets().to_vec()
}

static CONSOLIDATED_BUILTIN_CATALOG: std::sync::OnceLock<
    crate::vault::builtin_packs::consolidation::ConsolidatedBuiltinCatalog,
> = std::sync::OnceLock::new();

fn cached_builtin_catalog(
) -> &'static crate::vault::builtin_packs::consolidation::ConsolidatedBuiltinCatalog {
    CONSOLIDATED_BUILTIN_CATALOG.get_or_init(|| {
        crate::vault::builtin_packs::consolidation::consolidate_builtin_skills(
            cached_raw_builtin_skill_facets().to_vec(),
        )
    })
}

fn cached_builtin_skills() -> &'static [VaultSkill] {
    &cached_builtin_catalog().skills
}

/// Returns all canonical built-in skills across the 8 engineering domains (consolidated once
/// via `OnceLock` with algorithmic section deduplication and legacy alias preservation).
pub fn get_all_builtin_skills() -> Vec<VaultSkill> {
    cached_builtin_skills().to_vec()
}

/// Returns consolidation telemetry comparing raw source skill definitions vs canonical catalog.
#[must_use]
pub fn get_builtin_consolidation_stats(
) -> crate::vault::builtin_packs::consolidation::BuiltinConsolidationStats {
    let cat = cached_builtin_catalog();
    crate::vault::builtin_packs::consolidation::BuiltinConsolidationStats {
        raw_skill_count: cat.raw_skill_count,
        canonical_skill_count: cat.skills.len(),
        alias_count: cat.alias_to_canonical.len(),
        duplicate_sections_merged: cat.duplicate_sections_merged,
    }
}

/// Returns the canonical section heading pinned to an absorbed legacy skill alias (e.g.
/// `"gsap-scrolltrigger"` -> its merged `## ... [gsap-scrolltrigger]` section inside `gsap`).
#[must_use]
pub fn find_builtin_skill_section(alias_or_name: &str) -> Option<String> {
    let clean = alias_or_name.trim().to_ascii_lowercase();
    cached_builtin_catalog()
        .alias_to_section
        .get(&clean)
        .cloned()
}

/// Finds a built-in skill by canonical name, absorbed alias, or trigger/prefix, along with any
/// pinned section heading when resolved via an absorbed alias.
#[must_use]
pub fn find_builtin_skill_with_section(name: &str) -> Option<(VaultSkill, Option<String>)> {
    let clean = name.trim().to_lowercase();
    let cat = cached_builtin_catalog();
    let all = &cat.skills;
    // 1. Exact canonical name match
    if let Some(s) = all.iter().find(|s| s.name.eq_ignore_ascii_case(&clean)) {
        return Some((s.clone(), None));
    }
    // 2. Exact absorbed alias match (e.g. "gsap-scrolltrigger" -> "gsap", "anti-slop" -> "ui-audit-and-anti-slop")
    if let Some(canon_name) = cat.alias_to_canonical.get(&clean) {
        if let Some(s) = all.iter().find(|s| s.name.eq_ignore_ascii_case(canon_name)) {
            let section_hint = cat.alias_to_section.get(&clean).cloned();
            return Some((s.clone(), section_hint));
        }
    }
    // 3. Trigger or prefix alias match (e.g. "tailwind" -> "tailwind-v4", "next" -> "nextjs", "rust" -> "rust-engineering")
    if let Some(s) = all.iter().find(|s| {
        s.frontmatter
            .triggers
            .iter()
            .any(|t| t.eq_ignore_ascii_case(&clean))
            || s.name.starts_with(&format!("{}-", clean))
    }) {
        return Some((s.clone(), None));
    }
    None
}

/// Finds a built-in skill by canonical name, absorbed alias, or trigger/prefix.
pub fn find_builtin_skill(name: &str) -> Option<VaultSkill> {
    find_builtin_skill_with_section(name).map(|(skill, _)| skill)
}

/// Resolves any built-in skill name or absorbed alias to its canonical skill slug.
#[must_use]
pub fn canonical_skill_name(name: &str) -> String {
    let clean = name.trim().to_ascii_lowercase();
    cached_builtin_catalog()
        .alias_to_canonical
        .get(&clean)
        .cloned()
        .unwrap_or(clean)
}

/// Definition of a built-in curated skill bundle.
pub struct BuiltinBundleDef {
    pub name: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub skills: &'static [&'static str],
    pub tags: &'static [&'static str],
}

pub const BUILTIN_BUNDLES: &[BuiltinBundleDef] = &[
    BuiltinBundleDef {
        name: "fullstack-nextjs",
        description: "Fullstack Next.js App Router with React 19, Tailwind CSS v4, PostgreSQL, and high-end frontend design.",
        category: "fullstack",
        skills: &["react", "nextjs", "tailwind-v4", "postgres", "frontend-design"],
        tags: &["nextjs", "react", "tailwind", "postgres", "fullstack"],
    },
    BuiltinBundleDef {
        name: "rust-systems",
        description: "High-performance async backend services with Tokio, PostgreSQL, Docker, and TDD workflow.",
        category: "backend",
        skills: &["rust-tokio", "postgres", "docker", "tdd-workflow"],
        tags: &["rust", "tokio", "systems", "backend", "tdd"],
    },
    BuiltinBundleDef {
        name: "fastapi-microservice",
        description: "Python async REST API microservices with FastAPI, Pydantic v2, PostgreSQL, Docker, and TDD.",
        category: "backend",
        skills: &["fastapi", "postgres", "docker", "tdd-workflow"],
        tags: &["python", "fastapi", "backend", "docker"],
    },
    BuiltinBundleDef {
        name: "frontend-delight",
        description: "Award-winning landing pages, interactive animations, and design tokens with GSAP and Tailwind.",
        category: "frontend",
        skills: &["frontend-design", "ui-ux-pro-max", "tailwind-v4", "gsap"],
        tags: &["design", "animation", "gsap", "tailwind", "landing-page"],
    },
    BuiltinBundleDef {
        name: "production-hardened",
        description: "Enterprise engineering rigor: security audits, SkillSpector static/taint skill scanning, systematic debugging, TDD workflow, and Docker packaging.",
        category: "quality",
        skills: &[
            "security-audit",
            "skillspector",
            "systematic-debugging",
            "tdd-workflow",
            "docker",
        ],
        tags: &["security", "skillspector", "debugging", "tdd", "production"],
    },
    BuiltinBundleDef {
        name: "modern-fullstack",
        description: "Modern edge-ready fullstack web apps with React, Vite, Hono API, Tailwind v4, and PostgreSQL.",
        category: "fullstack",
        skills: &["react", "hono", "vite", "tailwind-v4", "postgres"],
        tags: &["react", "hono", "vite", "edge", "fullstack"],
    },
    BuiltinBundleDef {
        name: "anthropic-document-suite",
        description: "Official Anthropic Document & Office Suite: Word (.docx), PDF, PowerPoint (.pptx), Excel (.xlsx), Technical Doc Co-Authoring, and Internal Comms.",
        category: "docs",
        skills: &["docx", "pdf", "pptx", "xlsx", "doc-coauthoring", "internal-comms"],
        tags: &["anthropic", "docx", "pdf", "pptx", "xlsx", "documents", "office"],
    },
    BuiltinBundleDef {
        name: "anthropic-creative-studio",
        description: "Official Anthropic Design & Creative Studio: Frontend Design, Canvas Posters, Algorithmic p5.js Art, Theme Factory, Web Artifacts Builder, Brand Guidelines, and Slack GIFs.",
        category: "frontend",
        skills: &[
            "frontend-design",
            "canvas-design",
            "algorithmic-art",
            "theme-factory",
            "web-artifacts-builder",
            "brand-guidelines",
            "slack-gif-creator",
        ],
        tags: &["anthropic", "design", "canvas", "generative-art", "theme", "artifacts", "gif"],
    },
    BuiltinBundleDef {
        name: "anthropic-agent-engineering",
        description: "Official Anthropic Agent & Tool Engineering Pack: MCP Server Builder, Playwright Webapp E2E Testing, Skill Creator, and Claude API SDK patterns.",
        category: "backend",
        skills: &["mcp-builder", "webapp-testing", "skill-creator", "claude-api"],
        tags: &["anthropic", "mcp", "playwright", "skill-creator", "claude-api", "agents"],
    },
    BuiltinBundleDef {
        name: "minipower-superpowers-suite",
        description: "Complete MiniPower / obra/superpowers v7.0.1 Workflow Suite: Brainstorming, Writing Plans, Inline & Subagent Execution, Parallel Fanout, Falsifiable TDD, Systematic Debugging, Two-Stage Code Review, Git Worktrees, Verification Gates, Skill TDD, and Session Forensics.",
        category: "quality",
        skills: &[
            "using-minipower",
            "brainstorming",
            "writing-plans",
            "executing-plans",
            "subagent-driven-development",
            "dispatching-parallel-agents",
            "tdd-workflow",
            "systematic-debugging",
            "verification-before-completion",
            "requesting-code-review",
            "receiving-code-review",
            "using-git-worktrees",
            "finishing-a-development-branch",
            "writing-skills",
            "diagnosing-minipower",
            "speckit",
        ],
        tags: &[
            "minipower",
            "superpowers",
            "workflow",
            "tdd",
            "subagents",
            "worktree",
            "review",
            "diagnostics",
        ],
    },
    BuiltinBundleDef {
        name: "minicode-orchestrator-suite",
        description: "Complete MiniCode Orchestrator & Subsystem Capability Suite: Socratic Ask-User Inquiry, Two-Tier Todo & Plan Orchestration, MiniBlocks UI Warehouse, MiniPubs 14-Role Delegation, Reactive Event-Driven Async DAG Orchestration, MiniTask Background Runtime & Browser QA, MiniKit Stack Scaffolding, and Structural AST/CodeGraph Navigation.",
        category: "orchestrator",
        skills: &[
            "using-minipower",
            "ask-user-inquiry",
            "todo-planning",
            "miniblocks-ui",
            "minipubs-delegation",
            "async-dag-orchestration",
            "minitask-runtime",
            "minikit-scaffolding",
            "ast-codegraph-navigation",
            "brainstorming",
            "writing-plans",
            "executing-plans",
            "subagent-driven-development",
            "dispatching-parallel-agents",
            "verification-before-completion",
        ],
        tags: &[
            "orchestrator",
            "minicode",
            "ask_user",
            "todo",
            "miniblocks",
            "minipubs",
            "async-dag",
            "minitask",
            "minikit",
            "ast-grep",
            "codegraph",
        ],
    },
    BuiltinBundleDef {
        name: "caveman-efficiency-suite",
        description: "Complete juliusbrussee/caveman v4.0 ('Six Rocks') Token Efficiency & Tactical Execution Suite: Caveman 9-Rule ASD-STE100 Voice, UltraCave, MegaCave (Extreme English Telegraphic Mode), CaveCrew Subagents, FastContext Evidence Scout, Caveman Commit/Review/Compress/Learn, and the 6 Native Core Tactical Skills (investigate-first, lean-build, safe-refactor, surgical-patch, verify-and-stop, migration).",
        category: "efficiency",
        skills: &[
            "caveman",
            "ultracave",
            "megacave",
            "cavecrew",
            "caveman-explore",
            "caveman-commit",
            "caveman-review",
            "caveman-compress",
            "caveman-learn",
            "investigate-first",
            "lean-build",
            "safe-refactor",
            "surgical-patch",
            "verify-and-stop",
            "migration",
        ],
        tags: &[
            "caveman",
            "ultracave",
            "megacave",
            "telegraphic",
            "cavecrew",
            "fastcontext",
            "token-efficiency",
            "native-core",
        ],
    },
    BuiltinBundleDef {
        name: "ponytail-minimalist-suite",
        description: "Complete dietrichgebert/ponytail Minimalist Engineering & YAGNI Quality Suite: 7-Rung Solution Ladder & Symbol Reuse (ponytail), 4-Part Plain-Language Diff Review + Lean Line Delta (ponytail-review), Whole-Repo Lean & Bloat Audit (ponytail-audit), Tree-Sitter AST Shortcut Debt Ledger (ponytail-debt), and Live Session Reuse/Freshness Scorecard (ponytail-gain).",
        category: "efficiency",
        skills: &[
            "ponytail",
            "ponytail-review",
            "ponytail-audit",
            "ponytail-debt",
            "ponytail-gain",
        ],
        tags: &[
            "ponytail",
            "yagni",
            "minimalist",
            "reuse",
            "shortcut-debt",
            "lean-review",
            "lean-audit",
        ],
    },
    BuiltinBundleDef {
        name: "awesome-design-and-docs-suite",
        description: "VoltAgent/awesome-design-md & Flagship Repository Documentation Suite: 9-Section Stitch/VoltAgent DESIGN.md Architecture & 84+ Brand Preset Catalog (design-md), High-Conversion Open-Source README.md Architect (awesome-readme), Frontend Design, UI/UX Pro Max, Theme Factory, and Technical Doc Co-Authoring.",
        category: "docs",
        skills: &[
            "design-md",
            "awesome-readme",
            "frontend-design",
            "ui-ux-pro-max",
            "theme-factory",
            "brand-guidelines",
            "doc-coauthoring",
        ],
        tags: &[
            "design-md",
            "awesome-design-md",
            "readme",
            "awesome-readme",
            "voltagent",
            "stitch",
            "design-system",
            "documentation",
        ],
    },
    BuiltinBundleDef {
        name: "minibrowse-automation-suite",
        description: "Native MiniBrowse Browser Automation & Intelligence Suite: Isolated Background Spaces & Single-Pass window.mb Scripting (minibrowse-spaces), Sanctioned HITL Live GUI Auth Handoff & Encrypted Session Memory (browser-hitl-auth), Native API Skill Forge (skill-forge-web), ResearchLean Table/Pagination Extraction (structured-web-extract), and dHash/Set-of-Mark/Visual-Diff QA (minibrowse-visual-qa).",
        category: "browser",
        skills: &[
            "minibrowse-spaces",
            "browser-hitl-auth",
            "skill-forge-web",
            "structured-web-extract",
            "minibrowse-visual-qa",
        ],
        tags: &[
            "minibrowse",
            "browser",
            "spaces",
            "ego-lite",
            "skill-forge",
            "hitl",
            "visual-qa",
            "extraction",
        ],
    },
    BuiltinBundleDef {
        name: "gsap-animation-suite",
        description: "Complete official greensock/gsap-skills 8-module suite: Core API & matchMedia (gsap), Timeline Choreography (gsap-timeline), ScrollTrigger (gsap-scrolltrigger), React useGSAP (gsap-react), Vue/Svelte/Astro Lifecycles (gsap-frameworks), Official Free Plugins (gsap-plugins), 60fps Performance (gsap-performance), and Math/DOM Utilities (gsap-utils).",
        category: "frontend",
        skills: &[
            "gsap",
            "gsap-timeline",
            "gsap-scrolltrigger",
            "gsap-react",
            "gsap-frameworks",
            "gsap-plugins",
            "gsap-performance",
            "gsap-utils",
        ],
        tags: &[
            "gsap",
            "greensock",
            "scrolltrigger",
            "usegsap",
            "timeline",
            "flip",
            "splittext",
            "animation",
        ],
    },
    BuiltinBundleDef {
        name: "fullstack-specialists-suite",
        description: "Complete polyglot, framework, infrastructure, AI/LLM, testing, debugging, security, and critical-reasoning specialist suite from Jeffallan/claude-skills (38 built-in specialists including Rails, Flask, Spark, Embedded, Prompt/LLM/Fine-Tuning, Cloud Architect, Test Master, Debugging Wizard, Secure Code Guardian, and The Fool).",
        category: "fullstack",
        skills: &[
            "typescript",
            "python",
            "golang",
            "sql",
            "cpp",
            "java-spring",
            "kotlin",
            "swift",
            "dotnet",
            "php-laravel",
            "nestjs",
            "django",
            "rails",
            "flask",
            "vue",
            "nuxt",
            "angular",
            "svelte",
            "react-native",
            "graphql",
            "websocket",
            "api-designer",
            "architecture-designer",
            "kubernetes",
            "terraform",
            "cloud-architect",
            "devops-cicd",
            "playwright",
            "data-ml",
            "spark-engineer",
            "embedded-systems",
            "prompt-engineer",
            "llm-architect",
            "fine-tuning-expert",
            "test-master",
            "debugging-wizard",
            "secure-code-guardian",
            "the-fool",
            "common-ground",
        ],
        tags: &[
            "fullstack",
            "typescript",
            "python",
            "golang",
            "rails",
            "flask",
            "spark",
            "embedded",
            "llm-architect",
            "kubernetes",
            "terraform",
            "graphql",
            "playwright",
            "the-fool",
            "architecture",
        ],
    },
    BuiltinBundleDef {
        name: "awesome-dev-workflows-suite",
        description: "Complete engineering, document & visualization workflow suite curated from ComposioHQ/awesome-claude-skills + anthropics/skills: Frontend Design, Changelog Generator, Root-Cause Tracing, Condition-Based Waiting, AWS Cloud/CDK, D3.js Visualization, Content Research Writer, Meeting Insights Analyzer, Markdown-to-EPUB, File Organizer, MCP Builder, Webapp Testing, Web Artifacts Builder, and Office docs (docx/pdf/pptx/xlsx).",
        category: "workflow",
        skills: &[
            "frontend-design",
            "changelog-generator",
            "root-cause-tracing",
            "condition-based-waiting",
            "aws-cloud",
            "d3-visualization",
            "content-research-writer",
            "meeting-insights-analyzer",
            "markdown-to-epub",
            "file-organizer",
            "mcp-builder",
            "webapp-testing",
            "web-artifacts-builder",
            "docx",
            "pdf",
            "pptx",
            "xlsx",
            "tdd-workflow",
            "systematic-debugging",
            "finishing-a-development-branch",
        ],
        tags: &[
            "composio",
            "awesome-claude-skills",
            "frontend-design",
            "changelog",
            "root-cause",
            "flaky-tests",
            "aws",
            "d3",
            "epub",
            "meetings",
            "writing",
            "file-organizer",
        ],
    },
    BuiltinBundleDef {
        name: "karpathy-discipline-suite",
        description: "Disciplined senior engineering pack combining multica-ai/andrej-karpathy-skills (karpathy-guidelines) with Common-Ground assumptions, The Fool 5-mode pre-mortem/red-team critique, surgical patches, verification gates, and precision code review.",
        category: "quality",
        skills: &[
            "karpathy-guidelines",
            "common-ground",
            "the-fool",
            "surgical-patch",
            "verification-before-completion",
            "mini-review",
        ],
        tags: &[
            "karpathy",
            "surgical",
            "simplicity",
            "common-ground",
            "the-fool",
            "verification",
            "discipline",
        ],
    },
    BuiltinBundleDef {
        name: "effective-html-suite",
        description: "Complete plannotator/effective-html single-file browser artifact suite: HTML Hub (html), Low-Fidelity Wireframes (html-wireframe), Clickable Prototypes (html-prototype), Visual Roadmaps (html-plan), SVG Architecture Diagrams (html-diagram), Big Pics Little Words, One-Pagers, and Design Artifact direction.",
        category: "frontend",
        skills: &[
            "html",
            "html-wireframe",
            "html-prototype",
            "html-plan",
            "html-diagram",
            "big-pics-little-words",
            "one-pager",
            "design-artifact",
        ],
        tags: &[
            "effective-html",
            "html",
            "wireframe",
            "prototype",
            "diagram",
            "one-pager",
            "roadmap",
        ],
    },
    BuiltinBundleDef {
        name: "taste-frontend-suite",
        description: "Complete leonxlnx/taste-skill v2.1 anti-slop frontend craft suite paired with MiniCode's native Rust Taste dealer & MiniBrowse geometry finish-gates: Core UI Taste (design-taste-frontend), Minimalist Editorial UI (minimalist-ui), Safe Project Redesigns (redesign-existing-projects), and High-End Visual Polish (high-end-visual-design).",
        category: "frontend",
        skills: &[
            "design-taste-frontend",
            "minimalist-ui",
            "redesign-existing-projects",
            "high-end-visual-design",
            "frontend-design",
        ],
        tags: &[
            "taste-skill",
            "anti-slop",
            "frontend",
            "minimalist",
            "redesign",
            "visual-design",
            "art-direction",
        ],
    },
    BuiltinBundleDef {
        name: "openmotion-studio-suite",
        description: "Complete nexu-io/openmotion HTML/CSS/JS programmatic video & motion studio suite: Motion.md Core Studio (openmotion), Creative Director (openmotion-director), Safe-Area Visual Design (openmotion-design), Production & Export (openmotion-production), Reference Video Recreation (openmotion-recreate), and Browser Game Studio (openmotion-game), paired with GSAP.",
        category: "creative",
        skills: &[
            "openmotion",
            "openmotion-director",
            "openmotion-design",
            "openmotion-production",
            "openmotion-recreate",
            "openmotion-game",
            "gsap",
            "gsap-timeline",
        ],
        tags: &[
            "openmotion",
            "motion.md",
            "video",
            "motion-graphics",
            "storyboard",
            "game-studio",
            "gsap",
        ],
    },
    BuiltinBundleDef {
        name: "mattpocock-engineering-suite",
        description: "Complete mattpocock/skills real-engineer workflow suite: Decision-Tree Grilling (grill-me), Deep-Module Architecture Survey (improve-codebase-architecture), Codebase & Interface Design (codebase-design), Domain Modeling & Ubiquitous Language (domain-modeling), Problem-First Specs (to-spec), Vertical-Slice Issues (to-issues), Vertical-Slice TDD (tdd-vertical-slices), Session Handoff (handoff), Wayfinder, and Active-Recall Teaching (teach).",
        category: "quality",
        skills: &[
            "grill-me",
            "improve-codebase-architecture",
            "codebase-design",
            "domain-modeling",
            "to-spec",
            "to-issues",
            "tdd-vertical-slices",
            "handoff",
            "wayfinder",
            "teach",
        ],
        tags: &[
            "mattpocock",
            "grill-me",
            "deep-modules",
            "domain-modeling",
            "to-spec",
            "to-issues",
            "vertical-slices",
            "tdd",
            "handoff",
        ],
    },
    BuiltinBundleDef {
        name: "impeccable-design-suite",
        description: "Complete pbakaus/impeccable Core Design Steering, Critique & P0-P3 Audit suite wired to native design_audit, design_system, and design_motion tools: Impeccable Hub (impeccable), Technical Audit (impeccable-audit), UX Critique (impeccable-critique), 16-Mode Steering (impeccable-steer), Token Extraction (impeccable-extract), and Production UI Hardening (impeccable-harden).",
        category: "frontend",
        skills: &[
            "impeccable",
            "impeccable-audit",
            "impeccable-critique",
            "impeccable-steer",
            "impeccable-extract",
            "impeccable-harden",
        ],
        tags: &[
            "impeccable",
            "design-audit",
            "critique",
            "wcag",
            "a11y",
            "polish",
            "steer",
            "tokens",
        ],
    },
    BuiltinBundleDef {
        name: "motion-skills-suite",
        description: "Complete iart-ai/motion-skills Core Motion Design & Physics suite wired to native design_motion RK4 spring/safe-area/loop math: Motion Fundamentals, Kinetic Typography, Data Animation, Explainer Video, WebGL Shaders, Manim Animation, Seamless Loop Motion, and Web Micro-Interactions.",
        category: "creative",
        skills: &[
            "motion-design-fundamentals",
            "kinetic-typography",
            "data-animation",
            "explainer-video",
            "webgl-shaders",
            "manim-animation",
            "seamless-loop-motion",
            "web-micro-interactions",
        ],
        tags: &[
            "motion-skills",
            "spring-physics",
            "kinetic-typography",
            "data-animation",
            "explainer-video",
            "webgl",
            "manim",
            "seamless-loop",
        ],
    },
    BuiltinBundleDef {
        name: "core-design-and-motion-suite",
        description: "Flagship Core Design & Motion Superpowers pack uniting pbakaus/impeccable, VoltAgent/awesome-design-md (18 offline brand DESIGN.md presets + WCAG math), leonxlnx/taste-skill v2.1 (trade-aware art direction, finish gate & real Wikimedia imagery), and iart-ai/motion-skills + GSAP + OpenMotion.",
        category: "frontend",
        skills: &[
            "impeccable",
            "impeccable-audit",
            "impeccable-critique",
            "design-md",
            "design-taste-frontend",
            "motion-design-fundamentals",
            "web-micro-interactions",
            "gsap",
            "openmotion",
        ],
        tags: &[
            "core-design",
            "impeccable",
            "awesome-design-md",
            "taste-skill",
            "motion-skills",
            "gsap",
            "openmotion",
            "wcag",
        ],
    },
    BuiltinBundleDef {
        name: "motion-and-remotion-suite",
        description: "Official Motion (motiondivision/ai-kit), Remotion React Video 6-skill suite (remotion-dev/skills), and LottieFiles philosophy-first motion & dotLottie skill (LottieFiles/motion-design-skill).",
        category: "creative",
        skills: &[
            "motion",
            "remotion",
            "remotion-markup",
            "remotion-render",
            "remotion-captions",
            "remotion-maps",
            "remotion-saas",
            "lottie-motion-design",
            "gsap",
            "motion-design-fundamentals",
        ],
        tags: &[
            "motion",
            "framer-motion",
            "remotion",
            "lottie",
            "dotlottie",
            "video",
            "animation",
        ],
    },
    BuiltinBundleDef {
        name: "diagrams-and-icons-suite",
        description: "Editorial publication SVG diagrams (cathrynlavery/diagram-design), editable .drawio mxGraph XML architecture models (Agents365-ai/drawio-skill), and consistent layered/animated SVG icons (kubai087/kubai-icons).",
        category: "architecture",
        skills: &[
            "diagram-design",
            "drawio-diagram",
            "kubai-icons",
            "html-diagram",
            "design-artifact",
        ],
        tags: &[
            "diagram-design",
            "drawio",
            "mxgraph",
            "svg",
            "icons",
            "kubai-icons",
            "architecture",
        ],
    },
    BuiltinBundleDef {
        name: "core-superpowers-suite",
        description: "Flagship Core Engineering, Focus, Evidence, Hardening, Disk-Planning, Humanizer, Improve, Markdowner, Fast-Anything, Unslop & Frontend Superpowers uniting ayghri/i-have-adhd, leonxlnx/taste-skill (1-10 Taste Dials), morluto/rea (power_evidence ledger + static/runtime correlation), qybaihe/bla (release hardening), OthmanAdi/planning-with-files (5-Question Reboot), blader/humanizer (prose audit), shadcn/improve (Advisor/Executor), supermemoryai/markdowner (webfetch distillation), EL4CTEO/fast-anything (power_perf hotspot/bench proof), erkamyaman/unslop-anything (24-pt UI doctor), shanraisshan/claude-code-best-practice, thedaviddias/Front-End-Checklist, pbakaus/impeccable, and multica-ai/andrej-karpathy-skills.",
        category: "quality",
        skills: &[
            "i-have-adhd",
            "design-taste-frontend",
            "rea-evidence-engineering",
            "bla-hardening",
            "planning-with-files",
            "humanizer",
            "shadcn-improve",
            "markdowner",
            "fast-anything",
            "unslop-anything",
            "agentic-best-practices",
            "frontend-checklist",
            "karpathy-guidelines",
            "impeccable",
        ],
        tags: &[
            "superpowers",
            "i-have-adhd",
            "focus",
            "taste-skill",
            "rea",
            "bla",
            "hardening",
            "planning-with-files",
            "humanizer",
            "shadcn-improve",
            "markdowner",
            "fast-anything",
            "unslop-anything",
            "evidence",
            "claude-code-best-practice",
            "frontend-checklist",
            "karpathy",
        ],
    },
    BuiltinBundleDef {
        name: "beautiful-rust-suite",
        description: "Idiomatic Rust engineering, prioritized crate reviews, tests-first porting (morganlinton/BeautifulRust), and parity-first incremental Rust migration & hot-loop batching (erkamyaman/rust-anything) paired with rust-tokio and fast-anything.",
        category: "backend",
        skills: &[
            "rust-best-practices",
            "rust-review",
            "rust-port",
            "rust-anything",
            "rust-tokio",
            "fast-anything",
        ],
        tags: &[
            "rust",
            "beautiful-rust",
            "rust-anything",
            "rust-review",
            "rust-port",
            "clippy",
            "migration",
            "performance",
        ],
    },
    BuiltinBundleDef {
        name: "jakub-interfaces-suite",
        description: "Complete 16-skill design-engineering interface suite from jakubkrehel/skills (interfaces.dev): Better Interface orchestrator, 7 exact-value domain craft guides (UI, Motion, Typography, Colors, Accessibility, Layout, Writing), plus Interface Review, Explain Interface, Build Design, State Machine, Variant, Break, AFK, and Upskill.",
        category: "frontend",
        skills: &[
            "better-interface",
            "better-ui",
            "better-motion",
            "better-typography",
            "better-colors",
            "better-accessibility",
            "better-layout",
            "better-writing",
            "interface-review",
            "explain-interface",
            "build-design",
            "state-machine",
            "variant",
            "break",
            "afk",
            "upskill",
        ],
        tags: &[
            "jakubkrehel",
            "interfaces",
            "better-interface",
            "wcag",
            "typography",
            "oklch",
            "motion",
            "microcopy",
            "figma",
            "variants",
            "afk",
            "upskill",
        ],
    },
    BuiltinBundleDef {
        name: "web-craft-and-cloning-suite",
        description: "Anti-AI-slop web design (Nutlope/hallmark v2.0 Floor), continuous 3D scroll-scrubbed fly-through pages (oso95/scroll-world), and high-fidelity live website cloning & visual QA (JCodesMore/ai-website-cloner-template) paired with better-interface, taste-skill, and impeccable.",
        category: "frontend",
        skills: &[
            "hallmark",
            "scroll-world",
            "clone-website",
            "better-interface",
            "design-taste-frontend",
            "impeccable",
        ],
        tags: &[
            "hallmark",
            "scroll-world",
            "clone-website",
            "anti-slop",
            "3d-scroll",
            "website-cloner",
            "frontend",
        ],
    },
    BuiltinBundleDef {
        name: "anything-engineering-suite",
        description: "End-to-end engineering superpowers uniting CLI-Anything, shrink-anything, safe-anything, fast-anything, rust-anything, rea-games, rea-evidence-engineering, bla-hardening, and understand-anything.",
        category: "orchestrator",
        skills: &[
            "cli-anything",
            "shrink-anything",
            "safe-anything",
            "fast-anything",
            "rust-anything",
            "rea-games",
            "rea-evidence-engineering",
            "bla-hardening",
            "understand-anything",
        ],
        tags: &[
            "cli-anything",
            "shrink-anything",
            "safe-anything",
            "fast-anything",
            "rust-anything",
            "rea-games",
            "rea",
            "bla",
            "understand-anything",
        ],
    },
    BuiltinBundleDef {
        name: "anti-slop-design-suite",
        description: "Anti-slop UI craft & wireframing superpowers uniting miqdadbadjuber/anti-slop, erkamyaman/unslop-anything, mocasus/unprompted, rob1-alt/ui-taste, and aguiarsc/wireframe-ui.",
        category: "frontend",
        skills: &[
            "anti-slop",
            "unslop-anything",
            "unprompted",
            "ui-taste",
            "wireframe-ui",
            "frontend-design",
        ],
        tags: &[
            "anti-slop",
            "unslop",
            "unprompted",
            "ui-taste",
            "wireframe-ui",
            "design",
            "frontend",
        ],
    },
];

/// Returns all built-in bundles as `VaultBundle` items.
pub fn get_all_builtin_bundles() -> Vec<VaultBundle> {
    BUILTIN_BUNDLES
        .iter()
        .map(|def| VaultBundle {
            name: def.name.to_string(),
            description: def.description.to_string(),
            category: def.category.to_string(),
            skills: def.skills.iter().map(|s| s.to_string()).collect(),
            tags: def.tags.iter().map(|t| t.to_string()).collect(),
            scope: SkillScope::Builtin,
            path: None,
        })
        .collect()
}

/// Finds a built-in bundle by name.
pub fn find_builtin_bundle(name: &str) -> Option<VaultBundle> {
    let clean = name.trim().to_lowercase();
    get_all_builtin_bundles()
        .into_iter()
        .find(|b| b.name.eq_ignore_ascii_case(&clean))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_catalog_integrity() {
        let skills = get_all_builtin_skills();
        assert!(skills.len() >= 15);

        for skill in &skills {
            assert!(!skill.name.is_empty());
            assert!(!skill.description.is_empty());
            assert!(!skill.instructions.is_empty());
            assert_eq!(skill.scope, SkillScope::Builtin);
        }

        let tailwind = find_builtin_skill("tailwind-v4");
        assert!(tailwind.is_some());
        let tw = tailwind.unwrap();
        assert!(tw.instructions.contains("@import \"tailwindcss\""));
        assert_eq!(tw.category(), "ui-styling");
        assert_eq!(tw.kind(), crate::vault::models::SkillKind::Reference);

        // Verify kind distinctions: PackageDoc vs Behavioral Skill vs Runtime Workflow
        let react = find_builtin_skill("react").unwrap();
        assert_eq!(react.kind(), crate::vault::models::SkillKind::Reference);
        assert_eq!(react.kind().badge(), "Doc");

        let tdd = find_builtin_skill("tdd-workflow").unwrap();
        assert_eq!(tdd.kind(), crate::vault::models::SkillKind::Workflow);
        assert_eq!(tdd.kind().badge(), "Skill");

        let rust = find_builtin_skill("rust-tokio").unwrap();
        assert_eq!(rust.kind(), crate::vault::models::SkillKind::Runtime);
        assert_eq!(rust.kind().badge(), "Runtime");
    }

    #[test]
    fn test_builtin_bundles_integrity() {
        let bundles = get_all_builtin_bundles();
        assert!(bundles.len() >= 6);

        for bundle in &bundles {
            assert!(!bundle.name.is_empty());
            assert!(!bundle.description.is_empty());
            assert!(!bundle.skills.is_empty());
            assert_eq!(bundle.scope, SkillScope::Builtin);

            // Verify all skills in bundle exist in built-in skills
            for skill_name in &bundle.skills {
                assert!(
                    find_builtin_skill(skill_name).is_some(),
                    "Bundle '{}' references non-existent skill '{}'",
                    bundle.name,
                    skill_name
                );
            }
        }

        let nextjs_bundle = find_builtin_bundle("fullstack-nextjs");
        assert!(nextjs_bundle.is_some());
        let nb = nextjs_bundle.unwrap();
        assert!(nb.skills.contains(&"react".to_string()));
        assert!(nb.skills.contains(&"nextjs".to_string()));

        // Verify all 17 official anthropics/skills are present in MiniVault and MiniKit
        for anthropic_skill in [
            "frontend-design",
            "mcp-builder",
            "webapp-testing",
            "skill-creator",
            "doc-coauthoring",
            "web-artifacts-builder",
            "canvas-design",
            "algorithmic-art",
            "theme-factory",
            "slack-gif-creator",
            "claude-api",
            "docx",
            "pdf",
            "pptx",
            "xlsx",
            "brand-guidelines",
            "internal-comms",
        ] {
            assert!(
                find_builtin_skill(anthropic_skill).is_some(),
                "Missing anthropics/skills entry in MiniVault: {}",
                anthropic_skill
            );
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(anthropic_skill)
                    .is_some(),
                "Missing anthropics/skills entry in MiniKit: {}",
                anthropic_skill
            );
        }

        assert!(find_builtin_bundle("anthropic-document-suite").is_some());
        assert!(find_builtin_bundle("anthropic-creative-studio").is_some());
        assert!(find_builtin_bundle("anthropic-agent-engineering").is_some());
        assert!(find_builtin_bundle("minipower-superpowers-suite").is_some());
        assert!(find_builtin_bundle("minicode-orchestrator-suite").is_some());

        // Verify all 8 MiniCode Orchestrator & Subsystem skills are present in MiniVault and MiniKit
        for orchestrator_skill in [
            "ask-user-inquiry",
            "todo-planning",
            "miniblocks-ui",
            "minipubs-delegation",
            "async-dag-orchestration",
            "minitask-runtime",
            "minikit-scaffolding",
            "ast-codegraph-navigation",
        ] {
            assert!(
                find_builtin_skill(orchestrator_skill).is_some(),
                "Missing MiniCode orchestrator skill in MiniVault: {}",
                orchestrator_skill
            );
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(orchestrator_skill)
                    .is_some(),
                "Missing MiniCode orchestrator skill in MiniKit: {}",
                orchestrator_skill
            );
        }

        // Verify all 15 obra/superpowers v7.0.1 skills (plus upstream aliases) are present in MiniVault and MiniKit
        for minipower_skill in [
            "using-minipower",
            "using-superpowers",
            "brainstorming",
            "writing-plans",
            "executing-plans",
            "subagent-driven-development",
            "dispatching-parallel-agents",
            "tdd-workflow",
            "test-driven-development",
            "systematic-debugging",
            "verification-before-completion",
            "requesting-code-review",
            "receiving-code-review",
            "using-git-worktrees",
            "finishing-a-development-branch",
            "writing-skills",
            "diagnosing-minipower",
            "diagnosing-superpowers",
        ] {
            let vault_skill = find_builtin_skill(minipower_skill);
            assert!(
                vault_skill.is_some(),
                "Missing MiniPower/superpowers skill in MiniVault: {}",
                minipower_skill
            );
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(minipower_skill)
                    .is_some(),
                "Missing MiniPower/superpowers skill in MiniKit: {}",
                minipower_skill
            );
        }

        // Verify all 15 juliusbrussee/caveman v4.0 skills + caveman-efficiency-suite bundle are present in MiniVault and MiniKit
        assert!(find_builtin_bundle("caveman-efficiency-suite").is_some());
        for caveman_skill in [
            "caveman",
            "ultracave",
            "megacave",
            "cavecrew",
            "caveman-explore",
            "caveman-commit",
            "caveman-review",
            "caveman-compress",
            "caveman-learn",
            "investigate-first",
            "lean-build",
            "safe-refactor",
            "surgical-patch",
            "verify-and-stop",
            "migration",
        ] {
            assert!(
                find_builtin_skill(caveman_skill).is_some(),
                "Missing juliusbrussee/caveman skill in MiniVault: {}",
                caveman_skill
            );
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(caveman_skill).is_some(),
                "Missing juliusbrussee/caveman skill in MiniKit: {}",
                caveman_skill
            );
        }

        // Verify all 5 dietrichgebert/ponytail skills + ponytail-minimalist-suite bundle are present in MiniVault and MiniKit
        assert!(find_builtin_bundle("ponytail-minimalist-suite").is_some());
        for ponytail_skill in [
            "ponytail",
            "ponytail-review",
            "ponytail-audit",
            "ponytail-debt",
            "ponytail-gain",
        ] {
            assert!(
                find_builtin_skill(ponytail_skill).is_some(),
                "Missing dietrichgebert/ponytail skill in MiniVault: {}",
                ponytail_skill
            );
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(ponytail_skill).is_some(),
                "Missing dietrichgebert/ponytail skill in MiniKit: {}",
                ponytail_skill
            );
        }

        // Verify VoltAgent/awesome-design-md (`design-md`), `awesome-readme`, `skillspector`, and `speckit` skills
        assert!(find_builtin_bundle("awesome-design-and-docs-suite").is_some());
        for design_doc_skill in ["design-md", "awesome-readme", "skillspector", "speckit"] {
            assert!(
                find_builtin_skill(design_doc_skill).is_some(),
                "Missing design/readme skill in MiniVault: {}",
                design_doc_skill
            );
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(design_doc_skill)
                    .is_some(),
                "Missing design/readme skill in MiniKit: {}",
                design_doc_skill
            );
        }

        // Verify all 5 native MiniBrowse skills + minibrowse-automation-suite bundle
        assert!(find_builtin_bundle("minibrowse-automation-suite").is_some());
        for mb_skill in [
            "minibrowse-spaces",
            "browser-hitl-auth",
            "skill-forge-web",
            "structured-web-extract",
            "minibrowse-visual-qa",
        ] {
            let s = find_builtin_skill(mb_skill)
                .unwrap_or_else(|| panic!("Missing native MiniBrowse skill: {mb_skill}"));
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(mb_skill).is_some(),
                "Missing native MiniBrowse skill in MiniKit: {mb_skill}"
            );
            let report = crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
            assert_eq!(
                report.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "Built-in skill '{mb_skill}' must pass SkillSpector with Safe recommendation: {:?}",
                report.findings
            );
        }

        // Verify native `mini-review` precision code review skill + automatic `power_review` tool promotion
        let mr = find_builtin_skill("mini-review")
            .expect("Missing built-in `mini-review` skill in MiniVault");
        assert_eq!(mr.kind(), crate::vault::models::SkillKind::Workflow);
        assert!(
            mr.frontmatter
                .allowed_tools
                .iter()
                .any(|t| t == "power_review"),
            "`mini-review` must declare `power_review` in allowed_tools for sticky auto-promotion"
        );
        assert!(
            crate::tools::minikit::builtin_skills::find_builtin_skill("mini-review").is_some(),
            "Missing built-in `mini-review` skill in MiniKit"
        );
        let mr_scan = crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&mr, None);
        assert_eq!(
            mr_scan.recommendation,
            crate::vault::skillspector::InstallRecommendation::Safe,
            "Built-in skill 'mini-review' must pass SkillSpector with Safe recommendation: {:?}",
            mr_scan.findings
        );

        // Verify BM25F auto-promotes `power_review` on a standalone PR/code review prompt without an active plan
        // and does NOT false-positive activate `docx` on "uncommitted changes"
        let tmp = tempfile::tempdir().expect("tempdir");
        let vstore = crate::vault::store::VaultStore::new(tmp.path());
        let review_prompt = "Review my uncommitted changes carefully for bugs, security issues, repo rule violations, and behavioral impact.";
        let auto_tools = vstore.collect_active_skill_allowed_tools(
            Some(review_prompt),
            None,
            &Vec::<String>::new(),
        );
        assert!(
            auto_tools.iter().any(|t| t == "power_review"),
            "standalone code review prompt must auto-promote `power_review` via mini-review skill, got: {:?}",
            auto_tools
        );
        let (_, activated) = vstore
            .format_dynamic_turn_skills_with_names(
                Some(review_prompt),
                None,
                &Vec::<String>::new(),
                &[],
            )
            .expect("expected dynamic turn skill activation");
        assert!(
            activated.iter().any(|s| s == "mini-review"),
            "expected `mini-review` to activate on code review prompt, got: {:?}",
            activated
        );
        assert!(
            !activated.iter().any(|s| s == "docx"),
            "`docx` must NOT false-positive activate on code review prompt, got: {:?}",
            activated
        );
    }

    #[test]
    fn test_native_karpathy_common_ground_and_skill_seeker_builtins() {
        for native_skill in ["karpathy-guidelines", "common-ground", "skill-seeker"] {
            let s = find_builtin_skill(native_skill)
                .unwrap_or_else(|| panic!("Missing built-in `{native_skill}` skill in MiniVault"));
            assert_eq!(s.kind(), crate::vault::models::SkillKind::Workflow);
            let scan = crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
            assert_eq!(
                scan.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "Built-in skill '{native_skill}' must pass SkillSpector with Safe recommendation: {:?}",
                scan.findings
            );
        }

        // Verify BM25F auto-promotes `vault_seek` / `vault_export` when prompt asks for docs-vs-code conflicts or skill export
        let tmp = tempfile::tempdir().expect("tempdir");
        let vstore = crate::vault::store::VaultStore::new(tmp.path());
        let tools = vstore.collect_active_skill_allowed_tools(
            Some("Run skill-seeker to check docs conflict and export skills to cursor mdc"),
            None,
            &Vec::<String>::new(),
        );
        assert!(
            tools.iter().any(|t| t == "vault_seek") && tools.iter().any(|t| t == "vault_export"),
            "Expected skill-seeker to auto-promote vault_seek & vault_export, got: {:?}",
            tools
        );
    }

    #[test]
    fn test_native_gsap_fullstack_composio_and_karpathy_packs() {
        // 1. Verify all 4 curated bundles exist and resolve cleanly
        for bundle_name in [
            "gsap-animation-suite",
            "fullstack-specialists-suite",
            "awesome-dev-workflows-suite",
            "karpathy-discipline-suite",
        ] {
            let bundle = find_builtin_bundle(bundle_name)
                .unwrap_or_else(|| panic!("Missing built-in bundle: {bundle_name}"));
            assert!(!bundle.skills.is_empty());
            for skill_name in &bundle.skills {
                assert!(
                    find_builtin_skill(skill_name).is_some(),
                    "Bundle '{bundle_name}' references missing skill '{skill_name}'"
                );
            }
        }

        // 2. Verify alias lookup (`gsap-core` -> `gsap`) & `karpathy-guidelines` always_apply
        let gsap_core = find_builtin_skill("gsap-core").expect("gsap-core alias must resolve");
        assert_eq!(gsap_core.name, "gsap");
        assert!(gsap_core
            .instructions
            .contains("## Reference Routing Table"));

        let karpathy = find_builtin_skill("karpathy-guidelines").expect("karpathy-guidelines");
        assert!(
            karpathy.frontmatter.always_apply,
            "karpathy-guidelines must be always_apply so engineering discipline runs automatically"
        );

        // 3. Scan EVERY skill in all 3 modular packs + upgraded core skills with SkillSpector
        let mut pack_skills: Vec<&str> = vec!["gsap", "karpathy-guidelines"];
        for pack in crate::vault::builtin_packs::ALL_PACK_SKILLS {
            for def in *pack {
                pack_skills.push(def.name);
            }
        }
        assert!(
            pack_skills.len() >= 42,
            "Expected >= 42 skills across GSAP, Fullstack, Composio, and Karpathy packs, got {}",
            pack_skills.len()
        );
        for name in &pack_skills {
            let s = find_builtin_skill(name)
                .unwrap_or_else(|| panic!("Missing pack skill in MiniVault: {name}"));
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(name).is_some(),
                "Missing pack skill in MiniKit adapter: {name}"
            );
            let report = crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
            assert_eq!(
                report.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "Built-in pack skill '{name}' failed SkillSpector gate: {:?}",
                report.findings
            );
        }

        // 4. Verify set-theoretic auto-activation on a React + GSAP project (and zero false positives)
        let gsap_ws = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            gsap_ws.path().join("package.json"),
            r#"{"name":"motion-app","dependencies":{"react":"^19.0.0","gsap":"^3.13.0","@gsap/react":"^2.1.2"}}"#,
        )
        .unwrap();
        let gsap_store = crate::vault::store::VaultStore::new(gsap_ws.path())
            .with_custom_global_vault(gsap_ws.path().join("global"));
        let synced = gsap_store.sync_project_active_skills::<&str>(&[]);
        assert!(synced.contains(&"gsap".to_string()));
        assert!(synced.contains(&"react".to_string()));
        assert!(synced.contains(&"karpathy-guidelines".to_string()));
        assert!(!synced.contains(&"kubernetes".to_string()));
        assert!(!synced.contains(&"django".to_string()));
        assert!(!synced.contains(&"cpp".to_string()));

        // Plain React project WITHOUT gsap must NOT auto-activate gsap
        let plain_ws = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            plain_ws.path().join("package.json"),
            r#"{"name":"plain-react","dependencies":{"react":"^19.0.0"}}"#,
        )
        .unwrap();
        let plain_store = crate::vault::store::VaultStore::new(plain_ws.path())
            .with_custom_global_vault(plain_ws.path().join("global"));
        let plain_synced = plain_store.sync_project_active_skills::<&str>(&[]);
        assert!(!plain_synced.contains(&"gsap".to_string()));

        // 5. Verify fresh workspace folds disjoint Reference skills instead of bloating static prompt
        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));
        let fresh_ctx = empty_store.format_prompt_skills_context::<&str>(None, None, &[]);
        assert!(fresh_ctx.contains("cross-stack-references"));
        assert!(fresh_ctx.contains("karpathy-guidelines"));
        assert!(!fresh_ctx.contains("`php-laravel`"));
        assert!(!fresh_ctx.contains("`gsap-utils`"));

        // 6. Verify BM25F auto-activates canonical consolidated skills on demand without any /commands
        let scroll_active = gsap_store.resolve_turn_active_skills::<&str>(
            "Fix our ScrollTrigger pinned section scrub vs toggleActions conflict",
            None,
            &[],
        );
        assert!(
            scroll_active.iter().any(|s| s == "gsap"),
            "Expected canonical `gsap` (gsap-scrolltrigger alias) auto-activation, got: {:?}",
            scroll_active
        );

        let fool_active = empty_store.resolve_turn_active_skills::<&str>(
            "Run a pre-mortem and devil's advocate critique on this architecture before we build",
            None,
            &[],
        );
        assert!(
            fool_active.iter().any(|s| s == "mini-review"),
            "Expected canonical `mini-review` (the-fool alias) auto-activation, got: {:?}",
            fool_active
        );

        let changelog_active = empty_store.resolve_turn_active_skills::<&str>(
            "Generate user-facing changelog and release notes from git log since v0.6.0",
            None,
            &[],
        );
        assert!(
            changelog_active.iter().any(|s| s == "technical-writing"),
            "Expected canonical `technical-writing` (changelog-generator alias) auto-activation, got: {:?}",
            changelog_active
        );

        let trace_active = empty_store.resolve_turn_active_skills::<&str>(
            "Use root-cause-tracing to trace backwards through the call chain and add defense in depth",
            None,
            &[],
        );
        assert!(
            trace_active.iter().any(|s| s == "systematic-debugging"),
            "Expected canonical `systematic-debugging` (root-cause-tracing alias) auto-activation, got: {:?}",
            trace_active
        );
    }

    #[test]
    fn test_native_effective_html_taste_openmotion_and_mattpocock_packs() {
        // 1. Verify all 4 new bundles exist and every referenced skill resolves
        for bundle_name in [
            "effective-html-suite",
            "taste-frontend-suite",
            "openmotion-studio-suite",
            "mattpocock-engineering-suite",
        ] {
            let bundle = find_builtin_bundle(bundle_name)
                .unwrap_or_else(|| panic!("Missing built-in bundle: {bundle_name}"));
            assert!(!bundle.skills.is_empty());
            for skill_name in &bundle.skills {
                assert!(
                    find_builtin_skill(skill_name).is_some(),
                    "Bundle '{bundle_name}' references missing skill '{skill_name}'"
                );
            }
        }

        // 2. Verify all 28 new skills exist in MiniVault + MiniKit and pass SkillSpector `Safe`
        let new_packs: &[&[BuiltinSkillDef]] = &[
            crate::vault::builtin_packs::effective_html::EFFECTIVE_HTML_PACK_SKILLS,
            crate::vault::builtin_packs::taste::TASTE_PACK_SKILLS,
            crate::vault::builtin_packs::openmotion::OPENMOTION_PACK_SKILLS,
            crate::vault::builtin_packs::mattpocock::MATTPOCOCK_PACK_SKILLS,
        ];
        let mut count = 0usize;
        for pack in new_packs {
            for def in *pack {
                count += 1;
                let s = find_builtin_skill(def.name)
                    .unwrap_or_else(|| panic!("Missing pack skill in MiniVault: {}", def.name));
                assert!(
                    crate::tools::minikit::builtin_skills::find_builtin_skill(def.name).is_some(),
                    "Missing pack skill in MiniKit adapter: {}",
                    def.name
                );
                let report =
                    crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
                assert_eq!(
                    report.recommendation,
                    crate::vault::skillspector::InstallRecommendation::Safe,
                    "Built-in skill '{}' failed SkillSpector gate: {:?}",
                    def.name,
                    report.findings
                );
            }
        }
        assert_eq!(count, 28, "Expected 28 skills across the 4 new packs");

        // 3. Verify `Motion.md` workspace auto-activates `openmotion` via set-inclusion (and not on non-motion repos)
        let motion_ws = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            motion_ws.path().join("Motion.md"),
            "# Product Launch Reel\n1920x1080 60fps\n",
        )
        .unwrap();
        let motion_store = crate::vault::store::VaultStore::new(motion_ws.path())
            .with_custom_global_vault(motion_ws.path().join("global"));
        let motion_synced = motion_store.sync_project_active_skills::<&str>(&[]);
        assert!(
            motion_synced.contains(&"openmotion".to_string()),
            "Workspace with Motion.md should auto-sync `openmotion`, got: {:?}",
            motion_synced
        );

        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));
        let empty_synced = empty_store.sync_project_active_skills::<&str>(&[]);
        assert!(!empty_synced.contains(&"openmotion".to_string()));
        assert!(!empty_synced.contains(&"html-wireframe".to_string()));
        assert!(!empty_synced.contains(&"grill-me".to_string()));

        // 4. Verify Reference Routing Tables on hubs (`html`, `design-taste-frontend`, `openmotion`)
        for hub in ["html", "design-taste-frontend", "openmotion"] {
            let s = find_builtin_skill(hub).expect("hub skill");
            assert!(
                s.instructions.contains("## Reference Routing Table"),
                "Hub skill '{hub}' should expose a Reference Routing Table"
            );
        }

        // 5. Verify zero-command BM25F automatic activation on natural-language prompts
        for (prompt, expected_skill) in [
            (
                "Create a low-fidelity html-wireframe skeleton to validate navigation hierarchy",
                "html-wireframe",
            ),
            (
                "Draw an interactive SVG html-diagram showing our event-driven system architecture",
                "html-diagram",
            ),
            (
                "Build a premium landing page following design-taste-frontend anti-slop rules",
                "design-taste-frontend",
            ),
            (
                "Use openmotion-recreate to reverse engineer this reference video into Motion.md",
                "openmotion-recreate",
            ),
            (
                "Please grill-me on this migration plan and walk every branch before we code",
                "grill-me",
            ),
            (
                "Run improve-codebase-architecture to survey shallow modules and git churn hotspots",
                "improve-codebase-architecture",
            ),
            (
                "Implement this feature using tdd-vertical-slices one behavioral test at the seam at a time",
                "tdd-vertical-slices",
            ),
            (
                "Write a session handoff document so another agent can resume cleanly",
                "handoff",
            ),
        ] {
            let active = empty_store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            let canon = canonical_skill_name(expected_skill);
            assert!(
                active.iter().any(|s| s == &canon),
                "Prompt {:?} should auto-activate '{}' (canonical '{}'), got: {:?}",
                prompt,
                expected_skill,
                canon,
                active
            );
        }
    }

    #[test]
    fn test_core_impeccable_motion_design_md_and_taste_subsystem() {
        // 1. Verify all 3 new core bundles exist and all referenced skills resolve
        for bundle_name in [
            "impeccable-design-suite",
            "motion-skills-suite",
            "core-design-and-motion-suite",
        ] {
            let bundle = find_builtin_bundle(bundle_name)
                .unwrap_or_else(|| panic!("Missing core bundle: {bundle_name}"));
            assert!(!bundle.skills.is_empty());
            for skill_name in &bundle.skills {
                assert!(
                    find_builtin_skill(skill_name).is_some(),
                    "Bundle '{bundle_name}' references missing skill '{skill_name}'"
                );
            }
        }

        // 2. Verify all 14 new Impeccable + Motion-Skills built-ins pass SkillSpector `Safe`
        let core_packs: &[&[BuiltinSkillDef]] = &[
            crate::vault::builtin_packs::impeccable::IMPECCABLE_PACK_SKILLS,
            crate::vault::builtin_packs::motion_skills::MOTION_SKILLS_PACK,
        ];
        let mut count = 0usize;
        for pack in core_packs {
            for def in *pack {
                count += 1;
                let s = find_builtin_skill(def.name)
                    .unwrap_or_else(|| panic!("Missing core skill in MiniVault: {}", def.name));
                assert!(
                    crate::tools::minikit::builtin_skills::find_builtin_skill(def.name).is_some(),
                    "Missing core skill in MiniKit: {}",
                    def.name
                );
                let report =
                    crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
                assert_eq!(
                    report.recommendation,
                    crate::vault::skillspector::InstallRecommendation::Safe,
                    "Core skill '{}' failed SkillSpector gate: {:?}",
                    def.name,
                    report.findings
                );
            }
        }
        assert_eq!(
            count, 14,
            "Expected 14 skills across Impeccable + Motion-Skills"
        );

        // 3. Verify hubs expose Reference Routing Tables and auto-promote core design tools
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = crate::vault::store::VaultStore::new(tmp.path())
            .with_custom_global_vault(tmp.path().join("global"));

        let imp_tools = store.collect_active_skill_allowed_tools(
            Some("Run an impeccable design audit and check wcag contrast before shipping"),
            None,
            &Vec::<String>::new(),
        );
        assert!(
            imp_tools.iter().any(|t| t == "design_audit")
                && imp_tools.iter().any(|t| t == "design_system"),
            "Impeccable prompt must auto-promote design_audit & design_system, got: {:?}",
            imp_tools
        );

        let motion_tools = store.collect_active_skill_allowed_tools(
            Some("Tune spring physics and easing curves using motion-design-fundamentals"),
            None,
            &Vec::<String>::new(),
        );
        assert!(
            motion_tools.iter().any(|t| t == "design_motion"),
            "Motion prompt must auto-promote design_motion, got: {:?}",
            motion_tools
        );

        // 4. Verify zero-command BM25F automatic activation on specialized Impeccable & Motion prompts
        for (prompt, expected_skill) in [
            (
                "Run impeccable-critique with Nielsen heuristics to review UX cognitive load",
                "impeccable-critique",
            ),
            (
                "Run impeccable-harden to fix empty states, RTL layout, and modal focus traps",
                "impeccable-harden",
            ),
            (
                "Create kinetic-typography masked line reveals for our hero headline",
                "kinetic-typography",
            ),
            (
                "Build a seamless-loop-motion infinite marquee with zero frame stutter",
                "seamless-loop-motion",
            ),
            (
                "Write a Manim mathematical animation with MathTex and ValueTracker",
                "manim-animation",
            ),
        ] {
            let active = store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            let canon = canonical_skill_name(expected_skill);
            assert!(
                active.iter().any(|s| s == &canon),
                "Prompt {:?} should auto-activate '{}' (canonical '{}'), got: {:?}",
                prompt,
                expected_skill,
                canon,
                active
            );
        }
    }

    #[test]
    fn test_motion_remotion_lottie_diagram_drawio_and_kubai_icons_packs() {
        // 1. Verify both new bundles exist and every referenced skill resolves
        for bundle_name in ["motion-and-remotion-suite", "diagrams-and-icons-suite"] {
            let bundle = find_builtin_bundle(bundle_name)
                .unwrap_or_else(|| panic!("Missing built-in bundle: {bundle_name}"));
            assert!(!bundle.skills.is_empty());
            for skill_name in &bundle.skills {
                assert!(
                    find_builtin_skill(skill_name).is_some(),
                    "Bundle '{bundle_name}' references missing skill '{skill_name}'"
                );
            }
        }

        // 2. Verify all 11 new skills exist in MiniVault + MiniKit and pass SkillSpector `Safe`
        let new_packs: &[&[BuiltinSkillDef]] = &[
            crate::vault::builtin_packs::motion_video::MOTION_VIDEO_PACK_SKILLS,
            crate::vault::builtin_packs::diagrams_icons::DIAGRAMS_ICONS_PACK_SKILLS,
        ];
        let mut count = 0usize;
        for pack in new_packs {
            for def in *pack {
                count += 1;
                let s = find_builtin_skill(def.name)
                    .unwrap_or_else(|| panic!("Missing pack skill in MiniVault: {}", def.name));
                assert!(
                    crate::tools::minikit::builtin_skills::find_builtin_skill(def.name).is_some(),
                    "Missing pack skill in MiniKit: {}",
                    def.name
                );
                let report =
                    crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
                assert_eq!(
                    report.recommendation,
                    crate::vault::skillspector::InstallRecommendation::Safe,
                    "Built-in skill '{}' failed SkillSpector gate: {:?}",
                    def.name,
                    report.findings
                );
            }
        }
        assert_eq!(
            count, 11,
            "Expected 11 skills across Motion/Remotion/Lottie/Diagrams/Icons"
        );

        // 3. Verify stack-token auto-activation for Motion, Remotion, Lottie, and `.drawio` files
        let motion_ws = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            motion_ws.path().join("package.json"),
            r#"{"name":"video-app","dependencies":{"framer-motion":"^12.0.0","remotion":"^4.0.0","@lottiefiles/dotlottie-react":"^0.12.0"}}"#,
        )
        .unwrap();
        std::fs::write(motion_ws.path().join("architecture.drawio"), "<mxfile/>").unwrap();
        let ws_store = crate::vault::store::VaultStore::new(motion_ws.path())
            .with_custom_global_vault(motion_ws.path().join("global"));
        let synced = ws_store.sync_project_active_skills(&["architecture.drawio"]);
        assert!(
            synced.contains(&"web-motion-and-3d".to_string()),
            "Expected canonical `web-motion-and-3d` (motion + lottie), got: {:?}",
            synced
        );
        assert!(
            synced.contains(&"remotion".to_string()),
            "Expected canonical `remotion`, got: {:?}",
            synced
        );
        assert!(
            synced.contains(&"diagrams-and-visual-docs".to_string()),
            "Expected canonical `diagrams-and-visual-docs` (drawio-diagram), got: {:?}",
            synced
        );

        // Verify zero bloat on an unrelated fresh workspace
        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));
        let empty_synced = empty_store.sync_project_active_skills::<&str>(&[]);
        for skill in [
            "web-motion-and-3d",
            "remotion",
            "diagrams-and-visual-docs",
            "data-visualization-and-icons",
        ] {
            assert!(!empty_synced.contains(&skill.to_string()));
        }

        // 4. Verify zero-command BM25F automatic activation on natural-language prompts
        for (prompt, expected_skill) in [
            (
                "Migrate our Framer Motion AnimatePresence and layoutId tabs to motion/react with LazyMotion",
                "motion",
            ),
            (
                "Create a Remotion composition using useCurrentFrame and clamped interpolate without CSS transitions",
                "remotion",
            ),
            (
                "Add TikTok-style word-level subtitles using remotion-captions createTikTokStyleCaptions",
                "remotion-captions",
            ),
            (
                "Apply the LottieFiles motion-design-skill 8-step motion checklist and dotlottie-react player",
                "lottie-motion-design",
            ),
            (
                "Generate an editorial Sankey diagram-design SVG with no Mermaid slop",
                "diagram-design",
            ),
            (
                "Generate an editable architecture.drawio mxGraphModel XML diagram with orthogonalEdgeStyle",
                "drawio-diagram",
            ),
            (
                "Draw a consistent 24x24 layered duotone animated SVG icon set following kubai-icons",
                "kubai-icons",
            ),
        ] {
            let active = empty_store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            let canon = canonical_skill_name(expected_skill);
            assert!(
                active.iter().any(|s| s == &canon),
                "Prompt {:?} should auto-activate '{}' (canonical '{}'), got: {:?}",
                prompt,
                expected_skill,
                canon,
                active
            );
        }
    }

    #[test]
    fn test_six_core_superpowers_pack_tools_and_engines() {
        // 1. Verify core-superpowers-suite bundle & all 6 core superpower skills exist and pass SkillSpector `Safe`
        let bundle = find_builtin_bundle("core-superpowers-suite")
            .expect("Missing bundle core-superpowers-suite");
        for skill_name in &bundle.skills {
            let skill = find_builtin_skill(skill_name)
                .unwrap_or_else(|| panic!("Missing core superpower in MiniVault: {skill_name}"));
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(skill_name).is_some(),
                "Missing core superpower in MiniKit: {skill_name}"
            );
            let report =
                crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&skill, None);
            assert_eq!(
                report.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "Core superpower '{}' failed SkillSpector gate: {:?}",
                skill_name,
                report.findings
            );
        }

        // 2. Verify zero bloat on unrelated fresh workspace (only always_apply karpathy-guidelines syncs)
        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));
        let synced = empty_store.sync_project_active_skills::<&str>(&[]);
        assert!(synced.contains(&"karpathy-guidelines".to_string()));
        for opt_skill in [
            "i-have-adhd",
            "rea-evidence-engineering",
            "agentic-best-practices",
            "frontend-checklist",
        ] {
            assert!(
                !synced.contains(&opt_skill.to_string()),
                "Fresh workspace should not eagerly sync episodic/domain workflow '{opt_skill}'"
            );
        }

        // 3. Verify automatic zero-command BM25F activation on natural-language prompts
        for (prompt, expected_skill) in [
            (
                "I have ADHD — keep steps action-first with zero fluff and one next step",
                "i-have-adhd",
            ),
            (
                "Reverse engineer this artifact using REA power_evidence obligation ledger and verify reconstruction",
                "rea-evidence-engineering",
            ),
            (
                "Apply claude-code-best-practice context rot subagent isolation and lean rules hygiene",
                "agentic-best-practices",
            ),
            (
                "Run the Front-End Checklist SEO, meta tags, accessibility, and security audit before launch",
                "frontend-checklist",
            ),
            (
                "Design a high-craft anti-slop landing page using taste-skill dials",
                "design-taste-frontend",
            ),
        ] {
            let active = empty_store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            let canon = canonical_skill_name(expected_skill);
            assert!(
                active.iter().any(|s| s == &canon),
                "Prompt {:?} should auto-activate '{}' (canonical '{}'), got: {:?}",
                prompt,
                expected_skill,
                canon,
                active
            );
        }
    }

    #[test]
    fn test_anthropic_frontend_design_and_embedded_md_jeffallan_composio_skills() {
        // 1. Verify upgraded Anthropic frontend-design SKILL.md (v3.0.0) & all 14 newly embedded .md skills
        let frontend = find_builtin_skill("frontend-design").expect("frontend-design");
        assert!(frontend.instructions.contains("anthropics/skills"));
        assert!(frontend.instructions.contains("design_system"));
        assert!(frontend.instructions.contains("design_audit"));

        let embedded_md_skills = [
            "frontend-design",
            "rails",
            "flask",
            "spark-engineer",
            "embedded-systems",
            "prompt-engineer",
            "llm-architect",
            "fine-tuning-expert",
            "cloud-architect",
            "test-master",
            "debugging-wizard",
            "secure-code-guardian",
            "d3-visualization",
            "meeting-insights-analyzer",
            "markdown-to-epub",
        ];
        for name in embedded_md_skills {
            let s = find_builtin_skill(name)
                .unwrap_or_else(|| panic!("Missing embedded SKILL.md in MiniVault: {name}"));
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(name).is_some(),
                "Missing embedded SKILL.md in MiniKit: {name}"
            );
            let report = crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
            assert_eq!(
                report.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "Embedded SKILL.md '{name}' failed SkillSpector gate: {:?}",
                report.findings
            );
        }

        // 2. Verify stack-token auto-activation (Flask + D3 + Rails glob) and zero bloat on fresh workspace
        let ws = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            ws.path().join("requirements.txt"),
            "flask==3.0.0\npyspark==3.5.0\n",
        )
        .unwrap();
        std::fs::write(
            ws.path().join("package.json"),
            r#"{"name":"viz","dependencies":{"d3":"^7.9.0"}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(ws.path().join("config")).unwrap();
        std::fs::write(
            ws.path().join("config/routes.rb"),
            "Rails.application.routes.draw {}\n",
        )
        .unwrap();
        let store = crate::vault::store::VaultStore::new(ws.path())
            .with_custom_global_vault(ws.path().join("global"));
        let synced = store.sync_project_active_skills(&["config/routes.rb"]);
        assert!(synced.contains(&"flask".to_string()));
        assert!(
            synced.contains(&"data-ml".to_string()),
            "Expected canonical `data-ml` (spark-engineer alias), got: {:?}",
            synced
        );
        assert!(
            synced.contains(&"data-visualization-and-icons".to_string()),
            "Expected canonical `data-visualization-and-icons` (d3-visualization alias), got: {:?}",
            synced
        );
        assert!(synced.contains(&"rails".to_string()));

        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));
        let empty_synced = empty_store.sync_project_active_skills::<&str>(&[]);
        for name in embedded_md_skills {
            assert!(
                !empty_synced.contains(&name.to_string()),
                "Fresh workspace should not eagerly sync '{name}'"
            );
        }

        // 3. Verify natural-language zero-command BM25F auto-activation
        for (prompt, expected) in [
            (
                "Use frontend-design to craft a distinctive editorial landing page without generic fonts",
                "frontend-design",
            ),
            (
                "Optimize ActiveRecord N+1 queries and Hotwire Turbo Frames in our Ruby on Rails app",
                "rails",
            ),
            (
                "Structure a Flask application factory with modular Blueprints and Gunicorn",
                "flask",
            ),
            (
                "Eliminate PySpark data skew and Python UDF overhead using Spark SQL broadcast joins",
                "spark-engineer",
            ),
            (
                "Write a zero-heap STM32 FreeRTOS DMA ISR driver with volatile MMIO registers",
                "embedded-systems",
            ),
            (
                "Design a golden eval set and structured prompt engineering rubric defending against prompt injection",
                "prompt-engineer",
            ),
            (
                "Design a production llm-architect gateway with model routing, token budgets, and observability",
                "llm-architect",
            ),
            (
                "Run QLoRA PEFT fine-tuning with dataset deduplication and contamination guards",
                "fine-tuning-expert",
            ),
            (
                "Design a multi-cloud landing zone with FinOps governance and RPO/RTO disaster recovery",
                "cloud-architect",
            ),
            (
                "Build a test-master property-based and contract testing pyramid for our API",
                "test-master",
            ),
            (
                "Use git bisect, CPU flamegraphs, and heap snapshots to isolate this deadlock and memory leak",
                "debugging-wizard",
            ),
            (
                "Audit our auth endpoints with secure-code-guardian against IDOR, SSRF, XSS, and SQL injection",
                "secure-code-guardian",
            ),
            (
                "Build an interactive responsive D3.js treemap and force graph chart with d3-visualization",
                "d3-visualization",
            ),
            (
                "Analyze this meeting transcript with meeting-insights-analyzer to extract action items and decisions",
                "meeting-insights-analyzer",
            ),
            (
                "Convert our Markdown manuscript folder to a validated EPUB3 ebook using pandoc markdown-to-epub",
                "markdown-to-epub",
            ),
        ] {
            let active = empty_store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            let canon = canonical_skill_name(expected);
            assert!(
                active.iter().any(|s| s == &canon),
                "Prompt {:?} should auto-activate '{}' (canonical '{}'), got: {:?}",
                prompt,
                expected,
                canon,
                active
            );
        }
    }

    #[test]
    fn test_extended_core_superpowers_bla_planning_humanizer_improve_markdowner_fast_unslop() {
        // 1. Verify all 7 newly embedded Core Superpower SKILL.md files + deepened REA exist in MiniVault & MiniKit and pass SkillSpector `Safe`
        let new_core_skills = [
            "bla-hardening",
            "planning-with-files",
            "humanizer",
            "shadcn-improve",
            "markdowner",
            "fast-anything",
            "unslop-anything",
            "rea-evidence-engineering",
        ];
        let bundle = find_builtin_bundle("core-superpowers-suite")
            .expect("Missing bundle core-superpowers-suite");
        assert!(
            bundle.skills.len() >= 14,
            "core-superpowers-suite should unite all 14 flagship core superpowers, got {}",
            bundle.skills.len()
        );
        for name in new_core_skills {
            assert!(
                bundle.skills.iter().any(|s| s == name),
                "core-superpowers-suite must include '{name}'"
            );
            let s = find_builtin_skill(name)
                .unwrap_or_else(|| panic!("Missing core superpower in MiniVault: {name}"));
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(name).is_some(),
                "Missing core superpower in MiniKit: {name}"
            );
            let report = crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
            assert_eq!(
                report.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "Core superpower '{name}' failed SkillSpector gate: {:?}",
                report.findings
            );
        }

        // Verify deepened REA skill includes correlate + harden_audit
        let rea = find_builtin_skill("rea-evidence-engineering").expect("rea-evidence-engineering");
        assert!(rea.instructions.contains("correlate"));
        assert!(rea.instructions.contains("harden_audit"));

        // 2. Verify zero eager-sync bloat on unrelated fresh workspace
        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));
        let synced = empty_store.sync_project_active_skills::<&str>(&[]);
        for name in new_core_skills {
            assert!(
                !synced.contains(&name.to_string()),
                "Fresh workspace should not eagerly sync episodic superpower '{name}'"
            );
        }

        // 3. Verify zero-command natural-language BM25F auto-activation + tool auto-promotion
        for (prompt, expected_skill, expected_tool) in [
            (
                "Run bla-hardening Counter-REA release exposure audit to strip sourcemaps and check Electron Fuses",
                "bla-hardening",
                "power_evidence",
            ),
            (
                "Use planning-with-files task_plan.md findings.md progress.md 2-action rule and 5-question reboot test",
                "planning-with-files",
                "power_diagnose",
            ),
            (
                "Humanize this article with humanizer to remove AI writing patterns and Wikipedia signs of AI writing",
                "humanizer",
                "design_audit",
            ),
            (
                "Run shadcn-improve advisor executor read-only codebase audit and isolated worktree improvement plan",
                "shadcn-improve",
                "power_worktree_task",
            ),
            (
                "Use markdowner website to markdown to crawl subpages and extract clean detailed markdown",
                "markdowner",
                "webfetch",
            ),
            (
                "Run fast-anything power_perf hotspot scan verify parity and interleaved benchmark speedup",
                "fast-anything",
                "power_perf",
            ),
            (
                "Run unslop-anything 24-point UI doctor to remove UI slop and dead buttons in our mobile app",
                "unslop-anything",
                "design_audit",
            ),
            (
                "Correlate static vs runtime endpoints in REA power_evidence obligation ledger",
                "rea-evidence-engineering",
                "power_evidence",
            ),
        ] {
            let active = empty_store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            let canon = canonical_skill_name(expected_skill);
            assert!(
                active.iter().any(|s| s == &canon),
                "Prompt {:?} should auto-activate '{}' (canonical '{}'), got: {:?}",
                prompt,
                expected_skill,
                canon,
                active
            );
            let tools = empty_store.collect_active_skill_allowed_tools(
                Some(prompt),
                None,
                &Vec::<String>::new(),
            );
            assert!(
                tools.iter().any(|t| t == expected_tool),
                "Prompt {:?} should auto-promote '{}', got: {:?}",
                prompt,
                expected_tool,
                tools
            );
        }
    }

    #[test]
    fn test_beautiful_rust_rust_anything_hallmark_scroll_world_jakub_and_cloner_packs() {
        // 1. Verify all 3 new bundles exist and every referenced skill resolves
        for bundle_name in [
            "beautiful-rust-suite",
            "jakub-interfaces-suite",
            "web-craft-and-cloning-suite",
        ] {
            let bundle = find_builtin_bundle(bundle_name)
                .unwrap_or_else(|| panic!("Missing built-in bundle: {bundle_name}"));
            assert!(!bundle.skills.is_empty());
            for skill_name in &bundle.skills {
                assert!(
                    find_builtin_skill(skill_name).is_some(),
                    "Bundle '{bundle_name}' references missing skill '{skill_name}'"
                );
            }
        }

        // 2. Verify all 23 new embedded SKILL.md skills exist in MiniVault + MiniKit and pass SkillSpector `Safe`
        let new_packs: &[&[BuiltinSkillDef]] = &[
            crate::vault::builtin_packs::rust_craft::RUST_CRAFT_PACK_SKILLS,
            crate::vault::builtin_packs::web_craft::WEB_CRAFT_PACK_SKILLS,
            crate::vault::builtin_packs::jakub_interfaces::JAKUB_INTERFACES_PACK_SKILLS,
        ];
        let mut count = 0usize;
        let mut all_names: Vec<&str> = Vec::new();
        for pack in new_packs {
            for def in *pack {
                count += 1;
                all_names.push(def.name);
                let s = find_builtin_skill(def.name)
                    .unwrap_or_else(|| panic!("Missing skill in MiniVault: {}", def.name));
                assert!(
                    crate::tools::minikit::builtin_skills::find_builtin_skill(def.name).is_some(),
                    "Missing skill in MiniKit: {}",
                    def.name
                );
                let report =
                    crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
                assert_eq!(
                    report.recommendation,
                    crate::vault::skillspector::InstallRecommendation::Safe,
                    "Built-in skill '{}' failed SkillSpector gate: {:?}",
                    def.name,
                    report.findings
                );
            }
        }
        assert_eq!(
            count, 23,
            "Expected 23 new skills across Rust Craft (4), Web Craft (3), and Jakub Interfaces (16)"
        );

        // 3. Verify Rust workspace auto-syncs `rust-best-practices` without bloating episodic workflows,
        //    and fresh empty workspace syncs NONE of the 23 new skills.
        let rust_ws = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            rust_ws.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(rust_ws.path().join("src")).unwrap();
        std::fs::write(rust_ws.path().join("src/lib.rs"), "pub fn ok() {}\n").unwrap();
        let rust_store = crate::vault::store::VaultStore::new(rust_ws.path())
            .with_custom_global_vault(rust_ws.path().join("global"));
        let rust_synced = rust_store.sync_project_active_skills(&["Cargo.toml", "src/lib.rs"]);
        assert!(
            rust_synced.contains(&"rust-engineering".to_string()),
            "Rust workspace should auto-sync canonical `rust-engineering` (`rust-best-practices` alias), got: {:?}",
            rust_synced
        );
        assert!(!rust_synced.contains(&"hallmark".to_string()));
        assert!(!rust_synced.contains(&"scroll-world".to_string()));
        assert!(!rust_synced.contains(&"clone-website".to_string()));
        assert!(!rust_synced.contains(&"better-interface".to_string()));

        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));
        let empty_synced = empty_store.sync_project_active_skills::<&str>(&[]);
        for name in &all_names {
            assert!(
                !empty_synced.contains(&(*name).to_string()),
                "Fresh workspace must not eagerly sync '{name}'"
            );
        }

        // 4. Verify natural-language zero-command BM25F auto-activation across all 6 repositories
        for (prompt, expected) in [
            (
                "Apply rust-best-practices Beautiful Rust guidelines to eliminate borrow-checker clones and bool flags",
                "rust-best-practices",
            ),
            (
                "Run rust-review to audit this Rust crate for soundness, API guidelines, and clippy lints",
                "rust-review",
            ),
            (
                "Use rust-port to translate this C and Python module into idiomatic Rust tests-first with PORTING.md",
                "rust-port",
            ),
            (
                "Use rust-anything parity-first incremental Rust migration to bridge and batch this hot loop",
                "rust-anything",
            ),
            (
                "Build a landing page using Nutlope hallmark v2.0 Floor rules and hero-first job anatomy",
                "hallmark",
            ),
            (
                "Create a scroll-world 3D diorama fly-through landing page with frame-identical seam rule video scrubbing",
                "scroll-world",
            ),
            (
                "Use clone-website to reverse-engineer and recreate this live landing page with visual QA comparison",
                "clone-website",
            ),
            (
                "Run better-interface cross-discipline review across accessibility, layout, typography, colors, and motion",
                "better-interface",
            ),
            (
                "Polish concentric border radius, optical alignment, and oklch image outlines using better-ui",
                "better-ui",
            ),
            (
                "Tune zero-bounce duration springs, 0.96 press scale, and ResizeObserver height animation via better-motion",
                "better-motion",
            ),
            (
                "Fix unitless line-height by role, 60-75ch measure, tabular-nums, and iOS 16px inputs using better-typography",
                "better-typography",
            ),
            (
                "Build OKLCH color ramps with semantic tokens, 15 deg hue separation, and measured contrast via better-colors",
                "better-colors",
            ),
            (
                "Audit WCAG 2.2 keyboard roving tabindex, focus-visible contrast, and 320px reflow with better-accessibility",
                "better-accessibility",
            ),
            (
                "Fix logical CSS properties for RTL mirroring, container queries, and minmax(0, 1fr) via better-layout",
                "better-layout",
            ),
            (
                "Rewrite verb-first buttons, ON-state toggle labels, and actionable inline error microcopy using better-writing",
                "better-writing",
            ),
            (
                "Run interface-review on our branch diff to catch Introduced and Regression UI defects via git blame",
                "interface-review",
            ),
            (
                "Use explain-interface to reverse-engineer how this live site's CSS gradient and paint-order layers work",
                "explain-interface",
            ),
            (
                "Implement this Figma mockup faithfully using build-design mapped strictly to existing tokens",
                "build-design",
            ),
            (
                "Build a state-machine throwaway workbench page with a grouped ?__state= switcher for our billing card",
                "state-machine",
            ),
            (
                "Build 3 purposeful UI variants along one axis behind a ?__variant= picker using variant",
                "variant",
            ),
            (
                "Stress test this component under 60-char unbreakable strings and worst-case scenarios with break",
                "break",
            ),
            (
                "Run an afk unattended overnight improvement branch with reversible commits and morning report",
                "afk",
            ),
            (
                "Run upskill to audit past agent sessions and git history and propose skills and hooks by recovery cost",
                "upskill",
            ),
        ] {
            let active = empty_store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            let canon = canonical_skill_name(expected);
            assert!(
                active.iter().any(|s| s == &canon),
                "Prompt {:?} should auto-activate '{}' (canonical '{}'), got: {:?}",
                prompt,
                expected,
                canon,
                active
            );
        }
    }

    #[test]
    fn test_anything_suite_and_anti_slop_design_packs_security_and_routing() {
        // 1. Verify both new curated bundles exist and every skill resolves
        for bundle_name in ["anything-engineering-suite", "anti-slop-design-suite"] {
            let bundle = find_builtin_bundle(bundle_name)
                .unwrap_or_else(|| panic!("Missing built-in bundle: {bundle_name}"));
            assert!(!bundle.skills.is_empty());
            for skill_name in &bundle.skills {
                assert!(
                    find_builtin_skill(skill_name).is_some(),
                    "Bundle '{bundle_name}' references missing skill '{skill_name}'"
                );
            }
        }

        // 2. Verify all 9 new skills + 5 upgraded skills resolve in MiniVault + MiniKit and pass SkillSpector `Safe`
        let new_skills = crate::vault::builtin_packs::anything_suite::ANYTHING_SUITE_PACK_SKILLS;
        assert_eq!(
            new_skills.len(),
            9,
            "Expected 9 new skills in ANYTHING_SUITE_PACK_SKILLS"
        );

        let mut audit_names: Vec<&str> = new_skills.iter().map(|d| d.name).collect();
        audit_names.extend([
            "rust-anything",
            "fast-anything",
            "bla-hardening",
            "unslop-anything",
            "rea-evidence-engineering",
            "rust-best-practices",
        ]);

        for name in &audit_names {
            let s = find_builtin_skill(name)
                .unwrap_or_else(|| panic!("Missing skill in MiniVault: {name}"));
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(name).is_some(),
                "Missing skill in MiniKit: {name}"
            );
            let brief = crate::vault::compiler::SkillCompiler::compile_brief(
                std::path::Path::new("."),
                std::slice::from_ref(&s),
                name,
                crate::constants::VAULT_MAX_INLINE_SKILL_CHARS,
                6,
                None,
            );
            assert!(
                brief.total_chars <= crate::constants::VAULT_MAX_INLINE_SKILL_CHARS,
                "Compiled section brief for '{name}' exceeds VAULT_MAX_INLINE_SKILL_CHARS ({} > {})",
                brief.total_chars,
                crate::constants::VAULT_MAX_INLINE_SKILL_CHARS
            );
            let report = crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
            assert_eq!(
                report.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "Built-in skill '{name}' failed SkillSpector gate: {:?}",
                report.findings
            );
        }

        // 3. Verify positive natural-language routing across all 9 new skills + upgraded siblings
        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));
        for (prompt, expected) in [
            (
                "Use cli-anything to wrap GIMP into an agent-native CLI harness with --json output and REPL mode",
                "cli-anything",
            ),
            (
                "Run anti-slop audit to remove decorative glows, generic stat grids, and AI slop UI patterns",
                "anti-slop",
            ),
            (
                "Use shrink-anything to reduce code bloat, deduplicate copy-paste modules, and keep tests green",
                "shrink-anything",
            ),
            (
                "Run safe-anything deep security audit with OWASP threat modeling and exploit-verified findings",
                "safe-anything",
            ),
            (
                "Use rea-games deterministic trace parity harness with a recorded RNG tape to reverse engineer this canvas game",
                "rea-games",
            ),
            (
                "Run understand-anything to map this unfamiliar codebase into a layered knowledge graph and onboarding tour",
                "understand-anything",
            ),
            (
                "Build a low-fidelity wireframe-ui prototype with wireframe.css and WireframeText before visual styling",
                "wireframe-ui",
            ),
            (
                "Apply unprompted editorial design craft with asymmetric grid and hairline borders",
                "unprompted",
            ),
            (
                "Review this landing page with ui-taste 9-point taste rubric and fix any failing dimensions",
                "ui-taste",
            ),
        ] {
            let active = empty_store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            let canon = canonical_skill_name(expected);
            assert!(
                active.iter().any(|s| s == &canon),
                "Prompt {:?} should auto-activate '{}' (canonical '{}'), got: {:?}",
                prompt,
                expected,
                canon,
                active
            );
        }

        // 4. Negative routing hygiene: a normal landing-page prompt must NOT falsely trigger
        //    unrelated specialist canonical hubs (`evidence-and-performance`, `security-audit`, `safe-refactoring`).
        let normal_prompt = "Build a clean React landing page for our analytics dashboard with hero and pricing table";
        let normal_active =
            empty_store.resolve_turn_active_skills::<&str>(normal_prompt, None, &[]);
        for should_not_trigger in [
            "evidence-and-performance",
            "security-audit",
            "safe-refactoring",
        ] {
            assert!(
                !normal_active.iter().any(|s| s == should_not_trigger),
                "Generic landing-page prompt falsely triggered '{should_not_trigger}': {:?}",
                normal_active
            );
        }
    }

    #[test]
    fn test_canonical_8_domain_consolidation_zero_leaks_and_section_pinning() {
        let stats = get_builtin_consolidation_stats();
        assert!(
            stats.raw_skill_count >= 200,
            "Expected >=200 raw source skills, got {}",
            stats.raw_skill_count
        );
        assert!(
            stats.canonical_skill_count <= 75,
            "Expected canonical catalog consolidated to <=75 skills, got {}",
            stats.canonical_skill_count
        );
        assert!(
            stats.alias_count >= 150,
            "Expected >=150 absorbed legacy aliases preserved, got {}",
            stats.alias_count
        );
        assert!(
            stats.duplicate_sections_merged > 0,
            "Expected algorithmic TF-IDF + Dice deduplication to merge overlapping sections"
        );

        let all = get_all_builtin_skills();
        assert_eq!(all.len(), stats.canonical_skill_count);

        // 1. ZERO unmapped `"general"` leaks — every canonical skill maps to one of the 8 domains
        //    and passes SkillSpector `Safe`.
        let mut domain_counts: std::collections::BTreeMap<&'static str, usize> =
            std::collections::BTreeMap::new();
        for skill in &all {
            let domain = skill.domain_family();
            assert!(
                crate::vault::compiler::CANONICAL_DOMAINS.contains(&domain),
                "Skill '{}' (category '{}') leaked outside the 8 canonical domains: '{}'",
                skill.name,
                skill.category(),
                domain
            );
            assert!(
                crate::vault::compiler::domain_to_minipub_role(domain).is_some(),
                "Canonical domain '{}' must map to a MiniPub specialist role",
                domain
            );
            *domain_counts.entry(domain).or_insert(0) += 1;

            let report =
                crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(skill, None);
            assert_eq!(
                report.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "Consolidated canonical skill '{}' failed SkillSpector gate: {:?}",
                skill.name,
                report.findings
            );
        }
        for &d in &crate::vault::compiler::CANONICAL_DOMAINS {
            assert!(
                domain_counts.get(d).copied().unwrap_or(0) > 0,
                "Canonical domain '{}' should have at least 1 skill",
                d
            );
        }

        // 2. Absorbed legacy aliases resolve transparently to canonical skills + pinned sections
        for (alias, expected_canon) in [
            ("gsap-scrolltrigger", "gsap"),
            ("impeccable-audit", "ui-audit-and-anti-slop"),
            ("anti-slop", "ui-audit-and-anti-slop"),
            ("better-accessibility", "better-interface"),
            ("caveman-review", "caveman"),
            ("ponytail-audit", "safe-refactoring"),
            ("rust-best-practices", "rust-engineering"),
            ("writing-plans", "planning-and-specs"),
            ("root-cause-tracing", "systematic-debugging"),
            ("awesome-readme", "technical-writing"),
            ("docx", "office-documents"),
        ] {
            let (skill, section_hint) = find_builtin_skill_with_section(alias)
                .unwrap_or_else(|| panic!("Legacy alias '{alias}' must resolve"));
            assert_eq!(skill.name, expected_canon);
            assert!(
                section_hint.is_some(),
                "Absorbed alias '{alias}' should expose a pinned section heading inside '{expected_canon}'"
            );
        }

        // 3. Section-level compilation stays strictly bounded (<=4,500 chars) even for multi-section hubs
        let ws = tempfile::tempdir().expect("tempdir");
        let ui_skill = find_builtin_skill("better-interface").expect("better-interface");
        let brief = crate::vault::compiler::SkillCompiler::compile_brief(
            ws.path(),
            &[ui_skill],
            "Audit WCAG 2.2 keyboard roving tabindex focus-visible contrast and 320px reflow",
            crate::constants::VAULT_MAX_INLINE_SKILL_CHARS,
            4,
            None,
        );
        assert!(!brief.is_empty());
        assert!(brief.total_chars <= crate::constants::VAULT_MAX_INLINE_SKILL_CHARS);
        assert!(
            brief.selected_sections.iter().any(|s| s
                .heading
                .to_ascii_lowercase()
                .contains("accessibility")
                || s.body.to_ascii_lowercase().contains("wcag")),
            "Expected accessibility section selected, got headings: {:?}",
            brief
                .selected_sections
                .iter()
                .map(|s| &s.heading)
                .collect::<Vec<_>>()
        );

        // 4. Multi-domain Shannon entropy gate:
        //    - Cross-cutting `workflow` skills (`caveman`, `karpathy-guidelines`) do NOT cause false fan-out
        //    - Distinct execution domains (`frontend` + `mobile` + `motion-creative`, or `frontend` + `backend` + `security`) DO
        let fe = find_builtin_skill("frontend-design").expect("frontend-design");
        let caveman = find_builtin_skill("caveman").expect("caveman");
        assert_eq!(caveman.domain_family(), "workflow");
        let single_with_workflow =
            crate::vault::compiler::SkillCompiler::compute_domain_spread(&[fe.clone(), caveman]);
        assert!(
            !single_with_workflow.recommends_specialist_team,
            "Workflow meta-skills must not trigger false multi-domain fan-out"
        );

        let mobile = find_builtin_skill("flutter").expect("flutter");
        let motion = find_builtin_skill("remotion").expect("remotion");
        assert_eq!(mobile.domain_family(), "mobile");
        assert_eq!(motion.domain_family(), "motion-creative");
        let creative_spread = crate::vault::compiler::SkillCompiler::compute_domain_spread(&[
            fe.clone(),
            mobile,
            motion,
        ]);
        assert!(creative_spread.recommends_specialist_team);

        let be = find_builtin_skill("rust-engineering").expect("rust-engineering");
        let sec = find_builtin_skill("security-audit").expect("security-audit");
        let spread = crate::vault::compiler::SkillCompiler::compute_domain_spread(&[fe, be, sec]);
        assert!(spread.recommends_specialist_team);
        assert!(spread.recommended_roles.contains(&"frontend".to_string()));
        assert!(spread.recommended_roles.contains(&"backend".to_string()));
        assert!(spread.recommended_roles.contains(&"security".to_string()));

        // 5. Section-scoped `allowed_tools`: querying `fast-anything` inside `evidence-and-performance`
        //    promotes `power_perf` without flooding unrelated sibling-section tools.
        let store = crate::vault::store::VaultStore::new(ws.path())
            .with_custom_global_vault(ws.path().join("global"));
        let fast_tools = store.collect_active_skill_allowed_tools::<&str>(
            Some("Run fast-anything power_perf hotspot scan and interleaved benchmark speedup"),
            None,
            &[],
        );
        assert!(
            fast_tools.iter().any(|t| t == "power_perf"),
            "Expected section-scoped `power_perf` promotion, got: {:?}",
            fast_tools
        );
        let ev_skill =
            find_builtin_skill("evidence-and-performance").expect("evidence-and-performance");
        assert!(
            !ev_skill.frontmatter.section_allowed_tools.is_empty(),
            "Merged canonical hub must record per-section allowed_tools"
        );
        assert!(
            fast_tools.len() <= ev_skill.frontmatter.allowed_tools.len(),
            "Section-scoped tool promotion should never exceed parent union ({} > {})",
            fast_tools.len(),
            ev_skill.frontmatter.allowed_tools.len()
        );
    }

    #[test]
    fn test_design_craft_suite_emil_mengto_ronykax_aladicf_astryx_superfuture_and_shadcn() {
        let pack = crate::vault::builtin_packs::design_craft_suite::DESIGN_CRAFT_SUITE_PACK_SKILLS;
        assert_eq!(pack.len(), 10);

        for def in pack {
            let s = find_builtin_skill(def.name)
                .unwrap_or_else(|| panic!("Missing new built-in skill in MiniVault: {}", def.name));
            assert!(
                crate::tools::minikit::builtin_skills::find_builtin_skill(def.name).is_some(),
                "Missing new built-in skill in MiniKit: {}",
                def.name
            );
            let report = crate::vault::skillspector::SkillSpectorEngine::scan_vault_skill(&s, None);
            assert_eq!(
                report.recommendation,
                crate::vault::skillspector::InstallRecommendation::Safe,
                "New skill '{}' failed SkillSpector gate: {:?}",
                def.name,
                report.findings
            );
        }

        // Verify canonical hub merging & legacy alias resolution
        for (alias, expected_canon) in [
            ("better-web-ui", "frontend-design"),
            ("add-ui", "frontend-design"),
            ("beautiful-shadows", "frontend-design"),
            ("ronykax-visual-assets", "data-visualization-and-icons"),
            ("draw-icons", "data-visualization-and-icons"),
            ("shadcn-theme", "data-visualization-and-icons"),
            ("emil-design-eng", "better-interface"),
            ("improve-animations", "web-motion-and-3d"),
            ("apple-design", "web-motion-and-3d"),
            ("design-review", "ui-audit-and-anti-slop"),
            ("impeccable-adapt", "ui-audit-and-anti-slop"),
            ("shadcn", "ui-audit-and-anti-slop"),
            ("astryx", "astryx"),
        ] {
            let resolved = find_builtin_skill(alias)
                .unwrap_or_else(|| panic!("Alias '{alias}' must resolve cleanly"));
            assert_eq!(
                resolved.name, expected_canon,
                "Expected '{alias}' -> '{expected_canon}', got '{}'",
                resolved.name
            );
        }

        // Verify natural-language BM25F auto-activation + bounded section compilation
        let empty_ws = tempfile::tempdir().expect("tempdir");
        let empty_store = crate::vault::store::VaultStore::new(empty_ws.path())
            .with_custom_global_vault(empty_ws.path().join("global"));

        for (prompt, expected_canon) in [
            (
                "Use better-web-ui forms spatial label grouping and non-blaming validation for our signup form",
                "frontend-design",
            ),
            (
                "Apply MengTo beautiful-shadows multi-layered neutral elevation shadow utilities on our cards",
                "frontend-design",
            ),
            (
                "Use ronykax draw-icons to create a custom 24x24 SVG icon set and ICONS.md registry",
                "data-visualization-and-icons",
            ),
            (
                "Apply emil-design-eng custom cubic-bezier(0.23, 1, 0.32, 1) easing and 300ms budget",
                "better-interface",
            ),
            (
                "Audit choppy transitions with improve-animations and apple-design fluid spring velocity inheritance",
                "web-motion-and-3d",
            ),
            (
                "Run superfuture design-review quantitative WCAG contrast and 44px tap target P0-P3 critique",
                "ui-audit-and-anti-slop",
            ),
            (
                "Use pbakaus/adapt impeccable-adapt container queries and empty state resilience",
                "ui-audit-and-anti-slop",
            ),
            (
                "Inspect components.json with shadcn-ui/shadcn and compose semantic bg-primary primitives",
                "ui-audit-and-anti-slop",
            ),
            (
                "Build a React 19 UI with Meta Astryx @astryxdesign/core and StyleX semantic tokens",
                "astryx",
            ),
        ] {
            let active = empty_store.resolve_turn_active_skills::<&str>(prompt, None, &[]);
            assert!(
                active.iter().any(|s| s == expected_canon),
                "Prompt {:?} should auto-activate '{}', got: {:?}",
                prompt,
                expected_canon,
                active
            );
            let skill = find_builtin_skill(expected_canon).expect("canonical skill");
            let brief = crate::vault::compiler::SkillCompiler::compile_brief(
                empty_ws.path(),
                &[skill],
                prompt,
                crate::constants::VAULT_MAX_INLINE_SKILL_CHARS,
                4,
                None,
            );
            assert!(!brief.is_empty());
            assert!(brief.total_chars <= crate::constants::VAULT_MAX_INLINE_SKILL_CHARS);
        }

        // Verify Astryx does not eagerly sync on unrelated fresh workspace
        let synced = empty_store.sync_project_active_skills::<&str>(&[]);
        assert!(!synced.contains(&"astryx".to_string()));
    }
}
