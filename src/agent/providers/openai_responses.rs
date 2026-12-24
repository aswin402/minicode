//! Native OpenAI Responses API provider supporting BOTH:
//! - ChatGPT Plus/Pro/Team/Enterprise subscriptions via `openai-codex` OAuth
//!   (`https://chatgpt.com/backend-api/codex/responses`)
//! - Official OpenAI Platform Responses API (`https://api.openai.com/v1/responses`)

use crate::agent::providers::{
    parse_tool_args_preserving_duplicates, send_request_with_ipv4_fallback, shared_llm_http_client,
    shared_llm_http_client_ipv4, summarize_http_error_body, ChunkStream, CompletionOptions,
    Provider, SseLineDecoder, StreamChunk, ToolSchema,
};
use crate::agent::types::{Message, Role, ToolCall};
use crate::error::{MinicodeError, ProviderError, Result};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use tokio_stream::StreamExt;

/// Authentication mode for [`OpenAiResponsesProvider`].
#[derive(Debug, Clone)]
pub enum ResponsesAuthMode {
    /// Dynamic ChatGPT / Codex subscription OAuth token with single-flight auto-refresh.
    CodexOAuth,
    /// Static Bearer API key (e.g. `OPENAI_API_KEY` against `https://api.openai.com/v1/responses`).
    StaticBearer(String),
}

/// Native OpenAI Responses API streaming provider.
pub struct OpenAiResponsesProvider {
    provider_name: String,
    endpoint_url: String,
    default_model: String,
    auth_mode: ResponsesAuthMode,
    client: reqwest::Client,
    ipv4_client: reqwest::Client,
}

impl OpenAiResponsesProvider {
    /// Constructs the ChatGPT / Codex subscription provider (`openai-codex`).
    #[must_use]
    pub fn codex_oauth(custom_base_url: Option<&str>) -> Self {
        let base = custom_base_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(normalize_responses_url)
            .unwrap_or_else(crate::auth::codex_responses_endpoint);
        Self {
            provider_name: "openai-codex".to_string(),
            endpoint_url: base,
            default_model: crate::constants::OPENAI_CODEX_DEFAULT_MODEL.to_string(),
            auth_mode: ResponsesAuthMode::CodexOAuth,
            client: shared_llm_http_client(),
            ipv4_client: shared_llm_http_client_ipv4(),
        }
    }

    /// Constructs a static Bearer Responses API provider (e.g. official OpenAI Platform `/v1/responses`).
    #[must_use]
    pub fn with_api_key(
        provider_name: impl Into<String>,
        api_key: impl Into<String>,
        base_url: &str,
        default_model: impl Into<String>,
    ) -> Self {
        Self {
            provider_name: provider_name.into(),
            endpoint_url: normalize_responses_url(base_url),
            default_model: default_model.into(),
            auth_mode: ResponsesAuthMode::StaticBearer(api_key.into()),
            client: shared_llm_http_client(),
            ipv4_client: shared_llm_http_client_ipv4(),
        }
    }

    /// Resolves `(bearer_token, optional_account_id)` for the active authentication mode.
    async fn resolve_auth(&self, force_refresh: bool) -> Result<(String, Option<String>)> {
        match &self.auth_mode {
            ResponsesAuthMode::CodexOAuth => {
                let tok = crate::auth::resolve_valid_codex_token(force_refresh).await?;
                Ok((tok.access_token, tok.account_id))
            }
            ResponsesAuthMode::StaticBearer(key) => Ok((key.clone(), None)),
        }
    }

    fn is_codex_oauth(&self) -> bool {
        matches!(self.auth_mode, ResponsesAuthMode::CodexOAuth)
    }

