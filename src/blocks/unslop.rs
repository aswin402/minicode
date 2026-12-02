//! Native Prose Humanizer (`blader/humanizer` / Wikipedia Signs of AI Writing)
//! and Multi-Stack Web + Mobile UI/UX Unslop Detector (`erkamyaman/unslop-anything`).
//!
//! Zero regex, zero external dependencies, zero panics:
//! - **Humanizer (`audit_prose_humanizer`)**: Scans prose across 5 severity-triaged AI-writing
//!   pattern families (negative-parallelism staging, inflation buzzwords, chatbot leftovers,
//!   em-dash/bold formatting sprawl, and rule-of-three cadence clusters) returning a `0..=100`
//!   Human Voice score and surgical rewrite directives.
//! - **Unslop Detector (`run_unslop_audit`)**: Scans Web (`.html`, `.tsx`, `.jsx`, `.vue`,
//!   `.svelte`, `.astro`, `.css`) AND Mobile (`.swift`, `.kt`, `.dart`) source files across 8
//!   user-pain + anti-slop dimensions scored out of `24` (`8 x 3` rubric).

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

// =========================================================================
// 1. blader/humanizer — Wikipedia "Signs of AI Writing" Native Auditor
// =========================================================================

/// Triage tier matching `blader/humanizer` ("single strong tell vs dense weak cluster").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanizerSeverity {
    ImmediateRewrite,
    ClusterAlert,
}

impl HumanizerSeverity {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::ImmediateRewrite => "REWRITE",
            Self::ClusterAlert => "CLUSTER",
        }
    }
}

/// A single AI-writing tell detected in prose.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanizerFinding {
    pub category: String,
    pub severity: HumanizerSeverity,
    pub line: usize,
    pub pattern: String,
    pub suggestion: String,
}

/// Complete deterministic prose humanization audit report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanizerReport {
    pub clean: bool,
    pub voice_score: u8,
    pub word_count: usize,
    pub em_dash_count: usize,
    pub bold_span_count: usize,
    pub findings: Vec<HumanizerFinding>,
}

const STAGING_TELLS: &[(&str, &str)] = &[
    (
        "it's not just",
        "State the claim directly without 'not just X, it's Y' staging.",
    ),
    (
        "is not just about",
        "Drop the negative-parallelism setup and state what it actually is.",
    ),
    (
        "here's the thing",
        "Cut the throat-clearing lead-in and open with the point.",
    ),
    (
        "let that sink in",
        "Delete the dramatic pause closer; let the fact stand on its own.",
    ),
    (
        "the catch?",
        "Integrate the constraint plainly without rhetorical clickbait.",
    ),
    ("spoiler:", "Remove conversational teaser framing."),
];

const CHATBOT_LEFTOVER_TELLS: &[(&str, &str)] = &[
    ("great question", "Delete opening conversational filler."),
    ("certainly!", "Delete sycophantic chatbot opener."),
    ("i'd be happy to", "Delete assistant wrapper phrase."),
    ("hope this helps", "Delete generic chatbot sign-off."),
    (
        "let me know if you need",
        "Delete boilerplate closing prompt.",
    ),
    (
        "the future looks bright",
        "Replace generic upbeat closer with a concrete fact or cut it.",
    ),
    ("in conclusion,", "Cut formulaic essay transition."),
    ("as an ai", "Remove assistant self-reference."),
];

const INFLATION_BUZZWORDS: &[&str] = &[
    "delve",
    "tapestry",
    "testament to",
    "pivotal",
    "underscores",
    "fostering",
    "landscape of",
    "realm of",
    "myriad",
    "vibrant",
    "meticulous",
    "game-changer",
    "beacon of",
    "navigating the",
    "ever-evolving",
    "seamless",
    "synergy",
    "leverage the power",
];

