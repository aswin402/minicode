//! Core Design, Taste, `DESIGN.md`, Impeccable Audit & Motion Physics tools.
//!
//! Surfaces `pbakaus/impeccable`, `VoltAgent/awesome-design-md`, `leonxlnx/taste-skill`,
//! and `iart-ai/motion-skills` as first-class native tools in `ToolCategory::Blocks`:
//! - `design_audit`: Finish Gate (`GATE: PASS/FAIL`), WCAG 2.1 contrast solver, 18 Impeccable steering playbooks, and max-5 reasoned waivers.
//! - `design_system`: 18 offline `DESIGN.md` brand presets + Tailwind v4 `@theme` emission, trade-aware art-direction dealing, workspace token extraction, and Wikimedia Commons real-photo search.
//! - `design_motion`: RK4 spring physics solver (`linear(...)` CSS easing), curated motion curves, platform safe-area geometry, and frame-accurate seamless loop math.

use crate::agent::provider::ToolSchema;
use crate::blocks::design_audit::{
    format_finish_gate_report, format_steer_playbook, record_design_waiver, run_design_finish_gate,
    DesignSteerMode,
};
use crate::blocks::design_systems::{
    check_wcag_contrast, extract_workspace_design_tokens, find_brand_preset,
    render_brand_css_tokens, render_brand_design_md, search_brand_presets, wcag_contrast_ratio,
};
use crate::blocks::frontend_checklist::{
    format_frontend_checklist_report, run_frontend_checklist, ChecklistCategory,
};
use crate::blocks::motion::{compute_loop_math, compute_safe_area, solve_spring, MOTION_CURVES};
use crate::blocks::taste::{deal_art_direction_with_dials, UiSurfaceKind};
use crate::blocks::unslop::{
    audit_prose_humanizer, format_humanizer_report, format_unslop_report, run_unslop_audit,
};
use crate::error::{Result, ToolError};
use crate::tools::param::*;
use serde_json::json;
use std::path::Path;

