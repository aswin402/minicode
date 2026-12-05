---
name: "rea-games"
description: "Clean-room deterministic game & stateful simulation reverse-engineering workflow (erkamyaman/rea-games): record unmodified behavior with intercepted clock + RNG tape, specify rules/constants/frame-order/quirks in GAME.md, build a clean-room port exposing stdin/stdout {trace, tapeUsed}, and prove frame-by-frame equivalence via power_perf verify_trace."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["rea-games", "rea games", "clean-room game port", "reverse engineer game", "game.md spec", "deterministic rng tape", "frame-by-frame game parity", "port game to bevy", "port game to godot", "verify_trace"]
allowed_tools: ["power_perf", "power_evidence", "browser_navigate", "browser_eval", "read_file", "write_file", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Clean-Room Deterministic Game Porting (`erkamyaman/rea-games`)

Rebuild an existing game or interactive stateful simulation cleanly in any target engine (Web/Canvas, Rust/Bevy, Godot, C#) while **mathematically proving frame-by-frame behavioral equivalence** — copying **zero** original source code, art, or audio assets.

## 4-Stage Clean-Room Verification Pipeline
1. **Stage 1 — Record Unmodified Reference (`cases/*.json`)**:
   - Run the unmodified original game while intercepting its **clock/tick driver** and **RNG stream** (e.g., `Math.random()` in headless Chromium / `MiniBrowse`, or seeded test harness).
   - Record every timed player input (`inputs`), every drawn random value in exact consumption order (`tape`), and the complete game-state snapshot after every frame/step (`trace`) into deterministic JSON test cases (`cases/*.json`, gzipped if committing large suites).
2. **Stage 2 — Write Behavioral Specification (`GAME.md`)**:
   - Document the game completely in `GAME.md` before writing port code:
     - **Exact Per-Frame Order of Operations** (input sampling -> physics integration -> collision resolution -> scoring -> spawn/RNG calls -> game-over check).
     - **Fixed Constants & Tables** (gravity, velocities, hitbox dimensions, timers, spawn weights, tick rate).
     - **Preserved Original Quirks & Bugs** that affect observable gameplay state (port faithfully rather than silently "improving").
     - **Explicit Gaps & Tolerances** (any unmodeled visual/audio detail or float epsilon documented up front).
3. **Stage 3 — Implement Clean-Room Port + Headless Stdin/Stdout Runner**:
   - Write fresh clean-room logic, art, and sound from `GAME.md` only (retain upstream license `NOTICE` if referencing an open-source original).
   - Expose a deterministic headless test runner accepting one recorded case JSON (`{ inputs, tape }`) on **`stdin`** and printing **`{ "trace": [...], "tapeUsed": <n> }`** JSON on **`stdout`**, drawing randomness strictly from the provided `tape` in order.
4. **Stage 4 — Prove Frame-by-Frame Equivalence (`power_perf(action="verify_trace")`)**:
   - Replay every recorded case against the clean-room runner via `power_perf(action="verify_trace", case_path="...", candidate_cmd="...")` (or `rea-games verify <game> --port <target>`).
   - Require **exact frame-by-frame `trace` equality** (zero tolerance unless documented in `GAME.md`) **AND exact `tapeUsed` match** (detecting subtle RNG call-order drift immediately).
   - On mismatch, halt at the **first divergent frame index and JSON field path**, fix the per-frame order or constant mismatch, and re-verify until 100% of cases pass.
