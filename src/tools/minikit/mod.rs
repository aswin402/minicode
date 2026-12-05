pub mod blocks;
pub mod builtin_skills;
pub mod client;
pub mod diff;
pub mod doctor;
pub mod pkg;
pub mod remote;
pub mod scaffolder;
pub mod skills;
pub mod stacks;
pub mod sync;
pub mod types;
pub mod versions;

pub use blocks::{ArchitectureBlock, MiniKitBlocksManager};
pub use client::MiniKitClient;
pub use doctor::MiniKitDoctor;
pub use scaffolder::MiniKitScaffolder;
pub use skills::MiniKitSkillsManager;
pub use stacks::Stack;
pub use sync::MiniKitSyncEngine;
pub use types::{MiniKitSkillInfo, MiniKitStackInfo};

use crate::error::{Result, ToolError};
use std::path::{Component, Path, PathBuf};

/// Validates a template/block relative file path against path traversal, absolute paths,
/// and symlink escapes outside `base_dir`.
pub fn validate_template_rel_path(
    base_dir: &Path,
    rel_path: &str,
    tool_name: &str,
) -> Result<PathBuf> {
    let trimmed = rel_path.trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(ToolError::InvalidArguments {
            name: tool_name.to_string(),
            reason: "Template file path cannot be empty or contain NUL bytes".to_string(),
        }
        .into());
    }
    let rel = Path::new(&trimmed);
    if rel.is_absolute() || trimmed.starts_with('/') {
        return Err(ToolError::InvalidArguments {
            name: tool_name.to_string(),
            reason: format!(
                "Template file path '{}' must be workspace-relative (absolute paths are rejected)",
                rel_path
            ),
        }
        .into());
    }
    for comp in rel.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ToolError::InvalidArguments {
                    name: tool_name.to_string(),
                    reason: format!(
                        "Template file path '{}' contains disallowed traversal component",
                        rel_path
                    ),
                }
                .into());
            }
            Component::Normal(_) | Component::CurDir => {}
        }
    }
    let joined = base_dir.join(rel);
    if base_dir.exists() {
        crate::sandbox::path::validate_path_in_workspace(base_dir, &joined)
    } else {
        // When `base_dir` does not exist yet (e.g. dry-run or new subdirectory before `create_dir_all`),
        // `rel` has already been verified to contain only `Normal`/`CurDir` components with no `..`,
        // no root/prefix, and no NUL bytes. Walk up to the nearest existing ancestor to reject symlinks.
        let mut cursor = base_dir;
        while !cursor.exists() {
            match cursor.parent() {
                Some(p) if !p.as_os_str().is_empty() => cursor = p,
                _ => break,
            }
        }
        if cursor.exists() {
            crate::sandbox::path::validate_path_in_workspace(cursor, &joined)
        } else {
            Ok(joined)
        }
    }
}

/// Validates a stack or block identifier to prevent path traversal (`..`, `/`, `\`) or CLI flag injection.
pub fn validate_safe_identifier(name: &str, kind: &str, tool_name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.starts_with('-')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(ToolError::InvalidArguments {
            name: tool_name.to_string(),
            reason: format!(
                "Invalid {} name '{}': only alphanumeric, '-', '_', and '.' are allowed (no leading '-', '/', or '..')",
                kind, name
            ),
        }
        .into());
    }
    Ok(trimmed.to_string())
}

