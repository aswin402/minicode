//! Linux Kernel Seccomp-BPF Syscall Filter & Unprivileged Network Isolation.
//!
//! Complements Linux Landlock (`src/sandbox/landlock.rs`) with:
//! 1. A pure-Rust classic BPF (`sock_filter`) seccomp filter for both `x86_64` and `aarch64`
//!    that blocks privilege-escalation, kernel-module, namespace-escape, and debugging syscalls
//!    (`ptrace`, `mount`, `umount2`, `kexec_load`, `reboot`, `init_module`, `finit_module`,
//!    `delete_module`, `bpf`, `swapon`, `swapoff`, `pivot_root`, `chroot`, `setns`,
//!    `perf_event_open`, `userfaultfd`, `keyctl`, `add_key`, `request_key`, `acct`,
//!    `io_uring_setup`) with clean `EPERM` (`SECCOMP_RET_ERRNO | EPERM`) while permitting normal
//!    compilers, runtimes, and developer tools.
//! 2. Detection and invocation helpers for unprivileged network namespace isolation
//!    (`bwrap --unshare-net`, `unshare --user --net --map-root-user`, or Landlock TCP ABI).

use crate::error::Result;
use std::process::Command;

/// Supported Linux CPU architectures for pure-Rust seccomp-BPF syscall table emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeccompArch {
    X86_64,
    Aarch64,
}

/// Classic Linux `struct sock_filter` matching `<linux/filter.h>`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SockFilter {
    pub code: u16,
    pub jt: u8,
    pub jf: u8,
    pub k: u32,
}

/// Classic Linux `struct sock_fprog` matching `<linux/filter.h>`.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[repr(C)]
struct SockFprog {
    len: u16,
    filter: *const SockFilter,
}

// Classic BPF opcodes (<linux/bpf_common.h> & <linux/filter.h>)
const BPF_LD: u16 = 0x00;
const BPF_W: u16 = 0x00;
const BPF_ABS: u16 = 0x20;
const BPF_JMP: u16 = 0x05;
const BPF_JEQ: u16 = 0x10;
const BPF_K: u16 = 0x00;
const BPF_RET: u16 = 0x06;

// Seccomp return actions (<linux/seccomp.h>)
const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
const SECCOMP_RET_ERRNO_EPERM: u32 = 0x0005_0000 | 1; // EPERM = 1

// Audit architecture constants (<linux/audit.h>)
const AUDIT_ARCH_X86_64: u32 = 0xC000_003E;
const AUDIT_ARCH_AARCH64: u32 = 0xC000_00B7;

// Offsets inside `struct seccomp_data`
const OFFSET_NR: u32 = 0;
const OFFSET_ARCH: u32 = 4;

/// Blocked kernel/escape syscalls on Linux `x86_64` (standard kernel ABI numbers).
const BLOCKED_SYSCALLS_X86_64: &[u32] = &[
    101, // ptrace
    161, // chroot
    155, // pivot_root
    163, // acct
    165, // mount
    166, // umount2
    167, // swapon
    168, // swapoff
    169, // reboot
    175, // init_module
    176, // delete_module
    246, // kexec_load
    248, // add_key
    249, // request_key
    250, // keyctl
    298, // perf_event_open
    308, // setns
    313, // finit_module
    321, // bpf
    323, // userfaultfd
    425, // io_uring_setup
];

/// Blocked kernel/escape syscalls on Linux `aarch64` (asm-generic kernel ABI numbers).
const BLOCKED_SYSCALLS_AARCH64: &[u32] = &[
    39,  // umount2
    40,  // mount
    41,  // pivot_root
    51,  // chroot
    89,  // acct
    105, // init_module
    106, // delete_module
    117, // ptrace
    142, // reboot
    217, // add_key
    218, // request_key
    219, // keyctl
    224, // swapon
    225, // swapoff
    241, // perf_event_open
    268, // setns
    273, // finit_module
    280, // bpf
    282, // userfaultfd
    104, // kexec_load
    425, // io_uring_setup
];

