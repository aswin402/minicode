//! Domain models, scopes, and frontmatter representation for MiniVault.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("Skill '{0}' not found in vault")]
    NotFound(String),

    #[error("Skill '{0}' already exists in target scope")]
    AlreadyExists(String),

    #[error("File operation failed for '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("Network download failed for '{url}': {reason}")]
    Network { url: String, reason: String },

    #[error("Invalid skill definition: {0}")]
    InvalidSkill(String),

    #[error("Invalid frontmatter in '{path}': {reason}")]
    Frontmatter { path: String, reason: String },

    #[error(
        "SkillSpector security gate rejected skill '{skill}' (risk_score: {score}/100, recommendation: {recommendation}): {summary}"
    )]
    SecurityGateRejected {
        skill: String,
        score: u8,
        recommendation: String,
        summary: String,
    },
}

pub type Result<T> = std::result::Result<T, VaultError>;

/// Storage scope of a skill in the vault hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillScope {
    /// Embedded core skill compiled directly into the binary
    Builtin,
    /// User-level skill stored in ~/.config/minicode/vault/skills/
    Global,
    /// Repository-level skill stored in .minicode/skills/ or minikit_docs/skills/
    Project,
}

impl SkillScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            SkillScope::Builtin => "builtin",
            SkillScope::Global => "global",
            SkillScope::Project => "project",
        }
    }
}

/// Functional classification of an entry in MiniVault.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillKind {
    /// Technical Reference Guide (framework/library documentation, API cheatsheet, package gotchas)
    /// Example: `react`, `vite`, `tailwind-v4`, `postgres`, `docker`, `express`, `prisma`, `mongodb`
    Reference,
    /// Behavioral / Operational Skill (methodology, protocols, decision-making, quality gates)
    /// Example: `tdd-workflow`, `systematic-debugging`, `security-audit`, `frontend-design`, `ui-ux-pro-max`
    Workflow,
    /// Runtime & Stack Workflow Guide (ecosystem conventions, build safety, script rules)
    /// Example: `rust-tokio`, `bun-workflow`, `flutter-workflow`
    Runtime,
    /// Core Project Invariant / System Contract
    /// Example: `coreidea`, `prd`, `architecture`, `spec`, `todo`
    Core,
}

impl SkillKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SkillKind::Reference => "reference",
            SkillKind::Workflow => "workflow",
            SkillKind::Runtime => "runtime",
            SkillKind::Core => "core",
        }
    }

    pub fn badge(&self) -> &'static str {
        match self {
            SkillKind::Reference => "Doc",
            SkillKind::Workflow => "Skill",
            SkillKind::Runtime => "Runtime",
            SkillKind::Core => "Core",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            SkillKind::Reference => "Technical Reference Guide (Cheatsheet / Invariants)",
            SkillKind::Workflow => "Behavioral Skill (Operational Methodology)",
            SkillKind::Runtime => "Runtime & Stack Workflow (Architecture Conventions)",
            SkillKind::Core => "Core Project Invariant (Authoritative Specification)",
        }
    }
}

impl std::fmt::Display for SkillKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for SkillKind {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.to_ascii_lowercase().trim() {
            "reference" | "ref" | "doc" | "docs" | "guide" | "package" | "packages"
            | "cheatsheet" | "packagedoc" => Ok(Self::Reference),
            "workflow" | "skill" | "behavior" | "methodology" | "protocol" => Ok(Self::Workflow),
            "runtime" | "stack" | "toolchain" | "architecture" => Ok(Self::Runtime),
            "core" | "spec" | "contract" | "invariants" => Ok(Self::Core),
            other => Err(format!(
                "Invalid skill kind '{}'. Valid kinds: 'reference', 'workflow', 'runtime', 'core'",
                other
            )),
        }
    }
}

/// Classification of an external learned source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// Web documentation, official guide, or cheatsheet URL (e.g. docs.rs, nextjs.org)
    WebDoc,
    /// Reference repository or local template directory
    RepoTemplate,
    /// Software package, library, or crate documentation
    PackageGuide,
    /// MCP tool, server integration, or CLI assistant
    McpTool,
}

impl SourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::WebDoc => "web_doc",
            Self::RepoTemplate => "repo_template",
            Self::PackageGuide => "package_guide",
            Self::McpTool => "mcp_tool",
        }
    }

    pub fn badge(&self) -> &'static str {
        match self {
            Self::WebDoc => "WebDoc",
            Self::RepoTemplate => "Repo",
            Self::PackageGuide => "Pkg",
            Self::McpTool => "MCP",
        }
    }
}

/// An ingested and bookmarked external knowledge source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LearnedSource {
    pub id: String,
    pub uri: String,
    pub title: String,
    pub kind: SourceKind,
    pub summary: String,
    pub tags: Vec<String>,
    pub extracted_skill_or_doc: Option<String>,
    pub created_at: String,
    pub last_referenced: String,
}

fn matches_text_or_tokens(q: &str, fields: &[&str], tags: &[String]) -> bool {
    let q_lower = q.to_lowercase();
    let lower_fields: Vec<String> = fields.iter().map(|f| f.to_lowercase()).collect();
    let lower_tags: Vec<String> = tags.iter().map(|t| t.to_lowercase()).collect();

    if lower_fields.iter().any(|f| f.contains(&q_lower))
        || lower_tags.iter().any(|t| t.contains(&q_lower))
    {
        return true;
    }

    q_lower
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .map(str::trim)
        .filter(|t| t.len() >= 3)
        .any(|token| {
            lower_fields.iter().any(|f| f.contains(token))
                || lower_tags.iter().any(|t| t.contains(token))
        })
}

impl LearnedSource {
    pub fn matches_query(&self, q: &str) -> bool {
        matches_text_or_tokens(q, &[&self.uri, &self.title, &self.summary], &self.tags)
    }
}

fn default_one_usize() -> usize {
    1
}

