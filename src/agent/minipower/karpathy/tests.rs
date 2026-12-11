use super::*;
use std::fs;

fn build_new_file_diff(rel_path: &str, content: &str) -> String {
    let line_count = content.lines().count();
    let mut diff = format!(
        "diff --git a/{rel_path} b/{rel_path}\n--- /dev/null\n+++ b/{rel_path}\n@@ -0,0 +1,{line_count} @@\n"
    );
    for line in content.lines() {
        diff.push('+');
        diff.push_str(line);
        diff.push('\n');
    }
    diff
}

#[test]
fn test_karpathy_surgical_diff_audit_flags_scope_drift_and_churn() {
    let dir = tempfile::tempdir().expect("tempdir");
    let diff = "\
diff --git a/src/target.rs b/src/target.rs
--- a/src/target.rs
+++ b/src/target.rs
@@ -1,2 +1,3 @@
 fn ok() {}
+fn fix() -> bool { true }
diff --git a/src/unrelated.rs b/src/unrelated.rs
--- a/src/unrelated.rs
+++ b/src/unrelated.rs
@@ -1,4 +1,4 @@
-// old comment
+// new comment
-// another
+// another2
";
    let report = audit_karpathy_discipline(dir.path(), diff, &["src/target.rs".to_string()]);
    assert!(!report.surgical_pass);
    assert_eq!(report.out_of_scope_files, vec!["src/unrelated.rs"]);
    assert_eq!(report.churn_only_files, vec!["src/unrelated.rs"]);
    assert!(report.score < 100);
}

#[test]
fn test_context_rot_tier_and_rules_hygiene() {
    assert_eq!(ContextRotTier::classify(20), ContextRotTier::Green);
    assert!(ContextRotTier::Green.orchestrator_directive(20).is_none());
    assert_eq!(ContextRotTier::classify(42), ContextRotTier::Caution);
    assert!(ContextRotTier::Caution.orchestrator_directive(42).is_some());
    assert_eq!(ContextRotTier::classify(68), ContextRotTier::Critical);
    assert!(ContextRotTier::Critical
        .orchestrator_directive(68)
        .is_some());

    let dir = tempfile::tempdir().expect("tempdir");
    let bloated = "rule line\n".repeat(210);
    fs::write(dir.path().join("CLAUDE.md"), bloated).expect("write claude md");
    let hygiene = audit_workspace_instruction_hygiene(dir.path());
    assert_eq!(hygiene.rules_files.len(), 1);
    assert_eq!(hygiene.rules_files[0].status, "OVER_BUDGET");
    assert_eq!(hygiene.recommendations.len(), 2);
}

#[test]
fn test_ast_conditional_ladder_vs_unrelated_small_branches_and_string_literals() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir src");

    // 1. Real 6-branch connected Rust `if / else if` chain MUST be flagged with exact line & depth
    let ladder_src = r#"pub fn route(x: &str) -> usize {
    if x == "a" {
        1
    } else if x == "b" {
        2
    } else if x == "c" {
        3
    } else if x == "d" {
        4
    } else if x == "e" {
        5
    } else if x == "f" {
        6
    } else {
        0
    }
}
"#;
    fs::write(dir.path().join("src/router.rs"), ladder_src).expect("write router");
    let ladder_diff = build_new_file_diff("src/router.rs", ladder_src);
    let ladder_report = audit_karpathy_discipline(dir.path(), &ladder_diff, &[]);
    assert!(
        ladder_report.findings.iter().any(|f| {
            f.principle == KarpathyPrinciple::SimplicityFirst
                && f.message.contains("src/router.rs:L2 (6-branch chain)")
        }),
        "Expected exact 6-branch connected AST chain finding, got: {:?}",
        ladder_report.findings
    );

    // 2. Six separate 2-branch `if / else if` functions + raw strings containing `"else if "` and
    //    `"Regex::new("` MUST produce ZERO false positives!
    let clean_src = r#"pub fn f1(a: bool, b: bool) -> i32 { if a { 1 } else if b { 2 } else { 0 } }
