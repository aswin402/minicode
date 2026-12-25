use crate::agent::provider::ToolSchema;
use serde_json::Value;

/// Default maximum character length for a tool's top-level description.
pub const DEFAULT_MAX_TOOL_DESC_CHARS: usize = 450;

/// Default maximum character length for an individual parameter's description.
pub const DEFAULT_MAX_PROP_DESC_CHARS: usize = 200;

/// High-efficiency tool schema minification engine.
///
/// Trims verbose paragraph explanations, repetitive markdown examples, and
/// conversational preamble from tool definitions while preserving 100% of
/// the structural JSON Schema contracts (types, enums, required fields, and nested objects).
pub struct ToolSchemaCompactor;

impl ToolSchemaCompactor {
    /// Condenses a single tool schema for high-density prompt insertion.
    #[must_use]
    pub fn compact_schema(
        schema: &ToolSchema,
        max_tool_desc: usize,
        max_prop_desc: usize,
    ) -> ToolSchema {
        let compacted_desc = Self::condense_description(&schema.description, max_tool_desc);
        let compacted_params = Self::condense_parameters(&schema.parameters, max_prop_desc);

        ToolSchema {
            name: schema.name.clone(),
            description: compacted_desc,
            parameters: compacted_params,
        }
    }

    /// Algorithmic JSON Schema Information-Gain Projection (zero hardcoded tool or parameter names).
    ///
    /// Projects ANY tool schema (built-in or MCP) into a continuous `target_tokens` budget:
    /// 1. Scales description caps smoothly with `target_tokens`.
    /// 2. Always preserves 100% of `required` properties (schema validity invariant).
    /// 3. If serialized schema still exceeds `target_tokens`, scores optional properties purely
    ///    from JSON Schema structure (scalar vs nested object/array, declaration position prior,
    ///    absence of explicit `default` / `"Optional"` prefix) and greedily admits highest
    ///    information-density optional properties within budget.
    #[must_use]
    pub fn project_schema_for_budget(schema: &ToolSchema, target_tokens: usize) -> ToolSchema {
        let budget = target_tokens.max(64);
        let max_tool_desc = ((budget as f64) * 0.65).round().clamp(48.0, 260.0) as usize;
        let max_prop_desc = ((budget as f64) * 0.28).round().clamp(22.0, 120.0) as usize;

        let mut projected = Self::compact_schema(schema, max_tool_desc, max_prop_desc);
        let initial_tokens = Self::estimate_schema_tokens(&projected);
        if initial_tokens <= budget {
            return projected;
        }

        let Some(params_obj) = projected.parameters.as_object_mut() else {
            return projected;
        };

        let required_set: std::collections::HashSet<String> = params_obj
            .get("required")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();

        let Some(orig_props) = params_obj
            .get("properties")
            .and_then(|v| v.as_object())
            .cloned()
        else {
            return projected;
        };

        // Always keep 100% of required properties; score optional properties by structural density
        let mut kept_props = serde_json::Map::new();
        let mut optionals: Vec<(usize, String, Value, f64, usize)> = Vec::new();

        for (idx, (key, val)) in orig_props.iter().enumerate() {
            if required_set.contains(key) {
                kept_props.insert(key.clone(), val.clone());
            } else {
                let prop_tokens = Self::estimate_value_tokens(key, val);
                let score = Self::structural_property_utility(idx, val);
                let density = score / (prop_tokens.max(1) as f64);
                optionals.push((idx, key.clone(), val.clone(), density, prop_tokens));
            }
        }

        // Compute base skeleton token cost (tool name + description + required properties)
        params_obj.insert("properties".to_string(), Value::Object(kept_props.clone()));
        let mut used_tokens = Self::estimate_schema_tokens(&projected);

        // Greedily admit highest-density optional properties within remaining token budget
        optionals.sort_by(|a, b| {
            b.3.partial_cmp(&a.3)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });

        let mut admitted_indices: std::collections::HashSet<usize> =
            std::collections::HashSet::new();
        for (idx, _key, _val, _density, prop_tokens) in &optionals {
            if used_tokens.saturating_add(*prop_tokens) <= budget {
                used_tokens = used_tokens.saturating_add(*prop_tokens);
                admitted_indices.insert(*idx);
            }
        }

        // Rebuild properties in original declaration order for deterministic KV-cache hashing
        let mut final_props = serde_json::Map::new();
        for (idx, (key, val)) in orig_props.into_iter().enumerate() {
            if required_set.contains(&key) || admitted_indices.contains(&idx) {
                final_props.insert(key, val);
            }
        }
        if let Some(obj) = projected.parameters.as_object_mut() {
            obj.insert("properties".to_string(), Value::Object(final_props));
        }
        projected
    }

