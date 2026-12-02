use super::accessibility::AccessibilityManager;
use super::driver::CdpClient;
use super::page_agent::PageAgent;
use super::AriaElement;
use crate::error::{Result, ToolError};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

fn parse_lenient_f64(
    val: serde_json::Value,
    unit: &str,
) -> std::result::Result<Option<f64>, String> {
    match val {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::Number(n) => n
            .as_f64()
            .map(Some)
            .ok_or_else(|| "invalid numeric value".to_string()),
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            let stripped = trimmed.trim_end_matches(unit).trim();
            stripped
                .parse::<f64>()
                .or_else(|_| trimmed.parse::<f64>())
                .map(Some)
                .map_err(|_| format!("invalid numeric string '{}'", s))
        }
        _ => Err("expected number or numeric string".to_string()),
    }
}

fn deserialize_u64_lenient<'de, D>(deserializer: D) -> std::result::Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    parse_lenient_f64(val, "ms")
        .map_err(serde::de::Error::custom)?
        .map(|f| f.max(0.0) as u64)
        .ok_or_else(|| serde::de::Error::custom("expected integer or numeric string"))
}

fn deserialize_opt_u64_lenient<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<serde_json::Value>::deserialize(deserializer)?;
    match opt {
        None => Ok(None),
        Some(v) => Ok(parse_lenient_f64(v, "ms")
            .map_err(serde::de::Error::custom)?
            .map(|f| f.max(0.0) as u64)),
    }
}

fn deserialize_i32_lenient<'de, D>(deserializer: D) -> std::result::Result<i32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    parse_lenient_f64(val, "px")
        .map_err(serde::de::Error::custom)?
        .map(|f| f as i32)
        .ok_or_else(|| serde::de::Error::custom("expected integer or numeric string"))
}

fn deserialize_opt_i32_lenient<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<i32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<serde_json::Value>::deserialize(deserializer)?;
    match opt {
        None => Ok(None),
        Some(v) => Ok(parse_lenient_f64(v, "px")
            .map_err(serde::de::Error::custom)?
            .map(|f| f as i32)),
    }
}

fn deserialize_opt_u32_lenient<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<serde_json::Value>::deserialize(deserializer)?;
    match opt {
        None => Ok(None),
        Some(v) => Ok(parse_lenient_f64(v, "px")
            .map_err(serde::de::Error::custom)?
            .map(|f| f.max(0.0) as u32)),
    }
}

fn deserialize_opt_f64_lenient<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<f64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<serde_json::Value>::deserialize(deserializer)?;
    match opt {
        None => Ok(None),
        Some(v) => Ok(parse_lenient_f64(v, "s")
            .map_err(serde::de::Error::custom)?
            .map(|f| f.max(0.0))),
    }
}

/// Declarative browser action step in a multi-action batch pipeline
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum BatchStep {
    Navigate {
        url: String,
    },
    Click {
        #[serde(default, rename = "ref")]
        target_ref: Option<String>,
        #[serde(default)]
        selector: Option<String>,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
    },
    Hover {
        #[serde(default, rename = "ref")]
        target_ref: Option<String>,
        #[serde(default)]
        selector: Option<String>,
    },
    Fill {
        #[serde(default, rename = "ref")]
        target_ref: Option<String>,
        #[serde(default)]
        selector: Option<String>,
        text: String,
    },
    SelectOption {
        #[serde(default, rename = "ref")]
        target_ref: Option<String>,
        #[serde(default)]
        selector: Option<String>,
        option_text: String,
    },
    #[serde(alias = "scroll_y")]
    Scroll {
        #[serde(default)]
        direction: Option<String>,
        #[serde(
            default,
            alias = "pixels",
            alias = "amount",
            alias = "delta_y",
            alias = "scroll_y",
            deserialize_with = "deserialize_opt_i32_lenient"
        )]
        y: Option<i32>,
        #[serde(default, alias = "scroll_to")]
        selector: Option<String>,
    },
    ScrollTo {
        #[serde(
            default,
            alias = "pixels",
            alias = "amount",
            alias = "scroll_y",
            deserialize_with = "deserialize_opt_i32_lenient"
        )]
        y: Option<i32>,
        #[serde(default, alias = "scroll_to")]
        selector: Option<String>,
    },
    ScrollHorizontal {
        direction: String,
        #[serde(
            default,
            alias = "amount",
            deserialize_with = "deserialize_opt_i32_lenient"
        )]
        pixels: Option<i32>,
        #[serde(default)]
        selector: Option<String>,
    },
    ScrollContainer {
        #[serde(default)]
        selector: Option<String>,
        #[serde(default, rename = "ref")]
        target_ref: Option<String>,
        #[serde(alias = "amount", deserialize_with = "deserialize_i32_lenient")]
        pixels: i32,
    },
    WaitForSelector {
        selector: String,
        #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
        timeout_ms: Option<u64>,
    },
    WaitForNetworkIdle {
        #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
        timeout_ms: Option<u64>,
    },
    #[serde(
        alias = "wait",
        alias = "delay",
        alias = "wait_for_delay",
        alias = "sleep",
        alias = "pause"
    )]
    WaitDelay {
        #[serde(
            default,
            alias = "wait_ms",
            alias = "timeout_ms",
            alias = "duration_ms",
            alias = "delay_ms",
            deserialize_with = "deserialize_u64_lenient"
        )]
        ms: u64,
        #[serde(
            default,
            alias = "secs",
            alias = "sec",
            alias = "s",
            alias = "duration",
            alias = "duration_seconds",
            alias = "delay_seconds",
            alias = "wait_seconds",
            deserialize_with = "deserialize_opt_f64_lenient"
        )]
        seconds: Option<f64>,
    },
    #[serde(alias = "eval_js", alias = "eval", alias = "js")]
    EvaluateJs {
        #[serde(alias = "expression", alias = "code")]
        script: String,
    },
    AssertText {
        text: String,
        #[serde(default)]
        selector: Option<String>,
    },
    #[serde(alias = "emulate_viewport", alias = "set_viewport", alias = "resize")]
    Emulate {
        #[serde(default, alias = "preset", alias = "device")]
        viewport: Option<String>,
        #[serde(default, deserialize_with = "deserialize_opt_u32_lenient")]
        width: Option<u32>,
        #[serde(default, deserialize_with = "deserialize_opt_u32_lenient")]
        height: Option<u32>,
    },
    Screenshot {
        #[serde(default)]
        path: Option<String>,
        #[serde(default, alias = "scroll_to")]
        selector: Option<String>,
        #[serde(default, alias = "y", deserialize_with = "deserialize_opt_i32_lenient")]
        scroll_y: Option<i32>,
    },
    #[serde(alias = "key", alias = "keypress", alias = "keyboard")]
    PressKey {
        key: String,
        #[serde(default, rename = "ref")]
        target_ref: Option<String>,
        #[serde(default)]
        selector: Option<String>,
        #[serde(default)]
        modifiers: Option<u32>,
    },
    #[serde(alias = "drag_and_drop", alias = "dnd")]
    Drag {
        #[serde(default, alias = "from_ref")]
        source_ref: Option<String>,
        #[serde(default, alias = "from_selector")]
        source_selector: Option<String>,
        #[serde(default, alias = "to_ref")]
        target_ref: Option<String>,
        #[serde(default, alias = "to_selector")]
        target_selector: Option<String>,
        #[serde(default, deserialize_with = "deserialize_opt_i32_lenient")]
        dx: Option<i32>,
        #[serde(default, deserialize_with = "deserialize_opt_i32_lenient")]
        dy: Option<i32>,
    },
    #[serde(alias = "check", alias = "toggle_check")]
    SetChecked {
        #[serde(default, rename = "ref")]
        target_ref: Option<String>,
        #[serde(default)]
        selector: Option<String>,
        #[serde(default = "default_checked_true")]
        checked: bool,
    },
    WaitForText {
        text: String,
        #[serde(default)]
        selector: Option<String>,
        #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
        timeout_ms: Option<u64>,
    },
    AssertSelector {
        selector: String,
    },
    AssertUrl {
        #[serde(alias = "url", alias = "pattern")]
        url_contains: String,
    },
    #[serde(alias = "inspect", alias = "dom_snapshot", alias = "a11y_snapshot")]
    Snapshot {},
}

const fn default_checked_true() -> bool {
    true
}

impl BatchStep {
    /// Parses a JSON array of batch action steps, normalizing common step discriminator
    /// aliases (`"type"`, `"op"`, `"step"`) into `"action"` when `"action"` is omitted.
    pub fn parse_steps(
        actions_val: &serde_json::Value,
    ) -> std::result::Result<Vec<Self>, serde_json::Error> {
        let normalized = match actions_val {
            serde_json::Value::Array(items) => serde_json::Value::Array(
                items
                    .iter()
                    .map(|item| {
                        let Some(obj) = item.as_object() else {
                            return item.clone();
                        };
                        if obj.contains_key("action") {
                            return item.clone();
                        }
                        let mut cloned = obj.clone();
                        for alias in ["type", "op", "step"] {
                            if let Some(val) = cloned.remove(alias) {
                                cloned.insert("action".to_string(), val);
                                break;
                            }
                        }
                        serde_json::Value::Object(cloned)
                    })
                    .collect(),
            ),
            other => other.clone(),
        };
        serde_json::from_value(normalized)
    }
}

/// Recorded outcome of an individual batch step
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchStepOutcome {
    pub step_number: usize,
    pub action: String,
    pub detail: String,
    pub success: bool,
    pub duration_ms: u64,
}

/// Dispatches DOM interaction commands and returns the updated page snapshot
pub struct BrowserInteractor;

impl BrowserInteractor {
    pub(crate) async fn refresh_accessibility_tree(
        cdp: &CdpClient,
        acc_mgr: &mut AccessibilityManager,
    ) -> (
        u32,
        Vec<AriaElement>,
        Option<super::page_agent::PageMetrics>,
    ) {
        let rev = acc_mgr.revision();
        let updated_elements =
            if let Ok(visual_elements) = PageAgent::scan_visual_tree_at_revision(cdp, rev).await {
                if !visual_elements.is_empty() {
                    acc_mgr.sync_from_visual_elements(&visual_elements)
                } else {
                    let updated_html = cdp.get_document_html().await.unwrap_or_default();
                    acc_mgr.update_from_html(&updated_html)
                }
            } else {
                let updated_html = cdp.get_document_html().await.unwrap_or_default();
                acc_mgr.update_from_html(&updated_html)
            };
        let metrics = PageAgent::get_page_metrics(cdp).await.ok();
        (rev, updated_elements, metrics)
    }