/// Returns the 3 core Design & Motion tool schemas merged into `ToolCategory::Blocks`.
pub fn get_schemas() -> Vec<ToolSchema> {
    vec![
        ToolSchema {
            name: "design_audit".to_string(),
            description: "Native Impeccable + Taste v2.1 + Front-End Checklist + Unslop Multi-Stack Doctor + Humanizer + Motion Finish Gate tool. Actions: 'gate' (default — deterministic P0-P3 anti-slop, a11y, reduced-motion, and DESIGN.md WCAG/drift audit returning GATE: PASS/FAIL), 'checklist' (thedaviddias/Front-End-Checklist 8-category production audit), 'unslop' (erkamyaman/unslop-anything Web+Mobile 24-point UI/UX doctor), 'humanize' (blader/humanizer Wikipedia Signs-of-AI-Writing prose auditor on `text` or `path`), 'contrast' (WCAG 2.1 ratio + compliant hex), 'steer' (18 Impeccable playbooks), or 'waive' (max 5).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["gate", "checklist", "unslop", "humanize", "contrast", "steer", "waive"],
                        "description": "Audit operation to run (default: 'gate')"
                    },
                    "text": {
                        "type": "string",
                        "description": "Inline prose text to audit for action='humanize' (alternative to `path`)"
                    },
                    "category": {
                        "type": "string",
                        "enum": ["all", "head", "html", "css", "javascript", "accessibility", "performance", "security", "seo"],
                        "description": "Optional category filter for action='checklist' (default: 'all')"
                    },
                    "paths": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional specific workspace UI file paths to audit during action='gate'"
                    },
                    "fg": {
                        "type": "string",
                        "description": "Foreground hex color (#RGB or #RRGGBB) for action='contrast'"
                    },
                    "bg": {
                        "type": "string",
                        "description": "Background hex color (#RGB or #RRGGBB) for action='contrast'"
                    },
                    "mode": {
                        "type": "string",
                        "description": "Impeccable steering mode for action='steer' (audit, critique, polish, bolder, quieter, distill, clarify, delight, harden, optimize, normalize, extract, typeset, layout, colorize, animate, adapt, overdrive)"
                    },
                    "rule_id": {
                        "type": "string",
                        "description": "Rule identifier to waive for action='waive'"
                    },
                    "path": {
                        "type": "string",
                        "description": "Relative file path (or '*') for action='waive'"
                    },
                    "reason": {
                        "type": "string",
                        "description": "Concrete engineering justification (>= 8 chars) for action='waive'"
                    }
                }
            }),
        },
        ToolSchema {
            name: "design_system".to_string(),
            description: "Native VoltAgent/awesome-design-md + Taste v2.1 Design System & Real Imagery tool. Actions: 'list_presets' (browse 18 offline WCAG-verified brand DESIGN.md systems: linear, vercel, stripe, claude, raycast, supabase, figma, apple, notion, cursor, resend, mintlify, warp, cal, replicate, runway, airbnb, spotify), 'apply_preset' (emit 9-section DESIGN.md + Tailwind v4 @theme tokens; set write=true to save DESIGN.md), 'deal' (deal/rotate trade-aware taste-skill v2.1 art direction), 'extract_tokens' (inventory workspace hexes/CSS vars/fonts and DESIGN.md drift), or 'find_photos' (search Wikimedia Commons for real CC0/CC-BY/Public Domain stand-in photographs).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["list_presets", "apply_preset", "deal", "extract_tokens", "find_photos"],
                        "description": "Design system operation (default: 'list_presets')"
                    },
                    "preset": {
                        "type": "string",
                        "description": "Brand slug for action='apply_preset' (e.g. 'linear', 'vercel', 'stripe', 'claude', 'raycast', 'supabase', 'apple', 'notion')"
                    },
                    "query": {
                        "type": "string",
                        "description": "Filter query for action='list_presets' or photo subject query for action='find_photos'"
                    },
                    "write": {
                        "type": "boolean",
                        "description": "When true on action='apply_preset', writes DESIGN.md into the workspace root (default: false)"
                    },
                    "output_path": {
                        "type": "string",
                        "description": "Optional target path for action='apply_preset' when write=true (default: 'DESIGN.md')"
                    },
                    "surface": {
                        "type": "string",
                        "enum": ["page", "app_screen"],
                        "description": "Optional forced surface kind for action='deal'"
                    },
                    "trade": {
                        "type": "string",
                        "description": "Optional trade/industry hint for action='deal' (devtools, fintech, editorial, creative, hospitality, healthcare)"
                    },
                    "prompt": {
                        "type": "string",
                        "description": "Optional project/page description for action='deal'"
                    },
                    "rotate": {
                        "type": "boolean",
                        "description": "Force dealing a fresh art direction instead of reusing persisted .minicode/taste_direction.json"
                    },
                    "variance": {
                        "type": "integer",
                        "description": "Taste-skill DESIGN_VARIANCE dial (1..=10) for action='deal'"
                    },
                    "motion": {
                        "type": "integer",
                        "description": "Taste-skill MOTION_INTENSITY dial (1..=10) for action='deal'"
                    },
                    "density": {
                        "type": "integer",
                        "description": "Taste-skill VISUAL_DENSITY dial (1..=10) for action='deal'"
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum results for action='find_photos' (default: 5, max: 10)"
                    }
                }
            }),
        },
        ToolSchema {
            name: "design_motion".to_string(),
            description: "Native iart-ai/motion-skills Physics, Easing, Safe-Area & Seamless Loop Math tool. Actions: 'spring' (RK4 damped spring solver returning settle_ms, overshoot %, CSS linear(...) easing, Framer & GSAP config), 'curves' (curated Disney-principles UI/editorial/data timing & easing presets), 'safe_area' (exact title-safe pixel bounds & Shorts/Reels/TikTok chrome exclusions for 16:9, 9:16, 1:1, 4:5), or 'loop_math' (frame-accurate 0..N-1 seamless loop period, angular frequency, and stagger offsets).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["spring", "curves", "safe_area", "loop_math"],
                        "description": "Motion calculation operation (default: 'curves')"
                    },
                    "stiffness": {
                        "type": "number",
                        "description": "Spring stiffness k for action='spring' (default: 260)"
                    },
                    "damping": {
                        "type": "number",
                        "description": "Spring damping c for action='spring' (default: 24)"
                    },
                    "mass": {
                        "type": "number",
                        "description": "Spring mass m for action='spring' (default: 1.0)"
                    },
                    "format": {
                        "type": "string",
                        "description": "Canvas aspect format for action='safe_area' ('16:9', '9:16', '1:1', '4:5', or 'custom')"
                    },
                    "width": {
                        "type": "integer",
                        "description": "Custom canvas width in px for action='safe_area'"
                    },
                    "height": {
                        "type": "integer",
                        "description": "Custom canvas height in px for action='safe_area'"
                    },
                    "fps": {
                        "type": "integer",
                        "description": "Frames per second for action='loop_math' (default: 60)"
                    },
                    "duration_sec": {
                        "type": "number",
                        "description": "Loop duration in seconds for action='loop_math' (default: 4.0)"
                    },
                    "item_count": {
                        "type": "integer",
                        "description": "Number of staggered looping elements for action='loop_math' (default: 6)"
                    }
                }
            }),
        },
    ]
}

