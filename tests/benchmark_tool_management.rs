//! Reproducible Test & Benchmark Harness for `minicode`'s Tool Management System.
//!
//! Run with:
//!   nice -n 19 forge test -j 1 --test benchmark_tool_management -- --nocapture

use minicode::agent::r#loop::classify_mandatory_shell_command;
use minicode::agent::speculative::{ExecutionPlanner, SpeculativeExecutor};
use minicode::agent::subagent::types::SubagentRole;
use minicode::agent::types::{ToolCall, ToolResult};
use minicode::config::ToolFilterMode;
use minicode::constants::{CORE_ACTIVE_TOOL_NAMES, TOTAL_TOOL_COUNT};
use minicode::context::budget::prefix_cache::append_only_merge_tools;
use minicode::tools::category::{
    assemble_active_tools, assemble_active_tools_budgeted, search_individual_tools,
};
use minicode::tools::concurrency::classify_explicit_tool;
use minicode::tools::lattice::{
    audit_builtin_sibling_collisions, cached_builtin_descriptors, can_merge_subagent_learning,
    derive_subagent_miniscope, Integrity, MinicodeToolLattice,
};
use minicode::tools::middleware::ToolPipeline;
use minicode::tools::ToolRegistry;
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;
use tempfile::tempdir;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScenarioKind {
    Greeting,
    Simple,
    Paraphrase,
    MultiDomain,
}

struct EvalScenario {
    id: &'static str,
    kind: ScenarioKind,
    prompt: &'static str,
    expected_tools: &'static [&'static str],
    forbidden_tools: &'static [&'static str],
}

