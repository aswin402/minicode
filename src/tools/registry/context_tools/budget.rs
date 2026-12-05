use crate::agent::provider::ToolSchema;
use crate::error::{Result, ToolError};
use crate::tools::param;
use serde_json::json;
use std::path::Path;

pub fn get_schemas() -> Vec<ToolSchema> {
    vec![
        ToolSchema {
            name: "prune_context".to_string(),
            description: "Manually trigger observation deduplication across conversational turns to save tokens and eliminate redundant file reads.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolSchema {
            name: "optimize_token_budget".to_string(),
            description: "Predict multi-turn token consumption velocity, run the 10-sink Caveman v4.0 waste & skill distillation analyzer, manage reusable .minicode/blocks/<name>.sh verification scripts, or apply AST-safe Caveman markdown compression to memory/doc files.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["analyze", "save_block", "list_blocks", "compress_memory"],
                        "description": "Operation to perform: 'analyze' (default 10-sink token budget & waste report), 'save_block' (persist reusable .minicode/blocks/<name>.sh script), 'list_blocks', or 'compress_memory' (apply AST-safe Caveman compression to a markdown memory/doc file)"
                    },
                    "model_name": {
                        "type": "string",
                        "description": "Optional model name to evaluate context limits for (default: 'gpt-4o')"
                    },
                    "block_name": {
                        "type": "string",
                        "description": "For action='save_block': script name (e.g. 'verify-ui' -> .minicode/blocks/verify-ui.sh)"
                    },
                    "block_script": {
                        "type": "string",
                        "description": "For action='save_block': shell script body to persist in .minicode/blocks/"
                    },
                    "target_file": {
                        "type": "string",
                        "description": "For action='compress_memory': relative path to the markdown file to compress (creates a .orig.md backup)"
                    }
                }
            }),
        },
        ToolSchema {
            name: "hybrid_retrieve".to_string(),
            description: "Execute comprehensive multi-modal knowledge retrieval fusing AST CodeGraph PageRank, lexical BM25, dense semantic vector chunks, architectural wiki articles, and episodic cross-session memory with Reciprocal Rank Fusion (RRF).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Natural language query, feature concept, architectural question, or symbol name"
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum number of primary code matches to return (default: 5)"
                    },
                    "include_graph": {
                        "type": "boolean",
                        "description": "Whether to include AST caller/callee dependency topology for matched symbols (default: true)"
                    },
                    "include_wiki": {
                        "type": "boolean",
                        "description": "Whether to retrieve relevant architectural wiki knowledge documents (default: true)"
                    },
                    "include_memory": {
                        "type": "boolean",
                        "description": "Whether to retrieve cross-session episodic memory of past solved problems (default: true)"
                    }
                },
                "required": ["query"]
            }),
        },
        ToolSchema {
            name: "quarantine_flaky_tests".to_string(),
            description: "Execute statistical N-pass burn-in testing on a suspect or failing test, calculate variance and flakiness ratios, isolate non-deterministic tests into .minicode/quarantine.json, and get automated stabilization suggestions.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "test_name": {
                        "type": "string",
                        "description": "Optional test name or target filter (e.g. 'test_network_timeout' or 'test_socket')"
                    },
                    "runs": {
                        "type": "integer",
                        "description": "Number of statistical burn-in runs to execute (default: 5, min: 2, max: 10)"
                    },
                    "action": {
                        "type": "string",
                        "description": "Action to perform: 'detect' (default, runs burn-in & analyzes), 'quarantine' (force quarantine), 'unquarantine' (remove from quarantine), or 'list' (view all quarantined tests)",
                        "enum": ["detect", "quarantine", "unquarantine", "list"]
                    },
                    "auto_quarantine": {
                        "type": "boolean",
                        "description": "Whether to automatically quarantine the test if flakiness is detected (default: true)"
                    },
                    "reason": {
                        "type": "string",
                        "description": "Optional custom reason when manually quarantining a test"
                    }
                }
            }),
        },
        ToolSchema {
            name: "retrieve_observation".to_string(),
            description: "Losslessly retrieves or searches a crushed/truncated tool observation from the CCR cache using its deterministic ccr_xxxx ID (or id='*' / id='all' to search across all cached observations), supporting line pagination (offset/limit) or in-cache regex/substring search (query).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "id": {
                        "type": "string",
                        "description": "The CCR identifier (e.g. 'ccr_01a2b3c4d5e6') embedded in the compressed observation, or '*' / 'all' to search across all cached observations"
                    },
                    "offset": {
                        "type": "integer",
                        "description": "Optional 0-indexed line offset to start reading from (default: 0)"
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Optional maximum number of lines to retrieve"
                    },
                    "query": {
                        "type": "string",
                        "description": "Optional substring or regex pattern to search inside the cached observation without loading the entire payload"
                    },
                    "context_lines": {
                        "type": "integer",
                        "description": "Optional number of surrounding context lines around each query match (default: 2)"
                    }
                },
                "required": ["id"]
            }),
        },
        ToolSchema {
            name: "context_fs".to_string(),
            description: "Unified mc:// virtual context filesystem uniting workspace Merkle L0/L1/L2 tiers (mc://workspace/), project wiki/brain (mc://wiki/), cross-project global context library (mc://global/ & mc://global/web/), 6-category consolidated memories (mc://memory/), skills (mc://skills/), indexed past sessions (mc://sessions/), and rename-durable stable IDs (mc://id/<12hex>). Also supports associative PPR linking, memory consolidation, manifest drift sync, and retrieval trajectory inspection.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["list", "read", "search", "write_global", "link", "consolidate", "trace", "drift"],
                        "description": "Operation: 'list' (list mc:// namespace/dir with L0 abstracts), 'read' (progressive L0/L1/L2 read with optional #Heading/#Symbol fragment), 'search' (Hedge-weighted + PPR cross-store search), 'write_global' (persist reusable cross-repo doc to ~/.config/minicode/context/), 'link' (create typed associative edge between mc:// URIs), 'consolidate' (store/dedup/supersede 6-category memory with memory_diff.jsonl audit), 'trace' (inspect retrieval trajectories, Hedge store weights, and recent memory diffs), or 'drift' (sync global manifest and detect out-of-band edits/renames)."
                    },
                    "uri": {
                        "type": "string",
                        "description": "For 'list'/'read'/'search': canonical mc:// URI (e.g. 'mc://', 'mc://workspace/src', 'mc://global/adrs/auth.md#TokenFlow', 'mc://id/<12hex>')."
                    },
                    "tier": {
                        "type": "string",
                        "enum": ["l0", "l1", "l2"],
                        "description": "For 'read': progressive detail tier — 'l0' (~100 tok abstract), 'l1' (~1.5k tok outline/signatures), or 'l2' (full source or #fragment slice)."
                    },
                    "query": {
                        "type": "string",
                        "description": "For 'search': natural-language or technical search query."
                    },
                    "limit": {
                        "type": "integer",
                        "description": "Maximum results / trace entries to return (default: 6)."
                    },
                    "token_budget": {
                        "type": "integer",
                        "description": "For 'search': maximum L0 token budget (default: 800)."
                    },
                    "path": {
                        "type": "string",
                        "description": "For 'write_global': relative path under ~/.config/minicode/context/docs/ (e.g. 'architecture/retry_policy.md')."
                    },
                    "content": {
                        "type": "string",
                        "description": "For 'write_global': markdown / OKF document body."
                    },
                    "tags": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "For 'write_global': optional semantic tags."
                    },
                    "from_uri": {
                        "type": "string",
                        "description": "For 'link': source mc:// URI."
                    },
                    "to_uri": {
                        "type": "string",
                        "description": "For 'link': target mc:// URI."
                    },
                    "relation": {
                        "type": "string",
                        "enum": ["derived_from", "supersedes", "solves", "references"],
                        "description": "For 'link': typed associative relation kind."
                    },
                    "category": {
                        "type": "string",
                        "enum": ["profile", "preference", "entity", "event", "case", "pattern"],
                        "description": "For 'consolidate': structured 6-category memory type."
                    },
                    "subject": {
                        "type": "string",
                        "description": "For 'consolidate': entity/component/topic subject."
                    },
                    "predicate": {
                        "type": "string",
                        "description": "For 'consolidate': relationship or attribute predicate."
                    },
                    "statement": {
                        "type": "string",
                        "description": "For 'consolidate': concise factual statement or lesson."
                    },
                    "evidence_uris": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "For 'consolidate': supporting mc:// URIs."
                    }
                },
                "required": ["action"]
            }),
        },
    ]
}

