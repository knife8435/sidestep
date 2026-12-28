//! Theme colors in opaque ARGB, independent of any renderer.
use serde::{Deserialize, Serialize};

pub const FIELDS: [&str; 5] = ["Accent", "Background", "Panel", "Border", "Text"];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct CustomColors {
    pub accent: String,
    pub background: String,
    pub panel: String,
    pub border: String,
    pub text: String,
}

impl CustomColors {
    fn values(&self) -> [&String; 5] {
        [
            &self.accent,
            &self.background,
            &self.panel,
            &self.border,
            &self.text,
        ]
    }

    fn values_mut(&mut self) -> [&mut String; 5] {
        [
            &mut self.accent,
            &mut self.background,
            &mut self.panel,
            &mut self.border,
            &mut self.text,
        ]
    }

    pub fn validate(&mut self) {
        for value in self.values_mut() {
            *value = parse_hex(value).map(hex).unwrap_or_default();
        }
    }

    pub fn set(&mut self, field: usize, input: &str) -> bool {
        let Some(value) = self.values_mut().into_iter().nth(field) else {
            return false;
        };
        if input.trim().is_empty() {
            value.clear();
        } else if let Some(color) = parse_hex(input) {
            *value = hex(color);
        } else {
            return false;
        }
        true
    }

    pub fn input(&self, field: usize) -> &str {
        self.values().get(field).map_or("", |v| v.as_str())
    }
}

pub fn parse_hex(input: &str) -> Option<u32> {
    let digits = input.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16)
        .ok()
        .map(|rgb| 0xff00_0000 | rgb)
}

pub fn hex(color: u32) -> String {
    format!("#{:06X}", color & 0x00ff_ffff)
}

pub fn mix(from: u32, to: u32, percent: u32) -> u32 {
    let part = |shift: u32| -> u32 {
        let a = (from >> shift) & 255u32;
        let b = (to >> shift) & 255u32;
        ((a * (100 - percent) + b * percent + 50u32) / 100u32) << shift
    };
    0xff00_0000 | part(16) | part(8) | part(0)
}

