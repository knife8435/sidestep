//! Desktop adapters live outside the platform-independent core.
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::Win32Backend;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod portable;
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
mod probe;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn run() -> Result<(), String> {
    portable::run()
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub(crate) fn run() -> Result<(), String> {
    Err("This target has no Sidestep desktop backend.".into())
}