/// A project-scoped or cross-project promoted learned instinct / technical trap with
/// Beta-Bernoulli confidence scoring, contradiction demotion, temporal decay, and multi-repo graduation.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GlobalGotcha {
    pub id: String,
    pub trigger: String,
    pub context_scope: String,
    pub failed_attempt: String,
    pub verified_fix: String,
    pub created_at: String,
    pub occurrence_count: usize,
    /// Verified successful confirmations reinforcing this instinct.
    #[serde(default = "default_one_usize")]
    pub confirmation_count: usize,
    /// Verification failures observed while this instinct was active in scope (drives self-demotion).
    #[serde(default)]
    pub contradiction_count: usize,
    /// Privacy-preserving 64-bit FNV-1a repository fingerprints where this instinct was verified.
    #[serde(default)]
    pub origin_repos: Vec<String>,
    /// True once proven across `>= 2` distinct repositories at high Bayesian confidence (or legacy global).
    #[serde(default)]
    pub promoted_global: bool,
    /// Unix epoch seconds when this instinct was last confirmed/reinforced.
    #[serde(default)]
    pub last_reinforced_epoch_secs: u64,
}

impl GlobalGotcha {
    /// Minimum posterior confidence required to stay active in prompt retrieval.
    pub const MIN_ACTIVE_CONFIDENCE: f64 = 0.35;
    /// Minimum posterior confidence required alongside multi-repo evidence (`>= 2` repos) for global promotion.
    pub const GLOBAL_PROMOTION_CONFIDENCE: f64 = 0.70;
    /// Distinct verified repositories required before auto-promoting an instinct globally.
    pub const GLOBAL_PROMOTION_MIN_REPOS: usize = 2;

    pub fn matches_query(&self, q: &str) -> bool {
        matches_text_or_tokens(
            q,
            &[
                &self.trigger,
                &self.context_scope,
                &self.failed_attempt,
                &self.verified_fix,
            ],
            &[],
        )
    }

    /// Computes continuous Beta-Bernoulli posterior confidence in `(0.0, 1.0)` modulated by
    /// stability-scaled exponential decay:
    /// `posterior = (2 + successes) / (3 + successes + 2 * contradictions)`
    #[must_use]
    pub fn bayesian_confidence(&self, now_epoch_secs: u64) -> f64 {
        let successes = self.confirmation_count.max(self.occurrence_count).max(1) as f64;
        let contradictions = self.contradiction_count as f64;
        let posterior = (2.0 + successes) / (3.0 + successes + 2.0 * contradictions);

        let decay = if self.last_reinforced_epoch_secs == 0
            || now_epoch_secs <= self.last_reinforced_epoch_secs
        {
            1.0
        } else {
            let elapsed_secs = (now_epoch_secs - self.last_reinforced_epoch_secs) as f64;
            let base_half_life_secs = 30.0 * 86_400.0; // 30 days
            let stability = 1.0 + 0.5 * (1.0 + successes).ln();
            let effective_half_life = base_half_life_secs * stability;
            let floor = if self.promoted_global { 0.55 } else { 0.25 };
            (-std::f64::consts::LN_2 * (elapsed_secs / effective_half_life))
                .exp()
                .clamp(floor, 1.0)
        };

        (posterior * decay).clamp(0.05, 0.99)
    }

    /// Returns `true` when this instinct has been corroborated across `>= 2` distinct repos
    /// and maintains high Bayesian confidence (`>= 0.70`).
    #[must_use]
    pub fn is_eligible_for_global_promotion(&self, now_epoch_secs: u64) -> bool {
        self.origin_repos.len() >= Self::GLOBAL_PROMOTION_MIN_REPOS
            && self.bayesian_confidence(now_epoch_secs) >= Self::GLOBAL_PROMOTION_CONFIDENCE
    }

    /// Returns `true` when this instinct should be active for `current_repo_fp` at `now_epoch_secs`:
    /// blocks contradicted/decayed instincts (`< 0.35`) and blocks foreign unpromoted repo instincts.
    #[must_use]
    pub fn is_active_for_repo(&self, current_repo_fp: Option<&str>, now_epoch_secs: u64) -> bool {
        if self.bayesian_confidence(now_epoch_secs) < Self::MIN_ACTIVE_CONFIDENCE {
            return false;
        }
        if self.promoted_global || self.origin_repos.is_empty() {
            return true;
        }
        match current_repo_fp {
            Some(fp) => self.origin_repos.iter().any(|r| r == fp),
            None => true,
        }
    }

    pub fn format_prompt_block(&self) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let conf_pct = (self.bayesian_confidence(now) * 100.0).round() as u32;
        let scope_tier = if self.promoted_global || self.origin_repos.is_empty() {
            "global"
        } else {
            "project"
        };
        format!(
            "• [{} · {} · {}% conf] Trap: {}\n    Avoid: {}\n    Fix:   {}",
            self.context_scope,
            scope_tier,
            conf_pct,
            self.trigger,
            self.failed_attempt,
            self.verified_fix
        )
    }
}

/// Empirical session usage and verification outcome telemetry for a skill
/// (persisted in `.minicode/vault/skill_telemetry.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillOutcomeStats {
    #[serde(default)]
    pub activations: u64,
    #[serde(default)]
    pub verify_first_pass: u64,
    #[serde(default)]
    pub verify_after_heal: u64,
    #[serde(default)]
    pub verify_failures: u64,
    #[serde(default)]
    pub last_used_unix_secs: u64,
    /// Number of times this skill has been refined/patched via `vault_update`.
    #[serde(default)]
    pub patches_applied: u64,
}

impl SkillOutcomeStats {
    /// Total verification outcomes recorded for this skill.
    #[must_use]
    pub const fn total_verifications(&self) -> u64 {
        self.verify_first_pass
            .saturating_add(self.verify_after_heal)
            .saturating_add(self.verify_failures)
    }

    /// Bayesian `Beta(2, 1)` smoothed verification pass rate in `[0.0, 1.0]`.
    #[must_use]
    pub fn smoothed_pass_rate(&self) -> f64 {
        let total = self.total_verifications();
        if total == 0 {
            return 2.0 / 3.0;
        }
        let weighted_success =
            (self.verify_first_pass as f64) + 0.5 * (self.verify_after_heal as f64) + 2.0;
        weighted_success / ((total as f64) + 3.0)
    }

    /// Returns `true` when empirical telemetry indicates this skill's instructions may be
    /// outdated or counterproductive, evaluated via a single Laplace `Beta(1, 1)` posterior
    /// pass-rate threshold (`< 0.45` with at least 2 recorded verification outcomes).
    #[must_use]
    pub fn is_degraded(&self) -> bool {
        let total = self.total_verifications();
        if total < 2 {
            return false;
        }
        let posterior_mean =
            ((self.verify_first_pass as f64) + 0.5 * (self.verify_after_heal as f64) + 1.0)
                / ((total as f64) + 2.0);
        posterior_mean < 0.45
    }

