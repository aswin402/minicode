use crate::agent::provider::ToolSchema;
use crate::error::Result;
use crate::session::backup::BackupManager;
use crate::tools::fs;
use crate::tools::param;
use serde_json::json;
use std::path::Path;

pub fn get_schemas() -> Vec<ToolSchema> {
    vec![
        ToolSchema {
            name: "read_file".to_string(),
            description: "Read the contents of a file in the workspace within an optional 1-indexed line range. Output format is 'line | code'. For files exceeding 250 lines without specified bounds, the first 200 lines + AST symbol outline are returned. Pass optional `query` for AST-segmented BM25 bulk-reader mode to extract only the highest-relevance functions/sections with exact line spans.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Relative path to the file within the workspace"
                    },
                    "start_line": {
                        "type": "integer",
                        "description": "Optional 1-indexed starting line number"
                    },
                    "end_line": {
                        "type": "integer",
                        "description": "Optional 1-indexed ending line number (inclusive)"
                    },
                    "hashline": {
                        "type": "boolean",
                        "description": "Optional: when true, prefixes each line with a 2-character content hash (`11#VK| code`) for hash-verified range edits in `patch_file`."
                    },
                    "query": {
                        "type": "string",
                        "description": "Optional natural-language or symbol query for bulk-reader mode: extracts only the highest-relevance Tree-sitter AST blocks/sections via BM25 with exact line numbers."
                    }
                },
                "required": ["path"]
            }),
        },
        ToolSchema {
            name: "batch_read".to_string(),
            description: "Read multiple workspace files in parallel in a single tool call. Pass optional `query` for multi-file bulk-reader mode to rank Tree-sitter AST blocks across all requested files via global BM25 and return only the highest-relevance spans.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "paths": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Array of relative file paths within the workspace to read in parallel (up to 20 files)"
                    },
                    "max_lines": {
                        "type": "integer",
                        "description": "Optional maximum lines to return per file (default: 200)"
                    },
                    "query": {
                        "type": "string",
                        "description": "Optional natural-language or symbol query for multi-file bulk-reader mode: returns only the top BM25-ranked AST blocks across all files."
                    }
                },
                "required": ["paths"]
            }),
        },
        ToolSchema {
            name: "look_at".to_string(),
            description: "Inspect a file's structure, imports, exports, and Tree-sitter AST symbol outline (or a Markdown file/directory's vectorless PageIndex heading tree) with exact 1-indexed line spans without loading entire files into context. Pass `section` (e.g. 'Heading' or 'doc#Heading') to drill directly into a Markdown section verbatim.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Relative path to the file (or Markdown/wiki directory) within the workspace"
                    },
                    "extract": {
                        "type": "string",
                        "enum": ["all", "structure", "imports", "exports"],
                        "description": "Optional focus filter: 'all' (default), 'structure' (AST symbols/headings), 'imports', or 'exports'"
                    },
                    "section": {
                        "type": "string",
                        "description": "Optional Markdown PageIndex drilldown query (e.g. 'Stage 1' or 'architecture#CodeGraph') to extract that exact section's lines"
                    }
                },
                "required": ["path"]
            }),
        },
        ToolSchema {
            name: "patch_file".to_string(),
            description: "Apply precise code edits to an existing file. Modes: (1) search-and-replace (`path`, `search_block`, `updated_code`, or `updates` array for 2+ hunks), (2) compact unified diff (`path` + `unified_diff` with `@@ ... @@` hunks — lowest output tokens for multi-hunk edits), or (3) content-addressed Hashline range (`start_line`, `end_line`, optional `start_hash`/`end_hash`, and `updated_code`).".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Relative path to the file to modify"
                    },
                    "search_block": {
                        "type": "string",
                        "description": "Exact existing lines currently in the file to locate and replace (for single-hunk edits)"
                    },
                    "updated_code": {
                        "type": "string",
                        "description": "New modified lines to substitute in place of search_block or Hashline range (MUST differ from search_block)"
                    },
                    "unified_diff": {
                        "type": "string",
                        "description": "Optional standard unified diff (`@@ -old,len +new,len @@` hunks with ' ', '-', '+' lines) applied atomically with 3-tier context relocation — preferred for multi-hunk edits to avoid repeating context lines twice"
                    },
                    "start_line": {
                        "type": "integer",
                        "description": "Optional 1-indexed start line for Hashline range replacement (use with end_line and updated_code)"
                    },
                    "end_line": {
                        "type": "integer",
                        "description": "Optional 1-indexed inclusive end line for Hashline range replacement"
                    },
                    "start_hash": {
                        "type": "string",
                        "description": "Optional 2-character Hashline tag (e.g. 'VK' from '11#VK|') to verify start_line content before patching"
                    },
                    "end_hash": {
                        "type": "string",
                        "description": "Optional 2-character Hashline tag to verify end_line content before patching"
                    },
                    "updates": {
                        "type": "array",
                        "description": "Optional array of 2+ {old_code, replace_block} hunks to apply atomically to `path` in a single call",
                        "items": {
                            "type": "object",
                            "properties": {
                                "old_code": {
                                    "type": "string",
                                    "description": "Exact existing lines currently in `path` to locate and replace"
                                },
                                "replace_block": {
                                    "type": "string",
                                    "description": "New modified lines to substitute in place of `old_code` (MUST differ from `old_code`)"
                                }
                            },
                            "required": ["old_code", "replace_block"]
                        }
                    }
                },
                "required": ["path"]
            }),
        },
        ToolSchema {
            name: "repair_patch".to_string(),
            description: "Surgical fault repair: Atomically applies a search-and-replace block patch to a file with 5-tier resilient matching, executes an optional pre-flight verification gate (e.g. 'cargo test -j 3' or 'npm test'), and automatically rolls back changes to pristine state if tests or compilation break.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Relative workspace path to target file (e.g. 'src/calc.rs', 'app.py')"
                    },
                    "search_block": {
                        "type": "string",
                        "description": "The exact unique code block in the file to replace (include surrounding context if needed)"
                    },
                    "updated_code": {
                        "type": "string",
                        "description": "The replacement code block (MUST differ from search_block)"
                    },
                    "verification_cmd": {
                        "type": "string",
                        "description": "Optional test or build command to run before finalizing patch (e.g. 'cargo test -j 3 --test foo', 'npm test'). If omitted, runs scoped compiler check."
                    }
                },
                "required": ["path", "search_block", "updated_code"]
            }),
        },
        ToolSchema {
            name: "replace_in_files".to_string(),
            description: "Batch refactoring: Trigram-accelerated atomic find-and-replace across workspace files matching a glob pattern (e.g. 'src/components/*.tsx'). Literal-first by default; supports optional `dry_run` diff preview, `word_boundary` whole-identifier matching, and opt-in `regex_mode` with `$1`/`$name` captures. For single-file edits, always use patch_file.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "glob": {
                        "type": "string",
                        "description": "File pattern to match (e.g. 'src/components/sections/*.tsx', '**/*.ts', 'src/**/*.rs')"
                    },
                    "search_block": {
                        "type": "string",
                        "description": "The exact literal block or regex pattern (when regex_mode=true) to find in matching files"
                    },
                    "updated_code": {
                        "type": "string",
                        "description": "The replacement code block (supports $1/$name captures when regex_mode=true; MUST differ from search_block)"
                    },
                    "dry_run": {
                        "type": "boolean",
                        "description": "Optional: when true, validates syntax and previews unified diffs without modifying files on disk (default: false)"
                    },
                    "word_boundary": {
                        "type": "boolean",
                        "description": "Optional: when true, only replaces matches bounded by non-identifier characters so partial identifiers are untouched (default: false)"
                    },
                    "regex_mode": {
                        "type": "boolean",
                        "description": "Optional: when true, interprets search_block as a Rust regex and expands $1/${name} captures in updated_code (default: false, literal-first)"
                    }
                },
                "required": ["glob", "search_block", "updated_code"]
            }),
        },
        ToolSchema {
            name: "write_file".to_string(),
            description: "Create a file, append to it, or overwrite it. Use for project-specific code and content. Not for project boilerplate: when starting a new project, scaffold with kit_stack_add first. Existing non-empty files are protected: pass overwrite=true to replace or append=true to add; prefer patch_file for targeted edits. Keep each call under ~200 lines / 8KB; larger payloads get truncated. Split work into modular files, or write a skeleton and then append sections.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Relative path to the file"
                    },
                    "content": {
                        "type": "string",
                        "description": "The text content to write or append"
                    },
                    "overwrite": {
                        "type": "boolean",
                        "description": "If true, explicitly allows replacing the entire contents of an existing file. Required when modifying an existing non-empty file without appending."
                    },
                    "append": {
                        "type": "boolean",
                        "description": "Optional: if true, appends content to the existing file rather than overwriting it (essential for large files generated in sequential section chunks)"
                    }
                },
                "required": ["path", "content"]
            }),
        },
        ToolSchema {
            name: "ast_replace_node".to_string(),
            description: "Surgically replace an entire function, method, struct, class, enum, or interface AST node with pre-disk Tree-sitter syntax validation, scope-aligned indentation, and semantic AST diff generation.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Relative path to the source file (.rs, .py, .ts, .tsx, .js, .jsx)"
                    },
                    "symbol": {
                        "type": "string",
                        "description": "Exact symbol or node name to replace (e.g. 'my_func', 'UserConfig')"
                    },
                    "replacement_code": {
                        "type": "string",
                        "description": "The complete replacement code for this AST node"
                    },
                    "kind": {
                        "type": "string",
                        "description": "Optional node kind filter (e.g. 'function_item', 'struct_item', 'impl_item', 'class_definition')"
                    }
                },
                "required": ["path", "symbol", "replacement_code"]
            }),
        },
        ToolSchema {
            name: "begin_transaction".to_string(),
            description: "Begin an atomic workspace transaction with pre-mutation Write-Ahead Logging (WAL). All subsequent file mutations across the workspace are journaled for atomic commit or rollback.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "description": {
                        "type": "string",
                        "description": "Descriptive goal or reason for the transaction (e.g. 'Refactor error types and update call sites')"
                    }
                },
                "required": ["description"]
            }),
        },
        ToolSchema {
            name: "commit_transaction".to_string(),
            description: "Commit an active workspace transaction, sealing the Write-Ahead Log journal and finalizing all file modifications across the workspace.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tx_id": {
                        "type": "string",
                        "description": "Optional transaction ID to commit (defaults to current active transaction)"
                    }
                }
            }),
        },
        ToolSchema {
            name: "rollback_transaction".to_string(),
            description: "Atomically roll back all file modifications, creations, and deletions performed in an active workspace transaction, restoring the workspace to its pre-transaction baseline.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tx_id": {
                        "type": "string",
                        "description": "Optional transaction ID to rollback (defaults to current active transaction)"
                    },
                    "reason": {
                        "type": "string",
                        "description": "Optional explanation of why the transaction was rolled back (e.g. 'Compiler verification failed on Gate 1')"
                    }
                }
            }),
        },
        ToolSchema {
            name: "get_transaction_status".to_string(),
            description: "Inspect the status of the current active workspace transaction or a historical transaction, detailing all affected files, hashes, and durations.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tx_id": {
                        "type": "string",
                        "description": "Optional transaction ID to query (defaults to current active transaction)"
                    }
                }
            }),
        },
    ]
}

