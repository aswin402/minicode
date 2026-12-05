#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

/// Astro 5 + Tailwind CSS v4 (Oxide) + TypeScript + Oxlint & Oxfmt (zero-JS content/landing sites).
pub fn astro_site() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "type": "module",
  "version": "0.1.0",
  "scripts": {
    "dev": "astro dev",
    "build": "astro build",
    "preview": "astro preview",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "typecheck": "astro check",
    "check": "oxfmt --check && oxlint"
  },
  "dependencies": {
    "astro": "{{pkg:astro}}",
    "@tailwindcss/vite": "{{pkg:@tailwindcss/vite:^4}}",
    "tailwindcss": "{{pkg:tailwindcss:^4}}"
  },
  "devDependencies": {
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "typescript": "{{pkg:typescript:^5}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "astro.config.mjs".into(),
            content: r##"// @ts-check
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'astro/config';

export default defineConfig({
  vite: {
    plugins: [tailwindcss()],
  },
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsconfig.json".into(),
            content: r##"{
  "extends": "astro/tsconfigs/strict",
  "include": [".astro/types.d.ts", "**/*"],
  "exclude": ["dist"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/styles/global.css".into(),
            content: "@import \"tailwindcss\";\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "src/layouts/Layout.astro".into(),
            content: r##"---
import '../styles/global.css';

interface Props {
  title: string;
}

const { title } = Astro.props;
---
<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{title}</title>
  </head>
  <body class="bg-zinc-950 text-zinc-100 antialiased">
    <slot />
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/pages/index.astro".into(),
            content: r##"---
import Layout from '../layouts/Layout.astro';
---
<Layout title="{{project_name}}">
  <main class="flex min-h-screen flex-col items-center justify-center gap-4 px-6 text-center">
    <h1 class="text-4xl font-semibold tracking-tight">{{project_name}}</h1>
    <p class="max-w-md text-zinc-400">
      Zero-JS Astro site styled with Tailwind CSS v4 (Oxide) and linted with Oxlint &amp; Oxfmt.
    </p>
  </main>
</Layout>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.astro/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "astro-site".into(),
        runtime: "bun".into(),
        description: "Astro 5 + Tailwind CSS v4 (Oxide) + TypeScript + Oxlint & Oxfmt (Rust)"
            .into(),
        packages: vec![
            "astro".into(),
            "@tailwindcss/vite".into(),
            "tailwindcss".into(),
        ],
        dev_packages: vec!["oxfmt".into(), "oxlint".into(), "typescript".into()],
        transitive_packages: vec![],
        files,
    }
}

/// SvelteKit + Svelte 5 (Runes) + Vite + Tailwind CSS v4 (Oxide) + Oxlint & Oxfmt.
pub fn sveltekit() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite dev",
    "build": "vite build",
    "preview": "vite preview",
    "prepare": "svelte-kit sync || echo ''",
    "typecheck": "svelte-kit sync && svelte-check --tsconfig ./tsconfig.json",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "check": "oxfmt --check && oxlint && bun run typecheck"
  },
  "devDependencies": {
    "@sveltejs/adapter-auto": "{{pkg:@sveltejs/adapter-auto}}",
    "@sveltejs/kit": "{{pkg:@sveltejs/kit:^2}}",
    "@sveltejs/vite-plugin-svelte": "{{pkg:@sveltejs/vite-plugin-svelte}}",
    "@tailwindcss/vite": "{{pkg:@tailwindcss/vite:^4}}",
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "svelte": "{{pkg:svelte:^5}}",
    "svelte-check": "{{pkg:svelte-check}}",
    "tailwindcss": "{{pkg:tailwindcss:^4}}",
    "typescript": "{{pkg:typescript:^5}}",
    "vite": "{{pkg:vite:^6}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "svelte.config.js".into(),
            content: r##"import adapter from '@sveltejs/adapter-auto';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    adapter: adapter(),
  },
};

