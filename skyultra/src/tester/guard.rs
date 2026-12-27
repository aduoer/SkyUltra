//! Parent-process liveness guard (`--parent-pid <n>`): when the parent that
//! launched SkyUltraTester dies, the tester closes itself.

use crate::ffi;

/// Access mask: PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE.
const ACCESS: u32 = ffi::PROCESS_QUERY_LIMITED_INFORMATION | ffi::SYNCHRONIZE;

/// Returns true when a process with `pid` is still running (or cannot be
/// queried because of access restrictions — treated as alive to avoid
/// closing on a permissions hiccup). `pid == 0` means "no parent".
pub fn parent_alive(pid: u32) -> bool {
    if pid == 0 {
        return true;
    }
    unsafe {
        let handle = ffi::OpenProcess(ACCESS, 0, pid);
        if handle == 0 {
            let err = ffi::GetLastError();
            // Access denied means the process exists but is protected.
            return err == ffi::ERROR_ACCESS_DENIED;
        }
        let wait = ffi::WaitForSingleObject(handle, 0);
        ffi::CloseHandle(handle);
        wait == ffi::WAIT_TIMEOUT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_pid_is_always_alive() {
        assert!(parent_alive(0));
    }

    #[test]
    fn current_process_is_alive() {
        assert!(parent_alive(std::process::id()));
    }

    #[test]
    fn exited_child_is_dead() {
        use std::process::Command;
        let mut child = Command::new("cmd").args(["/C", "exit", "0"]).spawn().expect("spawn cmd");
        let pid = child.id();
        let _ = child.wait();
        // Give the kernel a brief moment to tear down the process object.
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(!parent_alive(pid), "exited child pid {} should be reported dead", pid);
    }
}