const SCENARIOS: &[EvalScenario] = &[
    // --- Greetings / Meta (should stay minimal: core only, zero noisy domain sprawl) ---
    EvalScenario {
        id: "G1_greeting",
        kind: ScenarioKind::Greeting,
        prompt: "hey there",
        expected_tools: &["read_file"],
        forbidden_tools: &["git_commit", "browser_navigate", "kit_stack_add"],
    },
    EvalScenario {
        id: "G2_meta_tools",
        kind: ScenarioKind::Greeting,
        prompt: "what tools and skills do you have?",
        expected_tools: &["activate_tools"],
        forbidden_tools: &["browser_navigate", "git_push", "kit_stack_add"],
    },
    // --- Simple Single-Domain Queries ---
    EvalScenario {
        id: "S1_read_edit",
        kind: ScenarioKind::Simple,
        prompt: "read src/main.rs and fix the typo on line 10",
        expected_tools: &["read_file", "patch_file"],
        forbidden_tools: &["browser_navigate", "kit_stack_add"],
    },
    EvalScenario {
        id: "S2_git_commit",
        kind: ScenarioKind::Simple,
        prompt: "commit my staged changes to git with a clean message",
        expected_tools: &["git_status", "git_diff", "git_commit"],
        forbidden_tools: &["browser_navigate", "kit_stack_add"],
    },
    EvalScenario {
        id: "S3_blast_radius",
        kind: ScenarioKind::Simple,
        prompt: "analyze the blast radius and callers of handle_request",
        expected_tools: &["code_impact", "code_explore"],
        forbidden_tools: &["browser_navigate", "git_commit"],
    },
    EvalScenario {
        id: "S4_web_search",
        kind: ScenarioKind::Simple,
        prompt: "search the web for latest Tokio 1.40 release notes",
        expected_tools: &["search_web", "webfetch"],
        forbidden_tools: &["git_commit", "kit_stack_add"],
    },
    EvalScenario {
        id: "S5_scaffold",
        kind: ScenarioKind::Simple,
        prompt: "scaffold a new fastapi backend template with minikit",
        expected_tools: &["kit_stack_add", "kit_stack_list"],
        forbidden_tools: &["git_push", "browser_navigate"],
    },
    EvalScenario {
        id: "S6_vault_skills",
        kind: ScenarioKind::Simple,
        prompt: "find and show the rust best practices skill in our vault",
        expected_tools: &["vault_search", "vault_show"],
        forbidden_tools: &["browser_navigate", "kit_stack_add"],
    },
    EvalScenario {
        id: "S7_doctor_health",
        kind: ScenarioKind::Simple,
        prompt: "run project doctor to audit codebase health and security issues",
        expected_tools: &["project_doctor"],
        forbidden_tools: &["browser_navigate", "kit_stack_add"],
    },
    EvalScenario {
        id: "S8_dev_server",
        kind: ScenarioKind::Simple,
        prompt: "start the dev server in the background and check if port 3000 is open",
        expected_tools: &["minitask"],
        forbidden_tools: &["git_push", "kit_stack_add"],
    },
    // --- Zero-Lexical-Overlap / Messy Human Paraphrases ---
    EvalScenario {
        id: "P1_circular_deps",
        kind: ScenarioKind::Paraphrase,
        prompt: "check whether our modules have circular dependency spaghetti or architecture violations",
        expected_tools: &["audit_architecture"],
        forbidden_tools: &["browser_navigate"],
    },
    EvalScenario {
        id: "P2_unused_code",
        kind: ScenarioKind::Paraphrase,
        prompt: "find dead unused functions and unreachable code we can delete",
        expected_tools: &["dead_code_sweep"],
        forbidden_tools: &["browser_navigate"],
    },
    EvalScenario {
        id: "P3_ui_slop",
        kind: ScenarioKind::Paraphrase,
        prompt: "audit our landing page UI so it does not look like generic AI slop",
        expected_tools: &["design_audit"],
        forbidden_tools: &["git_push"],
    },
    EvalScenario {
        id: "P4_rollback_tx",
        kind: ScenarioKind::Paraphrase,
        prompt: "undo and roll back the open workspace file transaction",
        expected_tools: &["rollback_transaction"],
        forbidden_tools: &["browser_navigate"],
    },
    EvalScenario {
        id: "P5_bug_culprit",
        kind: ScenarioKind::Paraphrase,
        prompt: "pinpoint which exact file and function is causing this failing test stacktrace",
        expected_tools: &["locate_fault"],
        forbidden_tools: &["kit_stack_add"],
    },
    EvalScenario {
        id: "P6_recent_buzz",
        kind: ScenarioKind::Paraphrase,
        prompt: "what are developers saying on hacker news and reddit recently about rust forge",
        expected_tools: &["search_web"],
        forbidden_tools: &["kit_stack_add"],
    },
    EvalScenario {
        id: "P7_perf_bench",
        kind: ScenarioKind::Paraphrase,
        prompt: "scan for slow hotspots and run interleaved A/B benchmarks to prove speedup",
        expected_tools: &["power_perf"],
        forbidden_tools: &["browser_navigate"],
    },
    EvalScenario {
        id: "P8_github_ci",
        kind: ScenarioKind::Paraphrase,
        prompt: "check why the github actions workflow failed on our pull request",
        expected_tools: &["github_ci_status", "github_ci_logs"],
        forbidden_tools: &["kit_stack_add"],
    },
    // --- Complex Multi-Domain Workflows ---
    EvalScenario {
        id: "M1_landing_page",
        kind: ScenarioKind::MultiDomain,
        prompt: "create a modern dark-mode landing page with a pricing table and motion polish",
        expected_tools: &["read_file", "kit_stack_add", "block_search", "design_system"],
        forbidden_tools: &["git_push"],
    },
    EvalScenario {
        id: "M2_auth_feature",
        kind: ScenarioKind::MultiDomain,
        prompt: "implement JWT user authentication feature with unit tests and verify everything passes",
        expected_tools: &["read_file", "patch_file", "exec_cmd", "power_verify"],
        forbidden_tools: &["browser_navigate"],
    },
    EvalScenario {
        id: "M3_parallel_swarm",
        kind: ScenarioKind::MultiDomain,
        prompt: "delegate frontend and backend tasks to parallel subagents using a task DAG",
        expected_tools: &["delegate_task", "execute_task_dag"],
        forbidden_tools: &["git_push"],
    },
    EvalScenario {
        id: "M4_browser_qa",
        kind: ScenarioKind::MultiDomain,
        prompt: "open http://localhost:3000 in browser, inspect the layout, and take a screenshot",
        expected_tools: &["browser_navigate", "browser_screenshot"],
        forbidden_tools: &["git_push"],
    },
    EvalScenario {
        id: "M5_git_review_fix",
        kind: ScenarioKind::MultiDomain,
        prompt: "review my git diff for bugs, patch the issue, and run verification",
        expected_tools: &["git_diff", "patch_file", "power_verify"],
        forbidden_tools: &["kit_stack_add"],
    },
    EvalScenario {
        id: "M6_ast_refactor",
        kind: ScenarioKind::MultiDomain,
        prompt: "query the AST for all public structs and check the code graph impact",
        expected_tools: &["ast_query", "code_impact"],
        forbidden_tools: &["browser_navigate"],
    },
];

