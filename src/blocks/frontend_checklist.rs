//! Native Production Front-End Checklist Engine (`thedaviddias/Front-End-Checklist` core superpower).
//!
//! Zero regex, zero external Node scripts, zero panics:
//! - Streaming byte/character HTML/JSX tag & attribute scanner (`scan_html_tags`)
//! - Evaluates all 8 canonical Front-End Checklist categories (`Head`, `HTML`, `CSS`,
//!   `JavaScript`, `Accessibility`, `Performance`, `Security`, `SEO`) with explicit
//!   `High`, `Medium`, and `Low` priority tiers and `0..=100` production readiness scoring.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Canonical 8 categories from `thedaviddias/Front-End-Checklist`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecklistCategory {
    Head,
    Html,
    Css,
    JavaScript,
    Accessibility,
    Performance,
    Security,
    Seo,
}

impl ChecklistCategory {
    pub const ALL: &'static [ChecklistCategory] = &[
        Self::Head,
        Self::Html,
        Self::Css,
        Self::JavaScript,
        Self::Accessibility,
        Self::Performance,
        Self::Security,
        Self::Seo,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Head => "Head",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::JavaScript => "JavaScript",
            Self::Accessibility => "Accessibility",
            Self::Performance => "Performance",
            Self::Security => "Security",
            Self::Seo => "SEO",
        }
    }

    #[must_use]
    pub fn parse_filter(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "head" | "meta" => Some(Self::Head),
            "html" | "markup" | "semantics" => Some(Self::Html),
            "css" | "style" | "styles" => Some(Self::Css),
            "js" | "javascript" | "ts" | "typescript" => Some(Self::JavaScript),
            "a11y" | "accessibility" => Some(Self::Accessibility),
            "perf" | "performance" | "vitals" => Some(Self::Performance),
            "sec" | "security" => Some(Self::Security),
            "seo" => Some(Self::Seo),
            _ => None,
        }
    }
}

/// Priority tier matching `Front-End-Checklist` (`High` = critical/blocking, `Medium` = recommended, `Low` = nice-to-have).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecklistPriority {
    High,
    Medium,
    Low,
}

impl ChecklistPriority {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::High => "HIGH",
            Self::Medium => "MEDIUM",
            Self::Low => "LOW",
        }
    }

    #[must_use]
    pub const fn deduction(self) -> u8 {
        match self {
            Self::High => 10,
            Self::Medium => 4,
            Self::Low => 2,
        }
    }
}

/// Evaluation status for a single checklist item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecklistStatus {
    Pass,
    Fail,
    Warn,
}

/// Single evaluated checklist check item.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub id: String,
    pub category: ChecklistCategory,
    pub priority: ChecklistPriority,
    pub status: ChecklistStatus,
    pub path: String,
    pub line: Option<usize>,
    pub message: String,
    pub fix_hint: String,
}

/// Complete Front-End Checklist production readiness report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrontEndChecklistReport {
    pub ready: bool,
    pub score: u8,
    pub files_scanned: usize,
    pub high_failures: usize,
    pub medium_warnings: usize,
    pub low_advisories: usize,
    pub passed_checks: usize,
    pub items: Vec<ChecklistItem>,
}

/// Parsed opening HTML/JSX tag with lowercased attribute map and 1-based line number.
#[derive(Debug, Clone)]
pub struct ParsedTag {
    pub name: String,
    pub line: usize,
    pub attrs: BTreeMap<String, String>,
}

