//! Win32 desktop implementation of the portable backend contract.
use crate::{
    accessibility, battery, capture::Capture, fullscreen, hotkeys::Hotkeys, layer::Layer,
    menu::Tray,
};
use sidestep_core::platform::{
    Accessibility, Foreground, OverlayImage, OverlayRect, PlatformBackend,
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::HICON};

pub(crate) struct Win32Backend {
    pub(crate) capture: Capture,
    pub(crate) hotkeys: Hotkeys,
    tray: Tray,
}

impl Win32Backend {
    pub fn new(receiver: HWND, icon: HICON) -> Self {
        Self {
            capture: Capture::default(),
            hotkeys: Hotkeys::new(receiver),
            tray: Tray::new(receiver, icon),
        }
    }

    pub fn hotkey_action(&self, w: usize, l: isize) -> Option<usize> {
        self.hotkeys.action(w, l)
    }
}

impl PlatformBackend for Win32Backend {
    type Overlay = Layer;

    fn create_overlay(&self, title: &str) -> Result<Self::Overlay, String> {
        Layer::new(title)
    }

    fn draw_overlay(
        &self,
        overlay: &mut Self::Overlay,
        image: OverlayImage<'_>,
        rect: OverlayRect,
        sharp: bool,
        opacity: u8,
    ) -> Result<(), String> {
        overlay.draw_image(image, rect, sharp, opacity)
    }

    fn hide_overlay(&self, overlay: &mut Self::Overlay) {
        overlay.hide();
    }

    fn set_interactive(&self, overlay: &mut Self::Overlay, interactive: bool) {
        overlay.interactive(interactive);
    }

    fn release_pointer(&self, overlay: &Self::Overlay) {
        overlay.release();
    }

    fn foreground(&self, fullscreen: bool, executable: bool) -> Foreground {
        fullscreen::snapshot(fullscreen, executable)
    }

    fn capture_active(&mut self, now_ms: u64, enabled: bool) -> bool {
        self.capture.active(now_ms, enabled)
    }

    fn on_battery(&self) -> bool {
        battery::unplugged()
    }

    fn accessibility(&self) -> Accessibility {
        accessibility::system_preferences()
    }

    fn set_hotkey(&mut self, slot: usize, binding: &str) -> Result<(), &'static str> {
        self.hotkeys.set(slot, binding)
    }

    fn hotkey_bound(&self, slot: usize) -> bool {
        self.hotkeys.bound(slot)
    }

    fn refresh_tray(&self) {
        self.tray.add();
    }

    fn tray_tip(&mut self, detail: Option<&str>) {
        self.tray.tip(detail);
    }
}