    /// Resets degraded failure/heal counters after the skill has been patched via `vault_update`,
    /// giving the refined instructions a clean empirical slate while keeping activation history.
    pub fn reset_after_patch(&mut self, now_unix_secs: u64) {
        self.verify_failures = 0;
        self.verify_after_heal = 0;
        self.patches_applied = self.patches_applied.saturating_add(1);
        self.last_used_unix_secs = now_unix_secs;
    }

    /// Computes a bounded Bayesian Beta(2, 1) empirical utility adjustment in `[-2.5, +2.2]`
    /// combined with exponential staleness decay for unused auto-learned skills (>30 days idle).
    #[must_use]
    pub fn empirical_utility_bonus(&self, is_auto_learned: bool, now_unix_secs: u64) -> f64 {
        let total_verifies = self.total_verifications();

        let verify_adjustment = if total_verifies == 0 {
            0.0
        } else {
            let pass_rate = self.smoothed_pass_rate();
            // Neutral baseline at 2/3 (0.667); maps [0.0, 1.0] -> [-2.2, +2.2]
            ((pass_rate - (2.0 / 3.0)) * 5.5).clamp(-2.2, 2.2)
        };

        let staleness_penalty = if is_auto_learned
            && self.last_used_unix_secs > 0
            && now_unix_secs > self.last_used_unix_secs
        {
            let idle_days = (now_unix_secs - self.last_used_unix_secs) as f64 / 86_400.0;
            if idle_days > 30.0 {
                -((1.0 - (-(idle_days - 30.0) / 60.0).exp()) * 2.5)
            } else {
                0.0
            }
        } else {
            0.0
        };

        (verify_adjustment + staleness_penalty).clamp(-2.5, 2.2)
    }
}

/// Execution isolation mode declared in a skill's YAML frontmatter (`context: inline | fork`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillContextMode {
    /// Injects or inspects guidelines directly in the active coordinator conversation.
    #[default]
    Inline,
    /// Executes heavy/verbose audit, review, or migration skills inside an isolated `MiniPub` subagent.
    Fork,
}

impl SkillContextMode {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Inline => "inline",
            Self::Fork => "fork",
        }
    }
}

impl std::str::FromStr for SkillContextMode {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "inline" | "main" | "coordinator" => Ok(Self::Inline),
            "fork" | "subagent" | "isolated" | "worker" => Ok(Self::Fork),
            other => Err(format!(
                "Invalid skill context mode '{}'. Expected 'inline' or 'fork'",
                other
            )),
        }
    }
}

/// Metadata extracted from the YAML frontmatter of a `SKILL.md` or `.md` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillFrontmatter {
    pub name: String,
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    /// Canonical 12-domain family (`frontend`, `motion-creative`, `mobile`, `backend`, `data-ml`,
    /// `testing`, `security`, `devops`, `browser-web`, `architecture`, `docs`, `workflow`).
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    /// Legacy or absorbed skill slugs that transparently resolve to this canonical skill.
    #[serde(default, alias = "supersedes")]
    pub aliases: Vec<String>,
    /// Optional per-section `allowed_tools` mapping populated when merging multi-member skill
    /// families so `collect_active_skill_allowed_tools` promotes ONLY tools for active compiled sections.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub section_allowed_tools: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub globs: Vec<String>,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub always_apply: bool,
    #[serde(default, alias = "allowed-tools")]
    pub allowed_tools: Vec<String>,
    #[serde(default, alias = "when-repo-state")]
    pub when_repo_state: Vec<String>,
    #[serde(default, alias = "after-tools")]
    pub after_tools: Vec<String>,
    #[serde(default, alias = "requires-tools")]
    pub requires_tools: Vec<String>,
    #[serde(default, alias = "fallback-for-tools")]
    pub fallback_for_tools: Vec<String>,
    #[serde(default)]
    pub enrichments: Vec<String>,
    #[serde(default, alias = "execution-context")]
    pub context: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
}

impl SkillFrontmatter {
    /// Returns the category name or 'general' if unspecified.
    pub fn category_name(&self) -> &str {
        match &self.category {
            Some(c) if !c.trim().is_empty() => c.trim(),
            _ => "general",
        }
    }

    /// Resolves the execution context isolation mode (`Inline` vs `Fork`).
    #[must_use]
    pub fn context_mode(&self) -> SkillContextMode {
        self.context
            .as_deref()
            .and_then(|c| c.parse::<SkillContextMode>().ok())
            .unwrap_or(SkillContextMode::Inline)
    }

    /// Returns the functional kind (`SkillKind::Reference`, `SkillKind::Workflow`, `SkillKind::Runtime`, `SkillKind::Core`).
    /// Defaults to `Workflow` for testing/quality/security, `Runtime` for runtime/stack, `Core` for core/spec, and `Reference` for package documentation.
    pub fn skill_kind(&self) -> SkillKind {
        if let Some(k) = &self.kind {
            if let Ok(kind) = k.parse::<SkillKind>() {
                return kind;
            }
        }
        match self.category_name() {
            "testing" | "quality" | "security" | "workflow" => SkillKind::Workflow,
            "runtime" | "stack" | "toolchain" => SkillKind::Runtime,
            "core" | "spec" | "architecture" => SkillKind::Core,
            _ => SkillKind::Reference,
        }
    }
}

impl Default for SkillFrontmatter {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            version: default_version(),
            author: None,
            category: None,
            domain: None,
            kind: None,
            aliases: Vec::new(),
            section_allowed_tools: std::collections::BTreeMap::new(),
            globs: Vec::new(),
            triggers: Vec::new(),
            always_apply: false,
            allowed_tools: Vec::new(),
            when_repo_state: Vec::new(),
            after_tools: Vec::new(),
            requires_tools: Vec::new(),
            fallback_for_tools: Vec::new(),
            enrichments: Vec::new(),
            context: None,
            agent: None,
        }
    }
}

fn default_version() -> String {
    "1.0.0".to_string()
}

