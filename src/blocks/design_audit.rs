//! Native `pbakaus/impeccable` + `leonxlnx/taste-skill` (`gate.mjs` / `copy-lint.mjs`)
//! + `iart-ai/motion-skills` Workspace Finish Gate & 18-Mode Steering Engine.
//!
//! Zero regex, zero external Node scripts, zero panics:
//! - Deterministic P0/P1/P2/P3 frontend quality gate (`GATE: PASS` / `GATE: FAIL`)
//! - Strict max-5 reasoned waiver ledger in `.minicode/design_waivers.json`
//! - Algebraic 18-mode Impeccable steering playbooks grounded in workspace `DESIGN.md` & `<taste_art_direction>`

use crate::blocks::design_systems::{
    check_wcag_contrast, extract_workspace_design_tokens, parse_workspace_design_md,
};
use crate::blocks::taste::{is_ui_source_file, lint_ui_source, TasteLintSeverity};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Maximum reasoned waivers permitted per workspace (matches `taste-skill` `gate.mjs`).
pub const MAX_DESIGN_WAIVERS: usize = 5;

/// Relative path to persisted reasoned design waivers.
pub const DESIGN_WAIVERS_REL_PATH: &str = ".minicode/design_waivers.json";

/// Impeccable P0–P3 audit priority tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AuditPriority {
    P0,
    P1,
    P2,
    P3,
}

impl AuditPriority {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::P0 => "P0-BLOCKING",
            Self::P1 => "P1-MAJOR",
            Self::P2 => "P2-POLISH",
            Self::P3 => "P3-ADVISORY",
        }
    }

    #[must_use]
    pub const fn deduction(self) -> u8 {
        match self {
            Self::P0 => 15,
            Self::P1 => 6,
            Self::P2 => 3,
            Self::P3 => 1,
        }
    }
}

/// A single prioritized finding emitted by the workspace Design Finish Gate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignAuditFinding {
    pub priority: AuditPriority,
    pub rule_id: String,
    pub path: String,
    pub line: usize,
    pub message: String,
    pub fix_hint: String,
    pub waived: bool,
}

/// A reasoned waiver suppressing one specific `(rule_id, path)` pair.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DesignWaiver {
    pub rule_id: String,
    pub path: String,
    pub reason: String,
}

/// Complete deterministic report from `run_design_finish_gate`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignFinishGateReport {
    pub passed: bool,
    pub score: u8,
    pub files_scanned: usize,
    pub p0_count: usize,
    pub p1_count: usize,
    pub p2_count: usize,
    pub p3_count: usize,
    pub active_waivers: usize,
    #[serde(default)]
    pub unslop_score: Option<u8>,
    #[serde(default)]
    pub unslop_verdict: Option<String>,
    #[serde(default)]
    pub skipped_non_ui_files: Vec<String>,
    pub findings: Vec<DesignAuditFinding>,
}

/// Declarative AI stock-copy tell phrases audited during the Finish Gate (`copy-lint`).
const STOCK_AI_COPY_TELLS: &[&str] = &[
    "unleash the power",
    "supercharge your workflow",
    "supercharge your team",
    "seamlessly integrate",
    "seamlessly connects",
    "revolutionize the way",
    "game-changer for",
    "elevate your experience",
    "unlock the full potential",
    "next-generation platform",
];

/// Loads workspace design waivers from `.minicode/design_waivers.json`.
#[must_use]
pub fn load_design_waivers(workspace_root: &Path) -> Vec<DesignWaiver> {
    let path = workspace_root.join(DESIGN_WAIVERS_REL_PATH);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<DesignWaiver>>(&raw).unwrap_or_default()
}

/// Persists a reasoned waiver into `.minicode/design_waivers.json` (enforcing `MAX_DESIGN_WAIVERS`).
pub fn record_design_waiver(
    workspace_root: &Path,
    rule_id: &str,
    path_filter: &str,
    reason: &str,
) -> std::result::Result<Vec<DesignWaiver>, String> {
    let clean_rule = rule_id.trim().to_ascii_lowercase();
    let clean_path = path_filter.trim().replace('\\', "/");
    let clean_reason = reason.trim();
    if clean_rule.is_empty() || clean_reason.len() < 8 {
        return Err(
            "Waiver requires a non-empty `rule_id` and a concrete `reason` (>= 8 chars)."
                .to_string(),
        );
    }

    let mut waivers = load_design_waivers(workspace_root);
    if let Some(existing) = waivers
        .iter_mut()
        .find(|w| w.rule_id == clean_rule && w.path == clean_path)
    {
        existing.reason = clean_reason.to_string();
    } else {
        if waivers.len() >= MAX_DESIGN_WAIVERS {
            return Err(format!(
                "Maximum of {MAX_DESIGN_WAIVERS} design waivers already reached; fix findings instead of waiving more."
            ));
        }
        waivers.push(DesignWaiver {
            rule_id: clean_rule,
            path: clean_path,
            reason: clean_reason.to_string(),
        });
    }

    let full = workspace_root.join(DESIGN_WAIVERS_REL_PATH);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json_text = serde_json::to_string_pretty(&waivers).map_err(|e| e.to_string())?;
    std::fs::write(&full, json_text).map_err(|e| e.to_string())?;
    Ok(waivers)
}