    fn estimate_schema_tokens(schema: &ToolSchema) -> usize {
        let param_len = serde_json::to_string(&schema.parameters)
            .map(|s| s.len())
            .unwrap_or(0);
        (schema.name.len() + schema.description.len() + param_len + 8).div_ceil(4)
    }

    fn estimate_value_tokens(key: &str, val: &Value) -> usize {
        let val_len = serde_json::to_string(val).map(|s| s.len()).unwrap_or(0);
        // Include +8 chars per-property JSON/template framing overhead.
        (key.len() + val_len + 8).div_ceil(4)
    }

    /// Pure JSON Schema structural utility score (no tool or parameter name hardcoding):
    /// favors early-declared simple scalar fields without defaults over nested optional objects/arrays.
    fn structural_property_utility(decl_index: usize, prop_schema: &Value) -> f64 {
        let type_weight = match prop_schema.get("type").and_then(|v| v.as_str()) {
            Some("string" | "integer" | "number" | "boolean") => 1.0,
            Some("array") => 0.35,
            Some("object") => 0.25,
            _ => 0.60,
        };
        let pos_prior = 1.0 / (1.0 + 0.28 * (decl_index as f64));
        let default_factor = if prop_schema.get("default").is_some() {
            0.60
        } else {
            1.0
        };
        let optional_desc_factor = prop_schema
            .get("description")
            .and_then(|v| v.as_str())
            .map(|d| d.trim_start().to_ascii_lowercase())
            .filter(|d| d.starts_with("optional"))
            .map(|_| 0.25)
            .unwrap_or(1.0);
        let enum_factor = prop_schema
            .get("enum")
            .and_then(|v| v.as_array())
            .filter(|a| a.len() > 6)
            .map(|_| 0.65)
            .unwrap_or(1.0);

        type_weight * pos_prior * default_factor * optional_desc_factor * enum_factor
    }

    /// Condenses an entire slice of tool schemas.
    #[must_use]
    pub fn compact_schemas(schemas: &[ToolSchema]) -> Vec<ToolSchema> {
        schemas
            .iter()
            .map(|s| {
                Self::compact_schema(s, DEFAULT_MAX_TOOL_DESC_CHARS, DEFAULT_MAX_PROP_DESC_CHARS)
            })
            .collect()
    }

    /// Condenses a description string to all complete sentences that fit within `max_chars`.
    #[must_use]
    pub fn condense_description(desc: &str, max_chars: usize) -> String {
        let trimmed = desc.trim();
        if trimmed.len() <= max_chars {
            return trimmed.to_string();
        }

        let slice = crate::utils::strings::truncate_chars(trimmed, max_chars);

        // 1. Try to find the last complete sentence boundary within `max_chars`
        let last_dot_space = slice.rfind(". ");
        let last_dot_newline = slice.rfind(".\n");
        if let Some(dot_idx) = match (last_dot_space, last_dot_newline) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        } {
            return slice[..=dot_idx].trim().to_string();
        }

        // 2. Otherwise truncate at word boundary before max_chars
        if let Some(last_space) = slice.rfind(' ') {
            if last_space > max_chars / 2 {
                return format!("{}...", &slice[..last_space]);
            }
        }

