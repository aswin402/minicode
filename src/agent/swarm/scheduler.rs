//! Dependency-aware DAG Scheduler & Swarm Execution Runtime.
//!
//! Executes swarm tasks in topological waves with concurrency bounding,
//! isolated git worktrees, artifact passing, live process telemetry, and reactive unblocking.

use futures::FutureExt;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{Mutex, Semaphore};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

use crate::agent::subagent::types::{AgentId, SubagentConfig, SubagentRole};
use crate::agent::subagent::worker::SubagentWorker;
use crate::agent::swarm::arbitrator::SwarmArbitrator;
use crate::agent::swarm::integration::{
    delete_branch_ref, remove_worktree_path, IntegrationBranch,
};
use crate::agent::swarm::models::{
    SwarmError, SwarmExecutionState, SwarmPlan, SwarmTaskOutcome, SwarmTaskSpec, SwarmTaskStatus,
};
use crate::agent::swarm::report::SwarmReporter;
use crate::sandbox::arbitration::MergeArbitrator;
use crate::sandbox::worktree::GitWorktreeManager;

/// Configuration options for executing a swarm run.
#[derive(Debug, Clone)]
pub struct SwarmRunOptions {
    pub max_workers: usize,
    pub auto_merge: bool,
    #[allow(dead_code)]
    pub json_stream: bool,
    pub model: Option<String>,
    pub provider: Option<String>,
}

impl Default for SwarmRunOptions {
    fn default() -> Self {
        Self {
            max_workers: 4,
            auto_merge: true,
            json_stream: false,
            model: None,
            provider: None,
        }
    }
}

/// Concurrency scheduler and executor for Swarm DAG plans.
pub struct SwarmScheduler;

