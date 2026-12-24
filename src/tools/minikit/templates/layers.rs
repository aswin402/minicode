//! Composable Rust-native toolchain layer builders shared across MiniKit stacks & blocks.
//!
//! Centralizing `.oxlintrc.json`, `.oxfmtrc.json`, `biome.json`, Python `[tool.ruff]`/`[tool.pyrefly]`/`[tool.ty]`,
//! `justfile`, and `.gitignore` builders eliminates config drift across 25+ stacks & variants.

use crate::tools::minikit::stacks::StackFile;

/// Generates `.oxlintrc.json` and `.oxfmtrc.json` for VoidZero's Rust Oxc toolchain (`oxlint` + `oxfmt`).
pub fn oxc_config_files(plugins: &[&str]) -> Vec<StackFile> {
    let plugins_json = plugins
        .iter()
        .map(|p| format!("\"{}\"", p))
        .collect::<Vec<_>>()
        .join(", ");
    let rules_section = if plugins.contains(&"react") {
        r#",
  "rules": {
    "react/react-in-jsx-scope": "off"
  }"#
    } else {
        ""
    };

    vec![
        StackFile {
            path: ".oxlintrc.json".into(),
            content: format!(
                r#"{{
  "$schema": "./node_modules/oxlint/configuration_schema.json",
  "plugins": [{plugins_json}],
  "categories": {{
    "correctness": "error",
    "suspicious": "warn"
  }}{rules_section},
  "ignorePatterns": [
    "dist/**",
    "build/**",
    ".next/**",
    ".astro/**",
    ".svelte-kit/**",
    "coverage/**",
    "node_modules/**"
  ]
}}
"#
            ),
            binary_content: None,
        },
        StackFile {
            path: ".oxfmtrc.json".into(),
            content: r#"{
  "$schema": "./node_modules/oxfmt/configuration_schema.json",
  "printWidth": 100,
  "tabWidth": 2,
  "useTabs": false,
  "semi": true,
  "singleQuote": true,
  "trailingComma": "all",
  "ignorePatterns": [
    "dist/**",
    "build/**",
    ".next/**",
    ".astro/**",
    ".svelte-kit/**",
    "coverage/**",
    "node_modules/**"
  ]
}
"#
            .into(),
            binary_content: None,
        },
    ]
}

/// Generates a Biome v2 `biome.json` (single-binary Rust linter + formatter + import organizer).
pub fn biome_config_file() -> StackFile {
    StackFile {
        path: "biome.json".into(),
        content: r#"{
  "$schema": "./node_modules/@biomejs/biome/configuration_schema.json",
  "vcs": {
    "enabled": true,
    "clientKind": "git",
    "useIgnoreFile": true
  },
  "files": {
    "ignoreUnknown": false,
    "includes": [
      "**",
      "!dist",
      "!build",
      "!.next",
      "!.astro",
      "!.svelte-kit",
      "!node_modules",
      "!coverage",
      "!.minicode",
      "!minikit_docs"
    ]
  },
  "formatter": {
    "enabled": true,
    "indentStyle": "space",
    "indentWidth": 2,
    "lineWidth": 100
  },
  "assist": {
    "enabled": true,
    "actions": {
      "source": {
        "organizeImports": "on"
      }
    }
  },
  "linter": {
    "enabled": true,
    "rules": {
      "recommended": true
    }
  },
  "javascript": {
    "formatter": {
      "quoteStyle": "single",
      "trailingCommas": "all"
    }
  }
}
"#
        .into(),
        binary_content: None,
    }
}

/// Generates standard Python Rust-toolchain config sections (`ruff` + `pyrefly` or `ty` + `pytest`)
/// to embed cleanly into `pyproject.toml`.
pub fn python_tool_sections(src_dir: &str, typechecker: &str) -> String {
    let typecheck_block = if typechecker.eq_ignore_ascii_case("ty") {
        format!(
            r#"[tool.ty.environment]
python-version = "3.12"

[tool.ty.src]
include = ["{src_dir}", "tests"]
"#
        )
    } else {
        format!(
            r#"[tool.pyrefly]
project-includes = ["{src_dir}/**/*.py", "tests/**/*.py"]
search-path = ["."]
"#
        )
    };

    let pytest_pythonpath = if src_dir == "src" { "src" } else { "." };

    format!(
        r#"[tool.ruff]
line-length = 100
target-version = "py312"

[tool.ruff.lint]
select = ["E", "F", "I", "UP", "B", "SIM"]

{typecheck_block}
[tool.pytest.ini_options]
testpaths = ["tests"]
pythonpath = ["{pytest_pythonpath}"]
"#
    )
}