/// A named collection of related skills that can be loaded into a project as a single cohesive pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultBundle {
    pub name: String,
    pub description: String,
    #[serde(default = "default_bundle_category")]
    pub category: String,
    pub skills: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_bundle_scope")]
    pub scope: SkillScope,
    #[serde(default)]
    pub path: Option<PathBuf>,
}

fn default_bundle_category() -> String {
    "general".to_string()
}

fn default_bundle_scope() -> SkillScope {
    SkillScope::Builtin
}

impl VaultBundle {
    /// Checks if this bundle matches a search query across name, description, category, and tags.
    pub fn matches_query(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        self.name.to_lowercase().contains(query_lower)
            || self.description.to_lowercase().contains(query_lower)
            || self.category.to_lowercase().contains(query_lower)
            || self
                .tags
                .iter()
                .any(|t| t.to_lowercase().contains(query_lower))
            || self
                .skills
                .iter()
                .any(|s| s.to_lowercase().contains(query_lower))
    }
}

/// A fully parsed skill stored in MiniVault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultSkill {
    pub name: String,
    pub description: String,
    pub scope: SkillScope,
    pub frontmatter: SkillFrontmatter,
    pub instructions: String,
    pub raw_content: String,
    pub path: Option<PathBuf>,
    pub is_active_in_project: bool,
}

impl VaultSkill {
    /// Returns the functional kind of this skill (Reference Doc vs Behavioral Workflow Skill).
    pub fn kind(&self) -> SkillKind {
        self.frontmatter.skill_kind()
    }

    /// Returns the category of this skill (e.g. 'frontend', 'backend', 'testing', 'security').
    pub fn category(&self) -> &str {
        self.frontmatter.category_name()
    }

