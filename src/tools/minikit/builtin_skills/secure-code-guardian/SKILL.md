---
name: "secure-code-guardian"
description: "Defensive application security & OWASP ASVS engineering (Jeffallan/claude-skills secure-code-guardian): parameterized queries, authn/authz object-level checks, SSRF/XSS/CSRF/path-traversal defense, constant-time crypto, and secret hygiene."
category: "security"
kind: "workflow"
globs: []
triggers: ["secure-code-guardian", "security reviewer", "owasp", "ssrf", "xss", "csrf", "sql injection", "path traversal", "idor", "auth bypass", "constant-time"]
allowed_tools: ["read_file", "grep_search", "code_explore", "patch_file", "power_review", "power_verify"]
always_apply: false
---

# Defensive Secure Code Guardian (`Jeffallan/claude-skills`)

## High-Priority Security Invariants
1. **Authentication & Object-Level Authorization (BOLA / IDOR)**: Verify BOTH who the caller is AND whether they own/may access the specific requested resource ID on every single state-reading and state-mutating endpoint — never trust client-supplied `user_id`, `role`, or `is_admin` fields.
2. **Injection & Boundary Defenses**:
   - **SQL/NoSQL**: Parameterized bindings exclusively; allowlist sort columns and table identifiers.
   - **Command / Shell**: Pass argument arrays directly (`Command::new(bin).args(...)`) — never concatenate untrusted input into `sh -c`.
   - **Path Traversal**: Canonicalize paths and verify `canonical.starts_with(allowed_root)` before reading or writing; reject symlinks escaping roots.
   - **SSRF**: Validate outbound user-supplied URLs against protocol (`https:` only) and block loopback/link-local/private CIDR ranges (`127.0.0.0/8`, `10.0.0.0/8`, `169.254.169.254`, `::1`, `fc00::/7`) after DNS resolution.
   - **XSS & CSRF**: Use contextual framework auto-escaping (never raw `innerHTML` / `dangerouslySetInnerHTML` on untrusted HTML), `HttpOnly; Secure; SameSite=Lax` cookies, and CSRF tokens for cookie-backed mutations.
3. **Cryptography & Secret Hygiene**: Use modern primitives (`Argon2id` for passwords, `AES-256-GCM` / `ChaCha20-Poly1305` for AEAD, `CSPRNG` for tokens), constant-time comparisons for MACs/tokens, zero hardcoded secrets, and redacted error/log output.