/// Generates a clean unified `justfile` with `dev`, `lint`, `fmt`, `typecheck`, `test`, `check`, and `build`.
pub fn standard_justfile(
    dev_cmd: &str,
    lint_cmd: &str,
    fmt_cmd: &str,
    typecheck_cmd: &str,
    test_cmd: &str,
    build_cmd: &str,
) -> StackFile {
    StackFile {
        path: "justfile".into(),
        content: format!(
            r#"# Unified task runner for {{{{project_name}}}} (powered by `just`)

default:
    @just --list

dev:
    {dev_cmd}

lint:
    {lint_cmd}

fmt:
    {fmt_cmd}

typecheck:
    {typecheck_cmd}

test:
    {test_cmd}

build:
    {build_cmd}

check: lint typecheck test
"#
        ),
        binary_content: None,
    }
}

/// Generates a Rust `justfile` that prefers `forge` (0xtlt/forge) when installed
/// and falls back transparently to `cargo` (override via `RUST_DRIVER=cargo`).
pub fn rust_justfile(
    dev_cmd: &str,
    lint_cmd: &str,
    fmt_cmd: &str,
    typecheck_cmd: &str,
    test_cmd: &str,
    build_cmd: &str,
) -> StackFile {
    StackFile {
        path: "justfile".into(),
        content: format!(
            r#"# Unified task runner for {{{{project_name}}}} (powered by `just`)
# Prefers `forge` (0xtlt/forge) when installed, falling back transparently to `cargo`.

export RUST_DRIVER := env_var_or_default("RUST_DRIVER", `if command -v forge >/dev/null 2>&1; then echo forge; elif [ -n "${{HOME:-}}" ] && [ -x "$HOME/.forge/bin/forge" ]; then echo "$HOME/.forge/bin/forge"; else echo cargo; fi`)

default:
    @just --list

dev:
    {dev_cmd}

lint:
    {lint_cmd}

fmt:
    {fmt_cmd}

typecheck:
    {typecheck_cmd}

test:
    {test_cmd}

build:
    {build_cmd}

check: lint typecheck test
"#
        ),
        binary_content: None,
    }
}

/// Generates a clean `.pre-commit-config.yaml` compatible with both `prek` (Rust) and `pre-commit`.
pub fn prek_config_file(runtime: &str) -> StackFile {
    let content = match runtime {
        "python" | "uv" | "pip" => {
            r#"repos:
  - repo: local
    hooks:
      - id: ruff-check
        name: ruff check (Rust Python linter)
        entry: uv run ruff check --fix
        language: system
        types: [python]
      - id: ruff-format
        name: ruff format (Rust Python formatter)
        entry: uv run ruff format --check
        language: system
        types: [python]
      - id: pyrefly-check
        name: pyrefly check (Rust Python type checker)
        entry: uv run pyrefly check
        language: system
        pass_filenames: false
"#
        }
        "rust" | "cargo" => {
            r#"repos:
  - repo: local
    hooks:
      - id: cargo-fmt
        name: cargo fmt --check
        entry: cargo fmt -- --check
        language: system
        pass_filenames: false
      - id: cargo-clippy
        name: cargo clippy -D warnings
        entry: cargo clippy --all-targets -- -D warnings
        language: system
        pass_filenames: false
"#
        }
        "go" | "golang" => {
            r#"repos:
  - repo: local
    hooks:
      - id: gofmt
        name: gofmt check
        entry: gofmt -l .
        language: system
        pass_filenames: false
      - id: go-vet
        name: go vet ./...
        entry: go vet ./...
        language: system
        pass_filenames: false
"#
        }
        _ => {
            r#"repos:
  - repo: local
    hooks:
      - id: oxlint
        name: oxlint (Rust JS/TS linter)
        entry: bun run lint
        language: system
        pass_filenames: false
      - id: oxfmt
        name: oxfmt (Rust JS/TS formatter)
        entry: bun run format:check
        language: system
        pass_filenames: false
"#
        }
    };

    StackFile {
        path: ".pre-commit-config.yaml".into(),
        content: content.into(),
        binary_content: None,
    }
}