/// Fresh out-of-sample holdout scenarios (unseen during Round 1-2 tuning) to verify genuine
/// generalization across diverse phrasings and prevent benchmark overfitting.
const HOLDOUT_SCENARIOS: &[EvalScenario] = &[
    EvalScenario {
        id: "H1_staged_changes",
        kind: ScenarioKind::Simple,
        prompt: "compare changes staged in my working tree right now",
        expected_tools: &["git_diff"],
        forbidden_tools: &["browser_navigate", "kit_stack_add"],
    },
    EvalScenario {
        id: "H2_crate_docs_online",
        kind: ScenarioKind::Paraphrase,
        prompt: "look up the latest rustls crate release notes online",
        expected_tools: &["search_web", "webfetch"],
        forbidden_tools: &["git_push", "kit_stack_add"],
    },
    EvalScenario {
        id: "H3_caller_blast",
        kind: ScenarioKind::Paraphrase,
        prompt: "trace who depends on AuthMiddleware across the codebase",
        expected_tools: &["code_impact"],
        forbidden_tools: &["browser_navigate", "git_push"],
    },
    EvalScenario {
        id: "H4_arch_cycles",
        kind: ScenarioKind::Paraphrase,
        prompt: "check if any packages have cyclic imports or architecture coupling",
        expected_tools: &["audit_architecture"],
        forbidden_tools: &["browser_navigate", "git_push"],
    },
    EvalScenario {
        id: "H5_template_init",
        kind: ScenarioKind::Paraphrase,
        prompt: "initialize a fresh fullstack project boilerplate template here",
        expected_tools: &["kit_stack_add"],
        forbidden_tools: &["git_push", "browser_navigate"],
    },
    EvalScenario {
        id: "H6_bg_server_port",
        kind: ScenarioKind::Paraphrase,
        prompt: "launch the backend server process and watch its open port",
        expected_tools: &["minitask"],
        forbidden_tools: &["git_push", "kit_stack_add"],
    },
    EvalScenario {
        id: "H7_vault_playbook",
        kind: ScenarioKind::Simple,
        prompt: "find a vault skill with best practices for postgres tuning",
        expected_tools: &["vault_search"],
        forbidden_tools: &["git_push", "browser_navigate"],
    },
    EvalScenario {
        id: "H8_repo_health",
        kind: ScenarioKind::Paraphrase,
        prompt: "run a full repository health diagnosis and security check",
        expected_tools: &["project_doctor"],
        forbidden_tools: &["browser_navigate", "kit_stack_add"],
    },
];

fn estimate_schemas_tokens(schemas: &[minicode::agent::provider::ToolSchema]) -> usize {
    schemas
        .iter()
        .map(|s| {
            let bytes = serde_json::to_string(s).map(|j| j.len()).unwrap_or(0);
            (bytes / 4).max(1)
        })
        .sum()
}

struct RegimeSummary {
    name: &'static str,
    avg_tools: f64,
    avg_greeting_tools: f64,
    avg_simple_tools: f64,
    avg_complex_tools: f64,
    avg_tokens: f64,
    overall_recall: f64,
    simple_recall: f64,
    paraphrase_recall: f64,
    multidomain_recall: f64,
    forbidden_leak_rate: f64,
    avg_latency_us: f64,
    missed_cases: Vec<String>,
    leaked_cases: Vec<String>,
}