/// Resolves the active project manifest path, checking minikit.json and minicode.json in order.
pub fn resolve_manifest_path(workspace: &Path) -> Option<PathBuf> {
    for name in &[
        crate::constants::MINIKIT_MANIFEST_FILE,
        crate::constants::MINICODE_MANIFEST_FILE,
    ] {
        let p = workspace.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// Returns the primary manifest path to use (existing manifest or defaults to minikit.json).
pub fn default_manifest_path(workspace: &Path) -> PathBuf {
    resolve_manifest_path(workspace)
        .unwrap_or_else(|| workspace.join(crate::constants::MINIKIT_MANIFEST_FILE))
}

/// Resolves the active documentation directory (`minikit_docs/`).
pub fn resolve_docs_dir(workspace: &Path) -> PathBuf {
    workspace.join(crate::constants::MINIKIT_DOCS_DIR)
}

/// Canonical core workflow specification files.
pub const CORE_DOC_FILES: &[&str] = &[
    "coreidea.md",
    "prd.md",
    "architecture.md",
    "spec.md",
    "design.md",
    "implementation.md",
    "content.md",
    "todo.md",
];

/// Resolves the core documentation directory (`minikit_docs/core/`).
pub fn resolve_core_docs_dir(workspace: &Path) -> PathBuf {
    resolve_docs_dir(workspace).join("core")
}

/// Resolves the skills documentation directory (e.g. `minikit_docs/skills/`).
#[allow(dead_code)]
pub fn resolve_skills_docs_dir(workspace: &Path) -> PathBuf {
    resolve_docs_dir(workspace).join("skills")
}

/// Resolves the packages documentation directory (e.g. `minikit_docs/packages/`).
#[allow(dead_code)]
pub fn resolve_packages_docs_dir(workspace: &Path) -> PathBuf {
    resolve_docs_dir(workspace).join("packages")
}

/// Resolves the path to a documentation file, checking the structured `core/` directory first,
/// falling back to legacy flat `docs_dir/`, and defaulting to `core/` for core docs.
pub fn resolve_doc_path(workspace: &Path, doc_name: &str) -> PathBuf {
    let docs_dir = resolve_docs_dir(workspace);
    let core_path = docs_dir.join("core").join(doc_name);
    if CORE_DOC_FILES
        .iter()
        .any(|c| c.eq_ignore_ascii_case(doc_name))
    {
        return core_path;
    }
    if core_path.exists() {
        return core_path;
    }
    let flat_path = docs_dir.join(doc_name);
    if flat_path.exists() {
        return flat_path;
    }
    let skills_path = docs_dir.join("skills").join(doc_name);
    if skills_path.exists() {
        return skills_path;
    }
    let packages_path = docs_dir.join("packages").join(doc_name);
    if packages_path.exists() {
        return packages_path;
    }
    flat_path
}

/// Declarative descriptor for a project runtime, package manager, and package registry.
#[derive(Debug, Clone, Copy)]
pub struct RuntimeDescriptor {
    pub runtime_id: &'static str,
    pub package_manager: &'static str,
    pub registry_id: &'static str,
    pub default_category: &'static str,
    pub marker_files: &'static [&'static str],
    pub aliases: &'static [&'static str],
}

/// Canonical table of supported runtimes, package managers, and manifest marker files.
pub const RUNTIME_DESCRIPTORS: &[RuntimeDescriptor] = &[
    RuntimeDescriptor {
        runtime_id: "rust",
        package_manager: "cargo",
        registry_id: "cargo",
        default_category: "backend",
        marker_files: &["Cargo.toml"],
        aliases: &["rust", "cargo"],
    },
    RuntimeDescriptor {
        runtime_id: "flutter",
        package_manager: "flutter",
        registry_id: "pub",
        default_category: "app",
        marker_files: &["pubspec.yaml"],
        aliases: &["flutter", "dart", "pub"],
    },
    RuntimeDescriptor {
        runtime_id: "go",
        package_manager: "go",
        registry_id: "go",
        default_category: "backend",
        marker_files: &["go.mod"],
        aliases: &["go", "golang"],
    },
    RuntimeDescriptor {
        runtime_id: "python",
        package_manager: "uv",
        registry_id: "pypi",
        default_category: "backend",
        marker_files: &["pyproject.toml", "requirements.txt"],
        aliases: &["python", "uv", "pip", "pypi"],
    },
    RuntimeDescriptor {
        runtime_id: "bun",
        package_manager: "bun",
        registry_id: "npm",
        default_category: "frontend",
        marker_files: &["bun.lockb", "bun.lock"],
        aliases: &["bun"],
    },
    RuntimeDescriptor {
        runtime_id: "node",
        package_manager: "pnpm",
        registry_id: "npm",
        default_category: "frontend",
        marker_files: &["pnpm-lock.yaml"],
        aliases: &["pnpm"],
    },
    RuntimeDescriptor {
        runtime_id: "node",
        package_manager: "yarn",
        registry_id: "npm",
        default_category: "frontend",
        marker_files: &["yarn.lock"],
        aliases: &["yarn"],
    },
    RuntimeDescriptor {
        runtime_id: "node",
        package_manager: "npm",
        registry_id: "npm",
        default_category: "frontend",
        marker_files: &["package.json"],
        aliases: &["node", "npm"],
    },
    RuntimeDescriptor {
        runtime_id: "static",
        package_manager: "none",
        registry_id: "none",
        default_category: "frontend",
        marker_files: &[],
        aliases: &["static", "html"],
    },
];