impl SwarmScheduler {
    /// Executes an entire SwarmPlan DAG, returning the final execution state and report path.
    pub async fn execute_plan(
        workspace_root: &Path,
        plan: SwarmPlan,
        options: SwarmRunOptions,
        cancel_token: CancellationToken,
    ) -> Result<(SwarmExecutionState, PathBuf), SwarmError> {
        // 1. Validate DAG integrity
        plan.validate()?;

        let start_time = Instant::now();
        let swarm_dir = workspace_root
            .join(".minicode")
            .join("swarms")
            .join(&plan.id);
        fs::create_dir_all(&swarm_dir)?;

        // Initialize SwarmMessageBus
        let _bus = crate::agent::swarm::bus::SwarmMessageBus::new(&swarm_dir)?;

        let artifacts_root = swarm_dir.join("artifacts");
        fs::create_dir_all(&artifacts_root)?;

        // Save plan to disk
        let plan_json = serde_json::to_string_pretty(&plan)?;
        fs::write(swarm_dir.join("plan.json"), plan_json)?;

        let concurrency = options.max_workers.clamp(1, 16);
        let semaphore = Arc::new(Semaphore::new(concurrency));
        let state = Arc::new(Mutex::new(SwarmExecutionState::new(&plan)));
        let run_options = Arc::new(options.clone());
        let app_cfg = Arc::new(crate::config::Config::load_for_workspace(workspace_root));

        // Integration branch: every worker branches from it and every completed task is merged
        // into it, so dependent waves build on upstream code. Fails fast outside a git repo.
        let integration = {
            let ws = workspace_root.to_path_buf();
            let sid = plan.id.clone();
            tokio::task::spawn_blocking(move || IntegrationBranch::create(&ws, &sid))
                .await
                .map_err(|e| {
                    SwarmError::WorkspaceNotReady(format!("integration setup task failed: {}", e))
                })??
        };
        let integration = Arc::new(integration);
        state.lock().await.integration_branch = Some(integration.branch.clone());

        // Register parent swarm orchestrator into MiniDevRegistry
        let dev_registry = crate::dev::registry::get_global_dev_registry();
        let swarm_dev_id = crate::dev::models::DevProcessId::from(format!("swarm-{}", plan.id));
        let cancel_hook_token = cancel_token.clone();
        let parent_handle = dev_registry
            .register_swarm_process(
                swarm_dev_id,
                format!("Swarm DAG: {}", plan.title),
                format!("minicode swarm run --auto-merge {}", plan.title),
                workspace_root.to_path_buf(),
                std::process::id(),
                std::process::id(),
                Some(Arc::new(move || {
                    cancel_hook_token.cancel();
                })),
            )
            .await;

        info!(
            swarm_id = %plan.id,
            tasks = plan.tasks.len(),
            concurrency = concurrency,
            "Starting dependency-aware Swarm DAG execution"
        );

        let mut join_set = tokio::task::JoinSet::new();

        // Execution loop: continuously dispatch newly ready tasks until all complete or are blocked
        loop {
            if cancel_token.is_cancelled() {
                warn!(swarm_id = %plan.id, "Swarm execution cancelled by user");
                parent_handle
                    .update_status(crate::dev::models::DevProcessStatus::Killed)
                    .await;
                let mut st = state.lock().await;
                for status in st.task_statuses.values_mut() {
                    if *status == SwarmTaskStatus::Pending || *status == SwarmTaskStatus::Ready {
                        *status = SwarmTaskStatus::Cancelled;
                    }
                }
                break;
            }

            // Find all tasks that are currently Ready to be scheduled
            let ready_tasks: Vec<SwarmTaskSpec> = {
                let mut st = state.lock().await;
                let ready_ids: Vec<String> = st
                    .task_statuses
                    .iter()
                    .filter(|(_, &status)| status == SwarmTaskStatus::Ready)
                    .map(|(id, _)| id.clone())
                    .collect();

                for id in &ready_ids {
                    st.task_statuses
                        .insert(id.clone(), SwarmTaskStatus::Running);
                }

                ready_ids
                    .into_iter()
                    .filter_map(|id| plan.get_task(&id).cloned())
                    .collect()
            };

            let ready_ids_list = ready_tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>();

            // Spawn ready tasks into JoinSet
            for task in ready_tasks {
                let ws_root = workspace_root.to_path_buf();
                let art_root = artifacts_root.clone();
                let sw_dir = swarm_dir.clone();
                let sem = Arc::clone(&semaphore);
                let token = cancel_token.clone();
                let plan_ref = plan.clone();
                let opts = Arc::clone(&run_options);
                let cfg_ref = Arc::clone(&app_cfg);
                let wave_peers = ready_ids_list.clone();
                let parent_ref = Arc::clone(&parent_handle);
                let integ_ref = Arc::clone(&integration);
                let task_for_panic = task.clone();

                join_set.spawn(async move {
                    let fut = Self::run_worker_task(
                        &ws_root,
                        &sw_dir,
                        &art_root,
                        &plan_ref,
                        task,
                        &wave_peers,
                        &integ_ref.branch,
                        sem,
                        token,
                        opts,
                        cfg_ref,
                        Some(parent_ref),
                    );
                    // A panicking worker must still yield a terminal outcome for its task id,
                    // otherwise the scheduler would wait on a task that never finishes.
                    match std::panic::AssertUnwindSafe(fut).catch_unwind().await {
                        Ok(outcome) => outcome,
                        Err(_) => {
                            error!(task_id = %task_for_panic.id, "Swarm worker panicked");
                            Self::failed_outcome(&task_for_panic, 0, "worker panicked".to_string())
                        }
                    }
                });
            }

            // Nothing running and nothing newly dispatched: either everything is terminal, or the
            // remaining tasks can never become ready. Mark any leftovers Blocked and stop.
            if join_set.is_empty() {
                let mut st = state.lock().await;
                if !st.is_complete() {
                    warn!(swarm_id = %plan.id, "Swarm scheduler stalled; blocking remaining tasks");
                    for status in st.task_statuses.values_mut() {
                        if !status.is_terminal() {
                            *status = SwarmTaskStatus::Blocked;
                        }
                    }
                }
                break;
            }

            // Await next worker completion
            if let Some(join_res) = join_set.join_next().await {
                match join_res {
                    Ok(mut outcome) => {
                        // Integrate completed work immediately so dependents branch from it.
                        if outcome.status == SwarmTaskStatus::Completed {
                            if let Some(branch) = outcome.branch_name.clone() {
                                let integ = Arc::clone(&integration);
                                let msg =
                                    format!("feat(swarm): integrate task `{}`", outcome.task_id);
                                let merge_res = tokio::task::spawn_blocking(move || {
                                    integ.merge_task_branch(&branch, &msg)
                                })
                                .await
                                .unwrap_or_else(|e| {
                                    Err(format!("integration merge task failed: {}", e))
                                });
                                if let Err(reason) = merge_res {
                                    warn!(task_id = %outcome.task_id, %reason, "Task could not be integrated");
                                    outcome.status = SwarmTaskStatus::Failed;
                                    outcome.error = Some(reason);
                                }
                            }
                        }

                        info!(
                            task_id = %outcome.task_id,
                            status = %outcome.status.badge(),
                            duration_ms = outcome.duration_ms,
                            "Swarm worker task finished"
                        );

                        let mut st = state.lock().await;
                        st.task_statuses
                            .insert(outcome.task_id.clone(), outcome.status);
                        st.total_tokens += outcome.tokens_used;
                        st.outcomes.insert(outcome.task_id.clone(), outcome);

                        // Evaluate and unblock newly ready downstream tasks
                        let newly_ready = st.evaluate_ready_tasks(&plan);
                        if !newly_ready.is_empty() {
                            info!(
                                newly_ready = ?newly_ready,
                                "Dependencies satisfied; unblocked downstream swarm tasks"
                            );
                        }
                    }
                    Err(join_err) => {
                        error!(error = %join_err, "Swarm worker task panicked or failed to join");
                    }
                }
            }
        }

        // Finalize state
        let total_duration = start_time.elapsed().as_millis() as u64;
        let mut final_state = {
            let mut st = state.lock().await;
            st.end_time = Some(chrono::Utc::now().to_rfc3339());
            st.total_duration_ms = Some(total_duration);
            st.is_running = false;
            st.clone()
        };

        // Final merge of the integration branch into the user's branch (if requested)
        let merge_summary = if options.auto_merge {
            let ws = workspace_root.to_path_buf();
            let plan_c = plan.clone();
            let integ = Arc::clone(&integration);
            let mut st = final_state.clone();
            match tokio::task::spawn_blocking(move || {
                let res = SwarmArbitrator::merge_integration(&ws, &plan_c, &mut st, &integ);
                (res, st)
            })
            .await
            {
                Ok((res, st)) => {
                    final_state = st;
                    match res {
                        Ok(summary) => Some(summary),
                        Err(e) => {
                            warn!(error = %e, "Swarm merge arbitration failed");
                            Some(format!("Merge Arbitration Error: {}", e))
                        }
                    }
                }
                Err(e) => Some(format!("Merge Arbitration Error: {}", e)),
            }
        } else {
            Some(format!(
                "Auto-merge disabled: completed work is on integration branch `{}` for review.\n",
                integration.branch
            ))
        };

        // Remove only this swarm's worktrees. Branches of integrated tasks (and the integration
        // branch) are deleted only after a successful final merge; failed task branches are kept.
        {
            let ws = workspace_root.to_path_buf();
            let integ = Arc::clone(&integration);
            let merged = final_state.auto_merged;
            let worker_refs: Vec<(Option<PathBuf>, Option<String>, bool)> = final_state
                .outcomes
                .values()
                .map(|o| {
                    (
                        o.worktree_path.clone(),
                        o.branch_name.clone(),
                        o.status == SwarmTaskStatus::Completed,
                    )
                })
                .collect();
            let _ = tokio::task::spawn_blocking(move || {
                for (path, branch, completed) in worker_refs {
                    if let Some(p) = path.filter(|p| p != &ws) {
                        remove_worktree_path(&ws, &p);
                    }
                    if merged && completed {
                        if let Some(b) = branch {
                            delete_branch_ref(&ws, &b);
                        }
                    }
                }
                integ.cleanup(merged);
            })
            .await;
        }

        // Save state and executive report
        let state_json = serde_json::to_string_pretty(&final_state)?;
        fs::write(swarm_dir.join("state.json"), state_json)?;

        let report_path = SwarmReporter::save_report(
            workspace_root,
            &plan,
            &final_state,
            merge_summary.as_deref(),
        )?;

        parent_handle
            .update_status(crate::dev::models::DevProcessStatus::Stopped)
            .await;

        info!(
            swarm_id = %plan.id,
            total_duration_ms = total_duration,
            report = ?report_path,
            "Swarm execution completed"
        );

        Ok((final_state, report_path))
    }