    async fn send_responses_http(
        &self,
        body: &Value,
        bearer: &str,
        account_id: Option<&str>,
    ) -> std::result::Result<reqwest::Response, reqwest::Error> {
        let url = self.endpoint_url.clone();
        let is_codex = self.is_codex_oauth();
        let acct = account_id.map(str::to_string);
        let auth_header = format!("Bearer {bearer}");

        send_request_with_ipv4_fallback(&url, &self.client, &self.ipv4_client, |c| {
            let mut req = c
                .post(&url)
                .header("Authorization", &auth_header)
                .header("Content-Type", "application/json")
                .header("Accept", "text/event-stream")
                .header("User-Agent", crate::constants::WEB_USER_AGENT);
            if is_codex {
                req = req
                    .header("OpenAI-Beta", "responses=experimental")
                    .header("originator", "minicode");
                if let Some(ref id) = acct {
                    if !id.trim().is_empty() {
                        req = req.header("ChatGPT-Account-ID", id);
                    }
                }
            }
            req.json(body)
        })
        .await
    }
}

/// Ensures `base_url` points to a `/responses` endpoint without duplicating `/responses`.
#[must_use]
pub fn normalize_responses_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/responses") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/responses")
    }
}

/// Strips optional provider namespace prefixes (`openai-codex/`, `chatgpt/`, `codex/`, `openai/`)
/// from model identifiers before sending them to OpenAI's Responses API.
#[must_use]
fn normalize_responses_model_id(requested: &str, default_model: &str) -> String {
    let raw = requested.trim();
    if raw.is_empty() {
        return default_model.to_string();
    }
    for prefix in ["openai-codex/", "chatgpt/", "codex/", "openai/"] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            if !rest.trim().is_empty() {
                return rest.trim().to_string();
            }
        }
    }
    raw.to_string()
}

/// Maps `CompletionOptions` reasoning effort or thinking token budget to Responses API effort strings.
#[must_use]
fn resolve_reasoning_effort(options: &CompletionOptions) -> Option<&'static str> {
    if let Some(ref effort) = options.reasoning_effort {
        let norm = effort.trim().to_ascii_lowercase();
        return match norm.as_str() {
            "minimal" | "none" | "off" => None,
            "low" => Some("low"),
            "medium" | "med" | "default" => Some("medium"),
            "high" => Some("high"),
            "xhigh" | "max" | "extra_high" => Some("xhigh"),
            _ => None,
        };
    }
    if let Some(budget) = options.thinking_budget {
        if budget == 0 {
            return None;
        }
        return if budget <= crate::constants::OPENAI_REASONING_LOW_MAX_TOKENS {
            Some("low")
        } else if budget <= crate::constants::OPENAI_REASONING_MEDIUM_MAX_TOKENS {
            Some("medium")
        } else {
            Some("high")
        };
    }
    None
}

