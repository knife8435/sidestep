use sidestep_core::colors::{luminance, mix, readable, CustomColors, ThemeColors};
use std::ptr::null_mut;

use windows_sys::core::w;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

pub fn is_dark(mode: &str) -> bool {
    if mode.eq_ignore_ascii_case("Dark") {
        return true;
    }
    if mode.eq_ignore_ascii_case("Light") {
        return false;
    }
    let mut light = 1u32;
    let mut size = size_of_val(&light) as u32;
    // If Windows has no preference or the registry is unavailable use Light.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut size,
        ) == 0
            && light == 0
    }
}

pub fn alpha(c: u32, a: u8) -> u32 {
    (c & 0x00ff_ffff) | ((a as u32) << 24)
}

pub fn colorref(c: u32) -> u32 {
    (c & 0xff00) | ((c & 0xff) << 16) | ((c >> 16) & 0xff)
}

pub fn accent(state: &str) -> u32 {
    match state {
        "needs_approval" | "interrupted" => 0xffffc164,
        "done" => 0xff69e5a7,
        "error" => 0xffff897a,
        "editing" | "running" => 0xffbaa8ff,
        _ => 0xff7ddbf3,
    }
}

/// Colors are stored as ARGB. Convert to COLORREF for native controls.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub paper: u32,
    pub card: u32,
    pub text: u32,
    pub muted: u32,
    pub line: u32,
    pub green: u32,
    pub press: u32,
    pub mint: u32,
    pub soft: u32,
    pub edge: u32,
    pub red: u32,
    pub pale: u32,
    pub on_green: u32,
    pub track: u32,
    pub hover: u32,
    pub close_hover: u32,
    pub border: u32,
    pub focus: u32,
}

impl Palette {
    pub fn with_contrast(
        dark: bool,
        contrast: Option<crate::accessibility::ContrastColors>,
    ) -> Self {
        let Some(c) = contrast else {
            return Self::new(dark);
        };
        Self {
            dark,
            paper: c.background,
            card: c.background,
            text: c.text,
            muted: c.text,
            line: c.text,
            green: c.text,
            press: c.text,
            mint: c.background,
            soft: c.background,
            edge: c.text,
            red: c.text,
            pale: c.text,
            on_green: c.background,
            track: c.text,
            hover: c.background,
            close_hover: c.background,
            border: c.text,
            focus: c.text,
        }
    }

    pub fn resolve(
        mode: &str,
        dark: bool,
        custom: &CustomColors,
        sprite: Option<u32>,
        contrast: Option<crate::accessibility::ContrastColors>,
    ) -> Self {
        if contrast.is_some() {
            return Self::with_contrast(dark, contrast);
        }
        let theme = ThemeColors::resolve(mode, dark, custom, sprite, None);
        let ThemeColors {
            accent,
            background,
            panel,
            border,
            text,
        } = theme;
        let tint = |amount| {
            let color = mix(panel, accent, amount);
            if sidestep_core::colors::contrast(text, color) >= 4.5
                && sidestep_core::colors::contrast(accent, color) >= 4.5
            {
                color
            } else {
                panel
            }
        };
        let mint = tint(12);
        let hover = tint(8);
        let close_hover = tint(10);
        let surfaces = [background, panel, mint, hover, close_hover];
        let foreground = |color| {
            let candidate = readable(color, &surfaces, 4.5);
            if surfaces
                .iter()
                .all(|&s| sidestep_core::colors::contrast(candidate, s) >= 4.5)
            {
                candidate
            } else {
                text
            }
        };
        let dark = luminance(background) < 0.19;
        let track = readable(border, &[background, panel], 3.);
        // A transparent idle frame uses the default theme's decorative
        // border. Follow Sprite also uses that border on interactive controls.
        let border = if mode == "Follow Sprite" {
            track
        } else {
            border
        };
        Self {
            dark,
            paper: background,
            card: panel,
            text,
            muted: foreground(mix(text, background, 30)),
            line: border,
            green: accent,
            press: foreground(mix(accent, text, 20)),
            mint,
            soft: panel,
            edge: accent,
            red: foreground(if dark { 0xfff5a8a1 } else { 0xff9d3935 }),
            pale: foreground(mix(text, background, 36)),
            on_green: readable(background, &[accent], 4.5),
            track,
            hover,
            close_hover,
            border,
            focus: accent,
        }
    }

    pub fn new(dark: bool) -> Self {
        let color = |light, night| 0xff00_0000u32 | if dark { night } else { light };
        Self {
            dark,
            paper: color(0xf8f9f5, 0x151d1c),
            card: color(0xffffff, 0x1e2a27),
            text: color(0x1b2e2b, 0xe9f3ed),
            muted: color(0x576c65, 0xafc4ba),
            line: color(0xdee5de, 0x3e504a),
            green: color(0x126f56, 0x76dfb8),
            press: color(0x0d5846, 0x9feccf),
            mint: color(0xe1f3e9, 0x234a3e),
            soft: color(0xeaefe8, 0x2e3e39),
            edge: color(0x80bfa4, 0x539b80),
            red: color(0xa53828, 0xffa697),
            pale: color(0x677a72, 0x899f96),
            on_green: color(0xffffff, 0x0c2e25),
            track: color(0x9faea6, 0x576c62),
            hover: color(0xf7f9f7, 0x384b45),
            close_hover: color(0xffe3db, 0x572f29),
            border: color(0xc3cfc6, 0x455952),
            focus: color(0x258bca, 0x70cbf9),
        }
    }
}
