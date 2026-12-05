use crate::context::graph::CodeGraph;
use crate::context::repomap::{RepoMapExtractor, SymbolDef};
use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Classification of structural AST code smells and anti-patterns
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SmellCategory {
    /// Function or method exceeds recommended length (>80 lines)
    GodFunction,
    /// Function accepts an excessive number of parameters (>=6 arguments)
    ExcessiveParameters,
    /// Control flow contains deeply nested blocks (>=5 nesting levels)
    DeepNesting,
    /// Public symbol is exported but has zero callers across the codebase graph
    DeadExport,
    /// Complex multi-clause boolean conditional (>=4 operators)
    ComplexBoolean,
    /// Intentional YAGNI shortcut comment (`shortcut: <ceiling>, <upgrade trigger>`) harvested via Tree-sitter AST
    ShortcutDebt,
    /// AST comment node that restates the adjacent code tokens instead of explaining *why*
    RedundantComment,
    /// Single-statement pass-through wrapper function with <=1 caller (indirection bloat)
    TrivialWrapper,
    /// Internal trait/interface with <=1 implementation across the repository graph (speculative abstraction)
    SpeculativeAbstraction,
    /// Empty catch/except/Err handler silently swallowing errors (detected via structural `ast-grep`)
    SwallowedError,
    /// Idiomatic Rust & safety craft defect (`BeautifulRust`: `&String`/`&Vec<T>` params, `#![deny(warnings)]`, undocumented `unsafe`)
    RustIdiom,
}

/// Structured entry in the Ponytail-inspired `shortcut:` technical debt ledger.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShortcutDebtItem {
    pub file_path: String,
    pub line: usize,
    pub ceiling: String,
    pub upgrade_trigger: Option<String>,
    pub has_trigger: bool,
}

impl SmellCategory {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::GodFunction => "🚨 God Function",
            Self::ExcessiveParameters => "⚠️ Excessive Parameters",
            Self::DeepNesting => "⚠️ Deep Nesting",
            Self::DeadExport => "🔍 Dead Public Export",
            Self::ComplexBoolean => "⚠️ Complex Boolean Logic",
            Self::ShortcutDebt => "📌 Shortcut Debt",
            Self::RedundantComment => "💬 Redundant Comment",
            Self::TrivialWrapper => "🪆 Trivial Pass-Through Wrapper",
            Self::SpeculativeAbstraction => "🏗️ Speculative Abstraction",
            Self::SwallowedError => "🫣 Swallowed Error",
            Self::RustIdiom => "🦀 Rust Idiom & Safety",
        }
    }
}

/// A specific detected code smell instance
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CodeSmell {
    pub id: String,
    pub category: SmellCategory,
    pub severity: String, // "ERROR" | "WARNING" | "INFO"
    pub symbol_name: Option<String>,
    pub file_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub message: String,
    pub remediation: String,
}

/// Comprehensive codebase or file code health report
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SmellReport {
    pub files_scanned: usize,
    pub total_smells: usize,
    pub health_score: u32,
    pub smells: Vec<CodeSmell>,
}

pub struct AstSmellDetector;

impl AstSmellDetector {
    /// Scans workspace or a specific target file for AST smells and anti-patterns
    pub fn scan_workspace(
        workspace_root: &Path,
        graph: Option<&CodeGraph>,
        target_file: Option<&str>,
    ) -> Result<SmellReport> {
        let mut extractor = RepoMapExtractor::new();
        let mut all_smells = Vec::new();
        let mut files_scanned = 0;

        let files = if let Some(target) = target_file {
            let p = if Path::new(target).is_absolute() {
                PathBuf::from(target)
            } else {
                workspace_root.join(target)
            };
            if p.exists() {
                vec![p]
            } else {
                Vec::new()
            }
        } else {
            Self::discover_source_files(workspace_root)
        };

        for file_path in &files {
            if let Ok(content) = fs::read_to_string(file_path) {
                files_scanned += 1;
                let rel_path = file_path.strip_prefix(workspace_root).unwrap_or(file_path);

                let symbols = extractor
                    .extract_file_symbols(file_path)
                    .unwrap_or_default();

                let smells = Self::scan_code(rel_path, &content, &symbols, graph);
                all_smells.extend(smells);
            }
        }

        // Calculate health score: 100 base, -8 per ERROR, -3 per WARNING, -1 per INFO (0 for tracked INFO shortcuts)
        let mut penalty = 0_u32;
        for s in &all_smells {
            match s.severity.as_str() {
                "ERROR" => penalty = penalty.saturating_add(8),
                "WARNING" => penalty = penalty.saturating_add(3),
                _ if s.category == SmellCategory::ShortcutDebt => {}
                _ => penalty = penalty.saturating_add(1),
            }
        }

        let health_score = 100_u32.saturating_sub(penalty);

        Ok(SmellReport {
            files_scanned,
            total_smells: all_smells.len(),
            health_score,
            smells: all_smells,
        })
    }

