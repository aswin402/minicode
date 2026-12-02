---
name: "debugging-wizard"
description: "Advanced multi-runtime debugging & performance triage (Jeffallan/claude-skills debugging-wizard): binary-search git bisect, CPU flamegraphs, heap/memory leak diffs, deadlock/lock-order analysis, and minimal deterministic reproducers."
category: "debugging"
kind: "workflow"
globs: []
triggers: ["debugging-wizard", "memory leak", "deadlock", "profiling", "flamegraph", "git bisect", "heap snapshot", "cpu spike", "race condition", "hang"]
allowed_tools: ["read_file", "grep_search", "locate_symbol", "exec_cmd", "lsp_diagnostics", "patch_file", "power_verify"]
always_apply: false
---

# Advanced Multi-Runtime Debugging & Profiling (`Jeffallan/claude-skills`)

## High-Signal Diagnostic Playbook
1. **Lock a Minimal Reproducer First**: Shrink the failing input, concurrency schedule, or call path until it reproduces deterministically in seconds — never optimize or patch blind.
2. **Pick the Exact Diagnostic Instrument**:
   - **Regressions**: Run `git bisect` with an automated pass/fail test command to isolate the exact offending commit in $O(\log N)$ steps.
   - **CPU Latency / Spikes**: Capture sampled CPU profiles / flamegraphs (`perf`, `cargo flamegraph`, `py-spy`, `node --cpu-prof`, `pprof`) and attack the widest hot frames first (algorithmic complexity and allocation churn before micro-tweaks).
   - **Memory Leaks**: Compare two heap snapshots separated by $N$ iterations to identify unbounded retainers (unclosed listeners, global caches without eviction, reference cycles, leaked tasks).
   - **Hangs & Deadlocks**: Inspect active thread/task stacks for lock acquisition cycles (`A -> B` vs `B -> A`), blocking syscalls inside async executors, or awaited channels whose senders never drop.
3. **Fix Root Cause & Pin Regression Test**: Repair the invariant cleanly, verify zero regression under `power_verify`, and remove temporary debug instrumentation before finishing.
