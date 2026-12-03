---
name: "rust-review"
description: "Prioritized Rust code quality, soundness, API, and idiom audit (morganlinton/BeautifulRust): runs fmt/clippy/test first, ranks findings into Must Fix / Should Fix / Consider with explicit rule citations (API Guidelines, Effective Rust, Microsoft Guidelines, Clippy), grouped repeats, minimal diff fixes, and 'What's already good'."
category: "quality"
kind: "workflow"
globs: []
triggers: ["rust-review", "review rust", "audit rust", "rust code review", "critique rust", "check my rust", "rust crate review", "soundness review"]
allowed_tools: ["read_file", "grep_search", "locate_symbol", "git_diff", "exec_cmd", "power_review", "power_verify"]
always_apply: false
---

# Rust Code & Crate Review (`morganlinton/BeautifulRust`)

Audit Rust files, diffs, modules, or crates against `rust-best-practices` standards and emit an actionable, prioritized report (read-only by default unless asked to implement fixes).

## 1. Scope & Baseline Tools
1. **Determine Scope & Role**: Clarify whether reviewing a diff, module, or crate, check `Cargo.toml` edition & MSRV, and classify as **Library** (strict public API rules) or **Application** (simplicity rules).
2. **Run Mechanical Checks First**: When a Rust toolchain is available, run `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -W clippy::pedantic`, and `cargo test` — fold grouped findings into the report instead of pasting raw walls of tool output.

## 2. Priority Audit Checklist (Highest Impact First)
1. **Correctness & Soundness (`Must fix`)**:
   - `unsafe` blocks lacking `// SAFETY:` proofs, unsound safe wrappers, UB `transmute`, or blind `unsafe impl Send/Sync`.
   - Reachable panics (`unwrap()`, `expect()`, unchecked indexing, wrapping `as` casts) on untrusted/runtime input.
   - Broken trait contracts (`Ord` disagreeing with `PartialEq`/`Hash`), `MutexGuard` held across `.await`, or panicking `Drop` impls.
2. **Error Handling (`Must fix` / `Should fix`)**:
   - Opaque public library errors (`()`, `String`, `Box<dyn Error>`, `anyhow::Error` leaked in a library API), dropped error sources (`map_err(|_| ...)`), or panics used for expected failures.
3. **API Design (`Should fix` — strict on libraries)**:
   - `&String`/`&Vec<T>`/`&Box<T>` parameters, public `bool` flags, `&T` cloned internally instead of taking `T`, exposed `Rc`/`Arc`/`RefCell`, missing `Debug`/`Display`/`Default`/`FromStr`, `get_` getter prefixes, or missing `#[non_exhaustive]` on evolving public enums.
4. **Idiom, Docs & Tests (`Consider`)**:
   - Borrow-checker-pacifying `.clone()`, check-then-unwrap, non-deterministic `HashMap` iteration leaking into output/tests, `#![deny(warnings)]` in source, bare `#[allow]` without reason, missing `# Errors`/`# Panics`/`# Safety` doc sections, and constant-mirror tests.

## 3. Required Report Structure
- **Summary**: Scope, Library vs Application assumption, tools run, overall verdict, and #1 priority fix.
- **`## Must fix`**, **`## Should fix`**, **`## Consider`**: Every item cites `file:line`, the exact **Rule** (`C-GOOD-ERR`, `C-GETTER`, `M-PANIC-ON-BUG`, Effective Rust item, or Clippy lint), 1–2 sentence **Problem**, and a minimal **Fix** snippet. Group repeated occurrences into one item.
- **`## What's already good`**: 2–4 concrete strengths worth preserving (mandatory).
- Close by recommending a workspace `[lints]` / `clippy.toml` configuration if missing, naming 2–3 findings it would catch automatically.
