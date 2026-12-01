use crate::error::{Result, ToolError};
use crate::tools::minikit::builtin_skills::find_builtin_skill;
use crate::tools::minikit::sync::MiniKitSyncEngine;
use std::fs;
use std::path::{Path, PathBuf};

/// Parsed metadata representing a progressive domain skill with glob triggers.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct SkillMetadata {
    pub name: String,
    pub description: String,
    pub globs: Vec<String>,
    pub always_apply: bool,
    pub is_builtin: bool,
    pub path: Option<PathBuf>,
}

impl SkillMetadata {
    /// Parses frontmatter and metadata from a markdown skill file via the unified MiniVault parser.
    pub fn parse_from_markdown(name: &str, content: &str, path: Option<PathBuf>) -> Self {
        let (fm, _) = crate::vault::models::parse_skill_markdown(content, name);
        let globs = if fm.globs.is_empty() {
            find_builtin_skill(name)
                .map(|b| b.globs.iter().map(|s| s.to_string()).collect())
                .unwrap_or_default()
        } else {
            fm.globs
        };

        Self {
            name: fm.name,
            description: fm.description,
            globs,
            always_apply: fm.always_apply,
            is_builtin: false,
            path,
        }
    }

    /// Evaluates whether this skill applies to the given relative or absolute file path.
    pub fn matches_path(&self, workspace_root: &Path, file_path: &Path) -> bool {
        if self.always_apply {
            return true;
        }
        if self.globs.is_empty() {
            return false;
        }

        let rel_path = if file_path.is_absolute() {
            file_path.strip_prefix(workspace_root).unwrap_or(file_path)
        } else {
            file_path
        };

        let mut builder = ignore::overrides::OverrideBuilder::new(workspace_root);
        for g in &self.globs {
            let _ = builder.add(g);
        }
        if let Ok(overrides) = builder.build() {
            overrides.matched(rel_path, false).is_whitelist()
        } else {
            false
        }
    }
}

/// Native skills manager for listing, showing, and installing domain skills into the workspace.
pub struct MiniKitSkillsManager;

#[allow(dead_code)]
pub type OnpkgSkillsManager = MiniKitSkillsManager;

impl MiniKitSkillsManager {
    /// Returns the standard search paths for skills.
    pub fn get_skill_paths(workspace_root: &Path) -> Vec<PathBuf> {
        let mut paths = vec![
            workspace_root.join(".minicode").join("skills"),
            workspace_root
                .join(crate::constants::MINIKIT_DOCS_DIR)
                .join("skills"),
            workspace_root.join(crate::constants::MINIKIT_DOCS_DIR),
            workspace_root
                .join(crate::constants::ONPKG_DOCS_DIR)
                .join("skills"),
            workspace_root.join(crate::constants::ONPKG_DOCS_DIR),
        ];

        if let Some(home) = dirs::home_dir() {
            paths.push(home.join(".config").join("minicode").join("skills"));
            paths.push(home.join(".minikit").join("skills"));
            paths.push(home.join(".onpkg").join("skills"));
        }

        paths
    }

    /// Lists all installed skills, available built-in skills, and any SkillSpector-quarantined disk skills.
    pub fn list_skills(workspace_root: &Path) -> String {
        let store = crate::vault::store::VaultStore::new(workspace_root);
        let (all, quarantined) = store.list_all_skills_with_quarantine();

        let mut installed = Vec::new();
        let mut available = Vec::new();

        for s in all {
            if s.is_active_in_project {
                installed.push(s);
            } else {
                available.push(s);
            }
        }

        let mut res = String::new();

        if !installed.is_empty() {
            res.push_str(&format!(
                "🧠 **Installed Agent Skills** ({} active in workspace):\n\n",
                installed.len()
            ));
            for s in &installed {
                res.push_str(&format!("  • **`{}`**: {}\n", s.name, s.description));
            }
            res.push('\n');
        } else {
            res.push_str("ℹ No custom skills currently installed in `.minicode/skills/`.\n\n");
        }

        if !quarantined.is_empty() {
            res.push_str(&format!(
                "🛡️ **Quarantined Skills** ({} blocked by SkillSpector):\n\n",
                quarantined.len()
            ));
            for q in &quarantined {
                res.push_str(&format!(
                    "  • **`{}`** — risk `{}/100` (`{}`): {}\n",
                    q.name, q.risk_score, q.recommendation, q.summary
                ));
            }
            res.push_str(
                "\n⚠️ Run `minicode skill scan <name>` to inspect findings and fingerprints.\n\n",
            );
        }

        res.push_str(&format!(
            "📦 **Available Skill Library** ({} available in MiniVault):\n\n",
            available.len()
        ));
        for s in available {
            res.push_str(&format!("  • **`{:<16}`** — {}\n", s.name, s.description));
        }
        res.push_str("\n💡 Run `minicode skill install <name>` or `minicode skill scan <target>` to install or audit skills.\n");

        res
    }