export default config;
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "vite.config.ts".into(),
            content: r##"import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [tailwindcss(), sveltekit()],
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsconfig.json".into(),
            content: r##"{
  "extends": "./.svelte-kit/tsconfig.json",
  "compilerOptions": {
    "allowJs": true,
    "checkJs": true,
    "esModuleInterop": true,
    "forceConsistentCasingInFileNames": true,
    "resolveJsonModule": true,
    "skipLibCheck": true,
    "sourceMap": true,
    "strict": true,
    "moduleResolution": "bundler"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/app.html".into(),
            content: r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    %sveltekit.head%
  </head>
  <body class="bg-zinc-950 text-zinc-100 antialiased" data-sveltekit-preload-data="hover">
    <div style="display: contents">%sveltekit.body%</div>
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/app.css".into(),
            content: "@import \"tailwindcss\";\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "src/routes/+layout.svelte".into(),
            content: r##"<script lang="ts">
  import '../app.css';
  let { children } = $props();
</script>

{@render children()}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/routes/+page.svelte".into(),
            content: r##"<script lang="ts">
  let count = $state(0);
</script>

<main class="flex min-h-screen flex-col items-center justify-center gap-6 px-6 text-center">
  <h1 class="text-4xl font-semibold tracking-tight">{{project_name}}</h1>
  <p class="text-zinc-400">Svelte 5 Runes + SvelteKit + Tailwind CSS v4 + Oxlint &amp; Oxfmt</p>
  <button
    type="button"
    onclick={() => (count += 1)}
    class="rounded-lg bg-zinc-100 px-4 py-2 text-sm font-medium text-zinc-950 hover:bg-zinc-200"
  >
    Clicks: {count}
  </button>
</main>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\nbuild/\n.svelte-kit/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "sveltekit".into(),
        runtime: "bun".into(),
        description:
            "SvelteKit 2 + Svelte 5 Runes + Tailwind CSS v4 (Oxide) + Oxlint & Oxfmt (Rust)".into(),
        packages: vec![],
        dev_packages: vec![
            "@sveltejs/adapter-auto".into(),
            "@sveltejs/kit".into(),
            "@sveltejs/vite-plugin-svelte".into(),
            "@tailwindcss/vite".into(),
            "oxfmt".into(),
            "oxlint".into(),
            "svelte".into(),
            "svelte-check".into(),
            "tailwindcss".into(),
            "typescript".into(),
            "vite".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// React 19 + TanStack Router (type-safe code routes) + TanStack Query + Vite + Tailwind v4 + Oxc + Vitest.
pub fn tanstack_react() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc -b && vite build",
    "preview": "vite preview",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "typecheck": "tsc -b",
    "test": "vitest run",
    "check": "oxfmt --check && oxlint && tsc -b && vitest run"
  },
  "dependencies": {
    "@tailwindcss/vite": "{{pkg:@tailwindcss/vite:^4}}",
    "@tanstack/react-query": "{{pkg:@tanstack/react-query:^5}}",
    "@tanstack/react-router": "{{pkg:@tanstack/react-router:^1}}",
    "lucide-react": "{{pkg:lucide-react}}",
    "react": "{{pkg:react:^19}}",
    "react-dom": "{{pkg:react-dom:^19}}",
    "tailwindcss": "{{pkg:tailwindcss:^4}}",
    "zod": "{{pkg:zod}}"
  },
  "devDependencies": {
    "@types/node": "{{pkg:@types/node}}",
    "@types/react": "{{pkg:@types/react:^19}}",
    "@types/react-dom": "{{pkg:@types/react-dom:^19}}",
    "@vitejs/plugin-react": "{{pkg:@vitejs/plugin-react}}",
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "typescript": "{{pkg:typescript:^5}}",
    "vite": "{{pkg:vite}}",
    "vitest": "{{pkg:vitest}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsconfig.json".into(),
            content: r##"{
  "files": [],
  "references": [
    { "path": "./tsconfig.app.json" },
    { "path": "./tsconfig.node.json" }
  ]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsconfig.app.json".into(),
            content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "module": "ESNext",
    "skipLibCheck": true,
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "isolatedModules": true,
    "moduleDetection": "force",
    "noEmit": true,
    "jsx": "react-jsx",
    "strict": true
  },
  "include": ["src"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsconfig.node.json".into(),
            content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "lib": ["ES2023"],
    "module": "ESNext",
    "skipLibCheck": true,
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "isolatedModules": true,
    "moduleDetection": "force",
    "noEmit": true,
    "strict": true
  },
  "include": ["vite.config.ts"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "vite.config.ts".into(),
            content: r##"import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "index.html".into(),
            content: r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{project_name}}</title>
  </head>
  <body class="bg-zinc-950 text-zinc-100 antialiased">
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.css".into(),
            content: "@import \"tailwindcss\";\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "src/router.tsx".into(),
            content: r##"import {
  Link,
  Outlet,
  createRootRoute,
  createRoute,
  createRouter,
} from '@tanstack/react-router';