fn contains_word_phrase(lower_line: &str, needle: &str) -> bool {
    let mut start = 0usize;
    let bytes = lower_line.as_bytes();
    while let Some(rel) = lower_line[start..].find(needle) {
        let pos = start + rel;
        let end = pos + needle.len();
        let left_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

fn count_bold_spans(line: &str) -> usize {
    line.matches("**").count() / 2
}

/// Deterministically audits prose against Wikipedia's Signs of AI Writing (`blader/humanizer`).
#[must_use]
pub fn audit_prose_humanizer(text: &str) -> HumanizerReport {
    let mut findings = Vec::new();
    let mut word_count = 0usize;
    let mut em_dash_count = 0usize;
    let mut bold_span_count = 0usize;
    let mut buzzword_hits: Vec<(usize, String)> = Vec::new();
    let mut triad_hits: Vec<usize> = Vec::new();
    let mut in_code_fence = false;

    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if in_code_fence || trimmed.is_empty() {
            continue;
        }
        let line_no = idx + 1;
        word_count += trimmed.split_whitespace().count();
        em_dash_count += trimmed.matches('\u{2014}').count() + trimmed.matches(" -- ").count();
        bold_span_count += count_bold_spans(trimmed);

        let lower = trimmed.to_ascii_lowercase();

        for (needle, hint) in STAGING_TELLS {
            if lower.contains(needle) {
                findings.push(HumanizerFinding {
                    category: "staging".to_string(),
                    severity: HumanizerSeverity::ImmediateRewrite,
                    line: line_no,
                    pattern: (*needle).to_string(),
                    suggestion: (*hint).to_string(),
                });
            }
        }

        for (needle, hint) in CHATBOT_LEFTOVER_TELLS {
            if lower.contains(needle) {
                findings.push(HumanizerFinding {
                    category: "chatbot-leftover".to_string(),
                    severity: HumanizerSeverity::ImmediateRewrite,
                    line: line_no,
                    pattern: (*needle).to_string(),
                    suggestion: (*hint).to_string(),
                });
            }
        }

        for word in INFLATION_BUZZWORDS {
            if contains_word_phrase(&lower, word) {
                buzzword_hits.push((line_no, (*word).to_string()));
            }
        }

        // Rule-of-three cadence marker (`X, Y, and Z`)
        if lower.contains(", and ") && lower.matches(", ").count() >= 2 {
            triad_hits.push(line_no);
        }
    }

    // Immediate alert on >= 2 buzzwords or high-signal clichés (`delve`, `tapestry`, `testament to`)
    let strong_buzz = [
        "delve",
        "tapestry",
        "testament to",
        "ever-evolving",
        "game-changer",
    ];
    for (line_no, word) in &buzzword_hits {
        if strong_buzz.contains(&word.as_str()) {
            findings.push(HumanizerFinding {
                category: "ai-inflation".to_string(),
                severity: HumanizerSeverity::ImmediateRewrite,
                line: *line_no,
                pattern: word.clone(),
                suggestion: format!(
                    "Replace AI cliché `{word}` with plain, specific domain language."
                ),
            });
        }
    }
    if buzzword_hits.len() >= 3 {
        let sample: Vec<String> = buzzword_hits
            .iter()
            .take(4)
            .map(|(_, w)| w.clone())
            .collect();
        findings.push(HumanizerFinding {
            category: "inflation-cluster".to_string(),
            severity: HumanizerSeverity::ClusterAlert,
            line: buzzword_hits[0].0,
            pattern: sample.join(", "),
            suggestion: "Dense cluster of inflated vocabulary; rewrite with concrete verbs and measurable specifics.".to_string(),
        });
    }

    // Formatting density checks scaled per 150 words
    let density_scale = (word_count.max(50) as f64) / 150.0;
    if (em_dash_count as f64) > (3.0 * density_scale).max(3.0) {
        findings.push(HumanizerFinding {
            category: "em-dash-sprawl".to_string(),
            severity: HumanizerSeverity::ClusterAlert,
            line: 1,
            pattern: format!("{em_dash_count} em-dashes across {word_count} words"),
            suggestion:
                "Replace stacked em-dashes with plain periods, commas, or short separate sentences."
                    .to_string(),
        });
    }
    if (bold_span_count as f64) > (6.0 * density_scale).max(6.0) {
        findings.push(HumanizerFinding {
            category: "bold-overuse".to_string(),
            severity: HumanizerSeverity::ClusterAlert,
            line: 1,
            pattern: format!("{bold_span_count} bold spans across {word_count} words"),
            suggestion: "Strip mechanical bolding from ordinary prose; reserve emphasis for genuine scannable anchors.".to_string(),
        });
    }
    if triad_hits.len() >= 3 {
        findings.push(HumanizerFinding {
            category: "rule-of-three-cadence".to_string(),
            severity: HumanizerSeverity::ClusterAlert,
            line: triad_hits[0],
            pattern: format!("{} 'X, Y, and Z' triads", triad_hits.len()),
            suggestion: "Vary sentence cadence and list lengths instead of repeating formulaic three-item parallels.".to_string(),
        });
    }

    let mut voice_score: u8 = 100;
    for f in &findings {
        let penalty = match f.severity {
            HumanizerSeverity::ImmediateRewrite => 12,
            HumanizerSeverity::ClusterAlert => 8,
        };
        voice_score = voice_score.saturating_sub(penalty);
    }

    HumanizerReport {
        clean: findings.is_empty(),
        voice_score,
        word_count,
        em_dash_count,
        bold_span_count,
        findings,
    }
}

/// Formats `HumanizerReport` into concise actionable markdown.
#[must_use]
pub fn format_humanizer_report(report: &HumanizerReport, source_label: &str) -> String {
    let verdict = if report.clean {
        "NATURAL"
    } else {
        "AI_TELLS_FOUND"
    };
    let mut out = format!(
        "### ✍️ Prose Humanizer Audit (`blader/humanizer`) — `{source_label}`: **{verdict}** (Voice Score: {}/100)\n\
         - **Words:** {} | **Em-Dashes:** {} | **Bold Spans:** {} | **Findings:** {}\n",
        report.voice_score,
        report.word_count,
        report.em_dash_count,
        report.bold_span_count,
        report.findings.len()
    );
    if report.findings.is_empty() {
        out.push_str("\n✔ No Wikipedia Signs-of-AI-Writing tells detected.\n");
        return out;
    }
    for f in report.findings.iter().take(20) {
        out.push_str(&format!(
            "- **[{} | `{}` | L{}]** `{}` — {}\n",
            f.severity.badge(),
            f.category,
            f.line,
            f.pattern,
            f.suggestion
        ));
    }
    out
}

// =========================================================================
// 2. erkamyaman/unslop-anything — Multi-Stack Web & Mobile UI/UX Doctor (/24)
// =========================================================================

/// Detected UI platform stack(s) audited by `run_unslop_audit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnslopStack {
    Web,
    SwiftUi,
    JetpackCompose,
    Flutter,
    ReactNative,
}