    async fn settle_and_refresh_tree(
        cdp: &CdpClient,
        acc_mgr: &mut AccessibilityManager,
        settle_ms: u64,
    ) -> (
        u32,
        Vec<AriaElement>,
        Option<super::page_agent::PageMetrics>,
    ) {
        let _ = cdp
            .wait_for_network_idle(Duration::from_millis(settle_ms))
            .await;
        acc_mgr.next_revision();
        Self::refresh_accessibility_tree(cdp, acc_mgr).await
    }

    /// Clicks an element identified by its ARIA reference (@v1:e1) or selector with dual-dispatch
    pub async fn click_element(
        cdp: &CdpClient,
        target_ref: &str,
        acc_mgr: &mut AccessibilityManager,
    ) -> Result<String> {
        let el_opt = acc_mgr.resolve_ref(target_ref).ok().cloned();
        let target_name = el_opt
            .as_ref()
            .map(|e| e.name.as_str())
            .unwrap_or(target_ref);
        let tag = el_opt.as_ref().map(|e| e.tag.as_str()).unwrap_or("element");
        let looks_like_css_selector = el_opt.is_none()
            && !target_ref.starts_with("@v")
            && target_ref
                .bytes()
                .any(|b| matches!(b, b'[' | b'.' | b'#' | b'>' | b':' | b' '));
        let selector_hint = el_opt
            .as_ref()
            .and_then(|e| e.attributes.get("selector"))
            .map(|s| s.as_str())
            .or_else(|| looks_like_css_selector.then_some(target_ref));

        tracing::info!(
            target_ref = %target_ref,
            tag = %tag,
            name = %target_name,
            "Executing dual-dispatch browser click with visual aura"
        );

        // 1. In-page click via PageAgent probe (updates visual aura, cursor glide, ripple, and dispatches W3C DOM events)
        let (cx, cy, clicked_name) =
            match PageAgent::click_element_with_aura(cdp, target_ref, target_name, selector_hint)
                .await
            {
                Ok(coords) => coords,
                Err(e) => {
                    if let Some(ref el) = el_opt {
                        let click_js = build_click_js(el);
                        let exec_res = cdp.evaluate_js(&click_js).await?;
                        if exec_res.starts_with("Error:") {
                            return Err(ToolError::CommandExec(format!(
                                "Failed clicking element '{}' ({}): {}",
                                target_ref, el.name, exec_res
                            ))
                            .into());
                        }
                        (100.0, 100.0, el.name.clone())
                    } else {
                        return Err(e);
                    }
                }
            };

        // 2. Dual-dispatch: also trigger native OS-level CDP mouse click at (cx, cy)
        if cx > 0.0 || cy > 0.0 {
            let _ = cdp.mouse_click_at(cx, cy).await;
        }

        let (rev, updated_elements, metrics) =
            Self::settle_and_refresh_tree(cdp, acc_mgr, 500).await;

        let confirmation = format!(
            "Clicked **{}** `<{}>` \"{}\" at ({:.0}, {:.0}) (DOM updated to revision v{} with {} interactive elements):\n\n",
            target_ref,
            tag,
            clicked_name,
            cx,
            cy,
            rev,
            updated_elements.len()
        );

        let report = format_updated_tree(
            rev,
            acc_mgr.prev_elements(),
            &updated_elements,
            metrics.as_ref(),
        );
        Ok(format!("{}{}", confirmation, report))
    }

    /// Types text into an input or textarea element (@v1:e2)
    pub async fn fill_element(
        cdp: &CdpClient,
        target_ref: &str,
        text: &str,
        acc_mgr: &mut AccessibilityManager,
    ) -> Result<String> {
        let (resolved_text, is_secret) = super::guard::resolve_secret_input(text)?;
        let el = acc_mgr.resolve_ref(target_ref)?.clone();
        let is_password = is_secret
            || el
                .attributes
                .get("type")
                .is_some_and(|t| t.eq_ignore_ascii_case("password"));
        let selector_hint = el.attributes.get("selector").map(|s| s.as_str());

        tracing::info!(
            target_ref = %target_ref,
            tag = %el.tag,
            text_len = resolved_text.len(),
            secret = is_password,
            "Executing browser text fill with visual aura"
        );

        if PageAgent::fill_element_with_aura(
            cdp,
            target_ref,
            &el.name,
            selector_hint,
            &resolved_text,
        )
        .await
        .is_err()
        {
            let fill_js = build_fill_js(&el, &resolved_text);
            let exec_res = cdp.evaluate_js(&fill_js).await?;

            if exec_res.starts_with("Error:") {
                return Err(ToolError::CommandExec(format!(
                    "Failed filling element '{}' ({}): {}",
                    target_ref, el.name, exec_res
                ))
                .into());
            }
        }

        let (rev, updated_elements, metrics) =
            Self::settle_and_refresh_tree(cdp, acc_mgr, 300).await;

        let shown_val = if is_password { "[REDACTED]" } else { text };
        let confirmation = format!(
            "Filled **{}** `<{}>` \"{}\" with \"{}\" (revision v{}):\n\n",
            target_ref, el.tag, el.name, shown_val, rev
        );

        let report = format_updated_tree(
            rev,
            acc_mgr.prev_elements(),
            &updated_elements,
            metrics.as_ref(),
        );
        Ok(format!("{}{}", confirmation, report))
    }