    /// Scans a single source file content and its extracted symbols for anti-patterns
    pub fn scan_code(
        file_path: &Path,
        content: &str,
        symbols: &[SymbolDef],
        graph: Option<&CodeGraph>,
    ) -> Vec<CodeSmell> {
        let mut smells = Vec::new();
        let path_display = file_path.display().to_string();
        let lines: Vec<&str> = content.lines().collect();

        let is_ui_component_file = matches!(
            file_path.extension().and_then(|e| e.to_str()),
            Some("tsx" | "jsx" | "vue" | "svelte")
        );
        let god_fn_threshold = if is_ui_component_file { 180 } else { 80 };
        let god_fn_error_threshold = if is_ui_component_file { 280 } else { 150 };

        // 1. Symbol-level AST inspections
        for sym in symbols {
            let line_count = sym.end_line.saturating_sub(sym.line_number) + 1;

            // (a) God Function / Method (> 80 lines for imperative code, > 180 lines for declarative UI components)
            if sym.kind == "function" || sym.kind == "method" {
                if line_count > god_fn_threshold {
                    smells.push(CodeSmell {
                        id: format!("god-fn-{}", uuid::Uuid::new_v4().simple()),
                        category: SmellCategory::GodFunction,
                        severity: if line_count > god_fn_error_threshold {
                            "ERROR"
                        } else {
                            "WARNING"
                        }
                        .to_string(),
                        symbol_name: Some(sym.name.clone()),
                        file_path: path_display.clone(),
                        start_line: sym.line_number,
                        end_line: sym.end_line,
                        message: format!(
                            "Function `{}` spans {} lines (threshold: {} lines)",
                            sym.name, line_count, god_fn_threshold
                        ),
                        remediation: "Decompose into smaller single-responsibility helper functions or state machine stages.".to_string(),
                    });
                }

                // (b) Excessive Parameter List (>= 6 arguments)
                let param_count = Self::count_parameters(&sym.signature);
                if param_count >= 6 {
                    smells.push(CodeSmell {
                        id: format!("params-{}", uuid::Uuid::new_v4().simple()),
                        category: SmellCategory::ExcessiveParameters,
                        severity: "WARNING".to_string(),
                        symbol_name: Some(sym.name.clone()),
                        file_path: path_display.clone(),
                        start_line: sym.line_number,
                        end_line: sym.line_number,
                        message: format!(
                            "Function `{}` takes {} parameters (threshold: 5)",
                            sym.name, param_count
                        ),
                        remediation: "Bundle related parameters into a dedicated Options or Config struct/context object.".to_string(),
                    });
                }
            }

            // (c) Dead Public Export Detection (via CodeGraph)
            if let Some(cg) = graph {
                if sym.signature.starts_with("pub ")
                    && !matches!(sym.name.as_str(), "main" | "new" | "default")
                    && !path_display.contains("test")
                {
                    if let Some(indices) = cg.name_to_nodes().get(&sym.name) {
                        let has_callers = indices.iter().any(|&idx| {
                            cg.graph()
                                .neighbors_directed(idx, petgraph::Direction::Incoming)
                                .any(|caller| {
                                    cg.graph().node_weight(caller).is_some_and(|w| {
                                        w.kind != crate::context::graph::SymbolKind::File
                                    })
                                })
                        });
                        if !has_callers {
                            smells.push(CodeSmell {
                                id: format!("dead-export-{}", uuid::Uuid::new_v4().simple()),
                                category: SmellCategory::DeadExport,
                                severity: "INFO".to_string(),
                                symbol_name: Some(sym.name.clone()),
                                file_path: path_display.clone(),
                                start_line: sym.line_number,
                                end_line: sym.end_line,
                                message: format!(
                                    "Exported public symbol `{}` has 0 callers across the repository graph",
                                    sym.name
                                ),
                                remediation: "Verify if this symbol is part of the external public crate API, or reduce visibility (e.g. `pub(crate)` / private).".to_string(),
                            });
                        }
                    }
                }
            }

            // (c2) Speculative Abstraction Detection (internal behavioral trait/interface with <=1 ref)
            if let Some(cg) = graph {
                let is_ts_file = file_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| matches!(e, "ts" | "tsx" | "mts" | "cts"));
                let is_data_only_ts_interface = is_ts_file
                    && sym.kind == "interface"
                    && !Self::ts_interface_has_behavioral_contract(
                        &lines[sym.line_number.saturating_sub(1)..sym.end_line.min(lines.len())],
                    );
                if matches!(sym.kind.as_str(), "trait" | "interface")
                    && !is_data_only_ts_interface
                    && !sym.signature.starts_with("pub ")
                    && !sym.signature.starts_with("export ")
                    && !path_display.contains("test")
                {
                    if let Some(indices) = cg.name_to_nodes().get(&sym.name) {
                        let graph_refs: usize = indices
                            .iter()
                            .map(|&idx| {
                                cg.graph()
                                    .neighbors_directed(idx, petgraph::Direction::Incoming)
                                    .filter(|&n| {
                                        cg.graph().node_weight(n).is_some_and(|w| {
                                            w.kind != crate::context::graph::SymbolKind::File
                                        })
                                    })
                                    .count()
                            })
                            .sum();
                        let intra_file_refs =
                            Self::count_identifier_occurrences(content, &sym.name)
                                .saturating_sub(1);
                        let ref_count = graph_refs.max(intra_file_refs);
                        if ref_count <= 1 {
                            smells.push(CodeSmell {
                                id: format!("spec-abs-{}", uuid::Uuid::new_v4().simple()),
                                category: SmellCategory::SpeculativeAbstraction,
                                severity: "INFO".to_string(),
                                symbol_name: Some(sym.name.clone()),
                                file_path: path_display.clone(),
                                start_line: sym.line_number,
                                end_line: sym.end_line,
                                message: format!(
                                    "Internal {} `{}` has only {} reference(s) in the workspace graph (possible speculative YAGNI abstraction)",
                                    sym.kind, sym.name, ref_count
                                ),
                                remediation: "Prefer a concrete type until a second implementation or mock boundary is genuinely required.".to_string(),
                            });
                        }
                    }
                }
            }
        }

        // 2. Structural AST Complexity (Deep Control-Flow Nesting & Multi-Line Boolean Complexity)
        // Uses Tree-sitter AST depth & condition operator counting on valid files (immune to 2-space
        // indentation, JSX markup, and string literals), falling back to lexical scanning only for
        // unsupported grammars or syntax-incomplete snippets.
        if !Self::collect_ast_complexity_smells(file_path, content, &mut smells) {
            Self::collect_lexical_complexity_fallback(&path_display, &lines, &mut smells);
        }

        // 3. Declarative `ast-grep` Structural Anti-Pattern Rules (e.g. silent error swallowing)
        Self::collect_ast_grep_structural_smells(file_path, content, &mut smells);

        // (f) Tree-sitter AST `shortcut:` / `ponytail:` Technical Debt Ledger
        for shortcut in Self::harvest_shortcut_comments_ast(file_path, content) {
            if !shortcut.has_trigger {
                smells.push(CodeSmell {
                    id: format!("shortcut-{}", uuid::Uuid::new_v4().simple()),
                    category: SmellCategory::ShortcutDebt,
                    severity: "WARNING".to_string(),
                    symbol_name: None,
                    file_path: path_display.clone(),
                    start_line: shortcut.line,
                    end_line: shortcut.line,
                    message: format!(
                        "[no-trigger] Shortcut comment at line {} lacks an upgrade trigger (`{}`)",
                        shortcut.line, shortcut.ceiling
                    ),
                    remediation: "Format as `// shortcut: <ceiling>, <when to upgrade>` so the intentional shortcut has a concrete replacement condition instead of rotting.".to_string(),
                });
            } else {
                let trigger_desc = shortcut
                    .upgrade_trigger
                    .as_deref()
                    .unwrap_or("trigger condition specified inline");
                smells.push(CodeSmell {
                    id: format!("shortcut-{}", uuid::Uuid::new_v4().simple()),
                    category: SmellCategory::ShortcutDebt,
                    severity: "INFO".to_string(),
                    symbol_name: None,
                    file_path: path_display.clone(),
                    start_line: shortcut.line,
                    end_line: shortcut.line,
                    message: format!(
                        "Tracked shortcut ceiling `{}` (upgrade trigger: `{}`)",
                        shortcut.ceiling, trigger_desc
                    ),
                    remediation: "Intentional YAGNI shortcut tracked in ledger; upgrade only when the trigger condition is reached.".to_string(),
                });
            }
        }

        // (g) Tree-sitter AST YAGNI/Bloat Detectors (redundant comment-restate-code & trivial
        //     single-caller pass-through wrappers — purely structural, zero regexes)
        Self::collect_ast_yagni_bloat_smells(file_path, content, &lines, graph, &mut smells);

        // (h) Idiomatic Rust & Safety Craft checks (`morganlinton/BeautifulRust`, non-test `.rs` only)
        if file_path.extension().and_then(|e| e.to_str()) == Some("rs")
            && !path_display.contains("test")
        {
            Self::collect_rust_idiom_smells(&path_display, &lines, &mut smells);
        }

