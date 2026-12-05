//! Subagent process orchestrator and agent-to-agent communication dispatcher.
//!
//! Manages the execution lifecycle of autonomous child `minicode` processes in isolated
//! Git worktrees, wires reactive A2A mailbox channels, and synthesizes structured reports.

use std::path::{Path, PathBuf};

use crate::agent::subagent::mailbox::AgentMailbox;
use crate::agent::subagent::message::{AgentMessage, MessageIntent};
use crate::agent::subagent::reducer::SubagentSynthesisReducer;
use crate::agent::subagent::types::{
    AgentId, SubagentConfig, SubagentRole, WorkerReportStatus, WorkspaceMode,
};
use crate::context::graph::CodeGraph;
use crate::error::ToolError;
use crate::sandbox::redact::SecretRedactor;
use crate::sandbox::worktree::GitWorktreeManager;

/// Closed-loop subagent context enrichment engine (`iterative-retrieval` in native Rust).
///
/// When a subagent synchronously returns `WorkerReportStatus::NeedsContext` with structured
/// `<missing_symbols>` or `<missing_files>` tags, this engine resolves the requested symbols
/// via `CodeGraph::symbol_to_file()` and safely reads bounded workspace excerpts so the
/// orchestrator can run 1 bounded follow-up refinement cycle autonomously.
pub struct IterativeRetrievalEngine;

impl IterativeRetrievalEngine {
    const MAX_EXCERPT_LINES: usize = 90;
    const MAX_ENRICHMENT_CHARS: usize = 6_000;

    /// Returns `true` when a synchronous subagent run explicitly requested more context.
    #[must_use]
    pub fn needs_follow_up(summary: &str, tokens_used: usize) -> bool {
        tokens_used > 0
            && WorkerReportStatus::parse_explicit(summary) == Some(WorkerReportStatus::NeedsContext)
    }

    /// Resolves requested missing symbols (via cached `CodeGraph`) and missing workspace files
    /// (with strict canonical path containment + secret redaction) into a bounded enrichment block.
    #[must_use]
    pub fn build_enrichment_block(
        workspace_root: &Path,
        missing_symbols: &[String],
        missing_files: &[String],
    ) -> Option<String> {
        if missing_symbols.is_empty() && missing_files.is_empty() {
            return None;
        }
        let ws_canon = std::fs::canonicalize(workspace_root).ok()?;
        let redactor = SecretRedactor::global();
        let mut sections = Vec::new();
        let mut total_chars = 0usize;

        // 1. Resolve explicit missing workspace files safely within workspace_root
        for rel in missing_files.iter().take(4) {
            let clean_rel = rel.trim().trim_start_matches("./");
            if clean_rel.is_empty() || clean_rel.starts_with('/') || clean_rel.contains("..") {
                continue;
            }
            let candidate = workspace_root.join(clean_rel);
            let Ok(canon) = std::fs::canonicalize(&candidate) else {
                continue;
            };
            if !canon.starts_with(&ws_canon) || !canon.is_file() {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&canon) else {
                continue;
            };
            let excerpt: String = content
                .lines()
                .take(Self::MAX_EXCERPT_LINES)
                .collect::<Vec<_>>()
                .join("\n");
            let redacted = redactor.redact(&excerpt);
            let block = format!(
                "### File `{clean_rel}` (first {} lines)\n```\n{redacted}\n```",
                Self::MAX_EXCERPT_LINES
            );
            if total_chars + block.len() > Self::MAX_ENRICHMENT_CHARS {
                break;
            }
            total_chars += block.len();
            sections.push(block);
        }

        // 2. Resolve missing symbols via cached CodeGraph AST index (`symbol_to_file`)
        if !missing_symbols.is_empty() && total_chars < Self::MAX_ENRICHMENT_CHARS {
            let mut graph = CodeGraph::new();
            if graph.load_cached(workspace_root) {
                let sym_map = graph.symbol_to_file();
                for sym_name in missing_symbols.iter().take(6) {
                    let Some(defs) = sym_map.get(sym_name) else {
                        continue;
                    };
                    for (file_path, def) in defs.iter().take(2) {
                        let full = if file_path.is_absolute() {
                            file_path.clone()
                        } else {
                            workspace_root.join(file_path)
                        };
                        let Ok(canon) = std::fs::canonicalize(&full) else {
                            continue;
                        };
                        if !canon.starts_with(&ws_canon) || !canon.is_file() {
                            continue;
                        }
                        let rel_disp = canon
                            .strip_prefix(&ws_canon)
                            .unwrap_or(&canon)
                            .display()
                            .to_string();
                        let Ok(content) = std::fs::read_to_string(&canon) else {
                            continue;
                        };
                        let start = def.line_number.saturating_sub(1);
                        let end = def
                            .end_line
                            .max(def.line_number)
                            .min(start + Self::MAX_EXCERPT_LINES);
                        let snippet: String = content
                            .lines()
                            .skip(start)
                            .take(end.saturating_sub(start).max(1))
                            .collect::<Vec<_>>()
                            .join("\n");
                        let redacted = redactor.redact(&snippet);
                        let block = format!(
                            "### Symbol `{}` ({} at `{}:{}-{}`)\n```\n{redacted}\n```",
                            def.name, def.kind, rel_disp, def.line_number, def.end_line
                        );
                        if total_chars + block.len() > Self::MAX_ENRICHMENT_CHARS {
                            break;
                        }
                        total_chars += block.len();
                        sections.push(block);
                    }
                }
            }
        }

        if sections.is_empty() {
            None
        } else {
            Some(format!(
                "<iterative_context_enrichment>\n{}\n</iterative_context_enrichment>",
                sections.join("\n\n")
            ))
        }
    }