/// Dispatches `design_audit`, `design_system`, and `design_motion` tool invocations.
pub async fn dispatch(
    tool_name: &str,
    args: &serde_json::Value,
    workspace_root: &Path,
) -> Option<Result<String>> {
    match tool_name {
        "design_audit" | "impeccable_audit" | "taste_gate" => {
            Some(exec_design_audit(args, workspace_root).await)
        }
        "design_system" | "design_md" | "taste_deal" => {
            Some(exec_design_system(args, workspace_root).await)
        }
        "design_motion" | "motion_math" => Some(exec_design_motion(args)),
        _ => None,
    }
}

async fn exec_design_audit(args: &serde_json::Value, workspace_root: &Path) -> Result<String> {
    let action = opt_str(args, "action")
        .unwrap_or("gate")
        .to_ascii_lowercase();
    match action.as_str() {
        "gate" | "audit" => {
            let paths: Vec<String> = args
                .get("paths")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let root = workspace_root.to_path_buf();
            let report = tokio::task::spawn_blocking(move || {
                let slice = if paths.is_empty() {
                    None
                } else {
                    Some(paths.as_slice())
                };
                run_design_finish_gate(&root, slice)
            })
            .await
            .map_err(|e| ToolError::ExecutionFailed(format!("design_audit join error: {e}")))?;
            Ok(format_finish_gate_report(&report))
        }
        "checklist" | "frontend_checklist" => {
            let category = opt_str(args, "category")
                .filter(|c| !c.eq_ignore_ascii_case("all"))
                .and_then(ChecklistCategory::parse_filter);
            let root = workspace_root.to_path_buf();
            let report =
                tokio::task::spawn_blocking(move || run_frontend_checklist(&root, category))
                    .await
                    .map_err(|e| {
                        ToolError::ExecutionFailed(format!("frontend_checklist join error: {e}"))
                    })?;
            Ok(format_frontend_checklist_report(&report))
        }
        "unslop" | "unslop_anything" => {
            let root = workspace_root.to_path_buf();
            let report = tokio::task::spawn_blocking(move || run_unslop_audit(&root))
                .await
                .map_err(|e| ToolError::ExecutionFailed(format!("unslop join error: {e}")))?;
            Ok(format_unslop_report(&report))
        }
        "humanize" | "humanizer" => {
            let (label, content) = if let Some(inline) = opt_str(args, "text") {
                ("inline-text".to_string(), inline.to_string())
            } else if let Some(rel) = opt_str(args, "path") {
                let clean = rel.trim().trim_start_matches("./").replace('\\', "/");
                if clean.contains("..") || Path::new(&clean).is_absolute() {
                    return Err(ToolError::InvalidArguments {
                        name: "design_audit".to_string(),
                        reason: "path must be workspace-relative".to_string(),
                    }
                    .into());
                }
                let text = std::fs::read_to_string(workspace_root.join(&clean))
                    .map_err(|e| ToolError::ExecutionFailed(format!("read `{clean}`: {e}")))?;
                (clean, text)
            } else {
                return Err(ToolError::InvalidArguments {
                    name: "design_audit".to_string(),
                    reason: "action='humanize' requires either `text` or `path`.".to_string(),
                }
                .into());
            };
            let report = audit_prose_humanizer(&content);
            Ok(format_humanizer_report(&report, &label))
        }
        "contrast" => {
            let fg = require_str(args, "fg", "design_audit")?;
            let bg = require_str(args, "bg", "design_audit")?;
            let Some(rep) = check_wcag_contrast(fg, bg) else {
                return Err(ToolError::InvalidArguments {
                    name: "design_audit".to_string(),
                    reason: format!(
                        "Invalid hex colors fg='{fg}', bg='{bg}' (expected #RGB or #RRGGBB)."
                    ),
                }
                .into());
            };
            let mut out = format!(
                "### WCAG 2.1 Contrast Check\n\
                 - **Pair:** `{}` on `{}`\n\
                 - **Ratio:** `{:.2}:1` — **{}**\n\
                 - **AA Normal (>= 4.5:1):** {} | **AA Large (>= 3.0:1):** {} | **AAA (>= 7.0:1):** {}\n",
                rep.fg_hex,
                rep.bg_hex,
                rep.ratio,
                rep.level.label(),
                if rep.ratio >= 4.5 { "PASS" } else { "FAIL" },
                if rep.ratio >= 3.0 { "PASS" } else { "FAIL" },
                if rep.ratio >= 7.0 { "PASS" } else { "FAIL" },
            );
            if let Some(ref suggested) = rep.suggested_fg {
                let new_ratio = wcag_contrast_ratio(suggested, &rep.bg_hex).unwrap_or(0.0);
                out.push_str(&format!(
                    "- **Suggested AA Foreground:** `{suggested}` (`{new_ratio:.2}:1`)\n"
                ));
            }
            Ok(out)
        }
        "steer" | "critique" => {
            let default_mode = if action == "critique" {
                "critique"
            } else {
                "polish"
            };
            let raw_mode = opt_str(args, "mode").unwrap_or(default_mode);
            let Some(mode) = DesignSteerMode::parse_mode(raw_mode) else {
                return Err(ToolError::InvalidArguments {
                    name: "design_audit".to_string(),
                    reason: format!(
                        "Unknown steering mode '{raw_mode}'. Valid modes: audit, critique, polish, bolder, quieter, distill, clarify, delight, harden, optimize, normalize, extract, typeset, layout, colorize, animate, adapt, overdrive."
                    ),
                }
                .into());
            };
            Ok(format_steer_playbook(workspace_root, mode))
        }
        "waive" => {
            let rule_id = require_str(args, "rule_id", "design_audit")?;
            let path_filter = opt_str(args, "path").unwrap_or("*");
            let reason = require_str(args, "reason", "design_audit")?;
            let waivers = record_design_waiver(workspace_root, rule_id, path_filter, reason)
                .map_err(ToolError::ExecutionFailed)?;
            Ok(format!(
                "Recorded reasoned design waiver for `{rule_id}` (`{path_filter}`). Active waivers: {}/{}.",
                waivers.len(),
                crate::blocks::design_audit::MAX_DESIGN_WAIVERS
            ))
        }
        other => Err(ToolError::InvalidArguments {
            name: "design_audit".to_string(),
            reason: format!(
                "Unknown action '{other}'. Valid actions: gate, checklist, unslop, humanize, contrast, steer, waive."
            ),
        }
        .into()),
    }
}

