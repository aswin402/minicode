//! Tier-1 Static Quality & Harness Compatibility Auditor (`NVIDIA/SkillEvaluator` Tier 1).
//!
//! Computes a deterministic, zero-LLM `0..=100` Quality Score directly from a skill's
//! `SKILL.md` (via `pulldown-cmark` AST), frontmatter metadata, live `ToolRegistry` schema,
//! corpus Smooth-IDF trigger specificity, and on-disk bundled resources (`SKILL_RESOURCE_DIRS`).
//!
//! Zero regexes, zero hardcoded stopword lists, and continuous smooth scoring curves.

use crate::constants::{
    SKILL_EVAL_BLOATED_MAX_TOKENS, SKILL_EVAL_OPTIMAL_MAX_TOKENS, SKILL_EVAL_OPTIMAL_MIN_TOKENS,
    SKILL_RESOURCE_DIRS,
};
use crate::vault::evaluator::hygiene::{self, HygieneFinding, HygieneSeverity};
use crate::vault::models::{parse_skill_markdown, SkillContextMode, VaultSkill};
use crate::vault::ranking::{fnv1a64, tokenize_with_stems};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::str::FromStr;

/// Declarative letter-grade band table `(min_score_inclusive, letter)`.
const GRADE_BAND_TABLE: &[(u8, &str)] = &[(90, "A"), (80, "B"), (70, "C"), (55, "D"), (0, "F")];

/// Actionable quality diagnostic emitted by Tier-1 static inspection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualitySuggestion {
    pub dimension: String,
    pub severity: String,
    pub message: String,
    pub remediation: String,
}

/// Breakdown of the 5 orthogonal static quality dimensions (summing to `0..=100`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityDimensions {
    /// Frontmatter completeness, description specificity, triggers & globs (`0..=20`).
    pub metadata_discoverability: u8,
    /// Headings, concrete lists/steps, code examples, verification/constraint cues (`0..=25`).
    pub structure_actionability: u8,
    /// Continuous trapezoidal token-budget efficiency (`0..=20`).
    pub context_efficiency: u8,
    /// Validated bundled Level-3 resource links with zero dangling paths (`0..=15`).
    pub resource_integrity: u8,
    /// Validated tool names, glob syntax, and `SkillContextMode` (`0..=20`).
    pub harness_compatibility: u8,
}

/// Complete Tier-1 offline static quality report for a skill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tier1QualityReport {
    pub skill_name: String,
    pub quality_score: u8,
    pub grade: String,
    pub estimated_tokens: usize,
    pub heading_count: usize,
    pub list_item_count: usize,
    pub code_block_count: usize,
    pub referenced_resources: Vec<String>,
    pub broken_resources: Vec<String>,
    pub unknown_tools: Vec<String>,
    pub invalid_globs: Vec<String>,
    /// Tier-1 PII, local-path leakage & Tree-sitter bundled script syntax/shell hygiene findings.
    #[serde(default)]
    pub hygiene_findings: Vec<HygieneFinding>,
    pub dimensions: QualityDimensions,
    pub suggestions: Vec<QualitySuggestion>,
}

/// Continuous trapezoidal token-efficiency score in `4..=20` centered on
/// `[SKILL_EVAL_OPTIMAL_MIN_TOKENS, SKILL_EVAL_OPTIMAL_MAX_TOKENS]`.
#[must_use]
fn score_token_efficiency_curve(tokens: usize) -> u8 {
    let t = tokens as f64;
    let lo = SKILL_EVAL_OPTIMAL_MIN_TOKENS as f64;
    let hi = SKILL_EVAL_OPTIMAL_MAX_TOKENS as f64;
    let cap = SKILL_EVAL_BLOATED_MAX_TOKENS as f64;
    let raw = if t < lo {
        4.0 + 16.0 * (t / lo).clamp(0.0, 1.0)
    } else if t <= hi {
        20.0
    } else {
        let span = (cap - hi).max(1.0);
        20.0 - 16.0 * ((t - hi) / span).clamp(0.0, 1.0)
    };
    (raw.round() as u8).clamp(4, 20)
}

