#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

/// TypeScript NPM Library powered by tsdown (Rust/Rolldown bundler + .d.ts) + Oxlint & Oxfmt + Vitest + justfile.
pub fn ts_lib() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "type": "module",
  "main": "./dist/index.mjs",
  "types": "./dist/index.d.mts",
  "exports": {
    ".": {
      "types": "./dist/index.d.mts",
      "import": "./dist/index.mjs"
    }
  },
  "files": ["dist"],
  "scripts": {
    "dev": "tsdown --watch",
    "build": "tsdown",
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
    "tsdown": "{{pkg:tsdown}}",
    "typescript": "{{pkg:typescript:^5}}",
    "vitest": "{{pkg:vitest}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsdown.config.ts".into(),
            content: r##"import { defineConfig } from 'tsdown';

export default defineConfig({
  entry: ['src/index.ts'],
  format: ['esm'],
  dts: true,
  clean: true,
});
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
    "moduleResolution": "bundler",
    "strict": true,
    "noEmit": true,
    "isolatedModules": true,
    "declaration": true,
    "skipLibCheck": true
  },
  "include": ["src", "tsdown.config.ts"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.ts".into(),
            content: r##"export interface Result<T, E = Error> {
  ok: boolean;
  value?: T;
  error?: E;
}

/**
 * Wraps a synchronous computation into a structured Result without throwing.
 */
export function tryCatch<T>(fn: () => T): Result<T> {
  try {
    return { ok: true, value: fn() };
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err : new Error(String(err)),
    };
  }
}

/**
 * Converts arbitrary strings into URL-safe lowercase kebab-case slugs.
 */
