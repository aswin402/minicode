# minicode — Agent Guidelines & Repository Instructions 🧠

> Managed with `minikit` and configured for dual-mode human/AI agent operations.

## Project Summary
- **Name:** `minicode`
- **Runtime:** Rust 2021 Edition (Tokio Multi-threaded Async Runtime)
- **Package Manager / Driver:** `forge` ([0xtlt/forge](https://github.com/0xtlt/forge)) when installed, falling back transparently to `cargo`
- **Primary Domain:** Fast, Minimalist TUI + CLI AI Coding Agent

## Essential Commands
*(Prefer `forge` whenever installed on PATH for zero-LLVM codegen + shared `~/.forge/store`; substitute `cargo` on machines without `forge`.)*
- **Check Compilation (Safe Priority):** `nice -n 19 forge check -j 1` (fallback: `nice -n 19 cargo check -j 1`)
- **Run Development:** `forge run`
- **Run Tests (Safe Priority):** `nice -n 19 forge test -j 1` (or `forge test --fast` for parallel process-per-test runs)
- **Build Release Binary:** `nice -n 19 forge build --release -j 1`
- **Local Install & Update:** `bash localupdate.sh` (auto-uses `forge` when installed; pass `--cargo` to force plain `cargo`, or `--clean` to purge build cache)
- **Lint:** `forge clippy -j 1 -- -D warnings`
- **Format:** `forge fmt --check` (auto-fix: `forge fmt`)

## Architecture & Code Conventions
1. **Entrypoint:** `src/main.rs` dispatches between Interactive Ratatui TUI mode and Headless Machine-Readable NDJSON streaming mode (`--json-stream`).
2. **Error Handling:** Use `thiserror` for internal crate errors (`src/agent/`, `src/context/`, `src/tools/`) and `anyhow::Result` at the application/CLI boundaries. Never use `.unwrap()` or `.expect()` in non-test code.
3. **Logging:** Use `tracing` macros (`tracing::info!`, `tracing::debug!`, etc.) everywhere. Never use `println!` or `eprintln!` in library code — they corrupt the ratatui alternate screen. Logs go to file via `tracing-appender`.
4. **No Monolithic Dashboard Panes:** Maintain an inline streaming timeline in `src/ui/view.rs` instead of rigid multi-window dashboard widgets.
5. **AST Code Graph:** Keep Tree-sitter parsers modular in `src/context/repomap.rs` and graph algorithms in `src/context/graph.rs`.
6. **Pure Rust Networking:** Use `rustls-tls-webpki-roots` with `reqwest` to maintain 100% portability without requiring OS-level `libssl-dev` packages.
7. **Tree-sitter Version Alignment:** ALL tree-sitter crates (core + grammars) MUST use the same ABI version. Mixing versions causes segfaults.
8. **Testing:** Use `#[tokio::test]` for async tests. Place unit tests inline in `src/` modules (`#[cfg(test)] mod tests { ... }`). Integration tests go in `tests/`.
9. **Dependencies:** Ask before adding heavy new dependencies. Prefer pure-Rust crates. The `walkdir` crate is intentionally excluded — use `ignore::WalkBuilder` instead.

## Active Documentation & Specifications
- [Core Philosophy & Vision](file://./minikit_docs/core/coreidea.md)
- [Product Requirements Document (PRD)](file://./minikit_docs/core/prd.md)
- [Clean Architecture & CodeGraph](file://./minikit_docs/core/architecture.md)
- [Technical Invariants & Spec](file://./minikit_docs/core/spec.md)
- [Terminal & UI Design Specification](file://./minikit_docs/core/design.md)
- [Technical Implementation Plan](file://./minikit_docs/core/implementation.md)
- [Task Tracker (todo.md)](file://./minikit_docs/core/todo.md)
- [CLI & Protocol Reference](file://./minikit_docs/core/content.md)
