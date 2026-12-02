---
name: "fast-anything"
description: "Core proof-driven performance optimization & targeted micro-porting superpower (EL4CTEO/fast-anything): static hotspot/portability scanning (power_perf scan), behavioral parity verification (verify_parity), and interleaved A/B benchmark proofs (bench -> NET_WIN/NO_SPEEDUP/REGRESSION)."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["fast-anything", "fast anything", "speed up app", "performance hotspot", "benchmark speedup", "port hot function to rust", "power_perf", "interleaved benchmark", "verify parity"]
allowed_tools: ["power_perf", "read_file", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Proof-Driven Performance Optimization (`EL4CTEO/fast-anything`)

Optimize the **5% of hot code** that actually dominates runtime — never rewrite whole apps blindly, and enforce **Proof, Not Vibes** via `power_perf`.

## 4-Stage Proof-Driven Optimization Loop
1. **Scan & Rank Hotspots (`power_perf(action="scan")`)**:
   - Run `power_perf(action="scan")` to surface nested loops (`O(N^2)+`), inner-loop regex compilation, repeated JSON parsing, `.iterrows()`, and pure CPU-bound data-in/data-out functions ranked by `hotspot_score` and `portability_score`.
   - Fix algorithmic / I/O-in-loop bottlenecks first; consider targeted native/Rust micro-ports only for pure CPU-bound functions with low FFI crossing overhead.
2. **Implement Reversible Optimization or Micro-Port**:
   - Keep the optimization behind a clean, reversible boundary (or env-var kill switch like `FAST_OPT_DISABLE=1`) so fallback to the original path stays trivial.
3. **Prove Behavioral Parity (`power_perf(action="verify_parity")`)**:
   - Run `power_perf(action="verify_parity", baseline_cmd="...", candidate_cmd="...", float_tol=1e-6)` across realistic inputs and edge cases (empty inputs, zeros, extremes, errors) before keeping any optimization.
4. **Prove Real Net Speedup (`power_perf(action="bench")`)**:
   - Run interleaved A/B timing via `power_perf(action="bench", baseline_cmd="...", candidate_cmd="...", runs=5)`. Ship ONLY on **`NET_WIN`** (`>= 1.05x` median speedup); if verdict is `NO_SPEEDUP` or `REGRESSION`, revert cleanly and keep the simpler code.
