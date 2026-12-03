---
name: "rust-port"
description: "Tests-first idiomatic porting of C, C++, Python, Go, JavaScript, or TypeScript modules into Rust (morganlinton/BeautifulRust): ports observable behavior rather than line-by-line transliteration, maps errors/nulls/flags/collections idiomatically, proves equivalence via ported tests, and documents PORTING.md."
category: "runtime"
kind: "workflow"
globs: []
triggers: ["rust-port", "port to rust", "rewrite in rust", "translate to rust", "convert to rust", "migrate to rust", "c to rust", "python to rust", "go to rust", "typescript to rust"]
allowed_tools: ["read_file", "write_file", "patch_file", "grep_search", "exec_cmd", "power_perf", "power_verify"]
always_apply: false
---

# Idiomatic Code Porting to Rust (`morganlinton/BeautifulRust`)

**Port the observable behavior, not the source language's structure.** A line-by-line transliteration of C pointers or Python dynamic objects produces unidiomatic Rust that fights the borrow checker. Pair with `rust-best-practices` for target code quality and `rust-anything` when incrementally bridging a live multi-language repo.

## 6-Step Tests-First Porting Workflow
1. **Inventory Observable Behavior Before Writing Rust**:
   - Read source implementation, tests, and callers; list every public function's inputs, outputs, ordering/tie-breaking rules, empty/whitespace/encoding edge cases, integer bounds, and failure modes.
   - Separate *incidental* source artifacts (`malloc`/`free`, out-params, `NULL`, global mutable state, wrapper classes, `isinstance`) that do NOT carry over.
   - Preserve existing bugs/quirks during the port and document them for explicit user sign-off instead of silently altering behavior.
2. **Port the Tests First**:
   - Translate original tests 1:1 into Rust tests (with traceable names) before implementing logic; if no tests exist, write characterization tests locking Step 1's behavior list.
3. **Map Constructs Idiomatically**:
   - **C / C++**: `malloc`/`free` → owned `String`/`Vec`/`Drop`; `NULL` → `Option<T>`; error codes/`errno` → `Result<T, ErrorEnum>`; out-params → return struct/tuple; flag bitmasks → options struct or `bitflags`; raw pointers+len → slices/iterators; global state → caller-owned struct; avoid `unsafe` outside strict FFI boundaries.
   - **Python**: exception hierarchy → error enum; `None` → `Option<T>`; closed string sets → enums with `FromStr`/`Display`; record dicts → named structs; insertion-ordered dicts (when observable) → `Vec` or `IndexMap` (never plain `HashMap`); duck typing → traits/enums; unbounded `int` → deliberate sized int with `checked_*` arithmetic.
   - **Go / JS / TS**: `(val, err)` / thrown errors → `Result`; `nil`/`null`/`undefined` → `Option`; interfaces → traits; plain objects → structs; goroutines/channels → threads/`mpsc` or Tokio tasks.
4. **Stay Proportionate**:
   - Use Rust stdlib (`str::lines`, `trim`, `parse`) rather than reimplementing the source runtime; note exotic divergences instead of bloating the port. Do not expand the public API beyond original callers + standard Rust traits.
5. **Verify Parity**:
   - Run `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, and compare outputs against the original via `power_perf(action="verify_parity")` on realistic + edge-case inputs.
6. **Write `PORTING.md`**:
   - Concise **API Mapping**, **Test Mapping**, **Deliberate Differences**, **Preserved Quirks**, and exact **Verification** results.
