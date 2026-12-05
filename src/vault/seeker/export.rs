//! Cross-Agent Skill Exporter (`Skill_Seekers` Adaptor Strategy + Factory in pure Rust).
//!
//! Translates validated `.minicode/skills/` (including nested Level-3 `references/`, `scripts/`,
//! `assets/`) into native formats for Claude Code, Cursor, Codex, Gemini CLI, and GitHub Copilot.
//! Uses trait polymorphism (`SkillExportAdaptor`) + static adaptor registry — zero `if/else` chains.

use crate::vault::models::VaultSkill;
use crate::vault::store::VaultStore;
use std::path::{Path, PathBuf};

/// Strategy interface for exporting a `VaultSkill` to a target coding agent format.
pub trait SkillExportAdaptor: Sync {
    /// Canonical lowercase target identifier (`claude`, `cursor`, `codex`, `gemini`, `copilot`).
    fn target_id(&self) -> &'static str;

    /// Relative output path of the main skill file under the export root.
    fn relative_entry_path(&self, slug: &str) -> String;

    /// Relative base directory for bundled Level-3 resources (`references/`, `scripts/`, `assets/`).
    fn relative_resource_dir(&self, slug: &str) -> Option<String>;

    /// Formats the skill entry document according to the target platform's frontmatter contract.
    fn render_entry(&self, skill: &VaultSkill) -> String;
}

struct ClaudeAdaptor;
impl SkillExportAdaptor for ClaudeAdaptor {
    fn target_id(&self) -> &'static str {
        "claude"
    }
    fn relative_entry_path(&self, slug: &str) -> String {
        format!(".claude/skills/{slug}/SKILL.md")
    }
    fn relative_resource_dir(&self, slug: &str) -> Option<String> {
        Some(format!(".claude/skills/{slug}"))
    }
    fn render_entry(&self, skill: &VaultSkill) -> String {
        render_standard_agentskills_md(skill)
    }
}

struct CursorAdaptor;
impl SkillExportAdaptor for CursorAdaptor {
    fn target_id(&self) -> &'static str {
        "cursor"
    }
    fn relative_entry_path(&self, slug: &str) -> String {
        format!(".cursor/rules/{slug}.mdc")
    }
    fn relative_resource_dir(&self, _slug: &str) -> Option<String> {
        None
    }
    fn render_entry(&self, skill: &VaultSkill) -> String {
        let globs = if skill.frontmatter.globs.is_empty() {
            "**/*".to_string()
        } else {
            skill.frontmatter.globs.join(", ")
        };
        format!(
            "---\ndescription: {}\nglobs: {}\nalwaysApply: {}\n---\n\n{}\n",
            yaml_escape(&skill.description),
            yaml_escape(&globs),
            skill.frontmatter.always_apply,
            skill.instructions.trim()
        )
    }
}

struct CodexAdaptor;
impl SkillExportAdaptor for CodexAdaptor {
    fn target_id(&self) -> &'static str {
        "codex"
    }
    fn relative_entry_path(&self, slug: &str) -> String {
        format!(".agents/skills/{slug}/SKILL.md")
    }
    fn relative_resource_dir(&self, slug: &str) -> Option<String> {
        Some(format!(".agents/skills/{slug}"))
    }
    fn render_entry(&self, skill: &VaultSkill) -> String {
        render_standard_agentskills_md(skill)
    }
}

struct GeminiAdaptor;
impl SkillExportAdaptor for GeminiAdaptor {
    fn target_id(&self) -> &'static str {
        "gemini"
    }
    fn relative_entry_path(&self, slug: &str) -> String {
        format!(".gemini/skills/{slug}/SKILL.md")
    }
    fn relative_resource_dir(&self, slug: &str) -> Option<String> {
        Some(format!(".gemini/skills/{slug}"))
    }
    fn render_entry(&self, skill: &VaultSkill) -> String {
        render_standard_agentskills_md(skill)
    }
}

struct CopilotAdaptor;
impl SkillExportAdaptor for CopilotAdaptor {
    fn target_id(&self) -> &'static str {
        "copilot"
    }
    fn relative_entry_path(&self, slug: &str) -> String {
        format!(".github/instructions/{slug}.instructions.md")
    }
    fn relative_resource_dir(&self, _slug: &str) -> Option<String> {
        None
    }
    fn render_entry(&self, skill: &VaultSkill) -> String {
        let apply_to = if skill.frontmatter.globs.is_empty() {
            "**".to_string()
        } else {
            skill.frontmatter.globs.join(",")
        };
        format!(
            "---\napplyTo: {}\n---\n\n# {}\n\n{}\n",
            yaml_escape(&apply_to),
            skill.name,
            skill.instructions.trim()
        )
    }
}

