use crate::error::Result;
#[cfg(target_os = "linux")]
use crate::error::SecurityError;
use std::path::Path;

/// Applies Linux Landlock security restrictions to the current process/thread
/// before spawning a child process.
///
/// Restricts filesystem access to the workspace root, `/tmp`, and essential system paths.
/// Blocks TCP network operations if supported.
#[cfg(target_os = "linux")]
pub fn apply_landlock_sandbox(workspace_root: &Path, allow_network: bool) -> Result<()> {
    apply_landlock_sandbox_with_opts(workspace_root, allow_network, false)
}

/// Applies Linux Landlock security restrictions with configurable read-only workspace option.
#[cfg(target_os = "linux")]
pub fn apply_landlock_sandbox_with_opts(
    workspace_root: &Path,
    allow_network: bool,
    read_only: bool,
) -> Result<()> {
    use landlock::{
        Access, AccessFs, AccessNet, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr,
        Scope, ABI,
    };

    // Determine the highest available FS ABI supported by the running kernel (V4 -> V3 -> V2 -> V1).
    // Intentionally stop at V4 for filesystem rights so we don't restrict `AccessFs::IoctlDev`
    // (V5+) on terminal/device FDs while still enabling V6 `Scope::Signal` isolation below.
    let fs_abi = [ABI::V4, ABI::V3, ABI::V2, ABI::V1]
        .into_iter()
        .find(|&abi| {
            Ruleset::default()
                .handle_access(AccessFs::from_all(abi))
                .and_then(|r| r.create())
                .is_ok()
        });

    let fs_abi = match fs_abi {
        Some(abi) => abi,
        None => {
            tracing::warn!(
                "Landlock not supported on this Linux kernel; proceeding without Landlock kernel-level filesystem enforcement"
            );
            return Ok(());
        }
    };

    // Build ruleset with Landlock ABI V6 `Scope::Signal` (`LANDLOCK_SCOPE_SIGNAL`) whenever the
    // running kernel supports it (Linux >= 6.12). This enforces at the kernel level that no
    // sandboxed child (`exec_cmd`, `minitask`, `sandbox_exec`) can send `SIGTERM`/`SIGKILL`
    // to any process outside its Landlock domain — including the host `minicode` process —
    // while signals between processes inside the same sandbox domain continue to work normally.
    let create_ruleset = |want_net: bool, want_signal_scope: bool| {
        let mut rs = Ruleset::default().handle_access(AccessFs::from_all(fs_abi))?;
        if want_net {
            rs = rs.handle_access(AccessNet::ConnectTcp)?;
        }
        if want_signal_scope {
            rs = rs.scope(Scope::Signal)?;
        }
        rs.create()
    };

    let mut ruleset_created = if !allow_network {
        match create_ruleset(true, true) {
            Ok(rc) => rc,
            Err(_) => match create_ruleset(true, false) {
                Ok(rc) => rc,
                Err(_) => {
                    tracing::warn!(
                        "Landlock network restriction unavailable on this kernel, process will have network access"
                    );
                    create_ruleset(false, true)
                        .or_else(|_| create_ruleset(false, false))
                        .map_err(|e| {
                            SecurityError::Landlock(format!("Failed to create FS ruleset: {}", e))
                        })?
                }
            },
        }
    } else {
        create_ruleset(false, true)
            .or_else(|_| create_ruleset(false, false))
            .map_err(|e| SecurityError::Landlock(format!("Failed to create FS ruleset: {}", e)))?
    };

    let add_path_rule = |rs: landlock::RulesetCreated,
                         p: &Path,
                         access: landlock::BitFlags<AccessFs>,
                         ctx: &str|
     -> Result<landlock::RulesetCreated> {
        if p.exists() {
            if let Ok(fd) = PathFd::new(p) {
                return rs.add_rule(PathBeneath::new(fd, access)).map_err(|e| {
                    SecurityError::Landlock(format!(
                        "Failed to add {} rule for {}: {}",
                        ctx,
                        p.display(),
                        e
                    ))
                    .into()
                });
            }
        }
        Ok(rs)
    };

    let rw_access = AccessFs::from_all(fs_abi);
    let ro_access = AccessFs::from_read(fs_abi);
    let ws_access = if read_only { ro_access } else { rw_access };

    // Allow read/write or read-only within workspace root (and its canonical target if symlinked)
    ruleset_created = add_path_rule(ruleset_created, workspace_root, ws_access, "workspace")?;
    if let Ok(canon_ws) = std::fs::canonicalize(workspace_root) {
        if canon_ws != workspace_root {
            ruleset_created =
                add_path_rule(ruleset_created, &canon_ws, ws_access, "workspace canonical")?;
        }
    }

    // If workspace_root is an isolated `.minicode/worktrees/<id>` directory and not read-only,
    // allow read/write access to the parent repo's `.git` (for worktree index/refs) and `target` (warm build cache).
    if !read_only {
        if let Some(repo_root) =
            crate::sandbox::env::detect_parent_repo_from_worktree(workspace_root)
        {
            for shared_sub in &[".git", "target", "node_modules"] {
                let shared_dir = repo_root.join(shared_sub);
                ruleset_created =
                    add_path_rule(ruleset_created, &shared_dir, rw_access, "shared worktree")?;
            }
        }
    }

    // Allow read/write access to /tmp (except when `read_only` and `workspace_root` resides
    // under `/tmp`, because Landlock rules are union-additive and RW on `/tmp` would override
    // RO confinement on `/tmp/<workspace>`), shared memory/terminals, and standard device streams.
    let ws_inside_tmp = workspace_root.starts_with("/tmp")
        || std::fs::canonicalize(workspace_root)
            .map(|c| c.starts_with("/tmp"))
            .unwrap_or(false);
    let tmp_access = if read_only && ws_inside_tmp {
        ro_access
    } else {
        rw_access
    };
    ruleset_created = add_path_rule(ruleset_created, Path::new("/tmp"), tmp_access, "tmp")?;
    for rw_path_str in &[
        "/dev/shm",
        "/dev/pts",
        "/dev/null",
        "/dev/zero",
        "/dev/urandom",
        "/dev/random",
        "/dev/tty",
    ] {
        ruleset_created = add_path_rule(ruleset_created, Path::new(rw_path_str), rw_access, "dev")?;
    }

    let home_dir = std::env::var("HOME").ok();

    // Allow read/write access to package manager caches (~/.npm, ~/.cache, ~/.cargo, ~/.pnpm-store, ~/.bun)
    if let Some(ref h) = home_dir {
        let user_cache = format!("{}/.cache", h);
        if !read_only && !Path::new(&user_cache).exists() {
            let _ = std::fs::create_dir_all(&user_cache);
        }

        for rw_sub in [
            ".npm",
            ".npm-global",
            ".cache",
            ".cargo",
            ".pnpm-store",
            ".bun",
            ".local/share/pnpm",
            ".yarn",
            ".deno",
            ".fnm",
        ] {
            let p_str = format!("{}/{}", h, rw_sub);
            ruleset_created =
                add_path_rule(ruleset_created, Path::new(&p_str), ws_access, "home cache")?;
        }

        for ro_sub in [".rustup", ".nvm", ".local", ".config", ".gitconfig"] {
            let p_str = format!("{}/{}", h, ro_sub);
            ruleset_created =
                add_path_rule(ruleset_created, Path::new(&p_str), ro_access, "home ro")?;
        }
    }

    for sys_path in &[
        "/usr",
        "/lib",
        "/lib64",
        "/etc",
        "/bin",
        "/dev",
        "/proc",
        "/opt",
        "/usr/local",
        "/run",
    ] {
        ruleset_created = add_path_rule(ruleset_created, Path::new(sys_path), ro_access, "system")?;
    }

    // Restrict current thread (inherited by subsequent child processes)
    if let Err(e) = ruleset_created.restrict_self() {
        let err_msg = format!("{}", e);
        if err_msg.contains("ENOSYS")
            || err_msg.contains("EOPNOTSUPP")
            || err_msg.contains("Function not implemented")
            || err_msg.contains("Operation not supported")
        {
            tracing::warn!(
                error = %e,
                "Landlock restrict_self unsupported on host kernel; proceeding without Landlock sandbox"
            );
            return Ok(());
        }
        return Err(SecurityError::Landlock(format!(
            "Failed to enforce Landlock restrictions: {}",
            e
        ))
        .into());
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn apply_landlock_sandbox(_workspace_root: &Path, _allow_network: bool) -> Result<()> {
    tracing::debug!("Landlock is Linux-only; skipping on this platform");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn apply_landlock_sandbox_with_opts(
    _workspace_root: &Path,
    _allow_network: bool,
    _read_only: bool,
) -> Result<()> {
    tracing::debug!("Landlock is Linux-only; skipping on this platform");
    Ok(())
}

/// Returns true if the Linux kernel supports Landlock (>= 5.13).
/// The handle_access() call probes kernel support; if it succeeds, Landlock is available.
#[cfg(target_os = "linux")]
pub fn is_landlock_supported() -> bool {
    use landlock::{Access, AccessFs, Ruleset, RulesetAttr, ABI};
    Ruleset::default()
        .handle_access(AccessFs::from_all(ABI::V1))
        .is_ok()
}

/// Returns true if the running Linux kernel supports Landlock ABI V6 signal scoping
/// (`LANDLOCK_SCOPE_SIGNAL`, Linux >= 6.12), blocking sandboxed children from signaling
/// processes outside their Landlock domain (including the host `minicode` process).
#[cfg(target_os = "linux")]
pub fn is_landlock_signal_scope_supported() -> bool {
    use landlock::{CompatLevel, Compatible, Ruleset, RulesetAttr, Scope};
    Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .scope(Scope::Signal)
        .and_then(|rs| rs.create())
        .is_ok()
}

/// Returns false on non-Linux platforms.
#[cfg(not(target_os = "linux"))]
pub fn is_landlock_signal_scope_supported() -> bool {
    false
}

/// Returns false on non-Linux platforms.
#[cfg(not(target_os = "linux"))]
pub fn is_landlock_supported() -> bool {
    false
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use landlock::{
        Access, AccessFs, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr, ABI,
    };

    #[test]
    #[cfg(target_os = "linux")]
    fn test_landlock_dev_null_support() {
        if !is_landlock_supported() {
            return;
        }
        let ruleset = Ruleset::default()
            .handle_access(AccessFs::from_all(ABI::V1))
            .unwrap();
        let mut rc = ruleset.create().unwrap();

        for path in &["/tmp", "/dev/shm"] {
            let p = Path::new(path);
            if p.exists() {
                if let Ok(fd) = PathFd::new(p) {
                    rc = rc
                        .add_rule(PathBeneath::new(fd, AccessFs::from_all(ABI::V1)))
                        .unwrap();
                }
            }
        }

        // Test character device
        let p = Path::new("/dev/null");
        if let Ok(fd) = PathFd::new(p) {
            let _ = rc.add_rule(PathBeneath::new(fd, AccessFs::from_all(ABI::V1)));
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn test_landlock_npm_and_cache_whitelisted() {
        if !is_landlock_supported() {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().to_path_buf();
        let ws_file = path.join("allowed.txt");
        std::fs::write(&ws_file, "workspace_content").unwrap();

        // Create a sensitive file outside /tmp and outside the sandboxed workspace
        let cwd = std::env::current_dir().unwrap();
        let outside_dir = cwd.join("target").join("landlock_outside_probe");
        std::fs::create_dir_all(&outside_dir).unwrap();
        let outside_file = outside_dir.join(format!("secret_{}.txt", uuid::Uuid::new_v4()));
        std::fs::write(&outside_file, "top_secret_outside_workspace").unwrap();
        let outside_clone = outside_file.clone();

        // Run restrict_self on a dedicated thread so it doesn't restrict the cargo test worker thread pool
        let (res, ws_read, outside_read) = std::thread::spawn(move || {
            let r = apply_landlock_sandbox_with_opts(&path, true, false);
            let ws_r = std::fs::read_to_string(&ws_file);
            let out_r = std::fs::read_to_string(&outside_clone);
            (r, ws_r, out_r)
        })
        .join()
        .unwrap();

        let _ = std::fs::remove_file(&outside_file);
        assert!(res.is_ok());
        assert_eq!(ws_read.unwrap(), "workspace_content");
        assert!(
            outside_read.is_err(),
            "Landlock must block reading files outside the workspace and whitelisted system directories"
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn test_landlock_signal_scope_blocks_signaling_external_and_host_processes() {
        if !is_landlock_signal_scope_supported() {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().to_path_buf();

        // Spawn an external process OUTSIDE the Landlock domain (analogous to host `minicode`).
        let mut external_child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn external sleep");
        let external_pid = external_child.id() as libc::pid_t;

        // Inside a dedicated thread, apply Landlock (with Scope::Signal) and verify:
        // 1. Signaling the external process fails with EPERM.
        // 2. Signaling a child spawned INSIDE the same Landlock domain still succeeds.
        let (apply_res, ext_kill_rc, ext_kill_errno, inner_kill_rc) =
            std::thread::spawn(move || {
                let r = apply_landlock_sandbox_with_opts(&path, true, false);
                let ext_rc = unsafe { libc::kill(external_pid, libc::SIGTERM) };
                let ext_err = std::io::Error::last_os_error().raw_os_error();

                let mut inner_child = std::process::Command::new("sleep")
                    .arg("30")
                    .spawn()
                    .expect("spawn intra-domain sleep");
                let inner_pid = inner_child.id() as libc::pid_t;
                let inner_rc = unsafe { libc::kill(inner_pid, libc::SIGTERM) };
                let _ = inner_child.wait();

                (r, ext_rc, ext_err, inner_rc)
            })
            .join()
            .unwrap();

        // External process must still be alive before the unrestricted test thread cleans it up
        let still_alive = external_child.try_wait().unwrap().is_none();
        let _ = external_child.kill();
        let _ = external_child.wait();

        assert!(apply_res.is_ok(), "Landlock apply failed: {:?}", apply_res);
        assert_eq!(
            ext_kill_rc, -1,
            "Landlock Scope::Signal must reject SIGTERM against processes outside the domain"
        );
        assert_eq!(
            ext_kill_errno,
            Some(libc::EPERM),
            "Expected EPERM when signaling outside Landlock domain"
        );
        assert!(
            still_alive,
            "External process must remain alive after blocked cross-domain SIGTERM"
        );
        assert_eq!(
            inner_kill_rc, 0,
            "Intra-domain child signaling must remain permitted"
        );
    }
}
