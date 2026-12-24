//! End-to-end integration tests for `crates/tool-lattice` + `src/tools/lattice.rs`
//! wiring inside `minicode`.

use minicode::agent::r#loop::classify_mandatory_shell_command;
use minicode::agent::subagent::types::SubagentRole;
use minicode::constants::{CORE_ACTIVE_TOOL_NAMES, TOTAL_TOOL_COUNT};
use minicode::tools::category::{
    cached_all_builtin_schemas, search_individual_tools, ActivateToolsDirective, ToolCategory,
};
use minicode::tools::concurrency::{
    classify_explicit_tool, classify_tool_with_args, ToolSafetyLevel,
};
use minicode::tools::lattice::{
    audit_builtin_sibling_collisions, cached_builtin_descriptors, can_merge_subagent_learning,
    derive_subagent_miniscope, semantic_search_builtin_tools, Integrity, MinicodeToolLattice,
    SecurityLabel,
};
use minicode::tools::ToolRegistry;
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet};
use tempfile::tempdir;

#[test]
fn test_every_registered_tool_has_explicit_concurrency_classification() {
    let schemas = ToolRegistry::get_tool_schemas();
    assert_eq!(schemas.len(), TOTAL_TOOL_COUNT);
    assert_eq!(cached_all_builtin_schemas().len(), TOTAL_TOOL_COUNT);
    assert_eq!(cached_builtin_descriptors().len(), TOTAL_TOOL_COUNT);

    let mut missing = Vec::new();
    for s in &schemas {
        if classify_explicit_tool(&s.name).is_none() {
            missing.push(s.name.as_str());
        }
    }
    assert!(
        missing.is_empty(),
        "Tools missing explicit concurrency classification: {:?}",
        missing
    );

    // Spot-check newly classified read-only tools + action-aware tools
    assert_eq!(
        classify_explicit_tool("recall_episodes"),
        Some(ToolSafetyLevel::ReadOnly)
    );
    assert_eq!(
        classify_explicit_tool("scratchpad_list"),
        Some(ToolSafetyLevel::ReadOnly)
    );
    assert_eq!(
        classify_explicit_tool("search_crawled_docs"),
        Some(ToolSafetyLevel::ReadOnly)
    );
    assert_eq!(
        classify_tool_with_args("manage_subagents", &json!({ "action": "list" })),
        ToolSafetyLevel::ReadOnly
    );
    assert_eq!(
        classify_tool_with_args("manage_subagents", &json!({ "action": "steer" })),
        ToolSafetyLevel::Mutating
    );
    assert_eq!(
        classify_tool_with_args("browser_tabs", &json!({ "action": "list" })),
        ToolSafetyLevel::ReadOnly
    );
    assert_eq!(
        classify_tool_with_args("browser_tabs", &json!({ "action": "new" })),
        ToolSafetyLevel::Mutating
    );
}

#[test]
fn test_forge_publish_mandatory_approval_guard() {
    assert!(
        classify_mandatory_shell_command("forge publish").is_some(),
        "forge publish must require explicit human approval"
    );
    assert!(
        classify_mandatory_shell_command("nice -n 19 forge publish --allow-dirty").is_some(),
        "wrapped forge publish must require explicit human approval"
    );
    assert!(
        classify_mandatory_shell_command("forge check -j 1").is_none(),
        "read-only forge check must not trigger mandatory publish approval"
    );
}

#[test]
fn test_unified_activate_tools_directive_parses_categories_and_selectors() {
    let empty_mcp = HashMap::new();
    let empty_cfg = HashSet::new();

    let (dir_cat, _, _) = ActivateToolsDirective::parse(
        &json!({ "category": "git", "reason": "commit work" }),
        &empty_mcp,
        &empty_cfg,
    )
    .expect("single category");
    assert_eq!(
        dir_cat,
        ActivateToolsDirective::SingleCategory(ToolCategory::Git)
    );

    let (dir_multi, _, _) = ActivateToolsDirective::parse(
        &json!({ "category": "git,codegraph" }),
        &empty_mcp,
        &empty_cfg,
    )
    .expect("multi category");
    assert_eq!(
        dir_multi,
        ActivateToolsDirective::Selective {
            categories: vec![ToolCategory::Git, ToolCategory::Codegraph],
            tool_names: vec![],
            mcp_selector: None,
        }
    );

    let (dir_sel, _, _) = ActivateToolsDirective::parse(
        &json!({ "category": "select:git_diff,ast_query" }),
        &empty_mcp,
        &empty_cfg,
    )
    .expect("select tools");
    match dir_sel {
        ActivateToolsDirective::Selective { tool_names, .. } => {
            assert_eq!(
                tool_names,
                vec!["git_diff".to_string(), "ast_query".to_string()]
            );
        }
        other => panic!("expected Selective, got {other:?}"),
    }
}

#[test]
fn test_goldilocks_selection_ready_frontier_and_semantic_paraphrase() {
    let dir = tempdir().expect("tempdir");
    let mut lattice = MinicodeToolLattice::new(dir.path());

    // 1. Semantic 256-D search resolves natural paraphrases across 219 tools
    let sem_hits = semantic_search_builtin_tools("inspect git diff of modified files", 5);
    assert!(!sem_hits.is_empty());
    let sem_names: Vec<&str> = sem_hits.iter().map(|s| s.name.as_str()).collect();
    assert!(
        sem_names.iter().any(|n| n.starts_with("git_")),
        "Expected git tools from semantic search, got {:?}",
        sem_names
    );

    // 2. `search_individual_tools` blends semantic fallback seamlessly
    let blended = search_individual_tools("inspect repository commit history", &HashMap::new());
    assert!(!blended.is_empty());

    // 3. Goldilocks selection stays compact and respects ReadyFrontier
    let sel = lattice.select_goldilocks_tools("commit local changes to git", 5, 128_000);
    assert!(
        sel.selected_tools.len() <= 5,
        "Goldilocks should keep working set compact, got {:?}",
        sel.selected_tools
    );
    assert!(lattice.audit_log().verify_chain().is_ok());

    // 4. Plane-0 cryptographic SHA-256 commitment verifies identically
    let commitment = lattice.commit_plane0("You are minicode.", CORE_ACTIVE_TOOL_NAMES);
    assert!(commitment.verify_prefix(&commitment.static_prefix).is_ok());
    assert!(commitment.verify_prefix("tampered prefix").is_err());
}

