use crate::agent::provider::ToolSchema;
use crate::context::explorer::{CodeExploreEngine, SymbolCallInfo};
use crate::context::graph::{
    CodeGraph, EdgeConfidence, GraphAnalytics, GraphExportFormat, GraphExporter, SymbolFilterQuery,
};
use crate::context::layers::LayerClassifier;
use crate::error::{Result, ToolError};
use crate::tools::param;
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;

pub fn get_schemas() -> Vec<ToolSchema> {
    vec![
        ToolSchema {
            name: "code_explore".to_string(),
            description: "Surgically explore codebase AST symbols, source code definitions, incoming callers, outgoing callees, and change blast radius in a single dense call.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "High-level question, feature area, or symbol name (e.g. 'execute_turn', 'auth session validation', 'scaffold')"
                    },
                    "symbol": {
                        "type": "string",
                        "description": "Optional specific target function, struct, class, or trait name to pinpoint"
                    },
                    "max_depth": {
                        "type": "integer",
                        "description": "Call graph traversal depth (default: 2)"
                    },
                    "include_source": {
                        "type": "boolean",
                        "description": "Whether to include verbatim source code snippets in the result (default: true)"
                    }
                },
                "required": ["query"]
            }),
        },
        ToolSchema {
            name: "diff_impact".to_string(),
            description: "Analyze uncommitted git diffs against the codebase AST dependency graph to compute blast radius, affected architectural layers, and test coverage before committing.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "staged_only": {
                        "type": "boolean",
                        "description": "If true, inspects only staged git changes (git diff --staged)"
                    },
                    "files": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional explicit list of files to analyze instead of reading current git diff"
                    }
                }
            }),
        },
        ToolSchema {
            name: "code_explain".to_string(),
            description: "Dense, bounded AST inspection of a specific code symbol: extracts signature, doc comments, bounded source snippet, callers, callees, architectural layer, and blast radius without reading full files.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "symbol": {
                        "type": "string",
                        "description": "Specific target function, method, struct, enum, trait, or class name to inspect"
                    },
                    "file": {
                        "type": "string",
                        "description": "Optional file path or substring to disambiguate if multiple symbols share the same name"
                    },
                    "include_source": {
                        "type": "boolean",
                        "description": "Whether to include verbatim source code slice (default: true)"
                    }
                },
                "required": ["symbol"]
            }),
        },
        ToolSchema {
            name: "code_trace".to_string(),
            description: "Trace execution flow and call hierarchy from an entrypoint symbol or file across the codebase AST dependency graph, rendering ASCII/Unicode call-graph trees or architectural box summaries.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "entrypoint": {
                        "type": "string",
                        "description": "Target function, method, symbol, or file path to trace execution flow from (alias: 'target')"
                    },
                    "max_depth": {
                        "type": "integer",
                        "description": "Maximum depth of call hierarchy to explore (default: 3, max: 6)"
                    },
                    "direction": {
                        "type": "string",
                        "enum": ["downstream", "upstream", "both", "box", "mermaid"],
                        "description": "Direction/view mode: 'downstream' (what this calls, default), 'upstream' (who calls this), 'both' (callers + callees), 'box' (architectural summary card), or 'mermaid' (TUI-rendered Mermaid call-graph flowchart)"
                    }
                },
                "required": ["entrypoint"]
            }),
        },
        ToolSchema {
            name: "code_impact".to_string(),
            description: "Compute the architectural blast radius and risk assessment for modifying a symbol or file before touching code. Reveals direct and transitive dependents, test suites covering this target, cyclic dependencies, and risk level.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "description": "Symbol name (e.g. 'execute_turn') or relative file path (e.g. 'src/agent/loop.rs') to evaluate blast radius and architectural risk for"
                    }
                },
                "required": ["target"]
            }),
        },
        ToolSchema {
            name: "graph_query".to_string(),
            description: "Run structural, polyglot & bi-temporal knowledge graph analytics over CodeGraph with zero LLM overhead: 'communities' (Louvain clusters + cycle DAG), 'flows' (auto-traced critical execution flows across code & HTTP routes), 'path' (shortest/top-K directed call paths from -> to), 'chokepoints' (Lengauer-Tarjan dominator gatekeepers), 'filter' (structured symbol query), 'timeline' (bi-temporal invariant evolution & point-in-time `as_of`), 'provenance' (unified CodeGraph + temporal + decisions + memory + episodic lineage), 'routes' (cross-language HTTP API route map showing linked, orphaned, and dangling endpoints), and 'export' (self-contained offline HTML explorer, Mermaid flowchart, or JSON dump).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["communities", "flows", "path", "chokepoints", "filter", "timeline", "provenance", "routes", "export"],
                        "description": "Analytics action to execute over the AST CodeGraph & Bi-Temporal Knowledge Graph"
                    },
                    "from": {
                        "type": "string",
                        "description": "Source symbol or relative file path for action='path'"
                    },
                    "to": {
                        "type": "string",
                        "description": "Destination symbol or relative file path for action='path'"
                    },
                    "target": {
                        "type": "string",
                        "description": "Optional symbol/file/route/topic filter for action='flows', 'timeline', 'provenance', or 'routes', or explicit entrypoint root for action='chokepoints' (alias: 'entrypoint')"
                    },
                    "as_of": {
                        "type": "string",
                        "description": "Optional RFC3339 timestamp for point-in-time bi-temporal queries when action='timeline'"
                    },
                    "include_invalidated": {
                        "type": "boolean",
                        "description": "Whether action='timeline' should include superseded/invalidated historical facts (default: true when 'target' is specified, false otherwise)"
                    },
                    "format": {
                        "type": "string",
                        "enum": ["html", "mermaid", "json"],
                        "description": "Output format for action='export' (default: 'html', written to `.minicode/exports/codegraph.html`)"
                    },
                    "output_path": {
                        "type": "string",
                        "description": "Optional workspace-relative file path for action='export'"
                    },
                    "kind": {
                        "type": "string",
                        "description": "Optional symbol kind filter for action='filter' (e.g. 'function', 'struct', 'trait', 'enum', 'class', 'method', 'interface')"
                    },
                    "path_contains": {
                        "type": "string",
                        "description": "Optional file path substring filter for action='filter'"
                    },
                    "min_in_degree": {
                        "type": "integer",
                        "description": "Optional minimum incoming call/reference edges for action='filter' (default: 0)"
                    },
                    "min_out_degree": {
                        "type": "integer",
                        "description": "Optional minimum outgoing call/reference edges for action='filter' (default: 0)"
                    },
                    "min_confidence": {
                        "type": "string",
                        "enum": ["all", "same_file", "exact_import"],
                        "description": "Optional minimum edge resolution confidence tier for action='filter' (default: 'all')"
                    },
                    "max_depth": {
                        "type": "integer",
                        "description": "Optional max traversal depth for action='flows' (default: 6) or action='path' (default: 6, max: 8)"
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Optional maximum number of results or nodes to return"
                    }
                },
                "required": ["action"]
            }),
        },
    ]
}

