//! Sample the foreground window on the app's existing timer. The client
//! rectangle excludes the invisible resize borders of maximized windows.
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL},
    UI::WindowsAndMessaging::*,
};

pub(crate) fn covers_monitor(info: &WINDOWINFO, screen: &RECT) -> bool {
    let style = info.dwStyle;
    let client = info.rcClient;
    style & (WS_VISIBLE | WS_MINIMIZE | WS_CHILD) == WS_VISIBLE
        && !(style & WS_MAXIMIZE != 0 && style & WS_CAPTION == WS_CAPTION)
        && screen.right > screen.left
        && screen.bottom > screen.top
        && client.left <= screen.left
        && client.top <= screen.top
        && client.right >= screen.right
        && client.bottom >= screen.bottom
}

fn desktop(class: &[u16]) -> bool {
    [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
    ]
    .iter()
    .any(|name| name.encode_utf16().eq(class.iter().copied()))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub fullscreen: bool,
    pub executable: Option<String>,
}

/// Use the same foreground window for fullscreen and executable rules.
pub(crate) fn snapshot(check_fullscreen: bool, check_executable: bool) -> Snapshot {
    if cfg!(test) {
        return Snapshot::default();
    }
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() || window == GetDesktopWindow() || window == GetShellWindow() {
            return Snapshot::default();
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(window, &mut pid) == 0 || pid == 0 || pid == std::process::id()
        {
            return Snapshot::default();
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
        if len <= 0 || desktop(&class[..len as usize]) {
            return Snapshot::default();
        }

        let fullscreen = check_fullscreen && window_covers_monitor(window);
        let executable = check_executable.then(|| executable_name(pid)).flatten();
        if GetForegroundWindow() != window {
            return Snapshot::default();
        }
        Snapshot {
            fullscreen,
            executable,
        }
    }
}

fn window_covers_monitor(window: windows_sys::Win32::Foundation::HWND) -> bool {
    unsafe {
        let mut info = WINDOWINFO {
            cbSize: size_of::<WINDOWINFO>() as u32,
            ..Default::default()
        };
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let handle = MonitorFromWindow(window, MONITOR_DEFAULTTONULL);
        !handle.is_null()
            && GetWindowInfo(window, &mut info) != 0
            && GetMonitorInfoW(handle, &mut monitor) != 0
            && covers_monitor(&info, &monitor.rcMonitor)
    }
}

fn executable_name(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut path = [0u16; 32_768];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 || len == 0 || len as usize > path.len() {
            return None;
        }
        let full = String::from_utf16(&path[..len as usize]).ok()?;
        let leaf = full.rsplit(['\\', '/']).next()?;
        (!leaf.is_empty()).then(|| leaf.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_uses_the_whole_foreground_monitor() {
        let screen = RECT {
            left: -1920,
            top: -120,
            right: 0,
            bottom: 960,
        };
        let mut window = WINDOWINFO {
            dwStyle: WS_VISIBLE | WS_POPUP,
            rcClient: screen,
            ..Default::default()
        };
        assert!(covers_monitor(&window, &screen));
        window.rcClient.right += 1920; // Spanning both monitors.
        assert!(covers_monitor(&window, &screen));
        window.rcClient.bottom -= 40; // Only covers the work area.
        assert!(!covers_monitor(&window, &screen));
        window.rcClient = screen;
        window.dwStyle |= WS_MAXIMIZE;
        assert!(covers_monitor(&window, &screen));
        window.dwStyle |= WS_CAPTION;
        assert!(!covers_monitor(&window, &screen));
        for style in [0, WS_VISIBLE | WS_MINIMIZE, WS_VISIBLE | WS_CHILD] {
            window.dwStyle = style;
            assert!(!covers_monitor(&window, &screen));
        }
    }

    #[test]
    fn shell_surfaces_are_not_presentations() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
        ] {
            assert!(desktop(&class.encode_utf16().collect::<Vec<_>>()));
        }
        assert!(!desktop(&"Player".encode_utf16().collect::<Vec<_>>()));
        assert_eq!(snapshot(true, true), Snapshot::default());
    }
}