fn prepare_file_mutation(
    workspace_root: &Path,
    path: &str,
    backup_manager: Option<&BackupManager>,
    turn_id: usize,
    tool_name: &str,
) -> Result<std::path::PathBuf> {
    if let Err(guard_msg) =
        crate::agent::minipower::MiniPowerEngine::check_write_guard(workspace_root, path)
    {
        return Err(crate::tools::ToolError::ExecutionFailed(format!(
            "{}: {}",
            tool_name, guard_msg
        ))
        .into());
    }

    let validated_path =
        crate::sandbox::path::validate_path_in_workspace(workspace_root, Path::new(path))?;

    if let Some(mgr) = backup_manager {
        if let Err(e) = mgr.create_checkpoint(workspace_root, &validated_path, turn_id) {
            tracing::warn!(
                path = %validated_path.display(),
                tool = tool_name,
                error = %e,
                "Failed to create safety checkpoint before file mutation"
            );
        }
    }

    if let Err(e) = crate::session::transaction::TransactionManager::record_mutation_pre(
        workspace_root,
        &validated_path,
    ) {
        tracing::warn!(
            path = %validated_path.display(),
            tool = tool_name,
            error = %e,
            "Failed to record transaction pre-mutation hook"
        );
    }

    Ok(validated_path)
}

