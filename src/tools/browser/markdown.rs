use crate::constants::{
    WEB_MAX_BODY_BYTES, WEB_MAX_RAW_FETCH_BYTES, WEB_TIMEOUT_SECS, WEB_USER_AGENT,
};
use crate::error::{Result, ToolError};
use std::sync::OnceLock;
use std::time::Duration;

fn build_web_client(
    timeout_secs: u64,
    connect_secs: u64,
    force_ipv4: bool,
) -> Option<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(connect_secs))
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(WEB_USER_AGENT);
    if force_ipv4 {
        builder = builder.local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));
    }
    builder.build().ok()
}

fn web_http_client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| build_web_client(WEB_TIMEOUT_SECS, 8, false))
        .as_ref()
}

fn web_http_client_ipv4() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| build_web_client(WEB_TIMEOUT_SECS, 8, true))
        .as_ref()
}

fn probe_http_client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| build_web_client(3, 2, false))
        .as_ref()
}

fn probe_http_client_ipv4() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT.get_or_init(|| build_web_client(3, 2, true)).as_ref()
}

enum NegotiatedContent {
    Markdown(String),
    Html(String),
    Converted {
        markdown: String,
        source_label: String,
    },
}

/// Pipeline for token-efficient documentation extraction and noise pruning
pub struct SmartMarkdownExtractor;

impl SmartMarkdownExtractor {
    /// Attempts 3-step smart Markdown ingestion:
    /// 1. Content Negotiation (`Accept: text/markdown`)
    /// 2. `llms.txt` & `llms-full.txt` hierarchy probing
    /// 3. Fast HTML-to-Markdown distillation with noise pruning
    pub async fn fetch_smart_markdown(url: &str, query: Option<&str>) -> Result<String> {
        // Step 1: Content Negotiation (saves HTML fallback if server returns text/html)
        let prefetched_html = match Self::negotiate_or_fetch(url).await {
            Some(NegotiatedContent::Markdown(md)) => {
                tracing::info!(url = %url, "Ingested via Accept: text/markdown content negotiation");
                let filtered = match query {
                    Some(q) => filter_markdown_by_query(&md, q),
                    None => md,
                };
                return Ok(Self::postprocess_markdown(
                    &filtered,
                    url,
                    "Content-Negotiation (text/markdown)",
                ));
            }
            Some(NegotiatedContent::Converted {
                markdown,
                source_label,
            }) => {
                tracing::info!(
                    url = %url,
                    converter = %source_label,
                    "Ingested non-HTML remote stream via DocumentConverterRegistry"
                );
                let filtered = match query {
                    Some(q) => filter_markdown_by_query(&markdown, q),
                    None => markdown,
                };
                return Ok(Self::postprocess_markdown(&filtered, url, &source_label));
            }
            Some(NegotiatedContent::Html(html)) => Some(html),
            None => None,
        };

        // Step 2: llms.txt probing (only for site-root URLs, explicit llms.txt URLs, or when direct HTML fetch failed)
        if Self::should_probe_root_llms_txt(url, prefetched_html.is_some()) {
            if let Some(md) = Self::probe_llms_txt(url).await {
                tracing::info!(url = %url, "Ingested via /llms.txt endpoint");
                let filtered = match query {
                    Some(q) => filter_markdown_by_query(&md, q),
                    None => md,
                };
                return Ok(Self::postprocess_markdown(
                    &filtered,
                    url,
                    "llms.txt documentation",
                ));
            }
        }

        // Step 3: Fast HTML fetch (reusing prefetched HTML when available) and Fit Markdown conversion
        tracing::info!(url = %url, "Ingesting via HTML-to-Fit-Markdown distillation");
        let html = match prefetched_html {
            Some(h) => h,
            None => Self::fetch_raw_html(url).await?,
        };
        let fit_md = Self::extract_fit_markdown(&html, query);

        // Step 4: Automatic SPA / Client-Rendered Shell Escalation to Headless MiniBrowse
        if Self::is_client_rendered_shell(&html, &fit_md) {
            tracing::info!(
                url = %url,
                "Detected unhydrated JS SPA shell in static HTML; escalating to headless MiniBrowse"
            );
            let scratch_ws = std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir());
            if let Ok(engine) =
                super::BrowserManager::get_or_launch(super::BrowserMode::Headless, &scratch_ws)
                    .await
            {
                if engine.cdp.navigate(url).await.is_ok() {
                    if let Ok(res) = engine.cdp.minibrowse_research(query, 16_000).await {
                        if let Some(rendered_md) = res
                            .get("markdown")
                            .and_then(|v| v.as_str())
                            .filter(|m| m.trim().len() > fit_md.trim().len())
                        {
                            return Ok(Self::postprocess_markdown(
                                rendered_md,
                                url,
                                "MiniBrowse SPA Distiller",
                            ));
                        }
                    }
                }
            }
        }

