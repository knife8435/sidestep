//! Best-effort screenshot suppression for Windows' built-in screen clipping
//! UI. A short key grace hides before its selector is fully initialized.
use std::sync::OnceLock;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL},
    System::{
        SystemInformation::{GetVersionExW, OSVERSIONINFOW},
        Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_NATIVE,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const PROBE_MS: u64 = 150;
const STARTUP_GRACE_MS: u64 = 1100;
const RESTORE_GRACE_MS: u64 = 300;

#[derive(Default)]
pub(crate) struct Capture {
    next_probe: u64,
    pending_until: u64,
    restore_until: u64,
    selecting: bool,
    // Inspect the process image only when the foreground process changes.
    foreground: Option<(u32, bool)>,
}

impl Capture {
    pub(crate) fn active(&mut self, now: u64, enabled: bool) -> bool {
        if !enabled {
            *self = Self::default();
            return false;
        }
        if cfg!(test) {
            return self.hidden_at(now);
        }
        let shortcut = screenshot_shortcut();
        let selector = if now >= self.next_probe || shortcut {
            self.next_probe = now.saturating_add(PROBE_MS);
            screen_selector(&mut self.foreground)
        } else {
            self.selecting
        };
        self.observe(now, shortcut, selector)
    }

    pub(crate) fn observe(&mut self, now: u64, shortcut: bool, selector: bool) -> bool {
        if shortcut {
            self.pending_until = now.saturating_add(STARTUP_GRACE_MS);
        }
        if selector {
            self.pending_until = 0;
            self.selecting = true;
            self.restore_until = 0;
        } else if self.selecting {
            self.selecting = false;
            self.restore_until = now.saturating_add(RESTORE_GRACE_MS);
        }
        self.hidden_at(now)
    }

    fn hidden_at(&self, now: u64) -> bool {
        now < self.pending_until || self.selecting || now < self.restore_until
    }
}

fn screenshot_shortcut() -> bool {
    unsafe {
        let down = |key: u16| GetAsyncKeyState(key as i32) < 0;
        down(VK_SNAPSHOT) || (down(VK_SHIFT) && down(VK_S) && (down(VK_LWIN) || down(VK_RWIN)))
    }
}

fn screen_selector(cache: &mut Option<(u32, bool)>) -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || hwnd == GetDesktopWindow() || hwnd == GetShellWindow() {
            return false;
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid == std::process::id() {
            return false;
        }
        // Snipping Tool's normal editor is not a monitor-covering selector.
        let mut info = WINDOWINFO {
            cbSize: size_of::<WINDOWINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if monitor.is_null()
            || GetWindowInfo(hwnd, &mut info) == 0
            || GetMonitorInfoW(monitor, &mut screen) == 0
            || !crate::fullscreen::covers_monitor(&info, &screen.rcMonitor)
        {
            return false;
        }
        if cache.is_none_or(|(id, _)| id != pid) {
            *cache = Some((
                pid,
                process_name(pid).is_some_and(|name| is_snipping_app(&name)),
            ));
        }
        matches!(cache, Some((_, true)))
    }
}

fn is_snipping_app(name: &str) -> bool {
    [
        "ScreenClippingHost.exe",
        "ScreenSketch.exe",
        "SnippingTool.exe",
    ]
    .iter()
    .any(|exe| name.eq_ignore_ascii_case(exe))
}

unsafe fn process_name(pid: u32) -> Option<String> {
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return None;
    }
    let mut path = [0u16; 32768];
    let mut len = path.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_NATIVE, path.as_mut_ptr(), &mut len);
    CloseHandle(handle);
    if ok == 0 || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&path[..len as usize]);
    full.rsplit(['\\', '/']).next().map(str::to_owned)
}

/// Keep this overlay out of compositor-backed screen captures when Windows
/// 10 version 2004 or newer supports WDA_EXCLUDEFROMCAPTURE.
pub(crate) fn exclude(hwnd: HWND, enabled: bool) -> bool {
    let affinity = if enabled && supports_exclusion() {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    unsafe { SetWindowDisplayAffinity(hwnd, affinity) != 0 }
}

fn supports_exclusion() -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let mut version = OSVERSIONINFOW {
            dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
            ..Default::default()
        };
        unsafe {
            GetVersionExW(&mut version) != 0
                && supports_build(version.dwMajorVersion, version.dwBuildNumber)
        }
    })
}

fn supports_build(major: u32, build: u32) -> bool {
    (major, build) >= (10, 19041)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_hides_during_startup_and_restores_after_timeout() {
        let mut capture = Capture::default();
        assert!(capture.observe(100, true, false));
        assert!(capture.observe(1100, false, false));
        assert!(!capture.observe(1200, false, false));
    }

    #[test]
    fn selector_lasts_until_it_closes_then_restores() {
        let mut capture = Capture::default();
        assert!(capture.observe(0, false, true));
        assert!(capture.observe(5000, false, true));
        assert!(capture.observe(5100, false, false));
        assert!(capture.observe(5350, false, false));
        assert!(!capture.observe(5400, false, false));
    }

    #[test]
    fn shortcut_grace_and_selector_can_overlap() {
        let mut capture = Capture::default();
        assert!(capture.observe(100, true, false));
        assert!(capture.observe(800, false, true));
        assert!(capture.observe(1500, false, true));
        assert!(capture.observe(1600, false, false));
        assert!(!capture.observe(2000, false, false));
    }

    #[test]
    fn disabling_capture_resets_transient_state() {
        let mut capture = Capture::default();
        assert!(capture.observe(100, true, true));
        assert!(!capture.active(200, false));
        assert!(!capture.active(201, true));
    }

    #[test]
    fn exclude_from_capture_requires_supported_windows_build() {
        assert!(!supports_build(10, 18363));
        assert!(supports_build(10, 19041));
        assert!(supports_build(10, 26100));
    }

    #[test]
    fn recognizes_windows_clipping_apps_only() {
        assert!(is_snipping_app("ScreenClippingHost.exe"));
        assert!(is_snipping_app("snippingtool.EXE"));
        assert!(!is_snipping_app("ScreenshotEditor.exe"));
    }
}
