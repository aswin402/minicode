use super::*;

#[test]
fn test_working_memory_lifecycle() {
    let temp_dir = std::env::temp_dir().join(format!("minicode_test_wm_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    assert!(!wm.has_active_plan());

    // Initialize plan
    let steps = vec![
        "Scaffold API endpoints".to_string(),
        "Write integration tests".to_string(),
        "Run cargo clippy".to_string(),
    ];
    wm.init_plan("Build v0.1.0 API", &steps).unwrap();
    assert!(wm.has_active_plan());

    // Read plan
    let plan = wm.read_plan().unwrap().unwrap();
    assert!(plan.contains("Build v0.1.0 API"));
    assert!(plan.contains("1. [>] Scaffold API endpoints"));

    // Append finding
    wm.append_finding("Discovered existing axum router in src/routes.rs")
        .unwrap();
    let findings = fs::read_to_string(wm.findings_path()).unwrap();
    assert!(findings.contains("axum router in src/routes.rs"));

    // Update progress & check box
    wm.update_progress("Scaffold API endpoints", "Completed")
        .unwrap();
    let updated_plan = wm.read_plan().unwrap().unwrap();
    assert!(updated_plan.contains("[x] Scaffold API endpoints"));

    // Prompt block formatting
    let block = wm.to_prompt_block();
    assert!(block.contains("<working_memory>"));

    // Archive plan
    let archived = wm.archive_plan().unwrap().unwrap();
    assert!(archived.exists());
    assert!(!wm.has_active_plan());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_senior_engineer_scratchpad_and_task_parsing() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_notes_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);

    // Scratchpad tests
    assert!(wm.read_notes().is_none());
    wm.append_note(
        NoteSection::Invariants,
        "Must use rustls-tls-webpki-roots for pure-Rust portability",
    )
    .unwrap();
    wm.append_note(
        NoteSection::NegativeKnowledge,
        "Do not use walkdir crate due to repository policy",
    )
    .unwrap();

    let notes = wm.read_notes().unwrap();
    assert!(notes.contains("Must use rustls-tls-webpki-roots"));
    assert!(notes.contains("Do not use walkdir crate"));

    // Test todo.md parsing
    let todo_path = temp_dir.join("todo.md");
    fs::write(
        &todo_path,
        "- [x] Task 1: Initialize AST Graph\n- [>] Task 2: Implement 4D Scorer\n- [ ] Task 3: Run Benchmarks\n",
    )
    .unwrap();

    let tasks = wm.read_parsed_tasks();
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[0].status, TaskItemStatus::Completed);
    assert_eq!(tasks[1].status, TaskItemStatus::InProgress);
    assert_eq!(tasks[2].status, TaskItemStatus::Pending);

    let block = wm.to_prompt_block();
    assert!(block.contains("<live_execution_plan>"));
    assert!(block.contains("✔ Task 1: Initialize AST Graph"));
    assert!(block.contains("▶ Task 2: Implement 4D Scorer"));
    assert!(block.contains("○ Task 3: Run Benchmarks"));
    assert!(block.contains("<senior_engineer_scratchpad>"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_roadmap_milestones_and_active_scoping() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_roadmap_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let todo_path = temp_dir.join("todo.md");

    // 1. Multi-phase file with Phase 1 done, Phase 2 in progress, Phase 3 pending
    let multi_phase_content = r#"
### Phase 140: MiniDev Runtime
- [x] 140.1: Process isolation
- [x] 140.2: Port scanner

### Phase 141: In-TUI Process Monitor
- [x] 141.1: Interactive modal
- [>] 141.2: Status indicators
- [ ] 141.3: Ring-buffer logs
- [ ] 141.4: Telemetry

### Phase 142: Two-Tier Plan
- [ ] 142.1: Scoped WorkingMemory
"#;
    fs::write(&todo_path, multi_phase_content).unwrap();

    let milestones = wm.read_roadmap_milestones();
    assert_eq!(milestones.len(), 3);

    // Phase 140
    assert_eq!(milestones[0].id, "Phase 140");
    assert_eq!(milestones[0].title, "MiniDev Runtime");
    assert_eq!(milestones[0].total_tasks, 2);
    assert_eq!(milestones[0].completed_tasks, 2);
    assert!(!milestones[0].is_active);

    // Phase 141 should be marked active because it has an InProgress task
    assert_eq!(milestones[1].id, "Phase 141");
    assert_eq!(milestones[1].total_tasks, 4);
    assert_eq!(milestones[1].completed_tasks, 1);
    assert_eq!(milestones[1].in_progress_tasks, 1);
    assert_eq!(milestones[1].pending_tasks, 2);
    assert!(milestones[1].is_active);

    // Phase 142
    assert!(!milestones[2].is_active);

    // Scoped active tasks should return Phase 141 only
    let (phase_label, active_tasks) = wm.read_active_phase_tasks();
    assert_eq!(
        phase_label,
        Some("Phase 141: In-TUI Process Monitor".to_string())
    );
    assert_eq!(active_tasks.len(), 4);
    assert_eq!(active_tasks[0].status, TaskItemStatus::Completed);
    assert_eq!(active_tasks[1].status, TaskItemStatus::InProgress);

    // 2. Mark all tasks completed: active tasks should return None
    let all_done_content = r#"
### Phase 140: MiniDev Runtime
- [x] 140.1: Process isolation
- [x] 140.2: Port scanner
"#;
    fs::write(&todo_path, all_done_content).unwrap();
    let (phase_label_done, active_tasks_done) = wm.read_active_phase_tasks();
    assert_eq!(phase_label_done, None);
    assert!(active_tasks_done.is_empty());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_update_progress_index_matching_and_auto_advancement() {
    let temp_dir = std::env::temp_dir().join(format!("minicode_test_adv_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "1. Setup environment".to_string(),
        "2. Implement backend service".to_string(),
        "3. Verify endpoints".to_string(),
    ];
    wm.init_plan("Test Service Pipeline", &steps).unwrap();

    let tasks = wm.read_parsed_tasks();
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[0].title, "Setup environment");
    assert_eq!(tasks[0].status, TaskItemStatus::InProgress);
    assert_eq!(tasks[1].status, TaskItemStatus::Pending);

    // 1. Update by 1-based index "1" to completed -> should auto-advance step 2 to InProgress!
    wm.update_progress("1", "completed").unwrap();
    let tasks_after_1 = wm.read_parsed_tasks();
    assert_eq!(tasks_after_1[0].status, TaskItemStatus::Completed);
    assert_eq!(tasks_after_1[1].status, TaskItemStatus::InProgress);
    assert_eq!(tasks_after_1[2].status, TaskItemStatus::Pending);

    // 2. Update by keyword "active" to completed -> should auto-advance step 3 to InProgress!
    wm.update_progress("active", "completed").unwrap();
    let tasks_after_2 = wm.read_parsed_tasks();
    assert_eq!(tasks_after_2[1].status, TaskItemStatus::Completed);
    assert_eq!(tasks_after_2[2].status, TaskItemStatus::InProgress);

    // 3. Update by title substring to completed
    wm.update_progress("Verify endpoints", "completed").unwrap();
    let tasks_after_3 = wm.read_parsed_tasks();
    assert_eq!(tasks_after_3[2].status, TaskItemStatus::Completed);

    // 4. Update non-existent step -> must return helpful error
    let err = wm.update_progress("non_existent_step_xyz", "completed");
    assert!(err.is_err());
    let err_msg = err.unwrap_err().to_string();
    assert!(err_msg.contains("No matching task step found"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_update_progress_space_normalization_and_leading_index() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_norm_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Research components".to_string(),
        "Set up structure".to_string(),
        "Build navbar".to_string(),
        "Build hero".to_string(),
        "Build features".to_string(),
        "Build pricing".to_string(),
        "Build testimonials".to_string(),
        "Build contact".to_string(),
        "Add footer".to_string(),
        "Test and verify all components render correctly".to_string(),
    ];
    wm.init_plan("NovaCode Landing", &steps).unwrap();

    // Verify canonical todo.md was created in minikit_docs/core/todo.md
    let canonical_todo = temp_dir.join("minikit_docs").join("core").join("todo.md");
    assert!(canonical_todo.exists());

    // 1. Update with status "In Progress" (with space) on "10. Test and verify all components render correctly"
    wm.update_progress(
        "10. Test and verify all components render correctly",
        "In Progress",
    )
    .unwrap();

    let tasks = wm.read_parsed_tasks();
    assert_eq!(tasks.len(), 10);
    assert_eq!(tasks[9].status, TaskItemStatus::InProgress);

    // 2. Update with status "Completed"
    wm.update_progress(
        "10. Test and verify all components render correctly",
        "Completed",
    )
    .unwrap();
    let tasks2 = wm.read_parsed_tasks();
    assert_eq!(tasks2[9].status, TaskItemStatus::Completed);

    // 3. Test invalid status produces clear error
    let err = wm.update_progress("1", "unknown_bogus_status");
    assert!(err.is_err());
    let err_msg = err.unwrap_err().to_string();
    assert!(err_msg.contains("Invalid task status"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_read_active_plan_summary_all_completed() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_summary_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Initial setup".to_string(),
        "Core implementation".to_string(),
        "Unit tests".to_string(),
        "Verification and docs".to_string(),
    ];
    wm.init_plan("Test Plan", &steps).unwrap();

    // Mark all 4 steps completed
    for step in &steps {
        wm.update_progress(step, "completed").unwrap();
    }

    // Active plan summary must report 4/4 completed, active_task: None, and all tasks completed
    let summary = wm
        .read_active_plan_summary()
        .expect("Summary must exist when milestones are present");
    assert_eq!(summary.total_tasks, 4);
    assert_eq!(summary.completed_tasks, 4);
    assert_eq!(summary.in_progress_tasks, 0);
    assert_eq!(summary.pending_tasks, 0);
    assert_eq!(summary.active_task, None);
    assert_eq!(summary.tasks.len(), 4);
    for t in &summary.tasks {
        assert_eq!(t.status, TaskItemStatus::Completed);
    }

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_reconcile_workspace_tasks_dynamic_deliverables() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_reconcile_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Create index.html — semantic HTML structure".to_string(),
        "Create styles.css — dark cyber theme and layout".to_string(),
        "Create main.js — terminal preview simulation and animations".to_string(),
        "Verify responsive layout in browser".to_string(),
    ];
    wm.init_plan("Landing Page Plan", &steps).unwrap();

    // Initially no files exist -> 0 reconciled
    let count0 = wm.reconcile_workspace_tasks(&[]);
    assert_eq!(count0, 0);

    // Write index.html to disk
    fs::write(temp_dir.join("index.html"), "<!DOCTYPE html><html></html>").unwrap();
    let count1 = wm.reconcile_workspace_tasks(&["index.html".to_string()]);
    assert_eq!(count1, 1);

    let tasks1 = wm.read_parsed_tasks();
    assert_eq!(tasks1[0].status, TaskItemStatus::Completed);
    assert_eq!(tasks1[1].status, TaskItemStatus::InProgress);

    // Now write styles.css and main.js to disk
    fs::write(temp_dir.join("styles.css"), "body { margin: 0; }").unwrap();
    fs::write(temp_dir.join("main.js"), "console.log('ready');").unwrap();

    // Turn ends with main.js modified -> reconciles tasks 2 and 3!
    let count2 = wm.reconcile_workspace_tasks(&["styles.css".to_string(), "main.js".to_string()]);
    assert_eq!(count2, 2);

    let tasks2 = wm.read_parsed_tasks();
    assert_eq!(tasks2[0].status, TaskItemStatus::Completed);
    assert_eq!(tasks2[1].status, TaskItemStatus::Completed);
    assert_eq!(tasks2[2].status, TaskItemStatus::Completed);
    assert_eq!(tasks2[3].status, TaskItemStatus::InProgress);

    // Explicit verification step requires update_progress (no silent background auto-completion)
    wm.update_progress("Verify responsive layout in browser", "completed")
        .unwrap();

    let final_tasks = wm.read_parsed_tasks();
    assert_eq!(final_tasks.len(), 4);
    assert_eq!(final_tasks[0].status, TaskItemStatus::Completed);
    assert_eq!(final_tasks[1].status, TaskItemStatus::Completed);
    assert_eq!(final_tasks[2].status, TaskItemStatus::Completed);
    assert_eq!(final_tasks[3].status, TaskItemStatus::Completed);

    let summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary.total_tasks, 4);
    assert_eq!(summary.completed_tasks, 4);
    assert_eq!(summary.in_progress_tasks, 0);
    assert_eq!(summary.pending_tasks, 0);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_reconcile_workspace_tasks_semantic_and_single_step() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_reconcile_semantic_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold project structure".to_string(),
        "Implement modern hero component in src/Hero.tsx".to_string(),
        "Verify all features".to_string(),
    ];
    wm.init_plan("Semantic Plan", &steps).unwrap();

    // 1. Scaffolding task matched by package.json creation
    fs::write(temp_dir.join("package.json"), "{}").unwrap();
    let c1 = wm.reconcile_workspace_tasks(&["package.json".to_string()]);
    assert_eq!(c1, 1);
    let tasks = wm.read_parsed_tasks();
    assert_eq!(tasks[0].status, TaskItemStatus::Completed);
    assert_eq!(tasks[1].status, TaskItemStatus::InProgress);

    // 2. Candidate file src/Hero.tsx created -> reconciles hero component
    let src_dir = temp_dir.join("src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("Hero.tsx"), "export const Hero = () => null;").unwrap();
    let c2 = wm.reconcile_workspace_tasks(&["src/Hero.tsx".to_string()]);
    assert_eq!(c2, 1);
    let tasks_after_hero = wm.read_parsed_tasks();
    assert_eq!(tasks_after_hero[0].status, TaskItemStatus::Completed);
    assert_eq!(tasks_after_hero[1].status, TaskItemStatus::Completed);
    assert_eq!(tasks_after_hero[2].status, TaskItemStatus::InProgress);

    // 3. Verification task completed explicitly
    wm.update_progress("Verify all features", "completed")
        .unwrap();

    let final_tasks = wm.read_parsed_tasks();
    assert_eq!(final_tasks[0].status, TaskItemStatus::Completed);
    assert_eq!(final_tasks[1].status, TaskItemStatus::Completed);
    assert_eq!(final_tasks[2].status, TaskItemStatus::Completed);

    let summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary.total_tasks, 3);
    assert_eq!(summary.completed_tasks, 3);
    assert_eq!(summary.in_progress_tasks, 0);
    assert_eq!(summary.pending_tasks, 0);

    let progress_content = fs::read_to_string(wm.progress_path()).unwrap();
    assert!(progress_content.contains("- Status: Completed (100%)"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_two_tier_planning_architecture_and_switching() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_two_tier_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Setup Tailwind and icons in src/index.css".to_string(),
        "Build Navbar in src/components/Navbar.tsx".to_string(),
    ];
    let milestones = vec![
        "Core UI Components".to_string(),
        "Interactive States & Polish".to_string(),
    ];
    let architecture = "# Blueprint\nTop-to-bottom architecture.";

    wm.init_two_tier_plan(
        "Two-Tier Web App",
        &steps,
        Some(architecture),
        Some(&milestones),
    )
    .unwrap();

    // 1. Verify implementation.md was written
    let impl_file = wm.canonical_implementation_path();
    assert!(impl_file.exists());
    let impl_content = fs::read_to_string(&impl_file).unwrap();
    assert!(impl_content.contains("# Blueprint"));

    // 2. Verify todo.md was written with roadmap milestones
    let todo_file = wm.canonical_todo_path();
    assert!(todo_file.exists());
    let todo_content = fs::read_to_string(&todo_file).unwrap();
    assert!(todo_content.contains("Core UI Components"));
    assert!(todo_content.contains("Interactive States & Polish"));

    // 3. While tactical tasks are pending in task_plan.md, read_active_plan_summary returns the tactical steps
    let summary1 = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary1.total_tasks, 2);
    assert_eq!(summary1.completed_tasks, 0);

    // 4. Complete first tactical step
    wm.update_progress("Setup Tailwind and icons in src/index.css", "completed")
        .unwrap();
    let summary2 = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary2.completed_tasks, 1);

    // 5. Complete second tactical step -> all tactical steps in task_plan.md are now done!
    wm.update_progress("Build Navbar in src/components/Navbar.tsx", "completed")
        .unwrap();

    // 6. After tactical tasks complete, milestone 1 in todo.md was marked completed [x],
    // and summary switches to displaying the roadmap milestones (showing Phase 2 next)!
    let summary3 = wm.read_active_plan_summary().unwrap();
    assert!(
        summary3.phase_label.contains("Phase 2")
            || summary3.phase_label.contains("Interactive States")
            || summary3.phase_label.contains("Two-Tier")
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_update_progress_auto_bootstrap_when_no_plan() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_auto_bootstrap_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    // Initially no plan exists
    assert!(wm.read_parsed_tasks().is_empty());

    // Calling update_progress directly should auto-bootstrap the plan and mark step completed
    let res = wm.update_progress("1. Initial scaffold of project", "completed");
    assert!(res.is_ok());

    let tasks = wm.read_parsed_tasks();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].status, TaskItemStatus::Completed);

    let progress_content = fs::read_to_string(wm.progress_path()).unwrap();
    assert!(progress_content.contains("- Status: Completed (100%)"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_reconcile_in_file_html_sections_and_bulk_remaining() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_html_sections_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold project and core files".to_string(),
        "Build Hero section with terminal preview".to_string(),
        "Build Philosophy section".to_string(),
        "Build Autonomous Swarm section".to_string(),
        "Final testing and verification".to_string(),
    ];
    wm.init_plan("Landing Page Plan", &steps).unwrap();

    // Write index.html containing semantic section IDs/comments
    let html_content = r#"<!DOCTYPE html>
<html>
<head><title>minicode</title></head>
<body>
  <!-- HERO -->
  <section id="hero" class="hero"><h1>Hero</h1></section>
  <!-- PHILOSOPHY -->
  <section id="philosophy"><h2>Philosophy</h2></section>
  <!-- SWARM -->
  <section id="swarm"><h2>Swarm</h2></section>
</body>
</html>"#;
    fs::write(temp_dir.join("index.html"), html_content).unwrap();

    // Reconcile workspace tasks against index.html (verifies active deliverable without silent skips)
    let reconciled = wm.reconcile_workspace_tasks(&["index.html".to_string()]);
    assert!(
        reconciled >= 1,
        "Expected at least 1 task reconciled for active deliverable, got {}",
        reconciled
    );

    let tasks = wm.read_parsed_tasks();
    assert_eq!(tasks[0].status, TaskItemStatus::Completed);

    // Verify bulk completion via "remaining" is strictly rejected
    let res = wm.update_progress("remaining", "completed");
    assert!(res.is_err(), "Bulk completion must be rejected");

    // Complete remaining tasks individually
    for idx in 2..=5 {
        let res = wm.update_progress(&idx.to_string(), "completed");
        assert!(res.is_ok());
    }

    let final_tasks = wm.read_parsed_tasks();
    assert_eq!(final_tasks[4].status, TaskItemStatus::Completed);
    let summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary.completed_tasks, 5);
    assert_eq!(summary.total_tasks, 5);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_init_tactical_subplan_and_archive_completion() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_tactical_subplan_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let macro_tasks = vec![
        "Create landing page hero section".to_string(),
        "Build interactive bento features".to_string(),
    ];
    wm.init_plan("Landing Page", &macro_tasks).unwrap();

    // Decompose active task 1 into tactical sub-steps via init_tactical_subplan
    let sub_steps = vec![
        "Check theme tokens in index.css".to_string(),
        "Implement HeroSection.tsx with terminal preview".to_string(),
    ];
    wm.init_tactical_subplan("Create landing page hero section", &sub_steps)
        .unwrap();

    let summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary.total_tasks, 2);
    assert_eq!(summary.completed_tasks, 0);
    assert_eq!(
        summary.active_task.as_deref(),
        Some("Check theme tokens in index.css")
    );
    // Verify Tier-1 macro tasks are preserved in summary.tasks with Tier-2 sub_tasks nested under task 0
    assert_eq!(summary.tasks.len(), 2);
    assert_eq!(summary.tasks[0].title, "Create landing page hero section");
    assert_eq!(summary.tasks[0].sub_tasks.len(), 2);
    assert_eq!(
        summary.tasks[0].sub_tasks[0].title,
        "Check theme tokens in index.css"
    );
    assert_eq!(
        summary.tasks[0].sub_tasks[1].title,
        "Implement HeroSection.tsx with terminal preview"
    );
    assert_eq!(summary.tasks[1].title, "Build interactive bento features");
    assert!(summary.tasks[1].sub_tasks.is_empty());

    // Complete sub-step 1 -> macro task 1 in todo.md must remain [>]
    wm.update_progress("1", "completed").unwrap();
    let todo_mid = fs::read_to_string(wm.canonical_todo_path()).unwrap();
    assert!(todo_mid.contains("- [>] Create landing page hero section"));

    // Complete sub-step 2 -> macro task 1 in todo.md becomes [x] and macro task 2 becomes [>]
    wm.update_progress("2", "completed").unwrap();
    let todo_after = fs::read_to_string(wm.canonical_todo_path()).unwrap();
    assert!(todo_after.contains("- [x] Create landing page hero section"));
    assert!(todo_after.contains("- [>] Build interactive bento features"));

    // Archive plan -> all remaining tasks in todo.md become [x]
    wm.archive_plan().unwrap();
    let todo_final = fs::read_to_string(wm.canonical_todo_path()).unwrap();
    assert!(todo_final.contains("- [x] Create landing page hero section"));
    assert!(todo_final.contains("- [x] Build interactive bento features"));
    assert!(!todo_final.contains("[>]"));
    assert!(!todo_final.contains("[ ]"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest54_direct_plan_sync_and_stem_reconciliation() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest54_sync_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold static-website foundation".to_string(),
        "Build navigation bar with links and CTA".to_string(),
        "Build hero section with terminal preview animation".to_string(),
        "Build 6-feature bento grid".to_string(),
        "Verify and build production bundle".to_string(),
    ];
    let milestones = vec![
        "Foundation & Structure".to_string(),
        "Hero Section".to_string(),
        "Bento Features".to_string(),
        "Verification".to_string(),
    ];
    wm.init_two_tier_plan("WarpFlow Landing", &steps, None, Some(&milestones))
        .unwrap();

    // 1. Reconcile stack choice when user selects react-vite
    wm.reconcile_stack_choice("react-vite");
    let plan_text = wm.read_task_plan().unwrap().unwrap();
    assert!(plan_text.contains("Scaffold react-vite foundation"));
    assert!(!plan_text.contains("static-website"));

    // 2. Reconcile step 1 via package.json
    fs::write(temp_dir.join("package.json"), "{}").unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["package.json".to_string()]),
        1
    );

    // 3. Reconcile steps 2, 3, 4 via CamelCase component stems (no literal filenames in step titles)
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Navbar.tsx".to_string()]),
        1
    );
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Hero.tsx".to_string()]),
        1
    );
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/FeaturesBento.tsx".to_string()]),
        1
    );

    // 4. Complete final step 5 -> both task_plan.md and todo.md must be 5/5 (100%), never jumping backward to 1/4!
    wm.update_progress("5", "completed").unwrap();
    let summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary.total_tasks, 5);
    assert_eq!(summary.completed_tasks, 5);
    assert_eq!(summary.in_progress_tasks, 0);
    assert_eq!(summary.pending_tasks, 0);

    let todo_final = fs::read_to_string(wm.canonical_todo_path()).unwrap();
    assert!(!todo_final.contains("[>]"));
    assert!(!todo_final.contains("[ ]"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest58_html_write_does_not_complete_css_js_or_verify_steps() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest58_sync_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Create index.html with all sections (navbar, hero, features bento, latency comparison, pricing, footer)".to_string(),
        "Create styles.css with design tokens and component styles".to_string(),
        "Create app.js with interactive latency comparison animation".to_string(),
        "Verify with browser_navigate and browser_screenshot".to_string(),
    ];
    wm.init_plan("PulseDB Landing", &steps).unwrap();

    // Write index.html containing <nav>, <section id="comparison">, etc. (>= 25 lines)
    let mut html_lines = vec![
        "<!DOCTYPE html>".to_string(),
        "<html><body>".to_string(),
        "<nav>PulseDB</nav>".to_string(),
        "<section id=\"comparison\">Comparison</section>".to_string(),
        "<footer>Footer</footer>".to_string(),
    ];
    for i in 0..25 {
        html_lines.push(format!("<!-- line {} -->", i));
    }
    html_lines.push("</body></html>".to_string());
    fs::write(temp_dir.join("index.html"), html_lines.join("\n")).unwrap();

    // Reconciling index.html MUST only complete Step 1, never Steps 2, 3, or 4!
    let completed_count = wm.reconcile_workspace_tasks(&["index.html".to_string()]);
    assert_eq!(completed_count, 1);

    let summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary.completed_tasks, 1);
    assert_eq!(summary.in_progress_tasks, 1);
    assert_eq!(summary.pending_tasks, 2);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest69_stem_morphology_acronym_and_archive_suppression() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest69_sync_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Architecture pipeline: Build multi-layer execution diagram".to_string(),
        "Security & Sandbox section: Build secure isolation cards".to_string(),
        "Final CTA & Footer: Build call-to-action banner and archive plan".to_string(),
    ];
    wm.init_plan("Minicode Landing", &steps).unwrap();

    // 1. ArchitectureSection.tsx must NOT collide with "archive" in task 3
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/ArchitectureSection.tsx".to_string()]),
        1
    );
    // 2. SecuritySection.tsx must match "Security" / "secure" in task 2 via morphological root ("secur")
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/SecuritySection.tsx".to_string()]),
        1
    );
    // 3. CTASection.tsx must split uppercase acronym boundary ("CTASection" -> ["cta"]) and match task 3
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/CTASection.tsx".to_string()]),
        1
    );

    // 4. Archive plan -> read_active_plan_summary() must return None and to_prompt_block() must omit <live_execution_plan>
    wm.archive_plan().unwrap();
    assert!(wm.read_active_plan_summary().is_none());
    let prompt_block = wm.to_prompt_block();
    assert!(!prompt_block.contains("<live_execution_plan>"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_multi_candidate_reconciliation_and_active_double_step_guard() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_multi_candidate_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();

    // 1. Verify glued conjunction/action prefixes are normalized
    let extracted = WorkingMemory::extract_candidate_files(
        "Build InteractivePlayground.tsx andWorkflowSteps.tsx andCTABanner.tsx",
    );
    assert_eq!(
        extracted,
        vec![
            "InteractivePlayground.tsx".to_string(),
            "WorkflowSteps.tsx".to_string(),
            "CTABanner.tsx".to_string()
        ]
    );

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Build Navbar.tsx and Hero.tsx".to_string(),
        "Build LogoBar.tsx and FeaturesBento.tsx".to_string(),
        "Assemble all sections in src/App.tsx".to_string(),
    ];
    wm.init_plan("Landing Page Plan", &steps).unwrap();

    // Writing only Navbar.tsx must NOT complete Step 1 yet
    fs::write(
        temp_dir.join("src/components/Navbar.tsx"),
        "export const Navbar = () => <nav />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Navbar.tsx".to_string()]),
        0
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 0);

    // Writing Hero.tsx completes Step 1 (since both Navbar.tsx and Hero.tsx now exist) and promotes Step 2 to [>]
    fs::write(
        temp_dir.join("src/components/Hero.tsx"),
        "export const Hero = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Hero.tsx".to_string()]),
        1
    );
    let summary_after_step1 = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary_after_step1.completed_tasks, 1);
    assert_eq!(
        summary_after_step1.active_task.as_deref(),
        Some("Build LogoBar.tsx and FeaturesBento.tsx")
    );

    // Calling update_progress("active", "completed") right after auto-advancement when Step 2's
    // deliverables (LogoBar.tsx, FeaturesBento.tsx) do NOT exist yet must be an idempotent no-op!
    wm.update_progress("active", "completed").unwrap();
    let summary_guarded = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary_guarded.completed_tasks, 1);
    assert_eq!(
        summary_guarded.active_task.as_deref(),
        Some("Build LogoBar.tsx and FeaturesBento.tsx")
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_bipartite_best_owner_and_clause_coverage() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_bipartite_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Build Browser Automation HUD section: simulated headless Chrome viewport".to_string(),
        "Build Comparison table + Architectural Principles + Final CTA: structured vs-table and cards".to_string(),
        "Typecheck, lint, production build, browser screenshots at 1440px and 375px, and visual QA verification".to_string(),
    ];
    wm.init_plan("Minicode Landing", &steps).unwrap();

    // 1. Write BrowserHud.tsx -> completes Step 1
    fs::write(
        temp_dir.join("src/components/BrowserHud.tsx"),
        "export const BrowserHud = () => <div />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/BrowserHud.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::Completed);
    assert_eq!(wm.read_parsed_tasks()[1].status, TaskItemStatus::InProgress);
    assert_eq!(wm.read_parsed_tasks()[2].status, TaskItemStatus::Pending);

    // 2. Re-editing BrowserHud.tsx must NOT spill over to complete Step 3 ("...browser screenshots...")
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/BrowserHud.tsx".to_string()]),
        0
    );
    assert_eq!(wm.read_parsed_tasks()[2].status, TaskItemStatus::Pending);

    // 3. Writing only Comparison.tsx must NOT complete multi-clause Step 2 yet
    fs::write(
        temp_dir.join("src/components/Comparison.tsx"),
        "export const Comparison = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Comparison.tsx".to_string()]),
        0
    );
    assert_eq!(wm.read_parsed_tasks()[1].status, TaskItemStatus::InProgress);

    // 4. Writing Principles.tsx covers clause 2 of 3; Step 2 still waits for Final CTA
    fs::write(
        temp_dir.join("src/components/Principles.tsx"),
        "export const Principles = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Principles.tsx".to_string()]),
        0
    );
    assert_eq!(wm.read_parsed_tasks()[1].status, TaskItemStatus::InProgress);

    // 5. Writing FinalCta.tsx covers clause 3 of 3 -> all clauses covered, Step 2 completes!
    fs::write(
        temp_dir.join("src/components/FinalCta.tsx"),
        "export const FinalCta = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/FinalCta.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[1].status, TaskItemStatus::Completed);
    assert_eq!(wm.read_parsed_tasks()[2].status, TaskItemStatus::InProgress);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_trailing_dot_and_shorthand_subpath_reconciliation() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_subpath_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/dag")).unwrap();

    let extracted = WorkingMemory::extract_candidate_files(
        "Implement Architecture, Swarm, and Council in src/components/Architecture.tsx, sections/Swarm.tsx, and src/components/Council.tsx.",
    );
    assert_eq!(
        extracted,
        vec![
            "src/components/Architecture.tsx".to_string(),
            "sections/Swarm.tsx".to_string(),
            "src/components/Council.tsx".to_string(),
        ]
    );

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Swarm DAG + council + code intelligence: src/components/dag/SwarmDag.tsx + sections/Swarm.tsx, sections/Council.tsx, sections/CodeIntelligence.tsx.".to_string(),
        "Verify build".to_string(),
    ];
    wm.init_plan("Swiss Spec Landing", &steps).unwrap();

    for rel in [
        "src/components/dag/SwarmDag.tsx",
        "src/components/sections/Swarm.tsx",
        "src/components/sections/Council.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const X = 1;").unwrap();
        assert_eq!(wm.reconcile_workspace_tasks(&[rel.to_string()]), 0);
    }

    // Writing the 4th deliverable completes Step 1 via component-suffix matching (`sections/*.tsx`)
    fs::write(
        temp_dir.join("src/components/sections/CodeIntelligence.tsx"),
        "export const CodeIntelligence = 1;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/sections/CodeIntelligence.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::Completed);
    assert!(wm
        .format_remaining_tasks_hint()
        .contains("1/2 tasks `[x]` Completed"));
    assert!(wm
        .format_remaining_tasks_hint()
        .contains("#2 \"Verify build\""));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_multi_word_initialism_cta_reconciliation() {
    let tokens = WorkingMemory::split_identifier_stem_tokens(
        "src/components/landing/sections/CallToAction.tsx",
    );
    assert_eq!(
        tokens,
        vec!["call".to_string(), "action".to_string(), "cta".to_string()]
    );

    let temp_dir = std::env::temp_dir().join(format!("minicode_test_cta_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Build Principles ('Built for serious engineering') + Social proof placeholders + CTA + Footer".to_string(),
        "Verify: bun run build, lint, then browser screenshots at 1440/768/390 and fix layout issues".to_string(),
    ];
    wm.init_plan("Landing Page Plan", &steps).unwrap();

    for rel in [
        "src/components/Principles.tsx",
        "src/components/SocialProof.tsx",
        "src/components/CallToAction.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const C = () => <section />;").unwrap();
        assert_eq!(wm.reconcile_workspace_tasks(&[rel.to_string()]), 0);
    }

    // Writing Footer.tsx completes all 4 clauses (Principles + SocialProof + CallToAction ("CTA") + Footer)
    fs::write(
        temp_dir.join("src/components/Footer.tsx"),
        "export const Footer = () => <footer />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Footer.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::Completed);
    assert!(wm
        .format_remaining_tasks_hint()
        .contains("(already `[x]`: #1 — do not re-update)"));
    assert!(wm
        .format_remaining_tasks_hint()
        .contains("Remaining uncompleted step(s): #2"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_parenthetical_conjunction_in_heading_clauses_reconciliation() {
    let clauses = WorkingMemory::split_heading_clauses(
        "modessection (tui + headless ndjson) + comparisonsection (feature matrix)",
    );
    assert_eq!(
        clauses,
        vec!["modessection".to_string(), "comparisonsection".to_string()]
    );

    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_paren_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "ModesSection (TUI + headless NDJSON) + ComparisonSection (feature matrix)".to_string(),
        "Verify build and responsive screenshots".to_string(),
    ];
    wm.init_plan("Landing Page Plan", &steps).unwrap();

    fs::write(
        temp_dir.join("src/components/ModesSection.tsx"),
        "export const ModesSection = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/ModesSection.tsx".to_string()]),
        0
    );

    fs::write(
        temp_dir.join("src/components/ComparisonSection.tsx"),
        "export const ComparisonSection = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/ComparisonSection.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::Completed);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_reconcile_section_wrapper_does_not_prematurely_complete_multi_clause_step() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_minitest48_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Build Hero section + interactive terminal".to_string(),
        "Build Philosophy, Architecture, and Swarm sections".to_string(),
    ];
    wm.init_plan("Minicode Landing", &steps).unwrap();

    // Generic layout wrapper `Section.tsx` + `TerminalSession.tsx` must NOT complete Step 1 before `Hero.tsx` exists!
    fs::write(
        temp_dir.join("src/components/Section.tsx"),
        "export const Section = () => <section />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/sections/TerminalSession.tsx"),
        "export const TerminalSession = () => <div />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&[
            "src/components/Section.tsx".to_string(),
            "src/components/sections/TerminalSession.tsx".to_string(),
        ]),
        0
    );
    assert_ne!(wm.read_parsed_tasks()[0].status, TaskItemStatus::Completed);

    // Once Hero.tsx is created, Step 1 completes!
    fs::write(
        temp_dir.join("src/components/sections/Hero.tsx"),
        "export const Hero = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/sections/Hero.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::Completed);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest49_codeblock_does_not_prematurely_complete_code_intelligence() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_minitest49_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components/landing")).unwrap();
    fs::create_dir_all(temp_dir.join("src/sections")).unwrap();
    fs::create_dir_all(temp_dir.join("minikit_docs/core")).unwrap();
    fs::write(
        temp_dir.join("minikit_docs/core/prd.md"),
        "- [ ] **Objective 1**: Core system functionality.\n",
    )
    .unwrap();
    fs::write(
        temp_dir.join("minikit_docs/core/implementation.md"),
        "---\nstatus: active\n---\n",
    )
    .unwrap();
    fs::write(
        temp_dir.join("minikit_docs/core/design.md"),
        "---\ncolors:\n  primary: \"#5e6ad2\"\n---\n| `{colors.primary}` | `#5e6ad2` |\n",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/index.css"),
        "@theme {\n  --color-signal: #1fd1c0;\n  --color-signal-dim: #148a7e;\n}\n",
    )
    .unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Shared primitives: Section wrapper, Eyebrow, GlowCard, Reveal motion wrapper, Button"
            .to_string(),
        "Code Intelligence section: AST/CodeGraph/PageRank visualization".to_string(),
    ];
    wm.init_plan("minicode landing page", &steps).unwrap();

    // Creating `src/components/landing/CodeBlock.tsx` during Step 1 must NOT complete Step 2 ("Code Intelligence section")!
    fs::write(
        temp_dir.join("src/components/landing/CodeBlock.tsx"),
        "export const CodeBlock = () => <pre />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/landing/CodeBlock.tsx".to_string()]),
        0
    );
    assert_ne!(wm.read_parsed_tasks()[1].status, TaskItemStatus::Completed);

    // Creating `src/sections/CodeIntelligence.tsx` completes Step 2!
    fs::write(
        temp_dir.join("src/sections/CodeIntelligence.tsx"),
        "export const CodeIntelligence = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/sections/CodeIntelligence.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[1].status, TaskItemStatus::Completed);

    // Completing Step 1 brings plan to 100% and automatically syncs prd.md and implementation.md!
    wm.update_progress("1", "Completed").unwrap();
    let prd = fs::read_to_string(temp_dir.join("minikit_docs/core/prd.md")).unwrap();
    assert!(prd.contains("- [x] **Objective 1**"));
    let impl_doc =
        fs::read_to_string(temp_dir.join("minikit_docs/core/implementation.md")).unwrap();
    assert!(impl_doc.contains("status: completed"));
    let design_doc = fs::read_to_string(temp_dir.join("minikit_docs/core/design.md")).unwrap();
    assert!(design_doc.contains("primary: \"#1fd1c0\""));
    assert!(design_doc.contains("| `{colors.primary}` | `#1fd1c0` |"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_multi_step_hierarchical_substeps_persistence_and_auto_promotion() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_hier_substeps_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "1. Design tokens & shared primitives".to_string(),
        "2. Create Hero section".to_string(),
        "3. Build Code Intelligence section".to_string(),
    ];
    let step_substeps = vec![
        Vec::new(),
        vec![
            "Define Hero layout grid and typography hierarchy".to_string(),
            "Build interactive TerminalPreview sub-component".to_string(),
            "Assemble HeroSection.tsx with CTA buttons and badge".to_string(),
        ],
        vec![
            "Build CodeGraph visualization".to_string(),
            "Wire AST zoom controls".to_string(),
        ],
    ];

    wm.init_two_tier_plan_with_substeps("Landing Page", &steps, &step_substeps, None, None)
        .unwrap();

    // Verify all nested substeps for Steps 2 and 3 are persisted indented in canonical todo.md
    let todo_initial = fs::read_to_string(wm.canonical_todo_path()).unwrap();
    assert!(todo_initial.contains("  - [ ] Define Hero layout grid and typography hierarchy"));
    assert!(todo_initial.contains("  - [ ] Wire AST zoom controls"));
    assert!(!wm.is_tactical_subplan());

    // Completing Step 1 promotes Step 2 to `[>]` AND auto-activates Step 2's Tier-2 tactical sub-plan!
    wm.update_progress("1", "completed").unwrap();
    assert!(wm.is_tactical_subplan());
    let summary_step2 = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary_step2.tasks.len(), 3);
    assert_eq!(summary_step2.tasks[0].status, TaskItemStatus::Completed);
    assert_eq!(summary_step2.tasks[1].status, TaskItemStatus::InProgress);
    assert_eq!(summary_step2.tasks[1].sub_tasks.len(), 3);
    assert_eq!(
        summary_step2.active_task.as_deref(),
        Some("Define Hero layout grid and typography hierarchy")
    );

    // Completing all 3 substeps of Step 2 marks Step 2 `[x]`, promotes Step 3 to `[>]`,
    // and auto-activates Step 3's 2 substeps!
    wm.update_progress("1", "completed").unwrap();
    wm.update_progress("2", "completed").unwrap();
    wm.update_progress("3", "completed").unwrap();

    let summary_step3 = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary_step3.tasks[0].status, TaskItemStatus::Completed);
    assert_eq!(summary_step3.tasks[1].status, TaskItemStatus::Completed);
    assert_eq!(summary_step3.tasks[2].status, TaskItemStatus::InProgress);
    assert_eq!(summary_step3.tasks[2].sub_tasks.len(), 2);
    assert_eq!(
        summary_step3.active_task.as_deref(),
        Some("Build CodeGraph visualization")
    );

    // Completing Step 3's 2 substeps finishes the entire two-tier roadmap (100%)
    wm.update_progress("1", "completed").unwrap();
    wm.update_progress("2", "completed").unwrap();
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest50_colon_enumerated_sections_reconcile_and_sdd_archive() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest50_reconcile_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Core engineering sections: Philosophy (zero bloat, pure Rust), Performance (benchmarks & resource gauges), Swarm (DAG & Boomerang visualization)".to_string(),
        "Context & safety sections: ContextArchitecture (CodeGraph + PageRank + Memory tiers), SecurityGovernance (sandbox, verification barrier, SkillSpector)".to_string(),
    ];
    wm.init_plan("minicode Premium Landing Page", &steps)
        .unwrap();

    // Creating 2 of 3 sections for Step 1 must NOT prematurely mark Step 1 completed
    fs::write(
        temp_dir.join("src/components/sections/Philosophy.tsx"),
        "export const Philosophy = () => <section />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/sections/Performance.tsx"),
        "export const Performance = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&[
            "src/components/sections/Philosophy.tsx".to_string(),
            "src/components/sections/Performance.tsx".to_string(),
        ]),
        0
    );
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::InProgress);

    // Creating the 3rd section (`Swarm.tsx`) completes Step 1 and promotes Step 2 to `[>]`!
    fs::write(
        temp_dir.join("src/components/sections/Swarm.tsx"),
        "export const Swarm = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/sections/Swarm.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::Completed);
    assert_eq!(wm.read_parsed_tasks()[1].status, TaskItemStatus::InProgress);

    // Creating CamelCase/PascalCase `ContextArchitecture.tsx` + `SecurityGovernance.tsx` completes Step 2!
    fs::write(
        temp_dir.join("src/components/sections/ContextArchitecture.tsx"),
        "export const ContextArchitecture = () => <section />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/sections/SecurityGovernance.tsx"),
        "export const SecurityGovernance = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&[
            "src/components/sections/ContextArchitecture.tsx".to_string(),
            "src/components/sections/SecurityGovernance.tsx".to_string(),
        ]),
        1
    );
    assert!(wm.is_all_project_tasks_completed());

    // Simulate SDD spec directory `.minicode/sdd/task-plan-minicode-premium-landing-page/progress.md`
    let sdd_slug_dir = temp_dir
        .join(".minicode")
        .join("sdd")
        .join("task-plan-minicode-premium-landing-page");
    fs::create_dir_all(&sdd_slug_dir).unwrap();
    fs::write(
        sdd_slug_dir.join("progress.md"),
        "## Verification Evidence\nAll 4 gates passed.",
    )
    .unwrap();

    let started = std::time::SystemTime::now();
    let archive_path = wm.archive_plan().unwrap().expect("archived plan path");
    let archived_md = fs::read_to_string(&archive_path).unwrap();
    assert!(archived_md.contains("All 4 gates passed."));
    assert!(
        !temp_dir.join(".minicode").join("sdd").exists(),
        ".minicode/sdd must be folded into archive and cleaned up on archive_plan"
    );
    assert_eq!(
        wm.recent_or_active_plan_goal(Some(started)).as_deref(),
        Some("minicode Premium Landing Page")
    );
    // Future turn starting after archive must NOT reuse stale archived plan goal
    let future_turn = started + std::time::Duration::from_secs(10);
    assert_eq!(wm.recent_or_active_plan_goal(Some(future_turn)), None);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest50_verbatim_7_step_reconciliation_and_cross_task_ownership() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest50_full_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/data")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/ui")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/hero")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();
    fs::create_dir_all(temp_dir.join("minikit_docs/core")).unwrap();
    fs::write(
        temp_dir.join("minikit_docs/core/architecture.md"),
        "# Architecture",
    )
    .unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Design tokens + base stylesheet: Rewrite src/index.css with @theme tokens (canvas/surface/ink/signal), hairline grid, radial glows, keyframes for scan/cursor/dash-flow, reduced-motion guards.".to_string(),
        "Data modules + shared UI primitives: src/data/tools.ts, terminalScript.ts, comparison.ts, council.ts; src/components/ui/Section.tsx, CodeBlock.tsx, GithubIcon.tsx, StatTile.tsx.".to_string(),
        "Nav + hero + interactive terminal: src/components/Navbar.tsx (fixed glass, inline SVG brand mark), src/components/hero/Hero.tsx + hero/TerminalPreview.tsx with timer-driven agent loop.".to_string(),
        "Core engineering sections: Philosophy (evidence vs assertion), Performance (interactive footprint calculator), Swarm (animated SVG DAG).".to_string(),
        "Intelligence + safety sections: Council (multi-model synthesis), CodeIntelligence (AST/CodeGraph/PageRank), Security (layered), BrowserHud (animated cursor + ARIA).".to_string(),
        "Ecosystem + product sections: ToolsGrid (10 categories), DualMode (TUI vs NDJSON tabs), Comparison table, Principles grid, SocialProof (live GitHub stars), FinalCta, Footer.".to_string(),
        "Verify: build, lint, browser QA: bun run build, bun run lint, dev server + headless screenshots at 1440/768/390 widths; fix overflow/lint/type errors.".to_string(),
    ];
    wm.init_plan("minicode premium landing page", &steps)
        .unwrap();

    // Step 1
    fs::write(temp_dir.join("src/index.css"), "@theme { --bg: #06080B; }").unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/index.css".to_string()]),
        1
    );

    // Step 2
    for rel in [
        "src/data/tools.ts",
        "src/data/terminalScript.ts",
        "src/data/comparison.ts",
        "src/data/council.ts",
        "src/components/ui/Section.tsx",
        "src/components/ui/CodeBlock.tsx",
        "src/components/ui/GithubIcon.tsx",
        "src/components/ui/StatTile.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const x = 1;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 2);

    // Step 3
    for rel in [
        "src/components/Navbar.tsx",
        "src/components/hero/TerminalPreview.tsx",
        "src/components/hero/Hero.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const x = 1;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 3);

    // Step 4 (extensionless colon-enumerated deliverables)
    for rel in [
        "src/components/sections/Philosophy.tsx",
        "src/components/sections/Performance.tsx",
        "src/components/sections/Swarm.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const x = 1;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 4);

    // Double-step guard on extensionless Step 5 (`Council, CodeIntelligence, Security, BrowserHud`):
    // calling update_progress("active", "completed") before Step 5's files exist must be an idempotent no-op!
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 4);
    assert_eq!(wm.read_parsed_tasks()[4].status, TaskItemStatus::InProgress);

    // Step 5
    for rel in [
        "src/components/sections/Council.tsx",
        "src/components/sections/CodeIntelligence.tsx",
        "src/components/sections/Security.tsx",
        "src/components/sections/BrowserHud.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const x = 1;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 5);

    // Step 6 cross-task ownership guard: writing 5 of 7 sections (`DualMode`, `Principles`, `SocialProof`,
    // `FinalCta`, `Footer`) BEFORE `ToolsGrid.tsx` and `Comparison.tsx` must NOT complete Step 6
    // even though `src/data/tools.ts` and `src/data/comparison.ts` from Step 2 exist!
    for rel in [
        "src/components/sections/DualMode.tsx",
        "src/components/sections/Principles.tsx",
        "src/components/sections/SocialProof.tsx",
        "src/components/sections/FinalCta.tsx",
        "src/components/Footer.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const x = 1;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 5);

    // Writing `ToolsGrid.tsx` and `Comparison.tsx` now completes Step 6 (6/7)!
    for rel in [
        "src/components/sections/ToolsGrid.tsx",
        "src/components/sections/Comparison.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const x = 1;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 6);
    assert_eq!(wm.read_parsed_tasks()[6].status, TaskItemStatus::InProgress);

    // Step 7 (`Verify: ...`) must NOT auto-complete via reconcile_verification_tasks()
    assert_eq!(wm.reconcile_verification_tasks(), 0);
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 6);

    // Explicit update_progress(step="active", status="completed") completes Step 7 (7/7 = 100%)
    wm.update_progress("active", "completed").unwrap();
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest50_out_of_order_update_progress_reconciles_verified_earlier_steps() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest50_ooo_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/data")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/ui")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/hero")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Design tokens + base stylesheet: Rewrite src/index.css with @theme tokens.".to_string(),
        "Data modules + shared UI primitives: src/data/tools.ts, terminalScript.ts, comparison.ts, council.ts; src/components/ui/Section.tsx, CodeBlock.tsx, GithubIcon.tsx, StatTile.tsx.".to_string(),
        "Nav + hero + interactive terminal: src/components/Navbar.tsx, src/components/hero/Hero.tsx + hero/TerminalPreview.tsx.".to_string(),
        "Core engineering sections: Philosophy (evidence vs assertion), Performance (interactive footprint calculator), Swarm (animated SVG DAG).".to_string(),
        "Intelligence + safety sections: Council (multi-model synthesis), CodeIntelligence (AST/CodeGraph/PageRank), Security (layered), BrowserHud (animated cursor + ARIA).".to_string(),
        "Ecosystem + product sections: ToolsGrid (10 categories), DualMode (TUI vs NDJSON tabs), Comparison table, Principles grid, SocialProof (live GitHub stars), FinalCta, Footer.".to_string(),
        "Verify: build, lint, browser QA: bun run build, bun run lint, dev server + headless screenshots.".to_string(),
    ];
    wm.init_plan("minicode premium landing page", &steps)
        .unwrap();

    // Mark Steps 1..=3 completed and write all files EXCEPT Step 5's `BrowserHud.tsx` directly on disk
    for rel in [
        "src/index.css",
        "src/data/tools.ts",
        "src/data/terminalScript.ts",
        "src/data/comparison.ts",
        "src/data/council.ts",
        "src/components/ui/Section.tsx",
        "src/components/ui/CodeBlock.tsx",
        "src/components/ui/GithubIcon.tsx",
        "src/components/ui/StatTile.tsx",
        "src/components/Navbar.tsx",
        "src/components/hero/TerminalPreview.tsx",
        "src/components/hero/Hero.tsx",
        "src/components/sections/Philosophy.tsx",
        "src/components/sections/Performance.tsx",
        "src/components/sections/Swarm.tsx",
        "src/components/sections/Council.tsx",
        "src/components/sections/CodeIntelligence.tsx",
        "src/components/sections/Security.tsx",
        "src/components/sections/ToolsGrid.tsx",
        "src/components/sections/DualMode.tsx",
        "src/components/sections/Comparison.tsx",
        "src/components/sections/Principles.tsx",
        "src/components/sections/SocialProof.tsx",
        "src/components/sections/FinalCta.tsx",
        "src/components/Footer.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const x = 1;").unwrap();
    }
    wm.update_progress("1", "completed").unwrap();
    wm.update_progress("2", "completed").unwrap();
    wm.update_progress("3", "completed").unwrap();
    assert_eq!(wm.read_parsed_tasks()[3].status, TaskItemStatus::InProgress);

    // Calling out-of-order `update_progress` on Step 7 when Step 4 & Step 6 are complete on disk
    // and Step 5 is still missing `BrowserHud.tsx`:
    // -> Step 4 & Step 6 auto-complete, Step 7 completes, and Step 5 wraps around to `[>] InProgress`!
    wm.update_progress("Verify: build, lint, browser QA", "Completed")
        .unwrap();
    let tasks_partial = wm.read_parsed_tasks();
    assert_eq!(tasks_partial[3].status, TaskItemStatus::Completed);
    assert_eq!(tasks_partial[4].status, TaskItemStatus::InProgress);
    assert_eq!(tasks_partial[5].status, TaskItemStatus::Completed);
    assert_eq!(tasks_partial[6].status, TaskItemStatus::Completed);

    // Now write `BrowserHud.tsx` and run `reconcile_verification_tasks()` -> 7/7 (100%) completed!
    fs::write(
        temp_dir.join("src/components/sections/BrowserHud.tsx"),
        "export const BrowserHud = () => <section />;",
    )
    .unwrap();
    assert_eq!(wm.reconcile_verification_tasks(), 1);
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest52_subplan_live_incremental_reconciliation_and_root_goal_archive() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest52_full_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();
    fs::create_dir_all(temp_dir.join("src/hooks")).unwrap();

    // Materialize genuine `react-vite` starter template files (including `Navbar.tsx` and `HomePage.tsx`)
    let react_vite = crate::tools::minikit::stacks::builtin::builtin_stacks()
        .into_iter()
        .find(|s| s.name == "react-vite")
        .expect("react-vite builtin stack");
    for sf in &react_vite.files {
        let dst = temp_dir.join(&sf.path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&dst, &sf.content).unwrap();
    }
    fs::write(
        temp_dir.join("minikit.json"),
        r#"{"name":"minitest52","stack":"react-vite"}"#,
    )
    .unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Design tokens & global CSS: Rewrite src/index.css with dark obsidian tokens, fonts, glow/grid utilities, reduced-motion handling".to_string(),
        "Navbar + Footer shell: src/components/Navbar.tsx rewrite + src/components/Footer.tsx new; compact top nav with brand, section links, GitHub CTA".to_string(),
        "Hero + interactive terminal preview: Hero.tsx (H1 <=2 lines, CTA bar) + TerminalPreview.tsx (interactive tabs: plan/inspect/verify, streaming log lines)".to_string(),
        "Philosophy + Architecture bento: Philosophy.tsx, Architecture.tsx (asymmetric 8+4 bento with perf telemetry), Swarm.tsx (DAG), Council.tsx".to_string(),
        "Intelligence, security, browser, tools bento: CodeIntelligence.tsx, Security.tsx, BrowserAutomation.tsx (HUD mock), ToolsCatalogue.tsx (live search/filter micro-tool, data-ui=true)".to_string(),
        "Interfaces, comparison, principles, community, CTA: Interfaces.tsx (TUI vs headless stream), Comparison.tsx, Principles.tsx, Community.tsx (placeholders only), CTA.tsx".to_string(),
        "Compose HomePage: Wire all sections into src/pages/HomePage.tsx in order; ensure <h1> once, headings hierarchy, aria labels".to_string(),
        "Verify build + 3-viewport browser check: Run bun run build (tsc+vite) and dev server; screenshot 1440/768/390 and check hero fold, equal margins, no overflow".to_string(),
    ];
    let step_substeps = vec![
        vec![
            "Reset theme variables to obsidian palette".to_string(),
            "Add JetBrains Mono/Space Grotesk/Inter imports".to_string(),
            "Add grid-pattern + glow utility classes (radial-gradient, no blur filters)"
                .to_string(),
        ],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ];
    let milestones = vec![
        "Foundation: design tokens, typography, layout shell".to_string(),
        "Core narrative sections: hero, philosophy, architecture, swarm, council".to_string(),
        "Intelligence + security + browser + tools bento".to_string(),
        "Interfaces, comparison, principles, community, CTA, footer".to_string(),
        "Responsive + browser verification across 3 viewports".to_string(),
    ];

    wm.init_two_tier_plan_with_substeps(
        "minicode landing page",
        &steps,
        &step_substeps,
        None,
        Some(&milestones),
    )
    .unwrap();
    assert!(wm.is_tactical_subplan());

    // Step 1: Writing `src/index.css` reconciles all 3 intra-file substeps, completes Macro Step 1 (1/8),
    // and transitions `task_plan.md` from `Mode: subplan` back to `Mode: direct`!
    fs::write(
        temp_dir.join("src/index.css"),
        "@import url('https://fonts.googleapis.com/css2?family=Space+Grotesk:wght@600&family=Inter:wght@400&family=JetBrains+Mono:wght@400&display=swap');\n\
         @import \"tailwindcss\";\n\
         @theme { --color-background: var(--background); }\n\
         :root { --background: #08090d; }\n\
         /* no blur filters */\n\
         .glow-field { background: radial-gradient(circle, rgba(34,211,238,0.13), transparent 70%); }\n\
         .grid-field { background-size: 56px 56px; }\n",
    )
    .unwrap();
    assert!(wm.reconcile_workspace_tasks(&["src/index.css".to_string()]) >= 1);
    assert!(
        !wm.is_tactical_subplan(),
        "task_plan.md must transition back to Mode: direct after Step 1's subplan finishes"
    );
    let summary_after_1 = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary_after_1.total_tasks, 8);
    assert_eq!(summary_after_1.completed_tasks, 1);

    // Step 2: Writing `Footer.tsx` BEFORE rewriting starter `Navbar.tsx` must NOT complete Step 2!
    fs::write(
        temp_dir.join("src/components/Footer.tsx"),
        "export function Footer() { return <footer>minicode</footer>; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Footer.tsx".to_string()]),
        0,
        "Unmodified scaffold Navbar.tsx must not satisfy Step 2"
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 1);

    // Rewriting `src/components/Navbar.tsx` completes Step 2 (2/8) in real time!
    fs::write(
        temp_dir.join("src/components/Navbar.tsx"),
        "export function Navbar() { return <header>minicode</header>; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/Navbar.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 2);

    // Step 3: `Hero.tsx` + `TerminalPreview.tsx` -> 3/8
    for rel in [
        "src/components/sections/Hero.tsx",
        "src/components/sections/TerminalPreview.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const X = () => <section />;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 3);

    // Step 4: `Philosophy.tsx`, `Architecture.tsx`, `Swarm.tsx`, `Council.tsx` -> 4/8
    for rel in [
        "src/components/sections/Philosophy.tsx",
        "src/components/sections/Architecture.tsx",
        "src/components/sections/Swarm.tsx",
        "src/components/sections/Council.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const X = () => <section />;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 4);

    // Step 5: `CodeIntelligence.tsx`, `Security.tsx`, `BrowserAutomation.tsx`, `ToolsCatalogue.tsx` -> 5/8
    for rel in [
        "src/components/sections/CodeIntelligence.tsx",
        "src/components/sections/Security.tsx",
        "src/components/sections/BrowserAutomation.tsx",
        "src/components/sections/ToolsCatalogue.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const X = () => <section />;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 5);

    // Step 6: Mixed-case `src/components/sections/Cta.tsx` must match `CTA.tsx` case-insensitively on Linux -> 6/8!
    // Meanwhile `src/pages/HomePage.tsx` is still the unmodified starter scaffold, so Step 7 stays `[>]`!
    for rel in [
        "src/components/sections/Interfaces.tsx",
        "src/components/sections/Comparison.tsx",
        "src/components/sections/Principles.tsx",
        "src/components/sections/Community.tsx",
        "src/components/sections/Cta.tsx",
    ] {
        fs::write(temp_dir.join(rel), "export const X = () => <section />;").unwrap();
        wm.reconcile_workspace_tasks(&[rel.to_string()]);
    }
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 6);

    // Step 7: Rewriting `src/pages/HomePage.tsx` completes Step 7 -> 7/8!
    fs::write(
        temp_dir.join("src/pages/HomePage.tsx"),
        "export default function HomePage() { return <main><h1>minicode</h1></main>; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/pages/HomePage.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 7);

    // Step 8 (`Verify build + 3-viewport browser check...`) is a non-auto-verifiable verification gate:
    assert!(!WorkingMemory::task_declares_verifiable_deliverables(
        &steps[7]
    ));
    fs::write(
        temp_dir.join("src/hooks/useReveal.ts"),
        "export function useReveal() {}",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/hooks/useReveal.ts".to_string()]),
        0,
        "Editing a helper hook during browser verification must not prematurely complete Step 8"
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 7);

    // Completing Step 8 via `update_progress` reaches 8/8 (never reverting to 3/3!),
    // preserves root goal for git commit, and archives all 8 roadmap tasks!
    wm.update_progress("active", "completed").unwrap();
    let final_summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(final_summary.total_tasks, 8);
    assert_eq!(final_summary.completed_tasks, 8);
    assert!(wm.is_all_project_tasks_completed());

    let started = std::time::SystemTime::now() - std::time::Duration::from_secs(5);
    let archive_path = wm.archive_plan().unwrap().expect("archived plan path");
    let archived_md = fs::read_to_string(&archive_path).unwrap();
    assert!(archived_md.contains("# Task Plan: minicode landing page"));
    assert!(archived_md.contains("8. [x] Verify build + 3-viewport browser check"));
    let todo_final = fs::read_to_string(wm.canonical_todo_path()).unwrap();
    assert!(todo_final.contains("- [x] Verify build + 3-viewport browser check"));
    assert_eq!(
        wm.recent_or_active_plan_goal(Some(started)).as_deref(),
        Some("minicode landing page"),
        "Auto-git-commit must use the root roadmap title rather than Step 1's substep title"
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_subplan_cross_macro_progression_auto_closes_abstract_prose_substeps() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_subplan_cross_macro_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Global CSS: Rewrite src/index.css".to_string(),
        "Build Navbar: Create src/components/Navbar.tsx".to_string(),
    ];
    // Abstract prose substep with zero literal identifier overlap in `src/index.css`
    let step_substeps = vec![
        vec!["Calibrate visual contrast ratios".to_string()],
        Vec::new(),
    ];
    wm.init_two_tier_plan_with_substeps("Demo App", &steps, &step_substeps, None, None)
        .unwrap();
    assert!(wm.is_tactical_subplan());

    // Step 1's target file is written on disk, though the abstract prose substep has no literal token match
    fs::write(temp_dir.join("src/index.css"), ":root { --bg: #000; }").unwrap();
    wm.reconcile_workspace_tasks(&["src/index.css".to_string()]);
    assert!(wm.is_tactical_subplan());

    // Moving on to Step 2 (`src/components/Navbar.tsx`) auto-closes Step 1's remaining intra-file prose substep,
    // transitions `task_plan.md` to `Mode: direct`, AND reconciles Step 2 in the same pass!
    fs::write(
        temp_dir.join("src/components/Navbar.tsx"),
        "export const Navbar = () => <nav />;",
    )
    .unwrap();
    assert!(wm.reconcile_workspace_tasks(&["src/components/Navbar.tsx".to_string()]) >= 2);
    assert!(!wm.is_tactical_subplan());
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest53_step_by_step_update_progress_and_compound_verification_guard() {
    use crate::context::memory::working_memory::ActiveStepReadiness;

    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest53_progress_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();
    fs::create_dir_all(temp_dir.join("src/pages")).unwrap();
    fs::create_dir_all(temp_dir.join("src/data")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Establish theme tokens and base styles: Rewrite src/index.css: dark graphite theme tokens, amber accent.".to_string(),
        "Build shared chrome: Navbar and Footer: Replace src/components/Navbar.tsx with brand bar. Add src/components/Footer.tsx.".to_string(),
        "Build swarm DAG and council sections: SwarmSection.tsx (DAG with goal -> parallel tasks -> verify -> merge), CouncilSection.tsx.".to_string(),
        "Compose page, verify build and responsive geometry: Compose all sections in src/pages/HomePage.tsx; run bun run build and bun run lint; start dev server and probe layout at 1440/768/390 with browser_screenshot; fix overflow/overlap issues.".to_string(),
    ];

    assert!(!WorkingMemory::step_requires_runtime_verification(
        &steps[0]
    ));
    assert!(!WorkingMemory::step_requires_runtime_verification(
        &steps[1]
    ));
    // Parenthetical `verify` inside `(DAG with goal -> parallel tasks -> verify -> merge)` must NOT false-trigger!
    assert!(!WorkingMemory::step_requires_runtime_verification(
        &steps[2]
    ));
    // Compound Step 4 (deliverable + build/lint/browser verification) MUST require runtime verification!
    assert!(WorkingMemory::step_requires_runtime_verification(&steps[3]));

    wm.init_two_tier_plan("minicode landing page", &steps, None, None)
        .unwrap();

    // 1. Writing Step 1's file (`src/index.css`) keeps Step 1 `[>]` during mid-turn transition check
    //    and marks `ActiveStepReadiness::DeliverablesReady` so the agent calls `update_progress` explicitly!
    fs::write(temp_dir.join("src/index.css"), ":root { --bg: #0b0c0e; }").unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&["src/index.css".to_string()]),
        0
    );
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 0);

    // 2. Suppose the agent skips `update_progress` on Step 1 and moves directly to Step 2 (`Navbar.tsx`):
    //    `reconcile_preceding_tasks_on_step_transition` catches up Step 1 -> `[x]` while keeping Step 2 `[>]`!
    fs::write(
        temp_dir.join("src/components/Navbar.tsx"),
        "export const Navbar = () => <header />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&["src/components/Navbar.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 1);
    // Step 2 still needs Footer.tsx, so readiness is InProgress
    assert_eq!(wm.active_step_readiness(), ActiveStepReadiness::InProgress);

    // Writing Footer.tsx makes Step 2 DeliverablesReady, then agent calls explicit `update_progress`
    fs::write(
        temp_dir.join("src/components/Footer.tsx"),
        "export const Footer = () => <footer />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&["src/components/Footer.tsx".to_string()]),
        0
    );
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 2);

    // 3. Complete Step 3 explicitly
    fs::write(
        temp_dir.join("src/components/sections/SwarmSection.tsx"),
        "export const SwarmSection = () => <section />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/sections/CouncilSection.tsx"),
        "export const CouncilSection = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 3);

    // 4. Compound Step 4: writing `src/pages/HomePage.tsx` MUST NOT prematurely complete Step 4!
    fs::write(
        temp_dir.join("src/pages/HomePage.tsx"),
        "export const HomePage = () => <main />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&["src/pages/HomePage.tsx".to_string()]),
        0
    );
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/pages/HomePage.tsx".to_string()]),
        0
    );
    assert_eq!(wm.reconcile_verification_tasks(), 0);
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::AwaitingVerification
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 3);

    // Once build/lint/browser QA finishes, explicit `update_progress` completes Step 4 (`4/4`)!
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 4);
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest54_compound_verification_subplan_decomposition_and_stage_transitions() {
    let temp_dir = std::env::temp_dir().join("minicode_wm_minitest54_compound_verify");
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(temp_dir.join("src/sections")).unwrap();

    // 1. Compound pure verification step decomposes into 3 Tier-2 substeps, whereas file-deliverable
    //    or static-only steps return empty substeps.
    let minitest54_step9 = "Verify: build, lint, 3-viewport browser check: bun run build + lint, start dev server, browser screenshot at 1440/768/390, fix overflow and lopsided sections";
    let auto_subs = WorkingMemory::synthesize_compound_verification_substeps(minitest54_step9);
    assert_eq!(auto_subs.len(), 4);
    assert!(WorkingMemory::synthesize_compound_verification_substeps(
        "Compose all sections in src/pages/HomePage.tsx; run bun run build and browser QA"
    )
    .is_empty());
    assert!(
        WorkingMemory::synthesize_compound_verification_substeps("Run cargo test and clippy")
            .is_empty()
    );

    let wm = WorkingMemory::new(&temp_dir);
    let steps: Vec<String> = vec![
        "1. Design tokens in src/index.css".to_string(),
        "2. Build Navbar in src/Navbar.tsx".to_string(),
        "3. Build Hero in src/sections/Hero.tsx".to_string(),
        "4. Build Swarm in src/sections/Swarm.tsx".to_string(),
        "5. Build Council in src/sections/Council.tsx".to_string(),
        "6. Build Memory in src/sections/Memory.tsx".to_string(),
        "7. Build Benchmarks in src/sections/Benchmarks.tsx".to_string(),
        "8. Compose HomePage in src/HomePage.tsx".to_string(),
        format!("9. {}", minitest54_step9),
    ];
    let mut step_substeps: Vec<Vec<String>> = vec![Vec::new(); 9];
    step_substeps[8] = auto_subs;

    wm.init_two_tier_plan_with_substeps("Landing Page", &steps, &step_substeps, None, None)
        .unwrap();

    // 2. Full 9-step list is preserved in `read_active_plan_summary` (no double-windowing truncation)
    let initial_summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(initial_summary.tasks.len(), 9);
    assert_eq!(initial_summary.total_tasks, 9);

    // Advance Steps 1..=8 to `[x]`
    for _ in 0..8 {
        wm.update_progress("active", "completed").unwrap();
    }

    // 3. Step 9 automatically activates `Mode: subplan` with 4 nested sub_tasks under `tasks[8]`,
    //    while preserving macro `total_tasks`/`completed_tasks` (`8/9`) on the summary
    assert!(wm.is_tactical_subplan());
    let s9_summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(s9_summary.tasks.len(), 9);
    assert_eq!(s9_summary.tasks[8].sub_tasks.len(), 4);
    assert_eq!(s9_summary.total_tasks, 9);
    assert_eq!(s9_summary.completed_tasks, 8);
    assert_eq!(
        s9_summary.tasks[8]
            .sub_tasks
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        0
    );

    // 4. Starting dev server via `minitask` transitions Stage 1 (static build/lint) -> Stage 2 (desktop QA)
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "minitask",
            &serde_json::json!({"action": "start", "command": "bun run dev -- --port 5180"}),
            true,
        ),
        1
    );
    assert_eq!(
        wm.read_active_plan_summary().unwrap().tasks[8]
            .sub_tasks
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        1
    );

    // Patching a component during responsive QA must NOT prematurely auto-close verification substeps
    fs::write(
        temp_dir.join("src/sections/Hero.tsx"),
        "export const Hero = () => <section className=\"min-w-0\" />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/sections/Hero.tsx".to_string()]),
        0
    );
    assert_eq!(
        wm.read_active_plan_summary().unwrap().tasks[8]
            .sub_tasks
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        1
    );

    // 5. Switching to tablet/mobile viewport transitions Stage 2 (desktop QA) -> Stage 3 (responsive QA)
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "browser_emulate",
            &serde_json::json!({"viewport": "tablet"}),
            true,
        ),
        1
    );
    assert_eq!(
        wm.read_active_plan_summary().unwrap().tasks[8]
            .sub_tasks
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        2
    );

    // 6. Calling `update_progress` with parent macro step #9 title cleanly completes remaining substep,
    //    advances `todo.md` to 9/9 `[x]`, syncs `task_plan.md` back to `Mode: direct`, and enables archival!
    wm.update_progress(
        "9. Verify: build, lint, 3-viewport browser check",
        "completed",
    )
    .unwrap();
    assert!(!wm.is_tactical_subplan());
    assert!(wm.is_all_project_tasks_completed());
    let final_summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(final_summary.total_tasks, 9);
    assert_eq!(final_summary.completed_tasks, 9);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest54_uncompleted_first_matching_in_update_progress() {
    let temp_dir = std::env::temp_dir().join("minicode_wm_minitest54_uncompleted_first");
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Run static build and lint verification".to_string(),
        "Run live browser layout verification".to_string(),
    ];
    wm.init_two_tier_plan("Verify Suite", &steps, None, None)
        .unwrap();

    wm.update_progress("1", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 1);

    // Shared keyword "verification" must match uncompleted Step 2 rather than returning AlreadyInStatus on Step 1
    wm.update_progress("verification", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 2);
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest55_verification_double_stepping_guard_and_progress_log_alignment() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_wm_minitest55_guard_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let step8 = "Verify: bun run build, bun run lint, start dev server, browser QA at 1440/768/390";
    let auto_subs = WorkingMemory::synthesize_compound_verification_substeps(step8);
    assert_eq!(auto_subs.len(), 4);

    let steps = vec![
        "Design tokens in src/index.css".to_string(),
        "Build Hero in src/Hero.tsx".to_string(),
        "Build Swarm in src/Swarm.tsx".to_string(),
        "Build Council in src/Council.tsx".to_string(),
        "Build Memory in src/Memory.tsx".to_string(),
        "Build Benchmarks in src/Benchmarks.tsx".to_string(),
        "Assemble App in src/App.tsx".to_string(),
        step8.to_string(),
    ];
    let mut step_substeps = vec![Vec::new(); 8];
    step_substeps[7] = auto_subs;

    wm.init_two_tier_plan_with_substeps("Landing Page", &steps, &step_substeps, None, None)
        .unwrap();

    // Complete Step 1 -> progress.md MUST log Step 1 ("Design tokens in src/index.css"), NOT off-by-one Step 2!
    let (mod1, title1) = wm.update_progress_detailed("active", "completed").unwrap();
    assert!(mod1);
    assert_eq!(title1, "Design tokens in src/index.css");
    let progress_after_1 = fs::read_to_string(wm.progress_path()).unwrap();
    assert!(progress_after_1.contains("**completed**: Design tokens in src/index.css"));
    assert!(!progress_after_1.contains("**completed**: Build Hero in src/Hero.tsx"));

    // Advance Steps 2..=7 to `[x]` -> Step 8's 3-substep subplan auto-activates
    for _ in 1..7 {
        wm.update_progress("active", "completed").unwrap();
    }
    assert!(wm.is_tactical_subplan());
    assert!(wm
        .format_remaining_tasks_hint()
        .contains("Macro Roadmap: 7/8 completed"));

    // Starting dev server via `minitask` auto-completes Substep 1 (`1/4`) and promotes Substep 2 (`desktop QA`)
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "minitask",
            &serde_json::json!({"action": "start", "command": "bun run dev -- --port 4173"}),
            true,
        ),
        1
    );
    let step8_summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(step8_summary.completed_tasks, 7);
    assert_eq!(
        step8_summary.tasks[7]
            .sub_tasks
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        1
    );

    // Immediately calling `update_progress("active", "completed")` BEFORE any browser check ran
    // MUST idempotently acknowledge Substep 1 rather than prematurely closing Substep 2 (`desktop QA`)!
    let (mod_premature, title_premature) =
        wm.update_progress_detailed("active", "completed").unwrap();
    assert!(!mod_premature);
    assert!(
        title_premature.contains("Run static build, typecheck, and lint verification"),
        "got: {title_premature}"
    );
    assert_eq!(
        wm.read_active_plan_summary().unwrap().tasks[7]
            .sub_tasks
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        1,
        "Desktop browser QA substep must remain [>] until browser QA actually runs"
    );

    // Once desktop `browser_qa_audit` runs, `update_progress("active", "completed")` cleanly completes Substep 2 (`2/4`)
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);
    let (mod_desktop, title_desktop) = wm.update_progress_detailed("active", "completed").unwrap();
    assert!(mod_desktop);
    assert!(title_desktop.contains("desktop browser layout & QA"));
    assert_eq!(
        wm.read_active_plan_summary().unwrap().tasks[7]
            .sub_tasks
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        2
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest56_lhs_deliverable_clauses_and_step_transition_reconciliation() {
    use crate::context::memory::working_memory::ActiveStepReadiness;

    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_wm_minitest56_reconcile_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/landing")).unwrap();
    fs::create_dir_all(temp_dir.join("src/data")).unwrap();
    fs::create_dir_all(temp_dir.join("src/pages")).unwrap();

    let steps = vec![
        "Scaffold stack + read project docs: Run kit_stack_add(\"react-vite-gsap\") into the workspace, inspect generated files, and read minikit_docs/ conventions.".to_string(),
        "Create design system & global CSS: Update index.html (fonts + title + dark theme), src/index.css (@theme tokens, obsidian surfaces).".to_string(),
        "Nav + Hero + live terminal: Sticky glass nav, two-column hero + animated TUI terminal preview component.".to_string(),
        "Philosophy + lightweight sections: Centered philosophy section + 3 comparison stat cards.".to_string(),
        "Bento grid + swarm DAG: 12-col bento layout: Multi-Agent Swarm card with SVG DAG visualization.".to_string(),
        "Council + Code Intelligence sections: Council visual + Code Intelligence split.".to_string(),
        "Security + Browser Automation sections: Security layers diagram + headless Chrome CDP visual with bounding-box HUD & console/network stream.".to_string(),
        "Tools + interfaces + comparison + CTA: Tool taxonomy grid, TUI vs --json-stream split showcase, honest comparison table, final CTA banner, and minimal footer.".to_string(),
        "Verify build + responsive browser QA: Run bun run build & lint checks, start dev server via minitask, inspect desktop/tablet/mobile viewports with browser_qa_audit & screenshots, fix any layout/contrast/overflow issues, and run power_verify.".to_string(),
    ];

    // Step 1 (scaffold + read) and Step 9 (verification gate) are NOT file-deliverable groups,
    // whereas Steps 2..=8 ALL declare verifiable file/component deliverables!
    assert!(!WorkingMemory::task_declares_verifiable_deliverables(
        &steps[0]
    ));
    for s in &steps[1..8] {
        assert!(
            WorkingMemory::task_declares_verifiable_deliverables(s),
            "Expected deliverable step to be verifiable: {s}"
        );
    }
    assert!(!WorkingMemory::task_declares_verifiable_deliverables(
        &steps[8]
    ));

    let mut step_substeps = vec![Vec::new(); 9];
    step_substeps[8] = WorkingMemory::synthesize_compound_verification_substeps(&steps[8]);
    assert_eq!(step_substeps[8].len(), 4);

    let wm = WorkingMemory::new(&temp_dir);
    wm.init_two_tier_plan_with_substeps(
        "minicode landing page",
        &steps,
        &step_substeps,
        None,
        None,
    )
    .unwrap();

    // Advance Steps 1 & 2 (`package.json` + `index.html` + `src/index.css`)
    fs::write(temp_dir.join("package.json"), "{\"name\":\"demo\"}").unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();

    fs::write(
        temp_dir.join("index.html"),
        "<!doctype html><html><body></body></html>",
    )
    .unwrap();
    fs::write(temp_dir.join("src/index.css"), ":root { --bg: #08090d; }").unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();

    // Step 3 (`Nav + Hero + live terminal`): `Navbar.tsx` (`navbar` <-> `nav`), `HeroSection.tsx`, `AgentTerminal.tsx`
    fs::write(
        temp_dir.join("src/components/Navbar.tsx"),
        "export const Navbar = () => <nav />;",
    )
    .unwrap();
    assert_eq!(wm.active_step_readiness(), ActiveStepReadiness::InProgress);
    fs::write(
        temp_dir.join("src/components/landing/HeroSection.tsx"),
        "export const HeroSection = () => <section />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/landing/AgentTerminal.tsx"),
        "export const AgentTerminal = () => <div />;",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady,
        "Navbar.tsx + HeroSection.tsx + AgentTerminal.tsx must satisfy 'Nav + Hero + live terminal'"
    );
    wm.update_progress("active", "completed").unwrap();

    // Step 4: explicit `update_progress("active", "completed")` must always advance when not auto-promoted
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 4);

    // Step 5 (`Bento grid + swarm DAG`): `SwarmSection.tsx` (with 12-col grid layout) + `TaskGraph.tsx`
    // must satisfy `DeliverablesReady` without requiring a standalone `Bento*.tsx` file!
    fs::write(
        temp_dir.join("src/components/landing/SwarmSection.tsx"),
        "export const SwarmSection = () => <div className=\"grid lg:grid-cols-12\"><div className=\"lg:col-span-8\" /></div>;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/landing/TaskGraph.tsx"),
        "export const TaskGraph = () => <svg />;",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady,
        "SwarmSection.tsx (with 12-col grid markup) + TaskGraph.tsx must satisfy 'Bento grid + swarm DAG'"
    );
    wm.update_progress("active", "completed").unwrap();

    // Advance Step 6 explicitly
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 6);

    // Step 7 (`Security + Browser Automation sections`): must own `BrowserSection.tsx` without Step 9 (`Verify build + responsive browser QA`) stealing or tying ownership!
    fs::write(
        temp_dir.join("src/components/landing/SecuritySection.tsx"),
        "export const SecuritySection = () => <section />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/landing/BrowserHUD.tsx"),
        "export const BrowserHUD = () => <div />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/landing/BrowserSection.tsx"),
        "export const BrowserSection = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady,
        "SecuritySection.tsx + BrowserSection.tsx must satisfy Step 7 even when Step 9 mentions browser QA"
    );

    // Suppose the model skips `update_progress` on Step 7 and immediately writes Step 8's first file (`ToolsSection.tsx`):
    // `reconcile_preceding_tasks_on_step_transition` MUST immediately catch up Step 7 -> `[x]` (7/9)!
    fs::write(
        temp_dir.join("src/components/landing/ToolsSection.tsx"),
        "export const ToolsSection = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&[
            "src/components/landing/ToolsSection.tsx".to_string()
        ]),
        1
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 7);
    assert_eq!(wm.active_step_readiness(), ActiveStepReadiness::InProgress);

    // Complete remaining Step 8 deliverables (`InterfacesSection.tsx`, `CompareSection.tsx` <-> `comparison`, `CTASection.tsx`)
    fs::write(
        temp_dir.join("src/components/landing/InterfacesSection.tsx"),
        "export const InterfacesSection = () => <section />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/landing/CompareSection.tsx"),
        "export const CompareSection = () => <section />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/landing/CTASection.tsx"),
        "export const CTASection = () => <section />;",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady,
        "CompareSection.tsx must match 'comparison' root and mark Step 8 DeliverablesReady"
    );

    // If the model starts Step 9's static build (`exec_cmd: bun run build`) without calling `update_progress` on Step 8,
    // `reconcile_verification_substep_on_tool_transition` auto-completes Step 8 (8/9) and activates Step 9's sub-plan!
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "exec_cmd",
            &serde_json::json!({"command": "bun run build && bun run lint"}),
            true,
        ),
        1
    );
    assert!(wm.is_tactical_subplan());
    assert!(wm
        .format_remaining_tasks_hint()
        .contains("Macro Roadmap: 8/9 completed"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest57_scaffold_guard_and_four_stage_verification_remediation_lifecycle() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_wm_minitest57_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();

    // Write the exact unmodified `react-vite` starter `src/components/Navbar.tsx` onto disk
    let starter_navbar = crate::tools::minikit::scaffolder::MiniKitScaffolder::get_all_stacks()
        .into_iter()
        .find(|s| s.name == "react-vite")
        .and_then(|s| {
            s.files
                .into_iter()
                .find(|f| f.path == "src/components/Navbar.tsx")
        })
        .map(|f| f.content)
        .expect("react-vite starter Navbar.tsx");
    fs::write(temp_dir.join("src/components/Navbar.tsx"), starter_navbar).unwrap();

    let steps = vec![
        "Scaffold react-vite stack + theme tokens: bun install, Tailwind 4 tokens in src/index.css, fonts in index.html".to_string(),
        "Nav + Hero + live terminal preview: src/components/Navbar.tsx + Hero.tsx + TerminalPreview.tsx".to_string(),
        "Verify build + 3-viewport visual QA: bun run build, bun run lint, minitask dev server, browser screenshots/audit at 1440/768/390, fix issues, power_review + power_verify".to_string(),
    ];
    let step_substeps = vec![
        Vec::new(),
        Vec::new(),
        WorkingMemory::synthesize_compound_verification_substeps(&steps[2]),
    ];
    assert_eq!(step_substeps[2].len(), 4);

    let wm = WorkingMemory::new(&temp_dir);
    wm.init_two_tier_plan_with_substeps(
        "minicode landing page",
        &steps,
        &step_substeps,
        None,
        None,
    )
    .unwrap();

    // 1. Unmodified scaffold `src/components/Navbar.tsx` from `kit_stack_add` MUST NOT falsely complete Step 1!
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&["src/components/Navbar.tsx".to_string()]),
        0
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 0);

    // 2. Advance Steps 1 and 2 into Step 3's 4-stage verification sub-plan
    wm.update_progress("active", "completed").unwrap();
    wm.update_progress("active", "completed").unwrap();
    assert!(wm.is_tactical_subplan());
    assert_eq!(wm.read_active_plan_summary().unwrap().total_tasks, 3);
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 2);
    assert_eq!(wm.read_task_plan_tasks().len(), 4);
    assert_eq!(
        wm.read_task_plan_tasks()
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        0
    );

    // Stage 1 -> Stage 2: initial build + dev server start
    wm.record_verification_tool_activity(
        "exec_cmd",
        &serde_json::json!({"command": "bun run build && bun run lint"}),
        true,
    );
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "minitask",
            &serde_json::json!({"action": "start", "command": "bun run dev"}),
            true,
        ),
        1
    );
    assert_eq!(
        wm.read_task_plan_tasks()
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        1
    );

    // Stage 2 -> Stage 3: desktop QA then responsive viewport switch
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "browser_emulate",
            &serde_json::json!({"width": 390, "height": 844}),
            true,
        ),
        1
    );
    wm.record_verification_tool_activity(
        "browser_emulate",
        &serde_json::json!({"width": 390, "height": 844}),
        true,
    );
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);
    assert_eq!(
        wm.read_task_plan_tasks()
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        2
    );

    // Mutating source files during responsive layout remediation invalidates `static_build_verified`
    // and marks `dirty_since_browser_qa = true` so a mid-fix `bun run build` does NOT prematurely close Stage 3!
    wm.invalidate_verification_evidence_on_code_mutation(
        &["src/components/Navbar.tsx".to_string()],
    );
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "exec_cmd",
            &serde_json::json!({"command": "bun run build"}),
            true,
        ),
        0
    );
    assert_eq!(
        wm.read_task_plan_tasks()
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        2
    );

    // Re-verifying responsive/desktop browser QA clears `dirty_since_browser_qa`, and running final regression build+lint advances Stage 3 -> Stage 4!
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);
    wm.record_verification_tool_activity(
        "browser_emulate",
        &serde_json::json!({"width": 1440, "height": 900}),
        true,
    );
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "exec_cmd",
            &serde_json::json!({"command": "bun run build && bun run lint"}),
            true,
        ),
        1
    );
    wm.record_verification_tool_activity(
        "exec_cmd",
        &serde_json::json!({"command": "bun run build && bun run lint"}),
        true,
    );
    assert_eq!(
        wm.read_task_plan_tasks()
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        3
    );

    // Completing Stage 4 closes out the entire 3-step macro plan (100%)
    let (mod_final, title_final) = wm.update_progress_detailed("active", "completed").unwrap();
    assert!(mod_final);
    assert!(title_final.contains("final regression build"));
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest58_subplans_do_not_auto_steal_and_single_word_components_and_fix_gate_progress() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_minitest58_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();
    fs::create_dir_all(temp_dir.join("src/pages")).unwrap();
    fs::write(
        temp_dir.join("package.json"),
        r#"{"name":"minitest58","dependencies":{"react":"^19.0.0"}}"#,
    )
    .unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Foundation — theme tokens, typography, layout shell".to_string(),
        "Above-the-fold — Hero.tsx + TerminalPreview.tsx".to_string(),
        "Core sections — Philosophy.tsx + Performance.tsx".to_string(),
        "Product & ecosystem — Tools.tsx, Interfaces.tsx, Comparison.tsx, Footer.tsx".to_string(),
        "CTA + Page Assembly — CtaSection.tsx + HomePage.tsx".to_string(),
        "Verification & QA — build, lint, browser screenshots, and responsive audit".to_string(),
    ];
    let step_substeps = vec![
        vec![
            "bun add @fontsource-variable/jetbrains-mono @fontsource-variable/space-grotesk"
                .to_string(),
            "Rewrite src/index.css with @theme tokens + base layer".to_string(),
            "Rewrite src/components/Navbar.tsx and src/components/Footer.tsx".to_string(),
            "Point src/App.tsx router at single landing page".to_string(),
        ],
        vec![
            "Hero: headline, value prop, primary install CTA".to_string(),
            "TerminalPreview: interactive multi-tab terminal simulator".to_string(),
        ],
        vec![
            "Philosophy section with evidence pipeline visual".to_string(),
            "Performance telemetry metrics cards".to_string(),
        ],
        vec![
            "Tools grouped matrix with filter".to_string(),
            "Interfaces: terminal vs headless JSONL stream".to_string(),
            "Comparison matrix vs Copilot, Cursor, Claude Code".to_string(),
            "Footer with docs, CLI ref, repo links".to_string(),
        ],
        vec![
            "CtaSection: install command with copy button".to_string(),
            "Assemble all sections in src/pages/HomePage.tsx".to_string(),
        ],
        vec![
            "bun run lint && bun run build".to_string(),
            "Desktop + mobile (390x844) screenshots and browser_qa_audit".to_string(),
            "Fix any geometry, contrast, or responsive issues found".to_string(),
            "Run final regression build, lint, and pre-completion verification".to_string(),
        ],
    ];

    assert!(WorkingMemory::step_requires_runtime_verification(
        "bun run lint && bun run build"
    ));
    assert!(!WorkingMemory::step_requires_runtime_verification(
        "bun add @fontsource-variable/jetbrains-mono @fontsource-variable/space-grotesk"
    ));

    wm.init_two_tier_plan_with_substeps("minicode", &steps, &step_substeps, None, None)
        .unwrap();

    // 1. Package-install substep 1.1 stays InProgress until packages appear in package.json
    assert_eq!(wm.active_step_readiness(), ActiveStepReadiness::InProgress);
    fs::write(
        temp_dir.join("package.json"),
        r#"{"name":"minitest58","dependencies":{"react":"^19.0.0","@fontsource-variable/jetbrains-mono":"^5.0.0","@fontsource-variable/space-grotesk":"^5.0.0"}}"#,
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );

    // Complete Step 1 files; writing Footer.tsx in Substep 1.3 must NOT falsely jump to Macro Step 4 (`Footer.tsx`)!
    fs::write(
        temp_dir.join("src/index.css"),
        "@import 'tailwindcss'; :root { --bg: #09090b; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&["src/index.css".to_string()]),
        1
    );
    fs::write(
        temp_dir.join("src/components/Navbar.tsx"),
        "export const Navbar = () => <nav />;",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/Footer.tsx"),
        "export const Footer = () => <footer />;",
    )
    .unwrap();
    let _ = wm.reconcile_preceding_tasks_on_step_transition(&[
        "src/components/Navbar.tsx".to_string(),
        "src/components/Footer.tsx".to_string(),
    ]);
    assert_eq!(
        wm.read_roadmap_milestones()[0].completed_tasks,
        0,
        "Editing Footer.tsx in Step 1.3 must NOT prematurely close Step 1 via Step 4's Footer.tsx"
    );
    fs::write(
        temp_dir.join("src/App.tsx"),
        "export default function App() { return null; }",
    )
    .unwrap();
    let _ = wm.reconcile_preceding_tasks_on_step_transition(&["src/App.tsx".to_string()]);
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 1);

    // 2. Step 2: Writing BOTH Hero.tsx and TerminalPreview.tsx mid-turn must NOT auto-steal Step 2's subplan!
    fs::write(
        temp_dir.join("src/components/sections/Hero.tsx"),
        "export function Hero() { return <section>headline value prop install CTA</section>; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&[
            "src/components/sections/Hero.tsx".to_string()
        ]),
        0,
        "Parent file write must NOT auto-steal active substep mid-turn"
    );
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();

    fs::write(
        temp_dir.join("src/components/sections/TerminalPreview.tsx"),
        "export function TerminalPreview() { return <div>interactive multi-tab terminal simulator</div>; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&[
            "src/components/sections/TerminalPreview.tsx".to_string()
        ]),
        0
    );
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 2);

    // 3. Step 3: Single-word PascalCase component `Philosophy.tsx` flips active_step_readiness() to DeliverablesReady!
    assert_eq!(wm.active_step_readiness(), ActiveStepReadiness::InProgress);
    fs::write(
        temp_dir.join("src/components/sections/Philosophy.tsx"),
        "export function Philosophy() { return <section>evidence pipeline visual</section>; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&[
            "src/components/sections/Philosophy.tsx".to_string()
        ]),
        0
    );
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady,
        "Single-word component Philosophy.tsx must mark substep DeliverablesReady"
    );
    wm.update_progress("active", "completed").unwrap();

    fs::write(
        temp_dir.join("src/components/sections/Performance.tsx"),
        "export function Performance() { return <section>telemetry metrics</section>; }",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 3);

    // 4. Step 4: Single-word components including `vs` list (`Comparison`) and `with` list (`Footer`)
    for rel in [
        "src/components/sections/Tools.tsx",
        "src/components/sections/Interfaces.tsx",
        "src/components/sections/Comparison.tsx",
    ] {
        assert_eq!(wm.active_step_readiness(), ActiveStepReadiness::InProgress);
        fs::write(temp_dir.join(rel), "export const Section = () => <div />;").unwrap();
        assert_eq!(
            wm.active_step_readiness(),
            ActiveStepReadiness::DeliverablesReady,
            "Expected DeliverablesReady after writing {rel}"
        );
        wm.update_progress("active", "completed").unwrap();
    }
    // Footer.tsx already exists from Step 1 -> Substep 4.4 ("Footer with docs, CLI ref, repo links") is DeliverablesReady!
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 4);

    // 5. Step 5 (`CtaSection.tsx + HomePage.tsx`): CtaSection.tsx alone must NOT close Step 5!
    fs::write(
        temp_dir.join("src/components/sections/CtaSection.tsx"),
        "export function CtaSection() { return <section>install command copy button</section>; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&[
            "src/components/sections/CtaSection.tsx".to_string()
        ]),
        0
    );
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 4);
    fs::write(
        temp_dir.join("src/pages/HomePage.tsx"),
        "export function HomePage() { return <main />; }",
    )
    .unwrap();
    // Agent skips update_progress on Step 5.2 and runs Step 6's `bun run lint && bun run build` ->
    // Stage 0 closes Step 5's subplan and activates Step 6's verification subplan!
    let _ =
        wm.reconcile_preceding_tasks_on_step_transition(&["src/pages/HomePage.tsx".to_string()]);
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "exec_cmd",
            &serde_json::json!({"command": "bun run lint && bun run build"}),
            true,
        ),
        1
    );
    wm.record_verification_tool_activity(
        "exec_cmd",
        &serde_json::json!({"command": "bun run lint && bun run build"}),
        true,
    );
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 5);
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("bun run lint && bun run build")
    );

    // 6. Step 6 Verification substeps: `bun run lint && bun run build` -> Browser QA -> `Fix ...` -> Final regression!
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "browser_navigate",
            &serde_json::json!({"url": "http://127.0.0.1:4173"}),
            true,
        ),
        1
    );
    wm.record_verification_tool_activity("browser_screenshot", &serde_json::json!({}), true);
    wm.record_verification_tool_activity(
        "browser_emulate",
        &serde_json::json!({"width": 390, "height": 844}),
        true,
    );
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);

    // Patching a CSS defect transitions Browser QA -> "Fix any geometry, contrast, or responsive issues found"
    wm.invalidate_verification_evidence_on_code_mutation(&["src/index.css".to_string()]);
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "patch_file",
            &serde_json::json!({"path": "src/index.css"}),
            true,
        ),
        1
    );
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Fix any geometry, contrast, or responsive issues found")
    );

    // Re-auditing in browser + running clean `bun run lint && bun run build` advances `Fix ...` -> Final regression!
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "exec_cmd",
            &serde_json::json!({"command": "bun run lint && bun run build"}),
            true,
        ),
        1
    );
    wm.record_verification_tool_activity(
        "exec_cmd",
        &serde_json::json!({"command": "bun run lint && bun run build"}),
        true,
    );
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Run final regression build, lint, and pre-completion verification")
    );
    wm.update_progress("active", "completed").unwrap();
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest59_hero_with_terminal_replay_waits_for_hero_section_and_ignores_data_helpers() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest59_hero_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/data")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Foundation tokens: src/index.css".to_string(),
        "Data modules: src/data/terminal.ts".to_string(),
        "Hero with live terminal replay".to_string(),
        "Verify: bun run build and lint".to_string(),
    ];
    wm.init_plan("minicode landing page", &steps).unwrap();

    fs::write(temp_dir.join("src/index.css"), "@theme { --bg: #09090b; }").unwrap();
    fs::write(
        temp_dir.join("src/data/terminal.ts"),
        "export const FRAMES = [];",
    )
    .unwrap();
    wm.update_progress("1", "completed").unwrap();
    wm.update_progress("2", "completed").unwrap();
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Hero with live terminal replay")
    );

    // Writing `TerminalPreview.tsx` (companion after `"with"`) while `src/data/terminal.ts` exists
    // MUST NOT prematurely satisfy `"Hero with live terminal replay"` before `HeroSection.tsx` exists!
    fs::write(
        temp_dir.join("src/components/TerminalPreview.tsx"),
        "export function TerminalPreview() { return <div />; }",
    )
    .unwrap();
    assert_eq!(wm.active_step_readiness(), ActiveStepReadiness::InProgress);
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/TerminalPreview.tsx".to_string()]),
        0
    );
    assert_eq!(wm.read_parsed_tasks()[2].status, TaskItemStatus::InProgress);

    // Pure `src/data/*` helper files must also never satisfy UI section clauses on their own
    fs::write(
        temp_dir.join("src/data/hero.ts"),
        "export const HERO_COPY = 'minicode';",
    )
    .unwrap();
    assert_eq!(wm.active_step_readiness(), ActiveStepReadiness::InProgress);

    // Creating the actual `HeroSection.tsx` component satisfies `<Subject> with <Companion>`!
    fs::write(
        temp_dir.join("src/components/HeroSection.tsx"),
        "export function HeroSection() { return <section />; }",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    assert_eq!(
        wm.reconcile_workspace_tasks(&["src/components/HeroSection.tsx".to_string()]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[2].status, TaskItemStatus::Completed);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest59_piped_build_failure_does_not_mark_static_verified_or_advance_step() {
    assert!(WorkingMemory::output_indicates_build_or_lint_failure(
        "src/components/CtaSection.tsx(4,10): error TS6133: 'Check' is declared but its value is never read.\n"
    ));
    assert!(WorkingMemory::output_indicates_build_or_lint_failure(
        "error[E0425]: cannot find value `foo` in this scope\n"
    ));
    assert!(WorkingMemory::output_indicates_build_or_lint_failure(
        "✖ 2 problems (2 errors, 0 warnings)\n"
    ));
    assert!(WorkingMemory::output_indicates_build_or_lint_failure(
        "✓ built in 0.9s\nEXIT=1\n"
    ));
    assert!(!WorkingMemory::output_indicates_build_or_lint_failure(
        "vite v7.3.1 building for production...\n✓ 42 modules transformed.\n✓ built in 1.24s\n"
    ));

    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest59_pipe_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Build CtaSection.tsx".to_string(),
        "Verify: bun run build, lint, and browser QA".to_string(),
    ];
    wm.init_plan("minicode landing page", &steps).unwrap();
    fs::write(
        temp_dir.join("src/components/CtaSection.tsx"),
        "export function CtaSection() { return <section />; }",
    )
    .unwrap();

    let build_args = serde_json::json!({"command": "bun run build 2>&1 | tail -30"});
    let ts_err_out = "src/components/CtaSection.tsx(4,10): error TS6133: 'Check' is declared but its value is never read.\n";

    // Piped command exited 0 (`tool_success = true`), so output check must reject it!
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_output("exec_cmd", &build_args, true, ts_err_out),
        0
    );
    wm.record_verification_tool_activity_with_output("exec_cmd", &build_args, true, ts_err_out);
    assert!(!wm.load_verification_evidence().static_build_verified);
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::InProgress);

    // Clean build output succeeds, advances Step 1 -> Step 2, and records `static_build_verified`!
    let clean_out = "vite v7.3.1 building for production...\n✓ built in 1.18s\n";
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_output("exec_cmd", &build_args, true, clean_out),
        1
    );
    wm.record_verification_tool_activity_with_output("exec_cmd", &build_args, true, clean_out);
    assert!(wm.load_verification_evidence().static_build_verified);
    assert_eq!(wm.read_parsed_tasks()[0].status, TaskItemStatus::Completed);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest60_synthesize_compound_deliverable_substeps() {
    // Foundation/setup step stays atomic (does NOT split font names on `+`)
    let s1 = "Foundation & design tokens: Read minikit_docs + UI skills, configure index.html metadata, install Inter + JetBrains Mono + Space Grotesk fonts, replace src/index.css";
    assert!(WorkingMemory::synthesize_compound_deliverable_substeps(s1).is_empty());

    // Step 2: 3 `+`-separated deliverables without semicolons -> 3 substeps preserving `TerminalPreview`
    let s2 = "Hero + nav + live terminal fragment: Build exposed hairline Header nav, asymmetric 60/40 Hero (<=2-line H1, <=10 words, install command copy, primary CTA) paired with interactive live TerminalPreview (data-ui=true) switching real agent runs";
    let subs2 = WorkingMemory::synthesize_compound_deliverable_substeps(s2);
    assert_eq!(subs2.len(), 3, "got: {:?}", subs2);
    assert!(subs2[0].starts_with("Hero:"));
    assert!(subs2[1].starts_with("Nav:"));
    assert!(subs2[2].contains("TerminalPreview"), "got: {}", subs2[2]);

    // Step 3: 4 `+` labels paired with 4 `;` descriptions
    let s3 = "Philosophy + performance + swarm + council: Build 'Evidence Before Assertions' pipeline visual; live interactive Rust vs Node/Python memory & cold-start benchmark configurator (sliders updating tabular-nums); Autonomous Swarm worktree DAG inspector; Multi-Agent Council 4-perspective disagreement synthesis matrix.";
    let subs3 = WorkingMemory::synthesize_compound_deliverable_substeps(s3);
    assert_eq!(subs3.len(), 4, "got: {:?}", subs3);
    assert!(subs3[0].starts_with("Philosophy:"));
    assert!(subs3[1].starts_with("Performance:"));
    assert!(subs3[2].starts_with("Swarm:"));
    assert!(subs3[3].starts_with("Council:"));

    // Step 5: 5 `+` labels paired with 4 `;` descriptions (merges `CTA + footer` onto final clause)
    let s5 = "Dual-mode + comparison + principles + CTA + footer: Build Interactive Ratatui TUI vs Headless --json-stream NDJSON switcher; honest minicode vs Claude Code / Cursor / Aider / Codex CLI engineering matrix; Core Engineering Principles grid; install CTA block and Swiss colophon footer.";
    let subs5 = WorkingMemory::synthesize_compound_deliverable_substeps(s5);
    assert_eq!(subs5.len(), 4, "got: {:?}", subs5);
    assert!(subs5[0].starts_with("Dual-mode:"));
    assert!(subs5[1].starts_with("Comparison:"));
    assert!(subs5[2].starts_with("Principles:"));
    assert!(subs5[3].starts_with("CTA + footer:"));

    // Verify `SiteHeader.tsx`, `HeroSection.tsx`, and `TerminalPreview.tsx` each satisfy their substep on disk
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest60_subs_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/layout")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();
    let wm = WorkingMemory::new(&temp_dir);
    wm.init_two_tier_plan_with_substeps(
        "minicode landing page",
        &[s2.to_string()],
        &[subs2],
        None,
        None,
    )
    .unwrap();

    fs::write(
        temp_dir.join("src/components/sections/HeroSection.tsx"),
        "export function HeroSection() { return <section />; }",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();

    fs::write(
        temp_dir.join("src/components/layout/SiteHeader.tsx"),
        "export function SiteHeader() { return <header><nav /></header>; }",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "completed").unwrap();

    fs::write(
        temp_dir.join("src/components/sections/TerminalPreview.tsx"),
        "export function TerminalPreview() { return <div data-ui=\"true\" />; }",
    )
    .unwrap();
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest60_future_stub_file_does_not_prematurely_close_earlier_step() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest60_stub_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/layout")).unwrap();
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Foundation & design tokens: replace src/index.css".to_string(),
        "Hero + nav + live terminal fragment: Build Header nav, Hero, and TerminalPreview"
            .to_string(),
        "Philosophy + performance + swarm + council: Build Philosophy, Performance, Swarm, Council"
            .to_string(),
        "Code intelligence + security: Build CodeIntel and Security".to_string(),
        "CTA + footer: Build CTA and SiteFooter".to_string(),
    ];
    wm.init_plan("minicode landing page", &steps).unwrap();
    fs::write(temp_dir.join("src/index.css"), ":root { --bg: #0b0c10; }").unwrap();
    wm.update_progress("active", "completed").unwrap();

    // Step 2 is active `[>]`, and its 3 components exist on disk while the agent wires RootLayout + stub SiteFooter
    fs::write(
        temp_dir.join("src/components/layout/SiteHeader.tsx"),
        "export function SiteHeader() { return <header />; }",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/sections/HeroSection.tsx"),
        "export function HeroSection() { return <section />; }",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/sections/TerminalPreview.tsx"),
        "export function TerminalPreview() { return <div />; }",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/layout/SiteFooter.tsx"),
        "export function SiteFooter() { return <footer />; }",
    )
    .unwrap();

    // Writing a stub `SiteFooter.tsx` (owned by Step 5) while Steps 3 & 4 are completely unstarted
    // MUST NOT prematurely close Step 2!
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&[
            "src/components/layout/SiteFooter.tsx".to_string()
        ]),
        0
    );
    assert_eq!(wm.read_parsed_tasks()[1].status, TaskItemStatus::InProgress);

    // Once the agent genuinely begins Step 3 (immediately adjacent, `first_uncompleted..2` satisfied),
    // Step 2 cleanly transitions to `[x]`!
    fs::write(
        temp_dir.join("src/components/sections/PhilosophySection.tsx"),
        "export function PhilosophySection() { return <section />; }",
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_preceding_tasks_on_step_transition(&[
            "src/components/sections/PhilosophySection.tsx".to_string()
        ]),
        1
    );
    assert_eq!(wm.read_parsed_tasks()[1].status, TaskItemStatus::Completed);
    assert_eq!(wm.read_parsed_tasks()[2].status, TaskItemStatus::InProgress);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest60_code_mutation_after_100_percent_reopens_final_verification_step_and_clears_stale_review(
) {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest60_reopen_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Build TerminalPreview.tsx".to_string(),
        "Verification & polish: Run bun run build, lint, and browser QA".to_string(),
    ];
    let step_subs = vec![
        Vec::new(),
        vec![
            "Run static build, typecheck, and lint verification".to_string(),
            "Verify responsive tablet & mobile viewports and resolve layout issues".to_string(),
            "Run final regression build, lint, and pre-completion verification".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps(
        "minicode landing page",
        &steps,
        &step_subs,
        Some("# Architecture\nModular landing page"),
        None,
    )
    .unwrap();

    fs::write(
        temp_dir.join("src/components/sections/TerminalPreview.tsx"),
        "export function TerminalPreview() { return <div />; }",
    )
    .unwrap();
    wm.update_progress("active", "completed").unwrap();

    // Complete all 3 verification substeps
    for cmd in [
        ("exec_cmd", serde_json::json!({"command": "bun run build"})),
        ("browser_emulate", serde_json::json!({"viewport": "mobile"})),
        ("browser_qa_audit", serde_json::json!({})),
        ("exec_cmd", serde_json::json!({"command": "bun run build"})),
    ] {
        wm.record_verification_tool_activity(cmd.0, &cmd.1, true);
    }
    wm.update_progress(
        "Run static build, typecheck, and lint verification",
        "completed",
    )
    .unwrap();
    wm.update_progress(
        "Verify responsive tablet & mobile viewports and resolve layout issues",
        "completed",
    )
    .unwrap();
    wm.record_verification_tool_activity(
        "exec_cmd",
        &serde_json::json!({"command": "bun run build"}),
        true,
    );
    wm.update_progress("active", "completed").unwrap();
    assert!(wm.is_all_project_tasks_completed());

    // Simulate a stale pre-fix `review_package.md` from `power_review`
    let sdd_dir = temp_dir.join(".minicode/sdd/landing");
    fs::create_dir_all(&sdd_dir).unwrap();
    let stale_review = sdd_dir.join("review_package.md");
    fs::write(&stale_review, "WARN: TerminalPreview.tsx has 207 lines").unwrap();

    // Mutate `TerminalPreview.tsx` after 100% completion (fixing modularity / QA bug)
    let mutated = vec!["src/components/sections/TerminalPreview.tsx".to_string()];
    wm.invalidate_verification_evidence_on_code_mutation(&mutated);
    assert!(
        !stale_review.exists(),
        "Stale review_package.md must be cleared when source code is mutated"
    );
    assert!(wm.reopen_completed_plan_on_code_mutation(&mutated));
    assert!(!wm.is_all_project_tasks_completed());

    let summary = wm.read_active_plan_summary().expect("active summary");
    assert_eq!(
        summary.active_task.as_deref(),
        Some("Run final regression build, lint, and pre-completion verification")
    );
    let prog = fs::read_to_string(wm.progress_path()).unwrap();
    assert!(prog.contains("- Status: In Progress"));
    assert!(prog.contains("Reopened for Re-Verification"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest60_archive_plan_leaves_no_orphaned_sdd_and_preserves_subtasks_and_timestamp() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest60_archive_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    wm.init_two_tier_plan_with_substeps(
        "minicode landing page",
        &["Hero + nav + terminal".to_string()],
        &[vec![
            "Hero: Build HeroSection.tsx".to_string(),
            "Nav: Build SiteHeader.tsx".to_string(),
        ]],
        None,
        None,
    )
    .unwrap();

    // Overwrite Initialized timestamp to verify preservation across `sync_direct_task_plan_from_todo`
    let todo_p = wm.canonical_todo_path();
    let todo_orig = fs::read_to_string(&todo_p).unwrap();
    let first_init_line = todo_orig
        .lines()
        .find(|l| l.starts_with("> Initialized:"))
        .unwrap()
        .to_string();
    fs::write(
        &todo_p,
        todo_orig.replacen(
            &first_init_line,
            "> Initialized: 2026-11-13 14:11:37 UTC",
            1,
        ),
    )
    .unwrap();

    crate::agent::minipower::MiniPowerEngine::set_planning_phase_state(
        &temp_dir,
        &crate::agent::minipower::PlanningPhaseState::DiscoveryWriteGuard {
            topic: "Landing".to_string(),
            open_questions: Vec::new(),
            enforce_strict: false,
            updated_at: chrono::Utc::now().to_rfc3339(),
        },
    )
    .unwrap();
    assert!(temp_dir.join(".minicode/sdd/planning_state.json").is_file());

    wm.update_progress("Hero: Build HeroSection.tsx", "completed")
        .unwrap();
    wm.update_progress("Nav: Build SiteHeader.tsx", "completed")
        .unwrap();

    crate::agent::minipower::MiniPowerEngine::set_planning_phase_state(
        &temp_dir,
        &crate::agent::minipower::PlanningPhaseState::Unlocked,
    )
    .unwrap();
    let archive_path = wm.archive_plan().unwrap().expect("archived path");
    assert!(
        !temp_dir.join(".minicode/sdd").exists(),
        ".minicode/sdd must not remain after unlocking and archiving"
    );

    let archived_body = fs::read_to_string(&archive_path).unwrap();
    assert!(
        archived_body.contains("> Created: 2026-11-13 14:11:37 UTC"),
        "Archived plan must preserve original creation timestamp, got:\n{}",
        archived_body
    );
    assert!(archived_body.contains("- [x] Hero: Build HeroSection.tsx"));
    assert!(archived_body.contains("- [x] Nav: Build SiteHeader.tsx"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest61_swarm_dag_ui_copy_and_run_kit_stack_add_not_flagged_as_verification() {
    assert!(!WorkingMemory::step_requires_runtime_verification(
        "Run kit_stack_add stack_name=react-vite"
    ));
    assert!(!WorkingMemory::step_requires_runtime_verification(
        "Swarm: interactive DAG with parallel agents, verify, merge"
    ));
    assert!(!WorkingMemory::step_requires_runtime_verification(
        "Swarm DAG: goal, parallel worktrees, verify gate, merge"
    ));

    assert!(WorkingMemory::step_requires_runtime_verification(
        "Verify dev build compiles (bun run build)"
    ));
    assert!(WorkingMemory::step_requires_runtime_verification(
        "Run bun run build and bun run lint"
    ));
    assert!(WorkingMemory::step_requires_runtime_verification(
        "Run browser QA audit across desktop and mobile viewports"
    ));
    assert!(WorkingMemory::step_requires_runtime_verification(
        "HomePage.tsx: compose all sections, verify build"
    ));
}

#[test]
fn test_minitest61_kit_stack_add_and_intermediate_build_substep_never_deadlock_steps_2_to_6() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest61_e2e_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold project: kit_stack_add react-vite into workspace root".to_string(),
        "Design tokens & base shell: src/index.css tokens, fonts, global grid/hairline utilities"
            .to_string(),
        "Hero section: src/components/sections/Hero.tsx + HeroTerminal.tsx — animated agent activity log"
            .to_string(),
        "Core narrative sections: Philosophy.tsx, Performance.tsx, Swarm.tsx (DAG), Council.tsx (multi-model)"
            .to_string(),
        "Capability sections: CodeIntelligence.tsx, Security.tsx, BrowserAutomation.tsx, Tools.tsx (150+)"
            .to_string(),
        "Interface, comparison, principles, proof, CTA: Interfaces.tsx (terminal + headless), Comparison.tsx, Principles.tsx, SocialProof.tsx, CTA.tsx, Footer.tsx"
            .to_string(),
        "Responsive verification: Dev server + browser_navigate/screenshot at 1440/768/390"
            .to_string(),
    ];
    let substeps = vec![
        vec![
            "Run kit_stack_add stack_name=react-vite".to_string(),
            "Verify dev build compiles (bun run build)".to_string(),
        ],
        vec![
            "Define @theme tokens (bg/surface/ink/accent/hairline)".to_string(),
            "Wire font stack (display + mono) via CSS".to_string(),
            "Add global grid background + selection styles".to_string(),
        ],
        vec![
            "Hero copy + dual CTA".to_string(),
            "Terminal preview with realistic agent trace".to_string(),
            "Live status ticker with tabular-nums metrics".to_string(),
        ],
        vec![
            "Philosophy: 'Evidence before assertions' with verification pipeline".to_string(),
            "Performance: lightweight footprint metrics + live benchmark slider".to_string(),
            "Swarm: interactive DAG with parallel agents, verify, merge".to_string(),
            "Council: model comparison + disagreement resolution".to_string(),
        ],
        vec![
            "CodeGraph/AST/PageRank visual".to_string(),
            "Security: sandbox, redaction, credential storage".to_string(),
            "Browser HUD with cursor + execution status".to_string(),
            "Tools: 10 capability groups grid".to_string(),
        ],
        vec![
            "Two interaction modes".to_string(),
            "Comparison table vs conventional agents".to_string(),
            "Built for serious engineering (6 principles)".to_string(),
            "Social proof placeholders (no fake data)".to_string(),
            "Final CTA + colophon footer".to_string(),
        ],
        vec![
            "Start dev server in background".to_string(),
            "Screenshot 3 viewports, check no overflow, h1 <=2 lines".to_string(),
            "Fix layout issues, re-verify".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps(
        "minicode premium landing page",
        &steps,
        &substeps,
        None,
        None,
    )
    .unwrap();

    // 1. `kit_stack_add` creates `package.json` and auto-completes Substep 1.1 immediately!
    fs::write(
        temp_dir.join("package.json"),
        r#"{"name":"minicode-landing","scripts":{"dev":"vite","build":"tsc && vite build"}}"#,
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "kit_stack_add",
            &serde_json::json!({"stack_name": "react-vite"}),
            true,
        ),
        1
    );
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Verify dev build compiles (bun run build)")
    );

    // 2. Agent skips intermediate `bun run build` on empty scaffold and writes `src/index.css` (Step 2):
    //    Step 1's deferrable static smoke substep auto-closes (since Step 7 enforces verification),
    //    advancing `todo.md` to Step 2 and flagging Substep 2.1 `DeliverablesReady`!
    fs::write(
        temp_dir.join("src/index.css"),
        "@theme { --color-bg: #0b0c0e; --color-surface: #12141a; --color-ink: #f4f4f6; --color-accent: #f97316; --color-hairline: #23262f; --font-display: 'Space Grotesk'; --font-mono: 'JetBrains Mono'; }\n.bg-grid { background-image: linear-gradient(#23262f 1px, transparent 1px); }\n::selection { background: #f97316; }",
    )
    .unwrap();
    assert!(wm.reconcile_preceding_tasks_on_step_transition(&["src/index.css".to_string()]) >= 1);
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 1);
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );

    // 3. Agent writes `HeroTerminal.tsx` + `Hero.tsx` (Step 3) -> Step 2 auto-closes (`2/7`)!
    fs::write(
        temp_dir.join("src/components/sections/HeroTerminal.tsx"),
        "export function HeroTerminal() { return <div className=\"tabular-nums\">live status metrics</div>; }",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/sections/Hero.tsx"),
        "export function Hero() { return <section><h1>Precision CLI</h1></section>; }",
    )
    .unwrap();
    assert!(
        wm.reconcile_preceding_tasks_on_step_transition(&[
            "src/components/sections/Hero.tsx".to_string()
        ]) >= 1
    );
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 2);
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );

    // 4. Step 4 (`Philosophy`, `Performance`, `Swarm` with `, verify, merge`, `Council`):
    for (rel, body) in [
        (
            "src/components/sections/Philosophy.tsx",
            "export function Philosophy() { return <section />; }",
        ),
        (
            "src/components/sections/Performance.tsx",
            "export function Performance() { return <section />; }",
        ),
        (
            "src/components/sections/Swarm.tsx",
            "export function Swarm() { return <section />; }",
        ),
        (
            "src/components/sections/Council.tsx",
            "export function Council() { return <section />; }",
        ),
    ] {
        fs::write(temp_dir.join(rel), body).unwrap();
        wm.reconcile_preceding_tasks_on_step_transition(&[rel.to_string()]);
        assert_eq!(
            wm.active_step_readiness(),
            ActiveStepReadiness::DeliverablesReady,
            "Expected DeliverablesReady right after writing {}",
            rel
        );
    }
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 3);
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 3);

    // 5. Step 5 (`CodeIntelligence.tsx` -> `CodeGraph/AST/PageRank visual`, `Security.tsx`, `BrowserAutomation.tsx`, `Tools.tsx`):
    for (rel, body) in [
        (
            "src/components/sections/CodeIntelligence.tsx",
            "export function CodeIntelligence() { return <section />; }",
        ),
        (
            "src/components/sections/Security.tsx",
            "export function Security() { return <section />; }",
        ),
        (
            "src/components/sections/BrowserAutomation.tsx",
            "export function BrowserAutomation() { return <section />; }",
        ),
        (
            "src/components/sections/Tools.tsx",
            "export function Tools() { return <section />; }",
        ),
    ] {
        fs::write(temp_dir.join(rel), body).unwrap();
        wm.reconcile_preceding_tasks_on_step_transition(&[rel.to_string()]);
        assert_eq!(
            wm.active_step_readiness(),
            ActiveStepReadiness::DeliverablesReady,
            "Expected DeliverablesReady right after writing {}",
            rel
        );
    }
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 4);
    let s5_summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(s5_summary.completed_tasks, 4);
    assert_eq!(
        s5_summary.tasks[4]
            .sub_tasks
            .iter()
            .filter(|t| t.status == TaskItemStatus::Completed)
            .count(),
        3
    );

    // 6. Step 6 (`Interfaces.tsx` -> `Two interaction modes`, `Comparison.tsx`, `Principles.tsx` -> `(6 principles)`, `SocialProof.tsx`, `CTA.tsx` + `Footer.tsx`):
    for (rel, body) in [
        (
            "src/components/sections/Interfaces.tsx",
            "export function Interfaces() { return <section />; }",
        ),
        (
            "src/components/sections/Comparison.tsx",
            "export function Comparison() { return <section />; }",
        ),
        (
            "src/components/sections/Principles.tsx",
            "export function Principles() { return <section />; }",
        ),
        (
            "src/components/sections/SocialProof.tsx",
            "export function SocialProof() { return <section />; }",
        ),
    ] {
        fs::write(temp_dir.join(rel), body).unwrap();
        wm.reconcile_preceding_tasks_on_step_transition(&[rel.to_string()]);
        assert_eq!(
            wm.active_step_readiness(),
            ActiveStepReadiness::DeliverablesReady,
            "Expected DeliverablesReady right after writing {}",
            rel
        );
    }
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 5);

    // Substep 6.5 (`Final CTA + colophon footer`) requires BOTH `CTA.tsx` AND `Footer.tsx`!
    fs::write(
        temp_dir.join("src/components/sections/CTA.tsx"),
        "export function CTA() { return <section />; }",
    )
    .unwrap();
    wm.reconcile_preceding_tasks_on_step_transition(&[
        "src/components/sections/CTA.tsx".to_string()
    ]);
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::InProgress,
        "Substep 6.5 must remain InProgress until Footer.tsx is also written"
    );

    fs::write(
        temp_dir.join("src/components/sections/Footer.tsx"),
        "export function Footer() { return <footer />; }",
    )
    .unwrap();
    wm.reconcile_preceding_tasks_on_step_transition(&[
        "src/components/sections/Footer.tsx".to_string()
    ]);
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );

    // 7. Starting `bun run build` for Step 7 closes Step 6 and lands cleanly on Step 7 (`6/7`)!
    assert!(
        wm.reconcile_verification_substep_on_tool_transition(
            "exec_cmd",
            &serde_json::json!({"command": "bun run build"}),
            true,
        ) >= 1
    );
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 6);
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Start dev server in background")
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest61_subplan_blocks_out_of_order_todo_corruption_or_reconciles_in_order() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest61_order_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold project: kit_stack_add react-vite into workspace root".to_string(),
        "Design tokens & base shell: src/index.css tokens".to_string(),
        "Hero section: src/Hero.tsx".to_string(),
        "Responsive verification: Dev server + browser_screenshot".to_string(),
    ];
    let substeps = vec![
        vec![
            "Run kit_stack_add stack_name=react-vite".to_string(),
            "Verify dev build compiles (bun run build)".to_string(),
        ],
        vec!["Define @theme tokens".to_string()],
        vec!["Build Hero.tsx".to_string()],
        vec!["Verify viewports".to_string()],
    ];
    wm.init_two_tier_plan_with_substeps("landing page", &steps, &substeps, None, None)
        .unwrap();

    // Before Step 1 deliverables (`package.json`) exist on disk, attempting to mark Step 2 Completed
    // MUST return an error and MUST NOT mark Step 2 `[x]` out-of-order in `todo.md`!
    let err = wm.update_progress("Design tokens & base shell", "Completed");
    assert!(err.is_err());
    let m_before = &wm.read_roadmap_milestones()[0].tasks;
    assert_eq!(m_before[0].status, TaskItemStatus::InProgress);
    assert_eq!(m_before[1].status, TaskItemStatus::Pending);

    // Once Step 1 (`package.json`) and Step 2 (`src/index.css`) exist on disk, calling
    // `update_progress("Design tokens & base shell", "Completed")` reconciles Step 1 -> Step 2 in order
    // and activates Step 3's subplan!
    fs::write(temp_dir.join("package.json"), r#"{"name":"app"}"#).unwrap();
    fs::write(
        temp_dir.join("src/index.css"),
        "@theme { --color-bg: #000; }",
    )
    .unwrap();
    wm.update_progress("Design tokens & base shell", "Completed")
        .unwrap();

    let m_after = &wm.read_roadmap_milestones()[0].tasks;
    assert_eq!(m_after[0].status, TaskItemStatus::Completed);
    assert_eq!(m_after[1].status, TaskItemStatus::Completed);
    assert_eq!(m_after[2].status, TaskItemStatus::InProgress);
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Build Hero.tsx")
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest61_reopened_step_logs_final_completion_and_archive_skips_sdd_plan_path_marker() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest61_reopen_archive_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Build SwarmGraph.tsx".to_string(),
        "Responsive verification: Dev server + browser_screenshot".to_string(),
    ];
    let substeps = vec![
        Vec::new(),
        vec![
            "Start dev server in background".to_string(),
            "Fix layout issues, re-verify".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps("landing page", &steps, &substeps, None, None)
        .unwrap();

    fs::write(
        temp_dir.join("src/components/sections/SwarmGraph.tsx"),
        "export function SwarmGraph() { return <svg />; }",
    )
    .unwrap();
    wm.update_progress("active", "Completed").unwrap();
    wm.update_progress("Start dev server in background", "Completed")
        .unwrap();
    wm.update_progress("Fix layout issues, re-verify", "Completed")
        .unwrap();
    assert!(wm.is_all_project_tasks_completed());

    // Mutate `SwarmGraph.tsx` -> reopens `"Fix layout issues, re-verify"`
    let mutated = vec!["src/components/sections/SwarmGraph.tsx".to_string()];
    wm.invalidate_verification_evidence_on_code_mutation(&mutated);
    assert!(wm.reopen_completed_plan_on_code_mutation(&mutated));

    // Re-completing `"Fix layout issues, re-verify"` after reopen MUST append a new Completed log line!
    wm.update_progress("Fix layout issues, re-verify", "Completed")
        .unwrap();
    // Immediate duplicate call without reopen stays deduplicated
    wm.update_progress("Fix layout issues, re-verify", "Completed")
        .unwrap();

    let prog_raw = fs::read_to_string(wm.progress_path()).unwrap();
    let fix_completed_lines: Vec<&str> = prog_raw
        .lines()
        .filter(|l| l.ends_with("**Completed**: Fix layout issues, re-verify"))
        .collect();
    assert_eq!(
        fix_completed_lines.len(),
        2,
        "Expected 2 Completed entries (initial + post-reopen), got:\n{}",
        prog_raw
    );
    let reopen_pos = prog_raw.find("Reopened for Re-Verification").unwrap();
    let last_completed_pos = prog_raw
        .rfind("**Completed**: Fix layout issues, re-verify")
        .unwrap();
    assert!(
        last_completed_pos > reopen_pos,
        "Final Completed entry must appear AFTER Reopened for Re-Verification:\n{}",
        prog_raw
    );

    // Populate `.minicode/sdd/landing/` with both internal `plan-path` marker and `verification_report.md`
    let sdd_slug = temp_dir.join(".minicode/sdd/landing");
    fs::create_dir_all(&sdd_slug).unwrap();
    fs::write(
        sdd_slug.join("plan-path"),
        "MARKER_THAT_MUST_NOT_LEAK_INTO_ARCHIVE",
    )
    .unwrap();
    fs::write(
        sdd_slug.join("verification_report.md"),
        "## Verification Report\nAll 3 viewports passed with 0 console errors.",
    )
    .unwrap();

    let archive_path = wm.archive_plan().unwrap().expect("archive path");
    let archived = fs::read_to_string(&archive_path).unwrap();
    assert!(
        !archived.contains("MARKER_THAT_MUST_NOT_LEAK_INTO_ARCHIVE"),
        "Internal SDD `plan-path` marker must never leak into archived plan:\n{}",
        archived
    );
    assert!(archived.contains("## Verification Report"));
    assert!(!temp_dir.join(".minicode/sdd").exists());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest62_hybrid_assembly_and_viewport_emulate_stage_progression() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest62_hybrid_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/pages")).unwrap();

    // 1. Comma-separated 6-item LHS without explicit `step` field still decomposes into 6 substeps
    let s8 = "Interfaces, comparison, principles, social proof, CTA, footer: Interfaces: interactive TTY vs headless stream toggle with JSON preview. Comparison: honest matrix vs Claude Code/Cursor/Aider/Codex CLI. Principles: 6 cards. Social proof: GitHub stars/version/OSS/metrics. Closing CTA + colophon footer.";
    let subs8 = WorkingMemory::synthesize_compound_deliverable_substeps(s8);
    assert_eq!(subs8.len(), 6, "got: {:?}", subs8);

    // 2. Detached async `minitask` build output MUST NOT prematurely count as verification success!
    //    Verified via structured runtime state (`MiniDevRegistry::mark_command_detached`) rather
    //    than emoji string-prefix matching — even plain non-emoji output is rejected while detached!
    let dev_reg = crate::dev::registry::get_global_dev_registry();
    let detached_id = crate::dev::models::DevProcessId::new(Some("test-detached-build"));
    dev_reg.mark_command_detached(&detached_id, "cargo build");
    let build_args = serde_json::json!({ "command": "cargo build" });
    assert!(!WorkingMemory::is_effective_tool_verification_success(
        "exec_cmd",
        &build_args,
        true,
        "Compiling minicode v0.4.0 (running in background without emoji prefix)"
    ));
    dev_reg.clear_detached_command(&detached_id);
    assert!(WorkingMemory::is_effective_tool_verification_success(
        "exec_cmd",
        &build_args,
        true,
        "Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.20s"
    ));

    // Verb-agnostic structural clause decomposition (works with un-allowlisted verbs & bare file lists)
    let custom_verb_hybrid =
        "Assembly + QA: Link components into AppShell, run bun run build, browser screenshot 1440/375";
    let subs_custom_hybrid =
        WorkingMemory::synthesize_hybrid_assembly_verification_substeps(custom_verb_hybrid);
    assert_eq!(subs_custom_hybrid.len(), 5, "got: {:?}", subs_custom_hybrid);
    assert_eq!(subs_custom_hybrid[0], "Link components into AppShell");

    let custom_sentences = "Foundation: tokens: Craft src/index.css tokens. Author index.html metadata. Mount RootLayout shell.";
    let subs_custom_sent =
        WorkingMemory::synthesize_compound_deliverable_substeps(custom_sentences);
    assert_eq!(subs_custom_sent.len(), 3, "got: {:?}", subs_custom_sent);

    let bare_files = "src/Header.tsx + src/Hero.tsx + src/Footer.tsx";
    let subs_bare = WorkingMemory::synthesize_compound_deliverable_substeps(bare_files);
    assert_eq!(subs_bare.len(), 3, "got: {:?}", subs_bare);

    // 3. Hybrid Step 9 (`Assembly + verification`) synthesizes 5 substeps and advances stage-by-stage
    let s9 = "Assembly + verification: Wire all sections into HomePage, run tsc + eslint + vite build, start dev server, screenshot 1440/768/375, inspect layout/overflow/console/interactions, remediate.";
    let subs9 = WorkingMemory::synthesize_hybrid_assembly_verification_substeps(s9);
    assert_eq!(subs9.len(), 5, "got: {:?}", subs9);
    assert_eq!(subs9[0], "Wire all sections into HomePage");

    let wm = WorkingMemory::new(&temp_dir);
    wm.init_two_tier_plan_with_substeps(
        "minicode premium landing page",
        &[s9.to_string()],
        &[subs9],
        None,
        None,
    )
    .unwrap();

    // Write `HomePage.tsx` and run `bun run build`: Stage 0.5 auto-completes `Wire all sections into HomePage`!
    fs::write(
        temp_dir.join("src/pages/HomePage.tsx"),
        "export function HomePage() { return <main />; }",
    )
    .unwrap();
    let bun_build = serde_json::json!({ "command": "bun run build" });
    wm.record_verification_tool_activity_with_output(
        "exec_cmd",
        &bun_build,
        true,
        "vite v7.3.1 building for production...\n✓ built in 1.12s",
    );
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_output(
            "exec_cmd",
            &bun_build,
            true,
            "vite v7.3.1 building for production...\n✓ built in 1.12s",
        ),
        1
    );
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Run static build, typecheck, and lint verification")
    );

    // Start browser / desktop screenshot: Stage 1 -> Stage 2
    let shot_args = serde_json::json!({ "path": "desktop.png" });
    wm.record_verification_tool_activity("browser_screenshot", &shot_args, true);
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "browser_screenshot",
            &shot_args,
            true
        ),
        1
    );
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Start dev server and verify desktop browser layout & QA")
    );

    // Switch to mobile viewport (`375x812`) and screenshot: Stage 2 -> Stage 3
    let mobile_emulate = serde_json::json!({ "width": 375, "height": 812 });
    wm.record_verification_tool_activity("browser_emulate", &mobile_emulate, true);
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "browser_emulate",
            &mobile_emulate,
            true
        ),
        1
    );
    wm.record_verification_tool_activity("browser_screenshot", &shot_args, true);
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Verify responsive tablet & mobile viewports and resolve layout issues")
    );

    // Switch back to desktop (`1440x900`) after clean responsive QA: Stage 3 -> Stage 4!
    let desktop_emulate = serde_json::json!({ "width": 1440, "height": 900 });
    wm.record_verification_tool_activity("browser_emulate", &desktop_emulate, true);
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "browser_emulate",
            &desktop_emulate,
            true
        ),
        1
    );
    assert_eq!(
        wm.read_active_plan_summary()
            .unwrap()
            .active_task
            .as_deref(),
        Some("Run final regression build, lint, and pre-completion verification")
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest63_reopen_completed_plan_without_verify_step_appends_verify_gate_instead_of_reopening_wire_fonts(
) {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest63_reopen_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    wm.init_two_tier_plan_with_substeps(
        "minicode landing page",
        &[
            "Scaffold react-vite stack via kit_stack_add, install deps, set up Tailwind 4 tokens, fonts, global CSS, base layout shell.".to_string(),
        ],
        &[vec![
            "Run kit_stack_add(stack_name=\"react-vite\")".to_string(),
            "Add lucide-react dependency".to_string(),
            "Define CSS variables (--bg, --surface-1/2, --border, --accent, --text) in src/index.css".to_string(),
            "Wire fonts (Space Grotesk + Inter + JetBrains Mono) with font-display swap".to_string(),
        ]],
        None,
        None,
    )
    .unwrap();

    wm.update_progress("1", "Completed").unwrap();
    wm.update_progress("2", "Completed").unwrap();
    wm.update_progress("3", "Completed").unwrap();
    wm.update_progress("4", "Completed").unwrap();
    assert!(wm.is_all_project_tasks_completed());

    // Now write `src/data/terminal.ts` — must NOT falsely reopen `"Wire fonts..."`!
    let mutated = vec!["src/data/terminal.ts".to_string()];
    assert!(wm.reopen_completed_plan_on_code_mutation(&mutated));
    assert!(!wm.is_all_project_tasks_completed());

    let summary = wm.read_active_plan_summary().expect("active summary");
    assert_eq!(
        summary.active_task.as_deref(),
        Some("Verify build, runtime behavior, and modified workspace deliverables"),
        "Must append an explicit verification gate rather than reopening 'Wire fonts...': {:?}",
        summary
    );
    let todo_raw = fs::read_to_string(wm.canonical_todo_path()).unwrap();
    assert!(
        todo_raw.contains("[x] Wire fonts"),
        "'Wire fonts' must remain [x] Completed:\n{}",
        todo_raw
    );
    assert!(todo_raw
        .contains("- [>] Verify build, runtime behavior, and modified workspace deliverables"));

    // Also verify IntentLedger bidirectionally tracks the newly appended verification gate
    let intent_path = temp_dir.join(crate::constants::DEFAULT_INTENT_PERSISTENCE_FILE);
    let mut ledger =
        crate::context::memory::intent::IntentLedger::load_from_disk(&intent_path).unwrap();
    ledger.sync_with_working_memory(&wm, 1);
    assert_eq!(ledger.items.len(), 2);
    assert_eq!(
        ledger.items[0].status,
        crate::context::memory::intent::RequirementStatus::Completed
    );
    assert_eq!(
        ledger.items[1].status,
        crate::context::memory::intent::RequirementStatus::InProgress
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest64_dev_server_boot_smoke_structural_container_stem_and_reopened_verify_closeout() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_minitest64_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();
    fs::create_dir_all(temp_dir.join("src/layouts")).unwrap();
    fs::write(
        temp_dir.join("package.json"),
        r#"{"name":"minitest64","dependencies":{"react":"^19.0.0"}}"#,
    )
    .unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold & foundation: Run kit_stack_add(react-vite) in workspace root".to_string(),
        "Design system & shell: Configure src/index.css and src/layouts/RootLayout.tsx".to_string(),
        "Browser section: Build Browser.tsx and Tools.tsx".to_string(),
        "Verification & quality gates: Browser checks + npm run build".to_string(),
    ];
    let substeps = vec![
        vec![
            "Run kit_stack_add(react-vite)".to_string(),
            "Verify install + dev server boots".to_string(),
        ],
        Vec::new(),
        Vec::new(),
        vec![
            "Run TypeScript + ESLint static checks".to_string(),
            "Browser checks (desktop 1440x900 + mobile 390x844)".to_string(),
            "npm run build / lint passes".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps("minicode — Landing Page", &steps, &substeps, None, None)
        .unwrap();

    // 1a. Unified SDD workspace identity in `Mode: subplan` uses root roadmap title
    let sdd_subplan =
        crate::agent::minipower::MiniPowerEngine::ensure_sdd_workspace(&temp_dir, None);
    assert!(
        sdd_subplan
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("minicode-landing-page")),
        "Expected root roadmap SDD slug in subplan mode, got: {:?}",
        sdd_subplan
    );

    // 1b. `kit_stack_add` auto-closes Step 1.1 and promotes Step 1.2 ("Verify install + dev server boots")
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "kit_stack_add",
            &serde_json::json!({"stack_name": "react-vite"}),
            true,
        ),
        1
    );
    // Before dev server boots, immediate `update_progress("active", "Completed")` is guarded as duplicate of 1.1
    let (premature_mod, _) = wm.update_progress_detailed("active", "Completed").unwrap();
    assert!(!premature_mod);

    // Booting dev server / localhost probe satisfies `dev_server_boot_verified` so `update_progress("active", "Completed")` closes Step 1.2 (`1/4` macro tasks)!
    wm.record_verification_tool_activity(
        "exec_cmd",
        &serde_json::json!({"command": "curl -s http://localhost:5173"}),
        true,
    );
    let (boot_mod, boot_label) = wm.update_progress_detailed("active", "Completed").unwrap();
    assert!(boot_mod, "Expected Step 1.2 to close after dev server boot");
    assert!(boot_label.contains("Verify install + dev server boots"));
    assert_eq!(
        wm.read_roadmap_milestones()[0].completed_tasks,
        1,
        "Macro Step 1 must advance to 1/4 immediately after Step 1.2 completes"
    );

    // 1c. Also verify cross-macro transition (`reconcile_preceding_tasks_on_step_transition`) closes
    //     an unclosed `"Verify install + dev server boots"` smoke substep when Step 2 files land on disk:
    let temp_dir2 = std::env::temp_dir().join(format!(
        "minicode_test_minitest64_defer_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir2.join("src/layouts")).unwrap();
    fs::write(temp_dir2.join("package.json"), r#"{"name":"mt64b"}"#).unwrap();
    let wm2 = WorkingMemory::new(&temp_dir2);
    wm2.init_two_tier_plan_with_substeps("minicode — Landing Page", &steps, &substeps, None, None)
        .unwrap();
    wm2.reconcile_verification_substep_on_tool_transition(
        "kit_stack_add",
        &serde_json::json!({"stack_name": "react-vite"}),
        true,
    );
    fs::write(temp_dir2.join("src/index.css"), "@import 'tailwindcss';\n").unwrap();
    fs::write(
        temp_dir2.join("src/layouts/RootLayout.tsx"),
        "export function RootLayout() { return <main />; }\n",
    )
    .unwrap();
    let deferred_closed = wm2.reconcile_preceding_tasks_on_step_transition(&[
        "src/index.css".to_string(),
        "src/layouts/RootLayout.tsx".to_string(),
    ]);
    assert!(
        deferred_closed >= 1 && wm2.read_roadmap_milestones()[0].completed_tasks == 1,
        "Step 1.2 server-boot smoke substep must auto-close on transition to Step 2"
    );
    fs::remove_dir_all(temp_dir2).ok();

    // 2. Structural container-stem equivalence: `Browser.tsx` matches `src/components/sections/BrowserSection.tsx`,
    //    while `BrowserHud.tsx` does NOT falsely match `Browser.tsx`!
    fs::write(temp_dir.join("src/index.css"), "@import 'tailwindcss';\n").unwrap();
    fs::write(
        temp_dir.join("src/layouts/RootLayout.tsx"),
        "export function RootLayout() { return <main />; }\n",
    )
    .unwrap();
    wm.update_progress("active", "Completed").unwrap();

    fs::write(
        temp_dir.join("src/components/sections/BrowserHud.tsx"),
        "export function BrowserHud() { return <div />; }\n",
    )
    .unwrap();
    assert!(
        wm.resolve_candidate_on_disk("Browser.tsx").is_none(),
        "BrowserHud.tsx must NOT match Browser.tsx"
    );

    fs::write(
        temp_dir.join("src/components/sections/BrowserSection.tsx"),
        "export function BrowserSection() { return <section />; }\n",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/sections/Tools.tsx"),
        "export function Tools() { return <section />; }\n",
    )
    .unwrap();
    assert!(
        wm.resolve_candidate_on_disk("Browser.tsx").is_some(),
        "BrowserSection.tsx must resolve for Browser.tsx via structural container-stem equivalence"
    );
    assert_eq!(
        wm.active_step_readiness(),
        ActiveStepReadiness::DeliverablesReady
    );
    wm.update_progress("active", "Completed").unwrap();

    // 3. Complete Step 4 (3 substeps), write a `review-*.diff`, mutate source file, verify stale diff
    //    is removed and `power_verify` auto-closes reopened final substep `4.3` (`4/4` completed)!
    assert!(wm.is_tactical_subplan());
    wm.update_progress("active", "Completed").unwrap();
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);
    wm.update_progress("active", "Completed").unwrap();
    wm.record_verification_tool_activity(
        "exec_cmd",
        &serde_json::json!({"command": "npm run build"}),
        true,
    );
    wm.update_progress("active", "Completed").unwrap();
    assert!(wm.is_all_project_tasks_completed());

    let diff_pkg = crate::agent::minipower::MiniPowerEngine::write_review_package(
        &temp_dir,
        None,
        Some("worktree"),
        Some("head"),
        "- old\n+ new",
    )
    .unwrap();
    assert!(diff_pkg.is_file());

    let fix_files = vec!["src/layouts/RootLayout.tsx".to_string()];
    wm.invalidate_verification_evidence_on_code_mutation(&fix_files);
    assert!(
        !diff_pkg.exists(),
        "Stale review-*.diff must be deleted when source code is mutated after review"
    );
    assert!(wm.reopen_completed_plan_on_code_mutation(&fix_files));
    assert!(!wm.is_all_project_tasks_completed());

    // Re-verify browser QA (clears `dirty_since_browser_qa`) and run `power_verify` -> auto-closes final substep!
    wm.record_verification_tool_activity("browser_screenshot", &serde_json::json!({}), true);
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "power_verify",
            &serde_json::json!({}),
            true,
        ),
        1
    );
    assert!(
        wm.is_all_project_tasks_completed(),
        "Final reopened build/lint substep must auto-close when power_verify succeeds cleanly"
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest90_update_progress_hyphenated_leading_digit_title_and_substep_drop() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest90_prog_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();
    let wm = WorkingMemory::new(&temp_dir);

    let steps = vec!["Build page".to_string(), "Cross-viewport QA".to_string()];
    wm.init_plan("Landing Page", &steps).unwrap();
    wm.update_progress("1", "Completed").unwrap();

    // Activate tactical sub-plan under Step 2 whose FIRST substep starts with `3-`
    wm.init_tactical_subplan(
        "Cross-viewport QA",
        &[
            "3-viewport screenshots".to_string(),
            "Console + network sweep".to_string(),
            "Banned-token audit".to_string(),
            "JS-absent render check".to_string(),
        ],
    )
    .unwrap();

    // Completing `"3-viewport screenshots"` must complete substep #1, NOT substep #3 ("Banned-token audit")
    wm.update_progress("3-viewport screenshots", "Completed")
        .unwrap();
    let sub_tasks = wm.read_task_plan_tasks();
    assert_eq!(sub_tasks[0].title, "3-viewport screenshots");
    assert_eq!(sub_tasks[0].status, TaskItemStatus::Completed);
    assert_eq!(sub_tasks[2].title, "Banned-token audit");
    assert_eq!(
        sub_tasks[2].status,
        TaskItemStatus::Pending,
        "Substep #3 must NOT be mistakenly completed by leading '3-' in substep #1's title"
    );

    // Dropping an uncompleted tactical sub-step must succeed in-place
    let dropped = wm
        .drop_step_in_place("JS-absent render check", Some("verified via static HTML"))
        .unwrap();
    assert_eq!(dropped, "JS-absent render check");
    let remaining = wm.read_task_plan_tasks();
    assert_eq!(remaining.len(), 3);
    assert!(remaining
        .iter()
        .all(|t| t.title != "JS-absent render check"));

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest65_failed_power_verify_does_not_close_substep_and_summary_preserves_macro_counts() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_minitest65_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src")).unwrap();
    fs::write(temp_dir.join("package.json"), r#"{"name":"minitest65"}"#).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Build src/App.tsx".to_string(),
        "Verification & QA".to_string(),
    ];
    let substeps = vec![
        vec![],
        vec![
            "Run static build and lint".to_string(),
            "Run power_verify pre-completion verification".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps("minicode landing page", &steps, &substeps, None, None)
        .unwrap();

    fs::write(
        temp_dir.join("src/App.tsx"),
        "export function App() { return <main>ok</main>; }\n",
    )
    .unwrap();
    wm.update_progress("1", "completed").unwrap();
    wm.update_progress("Run static build and lint", "completed")
        .unwrap();

    // Summary must report macro counts (1/2) while focusing active_task on the [>] substep!
    let summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary.total_tasks, 2);
    assert_eq!(summary.completed_tasks, 1);
    assert_eq!(
        summary.active_task.as_deref(),
        Some("Run power_verify pre-completion verification")
    );

    // Write a FAILED `last_verify.json` (`passed: false`, e.g. Gate 4 failed)
    fs::create_dir_all(wm.plan_dir()).unwrap();
    fs::write(
        wm.last_verify_path(),
        r#"{"passed": false, "summary": "Gate 4 failed"}"#,
    )
    .unwrap();

    // `power_verify` returning Ok(output) with `passed: false` MUST NOT close the final substep!
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_output(
            "power_verify",
            &serde_json::json!({}),
            true,
            "### 🛡 Verification Barrier Report\nStatus: ❌ FAILED",
        ),
        0
    );
    assert!(!wm.is_all_project_tasks_completed());

    // Once `last_verify.json` records `passed: true`, `power_verify` cleanly closes the substep!
    fs::write(
        wm.last_verify_path(),
        r#"{"passed": true, "summary": "All 4 gates passed"}"#,
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_output(
            "power_verify",
            &serde_json::json!({}),
            true,
            "### 🛡 Verification Barrier Report\nStatus: ✅ PASSED",
        ),
        1
    );
    assert!(wm.is_all_project_tasks_completed());

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest67_substep_projection_comma_artifact_clauses_and_bipartite_binding() {
    // 1. Step 5: Category header + subheader + 5 comma-delimited `.tsx` clauses -> 5 substeps
    let step5 = "Capability sections: Swarm, Council, Code Intel, Security, Browser — SwarmDAG.tsx (parallel task DAG + worktree isolation), Council.tsx (multi-model adversarial review), CodeIntelligence.tsx (AST/CodeGraph/PageRank), Security.tsx (sandbox, secrets), BrowserHUD.tsx (browser automation HUD).";
    let subs5 = WorkingMemory::synthesize_compound_deliverable_substeps(step5);
    assert_eq!(subs5.len(), 5, "got: {:?}", subs5);
    assert!(subs5[0].starts_with("Swarm: Build SwarmDAG.tsx"));
    assert!(subs5[3].starts_with("Security: Build Security.tsx"));
    assert!(subs5[4].starts_with("Browser: Build BrowserHUD.tsx"));

    // 2. Step 6: Category header + subheader + 6 comma-delimited `.tsx` clauses -> 6 substeps
    let step6 = "Lower sections: tools taxonomy, modes, comparison, principles, community, CTA — ToolTaxonomy.tsx (10 groups), TwoModes.tsx (TUI + headless streaming), Comparison.tsx (factual table), Principles.tsx (built for serious engineering), Community.tsx (honest placeholders), CTA.tsx.";
    let subs6 = WorkingMemory::synthesize_compound_deliverable_substeps(step6);
    assert_eq!(subs6.len(), 6, "got: {:?}", subs6);
    assert!(subs6[0].starts_with("Tools taxonomy: Build ToolTaxonomy.tsx"));
    assert_eq!(subs6[5], "CTA: Build CTA.tsx");

    // 3. Step 7: Integration + HTML meta + template cleanup must NOT fabricate `Build routing section` / `Build meta section`
    let step7 = "Compose HomePage + routing + meta: Wire src/pages/HomePage.tsx to compose sections, update index.html title/meta, remove template cruft (App.css, theme toggle, About/Contact pages).";
    let subs7 = WorkingMemory::synthesize_compound_deliverable_substeps(step7);
    assert!(
        subs7.is_empty(),
        "Integration/cleanup step with unbound prose nouns must stay atomic, got: {:?}",
        subs7
    );
}

#[test]
fn test_minitest74_deferred_headings_never_hijack_plan_or_corrupt_todo() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_mt74_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("minikit_docs/core")).unwrap();
    fs::create_dir_all(temp_dir.join(".minicode/plan")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let todo_path = temp_dir.join("minikit_docs/core/todo.md");
    let todo_md = r#"# Tasks & Milestone Roadmap: Roadmap

> Updated: 2026-11-20 12:52:00

## Active Milestone: Roadmap
- [x] Deploy to GitHub Pages (workflow + `base` path in `vite.config.ts`).
- [x] Optional `/docs` route with install, configuration and provider setup guides.

## Shipped — Landing page foundation
- [x] Design system + global CSS.
- [x] Hero with live terminal playback.

## Deferred — not started
- [ ] Real testimonial content once it exists (community block is already reserved).
- [ ] Screenshots or a short GIF in the hero terminal.
- [ ] Dark/light theme switch.

## Next — optional, not started
- [ ] Future interactive playground.
"#;
    fs::write(&todo_path, todo_md).unwrap();
    fs::write(
        wm.task_plan_path(),
        "# Task Plan: Roadmap\n\n> Created: 2026-11-20 12:37:02\n> Mode: direct\n\n## Objectives & Steps:\n1. [x] Deploy to GitHub Pages (workflow + `base` path in `vite.config.ts`).\n2. [>] Optional `/docs` route with install, configuration and provider setup guides.\n",
    )
    .unwrap();

    // 1. Neither `Deferred — not started` nor `Next — optional, not started` may be marked active!
    let milestones = wm.read_roadmap_milestones();
    assert!(
        milestones.iter().all(|m| !m.is_active),
        "Deferred/optional sections must never be auto-promoted as active: {:?}",
        milestones
            .iter()
            .filter(|m| m.is_active)
            .map(|m| (&m.id, &m.title))
            .collect::<Vec<_>>()
    );

    // 2. Completing `"active"` updates step #2 in task_plan.md and must NOT touch Deferred items in todo.md!
    let (modified, title) = wm.update_progress_detailed("active", "completed").unwrap();
    assert!(modified);
    assert!(title.contains("/docs"));
    let todo_after = fs::read_to_string(&todo_path).unwrap();
    assert!(
        todo_after.contains("- [ ] Real testimonial content once it exists"),
        "Deferred testimonial item must NEVER be marked [x] completed!\n{}",
        todo_after
    );
    assert!(
        !todo_after.contains("- [>] Screenshots or a short GIF"),
        "Deferred item must NEVER be auto-promoted to [>]!\n{}",
        todo_after
    );

    // 3. Plan summary and remaining hint must both agree: 2/2 completed, zero split-brain!
    let summary = wm.read_active_plan_summary().unwrap();
    assert_eq!(summary.completed_tasks, 2);
    assert_eq!(summary.total_tasks, 2);
    assert!(summary.active_task.is_none());
    let hint = wm.format_remaining_tasks_hint();
    assert!(
        hint.contains("All 2/2 tasks are already marked `[x]` Completed"),
        "got: {hint}"
    );

    // 4. Dropping a step inside an active milestone must preserve `## Shipped` and `## Deferred` sections!
    let todo_with_drop_target = todo_md.replace(
        "- [x] Optional `/docs` route with install, configuration and provider setup guides.",
        "- [>] Optional `/docs` route with install, configuration and provider setup guides.\n- [ ] Extra removable step",
    );
    fs::write(&todo_path, &todo_with_drop_target).unwrap();
    let dropped = wm
        .drop_step_in_place("Extra removable step", Some("not needed"))
        .unwrap();
    assert_eq!(dropped, "Extra removable step");
    let todo_after_drop = fs::read_to_string(&todo_path).unwrap();
    assert!(
        todo_after_drop.contains("## Shipped — Landing page foundation"),
        "drop_step_in_place must preserve ## Shipped section!\n{}",
        todo_after_drop
    );
    assert!(
        todo_after_drop.contains("## Deferred — not started"),
        "drop_step_in_place must preserve ## Deferred section!\n{}",
        todo_after_drop
    );
    assert!(
        !todo_after_drop.contains("Extra removable step"),
        "Dropped step should be removed from active milestone"
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest74_update_progress_resolves_task_dag_node_ids() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_dag_id_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join(".minicode/plan")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    wm.init_plan(
        "Landing page",
        &[
            "Design system + global CSS".to_string(),
            "Compact fixed nav and footer".to_string(),
        ],
    )
    .unwrap();
    let dag = crate::context::memory::task_dag::PlanDag {
        title: "Landing page".to_string(),
        explicit_dependencies: true,
        nodes: vec![
            crate::context::memory::task_dag::PlanDagNode {
                id: "t1_tokens".to_string(),
                title: "Design system + global CSS".to_string(),
                description: "Tokens".to_string(),
                substeps: vec![],
                target_files: vec![],
                depends_on: vec![],
                role: None,
                verify_cmd: None,
                status: TaskItemStatus::InProgress,
            },
            crate::context::memory::task_dag::PlanDagNode {
                id: "t2_shell".to_string(),
                title: "Compact fixed nav and footer".to_string(),
                description: "Shell".to_string(),
                substeps: vec![],
                target_files: vec![],
                depends_on: vec!["t1_tokens".to_string()],
                role: None,
                verify_cmd: None,
                status: TaskItemStatus::Pending,
            },
        ],
        created_at: "2026-11-20T00:00:00Z".to_string(),
        updated_at: "2026-11-20T00:00:00Z".to_string(),
    };
    dag.save(&temp_dir).unwrap();

    let (modified, title) = wm
        .update_progress_detailed("t1_tokens", "completed")
        .unwrap();
    assert!(modified);
    assert_eq!(title, "Design system + global CSS");

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest75_completed_substep_does_not_fuzzy_match_earlier_macro_step() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_mt75_sub_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("minikit_docs/core")).unwrap();
    fs::create_dir_all(temp_dir.join(".minicode/plan")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let todo_md = r#"# Tasks & Milestone Roadmap: Landing Page

## Active Milestone: Landing Page
- [x] Core product sections: philosophy, performance, swarm, council — gate flow and fixes overview
  - [x] Philosophy: gate pipeline diagram
- [x] Verification: 3-viewport QA, lint, build, power_verify
  - [x] bun run build and bun run lint clean
  - [x] power_verify gate + fixes
- [>] Deployment: GitHub Pages workflow and relative asset base
  - [>] vite base './' + build sanity from subpath
  - [ ] GitHub Actions Pages workflow
"#;
    fs::write(temp_dir.join("minikit_docs/core/todo.md"), todo_md).unwrap();
    fs::write(
        wm.task_plan_path(),
        "# Task Plan: Deployment: GitHub Pages workflow and relative asset base\n\n> Created: 2026-11-20 16:00:00\n> Mode: subplan\n> Parent Step: Deployment: GitHub Pages workflow and relative asset base\n\n## Objectives & Steps:\n1. [>] vite base './' + build sanity from subpath\n2. [ ] GitHub Actions Pages workflow\n",
    )
    .unwrap();

    let (modified, matched_title) = wm
        .update_progress_detailed("power_verify gate + fixes", "completed")
        .unwrap();
    assert!(
        !modified,
        "already-completed substep should be a clean no-op"
    );
    assert_eq!(
        matched_title, "power_verify gate + fixes",
        "Must resolve to the exact completed substep instead of fuzzy-matching Macro Step #1"
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest87_single_page_shared_files_subplan_todo_progression() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_test_mt87_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("assets")).unwrap();
    fs::create_dir_all(temp_dir.join("minikit_docs/core")).unwrap();
    fs::create_dir_all(temp_dir.join(".minicode/plan")).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Foundation: tokens, grid, header".to_string(),
        "Hero + live terminal".to_string(),
        "Philosophy: evidence before assertions".to_string(),
        "Performance / footprint".to_string(),
        "Autonomous Swarm DAG".to_string(),
        "Principles, community, CTA, footer".to_string(),
        "Verification: browser QA at 3 viewports".to_string(),
    ];
    let step_substeps = vec![
        vec![
            "Write index.html head + header markup".to_string(),
            "Write assets/styles.css tokens + grid + header".to_string(),
            "Write assets/app.js nav + reveal scaffolding".to_string(),
        ],
        vec![
            "Hero copy + CTAs markup".to_string(),
            "Terminal shell markup with status readout".to_string(),
            "CSS: hero grid, terminal chrome, glow".to_string(),
            "JS: scripted event stream with cursor + auto-typing".to_string(),
        ],
        vec![],
        vec![
            "Metric matrix markup".to_string(),
            "CSS for shared-border matrix".to_string(),
        ],
        vec![
            "DAG SVG markup + legend".to_string(),
            "JS: staged DAG activation timeline".to_string(),
        ],
        vec![
            "Principle matrix markup".to_string(),
            "Community placeholder slots".to_string(),
            "CTA band + footer".to_string(),
        ],
        vec![
            "Local static server".to_string(),
            "Browser QA audit + screenshots at 3 viewports".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps(
        "minicode landing page",
        &steps,
        &step_substeps,
        None,
        None,
    )
    .unwrap();

    // Persist matching task_dag.json where Steps 1..6 share `["index.html", "assets/styles.css", "assets/app.js"]`
    let raw_dag_args = serde_json::json!({
        "steps": [
            {"id": "t1", "title": steps[0], "target_files": ["index.html", "assets/styles.css", "assets/app.js"], "depends_on": []},
            {"id": "t2", "title": steps[1], "target_files": ["index.html", "assets/styles.css", "assets/app.js"], "depends_on": ["t1"]},
            {"id": "t3", "title": steps[2], "target_files": ["index.html", "assets/styles.css"], "depends_on": ["t2"]},
            {"id": "t4", "title": steps[3], "target_files": ["index.html", "assets/styles.css", "assets/app.js"], "depends_on": ["t3"]},
            {"id": "t5", "title": steps[4], "target_files": ["index.html", "assets/styles.css", "assets/app.js"], "depends_on": ["t4"]},
            {"id": "t6", "title": steps[5], "target_files": ["index.html", "assets/styles.css", "assets/app.js"], "depends_on": ["t5"]},
            {"id": "t7", "title": steps[6], "target_files": [], "depends_on": ["t6"]}
        ]
    });
    let dag = crate::context::memory::task_dag::PlanDag::from_plan_args(
        "minicode landing page",
        &raw_dag_args,
        &steps,
        &step_substeps,
    )
    .unwrap();
    dag.save(&temp_dir).unwrap();

    // Write full single-page static site (`index.html`, `assets/styles.css`, `assets/app.js`)
    // matching `minitest87`: `<section class="hero" id="top">` + `data-ui="true"` terminal + later sections
    let mut html = String::from(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head><title>minicode</title></head>\n<body>\n\
         <header class=\"site-head\" id=\"siteHead\"><nav class=\"nav\"></nav></header>\n\
         <main id=\"main\">\n\
         <section class=\"hero\" id=\"top\">\n  <h1 class=\"hero__title\">Autonomous agent</h1>\n\
           <a class=\"cta\" href=\"#start\">Get Started</a>\n\
           <div class=\"term\" data-ui=\"true\" aria-label=\"Live minicode terminal session\">\n\
             <div class=\"term__status\" id=\"termStatus\">READY</div>\n\
           </div>\n</section>\n\
         <section class=\"sec\" id=\"philosophy\"><h2>Evidence before assertions</h2></section>\n\
         <section class=\"sec\" id=\"performance\"><div class=\"metric__matrix\">RSS</div></section>\n\
         <section class=\"sec\" id=\"swarm\"><svg class=\"dag__svg\"></svg><div class=\"dag__legend\"></div></section>\n\
         <section class=\"sec\" id=\"principles\"><div class=\"principle__matrix\"></div></section>\n\
         <section class=\"sec\" id=\"community\"><div class=\"community__placeholder\"></div></section>\n\
         <section class=\"cta\" id=\"start\"><div class=\"cta__band\"></div></section>\n\
         </main>\n<footer class=\"foot\">footer</footer>\n</body>\n</html>\n",
    );
    for i in 0..15 {
        html.push_str(&format!("<!-- line {} -->\n", i));
    }
    fs::write(temp_dir.join("index.html"), &html).unwrap();
    fs::write(
        temp_dir.join("assets/styles.css"),
        ".hero__grid { display: grid; } .term { box-shadow: 0 0 8px orange; } .matrix { border: 1px solid #333; }\n",
    )
    .unwrap();
    fs::write(
        temp_dir.join("assets/app.js"),
        "const TERM_SCRIPT = []; function streamCursorTyping() {} function stagedDagActivationTimeline() {}\n",
    )
    .unwrap();

    // Reconcile on build completion + browser QA start: must advance past Step 1..6 directly to Step 7 (Browser QA)!
    let _ = wm.reconcile_preceding_tasks_on_step_transition(&[
        "index.html".to_string(),
        "assets/styles.css".to_string(),
        "assets/app.js".to_string(),
    ]);
    let _ = wm.reconcile_verification_substep_on_tool_transition(
        "browser_navigate",
        &serde_json::json!({"url": "http://127.0.0.1:8765/index.html"}),
        true,
    );

    let milestones = wm.read_roadmap_milestones();
    assert_eq!(
        milestones[0].completed_tasks, 6,
        "All 6 shared-file single-page build macro steps must advance cleanly instead of freezing at 1/7: {:?}",
        milestones[0].tasks
    );
    assert!(
        milestones[0].tasks[6].status == TaskItemStatus::InProgress,
        "Step 7 (Browser QA) must now be active [>], got: {:?}",
        milestones[0].tasks[6]
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest88_auto_promoted_milestone_blocks_immediate_active_double_advance() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_minitest88_double_advance_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/landing")).unwrap();
    let wm = WorkingMemory::new(&temp_dir);

    let steps = vec![
        "Design system + brand shell: Replace src/index.css and Navbar.tsx".to_string(),
        "Build Hero with interactive terminal preview in src/components/landing/Hero.tsx"
            .to_string(),
        "Product capability sections".to_string(),
        "Trust + conversion sections".to_string(),
        "Responsive + visual verification".to_string(),
    ];
    let substeps = vec![
        vec!["Write src/index.css".to_string()],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ];
    wm.init_two_tier_plan_with_substeps("minicode landing page", &steps, &substeps, None, None)
        .unwrap();

    // Complete Step 1 -> Step 2 (Hero) becomes active [>]
    fs::write(temp_dir.join("src/index.css"), ":root { --bg: #07080a; }\n").unwrap();
    let _ = wm.update_progress("1", "completed").unwrap();

    // Write Hero.tsx and run `bun run build` -> auto-reconciles Step 2 [x] and promotes Step 3 (`Product capability sections`) to [>]
    fs::write(
        temp_dir.join("src/components/landing/Hero.tsx"),
        "export function Hero() { return <section id=\"hero\">Hero</section>; }\n",
    )
    .unwrap();
    let build_args = serde_json::json!({"command": "bun run build"});
    let _ = wm.reconcile_verification_substep_on_tool_output(
        "exec_cmd",
        &build_args,
        true,
        "built in 250ms",
    );
    // Simulate exact `tool_finalize.rs` call immediately after reconciliation on the SAME tool call!
    wm.record_verification_tool_activity_with_output(
        "exec_cmd",
        &build_args,
        true,
        "built in 250ms",
    );

    // Confirm Step 2 is completed and Step 3 is now active [>]
    let mid = wm.read_roadmap_milestones();
    assert_eq!(mid[0].completed_tasks, 2);
    assert_eq!(mid[0].tasks[2].status, TaskItemStatus::InProgress);

    // Model calls `update_progress(step="active", status="completed")` intending to close Step 2!
    // Must be treated as AlreadyInStatus for Step 2 and MUST NOT prematurely mark Step 3 [x]!
    let (modified, matched) = wm.update_progress_detailed("active", "completed").unwrap();
    assert!(
        !modified,
        "Immediate active double-advance must be blocked (auto-reconciled), matched={matched}"
    );
    assert!(
        matched.contains("Hero"),
        "Must report just-completed Step 2 (Hero), got: {matched}"
    );
    let after_guard = wm.read_roadmap_milestones();
    assert_eq!(
        after_guard[0].completed_tasks, 2,
        "Step 3 (`Product capability sections`) must remain InProgress until worked on!"
    );
    assert_eq!(after_guard[0].tasks[2].status, TaskItemStatus::InProgress);

    // Once real source work for Step 3 lands on disk, `update_progress(step="active", status="completed")` completes Step 3 cleanly.
    fs::write(
        temp_dir.join("src/components/landing/Swarm.tsx"),
        "export function Swarm() { return <section id=\"swarm\">Swarm</section>; }\n",
    )
    .unwrap();
    wm.invalidate_verification_evidence_on_code_mutation(&[
        "src/components/landing/Swarm.tsx".to_string()
    ]);
    let (modified3, matched3) = wm.update_progress_detailed("active", "completed").unwrap();
    assert!(
        modified3,
        "After real Step 3 work, completing active must succeed"
    );
    assert_eq!(matched3, "Product capability sections");
    assert_eq!(wm.read_roadmap_milestones()[0].completed_tasks, 3);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest89_lockfiles_and_ignore_files_do_not_reopen_completed_plan_or_flip_subplan_count() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_minitest89_reopen_guard_{}",
        uuid::Uuid::new_v4()
    ));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold shell".to_string(),
        "Browser QA + verification".to_string(),
    ];
    let substeps = vec![
        vec!["index.html".to_string()],
        vec![
            "browser_qa_audit".to_string(),
            "Run final regression build, lint, and pre-completion verification".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps("minicode Landing Page", &steps, &substeps, None, None)
        .unwrap();

    // Mark all steps completed
    let todo_path = wm.canonical_todo_path();
    let completed_todo = fs::read_to_string(&todo_path)
        .unwrap()
        .replace("[>]", "[x]")
        .replace("[ ]", "[x]");
    fs::write(&todo_path, &completed_todo).unwrap();
    let completed_plan = fs::read_to_string(wm.task_plan_path())
        .unwrap()
        .replace("[>]", "[x]")
        .replace("[ ]", "[x]");
    fs::write(wm.task_plan_path(), &completed_plan).unwrap();

    // Lockfiles and VCS ignore dotfiles must NOT reopen a completed 100% plan
    assert!(!wm.reopen_completed_plan_on_code_mutation(&[
        "package-lock.json".to_string(),
        ".gitignore".to_string(),
        "pnpm-lock.yaml".to_string(),
        ".dockerignore".to_string(),
    ]));
    assert!(wm.is_all_project_tasks_completed());

    // Even if task_plan.md holds a stale `> Mode: subplan` while todo.md is 2/2 [x],
    // `read_active_plan_summary` must stay anchored on the 2-task macro plan (not flip to substeps).
    fs::write(
        wm.task_plan_path(),
        "# Task Plan: Browser QA + verification\n\n> Mode: subplan\n\n## Objectives & Steps:\n1. [x] a\n2. [x] b\n3. [>] c\n",
    )
    .unwrap();
    let summary = wm.read_active_plan_summary().expect("plan summary");
    assert_eq!(summary.total_tasks, 2);
    assert_eq!(summary.completed_tasks, 2);

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest7_scaffold_smoke_substep_does_not_freeze_plan_progression() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest7_todo_freeze_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir.join("src/components/sections")).unwrap();
    fs::write(
        temp_dir.join("package.json"),
        r#"{"name":"landing","dependencies":{"react":"19.0.0"}}"#,
    )
    .unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold react-vite-gsap stack: Scaffold the project, install deps, verify dev server boots."
            .to_string(),
        "Design tokens + base layer: Create index.css theme tokens".to_string(),
        "Hero section: Build Hero.tsx".to_string(),
        "Final verification: Run build, lint, and browser QA".to_string(),
    ];
    let substeps = vec![
        vec![
            "Run kit_stack_add stack_name=react-vite-gsap".to_string(),
            "Verify bun install completed and dev server starts".to_string(),
        ],
        vec!["Define @theme tokens in src/index.css".to_string()],
        vec!["Build src/components/sections/Hero.tsx".to_string()],
        vec![
            "Run bun run build".to_string(),
            "Run browser_qa_audit".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps("minicode landing page", &steps, &substeps, None, None)
        .unwrap();

    // 1. kit_stack_add closes substep 1.1 and promotes substep 1.2
    let r1 = wm.reconcile_verification_substep_on_tool_transition(
        "kit_stack_add",
        &serde_json::json!({"stack_name": "react-vite-gsap"}),
        true,
    );
    assert_eq!(r1, 1);

    // 2. Starting the dev server via `minitask(start)` closes the final smoke substep 1.2
    //    and advances the active macro milestone from Step 1 to Step 2 (no 26-minute freeze!)
    let r2 = wm.reconcile_verification_substep_on_tool_transition(
        "minitask",
        &serde_json::json!({"action": "start", "command": "bun run dev --port 5178"}),
        true,
    );
    assert!(
        r2 >= 1,
        "Starting dev server must close Step 1's final smoke substep"
    );
    let summary_after_boot = wm.read_active_plan_summary().expect("summary");
    assert_eq!(
        summary_after_boot.completed_tasks, 1,
        "Step 1 must complete after dev server starts: {:?}",
        summary_after_boot
    );

    // 3. Even if the agent jumped straight to editing Step 2's file while Step 1.2 was still active,
    //    cross-macro transition must close Step 1 instead of freezing at 0/4.
    let temp_dir2 = std::env::temp_dir().join(format!(
        "minicode_test_minitest7_cross_macro_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(temp_dir2.join("src")).unwrap();
    fs::write(
        temp_dir2.join("package.json"),
        r#"{"name":"landing","dependencies":{"react":"19.0.0"}}"#,
    )
    .unwrap();
    let wm2 = WorkingMemory::new(&temp_dir2);
    wm2.init_two_tier_plan_with_substeps("minicode landing page", &steps, &substeps, None, None)
        .unwrap();
    wm2.update_progress("1", "completed").unwrap();
    fs::write(
        temp_dir2.join("src/index.css"),
        "@import \"tailwindcss\";\n@theme {\n  --color-brand: #6366f1;\n}\n",
    )
    .unwrap();
    let r_cross = wm2.reconcile_workspace_tasks(&["src/index.css".to_string()]);
    assert!(
        r_cross >= 1,
        "Editing Step 2's deliverable must advance past Step 1's deferrable smoke substep"
    );
    let summary2 = wm2.read_active_plan_summary().expect("summary2");
    assert!(
        summary2.completed_tasks >= 1,
        "Expected Step 1 completed on cross-macro transition: {:?}",
        summary2
    );

    fs::remove_dir_all(temp_dir).ok();
    fs::remove_dir_all(temp_dir2).ok();
}

#[test]
fn test_minitest7_sdd_blocking_review_guard_detects_unresolved_latest_entry() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest7_sdd_guard_{}",
        uuid::Uuid::new_v4()
    ));
    let ledger_dir = temp_dir.join(".minicode/sdd/landing");
    fs::create_dir_all(&ledger_dir).unwrap();

    fs::write(
        ledger_dir.join("ledger.md"),
        "# SDD ledger\n\
         - Review `Task 9` (stage=both): 0 blocking, 1 minor findings\n\
         - Review `Task 9` (stage=re-review): 1 blocking, 0 minor findings\n",
    )
    .unwrap();
    assert!(
        crate::tools::registry::context_tools::memory::latest_unresolved_sdd_blocking_review(
            &temp_dir
        )
        .is_some(),
        "Latest review entry with 1 blocking finding must block unforced archive_plan"
    );

    // Once a subsequent re-review passes with 0 blocking findings, archive_plan is unblocked
    fs::write(
        ledger_dir.join("ledger.md"),
        "# SDD ledger\n\
         - Review `Task 9` (stage=both): 1 blocking, 0 minor findings\n\
         - Review `Task 9` (stage=re-review): 0 blocking, 0 minor findings\n",
    )
    .unwrap();
    assert!(
        crate::tools::registry::context_tools::memory::latest_unresolved_sdd_blocking_review(
            &temp_dir
        )
        .is_none(),
        "Clean re-review (0 blocking) must unblock archive_plan"
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest8_macro_completion_guard_milestone_work_clearing_and_sdd_cleanup() {
    let temp_dir = std::env::temp_dir().join(format!(
        "minicode_test_minitest8_todo_{}",
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Scaffold react-vite stack + git".to_string(),
        "Build Hero.tsx".to_string(),
        "Build Footer.tsx".to_string(),
        "Build App.tsx".to_string(),
        "QA: design audit, browser checks, power_verify, commit".to_string(),
    ];
    let substeps = vec![
        vec![
            "Scaffold react-vite into workspace root".to_string(),
            "Audit .gitignore against node_modules/dist; init git".to_string(),
        ],
        vec!["Write src/Hero.tsx".to_string()],
        vec!["Write src/Footer.tsx".to_string()],
        vec!["Wire src/App.tsx".to_string()],
        vec![
            "Run design_audit gate + fix P0/P1".to_string(),
            "Verify desktop & responsive browser QA via browser_batch".to_string(),
            "Run power_verify static build + typecheck".to_string(),
            "Final commit and archive".to_string(),
        ],
    ];
    wm.init_two_tier_plan_with_substeps("minicode landing page", &steps, &substeps, None, None)
        .unwrap();

    // M2: kit_stack_add creates package.json, auto-closes Substep 1.1, and sets auto_promoted_step = Substep 1.2
    fs::write(
        temp_dir.join("package.json"),
        r#"{"name":"minitest8","dependencies":{"react":"19.0.0"}}"#,
    )
    .unwrap();
    assert_eq!(
        wm.reconcile_verification_substep_on_tool_transition(
            "kit_stack_add",
            &serde_json::json!({"stack_name": "react-vite"}),
            true,
        ),
        1
    );
    // Immediate double-step call before any Substep 1.2 work is still guarded
    let (double_mod, _) = wm.update_progress_detailed("active", "completed").unwrap();
    assert!(
        !double_mod,
        "Immediate duplicate active completion right after auto-promotion must remain guarded"
    );
    // Re-seed auto_promoted_step as if agent had NOT hit the guard yet, then perform real work (`git_init`)
    let mut ev = wm.load_verification_evidence();
    ev.auto_promoted_step =
        Some("Audit .gitignore against node_modules/dist; init git".to_string());
    wm.save_verification_evidence(&ev);

    // Non-substantive plan tool must NOT clear the guard
    wm.clear_auto_promoted_milestone_on_tool_work("read_plan");
    assert!(wm.load_verification_evidence().auto_promoted_step.is_some());

    // Substantive workspace tool (`git_init`) clears the milestone guard so Substep 1.2 closes on the first try!
    wm.clear_auto_promoted_milestone_on_tool_work("git_init");
    assert!(wm.load_verification_evidence().auto_promoted_step.is_none());
    let (step12_mod, _) = wm.update_progress_detailed("active", "completed").unwrap();
    assert!(
        step12_mod,
        "Substep 1.2 must close immediately on first update_progress after git_init"
    );
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 1);

    // Advance Steps 2..=4 so Step 5 (4 substeps, macro index 5 > 4 substeps) becomes active
    wm.update_progress("active", "completed").unwrap();
    wm.update_progress("active", "completed").unwrap();
    wm.update_progress("active", "completed").unwrap();
    assert_eq!(wm.read_active_plan_summary().unwrap().completed_tasks, 4);

    // M1: While on Step 5 Substep 1 (out of 4), calling update_progress(step="5", status="completed")
    //     MUST NOT bulk-close unexecuted browser QA / power_verify / commit substeps!
    let err = wm
        .update_progress_detailed("5", "completed")
        .expect_err("Bulk closing Step 5 before browser QA & power_verify must be rejected");
    assert!(
        err.to_string().contains("uncompleted sub-task"),
        "Unexpected error message: {err}"
    );
    assert_eq!(
        wm.read_active_plan_summary().unwrap().completed_tasks,
        4,
        "Macro Step 5 must remain uncompleted after rejected bulk close"
    );

    // Even after Substep 5.1 completes, bare numeric step="5" must STILL block before browser QA & power_verify!
    wm.update_progress("active", "completed").unwrap();
    assert!(
        wm.update_progress_detailed("5", "completed").is_err(),
        "Bare numeric step='5' must remain blocked while browser QA & power_verify are unverified"
    );

    // Satisfy verification evidence and finish remaining substeps cleanly
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);
    wm.record_verification_tool_activity(
        "browser_emulate",
        &serde_json::json!({"width": 390, "height": 844}),
        true,
    );
    wm.record_verification_tool_activity("browser_qa_audit", &serde_json::json!({}), true);
    wm.record_verification_tool_activity("power_verify", &serde_json::json!({}), true);
    wm.update_progress("active", "completed").unwrap();
    wm.update_progress("active", "completed").unwrap();
    // Now only the final substep (5.4) remains — closing macro Step 5 succeeds!
    let (final_mod, _) = wm.update_progress_detailed("5", "completed").unwrap();
    assert!(final_mod);
    assert!(wm.is_all_project_tasks_completed());

    // M6: Orphaned `.minicode/sdd/.gitignore` must be removed along with `.minicode/sdd/` on archive_plan
    let sdd_root = temp_dir.join(".minicode/sdd");
    fs::create_dir_all(sdd_root.join("landing")).unwrap();
    fs::write(sdd_root.join(".gitignore"), "*\n").unwrap();
    fs::write(sdd_root.join("landing/ledger.md"), "# SDD Ledger\n").unwrap();
    let archived = wm.archive_plan().unwrap();
    assert!(archived.is_some());
    assert!(
        !sdd_root.exists(),
        ".minicode/sdd/ (including .gitignore) must be completely cleaned up on archive_plan"
    );

    fs::remove_dir_all(temp_dir).ok();
}

#[test]
fn test_minitest7_s2_brownfield_baseline_blocks_cascade_and_preserves_active_goal() {
    let temp_dir =
        std::env::temp_dir().join(format!("minicode_wm_minitest7_s2_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(temp_dir.join("src/components")).unwrap();
    fs::create_dir_all(temp_dir.join("minikit_docs/core")).unwrap();

    // Simulate a brownfield repository with pre-existing components from yesterday's completed session
    fs::write(
        temp_dir.join("src/components/Philosophy.tsx"),
        "export function Philosophy() { return <section>v1</section>; }\n",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/Architecture.tsx"),
        "export function Architecture() { return <section>v1</section>; }\n",
    )
    .unwrap();
    fs::write(
        temp_dir.join("src/components/SwarmGraph.tsx"),
        "export function SwarmGraph() { return <section>v1</section>; }\n",
    )
    .unwrap();
    // Stale yesterday's todo.md heading
    fs::write(
        temp_dir.join("minikit_docs/core/todo.md"),
        "# Project Roadmap — minicode premium landing page\n\n- [x] Old task\n",
    )
    .unwrap();

    let wm = WorkingMemory::new(&temp_dir);
    let steps = vec![
        "Motion foundation: create src/lib/motion.ts and enhance src/index.css".to_string(),
        "Animate Philosophy section: upgrade src/components/Philosophy.tsx".to_string(),
        "Animate Architecture section: upgrade src/components/Architecture.tsx".to_string(),
        "Animate SwarmGraph section: upgrade src/components/SwarmGraph.tsx".to_string(),
        "Verify build, lint, and browser visual QA".to_string(),
    ];
    wm.init_two_tier_plan_with_substeps(
        "minicode landing — motion overhaul",
        &steps,
        &[Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        None,
        None,
    )
    .unwrap();

    // Baseline snapshot must exist after plan init
    assert!(wm.baseline_files_path().exists());

    // N1: Creating `src/lib/motion.ts` (Step 1) MUST NOT auto-complete unmodified pre-plan Steps 2, 3, 4!
    fs::create_dir_all(temp_dir.join("src/lib")).unwrap();
    fs::write(
        temp_dir.join("src/lib/motion.ts"),
        "export const EASE_OUT = [0.22, 1, 0.36, 1] as const;\n",
    )
    .unwrap();
    let promoted = wm.reconcile_preceding_tasks_on_step_transition(&[
        "src/lib/motion.ts".to_string(),
        "src/components/Philosophy.tsx".to_string(),
    ]);
    assert!(
        promoted <= 1,
        "Unmodified pre-plan files must not cascade-complete future steps (promoted={promoted})"
    );
    let summary_after_s1 = wm.read_active_plan_summary().unwrap();
    assert!(
        summary_after_s1.completed_tasks <= 1,
        "Expected at most Step 1 completed, got {}/{}",
        summary_after_s1.completed_tasks,
        summary_after_s1.total_tasks
    );

    // Even after editing Philosophy.tsx (Step 2) and advancing, unmodified Architecture/SwarmGraph MUST stay pending!
    fs::write(
        temp_dir.join("src/components/Philosophy.tsx"),
        "export function Philosophy() { return <section data-motion='v2'>v2</section>; }\n",
    )
    .unwrap();
    wm.update_progress("active", "completed").unwrap();
    let before_arch = wm.read_active_plan_summary().unwrap().completed_tasks;
    assert!(
        before_arch < 3,
        "Unmodified pre-plan Architecture/SwarmGraph must still be incomplete (got {before_arch})"
    );

    // N4: `sync_direct_task_plan_from_todo` must preserve `progress.md`'s Active Goal rather than
    // reverting to yesterday's stale `todo.md` heading ("minicode premium landing page").
    let task_plan_md = fs::read_to_string(temp_dir.join(".minicode/plan/task_plan.md")).unwrap();
    assert!(
        task_plan_md.contains("minicode landing — motion overhaul"),
        "task_plan.md must retain active session goal, got:\n{task_plan_md}"
    );
    assert!(
        !task_plan_md.contains("minicode premium landing page"),
        "task_plan.md must NOT revert to stale todo.md heading"
    );

    // Archive must also clean up baseline_files.json
    let _ = wm.archive_plan().unwrap();
    assert!(
        !wm.baseline_files_path().exists(),
        "archive_plan must remove baseline_files.json"
    );

    fs::remove_dir_all(temp_dir).ok();
}