    /// Builds the bounded follow-up refinement task prompt for a subagent that returned `NEEDS_CONTEXT`.
    #[must_use]
    pub fn build_follow_up_prompt(
        original_task: &str,
        prior_summary: &str,
        enrichment_block: &str,
    ) -> String {
        format!(
            "{original_task}\n\n\
             ## Prior Partial Findings\n{}\n\n\
             ## Resolved Missing Context (Closed-Loop Retrieval)\n{enrichment_block}\n\n\
             Complete the task now using the newly resolved context above and report your final status (`STATUS: DONE` or `STATUS: BLOCKED`).",
            crate::utils::strings::truncate_ellipsis(prior_summary.trim(), 1_600)
        )
    }
}

/// Orchestrator for spawning autonomous `minipub` subagents in-process and routing A2A messages.
pub struct SubagentOrchestrator;

impl SubagentOrchestrator {
    /// Spawns an autonomous subagent (`minipub`) with a specialized role in an isolated workspace or worktree.
    #[allow(dead_code)]
    pub async fn spawn_subagent(
        workspace_root: &Path,
        task: &str,
        role: SubagentRole,
        workspace_mode: WorkspaceMode,
        max_iterations: Option<usize>,
    ) -> Result<String, ToolError> {
        Self::spawn_subagent_with_options(
            workspace_root,
            task,
            role,
            workspace_mode,
            max_iterations,
            Vec::new(),
            Vec::new(),
        )
        .await
    }

    /// Spawns an autonomous `minipub` subagent with optional Boomerang todo items and file boundary leases.
    #[allow(clippy::too_many_arguments)]
    pub async fn spawn_subagent_with_options(
        workspace_root: &Path,
        task: &str,
        role: SubagentRole,
        workspace_mode: WorkspaceMode,
        max_iterations: Option<usize>,
        todos: Vec<String>,
        file_boundaries: Vec<String>,
    ) -> Result<String, ToolError> {
        let app_cfg = crate::config::Config::load_for_workspace(workspace_root);
        let config = SubagentConfig::for_role_with_minipub_config(role, &app_cfg.agent.minipub)
            .with_todos(todos)
            .with_file_boundaries(file_boundaries)
            .with_explicit_max_turns(max_iterations)
            .with_dynamic_scope(task);

        Self::spawn_subagent_with_config(workspace_root, task, role, workspace_mode, config).await
    }