    /// Returns the canonical 12-domain engineering family for this skill
    /// (`frontend`, `motion-creative`, `mobile`, `backend`, `data-ml`, `testing`, `security`,
    /// `devops`, `browser-web`, `architecture`, `docs`, `workflow`).
    #[must_use]
    pub fn domain_family(&self) -> &'static str {
        if let Some(ref d) = self.frontmatter.domain {
            let norm = crate::vault::compiler::canonical_domain_family(d);
            if norm != "general" {
                return norm;
            }
        }
        crate::vault::compiler::canonical_domain_family(self.category())
    }

    /// Returns `true` if `query` matches this skill's canonical name or any declared alias
    /// (case-insensitive).
    #[must_use]
    pub fn matches_name_or_alias(&self, query: &str) -> bool {
        let q = query.trim();
        if q.is_empty() {
            return false;
        }
        self.name.eq_ignore_ascii_case(q)
            || self
                .frontmatter
                .aliases
                .iter()
                .any(|a| a.eq_ignore_ascii_case(q))
    }
    /// Checks if this skill matches a file path based on its concrete globs or `always_apply` rule.
    /// Catch-all wildcards (`**/*` or `*`) are ignored for file-specific matching so only concrete
    /// file/directory globs trigger file-based skill activation.
    pub fn matches_file(&self, workspace_root: &Path, file_path: &Path) -> bool {
        if self.frontmatter.always_apply {
            return true;
        }
        let concrete_globs: Vec<&str> = self
            .frontmatter
            .globs
            .iter()
            .map(String::as_str)
            .filter(|g| {
                let trimmed = g.trim();
                !trimmed.is_empty() && trimmed != "**/*" && trimmed != "*"
            })
            .collect();
        if concrete_globs.is_empty() {
            return false;
        }

        let rel_path = if file_path.is_absolute() {
            file_path.strip_prefix(workspace_root).unwrap_or(file_path)
        } else {
            file_path
        };

        let mut builder = ignore::overrides::OverrideBuilder::new(workspace_root);
        for g in concrete_globs {
            let _ = builder.add(g);
        }
        builder
            .build()
            .map(|overrides| overrides.matched(rel_path, false).is_whitelist())
            .unwrap_or(false)
    }

    /// Reads a bundled Level-3 resource file (`references/`, `scripts/`, `assets/`, `templates/`, etc.)
    /// relative to the skill directory, enforcing strict boundary checks against path traversal.
    pub fn read_bundled_resource(&self, rel_path: &str) -> Option<(PathBuf, String)> {
        let skill_dir = self.path.as_ref()?.parent()?;
        let clean_rel = rel_path.trim().trim_start_matches('/');
        if clean_rel.is_empty()
            || Path::new(clean_rel).components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            })
        {
            return None;
        }
        let target = skill_dir.join(clean_rel);
        let canon_dir = skill_dir.canonicalize().ok()?;
        let canon_target = target.canonicalize().ok()?;
        if !canon_target.starts_with(&canon_dir) || !canon_target.is_file() {
            return None;
        }
        let content = std::fs::read_to_string(&canon_target).ok()?;
        Some((canon_target, content))
    }

    /// Resolves the canonical base directory for this skill (used for `{baseDir}` substitution).
    #[must_use]
    pub fn base_dir(&self, workspace_root: &Path) -> PathBuf {
        self.path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| {
                workspace_root
                    .join(".minicode")
                    .join("skills")
                    .join(&self.name)
            })
    }

    /// Renders `self.instructions` with portable `{baseDir}` token substitution so scripts and
    /// Level-3 references resolve identically across Global and Project vault scopes.
    #[must_use]
    pub fn render_instructions(&self, workspace_root: &Path) -> String {
        if !self.instructions.contains("{baseDir}") {
            return self.instructions.clone();
        }
        let dir_str = self.base_dir(workspace_root).display().to_string();
        self.instructions.replace("{baseDir}", &dir_str)
    }

    /// Validates that a relative Level-3 resource path stays strictly within sanctioned subdirectories
    /// (`references/`, `reference/`, `scripts/`, `assets/`, `templates/`, `themes/`, `examples/`).
    fn resolve_sanctioned_resource_target(&self, rel_path: &str) -> Result<PathBuf> {
        const ALLOWED_SUBDIRS: &[&str] = &[
            "scripts",
            "references",
            "reference",
            "assets",
            "templates",
            "themes",
            "examples",
            "ooxml",
        ];
        let skill_dir = self.path.as_ref().and_then(|p| p.parent()).ok_or_else(|| {
            VaultError::InvalidSkill(format!(
                "Skill '{}' is not materialized as a directory on disk",
                self.name
            ))
        })?;
        let clean_rel = rel_path.trim().trim_start_matches('/');
        let mut comps = Path::new(clean_rel).components();
        let Some(std::path::Component::Normal(first_dir)) = comps.next() else {
            return Err(VaultError::InvalidSkill(
                "Bundled resource path must be inside scripts/, references/, assets/, templates/, or examples/".to_string(),
            ));
        };
        let first_str = first_dir.to_string_lossy();
        if !ALLOWED_SUBDIRS
            .iter()
            .any(|d| first_str.eq_ignore_ascii_case(d))
            || Path::new(clean_rel).components().count() < 2
            || Path::new(clean_rel).components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            })
        {
            return Err(VaultError::InvalidSkill(format!(
                "Invalid Level-3 resource path '{}': must reside under scripts/, references/, assets/, templates/, or examples/ without '..'",
                rel_path
            )));
        }
        Ok(skill_dir.join(clean_rel))
    }

    /// Writes or updates a Level-3 bundled resource file inside the skill directory.
    pub fn write_bundled_resource(&self, rel_path: &str, content: &str) -> Result<PathBuf> {
        let target = self.resolve_sanctioned_resource_target(rel_path)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| VaultError::Io {
                path: parent.display().to_string(),
                source: e,
            })?;
        }
        std::fs::write(&target, content).map_err(|e| VaultError::Io {
            path: target.display().to_string(),
            source: e,
        })?;
        Ok(target)
    }

    /// Removes a Level-3 bundled resource file from inside the skill directory.
    pub fn remove_bundled_resource(&self, rel_path: &str) -> Result<()> {
        let target = self.resolve_sanctioned_resource_target(rel_path)?;
        if target.is_file() {
            std::fs::remove_file(&target).map_err(|e| VaultError::Io {
                path: target.display().to_string(),
                source: e,
            })?;
        }
        Ok(())
    }

    /// Normalizes a lowercase alphanumeric word into its morphological stem using a
    /// suffix-stripping table and trailing double-consonant reduction (e.g. `"debugging"` -> `"debug"`,
    /// `"refactoring"` -> `"refactor"`, `"authentication"` -> `"authent"`).
    #[must_use]
    pub fn normalize_stem(word: &str) -> &str {
        const MORPH_SUFFIXES: &[(&str, usize)] = &[
            ("ication", 4),
            ("ization", 4),
            ("ation", 3),
            ("ing", 3),
            ("tion", 3),
            ("ment", 4),
            ("ness", 4),
            ("able", 4),
            ("ible", 4),
            ("ied", 3),
            ("ies", 3),
            ("ed", 3),
            ("es", 3),
            ("er", 4),
            ("ly", 4),
            ("s", 3),
        ];

        let trimmed = word.trim();
        let mut stem = trimmed;
        for &(suffix, min_stem_len) in MORPH_SUFFIXES {
            if let Some(stripped) = trimmed.strip_suffix(suffix) {
                if stripped.len() >= min_stem_len {
                    stem = stripped;
                    break;
                }
            }
        }

        // Collapse trailing doubled consonants after suffix stripping (e.g. "debugg" -> "debug", "plann" -> "plan")
        let bytes = stem.as_bytes();
        if bytes.len() >= 4 {
            let last = bytes[bytes.len() - 1];
            let prev = bytes[bytes.len() - 2];
            if last == prev
                && last.is_ascii_alphabetic()
                && !matches!(last, b'a' | b'e' | b'i' | b'o' | b'u' | b's' | b'l' | b'z')
            {
                return &stem[..stem.len() - 1];
            }
        }
        stem
    }

    /// Computes a calibrated BM25F relevance score (`0..=300+`) between this skill and `prompt`
    /// via [`crate::vault::ranking::score_single_skill_bm25f`] (zero regex, zero hardcoded stopword lists).
    #[must_use]
    pub fn prompt_match_score(&self, prompt: &str) -> usize {
        crate::vault::ranking::score_single_skill_bm25f(self, prompt)
    }

    /// Checks if this skill matches user prompt keywords via BM25F scoring.
    pub fn matches_prompt(&self, prompt: &str) -> bool {
        self.prompt_match_score(prompt) >= 45
    }

    /// Discovers Level-3 progressive disclosure resources (`scripts/`, `references/`, `assets/`, `templates/`, `themes/`, `examples/`, `ooxml/`)
    /// bundled alongside a directory-backed `SKILL.md`.
    pub fn discover_bundled_resources(&self) -> Vec<String> {
        let Some(ref skill_path) = self.path else {
            return Vec::new();
        };
        if skill_path.file_name().and_then(|s| s.to_str()) != Some("SKILL.md") {
            return Vec::new();
        }
        let Some(skill_dir) = skill_path.parent() else {
            return Vec::new();
        };

        const RESOURCE_DIRS: &[&str] = &[
            "scripts",
            "references",
            "reference",
            "assets",
            "templates",
            "themes",
            "examples",
            "ooxml",
        ];

        let mut resources = Vec::new();
        for subdir_name in RESOURCE_DIRS {
            let subdir = skill_dir.join(subdir_name);
            if !subdir.is_dir() {
                continue;
            }
            for entry in ignore::WalkBuilder::new(&subdir)
                .hidden(false)
                .git_ignore(true)
                .max_depth(Some(4))
                .build()
                .flatten()
            {
                let p = entry.path();
                if p.is_file() {
                    if let Ok(rel) = p.strip_prefix(skill_dir) {
                        let rel_str = rel.to_string_lossy().replace('\\', "/");
                        if rel_str.contains("__pycache__/")
                            || rel_str.ends_with(".pyc")
                            || rel_str.ends_with(".pyo")
                            || rel_str.ends_with(".DS_Store")
                        {
                            continue;
                        }
                        resources.push(rel_str);
                    }
                }
            }
        }
        // Also include sibling Level-3 markdown/text documentation files alongside `SKILL.md`
        // (e.g. `implementation.md`, `checklist.md`, `rubric.md`).
        if let Ok(entries) = std::fs::read_dir(skill_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if fname.eq_ignore_ascii_case("SKILL.md") || fname.starts_with('.') {
                    continue;
                }
                if p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "md" | "txt"))
                {
                    resources.push(fname.to_string());
                }
            }
        }
        resources.sort();
        resources.dedup();
        resources
    }
}