    /// Builds the Chrome CDP evaluation script for viewport scrolling
    pub fn build_scroll_js(direction: &str) -> &'static str {
        match direction.to_lowercase().as_str() {
            "up" | "pageup" => {
                "(() => { window.scrollBy(0, -window.innerHeight * 0.75); return 'scrolled_up'; })()"
            }
            "down" | "pagedown" => {
                "(() => { window.scrollBy(0, window.innerHeight * 0.75); return 'scrolled_down'; })()"
            }
            "top" => "(() => { window.scrollTo(0, 0); return 'scrolled_top'; })()",
            "bottom" => "(() => { window.scrollTo(0, document.body.scrollHeight); return 'scrolled_bottom'; })()",
            _ => "(() => { window.scrollBy(0, 500); return 'scrolled_down'; })()",
        }
    }

    /// Scrolls the viewport in the specified direction ("up", "down", "top", "bottom")
    /// Uses intelligent container fallback + native CDP mouse wheel dispatch
    pub async fn scroll_page(cdp: &CdpClient, direction: &str) -> Result<String> {
        // 1. In-page scroll with container fallback and simulator aura update
        let _ = PageAgent::scroll_with_container_fallback(cdp, direction, None).await;

        // 2. Dual-dispatch: also issue CDP native mouse wheel scroll at center of viewport
        let metrics: super::page_agent::PageMetrics =
            PageAgent::get_page_metrics(cdp).await.unwrap_or_default();
        let vw = if metrics.viewport_width > 0.0 {
            metrics.viewport_width
        } else {
            1280.0
        };
        let vh = if metrics.viewport_height > 0.0 {
            metrics.viewport_height
        } else {
            800.0
        };
        let scroll_delta = match direction.to_lowercase().as_str() {
            "up" | "pageup" => -500.0,
            "top" => -2000.0,
            "bottom" => 2000.0,
            _ => 500.0,
        };
        let _ = cdp
            .mouse_wheel_scroll(vw / 2.0, vh / 2.0, 0.0, scroll_delta)
            .await;

        tokio::time::sleep(Duration::from_millis(200)).await;
        if let Ok(updated_metrics) = PageAgent::get_page_metrics(cdp).await {
            Ok(format!(
                "Scrolled page {} ({})",
                direction,
                updated_metrics.format_summary()
            ))
        } else {
            Ok(format!("Scrolled page {}", direction))
        }
    }

    /// Hovers over an interactive element identified by its ARIA reference (@v1:e1)
    pub async fn hover_element(
        cdp: &CdpClient,
        target_ref: &str,
        acc_mgr: &mut AccessibilityManager,
    ) -> Result<String> {
        let el = acc_mgr.resolve_ref(target_ref)?.clone();
        let selector_hint = el.attributes.get("selector").map(|s| s.as_str());

        tracing::info!(
            target_ref = %target_ref,
            tag = %el.tag,
            name = %el.name,
            "Executing browser hover with visual aura"
        );

        if PageAgent::hover_element_with_aura(cdp, target_ref, &el.name, selector_hint)
            .await
            .is_err()
        {
            let hover_js = build_hover_js(&el);
            let exec_res = cdp.evaluate_js(&hover_js).await?;

            if exec_res.starts_with("Error:") {
                return Err(ToolError::CommandExec(format!(
                    "Failed hovering element '{}' ({}): {}",
                    target_ref, el.name, exec_res
                ))
                .into());
            }
        }

        let (rev, updated_elements, metrics) =
            Self::settle_and_refresh_tree(cdp, acc_mgr, 300).await;

        let confirmation = format!(
            "Hovered over **{}** `<{}>` \"{}\" (DOM revision v{} with {} interactive elements):\n\n",
            target_ref,
            el.tag,
            el.name,
            rev,
            updated_elements.len()
        );

        let report = format_updated_tree(
            rev,
            acc_mgr.prev_elements(),
            &updated_elements,
            metrics.as_ref(),
        );
        Ok(format!("{}{}", confirmation, report))
    }

    /// Selects an option from a `<select>` dropdown by its visible text or value
    pub async fn select_option(
        cdp: &CdpClient,
        target_ref: &str,
        option_text: &str,
        acc_mgr: &mut AccessibilityManager,
    ) -> Result<String> {
        let el = acc_mgr.resolve_ref(target_ref)?.clone();
        let selector_hint = el.attributes.get("selector").map(|s| s.as_str());

        tracing::info!(
            target_ref = %target_ref,
            tag = %el.tag,
            option_text = %option_text,
            "Executing browser select option with visual aura"
        );

        if PageAgent::select_option_with_aura(cdp, target_ref, &el.name, selector_hint, option_text)
            .await
            .is_err()
        {
            let select_js = build_select_option_js(&el, option_text);
            let exec_res = cdp.evaluate_js(&select_js).await?;

            if exec_res.starts_with("Error:") {
                return Err(ToolError::CommandExec(format!(
                    "Failed selecting option '{}' in element '{}' ({}): {}",
                    option_text, target_ref, el.name, exec_res
                ))
                .into());
            }
        }

        let (rev, updated_elements, metrics) =
            Self::settle_and_refresh_tree(cdp, acc_mgr, 300).await;

        let confirmation = format!(
            "Selected option \"{}\" in **{}** `<{}>` (revision v{}):\n\n",
            option_text, target_ref, el.tag, rev
        );

        let report = format_updated_tree(
            rev,
            acc_mgr.prev_elements(),
            &updated_elements,
            metrics.as_ref(),
        );
        Ok(format!("{}{}", confirmation, report))
    }

    /// Scrolls horizontally left or right across the page or within a specific scrollable container
    pub async fn scroll_horizontally(
        cdp: &CdpClient,
        direction: &str,
        pixels: Option<i32>,
        selector: Option<&str>,
    ) -> Result<String> {
        let _ = PageAgent::update_simulator_action(
            cdp,
            &format!("Scrolling horizontally {}...", direction),
            640.0,
            400.0,
            false,
        )
        .await;
        let scroll_js = build_horizontal_scroll_js(direction, pixels, selector);
        cdp.evaluate_js(&scroll_js).await?;
        tokio::time::sleep(Duration::from_millis(200)).await;

        let target_desc = selector
            .map(|s| format!(" container '{}'", s))
            .unwrap_or_else(|| " page".to_string());
        Ok(format!(
            "Scrolled{} horizontally {}",
            target_desc, direction
        ))
    }

    /// Scrolls a specific scrollable container by vertical pixels
    pub async fn scroll_container(
        cdp: &CdpClient,
        selector: Option<&str>,
        target_ref: Option<&str>,
        pixels: i32,
        acc_mgr: &AccessibilityManager,
    ) -> Result<String> {
        let el = if let Some(r) = target_ref {
            Some(acc_mgr.resolve_ref(r)?.clone())
        } else {
            None
        };

        let _ = PageAgent::update_simulator_action(
            cdp,
            &format!("Scrolling container by {}px...", pixels),
            640.0,
            400.0,
            false,
        )
        .await;
        let scroll_js = build_container_scroll_js(selector, el.as_ref(), pixels);
        let res = cdp.evaluate_js(&scroll_js).await?;
        if res.starts_with("Error:") {
            return Err(ToolError::CommandExec(res).into());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;

        Ok(format!("Scrolled container by {}px", pixels))
    }

    /// Polls cleanly until `text` appears inside `selector` (or `document.body`) within `timeout_dur`
    pub async fn wait_for_text(
        cdp: &CdpClient,
        text: &str,
        selector: Option<&str>,
        timeout_dur: Duration,
    ) -> Result<()> {
        let text_json = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
        let check_js = match selector {
            Some(sel) => {
                let sel_json = serde_json::to_string(sel).unwrap_or_else(|_| "\"body\"".to_string());
                format!(
                    "(() => {{ const el = document.querySelector({sel_json}); return Boolean(el && (el.innerText || el.textContent || '').includes({text_json})); }})()"
                )
            }
            None => format!(
                "Boolean(document.body && (document.body.innerText || document.body.textContent || '').includes({text_json}))"
            ),
        };
        let start = std::time::Instant::now();
        while start.elapsed() < timeout_dur {
            if let Ok(res) = cdp.evaluate_js(&check_js).await {
                if res.trim() == "true" {
                    return Ok(());
                }
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        Err(ToolError::CommandExec(format!(
            "Timed out after {:?} waiting for text {:?}",
            timeout_dur, text
        ))
        .into())
    }

    /// Executes an atomic pipeline of browser actions sequentially in a single turn
    pub async fn execute_batch(
        cdp: &CdpClient,
        steps: &[BatchStep],
        acc_mgr: &mut AccessibilityManager,
        workspace_root: &std::path::Path,
    ) -> Result<String> {
        let mut outcomes = Vec::with_capacity(steps.len());
        let mut failure: Option<String> = None;
        let mut scrolled_by_selector_screenshot = false;

        // Disable smooth scrolling during batch execution so programmatic scrollTo/scrollBy calls settle immediately
        let _ = cdp
            .evaluate_js(
                "(() => { if (document.documentElement) document.documentElement.style.scrollBehavior = 'auto'; if (document.body) document.body.style.scrollBehavior = 'auto'; return true; })()",
            )
            .await;

        for (idx, step) in steps.iter().enumerate() {
            let step_num = idx + 1;
            let start_time = std::time::Instant::now();

            let (step_action, step_detail, res): (&str, String, Result<()>) = match step {
                BatchStep::Navigate { url } => {
                    scrolled_by_selector_screenshot = false;
                    let action = "navigate";
                    let detail = format!("Navigated to '{}'", url);
                    (action, detail, cdp.navigate(url).await)
                }
                BatchStep::Click {
                    target_ref,
                    selector,
                    x,
                    y,
                } => {
                    let action = "click";
                    if let (Some(cx), Some(cy)) = (*x, *y) {
                        let detail = format!("Clicked coordinates ({cx:.0}, {cy:.0})");
                        let click_res = cdp.click_at_xy(cx, cy).await;
                        if click_res.is_ok() {
                            let _ = cdp.wait_for_network_idle(Duration::from_millis(300)).await;
                        }
                        (action, detail, click_res)
                    } else if let Some(r) = target_ref {
                        match acc_mgr.resolve_ref(r) {
                            Ok(el) => {
                                let el = el.clone();
                                let detail = format!("Clicked {} <{}> \"{}\"", r, el.tag, el.name);
                                let selector_hint =
                                    el.attributes.get("selector").map(|s| s.as_str());
                                let click_res = match PageAgent::click_element_with_aura(
                                    cdp,
                                    r,
                                    &el.name,
                                    selector_hint,
                                )
                                .await
                                {
                                    Ok((cx, cy, _)) => {
                                        if cx > 0.0 || cy > 0.0 {
                                            let _ = cdp.mouse_click_at(cx, cy).await;
                                        }
                                        Ok(())
                                    }
                                    Err(_) => {
                                        let click_js = build_click_js(&el);
                                        match cdp.evaluate_js(&click_js).await {
                                            Ok(res_str) if res_str.starts_with("Error:") => {
                                                Err(ToolError::CommandExec(format!(
                                                    "Click failed: {}",
                                                    res_str
                                                ))
                                                .into())
                                            }
                                            Ok(_) => Ok(()),
                                            Err(e) => Err(e),
                                        }
                                    }
                                };
                                let _ = cdp.wait_for_network_idle(Duration::from_millis(400)).await;
                                (action, detail, click_res)
                            }
                            Err(e) => (action, format!("Failed to resolve ref '{}'", r), Err(e)),
                        }
                    } else if let Some(sel) = selector {
                        let detail = format!("Clicked selector '{}'", sel);
                        let click_res = match PageAgent::click_element_with_aura(
                            cdp,
                            "",
                            "",
                            Some(sel),
                        )
                        .await
                        {
                            Ok((cx, cy, _)) => {
                                if cx > 0.0 || cy > 0.0 {
                                    let _ = cdp.mouse_click_at(cx, cy).await;
                                }
                                Ok(())
                            }
                            Err(_) => {
                                let click_js = build_click_by_selector_js(sel);
                                match cdp.evaluate_js(&click_js).await {
                                    Ok(res_str) if res_str.starts_with("Error:") => {
                                        Err(ToolError::CommandExec(format!(
                                            "Click failed: {}",
                                            res_str
                                        ))
                                        .into())
                                    }
                                    Ok(_) => Ok(()),
                                    Err(e) => Err(e),
                                }
                            }
                        };
                        if click_res.is_ok() {
                            let _ = cdp.wait_for_network_idle(Duration::from_millis(400)).await;
                        }
                        (action, detail, click_res)
                    } else {
                        (
                            action,
                            "Missing 'ref' or 'selector'".to_string(),
                            Err(ToolError::InvalidArguments {
                                name: "browser_batch".to_string(),
                                reason: "Click action requires either 'ref' or 'selector'"
                                    .to_string(),
                            }
                            .into()),
                        )
                    }
                }
                BatchStep::Fill {
                    target_ref,
                    selector,
                    text,
                } => {
                    let action = "fill";
                    match super::guard::resolve_secret_input(text) {
                        Err(e) => (
                            action,
                            "Secret handle resolution failed".to_string(),
                            Err(e),
                        ),
                        Ok((resolved_text, is_secret)) => {
                            let shown_text = if is_secret {
                                "[REDACTED]"
                            } else {
                                text.as_str()
                            };
                            if let Some(r) = target_ref {
                                match acc_mgr.resolve_ref(r) {
                                    Ok(el) => {
                                        let el = el.clone();
                                        let is_pw = is_secret
                                            || el.attributes.get("type").is_some_and(|t| {
                                                t.eq_ignore_ascii_case("password")
                                            });
                                        let disp = if is_pw { "[REDACTED]" } else { shown_text };
                                        let detail =
                                            format!("Filled {} <{}> with \"{}\"", r, el.tag, disp);
                                        let fill_js = build_fill_js(&el, &resolved_text);
                                        let exec_res = cdp.evaluate_js(&fill_js).await;
                                        match exec_res {
                                            Ok(res_str) if res_str.starts_with("Error:") => (
                                                action,
                                                detail,
                                                Err(ToolError::CommandExec(format!(
                                                    "Fill failed: {}",
                                                    res_str
                                                ))
                                                .into()),
                                            ),
                                            Ok(_) => (action, detail, Ok(())),
                                            Err(e) => (action, detail, Err(e)),
                                        }
                                    }
                                    Err(e) => {
                                        (action, format!("Failed to resolve ref '{}'", r), Err(e))
                                    }
                                }
                            } else if let Some(sel) = selector {
                                let detail =
                                    format!("Filled selector '{}' with \"{}\"", sel, shown_text);
                                let fill_js = build_fill_by_selector_js(sel, &resolved_text);
                                let exec_res = cdp.evaluate_js(&fill_js).await;
                                match exec_res {
                                    Ok(res_str) if res_str.starts_with("Error:") => (
                                        action,
                                        detail,
                                        Err(ToolError::CommandExec(format!(
                                            "Fill failed: {}",
                                            res_str
                                        ))
                                        .into()),
                                    ),
                                    Ok(_) => (action, detail, Ok(())),
                                    Err(e) => (action, detail, Err(e)),
                                }
                            } else {
                                (
                                    action,
                                    "Missing 'ref' or 'selector'".to_string(),
                                    Err(ToolError::InvalidArguments {
                                        name: "browser_batch".to_string(),
                                        reason: "Fill action requires either 'ref' or 'selector'"
                                            .to_string(),
                                    }
                                    .into()),
                                )
                            }
                        }
                    }
                }
                BatchStep::Hover {
                    target_ref,
                    selector,
                } => {
                    let action = "hover";
                    if let Some(r) = target_ref {
                        match acc_mgr.resolve_ref(r) {
                            Ok(el) => {
                                let el = el.clone();
                                let detail =
                                    format!("Hovered over {} <{}> \"{}\"", r, el.tag, el.name);
                                let hover_js = build_hover_js(&el);
                                let exec_res = cdp.evaluate_js(&hover_js).await;
                                match exec_res {
                                    Ok(res_str) if res_str.starts_with("Error:") => (
                                        action,
                                        detail,
                                        Err(ToolError::CommandExec(format!(
                                            "Hover failed: {}",
                                            res_str
                                        ))
                                        .into()),
                                    ),
                                    Ok(_) => {
                                        let _ = cdp
                                            .wait_for_network_idle(Duration::from_millis(300))
                                            .await;
                                        (action, detail, Ok(()))
                                    }
                                    Err(e) => (action, detail, Err(e)),
                                }
                            }
                            Err(e) => (action, format!("Failed to resolve ref '{}'", r), Err(e)),
                        }
                    } else if let Some(sel) = selector {
                        let detail = format!("Hovered over selector '{}'", sel);
                        let hover_js = build_hover_by_selector_js(sel);
                        let exec_res = cdp.evaluate_js(&hover_js).await;
                        match exec_res {
                            Ok(res_str) if res_str.starts_with("Error:") => (
                                action,
                                detail,
                                Err(ToolError::CommandExec(format!("Hover failed: {}", res_str))
                                    .into()),
                            ),
                            Ok(_) => {
                                let _ = cdp.wait_for_network_idle(Duration::from_millis(300)).await;
                                (action, detail, Ok(()))
                            }
                            Err(e) => (action, detail, Err(e)),
                        }
                    } else {
                        (
                            action,
                            "Missing 'ref' or 'selector'".to_string(),
                            Err(ToolError::InvalidArguments {
                                name: "browser_batch".to_string(),
                                reason: "Hover action requires either 'ref' or 'selector'"
                                    .to_string(),
                            }
                            .into()),
                        )
                    }
                }
                BatchStep::SelectOption {
                    target_ref,
                    selector,
                    option_text,
                } => {
                    let action = "select_option";
                    if let Some(r) = target_ref {
                        match acc_mgr.resolve_ref(r) {
                            Ok(el) => {
                                let el = el.clone();
                                let detail = format!(
                                    "Selected option \"{}\" in {} <{}>",
                                    option_text, r, el.tag
                                );
                                let select_js = build_select_option_js(&el, option_text);
                                let exec_res = cdp.evaluate_js(&select_js).await;
                                match exec_res {
                                    Ok(res_str) if res_str.starts_with("Error:") => (
                                        action,
                                        detail,
                                        Err(ToolError::CommandExec(format!(
                                            "Select option failed: {}",
                                            res_str
                                        ))
                                        .into()),
                                    ),
                                    Ok(_) => {
                                        let _ = cdp
                                            .wait_for_network_idle(Duration::from_millis(300))
                                            .await;
                                        (action, detail, Ok(()))
                                    }
                                    Err(e) => (action, detail, Err(e)),
                                }
                            }
                            Err(e) => (action, format!("Failed to resolve ref '{}'", r), Err(e)),
                        }
                    } else if let Some(sel) = selector {
                        let detail =
                            format!("Selected option \"{}\" in selector '{}'", option_text, sel);
                        let select_js = build_select_option_by_selector_js(sel, option_text);
                        let exec_res = cdp.evaluate_js(&select_js).await;
                        match exec_res {
                            Ok(res_str) if res_str.starts_with("Error:") => (
                                action,
                                detail,
                                Err(ToolError::CommandExec(format!(
                                    "Select option failed: {}",
                                    res_str
                                ))
                                .into()),
                            ),
                            Ok(_) => {
                                let _ = cdp.wait_for_network_idle(Duration::from_millis(300)).await;
                                (action, detail, Ok(()))
                            }
                            Err(e) => (action, detail, Err(e)),
                        }
                    } else {
                        (
                            action,
                            "Missing 'ref' or 'selector'".to_string(),
                            Err(ToolError::InvalidArguments {
                                name: "browser_batch".to_string(),
                                reason: "SelectOption requires either 'ref' or 'selector'"
                                    .to_string(),
                            }
                            .into()),
                        )
                    }
                }
                BatchStep::Scroll {
                    direction,
                    y,
                    selector,
                } => {
                    scrolled_by_selector_screenshot = false;
                    let action = "scroll";
                    if let Some(sel) = selector.as_deref().map(str::trim).filter(|s| !s.is_empty())
                    {
                        let detail = format!("Scrolled to selector '{}'", sel);
                        super::BrowserController::scroll_before_capture(cdp, Some(sel), None).await;
                        (action, detail, Ok(()))
                    } else if let Some(target_y) = y {
                        let detail = format!("Scrolled to y={}", target_y);
                        super::BrowserController::scroll_before_capture(cdp, None, Some(*target_y))
                            .await;
                        (action, detail, Ok(()))
                    } else {
                        let dir = direction.as_deref().unwrap_or("down");
                        let detail = format!("Scrolled {}", dir);
                        let scroll_js = Self::build_scroll_js(dir);
                        (action, detail, cdp.evaluate_js(scroll_js).await.map(|_| ()))
                    }
                }
                BatchStep::ScrollTo { y, selector } => {
                    scrolled_by_selector_screenshot = false;
                    let action = "scroll_to";
                    if let Some(sel) = selector.as_deref().map(str::trim).filter(|s| !s.is_empty())
                    {
                        let detail = format!("Scrolled to selector '{}'", sel);
                        super::BrowserController::scroll_before_capture(cdp, Some(sel), None).await;
                        (action, detail, Ok(()))
                    } else {
                        let target_y = y.unwrap_or(0);
                        let detail = format!("Scrolled to y={}", target_y);
                        super::BrowserController::scroll_before_capture(cdp, None, Some(target_y))
                            .await;
                        (action, detail, Ok(()))
                    }
                }
                BatchStep::ScrollHorizontal {
                    direction,
                    pixels,
                    selector,
                } => {
                    let action = "scroll_horizontal";
                    let detail = format!("Scrolled horizontally {}", direction);
                    let scroll_js =
                        build_horizontal_scroll_js(direction, *pixels, selector.as_deref());
                    (
                        action,
                        detail,
                        cdp.evaluate_js(&scroll_js).await.map(|_| ()),
                    )
                }
                BatchStep::ScrollContainer {
                    selector,
                    target_ref,
                    pixels,
                } => {
                    let action = "scroll_container";
                    let detail = format!("Scrolled container by {}px", pixels);
                    let el = if let Some(r) = target_ref {
                        match acc_mgr.resolve_ref(r) {
                            Ok(element) => Some(element.clone()),
                            Err(e) => return Err(e),
                        }
                    } else {
                        None
                    };
                    let scroll_js =
                        build_container_scroll_js(selector.as_deref(), el.as_ref(), *pixels);
                    let res = cdp.evaluate_js(&scroll_js).await;
                    match res {
                        Ok(res_str) if res_str.starts_with("Error:") => {
                            (action, detail, Err(ToolError::CommandExec(res_str).into()))
                        }
                        Ok(_) => (action, detail, Ok(())),
                        Err(e) => (action, detail, Err(e)),
                    }
                }
                BatchStep::WaitForSelector {
                    selector,
                    timeout_ms,
                } => {
                    let action = "wait_for_selector";
                    let detail = format!("Waited for selector '{}'", selector);
                    let dur = Duration::from_millis(timeout_ms.unwrap_or(5000));
                    (action, detail, cdp.wait_for_selector(selector, dur).await)
                }
                BatchStep::WaitForNetworkIdle { timeout_ms } => {
                    let action = "wait_for_network_idle";
                    let detail = "Waited for network idle".to_string();
                    let dur = Duration::from_millis(timeout_ms.unwrap_or(2000));
                    (action, detail, cdp.wait_for_network_idle(dur).await)
                }
                BatchStep::WaitDelay { ms, seconds } => {
                    let effective_ms = if *ms > 0 {
                        *ms
                    } else {
                        seconds.map(|s| (s * 1000.0) as u64).unwrap_or(500)
                    };
                    let action = "delay";
                    let detail = format!("Waited {}ms", effective_ms);
                    tokio::time::sleep(Duration::from_millis(effective_ms)).await;
                    (action, detail, Ok(()))
                }
                BatchStep::EvaluateJs { script } => {
                    let action = "eval_js";
                    match cdp.evaluate_js(script).await {
                        Ok(output) => (action, format!("Evaluated JS -> {}", output), Ok(())),
                        Err(e) => (action, "Failed evaluating JS".to_string(), Err(e)),
                    }
                }
                BatchStep::AssertText { text, selector } => {
                    let action = "assert_text";
                    let check_script = if let Some(sel) = selector {
                        format!(
                            "Boolean(document.querySelector(\"{}\")?.innerText?.includes({:?}))",
                            sel.replace('"', "\\\""),
                            text
                        )
                    } else {
                        format!("document.body.innerText.includes({:?})", text)
                    };
                    match cdp.evaluate_js(&check_script).await {
                        Ok(res) if res.trim() == "true" => (
                            action,
                            format!("Assertion passed: text {:?} is present", text),
                            Ok(()),
                        ),
                        Ok(_) => {
                            let detail = format!("Assertion failed: text {:?} not found", text);
                            (
                                action,
                                detail.clone(),
                                Err(ToolError::CommandExec(detail).into()),
                            )
                        }
                        Err(e) => (action, "Assertion evaluation failed".to_string(), Err(e)),
                    }
                }
                BatchStep::Emulate {
                    viewport,
                    width,
                    height,
                } => {
                    let action = "emulate";
                    match super::BrowserController::resolve_viewport_emulation(
                        viewport.as_deref(),
                        *width,
                        *height,
                    ) {
                        Ok(Some((clear_first, device_override, msg))) => {
                            let clear_res = if clear_first {
                                cdp.clear_device_metrics().await
                            } else {
                                Ok(())
                            };
                            let emu_res = match (clear_res, device_override) {
                                (Err(e), _) => Err(e),
                                (Ok(()), Some((w, h, mobile, scale))) => {
                                    cdp.emulate_device(w, h, mobile, scale).await
                                }
                                (Ok(()), None) => Ok(()),
                            };
                            (action, msg, emu_res)
                        }
                        Ok(None) => (
                            action,
                            "No viewport parameters provided".to_string(),
                            Ok(()),
                        ),
                        Err(e) => (action, format!("Invalid viewport emulation: {}", e), Err(e)),
                    }
                }
                BatchStep::Screenshot {
                    path,
                    selector,
                    scroll_y,
                } => {
                    let action = "screenshot";
                    let has_selector = selector
                        .as_deref()
                        .map(str::trim)
                        .is_some_and(|s| !s.is_empty());
                    let effective_scroll_y =
                        if !has_selector && scroll_y.is_none() && scrolled_by_selector_screenshot {
                            Some(0)
                        } else {
                            *scroll_y
                        };
                    super::BrowserController::scroll_before_capture(
                        cdp,
                        selector.as_deref(),
                        effective_scroll_y,
                    )
                    .await;
                    scrolled_by_selector_screenshot =
                        has_selector || effective_scroll_y.is_some_and(|y| y > 0);
                    let _ = cdp
                        .evaluate_js(
                            r#"(() => {
                                const vh = window.innerHeight || 900;
                                const candidates = document.querySelectorAll('.reveal, .reveal-left, .reveal-right, .reveal-scale, [data-reveal], [data-visible]');
                                for (const el of candidates) {
                                    const r = el.getBoundingClientRect();
                                    if (r.top < vh && r.bottom > 0) {
                                        el.classList.add('visible', 'is-visible', 'revealed');
                                        el.setAttribute('data-visible', 'true');
                                        el.setAttribute('data-revealed', 'true');
                                        el.style.transitionDelay = '0s';
                                        el.style.transitionDuration = '0s';
                                    }
                                }
                                return true;
                            })()"#,
                        )
                        .await;
                    match cdp.take_screenshot().await {
                        Ok(png_bytes) => {
                            let target_path = super::BrowserController::resolve_screenshot_path(
                                workspace_root,
                                path.as_deref(),
                            );
                            if let Some(parent) = target_path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            match std::fs::write(&target_path, &png_bytes) {
                                Ok(_) => (
                                    action,
                                    format!(
                                        "Captured screenshot saved to '{}'",
                                        target_path.display()
                                    ),
                                    Ok(()),
                                ),
                                Err(e) => (
                                    action,
                                    format!(
                                        "Failed writing screenshot to '{}'",
                                        target_path.display()
                                    ),
                                    Err(ToolError::FileOp {
                                        path: target_path.display().to_string(),
                                        source: e,
                                    }
                                    .into()),
                                ),
                            }
                        }
                        Err(e) => (action, "Failed taking screenshot".to_string(), Err(e)),
                    }
                }
                BatchStep::PressKey {
                    key,
                    target_ref,
                    selector,
                    modifiers,
                } => {
                    let action = "press_key";
                    let res = PageAgent::press_key_with_aura(
                        cdp,
                        key,
                        target_ref.as_deref(),
                        selector.as_deref(),
                        modifiers.unwrap_or(0),
                    )
                    .await
                    .map(|_| ());
                    let _ = cdp.wait_for_network_idle(Duration::from_millis(250)).await;
                    (action, format!("Pressed key '{key}'"), res)
                }
                BatchStep::Drag {
                    source_ref,
                    source_selector,
                    target_ref,
                    target_selector,
                    dx,
                    dy,
                } => {
                    let action = "drag";
                    let res = PageAgent::drag_and_drop_with_aura(
                        cdp,
                        source_ref.as_deref(),
                        source_selector.as_deref(),
                        target_ref.as_deref(),
                        target_selector.as_deref(),
                        *dx,
                        *dy,
                    )
                    .await
                    .map(|_| ());
                    (action, "Executed drag-and-drop".to_string(), res)
                }
                BatchStep::SetChecked {
                    target_ref,
                    selector,
                    checked,
                } => {
                    let action = "set_checked";
                    let res = PageAgent::set_checked_with_aura(
                        cdp,
                        target_ref.as_deref(),
                        selector.as_deref(),
                        *checked,
                    )
                    .await
                    .map(|_| ());
                    (action, format!("Set checked={checked}"), res)
                }
                BatchStep::WaitForText {
                    text,
                    selector,
                    timeout_ms,
                } => {
                    let action = "wait_for_text";
                    let dur = Duration::from_millis(timeout_ms.unwrap_or(4000));
                    let res = Self::wait_for_text(cdp, text, selector.as_deref(), dur).await;
                    (action, format!("Waited for text {:?}", text), res)
                }
                BatchStep::AssertSelector { selector } => {
                    let action = "assert_selector";
                    let js = format!(
                        "document.querySelector({}) !== null",
                        serde_json::to_string(selector).unwrap_or_else(|_| "\"\"".to_string())
                    );
                    match cdp.evaluate_js(&js).await {
                        Ok(v) if v.trim() == "true" => {
                            (action, format!("Selector '{selector}' exists"), Ok(()))
                        }
                        Ok(_) => {
                            let msg = format!("Assertion failed: selector '{selector}' not found");
                            (action, msg.clone(), Err(ToolError::CommandExec(msg).into()))
                        }
                        Err(e) => (
                            action,
                            "AssertSelector evaluation failed".to_string(),
                            Err(e),
                        ),
                    }
                }
                BatchStep::AssertUrl { url_contains } => {
                    let action = "assert_url";
                    let cur = cdp
                        .evaluate_js("window.location.href")
                        .await
                        .unwrap_or_default();
                    if cur.contains(url_contains.as_str()) {
                        (
                            action,
                            format!("URL '{cur}' contains '{url_contains}'"),
                            Ok(()),
                        )
                    } else {
                        let msg = format!(
                            "Assertion failed: current URL '{cur}' does not contain '{url_contains}'"
                        );
                        (action, msg.clone(), Err(ToolError::CommandExec(msg).into()))
                    }
                }
                BatchStep::Snapshot {} => {
                    let action = "snapshot";
                    let (rev, elements, _) = Self::settle_and_refresh_tree(cdp, acc_mgr, 100).await;
                    (
                        action,
                        format!(
                            "Refreshed live DOM/ARIA snapshot (@v{}, {} interactive element(s))",
                            rev,
                            elements.len()
                        ),
                        Ok(()),
                    )
                }
            };

            let duration_ms = start_time.elapsed().as_millis() as u64;

            match res {
                Ok(()) => {
                    outcomes.push(BatchStepOutcome {
                        step_number: step_num,
                        action: step_action.to_string(),
                        detail: step_detail,
                        success: true,
                        duration_ms,
                    });
                }
                Err(e) => {
                    outcomes.push(BatchStepOutcome {
                        step_number: step_num,
                        action: step_action.to_string(),
                        detail: format!("Failed: {}", e),
                        success: false,
                        duration_ms,
                    });
                    failure = Some(format!("Step {} failed: {}", step_num, e));
                    break;
                }
            }
        }

        // Update accessibility tree at end of batch via PageAgent live DOM scan
        let (batch_rev, updated_elements, batch_metrics) =
            Self::settle_and_refresh_tree(cdp, acc_mgr, 100).await;

        // Format detailed markdown response for agent
        let mut report = String::from("### Browser Batch Execution Report\n\n");
        let succeeded_count = outcomes.iter().filter(|o| o.success).count();

        if let Some(ref err) = failure {
            report.push_str(&format!("❌ **Batch halted with error:** {}\n", err));
            report.push_str(&format!(
                "Executed {} of {} step(s) before failure.\n\n",
                succeeded_count,
                steps.len()
            ));
        } else {
            report.push_str(&format!(
                "✅ **All {} step(s) executed successfully.**\n\n",
                steps.len()
            ));
        }

        report.push_str("#### Step Outcomes:\n");
        for o in &outcomes {
            let icon = if o.success { "✓" } else { "✗" };
            report.push_str(&format!(
                "{}. [{}] `{}` — {} (took {}ms)\n",
                o.step_number, icon, o.action, o.detail, o.duration_ms
            ));
        }
        report.push('\n');

        let tree_report = format_updated_tree(
            batch_rev,
            acc_mgr.prev_elements(),
            &updated_elements,
            batch_metrics.as_ref(),
        );
        report.push_str(&tree_report);

        if steps
            .iter()
            .any(|s| matches!(s, BatchStep::Screenshot { .. }))
            && failure.is_none()
        {
            let health_notes =
                super::BrowserController::collect_dom_and_visual_health_notes(cdp).await;
            if !health_notes.is_empty() {
                report.push_str("\n\n[DOM & Visual Health Observation]:\n");
                report.push_str(&health_notes.join("\n"));
            }
        }

        if failure.is_some() {
            Err(ToolError::CommandExec(report).into())
        } else {
            Ok(report)
        }
    }
}