pub fn f2(a: bool, b: bool) -> i32 { if a { 1 } else if b { 2 } else { 0 } }
pub fn f3(a: bool, b: bool) -> i32 { if a { 1 } else if b { 2 } else { 0 } }
pub fn f4(a: bool, b: bool) -> i32 { if a { 1 } else if b { 2 } else { 0 } }
pub fn f5(a: bool, b: bool) -> i32 { if a { 1 } else if b { 2 } else { 0 } }
pub fn f6(a: bool, b: bool) -> i32 { if a { 1 } else if b { 2 } else { 0 } }
pub const DOC: &str = "
else if x == 1
else if x == 2
else if x == 3
Regex::new(\"a\")
Regex::new(\"b\")
Regex::new(\"c\")
Regex::new(\"d\")
";
"#;
    fs::write(dir.path().join("src/clean.rs"), clean_src).expect("write clean");
    let clean_diff = build_new_file_diff("src/clean.rs", clean_src);
    let clean_report = audit_karpathy_discipline(dir.path(), &clean_diff, &[]);
    assert!(
        clean_report.findings.is_empty(),
        "Separate small branches and string literals must produce zero AST false positives, got: {:?}",
        clean_report.findings
    );
}

#[test]
fn test_ast_regex_detection_across_rust_ts_python_and_cfg_test_skipping() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir src");

    // 1. TypeScript native `/pattern/flags` regex literals + `new RegExp(...)` detected via AST
    let ts_src = r#"export function parseTokens(s: string): boolean {
    const a = /^[a-z]+$/i;
    const b = /\d{2,4}/g;
    const c = new RegExp("foo");
    return a.test(s) && b.test(s) && c.test(s);
}
"#;
    fs::write(dir.path().join("src/tokens.ts"), ts_src).expect("write ts");
    let ts_report = audit_karpathy_discipline(
        dir.path(),
        &build_new_file_diff("src/tokens.ts", ts_src),
        &[],
    );
    assert!(
        ts_report
            .findings
            .iter()
            .any(|f| f.message.contains("src/tokens.ts (3 AST regex nodes)")),
        "Expected JS/TS native regex literals + RegExp AST detection, got: {:?}",
        ts_report.findings
    );

    // 2. Python `elif` ladder + `re.compile`/`re.search` AST calls detected
    let py_src = r#"import re

def classify(x: str) -> int:
    if x == "a":
        return 1
    elif x == "b":
        return 2
    elif x == "c":
        return 3
    elif x == "d":
        return 4
    elif x == "e":
        return 5
    return 0

def parse_all(s: str):
    p1 = re.compile(r"a+")
    p2 = re.search(r"b+", s)
    p3 = re.match(r"c+", s)
    return (p1, p2, p3)
"#;
    fs::write(dir.path().join("src/classify.py"), py_src).expect("write py");
    let py_report = audit_karpathy_discipline(
        dir.path(),
        &build_new_file_diff("src/classify.py", py_src),
        &[],
    );
    assert!(
        py_report
            .findings
            .iter()
            .any(|f| f.message.contains("src/classify.py:L4 (5-branch chain)")),
        "Expected Python elif chain detection, got: {:?}",
        py_report.findings
    );
    assert!(
        py_report
            .findings
            .iter()
            .any(|f| f.message.contains("src/classify.py (3 AST regex nodes)")),
        "Expected Python re.* AST detection, got: {:?}",
        py_report.findings
    );

    // 3. Rust `#[cfg(test)] mod tests` subtrees MUST be skipped via AST (zero false positives)
    let rust_with_tests = r#"pub fn clean_logic(v: usize) -> usize {
    v + 1
}

#[cfg(test)]
mod tests {
    fn helper() {
        let _r1 = Regex::new("a");
        let _r2 = Regex::new("b");
        let _r3 = Regex::new("c");
        let _r4 = Regex::new("d");
    }
}
"#;
    fs::write(dir.path().join("src/tested.rs"), rust_with_tests).expect("write tested");
    let rust_test_report = audit_karpathy_discipline(
        dir.path(),
        &build_new_file_diff("src/tested.rs", rust_with_tests),
        &[],
    );
    assert!(
        rust_test_report.findings.is_empty(),
        "Rust #[cfg(test)] module must be skipped by AST walker, got: {:?}",
        rust_test_report.findings
    );
}

#[test]
fn test_ast_structural_monolith_requires_multi_responsibility_not_just_lines() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir src");

    // 1. Monolithic multi-domain file (>300 prod lines + 15 unrelated top-level functions) -> FLAGGED
    let mut god_src = String::new();
    for i in 0..15 {
        god_src.push_str(&format!("pub struct Domain{i} {{ pub id: usize }}\n"));
        god_src.push_str(&format!("pub fn handle_domain_{i}(v: usize) -> usize {{\n"));
        for j in 0..20 {
            god_src.push_str(&format!("    let v = v.wrapping_add({j});\n"));
        }
        god_src.push_str("    v\n}\n\n");
    }
    fs::write(dir.path().join("src/god_file.rs"), &god_src).expect("write god_file");
    let god_report = audit_karpathy_discipline(
        dir.path(),
        &build_new_file_diff("src/god_file.rs", &god_src),
        &[],
    );
    assert!(
        god_report.findings.iter().any(|f| {
            f.principle == KarpathyPrinciple::SimplicityFirst
                && f.message.contains("Structural monolith growth detected")
                && f.message.contains("top-level items")
        }),
        "Expected AST structural monolith finding, got: {:?}",
        god_report.findings
    );

    // 2. Single cohesive data-table file (360 lines, 1 single const table) -> NOT falsely flagged as structural monolith
    let mut table_src = String::from("pub const TABLE: &[usize] = &[\n");
    for i in 0..360 {
        table_src.push_str(&format!("    {i},\n"));
    }
    table_src.push_str("];\n");
    fs::write(dir.path().join("src/table.rs"), &table_src).expect("write table");
    let table_report = audit_karpathy_discipline(
        dir.path(),
        &build_new_file_diff("src/table.rs", &table_src),
        &[],
    );
    assert!(
        table_report.findings.is_empty(),
        "Cohesive single-symbol data table must NOT trigger structural monolith false positive, got: {:?}",
        table_report.findings
    );
}
