//! Process helpers for spawning long-lived detached children.

/// Stop this process's stdin, stdout and stderr from being inherited by
/// children it spawns from now on. Call it right before spawning a child
/// that should outlive this process (`bougied`, the telemetry flush
/// child). No-op off Windows.
///
/// Why: Windows `CreateProcess`, which `std::process::Command` uses with
/// handle inheritance on, gives the child *every* inheritable handle the
/// parent holds, not just the three it is told to use as stdio. When a
/// shell or test harness captures bougie's output, our stdout is an
/// inheritable pipe, so a detached child would keep that pipe open and
/// the capture (`$(bougie service daemon status)`, `assert_cmd`'s
/// `output()`) would hang until the child exits. On Unix the same
/// situation doesn't arise: `Stdio::null()` replaces fds 0-2 in the
/// child, and std opens its own descriptors close-on-exec.
///
/// Stable std has no way to limit what a child inherits:
/// `CommandExt::inherit_handles` and `ProcThreadAttributeList` are still
/// unstable (rust-lang/rust#146407), so this clears the inherit flag
/// directly.
///
/// Children spawned later with `Stdio::inherit()` still get our
/// stdio: std duplicates the handle into an inheritable copy for the
/// child instead of relying on the original's flag.
pub fn stop_stdio_inheritance() {
    #[cfg(windows)]
    windows::stop_stdio_inheritance();
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};

    // Second allowlisted `unsafe` site in the workspace (see CLAUDE.md,
    // "Unsafe policy"). The only unsafe operation is the
    // `SetHandleInformation` FFI call itself.
    #[allow(unsafe_code)]
    pub(super) fn stop_stdio_inheritance() {
        let handles = [
            std::io::stdin().as_raw_handle(),
            std::io::stdout().as_raw_handle(),
            std::io::stderr().as_raw_handle(),
        ];
        for handle in handles {
            // SAFETY: `handle` is one of this process's own standard
            // handles, obtained from std and valid for the life of the
            // process (or null when there is no console, in which case
            // the call fails harmlessly). The call changes only its
            // inherit flag, which affects processes spawned after this
            // point and nothing else. Failure is ignored: the worst case
            // is the previous behaviour.
            unsafe {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}