/// Serializes `minicode` messages, tools, and options into an OpenAI Responses API JSON body.
#[must_use]
pub fn build_responses_request_body(
    messages: &[Message],
    tools: &[ToolSchema],
    options: &CompletionOptions,
    default_model: &str,
    is_codex_subscription: bool,
    strip_optional_fields: bool,
) -> Value {
    let model = normalize_responses_model_id(&options.model, default_model);

    // 1. Collect instructions (system prompt + any inline Role::System messages).
    let mut instruction_parts: Vec<&str> = Vec::new();
    if let Some(ref sys) = options.system_instruction {
        let trimmed = sys.trim();
        if !trimmed.is_empty() {
            instruction_parts.push(trimmed);
        }
    }
    for msg in messages {
        if msg.role == Role::System {
            let trimmed = msg.content.trim();
            if !trimmed.is_empty() {
                instruction_parts.push(trimmed);
            }
        }
    }
    let instructions = if instruction_parts.is_empty() {
        "You are minicode, an autonomous software engineering assistant.".to_string()
    } else {
        instruction_parts.join("\n\n")
    };

    // 2. Convert conversation history to Responses API `input` items.
    let mut input_items: Vec<Value> = Vec::with_capacity(messages.len());
    for msg in messages {
        match msg.role {
            Role::System => {}
            Role::User => {
                let images = msg.images.as_deref().unwrap_or(&[]);
                let mut content_parts: Vec<Value> = Vec::new();
                if !msg.content.is_empty() || images.is_empty() {
                    content_parts.push(json!({
                        "type": "input_text",
                        "text": msg.content,
                    }));
                }
                for img in images {
                    content_parts.push(json!({
                        "type": "input_image",
                        "image_url": img.data_url(),
                    }));
                }
                input_items.push(json!({
                    "type": "message",
                    "role": "user",
                    "content": content_parts,
                }));
            }
            Role::Assistant => {
                if !msg.content.is_empty() {
                    input_items.push(json!({
                        "type": "message",
                        "role": "assistant",
                        "content": [{
                            "type": "output_text",
                            "text": msg.content,
                        }],
                    }));
                }
                for tc in msg.tool_calls.as_deref().unwrap_or(&[]) {
                    let args_str =
                        serde_json::to_string(&tc.arguments).unwrap_or_else(|_| "{}".to_string());
                    input_items.push(json!({
                        "type": "function_call",
                        "call_id": tc.id,
                        "name": tc.name,
                        "arguments": args_str,
                    }));
                }
            }
            Role::Tool => {
                if let Some(ref call_id) = msg.tool_call_id {
                    if !call_id.trim().is_empty() {
                        input_items.push(json!({
                            "type": "function_call_output",
                            "call_id": call_id,
                            "output": msg.content,
                        }));
                    }
                }
            }
        }
    }

    let mut body = json!({
        "model": model,
        "instructions": instructions,
        "input": input_items,
        "store": false,
        "stream": true,
    });

    if let Some(obj) = body.as_object_mut() {
        if !tools.is_empty() {
            let formatted_tools: Vec<Value> = tools
                .iter()
                .map(|t| {
                    json!({
                        "type": "function",
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                    })
                })
                .collect();
            obj.insert("tools".to_string(), Value::Array(formatted_tools));
            obj.insert("tool_choice".to_string(), json!("auto"));
            obj.insert("parallel_tool_calls".to_string(), json!(true));
        }

        if !strip_optional_fields {
            if let Some(effort) = resolve_reasoning_effort(options) {
                obj.insert(
                    "reasoning".to_string(),
                    json!({
                        "effort": effort,
                        "summary": "auto",
                    }),
                );
            }

            if let Some(ref cache_key) = options.prompt_cache_key {
                let trimmed = cache_key.trim();
                if !trimmed.is_empty() {
                    obj.insert("prompt_cache_key".to_string(), json!(trimmed));
                }
            }

            // Platform API accepts max_output_tokens; ChatGPT Codex backend rejects it on several Codex models.
            if !is_codex_subscription && options.max_tokens > 0 {
                obj.insert("max_output_tokens".to_string(), json!(options.max_tokens));
            }
        }
    }

    body
}

#[derive(Debug, Default)]
struct PendingFunctionCall {
    call_id: String,
    name: String,
    args_buf: String,
    last_progress_len: usize,
    emitted: bool,
}

#[derive(Debug, Default)]
struct ResponsesStreamState {
    in_thought: bool,
    saw_done: bool,
    pending_by_item_id: HashMap<String, PendingFunctionCall>,
    emitted_call_ids: HashSet<String>,
}

impl ResponsesStreamState {
    fn close_thought_if_open(&mut self, out: &mut Vec<Result<StreamChunk>>) {
        if self.in_thought {
            self.in_thought = false;
            out.push(Ok(StreamChunk::Delta("</thought>\n".to_string())));
        }
    }

    fn emit_tool_call(
        &mut self,
        call_id: String,
        name: String,
        raw_args: &str,
        out: &mut Vec<Result<StreamChunk>>,
    ) {
        if call_id.trim().is_empty() || name.trim().is_empty() {
            return;
        }
        if !self.emitted_call_ids.insert(call_id.clone()) {
            return;
        }
        self.close_thought_if_open(out);
        let trimmed = raw_args.trim();
        let arguments = if trimmed.is_empty() {
            json!({})
        } else {
            parse_tool_args_preserving_duplicates(trimmed).unwrap_or_else(|_| json!({}))
        };
        out.push(Ok(StreamChunk::ToolCallChunk(ToolCall {
            id: call_id,
            name,
            arguments,
        })));
    }