const JS_CLICK_DISPATCH_BODY: &str = r#"target.scrollIntoView({ behavior: 'instant', block: 'center' });
            target.focus();
            const rect = target.getBoundingClientRect();
            const cx = rect.left + rect.width / 2;
            const cy = rect.top + rect.height / 2;
            const ptrOpts = { bubbles: true, cancelable: true, view: window, clientX: cx, clientY: cy, button: 0, pointerType: 'mouse' };
            const mouseOpts = { bubbles: true, cancelable: true, view: window, clientX: cx, clientY: cy, button: 0 };
            if (typeof PointerEvent === 'function') {
                target.dispatchEvent(new PointerEvent('pointerdown', ptrOpts));
            }
            target.dispatchEvent(new MouseEvent('mousedown', mouseOpts));
            if (typeof PointerEvent === 'function') {
                target.dispatchEvent(new PointerEvent('pointerup', ptrOpts));
            }
            target.dispatchEvent(new MouseEvent('mouseup', mouseOpts));
            if (typeof target.click === 'function') {
                target.click();
            } else {
                target.dispatchEvent(new MouseEvent('click', mouseOpts));
            }
            return 'OK';"#;

const JS_FILL_DISPATCH_BODY: &str = r#"target.scrollIntoView({ behavior: 'instant', block: 'center' });
            target.focus();

            if (target.isContentEditable || target.getAttribute('contenteditable') === 'true') {
                let inserted = false;
                try {
                    if (target.dispatchEvent(new InputEvent('beforeinput', { bubbles: true, cancelable: true, inputType: 'insertText', data: p.text }))) {
                        target.innerText = p.text;
                        target.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: p.text }));
                        inserted = target.innerText.trim() === p.text.trim();
                    }
                } catch (_) {}
                if (!inserted) {
                    try {
                        const doc = target.ownerDocument || document;
                        const sel = (doc.defaultView || window).getSelection();
                        const range = doc.createRange();
                        range.selectNodeContents(target);
                        sel?.removeAllRanges();
                        sel?.addRange(range);
                        doc.execCommand('delete', false);
                        doc.execCommand('insertText', false, p.text);
                    } catch (_) {
                        target.innerText = p.text;
                    }
                }
                target.dispatchEvent(new Event('change', { bubbles: true }));
                target.blur();
                return 'OK';
            }

            try {
                const proto = Object.getPrototypeOf(target);
                const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set
                    || Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')?.set
                    || Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')?.set;
                if (setter) {
                    setter.call(target, p.text);
                } else {
                    target.value = p.text;
                }
                if (target._valueTracker) {
                    target._valueTracker.setValue('');
                }
            } catch (_) {
                target.value = p.text;
            }
            target.dispatchEvent(new Event('input', { bubbles: true }));
            target.dispatchEvent(new Event('change', { bubbles: true }));
            return 'OK';"#;

