//! macOS Seatbelt (`sandbox-exec` SBPL) Kernel Sandbox Profile Generator & Executor.
//!
//! Generates deterministic, pure-Rust Scheme-Based Policy Language (SBPL) profiles for macOS
//! `sandbox-exec` that:
//! - Confine filesystem writes strictly to `workspace_root` (unless `read_only_workspace`),
//!   temporary directories (`/tmp`, `/private/tmp`, `/private/var/folders`), and standard
//!   package-manager caches.
//! - Explicitly deny reads to high-value host credential directories (`~/.ssh`, `~/.aws`,
//!   `~/.gnupg`, `~/.kube`, `~/.config/gh`, `~/.netrc`) even though general system reads
//!   remain allowed for toolchains.
//! - Enforce kernel-level network policy (`Deny`, `AllowLocalhost`, `AllowAll`).

use std::path::{Path, PathBuf};
use std::process::Command;

/// Kernel-level network egress policy enforced inside macOS Seatbelt profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatbeltNetworkPolicy {
    /// Deny all inbound and outbound sockets (`(deny network*)`).
    Deny,
    /// Permit loopback traffic (`localhost`) only; deny external network egress.
    AllowLocalhost,
    /// Permit full network access (e.g. package installs, remote git ops).
    AllowAll,
}

/// Declarative specification used to synthesize a macOS Seatbelt SBPL profile.
#[derive(Debug, Clone)]
pub struct SeatbeltProfileSpec {
    pub workspace_root: PathBuf,
    pub home_dir: Option<PathBuf>,
    pub extra_rw_paths: Vec<PathBuf>,
    pub read_only_workspace: bool,
    pub network_policy: SeatbeltNetworkPolicy,
    pub deny_sensitive_home_dirs: bool,
}

impl SeatbeltProfileSpec {
    #[must_use]
    pub fn for_workspace(
        workspace_root: &Path,
        allow_network: bool,
        read_only_workspace: bool,
    ) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            home_dir: dirs::home_dir(),
            extra_rw_paths: Vec::new(),
            read_only_workspace,
            network_policy: if allow_network {
                SeatbeltNetworkPolicy::AllowAll
            } else {
                SeatbeltNetworkPolicy::Deny
            },
            deny_sensitive_home_dirs: true,
        }
    }
}

/// Sensitive user credential subpaths explicitly denied under `$HOME` in Seatbelt profiles.
pub const SENSITIVE_HOME_SUBPATHS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".config/gh",
    ".config/gcloud",
    ".azure",
    ".netrc",
    ".docker/config.json",
];

/// Standard developer toolchain/package-manager caches granted read-write access when `!read_only`.
const CACHE_HOME_SUBPATHS: &[&str] = &[
    ".cache",
    ".cargo",
    ".npm",
    ".bun",
    ".pnpm-store",
    ".yarn",
    ".deno",
    ".local/share/pnpm",
];

/// Escapes a filesystem path for safe embedding inside an SBPL double-quoted string literal.
#[must_use]
pub fn escape_sbpl_literal(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' | '\0' => {}
            other => out.push(other),
        }
    }
    out
}

