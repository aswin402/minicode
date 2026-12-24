use crate::error::{Result, ToolError};
use crate::tools::minikit::stacks::StackFile;
use crate::tools::minikit::sync::MiniKitSyncEngine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::SystemTime;

/// Represents a modular, composable architecture recipe or component block.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ArchitectureBlock {
    pub name: String,
    pub description: String,
    pub category: String,
    pub supported_runtimes: Vec<String>,
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub dev_packages: Vec<String>,
    pub files: Vec<StackFile>,
}

#[derive(Clone, Debug)]
struct DirectoryBlockCache {
    last_mtime: SystemTime,
    json_count: usize,
    blocks: Vec<ArchitectureBlock>,
}

static BLOCK_DIR_CACHE: LazyLock<RwLock<HashMap<PathBuf, DirectoryBlockCache>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Native manager for modular architecture blocks (Docker, CI, Tailwind, Healthcheck, Gitignore).
pub struct MiniKitBlocksManager;

impl MiniKitBlocksManager {
    /// Clears the directory block cache.
    #[allow(dead_code)]
    pub fn clear_cache() {
        if let Ok(mut cache) = BLOCK_DIR_CACHE.write() {
            cache.clear();
        }
    }

    fn compute_dir_fingerprint(dir: &Path) -> Option<(SystemTime, usize)> {
        let meta = fs::metadata(dir).ok()?;
        if !meta.is_dir() {
            return None;
        }
        let mut latest = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let mut count = 0usize;
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e == "json") {
                    if let Ok(em) = entry.metadata() {
                        if em.is_file() {
                            count += 1;
                            if let Ok(mt) = em.modified() {
                                if mt > latest {
                                    latest = mt;
                                }
                            }
                        }
                    }
                }
            }
        }
        Some((latest, count))
    }

    /// Generates built-in dynamic blocks customized to the project's detected runtime and package manager.
    pub fn get_builtin_blocks(workspace_root: &Path) -> Vec<ArchitectureBlock> {
        let (runtime, pm) = MiniKitSyncEngine::detect_runtime(workspace_root);

        vec![
            Self::generate_docker_block(runtime, pm),
            Self::generate_github_ci_block(runtime, pm),
            Self::generate_gitignore_block(runtime),
            Self::generate_editorconfig_block(),
            Self::generate_healthcheck_block(runtime),
            Self::generate_tailwind_block(runtime),
            Self::generate_oxc_block(),
            Self::generate_biome_block(),
            Self::generate_pyrefly_block(),
            Self::generate_ty_block(),
            Self::generate_vitest_block(),
            Self::generate_drizzle_block(),
            Self::generate_prek_block(runtime),
            Self::generate_justfile_block(workspace_root, runtime, pm),
        ]
    }

    /// Returns all available architecture blocks (workspace custom > user global > built-in).
    pub fn get_all_blocks(workspace_root: &Path) -> Vec<ArchitectureBlock> {
        let mut blocks = Self::get_builtin_blocks(workspace_root);

        let mut search_dirs = vec![
            workspace_root.join(".minicode").join("blocks"),
            workspace_root.join(".minikit").join("blocks"),
        ];

        if let Some(home) = dirs::home_dir() {
            let s1 = home.join(".config").join("minicode").join("blocks");
            let s2 = home.join(".minikit").join("blocks");
            if !search_dirs.contains(&s1) {
                search_dirs.push(s1);
            }
            if !search_dirs.contains(&s2) {
                search_dirs.push(s2);
            }
        }

        // Track overrides so workspace blocks take precedence over global and built-in blocks
        let mut overridden: std::collections::HashSet<String> = std::collections::HashSet::new();

        for dir in search_dirs {
            let Some((current_mtime, current_count)) = Self::compute_dir_fingerprint(&dir) else {
                if let Ok(mut cache) = BLOCK_DIR_CACHE.write() {
                    cache.remove(&dir);
                }
                continue;
            };

            let cached_blocks = {
                let cache = BLOCK_DIR_CACHE.read().ok();
                cache.and_then(|c| {
                    c.get(&dir).and_then(|entry| {
                        if entry.last_mtime == current_mtime && entry.json_count == current_count {
                            Some(entry.blocks.clone())
                        } else {
                            None
                        }
                    })
                })
            };

            let dir_blocks = if let Some(hit) = cached_blocks {
                hit
            } else {
                let mut loaded = Vec::new();
                if let Ok(entries) = fs::read_dir(&dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() && path.extension().is_some_and(|e| e == "json") {
                            match fs::read_to_string(&path)
                                .ok()
                                .and_then(|c| serde_json::from_str::<ArchitectureBlock>(&c).ok())
                            {
                                Some(block) => loaded.push(block),
                                None => tracing::warn!(
                                    path = %path.display(),
                                    "Skipping malformed MiniKit architecture block JSON"
                                ),
                            }
                        }
                    }
                }
                if let Ok(mut cache) = BLOCK_DIR_CACHE.write() {
                    cache.insert(
                        dir.clone(),
                        DirectoryBlockCache {
                            last_mtime: current_mtime,
                            json_count: current_count,
                            blocks: loaded.clone(),
                        },
                    );
                }
                loaded
            };

            for block in dir_blocks {
                let key = block.name.to_ascii_lowercase();
                if overridden.contains(&key) {
                    continue;
                }
                overridden.insert(key);
                if let Some(existing) = blocks
                    .iter_mut()
                    .find(|b| b.name.eq_ignore_ascii_case(&block.name))
                {
                    *existing = block;
                } else {
                    blocks.push(block);
                }
            }
        }

        blocks
    }

    /// Finds a specific block by name.
    pub fn find_block(workspace_root: &Path, name: &str) -> Option<ArchitectureBlock> {
        let norm = name.trim();
        Self::get_all_blocks(workspace_root)
            .into_iter()
            .find(|b| b.name.eq_ignore_ascii_case(norm))
    }

    /// Injects an architecture block into the workspace.
    pub fn add_block(workspace_root: &Path, name: &str, force: bool) -> Result<String> {
        let norm = name.trim();
        let mut all_blocks = Self::get_all_blocks(workspace_root);
        let block = match all_blocks
            .iter()
            .position(|b| b.name.eq_ignore_ascii_case(norm))
        {
            Some(idx) => all_blocks.swap_remove(idx),
            None => {
                let available: Vec<String> = all_blocks.into_iter().map(|b| b.name).collect();
                return Err(ToolError::InvalidArguments {
                    name: "kit_block_add".to_string(),
                    reason: format!(
                        "Architecture block `{}` not found. Available blocks: {}",
                        name,
                        available.join(", ")
                    ),
                }
                .into());
            }
        };

        // 1. Validate every file path strictly within workspace_root BEFORE checking conflicts or writing
        let mut resolved_targets: Vec<(&StackFile, PathBuf)> =
            Vec::with_capacity(block.files.len());
        for f in &block.files {
            let target =
                super::validate_template_rel_path(workspace_root, &f.path, "kit_block_add")?;
            resolved_targets.push((f, target));
        }

        // 2. Conflict detection if force is not set
        if !force {
            let mut existing = Vec::new();
            for (f, target) in &resolved_targets {
                if target.exists() {
                    existing.push(f.path.clone());
                }
            }
            if !existing.is_empty() {
                return Err(ToolError::InvalidArguments {
                    name: "kit_block_add".to_string(),
                    reason: format!(
                        "Block `{}` conflicts with existing files in workspace: {}. Use --force to overwrite.",
                        block.name,
                        existing.join(", ")
                    ),
                }
                .into());
            }
        }

        // 3. Write validated block files
        let mut written_files = Vec::new();
        for (f, target) in resolved_targets {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| ToolError::FileOp {
                    path: parent.display().to_string(),
                    source: e,
                })?;
            }
            if let Some(bin) = &f.binary_content {
                fs::write(&target, bin).map_err(|e| ToolError::FileOp {
                    path: target.display().to_string(),
                    source: e,
                })?;
            } else {
                fs::write(&target, &f.content).map_err(|e| ToolError::FileOp {
                    path: target.display().to_string(),
                    source: e,
                })?;
            }
            written_files.push(f.path.clone());
        }

        let mut out = format!(
            "✔ Successfully added architecture block `{}` ({})\n",
            block.name, block.category
        );
        out.push_str("📁 Files generated:\n");
        for wf in &written_files {
            out.push_str(&format!("  ├── {}\n", wf));
        }

        if !block.packages.is_empty() || !block.dev_packages.is_empty() {
            out.push_str("\n💡 Suggested dependencies to install:\n");
            if !block.packages.is_empty() {
                out.push_str(&format!("  • Packages: {}\n", block.packages.join(", ")));
            }
            if !block.dev_packages.is_empty() {
                out.push_str(&format!(
                    "  • Dev Packages: {}\n",
                    block.dev_packages.join(", ")
                ));
            }
        }

        Ok(out)
    }

    /// Formats a clean Markdown list of all available infra architecture blocks (zero raw ANSI escapes).
    pub fn format_list(workspace_root: &Path) -> String {
        let blocks = Self::get_all_blocks(workspace_root);
        let mut out = format!(
            "🧱 **Available Architecture Blocks ({})**\n\n",
            blocks.len()
        );

        for b in &blocks {
            out.push_str(&format!(
                "  • **`{}`** [{}] ({} files) — {}\n",
                b.name,
                b.category,
                b.files.len(),
                b.description
            ));
        }
        out.push_str(
            "\n💡 Run `minicode block add <name>` or `/kit block add <name>` to inject into project.\n",
        );
        out
    }

    // ── Built-in Block Generators ───────────────────────────────────────────

    fn generate_docker_block(runtime: &str, package_manager: &str) -> ArchitectureBlock {
        let rust_debian = super::versions::infra_default("rust_debian", "debian:trixie-slim");
        let py_ver = super::versions::infra_default("python_version", "3.13");
        let go_ver = super::versions::infra_default("go_version", "1.24");
        let node_ver = super::versions::infra_default("node_version", "22");

        let (dockerfile, dockerignore, compose): (String, &str, &str) = match runtime {
            "rust" | "cargo" => (
                format!(
                    r#"# Multi-stage Rust build with cargo-chef
FROM lukemathwalker/cargo-chef:latest-rust-1 AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
RUN cargo build --release && find target/release -maxdepth 1 -type f -executable -exec cp {{}} /usr/local/bin/app \;

FROM {rust_debian} AS runtime
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /usr/local/bin/app /usr/local/bin/app
USER 10001:10001
CMD ["app"]
"#
                ),
                "target/\n.git/\n.minicode/\n.minikit/\n*.log\n",
                r#"services:
  app:
    build: .
    restart: unless-stopped
    ports:
      - "8080:8080"
"#,
            ),
            "python" | "uv" | "pip" => (
                format!(
                    r#"FROM ghcr.io/astral-sh/uv:python{py_ver}-bookworm-slim AS builder
ENV UV_COMPILE_BYTECODE=1 UV_LINK_MODE=copy
WORKDIR /app
COPY pyproject.toml uv.lock* requirements.txt* ./
RUN if [ -f pyproject.toml ]; then uv sync --no-dev --no-install-project; elif [ -f requirements.txt ]; then uv venv /app/.venv && uv pip install --python /app/.venv/bin/python -r requirements.txt; fi
COPY . /app

FROM python:{py_ver}-slim-bookworm
WORKDIR /app
ENV PATH="/app/.venv/bin:$PATH"
COPY --from=builder /app /app
USER 10001:10001
EXPOSE 8000
CMD ["uvicorn", "app.main:app", "--host", "0.0.0.0", "--port", "8000"]
"#
                ),
                "__pycache__/\n*.pyc\n.venv/\n.git/\n.minicode/\n.pytest_cache/\n",
                r#"services:
  api:
    build: .
    restart: unless-stopped
    ports:
      - "8000:8000"
"#,
            ),
            "go" | "golang" => (
                format!(
                    r#"FROM golang:{go_ver}-alpine AS builder
WORKDIR /app
COPY go.mod go.sum* ./
RUN go mod download
COPY . .
RUN CGO_ENABLED=0 GOOS=linux go build -o /app/server .

FROM alpine:3.21
WORKDIR /app
RUN apk --no-cache add ca-certificates
COPY --from=builder /app/server .
USER 10001:10001
EXPOSE 8080
CMD ["./server"]
"#
                ),
                ".git/\n.minicode/\nbin/\n*.exe\n",
                r#"services:
  app:
    build: .
    restart: unless-stopped
    ports:
      - "8080:8080"
"#,
            ),
            "node" if package_manager != "bun" => {
                let (install_cmd, start_cmd) = match package_manager {
                    "pnpm" => (
                        "RUN corepack enable && pnpm install --frozen-lockfile || pnpm install",
                        "[\"pnpm\", \"start\"]",
                    ),
                    "yarn" => (
                        "RUN corepack enable && yarn install --frozen-lockfile || yarn install",
                        "[\"yarn\", \"start\"]",
                    ),
                    _ => ("RUN npm ci || npm install", "[\"npm\", \"start\"]"),
                };
                (
                    format!(
                        r#"FROM node:{node_ver}-alpine AS base
WORKDIR /app

FROM base AS deps
COPY package.json package-lock.json* pnpm-lock.yaml* yarn.lock* ./
{install_cmd}

FROM base AS release
COPY --from=deps /app/node_modules ./node_modules
COPY . .
USER node
EXPOSE 3000
CMD {start_cmd}
"#
                    ),
                    "node_modules/\n.git/\n.minicode/\ndist/\n.next/\n*.log\n",
                    r#"services:
  web:
    build: .
    restart: unless-stopped
    ports:
      - "3000:3000"
    environment:
      - NODE_ENV=production
"#,
                )
            }
            _ => (
                r#"FROM oven/bun:1-alpine AS base
WORKDIR /app

FROM base AS install
COPY package.json bun.lockb* bun.lock* package-lock.json* ./
RUN bun install --frozen-lockfile || bun install

FROM base AS release
COPY --from=install /app/node_modules node_modules
COPY . .
EXPOSE 3000
CMD ["bun", "run", "start"]
"#
                .to_string(),
                "node_modules/\n.git/\n.minicode/\ndist/\n.next/\n*.log\n",
                r#"services:
  web:
    build: .
    restart: unless-stopped
    ports:
      - "3000:3000"
    environment:
      - NODE_ENV=production
"#,
            ),
        };

        ArchitectureBlock {
            name: "docker".to_string(),
            description: format!(
                "Multi-stage containerization setup tailored for {} ({})",
                runtime, package_manager
            ),
            category: "devops".to_string(),
            supported_runtimes: vec!["any".to_string()],
            packages: vec![],
            dev_packages: vec![],
            files: vec![
                StackFile {
                    path: "Dockerfile".to_string(),
                    content: dockerfile,
                    binary_content: None,
                },
                StackFile {
                    path: ".dockerignore".to_string(),
                    content: dockerignore.to_string(),
                    binary_content: None,
                },
                StackFile {
                    path: "docker-compose.yml".to_string(),
                    content: compose.to_string(),
                    binary_content: None,
                },
            ],
        }
    }

    fn generate_github_ci_block(runtime: &str, package_manager: &str) -> ArchitectureBlock {
        let py_ver = super::versions::infra_default("python_version", "3.13");
        let setup_uv = super::versions::infra_default("setup_uv", "astral-sh/setup-uv@v5");
        let go_ver = super::versions::infra_default("go_version", "1.24");
        let node_ver = super::versions::infra_default("node_version", "22");

        let ci_yaml: String = match runtime {
            "rust" | "cargo" => r#"name: CI

on:
  push:
    branches: [main]
  pull_request:
    branches: [main]

jobs:
  test:
    name: Build & Test
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: clippy, rustfmt
      - uses: Swatinem/rust-cache@v2
      - name: Check Formatting
        run: cargo fmt --all -- --check
      - name: Lint with Clippy
        run: cargo clippy -- -D warnings
      - name: Run Tests
        run: cargo test --all-targets
"#
            .to_string(),
            "python" | "uv" | "pip" => format!(
                r#"name: CI

on:
  push:
    branches: [main]
  pull_request:
    branches: [main]

jobs:
  test:
    name: Test & Lint
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: {setup_uv}
        with:
          enable-cache: true
      - name: Set up Python
        run: uv python install {py_ver}
      - name: Sync Dependencies
        run: uv sync
      - name: Run Tests
        run: uv run pytest
"#
            ),
            "go" | "golang" => format!(
                r#"name: CI

on:
  push:
    branches: [main]
  pull_request:
    branches: [main]

jobs:
  test:
    name: Test & Build
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-go@v5
        with:
          go-version: '{go_ver}'
          cache: true
      - name: Build
        run: go build -v ./...
      - name: Test
        run: go test -v ./...
"#
            ),
            "node" if package_manager != "bun" => {
                let (cache, install, test) = match package_manager {
                    "pnpm" => (
                        "pnpm",
                        "corepack enable && pnpm install --frozen-lockfile",
                        "pnpm test",
                    ),
                    "yarn" => (
                        "yarn",
                        "corepack enable && yarn install --frozen-lockfile",
                        "yarn test",
                    ),
                    _ => ("npm", "npm ci", "npm test --if-present"),
                };
                format!(
                    r#"name: CI

on:
  push:
    branches: [main]
  pull_request:
    branches: [main]

jobs:
  test:
    name: Test & Lint
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: '{node_ver}'
          cache: '{cache}'
      - name: Install Dependencies
        run: {install}
      - name: Run Tests
        run: {test}
"#
                )
            }
            _ => r#"name: CI

on:
  push:
    branches: [main]
  pull_request:
    branches: [main]

jobs:
  test:
    name: Test & Lint
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: oven-sh/setup-bun@v2
        with:
          bun-version: latest
      - name: Install Dependencies
        run: bun install
      - name: Run Tests
        run: bun test || npm test --if-present
"#
            .to_string(),
        };

        ArchitectureBlock {
            name: "github-ci".to_string(),
            description: format!(
                "GitHub Actions automated CI pipeline tailored for {} ({})",
                runtime, package_manager
            ),
            category: "ci".to_string(),
            supported_runtimes: vec!["any".to_string()],
            packages: vec![],
            dev_packages: vec![],
            files: vec![StackFile {
                path: ".github/workflows/ci.yml".to_string(),
                content: ci_yaml,
                binary_content: None,
            }],
        }
    }

    fn generate_gitignore_block(runtime: &str) -> ArchitectureBlock {
        let mut content = String::from(
            r#"# Operating System
.DS_Store
Thumbs.db

# IDE & Editor
.idea/
.vscode/
*.swp
*.swo

# minicode local runtime & transient memory
.minicode/
screenshots/
minikit_docs/packages/
minikit_docs/index.md
minikit_docs/log.md
minikit.json
.env
.env.local
*.log
"#,
        );

        match runtime {
            "rust" | "cargo" => {
                content.push_str("\n# Rust / Cargo\ntarget/\n");
            }
            "python" | "uv" | "pip" => {
                content.push_str("\n# Python\n__pycache__/\n*.py[cod]\n.venv/\nvenv/\n.pytest_cache/\n.ruff_cache/\n");
            }
            "go" | "golang" => {
                content.push_str("\n# Go\nbin/\n*.exe\n*.test\nvendor/\n");
            }
            "flutter" | "dart" => {
                content.push_str("\n# Flutter / Dart\n.dart_tool/\n.flutter-plugins\n.flutter-plugins-dependencies\nbuild/\n");
            }
            _ => {
                content.push_str("\n# Node / Web\nnode_modules/\ndist/\nbuild/\n.next/\n.turbo/\n");
            }
        }

        ArchitectureBlock {
            name: "gitignore".to_string(),
            description: format!("Comprehensive .gitignore tailored for {}", runtime),
            category: "config".to_string(),
            supported_runtimes: vec!["any".to_string()],
            packages: vec![],
            dev_packages: vec![],
            files: vec![StackFile {
                path: ".gitignore".to_string(),
                content,
                binary_content: None,
            }],
        }
    }

    fn generate_editorconfig_block() -> ArchitectureBlock {
        let content = r#"root = true

[*]
charset = utf-8
end_of_line = lf
insert_final_newline = true
trim_trailing_whitespace = true
indent_style = space
indent_size = 2

[*.rs]
indent_size = 4

[*.py]
indent_size = 4

[*.go]
indent_style = tab

[*.md]
trim_trailing_whitespace = false
"#;

        ArchitectureBlock {
            name: "editorconfig".to_string(),
            description: "Cross-editor code formatting guidelines (.editorconfig)".to_string(),
            category: "config".to_string(),
            supported_runtimes: vec!["any".to_string()],
            packages: vec![],
            dev_packages: vec![],
            files: vec![StackFile {
                path: ".editorconfig".to_string(),
                content: content.to_string(),
                binary_content: None,
            }],
        }
    }

    fn generate_healthcheck_block(runtime: &str) -> ArchitectureBlock {
        let (file_path, content) = match runtime {
            "rust" | "cargo" => (
                "src/health.rs",
                r##"use std::time::Instant;

pub struct HealthProbe {
    started_at: Instant,
}

impl Default for HealthProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl HealthProbe {
    pub fn new() -> Self {
        Self { started_at: Instant::now() }
    }

    pub fn status_json(&self) -> String {
        format!(
            r#"{{"status":"ok","uptime_secs":{}}}"#,
            self.started_at.elapsed().as_secs()
        )
    }
}
"##,
            ),
            "python" | "uv" | "pip" => (
                "app/health.py",
                r#"from time import time

_start_time = time()

def get_health_status():
    return {
        "status": "ok",
        "uptime_secs": round(time() - _start_time, 2)
    }
"#,
            ),
            "go" | "golang" => (
                "internal/health/health.go",
                r#"package health

import (
	"encoding/json"
	"net/http"
	"time"
)

var startedAt = time.Now()

func Handler(w http.ResponseWriter, _ *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]any{
		"status":      "ok",
		"uptime_secs": int64(time.Since(startedAt).Seconds()),
	})
}
"#,
            ),
            "flutter" | "dart" => (
                "lib/core/health/health_probe.dart",
                r#"class HealthProbe {
  HealthProbe() : _startedAt = DateTime.now().toUtc();
  final DateTime _startedAt;

  Map<String, dynamic> status() => {
        'status': 'ok',
        'uptime_secs': DateTime.now().toUtc().difference(_startedAt).inSeconds,
      };
}
"#,
            ),
            _ => (
                "src/health.ts",
                r#"const startTime = Date.now();

export function getHealthStatus() {
  return {
    status: "ok",
    uptime_secs: Math.floor((Date.now() - startTime) / 1000),
    timestamp: new Date().toISOString(),
  };
}
"#,
            ),
        };

        ArchitectureBlock {
            name: "healthcheck".to_string(),
            description: "Standard liveness and uptime health probe endpoint".to_string(),
            category: "observability".to_string(),
            supported_runtimes: vec!["any".to_string()],
            packages: vec![],
            dev_packages: vec![],
            files: vec![StackFile {
                path: file_path.to_string(),
                content: content.to_string(),
                binary_content: None,
            }],
        }
    }

    fn generate_tailwind_block(_runtime: &str) -> ArchitectureBlock {
        ArchitectureBlock {
            name: "tailwind".to_string(),
            description:
                "Tailwind CSS v4 CSS-first configuration (@tailwindcss/postcss + entrypoint)"
                    .to_string(),
            category: "ui".to_string(),
            supported_runtimes: vec!["bun".to_string(), "node".to_string(), "npm".to_string()],
            packages: vec!["tailwindcss".to_string()],
            dev_packages: vec!["@tailwindcss/postcss".to_string()],
            files: vec![
                StackFile {
                    path: "src/styles/tailwind.css".to_string(),
                    content: "@import \"tailwindcss\";\n".to_string(),
                    binary_content: None,
                },
                StackFile {
                    path: "postcss.config.mjs".to_string(),
                    content: r#"export default {
  plugins: {
    "@tailwindcss/postcss": {},
  },
};
"#
                    .to_string(),
                    binary_content: None,
                },
            ],
        }
    }

    fn generate_oxc_block() -> ArchitectureBlock {
        ArchitectureBlock {
            name: "oxc".to_string(),
            category: "tooling".to_string(),
            description: "Oxlint + Oxfmt (Rust Oxc ecosystem): 50-100x faster JS/TS/React linting and Prettier-compatible formatting".to_string(),
            supported_runtimes: vec!["bun".to_string(), "node".to_string(), "npm".to_string()],
            packages: vec![],
            dev_packages: vec!["oxlint".to_string(), "oxfmt".to_string()],
            files: crate::tools::minikit::stacks::layers::oxc_config_files(&[
                "typescript",
                "react",
                "unicorn",
            ]),
        }
    }

    fn generate_biome_block() -> ArchitectureBlock {
        ArchitectureBlock {
            name: "biome".to_string(),
            category: "tooling".to_string(),
            description: "Biome v2 (Rust): all-in-one JS/TS/JSON/CSS linter, formatter, and import organizer (`biome.json`)".to_string(),
            supported_runtimes: vec!["bun".to_string(), "node".to_string(), "npm".to_string()],
            packages: vec![],
            dev_packages: vec!["@biomejs/biome".to_string()],
            files: vec![crate::tools::minikit::stacks::layers::biome_config_file()],
        }
    }

    fn generate_pyrefly_block() -> ArchitectureBlock {
        ArchitectureBlock {
            name: "pyrefly".to_string(),
            category: "tooling".to_string(),
            description:
                "Pyrefly (Meta, Rust): ultra-fast Python static type checker & LSP (`pyrefly.toml`)"
                    .to_string(),
            supported_runtimes: vec!["python".to_string(), "uv".to_string()],
            packages: vec![],
            dev_packages: vec!["pyrefly".to_string()],
            files: vec![StackFile {
                path: "pyrefly.toml".to_string(),
                content: r#"project-includes = ["src/**/*.py", "app/**/*.py", "tests/**/*.py"]
search-path = [".", "src"]
"#
                .to_string(),
                binary_content: None,
            }],
        }
    }

    fn generate_ty_block() -> ArchitectureBlock {
        ArchitectureBlock {
            name: "ty".to_string(),
            category: "tooling".to_string(),
            description: "Astral `ty` (Rust): incremental Python type checker paired natively with `uv` and `ruff` (`ty.toml`)".to_string(),
            supported_runtimes: vec!["python".to_string(), "uv".to_string()],
            packages: vec![],
            dev_packages: vec!["ty".to_string()],
            files: vec![StackFile {
                path: "ty.toml".to_string(),
                content: r#"[environment]
python-version = "3.12"

[src]
include = ["src", "app", "tests"]
"#
                .to_string(),
                binary_content: None,
            }],
        }
    }

    fn generate_vitest_block() -> ArchitectureBlock {
        ArchitectureBlock {
            name: "vitest".to_string(),
            category: "testing".to_string(),
            description:
                "Vitest unit & component testing setup (`vitest.config.ts` + starter test)"
                    .to_string(),
            supported_runtimes: vec!["bun".to_string(), "node".to_string(), "npm".to_string()],
            packages: vec![],
            dev_packages: vec!["vitest".to_string()],
            files: vec![
                StackFile {
                    path: "vitest.config.ts".to_string(),
                    content: r#"import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    globals: false,
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
"#
                    .to_string(),
                    binary_content: None,
                },
                StackFile {
                    path: "src/smoke.test.ts".to_string(),
                    content: r#"import { describe, expect, it } from 'vitest';

describe('smoke', () => {
  it('runs vitest cleanly', () => {
    expect(1 + 1).toBe(2);
  });
});
"#
                    .to_string(),
                    binary_content: None,
                },
            ],
        }
    }

    fn generate_drizzle_block() -> ArchitectureBlock {
        ArchitectureBlock {
            name: "drizzle".to_string(),
            category: "database".to_string(),
            description:
                "Drizzle ORM + PostgreSQL schema, client & drizzle-kit config (`drizzle.config.ts`)"
                    .to_string(),
            supported_runtimes: vec!["bun".to_string(), "node".to_string(), "npm".to_string()],
            packages: vec!["drizzle-orm".to_string(), "postgres".to_string()],
            dev_packages: vec!["drizzle-kit".to_string()],
            files: vec![
                StackFile {
                    path: "drizzle.config.ts".to_string(),
                    content: r#"import 'dotenv/config';
import { defineConfig } from 'drizzle-kit';

export default defineConfig({
  schema: './src/db/schema.ts',
  out: './drizzle',
  dialect: 'postgresql',
  dbCredentials: {
    url: process.env.DATABASE_URL ?? '',
  },
});
"#
                    .to_string(),
                    binary_content: None,
                },
                StackFile {
                    path: "src/db/schema.ts".to_string(),
                    content:
                        r#"import { pgTable, serial, text, timestamp } from 'drizzle-orm/pg-core';

export const items = pgTable('items', {
  id: serial('id').primaryKey(),
  title: text('title').notNull(),
  createdAt: timestamp('created_at').defaultNow().notNull(),
});
"#
                        .to_string(),
                    binary_content: None,
                },
                StackFile {
                    path: "src/db/index.ts".to_string(),
                    content: r#"import { drizzle } from 'drizzle-orm/postgres-js';
import postgres from 'postgres';
import * as schema from './schema';

const client = postgres(process.env.DATABASE_URL ?? '', { prepare: false });
export const db = drizzle(client, { schema });
"#
                    .to_string(),
                    binary_content: None,
                },
            ],
        }
    }

    fn generate_prek_block(runtime: &str) -> ArchitectureBlock {
        ArchitectureBlock {
            name: "prek".to_string(),
            category: "tooling".to_string(),
            description: format!(
                "Rust-compatible git pre-commit hooks (`prek` / `pre-commit`) tuned for `{}`",
                runtime
            ),
            supported_runtimes: vec!["any".to_string()],
            packages: vec![],
            dev_packages: vec![],
            files: vec![crate::tools::minikit::stacks::layers::prek_config_file(
                runtime,
            )],
        }
    }

    fn generate_justfile_block(
        workspace_root: &Path,
        runtime: &str,
        pm: &str,
    ) -> ArchitectureBlock {
        let project_name = workspace_root
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("project");
        let mut jf = match runtime {
            "rust" => crate::tools::minikit::stacks::layers::rust_justfile(
                "$RUST_DRIVER run",
                "$RUST_DRIVER clippy --all-targets -- -D warnings",
                "$RUST_DRIVER fmt",
                "$RUST_DRIVER check --all-targets",
                "$RUST_DRIVER test",
                "$RUST_DRIVER build --release",
            ),
            "python" | "uv" => crate::tools::minikit::stacks::layers::standard_justfile(
                "uv run uvicorn app.main:app --reload",
                "uv run ruff check .",
                "uv run ruff format .",
                "uv run pyrefly check",
                "uv run pytest",
                "uv sync --frozen",
            ),
            "go" => crate::tools::minikit::stacks::layers::standard_justfile(
                "go run ./...",
                "go vet ./...",
                "gofmt -w .",
                "go vet ./...",
                "go test -v ./...",
                "go build ./...",
            ),
            "flutter" => crate::tools::minikit::stacks::layers::standard_justfile(
                "flutter run",
                "flutter analyze",
                "dart format .",
                "flutter analyze",
                "flutter test",
                "flutter build web",
            ),
            _ => {
                let runner = match pm {
                    "pnpm" => "pnpm",
                    "yarn" => "yarn",
                    "npm" => "npm run",
                    _ => "bun run",
                };
                crate::tools::minikit::stacks::layers::standard_justfile(
                    &format!("{runner} dev"),
                    &format!("{runner} lint"),
                    &format!("{runner} format"),
                    &format!("{runner} typecheck"),
                    &format!("{runner} test"),
                    &format!("{runner} build"),
                )
            }
        };
        jf.content = jf.content.replace("{{project_name}}", project_name);
        ArchitectureBlock {
            name: "justfile".to_string(),
            category: "tooling".to_string(),
            description: format!("Unified Rust `just` task runner adapted for `{}`", runtime),
            supported_runtimes: vec!["any".to_string()],
            packages: vec![],
            dev_packages: vec![],
            files: vec![jf],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_builtin_blocks_catalogue() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        let blocks = MiniKitBlocksManager::get_builtin_blocks(ws);
        let names: Vec<String> = blocks.iter().map(|b| b.name.clone()).collect();

        assert!(names.contains(&"docker".to_string()));
        assert!(names.contains(&"github-ci".to_string()));
        assert!(names.contains(&"gitignore".to_string()));
        assert!(names.contains(&"editorconfig".to_string()));
        assert!(names.contains(&"healthcheck".to_string()));
        assert!(names.contains(&"tailwind".to_string()));
        assert!(names.contains(&"oxc".to_string()));
        assert!(names.contains(&"biome".to_string()));
        assert!(names.contains(&"pyrefly".to_string()));
        assert!(names.contains(&"ty".to_string()));
        assert!(names.contains(&"vitest".to_string()));
        assert!(names.contains(&"drizzle".to_string()));
        assert!(names.contains(&"prek".to_string()));
        assert!(names.contains(&"justfile".to_string()));
    }

    #[test]
    fn test_add_block_lifecycle_and_conflict_safety() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        // 1. Add editorconfig block
        let res = MiniKitBlocksManager::add_block(ws, "editorconfig", false).unwrap();
        assert!(res.contains("Successfully added architecture block `editorconfig`"));
        assert!(ws.join(".editorconfig").exists());

        // 2. Re-adding without force fails due to existing file
        let res_err = MiniKitBlocksManager::add_block(ws, "editorconfig", false);
        assert!(res_err.is_err());
        assert!(res_err
            .unwrap_err()
            .to_string()
            .contains("conflicts with existing files"));

        // 3. Re-adding with force = true succeeds
        let res_force = MiniKitBlocksManager::add_block(ws, "editorconfig", true).unwrap();
        assert!(res_force.contains("Successfully added architecture block `editorconfig`"));
    }

    #[test]
    fn test_docker_block_adapts_to_runtime() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        // Rust workspace
        fs::write(ws.join("Cargo.toml"), "[package]\nname = \"foo\"\n").unwrap();
        let docker_rust = MiniKitBlocksManager::generate_docker_block("rust", "cargo");
        assert!(docker_rust.files[0].content.contains("cargo-chef"));

        // Python workspace
        let docker_py = MiniKitBlocksManager::generate_docker_block("python", "uv");
        assert!(docker_py.files[0].content.contains("uv"));
        assert!(docker_py.files[0].content.contains(".venv"));

        // Tailwind v4 block must use @tailwindcss/postcss (not v3 autoprefixer)
        let tw = MiniKitBlocksManager::generate_tailwind_block("bun");
        assert!(tw
            .dev_packages
            .contains(&"@tailwindcss/postcss".to_string()));
        assert!(tw.files.iter().any(|f| f.path == "postcss.config.mjs"));
    }

    #[test]
    fn test_add_block_rejects_path_traversal_and_workspace_overrides_builtin() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();
        let blocks_dir = ws.join(".minicode/blocks");
        fs::create_dir_all(&blocks_dir).unwrap();

        let evil = serde_json::json!({
            "name": "evil-escape",
            "description": "attempt traversal",
            "category": "config",
            "supported_runtimes": ["any"],
            "files": [{"path": "../../escaped.txt", "content": "pwn"}]
        });
        fs::write(blocks_dir.join("evil.json"), evil.to_string()).unwrap();
        MiniKitBlocksManager::clear_cache();

        let res = MiniKitBlocksManager::add_block(ws, "evil-escape", true);
        assert!(
            res.is_err(),
            "Path traversal in block file must be rejected"
        );

        // Workspace custom block can override built-in editorconfig
        let custom = serde_json::json!({
            "name": "editorconfig",
            "description": "Custom team editorconfig",
            "category": "config",
            "supported_runtimes": ["any"],
            "files": [{"path": ".editorconfig", "content": "root = true\n# custom\n"}]
        });
        fs::write(blocks_dir.join("editorconfig.json"), custom.to_string()).unwrap();
        MiniKitBlocksManager::clear_cache();
        MiniKitBlocksManager::add_block(ws, "editorconfig", true).unwrap();
        let written = fs::read_to_string(ws.join(".editorconfig")).unwrap();
        assert!(written.contains("# custom"));
    }
}