/// Finds a `RuntimeDescriptor` matching a runtime, package manager, or registry alias.
pub fn find_runtime_descriptor(name: &str) -> Option<&'static RuntimeDescriptor> {
    let lower = name.trim().to_ascii_lowercase();
    RUNTIME_DESCRIPTORS
        .iter()
        .find(|d| d.aliases.contains(&lower.as_str()))
}

/// Detects the active `RuntimeDescriptor` for a workspace by inspecting marker files on disk.
pub fn detect_workspace_runtime_descriptor(workspace: &Path) -> Option<&'static RuntimeDescriptor> {
    RUNTIME_DESCRIPTORS
        .iter()
        .find(|d| d.marker_files.iter().any(|m| workspace.join(m).exists()))
}

/// Full-featured native operations for MiniKit stack scaffolding, skill management, and project sync.
pub struct MiniKitService;

impl MiniKitService {
    fn stack_category(stack: &Stack) -> &'static str {
        const APP_PACKAGES: &[&str] = &["flutter", "tauri", "electron", "expo", "react-native"];
        const BACKEND_PACKAGES: &[&str] = &[
            "hono",
            "express",
            "fastify",
            "elysia",
            "axum",
            "actix-web",
            "tokio",
            "fastapi",
            "flask",
            "django",
            "gin",
            "fiber",
        ];

        if stack
            .packages
            .iter()
            .any(|p| APP_PACKAGES.iter().any(|ap| p.eq_ignore_ascii_case(ap)))
        {
            return "app";
        }

        let has_ui_files = stack.files.iter().any(|f| {
            f.path.ends_with(".tsx")
                || f.path.ends_with(".jsx")
                || f.path.ends_with(".vue")
                || f.path.ends_with(".svelte")
                || f.path.ends_with("index.html")
        });
        let has_backend_pkg = stack
            .packages
            .iter()
            .any(|p| BACKEND_PACKAGES.iter().any(|bp| p.eq_ignore_ascii_case(bp)));

        if has_backend_pkg && !has_ui_files {
            return "backend";
        }