fn finish_file_mutation(workspace_root: &Path, validated_path: &Path) {
    let _ = crate::session::transaction::TransactionManager::record_mutation_post(
        workspace_root,
        validated_path,
    );
}

fn finalize_file_mutation_with_hygiene(
    workspace_root: &Path,
    validated_path: &Path,
    relative_path: &str,
    added_content: &str,
    out: &mut String,
) {
    finish_file_mutation(workspace_root, validated_path);
    if let Some(warning) = detect_code_elision_or_slop(relative_path, added_content) {
        out.push_str(&warning);
    }
    if let Some(violation) =
        check_workspace_constraints(workspace_root, relative_path, added_content)
    {
        out.push_str(&violation);
    }
    if let Some(taste_notice) =
        crate::blocks::taste::format_post_write_taste_notice(relative_path, added_content)
    {
        out.push_str(&taste_notice);
    }
    if let Some(font_notice) =
        crate::blocks::taste::check_unimported_fontsource_packages(workspace_root, relative_path)
    {
        out.push_str(&font_notice);
    }
    crate::context::governance::dox::DoxEngine::on_file_mutated(workspace_root, relative_path);
    if relative_path.ends_with(".css")
        && (added_content.contains("--color-accent")
            || added_content.contains("--color-primary")
            || added_content.contains("--primary")
            || added_content.contains("--signal"))
    {
        crate::tools::minikit::sync::MiniKitSyncEngine::sync_decisions_into_core_docs(
            workspace_root,
        );
    }
    if let Some(subdir_rules) =
        crate::context::governance::dox::DoxEngine::inject_unseen_subdirectory_rules(
            workspace_root,
            relative_path,
        )
    {
        out.push_str(&subdir_rules);
    }
}

