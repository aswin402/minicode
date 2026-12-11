//! Tree-sitter CST Analyzer for the Karpathy Discipline Auditor.
//!
//! Zero regex, zero hardcoded language-extension tables, zero raw-line string hacks:
//! - Reuses `SyntaxGuard::language_for_path` for grammar resolution across Rust, Python, JS, TS, TSX.
//! - Intersects parsed CST nodes against exact `@@ +start,len @@` diff hunk intervals (`diff_parser`).
//! - Skips comments, string literals, and AST test subtrees (`#[cfg(test)]`, `#[test]`, `describe`/`it`/`test`, `def test_`).
//! - Computes true connected `if / else if / elif` chain length via CST traversal, AST regex
//!   literals & callee expressions, and delegates `CodeGraph` BFS cohesion to `cohesion`.

use super::cohesion::count_file_disconnected_symbol_clusters;
use super::diff_parser::{overlaps_changed, ParsedFileDiff};
use crate::context::graph::CodeGraph;
use crate::context::syntax_guard::SyntaxGuard;
use std::fs;
use std::ops::RangeInclusive;
use std::path::{Component, Path};
use tree_sitter::{Node, Parser};

/// Connected conditional chain length (`if` + `else if`/`elif` branches in ONE chain) that
/// signals a dispatch ladder better modeled via algebraic `match`/`enum` or lookup tables.
pub(crate) const MIN_CONNECTED_LADDER_BRANCHES: usize = 5;
/// Distinct executable AST regex literals/constructors introduced in changed hunks of one file.
pub(crate) const MIN_AST_REGEX_USAGES: usize = 3;
/// Production (non-test) line count floor before checking structural monolith cohesion.
pub(crate) const MIN_MONOLITH_PROD_LINES: usize = 300;
/// Substantive net lines added in this diff before attributing monolith growth to the edit.
pub(crate) const MIN_MONOLITH_ADDED_LINES: usize = 150;
/// Top-level AST declarations threshold indicating multiple responsibilities in one file.
pub(crate) const MIN_MONOLITH_TOP_LEVEL_ITEMS: usize = 12;
/// Distinct top-level nominal types (`struct`/`enum`/`trait`/`class`/`interface`) in one file.
pub(crate) const MIN_MONOLITH_TYPE_DOMAINS: usize = 4;
/// Disconnected `CodeGraph` symbol components (LCOM) inside a single file.
pub(crate) const MIN_MONOLITH_DISCONNECTED_CLUSTERS: usize = 3;

/// Structural AST & graph findings for a single modified source file.
#[derive(Debug, Default)]
pub(crate) struct FileAstMetrics {
    pub prod_lines: usize,
    pub top_level_items: usize,
    pub distinct_type_domains: usize,
    pub disconnected_clusters: usize,
    pub max_conditional_chain: Option<(usize, usize)>, // (start_line, branch_count)
    pub regex_usages_in_diff: usize,
}

impl FileAstMetrics {
    /// Returns true when AST + graph cohesion metrics indicate a growing single-file monolith.
    #[must_use]
    pub fn is_structural_monolith(&self, substantive_added: usize, removed: usize) -> bool {
        self.prod_lines >= MIN_MONOLITH_PROD_LINES
            && substantive_added >= MIN_MONOLITH_ADDED_LINES
            && removed < 20
            && (self.top_level_items >= MIN_MONOLITH_TOP_LEVEL_ITEMS
                || self.distinct_type_domains >= MIN_MONOLITH_TYPE_DOMAINS
                || self.disconnected_clusters >= MIN_MONOLITH_DISCONNECTED_CLUSTERS)
    }
}

fn is_structural_test_directory(rel_path: &Path) -> bool {
    rel_path.components().any(|c| match c {
        Component::Normal(seg) => seg.to_str().is_some_and(|s| {
            s.eq_ignore_ascii_case("tests") || s.eq_ignore_ascii_case("__tests__")
        }),
        _ => false,
    })
}

/// Inspects a modified file via Tree-sitter CST (reusing `SyntaxGuard::language_for_path`)
/// intersected with diff hunk line intervals, plus optional `CodeGraph` connected-component cohesion.
#[must_use]
pub(crate) fn analyze_changed_file_ast(
    workspace_root: &Path,
    norm_rel_path: &str,
    diff: &ParsedFileDiff,
    code_graph: Option<&CodeGraph>,
) -> Option<FileAstMetrics> {
    let rel_path = Path::new(norm_rel_path);
    if is_structural_test_directory(rel_path) {
        return None;
    }
    let lang = SyntaxGuard::language_for_path(rel_path)?;
    let abs_path = workspace_root.join(rel_path);

    let fallback_range;
    let (source, effective_ranges): (String, &[RangeInclusive<usize>]) =
        if let Ok(disk_src) = fs::read_to_string(&abs_path) {
            (disk_src, &diff.changed_ranges)
        } else if !diff.fallback_source.trim().is_empty() {
            let total = diff.fallback_source.lines().count().max(1);
            fallback_range = 1..=total;
            (
                diff.fallback_source.clone(),
                std::slice::from_ref(&fallback_range),
            )
        } else {
            return None;
        };

    let mut parser = Parser::new();
    parser.set_language(&lang).ok()?;
    let tree = parser.parse(&source, None)?;
    let root = tree.root_node();

    let total_lines = source.lines().count();
    let mut metrics = FileAstMetrics {
        prod_lines: total_lines,
        ..FileAstMetrics::default()
    };

    let mut test_line_count = 0usize;
    walk_ast_block(
        root,
        &source,
        effective_ranges,
        true,
        &mut metrics,
        &mut test_line_count,
    );
    metrics.prod_lines = total_lines.saturating_sub(test_line_count);

    if let Some(graph) = code_graph {
        metrics.disconnected_clusters =
            count_file_disconnected_symbol_clusters(graph, workspace_root, &abs_path);
    }

    Some(metrics)
}

