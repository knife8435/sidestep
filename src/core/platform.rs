//! Desktop capabilities shared by the native hosts. The core does not depend
//! on any window handles, graphics framework, or desktop message loop.
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    ManualHide,
    Screenshot,
    Fullscreen,
    AppRule,
    #[default]
    Idle,
}

impl Visibility {
    pub fn draws(self) -> bool {
        self == Self::Idle
    }

    /// Only temporary suppression replaces the normal pet row.
    pub fn reason_key(self) -> Option<&'static str> {
        match self {
            Self::Screenshot => Some("Hidden during screenshot"),
            Self::Fullscreen => Some("Hidden in fullscreen"),
            Self::AppRule => Some("Hidden by app rule"),
            Self::ManualHide | Self::Idle => None,
        }
    }
}

/// Order simultaneous reasons without allowing a temporary reason to
/// overwrite the user's requested visibility.
pub fn resolve_visibility(
    manually_visible: bool,
    capturing: bool,
    fullscreen: bool,
    app_rule_hides: bool,
) -> Visibility {
    if !manually_visible {
        Visibility::ManualHide
    } else if capturing {
        Visibility::Screenshot
    } else if fullscreen {
        Visibility::Fullscreen
    } else if app_rule_hides {
        Visibility::AppRule
    } else {
        Visibility::Idle
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Foreground {
    pub fullscreen: bool,
    pub executable: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accessibility {
    pub reduced_motion: bool,
    pub high_contrast: bool,
}

impl Accessibility {
    /// Reduced motion can be explicitly disabled. System contrast colors,
    /// when requested by the OS, must remain readable in every app theme.
    pub fn resolved(self, reduced_motion: &str, high_contrast: &str) -> Self {
        fn resolve(mode: &str, system: bool) -> bool {
            match mode.trim().to_ascii_lowercase().as_str() {
                "on" | "enabled" | "true" => true,
                "off" | "disabled" | "false" => false,
                _ => system,
            }
        }
        Self {
            reduced_motion: resolve(reduced_motion, self.reduced_motion),
            high_contrast: self.high_contrast || resolve(high_contrast, false),
        }
    }
}

/// Width, height and bytes of a tightly packed top-down premultiplied BGRA image.
#[derive(Clone, Copy)]
pub struct OverlayImage<'a> {
    pub width: i32,
    pub height: i32,
    pub bgra: &'a Arc<[u8]>,
}

impl OverlayImage<'_> {
    pub fn valid(self) -> bool {
        (1..=8192).contains(&self.width)
            && (1..=8192).contains(&self.height)
            && self.bgra.len() == self.width as usize * self.height as usize * 4
    }
}

/// Position and extent in the host's desktop coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// UI-thread backend. Window resources must be dropped on their creating
/// thread and before their native connection or message receiver.
pub trait PlatformBackend {
    type Overlay;

    fn create_overlay(&self, title: &str) -> Result<Self::Overlay, String>;
    fn draw_overlay(
        &self,
        overlay: &mut Self::Overlay,
        image: OverlayImage<'_>,
        rect: OverlayRect,
        sharp: bool,
        opacity: u8,
    ) -> Result<(), String>;
    fn hide_overlay(&self, overlay: &mut Self::Overlay);
    fn set_interactive(&self, overlay: &mut Self::Overlay, interactive: bool);
    fn release_pointer(&self, overlay: &Self::Overlay);
    /// Only query process details if requested by the caller.
    fn foreground(&self, fullscreen: bool, executable: bool) -> Foreground;
    /// Active screenshot UI or a short screenshot shortcut transition.
    fn capture_active(&mut self, now_ms: u64, enabled: bool) -> bool;
    fn on_battery(&self) -> bool;
    fn accessibility(&self) -> Accessibility;
    fn set_hotkey(&mut self, slot: usize, binding: &str) -> Result<(), &'static str>;
    fn hotkey_bound(&self, slot: usize) -> bool;
    fn refresh_tray(&self);
    fn tray_tip(&mut self, detail: Option<&str>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        capturing: bool,
        foreground: Foreground,
        battery: bool,
        accessibility: Accessibility,
    }

    impl PlatformBackend for Mock {
        type Overlay = bool;
        fn create_overlay(&self, _: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn draw_overlay(
            &self,
            visible: &mut bool,
            _: OverlayImage<'_>,
            _: OverlayRect,
            _: bool,
            _: u8,
        ) -> Result<(), String> {
            *visible = true;
            Ok(())
        }
        fn hide_overlay(&self, visible: &mut bool) {
            *visible = false;
        }
        fn set_interactive(&self, _: &mut bool, _: bool) {}
        fn release_pointer(&self, _: &bool) {}
        fn foreground(&self, fullscreen: bool, executable: bool) -> Foreground {
            Foreground {
                fullscreen: fullscreen && self.foreground.fullscreen,
                executable: self.foreground.executable.clone().filter(|_| executable),
            }
        }
        fn capture_active(&mut self, _: u64, enabled: bool) -> bool {
            enabled && self.capturing
        }
        fn on_battery(&self) -> bool {
            self.battery
        }
        fn accessibility(&self) -> Accessibility {
            self.accessibility
        }
        fn set_hotkey(&mut self, _: usize, _: &str) -> Result<(), &'static str> {
            Ok(())
        }
        fn hotkey_bound(&self, _: usize) -> bool {
            false
        }
        fn refresh_tray(&self) {}
        fn tray_tip(&mut self, _: Option<&str>) {}
    }

    fn reason(host: &mut impl PlatformBackend, visible: bool, rules: &[String]) -> Visibility {
        let focus = host.foreground(true, !rules.is_empty());
        resolve_visibility(
            visible,
            host.capture_active(0, visible),
            focus.fullscreen,
            crate::app_rules::hides_foreground(focus.executable.as_deref(), rules),
        )
    }

    #[test]
    fn all_visibility_masks_gate_both_overlay_layers() {
        let host = Mock::default();
        let mut layers = [
            host.create_overlay("Pet").unwrap(),
            host.create_overlay("Bubble").unwrap(),
        ];
        let pixel = Arc::from([0u8; 4]);
        let image = OverlayImage {
            width: 1,
            height: 1,
            bgra: &pixel,
        };
        let rect = OverlayRect {
            x: -100,
            y: -50,
            width: 1,
            height: 1,
        };
        for mask in 0..16u8 {
            let status =
                resolve_visibility(mask & 8 == 0, mask & 4 != 0, mask & 2 != 0, mask & 1 != 0);
            let expected = match mask {
                0 => Visibility::Idle,
                1 => Visibility::AppRule,
                2..=3 => Visibility::Fullscreen,
                4..=7 => Visibility::Screenshot,
                _ => Visibility::ManualHide,
            };
            assert_eq!(status, expected);
            assert_eq!(
                status.reason_key(),
                match mask {
                    1 => Some("Hidden by app rule"),
                    2..=3 => Some("Hidden in fullscreen"),
                    4..=7 => Some("Hidden during screenshot"),
                    _ => None,
                }
            );
            for layer in &mut layers {
                if status.draws() {
                    host.draw_overlay(layer, image, rect, false, 255).unwrap();
                } else {
                    host.hide_overlay(layer);
                }
                assert_eq!(*layer, mask == 0);
            }
        }
    }

    #[test]
    fn rapid_capture_and_rule_changes_leave_manual_hide_in_force() {
        let mut host = Mock::default();
        let rules = ["editor".into()];
        for _ in 0..10 {
            host.foreground = Foreground {
                fullscreen: true,
                executable: Some("editor".into()),
            };
            assert_eq!(reason(&mut host, true, &rules), Visibility::Fullscreen);
            for (fullscreen, capture) in
                [(true, false), (false, false), (false, true), (false, false)]
            {
                host.foreground.fullscreen = fullscreen;
                host.capturing = capture;
                assert_eq!(reason(&mut host, false, &rules), Visibility::ManualHide);
            }
            assert_eq!(reason(&mut host, true, &rules), Visibility::AppRule);
            assert!(reason(&mut host, true, &[]).draws());
            assert_eq!(reason(&mut host, true, &rules), Visibility::AppRule);
            host.foreground.executable = None;
            assert!(reason(&mut host, true, &rules).draws());
            assert!(!reason(&mut host, false, &rules).draws());
        }
    }

    #[test]
    fn rapidly_changing_focus_dpi_and_monitor_keep_motion_and_hide_independent() {
        use crate::motion::Motion;
        let mut host = Mock::default();
        let mut motion = Motion::default();
        let rules = ["editor".into()];
        let mut visible = true;
        let mut seed = 0x51de_57e9_u32;
        let (mut left, mut right, mut scale) = (0., 0., 1.);
        for tick in 0..20_000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            if seed & 0x1000 != 0 {
                visible = !visible;
            }
            host.capturing = seed & 0x2000 != 0;
            host.foreground.fullscreen = seed & 0x4000 != 0;
            host.foreground.executable = (seed & 0x8000 != 0).then(|| "Editor.exe".into());
            let status = reason(&mut host, visible, &rules);
            assert_eq!(status == Visibility::ManualHide, !visible);
            assert_eq!(status.draws(), visible && seed & 0xe000 == 0);
            if tick % 13 == 0 {
                scale = [0.75, 1., 1.25, 1.5, 2., 3.][(seed >> 16) as usize % 6];
                left = f64::from((seed >> 20) as i32 - 2048) * 4.;
                right = left + f64::from(seed % 4096);
                motion.reset(left + 112. * scale, left, right);
            }
            if status.draws() {
                motion.step(
                    0.033,
                    motion.x,
                    0.,
                    40. * scale,
                    50. * scale,
                    56. * scale,
                    0.25,
                    150,
                );
            }
            assert!((left..=right).contains(&motion.x));
        }
    }

    #[test]
    fn system_high_contrast_survives_manual_off_but_motion_can_be_overridden() {
        let flags = Accessibility {
            reduced_motion: true,
            high_contrast: true,
        };
        for mode in ["Off", " disabled ", "FALSE"] {
            let resolved = flags.resolved(mode, mode);
            assert!(!resolved.reduced_motion);
            assert!(resolved.high_contrast);
        }
        for mode in ["System", "unknown", ""] {
            assert_eq!(flags.resolved(mode, mode), flags);
        }
        for mode in ["On", " enabled ", "TRUE"] {
            assert_eq!(Accessibility::default().resolved(mode, mode), flags);
        }
    }

    #[test]
    fn simultaneous_signals_are_arbitrated_in_priority_order() {
        let mut host = Mock {
            capturing: true,
            foreground: Foreground {
                fullscreen: true,
                executable: Some("EDITOR.exe".into()),
            },
            battery: true,
            accessibility: Accessibility {
                reduced_motion: true,
                high_contrast: true,
            },
        };
        let rules = ["Editor".into()];
        assert_eq!(reason(&mut host, false, &rules), Visibility::ManualHide);
        assert_eq!(reason(&mut host, true, &rules), Visibility::Screenshot);
        host.capturing = false;
        assert_eq!(reason(&mut host, true, &rules), Visibility::Fullscreen);
        host.foreground.fullscreen = false;
        assert_eq!(reason(&mut host, true, &rules), Visibility::AppRule);
        host.foreground.executable = None;
        assert!(reason(&mut host, true, &rules).draws());
        assert!(!reason(&mut host, false, &rules).draws());
        assert!(host.on_battery());
        assert!(host.accessibility().reduced_motion);
        assert!(host.accessibility().high_contrast);
    }
}
