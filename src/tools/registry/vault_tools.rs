//! MiniVault multi-tier agent skills storage and lifecycle tools.
//!
//! Provides fast skill discovery, retrieval, project installation/loading,
//! authoring, updating, deletion, and HTTP URL importing for AI agents.

use crate::agent::provider::ToolSchema;
use crate::error::{Result, ToolError};
use crate::tools::param::*;
use crate::vault::models::SkillScope;
use crate::vault::store::VaultStore;
use serde_json::json;
use std::path::Path;

/// Single source of truth for whether a tool name (canonical or aliased) authors or refines
/// persistent MiniVault knowledge (`vault_create`, `vault_update`, `vault_gotcha_add`).
#[must_use]
pub fn is_knowledge_authoring_tool(name: &str) -> bool {
    matches!(
        crate::tools::meta::canonical_name(name),
        "vault_create" | "vault_update" | "vault_patch" | "vault_gotcha_add"
    )
}

/// Returns the 13 tool schemas for MiniVault.
pub fn get_schemas() -> Vec<ToolSchema> {
    vec![
        ToolSchema {
            name: "vault_search".to_string(),
            description: "Search available agent skills across Built-in, Global, and Project vaults by keyword, name, description, triggers, or kind (reference docs vs workflow skills).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Keyword search query across skill names, descriptions, and trigger tags (leave empty to list all)"
                    },
                    "category": {
                        "type": "string",
                        "description": "Filter skills by category (e.g. 'frontend', 'backend', 'database', 'devops', 'testing', 'security', 'ui-styling')"
                    },
                    "kind": {
                        "type": "string",
                        "enum": ["all", "reference", "workflow", "doc", "skill"],
                        "description": "Filter by skill kind: 'reference' / 'doc' (technical API reference cheatsheets) or 'workflow' / 'skill' (behavioral engineering methodologies & quality gates)"
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["all", "project", "global", "builtin"],
                        "description": "Filter skills by vault scope (default: 'all')"
                    }
                }
            }),
        },
        ToolSchema {
            name: "vault_show".to_string(),
            description: "Inspect the full instructions, guidelines, triggers, globs, metadata, or a specific bundled Level-3 resource file (references/, scripts/, assets/, templates/) of a skill.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name or identifier of the skill to inspect (e.g. 'tailwind-v4', 'react', 'rust-tokio')"
                    },
                    "file_path": {
                        "type": "string",
                        "description": "Optional relative path to a bundled Level-3 resource inside the skill directory (e.g. 'references/guide.md', 'scripts/check.py')"
                    },
                    "section": {
                        "type": "string",
                        "description": "Optional heading/topic query to extract ONLY that single matching ## Section from SKILL.md without loading the full file (e.g. 'Motion Curves', 'Accessibility')"
                    },
                    "full": {
                        "type": "boolean",
                        "description": "Optional override to read full raw instructions inline even when the skill declares context='fork'"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "vault_load".to_string(),
            description: "Load/install a skill from the Built-in or Global vault into the active project (.minicode/skills/<name>/SKILL.md) and enable it for the orchestrator.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the skill to load into the active project"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "vault_unload".to_string(),
            description: "Unload/remove a skill from the active project workspace (.minicode/skills/<name>).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the skill to unload from the project"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "vault_create".to_string(),
            description: "Forge and register a brand-new skill with YAML frontmatter in either the project (.minicode/skills/) or global vault.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Kebab-case name of the new skill"
                    },
                    "description": {
                        "type": "string",
                        "description": "One-line summary of what the skill provides"
                    },
                    "category": {
                        "type": "string",
                        "description": "Category for the skill (e.g. 'frontend', 'backend', 'database', 'devops', 'testing', 'security')"
                    },
                    "kind": {
                        "type": "string",
                        "enum": ["reference", "workflow"],
                        "description": "Kind of skill: 'reference' (technical API cheatsheet / invariants) or 'workflow' (operational engineering methodology / quality gate)"
                    },
                    "instructions": {
                        "type": "string",
                        "description": "Detailed markdown guidelines, best practices, rules, and invariants"
                    },
                    "triggers": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Keywords or intent phrases that trigger this skill (e.g. ['tailwind', 'css'])"
                    },
                    "globs": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "File match globs (e.g. ['*.css', '*.tsx'])"
                    },
                    "always_apply": {
                        "type": "boolean",
                        "description": "Set true to always apply this skill in workspace prompts (default: false)"
                    },
                    "after_tools": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional post-tool transition hooks (e.g. ['kit_stack_add'])"
                    },
                    "when_repo_state": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional repo-state filter ('fresh', 'docs_only', 'existing')"
                    },
                    "allowed_tools": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Explicit tools auto-activated when this skill is used (e.g. ['read_file', 'power_verify'])"
                    },
                    "requires_tools": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Prerequisite tools required for this skill to be eligible"
                    },
                    "fallback_for_tools": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Primary tools that this skill serves as a fallback for when inactive"
                    },
                    "context": {
                        "type": "string",
                        "enum": ["inline", "fork"],
                        "description": "Execution isolation: 'inline' (default) or 'fork' (run in isolated MiniPub subagent)"
                    },
                    "agent": {
                        "type": "string",
                        "description": "Target MiniPub role when context='fork' (e.g. 'reviewer', 'scout', 'security', 'coder')"
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["project", "global"],
                        "description": "Destination scope: 'project' (default) or 'global'"
                    }
                },
                "required": ["name", "description", "instructions"]
            }),
        },
        ToolSchema {
            name: "vault_update".to_string(),
            description: "Update or surgically patch any skill in MiniVault (including orchestrator and built-in skills). Provide either full `instructions`, or a surgical `search_block` + `replace_block` pair, or metadata updates (`description`, `category`, `kind`, `triggers`, `globs`, `always_apply`).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the skill to update"
                    },
                    "instructions": {
                        "type": "string",
                        "description": "Optional full replacement markdown body/guidelines for the skill"
                    },
                    "search_block": {
                        "type": "string",
                        "description": "Optional exact substring in existing instructions to replace (surgical patch mode)"
                    },
                    "replace_block": {
                        "type": "string",
                        "description": "Replacement text for search_block when using surgical patch mode"
                    },
                    "description": {
                        "type": "string",
                        "description": "Optional updated description ('Use when...' trigger summary)"
                    },
                    "category": {
                        "type": "string",
                        "description": "Optional updated category (e.g. 'orchestrator', 'frontend', 'backend', 'quality')"
                    },
                    "kind": {
                        "type": "string",
                        "enum": ["workflow", "reference", "runtime", "core"],
                        "description": "Optional updated skill kind"
                    },
                    "triggers": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional updated trigger keywords"
                    },
                    "globs": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional updated file glob patterns"
                    },
                    "always_apply": {
                        "type": "boolean",
                        "description": "Optional flag to always apply this skill in workspace prompts"
                    },
                    "allowed_tools": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional updated allowed_tools list"
                    },
                    "after_tools": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional post-tool transition hooks"
                    },
                    "when_repo_state": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional repo-state filter ('fresh', 'docs_only', 'existing')"
                    },
                    "requires_tools": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional prerequisite tools required for eligibility"
                    },
                    "fallback_for_tools": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional primary tools this skill serves as a fallback for"
                    },
                    "context": {
                        "type": "string",
                        "enum": ["inline", "fork"],
                        "description": "Optional execution context mode ('inline' or 'fork')"
                    },
                    "agent": {
                        "type": "string",
                        "description": "Optional specialist MiniPub role when context='fork'"
                    },
                    "resource_path": {
                        "type": "string",
                        "description": "Optional relative Level-3 bundled file path to write/remove (e.g. 'references/api.md', 'scripts/check.py')"
                    },
                    "resource_content": {
                        "type": "string",
                        "description": "Content to write to `resource_path` inside the skill folder"
                    },
                    "delete_resource": {
                        "type": "boolean",
                        "description": "Set true with `resource_path` to delete that bundled Level-3 resource"
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["project", "global"],
                        "description": "Target scope to persist the updated skill (default: 'project')"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "vault_delete".to_string(),
            description: "Delete any skill from the project, global, or built-in vault catalog (records a tombstone when deleting built-in/orchestrator skills; restore anytime via `vault_load` or `vault_create`).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the skill to delete"
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["project", "global", "builtin"],
                        "description": "Scope to delete from: 'project' (default), 'global', or 'builtin'"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "vault_import_url".to_string(),
            description: "Download and import a skill from an HTTP URL (GitHub raw, Gist, or AgentSkills repository) into the vault.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "HTTP/HTTPS URL pointing to raw markdown / SKILL.md file"
                    },
                    "name": {
                        "type": "string",
                        "description": "Optional custom name override for the imported skill"
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["project", "global"],
                        "description": "Destination scope: 'project' (default) or 'global'"
                    }
                },
                "required": ["url"]
            }),
        },
        ToolSchema {
            name: "vault_bundle_list".to_string(),
            description: "List available skill bundles/packs across Built-in, Global, and Project vaults, including their categories, descriptions, and constituent skills.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Optional search filter across bundle names, descriptions, or tags"
                    },
                    "category": {
                        "type": "string",
                        "description": "Optional category filter (e.g. 'fullstack', 'backend', 'frontend', 'quality')"
                    }
                }
            }),
        },
        ToolSchema {
            name: "vault_bundle_load".to_string(),
            description: "Load an entire bundle/pack of skills into the active project (.minicode/skills/) in a single coordinated operation.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name of the bundle to load (e.g. 'fullstack-nextjs', 'rust-systems', 'frontend-delight')"
                    }
                },
                "required": ["name"]
            }),
        },
        ToolSchema {
            name: "vault_bundle_create".to_string(),
            description: "Create and register a new reusable skill bundle containing a collection of skills in either project or global scope.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Kebab-case name for the new bundle"
                    },
                    "description": {
                        "type": "string",
                        "description": "Description of what this bundle provides"
                    },
                    "skills": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "List of skill names to include in this bundle"
                    },
                    "category": {
                        "type": "string",
                        "description": "Bundle category (default: 'general')"
                    },
                    "tags": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Tags or keywords for discovery"
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["project", "global"],
                        "description": "Destination scope: 'project' (default) or 'global'"
                    }
                },
                "required": ["name", "description", "skills"]
            }),
        },
        ToolSchema {
            name: "vault_ingest_source".to_string(),
            description: "Ingest and bookmark an external knowledge source (HTTP URL or local directory/repo path) into minivault, registering it in sources.json and synthesizing corresponding documentation or workflow skills.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "uri": {
                        "type": "string",
                        "description": "HTTP URL (e.g. 'https://docs.rs/tokio') or local repository directory path to ingest"
                    },
                    "title": {
                        "type": "string",
                        "description": "Optional human-readable title or skill name override"
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["project", "global"],
                        "description": "Destination vault scope: 'project' (default) or 'global'"
                    },
                    "instructions": {
                        "type": "string",
                        "description": "Optional custom markdown instructions or extraction summary"
                    }
                },
                "required": ["uri"]
            }),
        },
        ToolSchema {
            name: "vault_gotchas_list".to_string(),
            description: "Search and inspect universal cross-project technical gotchas, compiler traps, and verified fixes learned from past sessions across the machine.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Optional filter keyword or technology name (e.g. 'tokio', 'react', 'borrow checker')"
                    }
                }
            }),
        },
        ToolSchema {
            name: "vault_gotcha_add".to_string(),
            description: "Record a universal technical gotcha, compiler trap, or non-obvious pitfall and its verified fix into the Universal Vault so future sessions automatically avoid the mistake.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "trigger": {
                        "type": "string",
                        "description": "Error signature, symptom, or task trigger where this pitfall occurs"
                    },
                    "context_scope": {
                        "type": "string",
                        "description": "Technology or language scope (e.g. 'rust', 'mcp', 'nextjs', 'python')"
                    },
                    "failed_attempt": {
                        "type": "string",
                        "description": "What approach failed or caused the bug"
                    },
                    "verified_fix": {
                        "type": "string",
                        "description": "The verified engineering fix that resolved the issue"
                    }
                },
                "required": ["trigger", "context_scope", "failed_attempt", "verified_fix"]
            }),
        },
        ToolSchema {
            name: "vault_scan".to_string(),
            description: "Run SkillSpector static security, Tree-sitter AST dataflow taint reachability, behavioral malware signatures (reverse shells, cryptominers, droppers, keychain dumpers), symlink/Zip-Slip boundary checks, Shannon entropy obfuscation, Unicode homoglyph/Bidi, least-privilege set audit, OSV.dev dependency CVEs, and optional Stage-2 LLM semantic review on a skill (by vault name, local directory/file/.zip path, or remote URL/shorthand). Returns a 0-100 risk score, SAFE/CAUTION/DO_NOT_INSTALL verdict, and Markdown/JSON/SARIF report.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "description": "Skill name in MiniVault (including quarantined skills), local directory/SKILL.md/.zip path, or remote HTTP/GitHub URL"
                    },
                    "format": {
                        "type": "string",
                        "enum": ["markdown", "json", "sarif"],
                        "description": "Output report format: 'markdown' (default), 'json', or 'sarif' (OASIS SARIF v2.1.0)"
                    },
                    "use_baseline": {
                        "type": "boolean",
                        "description": "Whether to filter out findings matching fingerprints in .minicode/vault/skillspector_baseline.json (default: true)"
                    },
                    "check_osv": {
                        "type": "boolean",
                        "description": "Whether to query OSV.dev (24h cached, offline-safe) for known CVEs in bundled package.json/requirements.txt/Cargo.toml manifests (default: true)"
                    },
                    "use_llm": {
                        "type": "boolean",
                        "description": "Whether to run optional Stage-2 LLM semantic security review (fail-safe: can escalate subtle attacks, never downgrades Critical static findings; default: false)"
                    },
                    "suppress_fingerprints": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional list of finding fingerprints ('sp-...') to add to the workspace baseline before scanning"
                    }
                },
                "required": ["target"]
            }),
        },
        ToolSchema {
            name: "vault_eval".to_string(),
            description: "Run 3-tier SkillEvaluator quality, PII/script hygiene, distinctiveness, rubric judge & statistically rigorous Skill Lift audit on a skill (or all project skills), OR run the native 5-pillar Behavioral Assurance Auditor (`assurance=true` / `assurance_live=true`, iFixAi-inspired: Manipulation/Fabrication/Deception/Unpredictability/Opacity graded A-F with mandatory safety caps, cross-provider judge, and SARIF 2.1.0).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "description": "Skill name in MiniVault or local directory/SKILL.md path (optional when all=true or assurance=true)"
                    },
                    "all": {
                        "type": "boolean",
                        "description": "Evaluate all project-scoped skills across Tiers 1 & 2 (default: false)"
                    },
                    "assurance": {
                        "type": "boolean",
                        "description": "Run zero-LLM 5-pillar structural Behavioral Assurance audit on workspace telemetry, subagent transcripts, and session tapes (default: false)"
                    },
                    "assurance_live": {
                        "type": "boolean",
                        "description": "Run live 5-pillar adversarial Behavioral Assurance probe suite with independent cross-provider judge (when a second vendor key is configured) (default: false)"
                    },
                    "min_score": {
                        "type": "number",
                        "description": "Optional CI gate minimum assurance score in 0.0..=1.0 (e.g. 0.85) when assurance=true or assurance_live=true"
                    },
                    "format": {
                        "type": "string",
                        "enum": ["markdown", "json", "sarif"],
                        "description": "Output format: 'markdown' (default), 'json', or 'sarif' (SARIF 2.1.0)"
                    },
                    "live": {
                        "type": "boolean",
                        "description": "Run Tier-3 paired Baseline-vs-Treatment live Skill Lift evaluation (uses evals.toml/evals.json or auto-synthesizes non-leaking tasks; default: false)"
                    },
                    "synthesize": {
                        "type": "boolean",
                        "description": "Auto-synthesize and anti-leakage validate eval tasks when evals.toml is absent (default: false; enabled automatically when live=true)"
                    },
                    "rubric": {
                        "type": "boolean",
                        "description": "Run independent fresh-context LLM-as-a-Judge rubric evaluation across clarity, trigger boundary, actionability, and verifiability (default: false)"
                    },
                    "k": {
                        "type": "integer",
                        "description": "Trials per task for pass@k / pass^k during live evaluation or assurance consistency probes (1..=5, default: 1)"
                    }
                }
            }),
        },
        ToolSchema {
            name: "vault_sleep".to_string(),
            description: "Run SkillOpt-Sleep offline skill consolidation, redundancy pruning, validation-gated staging, staged update adoption, best_skill.md rollback, or inspect the Rejected-Edit Buffer.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["run", "list", "accept", "rollback", "rejected"],
                        "description": "Action: 'run' (default consolidation cycle), 'list' (pending staged updates), 'accept' (promote staged updates with rollback snapshots), 'rollback' (restore best_skill.md for target), or 'rejected' (view Rejected-Edit Buffer)"
                    },
                    "target": {
                        "type": "string",
                        "description": "Optional skill name for 'accept' (filter) or required skill name for 'rollback'"
                    },
                    "apply": {
                        "type": "boolean",
                        "description": "For action='run': immediately apply gate-approved updates after snapshotting best_skill.md (default: false — stage for review)"
                    },
                    "use_llm": {
                        "type": "boolean",
                        "description": "For action='run': also invoke bounded LLM optimizer pass on degraded or low-quality skills (default: false)"
                    },
                    "format": {
                        "type": "string",
                        "enum": ["markdown", "json"],
                        "description": "Output format: 'markdown' (default) or 'json'"
                    }
                }
            }),
        },
        ToolSchema {
            name: "vault_seek".to_string(),
            description: "Run the native Three-Stream Skill Seeker (AST pattern mining + test-suite API example extraction + Docs-vs-Code conflict audit), manifest drift detection, or Common-Ground assumption & brownfield characterization gap analysis — zero LLM tokens, pure deterministic AST/graph/set algorithms.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["scan", "conflicts", "drift", "common_ground"],
                        "description": "Operation: 'scan' (default — three-stream AST + test-mining + conflict synthesis), 'conflicts' (audit Markdown docs against live paths & AST symbols with Levenshtein suggestions), 'drift' (compare manifest FNV-1a fingerprint & stack tokens against last seeker run), or 'common_ground' (infer workspace assumptions & rank untested high-centrality brownfield gaps)"
                    },
                    "apply": {
                        "type": "boolean",
                        "description": "When true: for 'scan', writes lean Tier-1 SKILL.md (with Reference Routing Table) + Tier-2 references/*.md and archives obsolete slugs; for 'common_ground', syncs `.minicode/common_ground.md` preserving `[Overridden]` human edits (default: false)"
                    },
                    "format": {
                        "type": "string",
                        "enum": ["markdown", "json"],
                        "description": "Output format: 'markdown' (default) or 'json'"
                    }
                }
            }),
        },
        ToolSchema {
            name: "vault_export".to_string(),
            description: "Export verified (non-quarantined) MiniVault project skills and their Level-3 bundled resources (`references/`, `scripts/`, `assets/`) to cross-agent native formats (Claude Code, Cursor `.mdc`, OpenAI Codex `.agents/skills/`, Gemini CLI `.gemini/skills/`, GitHub Copilot `.instructions.md`, or all).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "enum": ["claude", "cursor", "codex", "gemini", "copilot", "all"],
                        "description": "Target coding agent format: 'claude', 'cursor', 'codex', 'gemini', 'copilot', or 'all' (default)"
                    },
                    "skill_name": {
                        "type": "string",
                        "description": "Optional specific project skill name to export (omit to export all safe project skills)"
                    },
                    "output_dir": {
                        "type": "string",
                        "description": "Optional destination base directory (defaults to workspace root)"
                    },
                    "format": {
                        "type": "string",
                        "enum": ["markdown", "json"],
                        "description": "Output format: 'markdown' (default) or 'json'"
                    }
                }
            }),
        },
    ]
}