    /// Shows full contents and instructions of a skill (from workspace or built-in library).
    pub fn show_skill(workspace_root: &Path, skill_name: &str) -> Result<String> {
        let clean = skill_name.trim();
        let store = crate::vault::store::VaultStore::new(workspace_root);
        match store.get_skill(clean) {
            Ok(skill) => {
                let scope_label = match skill.scope {
                    crate::vault::models::SkillScope::Project => "Workspace Project Local",
                    crate::vault::models::SkillScope::Global => "User Global Vault",
                    crate::vault::models::SkillScope::Builtin => "Built-in Production Library",
                };
                let path_str = skill
                    .path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "builtin".to_string());
                let bundled = skill.discover_bundled_resources();
                let bundled_note = if bundled.is_empty() {
                    String::new()
                } else {
                    format!(
                        "\nBundled Level-3 Resources: `{}` (read via `vault_show(name=\"{}\", file_path=\"...\")`)\n",
                        bundled.join("`, `"),
                        skill.name
                    )
                };
                let rendered = skill.render_instructions(workspace_root);
                Ok(format!(
                    "📖 **Skill `{}`** ({}: `{}`):\n*{}*{}\n\n{}",
                    skill.name, scope_label, path_str, skill.description, bundled_note, rendered
                ))
            }
            Err(e @ crate::vault::models::VaultError::SecurityGateRejected { .. }) => {
                Err(ToolError::ExecutionFailed(format!(
                    "{} Run `minicode skill scan {}` to audit the blocked findings.",
                    e, clean
                ))
                .into())
            }
            Err(_) => Err(ToolError::InvalidArguments {
                name: "kit_skill_show".to_string(),
                reason: format!(
                    "Skill `{}` not found. Run `minicode skill list` to see all available skills.",
                    skill_name
                ),
            }
            .into()),
        }
    }

    fn validate_skill_name<'a>(tool_name: &str, skill_name: &'a str) -> Result<&'a str> {
        let clean = skill_name.trim();
        if clean.is_empty() || clean.contains('/') || clean.contains('\\') || clean.contains("..") {
            return Err(ToolError::InvalidArguments {
                name: tool_name.to_string(),
                reason: format!(
                    "Invalid skill name '{}': must not contain path separators or traversal",
                    skill_name
                ),
            }
            .into());
        }
        Ok(clean)
    }

    /// Installs a skill package into the workspace `.minicode/skills/<name>/SKILL.md`.
    pub fn install_skill(workspace_root: &Path, skill_name: &str) -> Result<String> {
        let clean_name = Self::validate_skill_name("onpkg_skill_install", skill_name)?;

        let store = crate::vault::store::VaultStore::new(workspace_root);
        match store.load_to_project(clean_name) {
            Ok(skill) => {
                MiniKitSyncEngine::sync(workspace_root).ok();
                let bundled = skill.discover_bundled_resources();
                let mut out = format!(
                    "✔ Successfully installed built-in skill `{}` into `.minicode/skills/{}/SKILL.md`\nDescription: {}\nManifest & OKF knowledge docs synchronized.\n",
                    skill.name, skill.name, skill.description
                );
                if !bundled.is_empty() {
                    out.push_str(&format!(
                        "Bundled Level-3 Resources: `{}` (inspect via `vault_show(name=\"{}\", file_path=\"...\")`)\n",
                        bundled.join("`, `"),
                        skill.name
                    ));
                }
                out.push_str("\n---\n\n");
                out.push_str(skill.instructions.trim());
                out.push('\n');
                Ok(out)
            }
            Err(e) => Err(ToolError::ExecutionFailed(format!(
                "kit_skill_install failed for '{}': {}",
                skill_name, e
            ))
            .into()),
        }
    }

    /// Removes an installed custom skill from the workspace (.minicode/skills/<name>).
    pub fn remove_skill(workspace_root: &Path, skill_name: &str) -> Result<String> {
        let clean = Self::validate_skill_name("onpkg_skill_remove", skill_name)?.to_lowercase();

        let store = crate::vault::store::VaultStore::new(workspace_root);
        match store.unload_from_project(&clean) {
            Ok(_) => {
                MiniKitSyncEngine::sync(workspace_root).ok();
                Ok(format!(
                    "✔ Successfully removed skill `{}` from workspace and active manifest.",
                    clean
                ))
            }
            Err(e) => Err(ToolError::ExecutionFailed(format!(
                "kit_skill_remove failed for '{}': {}",
                skill_name, e
            ))
            .into()),
        }
    }

    /// Resolves the list of explicitly configured skill names from the workspace manifest (`minikit.json` or `onpkg.json`), if any.
    /// No hardcoded heuristics or file guessing: minicode's LLM agent decides when to consult,
    /// show, or install skills via `kit_skill_show` dynamically, or when instructed by the user.
    pub fn get_manifest_active_skills(workspace_root: &Path) -> Vec<String> {
        let mut skill_names = Vec::new();

        if let Some(manifest_path) = super::resolve_manifest_path(workspace_root) {
            if let Ok(content) = fs::read_to_string(&manifest_path) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                    if let Some(skills) = val.get("active_skills").and_then(|s| s.as_array()) {
                        for s in skills {
                            if let Some(name) = s.as_str() {
                                let trimmed = name.trim().to_lowercase();
                                if !trimmed.is_empty() && !skill_names.contains(&trimmed) {
                                    skill_names.push(trimmed);
                                }
                            }
                        }
                    }
                }
            }
        }

        skill_names
    }

    /// Returns all available skills (installed workspace skills, global vault skills, and built-in catalog) as SkillMetadata.
    pub fn get_all_skills_metadata(workspace_root: &Path) -> Vec<SkillMetadata> {
        let store = crate::vault::store::VaultStore::new(workspace_root);
        store
            .list_all_skills()
            .into_iter()
            .map(|s| SkillMetadata {
                name: s.name,
                description: s.description,
                globs: s.frontmatter.globs,
                always_apply: s.frontmatter.always_apply,
                is_builtin: s.scope == crate::vault::models::SkillScope::Builtin,
                path: s.path,
            })
            .collect()
    }

    /// Matches skills whose globs or always_apply rules apply to the specified file path.
    pub fn match_skills_for_path(workspace_root: &Path, file_path: &Path) -> Vec<SkillMetadata> {
        let all = Self::get_all_skills_metadata(workspace_root);
        let manifest_active = Self::get_manifest_active_skills(workspace_root);

        all.into_iter()
            .filter(|s| {
                manifest_active
                    .iter()
                    .any(|m| m.eq_ignore_ascii_case(&s.name))
                    || s.matches_path(workspace_root, file_path)
            })
            .collect()
    }

    /// Dynamically resolves all skills matching a stack template based on its files and package dependencies.
    /// Purely data-driven: matches skill globs and package dependencies without hardcoded branching.
    pub fn resolve_skills_for_stack(
        workspace_root: &Path,
        stack_files: &[String],
        stack_packages: &[String],
    ) -> Vec<String> {
        let store = crate::vault::store::VaultStore::new(workspace_root);
        let mut tokens: std::collections::HashSet<String> = store.detect_workspace_package_tokens();
        for pkg in stack_packages {
            let lower = pkg.to_lowercase();
            tokens.insert(lower.clone());
            let clean = lower.trim_start_matches('@');
            if let Some((scope, name)) = clean.split_once('/') {
                tokens.insert(scope.to_string());
                tokens.insert(name.to_string());
                for part in name.split('-') {
                    if !part.is_empty() {
                        tokens.insert(part.to_string());
                    }
                }
            } else {
                for part in clean.split('-') {
                    if !part.is_empty() {
                        tokens.insert(part.to_string());
                    }
                }
            }
        }

        let code_stack_files: Vec<&str> = stack_files
            .iter()
            .map(String::as_str)
            .filter(|f| {
                let norm = f.trim_start_matches("./");
                let lower = norm.to_ascii_lowercase();
                !norm.starts_with("minikit_docs/")
                    && !norm.starts_with("onpkg_docs/")
                    && !norm.starts_with(".minicode/")
                    && !norm.starts_with(".git/")
                    && !lower.ends_with(".md")
                    && !lower.ends_with(".mdx")
                    && !lower.ends_with(".txt")
            })
            .collect();

        let mut matched = Vec::new();
        for skill in store.list_all_skills() {
            // Only true procedural/behavioral Agent Skills (`Workflow`) belong in stack-seeded `.minicode/skills/`.
            // Package reference documentation (`Reference`) belongs in `minikit_docs/packages/` or auto_skills.
            // Episodic meta/doc/quality/security/orchestrator/efficiency workflows activate dynamically per-turn via BM25F.
            let cat = skill.frontmatter.category.as_deref().unwrap_or("");
            if skill.kind() != crate::vault::models::SkillKind::Workflow
                || matches!(
                    cat,
                    "efficiency" | "docs" | "quality" | "security" | "orchestrator"
                )
            {
                continue;
            }
            if store.matches_skill_to_stack(&skill, &tokens) {
                matched.push(skill.name.clone());
                continue;
            }
            let has_specific_globs = !skill.frontmatter.globs.is_empty()
                && !skill
                    .frontmatter
                    .globs
                    .iter()
                    .any(|g| g == "**/*" || g == "*");
            if has_specific_globs && !code_stack_files.is_empty() {
                for f in &code_stack_files {
                    if skill.matches_file(workspace_root, Path::new(f)) {
                        matched.push(skill.name.clone());
                        break;
                    }
                }
            }
        }
        matched.sort();
        matched.dedup();
        matched
    }

    /// Formats a list of matching skills for a path.
    pub fn format_skill_matches(workspace_root: &Path, path_str: &str) -> String {
        let p = Path::new(path_str);
        let matches = Self::match_skills_for_path(workspace_root, p);
        if matches.is_empty() {
            format!("ℹ No skills currently matched for `{}`.", path_str)
        } else {
            let mut out = format!(
                "\n🎯 **Matched Skills for `{}`** ({} matches):\n\n",
                path_str,
                matches.len()
            );
            for m in matches {
                let source = if m.is_builtin {
                    "built-in"
                } else {
                    "installed"
                };
                let globs_str = if m.globs.is_empty() {
                    "always".to_string()
                } else {
                    m.globs.join(", ")
                };
                out.push_str(&format!(
                    "  • **`{}`** [{}] — {}\n    Globs: {}\n",
                    m.name, source, m.description, globs_str
                ));
            }
            out
        }
    }

    /// Formats progressive agent prompt context (Tier 1 lightweight directory + Tier 2 matched rules).
    #[allow(dead_code)]
    pub fn format_progressive_prompt_context(
        workspace_root: &Path,
        active_files: &[PathBuf],
    ) -> String {
        Self::format_progressive_prompt_context_with_prompt(workspace_root, active_files, None)
    }

    /// Formats progressive agent prompt context with optional prompt intent matching (Hermes-style autonomous skill activation).
    #[allow(dead_code)]
    pub fn format_progressive_prompt_context_with_prompt(
        workspace_root: &Path,
        active_files: &[PathBuf],
        prompt: Option<&str>,
    ) -> String {
        let store = crate::vault::store::VaultStore::new(workspace_root);
        store.format_prompt_skills_context(prompt, None, active_files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::minikit::builtin_skills::get_all_builtin_skills;
    use tempfile::TempDir;

    #[test]
    fn test_builtin_skills_catalog() {
        let skills = get_all_builtin_skills();
        assert!(skills.len() >= 14);
        assert!(find_builtin_skill("react").is_some());
        assert!(find_builtin_skill("next").is_some());
        assert!(find_builtin_skill("fastapi").is_some());
        assert!(find_builtin_skill("flutter").is_some());
        assert!(find_builtin_skill("rust").is_some());
        assert!(find_builtin_skill("frontend-design").is_some());
        assert!(find_builtin_skill("ui-ux-pro-max").is_some());
    }

    #[test]
    fn test_install_builtin_skill() {
        let temp = TempDir::new().unwrap();
        let res = OnpkgSkillsManager::install_skill(temp.path(), "react").unwrap();
        assert!(res.contains("Successfully installed built-in skill `react`"));

        let installed_file = temp.path().join(".minicode/skills/react/SKILL.md");
        assert!(installed_file.exists());
        let content = fs::read_to_string(installed_file).unwrap();
        assert!(content.contains("React"));
    }

    #[test]
    fn test_get_manifest_active_skills() {
        let temp = TempDir::new().unwrap();
        let manifest = r#"{
            "name": "test-app",
            "active_skills": ["react", "tailwind"]
        }"#;
        fs::write(temp.path().join("minikit.json"), manifest).unwrap();

        let skills = OnpkgSkillsManager::get_manifest_active_skills(temp.path());
        assert_eq!(skills, vec!["react".to_string(), "tailwind".to_string()]);
    }

    #[test]
    fn test_remove_skill() {
        let temp = TempDir::new().unwrap();
        // 1. Install skill
        OnpkgSkillsManager::install_skill(temp.path(), "react").unwrap();
        assert!(temp.path().join(".minicode/skills/react/SKILL.md").exists());

        // 2. Remove skill
        let msg = OnpkgSkillsManager::remove_skill(temp.path(), "react").unwrap();
        assert!(msg.contains("Successfully removed skill `react`"));
        assert!(!temp.path().join(".minicode/skills/react").exists());
    }

    #[test]
    fn test_skill_metadata_parsing_and_globs() {
        let content = r#"---
name: custom-ui
description: "Custom UI guidelines"
globs: ["src/ui/**/*.tsx", "components/**/*.jsx"]
always_apply: false
---

# Custom UI
Follow design tokens.
"#;
        let meta = SkillMetadata::parse_from_markdown("custom-ui", content, None);
        assert_eq!(meta.name, "custom-ui");
        assert_eq!(meta.description, "Custom UI guidelines");
        assert_eq!(meta.globs, vec!["src/ui/**/*.tsx", "components/**/*.jsx"]);
        assert!(!meta.always_apply);
    }

    #[test]
    fn test_skill_glob_matching() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        let react_skill = SkillMetadata {
            name: "react".to_string(),
            description: "React guidelines".to_string(),
            globs: vec!["**/*.tsx".to_string(), "**/*.jsx".to_string()],
            always_apply: false,
            is_builtin: true,
            path: None,
        };

        assert!(react_skill.matches_path(ws, Path::new("src/components/Button.tsx")));
        assert!(react_skill.matches_path(ws, Path::new("app/index.jsx")));
        assert!(!react_skill.matches_path(ws, Path::new("src/api/handler.rs")));
    }

    #[test]
    fn test_progressive_prompt_context_generation() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        let active_files = vec![PathBuf::from("src/App.tsx")];
        let prompt_context =
            MiniKitSkillsManager::format_progressive_prompt_context(ws, &active_files);

        // Tier 1 check: lists available skills in vault
        assert!(prompt_context.contains("Available Domain Skills in Vault"));
        assert!(prompt_context.contains("rust-tokio") || prompt_context.contains("rust"));

        // Tier 2 check: auto-activated react because App.tsx matches react globs
        assert!(prompt_context.contains("Active Technology & Methodology Skills"));
        assert!(prompt_context.contains("Skill `react`"));
    }

    #[test]
    fn test_resolve_skills_for_stack_only_returns_workflow_skills() {
        let temp = TempDir::new().unwrap();
        let ws = temp.path();

        let stack_files = vec![
            "package.json".to_string(),
            "vite.config.ts".to_string(),
            "public/favicon.svg".to_string(),
            "src/App.tsx".to_string(),
            "src/main.tsx".to_string(),
        ];
        let stack_packages = vec![
            "react".to_string(),
            "react-dom".to_string(),
            "vite".to_string(),
            "tailwindcss".to_string(),
        ];

        let resolved =
            MiniKitSkillsManager::resolve_skills_for_stack(ws, &stack_files, &stack_packages);

        // Must include behavioral frontend/UI workflow skills
        assert!(resolved.contains(&"frontend-design".to_string()));
        assert!(resolved.contains(&"ui-ux-pro-max".to_string()));

        // Must NOT falsely activate poster/PDF canvas-design on favicon.svg or tdd-workflow on non-test src/ files
        assert!(!resolved.contains(&"canvas-design".to_string()));
        assert!(!resolved.contains(&"tdd-workflow".to_string()));

        // Must NOT include package reference docs
        assert!(!resolved.contains(&"react".to_string()));
        assert!(!resolved.contains(&"vite".to_string()));
        assert!(!resolved.contains(&"hono".to_string()));
        assert!(!resolved.contains(&"tailwind-v4".to_string()));
        assert!(!resolved.contains(&"express".to_string()));
        assert!(!resolved.contains(&"flutter".to_string()));
    }
}