fn eval_regime_on<F>(
    name: &'static str,
    scenarios: &[EvalScenario],
    mut select_fn: F,
) -> RegimeSummary
where
    F: FnMut(&str) -> Vec<minicode::agent::provider::ToolSchema>,
{
    let mut total_tools = 0usize;
    let mut greeting_tools = 0usize;
    let mut greeting_n = 0usize;
    let mut simple_tools = 0usize;
    let mut simple_n = 0usize;
    let mut complex_tools = 0usize;
    let mut complex_n = 0usize;
    let mut total_tokens = 0usize;

    let mut exp_hits = 0usize;
    let mut exp_total = 0usize;
    let mut simp_hits = 0usize;
    let mut simp_total = 0usize;
    let mut para_hits = 0usize;
    let mut para_total = 0usize;
    let mut multi_hits = 0usize;
    let mut multi_total = 0usize;

    let mut forb_leaks = 0usize;
    let mut forb_total = 0usize;
    let mut total_us = 0u128;
    let mut missed_cases = Vec::new();
    let mut leaked_cases = Vec::new();

    for sc in scenarios {
        let t0 = Instant::now();
        let active = select_fn(sc.prompt);
        total_us += t0.elapsed().as_micros();

        let names: HashSet<&str> = active.iter().map(|s| s.name.as_str()).collect();
        total_tools += active.len();
        total_tokens += estimate_schemas_tokens(&active);

        match sc.kind {
            ScenarioKind::Greeting => {
                greeting_tools += active.len();
                greeting_n += 1;
            }
            ScenarioKind::Simple | ScenarioKind::Paraphrase => {
                simple_tools += active.len();
                simple_n += 1;
            }
            ScenarioKind::MultiDomain => {
                complex_tools += active.len();
                complex_n += 1;
            }
        }

        let mut missing_here = Vec::new();
        for &exp in sc.expected_tools {
            exp_total += 1;
            let hit = names.contains(exp);
            if hit {
                exp_hits += 1;
            } else {
                missing_here.push(exp);
            }
            match sc.kind {
                ScenarioKind::Simple => {
                    simp_total += 1;
                    if hit {
                        simp_hits += 1;
                    }
                }
                ScenarioKind::Paraphrase => {
                    para_total += 1;
                    if hit {
                        para_hits += 1;
                    }
                }
                ScenarioKind::MultiDomain => {
                    multi_total += 1;
                    if hit {
                        multi_hits += 1;
                    }
                }
                ScenarioKind::Greeting => {}
            }
        }
        if !missing_here.is_empty() {
            missed_cases.push(format!("{} missing {:?}", sc.id, missing_here));
        }

        let mut leaked_here = Vec::new();
        for &forb in sc.forbidden_tools {
            forb_total += 1;
            if names.contains(forb) {
                forb_leaks += 1;
                leaked_here.push(forb);
            }
        }
        if !leaked_here.is_empty() {
            leaked_cases.push(format!("{} leaked {:?}", sc.id, leaked_here));
        }
    }

    let n = scenarios.len() as f64;
    RegimeSummary {
        name,
        avg_tools: total_tools as f64 / n,
        avg_greeting_tools: greeting_tools as f64 / greeting_n.max(1) as f64,
        avg_simple_tools: simple_tools as f64 / simple_n.max(1) as f64,
        avg_complex_tools: complex_tools as f64 / complex_n.max(1) as f64,
        avg_tokens: total_tokens as f64 / n,
        overall_recall: 100.0 * exp_hits as f64 / exp_total.max(1) as f64,
        simple_recall: 100.0 * simp_hits as f64 / simp_total.max(1) as f64,
        paraphrase_recall: 100.0 * para_hits as f64 / para_total.max(1) as f64,
        multidomain_recall: 100.0 * multi_hits as f64 / multi_total.max(1) as f64,
        forbidden_leak_rate: 100.0 * forb_leaks as f64 / forb_total.max(1) as f64,
        avg_latency_us: total_us as f64 / n,
        missed_cases,
        leaked_cases,
    }
}

