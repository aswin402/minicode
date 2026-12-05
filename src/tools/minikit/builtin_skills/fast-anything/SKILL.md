---
name: "fast-anything"
description: "Core proof-driven performance optimization & targeted micro-porting superpower (EL4CTEO/fast-anything): representative-workload profiling, 2% runtime ROI floor, 20% unseen holdout parity verification, A/A noise-controlled interleaved benchmarks (power_perf -> NET_WIN/NOISY/REGRESSION), and reversible kill-switch cut-over."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["fast-anything", "fast anything", "speed up app", "performance hotspot", "benchmark speedup", "port hot function to rust", "power_perf", "interleaved benchmark", "verify parity"]
allowed_tools: ["power_perf", "read_file", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Proof-Driven Performance Optimization (`EL4CTEO/fast-anything`)

Optimize the **5% of hot code** that dominates real runtime — never rewrite whole apps blindly, and enforce **Proof, Not Vibes** via `power_perf` (and external `fast-anything` CLI/MCP when installed).

## 5-Stage Proof-Driven Optimization Loop
1. **Profile a Representative Workload (Never the Unit Test Suite)**:
   - Run `power_perf(action="scan")` plus the language's real profiler (`py-spy`/`cProfile`, `node --cpu-prof`, `go test -cpuprofile`, `perf`) on a realistic workload.
   - **2% Runtime ROI Floor**: Skip any function consuming `< 2%` of total runtime — optimizing it cannot deliver visible end-to-end speedup.
   - Flag I/O-bound, random, global-stateful, or entry-script inline code as unportable until pure compute logic is extracted cleanly.
2. **Capture Real Calls + 20% Unseen Holdout Split**:
   - Record real call inputs/outputs and keep **20% held out** (unseen while implementing) plus boundary edge cases (`NaN`, `+-Infinity`, `-0.0`, empty inputs, non-ASCII Unicode like `"İstanbul🚀"`, large sizes) to prevent overfitting or special-casing.
   - Never modify the original source function or recorded corpus while prototyping.
3. **Implement Reversible Optimization or Micro-Port**:
   - Preserve exact source semantics (UTF-16 vs Unicode scalar `.chars()`, integer overflow ranges, float op order, error paths) while eliminating allocations (`with_capacity`, borrowing, ASCII fast paths).
   - Keep the cut-over reversible behind an instant kill switch (e.g., `FAST_ANYTHING_DISABLE=1`).
4. **Prove Behavioral Parity (`power_perf(action="verify_parity")`)**:
   - Compile in `--release` and verify 100% parity across all recorded, holdout, and synthetic edge cases, confirming net per-call win *after* FFI/marshaling overhead.
5. **Prove Net Speedup With A/A Noise Control (`power_perf(action="bench")`)**:
   - Run interleaved rounds with A/A baseline control (`A1, B, A2`) measuring end-to-end time.
   - Ship **ONLY** on **`NET_WIN`** (`>= 1.05x` speedup exceeding A/A noise floor). If verdict is `NO_SPEEDUP`, `NOISY_ENVIRONMENT`, or `REGRESSION`, revert cleanly and keep the simpler code.
