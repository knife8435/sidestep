//! Best-effort screenshot suppression for Windows' built-in screen clipping
//! UI. A short key grace hides before its selector is fully initialized.
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

const PROBE_MS: u64 = 150;
const STARTUP_GRACE_MS: u64 = 1100;
const RESTORE_GRACE_MS: u64 = 300;

#[derive(Default)]
pub(crate) struct Capture {
    next_probe: u64,
    pending_until: u64,
    restore_until: u64,
    selecting: bool,
    shortcut_down: bool,
    // Inspect the process image only when the foreground process changes.
    foreground: Option<(u32, bool)>,
}

impl Capture {
    /// Manual Hide pauses probes. Preserve any unexpired shortcut or
    /// dismissal grace and resample the foreground on the first Show tick.
    pub(crate) fn pause(&mut self) {
        self.selecting = false;
        self.next_probe = 0;
        self.foreground = None;
    }

    pub(crate) fn active(&mut self, now: u64, enabled: bool) -> bool {
        if !enabled {
            *self = Self::default();
            return false;
        }
        if cfg!(test) {
            return self.hidden_at(now);
        }
        let shortcut = screenshot_shortcut();
        let selector = if now >= self.next_probe || (shortcut && !self.shortcut_down) {
            self.next_probe = now.saturating_add(PROBE_MS);
            screen_selector(&mut self.foreground)
        } else {
            self.selecting
        };
        self.observe(now, shortcut, selector)
    }

    pub(crate) fn observe(&mut self, now: u64, shortcut: bool, selector: bool) -> bool {
        if shortcut && !self.shortcut_down {
            self.pending_until = now.saturating_add(STARTUP_GRACE_MS);
        }
        self.shortcut_down = shortcut;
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
        // Print Screen includes Alt+Print Screen. Win+Shift+R starts the
        // recording selector and is not a screenshot shortcut.
        is_screenshot_shortcut(
            down(VK_SNAPSHOT),
            down(VK_LWIN) || down(VK_RWIN),
            down(VK_SHIFT),
            down(VK_S),
        )
    }
}

fn is_screenshot_shortcut(print_screen: bool, windows: bool, shift: bool, s: bool) -> bool {
    print_screen || (windows && shift && s)
}

fn screen_selector(cache: &mut Option<(u32, bool)>) -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        // Snipping Tool's normal editor is not a monitor-covering selector.
        if hwnd.is_null()
            || hwnd == GetDesktopWindow()
            || hwnd == GetShellWindow()
            || GetWindowThreadProcessId(hwnd, &mut pid) == 0
            || pid == 0
            || pid == std::process::id()
            || !crate::fullscreen::window_covers_monitor(hwnd)
        {
            *cache = None;
            return false;
        }
        selector_for_process(cache, pid, crate::fullscreen::executable_name)
            && GetForegroundWindow() == hwnd
    }
}

fn selector_for_process(
    cache: &mut Option<(u32, bool)>,
    pid: u32,
    lookup: impl FnOnce(u32) -> Option<String>,
) -> bool {
    if cache.is_none_or(|(id, _)| id != pid) {
        // A transient access failure tells us nothing about later probes.
        *cache = lookup(pid).map(|name| (pid, is_snipping_app(&name)));
    }
    matches!(cache, Some((_, true)))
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inaccessible_process_is_retried_and_recorders_never_match() {
        let mut cache = None;
        assert!(!selector_for_process(&mut cache, 4, |_| None));
        assert!(selector_for_process(&mut cache, 4, |_| Some(
            "ScreenSketch.exe".into()
        )));
        assert!(selector_for_process(&mut cache, 4, |_| panic!(
            "redundant query"
        )));
        assert!(!selector_for_process(&mut cache, 5, |_| Some(
            "obs64.exe".into()
        )));
        assert!(!selector_for_process(&mut cache, 6, |_| Some(
            "Teams.exe".into()
        )));
    }

    #[test]
    fn pausing_probes_does_not_extend_grace_or_cache_the_last_selector() {
        let mut capture = Capture::default();
        assert!(capture.observe(10, true, false));
        capture.pause();
        assert!(capture.observe(1109, true, false));
        assert!(!capture.observe(1110, true, false));
        assert!(capture.observe(1200, false, true));
        assert!(capture.observe(1210, false, false));
        capture.next_probe = 1350;
        capture.foreground = Some((4, true));
        capture.pause();
        assert_eq!(capture.next_probe, 0);
        assert_eq!(capture.foreground, None);
        assert!(capture.active(1509, true));
        assert!(!capture.active(1510, true));
    }

    #[test]
    fn held_key_cannot_keep_renewing_grace_after_cancel() {
        let mut capture = Capture::default();
        assert!(capture.observe(100, true, false));
        assert!(capture.observe(200, true, true));
        assert!(capture.observe(300, true, false));
        assert!(!capture.observe(600, true, false));
        assert!(!capture.observe(650, false, false));
        assert!(capture.observe(700, true, false));
        assert!(capture.observe(800, false, true));
        assert!(capture.observe(810, false, false));
        assert!(capture.observe(900, true, false));
        assert!(capture.observe(1100, true, false));
        assert!(!capture.observe(2000, true, false));
    }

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
    fn detects_print_screen_and_windows_selection_shortcuts_only() {
        assert!(is_screenshot_shortcut(true, false, false, false));
        assert!(is_screenshot_shortcut(true, true, false, false));
        assert!(is_screenshot_shortcut(false, true, true, true));
        assert!(!is_screenshot_shortcut(false, true, true, false));
        assert!(!is_screenshot_shortcut(false, false, true, true));
    }

    #[test]
    fn recognizes_windows_clipping_apps_only() {
        assert!(is_snipping_app("ScreenClippingHost.exe"));
        assert!(is_snipping_app("snippingtool.EXE"));
        assert!(!is_snipping_app("ScreenshotEditor.exe"));
    }
}