fn is_waived(waivers: &[DesignWaiver], rule_id: &str, path: &str) -> bool {
    let norm_path = path.replace('\\', "/");
    waivers.iter().any(|w| {
        w.rule_id.eq_ignore_ascii_case(rule_id)
            && (w.path.is_empty() || w.path == "*" || norm_path.ends_with(&w.path))
    })
}

fn classify_taste_rule_priority(rule_id: &str, sev: TasteLintSeverity) -> AuditPriority {
    match (rule_id, sev) {
        ("component-modularity" | "fake-window-dots", _) => AuditPriority::P2,
        (_, TasteLintSeverity::Banned) => AuditPriority::P0,
        (_, TasteLintSeverity::Warn) => AuditPriority::P1,
    }
}

fn is_chart_exempt(exemptions: &[String], rule_id: &str) -> bool {
    let low = rule_id.to_ascii_lowercase();
    exemptions
        .iter()
        .any(|ex| ex == &low || ex.contains(&low) || low.contains(ex.as_str()))
}

/// Executes the full native Rust Impeccable + Taste v2.1 + `DESIGN.md` + Motion Finish Gate.
#[must_use]
pub fn run_design_finish_gate(
    workspace_root: &Path,
    target_paths: Option<&[String]>,
) -> DesignFinishGateReport {
    let waivers = load_design_waivers(workspace_root);
    let chart_exemptions = crate::blocks::unslop::load_unslop_chart_exemptions(workspace_root);
    let mut findings: Vec<DesignAuditFinding> = Vec::new();
    let mut files_scanned = 0usize;
    let mut section_files_total = 0usize;
    let mut section_files_card_heavy = 0usize;
    let mut first_section_path: Option<String> = None;

    let mut ui_files: Vec<(String, std::path::PathBuf)> = Vec::new();
    let mut skipped_non_ui_files: Vec<String> = Vec::new();
    if let Some(explicit) = target_paths.filter(|list| !list.is_empty()) {
        for raw in explicit {
            let candidate = if Path::new(raw).is_absolute() {
                std::path::PathBuf::from(raw)
            } else {
                workspace_root.join(raw)
            };
            let rel = candidate
                .strip_prefix(workspace_root)
                .unwrap_or(&candidate)
                .to_string_lossy()
                .replace('\\', "/");
            if candidate.is_file() && is_ui_source_file(&rel) {
                ui_files.push((rel, candidate));
            } else {
                skipped_non_ui_files.push(rel);
            }
        }
    } else {
        let walker = ignore::WalkBuilder::new(workspace_root)
            .hidden(true)
            .git_ignore(true)
            .max_depth(Some(8))
            .build();
        for entry in walker.flatten() {
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let full = entry.path().to_path_buf();
            let rel = full
                .strip_prefix(workspace_root)
                .unwrap_or(&full)
                .to_string_lossy()
                .replace('\\', "/");
            if is_ui_source_file(&rel) {
                ui_files.push((rel, full));
            }
        }
    }
    ui_files.sort_by(|a, b| a.0.cmp(&b.0));

    // 1. Static source linting (Taste v2.1 + Impeccable a11y + Motion-Skills + Copy-Lint)
    for (rel, full) in &ui_files {
        let Ok(content) = std::fs::read_to_string(full) else {
            continue;
        };
        files_scanned += 1;

        for tf in lint_ui_source(rel, &content) {
            if is_chart_exempt(&chart_exemptions, tf.rule_id) {
                continue;
            }
            let priority = classify_taste_rule_priority(tf.rule_id, tf.severity);
            let waived = is_waived(&waivers, tf.rule_id, rel);
            findings.push(DesignAuditFinding {
                priority,
                rule_id: tf.rule_id.to_string(),
                path: rel.clone(),
                line: tf.line,
                message: tf.message,
                fix_hint: tf.fix_hint.to_string(),
                waived,
            });
        }

        // Track uniform card-container monotony across section modules (`*Section.*` or `/sections/*`)
        let lower_rel = rel.to_ascii_lowercase();
        let is_section_component = lower_rel.contains("/sections/")
            || lower_rel.ends_with("section.tsx")
            || lower_rel.ends_with("section.jsx")
            || lower_rel.ends_with("section.vue")
            || lower_rel.ends_with("section.svelte");
        if is_section_component {
            section_files_total += 1;
            if first_section_path.is_none() {
                first_section_path = Some(rel.clone());
            }
            let lower_body = content.to_ascii_lowercase();
            let card_box_count = lower_body.matches("<panel").count()
                + lower_body.matches("panel-raised").count()
                + lower_body.matches("class=\"panel").count()
                + lower_body.matches("classname=\"panel").count()
                + lower_body.matches("rounded-lg border").count()
                + lower_body.matches("rounded-xl border").count()
                + lower_body.matches("rounded-2xl border").count();
            if card_box_count >= 2 {
                section_files_card_heavy += 1;
            }
        }

        // Prose humanizer check (`blader/humanizer`) for immediate-rewrite AI staging clichés in UI copy
        if matches!(
            Path::new(rel)
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("tsx" | "jsx" | "html" | "htm" | "vue" | "svelte" | "astro")
        ) && !is_chart_exempt(&chart_exemptions, "ai-prose-tell")
        {
            let humanizer = crate::blocks::unslop::audit_prose_humanizer(&content);
            if let Some(first_rewrite) = humanizer.findings.into_iter().find(|hf| {
                hf.severity == crate::blocks::unslop::HumanizerSeverity::ImmediateRewrite
            }) {
                let waived = is_waived(&waivers, "ai-prose-tell", rel);
                findings.push(DesignAuditFinding {
                    priority: AuditPriority::P2,
                    rule_id: "ai-prose-tell".to_string(),
                    path: rel.clone(),
                    line: first_rewrite.line,
                    message: format!(
                        "AI writing cliché (`{}`) detected in UI prose ({}).",
                        first_rewrite.pattern, first_rewrite.category
                    ),
                    fix_hint: first_rewrite.suggestion,
                    waived,
                });
            }
        }

        // Copy-lint check for stock AI marketing clichés (at most 1 summary finding per file)
        for (idx, line) in content.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            if let Some(&tell) = STOCK_AI_COPY_TELLS.iter().find(|t| lower.contains(**t)) {
                let waived = is_waived(&waivers, "stock-ai-copy", rel);
                findings.push(DesignAuditFinding {
                    priority: AuditPriority::P1,
                    rule_id: "stock-ai-copy".to_string(),
                    path: rel.clone(),
                    line: idx + 1,
                    message: format!("Stock AI cliché copy (`{tell}`) detected."),
                    fix_hint: "Replace vague hype copy with concrete domain specifics, metrics, or verbs describing exact user outcomes.".to_string(),
                    waived,
                });
                break;
            }
        }
    }

    // 2. DESIGN.md WCAG 2.1 Contrast Verification
    let design_md = parse_workspace_design_md(workspace_root);
    if let Some(ref src_path) = design_md.source_path {
        let pairs = [
            (
                "primary ink/ground",
                design_md.ink_hex.as_deref(),
                design_md.ground_hex.as_deref(),
            ),
            (
                "muted ink/ground",
                design_md.ink_muted_hex.as_deref(),
                design_md.ground_hex.as_deref(),
            ),
            (
                "accent_ink/accent",
                design_md.accent_ink_hex.as_deref(),
                design_md.accent_hex.as_deref(),
            ),
        ];
        for (pair_label, fg_opt, bg_opt) in pairs {
            if let (Some(fg), Some(bg)) = (fg_opt, bg_opt) {
                if let Some(rep) = check_wcag_contrast(fg, bg) {
                    if !rep.level.passes_normal_text() {
                        let waived = is_waived(&waivers, "wcag-contrast-fail", src_path);
                        let hint = match rep.suggested_fg {
                            Some(ref fix) => format!(
                                "Adjust foreground from `{}` to `{}` (or darken/lighten background) to achieve >= 4.5:1 WCAG AA contrast.",
                                rep.fg_hex, fix
                            ),
                            None => "Increase luminance separation to >= 4.5:1 (WCAG AA normal text).".to_string(),
                        };
                        findings.push(DesignAuditFinding {
                            priority: AuditPriority::P0,
                            rule_id: "wcag-contrast-fail".to_string(),
                            path: src_path.clone(),
                            line: 1,
                            message: format!(
                                "`DESIGN.md` {pair_label} pair ({} on {}) has {:.2}:1 contrast ({}).",
                                rep.fg_hex,
                                rep.bg_hex,
                                rep.ratio,
                                rep.level.label()
                            ),
                            fix_hint: hint,
                            waived,
                        });
                    }
                }
            }
        }

        // 3. DESIGN.md token drift (rogue hardcoded hexes not listed in DESIGN.md)
        if target_paths.is_none() {
            let extracted = extract_workspace_design_tokens(workspace_root);
            if extracted.undocumented_hexes.len() >= 3 {
                let sample = extracted
                    .undocumented_hexes
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                let waived = is_waived(&waivers, "design-md-hex-drift", src_path);
                findings.push(DesignAuditFinding {
                    priority: AuditPriority::P2,
                    rule_id: "design-md-hex-drift".to_string(),
                    path: src_path.clone(),
                    line: 1,
                    message: format!(
                        "{} hardcoded hex colors in UI files are absent from `{src_path}` ({sample}).",
                        extracted.undocumented_hexes.len()
                    ),
                    fix_hint: "Normalize stray hardcoded hex values onto semantic CSS variables declared in `DESIGN.md`, or register intentional brand tokens.".to_string(),
                    waived,
                });
            }
        }
    }

    // 4. Unified Unslop 24-Point Doctor + Workspace Section Rhythm Check (whole-workspace gate)
    let mut unslop_score: Option<u8> = None;
    let mut unslop_verdict: Option<String> = None;
    if target_paths.is_none() && files_scanned > 0 {
        let unslop = crate::blocks::unslop::run_unslop_audit(workspace_root);
        if unslop.files_scanned > 0 {
            unslop_score = Some(unslop.score_out_of_24);
            unslop_verdict = Some(unslop.verdict_label().to_string());
            for uf in unslop.findings {
                let rule_id = format!("unslop-{}", uf.dimension.slug());
                if is_chart_exempt(&chart_exemptions, &rule_id) {
                    continue;
                }
                let already_covered = findings
                    .iter()
                    .any(|f| f.path == uf.path && f.line == uf.line);
                if already_covered {
                    continue;
                }
                let priority = match uf.dimension {
                    crate::blocks::unslop::UnslopDimension::DeadControls
                    | crate::blocks::unslop::UnslopDimension::PlaceholderCopy => AuditPriority::P0,
                    crate::blocks::unslop::UnslopDimension::HardcodedStyleSprawl => {
                        AuditPriority::P2
                    }
                    _ => AuditPriority::P1,
                };
                let waived = is_waived(&waivers, &rule_id, &uf.path);
                findings.push(DesignAuditFinding {
                    priority,
                    rule_id,
                    path: uf.path,
                    line: uf.line,
                    message: format!("[Unslop {}] {}", uf.dimension.label(), uf.message),
                    fix_hint: uf.fix_hint,
                    waived,
                });
            }
        }

        if section_files_total >= 6
            && section_files_card_heavy.saturating_mul(4) >= section_files_total.saturating_mul(3)
            && !is_chart_exempt(&chart_exemptions, "uniform-card-fatigue")
        {
            let target_rel =
                first_section_path.unwrap_or_else(|| "src/components/sections".to_string());
            let waived = is_waived(&waivers, "uniform-card-fatigue", &target_rel);
            findings.push(DesignAuditFinding {
                priority: AuditPriority::P1,
                rule_id: "uniform-card-fatigue".to_string(),
                path: target_rel,
                line: 1,
                message: format!(
                    "Uniform card-box monotony: {}/{} landing sections repeat nested bordered card/panel containers.",
                    section_files_card_heavy, section_files_total
                ),
                fix_hint: "Break section rhythm across the page: alternate open borderless editorial bands, full-bleed typographic splits, shared-hairline data ledgers, and at most 1-2 contained interactive showcases instead of boxing every section.".to_string(),
                waived,
            });
        }
    }

    findings.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.line.cmp(&b.line))
    });

    let mut p0_count = 0usize;
    let mut p1_count = 0usize;
    let mut p2_count = 0usize;
    let mut p3_count = 0usize;
    let mut score: u8 = 100;

    for f in &findings {
        if f.waived {
            continue;
        }
        match f.priority {
            AuditPriority::P0 => p0_count += 1,
            AuditPriority::P1 => p1_count += 1,
            AuditPriority::P2 => p2_count += 1,
            AuditPriority::P3 => p3_count += 1,
        }
        score = score.saturating_sub(f.priority.deduction());
    }

    let passed = p0_count == 0 && score >= 75;
    DesignFinishGateReport {
        passed,
        score,
        files_scanned,
        p0_count,
        p1_count,
        p2_count,
        p3_count,
        active_waivers: waivers.len(),
        unslop_score,
        unslop_verdict,
        skipped_non_ui_files,
        findings,
    }
}

