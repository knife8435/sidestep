//! Pure accessibility preference resolution used by the Win32 host.
//!
//! Keeping system flags as inputs makes the precedence and numeric bounds
//! testable without reading or changing the current Windows profile.

/// Clamp opacity to a visible, comfortable range. 35% leaves the pet
/// distinguishable against typical desktop backgrounds while still allowing
/// substantial transparency.
pub(crate) fn clamp_opacity(percent: i32) -> u8 {
    percent.clamp(35, 100) as u8
}

pub(crate) fn opacity_alpha(percent: i32) -> u8 {
    ((u16::from(clamp_opacity(percent)) * 255 + 50) / 100) as u8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContrastColors {
    pub background: u32,
    pub text: u32,
    pub selection: u32,
    pub selected_text: u32,
}

impl ContrastColors {
    pub fn fallback(dark: bool) -> Self {
        let (background, text) = if dark {
            (0xff00_0000, 0xffff_ffff)
        } else {
            (0xffff_ffff, 0xff00_0000)
        };
        Self {
            background,
            text,
            selection: text,
            selected_text: background,
        }
    }

    pub fn system() -> Self {
        use windows_sys::Win32::Graphics::Gdi::{
            GetSysColor, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
        };
        let color = |index| {
            let bgr = unsafe { GetSysColor(index) };
            0xff00_0000 | ((bgr & 255) << 16) | (bgr & 0xff00) | ((bgr >> 16) & 255)
        };
        Self {
            background: color(COLOR_WINDOW),
            text: color(COLOR_WINDOWTEXT),
            selection: color(COLOR_HIGHLIGHT),
            selected_text: color(COLOR_HIGHLIGHTTEXT),
        }
    }
}

/// Snapshot of the Windows preferences used by System mode. A failed Win32
/// query is represented as `false` so a missing preference cannot accidentally
/// enable a stronger visual effect than the OS currently requests.
pub(crate) use sidestep_core::platform::Accessibility as SystemPreferences;

/// Translate the raw Windows animation flag into the user-facing preference.
/// SPI_GETCLIENTAREAANIMATION reports whether animation is enabled, so its
/// inverse is the reduced-motion preference.
pub(crate) fn from_windows_flags(
    client_area_animation: Option<bool>,
    high_contrast: Option<bool>,
) -> SystemPreferences {
    SystemPreferences {
        reduced_motion: client_area_animation.is_some_and(|enabled| !enabled),
        high_contrast: high_contrast.unwrap_or(false),
    }
}

/// Read the Windows accessibility preferences without changing system state.
#[cfg(windows)]
pub(crate) fn system_preferences() -> SystemPreferences {
    if cfg!(test) {
        return SystemPreferences::default();
    }
    use std::{ffi::c_void, mem::size_of};
    use windows_sys::Win32::UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
        },
    };

    let mut animations_enabled = 0u32;
    let animation_ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut animations_enabled as *mut u32 as *mut c_void,
            0,
        )
    } != 0;

    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let contrast_ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size_of::<HIGHCONTRASTW>() as u32,
            &mut contrast as *mut HIGHCONTRASTW as *mut c_void,
            0,
        )
    } != 0;

    from_windows_flags(
        animation_ok.then_some(animations_enabled != 0),
        contrast_ok.then_some(contrast.dwFlags & HCF_HIGHCONTRASTON != 0),
    )
}

/// Non-Windows test/build targets have no Windows system preferences to read.
#[cfg(not(windows))]
pub(crate) fn system_preferences() -> SystemPreferences {
    SystemPreferences::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(mode: &str, system_enabled: bool) -> bool {
        from_windows_flags(Some(!system_enabled), None)
            .resolved(mode, "System")
            .reduced_motion
    }

    #[test]
    fn windows_contrast_has_priority_over_all_saved_modes() {
        let resolve_high_contrast = |mode: &str, flag| {
            from_windows_flags(None, Some(flag))
                .resolved("System", mode)
                .high_contrast
        };
        for mode in ["Off", "disabled", "On", "System", "unknown"] {
            assert!(resolve_high_contrast(mode, true));
        }
        assert!(resolve_high_contrast("On", false));
        assert!(!resolve_high_contrast("Off", false));
        assert!(!resolve_high_contrast("System", false));
    }

    #[test]
    fn explicit_modes_override_mock_system_preferences() {
        assert!(resolve("On", false));
        assert!(!resolve("Off", true));
        assert!(resolve(" enabled ", false));
        assert!(!resolve("DISABLED", true));
    }

    #[test]
    fn system_and_invalid_modes_follow_mock_system_preferences() {
        for mode in ["System", "", "unexpected"] {
            assert!(resolve(mode, true), "{mode:?}");
            assert!(!resolve(mode, false), "{mode:?}");
        }
    }

    #[test]
    fn opacity_is_kept_within_visible_bounds() {
        assert_eq!(clamp_opacity(i32::MIN), 35);
        assert_eq!(clamp_opacity(0), 35);
        assert_eq!(clamp_opacity(35), 35);
        assert_eq!(clamp_opacity(72), 72);
        assert_eq!(clamp_opacity(100), 100);
        assert_eq!(clamp_opacity(250), 100);
        assert_eq!(clamp_opacity(i32::MAX), 100);
        assert_eq!(opacity_alpha(0), 89);
        assert_eq!(opacity_alpha(50), 128);
        assert_eq!(opacity_alpha(100), 255);
    }

    #[test]
    fn windows_flags_are_converted_without_touching_the_host() {
        assert_eq!(
            from_windows_flags(Some(true), Some(false)),
            SystemPreferences {
                reduced_motion: false,
                high_contrast: false,
            }
        );
        assert_eq!(
            from_windows_flags(Some(false), Some(true)),
            SystemPreferences {
                reduced_motion: true,
                high_contrast: true,
            }
        );
        assert_eq!(from_windows_flags(None, None), SystemPreferences::default());
    }
}