    /// Executes an individual worker task inside an isolated Git worktree.
    #[allow(clippy::too_many_arguments)]
    async fn run_worker_task(
        workspace_root: &Path,
        swarm_dir: &Path,
        artifacts_root: &Path,
        plan: &SwarmPlan,
        task: SwarmTaskSpec,
        active_wave_peers: &[String],
        base_ref: &str,
        semaphore: Arc<Semaphore>,
        cancel_token: CancellationToken,
        options: Arc<SwarmRunOptions>,
        app_cfg: Arc<crate::config::Config>,
        parent_handle: Option<Arc<crate::dev::process::DevProcessHandle>>,
    ) -> SwarmTaskOutcome {
        let task_start = Instant::now();

        // 1. Acquire concurrency permit
        let _permit = tokio::select! {
            _ = cancel_token.cancelled() => {
                return Self::cancelled_outcome(&task);
            }
            permit_res = semaphore.acquire() => {
                match permit_res {
                    Ok(p) => p,
                    Err(_) => {
                        return Self::failed_outcome(&task, 0, "Concurrency semaphore closed".to_string());
                    }
                }
            }
        };

        if cancel_token.is_cancelled() {
            return Self::cancelled_outcome(&task);
        }

        // 2. Setup isolated worktree branched from the swarm integration branch.
        // No shared-workspace fallback: peers run concurrently, so writing into the user's
        // workspace would race with them.
        let agent_id = AgentId::new_subagent(&task.id);
        let wt_res = {
            let ws = workspace_root.to_path_buf();
            let aid = agent_id.clone();
            let base = base_ref.to_string();
            tokio::task::spawn_blocking(move || {
                GitWorktreeManager::create_worktree_from(&ws, &aid, &base)
            })
            .await
            .unwrap_or_else(|e| Err(std::io::Error::other(e.to_string())))
        };
        let worktree_handle = match wt_res {
            Ok(handle) => handle,
            Err(e) => {
                warn!(task_id = %task.id, error = %e, "Failed to create Git worktree for swarm worker");
                return Self::failed_outcome(
                    &task,
                    task_start.elapsed().as_millis() as u64,
                    format!("could not create isolated worktree: {}", e),
                );
            }
        };
        let target_dir = worktree_handle.worktree_path.clone();
        let active_branch = Some(worktree_handle.branch_name.clone());

        // 3. Collect upstream dependency artifacts to inject into worker prompt
        let mut upstream_artifact_context = String::new();
        for dep_id in &task.dependencies {
            let dep_art_dir = artifacts_root.join(dep_id);
            if dep_art_dir.exists() {
                if let Ok(entries) = fs::read_dir(&dep_art_dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() {
                            if let Ok(content) = fs::read_to_string(&path) {
                                let filename =
                                    path.file_name().unwrap_or_default().to_string_lossy();
                                upstream_artifact_context.push_str(&format!(
                                    "\n<upstream_artifact source_task=\"{}\" file=\"{}\">\n{}\n</upstream_artifact>\n",
                                    dep_id, filename, content
                                ));
                            }
                        }
                    }
                }
            }
        }

