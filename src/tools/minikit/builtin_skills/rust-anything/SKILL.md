---
name: "rust-anything"
description: "Parity-first incremental Rust migration & hot-loop batching workflow (erkamyaman/rust-anything): profile hot paths, plan unit-by-unit cut-over (replace/bindings/scaffold), record real behavioral cases, port one unit at a time, diff N/N parity, benchmark speedup, batch multi-core loops, and pass safety gates before cut-over."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["rust-anything", "rust anything", "incremental rust migration", "bridge to rust", "port hot function to rust", "batch hot loop in rust", "whole app to rust", "parity-first rust", "rust migration harness"]
allowed_tools: ["power_perf", "power_plan", "power_verify", "power_review", "read_file", "write_file", "patch_file", "exec_cmd", "ask_user"]
always_apply: false
---

# Parity-First Incremental Rust Migration (`erkamyaman/rust-anything`)

Migrate TypeScript/JS, Python, Go, Ruby, Java, Kotlin, C, PHP, C#, PowerShell, or Swift code to Rust **one verified unit at a time** — from a single hot loop to a full standalone Rust binary — never via an unverified big-bang rewrite. Pairs natively with `minicode`'s `power_perf` (`scan`, `verify_parity`, `bench`), `rust-best-practices`, and `rust-port` (and drives external `rust-anything` CLI/MCP tools when installed).

## 5-Stage Parity-First Pipeline
1. **Measure First (Profile / Hotspot Scan)**:
   - Run `power_perf(action="scan")` (or `rust-anything profile <repo> -- <workload>` / `rust-anything go -- <cmd>` when CLI/MCP is available) to find actual CPU bottlenecks.
   - **FFI Crossing Rule**: Never port a tiny function called once per item across an FFI boundary alone — V8/JVM/Go JITs beat per-call marshaling overhead. Either port it together with its caller loop or **batch** the hot loop (`--batch fn:param` / reusable `FnIndex` struct running across cores).
   - Skip already-compiled native kernels (`numba @njit`, Cython, `@jax.jit`) unless explicitly migrating off them.
2. **Plan & Confirm End State Before Bridging**:
   - Classify units into `start_here` (pure data-in/data-out leaves), `keep` (UI/glue), and `blocked` (missing crate equivalents — never silently hand-roll complex crypto/parsers).
   - Confirm each unit's **end state** with the user: `replace` (delete original after cut-over), `bindings` (permanent Rust-backed public API), or `scaffold` (temporary bridge removed at full app lift).
3. **Record Ground-Truth Behavioral Cases**:
   - Capture real inputs, return values, thrown error types/messages, mutated arguments, and `stdout` from existing tests and production-shaped fixtures (`cases.jsonl`).
   - **Preserve Bugs During Porting**: Port existing behavior faithfully first; only fix known bugs in a separate follow-up commit after parity passes (`known-diffs.jsonl`) so regressions never hide behind "fixes".
4. **Implement Idiomatic, Exact-Parity Rust (`port.rs`)**:
   - Use `IndexMap` whenever insertion order reaches output; verify regex ASCII vs Unicode semantics (`\w`, `\d`, case folding) against the source language; zero unjustified `unsafe`; use `#[expect(lint, reason = "...")]` over `#[allow]`.
   - For batched hot loops, precompute per-item indexes once (`FnIndex::new(items)`) and avoid per-query allocations.
5. **Prove Parity, Speedup & Gate**:
   - Verify **N/N behavioral parity** via `power_perf(action="verify_parity")` (or `rust-anything diff` + `gate` + `clippy` + tests) and measure **end-to-end speedup including bridge overhead** via `power_perf(action="bench")` (or `rust-anything bench`).
   - Enable/cut over ONLY when parity is 100%, tests + Clippy pass cleanly, and benchmarks confirm a real `NET_WIN` (not a bridge-bound regression).