/// Streaming zero-regex HTML/JSX tag and attribute scanner.
#[must_use]
pub fn scan_html_tags(src: &str) -> Vec<ParsedTag> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut tags = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;

    while i < len {
        if bytes[i] == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        // Skip HTML comments `<!-- ... -->`
        if bytes[i] == b'<' && i + 3 < len && &bytes[i..i + 4] == b"<!--" {
            i += 4;
            while i + 2 < len && &bytes[i..i + 3] != b"-->" {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            i = (i + 3).min(len);
            continue;
        }
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let tag_line = line;
        i += 1;
        if i >= len || bytes[i] == b'/' || bytes[i] == b'!' || bytes[i] == b'?' {
            continue;
        }
        if !bytes[i].is_ascii_alphabetic() {
            continue;
        }
        let name_start = i;
        while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b':')
        {
            i += 1;
        }
        let name = src[name_start..i].to_ascii_lowercase();
        let mut attrs = BTreeMap::new();

        while i < len {
            while i < len && bytes[i].is_ascii_whitespace() {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            if i >= len || bytes[i] == b'>' {
                i = (i + 1).min(len);
                break;
            }
            if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'>' {
                i += 2;
                break;
            }
            if bytes[i] == b'{' {
                // Skip JSX spread/expression `{...}` safely
                let mut depth = 1usize;
                i += 1;
                while i < len && depth > 0 {
                    if bytes[i] == b'\n' {
                        line += 1;
                    } else if bytes[i] == b'{' {
                        depth += 1;
                    } else if bytes[i] == b'}' {
                        depth -= 1;
                    }
                    i += 1;
                }
                continue;
            }
            if !bytes[i].is_ascii_alphabetic() && bytes[i] != b'_' && bytes[i] != b'@' {
                i += 1;
                continue;
            }
            let attr_start = i;
            while i < len
                && (bytes[i].is_ascii_alphanumeric()
                    || matches!(bytes[i], b'-' | b'_' | b':' | b'.'))
            {
                i += 1;
            }
            let attr_name = src[attr_start..i].to_ascii_lowercase();
            while i < len && bytes[i].is_ascii_whitespace() {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            let mut attr_val = String::new();
            if i < len && bytes[i] == b'=' {
                i += 1;
                while i < len && bytes[i].is_ascii_whitespace() {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
                if i < len && (bytes[i] == b'"' || bytes[i] == b'\'') {
                    let quote = bytes[i];
                    i += 1;
                    let val_start = i;
                    while i < len && bytes[i] != quote {
                        if bytes[i] == b'\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                    attr_val = src[val_start..i].to_string();
                    if i < len {
                        i += 1;
                    }
                } else if i < len && bytes[i] == b'{' {
                    let val_start = i;
                    let mut depth = 1usize;
                    i += 1;
                    while i < len && depth > 0 {
                        if bytes[i] == b'\n' {
                            line += 1;
                        } else if bytes[i] == b'{' {
                            depth += 1;
                        } else if bytes[i] == b'}' {
                            depth -= 1;
                        }
                        i += 1;
                    }
                    attr_val = src[val_start..i].to_string();
                } else {
                    let val_start = i;
                    while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                        i += 1;
                    }
                    attr_val = src[val_start..i].to_string();
                }
            }
            attrs.insert(attr_name, attr_val);
        }

        tags.push(ParsedTag {
            name,
            line: tag_line,
            attrs,
        });
    }

    tags
}

fn is_external_http_url(val: &str) -> bool {
    let lower = val.trim().to_ascii_lowercase();
    lower.starts_with("http://")
        && !lower.starts_with("http://localhost")
        && !lower.starts_with("http://127.0.0.1")
        && !lower.starts_with("http://www.w3.org")
}

fn is_external_cdn_url(val: &str) -> bool {
    let lower = val.trim().to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("//"))
        && (lower.contains("cdn.")
            || lower.contains("cdnjs.")
            || lower.contains("unpkg.com")
            || lower.contains("jsdelivr.net"))
}

#[allow(clippy::too_many_arguments)]
fn push_check(
    items: &mut Vec<ChecklistItem>,
    id: &str,
    category: ChecklistCategory,
    priority: ChecklistPriority,
    status: ChecklistStatus,
    path: &str,
    line: Option<usize>,
    message: impl Into<String>,
    fix_hint: &str,
) {
    items.push(ChecklistItem {
        id: id.to_string(),
        category,
        priority,
        status,
        path: path.to_string(),
        line,
        message: message.into(),
        fix_hint: fix_hint.to_string(),
    });
}

/// Runs the native 8-category Front-End Checklist audit across workspace web assets.
#[must_use]
pub fn run_frontend_checklist(
    workspace_root: &Path,
    category_filter: Option<ChecklistCategory>,
) -> FrontEndChecklistReport {
    let mut items: Vec<ChecklistItem> = Vec::new();
    let mut html_files: Vec<(String, String)> = Vec::new();
    let mut ui_markup_files: Vec<(String, String)> = Vec::new();
    let mut css_files: Vec<(String, String)> = Vec::new();
    let mut js_files: Vec<(String, String)> = Vec::new();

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
        match ext.as_str() {
            "html" | "htm" => {
                html_files.push((rel.clone(), content.clone()));
                ui_markup_files.push((rel, content));
            }
            "jsx" | "tsx" | "vue" | "svelte" | "astro" => {
                ui_markup_files.push((rel.clone(), content.clone()));
                js_files.push((rel, content));
            }
            "css" | "scss" => css_files.push((rel, content)),
            "js" | "mjs" | "ts" => js_files.push((rel, content)),
            _ => {}
        }
    }

    let files_scanned = html_files.len() + css_files.len() + js_files.len();

    // 1. HEAD & HTML DOCUMENT CHECKS
    for (rel, content) in &html_files {
        let lower = content.to_ascii_lowercase();
        let tags = scan_html_tags(content);

        // Doctype
        let has_doctype = lower.trim_start().starts_with("<!doctype html");
        push_check(
            &mut items,
            "html-doctype",
            ChecklistCategory::Html,
            ChecklistPriority::High,
            if has_doctype {
                ChecklistStatus::Pass
            } else {
                ChecklistStatus::Fail
            },
            rel,
            Some(1),
            if has_doctype {
                "HTML5 `<!DOCTYPE html>` declaration present."
            } else {
                "Missing `<!DOCTYPE html>` at start of document."
            },
            "Add `<!DOCTYPE html>` as line 1 to enforce standards mode.",
        );

        // <html lang="...">
        let html_tag = tags.iter().find(|t| t.name == "html");
        let has_lang =
            html_tag.is_some_and(|t| t.attrs.get("lang").is_some_and(|v| !v.trim().is_empty()));
        push_check(
            &mut items,
            "html-lang",
            ChecklistCategory::Accessibility,
            ChecklistPriority::High,
            if has_lang {
                ChecklistStatus::Pass
            } else {
                ChecklistStatus::Fail
            },
            rel,
            html_tag.map(|t| t.line),
            if has_lang {
                "`<html lang=\"...\">` attribute set for screen readers."
            } else {
                "Missing `lang` attribute on `<html>` element."
            },
            "Set `<html lang=\"en\">` (or target locale) on the root element.",
        );

        // Meta charset & viewport
        let has_charset = tags
            .iter()
            .any(|t| t.name == "meta" && t.attrs.contains_key("charset"));
        push_check(
            &mut items,
            "head-charset",
            ChecklistCategory::Head,
            ChecklistPriority::High,
            if has_charset {
                ChecklistStatus::Pass
            } else {
                ChecklistStatus::Fail
            },
            rel,
            Some(1),
            if has_charset {
                "UTF-8 `<meta charset>` declared."
            } else {
                "Missing `<meta charset=\"utf-8\">` in `<head>`."
            },
            "Add `<meta charset=\"utf-8\">` as the first element inside `<head>`.",
        );

        let has_viewport = tags.iter().any(|t| {
            t.name == "meta"
                && t.attrs
                    .get("name")
                    .is_some_and(|v| v.eq_ignore_ascii_case("viewport"))
        });
        push_check(
            &mut items,
            "head-viewport",
            ChecklistCategory::Head,
            ChecklistPriority::High,
            if has_viewport {
                ChecklistStatus::Pass
            } else {
                ChecklistStatus::Fail
            },
            rel,
            Some(1),
            if has_viewport {
                "Responsive `<meta name=\"viewport\">` configured."
            } else {
                "Missing `<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">`."
            },
            "Add `<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">`.",
        );

        // Title & Meta description
        let has_title = lower.contains("<title>") || lower.contains("<title ");
        push_check(
            &mut items,
            "head-title",
            ChecklistCategory::Head,
            ChecklistPriority::High,
            if has_title {
                ChecklistStatus::Pass
            } else {
                ChecklistStatus::Fail
            },
            rel,
            Some(1),
            if has_title {
                "Document `<title>` present."
            } else {
                "Missing `<title>` tag in `<head>`."
            },
            "Add a descriptive unique `<title>` inside `<head>`.",
        );

        let has_desc = tags.iter().any(|t| {
            t.name == "meta"
                && t.attrs
                    .get("name")
                    .is_some_and(|v| v.eq_ignore_ascii_case("description"))
        });
        push_check(
            &mut items,
            "seo-meta-description",
            ChecklistCategory::Seo,
            ChecklistPriority::High,
            if has_desc {
                ChecklistStatus::Pass
            } else {
                ChecklistStatus::Fail
            },
            rel,
            Some(1),
            if has_desc {
                "Meta description tag present."
            } else {
                "Missing `<meta name=\"description\" content=\"...\">`."
            },
            "Add a concise 120–160 char `<meta name=\"description\">`.",
        );

        // Favicon & OpenGraph & Canonical
        let has_favicon = tags.iter().any(|t| {
            t.name == "link"
                && t.attrs
                    .get("rel")
                    .is_some_and(|v| v.to_ascii_lowercase().contains("icon"))
        });
        if !has_favicon {
            push_check(
                &mut items,
                "head-favicon",
                ChecklistCategory::Head,
                ChecklistPriority::Medium,
                ChecklistStatus::Warn,
                rel,
                Some(1),
                "No `<link rel=\"icon\">` favicon declared.",
                "Add `<link rel=\"icon\" href=\"/favicon.svg\" type=\"image/svg+xml\">`.",
            );
        }

        let has_og = tags.iter().any(|t| {
            t.name == "meta"
                && t.attrs
                    .get("property")
                    .is_some_and(|v| v.to_ascii_lowercase().starts_with("og:"))
        });
        if !has_og {
            push_check(
                &mut items,
                "seo-opengraph",
                ChecklistCategory::Seo,
                ChecklistPriority::Low,
                ChecklistStatus::Warn,
                rel,
                Some(1),
                "No Open Graph (`og:title`, `og:description`, `og:image`) metadata tags found.",
                "Add `og:title`, `og:description`, and `og:image` meta tags for rich link previews.",
            );
        }

        // Render-blocking <script src="..."> without defer/async/module
        for t in &tags {
            if t.name == "script" && t.attrs.contains_key("src") {
                let is_non_blocking = t.attrs.contains_key("defer")
                    || t.attrs.contains_key("async")
                    || t.attrs
                        .get("type")
                        .is_some_and(|v| v.eq_ignore_ascii_case("module"));
                if !is_non_blocking {
                    push_check(
                        &mut items,
                        "js-non-blocking-script",
                        ChecklistCategory::JavaScript,
                        ChecklistPriority::Medium,
                        ChecklistStatus::Warn,
                        rel,
                        Some(t.line),
                        "External `<script src=...>` lacks `defer`, `async`, or `type=\"module\"`.",
                        "Add `defer` or `type=\"module\"` so script download does not block HTML parsing.",
                    );
                }
                if let Some(src) = t.attrs.get("src") {
                    if is_external_cdn_url(src) && !t.attrs.contains_key("integrity") {
                        push_check(
                            &mut items,
                            "sec-sri-cdn",
                            ChecklistCategory::Security,
                            ChecklistPriority::Medium,
                            ChecklistStatus::Warn,
                            rel,
                            Some(t.line),
                            format!("External CDN script `{src}` lacks Subresource Integrity (`integrity=`)."),
                            "Add `integrity=\"sha384-...\" crossorigin=\"anonymous\"` or bundle locally.",
                        );
                    }
                }
            }
        }

        // Duplicate `id` attributes
        let mut seen_ids = BTreeSet::new();
        for t in &tags {
            if let Some(id_val) = t
                .attrs
                .get("id")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                if !seen_ids.insert(id_val.to_string()) {
                    push_check(
                        &mut items,
                        "html-duplicate-id",
                        ChecklistCategory::Html,
                        ChecklistPriority::High,
                        ChecklistStatus::Fail,
                        rel,
                        Some(t.line),
                        format!(
                            "Duplicate DOM `id=\"{id_val}\"` breaks labels, fragments, and ARIA."
                        ),
                        "Ensure every element `id` in the document is strictly unique.",
                    );
                }
            }
        }

        // Semantic <main> landmark
        let has_main = tags.iter().any(|t| t.name == "main");
        if !has_main && tags.len() > 8 {
            push_check(
                &mut items,
                "html-main-landmark",
                ChecklistCategory::Html,
                ChecklistPriority::Medium,
                ChecklistStatus::Warn,
                rel,
                Some(1),
                "Document has no `<main>` semantic landmark.",
                "Wrap primary page content inside `<main>` for keyboard & assistive navigation.",
            );
        }
    }

    // 2. CROSS-MARKUP ACCESSIBILITY, PERFORMANCE & SECURITY CHECKS (HTML + JSX/TSX/Vue/Svelte)
    for (rel, content) in &ui_markup_files {
        let tags = scan_html_tags(content);
        let mut missing_alt_reported = false;
        let mut missing_noopener_reported = false;
        let mut mixed_content_reported = false;
        let mut cls_img_reported = false;

        for t in &tags {
            if t.name == "img" {
                if !missing_alt_reported && !t.attrs.contains_key("alt") {
                    missing_alt_reported = true;
                    push_check(
                        &mut items,
                        "a11y-img-alt",
                        ChecklistCategory::Accessibility,
                        ChecklistPriority::High,
                        ChecklistStatus::Fail,
                        rel,
                        Some(t.line),
                        "`<img>` element is missing an `alt` attribute.",
                        "Provide descriptive `alt=\"...\"` (or `alt=\"\"` for decorative images).",
                    );
                }
                let has_dims = (t.attrs.contains_key("width") && t.attrs.contains_key("height"))
                    || t.attrs.contains_key("loading");
                if !cls_img_reported && !has_dims {
                    cls_img_reported = true;
                    push_check(
                        &mut items,
                        "perf-img-cls-lazy",
                        ChecklistCategory::Performance,
                        ChecklistPriority::Medium,
                        ChecklistStatus::Warn,
                        rel,
                        Some(t.line),
                        "`<img>` omits explicit `width`/`height` or `loading=\"lazy\"` (CLS risk).",
                        "Set explicit `width` and `height` (or CSS aspect-ratio) and `loading=\"lazy\"` for off-screen images.",
                    );
                }
            }
            if t.name == "a"
                && t.attrs
                    .get("target")
                    .is_some_and(|v| v.eq_ignore_ascii_case("_blank"))
            {
                let has_noopener = t
                    .attrs
                    .get("rel")
                    .is_some_and(|v| v.to_ascii_lowercase().contains("noopener"));
                if !missing_noopener_reported && !has_noopener {
                    missing_noopener_reported = true;
                    push_check(
                        &mut items,
                        "sec-target-blank-noopener",
                        ChecklistCategory::Security,
                        ChecklistPriority::High,
                        ChecklistStatus::Fail,
                        rel,
                        Some(t.line),
                        "External `<a target=\"_blank\">` lacks `rel=\"noopener noreferrer\"`.",
                        "Add `rel=\"noopener noreferrer\"` on every `target=\"_blank\"` link.",
                    );
                }
            }
            if !mixed_content_reported {
                for key in ["src", "href"] {
                    if let Some(url) = t.attrs.get(key) {
                        if is_external_http_url(url) {
                            mixed_content_reported = true;
                            push_check(
                                &mut items,
                                "sec-https-mixed-content",
                                ChecklistCategory::Security,
                                ChecklistPriority::High,
                                ChecklistStatus::Fail,
                                rel,
                                Some(t.line),
                                format!("Insecure `http://` resource reference (`{url}`)."),
                                "Upgrade external asset and link URLs to `https://`.",
                            );
                            break;
                        }
                    }
                }
            }
            if t.attrs
                .get("href")
                .is_some_and(|v| v.trim().to_ascii_lowercase().starts_with("javascript:"))
            {
                push_check(
                    &mut items,
                    "sec-no-javascript-href",
                    ChecklistCategory::Security,
                    ChecklistPriority::High,
                    ChecklistStatus::Fail,
                    rel,
                    Some(t.line),
                    "Unsafe `javascript:` URI in `href` attribute.",
                    "Replace with a `<button type=\"button\">` and proper event listener.",
                );
            }
        }
    }

    // 3. CSS CHECKS
    let mut any_reduced_motion = false;
    for (rel, content) in &css_files {
        let lower = content.to_ascii_lowercase();
        if lower.contains("prefers-reduced-motion") {
            any_reduced_motion = true;
        }
        let mut important_count = 0usize;
        for (idx, line) in content.lines().enumerate() {
            let l = line.trim().to_ascii_lowercase();
            if l.starts_with("@import ") && (l.contains("http://") || l.contains("https://")) {
                push_check(
                    &mut items,
                    "css-no-remote-import",
                    ChecklistCategory::Css,
                    ChecklistPriority::Medium,
                    ChecklistStatus::Warn,
                    rel,
                    Some(idx + 1),
                    "Remote CSS `@import` serializes stylesheet fetches and delays FCP.",
                    "Use `<link rel=\"stylesheet\">` or self-host fonts/styles in the bundle.",
                );
            }
            if l.contains("!important") {
                important_count += 1;
            }
        }
        if important_count >= 6 {
            push_check(
                &mut items,
                "css-important-sprawl",
                ChecklistCategory::Css,
                ChecklistPriority::Low,
                ChecklistStatus::Warn,
                rel,
                None,
                format!("Stylesheet contains {important_count} `!important` overrides."),
                "Refactor CSS specificity and cascade layers (`@layer`) instead of stacking `!important`.",
            );
        }
    }
    if !css_files.is_empty() && !any_reduced_motion {
        push_check(
            &mut items,
            "a11y-prefers-reduced-motion",
            ChecklistCategory::Accessibility,
            ChecklistPriority::Medium,
            ChecklistStatus::Warn,
            &css_files[0].0,
            None,
            "No `@media (prefers-reduced-motion: reduce)` rule found in CSS files.",
            "Add a reduced-motion media query to disable or flatten non-essential animations.",
        );
    }

    // 4. JAVASCRIPT CHECKS
    for (rel, content) in &js_files {
        for (idx, line) in content.lines().enumerate() {
            let l = line.trim();
            if l.contains("document.write(") {
                push_check(
                    &mut items,
                    "js-no-document-write",
                    ChecklistCategory::JavaScript,
                    ChecklistPriority::High,
                    ChecklistStatus::Fail,
                    rel,
                    Some(idx + 1),
                    "`document.write(...)` blocks parsing and introduces XSS hazards.",
                    "Replace `document.write` with DOM APIs (`createElement` / framework rendering).",
                );
                break;
            }
        }
    }

    // 5. SITE-LEVEL SEO ARTIFACTS (robots.txt / sitemap.xml)
    if !html_files.is_empty() {
        let has_robots = workspace_root.join("robots.txt").is_file()
            || workspace_root.join("public/robots.txt").is_file();
        if !has_robots {
            push_check(
                &mut items,
                "seo-robots-txt",
                ChecklistCategory::Seo,
                ChecklistPriority::Low,
                ChecklistStatus::Warn,
                "public/robots.txt",
                None,
                "No `robots.txt` found at root or `public/robots.txt`.",
                "Add `robots.txt` (and `sitemap.xml` for public marketing/docs sites).",
            );
        }
    }

    // Filter by category if requested
    if let Some(cat) = category_filter {
        items.retain(|i| i.category == cat);
    }

    items.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.category.cmp(&b.category))
            .then_with(|| a.path.cmp(&b.path))
    });

    let mut high_failures = 0usize;
    let mut medium_warnings = 0usize;
    let mut low_advisories = 0usize;
    let mut passed_checks = 0usize;
    let mut score: u8 = 100;

    for item in &items {
        match item.status {
            ChecklistStatus::Pass => passed_checks += 1,
            ChecklistStatus::Fail | ChecklistStatus::Warn => {
                match item.priority {
                    ChecklistPriority::High => high_failures += 1,
                    ChecklistPriority::Medium => medium_warnings += 1,
                    ChecklistPriority::Low => low_advisories += 1,
                }
                score = score.saturating_sub(item.priority.deduction());
            }
        }
    }

    let ready = high_failures == 0 && score >= 75;
    FrontEndChecklistReport {
        ready,
        score,
        files_scanned,
        high_failures,
        medium_warnings,
        low_advisories,
        passed_checks,
        items,
    }
}