/// Formats a `DesignFinishGateReport` into a crisp human & agent-readable Markdown verdict.
#[must_use]
pub fn format_finish_gate_report(report: &DesignFinishGateReport) -> String {
    let verdict = match report.passed {
        true => "GATE: PASS",
        false => "GATE: FAIL",
    };
    let skipped_note = if report.skipped_non_ui_files.is_empty() {
        String::new()
    } else {
        let sample = report
            .skipped_non_ui_files
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            " | **Skipped (non-UI):** {} (`{}`)",
            report.skipped_non_ui_files.len(),
            sample
        )
    };
    let unslop_note = match (report.unslop_score, report.unslop_verdict.as_deref()) {
        (Some(us), Some(uv)) => format!(" | **Unslop Doctor:** {us}/24 ({uv})"),
        _ => String::new(),
    };
    let mut out = format!(
        "### {verdict} — Design Quality Score: {}/100\n\
         - **Files Scanned:** {} | **Blocking (P0):** {} | **Major (P1):** {} | **Polish (P2):** {} | **Advisory (P3):** {} | **Waivers:** {}/{}{}{}\n",
        report.score,
        report.files_scanned,
        report.p0_count,
        report.p1_count,
        report.p2_count,
        report.p3_count,
        report.active_waivers,
        MAX_DESIGN_WAIVERS,
        unslop_note,
        skipped_note,
    );

    if report.findings.is_empty() {
        out.push_str("\nNo design, accessibility, anti-slop, contrast, or motion defects found.\n");
        return out;
    }

    out.push('\n');
    for f in report.findings.iter().take(24) {
        let waive_tag = if f.waived { " [WAIVED]" } else { "" };
        out.push_str(&format!(
            "- **[{}]{}** `{}` ({}:L{}): {} — _Fix:_ {}\n",
            f.priority.badge(),
            waive_tag,
            f.rule_id,
            f.path,
            f.line,
            f.message,
            f.fix_hint
        ));
    }
    if report.findings.len() > 24 {
        out.push_str(&format!(
            "\n...and {} additional findings (fix P0/P1 issues first and re-run `design_audit(action=\"gate\")`).\n",
            report.findings.len() - 24
        ));
    }
    out
}