export function slugify(input: string): string {
  return input
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.test.ts".into(),
            content: r##"import { describe, expect, it } from 'vitest';
import { slugify, tryCatch } from './index';

describe('{{project_slug}} library', () => {
  it('slugifies arbitrary titles', () => {
    expect(slugify('  Hello, Rust + TS!  ')).toBe('hello-rust-ts');
  });

  it('captures thrown errors in tryCatch', () => {
    const ok = tryCatch(() => 21 * 2);
    expect(ok).toEqual({ ok: true, value: 42 });

    const fail = tryCatch(() => {
      throw new Error('boom');
    });
    expect(fail.ok).toBe(false);
    expect(fail.error?.message).toBe('boom');
  });
});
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
        name: "ts-lib".into(),
        runtime: "bun".into(),
        description:
            "TypeScript NPM Package with tsdown (Rust/Rolldown + .d.ts), Oxlint, Oxfmt, Vitest & justfile"
                .into(),
        packages: vec![],
        dev_packages: vec![
            "oxfmt".into(),
            "oxlint".into(),
            "tsdown".into(),
            "typescript".into(),
            "vitest".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// Chrome / Chromium Manifest V3 Browser Extension with Vite, TypeScript, SCSS, Popup + Background + Content Script, Oxc & justfile.
pub fn chrome_extension() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite build --watch",
    "build": "tsc --noEmit && vite build",
    "typecheck": "tsc --noEmit",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "test": "vitest run"
  },
  "devDependencies": {
    "@types/chrome": "{{pkg:@types/chrome}}",
    "@types/node": "{{pkg:@types/node}}",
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
    "module": "ESNext",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "moduleResolution": "bundler",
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
            content: r##"import { resolve } from 'node:path';
import { defineConfig } from 'vite';

export default defineConfig({
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    rollupOptions: {
      input: {
        popup: resolve(import.meta.dirname, 'popup.html'),
        background: resolve(import.meta.dirname, 'src/background.ts'),
        content: resolve(import.meta.dirname, 'src/content.ts'),
      },
      output: {
        entryFileNames: '[name].js',
        chunkFileNames: 'chunks/[name].js',
        assetFileNames: 'assets/[name].[ext]',
      },
    },
  },
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "public/manifest.json".into(),
            content: r##"{
  "manifest_version": 3,
  "name": "{{project_name}}",
  "version": "0.1.0",
  "description": "Manifest V3 browser extension scaffolded with minicode + MiniKit",
  "permissions": ["storage", "activeTab"],
  "action": {
    "default_popup": "popup.html",
    "default_title": "{{project_name}}"
  },
  "background": {
    "service_worker": "background.js",
    "type": "module"
  },
  "content_scripts": [
    {
      "matches": ["https://*/*"],
      "js": ["content.js"]
    }
  ]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "popup.html".into(),
            content: r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>{{project_name}}</title>
  </head>
  <body>
    <main class="popup">
      <h1>{{project_name}}</h1>
      <p id="status" class="status">Ready</p>
      <button id="ping-btn" type="button" class="btn">Ping Background Worker</button>
    </main>
    <script type="module" src="/src/popup.ts"></script>
  </body>
</html>
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/popup.scss".into(),
            content: r##"$bg: #09090b;
$fg: #f4f4f5;
$accent: #38bdf8;

* {
  box-sizing: border-box;
  margin: 0;
  padding: 0;
}

body {
  width: 300px;
  padding: 16px;
  font-family: system-ui, -apple-system, sans-serif;
  background: $bg;
  color: $fg;
}

.popup {
  display: flex;
  flex-direction: column;
  gap: 12px;

  h1 {
    font-size: 1rem;
  }

  .status {
    font-size: 0.85rem;
    color: #a1a1aa;
  }

  .btn {
    cursor: pointer;
    border: none;
    border-radius: 8px;
    padding: 8px 12px;
    font-weight: 600;
    background: $accent;
    color: #082f49;
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/utils.ts".into(),
            content: r##"export interface PingMessage {
  type: 'PING';
}

export interface PongResponse {
  ok: true;
  source: string;
}

export function isPingMessage(msg: unknown): msg is PingMessage {
  return (
    typeof msg === 'object' &&
    msg !== null &&
    'type' in msg &&
    (msg as { type: unknown }).type === 'PING'
  );
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/utils.test.ts".into(),
            content: r##"import { describe, expect, it } from 'vitest';
import { isPingMessage } from './utils';

describe('extension messaging guard', () => {
  it('recognizes valid PING messages', () => {
    expect(isPingMessage({ type: 'PING' })).toBe(true);
    expect(isPingMessage({ type: 'OTHER' })).toBe(false);
    expect(isPingMessage(null)).toBe(false);
  });
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/popup.ts".into(),
            content: r##"import './popup.scss';
import type { PingMessage, PongResponse } from './utils';

const statusEl = document.querySelector<HTMLElement>('#status');
const pingBtn = document.querySelector<HTMLButtonElement>('#ping-btn');

pingBtn?.addEventListener('click', () => {
  const payload: PingMessage = { type: 'PING' };
  chrome.runtime.sendMessage(payload, (response: PongResponse | undefined) => {
    if (statusEl) {
      statusEl.textContent = response?.ok
        ? `Connected (${response.source})`
        : 'No response from service worker';
    }
  });
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/background.ts".into(),
            content: r##"import { isPingMessage, type PongResponse } from './utils';

chrome.runtime.onInstalled.addListener(() => {
  console.info('{{project_name}} installed');
});

chrome.runtime.onMessage.addListener((message: unknown, _sender, sendResponse) => {
  if (isPingMessage(message)) {
    const reply: PongResponse = { ok: true, source: 'service-worker' };
    sendResponse(reply);
  }
  return false;
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/content.ts".into(),
            content: r##"document.documentElement.dataset.minikitExtension = '{{project_slug}}';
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
        name: "chrome-extension".into(),
        runtime: "bun".into(),
        description:
            "Chrome Manifest V3 Extension (Vite + TypeScript + SCSS + Popup/Worker/Content + Oxc & justfile)"
                .into(),
        packages: vec![],
        dev_packages: vec![
            "@types/chrome".into(),
            "@types/node".into(),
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

/// Rust WebAssembly library crate (wasm-bindgen + Serde + native unit tests + justfile).
pub fn rust_wasm() -> Stack {
    Stack {
        hooks: vec![],
        name: "rust-wasm".into(),
        runtime: "cargo".into(),
        description: "Rust WebAssembly Library (wasm-bindgen + Serde + Clippy strict + justfile)"
            .into(),
        packages: vec!["wasm-bindgen".into(), "serde".into(), "serde_json".into()],
        dev_packages: vec![],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "Cargo.toml".into(),
                content: r##"[package]
name = "{{project_ident}}"
version = "0.1.0"
edition = "2021"
description = "Rust WebAssembly library scaffolded with minicode + MiniKit"

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
wasm-bindgen = "{{pkg_raw:wasm-bindgen}}"
serde = { version = "{{pkg_raw:serde}}", features = ["derive"] }
serde_json = "{{pkg_raw:serde_json}}"
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "src/lib.rs".into(),
                content: r##"use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub word_count: usize,
    pub char_count: usize,
}

#[wasm_bindgen]
pub fn greet(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        "Hello from {{project_name}} (WASM)!".to_string()
    } else {
        format!("Hello, {trimmed}, from {{project_name}} (WASM)!")
    }
}

pub fn analyze_text(input: &str) -> Summary {
    Summary {
        word_count: input.split_whitespace().count(),
        char_count: input.chars().count(),
    }
}

#[wasm_bindgen]
pub fn analyze_text_json(input: &str) -> String {
    let summary = analyze_text(input);
    serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_greet_and_analyze() {
        assert!(greet("WebAssembly").contains("WebAssembly"));
        let summary = analyze_text("rust wasm fast");
        assert_eq!(summary.word_count, 3);
        assert_eq!(summary.char_count, 14);
        assert!(analyze_text_json("hello world").contains("\"word_count\":2"));
    }
}
"##
                .into(),
                binary_content: None,
            },
            layers::rust_justfile(
                "wasm-pack build --target web",
                "$RUST_DRIVER clippy --all-targets -- -D warnings",
                "$RUST_DRIVER fmt",
                "$RUST_DRIVER check --all-targets",
                "$RUST_DRIVER test",
                "wasm-pack build --release --target web",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "/target\n/pkg\n".into(),
                binary_content: None,
            },
        ],
    }
}

/// Rust Multi-Crate Workspace (shared `crates/core` library + `crates/cli` binary + workspace deps + justfile).
pub fn rust_workspace() -> Stack {
    Stack {
        hooks: vec![],
        name: "rust-workspace".into(),
        runtime: "cargo".into(),
        description:
            "Rust Multi-Crate Workspace (crates/core lib + crates/cli Clap binary + Clippy strict + justfile)"
                .into(),
        packages: vec![
            "anyhow".into(),
            "clap".into(),
            "serde".into(),
            "serde_json".into(),
            "thiserror".into(),
        ],
        dev_packages: vec![],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "Cargo.toml".into(),
                content: r##"[workspace]
resolver = "2"
members = ["crates/core", "crates/cli"]

[workspace.package]
version = "0.1.0"
edition = "2021"

[workspace.dependencies]
anyhow = "{{pkg_raw:anyhow}}"
clap = { version = "{{pkg_raw:clap}}", features = ["derive"] }
serde = { version = "{{pkg_raw:serde}}", features = ["derive"] }
serde_json = "{{pkg_raw:serde_json}}"
thiserror = "{{pkg_raw:thiserror}}"
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "crates/core/Cargo.toml".into(),
                content: r##"[package]
name = "{{project_ident}}_core"
version.workspace = true
edition.workspace = true

[dependencies]
serde.workspace = true
serde_json.workspace = true
thiserror.workspace = true
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "crates/core/src/lib.rs".into(),
                content: r##"use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CoreError {
    #[error("name must not be empty")]
    EmptyName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Greeting {
    pub message: String,
}

pub fn build_greeting(name: &str) -> Result<Greeting, CoreError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(CoreError::EmptyName);
    }
    Ok(Greeting {
        message: format!("Hello, {trimmed}!"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_greeting() {
        let g = build_greeting("Workspace").expect("valid greeting");
        assert_eq!(g.message, "Hello, Workspace!");
        assert_eq!(build_greeting("   "), Err(CoreError::EmptyName));
    }
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "crates/cli/Cargo.toml".into(),
                content: r##"[package]
name = "{{project_ident}}_cli"
version.workspace = true
edition.workspace = true

[dependencies]
anyhow.workspace = true
clap.workspace = true
serde_json.workspace = true
{{project_ident}}_core = { path = "../core" }
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "crates/cli/src/main.rs".into(),
                content: r##"use anyhow::Result;
use clap::Parser;
use {{project_ident}}_core::build_greeting;

#[derive(Debug, Parser)]
#[command(name = "{{project_slug}}", about = "Multi-crate Rust CLI workspace")]
struct Cli {
    /// Target name to greet
    #[arg(short, long, default_value = "world")]
    name: String,

    /// Emit JSON output
    #[arg(long)]
    json: bool,
}

fn render_output(name: &str, json: bool) -> Result<String> {
    let greeting = build_greeting(name)?;
    if json {
        Ok(serde_json::to_string(&greeting)?)
    } else {
        Ok(greeting.message)
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    println!("{}", render_output(&cli.name, cli.json)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_output_modes() {
        assert_eq!(render_output("Rust", false).expect("text"), "Hello, Rust!");
        let json = render_output("Rust", true).expect("json");
        assert!(json.contains("\"message\":\"Hello, Rust!\""));
    }
}
"##
                .into(),
                binary_content: None,
            },
            layers::rust_justfile(
                "$RUST_DRIVER run -p {{project_ident}}_cli",
                "$RUST_DRIVER clippy --workspace --all-targets -- -D warnings",
                "$RUST_DRIVER fmt --all",
                "$RUST_DRIVER check --workspace --all-targets",
                "$RUST_DRIVER test --workspace",
                "$RUST_DRIVER build --workspace --release",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "/target\n".into(),
                binary_content: None,
            },
        ],
    }
}