/// Formats `FrontEndChecklistReport` into actionable markdown.
#[must_use]
pub fn format_frontend_checklist_report(report: &FrontEndChecklistReport) -> String {
    let verdict = if report.ready { "READY" } else { "NEEDS_FIXES" };
    let mut out = format!(
        "### Front-End Production Checklist (`thedaviddias/Front-End-Checklist`): **{verdict}** (Score: {}/100)\n\
         - **Files Scanned:** {} | **Passed:** {} | **HIGH:** {} | **MEDIUM:** {} | **LOW:** {}\n",
        report.score,
        report.files_scanned,
        report.passed_checks,
        report.high_failures,
        report.medium_warnings,
        report.low_advisories,
    );

    let actionable: Vec<&ChecklistItem> = report
        .items
        .iter()
        .filter(|i| i.status != ChecklistStatus::Pass)
        .collect();
    if actionable.is_empty() {
        out.push_str("\n✔ All evaluated Front-End Checklist checks passed.\n");
        return out;
    }

    out.push_str("\n**Actionable Findings:**\n");
    for item in actionable.iter().take(25) {
        let loc = match item.line {
            Some(l) => format!("{}:{}", item.path, l),
            None => item.path.clone(),
        };
        out.push_str(&format!(
            "- **[{} | {} | `{}`]** `{}` — {}\n  - *Fix:* {}\n",
            item.priority.badge(),
            item.category.label(),
            item.id,
            loc,
            item.message,
            item.fix_hint
        ));
    }
    if actionable.len() > 25 {
        out.push_str(&format!(
            "- ... and {} additional finding(s). Filter with `category=\"head\"|\"html\"|\"css\"|\"javascript\"|\"accessibility\"|\"performance\"|\"security\"|\"seo\"`.\n",
            actionable.len() - 25
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_frontend_checklist_catches_high_priority_defects_and_passes_clean_site() {
        let bad_dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            bad_dir.path().join("index.html"),
            r#"<html><head><script src="https://cdn.jsdelivr.net/npm/x.js"></script></head><body><img src="http://example.com/a.png"><a href="https://ext.example" target="_blank">go</a><div id="dup"></div><div id="dup"></div></body></html>"#,
        )
        .expect("write bad html");

        let bad_rep = run_frontend_checklist(bad_dir.path(), None);
        assert!(!bad_rep.ready);
        assert!(bad_rep.high_failures >= 6);
        let ids: Vec<&str> = bad_rep
            .items
            .iter()
            .filter(|i| i.status != ChecklistStatus::Pass)
            .map(|i| i.id.as_str())
            .collect();
        for expected in [
            "html-doctype",
            "html-lang",
            "head-charset",
            "head-viewport",
            "head-title",
            "seo-meta-description",
            "a11y-img-alt",
            "sec-target-blank-noopener",
            "sec-https-mixed-content",
            "html-duplicate-id",
            "sec-sri-cdn",
        ] {
            assert!(
                ids.contains(&expected),
                "Missing expected check {expected} in {ids:?}"
            );
        }

        let clean_dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            clean_dir.path().join("index.html"),
            r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Clean App</title>
  <meta name="description" content="Production ready web application with full metadata.">
  <meta property="og:title" content="Clean App">
  <link rel="icon" href="/favicon.svg">
  <script type="module" src="/app.js"></script>
</head>
<body>
  <main>
    <img src="/hero.webp" alt="Product workspace screenshot" width="1200" height="800">
    <a href="https://example.com" target="_blank" rel="noopener noreferrer">Docs</a>
  </main>
</body>
</html>"#,
        )
        .expect("write clean html");
        fs::write(
            clean_dir.path().join("styles.css"),
            "@media (prefers-reduced-motion: reduce) { * { animation: none; } }\n",
        )
        .expect("write css");
        fs::write(
            clean_dir.path().join("robots.txt"),
            "User-agent: *\nAllow: /\n",
        )
        .expect("write robots");

        let clean_rep = run_frontend_checklist(clean_dir.path(), None);
        assert!(
            clean_rep.ready,
            "clean report failed: {:?}",
            clean_rep.items
        );
        assert_eq!(clean_rep.high_failures, 0);
        assert_eq!(clean_rep.score, 100);
    }
}