        smells
    }

    /// Scans non-test Rust source lines for high-signal `BeautifulRust` idiom & safety anti-patterns
    /// (`#![deny(warnings)]`, `&String`/`&Vec<T>` parameter slices, and `unsafe {` lacking `// SAFETY:`).
    fn collect_rust_idiom_smells(path_display: &str, lines: &[&str], smells: &mut Vec<CodeSmell>) {
        let mut reported_borrowed_owned = 0usize;
        let mut reported_undoc_unsafe = 0usize;

        for (idx, raw) in lines.iter().enumerate() {
            let trimmed = raw.trim();
            // Stop before inline test modules so test helpers never trigger production craft warnings.
            if trimmed.starts_with("#[cfg(test)]") {
                break;
            }
            if trimmed.is_empty()
                || trimmed.starts_with("//")
                || trimmed.starts_with("/*")
                || trimmed.starts_with('*')
            {
                continue;
            }
            let line_no = idx + 1;

            if trimmed.contains("#![deny(warnings)]") {
                smells.push(CodeSmell {
                    id: format!("rust-deny-warnings-{}", uuid::Uuid::new_v4().simple()),
                    category: SmellCategory::RustIdiom,
                    severity: "WARNING".to_string(),
                    symbol_name: None,
                    file_path: path_display.to_string(),
                    start_line: line_no,
                    end_line: line_no,
                    message: "Crate-level `#![deny(warnings)]` breaks downstream builds when rustc adds new lints.".to_string(),
                    remediation: "Remove `#![deny(warnings)]` from source and enforce `-D warnings` in CI (`RUSTFLAGS='-D warnings'` or `cargo clippy -- -D warnings`).".to_string(),
                });
            }

            if reported_borrowed_owned < 3
                && (trimmed.starts_with("fn ")
                    || trimmed.starts_with("pub fn ")
                    || trimmed.starts_with("pub(crate) fn ")
                    || trimmed.starts_with("pub async fn ")
                    || trimmed.starts_with("async fn "))
                && (trimmed.contains(": &String") || trimmed.contains(": &Vec<"))
            {
                reported_borrowed_owned += 1;
                smells.push(CodeSmell {
                    id: format!("rust-borrowed-slice-{}", uuid::Uuid::new_v4().simple()),
                    category: SmellCategory::RustIdiom,
                    severity: "INFO".to_string(),
                    symbol_name: None,
                    file_path: path_display.to_string(),
                    start_line: line_no,
                    end_line: line_no,
                    message: "Function accepts `&String` or `&Vec<T>` instead of a borrowed slice (`&str` / `&[T]`).".to_string(),
                    remediation: "Prefer `&str` over `&String` and `&[T]` over `&Vec<T>` in parameters so callers aren't forced to allocate.".to_string(),
                });
            }

            let is_unsafe_block = (trimmed.starts_with("unsafe {")
                || trimmed.contains(" unsafe {")
                || trimmed.contains("(unsafe {"))
                && !trimmed.contains('"');
            if reported_undoc_unsafe < 3 && is_unsafe_block {
                let start_lookback = idx.saturating_sub(3);
                let has_safety_comment = lines[start_lookback..=idx].iter().any(|l| {
                    let upper = l.to_ascii_uppercase();
                    upper.contains("SAFETY:")
                });
                if !has_safety_comment {
                    reported_undoc_unsafe += 1;
                    smells.push(CodeSmell {
                        id: format!("rust-undoc-unsafe-{}", uuid::Uuid::new_v4().simple()),
                        category: SmellCategory::RustIdiom,
                        severity: "WARNING".to_string(),
                        symbol_name: None,
                        file_path: path_display.to_string(),
                        start_line: line_no,
                        end_line: line_no,
                        message: "Undocumented `unsafe` block lacks a `// SAFETY:` invariant justification comment.".to_string(),
                        remediation: "Add a `// SAFETY: ...` comment immediately above the `unsafe` block explaining why all soundness preconditions hold.".to_string(),
                    });
                }
            }
        }
    }

    /// Computes true Tree-sitter AST control-flow nesting depth (`>= 5`) and boolean condition
    /// operator complexity (`>= 4` logical operators inside condition AST nodes), returning `true`
    /// when a clean AST parse succeeded.
    fn collect_ast_complexity_smells(
        file_path: &Path,
        code: &str,
        smells: &mut Vec<CodeSmell>,
    ) -> bool {
        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        let Some(lang) = crate::context::syntax_guard::SyntaxGuard::language_for_extension(ext)
        else {
            return false;
        };
        let mut parser = tree_sitter::Parser::new();
        if parser.set_language(&lang).is_err() {
            return false;
        }
        let Some(tree) = parser.parse(code, None) else {
            return false;
        };
        if tree.root_node().has_error() {
            return false;
        }

        let path_display = file_path.display().to_string();
        let mut last_nesting_line = 0usize;
        let mut nesting_findings = 0usize;
        let mut bool_findings = 0usize;

        collect_ast_complexity_dfs(
            tree.root_node(),
            code,
            &path_display,
            0,
            false,
            smells,
            &mut last_nesting_line,
            &mut nesting_findings,
            &mut bool_findings,
        );
        true
    }

    fn collect_lexical_complexity_fallback(
        path_display: &str,
        lines: &[&str],
        smells: &mut Vec<CodeSmell>,
    ) {
        let mut last_nesting_line: usize = 0;
        let mut nesting_findings_in_file: usize = 0;

        for (idx, line) in lines.iter().enumerate() {
            let line_no = idx + 1;
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("//")
                || trimmed.starts_with('#')
                || trimmed.starts_with("/*")
                || trimmed.starts_with('*')
            {
                continue;
            }

            let is_control_flow = trimmed.starts_with("if ")
                || trimmed.starts_with("if(")
                || trimmed.starts_with("else if ")
                || trimmed.starts_with("for ")
                || trimmed.starts_with("for(")
                || trimmed.starts_with("while ")
                || trimmed.starts_with("while(")
                || trimmed.starts_with("match ")
                || trimmed.starts_with("switch ")
                || trimmed.starts_with("switch(");

            if is_control_flow && nesting_findings_in_file < 3 {
                let indent_spaces = line.chars().take_while(|&c| c == ' ').count();
                let indent_tabs = line.chars().take_while(|&c| c == '\t').count();
                let nesting_level = indent_tabs + (indent_spaces / 4);

                if nesting_level >= 5
                    && (last_nesting_line == 0 || line_no > last_nesting_line + 10)
                {
                    last_nesting_line = line_no;
                    nesting_findings_in_file += 1;
                    smells.push(CodeSmell {
                        id: format!("nesting-{}", uuid::Uuid::new_v4().simple()),
                        category: SmellCategory::DeepNesting,
                        severity: "WARNING".to_string(),
                        symbol_name: None,
                        file_path: path_display.to_string(),
                        start_line: line_no,
                        end_line: line_no,
                        message: format!(
                            "Deep control-flow nesting level {} detected at line {}",
                            nesting_level, line_no
                        ),
                        remediation: "Use early returns / guard clauses or extract nested inner loop/match into a helper method.".to_string(),
                    });
                }
            }

            let code_only = crate::utils::strings::strip_code_strings_and_comments(trimmed);
            let bool_ops = code_only.matches("&&").count() + code_only.matches("||").count();
            if bool_ops >= 4 && (trimmed.starts_with("if ") || trimmed.starts_with("while ")) {
                smells.push(CodeSmell {
                    id: format!("bool-{}", uuid::Uuid::new_v4().simple()),
                    category: SmellCategory::ComplexBoolean,
                    severity: "WARNING".to_string(),
                    symbol_name: None,
                    file_path: path_display.to_string(),
                    start_line: line_no,
                    end_line: line_no,
                    message: format!(
                        "Complex boolean expression with {} logical operators at line {}",
                        bool_ops, line_no
                    ),
                    remediation: "Extract condition clauses into well-named boolean helper variables or methods.".to_string(),
                });
            }
        }
    }

    /// Evaluates declarative `ast-grep` structural rules against `code` with relational `not_inside`
    /// scoping (zero regexes, fast fixed-literal short-circuiting).
    fn collect_ast_grep_structural_smells(
        file_path: &Path,
        code: &str,
        smells: &mut Vec<CodeSmell>,
    ) {
        struct AstGrepSmellRule {
            extensions: &'static [&'static str],
            pattern: &'static str,
            not_inside: Option<&'static str>,
            message: &'static str,
            remediation: &'static str,
        }

        const STRUCTURAL_RULES: &[AstGrepSmellRule] = &[
            AstGrepSmellRule {
                extensions: &["js", "jsx", "ts", "tsx"],
                pattern: "try { $$$BODY } catch ($E) {}",
                not_inside: None,
                message: "Empty `catch` block silently swallows runtime errors",
                remediation: "Log, rethrow, or handle the caught error explicitly instead of ignoring it.",
            },
            AstGrepSmellRule {
                extensions: &["js", "jsx", "ts", "tsx"],
                pattern: "try { $$$BODY } catch {}",
                not_inside: None,
                message: "Empty `catch` block silently swallows runtime errors",
                remediation: "Log, rethrow, or handle the caught error explicitly instead of ignoring it.",
            },
            AstGrepSmellRule {
                extensions: &["py"],
                pattern: "try:\n    $$$BODY\nexcept $_:\n    pass",
                not_inside: None,
                message: "Empty `except: pass` block silently swallows exceptions",
                remediation: "Handle, log, or narrow the exception type instead of silently passing.",
            },
            AstGrepSmellRule {
                extensions: &["rs"],
                pattern: "if let Err(_) = $_ {}",
                not_inside: Some("mod tests"),
                message: "Empty `if let Err(_)` block silently discards Result error",
                remediation: "Propagate the error with `?` or log it with `tracing::warn!` / `tracing::debug!`.",
            },
        ];

        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let path_display = file_path.display().to_string();
        if path_display.contains("test") || path_display.contains("spec") {
            return;
        }

        for rule in STRUCTURAL_RULES {
            if !rule.extensions.contains(&ext.as_str()) {
                continue;
            }
            let filter = crate::context::ast::pattern::AstGrepFilter {
                not_inside: rule.not_inside.map(str::to_string),
                ..Default::default()
            };
            if let Ok(matches) = crate::context::ast::pattern::find_matches_in_source(
                &path_display,
                &ext,
                code,
                rule.pattern,
                &filter,
                3,
            ) {
                for m in matches {
                    smells.push(CodeSmell {
                        id: format!("swallow-{}", uuid::Uuid::new_v4().simple()),
                        category: SmellCategory::SwallowedError,
                        severity: "WARNING".to_string(),
                        symbol_name: None,
                        file_path: path_display.clone(),
                        start_line: m.start_line,
                        end_line: m.end_line,
                        message: format!("{} at line {}", rule.message, m.start_line),
                        remediation: rule.remediation.to_string(),
                    });
                }
            }
        }
    }

    /// Walks the Tree-sitter AST once to detect:
    /// 1. Redundant comments whose normalized content-word containment against the adjacent code
    ///    exceeds `0.72` (restating *what* the code already says instead of *why*).
    /// 2. Trivial 1-statement pass-through wrapper functions with `<= 1` caller.
    fn collect_ast_yagni_bloat_smells(
        file_path: &Path,
        code: &str,
        lines: &[&str],
        graph: Option<&CodeGraph>,
        smells: &mut Vec<CodeSmell>,
    ) {
        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        let Some(lang) = crate::context::syntax_guard::SyntaxGuard::language_for_extension(ext)
        else {
            return;
        };
        let mut parser = tree_sitter::Parser::new();
        if parser.set_language(&lang).is_err() {
            return;
        }
        let Some(tree) = parser.parse(code, None) else {
            return;
        };
        let path_display = file_path.display().to_string();
        let mut redundant_count = 0usize;
        let mut wrapper_count = 0usize;

        collect_yagni_bloat_dfs(
            tree.root_node(),
            code,
            lines,
            &path_display,
            graph,
            smells,
            &mut redundant_count,
            &mut wrapper_count,
        );
    }

    /// Walks Tree-sitter AST comment nodes (`comment`, `line_comment`, `block_comment`) to harvest
    /// `shortcut: <ceiling>, <upgrade trigger>` (and `ponytail:`) debt markers with zero regexes.
    /// Ignores occurrences inside string literals or active code.
    #[must_use]
    pub fn harvest_shortcut_comments_ast(file_path: &Path, code: &str) -> Vec<ShortcutDebtItem> {
        let ext = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        let path_display = file_path.to_string_lossy().to_string();
        let mut items = Vec::new();

        if let Some(lang) = crate::context::syntax_guard::SyntaxGuard::language_for_extension(ext) {
            let mut parser = tree_sitter::Parser::new();
            if parser.set_language(&lang).is_ok() {
                if let Some(tree) = parser.parse(code, None) {
                    collect_shortcut_comments_dfs(
                        tree.root_node(),
                        code,
                        &path_display,
                        &mut items,
                    );
                    return items;
                }
            }
        }

        items
    }

    /// Returns `true` when a TypeScript `interface` body declares at least one behavioral
    /// method/call/construct contract (e.g. `run(...): void` or `handler: (...) => ...`),
    /// distinguishing behavioral polymorphic interfaces from pure data-record / props shapes.
    fn ts_interface_has_behavioral_contract(body_lines: &[&str]) -> bool {
        let mut inside_body = false;
        let mut in_block_comment = false;

        for raw in body_lines {
            let mut s = raw.trim();
            if s.is_empty() {
                continue;
            }
            if !inside_body {
                if let Some(brace) = s.find('{') {
                    inside_body = true;
                    s = s[brace + 1..].trim();
                } else {
                    continue;
                }
            }
            // Strip simple block/line comments before structural inspection
            if in_block_comment {
                if let Some(end) = s.find("*/") {
                    in_block_comment = false;
                    s = s[end + 2..].trim();
                } else {
                    continue;
                }
            }
            if let Some(start) = s.find("/*") {
                if let Some(end) = s[start + 2..].find("*/") {
                    let combined = format!("{}{}", &s[..start], &s[start + 2 + end + 2..]);
                    if combined.trim().is_empty() {
                        continue;
                    }
                    // Continue inspecting stripped single-line comment below
                    let trimmed = combined.trim().trim_end_matches('}').trim();
                    if Self::ts_member_declares_callable(trimmed) {
                        return true;
                    }
                    continue;
                } else {
                    in_block_comment = true;
                    s = s[..start].trim();
                }
            }
            if let Some(line_comment) = s.find("//") {
                s = s[..line_comment].trim();
            }
            let member = s.trim_end_matches('}').trim();
            if !member.is_empty() && Self::ts_member_declares_callable(member) {
                return true;
            }
        }
        false
    }

    fn ts_member_declares_callable(member: &str) -> bool {
        // Arrow-typed function field: `onClick?: (e: Event) => void;`
        if member.contains("=>") {
            return true;
        }
        // Method / call / construct signature: `foo(...): R`, `foo?<T>(...): R`, `(...): R`, `new (...): R`
        if let Some(paren_idx) = member.find('(') {
            let prefix = member[..paren_idx].trim();
            // Exclude parenthesized union/array property types like `items: (string | number)[]`
            if !prefix.contains(':') {
                return true;
            }
        }
        false
    }

    /// Counts whole-identifier word-boundary occurrences of `ident` in `content`.
    fn count_identifier_occurrences(content: &str, ident: &str) -> usize {
        if ident.is_empty() {
            return 0;
        }
        let bytes = content.as_bytes();
        let needle = ident.as_bytes();
        let nlen = needle.len();
        let is_ident_byte = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
        let mut count = 0usize;
        let mut offset = 0usize;
        while let Some(pos) = content[offset..].find(ident) {
            let start = offset + pos;
            let end = start + nlen;
            let left_ok = start == 0 || !is_ident_byte(bytes[start - 1]);
            let right_ok = end == bytes.len() || !is_ident_byte(bytes[end]);
            if left_ok && right_ok {
                count += 1;
            }
            offset = end;
        }
        count
    }

    fn count_parameters(signature: &str) -> usize {
        let Some(start_paren) = signature.find('(') else {
            return 0;
        };
        let rest = &signature[start_paren + 1..];
        let mut paren_depth = 0usize;
        let mut angle_depth = 0usize;
        let mut bracket_depth = 0usize;
        let mut params = Vec::new();
        let mut param_start = 0usize;
        let mut end_offset = None;

        for (i, ch) in rest.char_indices() {
            match ch {
                '(' => paren_depth += 1,
                ')' => {
                    if paren_depth == 0 {
                        end_offset = Some(i);
                        break;
                    }
                    paren_depth -= 1;
                }
                '<' => angle_depth += 1,
                '>' => angle_depth = angle_depth.saturating_sub(1),
                '[' => bracket_depth += 1,
                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                ',' if paren_depth == 0 && angle_depth == 0 && bracket_depth == 0 => {
                    params.push(&rest[param_start..i]);
                    param_start = i + 1;
                }
                _ => {}
            }
        }

        let Some(end) = end_offset else {
            return 0;
        };
        params.push(&rest[param_start..end]);

        params
            .into_iter()
            .filter(|p| {
                let t = p.trim();
                !t.is_empty() && !matches!(t, "&self" | "&mut self" | "self" | "mut self")
            })
            .count()
    }

    fn discover_source_files(root: &Path) -> Vec<PathBuf> {
        crate::context::walker::WorkspaceWalker::new(root)
            .extensions(crate::constants::REFACTOR_SOURCE_EXTENSIONS)
            .collect_absolute_files()
    }

    /// Formats code smell report into clean, user-friendly markdown
    pub fn format_markdown(report: &SmellReport, target_hint: Option<&str>) -> String {
        let scope_str = target_hint
            .map(|t| format!(" for `{}`", t))
            .unwrap_or_default();

        let shortcut_total = report
            .smells
            .iter()
            .filter(|s| s.category == SmellCategory::ShortcutDebt)
            .count();
        let shortcut_untriggered = report
            .smells
            .iter()
            .filter(|s| s.category == SmellCategory::ShortcutDebt && s.severity != "INFO")
            .count();
        let shortcut_summary = if shortcut_total == 0 {
            "0 markers (clean ledger)".to_string()
        } else {
            format!(
                "{} marker(s), {} with [no-trigger] rot risk",
                shortcut_total, shortcut_untriggered
            )
        };

        let mut out = format!(
            "### 🧹 AST Code Smells & Architectural Health Scorecard{}\n\n\
            • **Code Health Score**: `{}/100`\n\
            • **Files Scanned**: {}\n\
            • **Total Smells Detected**: {}\n\
            • **Shortcut Debt Ledger (`shortcut:`)**: `{}`\n\n",
            scope_str,
            report.health_score,
            report.files_scanned,
            report.total_smells,
            shortcut_summary
        );

        if report.smells.is_empty() {
            out.push_str("✨ **No code smells detected!** The codebase adheres cleanly to structural and complexity best practices.\n");
            return out;
        }

        out.push_str("#### 🔍 Detected Anti-Patterns & Remediations\n\n");
        for smell in report.smells.iter().take(15) {
            let sym_hint = smell
                .symbol_name
                .as_deref()
                .map(|s| format!(" in `{}`", s))
                .unwrap_or_default();

            out.push_str(&format!(
                "- **{}** (`{}`): `{}`{} (lines {}-{}):\n  • *Issue:* {}\n  • *Fix:* {}\n\n",
                smell.category.badge(),
                smell.severity,
                path_or_filename(&smell.file_path),
                sym_hint,
                smell.start_line,
                smell.end_line,
                smell.message,
                smell.remediation
            ));
        }

        if report.smells.len() > 15 {
            out.push_str(&format!(
                "*... and {} more findings omitted for brevity.*\n",
                report.smells.len() - 15
            ));
        }

        out
    }
}