const rootRoute = createRootRoute({
  component: () => (
    <div className="min-h-screen bg-zinc-950 text-zinc-100">
      <nav className="flex items-center gap-6 border-b border-zinc-800 px-6 py-4 text-sm">
        <Link to="/" className="font-semibold text-zinc-100 hover:text-cyan-400">
          {{project_name}}
        </Link>
        <Link to="/about" className="text-zinc-400 hover:text-zinc-100">
          About
        </Link>
      </nav>
      <Outlet />
    </div>
  ),
});

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/',
  component: () => (
    <main className="mx-auto flex max-w-2xl flex-col gap-4 px-6 py-20 text-center">
      <h1 className="text-4xl font-semibold tracking-tight">{{project_name}}</h1>
      <p className="text-zinc-400">
        React 19 + TanStack Router + TanStack Query + Tailwind v4 + Oxlint &amp; Oxfmt.
      </p>
    </main>
  ),
});

const aboutRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/about',
  component: () => (
    <main className="mx-auto max-w-2xl px-6 py-20">
      <h2 className="text-2xl font-semibold">About</h2>
      <p className="mt-2 text-zinc-400">Type-safe client routing powered by TanStack Router.</p>
    </main>
  ),
});

const routeTree = rootRoute.addChildren([indexRoute, aboutRoute]);

export const router = createRouter({ routeTree });

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/main.tsx".into(),
            content: r##"import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import './index.css';
import { router } from './router';

const queryClient = new QueryClient();
const rootEl = document.getElementById('root');

if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      <QueryClientProvider client={queryClient}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </StrictMode>,
  );
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/schema.test.ts".into(),
            content: r##"import { describe, expect, it } from 'vitest';
import { z } from 'zod';

const statusSchema = z.object({ ok: z.boolean() });