/// Synthesizes a complete macOS Seatbelt `(version 1)` SBPL policy string from `spec`.
#[must_use]
pub fn generate_sbpl_profile(spec: &SeatbeltProfileSpec) -> String {
    let mut sbpl = String::with_capacity(1_536);
    sbpl.push_str("(version 1)\n");
    sbpl.push_str("(deny default)\n");
    // Core process lifecycle, Mach IPC, sysctl queries, and POSIX shared memory
    sbpl.push_str(
        "(allow process-exec process-fork process-info* signal (target self) sysctl-read mach-lookup ipc-posix-shm*)\n",
    );
    sbpl.push_str("(allow signal (target same-sandbox))\n");
    // Permit reading system libraries, toolchains, and workspace files...
    sbpl.push_str("(allow file-read*)\n");

    // ...except explicitly denied credential stores in $HOME (Seatbelt uses last-match-wins).
    if spec.deny_sensitive_home_dirs {
        if let Some(ref home) = spec.home_dir {
            for sub in SENSITIVE_HOME_SUBPATHS {
                let p = home.join(sub);
                let escaped = escape_sbpl_literal(&p.to_string_lossy());
                if sub.ends_with(".json") || *sub == ".netrc" {
                    sbpl.push_str(&format!("(deny file-read* (literal \"{}\"))\n", escaped));
                } else {
                    sbpl.push_str(&format!("(deny file-read* (subpath \"{}\"))\n", escaped));
                }
            }
        }
    }

    // Standard temporary & pseudo-device write allowances
    for rw_sys in [
        "/tmp",
        "/private/tmp",
        "/private/var/folders",
        "/dev/null",
        "/dev/zero",
        "/dev/tty",
        "/dev/dtracehelper",
    ] {
        sbpl.push_str(&format!("(allow file-write* (subpath \"{}\"))\n", rw_sys));
    }

    // Workspace write confinement
    if !spec.read_only_workspace {
        let ws_escaped = escape_sbpl_literal(&spec.workspace_root.to_string_lossy());
        sbpl.push_str(&format!(
            "(allow file-write* (subpath \"{}\"))\n",
            ws_escaped
        ));
        if let Ok(canon) = std::fs::canonicalize(&spec.workspace_root) {
            if canon != spec.workspace_root {
                let canon_escaped = escape_sbpl_literal(&canon.to_string_lossy());
                sbpl.push_str(&format!(
                    "(allow file-write* (subpath \"{}\"))\n",
                    canon_escaped
                ));
            }
        }
        // Worktree shared repo metadata (`.git`, `target`, `node_modules`) if running in isolated worktree
        if let Some(repo_root) =
            crate::sandbox::env::detect_parent_repo_from_worktree(&spec.workspace_root)
        {
            for shared in [".git", "target", "node_modules"] {
                let p = repo_root.join(shared);
                if p.exists() {
                    let esc = escape_sbpl_literal(&p.to_string_lossy());
                    sbpl.push_str(&format!("(allow file-write* (subpath \"{}\"))\n", esc));
                }
            }
        }
        if let Some(ref home) = spec.home_dir {
            for cache_sub in CACHE_HOME_SUBPATHS {
                let p = home.join(cache_sub);
                let esc = escape_sbpl_literal(&p.to_string_lossy());
                sbpl.push_str(&format!("(allow file-write* (subpath \"{}\"))\n", esc));
            }
        }
        for extra in &spec.extra_rw_paths {
            let esc = escape_sbpl_literal(&extra.to_string_lossy());
            sbpl.push_str(&format!("(allow file-write* (subpath \"{}\"))\n", esc));
        }
    }

    // Network egress enforcement
    match spec.network_policy {
        SeatbeltNetworkPolicy::Deny => {
            sbpl.push_str("(deny network*)\n");
        }
        SeatbeltNetworkPolicy::AllowLocalhost => {
            sbpl.push_str("(deny network*)\n");
            sbpl.push_str(
                "(allow network* (local ip \"localhost:*\") (remote ip \"localhost:*\"))\n",
            );
            sbpl.push_str(
                "(allow network-outbound (literal \"/private/var/run/mDNSResponder\"))\n",
            );
        }
        SeatbeltNetworkPolicy::AllowAll => {
            sbpl.push_str("(allow network*)\n");
        }
    }

    sbpl
}

/// Returns `true` when running on macOS and `/usr/bin/sandbox-exec` (or PATH `sandbox-exec`) exists.
#[must_use]
pub fn is_seatbelt_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        Path::new("/usr/bin/sandbox-exec").is_file() || which::which("sandbox-exec").is_ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Builds a `std::process::Command` executing `shell_bin -c command_str` inside macOS Seatbelt.
#[must_use]
pub fn build_seatbelt_command(
    shell_bin: &str,
    command_str: &str,
    spec: &SeatbeltProfileSpec,
) -> Command {
    let seatbelt_bin = if Path::new("/usr/bin/sandbox-exec").is_file() {
        "/usr/bin/sandbox-exec"
    } else {
        "sandbox-exec"
    };
    let profile = generate_sbpl_profile(spec);
    let mut cmd = Command::new(seatbelt_bin);
    cmd.arg("-p")
        .arg(profile)
        .arg(shell_bin)
        .arg("-c")
        .arg(command_str);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_seatbelt_sbpl_generation_confinement_and_credential_denial() {
        let spec = SeatbeltProfileSpec {
            workspace_root: PathBuf::from("/Users/dev/my \"quoted\" project"),
            home_dir: Some(PathBuf::from("/Users/dev")),
            extra_rw_paths: vec![],
            read_only_workspace: false,
            network_policy: SeatbeltNetworkPolicy::Deny,
            deny_sensitive_home_dirs: true,
        };
        let profile = generate_sbpl_profile(&spec);
        assert!(profile.starts_with("(version 1)\n(deny default)\n"));
        assert!(
            profile.contains(r#"(allow file-write* (subpath "/Users/dev/my \"quoted\" project"))"#)
        );
        assert!(profile.contains("(deny file-read* (subpath \"/Users/dev/.ssh\"))"));
        assert!(profile.contains("(deny file-read* (subpath \"/Users/dev/.aws\"))"));
        assert!(profile.contains("(deny file-read* (subpath \"/Users/dev/.gnupg\"))"));
        assert!(profile.contains("(deny file-read* (subpath \"/Users/dev/.kube\"))"));
        assert!(profile.contains("(deny network*)"));
        assert!(!profile.contains("(allow network*)"));
    }

    #[test]
    fn test_seatbelt_read_only_and_localhost_network_policy() {
        let spec = SeatbeltProfileSpec {
            workspace_root: PathBuf::from("/Users/dev/readonly-repo"),
            home_dir: Some(PathBuf::from("/Users/dev")),
            extra_rw_paths: vec![],
            read_only_workspace: true,
            network_policy: SeatbeltNetworkPolicy::AllowLocalhost,
            deny_sensitive_home_dirs: true,
        };
        let profile = generate_sbpl_profile(&spec);
        assert!(!profile.contains("/Users/dev/readonly-repo"));
        assert!(profile.contains("(deny network*)"));
        assert!(profile.contains("(local ip \"localhost:*\")"));
    }
}