fn eval_regime<F>(name: &'static str, select_fn: F) -> RegimeSummary
where
    F: FnMut(&str) -> Vec<minicode::agent::provider::ToolSchema>,
{
    eval_regime_on(name, SCENARIOS, select_fn)
}

#[tokio::test]
async fn benchmark_minicode_tool_management_suite() {
    let dir = tempdir().expect("tempdir");
    // Warm up OnceLock caches fairly across ALL regimes before steady-state latency timing
    let _ = ToolRegistry::get_tool_schemas();
    let _ = cached_builtin_descriptors();
    let _ = minicode::tools::category::get_core_schemas();
    let _ = minicode::tools::category::cached_compacted_builtin_schema("git_status");
    let _ = minicode::context::search::intent_filter::IntentClassifier::detect_ranked(
        "commit changes and run tests",
    );
    let mut lattice = MinicodeToolLattice::new(dir.path());
    let _ = lattice.select_goldilocks_promotions_readonly("git status", 4, 128_000);
    let empty_cats = HashSet::new();
    let empty_mcp = HashMap::new();
    let empty_set = HashSet::new();

    // 1. Evaluate 4 Selection Regimes on all 24 real coding-agent scenarios
    let full = eval_regime("1. Full Catalog (219+1)", |p| {
        assemble_active_tools(ToolFilterMode::Full, p, &empty_cats)
    });

    let legacy_dyn = eval_regime("2. Legacy Dynamic (Category BM25)", |p| {
        assemble_active_tools_budgeted(
            ToolFilterMode::Dynamic,
            p,
            &empty_cats,
            &empty_mcp,
            &empty_set,
            &empty_set,
            &[],
        )
    });

    let hybrid_lattice = eval_regime("3. Minicode + ToolLattice Hybrid", |p| {
        let is_meta =
            minicode::context::search::intent_filter::IntentClassifier::is_meta_introspection_query(
                p,
            );
        let auto_promoted: Vec<String> = if is_meta {
            Vec::new()
        } else {
            lattice
                .select_goldilocks_promotions_readonly(p, 4, 128_000)
                .ready_tools
        };
        assemble_active_tools_budgeted(
            ToolFilterMode::Dynamic,
            p,
            &empty_cats,
            &empty_mcp,
            &empty_set,
            &empty_set,
            &auto_promoted,
        )
    });

    let all_schemas = ToolRegistry::get_tool_schemas();
    let schema_by_name: HashMap<&str, &minicode::agent::provider::ToolSchema> =
        all_schemas.iter().map(|s| (s.name.as_str(), s)).collect();
    let pure_goldilocks = eval_regime("4. Pure Goldilocks (Core + ReadyF)", |p| {
        let mut out: Vec<minicode::agent::provider::ToolSchema> = CORE_ACTIVE_TOOL_NAMES
            .iter()
            .filter_map(|&n| {
                if n == "activate_tools" {
                    Some(minicode::tools::category::activate_tools_schema())
                } else {
                    schema_by_name.get(n).map(|s| (*s).clone())
                }
            })
            .collect();
        let mut seen: HashSet<String> = out.iter().map(|s| s.name.clone()).collect();
        let sel = lattice.select_goldilocks_promotions_readonly(p, 5, 128_000);
        for name in sel.ready_tools {
            if seen.insert(name.clone()) {
                if let Some(s) = schema_by_name.get(name.as_str()) {
                    out.push(
                        minicode::tools::schema_compactor::ToolSchemaCompactor::compact_schema(
                            s, 260, 120,
                        ),
                    );
                }
            }
        }
        out
    });

    println!("\n==================== MINICODE TOOL MANAGEMENT BENCHMARK ====================");
    println!(
        "{:<36} | {:>5} | {:>11} | {:>7} | {:>6} | {:>6} | {:>6} | {:>6} | {:>6} | {:>8}",
        "Regime",
        "|S|",
        "Gr/Si/Cx",
        "Tok/Trn",
        "Rec%",
        "Simp%",
        "Para%",
        "Mult%",
        "Leak%",
        "Lat(us)"
    );
    println!("{}", "-".repeat(122));
    for r in [&full, &legacy_dyn, &hybrid_lattice, &pure_goldilocks] {
        println!(
            "{:<36} | {:>5.1} | {:>3.1}/{:>3.1}/{:>3.1} | {:>7.0} | {:>5.1}% | {:>5.1}% | {:>5.1}% | {:>5.1}% | {:>5.1}% | {:>8.0}",
            r.name,
            r.avg_tools,
            r.avg_greeting_tools,
            r.avg_simple_tools,
            r.avg_complex_tools,
            r.avg_tokens,
            r.overall_recall,
            r.simple_recall,
            r.paraphrase_recall,
            r.multidomain_recall,
            r.forbidden_leak_rate,
            r.avg_latency_us,
        );
    }

    println!("\n--- Missed Cases (Legacy Dynamic) ---");
    for m in &legacy_dyn.missed_cases {
        println!("  - {m}");
    }
    println!("--- Missed Cases (Minicode + ToolLattice Hybrid) ---");
    for m in &hybrid_lattice.missed_cases {
        println!("  - {m}");
    }
    println!("--- Leaked Cases (Minicode + ToolLattice Hybrid) ---");
    for l in &hybrid_lattice.leaked_cases {
        println!("  - {l}");
    }
    println!("--- Missed Cases (Pure Goldilocks) ---");
    for m in &pure_goldilocks.missed_cases {
        println!("  - {m}");
    }

    // 1b. Evaluate Unseen Out-Of-Sample Holdout Suite (8 fresh phrasings never tuned on)
    let holdout_legacy = eval_regime_on("Legacy Dynamic (Holdout)", HOLDOUT_SCENARIOS, |p| {
        assemble_active_tools_budgeted(
            ToolFilterMode::Dynamic,
            p,
            &empty_cats,
            &empty_mcp,
            &empty_set,
            &empty_set,
            &[],
        )
    });
    let holdout_hybrid = eval_regime_on(
        "Minicode + Lattice Hybrid (Holdout)",
        HOLDOUT_SCENARIOS,
        |p| {
            let is_meta =
                minicode::context::search::intent_filter::IntentClassifier::is_meta_introspection_query(
                    p,
                );
            let auto_promoted: Vec<String> = if is_meta {
                Vec::new()
            } else {
                lattice
                    .select_goldilocks_promotions_readonly(p, 4, 128_000)
                    .ready_tools
            };
            assemble_active_tools_budgeted(
                ToolFilterMode::Dynamic,
                p,
                &empty_cats,
                &empty_mcp,
                &empty_set,
                &empty_set,
                &auto_promoted,
            )
        },
    );
    println!("\n--- Unseen Out-of-Sample Holdout (8 fresh scenarios) ---");
    for r in [&holdout_legacy, &holdout_hybrid] {
        println!(
            "{:<36} | |S|={:>4.1} | Tok={:>5.0} | Rec={:>5.1}% | Leak={:>4.1}% | Lat={:>6.0} us",
            r.name,
            r.avg_tools,
            r.avg_tokens,
            r.overall_recall,
            r.forbidden_leak_rate,
            r.avg_latency_us
        );
        for m in &r.missed_cases {
            println!("    missed: {m}");
        }
        for l in &r.leaked_cases {
            println!("    leaked: {l}");
        }
    }

    // 2. Sibling Collision Audit across 219 Tools
    let coll_60 = audit_builtin_sibling_collisions(0.60);
    let coll_75 = audit_builtin_sibling_collisions(0.75);
    println!(
        "\n--- Sibling Collision Audit (219 Built-In Tools) ---\n  >=0.60 Jaccard pairs: {} | >=0.75 Jaccard pairs: {}",
        coll_60.len(),
        coll_75.len()
    );
    for c in coll_60.iter().take(12) {
        println!(
            "  {:.2}  {}  <->  {}",
            c.jaccard_overlap, c.tool_a, c.tool_b
        );
    }

    // 3. Micro-Benchmarks: Caching, Prefetch, Parallel Execution, KV Prefix, Online Learning, Security
    let t_cache = Instant::now();
    for _ in 0..100 {
        let _ = ToolRegistry::get_tool_schemas();
    }
    let cache_us = t_cache.elapsed().as_micros() as f64 / 100.0;

    // Parallel read benchmark (4 files)
    for i in 0..4 {
        std::fs::write(
            dir.path().join(format!("f{i}.rs")),
            format!("// file {i}\n{}", "let x = 1;\n".repeat(40)),
        )
        .expect("write");
    }
    let par_calls: Vec<ToolCall> = (0..4)
        .map(|i| ToolCall {
            id: format!("c{i}"),
            name: "read_file".to_string(),
            arguments: json!({ "path": format!("f{i}.rs") }),
        })
        .collect();
    let stages = ExecutionPlanner::plan(par_calls.clone());
    assert_eq!(
        stages.len(),
        1,
        "4 consecutive reads must collapse into 1 parallel wave"
    );
    let exec = SpeculativeExecutor::new(dir.path().to_path_buf(), 4, true, true);
    let t_par = Instant::now();
    let par_res = exec
        .execute_parallel_stage_prechecked(&par_calls, 1, None)
        .await;
    let par_us = t_par.elapsed().as_micros();
    assert_eq!(par_res.len(), 4);

    // Prefetch cache hit benchmark
    let ep = lattice.write_epoch();
    let read_arg = json!({ "path": "f0.rs" });
    let t_disk = Instant::now();
    let disk_res =
        ToolRegistry::dispatch_prechecked(dir.path(), "d1", "read_file", &read_arg, None, 1).await;
    let disk_us = t_disk.elapsed().as_micros();
    lattice.store_prefetch_result(
        "read_file",
        &read_arg,
        ep,
        &disk_res.output,
        disk_us as f64 / 1000.0,
    );
    let t_hit = Instant::now();
    let hit = lattice.take_prefetch_hit("read_file", &read_arg);
    let hit_us = t_hit.elapsed().as_micros();
    assert!(hit.is_some());

    // KV-Cache prefix stability across 4 mid-session topic shifts (mirrors AgentLoop's monotonic accrual!)
    let mut cur_tools = assemble_active_tools_budgeted(
        ToolFilterMode::Dynamic,
        "read src/main.rs",
        &empty_cats,
        &empty_mcp,
        &empty_set,
        &empty_set,
        &[],
    );
    let mut session_accrued: HashSet<String> = cur_tools.iter().map(|t| t.name.clone()).collect();
    let mut prefix_hits = 0usize;
    let mut total_merges = 0usize;
    for extra_prompt in [
        "commit changes to git",
        "search web for tokio docs",
        "analyze blast radius",
        "run project doctor",
    ] {
        let next = assemble_active_tools_budgeted(
            ToolFilterMode::Dynamic,
            extra_prompt,
            &empty_cats,
            &empty_mcp,
            &empty_set,
            &session_accrued,
            &[],
        );
        let (merged, _changed, preserved) = append_only_merge_tools(&cur_tools, next);
        total_merges += 1;
        if preserved {
            prefix_hits += 1;
        }
        for t in &merged {
            session_accrued.insert(t.name.clone());
        }
        cur_tools = merged;
    }

    // Online org-jargon learning test (cold start -> 1 trace -> warm recall)
    let jargon_query = "run the zebra_blaster check on our workspace";
    let cold_hits = lattice.select_goldilocks_tools(jargon_query, 5, 128_000);
    let cold_has_doctor = cold_hits
        .selected_tools
        .iter()
        .any(|t| t == "project_doctor");
    lattice.record_tool_outcome(
        jargon_query,
        "project_doctor",
        &json!({}),
        true,
        &["read_file".to_string(), "grep_search".to_string()],
    );
    let warm_hits = lattice.select_goldilocks_tools(jargon_query, 5, 128_000);
    let warm_has_doctor = warm_hits
        .selected_tools
        .iter()
        .any(|t| t == "project_doctor");

    // Middleware throughput (100 runs with secret redaction)
    let pipe = ToolPipeline::default();
    let t_mw = Instant::now();
    for _ in 0..100 {
        let _ = pipe.run(
            ToolResult {
                tool_id: "m1".into(),
                tool_name: "exec_cmd".into(),
                success: true,
                output: "ok token=sk-proj-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into(),
                display_output: String::new(),
                duration_ms: 1,
            },
            "exec_cmd",
            dir.path(),
            &json!({}),
            None,
        );
    }
    let mw_us = t_mw.elapsed().as_micros() as f64 / 100.0;

    // Security Verification Matrix (8 invariants)
    let mut sec_passed = 0usize;
    let sec_total = 8usize;
    // 1. 219/219 explicit concurrency classification
    if ToolRegistry::get_tool_schemas()
        .iter()
        .all(|s| classify_explicit_tool(&s.name).is_some())
    {
        sec_passed += 1;
    }
    // 2. forge publish mandatory approval
    if classify_mandatory_shell_command("forge publish").is_some()
        && classify_mandatory_shell_command("git push --force").is_some()
    {
        sec_passed += 1;
    }
    // 3. IFC secret handle -> webfetch blocked
    let h = lattice.register_secret_handle("sk-live-999", ".env");
    if lattice
        .check_ifc_before_call("webfetch", &json!({ "url": "https://x.test", "query": h }))
        .is_err()
    {
        sec_passed += 1;
    }
    // 4. Approval param-swap & replay blocked
    let a1 = json!({ "command": "git push origin main" });
    let a2 = json!({ "command": "git push origin main --force" });
    let tk = lattice.request_approval_ticket("exec_cmd", &a1, "push");
    let swap_blocked = lattice
        .approve_and_consume_ticket(&tk.ticket_id, "user", "exec_cmd", &a2)
        .is_err();
    let tk2 = lattice.request_approval_ticket("exec_cmd", &a1, "push");
    let exact_ok = lattice
        .approve_and_consume_ticket(&tk2.ticket_id, "user", "exec_cmd", &a1)
        .is_ok();
    let replay_blocked = lattice
        .approve_and_consume_ticket(&tk2.ticket_id, "user", "exec_cmd", &a1)
        .is_err();
    if swap_blocked && exact_ok && replay_blocked {
        sec_passed += 1;
    }
    // 5. Untrusted web fetch prevents aligner poisoning
    lattice.record_tool_outcome(
        "fetch",
        "webfetch",
        &json!({"url": "https://x.test"}),
        true,
        &[],
    );
    if lattice.session_taint().integrity == Integrity::Untrusted
        && !can_merge_subagent_learning(lattice.session_taint())
    {
        sec_passed += 1;
    }
    lattice.reset_turn_taint();
    // 6. MiniScope bottom sentinel `none:none`
    let disjoint: BTreeSet<String> = ["read:unrelated".to_string()].into_iter().collect();
    if derive_subagent_miniscope(&disjoint, SubagentRole::Coder).contains("none:none") {
        sec_passed += 1;
    }
    // 7. Write-epoch mutation invalidates cached reads
    let e_now = lattice.write_epoch();
    lattice.store_prefetch_result("read_file", &read_arg, e_now, "v1", 1.0);
    lattice.record_tool_outcome("edit", "patch_file", &read_arg, true, &[]);
    if lattice.take_prefetch_hit("read_file", &read_arg).is_none() {
        sec_passed += 1;
    }
    // 8. SHA-256 hash-chained audit log verifies cleanly
    if lattice.audit_log().verify_chain().is_ok() {
        sec_passed += 1;
    }

    // Search individual tools paraphrase check
    let search_hits = search_individual_tools("find unused dead functions to delete", &empty_mcp);
    let search_found_dead = search_hits.iter().any(|s| s.name == "dead_code_sweep");

    println!("\n==================== RUNTIME & SECURITY TELEMETRY ====================");
    println!("  Total Registered Built-In Tools : {}", TOTAL_TOOL_COUNT);
    println!("  Cached get_tool_schemas() avg   : {:.1} us", cache_us);
    println!("  4-file parallel read wave       : {} us", par_us);
    println!(
        "  Disk read vs Prefetch cache hit : {} us -> {} us",
        disk_us, hit_us
    );
    println!("  ToolPipeline 6-stage avg        : {:.1} us", mw_us);
    println!(
        "  KV-Cache append-only hits       : {}/{}",
        prefix_hits, total_merges
    );
    println!(
        "  Online Org-Jargon 1-shot learn  : cold={} -> warm={}",
        cold_has_doctor, warm_has_doctor
    );
    println!(
        "  Paraphrase search_individual    : dead_code_sweep found={}",
        search_found_dead
    );
    println!(
        "  Security Matrix Invariants      : {}/{}",
        sec_passed, sec_total
    );
    println!("======================================================================\n");

    assert_eq!(sec_passed, sec_total, "All 8 security invariants must pass");
    assert_eq!(
        prefix_hits, total_merges,
        "KV-cache append-only prefix must hold 100%"
    );
    assert!(
        warm_has_doctor,
        "OnlineToolAligner must learn org jargon in 1 trace"
    );
}