fn node_text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    node.utf8_text(source.as_bytes()).unwrap_or("")
}

fn is_ignored_literal_or_comment(kind: &str) -> bool {
    matches!(
        kind,
        "comment"
            | "line_comment"
            | "block_comment"
            | "string"
            | "string_literal"
            | "raw_string_literal"
            | "template_string"
            | "char_literal"
            | "byte_string_literal"
    )
}

fn rust_attr_marks_test(attr_node: Node<'_>, source: &str) -> bool {
    let text = node_text(attr_node, source);
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("cfg(test)")
        || compact == "#[test]"
        || compact.ends_with("::test]")
        || compact.contains("::test(")
}

fn is_test_subtree_node(node: Node<'_>, source: &str) -> bool {
    match node.kind() {
        // JS/TS unit-test blocks: describe(...), it(...), test(...)
        "call_expression" => node
            .child_by_field_name("function")
            .map(|f| node_text(f, source).trim())
            .is_some_and(|callee| matches!(callee, "describe" | "it" | "test")),
        // Python test functions / classes
        "function_definition" => node
            .child_by_field_name("name")
            .map(|n| node_text(n, source))
            .is_some_and(|name| name.starts_with("test_")),
        "class_definition" => node
            .child_by_field_name("name")
            .map(|n| node_text(n, source))
            .is_some_and(|name| name.starts_with("Test")),
        "decorated_definition" => node
            .child_by_field_name("definition")
            .is_some_and(|def| is_test_subtree_node(def, source)),
        _ => false,
    }
}

fn classify_top_level_decl(node: Node<'_>, metrics: &mut FileAstMetrics) {
    match node.kind() {
        "struct_item"
        | "enum_item"
        | "trait_item"
        | "class_declaration"
        | "class_definition"
        | "interface_declaration"
        | "enum_declaration" => {
            metrics.top_level_items += 1;
            metrics.distinct_type_domains += 1;
        }
        "function_item"
        | "impl_item"
        | "type_item"
        | "function_declaration"
        | "function_definition"
        | "type_alias_declaration" => {
            metrics.top_level_items += 1;
        }
        "export_statement" | "decorated_definition" => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                classify_top_level_decl(child, metrics);
            }
        }
        _ => {}
    }
}

/// Measures the true connected length of a single conditional chain starting at `root_if`
/// (Rust `if_expression`, JS/TS `if_statement`, Python `if_statement` + `elif_clause`).
fn measure_conditional_chain(root_if: Node<'_>) -> (usize, usize, usize) {
    let start_line = root_if.start_position().row + 1;
    let end_line = root_if.end_position().row + 1;
    let mut branches = 1usize;

    // Python represents `elif` as direct named children of `if_statement`.
    let mut cursor = root_if.walk();
    for child in root_if.named_children(&mut cursor) {
        if child.kind() == "elif_clause" {
            branches += 1;
        }
    }

    // Rust / JS / TS chain `else if` via `alternative` / `else_clause` recursion.
    let mut cur = root_if;
    while let Some(next_if) = next_chained_if(cur) {
        branches += 1;
        cur = next_if;
    }

    (start_line, end_line, branches)
}