        Ok(Self::postprocess_markdown(
            &fit_md,
            url,
            "Fit Markdown Distiller",
        ))
    }

    /// Detects unhydrated client-side SPA shells (Vite/React/Next/Vue/Flutter Web) where static HTTP
    /// returns `<script>` tags and an empty root mount container with minimal prose.
    #[must_use]
    pub fn is_client_rendered_shell(html: &str, extracted_md: &str) -> bool {
        let non_ws_chars = extracted_md.chars().filter(|c| !c.is_whitespace()).count();
        if non_ws_chars >= 140 {
            return false;
        }
        let lower = html.to_ascii_lowercase();
        let has_script = lower.contains("<script");
        let has_spa_mount = [
            "id=\"root\"",
            "id='root'",
            "id=\"app\"",
            "id='app'",
            "id=\"__next\"",
            "flt-glass-pane",
            "flutter_bootstrap.js",
            "main.dart.js",
            "data-v-app",
        ]
        .iter()
        .any(|marker| lower.contains(marker));
        has_script && has_spa_mount
    }

    /// Determines whether domain-root `/llms.txt` should be probed before distilling the target URL's HTML.
    /// Specific sub-pages (e.g. `https://github.com/owner/repo` or `/docs/api/foo`) that already returned
    /// valid HTML should distill the requested page rather than being hijacked by the domain root's `/llms.txt`.
    pub fn should_probe_root_llms_txt(url: &str, has_prefetched_html: bool) -> bool {
        let Ok(parsed) = url::Url::parse(url) else {
            return !has_prefetched_html;
        };
        let path = parsed.path().trim_end_matches('/');
        if path.is_empty() || path.ends_with("/llms.txt") || path.ends_with("/llms-full.txt") {
            return true;
        }
        !has_prefetched_html
    }

    async fn negotiate_or_fetch(url: &str) -> Option<NegotiatedContent> {
        let client = web_http_client()?;
        let ipv4_client = web_http_client_ipv4().unwrap_or(client);

        let resp = crate::agent::providers::send_request_with_ipv4_fallback(
            url,
            client,
            ipv4_client,
            |c| {
                c.get(url).header(
                    "Accept",
                    "text/markdown, application/json;q=0.95, text/plain;q=0.9, text/html;q=0.8",
                )
            },
        )
        .await
        .ok()?;

        if !resp.status().is_success() {
            return None;
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();

        let raw_bytes = resp.bytes().await.ok()?;
        if raw_bytes.is_empty() {
            return None;
        }
        let bounded = &raw_bytes[..raw_bytes.len().min(WEB_MAX_RAW_FETCH_BYTES)];

        if content_type.contains("text/html") || content_type.contains("application/xhtml") {
            let text = String::from_utf8_lossy(bounded).into_owned();
            if text.trim().is_empty() {
                return None;
            }
            return Some(NegotiatedContent::Html(text));
        }

        if content_type.contains("text/markdown") {
            let text = String::from_utf8_lossy(bounded).into_owned();
            if text.trim().is_empty() {
                return None;
            }
            return Some(NegotiatedContent::Markdown(text));
        }

        // Route non-HTML HTTP responses (PDF, DOCX, XLSX, PPTX, EPUB, IPYNB, RSS/Atom, CSV, ZIP)
        // through the priority-ordered DocumentConverterRegistry before falling back to JSON/plain text.
        if let Ok(Some(converted)) =
            crate::context::doc_convert::DocumentConverterRegistry::global().convert_bytes(
                bounded,
                Some(url),
                (!content_type.is_empty()).then_some(content_type.as_str()),
                crate::context::doc_convert::ConversionPolicy::WebOrStream,
            )
        {
            if converted.converter_name == "html" {
                let text = String::from_utf8_lossy(bounded).into_owned();
                return Some(NegotiatedContent::Html(text));
            }
            return Some(NegotiatedContent::Converted {
                markdown: converted.markdown,
                source_label: format!("DocumentConverter ({})", converted.converter_name),
            });
        }

        // Structured JSON API responses (`application/json`, `application/vnd.github+json`, etc.):
        // render cleanly as a fenced JSON block in 1 request instead of double-fetching + running htmd.
        if content_type.contains("application/json") || content_type.contains("+json") {
            let text = String::from_utf8_lossy(bounded);
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let rendered = serde_json::from_str::<serde_json::Value>(trimmed)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .unwrap_or_else(|| trimmed.to_string());
                return Some(NegotiatedContent::Converted {
                    markdown: format!("```json\n{}\n```", rendered),
                    source_label: "JSON API Response".to_string(),
                });
            }
        }

        if content_type.contains("text/plain") && !url.ends_with(".html") {
            let text = String::from_utf8_lossy(bounded).into_owned();
            if !text.trim().is_empty() {
                return Some(NegotiatedContent::Markdown(text));
            }
        }

        None
    }

    /// Probes for `/llms.txt` and `/llms-full.txt` files on the target domain
    pub async fn probe_llms_txt(url: &str) -> Option<String> {
        let parsed = url::Url::parse(url).ok()?;
        let origin = format!("{}://{}", parsed.scheme(), parsed.host_str()?);
        let port_part = parsed.port().map(|p| format!(":{}", p)).unwrap_or_default();
        let base_origin = format!("{}{}", origin, port_part);

        let candidate_urls = [
            format!("{}/llms.txt", base_origin),
            format!("{}/llms-full.txt", base_origin),
            format!("{}/.well-known/llms.txt", base_origin),
        ];

        let client = probe_http_client()?;
        let ipv4_client = probe_http_client_ipv4().unwrap_or(client);

        for candidate in candidate_urls {
            if let Ok(resp) = crate::agent::providers::send_request_with_ipv4_fallback(
                &candidate,
                client,
                ipv4_client,
                |c| c.get(&candidate),
            )
            .await
            {
                if resp.status().is_success() {
                    let content_type = resp
                        .headers()
                        .get(reqwest::header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");

                    if content_type.contains("text/plain")
                        || content_type.contains("text/markdown")
                        || content_type.is_empty()
                    {
                        if let Ok(text) = resp.text().await {
                            let trimmed = text.trim();
                            if !trimmed.is_empty()
                                && !trimmed.to_lowercase().starts_with("<!doctype")
                            {
                                return Some(trimmed.to_string());
                            }
                        }
                    }
                }
            }
        }

        None
    }

    /// Converts HTML into clean Markdown using the htmd engine with noise filtering
    pub fn extract_fit_markdown(html: &str, query: Option<&str>) -> String {
        // Strip common noisy sections before conversion
        let sanitized = strip_noisy_html_blocks(html);

        // Convert HTML to Markdown using htmd
        let converter = htmd::HtmlToMarkdown::builder()
            .skip_tags(vec![
                "script", "style", "noscript", "svg", "header", "nav", "footer", "aside",
            ])
            .build();

        let raw_md = converter
            .convert(&sanitized)
            .unwrap_or_else(|_| sanitized.clone());

        // Clean up excessive newlines and whitespace
        let cleaned = clean_markdown_formatting(&raw_md);

        // If query is supplied, rank paragraphs and filter out non-relevant noise
        if let Some(q) = query {
            filter_markdown_by_query(&cleaned, q)
        } else {
            cleaned
        }
    }

    /// Fetches raw HTML body from a URL with automatic IPv4 fallback on broken IPv6 networks.
    async fn fetch_raw_html(url: &str) -> Result<String> {
        let client = web_http_client()
            .ok_or_else(|| ToolError::CommandExec("Failed to initialize HTTP client".into()))?;
        let ipv4_client = web_http_client_ipv4().unwrap_or(client);

        let response = crate::agent::providers::send_request_with_ipv4_fallback(
            url,
            client,
            ipv4_client,
            |c| c.get(url),
        )
        .await
        .map_err(|e| ToolError::CommandExec(format!("Failed fetching URL {}: {}", url, e)))?;

        let status = response.status();
        if !status.is_success() {
            return Err(
                ToolError::CommandExec(format!("HTTP {} response from {}", status, url)).into(),
            );
        }

        let body = response
            .text()
            .await
            .map_err(|e| ToolError::CommandExec(format!("Failed reading response: {}", e)))?;

        Ok(body)
    }

    /// Enforces size budget and adds header metadata
    fn postprocess_markdown(md: &str, url: &str, source_type: &str) -> String {
        let mut out = format!("*Source: `{}` | Ingestion: `{}`*\n\n", url, source_type);
        out.push_str(md.trim());

        if out.len() > WEB_MAX_BODY_BYTES {
            let valid_len = out.floor_char_boundary(WEB_MAX_BODY_BYTES);
            out.truncate(valid_len);
            out.push_str("\n\n_...[content truncated to token budget limit]..._");
        }

        out
    }
}