/// Automatically infers relevant trigger keywords from a skill's `name` and `description`
/// using character-entropy & stem-length ranking (zero hardcoded stopword arrays).
pub fn infer_triggers_from_metadata(name: &str, description: &str) -> Vec<String> {
    let mut triggers = Vec::new();
    let mut seen_stems = std::collections::HashSet::new();
    let clean_name = sanitize_skill_name(name);
    if !clean_name.is_empty() {
        triggers.push(clean_name.clone());
        for part in clean_name.split('-') {
            if part.len() >= 3 && !crate::vault::ranking::is_version_segment(part) {
                let stem = VaultSkill::normalize_stem(part).to_string();
                if seen_stems.insert(stem) && !triggers.iter().any(|t| t == part) {
                    triggers.push(part.to_string());
                }
            }
        }
    }

    // Rank candidate description tokens by stem specificity (character diversity + stem length)
    let mut candidates: Vec<(usize, String)> = Vec::new();
    for word in description
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '.')
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
    {
        let stem = VaultSkill::normalize_stem(&word);
        if stem.len() >= 5 && !crate::vault::ranking::is_version_segment(&word) {
            let unique_chars: std::collections::HashSet<char> = stem.chars().collect();
            let info_weight = stem.len().saturating_mul(unique_chars.len());
            candidates.push((info_weight, word));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));

    for (_, word) in candidates {
        let stem = VaultSkill::normalize_stem(&word).to_string();
        if seen_stems.insert(stem) && !triggers.iter().any(|t| t == &word) {
            triggers.push(word);
            if triggers.len() >= 8 {
                break;
            }
        }
    }

    triggers
}

/// Sanitizes a string into a safe skill identifier (kebab-case alphanumeric).
pub fn sanitize_skill_name(name: &str) -> String {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();

    // Deduplicate consecutive dashes and strip leading/trailing dashes
    let mut deduped = String::new();
    let mut last_dash = false;
    for c in clean.chars() {
        if c == '-' {
            if !last_dash && !deduped.is_empty() {
                deduped.push('-');
            }
            last_dash = true;
        } else {
            deduped.push(c);
            last_dash = false;
        }
    }
    deduped.trim_matches('-').to_string()
}

/// Parses raw markdown with optional YAML frontmatter into `SkillFrontmatter` and `instructions`.
/// Automatically detects Google Stitch / `VoltAgent/awesome-design-md` YAML design token frontmatter
/// (`colors:`, `typography:`, `rounded:`, `spacing:`, `components:`) and preserves those structured
/// token definitions inside `instructions` so `{colors.*}` and `{typography.*}` references resolve cleanly.
pub fn parse_skill_markdown(content: &str, fallback_name: &str) -> (SkillFrontmatter, String) {
    let mut fm = SkillFrontmatter::default();
    let mut instructions = content.to_string();

    if let Some(stripped) = content.strip_prefix("---") {
        if let Some((end_idx, delim_len)) = stripped
            .find("\n---")
            .map(|i| (i, 4))
            .or_else(|| stripped.find("---").map(|i| (i, 3)))
        {
            let frontmatter_str = &stripped[..end_idx];
            let markdown_body = stripped[end_idx + delim_len..].trim();

            parse_yaml_frontmatter_fields(frontmatter_str, &mut fm);

            let has_design_tokens = frontmatter_str.lines().any(|l| {
                matches!(
                    l.trim_end(),
                    "colors:" | "typography:" | "rounded:" | "spacing:" | "components:"
                )
            });

            if has_design_tokens {
                if fm.category.is_none() {
                    fm.category = Some("ui-styling".to_string());
                }
                instructions = format!(
                    "## Structured Design System Tokens (YAML)\n```yaml\n{}\n```\n\n{}",
                    frontmatter_str.trim(),
                    markdown_body
                );
            } else {
                instructions = markdown_body.to_string();
            }
        }
    }

    if fm.name.is_empty() {
        fm.name = sanitize_skill_name(fallback_name);
    }

    if fm.description.is_empty() {
        // Fall back to first non-empty line or heading
        fm.description = instructions
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().trim_start_matches('#').trim().to_string())
            .unwrap_or_else(|| format!("Domain skill for {}", fm.name));
    }

    (fm, instructions)
}

fn unquote_yaml(v: &str) -> &str {
    v.trim().trim_matches('"').trim_matches('\'').trim()
}

fn parse_yaml_list_value(
    v: &str,
    key: &'static str,
    target: &mut Vec<String>,
    current_list_key: &mut Option<&'static str>,
) {
    if v.starts_with('[') && v.ends_with(']') {
        *current_list_key = None;
        *target = parse_inline_list(v);
    } else if v.is_empty() {
        *current_list_key = Some(key);
    } else {
        *current_list_key = None;
        let clean = unquote_yaml(v);
        if !clean.is_empty() {
            target.push(clean.to_string());
        }
    }
}

