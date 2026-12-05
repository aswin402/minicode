---
name: "rust-anything"
description: "Parity-first incremental Rust migration, whole-app lift, spec-first CLI & hot-loop batching workflow (erkamyaman/rust-anything): profile hot paths, plan replace/bindings/scaffold cut-over, record real behavioral cases with double-run noise classification, batch multi-core loops, enforce 3-edit stall & anti-cheating gates."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["rust-anything", "rust anything", "incremental rust migration", "bridge to rust", "port hot function to rust", "batch hot loop in rust", "whole app to rust", "parity-first rust", "rust migration harness"]
allowed_tools: ["power_perf", "power_plan", "power_verify", "power_review", "read_file", "write_file", "patch_file", "exec_cmd", "ask_user"]
always_apply: false
---

# Parity-First Incremental Rust Migration (`erkamyaman/rust-anything`)

Migrate TypeScript/JS, Python, Go, Ruby, Java, Kotlin, C, PHP, C#, PowerShell, or Swift code to Rust **one verified unit at a time** — from a single hot function up to a full standalone Rust binary — never via an unverified big-bang rewrite. Pairs natively with `power_perf`, `rust-best-practices`, and `rust-port` (and drives external `rust-anything` CLI/MCP tools when installed).

## 4 Operating Modes
1. **Hot-Function Fast Path (`go`)**: Profile -> scaffold bridge -> record cases -> implement `port.rs` -> `diff` N/N -> `gate` -> `bench` -> enable only if faster (otherwise try `--batch` or port the caller loop).
2. **Incremental Unit Porting (Steps 0–5)**:
   - **Profile First**: Run the runtime profiler (`power_perf(action="scan")` or native profiler) on a real workload. Never port a tiny function called once per item across FFI alone — batch (`FnBatch` / `FnIndex`) or port the loop. Skip already-compiled native kernels (`numba @njit`, Cython, `@jax.jit`).
   - **Plan & Confirm End State**: Classify units into `start_here` (pure leaves), `keep` (UI/glue/side-effectful callbacks), and `blocked`. Confirm end state (`replace` | `bindings` | `scaffold`) before bridging.
   - **Record Ground-Truth Cases**: Capture inputs, returns, thrown errors, and `stdout` into immutable `cases.jsonl` (including Unicode/regex edge cases). Run the original **twice** to classify nondeterminism into `values`, `order`, or `lines` instead of chasing flaky diffs.
   - **Prove Parity & Preserve Bugs First**: Port existing behavior faithfully first; only fix known bugs post-gate in a separate commit with explicit user-approved `known-diffs.jsonl`.
   - **Safe Cut-Over**: Prefer shadow mode (`RUST_ANYTHING_MODE=shadow`) or reversible kill switches (`RUST_ANYTHING_UNIT_<NAME>=original`) before removing bridges.
3. **Whole-App Pure Rust Port (7 Phases)**: Maintain persistent `MAP.md`, `PORT_MAP.md`, `DECISIONS.md`, `GLOSSARY.md`, `RULES.md` (user corrections), and `HANDOFF.md`; install a Rust front-door early and drive fallback rate monotonically to `0%` before atomic `app lift`.
4. **Spec-First Greenfield Rust CLI**: Lock `SPEC.md` (zero unchecked open questions) and human-approved golden `cases/*.toml` before implementing; modifying an approved case invalidates approval.

## Non-Negotiable Quality & Anti-Cheating Gates
- **3-Edit Stall Rule**: If 3 consecutive edits to the target module yield **0 newly passing cases**, STOP editing blindly — re-read the exact diff channel/path or escalate to the user.
- **Zero Cheating / Zero Silent Loosening**: Never hardcode recorded outputs, never edit `cases.jsonl`, never drop test/assertion count, and never silently pass verdict-loosening flags.
- **Code Hygiene**: `cargo fmt`, `clippy -D warnings`, `cargo test`, `// SAFETY:` on every `unsafe`, zero `unwrap`/`expect`/`panic!` in fallible paths (unless `// INFALLIBLE: <why>`), error-path coverage for every original throw/raise, and LOC bloat cap (`<= 3x original + 50`).