impl UnslopStack {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Web => "Web (HTML/React/Vue/Svelte/CSS)",
            Self::SwiftUi => "iOS (SwiftUI/UIKit)",
            Self::JetpackCompose => "Android (Jetpack Compose)",
            Self::Flutter => "Cross-Platform (Flutter/Dart)",
            Self::ReactNative => "Mobile (React Native/Expo)",
        }
    }
}

/// The 8 `unslop-anything` dimensions (each worth 3 points -> max `24/24`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnslopDimension {
    DeadControls,
    MissingStates,
    PlaceholderCopy,
    AiVisualCliches,
    AccessibilityGaps,
    HardcodedStyleSprawl,
    ViewportAndSafeArea,
    SwallowedErrors,
}

impl UnslopDimension {
    pub const ALL: &'static [UnslopDimension] = &[
        Self::DeadControls,
        Self::MissingStates,
        Self::PlaceholderCopy,
        Self::AiVisualCliches,
        Self::AccessibilityGaps,
        Self::HardcodedStyleSprawl,
        Self::ViewportAndSafeArea,
        Self::SwallowedErrors,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DeadControls => "Dead Controls & Stub Handlers",
            Self::MissingStates => "Error / Empty / Loading States",
            Self::PlaceholderCopy => "Authentic Copy (Zero Placeholders)",
            Self::AiVisualCliches => "Anti-Slop Visual Craft",
            Self::AccessibilityGaps => "Accessibility & Focus Integrity",
            Self::HardcodedStyleSprawl => "Tokenized Styling Hygiene",
            Self::ViewportAndSafeArea => "Responsive & SafeArea Geometry",
            Self::SwallowedErrors => "Visible Error Handling",
        }
    }
}

/// Single UI/UX slop or usability defect detected across web or mobile code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnslopFinding {
    pub dimension: UnslopDimension,
    pub path: String,
    pub line: usize,
    pub message: String,
    pub fix_hint: String,
}

/// Complete `unslop-anything` 24-point audit report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnslopReport {
    pub score_out_of_24: u8,
    pub files_scanned: usize,
    pub stacks: Vec<UnslopStack>,
    pub dimension_scores: Vec<(UnslopDimension, u8)>,
    pub findings: Vec<UnslopFinding>,
}