/// Computes corpus Smooth-IDF document frequency across catalog trigger/name/description tokens
/// so overly ubiquitous triggers are filtered mathematically rather than via hardcoded stopword lists.
fn build_trigger_idf_table(catalog: &[VaultSkill]) -> (HashMap<u64, usize>, usize) {
    let mut df: HashMap<u64, usize> = HashMap::new();
    for s in catalog {
        let mut uniq = HashSet::new();
        for tok in s
            .frontmatter
            .triggers
            .iter()
            .map(String::as_str)
            .chain(s.name.split(['-', '_']))
        {
            let clean = tok.trim().to_ascii_lowercase();
            if clean.len() >= 2 {
                uniq.insert(fnv1a64(clean.as_bytes()));
            }
        }
        for (_, h) in tokenize_with_stems(&s.description) {
            uniq.insert(h);
        }
        for h in uniq {
            *df.entry(h).or_insert(0) += 1;
        }
    }
    (df, catalog.len())
}

fn is_trigger_informative(
    trigger: &str,
    catalog_df: Option<&(HashMap<u64, usize>, usize)>,
) -> bool {
    let clean = trigger.trim().to_ascii_lowercase();
    if clean.len() < 3 || clean.contains('*') {
        return false;
    }
    if let Some((df, n)) = catalog_df {
        if *n >= 4 {
            // Smooth IDF threshold: reject triggers present in >45% of all catalog skills
            let doc_freq = *df.get(&fnv1a64(clean.as_bytes())).unwrap_or(&0);
            let ratio = doc_freq as f64 / (*n as f64);
            if ratio > 0.45 {
                return false;
            }
        }
    }
    true
}

/// Evaluates Tier-1 static quality (`0..=100`) for a [`VaultSkill`] without LLM calls.
#[must_use]
pub fn evaluate_tier1_quality(skill: &VaultSkill, workspace_root: &Path) -> Tier1QualityReport {
    evaluate_tier1_quality_with_catalog(skill, None, workspace_root)
}