    /// Spawns an autonomous `minipub` subagent with a pre-built `SubagentConfig` (preserving explicit
    /// `token_budget`, `inactivity_timeout_secs`, `max_turns`, `todos`, `file_boundaries`, and `load_skills`).
    pub async fn spawn_subagent_with_config(
        workspace_root: &Path,
        task: &str,
        role: SubagentRole,
        workspace_mode: WorkspaceMode,
        config: SubagentConfig,
    ) -> Result<String, ToolError> {
        let app_cfg = crate::config::Config::load_for_workspace(workspace_root);
        let explicit_isolate = match workspace_mode {
            WorkspaceMode::Worktree => Some(true),
            WorkspaceMode::Shared => Some(false),
            WorkspaceMode::Auto => match app_cfg
                .agent
                .minipub
                .worktree_isolation
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "always" | "worktree" | "true" => Some(true),
                "never" | "shared" | "false" => Some(false),
                _ => None,
            },
        };
        let should_isolate =
            role.should_isolate_worktree(task, &config.file_boundaries, explicit_isolate);

        let pool = crate::agent::subagent::get_global_subagent_pool(workspace_root);
        let provider = pool.get_or_create_provider().await;

        let detach_window = if !crate::agent::subagent::is_inside_minipub()
            && crate::dev::registry::get_global_dev_registry().is_async_idle_wakeup_enabled()
        {
            Some(std::time::Duration::from_millis(3_000))
        } else {
            None
        };
        let mut res = pool
            .run_subagent_with_detach_window(
                role,
                task,
                Some(config.clone()),
                provider.clone(),
                should_isolate,
                detach_window,
            )
            .await
            .map_err(|e| ToolError::ExecutionFailed(e.to_string()))?;

        // Closed-loop iterative context refinement (bounded to 1 follow-up cycle):
        // If the worker synchronously reported `NEEDS_CONTEXT`, resolve requested symbols/files
        // from CodeGraph + workspace and re-dispatch with enriched context.
        if IterativeRetrievalEngine::needs_follow_up(&res.final_summary, res.tokens_used) {
            let (missing_syms, missing_files) =
                SubagentSynthesisReducer::extract_missing_context(&res.final_summary);
            if let Some(enrichment) = IterativeRetrievalEngine::build_enrichment_block(
                workspace_root,
                &missing_syms,
                &missing_files,
            ) {
                tracing::info!(
                    subagent_id = %res.id,
                    missing_symbols = missing_syms.len(),
                    missing_files = missing_files.len(),
                    "Iterative retrieval resolved missing context; running bounded follow-up cycle"
                );
                let follow_up_prompt = IterativeRetrievalEngine::build_follow_up_prompt(
                    task,
                    &res.final_summary,
                    &enrichment,
                );
                let prev_tokens = res.tokens_used;
                let prev_turns = res.turns_executed;
                if let Ok(refined) = pool
                    .run_subagent_with_detach_window(
                        role,
                        &follow_up_prompt,
                        Some(config),
                        provider,
                        should_isolate,
                        None,
                    )
                    .await
                {
                    res = refined;
                    res.tokens_used = res.tokens_used.saturating_add(prev_tokens);
                    res.turns_executed = res.turns_executed.saturating_add(prev_turns);
                }
            }
        }

        // Initialize child agent mailbox and record task init + completion for A2A auditability
        let agent_id = AgentId(res.id.clone());
        let child_agent_dir = workspace_root
            .join(".minicode")
            .join("agents")
            .join(&agent_id.0);
        if let Ok(child_mailbox) = AgentMailbox::new(agent_id.clone(), &child_agent_dir) {
            let init_msg = AgentMessage::new(
                AgentId::parent(),
                agent_id.clone(),
                MessageIntent::TaskInit,
                task,
            );
            let _ = child_mailbox.post(init_msg);
        }

        if !res.success {
            return Err(ToolError::ExecutionFailed(format!(
                "MiniPub `{}` failed: {}",
                res.id, res.final_summary
            )));
        }

