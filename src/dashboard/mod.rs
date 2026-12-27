//! Native settings panel. Window messages enqueue host actions, leaving the
//! overlay and event loop free of UI borrows, including during modal dialogs.

mod controls;
mod drop_target;
mod ink;
mod native;
mod paint;
pub(crate) mod theme;
mod window;

use crate::sprites::{Book, PetEntry};
#[cfg(test)]
use ink::{bubble, caption};
pub use ink::{bubble_with_sprite_color, caption_with_contrast};
use std::path::PathBuf;
pub use theme::is_dark;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

#[derive(Default, Clone)]
pub struct View {
    pub pets: Vec<PetEntry>,
    pub selected: String,
    pub visible: bool,
    pub dodge: bool,
    pub space: i32,
    pub speed: i32,
    pub delay: i32,
    pub size: i32,
    pub dock: i32,
    pub run_at_startup: bool,
    pub auto_hide: bool,
    pub hide_capture: bool,
    pub battery_saver: bool,
    pub app_hide_rules: Vec<String>,
    pub reduced_motion: String,
    pub pet_opacity: i32,
    pub high_contrast: String,
    pub contrast: Option<crate::accessibility::ContrastColors>,
    pub hotkeys: [String; 2],
    pub hotkey_conflicts: [bool; 2],
    pub theme: String,
    pub labels: bool,
    pub speech_bubbles: bool,
    pub listening: bool,
    pub port: u16,
    pub linked: [bool; 3],
    pub activity: Option<crate::activity::Activity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Closed,
    Resume,
    Toggle,
    ToggleDodge,
    ToggleStartup,
    ToggleFullscreen,
    ToggleCapture,
    ToggleBatterySaver,
    ToggleReducedMotion,
    ToggleHighContrast,
    SetOpacity(i32),
    AddAppRule,
    RemoveAppRule(String),
    SetHotkey(usize, String),
    ToggleLabels,
    SetActivityStyle { labels: bool, bubbles: bool },
    ToggleApi,
    SetSpace(i32),
    SetSpeed(i32),
    SetDelay(i32),
    SetSize(i32),
    FinishResize,
    SetPort(u16),
    Dock(i32),
    Theme(&'static str),
    Select(String),
    Refresh,
    BrowseFile,
    ImportMenu(i32, i32),
    PetMenu(String, i32, i32),
    Import(PathBuf),
    Petdex,
    ReadLinks,
    Connect(usize),
    CopyEndpoint,
    Signal(&'static str),
    MoreTools,
    Quit,
}

pub struct Dashboard(std::rc::Rc<window::Panel>);

impl Dashboard {
    pub fn new(icon: HICON, wake: HWND, wake_msg: u32) -> Result<Self, String> {
        window::Panel::new(icon, wake, wake_msg).map(Self)
    }

    pub fn show(&self) {
        self.0.show();
    }

    pub fn close(&self) {
        self.0.close();
    }

    pub fn hwnd(&self) -> HWND {
        self.0.hwnd()
    }

    pub fn is_open(&self) -> bool {
        self.0.is_open()
    }

    pub fn take_actions(&self) -> Vec<Action> {
        self.0.take_actions()
    }

    pub fn notify(&self, text: &str, warning: bool) {
        self.0.notify(text, warning);
    }

    /// Registered shortcuts reach the app as WM_HOTKEY instead of WM_KEYDOWN.
    pub fn record_registered(&self, binding: String) -> bool {
        self.0.record_registered(binding)
    }

    pub fn sync(&self, view: View) {
        self.0.sync(view);
    }

    /// Returns true while the preview needs fast timer ticks.
    pub fn preview(&self, book: &Book, now_ms: u64, dt: f64, reduced_motion: bool) -> bool {
        self.0.preview(book, now_ms, dt, reduced_motion)
    }
}

#[cfg(test)]
mod tests;
