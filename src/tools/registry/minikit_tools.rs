use crate::agent::provider::ToolSchema;
use crate::error::Result;
use crate::tools::param::*;
use serde_json::json;
use std::path::Path;

pub fn get_schemas() -> Vec<ToolSchema> {
    vec![
        ToolSchema {
            name: "kit_stack_list".to_string(),
            description: "List all available MiniKit project templates (React Vite, Next.js, FastAPI, Flutter, Hono, PERN, MERN, Rust CLI, Static, etc.) with file counts and technology tags.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "category": {
                        "type": "string",
                        "description": "Optional category filter (e.g. 'frontend', 'backend', 'app')"
                    }
                }
            }),
        },
        ToolSchema {
            name: "kit_stack_show".to_string(),
            description: "Inspect the exact structure, package dependencies, and files of a specific MiniKit stack template or remote GitHub repository (e.g. 'gh:owner/repo').".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "stack_name": {
                        "type": "string",
                        "description": "Name of the stack template or remote GitHub repo (e.g. 'next-template', 'react-vite-gsap', 'fastapi', 'gh:owner/repo')"
                    }
                },
                "required": ["stack_name"]
            }),
        },
        ToolSchema {
            name: "kit_stack_add".to_string(),
            description: "Scaffold a complete starter project or modern landing page in one call (files, Rust-native tooling like Oxlint/Oxfmt/Biome/tsdown/Ruff/Pyrefly/ty, justfile workflows, dependency install, .minicode/minicode.md and minikit_docs). Supports `stack:variant` shorthand or optional `variant` param. Built-in stacks: react-vite, react-vite-full, react-vite-gsap, react-vite-biome, tanstack-react (React SPAs); next-template, next-minimal, next-drizzle (Next.js); html-scss-ts, html-tailwind-ts, vue-vite, solid-vite, astro-site, sveltekit, static-website (Vanilla/Vue/Solid/Astro/Svelte/Static); hono-api, hono-drizzle, hono-full, elysia-api, cloudflare-worker, express-api (Bun/Node/Edge APIs); bun-monorepo, mern, pern, tauri-react, ts-lib, chrome-extension (Fullstack/Monorepo/Desktop/Libs/Extensions); mcp-server-ts, mcp-server-py (MCP Servers); fastapi, fastapi-minimal, fastapi-ai, python-cli, python-data (Python uv+Ruff+Pyrefly/ty); rust-cli, rust-cli-async, rust-axum, rust-tui, rust-wasm, rust-workspace (Rust); go-api, go-fiber, go-cli (Go); flutter-riverpod, flutter-minimal (Flutter). Also accepts remote templates as 'gh:owner/repo[/path][#ref]' or 'gitlab:owner/repo'. Do NOT use to add packages to an existing project; use kit_add or exec_cmd.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "stack_name": {
                        "type": "string",
                        "description": "Name of the stack template, `stack:variant` shorthand, or remote Git repo (e.g. 'html-scss-ts', 'vue-vite', 'elysia-api', 'mcp-server-ts', 'ts-lib', 'rust-workspace', 'fastapi:ai', 'gh:owner/repo')"
                    },
                    "variant": {
                        "type": "string",
                        "description": "Optional variant suffix (e.g. 'minimal', 'drizzle', 'biome', 'ai', 'async') combined as `<stack_name>-<variant>`"
                    },
                    "target_dir": {
                        "type": "string",
                        "description": "Optional target directory. Default to '.' (workspace root) or omit. DO NOT create nested subdirectories (e.g. do not pass 'my-app' or 'project-name') unless explicitly requested by the user or configuring a monorepo package."
                    },
                    "no_install": {
                        "type": "boolean",
                        "description": "If true, skips running automatic package installation (bun install, uv sync, cargo check, etc.)"
                    },
                    "force": {
                        "type": "boolean",
                        "description": "If true, overwrites existing user-modified files at the destination (default false preserves customized files)"
                    },
                    "dry_run": {
                        "type": "boolean",
                        "description": "If true, previews resolved dynamic versions and file changes without writing to disk"
                    }
                },
                "required": ["stack_name"]
            }),
        },
        ToolSchema {
            name: "kit_stack_diff".to_string(),
            description: "Inspect architectural drift between workspace files and the canonical stack template. Identifies missing or modified files, with optional self-healing via apply: true.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "stack_name": {
                        "type": "string",
                        "description": "Optional stack template name (defaults to stack configured in minikit.json)"
                    },
                    "apply": {
                        "type": "boolean",
                        "description": "If true, automatically re-scaffolds and restores any missing architecture template files"
                    }
                }
            }),
        },
        ToolSchema {
            name: "kit_skill_list".to_string(),
            description: "List all active workspace skills and built-in domain skills from the MiniVault catalog available for installation.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolSchema {
            name: "kit_skill_show".to_string(),
            description: "Read the complete guidelines, instructions, and coding standards of a specific domain skill.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "skill_name": {
                        "type": "string",
                        "description": "Name of the skill to inspect (e.g. 'react', 'next', 'tailwind', 'rust', 'frontend-design')"
                    }
                },
                "required": ["skill_name"]
            }),
        },
        ToolSchema {
            name: "kit_skill_install".to_string(),
            description: "Install a battle-tested technology skill package from the built-in catalog into the project (.minicode/skills/<name>/SKILL.md) and update manifest.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "skill_name": {
                        "type": "string",
                        "description": "Name of the skill to install (e.g. 'react', 'next', 'tailwind', 'rust', 'frontend-design', 'ui-ux-pro-max')"
                    }
                },
                "required": ["skill_name"]
            }),
        },
        ToolSchema {
            name: "kit_info".to_string(),
            description: "Query upstream registries (npm, PyPI, crates.io, pub.dev, Go proxy) for real-time package metadata, latest version, description, and repository URL.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the package or library (e.g. 'hono', 'zod', 'fastapi', 'tokio', 'riverpod')"
                    },
                    "runtime": {
                        "type": "string",
                        "description": "Optional ecosystem ('npm', 'pypi', 'cargo', 'pub', 'go'). Auto-detected from workspace if omitted."
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "kit_add".to_string(),
            description: "Add a verified package to the workspace dependencies manifest (package.json, Cargo.toml, pyproject.toml, requirements.txt, pubspec.yaml, go.mod) and sync minikit.json.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the package to add"
                    },
                    "version": {
                        "type": "string",
                        "description": "Optional version specifier (defaults to latest upstream version)"
                    },
                    "runtime": {
                        "type": "string",
                        "description": "Optional ecosystem ('npm', 'pypi', 'cargo', 'pub', 'go'). Auto-detected if omitted."
                    },
                    "is_dev": {
                        "type": "boolean",
                        "description": "If true, add as a development dependency"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "kit_outdated".to_string(),
            description: "Audit workspace dependencies concurrently against live registries (npm, PyPI, crates.io, pub.dev, Go proxy) and report major, minor, and patch version drift.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolSchema {
            name: "kit_sync".to_string(),
            description: "Scan project files and packages to update minikit.json, synchronize .minicode/minicode.md, and update spec-driven workflow docs in minikit_docs/.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolSchema {
            name: "kit_doctor".to_string(),
            description: "Run environment diagnostics to verify installed runtimes (Bun, Node.js, UV/Python, Cargo, Flutter) and template database health.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolSchema {
            name: "kit_stack_new".to_string(),
            description: "Create a new custom stack template specification in `.minicode/stacks/<name>.json` (or globally in `~/.config/minicode/stacks/`).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name for the new custom stack template"
                    },
                    "runtime": {
                        "type": "string",
                        "description": "Optional runtime ecosystem ('bun', 'node', 'uv', 'cargo', 'flutter'). Defaults to 'bun'."
                    },
                    "global": {
                        "type": "boolean",
                        "description": "If true, saves globally in ~/.config/minicode/stacks/ instead of workspace .minicode/stacks/"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "kit_stack_remove".to_string(),
            description: "Delete a custom stack template specification from `.minicode/stacks/<name>.json` (or globally).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the custom stack template to delete"
                    },
                    "global": {
                        "type": "boolean",
                        "description": "If true, deletes from global ~/.config/minicode/stacks/ instead of workspace"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "kit_stack_reset".to_string(),
            description: "Reset one or all built-in stack templates in the local stack database (`~/.config/minicode/stacks/*.json`) back to their canonical embedded definitions.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "stack_name": {
                        "type": "string",
                        "description": "Optional name of a specific built-in stack to reset (e.g. 'react-vite-full', 'fastapi'). Omit to reset/re-seed all built-in stacks."
                    }
                }
            }),
        },
        ToolSchema {
            name: "kit_stack_snapshot".to_string(),
            description: "Snapshot and export the current workspace or repository into a reusable MiniKit stack template JSON in `.minicode/stacks/<name>.json` (or globally in `~/.config/minicode/stacks/<name>.json`) for reuse via `kit_stack_add`.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the new stack template (e.g. 'my-api', 'auth-service', 'portfolio')"
                    },
                    "description": {
                        "type": "string",
                        "description": "Optional human-readable description of the template"
                    },
                    "global": {
                        "type": "boolean",
                        "description": "If true, saves globally in ~/.config/minicode/stacks/ instead of local .minicode/stacks/"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "kit_skill_remove".to_string(),
            description: "Remove and uninstall a domain skill from the project workspace (.minicode/skills/<name> and manifest active_skills).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "skill_name": {
                        "type": "string",
                        "description": "Name of the skill to remove (e.g. 'react', 'next', 'tailwind', 'rust')"
                    }
                },
                "required": ["skill_name"]
            }),
        },
        ToolSchema {
            name: "kit_remove".to_string(),
            description: "Remove a package dependency from the project manifest (package.json, Cargo.toml, pyproject.toml, requirements.txt, pubspec.yaml) and update minikit.json.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the package to remove"
                    },
                    "runtime": {
                        "type": "string",
                        "description": "Optional ecosystem ('npm', 'pypi', 'cargo', 'pub'). Auto-detected if omitted."
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "kit_block_list".to_string(),
            description: "List all available modular architecture & Rust-tooling blocks (docker, github-ci, gitignore, editorconfig, healthcheck, tailwind, oxc, biome, pyrefly, ty, vitest, drizzle, prek, justfile) and custom workspace blocks.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolSchema {
            name: "kit_block_show".to_string(),
            description: "Inspect the files, dependencies, and contents of a specific modular architecture or Rust-tooling block.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the block to inspect (e.g. 'oxc', 'biome', 'pyrefly', 'ty', 'vitest', 'drizzle', 'prek', 'justfile', 'docker', 'github-ci', 'tailwind')"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "kit_block_add".to_string(),
            description: "Add a modular architecture or Rust-tooling block (oxc, biome, pyrefly, ty, vitest, drizzle, prek, justfile, docker, github-ci, gitignore, editorconfig, healthcheck, tailwind) into the workspace with conflict detection.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the block to add (e.g. 'oxc', 'biome', 'pyrefly', 'ty', 'vitest', 'drizzle', 'prek', 'justfile', 'docker', 'github-ci', 'tailwind')"
                    },
                    "force": {
                        "type": "boolean",
                        "description": "If true, overwrite existing files without prompting"
                    }
                },
                "required": ["name"]
            }),
        },
    ]
}

