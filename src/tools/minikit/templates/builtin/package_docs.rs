#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::StackFile;

struct PackageDocSpec {
    slug: &'static str,
    npm_name: &'static str,
    role: &'static str,
    summary: &'static str,
    tips: &'static [&'static str],
}

const PACKAGE_DOC_SPECS: &[PackageDocSpec] = &[
    PackageDocSpec {
        slug: "react",
        npm_name: "react",
        role: "runtime",
        summary: "Component UI library (React 19+).",
        tips: &[
            "Prefer functional components, derived state during render, and lazy `useState(() => ...)` initializers.",
            "Avoid synchronous `setState` inside `useEffect` bodies (`react-hooks/set-state-in-effect`).",
        ],
    },
    PackageDocSpec {
        slug: "react-dom",
        npm_name: "react-dom",
        role: "runtime",
        summary: "DOM renderer entrypoint (`createRoot`) for React applications.",
        tips: &["Mount once at `src/main.tsx` using `createRoot(document.getElementById('root')!)`."],
    },
    PackageDocSpec {
        slug: "vite",
        npm_name: "vite",
        role: "dev",
        summary: "Fast ESM dev server and production bundler.",
        tips: &[
            "Configure plugins (`@vitejs/plugin-react`, `@tailwindcss/vite`) and `@` alias in `vite.config.ts`.",
            "Verify production builds with `bun run build` / `npm run build`.",
        ],
    },
    PackageDocSpec {
        slug: "tailwindcss",
        npm_name: "tailwindcss",
        role: "runtime",
        summary: "Utility-first CSS framework (Tailwind CSS v4 CSS-first configuration).",
        tips: &[
            "Import with `@import \"tailwindcss\";` and declare tokens in `@theme { ... }` (no legacy `tailwind.config.js` needed).",
            "Add `@custom-variant dark (&:is(.dark *));` when toggling `.dark` class manually.",
        ],
    },
    PackageDocSpec {
        slug: "__tailwindcss__vite",
        npm_name: "@tailwindcss/vite",
        role: "runtime",
        summary: "First-party Vite plugin for Tailwind CSS v4 (replaces PostCSS pipeline).",
        tips: &["Register `tailwindcss()` inside `plugins` in `vite.config.ts`."],
    },
    PackageDocSpec {
        slug: "react-router-dom",
        npm_name: "react-router-dom",
        role: "runtime",
        summary: "Declarative client-side routing for React SPAs.",
        tips: &["Keep routes centralized in `src/App.tsx` or `src/router.tsx` with a fallback `*` NotFound route."],
    },
    PackageDocSpec {
        slug: "lucide-react",
        npm_name: "lucide-react",
        role: "runtime",
        summary: "Tree-shakeable crisp SVG UI icons for React.",
        tips: &[
            "Import only needed icons (`import { ArrowRight, Check } from 'lucide-react'`).",
            "Brand logos (GitHub, X, Discord, LinkedIn) are not exported in modern `lucide-react` — use inline `<svg viewBox=\"0 0 24 24\">`.",
        ],
    },
    PackageDocSpec {
        slug: "zod",
        npm_name: "zod",
        role: "runtime",
        summary: "TypeScript-first schema validation and static type inference.",
        tips: &[
            "Use `z.infer<typeof Schema>` to keep runtime validation and TS types single-sourced.",
            "Prefer `result.error.issues` over deprecated `.flatten()`.",
        ],
    },
    PackageDocSpec {
        slug: "zustand",
        npm_name: "zustand",
        role: "runtime",
        summary: "Minimal unopinionated client state management for React.",
        tips: &["Select primitive slices (`useStore((s) => s.count)`) to avoid unnecessary re-renders."],
    },
    PackageDocSpec {
        slug: "__tanstack__react-query",
        npm_name: "@tanstack/react-query",
        role: "runtime",
        summary: "Async server-state caching, synchronization, and mutations.",
        tips: &["Wrap app root with `QueryClientProvider` and configure `staleTime` to avoid redundant refetches."],
    },
    PackageDocSpec {
        slug: "axios",
        npm_name: "axios",
        role: "runtime",
        summary: "Promise-based HTTP client with interceptors and typed responses.",
        tips: &["Centralize base URL, timeout, and auth interceptors in a shared `src/lib/axios.ts` instance."],
    },
    PackageDocSpec {
        slug: "react-hook-form",
        npm_name: "react-hook-form",
        role: "runtime",
        summary: "Performant uncontrolled React forms with minimal re-renders.",
        tips: &["Pair with `zodResolver` from `@hookform/resolvers/zod` for end-to-end typed validation."],
    },
    PackageDocSpec {
        slug: "__hookform__resolvers",
        npm_name: "@hookform/resolvers",
        role: "runtime",
        summary: "Schema validation adapters (Zod, Valibot, Yup) for `react-hook-form`.",
        tips: &["Import `zodResolver` from `@hookform/resolvers/zod`."],
    },
    PackageDocSpec {
        slug: "gsap",
        npm_name: "gsap",
        role: "runtime",
        summary: "High-precision animation timeline and `ScrollTrigger` library.",
        tips: &[
            "Always wrap React animations in `gsap.context(() => { ... }, containerRef)` and call `ctx.revert()` in cleanup.",
            "Respect `prefers-reduced-motion` via `gsap.matchMedia()`.",
        ],
    },
    PackageDocSpec {
        slug: "framer-motion",
        npm_name: "framer-motion",
        role: "runtime",
        summary: "Declarative React layout, gesture, and spring motion library.",
        tips: &["Animate transform and opacity (`compositor-only`); avoid layout-thrashing width/height animations."],
    },
    PackageDocSpec {
        slug: "lenis",
        npm_name: "lenis",
        role: "runtime",
        summary: "Smooth inertial scrolling synchronized with requestAnimationFrame / GSAP ticker.",
        tips: &["Disable smooth scroll when `prefers-reduced-motion: reduce` is active and destroy on unmount."],
    },
    PackageDocSpec {
        slug: "lottie-react",
        npm_name: "lottie-react",
        role: "runtime",
        summary: "Vector JSON animation player component for React.",
        tips: &["Bundle local `.json` animation assets instead of relying on external runtime CDNs."],
    },
    PackageDocSpec {
        slug: "__lordicon__react",
        npm_name: "@lordicon/react",
        role: "runtime",
        summary: "Animated icon player component for React.",
        tips: &["Keep animated icons lightweight and trigger on explicit hover/click interactions."],
    },
    PackageDocSpec {
        slug: "shadcn",
        npm_name: "shadcn",
        role: "runtime",
        summary: "Copy-owned accessible UI primitives built on Radix UI and Tailwind tokens.",
        tips: &["Keep primitives under `src/components/ui/` and compose domain components on top."],
    },
    PackageDocSpec {
        slug: "typescript",
        npm_name: "typescript",
        role: "dev",
        summary: "Static type checker for JavaScript/TSX.",
        tips: &["Run `tsc -b` or `tsc --noEmit` before shipping; keep `strict: true` enabled."],
    },
    PackageDocSpec {
        slug: "eslint",
        npm_name: "eslint",
        role: "dev",
        summary: "Flat-config linter (`eslint.config.js`) for JS/TS/React.",
        tips: &["Run `bun run lint` / `npm run lint` to verify zero warnings."],
    },
    PackageDocSpec {
        slug: "__eslint__js",
        npm_name: "@eslint/js",
        role: "dev",
        summary: "Core ESLint recommended JavaScript ruleset for flat config.",
        tips: &["Extend `js.configs.recommended` in `eslint.config.js`."],
    },
    PackageDocSpec {
        slug: "typescript-eslint",
        npm_name: "typescript-eslint",
        role: "dev",
        summary: "TypeScript parser and lint rules for ESLint flat config.",
        tips: &["Extend `tseslint.configs.recommended` in `eslint.config.js`."],
    },
    PackageDocSpec {
        slug: "eslint-plugin-react-hooks",
        npm_name: "eslint-plugin-react-hooks",
        role: "dev",
        summary: "Enforces Rules of Hooks and effect purity.",
        tips: &["Never silence `react-hooks/exhaustive-deps` or `set-state-in-effect` without refactoring."],
    },
    PackageDocSpec {
        slug: "eslint-plugin-react-refresh",
        npm_name: "eslint-plugin-react-refresh",
        role: "dev",
        summary: "Ensures React modules remain compatible with Vite Fast Refresh.",
        tips: &["Keep non-component constants/helpers in separate files from component exports when needed."],
    },
    PackageDocSpec {
        slug: "globals",
        npm_name: "globals",
        role: "dev",
        summary: "Standard browser/Node global definitions for ESLint flat config.",
        tips: &["Pass `globals.browser` into `languageOptions.globals` in `eslint.config.js`."],
    },
    PackageDocSpec {
        slug: "__types__node",
        npm_name: "@types/node",
        role: "dev",
        summary: "TypeScript type definitions for Node.js APIs (used in `vite.config.ts`).",
        tips: &["Keep in `devDependencies`; check live versions via `kit_info` or `kit_outdated`."],
    },
    PackageDocSpec {
        slug: "oxlint",
        npm_name: "oxlint",
        role: "dev",
        summary: "Rust-powered JS/TS/React linter (50-100x faster than ESLint, Oxc ecosystem).",
        tips: &[
            "Configure rules/plugins in `.oxlintrc.json` and run via `bun run lint` / `bun run lint:fix`.",
            "Keep `correctness` set to `error` to catch hooks, TypeScript, and logic bugs instantly.",
        ],
    },
    PackageDocSpec {
        slug: "oxfmt",
        npm_name: "oxfmt",
        role: "dev",
        summary: "Rust-powered Prettier-compatible code formatter (Oxc ecosystem).",
        tips: &[
            "Configure formatting style in `.oxfmtrc.json`.",
            "Run `bun run format` to format in place or `bun run format:check` in CI.",
        ],
    },
    PackageDocSpec {
        slug: "__biomejs__biome",
        npm_name: "@biomejs/biome",
        role: "dev",
        summary: "Single-binary Rust linter, formatter, and import organizer (`biome.json`).",
        tips: &[
            "Run `biome check --write .` to lint, format, and sort imports in one pass.",
            "Use `files.includes` with folder exclusions (`!dist`, `!node_modules`) in Biome v2.",
        ],
    },
    PackageDocSpec {
        slug: "vitest",
        npm_name: "vitest",
        role: "dev",
        summary: "Vite-native unit & component testing framework.",
        tips: &["Run `bun run test` (`vitest run`) for non-interactive CI verification."],
    },
    PackageDocSpec {
        slug: "drizzle-orm",
        npm_name: "drizzle-orm",
        role: "runtime",
        summary: "Lightweight zero-codegen TypeScript SQL ORM.",
        tips: &["Define tables in `db/schema.ts` and generate migrations with `drizzle-kit generate`."],
    },
];