        // Capture worktree diff if worktree exists on disk
        let worktree_opt =
            GitWorktreeManager::locate_worktree(workspace_root, &agent_id).map(|path| {
                let branch = GitWorktreeManager::resolve_branch_for(workspace_root, &agent_id);
                crate::sandbox::WorktreeHandle {
                    worktree_path: path,
                    branch_name: branch,
                    agent_id: agent_id.clone(),
                    repo_root: workspace_root.to_path_buf(),
                }
            });

        let diff = if let Some(ref handle) = worktree_opt {
            GitWorktreeManager::capture_diff(handle).unwrap_or_default()
        } else {
            String::new()
        };

        let mut report = format!(
            "✔ MiniPub Subagent `[ID: {} | Role: {}]` completed task successfully!\n• Tokens Used: {}\n• Turns Executed: {}\n• Files Modified: {}\n",
            res.id,
            role.badge(),
            res.tokens_used,
            res.turns_executed,
            if res.files_modified.is_empty() {
                "None (Read-Only)".to_string()
            } else {
                res.files_modified.join(", ")
            },
        );

        if let Some(ref handle) = worktree_opt {
            report.push_str(&format!(
                "\n• Worktree Retained: `{}` (branch `{}` — ready for `merge_subagent_worktree`)\n",
                handle.worktree_path.display(),
                handle.branch_name
            ));
        }

        if !diff.is_empty() {
            report.push_str(&format!("\n### Worktree Diff\n```diff\n{}\n```\n", diff));
        }

        report.push_str(&format!(
            "\n### Summary & Findings\n{}",
            res.final_summary.trim()
        ));