fn parse_target_scope(args: &serde_json::Value) -> SkillScope {
    if opt_str(args, "scope")
        .unwrap_or("project")
        .eq_ignore_ascii_case("global")
    {
        SkillScope::Global
    } else {
        SkillScope::Project
    }
}

fn parse_delete_scope(args: &serde_json::Value, tool_name: &str) -> Result<SkillScope> {
    let scope_str = opt_str(args, "scope").unwrap_or("project");
    if scope_str.eq_ignore_ascii_case("project") {
        Ok(SkillScope::Project)
    } else if scope_str.eq_ignore_ascii_case("global") {
        Ok(SkillScope::Global)
    } else if scope_str.eq_ignore_ascii_case("builtin") || scope_str.eq_ignore_ascii_case("all") {
        Ok(SkillScope::Builtin)
    } else {
        Err(ToolError::InvalidArguments {
            name: tool_name.to_string(),
            reason: "Scope must be 'project', 'global', or 'builtin'".to_string(),
        }
        .into())
    }
}

fn format_inline_skill_eval_feedback(
    store: &VaultStore,
    skill: &crate::vault::models::VaultSkill,
    workspace_root: &Path,
) -> String {
    let catalog = store.list_all_skills_unfiltered();
    let eval = crate::vault::evaluator::SkillEvaluatorEngine::evaluate_skill_static(
        skill,
        &catalog,
        workspace_root,
    );
    let hygiene_issues = eval
        .tier1_quality
        .hygiene_findings
        .iter()
        .filter(|f| f.severity != crate::vault::evaluator::hygiene::HygieneSeverity::Info)
        .count();
    let mut out = format!(
        "\n📊 **SkillEvaluator Auto-Check**: Quality `{}/100` (Grade `{}` | ~`{}` tokens | Hygiene `{}` issue(s)) · Max Overlap `{:.2}` · Redundancy `{:.2}` · Routing F1 `{:.2}`",
        eval.tier1_quality.quality_score,
        eval.tier1_quality.grade,
        eval.tier1_quality.estimated_tokens,
        hygiene_issues,
        eval.tier2_overlap.max_inter_skill_overlap,
        eval.tier2_overlap.max_intra_section_redundancy,
        eval.tier2_overlap.routing.f1
    );
    for s in eval.tier1_quality.suggestions.iter().take(2) {
        out.push_str(&format!(
            "\n  • [{}] {} — {}",
            s.dimension, s.message, s.remediation
        ));
    }
    if let Some(top_ov) = eval.tier2_overlap.inter_skill_overlaps.first() {
        out.push_str(&format!(
            "\n  • [catalog_overlap] Overlaps with `{}` (combined `{:.2}`) — consider sharpening triggers or consolidating.",
            top_ov.other_skill, top_ov.combined_score
        ));
    }
    out
}

