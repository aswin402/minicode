#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

/// HTML5 + Modular SCSS (sass-embedded) + Strict TypeScript + Vite + Oxlint & Oxfmt + Vitest + justfile.
pub fn html_scss_ts() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "preview": "vite preview",
    "typecheck": "tsc --noEmit",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "test": "vitest run"
  },
  "devDependencies": {
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "sass-embedded": "{{pkg:sass-embedded}}",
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
  "compilerOptions": {
    "target": "ES2022",
    "useDefineForClassFields": true,
    "module": "ESNext",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "isolatedModules": true,
    "moduleDetection": "force",
    "noEmit": true,
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noFallthroughCasesInSwitch": true,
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
            content: r##"import { defineConfig } from 'vite';

export default defineConfig({
  css: {
    preprocessorOptions: {
      scss: {},
    },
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
  <body>
    <main class="shell">
      <header class="hero">
        <span class="badge">HTML5 + SCSS + TypeScript + Just</span>
        <h1>{{project_name}}</h1>
        <p class="subtitle">
          Framework-free web starter powered by Vite, modular Sass, strict TypeScript, Oxlint, Oxfmt, and Vitest.
        </p>
      </header>
      <section class="card" aria-label="Interactive Counter">
        <div class="counter-readout">
          <span class="label">Count</span>
          <strong id="counter-value">0</strong>
        </div>
        <div class="actions">
          <button id="btn-dec" class="btn btn--ghost" type="button">−1</button>
          <button id="btn-inc" class="btn btn--primary" type="button">+1</button>
          <button id="btn-reset" class="btn btn--ghost" type="button">Reset</button>
        </div>
      </section>
    </main>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/styles/_tokens.scss".into(),
            content: r##"$font-sans: system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
$font-mono: ui-monospace, 'SFMono-Regular', Menlo, Monaco, Consolas, monospace;

$color-bg: #09090b;
$color-surface: #18181b;
$color-border: #27272a;
$color-text: #f4f4f5;
$color-muted: #a1a1aa;
$color-accent: #10b981;
$color-accent-hover: #059669;

$radius-md: 0.75rem;
$radius-lg: 1rem;
$space-4: 1rem;
$space-6: 1.5rem;
$space-8: 2rem;
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/styles/_reset.scss".into(),
            content: r##"@use './tokens' as *;

*,
*::before,
*::after {
  box-sizing: border-box;
  margin: 0;
  padding: 0;
}

body {
  min-height: 100vh;
  font-family: $font-sans;
  background-color: $color-bg;
  color: $color-text;
  line-height: 1.6;
  -webkit-font-smoothing: antialiased;
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/styles/main.scss".into(),
            content: r##"@use './tokens' as *;
@use './reset';

.shell {
  max-width: 42rem;
  margin: 0 auto;
  padding: 5rem $space-6;
  display: flex;
  flex-direction: column;
  gap: $space-8;
}

.hero {
  display: flex;
  flex-direction: column;
  gap: $space-4;

  h1 {
    font-size: clamp(2rem, 4vw, 3rem);
    letter-spacing: -0.025em;
    line-height: 1.15;
  }
}

.badge {
  width: fit-content;
  font-family: $font-mono;
  font-size: 0.75rem;
  color: $color-accent;
  border: 1px solid rgba($color-accent, 0.35);
  background: rgba($color-accent, 0.1);
  padding: 0.25rem 0.75rem;
  border-radius: 9999px;
}

.subtitle {
  color: $color-muted;
}

.card {
  background: $color-surface;
  border: 1px solid $color-border;
  border-radius: $radius-lg;
  padding: $space-6;
  display: flex;
  flex-direction: column;
  gap: $space-6;
}

.counter-readout {
  display: flex;
  align-items: baseline;
  justify-content: space-between;

  .label {
    color: $color-muted;
    font-size: 0.875rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  strong {
    font-family: $font-mono;
    font-size: 2.5rem;
  }
}

.actions {
  display: flex;
  gap: 0.75rem;
}

.btn {
  cursor: pointer;
  border-radius: $radius-md;
  padding: 0.625rem 1.25rem;
  font-weight: 600;
  font-size: 0.95rem;
  border: 1px solid transparent;
  transition: background-color 150ms ease, border-color 150ms ease;

  &--primary {
    background: $color-accent;
    color: #052e16;

    &:hover {
      background: $color-accent-hover;
    }
  }

  &--ghost {
    background: transparent;
    color: $color-text;
    border-color: $color-border;

    &:hover {
      border-color: $color-muted;
    }
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/counter.ts".into(),
            content: r##"export interface Counter {
  value(): number;
  increment(step?: number): number;
  decrement(step?: number): number;
  reset(): number;
}

export function createCounter(initial = 0): Counter {
  let current = initial;
  return {
    value: () => current,
    increment: (step = 1) => {
      current += step;
      return current;
    },
    decrement: (step = 1) => {
      current -= step;
      return current;
    },
    reset: () => {
      current = initial;
      return current;
    },
  };
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/counter.test.ts".into(),
            content: r##"import { describe, expect, it } from 'vitest';
import { createCounter } from './counter';

describe('createCounter', () => {
  it('increments, decrements, and resets', () => {
    const counter = createCounter(2);
    expect(counter.value()).toBe(2);
    expect(counter.increment()).toBe(3);
    expect(counter.decrement(2)).toBe(1);
    expect(counter.reset()).toBe(2);
  });
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/main.ts".into(),
            content: r##"import './styles/main.scss';
import { createCounter } from './counter';

const counter = createCounter(0);
const valueEl = document.querySelector<HTMLElement>('#counter-value');
const incBtn = document.querySelector<HTMLButtonElement>('#btn-inc');
const decBtn = document.querySelector<HTMLButtonElement>('#btn-dec');
const resetBtn = document.querySelector<HTMLButtonElement>('#btn-reset');

const render = (): void => {
  if (valueEl) {
    valueEl.textContent = String(counter.value());
  }
};

incBtn?.addEventListener('click', () => {
  counter.increment();
  render();
});

decBtn?.addEventListener('click', () => {
  counter.decrement();
  render();
});

resetBtn?.addEventListener('click', () => {
  counter.reset();
  render();
});

render();
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/vite-env.d.ts".into(),
            content: "/// <reference types=\"vite/client\" />\n".into(),
            binary_content: None,
        },
        layers::standard_justfile(
            "bun run dev",
            "bun run lint",
            "bun run format",
            "bun run typecheck",
            "bun run test",
            "bun run build",
        ),
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "html-scss-ts".into(),
        runtime: "bun".into(),
        description:
            "HTML5 + Modular SCSS (sass-embedded) + TypeScript + Vite + Oxlint, Oxfmt, Vitest & justfile"
                .into(),
        packages: vec![],
        dev_packages: vec![
            "oxfmt".into(),
            "oxlint".into(),
            "sass-embedded".into(),
            "typescript".into(),
            "vite".into(),
            "vitest".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// HTML5 + Tailwind CSS v4 (Rust Oxide) + Strict TypeScript + Vite + Oxlint & Oxfmt + Vitest + justfile.
pub fn html_tailwind_ts() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "preview": "vite preview",
    "typecheck": "tsc --noEmit",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "test": "vitest run"
  },
  "dependencies": {
    "@tailwindcss/vite": "{{pkg:@tailwindcss/vite:^4}}",
    "tailwindcss": "{{pkg:tailwindcss:^4}}"
  },
  "devDependencies": {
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
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "moduleResolution": "bundler",
    "isolatedModules": true,
    "noEmit": true,
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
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
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [tailwindcss()],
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
  <body class="min-h-screen bg-zinc-950 text-zinc-100 antialiased">
    <main class="mx-auto flex max-w-2xl flex-col gap-6 px-6 py-24">
      <span class="w-fit rounded-full border border-cyan-500/30 bg-cyan-500/10 px-3 py-1 font-mono text-xs text-cyan-300">
        HTML5 + Tailwind v4 + TypeScript + Just
      </span>
      <h1 class="text-4xl font-semibold tracking-tight">{{project_name}}</h1>
      <p class="text-zinc-400">
        Zero-framework Vite + Tailwind CSS v4 (Rust Oxide) + strict TypeScript starter.
      </p>
      <div class="flex items-center gap-4">
        <button
          id="counter-btn"
          type="button"
          class="rounded-lg bg-cyan-400 px-5 py-2.5 text-sm font-semibold text-zinc-950 hover:bg-cyan-300"
        >
          Count: 0
        </button>
      </div>
    </main>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/style.css".into(),
            content: "@import \"tailwindcss\";\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "src/state.ts".into(),
            content: r##"export function formatCountLabel(count: number): string {
  return `Count: ${count}`;
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/state.test.ts".into(),
            content: r##"import { describe, expect, it } from 'vitest';
import { formatCountLabel } from './state';

describe('formatCountLabel', () => {
  it('formats count label cleanly', () => {
    expect(formatCountLabel(4)).toBe('Count: 4');
  });
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/main.ts".into(),
            content: r##"import './style.css';
import { formatCountLabel } from './state';

let count = 0;
const button = document.querySelector<HTMLButtonElement>('#counter-btn');

button?.addEventListener('click', () => {
  count += 1;
  button.textContent = formatCountLabel(count);
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/vite-env.d.ts".into(),
            content: "/// <reference types=\"vite/client\" />\n".into(),
            binary_content: None,
        },
        layers::standard_justfile(
            "bun run dev",
            "bun run lint",
            "bun run format",
            "bun run typecheck",
            "bun run test",
            "bun run build",
        ),
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "html-tailwind-ts".into(),
        runtime: "bun".into(),
        description:
            "HTML5 + Tailwind CSS v4 (Oxide) + TypeScript + Vite + Oxlint, Oxfmt, Vitest & justfile"
                .into(),
        packages: vec!["@tailwindcss/vite".into(), "tailwindcss".into()],
        dev_packages: vec![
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

/// Vue 3 (<script setup lang="ts">) + Pinia + Tailwind CSS v4 + Vite + vue-tsc + Oxlint & Oxfmt + Vitest + justfile.
pub fn vue_vite() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "vue-tsc -b && vite build",
    "preview": "vite preview",
    "typecheck": "vue-tsc --noEmit",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "test": "vitest run"
  },
  "dependencies": {
    "@tailwindcss/vite": "{{pkg:@tailwindcss/vite:^4}}",
    "pinia": "{{pkg:pinia:^3}}",
    "tailwindcss": "{{pkg:tailwindcss:^4}}",
    "vue": "{{pkg:vue:^3}}"
  },
  "devDependencies": {
    "@vitejs/plugin-vue": "{{pkg:@vitejs/plugin-vue}}",
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "typescript": "{{pkg:typescript:^5}}",
    "vite": "{{pkg:vite}}",
    "vitest": "{{pkg:vitest}}",
    "vue-tsc": "{{pkg:vue-tsc}}"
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
    "module": "ESNext",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "moduleResolution": "bundler",
    "jsx": "preserve",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true
  },
  "include": ["src/**/*.ts", "src/**/*.d.ts", "src/**/*.vue", "vite.config.ts"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "vite.config.ts".into(),
            content: r##"import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [vue(), tailwindcss()],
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
    <div id="app"></div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/style.css".into(),
            content: "@import \"tailwindcss\";\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "src/vite-env.d.ts".into(),
            content: "/// <reference types=\"vite/client\" />\n".into(),
            binary_content: None,
        },
        StackFile {
            path: "src/stores/counter.ts".into(),
            content: r##"import { defineStore } from 'pinia';
import { computed, ref } from 'vue';

export const useCounterStore = defineStore('counter', () => {
  const count = ref(0);
  const doubled = computed(() => count.value * 2);

  function increment(): void {
    count.value += 1;
  }

  return { count, doubled, increment };
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/stores/counter.test.ts".into(),
            content: r##"import { createPinia, setActivePinia } from 'pinia';
import { beforeEach, describe, expect, it } from 'vitest';
import { useCounterStore } from './counter';

describe('useCounterStore', () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it('increments count and updates doubled computed value', () => {
    const store = useCounterStore();
    expect(store.count).toBe(0);
    store.increment();
    expect(store.count).toBe(1);
    expect(store.doubled).toBe(2);
  });
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/App.vue".into(),
            content: r##"<script setup lang="ts">
import { useCounterStore } from './stores/counter';

const counter = useCounterStore();
</script>

<template>
  <main class="mx-auto flex min-h-screen max-w-2xl flex-col items-center justify-center gap-6 px-6 text-center">
    <h1 class="text-4xl font-semibold tracking-tight">{{project_name}}</h1>
    <p class="text-zinc-400">Vue 3 + Pinia + Tailwind v4 + Vite + Oxlint, Oxfmt &amp; Vitest.</p>
    <button
      type="button"
      class="rounded-lg bg-emerald-400 px-5 py-2.5 text-sm font-semibold text-zinc-950 hover:bg-emerald-300"
      @click="counter.increment()"
    >
      Count: {{ counter.count }} (x2 = {{ counter.doubled }})
    </button>
  </main>
</template>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/main.ts".into(),
            content: r##"import { createPinia } from 'pinia';
import { createApp } from 'vue';
import App from './App.vue';
import './style.css';

createApp(App).use(createPinia()).mount('#app');
"##
            .into(),
            binary_content: None,
        },
        layers::standard_justfile(
            "bun run dev",
            "bun run lint",
            "bun run format",
            "bun run typecheck",
            "bun run test",
            "bun run build",
        ),
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "vue-vite".into(),
        runtime: "bun".into(),
        description:
            "Vue 3 (<script setup>) + Pinia + Tailwind v4 + Vite + vue-tsc + Oxlint, Oxfmt & Vitest"
                .into(),
        packages: vec![
            "@tailwindcss/vite".into(),
            "pinia".into(),
            "tailwindcss".into(),
            "vue".into(),
        ],
        dev_packages: vec![
            "@vitejs/plugin-vue".into(),
            "oxfmt".into(),
            "oxlint".into(),
            "typescript".into(),
            "vite".into(),
            "vitest".into(),
            "vue-tsc".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// SolidJS + TypeScript + Tailwind CSS v4 + Vite + Oxlint & Oxfmt + justfile.
pub fn solid_vite() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "preview": "vite preview",
    "typecheck": "tsc --noEmit",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check"
  },
  "dependencies": {
    "@tailwindcss/vite": "{{pkg:@tailwindcss/vite:^4}}",
    "solid-js": "{{pkg:solid-js:^1}}",
    "tailwindcss": "{{pkg:tailwindcss:^4}}"
  },
  "devDependencies": {
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "typescript": "{{pkg:typescript:^5}}",
    "vite": "{{pkg:vite:^6}}",
    "vite-plugin-solid": "{{pkg:vite-plugin-solid:^2}}"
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
    "module": "ESNext",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "moduleResolution": "bundler",
    "jsx": "preserve",
    "jsxImportSource": "solid-js",
    "strict": true,
    "noEmit": true,
    "isolatedModules": true,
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
import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';

export default defineConfig({
  plugins: [solid(), tailwindcss()],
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
    <script type="module" src="/src/index.tsx"></script>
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
            content: r##"import { createSignal } from 'solid-js';

export function App() {
  const [count, setCount] = createSignal(0);

  return (
    <main class="mx-auto flex min-h-screen max-w-2xl flex-col items-center justify-center gap-6 px-6 text-center">
      <h1 class="text-4xl font-semibold tracking-tight">{{project_name}}</h1>
      <p class="text-zinc-400">SolidJS fine-grained signals + Tailwind v4 + Vite + Oxlint &amp; Oxfmt.</p>
      <button
        type="button"
        class="rounded-lg bg-sky-400 px-5 py-2.5 text-sm font-semibold text-zinc-950 hover:bg-sky-300"
        onClick={() => setCount((c) => c + 1)}
      >
        Count: {count()}
      </button>
    </main>
  );
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.tsx".into(),
            content: r##"import { render } from 'solid-js/web';
import { App } from './App';
import './index.css';

const root = document.getElementById('root');
if (root) {
  render(() => <App />, root);
}
"##
            .into(),
            binary_content: None,
        },
        layers::standard_justfile(
            "bun run dev",
            "bun run lint",
            "bun run format",
            "bun run typecheck",
            "bun run typecheck",
            "bun run build",
        ),
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "solid-vite".into(),
        runtime: "bun".into(),
        description: "SolidJS + TypeScript + Tailwind v4 + Vite + Oxlint, Oxfmt & justfile".into(),
        packages: vec![
            "@tailwindcss/vite".into(),
            "solid-js".into(),
            "tailwindcss".into(),
        ],
        dev_packages: vec![
            "oxfmt".into(),
            "oxlint".into(),
            "typescript".into(),
            "vite".into(),
            "vite-plugin-solid".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}