const STACK_NAME_ALIASES: &[&str] = &["stack_name", "name", "stack", "template"];
const NAME_STACK_ALIASES: &[&str] = &["name", "stack_name", "stack"];
const SKILL_NAME_ALIASES: &[&str] = &["skill_name", "name", "skill"];
const PKG_NAME_ALIASES: &[&str] = &["name", "pkg", "package"];
const BLOCK_NAME_ALIASES: &[&str] = &["name", "block", "block_name"];

pub async fn dispatch(
    tool_name: &str,
    args: &serde_json::Value,
    workspace_root: &Path,
) -> Option<Result<String>> {
    let res: Result<String> = match tool_name {
        "kit_stack_list" | "minikit_stack_list" => {
            let category = opt_str(args, "category");
            crate::tools::minikit::MiniKitService::list_stacks(workspace_root, category).await
        }
        "kit_stack_show" | "minikit_stack_show" => {
            async {
                let stack_name =
                    require_str_with_aliases(args, STACK_NAME_ALIASES, "kit_stack_show")?;
                crate::tools::minikit::MiniKitService::show_stack(workspace_root, stack_name).await
            }
            .await
        }
        "kit_stack_add" | "minikit_stack_add" => {
            async {
                let raw_stack_name =
                    require_str_with_aliases(args, STACK_NAME_ALIASES, "kit_stack_add")?;
                let effective_stack = match opt_str(args, "variant") {
                    Some(v) if !v.trim().is_empty() => {
                        format!("{}-{}", raw_stack_name.trim(), v.trim())
                    }
                    _ => raw_stack_name.to_string(),
                };
                let target_dir = opt_path(args)
                    .or_else(|| opt_str(args, "target_dir"))
                    .or_else(|| opt_str(args, "dir"));
                let no_install = opt_bool(args, "no_install", false);
                let force = opt_bool(args, "force", false);
                let dry_run = opt_bool(args, "dry_run", false);
                let res = crate::tools::minikit::MiniKitService::add_stack_with_options(
                    workspace_root,
                    &effective_stack,
                    target_dir,
                    no_install,
                    force,
                    dry_run,
                )
                .await?;
                if !dry_run {
                    crate::context::working_memory::WorkingMemory::new(workspace_root)
                        .reconcile_stack_choice(&effective_stack);
                }
                Ok(res)
            }
            .await
        }
        "kit_stack_new" | "minikit_stack_new" => {
            async {
                let name = require_str_with_aliases(args, NAME_STACK_ALIASES, "kit_stack_new")?;
                let runtime = opt_str(args, "runtime").unwrap_or("bun");
                let global = opt_bool(args, "global", false);
                crate::tools::minikit::MiniKitService::create_custom_stack(
                    workspace_root,
                    name,
                    runtime,
                    global,
                )
                .await
            }
            .await
        }
        "kit_stack_remove" | "minikit_stack_remove" => {
            async {
                let name = require_str_with_aliases(args, NAME_STACK_ALIASES, "kit_stack_remove")?;
                let global = opt_bool(args, "global", false);
                crate::tools::minikit::MiniKitService::delete_custom_stack(
                    workspace_root,
                    name,
                    global,
                )
                .await
            }
            .await
        }
        "kit_stack_reset" | "minikit_stack_reset" => {
            let stack_name = opt_str(args, "stack_name")
                .or_else(|| opt_str(args, "name"))
                .or_else(|| opt_str(args, "stack"));
            crate::tools::minikit::MiniKitService::reset_builtin_stacks(stack_name).await
        }
        "kit_stack_snapshot"
        | "minikit_stack_snapshot"
        | "kit_stack_export"
        | "minikit_stack_export" => {
            async {
                let name =
                    require_str_with_aliases(args, NAME_STACK_ALIASES, "kit_stack_snapshot")?;
                let description = opt_str(args, "description");
                let global = opt_bool(args, "global", false);
                crate::tools::minikit::MiniKitService::snapshot_stack(
                    workspace_root,
                    name,
                    description,
                    global,
                )
                .await
            }
            .await
        }
        "kit_stack_diff" | "minikit_stack_diff" => {
            let stack_name = opt_str(args, "stack_name").or_else(|| opt_str(args, "name"));
            let apply = opt_bool(args, "apply", false);
            crate::tools::minikit::MiniKitService::diff_stack(workspace_root, stack_name, apply)
                .await
        }
        "kit_skill_list" | "minikit_skill_list" => {
            crate::tools::minikit::MiniKitService::list_skills(workspace_root).await
        }
        "kit_skill_show" | "minikit_skill_show" => {
            async {
                let skill_name =
                    require_str_with_aliases(args, SKILL_NAME_ALIASES, "kit_skill_show")?;
                crate::tools::minikit::MiniKitService::show_skill(workspace_root, skill_name).await
            }
            .await
        }
        "kit_skill_install" | "minikit_skill_install" => {
            async {
                let skill_name =
                    require_str_with_aliases(args, SKILL_NAME_ALIASES, "kit_skill_install")?;
                crate::tools::minikit::MiniKitService::install_skill(workspace_root, skill_name)
                    .await
            }
            .await
        }
        "kit_skill_remove" | "minikit_skill_remove" => {
            async {
                let skill_name =
                    require_str_with_aliases(args, SKILL_NAME_ALIASES, "kit_skill_remove")?;
                crate::tools::minikit::MiniKitService::remove_skill(workspace_root, skill_name)
                    .await
            }
            .await
        }
        "kit_info" | "kit_pkg_info" | "minikit_info" | "minikit_pkg_info" => {
            async {
                let name = require_str_with_aliases(args, PKG_NAME_ALIASES, "kit_info")?;
                let runtime = opt_str(args, "runtime");
                let registry = crate::tools::minikit::pkg::PkgRegistry::new();
                let info = registry.fetch_info(name, runtime, workspace_root).await?;
                serde_json::to_string_pretty(&info).map_err(|e| {
                    crate::error::ToolError::CommandExec(format!(
                        "Failed to serialize package info: {}",
                        e
                    ))
                    .into()
                })
            }
            .await
        }
        "kit_add" | "kit_pkg_add" | "minikit_add" | "minikit_pkg_add" => {
            async {
                let name = require_str_with_aliases(args, PKG_NAME_ALIASES, "kit_add")?;
                let version = opt_str(args, "version");
                let runtime = opt_str(args, "runtime");
                let is_dev = opt_bool(args, "is_dev", false);
                let registry = crate::tools::minikit::pkg::PkgRegistry::new();
                registry
                    .add_to_project(workspace_root, name, version, runtime, is_dev)
                    .await
            }
            .await
        }
        "kit_outdated" | "kit_pkg_outdated" | "minikit_outdated" | "minikit_pkg_outdated" => {
            crate::tools::minikit::MiniKitService::outdated_packages(workspace_root).await
        }
        "kit_remove" | "kit_pkg_remove" | "minikit_remove" | "minikit_pkg_remove" => {
            async {
                let name = require_str_with_aliases(args, PKG_NAME_ALIASES, "kit_remove")?;
                let runtime = opt_str(args, "runtime");
                crate::tools::minikit::MiniKitService::remove_package(workspace_root, name, runtime)
                    .await
            }
            .await
        }
        "kit_sync" | "minikit_sync" => {
            crate::tools::minikit::MiniKitService::sync_project(workspace_root).await
        }
        "kit_doctor" | "minikit_doctor" => {
            crate::tools::minikit::MiniKitService::run_doctor(workspace_root).await
        }
        "kit_block_list" | "minikit_block_list" => {
            crate::tools::minikit::MiniKitService::list_blocks(workspace_root).await
        }
        "kit_block_show" | "minikit_block_show" => {
            async {
                let name = require_str_with_aliases(args, BLOCK_NAME_ALIASES, "kit_block_show")?;
                crate::tools::minikit::MiniKitService::show_block(workspace_root, name).await
            }
            .await
        }
        "kit_block_add" | "minikit_block_add" => {
            async {
                let name = require_str_with_aliases(args, BLOCK_NAME_ALIASES, "kit_block_add")?;
                let force = opt_bool(args, "force", false);
                crate::tools::minikit::MiniKitService::add_block(workspace_root, name, force).await
            }
            .await
        }
        _ => return None,
    };

    Some(res)
}

#[cfg(test)]
mod stack_description_tests {
    #[test]
    fn kit_stack_add_description_lists_every_builtin_stack() {
        let schemas = super::get_schemas();
        let desc = &schemas
            .iter()
            .find(|s| s.name == "kit_stack_add")
            .expect("kit_stack_add schema")
            .description;
        for stack in crate::tools::minikit::stacks::builtin::builtin_stacks() {
            // Some stacks append an app name (e.g. `flutter-riverpod-my_app`); the
            // description documents the base stack name.
            let documented = desc
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .filter(|w| w.len() > 2)
                .any(|w| {
                    stack.name.as_str() == w
                        || (w.contains('-') && stack.name.starts_with(&format!("{w}-")))
                });
            assert!(
                documented,
                "kit_stack_add description is missing stack `{}`",
                stack.name
            );
        }
    }
}