const JS_HOVER_DISPATCH_BODY: &str = r#"target.scrollIntoView({ behavior: 'instant', block: 'center' });
            const rect = target.getBoundingClientRect();
            const x = rect.left + rect.width / 2;
            const y = rect.top + rect.height / 2;
            const pointerOpts = { bubbles: true, cancelable: true, clientX: x, clientY: y, pointerType: 'mouse' };
            const mouseOpts = { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0 };
            target.dispatchEvent(new PointerEvent('pointerover', pointerOpts));
            target.dispatchEvent(new PointerEvent('pointerenter', Object.assign({}, pointerOpts, { bubbles: false })));
            target.dispatchEvent(new MouseEvent('mouseover', mouseOpts));
            target.dispatchEvent(new MouseEvent('mouseenter', Object.assign({}, mouseOpts, { bubbles: false })));
            return 'OK';"#;

const JS_SELECT_OPTION_DISPATCH_BODY: &str = r#"target.scrollIntoView({ behavior: 'instant', block: 'center' });
            target.focus();

            const options = Array.from(target.options);
            const opt = options.find(o => {
                const t = (o.text || '').trim().toLowerCase();
                const v = (o.value || '').trim().toLowerCase();
                const targetText = p.option_text.trim().toLowerCase();
                return t === targetText || v === targetText || t.includes(targetText);
            });

            if (!opt) return 'Error: Option matching "' + p.option_text + '" not found in <select>';
            target.value = opt.value;
            target.dispatchEvent(new Event('input', { bubbles: true }));
            target.dispatchEvent(new Event('change', { bubbles: true }));
            return 'OK';"#;