        Ok(report)
    }

    /// Sends a typed message to a target agent's durable mailbox.
    pub fn send_message(
        workspace_root: &Path,
        sender: &AgentId,
        recipient: &AgentId,
        message: &str,
        intent: Option<MessageIntent>,
    ) -> Result<String, ToolError> {
        // 1. Resolve recipient agent directory
        let agent_dir: PathBuf = if recipient.is_parent() {
            workspace_root
                .join(".minicode")
                .join("agents")
                .join("parent")
        } else {
            workspace_root
                .join(".minicode")
                .join("agents")
                .join(&recipient.0)
        };

        // 2. Create or load AgentMailbox
        let mailbox = AgentMailbox::new(recipient.clone(), &agent_dir).map_err(|e| {
            ToolError::ExecutionFailed(format!(
                "Failed to open mailbox for agent `{}`: {}",
                recipient, e
            ))
        })?;

        // 3. Construct AgentMessage with unique UUID, sender, recipient, intent, and timestamp
        let msg = AgentMessage::new(
            sender.clone(),
            recipient.clone(),
            intent.unwrap_or(MessageIntent::StatusUpdate),
            message,
        );

        // 4. Call mailbox.post(msg)
        mailbox.post(msg).map_err(|e| {
            ToolError::ExecutionFailed(format!(
                "Failed to deliver message to agent `{}` mailbox: {}",
                recipient, e
            ))
        })?;

        // 5. Return confirmation string
        Ok(format!(
            "✔ Message delivered to agent `{}` mailbox.",
            recipient
        ))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn test_spawn_subagent_schema_valid() {
        let schemas = crate::tools::ToolRegistry::get_tool_schemas();
        let delegate_schema = schemas.iter().find(|s| s.name == "delegate_task");
        assert!(
            delegate_schema.is_some(),
            "delegate_task schema must be registered"
        );
        assert_eq!(
            crate::tools::meta::canonical_name("spawn_subagent"),
            "delegate_task",
            "spawn_subagent must resolve to delegate_task as an alias"
        );
        let schema = delegate_schema.unwrap();
        let props = schema
            .parameters
            .get("properties")
            .expect("properties object must exist");
        assert!(props.get("task").is_some(), "task property required");
        assert!(props.get("role").is_some(), "role property required");
        assert!(
            props.get("workspace_mode").is_some(),
            "workspace_mode property required"
        );
    }

    #[test]
    fn test_total_tool_count_matches() {
        let schemas = crate::tools::ToolRegistry::get_tool_schemas();
        assert_eq!(
            schemas.len(),
            crate::constants::TOTAL_TOOL_COUNT,
            "Tool registry schemas length must equal TOTAL_TOOL_COUNT"
        );
    }

    #[test]
    fn test_send_message_routes_to_mailbox() {
        let temp_dir = tempfile::tempdir().expect("tempdir creation");
        let sender = AgentId::parent();
        let recipient = AgentId::new_subagent("coder");
        let msg_text = "Implement SubagentOrchestrator in orchestrator.rs";

        let result = SubagentOrchestrator::send_message(
            temp_dir.path(),
            &sender,
            &recipient,
            msg_text,
            Some(MessageIntent::TaskInit),
        );

        assert!(result.is_ok(), "send_message should succeed");
        let confirm = result.unwrap();
        assert_eq!(
            confirm,
            format!("✔ Message delivered to agent `{}` mailbox.", recipient)
        );

        let mailbox_file = temp_dir
            .path()
            .join(".minicode")
            .join("agents")
            .join(&recipient.0)
            .join("mailbox.jsonl");
        assert!(
            mailbox_file.exists(),
            "mailbox.jsonl must exist at {:?}",
            mailbox_file
        );

        let mailbox =
            AgentMailbox::new(recipient.clone(), &mailbox_file.parent().unwrap()).unwrap();
        let unread = mailbox.drain_unread().expect("drain unread messages");
        assert_eq!(unread.len(), 1);
        assert_eq!(unread[0].sender, sender);
        assert_eq!(unread[0].recipient, recipient);
        assert_eq!(unread[0].intent, MessageIntent::TaskInit);
        assert_eq!(unread[0].content, msg_text);
    }

    #[test]
    fn test_send_message_parent_recipient() {
        let temp_dir = tempfile::tempdir().expect("tempdir creation");
        let sender = AgentId::new_subagent("tester");
        let recipient = AgentId::parent();
        let msg_text = "All 42 unit tests passed cleanly";

        let result = SubagentOrchestrator::send_message(
            temp_dir.path(),
            &sender,
            &recipient,
            msg_text,
            Some(MessageIntent::TaskComplete),
        );

        assert!(result.is_ok(), "send_message to parent should succeed");
        let mailbox_file = temp_dir
            .path()
            .join(".minicode")
            .join("agents")
            .join("parent")
            .join("mailbox.jsonl");
        assert!(mailbox_file.exists(), "parent mailbox.jsonl must exist");

        let mailbox =
            AgentMailbox::new(recipient.clone(), &mailbox_file.parent().unwrap()).unwrap();
        let unread = mailbox.drain_unread().expect("drain unread messages");
        assert_eq!(unread.len(), 1);
        assert_eq!(unread[0].sender, sender);
        assert_eq!(unread[0].recipient, recipient);
        assert_eq!(unread[0].intent, MessageIntent::TaskComplete);
        assert_eq!(unread[0].content, msg_text);
    }

    #[test]
    fn test_iterative_retrieval_extracts_tags_blocks_traversal_and_enriches_files() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let src_dir = temp_dir.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(
            src_dir.join("auth.rs"),
            "pub fn verify_session(id: &str) -> bool {\n    !id.is_empty()\n}\n",
        )
        .unwrap();

        let worker_summary = "STATUS: NEEDS_CONTEXT\n\
            <missing_symbols>verify_session, MissingSym</missing_symbols>\n\
            <missing_files>src/auth.rs, ../../etc/passwd</missing_files>";

        assert!(IterativeRetrievalEngine::needs_follow_up(
            worker_summary,
            512
        ));
        assert!(!IterativeRetrievalEngine::needs_follow_up(
            worker_summary,
            0
        ));

        let (syms, files) = SubagentSynthesisReducer::extract_missing_context(worker_summary);
        assert_eq!(syms, vec!["verify_session", "MissingSym"]);
        assert_eq!(files, vec!["src/auth.rs", "../../etc/passwd"]);

        let enrichment =
            IterativeRetrievalEngine::build_enrichment_block(temp_dir.path(), &syms, &files)
                .expect("should resolve src/auth.rs");
        assert!(enrichment.contains("pub fn verify_session"));
        assert!(
            !enrichment.contains("passwd"),
            "Path traversal outside workspace_root must be rejected"
        );
    }
}