static CLAUDE_ADAPTOR: ClaudeAdaptor = ClaudeAdaptor;
static CURSOR_ADAPTOR: CursorAdaptor = CursorAdaptor;
static CODEX_ADAPTOR: CodexAdaptor = CodexAdaptor;
static GEMINI_ADAPTOR: GeminiAdaptor = GeminiAdaptor;
static COPILOT_ADAPTOR: CopilotAdaptor = CopilotAdaptor;

/// Canonical Strategy registry (zero `if/else` branching).
const ADAPTORS: &[&dyn SkillExportAdaptor] = &[
    &CLAUDE_ADAPTOR,
    &CURSOR_ADAPTOR,
    &CODEX_ADAPTOR,
    &GEMINI_ADAPTOR,
    &COPILOT_ADAPTOR,
];

fn yaml_escape(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn render_standard_agentskills_md(skill: &VaultSkill) -> String {
    let mut out = format!(
        "---\nname: {}\ndescription: {}\n",
        yaml_escape(&skill.name),
        yaml_escape(&skill.description)
    );
    if !skill.frontmatter.triggers.is_empty() {
        let triggers = skill
            .frontmatter
            .triggers
            .iter()
            .map(|t| yaml_escape(t))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("triggers: [{triggers}]\n"));
    }
    out.push_str("---\n\n");
    out.push_str(skill.instructions.trim());
    out.push('\n');
    out
}

/// Summary of an export operation across one or more target platforms.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ExportReport {
    pub targets: Vec<String>,
    pub skills_exported: usize,
    pub resources_copied: usize,
    pub skipped_quarantined: Vec<String>,
    #[serde(default)]
    pub hygiene_warnings: Vec<String>,
    pub written_paths: Vec<PathBuf>,
}

impl ExportReport {
    #[must_use]
    pub fn format_markdown(&self) -> String {
        let mut out = format!(
            "✔ **Cross-Agent Skill Export Complete** (`{}`)\n\
             • **Skills Exported:** {}\n\
             • **Bundled Resources Copied:** {}\n",
            self.targets.join(", "),
            self.skills_exported,
            self.resources_copied
        );
        if !self.skipped_quarantined.is_empty() {
            out.push_str(&format!(
                "• **Blocked by Skillspector Quarantine:** `{}`\n",
                self.skipped_quarantined.join("`, `")
            ));
        }
        if !self.hygiene_warnings.is_empty() {
            out.push_str("• **SkillEvaluator Hygiene Warnings (PII/Script AST):**\n");
            for w in self.hygiene_warnings.iter().take(10) {
                out.push_str(&format!("  - {}\n", w));
            }
        }
        for p in self.written_paths.iter().take(20) {
            out.push_str(&format!("  - `{}`\n", p.display()));
        }
        out
    }
}

/// Resolves target adaptor(s) from `"claude" | "cursor" | "codex" | "gemini" | "copilot" | "all"`.
pub fn resolve_adaptors(target: &str) -> Result<Vec<&'static dyn SkillExportAdaptor>, String> {
    let norm = target.trim().to_ascii_lowercase();
    if norm == "all" {
        return Ok(ADAPTORS.to_vec());
    }
    ADAPTORS
        .iter()
        .copied()
        .find(|a| a.target_id() == norm)
        .map(|a| vec![a])
        .ok_or_else(|| {
            let supported = ADAPTORS
                .iter()
                .map(|a| a.target_id())
                .collect::<Vec<_>>()
                .join(", ");
            format!("Unsupported export target '{target}'. Supported: {supported}, all")
        })
}