    /// Processes a single Responses API SSE JSON payload and appends zero or more [`StreamChunk`] items.
    fn handle_event(&mut self, event_name: &str, data: &str, out: &mut Vec<Result<StreamChunk>>) {
        let trimmed = data.trim();
        if trimmed.is_empty() {
            return;
        }
        if trimmed == "[DONE]" {
            self.finish_stream(out);
            return;
        }

        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            tracing::debug!(
                event = %event_name,
                "Skipping non-JSON Responses API SSE frame"
            );
            return;
        };

        let kind = val
            .get("type")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(event_name);

        match kind {
            "response.output_text.delta" => {
                if let Some(delta) = val.get("delta").and_then(|v| v.as_str()) {
                    if !delta.is_empty() {
                        self.close_thought_if_open(out);
                        out.push(Ok(StreamChunk::Delta(delta.to_string())));
                    }
                }
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                if let Some(delta) = val.get("delta").and_then(|v| v.as_str()) {
                    if !delta.is_empty() {
                        if !self.in_thought {
                            self.in_thought = true;
                            out.push(Ok(StreamChunk::Delta("<thought>".to_string())));
                        }
                        out.push(Ok(StreamChunk::Delta(delta.to_string())));
                    }
                }
            }
            "response.output_item.added" => {
                if let Some(item) = val.get("item") {
                    if item.get("type").and_then(|v| v.as_str()) == Some("function_call") {
                        let item_id = item
                            .get("id")
                            .and_then(|v| v.as_str())
                            .or_else(|| item.get("call_id").and_then(|v| v.as_str()))
                            .unwrap_or("")
                            .to_string();
                        let call_id = item
                            .get("call_id")
                            .and_then(|v| v.as_str())
                            .or_else(|| item.get("id").and_then(|v| v.as_str()))
                            .unwrap_or("")
                            .to_string();
                        let name = item
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let initial_args = item
                            .get("arguments")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        if !item_id.is_empty() {
                            self.pending_by_item_id.insert(
                                item_id,
                                PendingFunctionCall {
                                    call_id,
                                    name,
                                    args_buf: initial_args,
                                    last_progress_len: 0,
                                    emitted: false,
                                },
                            );
                        }
                    }
                }
            }
            "response.function_call_arguments.delta" => {
                let item_id = val
                    .get("item_id")
                    .and_then(|v| v.as_str())
                    .or_else(|| val.get("call_id").and_then(|v| v.as_str()))
                    .unwrap_or("");
                let delta = val.get("delta").and_then(|v| v.as_str()).unwrap_or("");
                if !item_id.is_empty() && !delta.is_empty() {
                    let entry = self
                        .pending_by_item_id
                        .entry(item_id.to_string())
                        .or_insert_with(|| PendingFunctionCall {
                            call_id: val
                                .get("call_id")
                                .and_then(|v| v.as_str())
                                .unwrap_or(item_id)
                                .to_string(),
                            name: val
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            args_buf: String::new(),
                            last_progress_len: 0,
                            emitted: false,
                        });
                    entry.args_buf.push_str(delta);
                    if !entry.name.is_empty()
                        && entry.args_buf.len().saturating_sub(entry.last_progress_len) >= 48
                    {
                        entry.last_progress_len = entry.args_buf.len();
                        let preview = truncate_preview(&entry.args_buf, 120);
                        out.push(Ok(StreamChunk::ToolCallProgress {
                            name: entry.name.clone(),
                            args_preview: preview,
                        }));
                    }
                }
            }
            "response.function_call_arguments.done" => {
                let item_id = val
                    .get("item_id")
                    .and_then(|v| v.as_str())
                    .or_else(|| val.get("call_id").and_then(|v| v.as_str()))
                    .unwrap_or("");
                let final_args = val.get("arguments").and_then(|v| v.as_str());
                let name_override = val.get("name").and_then(|v| v.as_str());
                let call_id_override = val.get("call_id").and_then(|v| v.as_str());

                let (call_id, name, args_str) =
                    if let Some(pending) = self.pending_by_item_id.get_mut(item_id) {
                        pending.emitted = true;
                        let cid = call_id_override
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&pending.call_id)
                            .to_string();
                        let nm = name_override
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&pending.name)
                            .to_string();
                        let args = final_args
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&pending.args_buf)
                            .to_string();
                        (cid, nm, args)
                    } else {
                        (
                            call_id_override.unwrap_or(item_id).to_string(),
                            name_override.unwrap_or("").to_string(),
                            final_args.unwrap_or("{}").to_string(),
                        )
                    };

                self.emit_tool_call(call_id, name, &args_str, out);
            }
            "response.output_item.done" => {
                if let Some(item) = val.get("item") {
                    if item.get("type").and_then(|v| v.as_str()) == Some("function_call") {
                        let item_id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let call_id = item
                            .get("call_id")
                            .and_then(|v| v.as_str())
                            .or_else(|| item.get("id").and_then(|v| v.as_str()))
                            .unwrap_or("")
                            .to_string();
                        let name = item
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let args = item
                            .get("arguments")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                            .or_else(|| {
                                self.pending_by_item_id
                                    .get(item_id)
                                    .map(|p| p.args_buf.clone())
                            })
                            .unwrap_or_else(|| "{}".to_string());
                        if let Some(p) = self.pending_by_item_id.get_mut(item_id) {
                            p.emitted = true;
                        }
                        self.emit_tool_call(call_id, name, &args, out);
                    }
                }
            }
            "response.completed" | "response.done" => {
                // Flush any tool calls that were only present in the final response.output array.
                if let Some(items) = val
                    .get("response")
                    .and_then(|r| r.get("output"))
                    .and_then(|o| o.as_array())
                {
                    for item in items {
                        if item.get("type").and_then(|v| v.as_str()) == Some("function_call") {
                            let call_id = item
                                .get("call_id")
                                .and_then(|v| v.as_str())
                                .or_else(|| item.get("id").and_then(|v| v.as_str()))
                                .unwrap_or("")
                                .to_string();
                            let name = item
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let args = item
                                .get("arguments")
                                .and_then(|v| v.as_str())
                                .unwrap_or("{}");
                            self.emit_tool_call(call_id, name, args, out);
                        }
                    }
                }

                // Extract usage metrics (including cached prompt tokens for KV-cache telemetry).
                if let Some(usage) = val
                    .get("response")
                    .and_then(|r| r.get("usage"))
                    .or_else(|| val.get("usage"))
                {
                    let prompt_tokens = usage
                        .get("input_tokens")
                        .or_else(|| usage.get("prompt_tokens"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as usize;
                    let completion_tokens = usage
                        .get("output_tokens")
                        .or_else(|| usage.get("completion_tokens"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as usize;
                    let cached_prompt_tokens = usage
                        .get("input_tokens_details")
                        .and_then(|d| d.get("cached_tokens"))
                        .or_else(|| {
                            usage
                                .get("prompt_tokens_details")
                                .and_then(|d| d.get("cached_tokens"))
                        })
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as usize;
                    if prompt_tokens > 0 || completion_tokens > 0 || cached_prompt_tokens > 0 {
                        out.push(Ok(StreamChunk::Usage {
                            prompt_tokens,
                            completion_tokens,
                            cached_prompt_tokens,
                        }));
                    }
                }

                self.finish_stream(out);
            }
            "response.failed" | "error" => {
                self.close_thought_if_open(out);
                let err_obj = val
                    .get("response")
                    .and_then(|r| r.get("error"))
                    .or_else(|| val.get("error"))
                    .unwrap_or(&val);
                out.push(Err(parse_responses_error_value(err_obj)));
            }
            _ => {}
        }
    }

    fn finish_stream(&mut self, out: &mut Vec<Result<StreamChunk>>) {
        if self.saw_done {
            return;
        }
        // Flush any buffered tool calls whose `.done` event was truncated before EOF.
        let leftover: Vec<(String, String, String)> = self
            .pending_by_item_id
            .values()
            .filter(|p| !p.emitted && !p.call_id.is_empty() && !p.name.is_empty())
            .map(|p| (p.call_id.clone(), p.name.clone(), p.args_buf.clone()))
            .collect();
        for (cid, name, args) in leftover {
            self.emit_tool_call(cid, name, &args, out);
        }
        self.close_thought_if_open(out);
        self.saw_done = true;
        out.push(Ok(StreamChunk::Done));
    }
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for ch in s.chars().take(max_chars) {
        out.push(ch);
    }
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn parse_responses_error_value(err_val: &Value) -> MinicodeError {
    let code_str = err_val
        .get("code")
        .and_then(|v| v.as_str())
        .or_else(|| err_val.get("type").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_ascii_lowercase();
    let msg = err_val
        .get("message")
        .and_then(|v| v.as_str())
        .or_else(|| err_val.as_str())
        .unwrap_or("OpenAI Responses stream error")
        .to_string();
    let msg_lower = msg.to_ascii_lowercase();

    if code_str.contains("usage_limit")
        || code_str.contains("rate_limit")
        || msg_lower.contains("usage limit")
        || msg_lower.contains("rate limit")
    {
        let retry_secs = err_val
            .get("resets_in_seconds")
            .or_else(|| err_val.get("retry_after"))
            .and_then(|v| v.as_u64())
            .or(Some(crate::constants::PROVIDER_RATE_LIMIT_RETRY_DELAY_SECS));
        return ProviderError::RateLimited {
            retry_after_secs: retry_secs,
        }
        .into();
    }

    let status = err_val
        .get("status")
        .and_then(|v| v.as_u64())
        .filter(|&s| (100..=599).contains(&s))
        .unwrap_or(502) as u16;
    ProviderError::Api {
        status,
        message: msg,
    }
    .into()
}

fn parse_rate_limit_secs_from_body(body: &str) -> Option<u64> {
    let val: Value = serde_json::from_str(body).ok()?;
    val.get("error")
        .and_then(|e| e.get("resets_in_seconds").or_else(|| e.get("retry_after")))
        .or_else(|| val.get("resets_in_seconds"))
        .or_else(|| val.get("retry_after"))
        .and_then(|v| v.as_u64())
}

#[async_trait]
impl Provider for OpenAiResponsesProvider {
    fn name(&self) -> &str {
        &self.provider_name
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    async fn stream_completion(
        &self,
        messages: &[Message],
        tools: &[ToolSchema],
        options: &CompletionOptions,
    ) -> Result<ChunkStream> {
        let is_codex = self.is_codex_oauth();
        let mut body = build_responses_request_body(
            messages,
            tools,
            options,
            &self.default_model,
            is_codex,
            false,
        );

        let (mut bearer, mut account_id) = self.resolve_auth(false).await?;
        let mut response = self
            .send_responses_http(&body, &bearer, account_id.as_deref())
            .await?;

        // Single-flight retry on HTTP 401 for OAuth mode (handles just-expired tokens cleanly).
        if response.status() == reqwest::StatusCode::UNAUTHORIZED && is_codex {
            tracing::warn!(
                provider = %self.provider_name,
                "Received HTTP 401 from Codex Responses API; refreshing OAuth token once"
            );
            let (fresh_bearer, fresh_acct) = self.resolve_auth(true).await?;
            bearer = fresh_bearer;
            account_id = fresh_acct;
            response = self
                .send_responses_http(&body, &bearer, account_id.as_deref())
                .await?;
        }

        // Compatibility self-heal on HTTP 400/422 if an optional field (reasoning / prompt_cache_key) was rejected.
        if matches!(
            response.status(),
            reqwest::StatusCode::BAD_REQUEST | reqwest::StatusCode::UNPROCESSABLE_ENTITY
        ) {
            let status = response.status();
            let err_body = response.text().await.unwrap_or_default();
            let lower = err_body.to_ascii_lowercase();
            let optional_rejected = lower.contains("reasoning")
                || lower.contains("prompt_cache_key")
                || lower.contains("max_output_tokens")
                || lower.contains("unsupported parameter")
                || lower.contains("unknown parameter");
            if optional_rejected {
                tracing::warn!(
                    provider = %self.provider_name,
                    "Retrying Responses API request without optional fields after HTTP {}",
                    status.as_u16()
                );
                body = build_responses_request_body(
                    messages,
                    tools,
                    options,
                    &self.default_model,
                    is_codex,
                    true,
                );
                response = self
                    .send_responses_http(&body, &bearer, account_id.as_deref())
                    .await?;
            } else {
                return Err(ProviderError::Api {
                    status: status.as_u16(),
                    message: summarize_http_error_body(status, &err_body),
                }
                .into());
            }
        }

        if !response.status().is_success() {
            let status = response.status();
            let retry_header = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            let err_body = response.text().await.unwrap_or_default();

            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                let retry_after_secs = retry_header
                    .or_else(|| parse_rate_limit_secs_from_body(&err_body))
                    .or(Some(crate::constants::PROVIDER_RATE_LIMIT_RETRY_DELAY_SECS));
                return Err(ProviderError::RateLimited { retry_after_secs }.into());
            }

            let summary = summarize_http_error_body(status, &err_body);
            let message = if status == reqwest::StatusCode::UNAUTHORIZED && is_codex {
                format!(
                    "{summary} — ChatGPT OAuth session is invalid or expired. Run `minicode auth login openai-codex`."
                )
            } else {
                summary
            };
            return Err(ProviderError::Api {
                status: status.as_u16(),
                message,
            }
            .into());
        }

        let mut byte_stream = response.bytes_stream();
        let stream = async_stream::try_stream! {
            let mut decoder = SseLineDecoder::new();
            let mut state = ResponsesStreamState::default();
            let mut batch: Vec<Result<StreamChunk>> = Vec::new();

            while let Some(chunk_res) = byte_stream.next().await {
                let bytes = chunk_res.map_err(|e| MinicodeError::Provider(ProviderError::Http(e)))?;
                let frames = decoder.push_chunk(&bytes);
                for frame in frames {
                    state.handle_event(&frame.event, &frame.data, &mut batch);
                    for item in batch.drain(..) {
                        yield item?;
                    }
                }
            }

            for frame in decoder.finish() {
                state.handle_event(&frame.event, &frame.data, &mut batch);
                for item in batch.drain(..) {
                    yield item?;
                }
            }

            if !state.saw_done {
                state.finish_stream(&mut batch);
                for item in batch.drain(..) {
                    yield item?;
                }
            }
        };

        Ok(Box::pin(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn test_build_responses_request_body_formats_instructions_input_tools_and_cache_key() {
        let messages = vec![
            Message::user("List files in src/"),
            Message::assistant_with_tools(
                "Checking src/",
                vec![ToolCall {
                    id: "call_abc".to_string(),
                    name: "list_dir".to_string(),
                    arguments: json!({"path": "src"}),
                }],
            ),
            Message::tool_result("call_abc", "list_dir", "main.rs\nlib.rs"),
        ];
        let tools = vec![ToolSchema {
            name: "list_dir".to_string(),
            description: "List directory entries".to_string(),
            parameters: json!({"type": "object", "properties": {"path": {"type": "string"}}}),
        }];
        let opts = CompletionOptions::new("openai-codex/gpt-5.3-codex")
            .with_reasoning_effort("high")
            .with_prompt_cache_key("mc-prefix-123");

        let body =
            build_responses_request_body(&messages, &tools, &opts, "gpt-5.3-codex", true, false);

        assert_eq!(body["model"], "gpt-5.3-codex");
        assert_eq!(body["store"], false);
        assert_eq!(body["stream"], true);
        assert_eq!(body["prompt_cache_key"], "mc-prefix-123");
        assert_eq!(body["reasoning"]["effort"], "high");
        assert!(body.get("max_output_tokens").is_none());
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tools"][0]["name"], "list_dir");

        let input = body["input"].as_array().expect("input array");
        assert_eq!(input.len(), 4);
        assert_eq!(input[0]["role"], "user");
        assert_eq!(input[1]["role"], "assistant");
        assert_eq!(input[2]["type"], "function_call");
        assert_eq!(input[2]["call_id"], "call_abc");
        assert_eq!(input[3]["type"], "function_call_output");
        assert_eq!(input[3]["call_id"], "call_abc");
    }

    #[test]
    fn test_responses_sse_parser_handles_reasoning_text_tool_calls_and_usage() {
        let mut state = ResponsesStreamState::default();
        let mut out = Vec::new();

        let frames = [
            (
                "response.reasoning_summary_text.delta",
                r#"{"type":"response.reasoning_summary_text.delta","delta":"Checking files"}"#,
            ),
            (
                "response.output_text.delta",
                r#"{"type":"response.output_text.delta","delta":"Hello "}"#,
            ),
            (
                "response.output_text.delta",
                r#"{"type":"response.output_text.delta","delta":"world!"}"#,
            ),
            (
                "response.output_item.added",
                r#"{"type":"response.output_item.added","item":{"id":"fc_1","type":"function_call","call_id":"call_42","name":"read_file","arguments":""}}"#,
            ),
            (
                "response.function_call_arguments.delta",
                r#"{"type":"response.function_call_arguments.delta","item_id":"fc_1","delta":"{\"path\":\"Cargo.toml\"}"}"#,
            ),
            (
                "response.function_call_arguments.done",
                r#"{"type":"response.function_call_arguments.done","item_id":"fc_1","arguments":"{\"path\":\"Cargo.toml\"}"}"#,
            ),
            (
                "response.output_item.done",
                r#"{"type":"response.output_item.done","item":{"id":"fc_1","type":"function_call","call_id":"call_42","name":"read_file","arguments":"{\"path\":\"Cargo.toml\"}"}}"#,
            ),
            (
                "response.completed",
                r#"{"type":"response.completed","response":{"usage":{"input_tokens":1200,"output_tokens":85,"input_tokens_details":{"cached_tokens":900}}}}"#,
            ),
        ];

        for (ev, data) in frames {
            state.handle_event(ev, data, &mut out);
        }

        let chunks: Vec<StreamChunk> = out.into_iter().map(|r| r.unwrap()).collect();
        let deltas: String = chunks
            .iter()
            .filter_map(|c| match c {
                StreamChunk::Delta(s) => Some(s.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(deltas, "<thought>Checking files</thought>\nHello world!");

        let tool_calls: Vec<&ToolCall> = chunks
            .iter()
            .filter_map(|c| match c {
                StreamChunk::ToolCallChunk(tc) => Some(tc),
                _ => None,
            })
            .collect();
        assert_eq!(
            tool_calls.len(),
            1,
            "duplicate done events must deduplicate"
        );
        assert_eq!(tool_calls[0].id, "call_42");
        assert_eq!(tool_calls[0].name, "read_file");
        assert_eq!(tool_calls[0].arguments["path"], "Cargo.toml");

        assert!(chunks.iter().any(|c| matches!(
            c,
            StreamChunk::Usage {
                prompt_tokens: 1200,
                completion_tokens: 85,
                cached_prompt_tokens: 900
            }
        )));
        assert!(matches!(chunks.last(), Some(StreamChunk::Done)));
    }

    #[tokio::test]
    async fn test_openai_responses_provider_end_to_end_mock_sse() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let sse = concat!(
                "event: response.output_text.delta\n",
                "data: {\"type\":\"response.output_text.delta\",\"delta\":\"OK from Responses\"}\n\n",
                "event: response.completed\n",
                "data: {\"type\":\"response.completed\",\"response\":{\"usage\":{\"input_tokens\":50,\"output_tokens\":10,\"input_tokens_details\":{\"cached_tokens\":30}}}}\n\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse}",
                sse.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        let provider = OpenAiResponsesProvider::with_api_key(
            "openai",
            "sk-test",
            &format!("http://127.0.0.1:{port}/v1"),
            "gpt-5.3-codex",
        );
        let opts = CompletionOptions::new("gpt-5.3-codex");
        let text = provider
            .completion(&[Message::user("hi")], &[], &opts)
            .await
            .expect("completion succeeds");
        server.await.unwrap();
        assert_eq!(text, "OK from Responses");
    }
}