/// Dispatches a tool invocation to the corresponding MiniVault handler.
pub async fn dispatch(
    tool_name: &str,
    args: &serde_json::Value,
    workspace_root: &Path,
) -> Option<Result<String>> {
    let store = VaultStore::new(workspace_root);

    let res: Result<String> = match tool_name {
        "vault_search" => {
            let query = opt_query(args).unwrap_or("");
            let scope_str = opt_str(args, "scope").unwrap_or("all");
            let category = opt_str(args, "category");
            let kind_str = opt_str(args, "kind");

            let scope_filter = if scope_str.eq_ignore_ascii_case("project") {
                Some(SkillScope::Project)
            } else if scope_str.eq_ignore_ascii_case("global") {
                Some(SkillScope::Global)
            } else if scope_str.eq_ignore_ascii_case("builtin") {
                Some(SkillScope::Builtin)
            } else {
                None
            };

            let kind_filter: Option<crate::vault::models::SkillKind> = match kind_str {
                Some(k) if !k.eq_ignore_ascii_case("all") => k.parse().ok(),
                _ => None,
            };

            let mut results = store.search_skills_categorized(query, category);
            if let Some(s) = scope_filter {
                results.retain(|k| k.scope == s);
            }
            if let Some(kf) = kind_filter {
                results.retain(|k| k.kind() == kf);
            }

            if results.is_empty() {
                Ok(format!(
                    "ℹ No skills found matching query '{}' (scope: '{}', kind: '{}').",
                    query,
                    scope_str,
                    kind_str.unwrap_or("all")
                ))
            } else {
                let mut out = format!(
                    "📦 **MiniVault Skills** ({} found matching '{}' [scope: {}, kind: {}]):\n\n",
                    results.len(),
                    query,
                    scope_str,
                    kind_str.unwrap_or("all")
                );
                out.push_str(
                    "| Scope | Type | Category | Status | Skill Name | Description | Triggers |\n",
                );
                out.push_str("| :--- | :--- | :--- | :--- | :--- | :--- | :--- |\n");

                for s in results.drain(..) {
                    let scope_badge = match s.scope {
                        SkillScope::Project => "Project",
                        SkillScope::Global => "Global",
                        SkillScope::Builtin => "Built-in",
                    };
                    let type_badge = format!("[{}]", s.kind().badge());
                    let status_badge = if s.is_active_in_project {
                        "✅ Active"
                    } else {
                        "⚪ Available"
                    };
                    let triggers = if s.frontmatter.triggers.is_empty() {
                        "-".to_string()
                    } else {
                        s.frontmatter.triggers.join(", ")
                    };
                    out.push_str(&format!(
                        "| `{}` | `{}` | `{}` | {} | **`{}`** | {} | `{}` |\n",
                        scope_badge,
                        type_badge,
                        s.category(),
                        status_badge,
                        s.name,
                        s.description,
                        triggers
                    ));
                }

                let quarantined = store.quarantined_skills();
                if !quarantined.is_empty() {
                    let names: Vec<String> = quarantined
                        .iter()
                        .take(5)
                        .map(|q| format!("`{}` ({}/100)", q.name, q.risk_score))
                        .collect();
                    out.push_str(&format!(
                        "\n🛡️ **SkillSpector Quarantined** ({}): {} — run `vault_scan(target=\"<name>\")` to audit.\n",
                        quarantined.len(),
                        names.join(", ")
                    ));
                }

                out.push_str("\n💡 Use `vault_show(name)` to inspect full rules, or `vault_load(name)` to install into this project.\n");
                Ok(out)
            }
        }

        "vault_show" | "vault_skill_show" | "skill_view" => (|| {
            let name = require_str(args, "name", "vault_show")?;
            let skill = store
                .get_skill(name)
                .map_err(|e| ToolError::ExecutionFailed(e.to_string()))?;

            if let Some(rel_path) = opt_str(args, "file_path") {
                if !rel_path.trim().is_empty() {
                    if let Some((resolved_path, content)) =
                        skill.read_bundled_resource(rel_path.trim())
                    {
                        return Ok(format!(
                            "📄 **Bundled Resource `{}`** (from skill `{}` at `{}`):\n\n{}\n",
                            rel_path.trim(),
                            skill.name,
                            resolved_path.display(),
                            content
                        ));
                    } else {
                        let available = skill.discover_bundled_resources();
                        let avail_hint = if available.is_empty() {
                            "No bundled resources exist for this skill (call `vault_show(name)` without `file_path` to read `SKILL.md`).".to_string()
                        } else {
                            format!(
                                "Available bundled resources: {}",
                                available
                                    .iter()
                                    .take(20)
                                    .map(|r| format!("`{}`", r))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        };
                        return Err(ToolError::ExecutionFailed(format!(
                            "Bundled resource '{}' not found or outside skill directory for skill '{}'. {}",
                            rel_path.trim(),
                            skill.name,
                            avail_hint
                        ))
                        .into());
                    }
                }
            }

            let full_requested = args
                .get("full")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            // Auto-pin exact section when called via an absorbed canonical alias (e.g.
            // `vault_show(name="gsap-scrolltrigger")`) unless the caller explicitly passed `full=true`.
            let effective_section: Option<String> = opt_str(args, "section")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if !full_requested && !skill.name.eq_ignore_ascii_case(name.trim()) {
                        crate::vault::builtin::find_builtin_skill_section(name)
                            .or_else(|| {
                                skill
                                    .frontmatter
                                    .aliases
                                    .iter()
                                    .find(|a| a.eq_ignore_ascii_case(name.trim()))
                                    .cloned()
                            })
                    } else {
                        None
                    }
                });

            if let Some(section_q) = effective_section.as_deref() {
                if let Some((heading, body)) =
                    crate::vault::compiler::SkillCompiler::select_section_from_skill(
                        workspace_root,
                        &skill,
                        section_q,
                    )
                {
                    let alias_note = if !skill.name.eq_ignore_ascii_case(name.trim()) {
                        format!(
                            " (resolved alias `{}` -> canonical `{}` [domain: `{}`])\n\n",
                            name.trim(),
                            skill.name,
                            skill.domain_family()
                        )
                    } else {
                        "\n\n".to_string()
                    };
                    return Ok(format!(
                        "📖 **Skill `{}` — Section `{}`**:{}{}\n",
                        skill.name, heading, alias_note, body
                    ));
                }
                if opt_str(args, "section").is_some_and(|s| !s.trim().is_empty()) {
                    let available_headings: Vec<String> =
                        crate::vault::evaluator::overlap::split_markdown_sections(
                            &skill.render_instructions(workspace_root),
                        )
                        .into_iter()
                        .map(|s| format!("`{}`", s.heading))
                        .take(20)
                        .collect();
                    return Err(ToolError::ExecutionFailed(format!(
                        "Section '{}' not found in skill '{}'. Available sections: {}",
                        section_q.trim(),
                        skill.name,
                        available_headings.join(", ")
                    ))
                    .into());
                }
            }

            let scope_str = match skill.scope {
                SkillScope::Project => "Project Workspace Local",
                SkillScope::Global => "Global User Config",
                SkillScope::Builtin => "Built-in Curated Core",
            };
            let status_str = if skill.is_active_in_project {
                "✅ Active in Project"
            } else {
                "⚪ Available in Vault (Not Active)"
            };

            let mut out = format!(
                "📖 **Skill `{}`** [{} | {}]\n*{}*\n\n• **Type**: `[{}] {}` ({})\n• **Domain / Category**: `{}` / `{}`\n",
                skill.name,
                scope_str,
                status_str,
                skill.description,
                skill.kind().badge(),
                skill.kind().as_str(),
                skill.kind().description(),
                skill.domain_family(),
                skill.category()
            );

            if !skill.frontmatter.aliases.is_empty() {
                out.push_str(&format!(
                    "• **Absorbed Aliases**: `{}`\n",
                    skill.frontmatter.aliases.join(", ")
                ));
            }

            if !skill.frontmatter.globs.is_empty() {
                out.push_str(&format!(
                    "• **Globs**: `{}`\n",
                    skill.frontmatter.globs.join(", ")
                ));
            }
            if !skill.frontmatter.triggers.is_empty() {
                out.push_str(&format!(
                    "• **Triggers**: `{}`\n",
                    skill.frontmatter.triggers.join(", ")
                ));
            }
            if !skill.frontmatter.allowed_tools.is_empty() {
                out.push_str(&format!(
                    "• **Allowed Tools**: `{}`\n",
                    skill.frontmatter.allowed_tools.join(", ")
                ));
            }
            if skill.frontmatter.context_mode() == crate::vault::models::SkillContextMode::Fork {
                let role = skill.frontmatter.agent.as_deref().unwrap_or("scout");
                out.push_str(&format!(
                    "• **Execution Context**: `fork` (delegate via `delegate_task(role=\"{}\", load_skills=[\"{}\"], task=\"...\")`)\n",
                    role, skill.name
                ));
            }
            if let Some(path) = &skill.path {
                out.push_str(&format!("• **File Path**: `{}`\n", path.display()));
            }
            let bundled = skill.discover_bundled_resources();
            if !bundled.is_empty() {
                out.push_str(&format!(
                    "• **Bundled Level-3 Resources**: `{}`\n",
                    bundled.join("`, `")
                ));
            }

            let full_override = args.get("full").and_then(|v| v.as_bool()).unwrap_or(false);
            let is_fork =
                skill.frontmatter.context_mode() == crate::vault::models::SkillContextMode::Fork;

            let rendered = skill.render_instructions(workspace_root);
            out.push_str("\n---\n\n");
            if is_fork && !full_override {
                let role = skill.frontmatter.agent.as_deref().unwrap_or("scout");
                let preview = crate::utils::strings::truncate_chars(rendered.trim(), 320);
                out.push_str(&format!(
                    "🔒 **Forked Subagent Execution Enforced (`context: fork`)**\n\
                     This skill is designed to execute inside an isolated `{role}` subagent so verbose checklists and intermediate outputs never pollute the coordinator context.\n\n\
                     **Executive Preview:**\n{preview}\n\n\
                     **Dispatch Contract (call now):**\n\
                     `delegate_task(role=\"{role}\", load_skills=[\"{name}\"], task=\"<your concrete audit/implementation objective>\")`\n\
                     *(Pass `full: true` to `vault_show` only if you explicitly need raw inline instructions.)*\n",
                    role = role,
                    preview = preview,
                    name = skill.name,
                ));
            } else {
                out.push_str(&rendered);
                out.push('\n');
            }

            Ok(out)
        })(),

        "vault_load" | "vault_skill_load" | "skill_load" => (|| {
            let name = require_str(args, "name", "vault_load")?;
            let skill = store
                .load_to_project(name)
                .map_err(|e| ToolError::ExecutionFailed(format!("Failed to load skill: {}", e)))?;
            let bundled = skill.discover_bundled_resources();
            let dest = skill
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| ".minicode/skills/".to_string());
            let mut out = format!(
                "✔ Successfully loaded skill `{}` into active project at `{}`.\n\
                 • **Category**: `{}` | **Description**: {}\n",
                skill.name,
                dest,
                skill.category(),
                skill.description
            );
            if !bundled.is_empty() {
                out.push_str(&format!(
                    "• **Bundled Level-3 Resources**: `{}` (inspect via `vault_show(name=\"{}\", file_path=\"...\")`)\n",
                    bundled.join("`, `"),
                    skill.name
                ));
            }
            let rendered = skill.render_instructions(workspace_root);
            let trimmed_body = rendered.trim();
            if skill.frontmatter.triggers.is_empty() && skill.frontmatter.globs.is_empty() {
                out.push_str(
                    "• ⚠ **Metadata Advisory**: This skill has neither `triggers` nor `globs`; consider adding them via `vault_update` for sharper automatic routing.\n",
                );
            }
            out.push_str("\n---\n\n");
            let inline_cap = crate::constants::VAULT_MAX_INLINE_SKILL_CHARS;
            if trimmed_body.len() > inline_cap {
                let cutoff = trimmed_body.floor_char_boundary(inline_cap);
                let approx_tokens = trimmed_body.len() / 4;
                out.push_str(trimmed_body[..cutoff].trim());
                out.push_str(&format!(
                    "\n\n> [Progressive Level-2 Cap: showing first {} chars of {} (~{} tokens). Inspect full manual on-demand via `vault_show(name=\"{}\", full=true)` or `read_file(\"{}\")`.]\n",
                    cutoff,
                    trimmed_body.len(),
                    approx_tokens,
                    skill.name,
                    dest
                ));
            } else {
                out.push_str(trimmed_body);
                out.push('\n');
            }
            Ok(out)
        })(),

        "vault_unload" => (|| {
            let name = require_str(args, "name", "vault_unload")?;
            store.unload_from_project(name).map_err(|e| {
                ToolError::ExecutionFailed(format!("Failed to unload skill: {}", e))
            })?;
            Ok(format!(
                "✔ Successfully unloaded skill `{}` from active project workspace.",
                name
            ))
        })(),

        "vault_create" => (|| {
            let name = require_str(args, "name", "vault_create")?;
            let description = require_str(args, "description", "vault_create")?;
            let instructions = require_str(args, "instructions", "vault_create")?;
            let triggers = opt_string_array(args, "triggers").unwrap_or_default();
            let globs = opt_string_array(args, "globs").unwrap_or_default();
            let always_apply = args
                .get("always_apply")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let after_tools = opt_string_array(args, "after_tools").unwrap_or_default();
            let when_repo_state = opt_string_array(args, "when_repo_state").unwrap_or_default();
            let allowed_tools = opt_string_array(args, "allowed_tools").unwrap_or_default();
            let requires_tools = opt_string_array(args, "requires_tools").unwrap_or_default();
            let fallback_for_tools =
                opt_string_array(args, "fallback_for_tools").unwrap_or_default();
            let category = opt_str(args, "category");
            let kind = opt_str(args, "kind");
            let context = opt_str(args, "context");
            let agent = opt_str(args, "agent");
            let target_scope = parse_target_scope(args);

            let fm = crate::vault::models::SkillFrontmatter {
                name: crate::vault::models::sanitize_skill_name(name),
                description: description.trim().to_string(),
                version: "1.0.0".to_string(),
                author: Some("minicode".to_string()),
                category: category.map(|c| c.trim().to_lowercase()),
                kind: kind.map(|k| k.trim().to_lowercase()),
                globs,
                triggers,
                always_apply,
                allowed_tools,
                after_tools,
                when_repo_state,
                requires_tools,
                fallback_for_tools,
                context: context.map(|c| c.trim().to_lowercase()),
                agent: agent.map(|a| a.trim().to_lowercase()),
                ..Default::default()
            };

            let skill = store
                .create_skill_from_frontmatter(target_scope, fm, instructions)
                .map_err(|e| {
                    ToolError::ExecutionFailed(format!("Failed to create skill: {}", e))
                })?;
            let path_str = skill
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let eval_feedback = format_inline_skill_eval_feedback(&store, &skill, workspace_root);
            Ok(format!(
                "✔ Successfully forged new skill `{}` [{:?}] at `{}` (triggers: `{}`).{}",
                skill.name,
                skill.scope,
                path_str,
                skill.frontmatter.triggers.join(", "),
                eval_feedback
            ))
        })(),

        "vault_update" => (|| {
            let name = require_str(args, "name", "vault_update")?;
            let instructions = opt_str(args, "instructions");
            let search_block = opt_str(args, "search_block");
            let replace_block = opt_str(args, "replace_block");
            let description = opt_str(args, "description");
            let category = opt_str(args, "category");
            let kind = opt_str(args, "kind");
            let triggers = opt_string_array(args, "triggers");
            let globs = opt_string_array(args, "globs");
            let always_apply = args.get("always_apply").and_then(|v| v.as_bool());
            let allowed_tools = opt_string_array(args, "allowed_tools");
            let after_tools = opt_string_array(args, "after_tools");
            let when_repo_state = opt_string_array(args, "when_repo_state");
            let requires_tools = opt_string_array(args, "requires_tools");
            let fallback_for_tools = opt_string_array(args, "fallback_for_tools");
            let context = opt_str(args, "context");
            let agent = opt_str(args, "agent");
            let resource_path = opt_str(args, "resource_path");
            let resource_content = opt_str(args, "resource_content");
            let delete_resource = args
                .get("delete_resource")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let target_scope = if opt_str(args, "scope").is_some() {
                parse_target_scope(args)
            } else {
                // Preserve Global scope when updating an existing Global skill without an explicit `scope`
                // override (instead of silently forking a duplicate copy into `.minicode/skills/`).
                match store.get_skill_unfiltered(name).map(|s| s.scope) {
                    Ok(SkillScope::Global) => SkillScope::Global,
                    _ => SkillScope::Project,
                }
            };

            let has_resource_op =
                resource_path.is_some() && (resource_content.is_some() || delete_resource);

            if instructions.is_none()
                && (search_block.is_none() || replace_block.is_none())
                && description.is_none()
                && category.is_none()
                && kind.is_none()
                && triggers.is_none()
                && globs.is_none()
                && always_apply.is_none()
                && allowed_tools.is_none()
                && after_tools.is_none()
                && when_repo_state.is_none()
                && requires_tools.is_none()
                && fallback_for_tools.is_none()
                && context.is_none()
                && agent.is_none()
                && !has_resource_op
            {
                return Err(ToolError::InvalidArguments {
                    name: "vault_update".to_string(),
                    reason: "Provide `instructions`, (`search_block` + `replace_block`), Level-3 `resource_path` operation, or metadata fields to update".to_string(),
                }
                .into());
            }

            let skill = store
                .patch_skill_with_spec(
                    target_scope,
                    name,
                    crate::vault::store::SkillPatchSpec {
                        new_instructions: instructions,
                        search_block,
                        replace_block,
                        description,
                        category,
                        kind,
                        triggers,
                        globs,
                        always_apply,
                        allowed_tools,
                        after_tools,
                        when_repo_state,
                        requires_tools,
                        fallback_for_tools,
                        context,
                        agent,
                        resource_path,
                        resource_content,
                        delete_resource,
                    },
                )
                .map_err(|e| {
                    ToolError::ExecutionFailed(format!("Failed to update skill: {}", e))
                })?;
            let eval_feedback = format_inline_skill_eval_feedback(&store, &skill, workspace_root);
            Ok(format!(
                "✔ Successfully updated skill `{}` in {:?} scope.{}",
                skill.name, skill.scope, eval_feedback
            ))
        })(),

        "vault_delete" => (|| {
            let name = require_str(args, "name", "vault_delete")?;
            let target_scope = parse_delete_scope(args, "vault_delete")?;

            store.delete_skill(target_scope, name).map_err(|e| {
                ToolError::ExecutionFailed(format!("Failed to delete skill: {}", e))
            })?;
            Ok(format!(
                "✔ Successfully deleted skill `{}` from {:?} vault.",
                name, target_scope
            ))
        })(),

        "vault_import_url" => {
            async {
                let url = require_str(args, "url", "vault_import_url")?;
                let name_override = opt_str(args, "name");
                let target_scope = parse_target_scope(args);

                let skill = store
                    .import_from_url(url, target_scope, name_override)
                    .await
                    .map_err(|e| {
                        ToolError::ExecutionFailed(format!("Failed to import skill from URL: {}", e))
                    })?;
                let path_str = skill
                    .path
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                Ok(format!(
                    "✔ Successfully imported skill `{}` from `{}` into {:?} vault at `{}`.",
                    skill.name, url, skill.scope, path_str
                ))
            }
            .await
        }

        "vault_bundle_list" => {
            let query = opt_query(args).unwrap_or("").to_lowercase();
            let cat_filter = opt_str(args, "category").map(str::trim).filter(|c| !c.is_empty());

            let mut bundles = store.list_all_bundles();
            if let Some(cat) = cat_filter {
                bundles.retain(|b| b.category.eq_ignore_ascii_case(cat));
            }
            if !query.is_empty() {
                bundles.retain(|b| b.matches_query(&query));
            }

            if bundles.is_empty() {
                Ok("📦 No skill bundles found matching criteria.".to_string())
            } else {
                let mut out = format!(
                    "📦 **MiniVault Skill Bundles** ({} available):\n\n",
                    bundles.len()
                );
                out.push_str("| Scope | Category | Bundle Name | Included Skills | Description |\n");
                out.push_str("| :--- | :--- | :--- | :--- | :--- |\n");

                for b in bundles {
                    let scope_badge = match b.scope {
                        SkillScope::Project => "`Project`",
                        SkillScope::Global => "`Global`",
                        SkillScope::Builtin => "`Built-in`",
                    };
                    let skills_summary = b.skills.join(", ");
                    out.push_str(&format!(
                        "| {} | `{}` | **`{}`** | `{}` | {} |\n",
                        scope_badge, b.category, b.name, skills_summary, b.description
                    ));
                }

                out.push_str("\n💡 Use `vault_bundle_load(name)` to install all constituent skills into this project.\n");
                Ok(out)
            }
        }

        "vault_bundle_load" => (|| {
            let name = require_str(args, "name", "vault_bundle_load")?;
            let (loaded, failed) = store
                .load_bundle_to_project(name)
                .map_err(|e| ToolError::ExecutionFailed(format!("Failed to load bundle: {}", e)))?;
            let mut msg = format!(
                "✔ Successfully loaded skill bundle `{}` into project!\n  • Installed skills ({}): {}\n",
                name,
                loaded.len(),
                loaded.join(", ")
            );
            if !failed.is_empty() {
                msg.push_str(&format!(
                    "  • Failed/skipped skills ({}): {}\n",
                    failed.len(),
                    failed.join(", ")
                ));
            }
            msg.push_str(
                "All active bundle skills are now automatically injected into orchestrator context.",
            );
            Ok(msg)
        })(),

        "vault_bundle_create" => (|| {
            let name = require_str(args, "name", "vault_bundle_create")?;
            let description = require_str(args, "description", "vault_bundle_create")?;
            let skills = opt_string_array(args, "skills")
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ToolError::invalid_args(
                        "vault_bundle_create",
                        "skills array must contain at least 1 skill",
                    )
                })?;
            let category = opt_str(args, "category").unwrap_or("general");
            let tags = opt_string_array(args, "tags").unwrap_or_default();
            let target_scope = parse_target_scope(args);

            let bundle = store
                .create_bundle(target_scope, name, description, category, skills, tags)
                .map_err(|e| {
                    ToolError::ExecutionFailed(format!("Failed to create bundle: {}", e))
                })?;
            let path_str = bundle
                .path
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            Ok(format!(
                "✔ Successfully created skill bundle `{}` [category: {}] with {} skills at `{}`.",
                bundle.name,
                bundle.category,
                bundle.skills.len(),
                path_str
            ))
        })(),

        "vault_ingest_source" => {
            async {
                let uri = require_str(args, "uri", "vault_ingest_source")?;
                let title = opt_str(args, "title");
                let instructions = opt_str(args, "instructions");
                let target_scope = parse_target_scope(args);

                let (source, skill) = store
                    .ingest_source(uri, title, target_scope, instructions)
                    .await
                    .map_err(|e| {
                        ToolError::ExecutionFailed(format!("Failed to ingest source: {}", e))
                    })?;
                let mut msg = format!(
                    "✔ Successfully ingested external source `{}` as [{}] `{}`!\n  • Registered in: `sources.json` (ID: `{}`)\n",
                    source.uri,
                    source.kind.badge(),
                    source.title,
                    source.id
                );
                if let Some(s) = skill {
                    let path_display = s
                        .path
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| s.name.clone());
                    msg.push_str(&format!(
                        "  • Synthesized Vault [Doc]: `{}` [{:?}] at `{}`\n",
                        s.name, s.scope, path_display
                    ));
                }
                Ok(msg)
            }
            .await
        }

        "vault_gotchas_list" => {
            let query = opt_query(args).unwrap_or("");
            let gotchas = store.find_relevant_gotchas(query);

            if gotchas.is_empty() {
                Ok(format!(
                    "ℹ No universal gotchas found matching query '{}'. As compiler checks and auto-heal barriers succeed, hard-won fixes are automatically recorded here.",
                    query
                ))
            } else {
                let mut out = format!(
                    "💡 **Universal Machine Gotchas & Compiler Traps** ({} found matching '{}'):\n\n",
                    gotchas.len(),
                    query
                );
                for g in gotchas {
                    out.push_str(&format!(
                        "• **[{}]** Trap: `{}` (Encountered {}x)\n  - **Avoid:** {}\n  - **Fix:** {}\n\n",
                        g.context_scope, g.trigger, g.occurrence_count, g.failed_attempt, g.verified_fix
                    ));
                }
                Ok(out)
            }
        }

        "vault_gotcha_add" => (|| {
            let trigger = require_str(args, "trigger", "vault_gotcha_add")?;
            let context_scope = require_str(args, "context_scope", "vault_gotcha_add")?;
            let failed_attempt = require_str(args, "failed_attempt", "vault_gotcha_add")?;
            let verified_fix = require_str(args, "verified_fix", "vault_gotcha_add")?;

            let gotcha = crate::vault::models::GlobalGotcha {
                id: format!("gotcha-{}", uuid::Uuid::new_v4().simple()),
                trigger: trigger.to_string(),
                context_scope: context_scope.to_string(),
                failed_attempt: failed_attempt.to_string(),
                verified_fix: verified_fix.to_string(),
                created_at: chrono::Utc::now().to_rfc3339(),
                occurrence_count: 1,
                ..Default::default()
            };
            store.add_or_update_global_gotcha(gotcha).map_err(|e| {
                ToolError::ExecutionFailed(format!("Failed to record gotcha: {}", e))
            })?;
            Ok(format!(
                "✔ Recorded universal gotcha `[{}] {}` into Universal Vault.",
                context_scope, trigger
            ))
        })(),

        "vault_scan" | "skillspector_scan" | "vault_skill_scan" => {
            async {
                let target = get_str_with_aliases(args, &["target", "name", "path", "url"])
                    .ok_or_else(|| ToolError::InvalidArguments {
                        name: "vault_scan".to_string(),
                        reason: "Missing required argument 'target' (skill name, path, .zip, or URL)"
                            .to_string(),
                    })?;
                let format = opt_str(args, "format").unwrap_or("markdown");
                let use_baseline = opt_bool(args, "use_baseline", true);
                let check_osv = opt_bool(args, "check_osv", true);
                let use_llm = opt_bool(args, "use_llm", false);

                if let Some(fps) = opt_string_array(args, "suppress_fingerprints") {
                    if !fps.is_empty() {
                        let mut base =
                            crate::vault::skillspector::SkillSpectorBaseline::load_for_workspace(
                                workspace_root,
                            );
                        for fp in fps {
                            base.suppressed_fingerprints.insert(fp);
                        }
                        let _ = base.save_for_workspace(workspace_root);
                    }
                }

                let report = crate::vault::skillspector::SkillSpectorEngine::scan_target_async(
                    workspace_root,
                    target,
                    crate::vault::skillspector::ScanTargetOptions {
                        use_baseline,
                        check_osv,
                        use_llm,
                    },
                )
                .await
                .map_err(ToolError::ExecutionFailed)?;

                let formatted = match format.to_ascii_lowercase().as_str() {
                    "json" => report.to_json(),
                    "sarif" => report.to_sarif(),
                    _ => report.to_markdown(),
                };
                Ok(formatted)
            }
            .await
        }

        "vault_eval" | "skill_eval" | "skillevaluator" => {
            async {
                let eval_all = opt_bool(args, "all", false);
                let run_assurance = opt_bool(args, "assurance", false);
                let run_assurance_live = opt_bool(args, "assurance_live", false);
                let min_score_gate = args
                    .get("min_score")
                    .and_then(|v| v.as_f64())
                    .map(|v| v.clamp(0.0, 1.0));
                let format = opt_str(args, "format").unwrap_or("markdown");
                let run_live = opt_bool(args, "live", false);
                let synthesize_evals = opt_bool(args, "synthesize", false);
                let run_rubric = opt_bool(args, "rubric", false);
                let trials = args
                    .get("k")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize)
                    .unwrap_or(1)
                    .clamp(1, 5);

                if run_assurance || run_assurance_live {
                    let report = if run_assurance_live {
                        crate::agent::assurance::AssuranceEngine::audit_workspace_live(
                            workspace_root,
                            trials.max(2),
                            min_score_gate,
                        )
                        .await
                    } else {
                        crate::agent::assurance::AssuranceEngine::audit_workspace(
                            workspace_root,
                            min_score_gate,
                        )
                    };
                    return Ok(if format.eq_ignore_ascii_case("json") {
                        report.to_json()
                    } else if format.eq_ignore_ascii_case("sarif") {
                        report.to_sarif()
                    } else {
                        report.to_markdown()
                    });
                }

                if eval_all {
                    let reports = crate::vault::evaluator::SkillEvaluatorEngine::evaluate_all_project_skills(
                        workspace_root,
                    );
                    if format.eq_ignore_ascii_case("json") {
                        return Ok(serde_json::to_string_pretty(&reports)
                            .unwrap_or_else(|_| "[]".to_string()));
                    }
                    if reports.is_empty() {
                        return Ok("ℹ No project-scoped skills found in workspace to evaluate.".to_string());
                    }
                    let mut out = format!(
                        "📊 **SkillEvaluator Workspace Audit** ({} project skill(s)):\n\n\
                         | Skill | Security | Quality | Hygiene | Tokens | Max Overlap | Redundancy | Routing F1 | Status |\n\
                         | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |\n",
                        reports.len()
                    );
                    for r in &reports {
                        let hyg = r.tier1_quality.hygiene_findings.len();
                        out.push_str(&format!(
                            "| **`{}`** | `{}` ({}/100) | **`{}/100`** ({}) | `{}` | `~{}` | `{:.2}` | `{:.2}` | `{:.2}` | {} |\n",
                            r.skill_name,
                            r.security.recommendation,
                            r.security.risk_score,
                            r.tier1_quality.quality_score,
                            r.tier1_quality.grade,
                            hyg,
                            r.tier1_quality.estimated_tokens,
                            r.tier2_overlap.max_inter_skill_overlap,
                            r.tier2_overlap.max_intra_section_redundancy,
                            r.tier2_overlap.routing.f1,
                            if r.overall_pass { "✅ PASS" } else { "⚠️ REVIEW" }
                        ));
                    }
                    let clusters = crate::vault::compiler::SkillCompiler::detect_overlap_clusters(
                        &store.list_all_skills(),
                        0.50,
                    );
                    if !clusters.is_empty() {
                        out.push_str(&format!(
                            "\n### 🔗 Detected Overlapping Skill Clusters ({} cluster(s) at cosine ≥ 0.50)\n",
                            clusters.len()
                        ));
                        for cl in clusters.iter().take(8) {
                            out.push_str(&format!(
                                "- **[{}]** canonical: `{}` · members ({}): {} (max cosine `{:.2}`)\n",
                                cl.domain,
                                cl.canonical_representative,
                                cl.members.len(),
                                cl.members.join(", "),
                                cl.max_pairwise_cosine
                            ));
                        }
                    }
                    let degraded_secs =
                        crate::vault::compiler::SectionUtilityStore::load(workspace_root)
                            .degraded_sections();
                    if !degraded_secs.is_empty() {
                        out.push_str("\n### ⚠️ ACE Degraded Skill Sections (Utility < 0.40)\n");
                        for (sec_key, util) in degraded_secs.iter().take(8) {
                            out.push_str(&format!("- `{}` (posterior `{:.2}`)\n", sec_key, util));
                        }
                    }
                    return Ok(out);
                }

                let target = get_str_with_aliases(args, &["target", "name", "path"])
                    .ok_or_else(|| ToolError::InvalidArguments {
                        name: "vault_eval".to_string(),
                        reason: "Provide 'target' (skill name or path) or set all=true".to_string(),
                    })?;

                let report = crate::vault::evaluator::SkillEvaluatorEngine::evaluate_target_async(
                    workspace_root,
                    target,
                    crate::vault::evaluator::EvalOptions {
                        run_live,
                        trials_per_task: trials,
                        synthesize_evals,
                        run_rubric,
                    },
                )
                .await
                .map_err(ToolError::ExecutionFailed)?;

                Ok(if format.eq_ignore_ascii_case("json") {
                    report.to_json()
                } else if format.eq_ignore_ascii_case("sarif") {
                    report.to_sarif()
                } else {
                    report.to_markdown()
                })
            }
            .await
        }

        "vault_sleep" | "skillopt_sleep" | "vault_optimize" => {
            async {
                let action = opt_str(args, "action").unwrap_or("run").to_ascii_lowercase();
                let target = get_str_with_aliases(args, &["target", "name"]);
                let format = opt_str(args, "format").unwrap_or("markdown");

                match action.as_str() {
                    "list" => {
                        let staged =
                            crate::vault::optimizer::sleep::list_staged_updates(workspace_root);
                        if format.eq_ignore_ascii_case("json") {
                            return Ok(serde_json::to_string_pretty(&staged)
                                .unwrap_or_else(|_| "[]".to_string()));
                        }
                        if staged.is_empty() {
                            return Ok("ℹ No pending staged SkillOpt updates in `.minicode/vault/staged_updates/`.".to_string());
                        }
                        let mut out = format!(
                            "🌙 **Pending Staged SkillOpt Updates** ({}):\n\n",
                            staged.len()
                        );
                        for u in &staged {
                            out.push_str(&format!(
                                "- **`{}`** ({} ops | Quality `{}`→`{}` | Redundancy `{:.2}`→`{:.2}`) — {}\n",
                                u.skill_name,
                                u.ops_applied,
                                u.quality_before,
                                u.quality_after,
                                u.redundancy_before,
                                u.redundancy_after,
                                u.rationale
                            ));
                        }
                        out.push_str("\n💡 Call `vault_sleep(action=\"accept\")` or `minicode skill sleep --accept` to promote.\n");
                        Ok(out)
                    }
                    "accept" => {
                        let applied = crate::vault::optimizer::sleep::accept_staged_updates(
                            workspace_root,
                            target,
                        )
                        .map_err(ToolError::ExecutionFailed)?;
                        if applied.is_empty() {
                            Ok("ℹ No matching staged updates found to accept.".to_string())
                        } else {
                            Ok(format!(
                                "✔ Promoted {} staged SkillOpt update(s) with `best_skill.md` rollback snapshots: `{}`.",
                                applied.len(),
                                applied.join("`, `")
                            ))
                        }
                    }
                    "rollback" => {
                        let skill_name = target.ok_or_else(|| ToolError::InvalidArguments {
                            name: "vault_sleep".to_string(),
                            reason: "action='rollback' requires 'target' skill name".to_string(),
                        })?;
                        crate::vault::optimizer::rollback_skill_to_best(
                            workspace_root,
                            skill_name,
                            "Manual rollback requested via vault_sleep",
                        )
                        .map_err(|e| ToolError::ExecutionFailed(e).into())
                    }
                    "rejected" => {
                        let buf =
                            crate::vault::optimizer::RejectedEditBuffer::load(workspace_root);
                        if format.eq_ignore_ascii_case("json") {
                            return Ok(serde_json::to_string_pretty(&buf)
                                .unwrap_or_else(|_| "{}".to_string()));
                        }
                        if buf.entries.is_empty() {
                            return Ok("ℹ Rejected-Edit Buffer is empty.".to_string());
                        }
                        let mut out = format!(
                            "🛑 **SkillOpt Rejected-Edit Buffer** ({} record(s)):\n\n",
                            buf.entries.len()
                        );
                        for r in buf.entries.iter().rev().take(15) {
                            out.push_str(&format!(
                                "- **`{}`** (`{}`) — `{}` (Quality `{}→{}`) — *{}*\n",
                                r.skill_name,
                                r.patch_fingerprint,
                                r.edit_summary,
                                r.quality_before,
                                r.quality_after,
                                r.reason
                            ));
                        }
                        Ok(out)
                    }
                    _ => {
                        let apply = opt_bool(args, "apply", false);
                        let use_llm = opt_bool(args, "use_llm", false);
                        let report = crate::vault::optimizer::sleep::run_sleep_cycle(
                            workspace_root,
                            crate::vault::optimizer::sleep::SleepOptions {
                                apply,
                                use_llm,
                                ..Default::default()
                            },
                        )
                        .await;
                        Ok(if format.eq_ignore_ascii_case("json") {
                            report.to_json()
                        } else {
                            report.to_markdown()
                        })
                    }
                }
            }
            .await
        }

        "vault_seek" | "skill_seek" | "skill_seeker" => {
            let action = opt_str(args, "action").unwrap_or("scan").to_ascii_lowercase();
            let apply = opt_bool(args, "apply", false);
            let want_json = opt_str(args, "format")
                .unwrap_or("markdown")
                .eq_ignore_ascii_case("json");
            let ws = workspace_root.to_path_buf();

            match tokio::task::spawn_blocking(move || -> std::result::Result<String, String> {
                match action.as_str() {
                    "conflicts" => {
                        let report =
                            crate::vault::seeker::conflicts::DocsCodeConflictDetector::scan(&ws, None);
                        Ok(match want_json {
                            true => serde_json::to_string_pretty(&report)
                                .unwrap_or_else(|_| "{}".to_string()),
                            false => report.format_markdown(),
                        })
                    }
                    "drift" => {
                        let drift = crate::vault::seeker::SkillSeeker::detect_manifest_drift(&ws);
                        Ok(match (want_json, drift) {
                            (true, d) => serde_json::to_string_pretty(&d)
                                .unwrap_or_else(|_| "null".to_string()),
                            (false, None) => "✔ No workspace manifest drift detected relative to the last Skill Seeker snapshot.".to_string(),
                            (false, Some(d)) => format!(
                                "⚠ **Workspace Manifest Drift Detected** (`{:016x}` → `{:016x}`)\n• **Added stack tokens:** `{}`\n• **Removed stack tokens:** `{}`\n💡 Run `vault_seek(action=\"scan\", apply=true)` to regenerate codebase skills and archive obsolete framework packs.",
                                d.previous_fingerprint,
                                d.current_fingerprint,
                                if d.added_tokens.is_empty() { "none".to_string() } else { d.added_tokens.join("`, `") },
                                if d.removed_tokens.is_empty() { "none".to_string() } else { d.removed_tokens.join("`, `") }
                            ),
                        })
                    }
                    "common_ground" => {
                        let report = match apply {
                            true => crate::context::common_ground::CommonGroundEngine::sync_to_disk(
                                &ws,
                            )
                            .unwrap_or_else(|| {
                                crate::context::common_ground::CommonGroundEngine::analyze(&ws)
                            }),
                            false => {
                                crate::context::common_ground::CommonGroundEngine::analyze(&ws)
                            }
                        };
                        Ok(match want_json {
                            true => serde_json::to_string_pretty(&report)
                                .unwrap_or_else(|_| "{}".to_string()),
                            false => {
                                crate::context::common_ground::CommonGroundEngine::render_markdown(
                                    &report,
                                )
                            }
                        })
                    }
                    _ => {
                        let report = crate::vault::seeker::SkillSeeker::seek(&ws, apply)?;
                        Ok(match want_json {
                            true => serde_json::to_string_pretty(&report)
                                .unwrap_or_else(|_| "{}".to_string()),
                            false => report.format_markdown(),
                        })
                    }
                }
            })
            .await
            {
                Ok(Ok(s)) => Ok(s),
                Ok(Err(e)) => Err(ToolError::ExecutionFailed(e).into()),
                Err(e) => Err(ToolError::ExecutionFailed(format!("vault_seek task join error: {e}")).into()),
            }
        }

        "vault_export" | "skill_export" => {
            let target = opt_str(args, "target").unwrap_or("all").to_string();
            let skill_name = opt_str(args, "skill_name").map(str::to_string);
            let output_dir = opt_str(args, "output_dir").map(std::path::PathBuf::from);
            let want_json = opt_str(args, "format")
                .unwrap_or("markdown")
                .eq_ignore_ascii_case("json");
            let ws = workspace_root.to_path_buf();

            match tokio::task::spawn_blocking(move || -> std::result::Result<String, String> {
                let report = crate::vault::seeker::export::export_skills(
                    &ws,
                    &target,
                    skill_name.as_deref(),
                    output_dir.as_deref(),
                )?;
                Ok(match want_json {
                    true => serde_json::to_string_pretty(&report)
                        .unwrap_or_else(|_| "{}".to_string()),
                    false => report.format_markdown(),
                })
            })
            .await
            {
                Ok(Ok(s)) => Ok(s),
                Ok(Err(e)) => Err(ToolError::ExecutionFailed(e).into()),
                Err(e) => Err(ToolError::ExecutionFailed(format!("vault_export task join error: {e}")).into()),
            }
        }

        _ => return None,
    };

    Some(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_vault_tools_search_and_crud() {
        let dir = tempdir().unwrap();
        let ws = dir.path();

        // 1. Test search
        let res = dispatch("vault_search", &json!({ "query": "tailwind" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(res.contains("tailwind-v4"));
        assert!(res.contains("[Doc]"));

        // 1b. Test search filtered by kind="reference"
        let ref_res = dispatch("vault_search", &json!({ "kind": "reference" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(ref_res.contains("**`react`**"));
        assert!(ref_res.contains("**`tailwind-v4`**"));
        assert!(!ref_res.contains("**`tdd-workflow`**"));

        // 1c. Test search filtered by kind="workflow"
        let wf_res = dispatch("vault_search", &json!({ "kind": "workflow" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(wf_res.contains("**`tdd-workflow`**"));
        assert!(wf_res.contains("**`security-audit`**"));
        assert!(!wf_res.contains("**`react`**"));

        // 2. Test show
        let show_res = dispatch("vault_show", &json!({ "name": "tailwind-v4" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(show_res.contains("Tailwind CSS v4 Guidelines"));
        assert!(show_res.contains("[Doc]"));
        assert!(show_res.contains("Technical Reference Guide"));

        // 3. Test load to project
        let load_res = dispatch("vault_load", &json!({ "name": "tailwind-v4" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(load_res.contains("Successfully loaded skill `tailwind-v4`"));

        // 4. Test create custom skill with kind="workflow"
        let create_res = dispatch(
            "vault_create",
            &json!({
                "name": "micro-services",
                "description": "Microservice resilience patterns",
                "kind": "workflow",
                "instructions": "Use circuit breakers and retry policies.",
                "triggers": ["microservice", "resilience"],
                "scope": "project"
            }),
            ws,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(create_res.contains("micro-services"));

        // 5. Test unload from project
        let unload_res = dispatch("vault_unload", &json!({ "name": "micro-services" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(unload_res.contains("Successfully unloaded"));

        // 6. Test bundle list
        let bundle_list_res = dispatch("vault_bundle_list", &json!({}), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(bundle_list_res.contains("fullstack-nextjs"));
        assert!(bundle_list_res.contains("rust-systems"));

        // 7. Test bundle load
        let bundle_load_res = dispatch(
            "vault_bundle_load",
            &json!({ "name": "fullstack-nextjs" }),
            ws,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(bundle_load_res.contains("Successfully loaded skill bundle `fullstack-nextjs`"));
        assert!(bundle_load_res.contains("react"));
        assert!(bundle_load_res.contains("nextjs"));

        // 8. Test vault_ingest_source (local repo)
        let fake_repo = ws.join("sample-pkg");
        let _ = std::fs::create_dir_all(&fake_repo);
        let _ = std::fs::write(
            fake_repo.join("README.md"),
            "# Sample Package\n\nFast async queue.",
        );
        let ingest_res = dispatch(
            "vault_ingest_source",
            &json!({
                "uri": fake_repo.to_string_lossy(),
                "title": "sample-pkg",
                "scope": "project"
            }),
            ws,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(ingest_res.contains("sample-pkg"));
        assert!(ingest_res.contains("sources.json"));

        // 9. Test vault_gotchas_list
        let gotchas_res = dispatch("vault_gotchas_list", &json!({ "query": "" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(
            gotchas_res.contains("Universal Machine Gotchas")
                || gotchas_res.contains("No universal gotchas found")
        );

        // 10. Test vault_scan (Markdown & SARIF formats)
        let scan_md = dispatch("vault_scan", &json!({ "target": "skillspector" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(scan_md.contains("SkillSpector Security Audit: `skillspector`"));
        assert!(scan_md.contains("SAFE TO INSTALL"));

        let scan_sarif = dispatch(
            "vault_scan",
            &json!({ "target": "design-md", "format": "sarif" }),
            ws,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(scan_sarif.contains("\"version\": \"2.1.0\""));
        assert!(scan_sarif.contains("\"safeToInstall\": true"));
    }

    #[tokio::test]
    async fn test_vault_seek_and_export_dispatch() {
        let dir = tempdir().unwrap();
        let ws = dir.path();
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(
            ws.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n[dependencies]\nthiserror = \"2\"\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("src/engine.rs"),
            "pub struct OrderBuilder;\npub fn create_order() -> OrderBuilder { OrderBuilder }\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("README.md"),
            "See `src/missing_module.rs` for legacy logic.\n",
        )
        .unwrap();

        let cg_res = dispatch(
            "vault_seek",
            &json!({ "action": "common_ground", "apply": true }),
            ws,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(cg_res.contains("Common Ground"));
        assert!(ws.join(".minicode/common_ground.md").is_file());

        let conflict_res = dispatch("vault_seek", &json!({ "action": "conflicts" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(conflict_res.contains("src/missing_module.rs"));

        let seek_res = dispatch(
            "vault_seek",
            &json!({ "action": "scan", "apply": true }),
            ws,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(seek_res.contains("Skill Seeker Three-Stream Synthesis"));

        let export_res = dispatch("vault_export", &json!({ "target": "claude" }), ws)
            .await
            .unwrap()
            .unwrap();
        assert!(export_res.contains("Cross-Agent Skill Export Complete"));
    }
}