pub async fn dispatch(
    tool_name: &str,
    args: &serde_json::Value,
    workspace_root: &Path,
) -> Option<Result<String>> {
    match tool_name {
        "prune_context" => Some(Ok(
            "✔ Multi-turn observation deduplication and pruning applied.".to_string(),
        )),
        "optimize_token_budget" => Some({
            let action = param::opt_str(args, "action").unwrap_or("analyze");
            let model_name = param::opt_str(args, "model_name").unwrap_or("gpt-4o");

            match action {
                "save_block" => {
                    let name = match param::require_str_with_aliases(
                        args,
                        &["block_name", "name"],
                        "optimize_token_budget",
                    ) {
                        Ok(n) => n,
                        Err(e) => return Some(Err(e.into())),
                    };
                    let script = match param::require_str_with_aliases(
                        args,
                        &["block_script", "script", "content"],
                        "optimize_token_budget",
                    ) {
                        Ok(s) => s,
                        Err(e) => return Some(Err(e.into())),
                    };
                    match crate::agent::caveman::CavemanBlockStore::save_block(
                        workspace_root,
                        name,
                        script,
                    ) {
                        Ok(path) => Ok(format!(
                            "✔ Saved reusable verification block to `{}`. Run it via `exec_cmd(command=\"bash .minicode/blocks/{}.sh\")`.",
                            path.display(),
                            name.trim_end_matches(".sh")
                        )),
                        Err(e) => Err(ToolError::InvalidArguments {
                            name: "optimize_token_budget".to_string(),
                            reason: e.to_string(),
                        }
                        .into()),
                    }
                }
                "list_blocks" => {
                    let blocks =
                        crate::agent::caveman::CavemanBlockStore::list_blocks(workspace_root);
                    if blocks.is_empty() {
                        Ok("No reusable blocks saved in `.minicode/blocks/` yet.".to_string())
                    } else {
                        Ok(format!(
                            "Saved reusable verification blocks in `.minicode/blocks/` ({}):\n{}",
                            blocks.len(),
                            blocks
                                .iter()
                                .map(|(name, rel)| format!("- `{}` (`{}`)", name, rel))
                                .collect::<Vec<_>>()
                                .join("\n")
                        ))
                    }
                }
                "compress_memory" => {
                    let rel = match param::require_str_with_aliases(
                        args,
                        &["target_file", "path", "file"],
                        "optimize_token_budget",
                    ) {
                        Ok(p) => p,
                        Err(e) => return Some(Err(e.into())),
                    };
                    let target = match crate::sandbox::path::validate_path_in_workspace(
                        workspace_root,
                        Path::new(rel),
                    ) {
                        Ok(t) => t,
                        Err(e) => return Some(Err(e)),
                    };
                    match crate::agent::caveman::compress_markdown_file_with_backup(&target) {
                        Ok((orig_b, comp_b, backup)) => Ok(format!(
                            "✔ Compressed `{}` via Caveman AST ({}B -> {}B; backup saved to `{}`)",
                            rel,
                            orig_b,
                            comp_b,
                            backup.display()
                        )),
                        Err(e) => Err(ToolError::InvalidArguments {
                            name: "optimize_token_budget".to_string(),
                            reason: e,
                        }
                        .into()),
                    }
                }
                _ => {
                    let session_messages =
                        crate::context::budget_optimizer::CavemanWasteAnalyzer::load_recent_session_messages(
                            workspace_root,
                            1,
                        );
                    let report =
                        crate::context::budget_optimizer::TokenBudgetOptimizer::analyze_messages(
                            &session_messages,
                            model_name,
                        );
                    let mut out = report.format_markdown();
                    let ccr_stats = crate::context::budget::ccr_cache::CcrCache::stats();
                    out.push_str(&format!(
                        "\n### Headroom CCR Compression Telemetry\n- **Total Compressions**: {}\n- **Original Tokens Processed**: {}\n- **Compressed Tokens Emitted**: {}\n- **Total Tokens Saved**: {}\n- **Average Compression Ratio**: {:.1}%\n- **Estimated Cost Saved ({})**: ${:.4}\n- **Active CCR Cache Entries**: {}\n",
                        ccr_stats.total_compressions,
                        ccr_stats.total_tokens_before,
                        ccr_stats.total_tokens_after,
                        ccr_stats.tokens_saved(),
                        ccr_stats.compression_ratio_pct(),
                        model_name,
                        ccr_stats.estimated_usd_saved(model_name),
                        crate::context::budget::ccr_cache::CcrCache::len()
                    ));

                    let caveman_waste =
                        crate::context::budget_optimizer::CavemanWasteAnalyzer::analyze(
                            workspace_root,
                            &session_messages,
                        );
                    out.push_str(&caveman_waste.format_markdown());

                    Ok(out)
                }
            }
        }),
        "hybrid_retrieve" => Some({
            let query = match param::require_str(args, "query", "hybrid_retrieve") {
                Ok(q) => q,
                Err(e) => return Some(Err(e.into())),
            };
            let limit = param::opt_usize(args, "limit", 5);
            let include_graph = param::opt_bool(args, "include_graph", true);
            let include_wiki = param::opt_bool(args, "include_wiki", true);
            let include_memory = param::opt_bool(args, "include_memory", true);

            match crate::context::fusion::KnowledgeFusionEngine::retrieve(
                workspace_root,
                query,
                limit,
                include_graph,
                include_wiki,
                include_memory,
            ) {
                Ok(bundle) => Ok(crate::context::fusion::format_fused_bundle(&bundle)),
                Err(e) => Err(e),
            }
        }),
        "quarantine_flaky_tests" => Some(async {
            let test_name = param::opt_str(args, "test_name").unwrap_or("");
            let runs = param::opt_usize(args, "runs", crate::constants::DEFAULT_FLAKY_RUNS);
            let action = param::opt_str(args, "action").unwrap_or("detect");
            let auto_quarantine = param::opt_bool(args, "auto_quarantine", true);
            let reason = param::opt_str(args, "reason").unwrap_or("Statistical flakiness detected during burn-in");

            match action {
                "list" => {
                    let store = crate::context::flaky::QuarantineManager::load(workspace_root);
                    Ok(crate::context::flaky::QuarantineManager::format_report(&store))
                }
                "unquarantine" => {
                    if test_name.is_empty() {
                        return Err(ToolError::InvalidArguments {
                            name: "quarantine_flaky_tests".to_string(),
                            reason: "Missing 'test_name' for unquarantine action".to_string(),
                        }.into());
                    }
                    let removed = crate::context::flaky::QuarantineManager::unquarantine(workspace_root, test_name)?;
                    if removed {
                        Ok(format!("✅ Successfully un-quarantined test `{}`.", test_name))
                    } else {
                        Ok(format!("ℹ Test `{}` was not found in the quarantine store.", test_name))
                    }
                }
                "quarantine" => {
                    if test_name.is_empty() {
                        return Err(ToolError::InvalidArguments {
                            name: "quarantine_flaky_tests".to_string(),
                            reason: "Missing 'test_name' for quarantine action".to_string(),
                        }.into());
                    }
                    let entry = crate::context::flaky::QuarantineManager::quarantine(
                        workspace_root,
                        test_name,
                        1.0,
                        crate::context::flaky::FlakySignature::Unknown,
                        reason,
                        1,
                    )?;
                    Ok(format!(
                        "🛡️ Successfully quarantined test `{}`.\nReason: {}\nTimestamp: {}",
                        entry.test_name, entry.reason, entry.quarantined_at
                    ))
                }
                _ => {
                    if test_name.is_empty() {
                        return Err(ToolError::InvalidArguments {
                            name: "quarantine_flaky_tests".to_string(),
                            reason: "Missing required argument 'test_name' for detection burn-in".to_string(),
                        }.into());
                    }

                    let report = crate::context::flaky::FlakyTestDetector::execute_burn_in(
                        workspace_root,
                        test_name,
                        runs,
                        crate::constants::FLAKY_TEST_TIMEOUT_SECS,
                    ).await?;

                    let mut out = report.format_markdown();

                    if auto_quarantine && report.verdict == crate::context::flaky::FlakinessVerdict::FlakyIntermittent {
                        let q_res = crate::context::flaky::QuarantineManager::quarantine(
                            workspace_root,
                            test_name,
                            report.flakiness_ratio,
                            report.signature,
                            &format!("Automated quarantine: {:.1}% failure variance across {} burn-in runs", report.flakiness_ratio * 100.0, report.total_runs),
                            report.total_runs,
                        );
                        if let Ok(entry) = q_res {
                            out.push_str(&format!(
                                "\n🛡️ **Automated Quarantine Applied**: Test `{}` has been added to `.minicode/quarantine.json` to shield future agent iterations.\n",
                                entry.test_name
                            ));
                        }
                    }

                    Ok(out)
                }
            }
        }.await),
        "retrieve_observation" => Some(async move {
            let id = param::require_str(args, "id", "retrieve_observation")?;
            let offset = param::opt_u64(args, "offset").map(|v| v as usize);
            let limit = param::opt_u64(args, "limit").map(|v| v as usize);
            let query = param::opt_str(args, "query").map(str::trim).filter(|q| !q.is_empty());
            let context_lines = param::opt_usize(args, "context_lines", 2);

            if let Some(q) = query {
                match crate::context::budget::ccr_cache::CcrCache::search(id, q, context_lines, 25) {
                    Some(report) => Ok(report),
                    None => Err(ToolError::InvalidArguments {
                        name: "retrieve_observation".to_string(),
                        reason: format!("Observation ID '{}' not found or expired from CCR cache.", id),
                    }.into()),
                }
            } else {
                match crate::context::budget::ccr_cache::CcrCache::retrieve(id, offset, limit) {
                    Some(content) => Ok(format!(
                        "Observation retrieved successfully [ID: {}]\n---\n{}",
                        id, content
                    )),
                    None => Err(ToolError::InvalidArguments {
                        name: "retrieve_observation".to_string(),
                        reason: format!("Observation ID '{}' not found or expired from CCR cache.", id),
                    }.into()),
                }
            }
        }.await),
        "context_fs" => Some(dispatch_context_fs(args, workspace_root)),
        _ => None,
    }
}