/// Finds the byte index of an ASCII pattern case-insensitively within a UTF-8 string
fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    let needle_bytes = needle.as_bytes();
    let haystack_bytes = haystack.as_bytes();
    for i in 0..=haystack_bytes.len().saturating_sub(needle_bytes.len()) {
        if haystack.is_char_boundary(i)
            && haystack.is_char_boundary(i + needle_bytes.len())
            && haystack_bytes[i..i + needle_bytes.len()]
                .iter()
                .zip(needle_bytes.iter())
                .all(|(h, n)| h.eq_ignore_ascii_case(n))
        {
            return Some(i);
        }
    }
    None
}

/// Strips intrusive non-content sections (<header>, <nav>, <footer>, <aside>, <script>, <style>)
fn strip_noisy_html_blocks(html: &str) -> String {
    let mut s = html.to_string();
    let noisy_tags = [
        "script", "style", "noscript", "svg", "header", "nav", "footer", "aside",
    ];

    for tag in noisy_tags {
        let open = format!("<{}", tag);
        let close = format!("</{}>", tag);
        let mut search_from = 0;

        while let Some(rel_start) = find_ascii_ci(&s[search_from..], &open) {
            let start_idx = search_from + rel_start;
            let after_open = start_idx + open.len();
            let valid_boundary = s
                .as_bytes()
                .get(after_open)
                .is_some_and(|&b| b == b'>' || b == b'/' || b.is_ascii_whitespace());
            if !valid_boundary {
                search_from = after_open;
                continue;
            }

            let Some(end_rel) = find_ascii_ci(&s[after_open..], &close) else {
                search_from = after_open;
                continue;
            };
            let end_idx = after_open + end_rel + close.len();
            if s.is_char_boundary(start_idx) && s.is_char_boundary(end_idx) {
                s.replace_range(start_idx..end_idx, " ");
                search_from = start_idx + 1;
            } else {
                search_from = after_open;
            }
        }
    }

    s
}