/// All 18 algebraic design steering & evaluation modes from `pbakaus/impeccable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignSteerMode {
    Audit,
    Critique,
    Polish,
    Bolder,
    Quieter,
    Distill,
    Clarify,
    Delight,
    Harden,
    Optimize,
    Normalize,
    Extract,
    Typeset,
    Layout,
    Colorize,
    Animate,
    Adapt,
    Overdrive,
}

impl DesignSteerMode {
    /// Parses a steering mode string cleanly (zero regex, case-insensitive).
    #[must_use]
    pub fn parse_mode(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "audit" => Some(Self::Audit),
            "critique" => Some(Self::Critique),
            "polish" => Some(Self::Polish),
            "bolder" | "bold" => Some(Self::Bolder),
            "quieter" | "quiet" | "calm" => Some(Self::Quieter),
            "distill" | "simplify" => Some(Self::Distill),
            "clarify" | "copy" | "microcopy" => Some(Self::Clarify),
            "delight" | "microinteractions" => Some(Self::Delight),
            "harden" | "resilience" | "edge_cases" => Some(Self::Harden),
            "optimize" | "performance" | "perf" => Some(Self::Optimize),
            "normalize" | "consistency" => Some(Self::Normalize),
            "extract" | "tokens" => Some(Self::Extract),
            "typeset" | "typography" => Some(Self::Typeset),
            "layout" | "spatial" | "grid" => Some(Self::Layout),
            "colorize" | "color" | "palette" => Some(Self::Colorize),
            "animate" | "motion" => Some(Self::Animate),
            "adapt" | "responsive" | "mobile" => Some(Self::Adapt),
            "overdrive" | "maximalist" => Some(Self::Overdrive),
            _ => None,
        }
    }

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Audit => "audit",
            Self::Critique => "critique",
            Self::Polish => "polish",
            Self::Bolder => "bolder",
            Self::Quieter => "quieter",
            Self::Distill => "distill",
            Self::Clarify => "clarify",
            Self::Delight => "delight",
            Self::Harden => "harden",
            Self::Optimize => "optimize",
            Self::Normalize => "normalize",
            Self::Extract => "extract",
            Self::Typeset => "typeset",
            Self::Layout => "layout",
            Self::Colorize => "colorize",
            Self::Animate => "animate",
            Self::Adapt => "adapt",
            Self::Overdrive => "overdrive",
        }
    }

    /// Returns the concrete Impeccable engineering playbook for this steering mode.
    #[must_use]
    pub const fn playbook(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Audit => (
                "Technical Frontend Audit (P0–P3)",
                &[
                    "Run `design_audit(action=\"gate\")` and resolve all P0 accessibility, contrast, and anti-slop defects first.",
                    "Verify keyboard tab order, visible `:focus-visible` rings, semantic landmarks (`<main>`, `<nav>`, `<header>`), and image `alt` attributes.",
                    "Inspect desktop (1440px), tablet (768px), and mobile (390px) viewports via `MiniBrowse` for overflow, clipping, and touch targets >= 44px.",
                ],
            ),
            Self::Critique => (
                "Design-Director UX Heuristic Critique",
                &[
                    "Evaluate against Nielsen's 10 heuristics: system status visibility, real-world mental model match, user control/undo, error prevention, and recognition over recall.",
                    "Run the 3-second squint test: is the primary action, focal hierarchy, and reading path unmistakable without reading fine print?",
                    "Rank every critique from P0 (usability blocker) to P3 (polish), citing exact components and concrete redesign moves.",
                ],
            ),
            Self::Polish => (
                "Final Production Polish Sweep",
                &[
                    "Check optical alignment of icons vs text baselines, concentric nested radii (`inner = outer - padding`), and matched sibling card bottom edges.",
                    "Verify hover, active, focus-visible, disabled, loading, and empty states on every interactive control.",
                    "Eliminate stray margins, inconsistent gap rhythm, and residual placeholder or debug text.",
                ],
            ),
            Self::Bolder => (
                "Bolder Visual Distinction (Anti-Timid)",
                &[
                    "Increase display-to-body type contrast (tighter `-0.035em` display tracking, decisive scale jump, <= 2-line hero headline).",
                    "Replace timid gray-on-gray card uniformity with a bold focal split, stark ink-on-ground contrast, and one unmistakable signature interactive artifact (`data-ui=\"true\"`).",
                    "Keep color discipline intact: bold means stronger hierarchy and composition, NOT rainbow gradients or neon clutter.",
                ],
            ),
            Self::Quieter => (
                "Quieter Restraint & Calm Chrome",
                &[
                    "Strip heavy box shadows, glowing halos, redundant badges, and competing accent hues until <= 5% of the viewport carries accent color.",
                    "Increase negative space, soften chrome borders to whisper-quiet `1px` hairlines, and constrain prose measure to `55ch–65ch`.",
                    "Use calm typographic weight and spacing for grouping instead of boxing every element inside nested cards.",
                ],
            ),
            Self::Distill => (
                "Distill to Core Utility",
                &[
                    "Delete redundant helper paragraphs, decorative icons, duplicate CTAs, and low-value metadata pills that do not guide a user decision.",
                    "Collapse fragmented multi-panel chrome into one clear primary workspace with progressive disclosure for secondary options.",
                    "Limit summary KPI cards to <= 3 scannable data points aligned with `tabular-nums`.",
                ],
            ),
            Self::Clarify => (
                "Clarify UX Copy & Microcopy",
                &[
                    "Replace vague verbs (`Submit`, `Click here`, `Learn more`, `Supercharge`) with exact user-outcome labels (`Export CSV`, `Inspect Blast Radius`, `Create API Key`).",
                    "Make error messages actionable: state what failed, why, and the immediate next step to recover.",
                    "Align terminology across headings, buttons, tooltips, and empty states so one concept always has one name.",
                ],
            ),
            Self::Delight => (
                "Purposeful Micro-Interactions & Delight",
                &[
                    "Use `design_motion(action=\"spring\")` or `design_motion(action=\"curves\")` to give tactile feedback on toggles, confirmations, copy-to-clipboard, and transitions.",
                    "Keep micro-feedback crisp (`140–240ms`), GPU-composited (`transform`/`opacity`), and gated cleanly under `prefers-reduced-motion`.",
                    "Never delay core task completion with slow theatrical animations.",
                ],
            ),
            Self::Harden => (
                "Production Edge-Case & Resilience Hardening",
                &[
                    "Stress-test long names/URLs (`min-w-0 truncate` / `break-words`), zero-item empty states, 1000-row lists, slow/failing network calls, and double-click submission guards.",
                    "Use CSS logical properties (`ms-*`/`me-*`, `ps-*`/`pe-*`, `text-start`) so i18n text expansion (+35%) and RTL locales never break layout.",
                    "Trap focus properly inside dialogs (`Escape` closes, focus returns to trigger) and enforce `>= 44x44px` touch targets.",
                ],
            ),
            Self::Optimize => (
                "UI Rendering & Motion Performance",
                &[
                    "Eliminate `transition-all` and layout-thrashing animations (`width`/`height`/`top`/`left`/`margin`/`padding`); animate `transform` and `opacity` only.",
                    "Reserve explicit `width`/`height` or `aspect-ratio` on images/media (`loading=\"lazy\"` below fold) to guarantee zero CLS layout shifts.",
                    "Virtualize large lists, avoid synchronous layout read-write thrashing, and trim unused heavy webfont weights.",
                ],
            ),
            Self::Normalize => (
                "Normalize to Project Design System (`DESIGN.md`)",
                &[
                    "Run `design_system(action=\"extract_tokens\")` to locate rogue hardcoded hex colors, off-scale radii, and ad-hoc font sizes.",
                    "Map every stray color/radius/font onto the semantic variables declared in `DESIGN.md` and Tailwind v4 `@theme`.",
                    "Unify button heights, input padding, icon stroke weights, and border tones across all screens.",
                ],
            ),
            Self::Extract => (
                "Extract Reusable Tokens & Design System",
                &[
                    "Run `design_system(action=\"extract_tokens\")` to inventory live hex colors, CSS custom properties, and font stacks across the repo.",
                    "Consolidate repeated visual patterns into a 9-section `DESIGN.md` plus a single source-of-truth `@theme` / `:root` token stylesheet.",
                    "Extract duplicated UI primitives (`Button`, `Badge`, `Panel`, `Table`) with clean variant props instead of copy-pasted utility strings.",
                ],
            ),
            Self::Typeset => (
                "Typography & Scale Refinement",
                &[
                    "Pair at most 2 intentional font families (plus monospace for code/IDs) and ensure every `@fontsource*` package is imported.",
                    "Tighten display tracking (`-0.025em` to `-0.04em`) and line-height (`0.98–1.08`), keep hero `<h1> <= 2` lines, and keep body prose at `1.55–1.65` line-height.",
                    "Apply `font-variant-numeric: tabular-nums` to all metrics, prices, timestamps, and numeric table columns.",
                ],
            ),
            Self::Layout => (
                "Spatial Composition & Grid Discipline",
                &[
                    "Enforce symmetric outer viewport margins, consistent 8px vertical spacing rhythm, and clear visual grouping via proximity rather than excess borders.",
                    "Eliminate lopsided tall sections (>= 42% empty width) and ragged sibling card bottoms (`h-full flex flex-col justify-between`).",
                    "Design asymmetric intentional splits (e.g. 7/5 or 8/4 bento) where content density matches column proportion.",
                ],
            ),
            Self::Colorize => (
                "Color System & WCAG Contrast Calibration",
                &[
                    "Follow the 85/10/5 rule: 85% quiet primary ground, 10% elevated surface, <= 5% single deliberate accent hue.",
                    "Verify every foreground/background pair with `design_audit(action=\"contrast\", fg=..., bg=...)` to ensure >= 4.5:1 AA normal text (>= 7:1 AAA primary ink).",
                    "Reserve semantic red/amber/emerald hues strictly for real error/warning/success states.",
                ],
            ),
            Self::Animate => (
                "Purposeful Motion & Choreography",
                &[
                    "Use `design_motion(action=\"curves\")` and `design_motion(action=\"spring\")` for natural deceleration/overshoot — never stiff linear entrances.",
                    "Choreograph related elements in a single timeline with `35–55ms` staggers (capped `<= 380ms` total) and exits ~35% faster than entrances.",
                    "Always include a `(prefers-reduced-motion: reduce)` fallback and revert `gsap.context()` / `useGSAP()` cleanly.",
                ],
            ),
            Self::Adapt => (
                "Multi-Viewport Responsive Adaptation",
                &[
                    "Audit at `1440px` desktop, `768px` tablet, and `390px` mobile with `>= 16px` horizontal viewport padding and zero horizontal scroll overflow.",
                    "Convert wide tables into sticky-first-column horizontal scroll containers or stacked mobile ledger rows; collapse desktop sidebars into accessible drawers.",
                    "Ensure mobile touch targets are `>= 44x44px` with comfortable tap separation.",
                ],
            ),
            Self::Overdrive => (
                "High-Ambition Flagship Visual Overdrive",
                &[
                    "Elevate a flagship surface with bespoke interactive WebGL/Canvas/SVG craft, ScrollTrigger choreography (`gsap-scrolltrigger`), or tactile live product sandboxes while preserving legibility and 60fps.",
                    "Budget GPU/shader cost (`devicePixelRatio <= 2`, compositor transforms only) and always provide a graceful static reduced-motion view.",
                    "Keep anti-slop discipline strict: high craft means bespoke engineering, never chaotic clutter or broken contrast.",
                ],
            ),
        }
    }
}