describe('statusSchema', () => {
  it('validates status objects', () => {
    expect(statusSchema.parse({ ok: true })).toEqual({ ok: true });
  });
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&[
        "typescript",
        "react",
        "unicorn",
    ]));

    Stack {
        hooks: vec![],
        name: "tanstack-react".into(),
        runtime: "bun".into(),
        description:
            "React 19 + TanStack Router + TanStack Query + Tailwind v4 + Oxlint, Oxfmt & Vitest"
                .into(),
        packages: vec![
            "@tailwindcss/vite".into(),
            "@tanstack/react-query".into(),
            "@tanstack/react-router".into(),
            "lucide-react".into(),
            "react".into(),
            "react-dom".into(),
            "tailwindcss".into(),
            "zod".into(),
        ],
        dev_packages: vec![
            "@types/node".into(),
            "@types/react".into(),
            "@types/react-dom".into(),
            "@vitejs/plugin-react".into(),
            "oxfmt".into(),
            "oxlint".into(),
            "typescript".into(),
            "vite".into(),
            "vitest".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// Fullstack TypeScript monorepo with Bun Workspaces + Turborepo (Rust) + Hono API + React Vite + shared Zod schemas.
pub fn bun_monorepo() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "private": true,
  "packageManager": "bun@1.2.0",
  "workspaces": ["apps/*", "packages/*"],
  "scripts": {
    "dev": "turbo run dev",
    "build": "turbo run build",
    "typecheck": "turbo run typecheck",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "check": "oxfmt --check && oxlint && turbo run typecheck"
  },
  "devDependencies": {
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "turbo": "{{pkg:turbo}}",
    "typescript": "{{pkg:typescript:^5}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "turbo.json".into(),
            content: r##"{
  "$schema": "https://turbo.build/schema.json",
  "tasks": {
    "build": {
      "dependsOn": ["^build"],
      "outputs": ["dist/**"]
    },
    "typecheck": {
      "dependsOn": ["^typecheck"]
    },
    "dev": {
      "cache": false,
      "persistent": true
    }
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "packages/shared/package.json".into(),
            content: r##"{
  "name": "@{{project_slug}}/shared",
  "version": "0.1.0",
  "type": "module",
  "exports": {
    ".": "./src/index.ts"
  },
  "scripts": {
    "typecheck": "tsc --noEmit",
    "build": "tsc --noEmit"
  },
  "dependencies": {
    "zod": "{{pkg:zod}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "packages/shared/tsconfig.json".into(),
            content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true
  },
  "include": ["src"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "packages/shared/src/index.ts".into(),
            content: r##"import { z } from 'zod';

export const healthSchema = z.object({
  status: z.literal('ok'),
  service: z.string(),
});

export type HealthResponse = z.infer<typeof healthSchema>;
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/api/package.json".into(),
            content: r##"{
  "name": "@{{project_slug}}/api",
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "bun --watch src/index.ts",
    "build": "tsc --noEmit",
    "typecheck": "tsc --noEmit"
  },
  "dependencies": {
    "@{{project_slug}}/shared": "workspace:*",
    "hono": "{{pkg:hono:^4}}"
  },
  "devDependencies": {
    "@types/node": "{{pkg:@types/node}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/api/tsconfig.json".into(),
            content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true,
    "types": ["node"]
  },
  "include": ["src"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/api/src/index.ts".into(),
            content: r##"import { healthSchema } from '@{{project_slug}}/shared';
import { Hono } from 'hono';
import { cors } from 'hono/cors';

const app = new Hono();
const PORT = Number(process.env.PORT ?? 4000);

app.use('*', cors());

app.get('/api/health', (c) => {
  const payload = healthSchema.parse({ status: 'ok', service: '{{project_slug}}-api' });
  return c.json(payload);
});

export default {
  port: PORT,
  fetch: app.fetch,
};
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/web/package.json".into(),
            content: r##"{
  "name": "@{{project_slug}}/web",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "typecheck": "tsc --noEmit"
  },
  "dependencies": {
    "@{{project_slug}}/shared": "workspace:*",
    "@tailwindcss/vite": "{{pkg:@tailwindcss/vite:^4}}",
    "react": "{{pkg:react:^19}}",
    "react-dom": "{{pkg:react-dom:^19}}",
    "tailwindcss": "{{pkg:tailwindcss:^4}}"
  },
  "devDependencies": {
    "@types/react": "{{pkg:@types/react:^19}}",
    "@types/react-dom": "{{pkg:@types/react-dom:^19}}",
    "@vitejs/plugin-react": "{{pkg:@vitejs/plugin-react}}",
    "vite": "{{pkg:vite}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/web/tsconfig.json".into(),
            content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "module": "ESNext",
    "moduleResolution": "bundler",
    "jsx": "react-jsx",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true
  },
  "include": ["src", "vite.config.ts"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/web/vite.config.ts".into(),
            content: r##"import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    proxy: {
      '/api': 'http://localhost:4000',
    },
  },
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/web/index.html".into(),
            content: r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{project_name}}</title>
  </head>
  <body class="bg-zinc-950 text-zinc-100 antialiased">
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/web/src/index.css".into(),
            content: "@import \"tailwindcss\";\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/web/src/App.tsx".into(),
            content: r##"import { healthSchema } from '@{{project_slug}}/shared';

const defaultHealth = healthSchema.parse({ status: 'ok', service: '{{project_slug}}' });

export function App() {
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-4 px-6 text-center">
      <h1 className="text-4xl font-semibold tracking-tight">{{project_name}}</h1>
      <p className="text-zinc-400">
        Turborepo (Rust) + Hono API + React Vite + Shared Zod Schemas ({defaultHealth.status})
      </p>
    </main>
  );
}

export default App;
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "apps/web/src/main.tsx".into(),
            content: r##"import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import './index.css';

const rootEl = document.getElementById('root');
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.turbo/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&[
        "typescript",
        "react",
        "unicorn",
    ]));

    Stack {
        hooks: vec![],
        name: "bun-monorepo".into(),
        runtime: "bun".into(),
        description: "Fullstack TypeScript Monorepo: Turborepo (Rust) + Hono API + React 19 Vite + Shared Zod + Oxc".into(),
        packages: vec![
            "hono".into(),
            "react".into(),
            "react-dom".into(),
            "tailwindcss".into(),
            "@tailwindcss/vite".into(),
            "zod".into(),
        ],
        dev_packages: vec![
            "turbo".into(),
            "oxlint".into(),
            "oxfmt".into(),
            "typescript".into(),
            "vite".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// Cross-platform desktop app built with Tauri v2 (Rust backend) + React 19 + Vite + Tailwind v4 + Oxc.
pub fn tauri_react() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "preview": "vite preview",
    "tauri": "tauri",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "typecheck": "tsc --noEmit",
    "check": "oxfmt --check && oxlint && tsc --noEmit"
  },
  "dependencies": {
    "@tailwindcss/vite": "{{pkg:@tailwindcss/vite:^4}}",
    "@tauri-apps/api": "{{pkg:@tauri-apps/api:^2}}",
    "react": "{{pkg:react:^19}}",
    "react-dom": "{{pkg:react-dom:^19}}",
    "tailwindcss": "{{pkg:tailwindcss:^4}}"
  },
  "devDependencies": {
    "@tauri-apps/cli": "{{pkg:@tauri-apps/cli:^2}}",
    "@types/react": "{{pkg:@types/react:^19}}",
    "@types/react-dom": "{{pkg:@types/react-dom:^19}}",
    "@vitejs/plugin-react": "{{pkg:@vitejs/plugin-react}}",
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "typescript": "{{pkg:typescript:^5}}",
    "vite": "{{pkg:vite}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsconfig.json".into(),
            content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "module": "ESNext",
    "moduleResolution": "bundler",
    "jsx": "react-jsx",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true
  },
  "include": ["src", "vite.config.ts"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "vite.config.ts".into(),
            content: r##"import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "index.html".into(),
            content: r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{project_name}}</title>
  </head>
  <body class="bg-zinc-950 text-zinc-100 antialiased">
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.css".into(),
            content: "@import \"tailwindcss\";\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "src/App.tsx".into(),
            content: r##"import { invoke } from '@tauri-apps/api/core';
import { useState } from 'react';

export function App() {
  const [name, setName] = useState('MiniKit');
  const [greeting, setGreeting] = useState('');

  async function handleGreet() {
    try {
      const msg = await invoke<string>('greet', { name });
      setGreeting(msg);
    } catch {
      setGreeting(`Hello, ${name}! (browser preview)`);
    }
  }

  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-4 px-6">
      <h1 className="text-3xl font-semibold tracking-tight">{{project_name}}</h1>
      <p className="text-zinc-400">Tauri v2 (Rust) + React 19 + Tailwind CSS v4</p>
      <div className="flex gap-2">
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          className="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-sm"
        />
        <button
          type="button"
          onClick={() => void handleGreet()}
          className="rounded-lg bg-zinc-100 px-4 py-2 text-sm font-medium text-zinc-950"
        >
          Greet
        </button>
      </div>
      {greeting ? <p className="text-sm text-cyan-400">{greeting}</p> : null}
    </main>
  );
}