/// Parses standard YAML frontmatter fields into `SkillFrontmatter`.
fn parse_yaml_frontmatter_fields(frontmatter: &str, fm: &mut SkillFrontmatter) {
    let mut current_list_key: Option<&'static str> = None;

    for line in frontmatter.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        // List item continuation (- item)
        if trimmed.starts_with('-') && current_list_key.is_some() {
            let clean_item = unquote_yaml(trimmed.trim_start_matches('-')).to_string();
            if !clean_item.is_empty() {
                match current_list_key {
                    Some("aliases") => fm.aliases.push(clean_item.to_lowercase()),
                    Some("globs") => fm.globs.push(clean_item),
                    Some("triggers") => fm.triggers.push(clean_item),
                    Some("allowed_tools") => fm.allowed_tools.push(clean_item),
                    Some("when_repo_state") => fm.when_repo_state.push(clean_item),
                    Some("after_tools") => fm.after_tools.push(clean_item),
                    Some("requires_tools") => fm.requires_tools.push(clean_item),
                    Some("fallback_for_tools") => fm.fallback_for_tools.push(clean_item),
                    Some("enrichments") => fm.enrichments.push(clean_item),
                    _ => {}
                }
            }
            continue;
        }

        // Ignore indented nested YAML mappings (e.g., `colors:` / `typography:` in DESIGN.md)
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }

        // Top-level key-value pair
        if let Some((key, val)) = line.split_once(':') {
            let k = key.trim().to_lowercase();
            let v = val.trim();
            let clean = unquote_yaml(v);

            match k.as_str() {
                "name" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.name = clean.to_string();
                    }
                }
                "description" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.description = clean.to_string();
                    }
                }
                "version" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.version = clean.to_string();
                    }
                }
                "author" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.author = Some(clean.to_string());
                    }
                }
                "category" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.category = Some(clean.to_lowercase());
                    }
                }
                "domain" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.domain = Some(clean.to_lowercase());
                    }
                }
                "aliases" | "supersedes" => {
                    parse_yaml_list_value(v, "aliases", &mut fm.aliases, &mut current_list_key);
                    for a in &mut fm.aliases {
                        *a = a.to_lowercase();
                    }
                }
                "kind" | "type" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.kind = Some(clean.to_lowercase());
                    }
                }
                "always_apply" => {
                    current_list_key = None;
                    fm.always_apply = v.eq_ignore_ascii_case("true");
                }
                "globs" => {
                    parse_yaml_list_value(v, "globs", &mut fm.globs, &mut current_list_key);
                }
                "triggers" => {
                    parse_yaml_list_value(v, "triggers", &mut fm.triggers, &mut current_list_key);
                }
                "allowed_tools" | "allowed-tools" => {
                    if !v.starts_with('[') && (v.contains(' ') || v.contains(',')) {
                        current_list_key = None;
                        for token in v.split(|c: char| c == ',' || c.is_whitespace()) {
                            let tok = unquote_yaml(token);
                            if !tok.is_empty() && !fm.allowed_tools.iter().any(|t| t == tok) {
                                fm.allowed_tools.push(tok.to_string());
                            }
                        }
                    } else {
                        parse_yaml_list_value(
                            v,
                            "allowed_tools",
                            &mut fm.allowed_tools,
                            &mut current_list_key,
                        );
                    }
                }
                "when_repo_state" | "when-repo-state" => {
                    parse_yaml_list_value(
                        v,
                        "when_repo_state",
                        &mut fm.when_repo_state,
                        &mut current_list_key,
                    );
                }
                "after_tools" | "after-tools" => {
                    parse_yaml_list_value(
                        v,
                        "after_tools",
                        &mut fm.after_tools,
                        &mut current_list_key,
                    );
                }
                "requires_tools" | "requires-tools" | "requires_toolsets" => {
                    parse_yaml_list_value(
                        v,
                        "requires_tools",
                        &mut fm.requires_tools,
                        &mut current_list_key,
                    );
                }
                "fallback_for_tools" | "fallback-for-tools" | "fallback_for_toolsets" => {
                    parse_yaml_list_value(
                        v,
                        "fallback_for_tools",
                        &mut fm.fallback_for_tools,
                        &mut current_list_key,
                    );
                }
                "enrichments" => {
                    parse_yaml_list_value(
                        v,
                        "enrichments",
                        &mut fm.enrichments,
                        &mut current_list_key,
                    );
                }
                "context" | "execution_context" | "execution-context" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.context = Some(clean.to_lowercase());
                    }
                }
                "agent" => {
                    current_list_key = None;
                    if !clean.is_empty() {
                        fm.agent = Some(clean.to_lowercase());
                    }
                }
                _ => {
                    current_list_key = None;
                }
            }
        }
    }
}

/// Parses inline bracketed list `["a", "b", "c"]`.
fn parse_inline_list(val: &str) -> Vec<String> {
    let inner = val.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(|s| unquote_yaml(s).to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn quote_yaml_scalar(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{}\"", s.replace('"', "\\\"")))
}

