//! The new process must not race the previous instance's tray, local API,
//! hotkeys, file locks or single-instance mutex during an upgrade.
use std::ffi::OsStr;
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0},
    System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
};

pub fn wait_for_exit(pid: &OsStr) -> Result<(), &'static str> {
    const ERROR: &str = "Could not wait for Sidestep to close. Quit it and try again.";
    let id: u32 = pid.to_str().and_then(|s| s.parse().ok()).ok_or(ERROR)?;
    if id == 0 || id == std::process::id() {
        return Err(ERROR);
    }
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
        if handle.is_null() {
            // The old process may already have completed teardown.
            return (GetLastError() == ERROR_INVALID_PARAMETER)
                .then_some(())
                .ok_or(ERROR);
        }
        let result = WaitForSingleObject(handle, 30_000);
        CloseHandle(handle);
        (result == WAIT_OBJECT_0).then_some(()).ok_or(ERROR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_parent_never_waits() {
        for pid in ["", "0", "invalid", &std::process::id().to_string()] {
            assert!(wait_for_exit(OsStr::new(pid)).is_err());
        }
    }
}