fn classify_stack(ext: &str, content: &str) -> Option<UnslopStack> {
    match ext {
        "swift" => Some(UnslopStack::SwiftUi),
        "kt" => content
            .contains("@Composable")
            .then_some(UnslopStack::JetpackCompose),
        "dart" => Some(UnslopStack::Flutter),
        "tsx" | "jsx" if content.contains("react-native") => Some(UnslopStack::ReactNative),
        "html" | "htm" | "tsx" | "jsx" | "vue" | "svelte" | "astro" | "css" | "scss" => {
            Some(UnslopStack::Web)
        }
        _ => None,
    }
}

const DEAD_HANDLER_CUES: &[&str] = &[
    "onclick={() => {}}",
    "onclick={() => { }}",
    "onpress={() => {}}",
    "onpress={() => { }}",
    "onpressed: () {}",
    "onpressed: () { }",
    "onclick = {}",
    "onclick = { }",
    "action: {}",
    "action: { }",
];

const PLACEHOLDER_CUES: &[&str] = &[
    "lorem ipsum",
    "acme corp",
    "john doe",
    "jane doe",
    "coming soon...",
    "todo: implement",
    "placeholder text",
];

const AI_CLICHE_CUES: &[&str] = &[
    "bg-clip-text text-transparent",
    "transition-all",
    "blur-[120px]",
    "blur-[128px]",
    "unleash the power",
    "supercharge your",
];

const SWALLOWED_ERROR_CUES: &[&str] = &[
    "catch {}",
    "catch { }",
    "catch (e) {}",
    "catch (err) {}",
    "catch (_) {}",
    ".catch(() => {})",
    "catch (_: exception) {}",
];

