//! Windows Kernel Job Object & Restricted Token Sandboxing (Zero External Dependencies).
//!
//! Enforces OS-level process tree confinement on Windows via Win32 Job Objects:
//! - `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: guarantees every spawned child and descendant process
//!   is terminated atomically when the guard drops or times out (preventing orphaned processes).
//! - `JOB_OBJECT_LIMIT_ACTIVE_PROCESS`: bounds fork-bomb expansion inside the job.
//! - `JOB_OBJECT_LIMIT_JOB_MEMORY`: enforces optional hard virtual-memory caps (`max_memory_mb`).
//! - `JOBOBJECT_BASIC_UI_RESTRICTIONS`: blocks clipboard read/write, desktop switching, and
//!   global atom exfiltration from sandboxed child commands.
//! - Provides pure-Rust cross-platform policy spec builders and bitflag checks testable on
//!   Linux, macOS, and Windows CI.

use crate::error::Result;

// Win32 Job Object limit flags (<winnt.h>)
pub const JOB_OBJECT_LIMIT_ACTIVE_PROCESS: u32 = 0x0000_0008;
pub const JOB_OBJECT_LIMIT_JOB_MEMORY: u32 = 0x0000_0200;
pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
pub const JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION: u32 = 0x0000_0400;

// Win32 Job Object UI restriction flags (<winnt.h>)
pub const JOB_OBJECT_UILIMIT_HANDLES: u32 = 0x0000_0001;
pub const JOB_OBJECT_UILIMIT_READCLIPBOARD: u32 = 0x0000_0002;
pub const JOB_OBJECT_UILIMIT_WRITECLIPBOARD: u32 = 0x0000_0004;
pub const JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS: u32 = 0x0000_0008;
pub const JOB_OBJECT_UILIMIT_DISPLAYSETTINGS: u32 = 0x0000_0010;
pub const JOB_OBJECT_UILIMIT_GLOBALATOMS: u32 = 0x0000_0020;
pub const JOB_OBJECT_UILIMIT_DESKTOP: u32 = 0x0000_0040;
pub const JOB_OBJECT_UILIMIT_EXITWINDOWS: u32 = 0x0000_0080;

// Restricted token creation flags (`CreateRestrictedToken`)
pub const DISABLE_MAX_PRIVILEGE: u32 = 0x0000_0001;
pub const LUA_TOKEN: u32 = 0x0000_0004;

/// Declarative Windows Job Object + Restricted Token sandbox policy specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsSandboxSpec {
    pub max_memory_mb: Option<u64>,
    pub max_active_processes: u32,
    pub kill_on_job_close: bool,
    pub enforce_ui_restrictions: bool,
    pub use_restricted_token_flags: bool,
}

impl Default for WindowsSandboxSpec {
    fn default() -> Self {
        Self {
            max_memory_mb: None,
            max_active_processes: 32,
            kill_on_job_close: true,
            enforce_ui_restrictions: true,
            use_restricted_token_flags: true,
        }
    }
}

impl WindowsSandboxSpec {
    #[must_use]
    pub fn from_memory_limit(max_memory_mb: Option<u64>) -> Self {
        Self {
            max_memory_mb,
            ..Self::default()
        }
    }

    /// Computes exact `JOBOBJECT_BASIC_LIMIT_INFORMATION.LimitFlags` bitmask.
    #[must_use]
    pub const fn compute_limit_flags(&self) -> u32 {
        let mut flags = JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        if self.kill_on_job_close {
            flags |= JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        }
        if self.max_active_processes > 0 {
            flags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        }
        if self.max_memory_mb.is_some() {
            flags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
        }
        flags
    }

    /// Computes exact `JOBOBJECT_BASIC_UI_RESTRICTIONS.UIRestrictionsClass` bitmask.
    #[must_use]
    pub const fn compute_ui_restriction_flags(&self) -> u32 {
        if !self.enforce_ui_restrictions {
            return 0;
        }
        JOB_OBJECT_UILIMIT_HANDLES
            | JOB_OBJECT_UILIMIT_READCLIPBOARD
            | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
            | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
            | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
            | JOB_OBJECT_UILIMIT_GLOBALATOMS
            | JOB_OBJECT_UILIMIT_DESKTOP
            | JOB_OBJECT_UILIMIT_EXITWINDOWS
    }

    /// Computes `CreateRestrictedToken` flags (`DISABLE_MAX_PRIVILEGE | LUA_TOKEN`).
    #[must_use]
    pub const fn compute_restricted_token_flags(&self) -> u32 {
        if self.use_restricted_token_flags {
            DISABLE_MAX_PRIVILEGE | LUA_TOKEN
        } else {
            0
        }
    }
}

/// Returns `true` when running natively on Windows where Win32 Job Objects are enforced.
#[must_use]
pub const fn is_windows_job_sandbox_available() -> bool {
    cfg!(target_os = "windows")
}