impl SeccompArch {
    #[must_use]
    pub const fn audit_arch(self) -> u32 {
        match self {
            Self::X86_64 => AUDIT_ARCH_X86_64,
            Self::Aarch64 => AUDIT_ARCH_AARCH64,
        }
    }

    #[must_use]
    pub const fn blocked_syscalls(self) -> &'static [u32] {
        match self {
            Self::X86_64 => BLOCKED_SYSCALLS_X86_64,
            Self::Aarch64 => BLOCKED_SYSCALLS_AARCH64,
        }
    }
}

/// Builds a verified classic-BPF seccomp program for `arch` that rejects dangerous kernel
/// syscalls with `EPERM` and allows all other normal process syscalls.
#[must_use]
pub fn build_seccomp_bpf_filter(arch: SeccompArch) -> Vec<SockFilter> {
    let blocked = arch.blocked_syscalls();
    // Program layout:
    //   [0] LD arch
    //   [1] JEQ expected_arch ? jt=1 : jf=0
    //   [2] RET EPERM (wrong arch / compat ABI)
    //   [3] LD nr
    //   [4 .. 4+N-1] JEQ blocked[i] ? jt=(N - 1 - i + 1) : jf=0 -> jumps to RET EPERM at index 4+N+1
    //   [4+N] RET ALLOW
    //   [4+N+1] RET EPERM
    let n = blocked.len();
    let mut prog = Vec::with_capacity(n + 6);

    prog.push(SockFilter {
        code: BPF_LD | BPF_W | BPF_ABS,
        jt: 0,
        jf: 0,
        k: OFFSET_ARCH,
    });
    prog.push(SockFilter {
        code: BPF_JMP | BPF_JEQ | BPF_K,
        jt: 1,
        jf: 0,
        k: arch.audit_arch(),
    });
    prog.push(SockFilter {
        code: BPF_RET | BPF_K,
        jt: 0,
        jf: 0,
        k: SECCOMP_RET_ERRNO_EPERM,
    });
    prog.push(SockFilter {
        code: BPF_LD | BPF_W | BPF_ABS,
        jt: 0,
        jf: 0,
        k: OFFSET_NR,
    });

    for (idx, &nr) in blocked.iter().enumerate() {
        // From instruction `4 + idx`, next instruction is `4 + idx + 1`.
        // `RET EPERM` is at `4 + n + 1`, so relative true-jump offset is `(n - idx) as u8`.
        let jt = (n - idx) as u8;
        prog.push(SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt,
            jf: 0,
            k: nr,
        });
    }

    prog.push(SockFilter {
        code: BPF_RET | BPF_K,
        jt: 0,
        jf: 0,
        k: SECCOMP_RET_ALLOW,
    });
    prog.push(SockFilter {
        code: BPF_RET | BPF_K,
        jt: 0,
        jf: 0,
        k: SECCOMP_RET_ERRNO_EPERM,
    });

    prog
}

/// Applies the seccomp-BPF syscall filter to the current Linux thread (safe to call inside
/// `CommandExt::pre_exec` right after `apply_landlock_sandbox_with_opts`).
///
/// Degrades gracefully if the host kernel disables `PR_SET_SECCOMP` (`ENOSYS` / `EINVAL`).
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub fn apply_linux_seccomp_filter() -> Result<()> {
    #[cfg(target_arch = "x86_64")]
    let arch = SeccompArch::X86_64;
    #[cfg(target_arch = "aarch64")]
    let arch = SeccompArch::Aarch64;

    let filter = build_seccomp_bpf_filter(arch);
    let fprog = SockFprog {
        len: filter.len() as u16,
        filter: filter.as_ptr(),
    };

    // Required before installing an unprivileged seccomp BPF filter.
    let nnp = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
    if nnp != 0 {
        return Ok(());
    }

    let rc = unsafe {
        libc::prctl(
            libc::PR_SET_SECCOMP,
            libc::SECCOMP_MODE_FILTER,
            &fprog as *const SockFprog,
            0,
            0,
        )
    };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        let raw = err.raw_os_error().unwrap_or(0);
        if raw == libc::ENOSYS || raw == libc::EINVAL || raw == libc::EPERM {
            // Kernel or outer container disallows nested seccomp filter installation; fail open cleanly.
            return Ok(());
        }
        return Err(crate::error::SecurityError::Landlock(format!(
            "Failed to install Linux seccomp-BPF filter: {}",
            err
        ))
        .into());
    }
    Ok(())
}