/// Exports project/global/named skills from `VaultStore` to one or more external AI agent formats.
/// Automatically skips any skill quarantined by `Skillspector`.
pub fn export_skills(
    workspace_root: &Path,
    target: &str,
    skill_name: Option<&str>,
    output_root: Option<&Path>,
) -> Result<ExportReport, String> {
    let adaptors = resolve_adaptors(target)?;
    let store = VaultStore::new(workspace_root);
    let out_base = output_root.unwrap_or(workspace_root);

    let quarantined_names: std::collections::HashSet<String> = store
        .quarantined_skills()
        .into_iter()
        .map(|q| q.name.to_ascii_lowercase())
        .collect();

    let candidates: Vec<VaultSkill> = match skill_name.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            if quarantined_names.contains(&name.to_ascii_lowercase()) {
                return Err(format!(
                    "Refused to export quarantined skill '{name}' (blocked by Skillspector)."
                ));
            }
            let skill = store.get_skill(name).map_err(|e| e.to_string())?;
            vec![skill]
        }
        None => store
            .list_all_skills()
            .into_iter()
            .filter(|s| s.scope != crate::vault::models::SkillScope::Builtin)
            .collect(),
    };

    let mut report = ExportReport {
        targets: adaptors.iter().map(|a| a.target_id().to_string()).collect(),
        ..Default::default()
    };

    for skill in &candidates {
        if quarantined_names.contains(&skill.name.to_ascii_lowercase()) {
            report.skipped_quarantined.push(skill.name.clone());
            continue;
        }
        let skill_dir = skill.path.as_ref().and_then(|p| p.parent());
        for hf in
            crate::vault::evaluator::hygiene::audit_skill_hygiene(&skill.raw_content, skill_dir)
        {
            if hf.severity != crate::vault::evaluator::hygiene::HygieneSeverity::Info {
                report.hygiene_warnings.push(format!(
                    "`{}` [{} {}:{}]: {}",
                    skill.name, hf.rule_id, hf.file, hf.line, hf.message
                ));
            }
        }
        let slug = crate::vault::models::sanitize_skill_name(&skill.name);
        for adaptor in &adaptors {
            let entry_rel = adaptor.relative_entry_path(&slug);
            let entry_full = out_base.join(&entry_rel);
            if let Some(parent) = entry_full.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&entry_full, adaptor.render_entry(skill)).map_err(|e| e.to_string())?;
            report.written_paths.push(PathBuf::from(&entry_rel));
            report.skills_exported += 1;

            // Recursively copy bundled Level-3 resources (`references/`, `scripts/`, `assets/`)
            if let Some(res_dir_rel) = adaptor.relative_resource_dir(&slug) {
                for res_rel in skill.discover_bundled_resources() {
                    if let Some((_, content)) = skill.read_bundled_resource(&res_rel) {
                        let dest = out_base.join(&res_dir_rel).join(&res_rel);
                        if let Some(parent) = dest.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if std::fs::write(&dest, content).is_ok() {
                            report.resources_copied += 1;
                        }
                    }
                }
            }
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::models::{SkillScope, VaultSkill};

    #[test]
    fn test_cross_agent_export_writes_claude_cursor_codex_gemini_copilot_with_resources() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        // Create a project skill with a Level-3 reference file
        let skill_dir = root.join(".minicode/skills/demo-arch");
        std::fs::create_dir_all(skill_dir.join("references")).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: \"demo-arch\"\ndescription: \"Demo architecture rules.\"\nglobs: [\"src/**/*.rs\"]\ntriggers: [\"demo\"]\n---\n\n# Demo Arch\n\nFollow typed error contracts.\n",
        )
        .unwrap();
        std::fs::write(
            skill_dir.join("references/patterns.md"),
            "# Patterns\n\nUse trait dispatch.\n",
        )
        .unwrap();

        let report = export_skills(root, "all", Some("demo-arch"), None).expect("export all");
        assert_eq!(report.targets.len(), 5);
        assert_eq!(report.skills_exported, 5);
        assert_eq!(report.resources_copied, 3); // claude, codex, gemini copy bundled resources

        assert!(root.join(".claude/skills/demo-arch/SKILL.md").is_file());
        assert!(root
            .join(".claude/skills/demo-arch/references/patterns.md")
            .is_file());
        let cursor_mdc = std::fs::read_to_string(root.join(".cursor/rules/demo-arch.mdc")).unwrap();
        assert!(cursor_mdc.contains("alwaysApply:"));
        assert!(cursor_mdc.contains("src/**/*.rs"));
        assert!(root.join(".agents/skills/demo-arch/SKILL.md").is_file());
        assert!(root.join(".gemini/skills/demo-arch/SKILL.md").is_file());
        let copilot =
            std::fs::read_to_string(root.join(".github/instructions/demo-arch.instructions.md"))
                .unwrap();
        assert!(copilot.contains("applyTo:"));

        // Ensure unused import warning does not occur for VaultSkill / SkillScope
        let _ = (SkillScope::Project, std::mem::size_of::<VaultSkill>());
    }
}