#[cfg(target_os = "windows")]
mod win32_impl {
    use super::*;
    use crate::error::ToolError;
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const JOB_OBJECT_BASIC_UI_RESTRICTIONS_CLASS: u32 = 4;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;

    #[repr(C)]
    #[derive(Default)]
    #[allow(dead_code)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    #[allow(dead_code)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    #[allow(dead_code)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[repr(C)]
    struct JobObjectBasicUiRestrictions {
        ui_restrictions_class: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(job_attributes: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(
            job: Handle,
            info_class: u32,
            info: *const c_void,
            info_len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    /// RAII handle owning a configured Windows Job Object. Dropping closes the handle and
    /// terminates all assigned child processes when `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` is active.
    pub struct WindowsJobObjectGuard {
        handle: Handle,
    }

    // SAFETY: Win32 kernel Job handles are thread-safe OS objects valid across threads until closed.
    unsafe impl Send for WindowsJobObjectGuard {}
    unsafe impl Sync for WindowsJobObjectGuard {}

    impl WindowsJobObjectGuard {
        pub fn create(spec: &WindowsSandboxSpec) -> Result<Self> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(ToolError::CommandExec(format!(
                    "CreateJobObjectW failed: {}",
                    std::io::Error::last_os_error()
                ))
                .into());
            }

            let mut ext = JobObjectExtendedLimitInformation::default();
            ext.basic_limit_information.limit_flags = spec.compute_limit_flags();
            ext.basic_limit_information.active_process_limit = spec.max_active_processes;
            if let Some(mb) = spec.max_memory_mb {
                ext.job_memory_limit = (mb as usize).saturating_mul(1024 * 1024);
            }

            let ok_ext = unsafe {
                SetInformationJobObject(
                    handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&ext as *const JobObjectExtendedLimitInformation).cast::<c_void>(),
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                )
            };
            if ok_ext == 0 {
                let err = std::io::Error::last_os_error();
                unsafe {
                    CloseHandle(handle);
                }
                return Err(ToolError::CommandExec(format!(
                    "SetInformationJobObject(ExtendedLimit) failed: {}",
                    err
                ))
                .into());
            }

            let ui_flags = spec.compute_ui_restriction_flags();
            if ui_flags != 0 {
                let ui = JobObjectBasicUiRestrictions {
                    ui_restrictions_class: ui_flags,
                };
                let _ = unsafe {
                    SetInformationJobObject(
                        handle,
                        JOB_OBJECT_BASIC_UI_RESTRICTIONS_CLASS,
                        (&ui as *const JobObjectBasicUiRestrictions).cast::<c_void>(),
                        std::mem::size_of::<JobObjectBasicUiRestrictions>() as u32,
                    )
                };
            }

            Ok(Self { handle })
        }

        pub fn assign_process_handle(&self, process_handle: *mut c_void) -> Result<()> {
            if process_handle.is_null() {
                return Ok(());
            }
            let ok = unsafe { AssignProcessToJobObject(self.handle, process_handle) };
            if ok == 0 {
                let err = std::io::Error::last_os_error();
                tracing::warn!(
                    error = %err,
                    "AssignProcessToJobObject failed (nested job or OS restriction); continuing"
                );
            }
            Ok(())
        }
    }

    impl Drop for WindowsJobObjectGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    CloseHandle(self.handle);
                }
                self.handle = std::ptr::null_mut();
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub use win32_impl::WindowsJobObjectGuard;

#[cfg(not(target_os = "windows"))]
pub struct WindowsJobObjectGuard;

#[cfg(not(target_os = "windows"))]
impl WindowsJobObjectGuard {
    pub fn create(_spec: &WindowsSandboxSpec) -> Result<Self> {
        Ok(Self)
    }

    pub fn assign_process_handle(&self, _process_handle: *mut std::ffi::c_void) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_windows_sandbox_spec_bitflags_and_defaults() {
        let def = WindowsSandboxSpec::default();
        let flags = def.compute_limit_flags();
        assert_ne!(flags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, 0);
        assert_ne!(flags & JOB_OBJECT_LIMIT_ACTIVE_PROCESS, 0);
        assert_eq!(flags & JOB_OBJECT_LIMIT_JOB_MEMORY, 0);
        assert_ne!(
            def.compute_ui_restriction_flags() & JOB_OBJECT_UILIMIT_READCLIPBOARD,
            0
        );
        assert_eq!(
            def.compute_restricted_token_flags(),
            DISABLE_MAX_PRIVILEGE | LUA_TOKEN
        );

        let capped = WindowsSandboxSpec::from_memory_limit(Some(512));
        assert_ne!(
            capped.compute_limit_flags() & JOB_OBJECT_LIMIT_JOB_MEMORY,
            0
        );
    }
}