fn build_click_js(el: &AriaElement) -> String {
    let payload = json!({
        "ref": &el.ref_id,
        "tag": &el.tag,
        "name": &el.name,
        "aria_label": el.attributes.get("aria-label").map(|s| s.as_str()).unwrap_or(""),
        "id": el.attributes.get("id").map(|s| s.as_str()).unwrap_or(""),
        "attr_name": el.attributes.get("name").map(|s| s.as_str()).unwrap_or(""),
        "href": el.attributes.get("href").map(|s| s.as_str()).unwrap_or(""),
    });

    format!(
        r#"(function() {{
            const p = {payload};
            const norm = s => String(s || '').replace(/\s+/g, ' ').trim().toLowerCase();
            const wantName = norm(p.name);
            let target = null;
            if (window.__minicode_page_agent && typeof window.__minicode_page_agent.resolveElement === 'function') {{
                target = window.__minicode_page_agent.resolveElement(p.ref, p.name, null);
            }}
            if (!target && p.ref) {{
                try {{ target = document.querySelector('[data-minicode-ref="' + CSS.escape(p.ref) + '"]'); }} catch (_) {{}}
            }}
            if (!target && p.id) {{
                target = document.getElementById(p.id);
            }}
            if (!target && p.aria_label) {{
                try {{ target = document.querySelector('[aria-label="' + CSS.escape(p.aria_label) + '"]'); }} catch (_) {{}}
            }}
            if (!target && p.attr_name) {{
                try {{ target = document.querySelector('[name="' + CSS.escape(p.attr_name) + '"]'); }} catch (_) {{}}
            }}
            if (!target && p.href) {{
                try {{ target = document.querySelector('[href="' + CSS.escape(p.href) + '"]'); }} catch (_) {{}}
            }}
            if (!target) {{
                const candidates = Array.from(document.querySelectorAll(p.tag));
                target = candidates.find(el => {{
                    if (p.id && el.id === p.id) return true;
                    if (p.attr_name && el.name === p.attr_name) return true;
                    if (p.href && el.getAttribute('href') === p.href) return true;
                    if (wantName) {{
                        const al = norm(el.getAttribute('aria-label'));
                        const tl = norm(el.getAttribute('title'));
                        const tx = norm(el.innerText);
                        if (al === wantName || tl === wantName || tx === wantName) return true;
                        if ((al && al.includes(wantName)) || (tx && tx.includes(wantName))) return true;
                    }}
                    return false;
                }});
            }}

            if (!target) return 'Error: Element matching tag <' + p.tag + '> not found in DOM';
            {JS_CLICK_DISPATCH_BODY}
        }})()"#
    )
}

fn build_fill_js(el: &AriaElement, text: &str) -> String {
    let payload = json!({
        "ref": &el.ref_id,
        "tag": &el.tag,
        "name": &el.name,
        "text": text.replace('"', "\\\"").replace('\n', "\\n"),
        "id": el.attributes.get("id").map(|s| s.as_str()).unwrap_or(""),
        "attr_name": el.attributes.get("name").map(|s| s.as_str()).unwrap_or(""),
        "placeholder": el.attributes.get("placeholder").map(|s| s.as_str()).unwrap_or(""),
    });

    format!(
        r#"(function() {{
            const p = {payload};
            let target = null;
            if (window.__minicode_page_agent && typeof window.__minicode_page_agent.resolveElement === 'function') {{
                target = window.__minicode_page_agent.resolveElement(p.ref, p.name, null);
            }}
            if (!target) {{
                const candidates = Array.from(document.querySelectorAll('input, textarea, [contenteditable="true"]'));
                target = candidates.find(el => {{
                    if (p.id && el.id === p.id) return true;
                    if (p.attr_name && el.name === p.attr_name) return true;
                    if (p.placeholder && el.getAttribute('placeholder') === p.placeholder) return true;
                    return false;
                }}) || candidates[0];
            }}

            if (!target) return 'Error: Input element not found in DOM';
            {JS_FILL_DISPATCH_BODY}
        }})()"#
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClickSelectorSpec {
    base: String,
    has_text: Option<String>,
    nth: Option<usize>,
}

/// Pure-string lexical parser for CSS selectors augmented with Playwright-style
/// `:has-text("...")` text filtering and/or trailing `>> nth=N` indexing (zero regex).
fn parse_click_selector_spec(selector: &str) -> ClickSelectorSpec {
    let mut working = selector.trim().to_string();
    let mut nth: Option<usize> = None;

    // 1. Strip optional trailing `>> nth=<digits>` suffix
    if let Some((left, right)) = working.rsplit_once(">>") {
        let rhs = right.trim();
        let rhs_lower = rhs.to_ascii_lowercase();
        if let Some(rest) = rhs_lower.strip_prefix("nth=") {
            if let Ok(idx) = rest.trim().parse::<usize>() {
                nth = Some(idx);
                working = left.trim().to_string();
            }
        }
    }

    // 2. Extract optional `:has-text(...)` pseudo-class (supports quoted or unquoted args)
    let mut has_text: Option<String> = None;
    let lower = working.to_ascii_lowercase();
    if let Some(open_idx) = lower.find(":has-text(") {
        let content_start = open_idx + ":has-text(".len();
        let bytes = working.as_bytes();
        let mut cursor = content_start;
        let mut quote: Option<u8> = None;
        let mut escaped = false;
        let mut close_idx: Option<usize> = None;

        while cursor < bytes.len() {
            let b = bytes[cursor];
            if escaped {
                escaped = false;
                cursor += 1;
                continue;
            }
            match (quote, b) {
                (Some(_), b'\\') => escaped = true,
                (Some(q), c) if c == q => quote = None,
                (None, b'"' | b'\'') => quote = Some(b),
                (None, b')') => {
                    close_idx = Some(cursor);
                    break;
                }
                _ => {}
            }
            cursor += 1;
        }

        if let Some(end_paren) = close_idx {
            let raw_arg = working[content_start..end_paren].trim();
            let unquoted = match (raw_arg.as_bytes().first(), raw_arg.as_bytes().last()) {
                (Some(b'"'), Some(b'"')) | (Some(b'\''), Some(b'\'')) if raw_arg.len() >= 2 => {
                    &raw_arg[1..raw_arg.len() - 1]
                }
                _ => raw_arg,
            };
            let decoded = unquoted
                .replace("\\\"", "\"")
                .replace("\\'", "'")
                .replace("\\\\", "\\");
            has_text = Some(decoded);

            let combined = format!("{}{}", &working[..open_idx], &working[end_paren + 1..]);
            working = combined.trim().to_string();
        }
    }

    let base = match working.is_empty() {
        true => "*".to_string(),
        false => working,
    };

    ClickSelectorSpec {
        base,
        has_text,
        nth,
    }
}

fn build_click_by_selector_js(selector: &str) -> String {
    let spec = parse_click_selector_spec(selector);
    let payload = json!({
        "selector": selector,
        "base": spec.base,
        "has_text": spec.has_text,
        "nth": spec.nth,
    });
    format!(
        r#"(function() {{
            const p = {payload};
            const collapseWs = s => {{
                let out = '';
                let prevWs = true;
                const str = String(s || '');
                for (let i = 0; i < str.length; i++) {{
                    const ch = str[i];
                    const isWs = ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r' || ch === '\f';
                    if (isWs) {{
                        if (!prevWs) out += ' ';
                        prevWs = true;
                    }} else {{
                        out += ch;
                        prevWs = false;
                    }}
                }}
                return out.trim().toLowerCase();
            }};
            let target = null;
            try {{
                if (p.has_text !== null || p.nth !== null) {{
                    let matches = Array.from(document.querySelectorAll(p.base));
                    if (p.has_text !== null) {{
                        const want = collapseWs(p.has_text);
                        matches = matches.filter(el => {{
                            const txt = collapseWs(el.innerText || el.textContent || '');
                            const aria = collapseWs((el.getAttribute && el.getAttribute('aria-label')) || '');
                            return txt.includes(want) || aria.includes(want);
                        }});
                        if (matches.length > 1) {{
                            const leafMatches = matches.filter(el => !matches.some(other => other !== el && el.contains(other)));
                            if (leafMatches.length > 0) matches = leafMatches;
                        }}
                    }}
                    const idx = p.nth !== null ? p.nth : 0;
                    target = idx >= 0 && idx < matches.length ? matches[idx] : null;
                }} else {{
                    target = document.querySelector(p.base);
                }}
            }} catch (e) {{
                return 'Error: Invalid selector "' + p.selector + '": ' + (e && e.message ? e.message : String(e));
            }}
            if (!target) return 'Error: Element matching selector "' + p.selector + '" not found in DOM';
            {JS_CLICK_DISPATCH_BODY}
        }})()"#
    )
}

