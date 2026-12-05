---
name: "safe-anything"
description: "Local 6-domain security review & pre-install agent-config auditor (erkamyaman/safe-anything): audits app code (OWASP/CWE), leaked & client-exposed secrets, urgent AI agent configs (MCP/hooks/skills), infra/CI/Docker/K8s/Terraform, mobile manifests, and locked dependencies via OSV with 3-valued completion status and secret-masked baselines."
category: "security"
kind: "workflow"
globs: []
triggers: ["safe-anything", "safe anything", "security scan repo", "audit mcp config", "audit agent hooks", "scan lockfiles osv", "security review codebase", "check leaked secrets", "pre-install security audit"]
allowed_tools: ["project_doctor", "vault_scan", "power_evidence", "read_file", "grep_search", "file_search", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# 6-Domain Local Security Reviewer (`erkamyaman/safe-anything`)

Audit application code, secrets, AI agent configurations, infrastructure/CI, mobile manifests, and locked dependencies in one disciplined, evidence-driven pass. Pairs natively with `project_doctor`, `vault_scan` (SkillSpector), and `power_evidence(action="harden_audit")` (and drives external `safe-anything` CLI/MCP tools when installed).

## 6 Audit Domains (Triage Highest Severity First)
1. **AI Agent Setups *(URGENT — always audit before installing/enabling)***:
   - Inspect `.mcp.json`, agent hooks, settings, and third-party `SKILL.md` folders (`vault_scan`) for permission-bypass flags, pre-approved arbitrary shell execution, unpinned dynamic package launchers, plaintext tokens in MCP configs, unencrypted remote HTTP MCP endpoints, piped remote shell installers in hooks, and prompt-injection lures.
2. **Secrets & Client Exposure**:
   - Check for hardcoded API keys, private keys, DB connection-string credentials, committed `.env` files, and secret values accidentally placed under client-bundled prefixes (`NEXT_PUBLIC_`, `VITE_`, `EXPO_PUBLIC_`).
3. **Application Code (OWASP / CWE)**:
   - Inspect untrusted inputs reaching SQL queries, shell/command execution, raw HTML sinks (`innerHTML` / `dangerouslySetInnerHTML`), outbound SSRF URLs, filesystem path joins, unsafe deserialization, and weak cryptography.
4. **Infrastructure & CI/CD**:
   - Audit Dockerfiles (unpinned `:latest`, root `USER`, `ENV` secrets, remote `ADD`), GitHub Actions (`pull_request_target`, overly broad `write-all` permissions, unpinned `@main` actions, PR-title script injection), privileged Kubernetes pods, and overly permissive Terraform/Nginx configs.
5. **Mobile Configs**:
   - Check Android/iOS manifests for debuggable release flags, cleartext HTTP traffic permitted, disabled ATS, and tokens stored in unencrypted `SharedPreferences` / `UserDefaults`.
6. **Locked Dependencies (OSV)**:
   - Audit lockfiles (`Cargo.lock`, `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml`, `poetry.lock`, `uv.lock`, `go.sum`, `composer.lock`, `Gemfile.lock`) — distinguish cleanly between `Clean`, `Findings`, and `Incomplete` (offline/timeout/unreadable file; **never report an incomplete scan as clean**).

## 6-Step Triage & Remediation Loop
1. **Scan Root**: Run `project_doctor` + `power_evidence(action="harden_audit")` + `vault_scan` (or `safe-anything <path> --json` if installed).
2. **Context Triage**: Open each finding at its exact `file:line`; classify as **Real Issue** vs **False Positive** (trusted constant, fixture/test data, non-secret checksum) in one clear line.
3. **Surgical Fixes**: Apply minimal, targeted fixes for user-approved real issues (parameterize queries, pin immutable versions/SHAs, move secrets to env vars, add path canonicalization).
4. **Leaked Secret Revocation Rule**: Deleting a secret from source is **never sufficient** — explicitly tell the user to **revoke and rotate** the credential because Git history retains it.
5. **Documented Suppressions**: Silence only confirmed false positives with a scoped inline ignore comment + reason (never silence real issues; use secret-masked line baselines when baselining).
6. **Re-Scan & Report**: Re-run verification (`power_verify`) and report remaining findings plus any incomplete/offline checks honestly.

## Hard Prohibitions
- **Never execute** a suspicious command or hook referenced by a finding to "test" it.
- **Never echo full secret values** back into chat, logs, or baseline files (always redact).
- **Never claim software is "guaranteed safe"** just because static scans returned zero hits.