fn is_ast_control_flow_node(node: tree_sitter::Node<'_>) -> bool {
    let kind = node.kind();
    if !matches!(
        kind,
        "if_expression"
            | "if_statement"
            | "for_expression"
            | "for_statement"
            | "for_in_statement"
            | "while_expression"
            | "while_statement"
            | "loop_expression"
            | "match_expression"
            | "switch_statement"
            | "try_statement"
    ) {
        return false;
    }
    // Exclude `else if` continuation branches from artificially inflating nesting depth
    if matches!(kind, "if_expression" | "if_statement") {
        if let Some(parent) = node.parent() {
            if matches!(parent.kind(), "else_clause" | "alternative") {
                return false;
            }
        }
    }
    true
}

fn count_ast_boolean_operators(node: tree_sitter::Node<'_>, source: &str) -> usize {
    let kind = node.kind();
    // Never descend into nested blocks, closures, or bodies inside a condition
    if matches!(
        kind,
        "block"
            | "statement_block"
            | "closure_expression"
            | "arrow_function"
            | "function_expression"
            | "lambda"
    ) {
        return 0;
    }

    let mut count = 0usize;
    if matches!(kind, "binary_expression" | "boolean_operator") {
        if let Some(op_node) = node.child_by_field_name("operator") {
            if let Ok(op_text) = op_node.utf8_text(source.as_bytes()) {
                if matches!(op_text.trim(), "&&" | "||" | "and" | "or") {
                    count += 1;
                }
            }
        } else {
            // Python `boolean_operator` exposes `and`/`or` as an unnamed child token
            let mut c = node.walk();
            for ch in node.children(&mut c) {
                if !ch.is_named() {
                    if let Ok(tok) = ch.utf8_text(source.as_bytes()) {
                        if matches!(tok.trim(), "&&" | "||" | "and" | "or") {
                            count += 1;
                        }
                    }
                }
            }
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        count += count_ast_boolean_operators(child, source);
    }
    count
}

#[allow(clippy::too_many_arguments)]
fn collect_ast_complexity_dfs(
    node: tree_sitter::Node<'_>,
    source: &str,
    file_path: &str,
    cf_depth: usize,
    inside_callable: bool,
    smells: &mut Vec<CodeSmell>,
    last_nesting_line: &mut usize,
    nesting_findings: &mut usize,
    bool_findings: &mut usize,
) {
    let kind = node.kind();
    let now_inside_callable = inside_callable
        || matches!(
            kind,
            "function_item"
                | "function_declaration"
                | "function_definition"
                | "method_definition"
                | "arrow_function"
                | "function_expression"
                | "impl_item"
                | "class_declaration"
                | "class_definition"
        );
    let is_cf = is_ast_control_flow_node(node);
    let next_depth = if is_cf { cf_depth + 1 } else { cf_depth };

    // Inside complete functions/classes use pure AST control-flow depth (immune to 2-space vs 4-space).
    // For bare top-level control-flow excerpts without enclosing declarations, incorporate base indent.
    let effective_depth = if is_cf && !now_inside_callable {
        let row = node.start_position().row;
        let base_indent_depth = source
            .lines()
            .nth(row)
            .map(|line| {
                let spaces = line.chars().take_while(|&c| c == ' ').count();
                let tabs = line.chars().take_while(|&c| c == '\t').count();
                tabs + (spaces / 4)
            })
            .unwrap_or(0);
        next_depth.max(base_indent_depth)
    } else {
        next_depth
    };

    if is_cf && effective_depth >= 5 && *nesting_findings < 3 {
        let line_no = node.start_position().row + 1;
        if *last_nesting_line == 0 || line_no > *last_nesting_line + 10 {
            *last_nesting_line = line_no;
            *nesting_findings += 1;
            smells.push(CodeSmell {
                id: format!("nesting-{}", uuid::Uuid::new_v4().simple()),
                category: SmellCategory::DeepNesting,
                severity: "WARNING".to_string(),
                symbol_name: None,
                file_path: file_path.to_string(),
                start_line: line_no,
                end_line: line_no,
                message: format!(
                    "Deep control-flow nesting level {} detected at line {}",
                    effective_depth, line_no
                ),
                remediation: "Use early returns / guard clauses or extract nested inner loop/match into a helper method.".to_string(),
            });
        }
    }

    if *bool_findings < 5
        && matches!(
            kind,
            "if_expression" | "if_statement" | "while_expression" | "while_statement"
        )
    {
        if let Some(cond) = node.child_by_field_name("condition") {
            let bool_ops = count_ast_boolean_operators(cond, source);
            if bool_ops >= 4 {
                let line_no = node.start_position().row + 1;
                *bool_findings += 1;
                smells.push(CodeSmell {
                    id: format!("bool-{}", uuid::Uuid::new_v4().simple()),
                    category: SmellCategory::ComplexBoolean,
                    severity: "WARNING".to_string(),
                    symbol_name: None,
                    file_path: file_path.to_string(),
                    start_line: line_no,
                    end_line: cond.end_position().row + 1,
                    message: format!(
                        "Complex boolean expression with {} logical operators at line {}",
                        bool_ops, line_no
                    ),
                    remediation: "Extract condition clauses into well-named boolean helper variables or methods.".to_string(),
                });
            }
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_ast_complexity_dfs(
            child,
            source,
            file_path,
            next_depth,
            now_inside_callable,
            smells,
            last_nesting_line,
            nesting_findings,
            bool_findings,
        );
    }
}

fn path_or_filename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

fn collect_shortcut_comments_dfs(
    node: tree_sitter::Node<'_>,
    source: &str,
    file_path: &str,
    out: &mut Vec<ShortcutDebtItem>,
) {
    let kind = node.kind();
    if node.is_extra() || kind.contains("comment") {
        let Some(text) = source.get(node.start_byte()..node.end_byte()) else {
            return;
        };
        let base_line = node.start_position().row + 1;
        for (offset, raw_line) in text.lines().enumerate() {
            if let Some(item) = parse_shortcut_comment_line(file_path, base_line + offset, raw_line)
            {
                out.push(item);
            }
        }
        return;
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_shortcut_comments_dfs(child, source, file_path, out);
    }
}

fn parse_shortcut_comment_line(
    file_path: &str,
    line_no: usize,
    raw_line: &str,
) -> Option<ShortcutDebtItem> {
    let cleaned = raw_line
        .trim()
        .trim_start_matches("///")
        .trim_start_matches("//!")
        .trim_start_matches("//")
        .trim_start_matches("/*")
        .trim_end_matches("*/")
        .trim_start_matches('*')
        .trim_start_matches('#')
        .trim();
    if cleaned.is_empty() {
        return None;
    }

    let lower = cleaned.to_ascii_lowercase();
    let payload = crate::constants::SHORTCUT_DEBT_MARKERS
        .iter()
        .find_map(|marker| {
            lower
                .strip_prefix(marker)
                .map(|_| cleaned[marker.len()..].trim())
        })?;
    if payload.is_empty() {
        return None;
    }

    // Split on first comma or semicolon if present (`shortcut: <ceiling>, <when to upgrade>`)
    let (ceiling_raw, trigger_opt) = if let Some((left, right)) = payload.split_once([',', ';']) {
        let right_trimmed = right.trim();
        (
            left.trim(),
            if right_trimmed.is_empty() {
                None
            } else {
                Some(right_trimmed.to_string())
            },
        )
    } else {
        // Otherwise look for a trigger keyword boundary (`when`, `once`, `if`, `after`, `above`, `beyond`, `upgrade`, `until`)
        find_inline_trigger_split(payload)
    };

    let has_trigger = trigger_opt.is_some()
        || payload
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|tok| {
                let t = tok.to_ascii_lowercase();
                crate::constants::SHORTCUT_TRIGGER_KEYWORDS.contains(&t.as_str())
            });

    Some(ShortcutDebtItem {
        file_path: file_path.to_string(),
        line: line_no,
        ceiling: ceiling_raw.to_string(),
        upgrade_trigger: trigger_opt,
        has_trigger,
    })
}

fn find_inline_trigger_split(payload: &str) -> (&str, Option<String>) {
    let lower = payload.to_ascii_lowercase();
    for kw in crate::constants::SHORTCUT_TRIGGER_KEYWORDS {
        let needle = format!(" {} ", kw);
        if let Some(idx) = lower.find(&needle) {
            let left = payload[..idx].trim();
            let right = payload[idx + 1..].trim();
            if !left.is_empty() && !right.is_empty() {
                return (left, Some(right.to_string()));
            }
        }
    }
    (payload.trim(), None)
}

#[allow(clippy::too_many_arguments)]
fn collect_yagni_bloat_dfs(
    node: tree_sitter::Node<'_>,
    source: &str,
    lines: &[&str],
    file_path: &str,
    graph: Option<&CodeGraph>,
    smells: &mut Vec<CodeSmell>,
    redundant_count: &mut usize,
    wrapper_count: &mut usize,
) {
    let kind = node.kind();

    // 1. Redundant comment-to-code lexical containment check (purely token-set algorithmic)
    if *redundant_count < 4 && (node.is_extra() || kind.contains("comment")) {
        if let Some(raw_comment) = source.get(node.start_byte()..node.end_byte()) {
            let trimmed = raw_comment.trim();
            let is_doc_or_directive = trimmed.starts_with("///")
                || trimmed.starts_with("//!")
                || trimmed.starts_with("/**")
                || {
                    let lower = trimmed.to_ascii_lowercase();
                    crate::constants::SHORTCUT_DEBT_MARKERS
                        .iter()
                        .any(|m| lower.contains(m))
                        || lower.contains("todo")
                        || lower.contains("fixme")
                        || lower.contains("safety:")
                        || lower.contains("note:")
                        || lower.contains("hack:")
                        || lower.contains("eslint")
                        || lower.contains("noqa")
                        || lower.contains("nolint")
                        || lower.contains("type: ignore")
                        || lower.contains("allow(")
                };
            if !is_doc_or_directive && !trimmed.contains('\n') {
                let comment_line_idx = node.end_position().row;
                // Find the immediately following non-empty non-comment code line (within 2 lines)
                let next_code = (1..=2).find_map(|off| {
                    lines.get(comment_line_idx + off).copied().filter(|l| {
                        let t = l.trim();
                        !t.is_empty()
                            && !t.starts_with("//")
                            && !t.starts_with('#')
                            && !t.starts_with("/*")
                    })
                });
                if let Some(code_line) = next_code {
                    let c_tokens = split_identifier_content_tokens(trimmed);
                    let code_tokens = split_identifier_content_tokens(code_line);
                    if c_tokens.len() >= 3 && !code_tokens.is_empty() {
                        let overlap = c_tokens
                            .iter()
                            .filter(|t| {
                                code_tokens.iter().any(|ct| {
                                    ct == *t
                                        || (t.len() >= 4
                                            && ct.len() >= 4
                                            && (ct.starts_with(t.as_str())
                                                || t.starts_with(ct.as_str())))
                                })
                            })
                            .count();
                        let containment = overlap as f64 / c_tokens.len() as f64;
                        if containment >= 0.72 {
                            *redundant_count += 1;
                            let line_no = node.start_position().row + 1;
                            smells.push(CodeSmell {
                                id: format!("redundant-comment-{}", uuid::Uuid::new_v4().simple()),
                                category: SmellCategory::RedundantComment,
                                severity: "INFO".to_string(),
                                symbol_name: None,
                                file_path: file_path.to_string(),
                                start_line: line_no,
                                end_line: line_no,
                                message: format!(
                                    "Comment at line {} restates adjacent code tokens ({:.0}% lexical overlap) without adding rationale",
                                    line_no,
                                    containment * 100.0
                                ),
                                remediation: "Remove comments that merely echo identifier names; reserve comments for non-obvious invariants or *why*.".to_string(),
                            });
                        }
                    }
                }
            }
        }
        return;
    }

    // 2. Trivial 1-statement pass-through wrapper function detector (AST body + caller degree)
    if *wrapper_count < 4
        && matches!(
            kind,
            "function_item" | "function_declaration" | "function_definition"
        )
    {
        if let Some((fn_name, callee_name)) = detect_trivial_passthrough_wrapper(node, source) {
            let is_entry_or_test = matches!(fn_name.as_str(), "main" | "new" | "default")
                || fn_name.starts_with("test_");
            let fn_sig = source
                .get(node.start_byte()..node.end_byte())
                .and_then(|s| s.lines().next())
                .unwrap_or("")
                .trim();
            let is_public_api = fn_sig.starts_with("pub ") || fn_sig.starts_with("export ");
            let in_trait_contract = node.parent().and_then(|p| p.parent()).is_some_and(|gp| {
                gp.kind() == "trait_item"
                    || (gp.kind() == "impl_item" && gp.child_by_field_name("trait").is_some())
            });
            if !is_entry_or_test && !is_public_api && !in_trait_contract {
                let caller_count = count_function_callers(&fn_name, source, graph);
                if caller_count <= 1 {
                    *wrapper_count += 1;
                    let start_line = node.start_position().row + 1;
                    let end_line = node.end_position().row + 1;
                    smells.push(CodeSmell {
                        id: format!("trivial-wrapper-{}", uuid::Uuid::new_v4().simple()),
                        category: SmellCategory::TrivialWrapper,
                        severity: "INFO".to_string(),
                        symbol_name: Some(fn_name.clone()),
                        file_path: file_path.to_string(),
                        start_line,
                        end_line,
                        message: format!(
                            "Private function `{fn_name}` is a 1-statement pass-through wrapper to `{callee_name}` with {caller_count} caller(s)"
                        ),
                        remediation: format!(
                            "Inline `{callee_name}` directly at the call site unless `{fn_name}` enforces a distinct domain boundary or invariant."
                        ),
                    });
                }
            }
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_yagni_bloat_dfs(
            child,
            source,
            lines,
            file_path,
            graph,
            smells,
            redundant_count,
            wrapper_count,
        );
    }
}

/// Splits source/comment text into lowercase deduplicated content tokens via the shared tokenizer.
fn split_identifier_content_tokens(text: &str) -> Vec<String> {
    crate::utils::strings::tokenize_identifier_content_terms(text, 3, false, true)
}

/// Returns `Some((fn_name, callee_name))` when a Tree-sitter function node's body consists solely
/// of a single direct function call forwarding arguments without branching or transformation.
fn detect_trivial_passthrough_wrapper(
    fn_node: tree_sitter::Node<'_>,
    source: &str,
) -> Option<(String, String)> {
    let name_node = fn_node.child_by_field_name("name")?;
    let fn_name = source
        .get(name_node.start_byte()..name_node.end_byte())?
        .trim();
    if fn_name.is_empty() {
        return None;
    }

    let body = fn_node.child_by_field_name("body")?;
    let mut cursor = body.walk();
    let named_stmts: Vec<tree_sitter::Node<'_>> = body
        .named_children(&mut cursor)
        .filter(|n| !n.kind().contains("comment"))
        .collect();
    if named_stmts.len() != 1 {
        return None;
    }

    let only_stmt = named_stmts[0];
    let expr = match only_stmt.kind() {
        "return_statement" | "return_expression" | "expression_statement" => {
            let mut sc = only_stmt.walk();
            let children: Vec<tree_sitter::Node<'_>> = only_stmt
                .named_children(&mut sc)
                .filter(|n| !n.kind().contains("comment"))
                .collect();
            if children.len() != 1 {
                return None;
            }
            children[0]
        }
        _ => only_stmt,
    };

    if !matches!(expr.kind(), "call_expression" | "call") {
        return None;
    }

    // Extract callee identifier/path (exclude chained transforms like `foo().map(...)`)
    let callee_node = expr.child_by_field_name("function")?;
    let callee_text = source
        .get(callee_node.start_byte()..callee_node.end_byte())?
        .trim();
    if callee_text.is_empty() || callee_text.contains('(') || callee_text == fn_name {
        return None;
    }

    // Verify all call arguments are bare identifiers/references (no transformation logic)
    if let Some(args_node) = expr.child_by_field_name("arguments") {
        let mut ac = args_node.walk();
        for arg in args_node.named_children(&mut ac) {
            let ok = matches!(
                arg.kind(),
                "identifier" | "reference_expression" | "self" | "field_expression" | "attribute"
            );
            if !ok {
                return None;
            }
        }
    }

    Some((fn_name.to_string(), callee_text.to_string()))
}

fn count_function_callers(fn_name: &str, source: &str, graph: Option<&CodeGraph>) -> usize {
    if let Some(cg) = graph {
        if let Some(indices) = cg.name_to_nodes().get(fn_name) {
            return indices
                .iter()
                .map(|&idx| {
                    cg.graph()
                        .neighbors_directed(idx, petgraph::Direction::Incoming)
                        .filter(|&n| {
                            cg.graph()
                                .node_weight(n)
                                .is_some_and(|w| w.kind != crate::context::graph::SymbolKind::File)
                        })
                        .count()
                })
                .sum();
        }
    }
    // Single-file fallback: count identifier occurrences minus the declaration itself
    let total_mentions = source
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|t| *t == fn_name)
        .count();
    total_mentions.saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_harvest_shortcut_comments_ast_distinguishes_triggered_vs_untriggered_and_ignores_strings(
    ) {
        let rs_code = r#"
pub fn cache_lookup(key: &str) -> Option<String> {
    let fake_in_string = "// shortcut: string literal should not be harvested";
    // shortcut: linear scan over Vec, upgrade to HashMap when entries > 100
    // shortcut: hardcoded timeout
    let _ = fake_in_string;
    None
}
"#;
        let items = AstSmellDetector::harvest_shortcut_comments_ast(Path::new("cache.rs"), rs_code);
        assert_eq!(items.len(), 2);

        assert_eq!(items[0].line, 4);
        assert_eq!(items[0].ceiling, "linear scan over Vec");
        assert_eq!(
            items[0].upgrade_trigger.as_deref(),
            Some("upgrade to HashMap when entries > 100")
        );
        assert!(items[0].has_trigger);

        assert_eq!(items[1].line, 5);
        assert_eq!(items[1].ceiling, "hardcoded timeout");
        assert!(items[1].upgrade_trigger.is_none());
        assert!(!items[1].has_trigger);

        let smells = AstSmellDetector::scan_code(Path::new("cache.rs"), rs_code, &[], None);
        let shortcut_smells: Vec<_> = smells
            .iter()
            .filter(|s| s.category == SmellCategory::ShortcutDebt)
            .collect();
        assert_eq!(shortcut_smells.len(), 2);
        assert_eq!(shortcut_smells[0].severity, "INFO");
        assert_eq!(shortcut_smells[1].severity, "WARNING");
        assert!(shortcut_smells[1].message.contains("[no-trigger]"));
    }

    #[test]
    fn test_scan_code_ignores_jsx_markup_nesting_and_coalesces_control_flow() {
        let jsx_code = r#"
export function Hero() {
    return (
        <section>
            <div>
                <div>
                    <svg>
                        <path d="M0 0" />
                    </svg>
                </div>
            </div>
        </section>
    );
}
"#;
        let jsx_smells = AstSmellDetector::scan_code(Path::new("Hero.tsx"), jsx_code, &[], None);
        assert!(
            jsx_smells.is_empty(),
            "Declarative JSX markup must not trigger DeepNesting smells"
        );

        let deeply_nested_cf = "                    if condition_a {\n                        if condition_b {\n                            do_work();\n                        }\n                    }\n";
        let cf_smells =
            AstSmellDetector::scan_code(Path::new("logic.rs"), deeply_nested_cf, &[], None);
        assert_eq!(
            cf_smells.len(),
            1,
            "Contiguous deeply nested control flow should coalesce into 1 finding"
        );
        assert_eq!(cf_smells[0].category, SmellCategory::DeepNesting);
    }

    #[test]
    fn test_ast_yagni_bloat_detectors_flag_redundant_comments_and_trivial_wrappers_without_false_positives(
    ) {
        let rs_code = r#"
fn compute_user_score(user_id: u64, base_score: i32) -> i32 {
    // Prevent integer overflow under concurrent batch normalization
    base_score.saturating_add((user_id % 10) as i32)
}

// Fetch user score by user id
fn fetch_user_score(user_id: u64, base_score: i32) -> i32 {
    compute_user_score(user_id, base_score)
}

pub fn run() -> i32 {
    fetch_user_score(42, 100)
}
"#;
        let smells = AstSmellDetector::scan_code(Path::new("score.rs"), rs_code, &[], None);

        let redundant: Vec<_> = smells
            .iter()
            .filter(|s| s.category == SmellCategory::RedundantComment)
            .collect();
        assert_eq!(
            redundant.len(),
            1,
            "Should flag ONLY the restating comment, not the rationale comment; got: {:?}",
            redundant
        );
        assert_eq!(redundant[0].start_line, 7);

        let wrappers: Vec<_> = smells
            .iter()
            .filter(|s| s.category == SmellCategory::TrivialWrapper)
            .collect();
        assert_eq!(
            wrappers.len(),
            1,
            "Should flag single-caller trivial pass-through wrapper `fetch_user_score`; got: {:?}",
            wrappers
        );
        assert_eq!(wrappers[0].symbol_name.as_deref(), Some("fetch_user_score"));
    }

    #[test]
    fn test_ast_complexity_and_ast_grep_swallowed_error_detection() {
        // 2-space indented TS with 5 nested control-flow levels (old indent/4 heuristic missed this!)
        // plus multi-line complex boolean condition and empty catch block; string literal with && must NOT trigger.
        let ts_code = r#"
export function evaluate(a: boolean, b: boolean, c: boolean, d: boolean, e: boolean) {
  const msg = "a && b && c && d && e";
  if (a) {
    for (const x of [1, 2]) {
      while (b) {
        if (c) {
          if (d) {
            return msg;
          }
        }
      }
    }
  }
  if (
    a &&
    b &&
    c &&
    d &&
    e
  ) {
    try {
      doWork();
    } catch (err) {}
  }
}
"#;
        let smells = AstSmellDetector::scan_code(Path::new("src/eval.ts"), ts_code, &[], None);
        assert!(
            smells
                .iter()
                .any(|s| s.category == SmellCategory::DeepNesting),
            "True AST control-flow depth must catch 2-space 5-level nesting; got: {:?}",
            smells
        );
        let bool_smells: Vec<_> = smells
            .iter()
            .filter(|s| s.category == SmellCategory::ComplexBoolean)
            .collect();
        assert_eq!(
            bool_smells.len(),
            1,
            "Must detect multi-line boolean condition once and ignore string literal; got: {:?}",
            bool_smells
        );
        assert!(
            smells
                .iter()
                .any(|s| s.category == SmellCategory::SwallowedError),
            "ast-grep structural rule must detect empty `catch (err) {{}}`; got: {:?}",
            smells
        );
    }

    #[test]
    fn test_minitest88_ts_data_interfaces_not_flagged_as_speculative_abstraction() {
        let ts_code = r#"
interface SectionProps {
  id: string;
  title: string;
  items: (string | number)[];
}

interface DagNode {
  id: string;
  x: number;
  y: number;
}

interface PaymentGateway {
  charge(amount: number): Promise<void>;
}

export function render(p: SectionProps, n: DagNode) {
  return p.title + n.id;
}
"#;
        let tmp = tempfile::tempdir().expect("tempdir");
        let file_path = tmp.path().join("src/Section.tsx");
        std::fs::create_dir_all(file_path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&file_path, ts_code).expect("write tsx");

        let mut cg = crate::context::graph::CodeGraph::new();
        cg.build_graph(tmp.path()).expect("build graph");
        let symbols = vec![
            crate::context::ast::repomap::SymbolDef {
                name: "SectionProps".to_string(),
                kind: "interface".to_string(),
                signature: "interface SectionProps".to_string(),
                line_number: 2,
                end_line: 6,
                doc_comment: None,
            },
            crate::context::ast::repomap::SymbolDef {
                name: "DagNode".to_string(),
                kind: "interface".to_string(),
                signature: "interface DagNode".to_string(),
                line_number: 8,
                end_line: 12,
                doc_comment: None,
            },
            crate::context::ast::repomap::SymbolDef {
                name: "PaymentGateway".to_string(),
                kind: "interface".to_string(),
                signature: "interface PaymentGateway".to_string(),
                line_number: 14,
                end_line: 16,
                doc_comment: None,
            },
        ];

        let smells = AstSmellDetector::scan_code(&file_path, ts_code, &symbols, Some(&cg));
        let spec_abs: Vec<_> = smells
            .iter()
            .filter(|s| s.category == SmellCategory::SpeculativeAbstraction)
            .filter_map(|s| s.symbol_name.as_deref())
            .collect();
        assert!(
            !spec_abs.contains(&"SectionProps") && !spec_abs.contains(&"DagNode"),
            "Pure TypeScript data/props interfaces must NOT be flagged as SpeculativeAbstraction: {:?}",
            spec_abs
        );
        assert!(
            spec_abs.contains(&"PaymentGateway"),
            "Behavioral TS interface with <=1 ref should still be detected: {:?}",
            spec_abs
        );
    }

    #[test]
    fn test_rust_idiom_smells_detect_deny_warnings_borrowed_owned_and_undoc_unsafe() {
        let rs_code = r#"#![deny(warnings)]

pub fn process(name: &String, items: &Vec<u8>) -> usize {
    let raw = unsafe { items.len() };
    // SAFETY: pointer invariant documented immediately above
    let ok = unsafe { name.len() };
    raw + ok
}

#[cfg(test)]
mod tests {
    fn helper(s: &String) {
        let _ = unsafe { s.len() };
    }
}
"#;
        let path = Path::new("src/processor.rs");
        let smells = AstSmellDetector::scan_code(path, rs_code, &[], None);
        let rust_smells: Vec<_> = smells
            .iter()
            .filter(|s| s.category == SmellCategory::RustIdiom)
            .collect();
        assert_eq!(
            rust_smells.len(),
            3,
            "Expected exactly 3 production RustIdiom smells (ignoring #[cfg(test)] and SAFETY-documented unsafe), got: {:?}",
            rust_smells
        );
        assert!(rust_smells
            .iter()
            .any(|s| s.message.contains("#![deny(warnings)]")));
        assert!(rust_smells.iter().any(|s| s.message.contains("&String")));
        assert!(rust_smells.iter().any(|s| s.message.contains("// SAFETY:")));
    }
}