        let peers_str = Self::compute_active_peers(active_wave_peers, &task.id);

        // 4. Construct enriched worker prompt
        let mut enriched_prompt = task.prompt.clone();
        if !task.instructions.is_empty() {
            enriched_prompt = format!(
                "Role Instructions ({}):\n{}\n\nTask:\n{}",
                task.role_title, task.instructions, enriched_prompt
            );
        }
        if !upstream_artifact_context.is_empty() {
            enriched_prompt.push_str("\n\n### UPSTREAM DEPENDENCY ARTIFACTS:\n");
            enriched_prompt.push_str(&upstream_artifact_context);
        }
        if !task.file_boundaries.is_empty() {
            enriched_prompt.push_str(&format!(
                "\n\nConstraint: Restrict all edits strictly within these paths: `{}`",
                task.file_boundaries.join("`, `")
            ));
        }
        if !peers_str.is_empty() {
            enriched_prompt.push_str(&format!(
                "\n\n### SWARM PEER COORDINATION:\nYou are worker `{}` running in swarm `{}`.\nConcurrent peers active in this wave: `{}`.\nTo coordinate interfaces, types, or dependencies with peers, call the `send_worker_message` tool (`publish_contract`, `query_interface`, `coordination_note`). When you call `send_worker_message`, your message is placed onto the durable swarm bus and automatically delivered to peers at turn start.\n",
                task.id, plan.id, peers_str
            ));
        }
        enriched_prompt.push_str(
            "\n\nConstraint: Do NOT modify shared project documentation, task trackers, or scaffolding manifests (e.g. minikit.json, AGENTS.md, minikit_docs/). Confine all changes strictly to your assigned code and test files to guarantee clean mergeability.",
        );