        format!("{}...", slice)
    }

    /// Recursively strips verbose markdown fences and long comments from parameter JSON schema.
    #[must_use]
    pub fn condense_parameters(params: &Value, max_prop_desc: usize) -> Value {
        match params {
            Value::Object(map) => {
                let mut new_map = serde_json::Map::with_capacity(map.len());
                for (k, v) in map {
                    if k == "description" {
                        if let Value::String(s) = v {
                            // Strip code blocks and condense
                            let cleaned = Self::strip_markdown_code_blocks(s);
                            let condensed = Self::condense_description(&cleaned, max_prop_desc);
                            new_map.insert(k.clone(), Value::String(condensed));
                            continue;
                        }
                    } else if k == "properties" {
                        if let Value::Object(props) = v {
                            let mut new_props = serde_json::Map::with_capacity(props.len());
                            for (pk, pv) in props {
                                new_props.insert(
                                    pk.clone(),
                                    Self::condense_parameters(pv, max_prop_desc),
                                );
                            }
                            new_map.insert(k.clone(), Value::Object(new_props));
                            continue;
                        }
                    } else if k == "items" {
                        new_map.insert(k.clone(), Self::condense_parameters(v, max_prop_desc));
                        continue;
                    }

                    // Keep other fields intact (type, enum, required, default, anyOf, etc.)
                    new_map.insert(k.clone(), v.clone());
                }
                Value::Object(new_map)
            }
            Value::Array(arr) => Value::Array(
                arr.iter()
                    .map(|item| Self::condense_parameters(item, max_prop_desc))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Strips markdown code blocks (```...```) often embedded in MCP parameter descriptions.
    fn strip_markdown_code_blocks(s: &str) -> String {
        let mut result = s.to_string();
        while let Some(start) = result.find("```") {
            if let Some(end) = result[start + 3..].find("```") {
                let end_idx = start + 3 + end + 3;
                result.replace_range(start..end_idx, "");
            } else {
                result.replace_range(start.., "");
                break;
            }
        }
        result.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_condense_description_sentence_boundary() {
        let long_desc = "Creates a new rectangle node on canvas. Use this tool when you want to draw a shape or container box. Requires coordinates and dimensions.";
        let condensed = ToolSchemaCompactor::condense_description(long_desc, 60);
        assert_eq!(condensed, "Creates a new rectangle node on canvas.");
    }

    #[test]
    fn test_condense_description_word_boundary_fallback() {
        let no_dot =
            "Creates a large complex widget in the current canvas without any punctuation at all";
        let condensed = ToolSchemaCompactor::condense_description(no_dot, 30);
        assert!(condensed.ends_with("..."));
        assert!(condensed.len() <= 33);
    }

    #[test]
    fn test_condense_parameters_strips_code_blocks_and_truncates() {
        let schema = json!({
            "type": "object",
            "properties": {
                "config": {
                    "type": "string",
                    "description": "Configuration string. Example: ```json\n{\"foo\": \"bar\"}\n```. Must be valid JSON."
                },
                "count": {
                    "type": "integer",
                    "description": "The number of items to create."
                }
            },
            "required": ["config"]
        });

        let condensed = ToolSchemaCompactor::condense_parameters(&schema, 50);

        // Check required preserved
        assert_eq!(condensed["required"], json!(["config"]));
        // Check types preserved
        assert_eq!(condensed["properties"]["config"]["type"], "string");
        assert_eq!(condensed["properties"]["count"]["type"], "integer");

        // Check code block stripped from description
        let desc = condensed["properties"]["config"]["description"]
            .as_str()
            .unwrap();
        assert!(!desc.contains("```"));
        assert!(desc.len() <= 50);
    }

    #[test]
    fn test_compact_schema_full() {
        let raw = ToolSchema {
            name: "mcp__figma__create_frame".to_string(),
            description: "Creates an auto-layout frame in the active document. Very useful for grouping UI elements and setting flexbox direction. Do not call this for basic shapes.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "The human-readable label of the frame shown in Figma's layer hierarchy tree."
                    }
                },
                "required": ["name"]
            }),
        };

        let compacted = ToolSchemaCompactor::compact_schema(&raw, 70, 50);
        assert_eq!(compacted.name, "mcp__figma__create_frame");
        assert_eq!(
            compacted.description,
            "Creates an auto-layout frame in the active document."
        );
        assert_eq!(compacted.parameters["required"], json!(["name"]));
    }

    #[test]
    fn test_project_schema_for_budget_preserves_required_and_primary_params_without_hardcoding() {
        // 1. Real built-in `patch_file` at tight 96-token projection must preserve `path` (required)
        //    plus primary edit fields `search_block` and `updated_code` purely from JSON Schema structure!
        let fs_schemas = crate::tools::registry::fs_tools::get_schemas();
        let patch_raw = fs_schemas
            .iter()
            .find(|s| s.name == "patch_file")
            .expect("patch_file schema exists");
        let patch_proj = ToolSchemaCompactor::project_schema_for_budget(patch_raw, 96);
        let patch_props = patch_proj.parameters["properties"].as_object().unwrap();
        assert!(patch_props.contains_key("path"));
        assert!(
            patch_props.contains_key("search_block"),
            "patch_file at 96 tok should retain search_block: {:?}",
            patch_props.keys().collect::<Vec<_>>()
        );
        assert!(
            patch_props.contains_key("updated_code"),
            "patch_file at 96 tok should retain updated_code: {:?}",
            patch_props.keys().collect::<Vec<_>>()
        );
        assert!(
            !patch_props.contains_key("updates"),
            "patch_file at 96 tok should defer nested array `updates` to save tokens"
        );
        // Also verify `cached_projected_builtin_schema` preserves true declaration order
        // (regression guard against CacheAligner pre-sorting `end_hash` ahead of `updated_code`!)
        let cached_patch =
            crate::tools::category::cached_projected_builtin_schema("patch_file", 96)
                .expect("cached projected patch_file exists");
        let cached_props = cached_patch.parameters["properties"].as_object().unwrap();
        assert!(cached_props.contains_key("path"));
        assert!(
            cached_props.contains_key("search_block"),
            "cached_projected_builtin_schema(patch_file, 96) must keep search_block: {:?}",
            cached_props.keys().collect::<Vec<_>>()
        );
        assert!(
            cached_props.contains_key("updated_code"),
            "cached_projected_builtin_schema(patch_file, 96) must keep updated_code: {:?}",
            cached_props.keys().collect::<Vec<_>>()
        );
        assert!(
            !cached_props.contains_key("end_hash"),
            "cached_projected_builtin_schema(patch_file, 96) must not admit optional end_hash over updated_code: {:?}",
            cached_props.keys().collect::<Vec<_>>()
        );

        // Verify `read_file` keeps `path`/`start_line`/`end_line` (for large-file slicing)
        // while deferring secondary `hashline`/`query` flags at 96 tokens
        let cached_read = crate::tools::category::cached_projected_builtin_schema("read_file", 96)
            .expect("cached projected read_file exists");
        let read_props = cached_read.parameters["properties"].as_object().unwrap();
        assert!(read_props.contains_key("path"));
        assert!(read_props.contains_key("start_line"));
        assert!(read_props.contains_key("end_line"));
        assert!(!read_props.contains_key("hashline"));
        assert!(!read_props.contains_key("query"));

        // Verify `write_file` keeps `path`/`content`/`overwrite` at 96 tokens
        let cached_write =
            crate::tools::category::cached_projected_builtin_schema("write_file", 96)
                .expect("cached projected write_file exists");
        let write_props = cached_write.parameters["properties"].as_object().unwrap();
        assert!(write_props.contains_key("path"));
        assert!(write_props.contains_key("content"));
        assert!(write_props.contains_key("overwrite"));

        // 2. Arbitrary unknown synthetic MCP schema: required + early primary scalar kept;
        //    heavy optional nested object dropped under tight budget.
        let synthetic_mcp = ToolSchema {
            name: "mcp__custom__deploy_service".to_string(),
            description: "Deploy a service revision to a target environment. Supports canary weights, metadata annotations, and custom retry hooks.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "service": { "type": "string", "description": "Service name to deploy." },
                    "image_tag": { "type": "string", "description": "Container image digest or tag." },
                    "advanced_routing": {
                        "type": "object",
                        "description": "Optional complex nested traffic split and header match matrix.",
                        "properties": {
                            "canary_pct": { "type": "integer" },
                            "headers": { "type": "object" },
                            "sticky_cookie": { "type": "string" }
                        }
                    },
                    "annotations": {
                        "type": "array",
                        "description": "Optional list of audit annotation objects.",
                        "items": { "type": "object" }
                    }
                },
                "required": ["service"]
            }),
        };

        let mcp_proj = ToolSchemaCompactor::project_schema_for_budget(&synthetic_mcp, 96);
        let mcp_props = mcp_proj.parameters["properties"].as_object().unwrap();
        assert!(mcp_props.contains_key("service"));
        assert!(mcp_props.contains_key("image_tag"));
        assert!(!mcp_props.contains_key("advanced_routing"));
        assert!(!mcp_props.contains_key("annotations"));
        assert_eq!(mcp_proj.parameters["required"], json!(["service"]));
    }
}