/// Scans newly written or patched source code for lazy AI comment elision placeholders
/// (e.g. `// ... rest of code ...`, `// ... existing code ...`, `/* ... existing ... */`)
/// so the agent immediately restores complete code before concluding the turn.
pub(crate) fn detect_code_elision_or_slop(path: &str, added_content: &str) -> Option<String> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "c" | "cpp" | "java" | "svelte" | "vue"
    ) {
        return None;
    }

    let mut flagged = Vec::new();
    for (idx, line) in added_content.lines().enumerate() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let is_comment =
            trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('#');
        if !is_comment {
            continue;
        }
        let is_elision = lower.contains("... rest of")
            || lower.contains("... existing")
            || lower.contains("...remaining")
            || lower.contains("... remaining")
            || lower.contains("... keep existing")
            || lower.contains("... unchanged")
            || lower.contains("rest of code")
            || lower.contains("existing code here")
            || lower.contains("implementation goes here");
        if is_elision {
            flagged.push(format!("L{}: `{}`", idx + 1, trimmed));
            if flagged.len() >= 3 {
                break;
            }
        }
    }

    if flagged.is_empty() {
        None
    } else {
        Some(format!(
            "\n\n⚠️ [Code Hygiene Warning — Elision & Slop Guard]: Detected lazy placeholder/elision comment(s) in `{}` ({}). Never leave `// ... rest of code ...` elisions in source files — patch them with the complete implementation immediately.",
            path,
            flagged.join(", ")
        ))
    }
}

/// Post-write constraint reviewer inspired by `micode`'s Mindmodel Constraint Reviewer.
/// Checks newly written/patched code against deterministic repository rules and `.minicode/RULES.md`
/// forbidden patterns, returning at most 2 actionable `<constraint-violations>` warnings.
pub(crate) fn check_workspace_constraints(
    workspace_root: &Path,
    path: &str,
    added_content: &str,
) -> Option<String> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "c" | "cpp" | "java" | "svelte" | "vue"
    ) {
        return None;
    }

    let mut violations: Vec<String> = Vec::new();
    let max_violations = 2;

    // 1. Check for genuine Git 3-way merge conflict markers at column 0
    // (avoids false positives on decorative comment banners like `/* ============ */`).
    let is_conflict_marker = |line: &str| {
        (line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>"))
            && matches!(line.as_bytes().get(7), None | Some(b' ' | b'\t'))
    };
    for (idx, line) in added_content.lines().enumerate() {
        let raw = line.trim_end_matches('\r');
        if is_conflict_marker(raw) {
            violations.push(format!(
                "- [Rule: No unresolved merge conflict markers] Found `{}` at L{}",
                raw.chars().take(15).collect::<String>(),
                idx + 1
            ));
            break;
        }
    }

    // Load workspace rules from .minicode/minicode.md (or legacy .minicode/RULES.md / AGENTS.md)
    let rules_text = std::fs::read_to_string(workspace_root.join(crate::constants::RULES_MD_FILE))
        .or_else(|_| {
            std::fs::read_to_string(workspace_root.join(crate::constants::LEGACY_RULES_MD_FILE))
        })
        .or_else(|_| std::fs::read_to_string(workspace_root.join(crate::constants::AGENTS_MD_FILE)))
        .unwrap_or_default();
    let rules_lower = rules_text.to_ascii_lowercase();

    // 2. Rust library hygiene checks when workspace rules forbid .unwrap() or println!
    let norm_path = path.trim_start_matches("./").replace('\\', "/");
    let is_rust_lib_file = ext == "rs"
        && norm_path.starts_with("src/")
        && norm_path != "src/main.rs"
        && !norm_path.starts_with("src/bin/")
        && !norm_path.contains("/tests/");

    if is_rust_lib_file && violations.len() < max_violations {
        let forbids_unwrap = rules_lower.contains("never use `.unwrap()`")
            || rules_lower.contains("never use .unwrap()");
        let forbids_println = rules_lower.contains("never use `println!`")
            || rules_lower.contains("never use println!");

        let mut in_test_module = false;
        for (idx, line) in added_content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("mod tests") {
                in_test_module = true;
            }
            if in_test_module
                || trimmed.starts_with("//")
                || trimmed.starts_with("/*")
                || trimmed.starts_with('*')
            {
                continue;
            }

            if forbids_unwrap
                && violations.len() < max_violations
                && trimmed.contains(".unwrap()")
                && !trimmed.contains("// allow")
            {
                violations.push(format!(
                    "- [Rule: Never use `.unwrap()` in non-test library code] Found at L{}: `{}`",
                    idx + 1,
                    trimmed.chars().take(80).collect::<String>()
                ));
            }
            if forbids_println
                && violations.len() < max_violations
                && (trimmed.contains("println!(") || trimmed.contains("eprintln!("))
                && !trimmed.contains("macro_rules!")
            {
                violations.push(format!(
                    "- [Rule: Never use `println!`/`eprintln!` in library code (use `tracing`)] Found at L{}: `{}`",
                    idx + 1,
                    trimmed.chars().take(80).collect::<String>()
                ));
            }
        }
    }

    // 3. Explicit Forbidden backticked literals in .minicode/RULES.md
    if !rules_text.is_empty() && violations.len() < max_violations {
        for rule_line in rules_text.lines() {
            if violations.len() >= max_violations {
                break;
            }
            let rl_trim = rule_line.trim();
            let rl_lower = rl_trim.to_ascii_lowercase();
            if !(rl_lower.starts_with("- forbidden:")
                || rl_lower.starts_with("forbidden:")
                || rl_lower.starts_with("- never use "))
            {
                continue;
            }
            // Extract backticked token
            let mut rest = rl_trim;
            while let Some(start) = rest.find('`') {
                let after = &rest[start + 1..];
                if let Some(end) = after.find('`') {
                    let token = &after[..end];
                    if token.len() >= 4
                        && token != ".unwrap()"
                        && token != "println!"
                        && token != "eprintln!"
                    {
                        let token_upper = token.to_ascii_uppercase();
                        let check_comments = token_upper.contains("TODO")
                            || token_upper.contains("FIXME")
                            || token_upper.contains("HACK");
                        for (idx, code_line) in added_content.lines().enumerate() {
                            let ct = code_line.trim();
                            if !check_comments
                                && (ct.starts_with("//")
                                    || ct.starts_with('#')
                                    || ct.starts_with("/*"))
                            {
                                continue;
                            }
                            if ct.contains(token) {
                                violations.push(format!(
                                    "- [Workspace Rule: {}] Found `{}` at L{}",
                                    rl_trim.trim_start_matches('-').trim(),
                                    token,
                                    idx + 1
                                ));
                                break;
                            }
                        }
                    }
                    rest = &after[end + 1..];
                } else {
                    break;
                }
            }
        }
    }

    if violations.is_empty() {
        None
    } else {
        Some(format!(
            "\n\n<constraint-violations file=\"{}\">\n{}\n</constraint-violations>\nPlease fix these workspace rule violations in your next step.",
            path,
            violations.join("\n")
        ))
    }
}