fn render_package_doc(spec: &PackageDocSpec) -> StackFile {
    let mut body = format!(
        "# Package Reference: `{}`\n\n\
         - **Package:** [`{}`](https://www.npmjs.com/package/{})\n\
         - **Scope:** `{}` dependency\n\
         - **Live Version Lookup:** Run `kit_info(name=\"{}\")` or `kit_outdated` for real-time registry metadata.\n\n\
         ## Summary\n\
         {}\n\n\
         ## Project Usage Guidelines\n",
        spec.npm_name, spec.npm_name, spec.npm_name, spec.role, spec.npm_name, spec.summary
    );
    for tip in spec.tips {
        body.push_str(&format!("- {}\n", tip));
    }
    StackFile {
        path: format!("minikit_docs/packages/minikit_{}.md", spec.slug),
        content: body,
        binary_content: None,
    }
}

/// Returns concise, version-agnostic MiniKit package reference documents for JS/TS stacks.
pub fn react_package_docs() -> Vec<StackFile> {
    PACKAGE_DOC_SPECS.iter().map(render_package_doc).collect()
}

/// Extracts the canonical npm package name from a documentation file's `npmjs.com/package/<pkg>` link if present.
pub fn extract_doc_npm_package(content: &str) -> Option<&str> {
    const MARKER: &str = "npmjs.com/package/";
    let idx = content.find(MARKER)?;
    let rest = &content[idx + MARKER.len()..];
    let end = rest
        .find(|c: char| c.is_ascii_whitespace() || matches!(c, ')' | ']' | '"' | '\'' | '>'))
        .unwrap_or(rest.len());
    let pkg = rest[..end].trim_end_matches('/');
    if pkg.is_empty() {
        None
    } else {
        Some(pkg)
    }
}