fn next_chained_if(if_node: Node<'_>) -> Option<Node<'_>> {
    let alt = if_node.child_by_field_name("alternative").or_else(|| {
        let mut c = if_node.walk();
        let found = if_node
            .named_children(&mut c)
            .find(|n| n.kind() == "else_clause");
        found
    })?;

    if matches!(alt.kind(), "if_expression" | "if_statement") {
        return Some(alt);
    }

    let mut c = alt.walk();
    for child in alt.named_children(&mut c) {
        if matches!(child.kind(), "if_expression" | "if_statement") {
            return Some(child);
        }
        if matches!(child.kind(), "block" | "statement_block") {
            let mut inner = child.walk();
            let stmts: Vec<Node<'_>> = child
                .named_children(&mut inner)
                .filter(|n| !is_ignored_literal_or_comment(n.kind()))
                .collect();
            if stmts.len() == 1 && matches!(stmts[0].kind(), "if_expression" | "if_statement") {
                return Some(stmts[0]);
            }
        }
    }
    None
}

fn is_nested_else_if_continuation(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if matches!(parent.kind(), "else_clause" | "alternative") {
        return true;
    }
    // Also detect `else { if ... }` where the single statement inside the else block is an `if`.
    if matches!(parent.kind(), "block" | "statement_block") {
        if let Some(grand) = parent.parent() {
            if matches!(grand.kind(), "else_clause" | "alternative") {
                let mut c = parent.walk();
                let named_count = parent
                    .named_children(&mut c)
                    .filter(|n| !is_ignored_literal_or_comment(n.kind()))
                    .count();
                return named_count == 1;
            }
        }
    }
    false
}

/// Inspects an executable AST call/new/regex node to detect real regex compilation/literals
/// strictly via CST callee structure (never scanning string literals or comments).
fn is_ast_regex_node(node: Node<'_>, source: &str) -> bool {
    match node.kind() {
        // Native JS/TS regex literal `/pattern/flags`
        "regex" => true,
        // JS/TS `new RegExp(...)`
        "new_expression" => node
            .child_by_field_name("constructor")
            .map(|c| node_text(c, source).trim())
            .is_some_and(|ctor| ctor == "RegExp" || ctor.ends_with(".RegExp")),
        // Rust `Regex::new(...)` / `RegexBuilder::new(...)` / `RegexSet::new(...)`
        // JS/TS `RegExp(...)`
        "call_expression" => {
            let Some(func) = node.child_by_field_name("function") else {
                return false;
            };
            match func.kind() {
                "scoped_identifier" => {
                    let path_txt = func
                        .child_by_field_name("path")
                        .map(|p| node_text(p, source).trim())
                        .unwrap_or("");
                    let name_txt = func
                        .child_by_field_name("name")
                        .map(|n| node_text(n, source).trim())
                        .unwrap_or("");
                    let last_type = path_txt.rsplit("::").next().unwrap_or(path_txt);
                    name_txt == "new" && matches!(last_type, "Regex" | "RegexBuilder" | "RegexSet")
                }
                "identifier" => node_text(func, source).trim() == "RegExp",
                _ => false,
            }
        }
        // Python `re.compile(...)`, `re.search(...)`, `re.match(...)`, etc.
        "call" => {
            let Some(func) = node.child_by_field_name("function") else {
                return false;
            };
            if func.kind() != "attribute" {
                return false;
            }
            let obj = func
                .child_by_field_name("object")
                .map(|o| node_text(o, source).trim())
                .unwrap_or("");
            let attr = func
                .child_by_field_name("attribute")
                .map(|a| node_text(a, source).trim())
                .unwrap_or("");
            obj == "re"
                && matches!(
                    attr,
                    "compile"
                        | "search"
                        | "match"
                        | "fullmatch"
                        | "findall"
                        | "finditer"
                        | "sub"
                        | "subn"
                        | "split"
                )
        }
        _ => false,
    }
}

fn walk_ast_block(
    parent: Node<'_>,
    source: &str,
    changed_ranges: &[RangeInclusive<usize>],
    is_root_scope: bool,
    metrics: &mut FileAstMetrics,
    test_line_count: &mut usize,
) {
    let mut pending_rust_test_attr = false;
    let mut cursor = parent.walk();

    for child in parent.named_children(&mut cursor) {
        let kind = child.kind();

        if kind == "attribute_item" {
            if rust_attr_marks_test(child, source) {
                pending_rust_test_attr = true;
            }
            continue;
        }
        if is_ignored_literal_or_comment(kind) {
            continue;
        }

        let is_test_subtree = pending_rust_test_attr || is_test_subtree_node(child, source);
        pending_rust_test_attr = false;

        if is_test_subtree {
            let span = (child.end_position().row)
                .saturating_sub(child.start_position().row)
                .saturating_add(1);
            *test_line_count += span;
            continue;
        }

        if is_root_scope {
            classify_top_level_decl(child, metrics);
        }

        let start_line = child.start_position().row + 1;
        let end_line = child.end_position().row + 1;

        if matches!(kind, "if_expression" | "if_statement")
            && !is_nested_else_if_continuation(child)
        {
            let (chain_start, chain_end, branches) = measure_conditional_chain(child);
            if overlaps_changed(chain_start, chain_end, changed_ranges) {
                let is_deeper = metrics
                    .max_conditional_chain
                    .is_none_or(|(_, prev)| branches > prev);
                if is_deeper {
                    metrics.max_conditional_chain = Some((chain_start, branches));
                }
            }
        }

        if overlaps_changed(start_line, end_line, changed_ranges)
            && is_ast_regex_node(child, source)
        {
            metrics.regex_usages_in_diff += 1;
        }

        walk_ast_block(
            child,
            source,
            changed_ranges,
            false,
            metrics,
            test_line_count,
        );
    }
}