/// Catalog-aware Tier-1 static quality evaluator using live Smooth-IDF trigger specificity.
#[must_use]
pub fn evaluate_tier1_quality_with_catalog(
    skill: &VaultSkill,
    catalog: Option<&[VaultSkill]>,
    workspace_root: &Path,
) -> Tier1QualityReport {
    let raw = if skill.raw_content.trim().is_empty() {
        skill.instructions.as_str()
    } else {
        skill.raw_content.as_str()
    };
    let (fm, body) = parse_skill_markdown(raw, &skill.name);
    let skill_dir = skill.path.as_ref().and_then(|p| {
        if p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"))
        {
            p.parent()
        } else {
            None
        }
    });

    let catalog_df = catalog.map(build_trigger_idf_table);
    let mut suggestions = Vec::new();

    // -------------------------------------------------------------------------
    // 1. Metadata & Discoverability (0..=20)
    // -------------------------------------------------------------------------
    let mut meta_score: u8 = if fm.name.trim().is_empty() { 0 } else { 3 };
    let unique_desc_stems: HashSet<u64> = tokenize_with_stems(&fm.description)
        .into_iter()
        .map(|(_, h)| h)
        .collect();
    let desc_len = fm.description.trim().len();
    let desc_pts = if desc_len >= 24 && unique_desc_stems.len() >= 5 {
        8
    } else if desc_len >= 10 {
        suggestions.push(QualitySuggestion {
            dimension: "metadata_discoverability".to_string(),
            severity: "warning".to_string(),
            message: "Skill description is brief or low-specificity.".to_string(),
            remediation:
                "Write a 1-2 sentence description specifying WHEN to invoke the skill and concrete technical cues."
                    .to_string(),
        });
        4
    } else {
        suggestions.push(QualitySuggestion {
            dimension: "metadata_discoverability".to_string(),
            severity: "error".to_string(),
            message: "Missing or empty frontmatter `description`.".to_string(),
            remediation:
                "Add a concise YAML frontmatter `description:` so BM25F routing discovers this skill accurately."
                    .to_string(),
        });
        0
    };
    meta_score += desc_pts;

    let specific_triggers = fm
        .triggers
        .iter()
        .filter(|t| is_trigger_informative(t, catalog_df.as_ref()))
        .count();
    let specific_globs = fm
        .globs
        .iter()
        .filter(|g| {
            let clean = g.trim();
            !clean.is_empty() && clean != "*" && clean != "**/*"
        })
        .count();

    let routing_pts = match (specific_triggers, specific_globs, fm.always_apply) {
        (t, g, _) if t >= 2 || g >= 1 => 6,
        (1, 0, _) => {
            suggestions.push(QualitySuggestion {
                dimension: "metadata_discoverability".to_string(),
                severity: "info".to_string(),
                message: "Only 1 specific trigger and no file globs declared.".to_string(),
                remediation:
                    "Add 2-5 domain-specific `triggers:` or file `globs:` for sharper routing precision."
                        .to_string(),
            });
            3
        }
        (0, 0, true) => 4,
        _ => {
            suggestions.push(QualitySuggestion {
                dimension: "metadata_discoverability".to_string(),
                severity: "warning".to_string(),
                message: "No specific `triggers` or `globs` declared on a non-always-apply skill."
                    .to_string(),
                remediation:
                    "Declare explicit `triggers:` and/or `globs:` in YAML frontmatter to avoid missed activations."
                        .to_string(),
            });
            0
        }
    };
    meta_score += routing_pts;
    meta_score += match (fm.category.is_some(), fm.kind.is_some()) {
        (true, true) => 3,
        (true, false) | (false, true) => 2,
        (false, false) => 0,
    };

    // -------------------------------------------------------------------------
    // 2. Structure & Actionability via pulldown-cmark AST (0..=25)
    // -------------------------------------------------------------------------
    let mut heading_count = 0usize;
    let mut list_item_count = 0usize;
    let mut code_block_count = 0usize;
    let mut inline_codes: Vec<String> = Vec::new();
    let mut link_dests: Vec<String> = Vec::new();
    let mut plain_stems: HashSet<u64> = HashSet::new();
    let mut in_code_block = false;

    for event in Parser::new(&body) {
        match event {
            Event::Start(Tag::Heading { .. }) => heading_count += 1,
            Event::Start(Tag::Item) => list_item_count += 1,
            Event::Start(Tag::CodeBlock(_)) => {
                code_block_count += 1;
                in_code_block = true;
            }
            Event::End(TagEnd::CodeBlock) => in_code_block = false,
            Event::Start(Tag::Link { dest_url, .. }) => {
                link_dests.push(dest_url.to_string());
            }
            Event::Code(code) => {
                inline_codes.push(code.to_string());
            }
            Event::Text(text) if !in_code_block => {
                for (_, stem_hash) in tokenize_with_stems(&text) {
                    plain_stems.insert(stem_hash);
                }
            }
            _ => {}
        }
    }

    let heading_pts = match heading_count {
        0 => {
            suggestions.push(QualitySuggestion {
                dimension: "structure_actionability".to_string(),
                severity: "warning".to_string(),
                message: "Skill instructions have no Markdown section headings.".to_string(),
                remediation:
                    "Organize instructions with clear headings (e.g., Workflow, Invariants, Verification)."
                        .to_string(),
            });
            0
        }
        1 => 4,
        _ => 7,
    };

    let list_pts = match list_item_count {
        0 => {
            suggestions.push(QualitySuggestion {
                dimension: "structure_actionability".to_string(),
                severity: "info".to_string(),
                message: "No bulleted or numbered procedural steps detected.".to_string(),
                remediation:
                    "Convert prose paragraphs into concise, scannable checklist steps or numbered procedures."
                        .to_string(),
            });
            0
        }
        1..=2 => 4,
        _ => 7,
    };

    let code_pts = if code_block_count >= 1 || inline_codes.len() >= 3 {
        5
    } else {
        suggestions.push(QualitySuggestion {
            dimension: "structure_actionability".to_string(),
            severity: "info".to_string(),
            message: "No concrete command/code snippets or inline code markers found.".to_string(),
            remediation: "Include concrete commands, API snippets, or exact file/tool references."
                .to_string(),
        });
        0
    };

    // Evaluate verification presence by reusing `VERIFICATION_PHASE_TOKENS` + morphological stems
    let verify_stems: HashSet<u64> = crate::constants::VERIFICATION_PHASE_TOKENS
        .iter()
        .chain(["test", "check", "assert", "compile", "confirm", "ensure"].iter())
        .flat_map(|w| tokenize_with_stems(w).into_iter().map(|(_, h)| h))
        .collect();
    let has_verify = !plain_stems.is_disjoint(&verify_stems);

    let modal_stems: HashSet<u64> = [
        "never", "avoid", "must", "always", "before", "after", "only", "prefer",
    ]
    .iter()
    .flat_map(|w| tokenize_with_stems(w).into_iter().map(|(_, h)| h))
    .collect();
    let has_constraints = !plain_stems.is_disjoint(&modal_stems);

    if !has_verify {
        suggestions.push(QualitySuggestion {
            dimension: "structure_actionability".to_string(),
            severity: "info".to_string(),
            message: "No explicit verification step detected in skill instructions.".to_string(),
            remediation:
                "Add a concrete verification check (e.g., command, test, or invariant) so the agent confirms success."
                    .to_string(),
        });
    }
    let struct_score = heading_pts
        + list_pts
        + code_pts
        + if has_verify { 3 } else { 0 }
        + if has_constraints { 3 } else { 0 };

    // -------------------------------------------------------------------------
    // 3. Context / Token Efficiency (0..=20) — continuous trapezoidal curve
    // -------------------------------------------------------------------------
    let estimated_tokens = raw.chars().count().div_ceil(4);
    let context_score = score_token_efficiency_curve(estimated_tokens);
    if estimated_tokens < SKILL_EVAL_OPTIMAL_MIN_TOKENS / 2 {
        suggestions.push(QualitySuggestion {
            dimension: "context_efficiency".to_string(),
            severity: "warning".to_string(),
            message: format!(
                "Skill is skeletal (~{} tokens) and may lack actionable procedure.",
                estimated_tokens
            ),
            remediation: "Add concrete step-by-step guidance, examples, and pitfalls.".to_string(),
        });
    } else if estimated_tokens > SKILL_EVAL_OPTIMAL_MAX_TOKENS {
        suggestions.push(QualitySuggestion {
            dimension: "context_efficiency".to_string(),
            severity: if estimated_tokens > SKILL_EVAL_BLOATED_MAX_TOKENS {
                "warning"
            } else {
                "info"
            }
            .to_string(),
            message: format!(
                "Skill is large (~{} tokens; optimal inline band is {}-{} tokens).",
                estimated_tokens, SKILL_EVAL_OPTIMAL_MIN_TOKENS, SKILL_EVAL_OPTIMAL_MAX_TOKENS
            ),
            remediation:
                "Trim repetitive prose or offload deep reference material into Level-3 `references/*.md` files."
                    .to_string(),
        });
    }

    // -------------------------------------------------------------------------
    // 4. Bundled Level-3 Resource Integrity (0..=15) — single SKILL_RESOURCE_DIRS source
    // -------------------------------------------------------------------------
    let mut referenced_resources = Vec::new();
    let mut broken_resources = Vec::new();
    let mut seen_refs = HashSet::new();

    for candidate in inline_codes.iter().chain(link_dests.iter()) {
        let trimmed = candidate
            .trim()
            .trim_start_matches("./")
            .split(['#', '?'])
            .next()
            .unwrap_or("")
            .trim();
        let has_resource_prefix = trimmed
            .split_once('/')
            .is_some_and(|(dir, rest)| !rest.is_empty() && SKILL_RESOURCE_DIRS.contains(&dir));
        let is_resource = has_resource_prefix
            && !trimmed.contains('*')
            && !trimmed.contains('<')
            && !trimmed.contains('{')
            && !trimmed.contains(' ');
        if is_resource && seen_refs.insert(trimmed.to_string()) {
            referenced_resources.push(trimmed.to_string());
            if let Some(dir) = skill_dir {
                if !dir.join(trimmed).exists() {
                    broken_resources.push(trimmed.to_string());
                }
            }
        }
    }

    let resource_score: u8 = if broken_resources.is_empty() {
        15
    } else {
        for missing in &broken_resources {
            suggestions.push(QualitySuggestion {
                dimension: "resource_integrity".to_string(),
                severity: "error".to_string(),
                message: format!("Referenced bundled resource `{}` does not exist.", missing),
                remediation: format!(
                    "Create `{}` inside the skill folder or fix the broken reference in `SKILL.md`.",
                    missing
                ),
            });
        }
        15u8.saturating_sub((broken_resources.len() as u8).saturating_mul(5))
    };

    // -------------------------------------------------------------------------
    // 5. Harness & Tool Compatibility (0..=20)
    // -------------------------------------------------------------------------
    let mut unknown_tools = Vec::new();
    let mut seen_unknown = HashSet::new();
    let registered_tools: HashSet<String> = crate::tools::ToolRegistry::get_tool_schemas()
        .into_iter()
        .map(|s| s.name)
        .collect();

    for tool_ref in fm
        .allowed_tools
        .iter()
        .chain(fm.requires_tools.iter())
        .chain(fm.fallback_for_tools.iter())
        .chain(fm.after_tools.iter())
    {
        let clean = tool_ref.trim();
        if clean.is_empty() || clean == "*" || clean.contains('*') || clean.contains(':') {
            continue;
        }
        let canonical = crate::tools::meta::canonical_name(clean);
        if !registered_tools.contains(canonical)
            && !crate::tools::meta::is_registered(canonical)
            && seen_unknown.insert(clean.to_string())
        {
            unknown_tools.push(clean.to_string());
        }
    }

    let mut invalid_globs = Vec::new();
    for g in &fm.globs {
        let trimmed = g.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut ob = ignore::overrides::OverrideBuilder::new(workspace_root);
        if ob.add(trimmed).is_err() || ob.build().is_err() {
            invalid_globs.push(trimmed.to_string());
        }
    }

    let mut compat_score: u8 = 20;
    if !unknown_tools.is_empty() {
        compat_score = compat_score.saturating_sub((unknown_tools.len() as u8).min(2) * 5);
        suggestions.push(QualitySuggestion {
            dimension: "harness_compatibility".to_string(),
            severity: "warning".to_string(),
            message: format!(
                "Frontmatter references unregistered tool name(s): `{}`.",
                unknown_tools.join("`, `")
            ),
            remediation:
                "Align `allowed_tools` / `requires_tools` / `after_tools` with canonical minicode tool names."
                    .to_string(),
        });
    }
    if !invalid_globs.is_empty() {
        compat_score = compat_score.saturating_sub((invalid_globs.len() as u8).min(2) * 5);
        suggestions.push(QualitySuggestion {
            dimension: "harness_compatibility".to_string(),
            severity: "error".to_string(),
            message: format!("Invalid glob pattern(s): `{}`.", invalid_globs.join("`, `")),
            remediation: "Fix glob syntax in YAML frontmatter `globs:`.".to_string(),
        });
    }
    if let Some(ref ctx) = fm.context {
        if SkillContextMode::from_str(ctx).is_err() {
            compat_score = compat_score.saturating_sub(5);
            suggestions.push(QualitySuggestion {
                dimension: "harness_compatibility".to_string(),
                severity: "warning".to_string(),
                message: format!("Unrecognized `context: {}` value.", ctx),
                remediation: "Use `context: inline` or `context: fork`.".to_string(),
            });
        }
    }

    // -------------------------------------------------------------------------
    // 6. Tier-1 PII / Local-Path Hygiene & Tree-sitter Bundled Script Linting
    // -------------------------------------------------------------------------
    let hygiene_findings = hygiene::audit_skill_hygiene(raw, skill_dir);
    let hygiene_errors = hygiene_findings
        .iter()
        .filter(|f| f.severity == HygieneSeverity::Error)
        .count();
    let hygiene_warnings = hygiene_findings
        .iter()
        .filter(|f| f.severity == HygieneSeverity::Warning)
        .count();
    for hf in hygiene_findings.iter().take(6) {
        if hf.severity != HygieneSeverity::Info {
            suggestions.push(QualitySuggestion {
                dimension: "hygiene_security".to_string(),
                severity: hf.severity.as_str().to_string(),
                message: format!("[{}:{}] {}", hf.file, hf.line, hf.message),
                remediation: hf.remediation.clone(),
            });
        }
    }
    let hygiene_penalty: u8 = ((hygiene_errors as u8).saturating_mul(6))
        .saturating_add((hygiene_warnings as u8).min(3).saturating_mul(2))
        .min(18);

    let quality_score = (meta_score + struct_score + context_score + resource_score + compat_score)
        .min(100)
        .saturating_sub(hygiene_penalty);
    let grade = GRADE_BAND_TABLE
        .iter()
        .find(|(min_score, _)| quality_score >= *min_score)
        .map(|(_, letter)| *letter)
        .unwrap_or("F")
        .to_string();

    Tier1QualityReport {
        skill_name: skill.name.clone(),
        quality_score,
        grade,
        estimated_tokens,
        heading_count,
        list_item_count,
        code_block_count,
        referenced_resources,
        broken_resources,
        unknown_tools,
        invalid_globs,
        hygiene_findings,
        dimensions: QualityDimensions {
            metadata_discoverability: meta_score,
            structure_actionability: struct_score,
            context_efficiency: context_score,
            resource_integrity: resource_score,
            harness_compatibility: compat_score,
        },
        suggestions,
    }
}