pub fn luminance(color: u32) -> f64 {
    let channel = |shift| {
        let v = ((color >> shift) & 255u32) as f64 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

pub fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn readable(color: u32, surfaces: &[u32], ratio: f64) -> u32 {
    let score = |test| {
        surfaces
            .iter()
            .map(|&s| contrast(test, s))
            .fold(f64::INFINITY, f64::min)
    };
    if score(color) >= ratio {
        return color;
    }
    let black = 0xff00_0000;
    let white = 0xffff_ffff;
    let target = if score(black) >= score(white) {
        black
    } else {
        white
    };
    for amount in (5..100).step_by(5) {
        let candidate = mix(color, target, amount);
        if score(candidate) >= ratio {
            return candidate;
        }
    }
    // With one very light and one very dark surface, neither endpoint
    // necessarily works. A narrow interval of grays can still cover both.
    if score(target) < ratio {
        if let Some(gray) = (0..=255)
            .map(|level| 0xff00_0000 | (level * 0x0001_0101))
            .find(|&candidate| score(candidate) >= ratio)
        {
            return gray;
        }
    }
    target
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeColors {
    pub accent: u32,
    pub background: u32,
    pub panel: u32,
    pub border: u32,
    pub text: u32,
}

impl ThemeColors {
    fn sidestep(dark: bool) -> Self {
        // Pip's sticker rim, outline, and fur from assets/branding/logo.png.
        // Use a deeper fur shade on ivory to keep controls legible.
        if dark {
            Self {
                accent: 0xffffa346,
                background: 0xff241928,
                panel: 0xff382230,
                border: 0xff674651,
                text: 0xfffff8df,
            }
        } else {
            Self {
                accent: 0xffa63c25,
                background: 0xfffff8df,
                panel: 0xfffff0d0,
                border: 0xffdbc4a9,
                text: 0xff241928,
            }
        }
    }

    pub fn defaults(dark: bool) -> Self {
        if dark {
            Self {
                accent: 0xff7ddac2,
                background: 0xff1a1e21,
                panel: 0xff22272a,
                border: 0xff434c51,
                text: 0xffedf1f3,
            }
        } else {
            Self {
                accent: 0xff206a5a,
                background: 0xfff8faf9,
                panel: 0xffeef2f1,
                border: 0xffcbd4d2,
                text: 0xff202827,
            }
        }
    }

    pub fn resolve(
        mode: &str,
        dark: bool,
        custom: &CustomColors,
        sprite: Option<u32>,
        high_contrast: Option<(u32, u32)>,
    ) -> Self {
        if let Some((background, text)) = high_contrast {
            return Self {
                accent: text,
                background,
                panel: background,
                border: text,
                text,
            };
        }
        let mut theme = if mode == "System" {
            Self::sidestep(dark)
        } else {
            Self::defaults(dark)
        };
        if mode == "Custom" {
            let fields = [
                &mut theme.accent,
                &mut theme.background,
                &mut theme.panel,
                &mut theme.border,
                &mut theme.text,
            ];
            for (field, input) in fields.into_iter().zip(custom.values()) {
                if let Some(value) = parse_hex(input) {
                    *field = value;
                }
            }
        } else if mode == "Follow Sprite" {
            let Some(sprite) = sprite else { return theme };
            theme.accent = sprite;
            theme.background = mix(theme.background, sprite, if dark { 10 } else { 6 });
            theme.panel = mix(theme.panel, sprite, 13);
            theme.border = mix(theme.border, sprite, 25);
        }
        // Opposite extreme surfaces may have no shared readable foreground.
        // Pull the panel toward the background only as much as necessary.
        let preferred_text = readable(theme.text, &[theme.background], 4.5);
        if contrast(preferred_text, theme.panel) < 4.5 {
            for amount in (5..=100).step_by(5) {
                let panel = mix(theme.panel, theme.background, amount);
                if contrast(preferred_text, panel) >= 4.5 {
                    theme.panel = panel;
                    break;
                }
            }
        }
        let surfaces = [theme.background, theme.panel];
        theme.text = preferred_text;
        theme.accent = readable(theme.accent, &surfaces, 4.5);
        if surfaces.iter().any(|&s| contrast(theme.accent, s) < 4.5) {
            theme.accent = theme.text;
        }
        if matches!(mode, "Custom" | "Follow Sprite") {
            // These outlines also identify clickable buttons. A custom border
            // may match a surface exactly, including after panel adjustment.
            theme.border = readable(theme.border, &surfaces, 3.);
        }
        theme
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_digit_input_is_canonical_and_invalid_edits_are_non_destructive() {
        let mut colors = CustomColors::default();
        for good in ["#aBcDef", "aBCDEF", "  abcdef  "] {
            assert!(colors.set(0, good));
            assert_eq!(colors.input(0), "#ABCDEF");
        }
        for bad in [
            "#abc",
            "abc",
            "##ffffff",
            "#12345678",
            "0xA0B0C0",
            "１234",
            "#a bcde",
            "#xyz123",
        ] {
            assert!(!colors.set(0, bad));
            assert_eq!(colors.input(0), "#ABCDEF");
        }
        assert!(!colors.set(usize::MAX, "#112233"));
        assert!(colors.set(0, "  "));
        assert_eq!(colors, CustomColors::default());
    }

    #[test]
    fn custom_and_sprite_control_outlines_survive_extreme_palettes() {
        for dark in [false, true] {
            for color in [0xff000000, 0xff777777, 0xffffffff, 0xff00ff00, 0xffff00ff] {
                let custom = CustomColors {
                    accent: hex(color),
                    background: hex(color),
                    panel: hex(!color),
                    border: hex(color),
                    text: hex(color),
                };
                for mode in ["Custom", "Follow Sprite"] {
                    let t = ThemeColors::resolve(mode, dark, &custom, Some(color), None);
                    for surface in [t.background, t.panel] {
                        assert!(contrast(t.text, surface) >= 4.5, "{t:?}");
                        assert!(contrast(t.accent, surface) >= 4.5, "{t:?}");
                        assert!(contrast(t.border, surface) >= 3., "{mode} {t:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn readable_tones_cover_both_black_and_white_when_possible() {
        for ratio in [3., 4.5] {
            let surfaces = [0xff000000, 0xffffffff];
            let ink = readable(0xffffffff, &surfaces, ratio);
            for surface in surfaces {
                assert!(contrast(ink, surface) >= ratio, "{ink:x}");
            }
        }
    }

    #[test]
    fn custom_fields_validate_independently_and_reset() {
        let mut colors = CustomColors::default();
        for bad in ["12F", "#FF00FF00", "##FFFFFF", "#💛", "12345x"] {
            assert!(!colors.set(0, bad));
        }
        assert!(colors.set(0, " e57300 "));
        assert_eq!(colors.input(0), "#E57300");
        colors.text = "invalid".into();
        colors.validate();
        assert_eq!(colors.input(4), "");
        assert!(colors.set(0, ""));
        assert_eq!(colors, CustomColors::default());
    }

    #[test]
    fn sprite_fallback_custom_contrast_and_accessibility() {
        let colors = CustomColors {
            background: "#FFFFFF".into(),
            panel: "#000000".into(),
            text: "#FFFFFF".into(),
            accent: "#EEFFFF".into(),
            ..CustomColors::default()
        };
        for dark in [false, true] {
            let resolve =
                |mode, sprite, high| ThemeColors::resolve(mode, dark, &colors, sprite, high);
            assert_eq!(
                resolve("Follow Sprite", None, None),
                ThemeColors::defaults(dark)
            );
            let sprite = resolve("Follow Sprite", Some(0xffff8030), None);
            assert_ne!(sprite, resolve("Follow Sprite", Some(0xff3030ff), None));
            let custom = resolve("Custom", None, None);
            for theme in [sprite, custom] {
                for surface in [theme.background, theme.panel] {
                    assert!(contrast(theme.text, surface) >= 4.5);
                    assert!(contrast(theme.accent, surface) >= 4.5);
                }
            }
            let high = Some((0xff000000, 0xffff00ff));
            assert_eq!(
                resolve("Follow Sprite", Some(0xffff8030), high),
                resolve("Custom", None, high)
            );
        }
    }

    #[test]
    fn default_system_theme_uses_logo_colors_in_both_appearances() {
        let prefs = crate::config::Preferences::default();
        assert_eq!(prefs.theme, "System");
        for dark in [false, true] {
            let resolve = |mode, high| {
                ThemeColors::resolve(mode, dark, &prefs.custom_colors, Some(0xff00ff00), high)
            };
            let logo = resolve(&prefs.theme, None);
            assert_eq!(logo.background, if dark { 0xff241928 } else { 0xfffff8df });
            assert_eq!(logo.accent, if dark { 0xffffa346 } else { 0xffa63c25 });
            for surface in [logo.background, logo.panel] {
                assert!(contrast(logo.text, surface) >= 4.5);
                assert!(contrast(logo.accent, surface) >= 4.5);
            }
            let manual = if dark { "Dark" } else { "Light" };
            assert_eq!(resolve(manual, None), ThemeColors::defaults(dark));
            let high = Some((0xff000000, 0xffffffff));
            assert_eq!(resolve("System", high), resolve(manual, high));
        }
    }
}