fn build_hover_js(el: &AriaElement) -> String {
    let payload = json!({
        "ref": &el.ref_id,
        "tag": &el.tag,
        "name": &el.name,
        "aria_label": el.attributes.get("aria-label").map(|s| s.as_str()).unwrap_or(""),
        "id": el.attributes.get("id").map(|s| s.as_str()).unwrap_or(""),
        "attr_name": el.attributes.get("name").map(|s| s.as_str()).unwrap_or(""),
        "href": el.attributes.get("href").map(|s| s.as_str()).unwrap_or(""),
    });

    format!(
        r#"(function() {{
            const p = {payload};
            const norm = s => String(s || '').replace(/\s+/g, ' ').trim().toLowerCase();
            const wantName = norm(p.name);
            let target = null;
            if (window.__minicode_page_agent && typeof window.__minicode_page_agent.resolveElement === 'function') {{
                target = window.__minicode_page_agent.resolveElement(p.ref, p.name, null);
            }}
            if (!target && p.aria_label) {{
                try {{ target = document.querySelector('[aria-label="' + CSS.escape(p.aria_label) + '"]'); }} catch (_) {{}}
            }}
            if (!target) {{
                const candidates = Array.from(document.querySelectorAll(p.tag));
                target = candidates.find(el => {{
                    if (p.id && el.id === p.id) return true;
                    if (p.attr_name && el.name === p.attr_name) return true;
                    if (p.href && el.getAttribute('href') === p.href) return true;
                    if (wantName) {{
                        const al = norm(el.getAttribute('aria-label'));
                        const tx = norm(el.innerText);
                        if (al === wantName || tx === wantName || (al && al.includes(wantName)) || (tx && tx.includes(wantName))) return true;
                    }}
                    return false;
                }}) || candidates[0];
            }}

            if (!target) return 'Error: Element matching tag <' + p.tag + '> not found in DOM';
            {JS_HOVER_DISPATCH_BODY}
        }})()"#
    )
}

fn build_hover_by_selector_js(selector: &str) -> String {
    let payload = json!({ "selector": selector });
    format!(
        r#"(function() {{
            const p = {payload};
            const target = document.querySelector(p.selector);
            if (!target) return 'Error: Element matching selector "' + p.selector + '" not found in DOM';
            {JS_HOVER_DISPATCH_BODY}
        }})()"#
    )
}

fn build_select_option_js(el: &AriaElement, option_text: &str) -> String {
    let payload = json!({
        "ref": &el.ref_id,
        "tag": &el.tag,
        "name": &el.name,
        "id": el.attributes.get("id").map(|s| s.as_str()).unwrap_or(""),
        "attr_name": el.attributes.get("name").map(|s| s.as_str()).unwrap_or(""),
        "option_text": option_text,
    });

    format!(
        r#"(function() {{
            const p = {payload};
            let target = null;
            if (window.__minicode_page_agent && typeof window.__minicode_page_agent.resolveElement === 'function') {{
                target = window.__minicode_page_agent.resolveElement(p.ref, p.name, null);
            }}
            if (!target) {{
                const candidates = Array.from(document.querySelectorAll('select'));
                target = candidates.find(el => {{
                    if (p.id && el.id === p.id) return true;
                    if (p.attr_name && el.name === p.attr_name) return true;
                    return false;
                }}) || candidates[0];
            }}

            if (!target) return 'Error: Select element not found in DOM';
            {JS_SELECT_OPTION_DISPATCH_BODY}
        }})()"#
    )
}

fn build_select_option_by_selector_js(selector: &str, option_text: &str) -> String {
    let payload = json!({ "selector": selector, "option_text": option_text });
    format!(
        r#"(function() {{
            const p = {payload};
            let target = document.querySelector(p.selector);
            if (!target) return 'Error: Element matching selector "' + p.selector + '" not found in DOM';
            if (target.tagName.toLowerCase() !== 'select') {{
                target = target.querySelector('select') || target;
            }}
            if (target.tagName.toLowerCase() !== 'select') {{
                return 'Error: Element matching selector "' + p.selector + '" is not a <select> element';
            }}
            {JS_SELECT_OPTION_DISPATCH_BODY}
        }})()"#
    )
}

fn build_horizontal_scroll_js(
    direction: &str,
    pixels: Option<i32>,
    selector: Option<&str>,
) -> String {
    let mult = if direction.eq_ignore_ascii_case("left") {
        -1
    } else {
        1
    };
    let px = mult * pixels.unwrap_or(400);
    let payload = json!({ "pixels": px, "selector": selector });

    format!(
        r#"(function() {{
            const p = {};
            if (p.selector) {{
                const el = document.querySelector(p.selector);
                if (el) {{
                    el.scrollBy({{ left: p.pixels, behavior: 'instant' }});
                    return 'scrolled_container_horizontally';
                }}
            }}
            window.scrollBy({{ left: p.pixels, behavior: 'instant' }});
            return 'scrolled_page_horizontally';
        }})()"#,
        payload
    )
}

fn build_container_scroll_js(
    selector: Option<&str>,
    el: Option<&AriaElement>,
    pixels: i32,
) -> String {
    let sel = selector.unwrap_or("");
    let el_ref = el.map(|e| e.ref_id.as_str()).unwrap_or("");
    let el_id = el
        .and_then(|e| e.attributes.get("id"))
        .map(|s| s.as_str())
        .unwrap_or("");
    let payload = json!({ "selector": sel, "ref": el_ref, "id": el_id, "pixels": pixels });

    format!(
        r#"(function() {{
            const p = {};
            let target = null;
            if (p.ref && window.__minicode_page_agent && typeof window.__minicode_page_agent.resolveElement === 'function') {{
                target = window.__minicode_page_agent.resolveElement(p.ref, null, p.selector || null);
            }}
            if (!target && p.selector) target = document.querySelector(p.selector);
            if (!target && p.id) target = document.getElementById(p.id);
            if (!target) return 'Error: Scrollable container not found in DOM';
            target.scrollBy({{ top: p.pixels, behavior: 'instant' }});
            return 'OK';
        }})()"#,
        payload
    )
}

fn build_fill_by_selector_js(selector: &str, text: &str) -> String {
    let payload = json!({ "selector": selector, "text": text });
    format!(
        r#"(function() {{
            const p = {payload};
            const target = document.querySelector(p.selector);
            if (!target) return 'Error: Input matching selector "' + p.selector + '" not found in DOM';
            {JS_FILL_DISPATCH_BODY}
        }})()"#
    )
}

fn format_single_aria_line(prefix: &str, el: &AriaElement) -> String {
    let mut extras = Vec::new();
    if let Some(sc) = el.attributes.get("scrollable") {
        extras.push(format!("scrollable=\"{sc}\""));
    }
    if el.attributes.get("shadow_dom").map(String::as_str) == Some("true") {
        extras.push("shadow_dom".to_string());
    }
    if el.attributes.get("masked").map(String::as_str) == Some("true") {
        extras.push("masked".to_string());
    }
    if let Some(val) = el.attributes.get("value").filter(|v| !v.is_empty()) {
        extras.push(format!("value=\"{val}\""));
    }
    let extra_str = if extras.is_empty() {
        String::new()
    } else {
        format!(" [{}]", extras.join(", "))
    };
    format!(
        "  {prefix}**{}** `<{}>` ({}) \"{}\"{extra_str}\n",
        el.ref_id, el.tag, el.role, el.name
    )
}