        let role = SubagentRole::from_str_loose(&task.role_title);
        let mut config = SubagentConfig::for_role_with_minipub_config(role, &app_cfg.agent.minipub)
            .with_file_boundaries(task.file_boundaries.clone())
            .with_todos(task.expected_artifacts.clone());
        if !task.load_skills.is_empty() {
            config.load_skills = task.load_skills.clone();
        }

        if let Some(ref m) = options.model {
            config.model = Some(m.clone());
        }
        if let Some(max_iter) = task.max_iterations {
            config.max_turns = max_iter.max(1);
        }

        let pid_val = std::process::id();
        // Register in MiniDevRegistry so it appears in F7 /tasks and Activity Drawer
        let dev_registry = crate::dev::registry::get_global_dev_registry();
        let dev_id = crate::dev::models::DevProcessId::from(format!("swarm-worker-{}", task.id));
        let worker_label = format!("Swarm ({}) - {}", task.role_title, task.title);
        let token_cancel_hook = cancel_token.clone();

        let dev_handle = dev_registry
            .register_swarm_process(
                dev_id,
                worker_label,
                format!("minipub:swarm:{} ({})", task.id, role.badge()),
                target_dir.clone(),
                pid_val,
                pid_val,
                Some(Arc::new(move || {
                    token_cancel_hook.cancel();
                })),
            )
            .await;

        let pool = crate::agent::subagent::get_global_subagent_pool(workspace_root);
        let provider: Arc<dyn crate::agent::providers::Provider> =
            if let Some(ref prov_name) = options.provider {
                let api_key_res = app_cfg.get_api_key(prov_name);
                let custom_url = app_cfg.get_provider_base_url(prov_name);
                let (prov, _) = crate::agent::providers::create_provider_or_fallback(
                    prov_name,
                    api_key_res,
                    custom_url.as_deref(),
                );
                Arc::from(prov)
            } else {
                pool.get_or_create_provider().await
            };

        let worker = SubagentWorker::new(task.id.clone(), enriched_prompt, config, &target_dir)
            .with_swarm_context(plan.id.clone(), task.id.clone(), swarm_dir.to_path_buf());
        {
            let mut info_lock = worker.info.write().await;
            info_lock.isolate_worktree = true;
        }
        pool.register_worker_handle(
            task.id.clone(),
            Arc::clone(&worker.info),
            Arc::clone(&worker.cancel_flag),
        )
        .await;