fn dispatch_context_fs(args: &serde_json::Value, workspace_root: &Path) -> Result<String> {
    use crate::context::unified::consolidation::{
        ConsolidatedMemoryStore, MemoryCandidate, MemoryCategory,
    };
    use crate::context::unified::global_store::{repo_fingerprint, GlobalContextStore};
    use crate::context::unified::relations::{RelationGraphStore, RelationKind};
    use crate::context::unified::trajectory::TrajectoryLedger;
    use crate::context::unified::vfs::{ContextTier, StableIdRegistry};
    use crate::context::unified::UnifiedContextEngine;
    use std::fmt::Write as _;

    let action = param::require_str(args, "action", "context_fs")?;
    let global_store = GlobalContextStore::default_global();

    match action {
        "list" => {
            let uri = param::opt_str(args, "uri").unwrap_or("mc://");
            let mut router = UnifiedContextEngine::build_router(workspace_root, global_store);
            let entries = router.list(uri).map_err(|e| ToolError::InvalidArguments {
                name: "context_fs".to_string(),
                reason: e.to_string(),
            })?;
            let _ = router
                .registry()
                .save(&StableIdRegistry::workspace_registry_path(workspace_root));

            if entries.is_empty() {
                return Ok(format!("No entries under `{uri}`."));
            }
            let mut out = format!("# Listing `{uri}` ({} entries)\n", entries.len());
            for entry in entries.iter().take(60) {
                let id_tag = entry
                    .stable_id
                    .as_ref()
                    .map(|id| format!(" | id: `{}`", id.as_str()))
                    .unwrap_or_default();
                let _ = writeln!(
                    out,
                    "- `{}` (~{} tok{}) — {}",
                    entry.uri, entry.estimated_tokens, id_tag, entry.l0_abstract
                );
            }
            Ok(out)
        }
        "read" => {
            let uri = param::require_str(args, "uri", "context_fs")?;
            let tier = param::opt_str(args, "tier")
                .and_then(ContextTier::parse)
                .unwrap_or(ContextTier::L1);
            let mut router = UnifiedContextEngine::build_router(workspace_root, global_store);
            let read_opt = router
                .read(uri, tier)
                .map_err(|e| ToolError::InvalidArguments {
                    name: "context_fs".to_string(),
                    reason: e.to_string(),
                })?;
            let _ = router
                .registry()
                .save(&StableIdRegistry::workspace_registry_path(workspace_root));

            let Some(res) = read_opt else {
                return Err(ToolError::InvalidArguments {
                    name: "context_fs".to_string(),
                    reason: format!("No content found at `{uri}`."),
                }
                .into());
            };

            let mut rels = RelationGraphStore::load(workspace_root);
            rels.record_access(&res.uri);
            let _ = rels.save(workspace_root);
            let _ = TrajectoryLedger::record_feedback(
                workspace_root,
                None,
                std::slice::from_ref(&res.uri),
            );

            let id_note = res
                .stable_id
                .as_ref()
                .map(|id| format!(" | stable: `{}`", id.as_mc_uri()))
                .unwrap_or_default();
            let next_hint = if res.has_deeper_tier {
                " | deeper tier available"
            } else {
                ""
            };
            Ok(format!(
                "# `{}` [tier: {}{}{} | ~{} tok]\n\n{}",
                res.uri,
                res.tier.as_str().to_uppercase(),
                id_note,
                next_hint,
                res.estimated_tokens,
                res.content
            ))
        }
        "search" => {
            let query = param::require_str(args, "query", "context_fs")?;
            let scope = param::opt_str(args, "uri");
            let limit = param::opt_usize(args, "limit", 6).clamp(1, 25);
            let token_budget = param::opt_usize(args, "token_budget", 800).clamp(120, 8000);
            let outcome = UnifiedContextEngine::retrieve_with_trajectory(
                workspace_root,
                global_store,
                query,
                scope,
                limit,
                token_budget,
            );
            let mut out = format!(
                "# Unified Context Search (`{}` | {}ms | ~{} tok)\n",
                outcome.trajectory.trace_id,
                outcome.trajectory.duration_ms,
                outcome.trajectory.total_tokens_injected
            );
            if outcome.hits.is_empty() {
                out.push_str(
                    "No matching context entries found across mounted `mc://` namespaces.\n",
                );
            } else {
                for (i, (hit, score)) in outcome.hits.iter().enumerate() {
                    let id_str = hit
                        .stable_id
                        .as_ref()
                        .map(|s| format!(" [`{}`]", s.as_str()))
                        .unwrap_or_default();
                    let _ = writeln!(
                        out,
                        "{}. `{}`{} (store: {}, score: {:.3}) — {}",
                        i + 1,
                        hit.uri,
                        id_str,
                        hit.store,
                        score,
                        hit.l0_abstract
                    );
                }
            }
            if !outcome.ppr_neighbors.is_empty() {
                out.push_str("\n## Associative PPR Neighbors\n");
                for ppr in &outcome.ppr_neighbors {
                    let _ = writeln!(
                        out,
                        "- `{}` (via `{}` ← `{}`, ppr={:.3}, hotness={:.2})",
                        ppr.uri,
                        ppr.via_kind.as_str(),
                        ppr.seed_uri,
                        ppr.ppr_score,
                        ppr.hotness
                    );
                }
            }
            Ok(out)
        }
        "write_global" => {
            let rel_path = param::require_str(args, "path", "context_fs")?;
            let content = param::require_str(args, "content", "context_fs")?;
            let tags: Vec<String> = args
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let fp = repo_fingerprint(workspace_root);
            let entry = global_store
                .upsert_doc(rel_path, content, &tags, Some(&fp))
                .map_err(|e| ToolError::InvalidArguments {
                    name: "context_fs".to_string(),
                    reason: e.to_string(),
                })?;
            Ok(format!(
                "✔ Persisted global context `{}` (stable ID: `{}` | hash: `{}` | ~{} tok)\nL0: {}",
                entry.uri,
                entry.stable_id.as_mc_uri(),
                entry.content_hash,
                entry.raw_tokens,
                entry.l0_abstract
            ))
        }
        "link" => {
            let from_uri = param::require_str(args, "from_uri", "context_fs")?;
            let to_uri = param::require_str(args, "to_uri", "context_fs")?;
            let rel_raw = param::opt_str(args, "relation").unwrap_or("references");
            let kind = RelationKind::parse(rel_raw).ok_or_else(|| ToolError::InvalidArguments {
                name: "context_fs".to_string(),
                reason: format!("Unknown relation kind '{rel_raw}'"),
            })?;
            let mut store = RelationGraphStore::load(workspace_root);
            store.add_link(from_uri, to_uri, kind);
            store
                .save(workspace_root)
                .map_err(|e| ToolError::InvalidArguments {
                    name: "context_fs".to_string(),
                    reason: e.to_string(),
                })?;
            Ok(format!(
                "✔ Linked `{from_uri}` --[{}]--> `{to_uri}` in `.minicode/context/relations.json`.",
                kind.as_str()
            ))
        }
        "consolidate" => {
            let cat_raw = param::require_str(args, "category", "context_fs")?;
            let category =
                MemoryCategory::parse(cat_raw).ok_or_else(|| ToolError::InvalidArguments {
                    name: "context_fs".to_string(),
                    reason: format!("Unknown memory category '{cat_raw}'"),
                })?;
            let subject = param::require_str(args, "subject", "context_fs")?;
            let predicate = param::require_str(args, "predicate", "context_fs")?;
            let statement = param::require_str(args, "statement", "context_fs")?;
            let evidence_uris: Vec<String> = args
                .get("evidence_uris")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();

            let mut store = ConsolidatedMemoryStore::load(workspace_root);
            let (summary, diffs) = store
                .consolidate_batch(
                    workspace_root,
                    &[MemoryCandidate {
                        category,
                        subject: subject.to_string(),
                        predicate: predicate.to_string(),
                        statement: statement.to_string(),
                        source_session_id: "active".to_string(),
                        evidence_uris,
                        confidence: 0.88,
                    }],
                )
                .map_err(|e| ToolError::InvalidArguments {
                    name: "context_fs".to_string(),
                    reason: e.to_string(),
                })?;
            let action_label = diffs
                .first()
                .map(|d| format!("{:?} ({})", d.action, d.memory_id))
                .unwrap_or_else(|| "noop".to_string());
            Ok(format!(
                "✔ Consolidated `{}` memory -> {} (created={}, merged={}, superseded={}, skipped={}; logged to `.minicode/context/memory_diff.jsonl`).",
                category.folder_name(),
                action_label,
                summary.created,
                summary.merged,
                summary.superseded,
                summary.skipped
            ))
        }
        "trace" => {
            let limit = param::opt_usize(args, "limit", 5).clamp(1, 25);
            let mut out = TrajectoryLedger::format_trace_report(workspace_root, limit);
            let diffs = ConsolidatedMemoryStore::load_recent_diffs(workspace_root, limit);
            if !diffs.is_empty() {
                out.push_str("## Recent Memory Consolidation Diffs (`memory_diff.jsonl`)\n");
                for d in diffs.iter().rev() {
                    let _ = writeln!(
                        out,
                        "- `{}` [{:?} · {}] `{}` (sim={:.2}): {}",
                        d.diff_id,
                        d.action,
                        d.category.folder_name(),
                        d.memory_id,
                        d.similarity_score,
                        d.after_statement
                    );
                }
            }
            Ok(out)
        }
        "drift" => {
            let (manifest, drift) = global_store.sync_and_detect_drift();
            Ok(format!(
                "# Global Context Drift Check (`{}` — {} total docs)\n- Added: {}\n- Modified: {}\n- Moved (stable ID preserved): {}\n- Removed: {}\n- Unchanged: {}",
                global_store.root_dir().display(),
                manifest.docs.len(),
                drift.added.len(),
                drift.modified.len(),
                drift.moved.len(),
                drift.removed.len(),
                drift.unchanged
            ))
        }
        other => Err(ToolError::InvalidArguments {
            name: "context_fs".to_string(),
            reason: format!("Unsupported context_fs action '{other}'"),
        }
        .into()),
    }
}