pub(crate) fn format_updated_tree(
    revision: u32,
    prev_elements: &[AriaElement],
    elements: &[AriaElement],
    metrics: Option<&super::page_agent::PageMetrics>,
) -> String {
    let mut out = String::new();
    if let Some(m) = metrics {
        out.push_str(&format!("{}\n", m.format_summary()));
    }

    // Incremental `--delta` mode (`agent-browser` inspiration):
    // When mutating a rich page (`>= 8` elements) where `< 50%` of elements changed,
    // surface ALL newly added (`+`) and state-changed (`~`) elements across the entire DOM
    // (even below #20!) plus top 6 unchanged anchors, saving ~70% context tokens!
    if prev_elements.len() >= 8 && !elements.is_empty() {
        let mut prev_map = std::collections::HashMap::with_capacity(prev_elements.len());
        for p in prev_elements {
            let id = super::accessibility::element_stable_identity(p);
            let sig = (
                p.name.as_str(),
                p.attributes.get("value").map(String::as_str).unwrap_or(""),
                p.attributes
                    .get("checked")
                    .map(String::as_str)
                    .unwrap_or(""),
            );
            prev_map.insert(id, sig);
        }

        let mut added_or_changed = Vec::new();
        let mut unchanged = Vec::new();
        let mut seen_curr = std::collections::HashSet::with_capacity(elements.len());
        for el in elements {
            let id = super::accessibility::element_stable_identity(el);
            seen_curr.insert(id.clone());
            let sig = (
                el.name.as_str(),
                el.attributes.get("value").map(String::as_str).unwrap_or(""),
                el.attributes
                    .get("checked")
                    .map(String::as_str)
                    .unwrap_or(""),
            );
            match prev_map.get(&id) {
                None => added_or_changed.push(("+ ", el)),
                Some(prev_sig) if *prev_sig != sig => added_or_changed.push(("~ ", el)),
                Some(_) => unchanged.push(el),
            }
        }
        let removed_count = prev_map.keys().filter(|k| !seen_curr.contains(*k)).count();
        let total_delta = added_or_changed.len() + removed_count;

        if total_delta <= prev_elements.len() / 2 {
            out.push_str(&format!(
                "Interactive Accessibility Delta (Revision v{} — {} added/updated, {} removed, {} unchanged):\n",
                revision,
                added_or_changed.len(),
                removed_count,
                unchanged.len()
            ));
            for (marker, el) in added_or_changed.iter().take(25) {
                out.push_str(&format_single_aria_line(marker, el));
            }
            for el in unchanged.iter().take(6) {
                out.push_str(&format_single_aria_line("• ", el));
            }
            if unchanged.len() > 6 {
                out.push_str(&format!(
                    "  ... = {} additional unchanged elements re-stamped to @v{}:e*\n",
                    unchanged.len() - 6,
                    revision
                ));
            }
            return out;
        }
    }

    out.push_str(&format!(
        "Interactive Accessibility Tree (Revision v{}):\n",
        revision
    ));
    for el in elements.iter().take(20) {
        out.push_str(&format_single_aria_line("• ", el));
    }
    if elements.len() > 20 {
        out.push_str(&format!(
            "  ... +{} more interactive elements\n",
            elements.len() - 20
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scroll_js_is_valid_iife() {
        for dir in &["up", "down", "top", "bottom", "pageup", "pagedown", "other"] {
            let js = BrowserInteractor::build_scroll_js(dir);
            assert!(js.starts_with("(() => {"));
            assert!(js.ends_with("})()"));
            assert!(js.contains("return 'scrolled_"));
        }
    }

    #[test]
    fn test_batch_step_deserialization() {
        let json_input = r#"[
            {"action": "navigate", "url": "http://localhost:3000"},
            {"action": "fill", "ref": "@v1:e2", "text": "alice@example.com"},
            {"action": "click", "ref": "@v1:e3"},
            {"action": "wait_for_selector", "selector": ".dashboard", "timeout_ms": 3000},
            {"action": "assert_text", "text": "Welcome Alice"}
        ]"#;

        let steps: Vec<BatchStep> = serde_json::from_str(json_input).expect("Valid batch steps");
        assert_eq!(steps.len(), 5);
        assert_eq!(
            steps[0],
            BatchStep::Navigate {
                url: "http://localhost:3000".to_string()
            }
        );
        assert_eq!(
            steps[1],
            BatchStep::Fill {
                target_ref: Some("@v1:e2".to_string()),
                selector: None,
                text: "alice@example.com".to_string()
            }
        );
        assert_eq!(
            steps[2],
            BatchStep::Click {
                target_ref: Some("@v1:e3".to_string()),
                selector: None,
                x: None,
                y: None,
            }
        );
        assert_eq!(
            steps[3],
            BatchStep::WaitForSelector {
                selector: ".dashboard".to_string(),
                timeout_ms: Some(3000)
            }
        );
        assert_eq!(
            steps[4],
            BatchStep::AssertText {
                text: "Welcome Alice".to_string(),
                selector: None
            }
        );

        let json_selector = r##"[
            {"action": "fill", "selector": "#email", "text": "bob@example.com"},
            {"action": "click", "selector": "#submit"},
            {"action": "scroll_to", "y": 900},
            {"action": "wait", "wait_ms": 400}
        ]"##;
        let selector_steps: Vec<BatchStep> =
            serde_json::from_str(json_selector).expect("Valid selector batch steps");
        assert_eq!(
            selector_steps[0],
            BatchStep::Fill {
                target_ref: None,
                selector: Some("#email".to_string()),
                text: "bob@example.com".to_string()
            }
        );
        assert_eq!(
            selector_steps[1],
            BatchStep::Click {
                target_ref: None,
                selector: Some("#submit".to_string()),
                x: None,
                y: None,
            }
        );
        assert_eq!(
            selector_steps[2],
            BatchStep::ScrollTo {
                y: Some(900),
                selector: None
            }
        );
        assert_eq!(
            selector_steps[3],
            BatchStep::WaitDelay {
                ms: 400,
                seconds: None
            }
        );
    }

    #[test]
    fn test_synthetic_event_generators() {
        let mut attrs = std::collections::HashMap::new();
        attrs.insert("id".to_string(), "submit-btn".to_string());
        let el = AriaElement {
            ref_id: "@v1:e1".to_string(),
            tag: "button".to_string(),
            role: "button".to_string(),
            name: "Submit".to_string(),
            attributes: attrs,
        };

        let click_script = build_click_js(&el);
        assert!(click_script.contains("pointerdown"));
        assert!(click_script.contains("mousedown"));
        assert!(click_script.contains("click"));
        assert!(click_script.contains("submit-btn"));

        let fill_script = build_fill_js(&el, "hello world");
        assert!(fill_script.contains("HTMLInputElement.prototype"));
        assert!(fill_script.contains("hello world"));
        assert!(fill_script.contains("dispatchEvent"));

        let hover_script = build_hover_js(&el);
        assert!(hover_script.contains("pointerover"));
        assert!(hover_script.contains("mouseover"));

        let select_script = build_select_option_js(&el, "Option 2");
        assert!(select_script.contains("Option 2"));
        assert!(select_script.contains("target.options"));

        let h_scroll = build_horizontal_scroll_js("right", Some(300), None);
        assert!(h_scroll.contains("300"));
        assert!(h_scroll.contains("scrollBy"));
    }

    #[test]
    fn test_batch_step_deserialization_new_actions() {
        let json_input = r##"[
            {"action": "hover", "ref": "@v1:e1"},
            {"action": "select_option", "ref": "@v1:e2", "option_text": "California"},
            {"action": "scroll_horizontal", "direction": "right", "pixels": 250},
            {"action": "scroll_container", "selector": "#code-editor", "pixels": 500}
        ]"##;

        let steps: Vec<BatchStep> =
            serde_json::from_str(json_input).expect("Valid new batch steps");
        assert_eq!(steps.len(), 4);
        assert_eq!(
            steps[0],
            BatchStep::Hover {
                target_ref: Some("@v1:e1".to_string()),
                selector: None,
            }
        );
        assert_eq!(
            steps[1],
            BatchStep::SelectOption {
                target_ref: Some("@v1:e2".to_string()),
                selector: None,
                option_text: "California".to_string(),
            }
        );
        assert_eq!(
            steps[2],
            BatchStep::ScrollHorizontal {
                direction: "right".to_string(),
                pixels: Some(250),
                selector: None,
            }
        );
        assert_eq!(
            steps[3],
            BatchStep::ScrollContainer {
                selector: Some("#code-editor".to_string()),
                target_ref: None,
                pixels: 500,
            }
        );
    }

    #[test]
    fn test_batch_step_deserialization_eval_js_and_string_numbers() {
        let json_input = r##"[
            {"action": "eval_js", "expression": "window.scrollTo(0, 900)"},
            {"action": "wait", "duration_ms": "900"},
            {"action": "delay", "duration_seconds": "1.2"},
            {"action": "scroll", "direction": "down", "amount": "650px"},
            {"action": "scroll", "selector": "#council"}
        ]"##;

        let steps: Vec<BatchStep> =
            serde_json::from_str(json_input).expect("Valid lenient batch steps");
        assert_eq!(steps.len(), 5);
        assert_eq!(
            steps[0],
            BatchStep::EvaluateJs {
                script: "window.scrollTo(0, 900)".to_string(),
            }
        );
        assert_eq!(
            steps[1],
            BatchStep::WaitDelay {
                ms: 900,
                seconds: None
            }
        );
        assert_eq!(
            steps[2],
            BatchStep::WaitDelay {
                ms: 0,
                seconds: Some(1.2)
            }
        );
        assert_eq!(
            steps[3],
            BatchStep::Scroll {
                direction: Some("down".to_string()),
                y: Some(650),
                selector: None,
            }
        );
        assert_eq!(
            steps[4],
            BatchStep::Scroll {
                direction: None,
                y: None,
                selector: Some("#council".to_string()),
            }
        );
    }

    #[test]
    fn test_batch_step_deserialization_emulate_viewport_and_dimensions() {
        let json_input = r##"[
            {"action": "emulate", "viewport": "desktop"},
            {"action": "emulate_viewport", "preset": "390x844"},
            {"action": "resize", "width": "768px", "height": "1024px"}
        ]"##;

        let steps: Vec<BatchStep> =
            serde_json::from_str(json_input).expect("Valid emulate batch steps");
        assert_eq!(steps.len(), 3);
        assert_eq!(
            steps[0],
            BatchStep::Emulate {
                viewport: Some("desktop".to_string()),
                width: None,
                height: None,
            }
        );
        assert_eq!(
            steps[1],
            BatchStep::Emulate {
                viewport: Some("390x844".to_string()),
                width: None,
                height: None,
            }
        );
        assert_eq!(
            steps[2],
            BatchStep::Emulate {
                viewport: None,
                width: Some(768),
                height: Some(1024),
            }
        );
    }

    #[test]
    fn test_batch_step_parse_steps_normalizes_type_discriminator() {
        let val = serde_json::json!([
            {"type": "eval_js", "script": "window.scrollTo({ top: 1400 })"},
            {"type": "wait", "ms": 350},
            {"type": "screenshot", "path": ".minicode/screenshots/qa.png"},
            {"action": "click", "ref": "@v1:e13"}
        ]);

        let steps = BatchStep::parse_steps(&val).expect("type alias normalized to action");
        assert_eq!(steps.len(), 4);
        assert_eq!(
            steps[0],
            BatchStep::EvaluateJs {
                script: "window.scrollTo({ top: 1400 })".to_string(),
            }
        );
        assert_eq!(
            steps[1],
            BatchStep::WaitDelay {
                ms: 350,
                seconds: None,
            }
        );
        assert_eq!(
            steps[2],
            BatchStep::Screenshot {
                path: Some(".minicode/screenshots/qa.png".to_string()),
                selector: None,
                scroll_y: None,
            }
        );
        assert_eq!(
            steps[3],
            BatchStep::Click {
                target_ref: Some("@v1:e13".to_string()),
                selector: None,
                x: None,
                y: None,
            }
        );
    }

    #[test]
    fn test_batch_step_parse_steps_supports_snapshot_and_aliases() {
        let val = serde_json::json!([
            {"action": "wait_for_network_idle", "timeout_ms": 5000},
            {"action": "wait_for_delay", "seconds": 3},
            {"action": "snapshot"},
            {"action": "dom_snapshot"},
            {"action": "inspect"}
        ]);
        let steps = BatchStep::parse_steps(&val)
            .expect("snapshot & wait_for_delay variants should parse cleanly");
        assert_eq!(steps.len(), 5);
        assert_eq!(
            steps[1],
            BatchStep::WaitDelay {
                ms: 0,
                seconds: Some(3.0)
            }
        );
        assert_eq!(steps[2], BatchStep::Snapshot {});
        assert_eq!(steps[3], BatchStep::Snapshot {});
        assert_eq!(steps[4], BatchStep::Snapshot {});
    }

    #[test]
    fn test_build_click_js_dispatches_single_click_and_matches_aria_label() {
        let mut attrs = std::collections::HashMap::new();
        attrs.insert(
            "aria-label".to_string(),
            "frontend: UI components".to_string(),
        );
        let el = AriaElement {
            ref_id: "@v12:e19".to_string(),
            role: "button".to_string(),
            name: "frontend: UI components".to_string(),
            tag: "button".to_string(),
            attributes: attrs,
        };
        let js = build_click_js(&el);
        // Must NOT fire both dispatchEvent('click') and target.click() unconditionally
        assert!(
            !js.contains("'mouseup', 'click'"),
            "JS_CLICK_DISPATCH_BODY must not fire duplicate click events"
        );
        assert!(js.contains("if (typeof target.click === 'function')"));
        assert!(js.contains("aria-label"));
        assert!(js.contains("frontend: UI components"));
    }

    #[test]
    fn test_parse_click_selector_spec_supports_has_text_and_nth() {
        let s1 = parse_click_selector_spec(
            r#"#swarm button[aria-pressed="false"]:has-text("security")"#,
        );
        assert_eq!(s1.base, r#"#swarm button[aria-pressed="false"]"#);
        assert_eq!(s1.has_text.as_deref(), Some("security"));
        assert_eq!(s1.nth, None);

        let s2 = parse_click_selector_spec(r#"button:has-text("Run") >> nth=1"#);
        assert_eq!(s2.base, "button");
        assert_eq!(s2.has_text.as_deref(), Some("Run"));
        assert_eq!(s2.nth, Some(1));

        let s3 = parse_click_selector_spec(r#":has-text('Continue')"#);
        assert_eq!(s3.base, "*");
        assert_eq!(s3.has_text.as_deref(), Some("Continue"));
        assert_eq!(s3.nth, None);

        let js = build_click_by_selector_js(
            r#"#swarm button[aria-pressed="false"]:has-text("security")"#,
        );
        assert!(js.contains(r#""base":"#));
        assert!(js.contains(r#""has_text":"security""#));
        assert!(js.contains("document.querySelectorAll(p.base)"));
    }
}