export default App;
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/main.tsx".into(),
            content: r##"import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import './index.css';

const rootEl = document.getElementById('root');
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src-tauri/Cargo.toml".into(),
            content: r##"[package]
name = "{{project_slug}}"
version = "0.1.0"
edition = "2021"

[lib]
name = "{{project_ident}}_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
tauri = { version = "2", features = [] }
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src-tauri/build.rs".into(),
            content: "fn main() {\n    tauri_build::build();\n}\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "src-tauri/tauri.conf.json".into(),
            content: r##"{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "{{project_name}}",
  "version": "0.1.0",
  "identifier": "com.minikit.{{project_ident}}",
  "build": {
    "beforeDevCommand": "bun run dev",
    "devUrl": "http://localhost:1420",
    "beforeBuildCommand": "bun run build",
    "frontendDist": "../dist"
  },
  "app": {
    "windows": [
      {
        "title": "{{project_name}}",
        "width": 1024,
        "height": 720
      }
    ]
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src-tauri/src/lib.rs".into(),
            content: r##"#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {name}! From Rust + Tauri v2.")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src-tauri/src/main.rs".into(),
            content: "#![cfg_attr(not(debug_assertions), windows_subsystem = \"windows\")]\n\nfn main() {\n    {{project_ident}}_lib::run();\n}\n".into(),
            binary_content: None,
        },
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\nsrc-tauri/target/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&[
        "typescript",
        "react",
        "unicorn",
    ]));

    Stack {
        hooks: vec![],
        name: "tauri-react".into(),
        runtime: "bun".into(),
        description:
            "Cross-platform Desktop App: Tauri v2 (Rust) + React 19 + Vite + Tailwind v4 + Oxc"
                .into(),
        packages: vec![
            "@tailwindcss/vite".into(),
            "@tauri-apps/api".into(),
            "react".into(),
            "react-dom".into(),
            "tailwindcss".into(),
        ],
        dev_packages: vec![
            "@tauri-apps/cli".into(),
            "oxfmt".into(),
            "oxlint".into(),
            "typescript".into(),
            "vite".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}