async fn exec_design_system(args: &serde_json::Value, workspace_root: &Path) -> Result<String> {
    let action = opt_str(args, "action")
        .unwrap_or("list_presets")
        .to_ascii_lowercase();
    match action.as_str() {
        "list_presets" | "list" => {
            let query = opt_str(args, "query");
            let matches = search_brand_presets(query);
            let mut out = format!(
                "### Embedded `VoltAgent/awesome-design-md` Brand Presets ({} matched)\n\
                 | Slug | Brand | Category | Ground | Ink | Accent | Mood |\n\
                 | --- | --- | --- | --- | --- | --- | --- |\n",
                matches.len()
            );
            for p in matches {
                out.push_str(&format!(
                    "| `{}` | {} | `{}` | `{}` | `{}` | `{}` | {} |\n",
                    p.slug, p.name, p.category, p.ground, p.ink, p.accent, p.mood
                ));
            }
            out.push_str("\n► Call `design_system(action=\"apply_preset\", preset=\"<slug>\", write=true)` to write `DESIGN.md` + emit Tailwind v4 `@theme` tokens (or `vault_import_url(url=\"awesome-design-md/<brand>\", scope=\"project\")` for all 84+ upstream brands).\n");
            Ok(out)
        }
        "apply_preset" | "apply" => {
            let slug = require_str(args, "preset", "design_system")?;
            let Some(preset) = find_brand_preset(slug) else {
                return Err(ToolError::InvalidArguments {
                    name: "design_system".to_string(),
                    reason: format!(
                        "Embedded preset '{slug}' not found. Run `design_system(action=\"list_presets\")` or import any of 84+ upstream brands via `vault_import_url(url=\"awesome-design-md/{slug}\", scope=\"project\")`."
                    ),
                }
                .into());
            };
            let design_md = render_brand_design_md(preset);
            let css_tokens = render_brand_css_tokens(preset);
            let should_write = opt_bool(args, "write", false);
            if should_write {
                let rel_out = opt_str(args, "output_path")
                    .unwrap_or("DESIGN.md")
                    .trim()
                    .trim_start_matches("./");
                if rel_out.contains("..") || Path::new(rel_out).is_absolute() {
                    return Err(ToolError::InvalidArguments {
                        name: "design_system".to_string(),
                        reason: "output_path must be a safe workspace-relative path.".to_string(),
                    }
                    .into());
                }
                let target = workspace_root.join(rel_out);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| ToolError::ExecutionFailed(e.to_string()))?;
                }
                std::fs::write(&target, &design_md)
                    .map_err(|e| ToolError::ExecutionFailed(e.to_string()))?;
                Ok(format!(
                    "Wrote 9-section `{}` (`VoltAgent/awesome-design-md` preset `{}`).\n\n### Drop-In CSS / Tailwind v4 Tokens\n```css\n{}\n```\n",
                    rel_out, preset.name, css_tokens
                ))
            } else {
                Ok(design_md)
            }
        }
        "deal" => {
            let forced_surface =
                opt_str(args, "surface").and_then(|s| match s.trim().to_ascii_lowercase().as_str() {
                    "page" => Some(UiSurfaceKind::Page),
                    "app_screen" | "app" | "dashboard" => Some(UiSurfaceKind::AppScreen),
                    _ => None,
                });
            let trade = opt_str(args, "trade");
            let prompt = opt_str(args, "prompt").unwrap_or("");
            let rotate = opt_bool(args, "rotate", false);
            let variance = args
                .get("variance")
                .and_then(|v| v.as_u64())
                .map(|v| v.clamp(1, 10) as u8);
            let motion = args
                .get("motion")
                .and_then(|v| v.as_u64())
                .map(|v| v.clamp(1, 10) as u8);
            let density = args
                .get("density")
                .and_then(|v| v.as_u64())
                .map(|v| v.clamp(1, 10) as u8);
            let brief = deal_art_direction_with_dials(
                workspace_root,
                prompt,
                forced_surface,
                trade,
                variance,
                motion,
                density,
                rotate,
            );
            Ok(brief.format_prompt_block())
        }
        "extract_tokens" | "extract" => {
            let root = workspace_root.to_path_buf();
            let extracted =
                tokio::task::spawn_blocking(move || extract_workspace_design_tokens(&root))
                    .await
                    .map_err(|e| {
                        ToolError::ExecutionFailed(format!("extract_tokens join error: {e}"))
                    })?;
            let mut sorted_hexes: Vec<(&String, &usize)> = extracted.hex_counts.iter().collect();
            sorted_hexes.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));

            let mut out = format!(
                "### Extracted Workspace Design Tokens (`Impeccable extract`)\n\
                 - **UI Files Scanned:** {}\n\
                 - **Active `DESIGN.md`:** {}\n\
                 - **Unique Hex Colors:** {} | **CSS Variables:** {} | **Font Stacks:** {}\n",
                extracted.files_scanned,
                extracted.design_md_path.as_deref().unwrap_or("None"),
                extracted.hex_counts.len(),
                extracted.css_variables.len(),
                extracted.font_families.len(),
            );
            if !sorted_hexes.is_empty() {
                out.push_str("\n**Top Hex Colors:**\n");
                for (hex, count) in sorted_hexes.into_iter().take(16) {
                    out.push_str(&format!("- `{hex}` ({count} occurrences)\n"));
                }
            }
            if !extracted.css_variables.is_empty() {
                let vars: Vec<&str> = extracted
                    .css_variables
                    .iter()
                    .take(20)
                    .map(String::as_str)
                    .collect();
                out.push_str(&format!("\n**CSS Variables:** `{}`\n", vars.join("`, `")));
            }
            if !extracted.font_families.is_empty() {
                let fonts: Vec<&str> = extracted
                    .font_families
                    .iter()
                    .take(8)
                    .map(String::as_str)
                    .collect();
                out.push_str(&format!("\n**Font Families:** {}\n", fonts.join(" | ")));
            }
            if !extracted.undocumented_hexes.is_empty() {
                let sample: Vec<&str> = extracted
                    .undocumented_hexes
                    .iter()
                    .take(12)
                    .map(String::as_str)
                    .collect();
                out.push_str(&format!(
                    "\n**Undocumented Hexes (absent from `DESIGN.md`):** `{}`\n",
                    sample.join("`, `")
                ));
            }
            Ok(out)
        }
        "find_photos" | "photos" => {
            let query = require_str(args, "query", "design_system")?;
            let limit = opt_usize(args, "limit", 5).clamp(1, 10);
            search_wikimedia_commons_photos(query, limit).await
        }
        other => Err(ToolError::InvalidArguments {
            name: "design_system".to_string(),
            reason: format!(
                "Unknown action '{other}'. Valid actions: list_presets, apply_preset, deal, extract_tokens, find_photos."
            ),
        }
        .into()),
    }
}