pub async fn dispatch(
    tool_name: &str,
    args: &serde_json::Value,
    workspace_root: &Path,
    backup_manager: Option<&BackupManager>,
    turn_id: usize,
) -> Option<Result<String>> {
    match tool_name {
        "read_file" => Some((|| {
            let path = param::require_path(args, "read_file")?;
            let start_line = param::get_usize(args, "start_line");
            let end_line = param::get_usize(args, "end_line");
            let hashline = param::opt_bool(args, "hashline", false);
            let query = param::opt_str(args, "query");
            if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
                fs::read_file_with_query(workspace_root, path, q, hashline, None)
            } else {
                fs::read_file_with_options(workspace_root, path, start_line, end_line, hashline)
            }
        })()),
        "batch_read" => Some((|| {
            let paths_val = args
                .get("paths")
                .and_then(|v| v.as_array())
                .ok_or_else(|| {
                    crate::error::ToolError::invalid_args(
                        "batch_read",
                        "Missing required 'paths' array of file paths",
                    )
                })?;
            let paths: Vec<String> = paths_val
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect();
            let max_lines = param::get_usize(args, "max_lines");
            let query = param::opt_str(args, "query");
            if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
                fs::batch_read_with_query(workspace_root, &paths, q, max_lines)
            } else {
                fs::batch_read(workspace_root, &paths, max_lines)
            }
        })()),
        "look_at" => Some((|| {
            let path = param::require_path(args, "look_at")?;
            let extract = param::opt_str(args, "extract");
            let section = param::opt_str(args, "section");
            fs::look_at_with_options(workspace_root, path, extract, section)
        })()),
        "write_file" => Some(
            async {
                let path = param::require_path(args, "write_file")?;
                let content = param::require_str(args, "content", "write_file")?;
                let _file_lock =
                    crate::tools::concurrency::acquire_file_mutation_lock(workspace_root, path)
                        .await;
                let validated_path = prepare_file_mutation(
                    workspace_root,
                    path,
                    backup_manager,
                    turn_id,
                    "write_file",
                )?;

                let append = param::opt_bool(args, "append", false);
                let overwrite = param::opt_bool(args, "overwrite", false);
                let root_buf = workspace_root.to_path_buf();
                let path_str = path.to_string();
                let content_str = content.to_string();
                let res = tokio::task::spawn_blocking(move || {
                    fs::write_file_with_options(
                        &root_buf,
                        &path_str,
                        &content_str,
                        append,
                        overwrite,
                    )
                })
                .await
                .map_err(|e| crate::error::ToolError::invalid_args("write_file", e.to_string()))?;

                let mut res = res;
                if let Ok(ref mut out) = res {
                    finalize_file_mutation_with_hygiene(
                        workspace_root,
                        &validated_path,
                        path,
                        content,
                        out,
                    );
                }
                res
            }
            .await,
        ),
        "patch_file" => Some(
            async {
                let path = param::require_path(args, "patch_file")?;
                // 0. Native O(diff) Unified Diff mode (`unified_diff` or `diff`)
                if let Some(unified_diff) =
                    param::opt_str(args, "unified_diff").or_else(|| param::opt_str(args, "diff"))
                {
                    let _file_lock =
                        crate::tools::concurrency::acquire_file_mutation_lock(workspace_root, path)
                            .await;
                    let validated_path = prepare_file_mutation(
                        workspace_root,
                        path,
                        backup_manager,
                        turn_id,
                        "patch_file",
                    )?;
                    let root_buf = workspace_root.to_path_buf();
                    let path_str = path.to_string();
                    let diff_owned = unified_diff.to_string();
                    let added_only: String = unified_diff
                        .lines()
                        .filter_map(|l| {
                            if l.starts_with("+++") {
                                None
                            } else {
                                l.strip_prefix('+')
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    let mut res = tokio::task::spawn_blocking(move || -> Result<String> {
                        fs::patch_file_unified_diff(&root_buf, &path_str, &diff_owned)
                    })
                    .await
                    .map_err(|e| {
                        crate::error::ToolError::invalid_args("patch_file", e.to_string())
                    })?;
                    if let Ok(ref mut out) = res {
                        finalize_file_mutation_with_hygiene(
                            workspace_root,
                            &validated_path,
                            path,
                            &added_only,
                            out,
                        );
                    }
                    return res;
                }

                let mut hunks: Vec<(String, String)> = Vec::new();
                if let Some(edits_arr) = args
                    .get("updates")
                    .or_else(|| args.get("edits"))
                    .or_else(|| args.get("hunks"))
                    .and_then(|v| v.as_array())
                {
                    if let (Ok(s), Ok(r)) = (
                        param::require_search_block(args, "patch_file"),
                        param::require_replace_block(args, "patch_file"),
                    ) {
                        hunks.push((s.to_string(), r.to_string()));
                    }
                    for item in edits_arr {
                        let s = param::require_search_block(item, "patch_file")?;
                        let r = param::require_replace_block(item, "patch_file")?;
                        hunks.push((s.to_string(), r.to_string()));
                    }
                }
                if hunks.is_empty() {
                    if let (Some(start_line), Some(end_line)) = (
                        param::get_usize(args, "start_line"),
                        param::get_usize(args, "end_line"),
                    ) {
                        let replace_block = param::require_replace_block(args, "patch_file")?;
                        let start_hash = param::opt_str(args, "start_hash");
                        let end_hash = param::opt_str(args, "end_hash");
                        let _file_lock = crate::tools::concurrency::acquire_file_mutation_lock(
                            workspace_root,
                            path,
                        )
                        .await;
                        let validated_path = prepare_file_mutation(
                            workspace_root,
                            path,
                            backup_manager,
                            turn_id,
                            "patch_file",
                        )?;
                        let mut res = crate::tools::hashline::patch_file_by_hashline_range(
                            workspace_root,
                            path,
                            start_line,
                            end_line,
                            start_hash,
                            end_hash,
                            replace_block,
                        );
                        if let Ok(ref mut out) = res {
                            finalize_file_mutation_with_hygiene(
                                workspace_root,
                                &validated_path,
                                path,
                                replace_block,
                                out,
                            );
                        }
                        return res;
                    }
                    let s = param::require_search_block(args, "patch_file")?;
                    let r = param::require_replace_block(args, "patch_file")?;
                    hunks.push((s.to_string(), r.to_string()));
                }

                let _file_lock =
                    crate::tools::concurrency::acquire_file_mutation_lock(workspace_root, path)
                        .await;

                if hunks.len() == 1 && hunks[0].0 == hunks[0].1 {
                    crate::sandbox::path::validate_path_in_workspace(
                        workspace_root,
                        Path::new(path),
                    )?;
                    return fs::patch_file(workspace_root, path, &hunks[0].0, &hunks[0].1);
                }

                let validated_path = prepare_file_mutation(
                    workspace_root,
                    path,
                    backup_manager,
                    turn_id,
                    "patch_file",
                )?;

                let root_buf = workspace_root.to_path_buf();
                let path_str = path.to_string();
                let combined_replace: String = hunks
                    .iter()
                    .map(|(_, r)| r.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let res = tokio::task::spawn_blocking(move || -> Result<String> {
                    fs::patch_file_hunks(&root_buf, &path_str, &hunks)
                })
                .await
                .map_err(|e| crate::error::ToolError::invalid_args("patch_file", e.to_string()))?;

                let mut res = res;
                if let Ok(ref mut out) = res {
                    finalize_file_mutation_with_hygiene(
                        workspace_root,
                        &validated_path,
                        path,
                        &combined_replace,
                        out,
                    );
                }
                res
            }
            .await,
        ),
        "replace_in_files" => Some(
            async {
                let glob_pattern = param::require_str_with_aliases(
                    args,
                    &["glob", "pattern", "glob_pattern", "path"],
                    "replace_in_files",
                )?;
                let search = param::require_search_block(args, "replace_in_files")?;
                let replace = param::require_replace_block(args, "replace_in_files")?;
                let options = fs::ReplaceInFilesOptions {
                    dry_run: param::opt_bool(args, "dry_run", false),
                    word_boundary: param::opt_bool(args, "word_boundary", false),
                    regex_mode: param::opt_bool(args, "regex_mode", false),
                };
                let root_buf = workspace_root.to_path_buf();
                let glob_str = glob_pattern.to_string();
                let search_str = search.to_string();
                let replace_str = replace.to_string();
                let has_backup = backup_manager.is_some();
                tokio::task::spawn_blocking(move || {
                    let local_bm = has_backup.then(|| BackupManager::new(&root_buf));
                    fs::replace_in_files_with_options(
                        &root_buf,
                        &glob_str,
                        &search_str,
                        &replace_str,
                        options,
                        local_bm.as_ref(),
                        turn_id,
                    )
                })
                .await
                .map_err(|e| {
                    crate::error::ToolError::invalid_args("replace_in_files", e.to_string())
                })?
            }
            .await,
        ),
        "repair_patch" => Some(
            async {
                let path = param::require_path(args, "repair_patch")?;
                let search = param::require_search_block(args, "repair_patch")?;
                let replace = param::require_replace_block(args, "repair_patch")?;
                let verification_cmd =
                    param::opt_command(args).or_else(|| param::opt_str(args, "verification_cmd"));
                let _file_lock =
                    crate::tools::concurrency::acquire_file_mutation_lock(workspace_root, path)
                        .await;

                let validated_path = prepare_file_mutation(
                    workspace_root,
                    path,
                    backup_manager,
                    turn_id,
                    "repair_patch",
                )?;

                let result = crate::tools::repair::SurgicalRepairEngine::execute_surgical_repair(
                    workspace_root,
                    path,
                    search,
                    replace,
                    verification_cmd,
                )
                .await?;

                if result.success {
                    finish_file_mutation(workspace_root, &validated_path);
                    Ok(result.format_markdown())
                } else {
                    Err(crate::error::ToolError::PatchFailed {
                        path: path.to_string(),
                        reason: format!(
                            "Verification failed; changes automatically rolled back.\n\n{}",
                            result.format_markdown()
                        ),
                    }
                    .into())
                }
            }
            .await,
        ),
        "ast_replace_node" => Some(
            async {
                let path = param::require_path(args, "ast_replace_node")?;
                let symbol = param::require_str_with_aliases(
                    args,
                    &["symbol", "symbol_name", "name", "target_symbol"],
                    "ast_replace_node",
                )?;
                let replacement = param::require_str(args, "replacement_code", "ast_replace_node")?;
                let kind = param::opt_str(args, "kind");
                let _file_lock =
                    crate::tools::concurrency::acquire_file_mutation_lock(workspace_root, path)
                        .await;

                let validated_path = prepare_file_mutation(
                    workspace_root,
                    path,
                    backup_manager,
                    turn_id,
                    "ast_replace_node",
                )?;

                let root_buf = workspace_root.to_path_buf();
                let path_str = path.to_string();
                let symbol_str = symbol.to_string();
                let replacement_str = replacement.to_string();
                let kind_opt = kind.map(|s| s.to_string());
                let result = tokio::task::spawn_blocking(move || {
                    crate::context::ast_transform::AstTransformer::replace_node(
                        &root_buf,
                        &path_str,
                        &symbol_str,
                        &replacement_str,
                        kind_opt.as_deref(),
                    )
                })
                .await
                .map_err(|e| {
                    crate::error::ToolError::invalid_args("ast_replace_node", e.to_string())
                })??;
                let mut out = result.format_receipt();
                crate::context::search::index_bus::WorkspaceIndexBus::record_file_mutation(
                    workspace_root,
                    path,
                    crate::context::search::index_bus::FileMutationOp::Modify,
                );
                if let Ok(full_updated) = std::fs::read_to_string(&validated_path) {
                    let diag_block =
                        crate::tools::compiler::ScopedCompiler::run_post_edit_diagnostics(
                            workspace_root,
                            path,
                            &full_updated,
                        );
                    if !diag_block.is_empty() {
                        out.push_str(&diag_block);
                    }
                }
                finalize_file_mutation_with_hygiene(
                    workspace_root,
                    &validated_path,
                    path,
                    replacement,
                    &mut out,
                );
                Ok(out)
            }
            .await,
        ),
        "begin_transaction" => Some((|| {
            let desc = param::require_str(args, "description", "begin_transaction")?;
            if let Ok(Some(active)) =
                crate::session::transaction::TransactionManager::get_active(workspace_root)
            {
                return Ok(format!(
                    "✔ Active workspace transaction '{}' already protecting workspace: {}\nAll subsequent file modifications are journaled in the WAL.",
                    active.tx_id, active.description
                ));
            }
            let manifest =
                crate::session::transaction::TransactionManager::begin(workspace_root, desc)?;
            Ok(format!(
                "✔ Began atomic workspace transaction '{}' for: {}\nAll subsequent file modifications will be journaled in the WAL and can be atomically rolled back.",
                manifest.tx_id, manifest.description
            ))
        })()),
        "commit_transaction" => Some((|| {
            let tx_id = param::opt_str(args, "tx_id");
            let receipt =
                crate::session::transaction::TransactionManager::commit(workspace_root, tx_id)?;
            Ok(receipt.format_receipt())
        })()),
        "rollback_transaction" => Some((|| {
            let tx_id = param::opt_str(args, "tx_id");
            let reason = param::opt_str(args, "reason");
            let receipt = crate::session::transaction::TransactionManager::rollback(
                workspace_root,
                tx_id,
                reason,
            )?;
            crate::context::search::index_bus::WorkspaceIndexBus::invalidate_all();
            Ok(receipt.format_receipt())
        })()),
        "get_transaction_status" => {
            Some((|| {
                let tx_id = param::opt_str(args, "tx_id");
                match crate::session::transaction::TransactionManager::status(workspace_root, tx_id)? {
                Some(receipt) => Ok(receipt.format_receipt()),
                None => Ok("No active workspace transaction. Workspace is in direct modification mode.".to_string()),
            }
            })())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_workspace_constraints_detects_violations() {
        let temp_dir =
            std::env::temp_dir().join(format!("minicode_constraint_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(temp_dir.join(".minicode")).unwrap();
        std::fs::write(
            temp_dir.join(".minicode/RULES.md"),
            "# Workspace Rules\n- Never use `.unwrap()` in non-test code.\n- Never use `println!` in library code.\n- Forbidden: `std::mem::transmute`\n",
        )
        .unwrap();

        let bad_lib_code = "pub fn compute(x: Option<i32>) -> i32 {\n    println!(\"debug\");\n    x.unwrap()\n}\n";
        let warning = check_workspace_constraints(&temp_dir, "src/lib_mod.rs", bad_lib_code);
        assert!(warning.is_some());
        let w = warning.unwrap();
        assert!(w.contains("<constraint-violations file=\"src/lib_mod.rs\">"));
        assert!(w.contains("Never use `.unwrap()`"));
        assert!(w.contains("Never use `println!`"));

        // Inside #[cfg(test)] block, .unwrap() is allowed
        let test_code = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn it_works() {\n        let x = Some(1).unwrap();\n        assert_eq!(x, 1);\n    }\n}\n";
        assert!(check_workspace_constraints(&temp_dir, "src/lib_mod.rs", test_code).is_none());

        // Comment banners with `=====` must NEVER false-trigger merge conflict warnings (minitest87)
        let banner_js = "/* ============================================================\n   minicode landing\n   ============================================================ */\nconst ok = true;\n";
        assert!(
            check_workspace_constraints(&temp_dir, "assets/app.js", banner_js).is_none(),
            "Comment divider banners must not be flagged as merge conflict markers"
        );

        // Genuine Git conflict markers at column 0 MUST still be caught
        let real_conflict =
            "const a = 1;\n<<<<<<< HEAD\nconst b = 2;\n=======\nconst b = 3;\n>>>>>>> main\n";
        let conflict_warn = check_workspace_constraints(&temp_dir, "assets/app.js", real_conflict);
        assert!(
            conflict_warn
                .as_deref()
                .is_some_and(|w| w.contains("No unresolved merge conflict markers")),
            "Real Git merge conflict markers must be detected"
        );

        std::fs::remove_dir_all(&temp_dir).ok();
    }
}