        let exec_res = tokio::select! {
            _ = cancel_token.cancelled() => {
                worker.cancel_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                dev_handle
                    .update_status(crate::dev::models::DevProcessStatus::Killed)
                    .await;
                let handle = worktree_handle.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    GitWorktreeManager::remove_worktree(&handle)
                })
                .await;
                pool.notify_completion();
                return Self::cancelled_outcome(&task);
            }
            res = worker.run(provider) => res,
        };
        pool.notify_completion();

        let duration_ms = task_start.elapsed().as_millis() as u64;
        let (worker_success, tokens_used, full_output, worker_files_modified) = match exec_res {
            Ok(sub_res) => {
                if let Some(ref parent) = parent_handle {
                    parent
                        .append_log(format!(
                            "[{}] Completed (tokens: {}): {}",
                            task.id, sub_res.tokens_used, sub_res.final_summary
                        ))
                        .await;
                }
                dev_handle.append_log(&sub_res.final_summary).await;
                (
                    sub_res.success,
                    sub_res.tokens_used,
                    sub_res.final_summary,
                    sub_res.files_modified,
                )
            }
            Err(e) => {
                let err_str = e.to_string();
                dev_handle.append_log(&err_str).await;
                if let Some(ref parent) = parent_handle {
                    parent
                        .append_log(format!("[{}] Error: {}", task.id, err_str))
                        .await;
                }
                (false, 0, err_str, Vec::new())
            }
        };

        if worker_success {
            dev_handle
                .update_status(crate::dev::models::DevProcessStatus::Stopped)
                .await;
        } else {
            dev_handle
                .update_status(crate::dev::models::DevProcessStatus::Exited(Some(1)))
                .await;
        }

        // 6. Automated Verification check (if check_command specified)
        let (verification_passed, verif_cmd_str) = match &task.check_command {
            Some(cmd) => {
                let dir = target_dir.clone();
                let cmd_c = cmd.clone();
                let passed = tokio::task::spawn_blocking(move || {
                    MergeArbitrator::verify_worktree(&dir, Some(&cmd_c))
                        .map(|val| val.success)
                        .unwrap_or(false)
                })
                .await
                .unwrap_or(false);
                (passed, Some(cmd.clone()))
            }
            None => (worker_success, None),
        };

        // 7. Collect modified files from git worktree and commit them to the worker branch
        // Ensure common ephemeral/compiled artifacts are ignored to prevent index pollution
        let gitignore_path = target_dir.join(".gitignore");
        let ignore_rules =
            "\n__pycache__/\n*.py[cod]\n*$py.class\nnode_modules/\ntarget/\n.minicode/\n";
        if gitignore_path.exists() {
            if let Ok(mut content) = fs::read_to_string(&gitignore_path) {
                if !content.contains("__pycache__") {
                    content.push_str(ignore_rules);
                    let _ = fs::write(&gitignore_path, content);
                }
            }
        } else {
            let _ = fs::write(&gitignore_path, ignore_rules);
        }

        // Collect changed files and commit them to the worker branch (blocking git off the runtime).
        let git_dir = target_dir.clone();
        let git_agent = agent_id.clone();
        let mut modified_files: Vec<String> = tokio::task::spawn_blocking(move || {
            let files: Vec<String> = match std::process::Command::new("git")
                .args(["status", "--porcelain"])
                .current_dir(&git_dir)
                .output()
            {
                Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .filter_map(|l| {
                        let trimmed = l.trim();
                        if trimmed.len() > 3 {
                            Some(trimmed[3..].trim().to_string())
                        } else {
                            None
                        }
                    })
                    .collect(),
                _ => Vec::new(),
            };
            if !files.is_empty() {
                let _ = GitWorktreeManager::commit_uncommitted_changes(&git_dir, &git_agent);
            }
            files
        })
        .await
        .unwrap_or_default();
        for f in worker_files_modified {
            if !modified_files.contains(&f) {
                modified_files.push(f);
            }
        }

        // 8. Publish expected artifacts to artifacts root
        let mut published_artifacts = HashMap::new();
        let task_art_dir = artifacts_root.join(&task.id);
        let _ = fs::create_dir_all(&task_art_dir);

        for rel_path in &task.expected_artifacts {
            let src = target_dir.join(rel_path);
            if src.exists() && src.is_file() {
                let dest = task_art_dir.join(Path::new(rel_path).file_name().unwrap_or_default());
                if fs::copy(&src, &dest).is_ok() {
                    if let Ok(preview) = fs::read_to_string(&src) {
                        let snippet = preview.chars().take(500).collect::<String>();
                        published_artifacts.insert(rel_path.clone(), snippet);
                    }
                }
            }
        }

        let overall_status = if worker_success && verification_passed {
            SwarmTaskStatus::Completed
        } else {
            SwarmTaskStatus::Failed
        };

        let mut tail_lines: Vec<&str> = full_output.lines().rev().take(10).collect();
        tail_lines.reverse();

        SwarmTaskOutcome {
            task_id: task.id,
            role_title: task.role_title,
            status: overall_status,
            duration_ms,
            tokens_used,
            files_modified: modified_files,
            worktree_path: Some(target_dir),
            branch_name: active_branch,
            verification_command: verif_cmd_str,
            verification_passed,
            summary: tail_lines.join("\n"),
            error: if !worker_success || !verification_passed {
                Some(
                    "Worker failed or verification command returned non-zero exit code".to_string(),
                )
            } else {
                None
            },
            generated_artifacts: published_artifacts,
        }
    }

    fn empty_outcome(
        task: &SwarmTaskSpec,
        status: SwarmTaskStatus,
        duration_ms: u64,
        summary: String,
        error: String,
    ) -> SwarmTaskOutcome {
        SwarmTaskOutcome {
            task_id: task.id.clone(),
            role_title: task.role_title.clone(),
            status,
            duration_ms,
            tokens_used: 0,
            files_modified: Vec::new(),
            worktree_path: None,
            branch_name: None,
            verification_command: task.check_command.clone(),
            verification_passed: false,
            summary,
            error: Some(error),
            generated_artifacts: HashMap::new(),
        }
    }

    fn cancelled_outcome(task: &SwarmTaskSpec) -> SwarmTaskOutcome {
        Self::empty_outcome(
            task,
            SwarmTaskStatus::Cancelled,
            0,
            "Task cancelled before execution".to_string(),
            "Cancelled".to_string(),
        )
    }

    fn failed_outcome(
        task: &SwarmTaskSpec,
        duration_ms: u64,
        error_msg: String,
    ) -> SwarmTaskOutcome {
        let summary = format!("Execution failed: {}", error_msg);
        Self::empty_outcome(
            task,
            SwarmTaskStatus::Failed,
            duration_ms,
            summary,
            error_msg,
        )
    }

    /// Computes comma-delimited active peer task IDs for a given task within a wave.
    #[allow(dead_code)]
    pub fn compute_active_peers(all_peers: &[String], current_task_id: &str) -> String {
        all_peers
            .iter()
            .filter(|id| id.as_str() != current_task_id)
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_active_peers_helper() {
        let task_ids = vec!["t1".to_string(), "t2".to_string(), "t3".to_string()];
        assert_eq!(
            SwarmScheduler::compute_active_peers(&task_ids, "t1"),
            "t2,t3"
        );
        assert_eq!(
            SwarmScheduler::compute_active_peers(&task_ids, "t2"),
            "t1,t3"
        );
        assert_eq!(
            SwarmScheduler::compute_active_peers(&task_ids, "t3"),
            "t1,t2"
        );

        // Single worker wave
        assert_eq!(
            SwarmScheduler::compute_active_peers(&["t1".to_string()], "t1"),
            ""
        );

        // Empty list
        assert_eq!(SwarmScheduler::compute_active_peers(&[], "t1"), "");
    }
}