/// Filters `react_package_docs()` so that only package documentation files corresponding to
/// dependencies actually declared in `package.json` within `files` are included in the stack.
pub fn react_package_docs_for_files(files: &[StackFile]) -> Vec<StackFile> {
    let mut declared_packages = std::collections::HashSet::new();
    let mut declared_filenames = std::collections::HashSet::new();

    for f in files {
        if f.path == "package.json" {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&f.content) {
                for field in &["dependencies", "devDependencies", "peerDependencies"] {
                    if let Some(obj) = json.get(*field).and_then(|v| v.as_object()) {
                        for key in obj.keys() {
                            let trimmed = key.trim().to_ascii_lowercase();
                            if !trimmed.is_empty() {
                                let slug = trimmed.replace(['@', '/'], "__");
                                declared_filenames.insert(format!("minikit_{}.md", slug));
                                declared_packages.insert(trimmed);
                            }
                        }
                    }
                }
            }
        }
    }

    if declared_filenames.is_empty() {
        return react_package_docs();
    }

    react_package_docs()
        .into_iter()
        .filter(|doc| {
            let by_filename = std::path::Path::new(&doc.path)
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| declared_filenames.contains(name));
            let by_npm_url = extract_doc_npm_package(&doc.content)
                .is_some_and(|pkg| declared_packages.contains(&pkg.to_ascii_lowercase()));
            by_filename || by_npm_url
        })
        .collect()
}