/// Normalizes spacing, trims triple+ newlines to double newlines, strips trailing spaces
fn clean_markdown_formatting(md: &str) -> String {
    let lines: Vec<&str> = md.lines().map(|l| l.trim_end()).collect();
    let mut out = Vec::new();
    let mut empty_count = 0;

    for line in lines {
        if line.trim().is_empty() {
            empty_count += 1;
            if empty_count <= 2 {
                out.push("");
            }
        } else {
            empty_count = 0;
            out.push(line);
        }
    }

    out.join("\n")
}

/// Returns `true` for ATX Markdown headings (`# Title`, `## Sub`, etc.), explicitly excluding
/// source-code attributes/shebangs/pragmas such as `#[derive(...)]`, `#![allow(...)]`, `#include`.
fn is_markdown_heading(paragraph: &str) -> bool {
    let trimmed = paragraph.trim_start();
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ')
}

/// Extracts ±context-line windows around lines matching any term in `terms` for large code/text blobs.
fn extract_matching_line_windows(text: &str, terms: &[String], radius: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        if terms.iter().any(|t| lower.contains(t)) {
            let start = idx.saturating_sub(radius);
            let end = (idx + radius).min(lines.len().saturating_sub(1));
            if let Some(last) = ranges.last_mut() {
                if start <= last.1 + 1 {
                    last.1 = last.1.max(end);
                    continue;
                }
            }
            ranges.push((start, end));
        }
    }
    ranges
        .into_iter()
        .map(|(start, end)| {
            lines[start..=end]
                .iter()
                .enumerate()
                .map(|(offset, l)| format!("{}: {}", start + offset + 1, l))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}

/// Keyword filtering keeping sections/paragraphs matching query terms without letting
/// non-matching prose or source attributes push real matches past `WEB_MAX_BODY_BYTES`.
fn filter_markdown_by_query(md: &str, query: &str) -> String {
    let terms: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();

    if terms.is_empty() {
        return md.to_string();
    }

    let paragraphs: Vec<&str> = md.split("\n\n").collect();
    let mut direct_matches = Vec::new();
    let mut with_structure = Vec::new();

    for p in &paragraphs {
        let p_lower = p.to_lowercase();
        let matches = terms.iter().any(|t| p_lower.contains(t));
        if matches {
            let trimmed = p.trim();
            direct_matches.push(trimmed);
            with_structure.push(trimmed);
        } else if is_markdown_heading(p) || p.trim_start().starts_with("```") {
            with_structure.push(p.trim());
        }
    }

    if direct_matches.is_empty() {
        return md.to_string();
    }

    // Preserve headings & fenced blocks alongside matching paragraphs when everything fits comfortably.
    let structured_joined = with_structure.join("\n\n");
    if structured_joined.len() <= WEB_MAX_BODY_BYTES.saturating_sub(1024) {
        return structured_joined;
    }

    // Otherwise prioritize direct matching paragraphs so headings/code-blocks never crowd out hits.
    let direct_joined = direct_matches.join("\n\n");
    if direct_joined.len() <= WEB_MAX_BODY_BYTES.saturating_sub(1024) {
        return direct_joined;
    }

    // Large dense source files with few blank lines: extract line-numbered ±4-line match windows.
    let windows = extract_matching_line_windows(md, &terms, 4);
    if windows.is_empty() {
        direct_joined
    } else {
        windows.join("\n---\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_fit_markdown_removes_scripts_and_nav() {
        let html = r#"
            <!DOCTYPE html>
            <html>
            <head><script>console.log("tracking");</script></head>
            <body>
                <nav><a href="/">Home</a><a href="/pricing">Pricing</a></nav>
                <main>
                    <h1>Tokio Async Runtime</h1>
                    <p>Tokio is an asynchronous runtime for the Rust programming language.</p>
                </main>
                <footer>&copy; 2026 Tokio Contributors</footer>
            </body>
            </html>
        "#;

        let md = SmartMarkdownExtractor::extract_fit_markdown(html, None);
        assert!(md.contains("Tokio Async Runtime"));
        assert!(md.contains("Tokio is an asynchronous runtime"));
        assert!(!md.contains("tracking"));
    }

    #[test]
    fn test_filter_markdown_by_query() {
        let md = r#"# Architecture

This document describes the caching layer in detail.

## Database

PostgreSQL is used for relational storage.

## Authentication

JWT tokens are used for authentication."#;

        let filtered = filter_markdown_by_query(md, "database postgresql");
        assert!(filtered.contains("PostgreSQL is used"));
        assert!(filtered.contains("# Architecture"));
    }

    #[test]
    fn test_clean_markdown_formatting() {
        let raw = "Hello\n\n\n\n\nWorld   \n\nTest";
        let cleaned = clean_markdown_formatting(raw);
        assert!(!cleaned.contains("\n\n\n\n"));
        assert!(cleaned.contains("Hello\n\n\nWorld\n\nTest"));
    }

    #[test]
    fn test_should_probe_root_llms_txt_skips_non_root_when_html_prefetched() {
        assert!(SmartMarkdownExtractor::should_probe_root_llms_txt(
            "https://docs.example.com/",
            true
        ));
        assert!(SmartMarkdownExtractor::should_probe_root_llms_txt(
            "https://docs.example.com",
            true
        ));
        assert!(SmartMarkdownExtractor::should_probe_root_llms_txt(
            "https://docs.example.com/llms.txt",
            true
        ));
        assert!(!SmartMarkdownExtractor::should_probe_root_llms_txt(
            "https://github.com/aswin402/minicode",
            true
        ));
        assert!(!SmartMarkdownExtractor::should_probe_root_llms_txt(
            "https://docs.example.com/api/reference",
            true
        ));
        assert!(SmartMarkdownExtractor::should_probe_root_llms_txt(
            "https://github.com/aswin402/minicode",
            false
        ));
    }

    #[test]
    fn test_filter_markdown_by_query_finds_match_past_40kb_in_rust_source() {
        let mut src = String::from("#![allow(dead_code)]\n\n");
        for i in 0..1200 {
            src.push_str(&format!(
                "#[allow(unused)]\npub const DUMMY_CONST_{i}: usize = {i};\n"
            ));
        }
        src.push_str("\npub const TOTAL_TOOL_COUNT: usize = 211;\n");
        assert!(src.len() > WEB_MAX_BODY_BYTES);

        let filtered = filter_markdown_by_query(&src, "TOTAL_TOOL_COUNT");
        assert!(
            filtered.contains("TOTAL_TOOL_COUNT: usize = 211"),
            "query filter must retain matches beyond 40KB in source files: len={}",
            filtered.len()
        );
        assert!(
            filtered.len() < WEB_MAX_BODY_BYTES,
            "query-filtered source match must stay well below WEB_MAX_BODY_BYTES"
        );
        assert!(!is_markdown_heading("#[allow(unused)]"));
        assert!(!is_markdown_heading("#![allow(dead_code)]"));
        assert!(is_markdown_heading("## Section"));
    }
}