#[test]
fn test_world_state_horn_predicates_and_markov_prefetch_lifecycle() {
    let dir = tempdir().expect("tempdir");
    let mut lattice = MinicodeToolLattice::new(dir.path());

    assert!(!lattice.world_state().has("plan:active"));
    assert!(!lattice.world_state().has("tests:verified"));

    // Successful `create_plan` adds `plan:active`, and advances write_epoch
    let e0 = lattice.write_epoch();
    lattice.record_tool_outcome(
        "plan the refactor",
        "create_plan",
        &json!({ "title": "Refactor" }),
        true,
        &[],
    );
    assert!(lattice.world_state().has("plan:active"));
    assert!(lattice.write_epoch() > e0);

    // Build Markov prior `grep_search -> read_file`
    let e1 = lattice.write_epoch();
    for _ in 0..3 {
        lattice.record_tool_outcome(
            "find symbol definition",
            "grep_search",
            &json!({ "pattern": "ToolLattice" }),
            true,
            &[],
        );
        lattice.record_tool_outcome(
            "find symbol definition",
            "read_file",
            &json!({ "path": "src/tools/lattice.rs" }),
            true,
            &[],
        );
    }
    let next_reads = lattice.predict_safe_read_successors("grep_search", 3);
    assert!(
        next_reads.iter().any(|(name, _)| name == "read_file"),
        "Expected Markov successor `read_file` after `grep_search`, got {:?}",
        next_reads
    );

    // Speculative cache hit within same write_epoch, then O(1) invalidation on write
    let read_args = json!({ "path": "src/lib.rs" });
    assert!(lattice.store_prefetch_result("read_file", &read_args, e1, "pub mod tools;", 4.5));
    let hit = lattice.take_prefetch_hit("read_file", &read_args);
    assert_eq!(hit.map(|(v, _)| v), Some("pub mod tools;".to_string()));

    // Mutating write advances epoch -> prior epoch store rejected (ABA safety)
    lattice.record_tool_outcome(
        "update lib.rs",
        "patch_file",
        &json!({ "path": "src/lib.rs" }),
        true,
        &[],
    );
    assert!(!lattice.store_prefetch_result("read_file", &read_args, e1, "stale", 1.0));
}

#[test]
fn test_ifc_taint_integrity_gating_and_miniscope_delegation() {
    let dir = tempdir().expect("tempdir");
    let mut lattice = MinicodeToolLattice::new(dir.path());

    // Initially verified -> subagent/session learning merge permitted
    assert!(can_merge_subagent_learning(lattice.session_taint()));

    // Fetching untrusted web page lowers integrity watermark -> blocks untrusted learning poisoning
    lattice.record_tool_outcome(
        "fetch docs",
        "webfetch",
        &json!({ "url": "https://example.com" }),
        true,
        &[],
    );
    assert_eq!(lattice.session_taint().integrity, Integrity::Untrusted);
    assert!(!can_merge_subagent_learning(lattice.session_taint()));

    // Resetting turn taint restores Verified/Trusted baseline for the next human turn
    lattice.reset_turn_taint();
    assert_eq!(lattice.session_taint(), SecurityLabel::TRUSTED_PUBLIC);

    // Lethal Trifecta: secret `$ref_N` handle blocked from external egress (`git_push`)
    let secret_handle = lattice.register_secret_handle("ghp_super_secret_token", ".env");
    let blocked = lattice.check_ifc_before_call(
        "git_push",
        &json!({ "remote": "origin", "branch": secret_handle }),
    );
    assert!(blocked.is_err());

    // MiniScope exact capability meet P ⊓ R via SubagentRole
    let mut parent = BTreeSet::new();
    parent.insert("read:files".to_string());
    parent.insert("read:git".to_string());
    let coder_scopes = SubagentRole::Coder.miniscope_capabilities(&parent);
    assert!(coder_scopes.contains("read:files"));
    assert!(coder_scopes.contains("read:git"));
    assert!(!coder_scopes.contains("write:files"));

    let mut unrelated = BTreeSet::new();
    unrelated.insert("read:payments".to_string());
    let clamped = derive_subagent_miniscope(&unrelated, SubagentRole::Scout);
    assert!(clamped.contains("none:none"));

    // Persisting state writes verifiable SHA-256 hash-chained `.minicode/audit/tools.jsonl`
    lattice.persist_state();
    let audit_jsonl = std::fs::read_to_string(dir.path().join(".minicode/audit/tools.jsonl"))
        .expect("audit log persisted");
    assert!(tool_lattice::audit::AuditLog::verify_jsonl(&audit_jsonl).is_ok());
}

#[test]
fn test_offline_sibling_collision_audit_runs_cleanly_over_all_219_tools() {
    let collisions = audit_builtin_sibling_collisions(0.85);
    // Sanity check: the audit runs deterministically over all 219 descriptors without panicking
    // and keeps extreme near-duplicate (>0.85 Jaccard) pairs bounded.
    assert!(
        collisions.len() < 25,
        "Unexpectedly high count of >0.85 Jaccard sibling collisions: {:?}",
        collisions
    );
}