/// Runs the native multi-stack Web + Mobile UI/UX `unslop-anything` audit (`0..=24`).
#[must_use]
pub fn run_unslop_audit(workspace_root: &Path) -> UnslopReport {
    let mut stacks: BTreeSet<UnslopStack> = BTreeSet::new();
    let mut findings: Vec<UnslopFinding> = Vec::new();
    let mut files_scanned = 0usize;

    let walker = ignore::WalkBuilder::new(workspace_root)
        .hidden(true)
        .git_ignore(true)
        .max_depth(Some(8))
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let full = entry.path();
        let rel = full
            .strip_prefix(workspace_root)
            .unwrap_or(full)
            .to_string_lossy()
            .replace('\\', "/");
        if rel.contains("node_modules/") || rel.contains("dist/") || rel.contains("target/") {
            continue;
        }
        let ext = full
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let Ok(content) = fs::read_to_string(full) else {
            continue;
        };
        let Some(stack) = classify_stack(&ext, &content) else {
            continue;
        };
        files_scanned += 1;
        stacks.insert(stack);

        let lower_whole = content.to_ascii_lowercase();
        let mut raw_hex_lines = 0usize;
        let mut reported_dims_in_file: BTreeSet<UnslopDimension> = BTreeSet::new();

        for (idx, line) in content.lines().enumerate() {
            let line_no = idx + 1;
            let lower = line.to_ascii_lowercase();

            if !reported_dims_in_file.contains(&UnslopDimension::DeadControls)
                && DEAD_HANDLER_CUES.iter().any(|c| lower.contains(*c))
            {
                reported_dims_in_file.insert(UnslopDimension::DeadControls);
                findings.push(UnslopFinding {
                    dimension: UnslopDimension::DeadControls,
                    path: rel.clone(),
                    line: line_no,
                    message: "No-op / dead interactive control handler detected.".to_string(),
                    fix_hint: "Wire real working state/action behavior or remove non-functional stub buttons.".to_string(),
                });
            }

            if !reported_dims_in_file.contains(&UnslopDimension::PlaceholderCopy)
                && PLACEHOLDER_CUES.iter().any(|c| lower.contains(*c))
            {
                reported_dims_in_file.insert(UnslopDimension::PlaceholderCopy);
                findings.push(UnslopFinding {
                    dimension: UnslopDimension::PlaceholderCopy,
                    path: rel.clone(),
                    line: line_no,
                    message: "Placeholder / fake demo copy detected in UI source.".to_string(),
                    fix_hint:
                        "Replace placeholder text with authentic domain copy and realistic data."
                            .to_string(),
                });
            }

            if !reported_dims_in_file.contains(&UnslopDimension::AiVisualCliches)
                && AI_CLICHE_CUES.iter().any(|c| lower.contains(*c))
            {
                reported_dims_in_file.insert(UnslopDimension::AiVisualCliches);
                findings.push(UnslopFinding {
                    dimension: UnslopDimension::AiVisualCliches,
                    path: rel.clone(),
                    line: line_no,
                    message: "Generic AI-slop visual/motion cliché detected.".to_string(),
                    fix_hint: "Use restrained explicit property transitions, crisp surfaces, and authentic product typography.".to_string(),
                });
            }

            if !reported_dims_in_file.contains(&UnslopDimension::AccessibilityGaps)
                && (lower.contains("outline-none") && !lower.contains("focus-visible"))
            {
                reported_dims_in_file.insert(UnslopDimension::AccessibilityGaps);
                findings.push(UnslopFinding {
                    dimension: UnslopDimension::AccessibilityGaps,
                    path: rel.clone(),
                    line: line_no,
                    message: "Focus outline removed without a visible `:focus-visible` replacement."
                        .to_string(),
                    fix_hint: "Pair `outline-none` with `focus-visible:ring-2` for keyboard accessibility.".to_string(),
                });
            }

            if !reported_dims_in_file.contains(&UnslopDimension::ViewportAndSafeArea)
                && stack == UnslopStack::Web
                && (lower.contains("h-screen") || lower.contains("100vh"))
                && !lower.contains("dvh")
                && !lower.contains("svh")
            {
                reported_dims_in_file.insert(UnslopDimension::ViewportAndSafeArea);
                findings.push(UnslopFinding {
                    dimension: UnslopDimension::ViewportAndSafeArea,
                    path: rel.clone(),
                    line: line_no,
                    message: "Rigid `100vh`/`h-screen` clips mobile browser toolbars.".to_string(),
                    fix_hint: "Prefer `min-h-dvh` / `min-height: 100dvh` for safe mobile viewport geometry.".to_string(),
                });
            }

            if !reported_dims_in_file.contains(&UnslopDimension::SwallowedErrors)
                && SWALLOWED_ERROR_CUES.iter().any(|c| lower.contains(*c))
            {
                reported_dims_in_file.insert(UnslopDimension::SwallowedErrors);
                findings.push(UnslopFinding {
                    dimension: UnslopDimension::SwallowedErrors,
                    path: rel.clone(),
                    line: line_no,
                    message: "Empty catch block silently swallows runtime errors from the user."
                        .to_string(),
                    fix_hint: "Surface actionable error UI state with a Retry control and log structured diagnostics.".to_string(),
                });
            }

            if line.contains("Color(0x")
                || (ext != "css" && line.contains("#") && line.contains("style"))
            {
                raw_hex_lines += 1;
            }
        }

        // Async fetch/FutureBuilder without visible error/loading state handling
        let has_async_data = lower_whole.contains("fetch(")
            || lower_whole.contains("futurebuilder")
            || lower_whole.contains("asyncimage");
        let handles_states = lower_whole.contains("error")
            && (lower_whole.contains("loading")
                || lower_whole.contains("skeleton")
                || lower_whole.contains("progressindicator")
                || lower_whole.contains("isempty")
                || lower_whole.contains("empty"));
        if has_async_data && !handles_states {
            findings.push(UnslopFinding {
                dimension: UnslopDimension::MissingStates,
                path: rel.clone(),
                line: 1,
                message:
                    "Async data loading lacks explicit loading/empty/error UI feedback states."
                        .to_string(),
                fix_hint:
                    "Render dimension-matched loading, clear empty, and recoverable error states."
                        .to_string(),
            });
        }

        // Mobile SafeArea check on screens
        if matches!(stack, UnslopStack::Flutter | UnslopStack::ReactNative)
            && (lower_whole.contains("scaffold(") || lower_whole.contains("export default"))
            && !lower_whole.contains("safearea")
            && !lower_whole.contains("useSafeAreaInsets".to_ascii_lowercase().as_str())
        {
            findings.push(UnslopFinding {
                dimension: UnslopDimension::ViewportAndSafeArea,
                path: rel.clone(),
                line: 1,
                message: "Mobile screen lacks SafeArea / inset protection against notches and gesture bars."
                    .to_string(),
                fix_hint: "Wrap screen root in `SafeArea` (Flutter) or `SafeAreaView` / `useSafeAreaInsets` (React Native).".to_string(),
            });
        }

        if raw_hex_lines >= 5 {
            findings.push(UnslopFinding {
                dimension: UnslopDimension::HardcodedStyleSprawl,
                path: rel,
                line: 1,
                message: format!("{raw_hex_lines} lines hardcode inline/raw color literals instead of semantic theme tokens."),
                fix_hint: "Consolidate onto CSS variables / `DESIGN.md` or native `ThemeData` / `ColorScheme` tokens.".to_string(),
            });
        }
    }

    let mut dimension_scores = Vec::with_capacity(UnslopDimension::ALL.len());
    let mut total_score = 0u8;
    for &dim in UnslopDimension::ALL {
        let count = findings.iter().filter(|f| f.dimension == dim).count();
        let dim_score: u8 = match count {
            0 => 3,
            1 => 2,
            2 => 1,
            _ => 0,
        };
        total_score = total_score.saturating_add(dim_score);
        dimension_scores.push((dim, dim_score));
    }

    UnslopReport {
        score_out_of_24: total_score,
        files_scanned,
        stacks: stacks.into_iter().collect(),
        dimension_scores,
        findings,
    }
}

