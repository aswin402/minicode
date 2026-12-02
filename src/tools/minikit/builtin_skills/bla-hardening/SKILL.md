---
name: "bla-hardening"
description: "Core release exposure & Counter-REA hardening superpower (qybaihe/bla): automated release audit via power_evidence(action='harden_audit') for SourceMap leaks, Electron Fuses & renderer isolation, unstripped Rust release symbols, plaintext secrets, and exposed WASM/bundle endpoints."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["bla", "bla-hardening", "counter-rea", "blind llm agents", "harden release", "strip sourcemaps", "electron fuses", "release exposure", "anti reverse engineering", "harden_audit"]
allowed_tools: ["power_evidence", "read_file", "grep_search", "patch_file", "power_review", "power_verify"]
always_apply: false
---

# Release Exposure & Counter-REA Hardening (`qybaihe/bla`)

Backed natively by `minicode`'s zero-regex release exposure scanner: **`power_evidence(action="harden_audit")`** paired with **`power_evidence(action="inspect")`** and **`power_evidence(action="correlate")`**.

## 4-Step Release Hardening Protocol
1. **Audit Release Exposure First**: Run `power_evidence(action="harden_audit")` to inventory public SourceMaps (`*.js.map` / `//# sourceMappingURL=`), unstripped Rust `[profile.release]` symbols, Electron renderer isolation weaknesses, plaintext secrets, and client-embedded internal endpoints.
2. **Eliminate High-Risk Leaks Before Shipping**:
   - **Web / JS Bundlers**: Switch production `sourcemap` from `true` to `'hidden'` (private error-tracker upload only) or `false`; strip `*.map` artifacts from public deploy directories.
   - **Electron Apps**: Enforce `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`, explicit allowlisted IPC channels, and Electron Fuses (`RunAsNode=0`, `EnableNodeOptionsEnvironmentVariable=0`).
   - **Native / Rust / WASM**: Enable `strip = true`, `lto = "thin"`, and `codegen-units = 1` in `[profile.release]`; move private keys, licensing logic, and internal URLs behind authenticated server boundaries.
3. **Verify Runtime Equivalence**: Hardening must never alter runtime behavior — run `power_verify` and re-run `power_evidence(action="harden_audit")` until verdict is `HARDENED` with zero `HIGH` exposures.
4. **Cross-Check With REA Evidence**: If an external `bla` MCP server is also connected, combine its build-time transforms with `power_evidence(action="verify")` to prove zero regressions.