/// Queries the public Wikimedia Commons MediaWiki API for real, open-licensed stand-in photography
/// (`leonxlnx/taste-skill` `photos.mjs` in pure Rust using `reqwest` + `rustls-tls-webpki-roots`).
async fn search_wikimedia_commons_photos(query: &str, limit: usize) -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .user_agent("minicode-design-system/0.6 (https://github.com/aswin402/minicode)")
        .build()
        .map_err(|e| ToolError::ExecutionFailed(format!("HTTP client init failed: {e}")))?;

    let search_term = format!("filetype:bitmap {query}");
    let limit_str = limit.to_string();
    let resp = client
        .get("https://commons.wikimedia.org/w/api.php")
        .query(&[
            ("action", "query"),
            ("format", "json"),
            ("generator", "search"),
            ("gsrnamespace", "6"),
            ("gsrsearch", search_term.as_str()),
            ("gsrlimit", limit_str.as_str()),
            ("prop", "imageinfo"),
            ("iiprop", "url|size|extmetadata"),
            ("iiurlwidth", "1280"),
        ])
        .send()
        .await
        .map_err(|e| {
            ToolError::ExecutionFailed(format!("Wikimedia Commons request failed: {e}"))
        })?;

    if !resp.status().is_success() {
        return Err(ToolError::ExecutionFailed(format!(
            "Wikimedia Commons returned HTTP {}",
            resp.status()
        ))
        .into());
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| ToolError::ExecutionFailed(format!("Invalid JSON from Wikimedia: {e}")))?;

    let Some(pages) = body
        .get("query")
        .and_then(|q| q.get("pages"))
        .and_then(|p| p.as_object())
    else {
        return Ok(format!(
            "No Wikimedia Commons photographs matched `{query}`. Try broader descriptive visual terms."
        ));
    };

    let mut items = Vec::new();
    for page in pages.values() {
        let title = page
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .trim_start_matches("File:");
        let Some(info) = page
            .get("imageinfo")
            .and_then(|arr| arr.as_array())
            .and_then(|arr| arr.first())
        else {
            continue;
        };
        let url = info
            .get("thumburl")
            .or_else(|| info.get("url"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if url.is_empty() {
            continue;
        }
        let width = info.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
        let height = info.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
        let license = info
            .get("extmetadata")
            .and_then(|m| m.get("LicenseShortName"))
            .and_then(|l| l.get("value"))
            .and_then(|v| v.as_str())
            .unwrap_or("Check license");
        let desc_url = info
            .get("descriptionurl")
            .and_then(|v| v.as_str())
            .unwrap_or(url);
        items.push(format!(
            "- **{title}** (`{width}x{height}`, License: `{license}`)\n  - Image URL: `{url}`\n  - Source / Attribution: `{desc_url}`"
        ));
    }

    if items.is_empty() {
        return Ok(format!(
            "No usable bitmap photographs returned for `{query}`."
        ));
    }
    Ok(format!(
        "### Wikimedia Commons Open-Licensed Photographs for `{query}` ({} results)\n{}\n\n> Always include descriptive `alt` text and retain attribution when required by CC-BY licenses.\n",
        items.len(),
        items.join("\n")
    ))
}

fn exec_design_motion(args: &serde_json::Value) -> Result<String> {
    let action = opt_str(args, "action")
        .unwrap_or("curves")
        .to_ascii_lowercase();
    match action.as_str() {
        "spring" => {
            let stiffness = args
                .get("stiffness")
                .and_then(|v| v.as_f64())
                .unwrap_or(260.0);
            let damping = args.get("damping").and_then(|v| v.as_f64()).unwrap_or(24.0);
            let mass = args.get("mass").and_then(|v| v.as_f64()).unwrap_or(1.0);
            let sol = solve_spring(stiffness, damping, mass);
            Ok(format!(
                "### RK4 Damped Spring Physics Solution\n\
                 - **Parameters:** `stiffness={:.0}`, `damping={:.0}`, `mass={:.2}`\n\
                 - **Damping Ratio (ζ):** `{:.3}` — **{}**\n\
                 - **Settle Duration:** `{}ms` | **Overshoot:** `{:.1}%`\n\
                 - **CSS Transition:** `transition: transform {}ms {};`\n\
                 - **Framer Motion:** `{}`\n\
                 - **GSAP Mapping:** `{}`\n",
                sol.stiffness,
                sol.damping,
                sol.mass,
                sol.damping_ratio,
                sol.regime.label(),
                sol.settle_ms,
                sol.overshoot_pct,
                sol.settle_ms,
                sol.css_linear_easing,
                sol.framer_config,
                sol.gsap_hint,
            ))
        }
        "curves" => {
            let mut out = String::from(
                "### Curated Motion Curves & Timing Matrix (`iart-ai/motion-skills`)\n\
                 | ID | Use Case | Duration | CSS Easing | GSAP Ease | Stagger Rule |\n\
                 | --- | --- | --- | --- | --- | --- |\n",
            );
            for c in MOTION_CURVES {
                out.push_str(&format!(
                    "| `{}` | {} | `{}` | `{}` | `{}` | {} |\n",
                    c.id, c.use_case, c.duration_ms, c.css_easing, c.gsap_ease, c.stagger_rule
                ));
            }
            Ok(out)
        }
        "safe_area" => {
            let fmt = opt_str(args, "format").unwrap_or("16:9");
            let custom_w = args.get("width").and_then(|v| v.as_u64()).map(|n| n as u32);
            let custom_h = args
                .get("height")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32);
            let spec = compute_safe_area(fmt, custom_w, custom_h);
            Ok(format!(
                "### Title-Safe Area Specification (`{}x{}`)\n\
                 - **Safe Bounding Box:** `x={}px`, `y={}px`, `width={}px`, `height={}px`\n\
                 - **Margins:** `top={}px`, `right={}px`, `bottom={}px`, `left={}px`\n\
                 - **Notes:** {}\n",
                spec.canvas_width,
                spec.canvas_height,
                spec.safe_x,
                spec.safe_y,
                spec.safe_width,
                spec.safe_height,
                spec.margin_top,
                spec.margin_right,
                spec.margin_bottom,
                spec.margin_left,
                spec.notes,
            ))
        }
        "loop_math" => {
            let fps = opt_usize(args, "fps", 60) as u32;
            let duration_sec = args
                .get("duration_sec")
                .and_then(|v| v.as_f64())
                .unwrap_or(4.0);
            let item_count = opt_usize(args, "item_count", 6) as u32;
            let spec = compute_loop_math(fps, duration_sec, item_count);
            Ok(format!(
                "### Seamless Loop Mathematics\n\
                 - **FPS:** `{}` | **Exact Period:** `{:.4}s` | **Total Frames:** `{}` (`0..={}`)\n\
                 - **Frame Step:** `{:.6}s` | **Angular Frequency (ω):** `{:.4} rad/s`\n\
                 - **Staggered Items (`{}`):** phase step `{:.4} rad`, stagger delay `{:.4}s`\n\
                 - **Closure Invariant:** {}\n",
                spec.fps,
                spec.duration_sec,
                spec.total_frames,
                spec.last_render_frame_index,
                spec.frame_step_sec,
                spec.angular_frequency_rad_per_sec,
                spec.item_count,
                spec.phase_step_rad,
                spec.stagger_delay_sec,
                spec.invariant,
            ))
        }
        other => Err(ToolError::InvalidArguments {
            name: "design_motion".to_string(),
            reason: format!(
                "Unknown action '{other}'. Valid actions: spring, curves, safe_area, loop_math."
            ),
        }
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::concurrency::{classify_tool_with_args, ToolSafetyLevel};

    #[tokio::test]
    async fn test_design_tools_dispatch_and_action_aware_concurrency() {
        let dir = tempfile::tempdir().expect("tempdir");
        let ws = dir.path();

        // 1. Concurrency safety checks
        assert_eq!(
            classify_tool_with_args("design_audit", &json!({"action": "gate"})),
            ToolSafetyLevel::ReadOnly
        );
        assert_eq!(
            classify_tool_with_args("design_audit", &json!({"action": "waive"})),
            ToolSafetyLevel::Mutating
        );
        assert_eq!(
            classify_tool_with_args("design_system", &json!({"action": "list_presets"})),
            ToolSafetyLevel::ReadOnly
        );
        assert_eq!(
            classify_tool_with_args(
                "design_system",
                &json!({"action": "apply_preset", "preset": "linear", "write": true})
            ),
            ToolSafetyLevel::Mutating
        );
        assert_eq!(
            classify_tool_with_args("design_motion", &json!({"action": "spring"})),
            ToolSafetyLevel::ReadOnly
        );

        // 2. design_system: list_presets, apply_preset(write=true), deal, extract_tokens
        let list_out = dispatch(
            "design_system",
            &json!({"action": "list_presets", "query": "linear"}),
            ws,
        )
        .await
        .unwrap()
        .expect("list_presets");
        assert!(list_out.contains("`linear`"));

        let apply_out = dispatch(
            "design_system",
            &json!({"action": "apply_preset", "preset": "linear", "write": true}),
            ws,
        )
        .await
        .unwrap()
        .expect("apply_preset");
        assert!(apply_out.contains("Wrote 9-section `DESIGN.md`"));
        assert!(ws.join("DESIGN.md").is_file());

        let deal_out = dispatch(
            "design_system",
            &json!({"action": "deal", "surface": "page", "trade": "fintech", "variance": 9, "motion": 8, "density": 3, "rotate": true}),
            ws,
        )
        .await
        .unwrap()
        .expect("deal");
        assert!(deal_out.contains("<taste_art_direction"));
        assert!(deal_out.contains("Fintech / Ledger Trade"));
        assert!(deal_out.contains("DESIGN_VARIANCE=9/10"));
        assert!(deal_out.contains("MOTION_INTENSITY=8/10"));
        assert!(deal_out.contains("VISUAL_DENSITY=3/10"));

        // 3. design_audit: gate, checklist, contrast, steer, waive
        let gate_out = dispatch("design_audit", &json!({"action": "gate"}), ws)
            .await
            .unwrap()
            .expect("gate");
        assert!(gate_out.contains("GATE: PASS"));

        let checklist_out = dispatch("design_audit", &json!({"action": "checklist"}), ws)
            .await
            .unwrap()
            .expect("checklist");
        assert!(checklist_out.contains("Front-End Production Checklist"));

        let unslop_out = dispatch("design_audit", &json!({"action": "unslop"}), ws)
            .await
            .unwrap()
            .expect("unslop");
        assert!(unslop_out.contains("Unslop Multi-Stack UI/UX Doctor"));

        let humanize_out = dispatch(
            "design_audit",
            &json!({"action": "humanize", "text": "Great question! Let us delve into this vibrant tapestry. Hope this helps!"}),
            ws,
        )
        .await
        .unwrap()
        .expect("humanize");
        assert!(humanize_out.contains("AI_TELLS_FOUND"));

        let contrast_out = dispatch(
            "design_audit",
            &json!({"action": "contrast", "fg": "#CCCCCC", "bg": "#FFFFFF"}),
            ws,
        )
        .await
        .unwrap()
        .expect("contrast");
        assert!(contrast_out.contains("FAIL"));
        assert!(contrast_out.contains("Suggested AA Foreground"));

        let steer_out = dispatch(
            "design_audit",
            &json!({"action": "steer", "mode": "bolder"}),
            ws,
        )
        .await
        .unwrap()
        .expect("steer");
        assert!(steer_out.contains("Bolder Visual Distinction"));

        // 4. design_motion: spring, curves, safe_area, loop_math
        let spring_out = dispatch(
            "design_motion",
            &json!({"action": "spring", "stiffness": 300, "damping": 20, "mass": 1.0}),
            ws,
        )
        .await
        .unwrap()
        .expect("spring");
        assert!(spring_out.contains("linear(0.0000, "));

        let safe_out = dispatch(
            "design_motion",
            &json!({"action": "safe_area", "format": "9:16"}),
            ws,
        )
        .await
        .unwrap()
        .expect("safe_area");
        assert!(safe_out.contains("1080x1920"));

        let loop_out = dispatch(
            "design_motion",
            &json!({"action": "loop_math", "fps": 60, "duration_sec": 3.0, "item_count": 6}),
            ws,
        )
        .await
        .unwrap()
        .expect("loop_math");
        assert!(loop_out.contains("0..=179"));
    }
}