fn format_symbol_refs(refs: &[SymbolCallInfo], empty_label: &str) -> String {
    if refs.is_empty() {
        empty_label.to_string()
    } else {
        refs.iter()
            .map(|c| format!("`{}` in `{}:{}`", c.name, c.file_path, c.line))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub async fn dispatch(
    tool_name: &str,
    args: &serde_json::Value,
    workspace_root: &Path,
) -> Option<Result<String>> {
    match tool_name {
        "code_explore" => Some((|| {
            let query = param::require_query(args, "code_explore")?;
            let symbol = param::get_str_with_aliases(args, &["symbol", "name", "target"]);
            let max_depth = param::opt_usize(args, "max_depth", 2);
            let include_source = param::opt_bool(args, "include_source", true);

            let graph = CodeGraph::get_or_build_cached(workspace_root)?;
            let res = CodeExploreEngine::explore(
                workspace_root,
                &graph,
                query,
                symbol,
                max_depth,
                include_source,
            )?;
            Ok(res.summary)
        })()),
        "diff_impact" => Some(
            async {
                let staged_only = param::opt_bool(args, "staged_only", false);
                let explicit_files = param::opt_string_array(args, "files")
                    .or_else(|| param::opt_path(args).map(|p| vec![p.to_string()]));

                let diff_files = crate::git::diff_viewer::GitDiffViewer::load_diffs(
                    workspace_root,
                    staged_only,
                )
                .await
                .unwrap_or_default();

                let modified_files = match explicit_files {
                    Some(files) => files,
                    None => diff_files.iter().map(|d| d.path.clone()).collect(),
                };

                if modified_files.is_empty() {
                    return Ok("### 📊 Diff Impact Analysis\n\nNo uncommitted file changes detected in workspace git status.".to_string());
                }

                let graph = CodeGraph::get_or_build_cached(workspace_root)?;
                let git = crate::git::service::GitService::new(workspace_root.to_path_buf());

                let projection = crate::git::diff_projector::DiffProjector::project_diff_files(
                    workspace_root,
                    &diff_files,
                    &graph,
                    &git,
                )
                .await
                .unwrap_or_default();

                let mut out = format!(
                    "### 📊 Diff Impact & Blast Radius Report ({} modified files)\n\n",
                    modified_files.len()
                );

                if !projection.is_empty() {
                    out.push_str(&crate::git::diff_projector::DiffProjector::format_markdown(
                        &projection,
                    ));
                    out.push_str("\n---\n\n### 📁 File-Level Architectural Breakdown\n\n");
                }

                let mut affected_layers = HashSet::new();
                let mut total_dependents = HashSet::new();
                let mut total_tests = HashSet::new();

                for f in &modified_files {
                    let layer = LayerClassifier::classify_path(Path::new(f));
                    affected_layers.insert(layer);

                    out.push_str(&format!("#### File: `{}` ({})\n", f, layer.badge()));

                    match graph.get_blast_radius(f, workspace_root) {
                        Ok(report) => {
                            out.push_str(&format!(
                                "- **Risk Assessment**: `{}`\n",
                                report.risk_level
                            ));
                            out.push_str(&format!(
                                "- **Direct Callers ({})**: `{}`\n",
                                report.direct_dependents.len(),
                                if report.direct_dependents.is_empty() {
                                    "None".to_string()
                                } else {
                                    report.direct_dependents.join("`, `")
                                }
                            ));
                            total_dependents.extend(report.direct_dependents);
                            total_tests.extend(report.test_coverage);
                        }
                        Err(_) => {
                            out.push_str(
                                "- *File not in indexed AST graph (new or non-source file)*\n",
                            );
                        }
                    }
                    out.push('\n');
                }

                out.push_str("---\n\n### 🛡️ Overall Change Assessment\n");
                out.push_str(&format!(
                    "- **Impacted Architectural Layers**: {}\n",
                    affected_layers
                        .iter()
                        .map(|l| l.badge())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                out.push_str(&format!(
                    "- **Total Downstream Files Affected**: `{}`\n",
                    total_dependents.len()
                ));
                out.push_str(&format!(
                    "- **Relevant Test Suites**: `{}`\n",
                    if total_tests.is_empty() {
                        "⚠️ None identified — consider running tests for safety".to_string()
                    } else {
                        total_tests.into_iter().collect::<Vec<_>>().join("`, `")
                    }
                ));

                let graph_summary = GraphAnalytics::summarize_diff_communities_and_flows(
                    &graph,
                    workspace_root,
                    &modified_files,
                );
                if !graph_summary.impacted_communities.is_empty() {
                    let comm_str = graph_summary
                        .impacted_communities
                        .iter()
                        .map(|(label, touched, total)| {
                            format!("`{}` ({}/{} files)", label, touched, total)
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push_str(&format!("- **Impacted Communities**: {}\n", comm_str));
                }
                if !graph_summary.impacted_flows.is_empty() {
                    out.push_str("- **Impacted Critical Flows**:\n");
                    for flow in &graph_summary.impacted_flows {
                        out.push_str(&format!("  - {}\n", flow));
                    }
                }

                Ok(out)
            }
            .await,
        ),
        "code_explain" => Some((|| {
            let symbol = param::require_str(args, "symbol", "code_explain")?;
            let file_filter = param::opt_path(args);
            let include_source = param::opt_bool(args, "include_source", true);

            let graph = CodeGraph::get_or_build_cached(workspace_root)?;
            let res = CodeExploreEngine::explore(
                workspace_root,
                &graph,
                symbol,
                Some(symbol),
                2,
                include_source,
            )?;

            let mut summary = if let Some(filter) = file_filter {
                let filtered_matches: Vec<_> = res
                    .matches
                    .into_iter()
                    .filter(|m| m.file_path.contains(filter))
                    .collect();
                if filtered_matches.is_empty() {
                    format!(
                        "### 🔍 Symbol: `{}`\n\nNo symbol matching `{}` found in file matching filter `{}`.",
                        symbol, symbol, filter
                    )
                } else {
                    let mut out = format!(
                        "### 🔍 Symbol Bounded Slice: `{}` (Filtered by `{}`)\n\n",
                        symbol, filter
                    );
                    for m in filtered_matches {
                        out.push_str(&format!(
                            "#### `{}` [{}] ({})\n",
                            m.symbol_name,
                            m.kind,
                            m.layer.badge()
                        ));
                        out.push_str(&format!(
                            "- **Location**: `{}:{}-{}`\n",
                            m.file_path, m.line_range.0, m.line_range.1
                        ));
                        out.push_str(&format!("- **Signature**: `{}`\n", m.signature));
                        if let Some(doc) = m.doc_comment {
                            out.push_str(&format!("- **Doc**: *{}*\n", doc.trim()));
                        }
                        if let Some(src) = m.source_code {
                            out.push_str("\n```\n");
                            out.push_str(&src);
                            out.push_str("\n```\n\n");
                        }
                        out.push_str(&format!(
                            "- **Callers ({})**: {}\n",
                            m.callers.len(),
                            format_symbol_refs(&m.callers, "None (Root)")
                        ));
                        out.push_str(&format!(
                            "- **Callees ({})**: {}\n",
                            m.callees.len(),
                            format_symbol_refs(&m.callees, "None (Leaf)")
                        ));
                    }
                    out
                }
            } else {
                res.summary
            };

            // Enrich with architectural blast radius if available
            if let Ok(blast) = graph.get_blast_radius(symbol, workspace_root) {
                summary.push_str("\n---\n**Impact Assessment**:\n");
                summary.push_str(&format!(
                    "- **Risk Level**: `{}` (Direct: {}, Transitive: {})\n",
                    blast.risk_level,
                    blast.direct_dependents.len(),
                    blast.transitive_dependents.len()
                ));
                summary.push_str(&format!(
                    "- **Test Coverage**: {}\n",
                    if blast.test_coverage.is_empty() {
                        "⚠️ Untested".to_string()
                    } else {
                        blast.test_coverage.join(", ")
                    }
                ));
            }

            Ok(summary)
        })()),
        "code_trace" => Some((|| {
            let entrypoint = param::require_str_with_aliases(
                args,
                &["entrypoint", "target", "symbol"],
                "code_trace",
            )?;
            let max_depth = param::opt_usize(args, "max_depth", 3).clamp(1, 6);
            let direction_str =
                param::get_str_with_aliases(args, &["direction", "mode"]).unwrap_or("downstream");
            let mode = match direction_str.to_lowercase().as_str() {
                "upstream" | "callers" => crate::context::graph_visualizer::VisualizeMode::Upstream,
                "both" | "all" => crate::context::graph_visualizer::VisualizeMode::Both,
                "box" | "card" => crate::context::graph_visualizer::VisualizeMode::Box,
                _ => crate::context::graph_visualizer::VisualizeMode::Downstream,
            };

            let graph = CodeGraph::get_or_build_cached(workspace_root)?;
            crate::context::graph_visualizer::GraphVisualizer::render(
                workspace_root,
                &graph,
                entrypoint,
                mode,
                max_depth,
            )
        })()),
        "code_impact" => Some((|| {
            let target = param::require_str(args, "target", "code_impact")?;
            let graph = CodeGraph::get_or_build_cached(workspace_root)?;
            let report = graph.get_blast_radius(target, workspace_root)?;

            let mut out = format!(
                "### 🎯 Architectural Impact & Blast Radius: `{}`\n\n",
                report.target
            );
            out.push_str(&format!(
                "- **Target Type**: `{}` in `{}`\n",
                report.target_type, report.file_path
            ));
            out.push_str(&format!(
                "- **Risk Assessment**: `{}` (Score: {:.2})\n",
                report.risk_level, report.composite_risk_score
            ));
            out.push_str(&format!("- **Summary**: {}\n\n", report.summary));

            out.push_str("#### 🔗 Direct Dependents:\n");
            if report.direct_dependents.is_empty() {
                out.push_str("- *None (isolated target)*\n");
            } else {
                for dep in &report.direct_dependents {
                    out.push_str(&format!("- `{}`\n", dep));
                }
            }

            out.push_str(&format!(
                "\n- **Transitive Dependents Count**: `{}`\n",
                report.transitive_dependents.len()
            ));
            if !report.transitive_dependents.is_empty()
                && report.transitive_dependents.len() <= 10
            {
                for dep in &report.transitive_dependents {
                    out.push_str(&format!("  - `{}`\n", dep));
                }
            }

            out.push_str("\n#### 🧪 Test Coverage:\n");
            if report.test_coverage.is_empty() {
                out.push_str("⚠️ **Untested**: No direct test files cover this target.\n");
            } else {
                for test in &report.test_coverage {
                    out.push_str(&format!("- ✓ `{}`\n", test));
                }
            }

            if report.in_cyclic_dependency {
                out.push_str(&format!(
                    "\n⚠️ **Cyclic Dependency Detected**: Cycles involve `{}`\n",
                    report.cycle_members.join("`, `")
                ));
            }

            Ok(out)
        })()),
        "graph_query" => Some((|| {
            let action = param::require_str(args, "action", "graph_query")?
                .trim()
                .to_ascii_lowercase();
            let graph = CodeGraph::get_or_build_cached(workspace_root)?;

            match action.as_str() {
                "communities" | "community" | "clusters" => {
                    let limit = param::opt_limit(args, 15);
                    let communities = GraphAnalytics::detect_communities(&graph, workspace_root);
                    let condensation =
                        GraphAnalytics::module_condensation_dag(&graph, workspace_root);
                    Ok(GraphAnalytics::format_communities_markdown(
                        &communities,
                        &condensation,
                        limit,
                    ))
                }
                "flows" | "flow" | "execution_flows" => {
                    let target =
                        param::get_str_with_aliases(args, &["target", "entrypoint", "symbol"]);
                    let limit = param::opt_limit(args, 8);
                    let max_depth = param::opt_usize(args, "max_depth", 6);
                    let flows = GraphAnalytics::trace_execution_flows(
                        &graph,
                        workspace_root,
                        target,
                        limit,
                        max_depth,
                    );
                    Ok(GraphAnalytics::format_flows_markdown(&flows))
                }
                "path" | "paths" | "call_path" => {
                    let from =
                        param::require_str_with_aliases(args, &["from", "source"], "graph_query")?;
                    let to = param::require_str_with_aliases(
                        args,
                        &["to", "target", "dest", "destination"],
                        "graph_query",
                    )?;
                    let max_depth = param::opt_usize(args, "max_depth", 6);
                    let limit = param::opt_limit(args, 5);
                    let paths = GraphAnalytics::find_call_paths(
                        &graph,
                        workspace_root,
                        from,
                        to,
                        max_depth,
                        limit,
                    );
                    Ok(GraphAnalytics::format_paths_markdown(from, to, &paths))
                }
                "chokepoints" | "chokepoint" | "dominators" => {
                    let entrypoint =
                        param::get_str_with_aliases(args, &["target", "entrypoint", "symbol"]);
                    let limit = param::opt_limit(args, 10);
                    let chokepoints = GraphAnalytics::find_chokepoints(
                        &graph,
                        workspace_root,
                        entrypoint,
                        limit,
                    );
                    Ok(GraphAnalytics::format_chokepoints_markdown(&chokepoints))
                }
                "filter" | "query" | "symbols" => {
                    let min_confidence = param::opt_str(args, "min_confidence").and_then(|s| {
                        match s.trim().to_ascii_lowercase().as_str() {
                            "same_file" => Some(EdgeConfidence::SameFile),
                            "exact_import" | "exact" => Some(EdgeConfidence::ExactImport),
                            "structural" => Some(EdgeConfidence::Structural),
                            _ => None,
                        }
                    });
                    let q = SymbolFilterQuery {
                        kind: param::opt_str(args, "kind").map(str::to_string),
                        path_contains: param::get_str_with_aliases(
                            args,
                            &["path_contains", "path", "file"],
                        )
                        .map(str::to_string),
                        min_in_degree: param::opt_usize(args, "min_in_degree", 0),
                        min_out_degree: param::opt_usize(args, "min_out_degree", 0),
                        min_confidence,
                        limit: param::opt_limit(args, 25),
                    };
                    let matches = GraphAnalytics::filter_symbols(&graph, workspace_root, &q);
                    Ok(GraphAnalytics::format_filter_markdown(&matches))
                }
                "timeline" | "temporal" | "history" => {
                    let target = param::get_str_with_aliases(
                        args,
                        &["target", "subject", "symbol", "file", "path"],
                    );
                    let as_of = param::opt_str(args, "as_of");
                    let include_invalidated =
                        param::opt_bool(args, "include_invalidated", target.is_some());
                    let limit = param::opt_limit(args, 25);

                    let mut store =
                        crate::context::temporal_memory::TemporalMemoryStore::load_or_default(
                            workspace_root,
                        );
                    if store.facts.is_empty() && graph.graph().node_count() > 0 {
                        let stats = store.reconcile_ast_facts(&graph, workspace_root, None);
                        if stats.added > 0 {
                            let _ = store.save(workspace_root);
                        }
                    }

                    if let Some(ts) = as_of {
                        let mut hits = store.query_as_of(ts, target);
                        hits.truncate(limit.clamp(1, 100));
                        let subtitle = match target {
                            Some(t) => format!("`{}` as of `{}`", t, ts),
                            None => format!("as of `{}`", ts),
                        };
                        Ok(
                            crate::context::temporal_memory::TemporalMemoryStore::format_timeline_markdown(
                                &hits, &subtitle,
                            ),
                        )
                    } else {
                        let hits = store.query_matching(target, include_invalidated, limit);
                        let subtitle = match target {
                            Some(t) => format!("filter: `{}`", t),
                            None => "active workspace invariants".to_string(),
                        };
                        Ok(
                            crate::context::temporal_memory::TemporalMemoryStore::format_timeline_markdown(
                                &hits, &subtitle,
                            ),
                        )
                    }
                }
                "provenance" | "why" | "lineage" => {
                    let target = param::get_str_with_aliases(
                        args,
                        &["target", "symbol", "subject", "file", "path", "from"],
                    )
                    .unwrap_or("");
                    let limit = param::opt_limit(args, 10);
                    Ok(GraphAnalytics::format_provenance_markdown(
                        &graph,
                        workspace_root,
                        target,
                        limit,
                    ))
                }
                "routes" | "api_routes" | "endpoints" => {
                    let target = param::get_str_with_aliases(
                        args,
                        &["target", "route", "path", "file", "symbol"],
                    );
                    let limit = param::opt_limit(args, 25);
                    let report = GraphAnalytics::analyze_routes(&graph, workspace_root, target);
                    Ok(GraphAnalytics::format_routes_markdown(&report, limit))
                }
                "export" | "visualize_html" | "diagram" => {
                    let fmt = GraphExportFormat::parse(
                        param::opt_str(args, "format").unwrap_or("html"),
                    );
                    let output_path = param::get_str_with_aliases(
                        args,
                        &["output_path", "output", "out", "path"],
                    );
                    let max_nodes = param::opt_limit(args, 120);
                    let res = GraphExporter::export(
                        &graph,
                        workspace_root,
                        fmt,
                        output_path,
                        max_nodes,
                    )?;
                    Ok(res.content)
                }
                other => Err(ToolError::InvalidArguments {
                    name: "graph_query".to_string(),
                    reason: format!(
                        "Unknown action '{}'. Expected one of: communities, flows, path, chokepoints, filter, timeline, provenance, routes, export",
                        other
                    ),
                }
                .into()),
            }
        })()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_explore_tools_schemas_count() {
        let schemas = get_schemas();
        assert_eq!(schemas.len(), 6);
        let names: Vec<_> = schemas.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"code_explore"));
        assert!(names.contains(&"diff_impact"));
        assert!(names.contains(&"code_explain"));
        assert!(names.contains(&"code_trace"));
        assert!(names.contains(&"code_impact"));
        assert!(names.contains(&"graph_query"));
    }

    #[tokio::test]
    async fn test_explore_tools_dispatch() {
        let temp_dir =
            std::env::temp_dir().join(format!("minicode_explore_tools_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let src_file = temp_dir.join("service.rs");
        std::fs::write(
            &src_file,
            r#"
/// Calculates the total cost with taxes
pub fn calculate_total(subtotal: f64) -> f64 {
    subtotal * 1.1
}

pub fn checkout() {
    let _ = calculate_total(100.0);
}
"#,
        )
        .unwrap();

        // 1. code_explain
        let args = json!({ "symbol": "calculate_total" });
        let res = dispatch("code_explain", &args, &temp_dir).await;
        assert!(res.is_some());
        let output = res.unwrap().unwrap();
        assert!(output.contains("calculate_total"));

        // 2. code_trace
        let trace_args = json!({ "entrypoint": "checkout" });
        let trace_res = dispatch("code_trace", &trace_args, &temp_dir).await;
        assert!(trace_res.is_some());
        let trace_out = trace_res.unwrap().unwrap();
        assert!(trace_out.contains("checkout"));

        // 3. code_impact
        let impact_args = json!({ "target": "calculate_total" });
        let impact_res = dispatch("code_impact", &impact_args, &temp_dir).await;
        assert!(impact_res.is_some());
        let impact_out = impact_res.unwrap().unwrap();
        assert!(impact_out.contains("Architectural Impact"));

        // 4. graph_query (communities, flows, path, chokepoints, filter)
        let comm_out = dispatch(
            "graph_query",
            &json!({ "action": "communities" }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(comm_out.contains("Architectural Communities"));

        let flow_out = dispatch("graph_query", &json!({ "action": "flows" }), &temp_dir)
            .await
            .unwrap()
            .unwrap();
        assert!(flow_out.contains("checkout"));
        assert!(flow_out.contains("calculate_total"));

        let path_out = dispatch(
            "graph_query",
            &json!({ "action": "path", "from": "checkout", "to": "calculate_total" }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(path_out.contains("1 hop(s)"));

        let cp_out = dispatch(
            "graph_query",
            &json!({ "action": "chokepoints" }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(cp_out.contains("checkout"));

        let flt_out = dispatch(
            "graph_query",
            &json!({ "action": "filter", "kind": "function", "min_in_degree": 1 }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(flt_out.contains("calculate_total"));

        // 5. diff_impact with explicit files includes community/flow summary
        let diff_out = dispatch(
            "diff_impact",
            &json!({ "files": ["service.rs"] }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(diff_out.contains("Impacted Communities"));

        // 6. record_decision -> graph_query(timeline + provenance) end-to-end lineage
        let dec_res = crate::tools::registry::context_tools::memory::dispatch(
            "record_decision",
            &json!({
                "id_or_title": "Checkout Tax Rate",
                "decision": "Apply flat 10% tax inside calculate_total",
                "rationale": "Keeps checkout deterministic during MVP",
                "files_affected": ["service.rs"],
                "alternatives_considered": ["External tax API"]
            }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(dec_res.contains("bi-temporal memory"));

        let timeline_out = dispatch(
            "graph_query",
            &json!({ "action": "timeline", "target": "Checkout Tax Rate" }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(timeline_out.contains("Checkout Tax Rate"));
        assert!(timeline_out.contains("decision:"));

        let prov_out = dispatch(
            "graph_query",
            &json!({ "action": "provenance", "target": "service.rs" }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(prov_out.contains("Unified Knowledge Provenance"));
        assert!(prov_out.contains("Checkout Tax Rate"));
        assert!(prov_out.contains("External tax API"));

        // 7. graph_query(routes + export)
        let routes_out = dispatch("graph_query", &json!({ "action": "routes" }), &temp_dir)
            .await
            .unwrap()
            .unwrap();
        assert!(routes_out.contains("HTTP API Route Map"));

        let export_out = dispatch(
            "graph_query",
            &json!({ "action": "export", "format": "html" }),
            &temp_dir,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(export_out.contains(".minicode/exports/codegraph.html"));
        assert!(temp_dir.join(".minicode/exports/codegraph.html").exists());

        std::fs::remove_dir_all(&temp_dir).ok();
    }
}