/// Renders an Impeccable steering brief grounded in the workspace's active `DESIGN.md` and art direction.
#[must_use]
pub fn format_steer_playbook(workspace_root: &Path, mode: DesignSteerMode) -> String {
    let (title, steps) = mode.playbook();
    let design_md = parse_workspace_design_md(workspace_root);
    let mut out = format!(
        "### Impeccable Steering Mode: `{}` — {title}\n",
        mode.slug()
    );

    if let Some(ref src) = design_md.source_path {
        out.push_str(&format!(
            "- **Active Design System:** `{src}` (ground: `{}`, ink: `{}`, accent: `{}`)\n",
            design_md.ground_hex.as_deref().unwrap_or("unspecified"),
            design_md.ink_hex.as_deref().unwrap_or("unspecified"),
            design_md.accent_hex.as_deref().unwrap_or("unspecified"),
        ));
    } else {
        out.push_str("- **Active Design System:** None yet — run `design_system(action=\"list_presets\")` or `design_system(action=\"apply_preset\", preset=\"...\")` to lock tokens in `DESIGN.md`.\n");
    }

    out.push_str("\n**Execution Checklist:**\n");
    for (idx, step) in steps.iter().enumerate() {
        out.push_str(&format!("{}. {step}\n", idx + 1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_design_finish_gate_catches_p0_a11y_contrast_slop_and_respects_max_5_waivers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();

        // Write a failing DESIGN.md (low contrast gray on white)
        std::fs::write(
            root.join("DESIGN.md"),
            "---\ncolors:\n  ground: \"#FFFFFF\"\n  ink: \"#CCCCCC\"\n---\n",
        )
        .unwrap();

        // Write a UI file with P0 placeholder + img-missing-alt + div-click-handler + P1 stock-ai-copy + transition-all
        std::fs::write(
            root.join("src/Hero.tsx"),
            r#"
export function Hero() {
  return (
    <div onClick={() => console.log('go')}>
      <img src="/hero.png" />
      <h1>Supercharge your workflow with Lorem ipsum</h1>
      <button className="transition-all outline-none">Go</button>
    </div>
  );
}
"#,
        )
        .unwrap();

        let report = run_design_finish_gate(root, None);
        assert!(!report.passed, "Expected GATE: FAIL on P0 findings");
        assert!(report.p0_count >= 4);
        assert!(report.p1_count >= 2);
        let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
        assert!(ids.contains(&"wcag-contrast-fail"));
        assert!(ids.contains(&"placeholder-data"));
        assert!(ids.contains(&"img-missing-alt"));
        assert!(ids.contains(&"div-click-handler"));
        assert!(ids.contains(&"stock-ai-copy"));
        assert!(ids.contains(&"outline-none-no-focus"));

        // Waiving works up to MAX_DESIGN_WAIVERS (5), 6th waiver is rejected
        for i in 0..MAX_DESIGN_WAIVERS {
            record_design_waiver(
                root,
                &format!("rule-{i}"),
                "src/Hero.tsx",
                "Intentional legacy fixture during staged migration",
            )
            .expect("within max waivers");
        }
        let err = record_design_waiver(
            root,
            "rule-overflow",
            "src/Hero.tsx",
            "Attempt to exceed max 5 waivers",
        )
        .unwrap_err();
        assert!(err.contains("Maximum of 5"));
    }

    #[test]
    fn test_all_18_impeccable_steer_modes_parse_and_render() {
        let dir = tempfile::tempdir().expect("tempdir");
        for slug in [
            "audit",
            "critique",
            "polish",
            "bolder",
            "quieter",
            "distill",
            "clarify",
            "delight",
            "harden",
            "optimize",
            "normalize",
            "extract",
            "typeset",
            "layout",
            "colorize",
            "animate",
            "adapt",
            "overdrive",
        ] {
            let mode = DesignSteerMode::parse_mode(slug)
                .unwrap_or_else(|| panic!("Mode '{slug}' must parse"));
            assert_eq!(mode.slug(), slug);
            let text = format_steer_playbook(dir.path(), mode);
            assert!(text.contains("Execution Checklist:"));
        }
    }

    #[test]
    fn test_minitest7_design_audit_reports_skipped_non_ui_explicit_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join("src/data")).unwrap();
        std::fs::write(
            root.join("src/Hero.tsx"),
            "export function Hero() { return <main><h1>minicode</h1></main>; }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/data/metrics.ts"),
            "export const METRICS = [1, 2, 3];\n",
        )
        .unwrap();

        let paths = vec![
            "src/Hero.tsx".to_string(),
            "src/data/metrics.ts".to_string(),
        ];
        let report = run_design_finish_gate(root, Some(&paths));
        assert_eq!(report.files_scanned, 1);
        assert_eq!(report.skipped_non_ui_files, vec!["src/data/metrics.ts"]);
        let formatted = format_finish_gate_report(&report);
        assert!(
            formatted.contains("Skipped (non-UI):"),
            "Expected skipped non-UI count in report:\n{}",
            formatted
        );
    }

    #[test]
    fn test_minitest11_unified_gate_catches_ai_slop_fonts_grid_glow_header_bleed_and_card_fatigue()
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join("src/components/sections")).unwrap();

        // Reproduce minitest11's exact AI-slop CSS: Space Grotesk + Inter + dark hairline grid + radial glow
        std::fs::write(
            root.join("src/index.css"),
            r#"@import '@fontsource-variable/inter';
@import '@fontsource-variable/space-grotesk';
@import '@fontsource-variable/jetbrains-mono';
@import 'tailwindcss';

html { background-color: #090a0c; color-scheme: dark; }
.hairline-grid {
  background-image: linear-gradient(to right, #22262e 1px, transparent 1px),
    linear-gradient(to bottom, #22262e 1px, transparent 1px);
  background-size: 64px 64px;
}
.field-glow {
  background-image: radial-gradient(ellipse 70% 55% at 50% 0%, #54ffc4 0%, transparent 72%);
}
"#,
        )
        .unwrap();

        // Reproduce minitest11's translucent fixed header bleed (`bg-ground/85`)
        std::fs::write(
            root.join("src/components/SiteHeader.tsx"),
            r#"export function SiteHeader() {
  return <header className="fixed top-0 left-0 right-0 z-50 bg-ground/85 backdrop-blur-md">minicode</header>;
}
"#,
        )
        .unwrap();

        // Reproduce fake 3-dot macOS chrome + 6 uniform bordered-card sections
        std::fs::write(
            root.join("src/components/sections/HeroSection.tsx"),
            r#"export function HeroSection() {
  return (
    <section>
      <div className="flex items-center gap-1.5">
        <span className="h-2.5 w-2.5 rounded-full bg-zinc-700" />
        <span className="h-2.5 w-2.5 rounded-full bg-zinc-700" />
        <span className="h-2.5 w-2.5 rounded-full bg-zinc-700" />
      </div>
      <Panel><div className="panel-raised">Hero</div></Panel>
    </section>
  );
}
"#,
        )
        .unwrap();

        for name in [
            "EvidenceSection",
            "SwarmSection",
            "CodeIntelSection",
            "SecuritySection",
            "ToolsSection",
        ] {
            std::fs::write(
                root.join(format!("src/components/sections/{name}.tsx")),
                format!(
                    "export function {name}() {{ return <section><Panel><div className=\"panel-raised\">{name}</div></Panel></section>; }}\n"
                ),
            )
            .unwrap();
        }

        let report = run_design_finish_gate(root, None);
        let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
        assert!(
            ids.contains(&"ai-commodity-font"),
            "Expected ai-commodity-font in {:?}",
            ids
        );
        assert!(
            ids.contains(&"ai-dark-grid-glow"),
            "Expected ai-dark-grid-glow in {:?}",
            ids
        );
        assert!(
            ids.contains(&"header-translucent-bleed"),
            "Expected header-translucent-bleed in {:?}",
            ids
        );
        assert!(
            ids.contains(&"fake-window-dots"),
            "Expected fake-window-dots in {:?}",
            ids
        );
        assert!(
            ids.contains(&"uniform-card-fatigue"),
            "Expected uniform-card-fatigue in {:?}",
            ids
        );
        assert!(
            report.score < 80,
            "AI-slop landing page must never score 100/100; got {}",
            report.score
        );
        assert!(
            report.unslop_score.is_some(),
            "Unified finish gate must run and attach Unslop 24-pt score"
        );
        let md = format_finish_gate_report(&report);
        assert!(md.contains("Unslop Doctor:"));

        // Explicit `.unslop-anything/chart.md` exemption suppresses intentionally approved tokens/rules
        std::fs::create_dir_all(root.join(".unslop-anything")).unwrap();
        std::fs::write(
            root.join(".unslop-anything/chart.md"),
            "# Brand Chart\n- `ai-commodity-font`: Brand mandates Space Grotesk + Inter.\n",
        )
        .unwrap();
        let exempted_report = run_design_finish_gate(root, None);
        assert!(
            !exempted_report
                .findings
                .iter()
                .any(|f| f.rule_id == "ai-commodity-font"),
            "chart.md must exempt approved rules inside unified design_audit gate"
        );
    }
}