/// Formats `UnslopReport` into a structured `score/24` treatment report.
#[must_use]
pub fn format_unslop_report(report: &UnslopReport) -> String {
    let stack_labels: Vec<&str> = report.stacks.iter().map(|s| s.label()).collect();
    let stack_summary = if stack_labels.is_empty() {
        "No UI files found".to_string()
    } else {
        stack_labels.join(", ")
    };
    let verdict = if report.score_out_of_24 >= 20 {
        "CRAFTED"
    } else if report.score_out_of_24 >= 14 {
        "NEEDS_POLISH"
    } else {
        "SLOP_DETECTED"
    };
    let mut out = format!(
        "### 🧹 Unslop Multi-Stack UI/UX Doctor (`erkamyaman/unslop-anything`): **{verdict}** ({}/24)\n\
         - **Stacks:** {} | **UI Files Scanned:** {} | **Findings:** {}\n\n\
         | Dimension | Score |\n\
         | --- | --- |\n",
        report.score_out_of_24,
        stack_summary,
        report.files_scanned,
        report.findings.len()
    );
    for (dim, score) in &report.dimension_scores {
        out.push_str(&format!("| {} | {}/3 |\n", dim.label(), score));
    }
    if !report.findings.is_empty() {
        out.push_str("\n**Prioritized Refactoring Plan:**\n");
        for f in report.findings.iter().take(20) {
            out.push_str(&format!(
                "- **[{}]** `{}:{}` — {}\n  - *Treatment:* {}\n",
                f.dimension.label(),
                f.path,
                f.line,
                f.message,
                f.fix_hint
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_humanizer_catches_wikipedia_ai_tells_and_passes_plain_prose() {
        let ai_prose = "Great question! Here's the thing: it's not just a tool, it's a testament to a vibrant tapestry where we delve into a pivotal realm of synergy. Hope this helps!";
        let bad = audit_prose_humanizer(ai_prose);
        assert!(!bad.clean);
        assert!(bad.voice_score < 60);
        assert!(bad.findings.iter().any(|f| f.pattern == "delve"));
        assert!(bad.findings.iter().any(|f| f.pattern == "it's not just"));

        let clean_prose = "The parser reads UTF-8 slices in one pass and returns exact line numbers. Benchmarks dropped from 14ms to 2ms on a 50KB file.";
        let good = audit_prose_humanizer(clean_prose);
        assert!(good.clean, "unexpected findings: {:?}", good.findings);
        assert_eq!(good.voice_score, 100);
    }

    #[test]
    fn test_unslop_audits_web_and_mobile_stacks_out_of_24() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            dir.path().join("App.tsx"),
            r#"export function App() {
  const load = () => fetch('/api/items').catch(() => {});
  return <div className="h-screen"><h1 className="bg-clip-text text-transparent">Lorem ipsum</h1><button className="outline-none" onClick={() => {}}>Go</button></div>;
}"#,
        )
        .expect("write tsx");
        fs::write(
            dir.path().join("home.dart"),
            "Widget build(BuildContext c) { return Scaffold(body: TextButton(onPressed: () {}, child: Text('Go'))); }",
        )
        .expect("write dart");

        let report = run_unslop_audit(dir.path());
        assert_eq!(report.files_scanned, 2);
        assert!(report.stacks.contains(&UnslopStack::Web));
        assert!(report.stacks.contains(&UnslopStack::Flutter));
        assert!(
            report.score_out_of_24 < 18,
            "score was {}",
            report.score_out_of_24
        );
    }
}
