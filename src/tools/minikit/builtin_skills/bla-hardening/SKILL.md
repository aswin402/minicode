---
name: "bla-hardening"
description: "Defensive-only release exposure & Counter-REA hardening superpower (qybaihe/bla 3.0): 4-stage agent-led source refactor, packaging-footgun audit (power_evidence harden_audit), single-point license/auth gate elimination, staged post-build hardening, mandatory test-suite equivalence, targeted exclude recovery, and honest structural-score reporting."
category: "orchestrator"
kind: "workflow"
globs: []
triggers: ["bla", "bla-hardening", "counter-rea", "blind llm agents", "harden release", "strip sourcemaps", "electron fuses", "release exposure", "anti reverse engineering", "harden_audit"]
allowed_tools: ["power_evidence", "read_file", "grep_search", "patch_file", "exec_cmd", "power_review", "power_verify"]
always_apply: false
---

# Defensive Release Hardening & Counter-REA (`qybaihe/bla` v3.0)

**Defensive-only scope:** Protect **first-party** build artifacts against automated AI reverse-engineering agents. Refuse any request to crack, bypass, or attack third-party software and offer defensive hardening of the user's own releases instead.

## 4-Stage Agent-Led Hardening Closed Loop
1. **Stage 1 — Recon & Packaging-Footgun Gates (`power_evidence(action="harden_audit")`)**:
   - Audit build outputs and configs for high-risk release leaks: public SourceMaps (`*.js.map` / `//# sourceMappingURL=`), leaked build-dir secrets/hygiene files (`.env`, `*.pem`, `*.key`, `*.bak`, debug logs), unstripped Rust `[profile.release]` symbols, Electron insecure renderer flags/fuses, plaintext secrets/keys, reversible local commitment/seal files, and offline key-hash oracles.
   - Group remediations by owner (`source_refactor` vs `build_config` vs `release_packaging`) — always fix root causes in source/config rather than hand-patching `dist/`.
2. **Stage 2 — Source Refactoring & Single-Point Gate Elimination**:
   - Eliminate trivial single-point `return true/false` or `=== "..."` entitlement/license checks in crown-jewel modules by mixing verification digests into shared runtime state carriers or enforcing authoritative checks server-side.
   - Enforce CJS/ESM module safety, `strip = true` + `lto = "thin"` on Rust release profiles, `sourcemap: "hidden"` or `false` on web bundlers, and Electron `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`, plus Electron Fuses (`RunAsNode=0`).
   - Never use greppable marker prefixes, fake security banners, or empty stubs; never encrypt/obfuscate editable source files (only build outputs).
3. **Stage 3 — Build & Staged Post-Build Harden**:
   - Rebuild cleanly from refactored source. If using an external `bla` MCP/CLI server, stage into `.bla-hardened/`, ask the user to review `wouldOverwrite` diffs prior to promotion, store backups outside the project, and harden each build output at most once.
4. **Stage 4 — Mandatory Test-Suite Equivalence, Recovery & Honesty**:
   - **Always run the project's real test suite (`power_verify`) against the hardened build** — static structural scores never prove custom business semantics.
   - If a specific bundle regresses in tests or runtime latency, restore cleanly, exclude only the offending module (or lower intensity), and report the unprotected exclusion transparently.
   - **Honesty Contract**: Report hardening scores as **static structural estimates, never proven attacker resistance**.
