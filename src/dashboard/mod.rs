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
use sidestep_core::{colors::CustomColors, config::BubbleDuration};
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
    pub app_rules_enabled: bool,
    pub work_timeout_minutes: u32,
    pub summon_pause_ms: u32,
    pub reduced_motion: String,
    pub motion_reduced: bool,
    pub pet_opacity: i32,
    pub clear_on_hover: bool,
    pub high_contrast: String,
    pub contrast: Option<crate::accessibility::ContrastColors>,
    pub hotkeys: [String; 2],
    pub hotkey_conflicts: [bool; 2],
    pub theme: String,
    pub custom_colors: CustomColors,
    pub theme_sample: Option<u32>,
    // A custom panel can be dark even when the desktop bubble uses light colors.
    pub bubble_dark: bool,
    pub language: String,
    pub bubble_duration: BubbleDuration,
    pub steady_bubble_colors: bool,
    pub labels: bool,
    pub speech_bubbles: bool,
    pub state_only_captions: bool,
    pub listening: bool,
    pub port: u16,
    pub linked: [bool; 3],
    pub native_received: [bool; 3],
    pub codex_details: bool,
    pub activity: Option<crate::activity::Activity>,
    pub bubble_activity: Option<crate::activity::Activity>,
    pub auto_update: bool,
    pub update_busy: bool,
    pub update_status: String,
    pub update_action: Option<&'static str>,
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
    ToggleAppRules,
    CycleWorkTimeout,
    CycleSummonPause,
    ToggleReducedMotion,
    ToggleClearOnHover,
    ToggleHighContrast,
    SetOpacity(i32),
    AddAppRule,
    RemoveAppRule(String),
    SetHotkey(usize, String),
    ToggleLabels,
    ToggleStateOnly,
    ToggleSteadyColors,
    SetActivityStyle { labels: bool, bubbles: bool },
    ToggleApi,
    SetSpace(i32),
    SetSpeed(i32),
    SetDelay(i32),
    SetSize(i32),
    FinishResize,
    SetPort(u16),
    Dock(i32),
    MoveHome(i32, i32),
    Theme(&'static str),
    Language(&'static str),
    SetCustomColor(usize, String),
    ResetColors,
    SetBubbleDuration(BubbleDuration),
    AddCodexDetails,
    CheckUpdates,
    DownloadUpdate,
    ToggleAutoUpdate,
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
