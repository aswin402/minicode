use minicode::agent::replay::{
    EvalAssertion, EvalCapsule, EvalSuiteReport, RecordedToolCall, ReplayHarness, SessionTape,
};
use minicode::config::Config;
use std::collections::BTreeMap;
use std::fs;
use tempfile::tempdir;

#[tokio::test]
async fn test_full_session_replay_with_tool_invocations() {
    let dir = tempdir().unwrap();
    let workspace = dir.path();

    // Setup a sample file in workspace
    let test_file = workspace.join("notes.txt");
    fs::write(&test_file, "Initial content line 1\n").unwrap();

    let mut tape = SessionTape::new("test_agent_simulation", "mock-agent-ultra");

    // Turn 1: Agent reads file
    tape.add_turn(
        1,
        "Read notes.txt".to_string(),
        "I read the notes file.".to_string(),
        vec![RecordedToolCall {
            id: "call_read_1".to_string(),
            name: "read_file".to_string(),
            arguments: serde_json::json!({ "path": "notes.txt" }),
            output: "Initial content line 1\n".to_string(),
            success: true,
        }],
    );

    // Turn 2: Agent writes file
    tape.add_turn(
        2,
        "Append line 2 to notes.txt".to_string(),
        "I wrote line 2.".to_string(),
        vec![RecordedToolCall {
            id: "call_write_2".to_string(),
            name: "write_file".to_string(),
            arguments: serde_json::json!({
                "path": "notes.txt",
                "content": "Initial content line 1\nLine 2 added\n"
            }),
            output: "Successfully wrote 36 bytes to notes.txt".to_string(),
            success: true,
        }],
    );

    // Save tape to disk and reload
    let tape_path = workspace.join("simulation.tape.jsonl");
    tape.save_to_file(&tape_path).unwrap();
    let reloaded_tape = SessionTape::load_from_file(&tape_path).unwrap();

    assert_eq!(reloaded_tape.turns.len(), 2);
    assert_eq!(reloaded_tape.name, "test_agent_simulation");

    // Run deterministic replay
    let config = Config::default();
    let report = ReplayHarness::run_replay(workspace, &reloaded_tape, config)
        .await
        .unwrap();

    assert!(
        report.passed,
        "Replay failed with discrepancies: {:?}",
        report.discrepancies
    );
    assert_eq!(report.passed_turns, 2);
    assert_eq!(report.matched_tool_calls, 2);
}

#[tokio::test]
async fn test_eval_capsule_pass_at_k_pass_pow_k_and_journal_roundtrip() {
    let dir = tempdir().unwrap();
    let workspace = dir.path();

    let mut setup_files = BTreeMap::new();
    setup_files.insert("notes.txt".to_string(), "Line 1\n".to_string());

    let mut tape = SessionTape::new("capsule_read_write", "mock-eval");
    tape.add_turn(
        1,
        "Read notes.txt and write summary.txt".to_string(),
        "Wrote summary.txt cleanly.".to_string(),
        vec![
            RecordedToolCall {
                id: "call_1".to_string(),
                name: "read_file".to_string(),
                arguments: serde_json::json!({ "path": "notes.txt" }),
                output: String::new(),
                success: true,
            },
            RecordedToolCall {
                id: "call_2".to_string(),
                name: "write_file".to_string(),
                arguments: serde_json::json!({
                    "path": "summary.txt",
                    "content": "Summary of Line 1\n"
                }),
                output: String::new(),
                success: true,
            },
        ],
    );

    let capsule = EvalCapsule {
        id: "read-write-capsule-v1".to_string(),
        description: "End-to-end isolated read/write verification".to_string(),
        setup_files,
        tape,
        assertions: vec![
            EvalAssertion::AllTurnsPassed,
            EvalAssertion::ToolSequenceMatches,
            EvalAssertion::NoToolFailures,
            EvalAssertion::FileContains {
                path: "summary.txt".to_string(),
                needle: "Summary of Line 1".to_string(),
            },
        ],
    };

    let capsule_path = workspace
        .join(".minicode/evals/capsules")
        .join("read-write-capsule-v1.json");
    capsule.save_to_file(&capsule_path).unwrap();

    let suite = ReplayHarness::run_workspace_capsules(workspace, 3, 2, Config::default())
        .await
        .unwrap();
    assert_eq!(suite.capsules_evaluated, 1);
    assert_eq!(suite.mean_pass_at_1, 1.0);
    assert_eq!(suite.mean_pass_at_k, 1.0);
    assert_eq!(suite.mean_pass_pow_k, 1.0);
    assert!(!suite.results[0].is_flaky());

    let journal = EvalSuiteReport::load_journal(workspace);
    assert_eq!(journal.len(), 1);
    assert_eq!(journal[0].capsule_id, "read-write-capsule-v1");
    assert!(suite.detect_regressions(&journal, 0.05).is_empty());
}