        find_runtime_descriptor(&stack.runtime)
            .map(|d| d.default_category)
            .unwrap_or("frontend")
    }

    fn stack_not_found_err(
        workspace_root: &Path,
        tool_name: &str,
        stack_name: &str,
    ) -> crate::error::MinicodeError {
        let available: Vec<String> = MiniKitScaffolder::get_all_stacks_for(Some(workspace_root))
            .into_iter()
            .map(|s| s.name)
            .collect();
        crate::error::ToolError::InvalidArguments {
            name: tool_name.to_string(),
            reason: format!(
                "Stack `{}` not found. Available built-in stacks: {}",
                stack_name,
                available.join(", ")
            ),
        }
        .into()
    }

    /// Lists all available built-in and custom MiniKit stacks natively.
    pub async fn list_stacks(workspace_root: &Path, category: Option<&str>) -> Result<String> {
        let native_stacks = MiniKitScaffolder::get_all_stacks_for(Some(workspace_root));

        let filtered: Vec<&Stack> = match category {
            Some(cat) if !cat.is_empty() => native_stacks
                .iter()
                .filter(|s| {
                    let c = Self::stack_category(s);
                    c.eq_ignore_ascii_case(cat) || s.runtime.eq_ignore_ascii_case(cat)
                })
                .collect(),
            _ => native_stacks.iter().collect(),
        };

        let mut res = format!(
            "📦 **Available MiniKit Stacks** ({} native templates):\n\n",
            filtered.len()
        );

        for s in filtered {
            let cat = Self::stack_category(s);

            let tech_str = if s.packages.is_empty() {
                String::new()
            } else {
                format!(
                    " [{}]",
                    s.packages
                        .iter()
                        .take(4)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };

            res.push_str(&format!(
                "• **{}** ({} files, {}){}\n  ╰─── {}\n",
                s.name,
                s.files.len(),
                cat,
                tech_str,
                s.description
            ));
        }

        // If external minikit CLI is installed, check if custom user stacks exist
        if MiniKitClient::is_installed() {
            let ws = workspace_root.to_path_buf();
            let cli_out = tokio::task::spawn_blocking(move || {
                MiniKitClient::exec(&["stack", "list", "--json"], &ws)
            })
            .await
            .ok()
            .and_then(|r| r.ok());
            if let Some(out) = cli_out {
                if let Ok(cli_stacks) = serde_json::from_str::<Vec<MiniKitStackInfo>>(&out) {
                    let custom_stacks: Vec<&MiniKitStackInfo> = cli_stacks
                        .iter()
                        .filter(|cs| !native_stacks.iter().any(|ns| ns.name == cs.name))
                        .collect();

                    if !custom_stacks.is_empty() {
                        res.push_str(&format!(
                            "\n📁 **Custom User Stacks** ({} found):\n\n",
                            custom_stacks.len()
                        ));
                        for cs in custom_stacks {
                            res.push_str(&format!(
                                "• **{}** ({} files, {})\n  ╰─── {}\n",
                                cs.name, cs.files_count, cs.category, cs.description
                            ));
                        }
                    }
                }
            }
        }

        Ok(res)
    }

    /// Shows detailed information and file manifest of a specific stack.
    pub async fn show_stack(workspace_root: &Path, stack_name: &str) -> Result<String> {
        if MiniKitScaffolder::is_remote_spec(stack_name) {
            return MiniKitScaffolder::show_remote(workspace_root, stack_name).await;
        }

        if let Some(stack) = MiniKitScaffolder::find_stack_in_workspace(workspace_root, stack_name)
        {
            let db_source =
                MiniKitScaffolder::resolve_stack_db_path(Some(workspace_root), &stack.name)
                    .map(|p| format!("`{}`", p.display()))
                    .unwrap_or_else(|| "embedded binary seed".to_string());
            let mut out = format!(
                "📦 **Stack: `{}`**\n\
                • **Runtime / Package Manager:** `{}`\n\
                • **Database Source:** {}\n\
                • **Description:** {}\n\
                • **Total Files:** {} files\n\
                • **Packages:** {}\n\
                • **Dev Packages:** {}\n\n\
                ### File Structure:\n",
                stack.name,
                stack.runtime,
                db_source,
                stack.description,
                stack.files.len(),
                if stack.packages.is_empty() {
                    "none".to_string()
                } else {
                    stack.packages.join(", ")
                },
                if stack.dev_packages.is_empty() {
                    "none".to_string()
                } else {
                    stack.dev_packages.join(", ")
                },
            );

            for f in stack.files.iter().take(25) {
                out.push_str(&format!("  ├── {}\n", f.path));
            }
            if stack.files.len() > 25 {
                out.push_str(&format!(
                    "  ╰── ... and {} more files\n",
                    stack.files.len() - 25
                ));
            }

            return Ok(out);
        }

        // Fallback to CLI if stack is a custom external template
        if MiniKitClient::is_installed() {
            let ws = workspace_root.to_path_buf();
            let name_owned = stack_name.to_string();
            let out = tokio::task::spawn_blocking(move || {
                MiniKitClient::exec(&["stack", "show", &name_owned], &ws)
            })
            .await
            .map_err(|e| {
                ToolError::ExecutionFailed(format!("kit_stack_show CLI task failed: {}", e))
            })??;
            return Ok(out);
        }

        Err(Self::stack_not_found_err(
            workspace_root,
            "kit_stack_show",
            stack_name,
        ))
    }

    /// Scaffolds a MiniKit stack template into the workspace or a target subdirectory.
    pub async fn add_stack(
        workspace_root: &Path,
        stack_name: &str,
        target_dir: Option<&str>,
        no_install: bool,
    ) -> Result<String> {
        Self::add_stack_with_options(
            workspace_root,
            stack_name,
            target_dir,
            no_install,
            false,
            false,
        )
        .await
    }

    /// Scaffolds a MiniKit stack template with explicit `force` and `dry_run` controls.
    pub async fn add_stack_with_options(
        workspace_root: &Path,
        stack_name: &str,
        target_dir: Option<&str>,
        no_install: bool,
        force: bool,
        dry_run: bool,
    ) -> Result<String> {
        // If it's a remote specifier (e.g. gh:owner/repo), scaffold directly via remote engine
        if MiniKitScaffolder::is_remote_spec(stack_name) {
            return MiniKitScaffolder::scaffold_with_options(
                workspace_root,
                stack_name,
                target_dir,
                no_install,
                force,
                dry_run,
            )
            .await;
        }

        // First try native embedded scaffolder
        if MiniKitScaffolder::find_stack_in_workspace(workspace_root, stack_name).is_some() {
            return MiniKitScaffolder::scaffold_with_options(
                workspace_root,
                stack_name,
                target_dir,
                no_install,
                force,
                dry_run,
            )
            .await;
        }

        // Fallback to CLI if it's a custom external stack
        if MiniKitClient::is_installed() {
            let ws = workspace_root.to_path_buf();
            let stack_owned = stack_name.to_string();
            let dir_owned = target_dir
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty());
            let out = tokio::task::spawn_blocking(move || {
                let mut args: Vec<&str> = vec!["stack", "add", &stack_owned];
                if let Some(ref dir) = dir_owned {
                    args.push("--dir");
                    args.push(dir);
                }
                if no_install {
                    args.push("--no-install");
                }
                MiniKitClient::exec(&args, &ws)
            })
            .await
            .map_err(|e| {
                ToolError::ExecutionFailed(format!("kit_stack_add CLI task failed: {}", e))
            })??;
            return Ok(format!(
                "✔ Successfully scaffolded stack `{}` via CLI:\n\n{}",
                stack_name, out
            ));
        }

        Err(Self::stack_not_found_err(
            workspace_root,
            "kit_stack_add",
            stack_name,
        ))
    }

    /// Audits project dependencies concurrently against live package registries (npm/PyPI/crates.io/pub.dev/Go).
    pub async fn outdated_packages(workspace_root: &Path) -> Result<String> {
        let registry = pkg::PkgRegistry::new();
        let report = registry.audit_outdated(workspace_root).await?;
        Ok(pkg::PkgRegistry::format_outdated_markdown(&report))
    }

    /// Lists all installed or available minikit agent skills.
    pub async fn list_skills(workspace_root: &Path) -> Result<String> {
        Ok(MiniKitSkillsManager::list_skills(workspace_root))
    }

    /// Shows full content of an agent skill.
    pub async fn show_skill(workspace_root: &Path, skill_name: &str) -> Result<String> {
        MiniKitSkillsManager::show_skill(workspace_root, skill_name)
    }

    /// Installs an agent skill into the project.
    pub async fn install_skill(workspace_root: &Path, skill_name: &str) -> Result<String> {
        MiniKitSkillsManager::install_skill(workspace_root, skill_name)
    }

    /// Removes an installed agent skill from the project.
    pub async fn remove_skill(workspace_root: &Path, skill_name: &str) -> Result<String> {
        MiniKitSkillsManager::remove_skill(workspace_root, skill_name)
    }

    /// Matches skills whose globs or always_apply rules apply to the specified file path.
    pub async fn match_skills(workspace_root: &Path, file_path: &str) -> Result<String> {
        Ok(MiniKitSkillsManager::format_skill_matches(
            workspace_root,
            file_path,
        ))
    }

    /// Evaluates workspace architecture drift against the stack template and optionally heals missing files.
    pub async fn diff_stack(
        workspace_root: &Path,
        stack_name_opt: Option<&str>,
        apply: bool,
    ) -> Result<String> {
        let res = diff::diff_stack(workspace_root, stack_name_opt, apply)?;
        Ok(res.format_report())
    }

    /// Synchronizes project dependencies, minikit.json manifest, .minicode/minicode.md, and docs.
    pub async fn sync_project(workspace_root: &Path) -> Result<String> {
        MiniKitSyncEngine::sync(workspace_root)
    }

    /// Creates a custom stack template JSON in `.minicode/stacks/<name>.json` (or globally).
    pub async fn create_custom_stack(
        workspace_root: &Path,
        name: &str,
        runtime: &str,
        global: bool,
    ) -> Result<String> {
        let path = MiniKitScaffolder::create_custom_stack(workspace_root, name, runtime, global)?;
        Ok(format!(
            "✔ Successfully created custom stack template `{}` at `{}`",
            name,
            path.display()
        ))
    }

    /// Snapshots the current workspace or repository into a reusable stack template JSON in `.minicode/stacks/<name>.json` (or globally).
    pub async fn snapshot_stack(
        workspace_root: &Path,
        name: &str,
        description: Option<&str>,
        global: bool,
    ) -> Result<String> {
        let (path, files_count, pkgs_count) = MiniKitScaffolder::snapshot_workspace_to_stack(
            workspace_root,
            name,
            description,
            global,
        )?;
        Ok(format!(
            "✔ Successfully snapshotted workspace into custom stack `{}` ({} files, {} packages) at `{}`",
            name, files_count, pkgs_count, path.display()
        ))
    }

    /// Deletes a custom stack template JSON from `.minicode/stacks/<name>.json` (or globally).
    pub async fn delete_custom_stack(
        workspace_root: &Path,
        name: &str,
        global: bool,
    ) -> Result<String> {
        MiniKitScaffolder::delete_custom_stack(workspace_root, name, global)
    }

    /// Resets one or all built-in stack templates in `~/.config/minicode/stacks/` back to their
    /// canonical embedded definitions.
    pub async fn reset_builtin_stacks(stack_name: Option<&str>) -> Result<String> {
        let paths = MiniKitScaffolder::reset_builtin_stacks(stack_name)?;
        if let Some(first) = paths.first() {
            let parent = first
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "~/.config/minicode/stacks".to_string());
            if paths.len() == 1 {
                Ok(format!(
                    "✔ Reset built-in stack template at `{}`",
                    first.display()
                ))
            } else {
                Ok(format!(
                    "✔ Seeded / reset {} built-in stack templates in `{}`",
                    paths.len(),
                    parent
                ))
            }
        } else {
            Ok("✔ Built-in stack database is up to date.".to_string())
        }
    }

    /// Removes a package dependency from the project manifest and synchronizes manifest.
    pub async fn remove_package(
        workspace_root: &Path,
        name: &str,
        runtime_opt: Option<&str>,
    ) -> Result<String> {
        let registry = pkg::PkgRegistry::new();
        registry.remove_from_project(workspace_root, name, runtime_opt)
    }

    /// Runs runtime and tool health diagnostics.
    pub async fn run_doctor(_workspace_root: &Path) -> Result<String> {
        Ok(MiniKitDoctor::diagnose())
    }

    /// Lists all available architecture blocks.
    pub async fn list_blocks(workspace_root: &Path) -> Result<String> {
        Ok(blocks::MiniKitBlocksManager::format_list(workspace_root))
    }

    /// Shows details of a specific architecture block.
    pub async fn show_block(workspace_root: &Path, name: &str) -> Result<String> {
        let block =
            blocks::MiniKitBlocksManager::find_block(workspace_root, name).ok_or_else(|| {
                crate::error::ToolError::InvalidArguments {
                    name: "kit_block_show".to_string(),
                    reason: format!("Architecture block `{}` not found", name),
                }
            })?;

        let mut out = format!(
            "\n🧱 **Block: `{}`** [{}]\n📝 {}\n\n📁 Files ({} files):\n",
            block.name,
            block.category,
            block.description,
            block.files.len()
        );
        for f in &block.files {
            out.push_str(&format!("  ├── {}\n", f.path));
        }
        if !block.packages.is_empty() {
            out.push_str(&format!("\n⚡ Packages: {}\n", block.packages.join(", ")));
        }
        if !block.dev_packages.is_empty() {
            out.push_str(&format!(
                "⚡ Dev Packages: {}\n",
                block.dev_packages.join(", ")
            ));
        }
        Ok(out)
    }

    /// Adds an architecture block into the workspace.
    pub async fn add_block(workspace_root: &Path, name: &str, force: bool) -> Result<String> {
        blocks::MiniKitBlocksManager::add_block(workspace_root, name, force)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_core_doc_resolvers() {
        let dir = tempdir().unwrap();
        let workspace = dir.path();

        let core_dir = resolve_core_docs_dir(workspace);
        assert_eq!(core_dir, workspace.join("minikit_docs").join("core"));

        let skills_dir = resolve_skills_docs_dir(workspace);
        assert_eq!(skills_dir, workspace.join("minikit_docs").join("skills"));

        let packages_dir = resolve_packages_docs_dir(workspace);
        assert_eq!(
            packages_dir,
            workspace.join("minikit_docs").join("packages")
        );

        // Canonical core docs default to core/
        let todo_path = resolve_doc_path(workspace, "todo.md");
        assert_eq!(
            todo_path,
            workspace.join("minikit_docs").join("core").join("todo.md")
        );

        let prd_path = resolve_doc_path(workspace, "prd.md");
        assert_eq!(
            prd_path,
            workspace.join("minikit_docs").join("core").join("prd.md")
        );

        // Canonical core docs unconditionally resolve to core/ even if legacy flat file exists
        let flat_todo = workspace.join("minikit_docs").join("todo.md");
        std::fs::create_dir_all(workspace.join("minikit_docs")).unwrap();
        std::fs::write(&flat_todo, "# Todo").unwrap();
        let core_todo = workspace.join("minikit_docs").join("core").join("todo.md");
        assert_eq!(resolve_doc_path(workspace, "todo.md"), core_todo);

        // For non-core docs, flat path resolves if present
        let flat_notes = workspace.join("minikit_docs").join("notes.md");
        std::fs::write(&flat_notes, "# Notes").unwrap();
        assert_eq!(resolve_doc_path(workspace, "notes.md"), flat_notes);
    }
}
