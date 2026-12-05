use crate::error::{Result, ToolError};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Client abstraction for interacting with the optional local `minikit` CLI binary.
pub struct MiniKitClient;

impl MiniKitClient {
    /// Locates the `minikit` executable binary on the system using pure-Rust PATH resolution.
    pub fn find_binary() -> Option<PathBuf> {
        if let Ok(path) = which::which("minikit") {
            if path.exists() {
                return Some(path);
            }
        }

        if let Some(home) = dirs::home_dir() {
            let candidates = [
                home.join(".cargo/bin/minikit"),
                home.join(".local/bin/minikit"),
                PathBuf::from("/usr/local/bin/minikit"),
                PathBuf::from("/usr/bin/minikit"),
            ];

            for c in candidates {
                if c.exists() {
                    return Some(c);
                }
            }
        }

        None
    }

    /// Checks if the external `minikit` CLI is installed and executable.
    #[allow(dead_code)]
    pub fn is_installed() -> bool {
        Self::find_binary().is_some()
    }

    /// Executes a `minikit` CLI command with the given arguments.
    pub fn exec(args: &[&str], workspace_root: &Path) -> Result<String> {
        let binary = Self::find_binary().ok_or_else(|| {
            ToolError::CommandExec(
                "`minikit` binary was not found in PATH or standard bin directories.".to_string(),
            )
        })?;

        let mut cmd = Command::new(&binary);
        cmd.current_dir(workspace_root).args(args);
        #[cfg(target_os = "linux")]
        // SAFETY: `prctl(PR_SET_PDEATHSIG, SIGKILL)` is async-signal-safe on Linux and ensures
        // the child process terminates cleanly if the parent `minicode` process exits unexpectedly.
        unsafe {
            use std::os::unix::process::CommandExt;
            cmd.pre_exec(|| {
                let _ = libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }

        let output = cmd.output().map_err(|e| {
            ToolError::CommandExec(format!("Failed to execute `minikit {:?}`: {}", args, e))
        })?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

        if !output.status.success() {
            let error_detail = if !stderr.is_empty() {
                stderr
            } else if !stdout.is_empty() {
                stdout
            } else {
                format!("Process exited with status code {:?}", output.status.code())
            };
            return Err(
                ToolError::CommandExec(format!("`minikit` error: {}", error_detail)).into(),
            );
        }

        if stdout.is_empty() && !stderr.is_empty() {
            Ok(stderr)
        } else {
            Ok(stdout)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_binary_does_not_panic() {
        let _ = MiniKitClient::find_binary();
    }
}