#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
pub fn apply_linux_seccomp_filter() -> Result<()> {
    Ok(())
}

/// Active Linux network egress isolation strategy detected on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxNetworkIsolation {
    BubblewrapUnshareNet,
    UnshareUserNet,
    LandlockTcp,
    None,
}

/// Returns `true` if `unshare` CLI is present on PATH for network namespace isolation fallback.
#[must_use]
pub fn is_unshare_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        which::which("unshare").is_ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Detects the strongest Linux network-isolation layer available on this machine.
#[must_use]
pub fn detect_linux_network_isolation() -> LinuxNetworkIsolation {
    #[cfg(target_os = "linux")]
    {
        if which::which("bwrap").is_ok() {
            LinuxNetworkIsolation::BubblewrapUnshareNet
        } else if is_unshare_available() {
            LinuxNetworkIsolation::UnshareUserNet
        } else if crate::sandbox::landlock::is_landlock_supported() {
            LinuxNetworkIsolation::LandlockTcp
        } else {
            LinuxNetworkIsolation::None
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        LinuxNetworkIsolation::None
    }
}

/// Wraps `shell_bin -c command_str` in `unshare --user --net --map-root-user` to isolate
/// network egress cleanly when `bwrap` is unavailable on Linux.
#[must_use]
pub fn build_unshare_net_command(shell_bin: &str, command_str: &str) -> Command {
    let mut cmd = Command::new("unshare");
    cmd.arg("--user")
        .arg("--net")
        .arg("--map-root-user")
        .arg("--")
        .arg(shell_bin)
        .arg("-c")
        .arg(command_str);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulate_bpf(prog: &[SockFilter], arch: u32, nr: u32) -> u32 {
        let mut pc = 0usize;
        let mut acc = 0u32;
        while pc < prog.len() {
            let ins = prog[pc];
            match ins.code {
                c if c == (BPF_LD | BPF_W | BPF_ABS) => {
                    acc = match ins.k {
                        OFFSET_NR => nr,
                        OFFSET_ARCH => arch,
                        _ => 0,
                    };
                    pc += 1;
                }
                c if c == (BPF_JMP | BPF_JEQ | BPF_K) => {
                    let delta = if acc == ins.k { ins.jt } else { ins.jf };
                    pc += 1 + usize::from(delta);
                }
                c if c == (BPF_RET | BPF_K) => return ins.k,
                other => panic!("Unexpected BPF opcode 0x{:x}", other),
            }
        }
        panic!("BPF program fell off end without RET");
    }

    #[test]
    fn test_seccomp_bpf_program_blocks_dangerous_syscalls_and_allows_normal_ones() {
        for arch in [SeccompArch::X86_64, SeccompArch::Aarch64] {
            let prog = build_seccomp_bpf_filter(arch);
            assert!(prog.len() <= 64);

            // Wrong architecture must be rejected with EPERM
            assert_eq!(simulate_bpf(&prog, 0xDEAD_BEEF, 0), SECCOMP_RET_ERRNO_EPERM);

            // Every blocked syscall must evaluate to EPERM
            for &nr in arch.blocked_syscalls() {
                assert_eq!(
                    simulate_bpf(&prog, arch.audit_arch(), nr),
                    SECCOMP_RET_ERRNO_EPERM,
                    "Expected syscall {nr} on {:?} to return EPERM",
                    arch
                );
            }

            // Benign syscalls (read=0/63, write=1/64, exit_group=231/94) must be allowed
            for &benign in &[0u32, 1, 63, 64, 94, 231] {
                if !arch.blocked_syscalls().contains(&benign) {
                    assert_eq!(
                        simulate_bpf(&prog, arch.audit_arch(), benign),
                        SECCOMP_RET_ALLOW,
                        "Benign syscall {benign} on {:?} must be allowed",
                        arch
                    );
                }
            }
        }
    }
}