/// Formats a skill back into a canonical `SKILL.md` string with YAML frontmatter.
pub fn format_skill_markdown(fm: &SkillFrontmatter, instructions: &str) -> String {
    let mut out = String::from("---\n");
    out.push_str(&format!("name: {}\n", quote_yaml_scalar(&fm.name)));
    out.push_str(&format!(
        "description: {}\n",
        quote_yaml_scalar(&fm.description)
    ));
    out.push_str(&format!("version: {}\n", quote_yaml_scalar(&fm.version)));
    if let Some(author) = &fm.author {
        out.push_str(&format!("author: {}\n", quote_yaml_scalar(author)));
    }
    if let Some(category) = &fm.category {
        out.push_str(&format!("category: {}\n", quote_yaml_scalar(category)));
    }
    if let Some(domain) = &fm.domain {
        if !domain.trim().is_empty() {
            out.push_str(&format!("domain: {}\n", quote_yaml_scalar(domain)));
        }
    }
    if let Some(kind) = &fm.kind {
        out.push_str(&format!("kind: {}\n", quote_yaml_scalar(kind)));
    }
    if fm.always_apply {
        out.push_str("always_apply: true\n");
    }
    if let Some(context) = &fm.context {
        if !context.trim().is_empty() {
            out.push_str(&format!("context: {}\n", quote_yaml_scalar(context)));
        }
    }
    if let Some(agent) = &fm.agent {
        if !agent.trim().is_empty() {
            out.push_str(&format!("agent: {}\n", quote_yaml_scalar(agent)));
        }
    }
    for (key, list) in [
        ("aliases", &fm.aliases),
        ("globs", &fm.globs),
        ("triggers", &fm.triggers),
        ("allowed_tools", &fm.allowed_tools),
        ("when_repo_state", &fm.when_repo_state),
        ("after_tools", &fm.after_tools),
        ("requires_tools", &fm.requires_tools),
        ("fallback_for_tools", &fm.fallback_for_tools),
        ("enrichments", &fm.enrichments),
    ] {
        if !list.is_empty() {
            let list_json = serde_json::to_string(list).unwrap_or_else(|_| "[]".to_string());
            out.push_str(&format!("{}: {}\n", key, list_json));
        }
    }
    out.push_str("---\n\n");
    out.push_str(instructions.trim());
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_skill_markdown() {
        let md = r#"---
name: "tailwind-v4"
description: "Modern Tailwind CSS v4 patterns"
version: "1.2.0"
globs: ["*.css", "*.tsx"]
triggers: ["tailwind", "styling", "css"]
always_apply: false
---

# Tailwind CSS v4 Guidelines
Always use `@import "tailwindcss";`.
"#;
        let (fm, instructions) = parse_skill_markdown(md, "fallback");
        assert_eq!(fm.name, "tailwind-v4");
        assert_eq!(fm.description, "Modern Tailwind CSS v4 patterns");
        assert_eq!(fm.version, "1.2.0");
        assert_eq!(fm.globs, vec!["*.css", "*.tsx"]);
        assert_eq!(fm.triggers, vec!["tailwind", "styling", "css"]);
        assert!(!fm.always_apply);
        assert!(instructions.contains("Always use `@import \"tailwindcss\";`."));
    }

    #[test]
    fn test_format_and_roundtrip() {
        let fm = SkillFrontmatter {
            name: "react-19".to_string(),
            description: "React 19 Server Actions and Hooks".to_string(),
            version: "1.0.0".to_string(),
            author: Some("agent".to_string()),
            category: Some("frontend".to_string()),
            kind: Some("reference".to_string()),
            globs: vec!["*.tsx".to_string()],
            triggers: vec!["react".to_string()],
            always_apply: true,
            allowed_tools: vec!["exec_cmd".to_string()],
            when_repo_state: vec!["fresh".to_string()],
            after_tools: vec!["kit_stack_add".to_string()],
            ..Default::default()
        };
        let body = "Use useActionState and Server Actions.";
        let formatted = format_skill_markdown(&fm, body);
        let (parsed_fm, parsed_body) = parse_skill_markdown(&formatted, "fallback");

        assert_eq!(parsed_fm.name, "react-19");
        assert_eq!(parsed_fm.description, "React 19 Server Actions and Hooks");
        assert_eq!(parsed_fm.globs, vec!["*.tsx"]);
        assert_eq!(parsed_fm.triggers, vec!["react"]);
        assert!(parsed_fm.always_apply);
        assert_eq!(parsed_body.trim(), body);
    }

    #[test]
    fn test_sanitize_skill_name() {
        assert_eq!(
            sanitize_skill_name("React 19 / Next.js"),
            "react-19-next-js"
        );
        assert_eq!(sanitize_skill_name("  --Tailwind__v4-- "), "tailwind-v4");
        assert_eq!(sanitize_skill_name("graphql_schema!"), "graphql-schema");
    }

    #[test]
    fn test_category_and_bundle() {
        let md = r#"---
name: "fastapi-auth"
description: "FastAPI JWT authentication"
category: "backend"
kind: "reference"
triggers: ["auth", "fastapi"]
---
Use OAuth2PasswordBearer.
"#;
        let (fm, _) = parse_skill_markdown(md, "fallback");
        assert_eq!(fm.category, Some("backend".to_string()));
        assert_eq!(fm.category_name(), "backend");
        assert_eq!(fm.kind, Some("reference".to_string()));
        assert_eq!(fm.skill_kind(), SkillKind::Reference);
        assert_eq!(fm.skill_kind().badge(), "Doc");

        // Test workflow skill fallback based on category
        let wf_md = r#"---
name: "tdd-workflow"
description: "TDD Red Green Refactor"
category: "testing"
---
Write tests first.
"#;
        let (wf_fm, _) = parse_skill_markdown(wf_md, "fallback");
        assert_eq!(wf_fm.skill_kind(), SkillKind::Workflow);
        assert_eq!(wf_fm.skill_kind().badge(), "Skill");

        let bundle = VaultBundle {
            name: "fullstack-nextjs".to_string(),
            description: "Fullstack Next.js stack".to_string(),
            category: "fullstack".to_string(),
            skills: vec!["react".to_string(), "nextjs".to_string()],
            tags: vec!["web".to_string()],
            scope: SkillScope::Builtin,
            path: None,
        };
        assert!(bundle.matches_query("nextjs"));
        assert!(bundle.matches_query("fullstack"));
        assert!(!bundle.matches_query("kubernetes"));
    }

    #[test]
    fn test_sources_and_gotchas_models() {
        let source = LearnedSource {
            id: "src-1".to_string(),
            uri: "https://docs.rs/tokio".to_string(),
            title: "Tokio Async Runtime".to_string(),
            kind: SourceKind::WebDoc,
            summary: "Async channels and tasks in Rust".to_string(),
            tags: vec!["rust".to_string(), "async".to_string()],
            extracted_skill_or_doc: Some("rust-tokio".to_string()),
            created_at: "2026-09-29T12:00:00Z".to_string(),
            last_referenced: "2026-09-29T12:00:00Z".to_string(),
        };

        assert_eq!(source.kind.as_str(), "web_doc");
        assert_eq!(source.kind.badge(), "WebDoc");
        assert!(source.matches_query("tokio"));
        assert!(source.matches_query("rust"));
        assert!(!source.matches_query("python"));

        let gotcha = GlobalGotcha {
            id: "gotcha-1".to_string(),
            trigger: "broadcast channel capacity saturation".to_string(),
            context_scope: "rust".to_string(),
            failed_attempt: "Calling send() on unbounded or undersized broadcast channel"
                .to_string(),
            verified_fix: "Use bounded channel with Lagged error handling or mpsc".to_string(),
            created_at: "2026-09-29T12:00:00Z".to_string(),
            occurrence_count: 2,
            ..Default::default()
        };

        assert!(gotcha.matches_query("broadcast"));
        assert!(gotcha.matches_query("rust"));
        assert!(!gotcha.matches_query("django"));
        let block = gotcha.format_prompt_block();
        assert!(block.contains("Avoid: Calling send()"));
        assert!(block.contains("Fix:   Use bounded channel"));
        assert!(block.contains("conf]"));

        // Verify Bayesian contradiction demotion and 2-repo global promotion math
        let now = 1_750_000_000u64;
        let mut instinct = GlobalGotcha {
            confirmation_count: 3,
            contradiction_count: 0,
            origin_repos: vec!["repo_a".to_string()],
            last_reinforced_epoch_secs: now,
            ..gotcha
        };
        assert!(!instinct.is_eligible_for_global_promotion(now));
        assert!(instinct.is_active_for_repo(Some("repo_a"), now));
        assert!(!instinct.is_active_for_repo(Some("repo_b"), now));

        instinct.origin_repos.push("repo_b".to_string());
        assert!(instinct.is_eligible_for_global_promotion(now));

        instinct.contradiction_count = 8;
        assert!(instinct.bayesian_confidence(now) < GlobalGotcha::MIN_ACTIVE_CONFIDENCE);
        assert!(!instinct.is_active_for_repo(Some("repo_a"), now));
    }
}
