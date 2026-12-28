//! These tests use a hidden settings HWND, no global input, client settings
//! or user profiles. Set SIDESTEP_RENDER_DIR to export the comparison PNGs.

use super::{
    caption,
    controls::{
        app_rule_row, Control, Control::*, Edit, Number, Page, Rect, Ui, DODGE_SLIDERS, H, SIDEBAR,
        THEMES, W,
    },
    ink::Painter,
    theme::{is_dark, Palette},
    Action, Dashboard, View,
};
use crate::sprites::PetEntry;
use sidestep_core::{config::BubbleDuration as DurationMode, i18n};
use std::{
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::GdiPlus as gp,
        System::{
            Memory::*,
            Ole::{OleInitialize, OleUninitialize},
        },
        UI::{
            Controls::{EM_GETSEL, EM_SETSEL},
            Input::KeyboardAndMouse::*,
            Shell::DROPFILES,
            WindowsAndMessaging::*,
        },
    },
};

fn example(theme: &str) -> View {
    View {
        pets: vec![PetEntry::pip()],
        selected: "pip".into(),
        visible: true,
        pet_opacity: 100,
        auto_hide: true,
        hide_capture: true,
        battery_saver: true,
        app_rules_enabled: true,
        work_timeout_minutes: 5,
        summon_pause_ms: 700,
        dodge: true,
        space: 56,
        speed: 100,
        delay: 1500,
        size: 112,
        dock: 2,
        theme: theme.into(),
        bubble_dark: theme == "Dark",
        language: "System".into(),
        labels: true,
        port: 47321,
        ..Default::default()
    }
}

fn layout(page: Page, view: &View) -> Ui {
    let mut ui = Ui::new();
    ui.page = page;
    ui.view = view.clone();
    ui.layout();
    ui
}

#[test]
fn numeric_rules_and_layout() {
    use Number::*;
    for (n, text, sep, expected) in [
        (Speed, "+139", '.', Some(139)),
        (Space, "-8", '.', Some(0)),
        (Speed, "12.7", '.', None),
        (Speed, "1e2", '.', None),
        (Speed, "NaN", '.', None),
        (Delay, ".3", '.', Some(300)),
        (Delay, "1,236", ',', Some(1236)),
        (Delay, "1.2575", ',', Some(1258)),
        (Delay, "1.0004", '.', Some(1000)),
        (Delay, "1,234", '.', None),
        (Delay, "..", '.', None),
        (Size, "", '.', None),
        (Port, "0", '.', Some(1)),
        (Port, "99999999", '.', Some(65535)),
        (Opacity, "5", '.', Some(35)),
        (Opacity, "73", '.', Some(73)),
        (Opacity, "150", '.', Some(100)),
        (Opacity, "40.5", '.', None),
    ] {
        assert_eq!(n.parse(text, sep), expected, "{n:?}/{text}");
    }
    let mut ui = Ui::new();
    ui.view = example("System");
    ui.layout();
    for (page, n) in [
        (Page::Behavior, DODGE_SLIDERS[0]),
        (Page::Behavior, DODGE_SLIDERS[1]),
        (Page::Behavior, DODGE_SLIDERS[2]),
        (Page::Pet, Size),
        (Page::Accessibility, Opacity),
    ] {
        ui.page = page;
        ui.layout();
        let (_, _, low, high, _, _) = n.spec();
        assert_eq!(n.value_at(n.track().0), low);
        assert_eq!(n.value_at(n.track().0 + n.track().2), high);
        for value in low..=high {
            let text = n.display(value, ',');
            assert_eq!(n.parse(&text, ','), Some(value));
        }
        ui.focus = Some(Badge(n));
        ui.tab(false);
        assert_eq!(ui.focus, Some(Track(n)));
        ui.tab(true);
        assert_eq!(ui.focus, Some(Badge(n)));
    }
    ui.view.dodge = false;
    ui.page = Page::Behavior;
    ui.layout();
    assert!(ui.area(Track(Speed)).is_none());
    assert!(ui.area(Badge(Speed)).is_some());
    ui.page = Page::Pet;
    ui.layout();
    assert!(ui.area(Track(Size)).is_some());
    ui.view.pets.extend([PetEntry::pip(), PetEntry::pip()]);
    ui.view.pets[2].id = "mine/import.zip".into();
    ui.view.pets[2].managed = true;
    ui.view.selected = "mine/import.zip".into();
    ui.reveal_selected();
    ui.layout();
    assert_eq!(ui.scroll, 1);
    assert_eq!(ui.at((330, 405)), Some(Manage(2)));
    assert_eq!(ui.at((280, 405)), Some(Entry(2)));
    assert!(ui.area(Previous).is_some() && ui.area(Next).is_none());
}

#[test]
fn transparent_follow_sprite_preserves_control_outline_contrast() {
    use sidestep_core::colors::contrast;
    for dark in [false, true] {
        let c = Palette::resolve("Follow Sprite", dark, &Default::default(), None, None);
        for surface in [c.card, c.paper] {
            assert!(contrast(c.border, surface) >= 3.);
            assert!(contrast(c.line, surface) >= 3.);
            assert!(contrast(c.text, surface) >= 4.5);
        }
    }
}

#[test]
fn custom_text_remains_readable_on_tinted_and_hover_surfaces() {
    use sidestep_core::colors::{contrast, CustomColors};
    for text in ["#767676", "#fefefe", "#111111"] {
        for (background, panel, accent) in [
            ("#000000", "#FFFFFF", "#777777"),
            ("#F8FAF9", "#EEF2F1", "#005000"),
            ("#220044", "#F012FE", "#998822"),
            ("#555566", "#777777", "#FF00AA"),
        ] {
            let custom = CustomColors {
                text: text.into(),
                background: background.into(),
                panel: panel.into(),
                accent: accent.into(),
                border: panel.into(),
            };
            let c = Palette::resolve("Custom", false, &custom, None, None);
            for ink in [c.text, c.muted, c.green, c.red] {
                for surface in [c.paper, c.card, c.mint, c.hover, c.close_hover] {
                    assert!(
                        contrast(ink, surface) >= 4.5,
                        "{ink:x} on {surface:x} in {custom:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn accessibility_and_app_rule_targets() {
    let mut ui = Ui::new();
    ui.view = example("Light");
    ui.view.dodge = false;
    ui.page = Page::Accessibility;
    ui.layout();

    assert_eq!(ui.at((-70, 250)), Some(Tab(Page::Accessibility)));
    assert_eq!(ui.at((650, 202)), Some(ReducedMotion));
    assert_eq!(ui.at((650, 260)), Some(HighContrast));
    assert_eq!(ui.at((700, 319)), Some(Badge(Number::Opacity)));
    assert_eq!(ui.at((550, 340)), Some(Track(Number::Opacity)));
    assert_eq!(Number::Opacity.value_at(414), 35);
    assert_eq!(Number::Opacity.value_at(728), 100);

    ui.view.app_hide_rules = vec!["editor.exe".into(), "video.exe".into()];
    ui.page = Page::Rules;
    ui.layout();
    assert_eq!(ui.at((680, 125)), Some(AddAppRule));
    for index in 0..2 {
        let row = app_rule_row(index);
        assert_eq!(ui.at((718, row.1 + row.3 / 2)), Some(RemoveAppRule(index)));
    }
    assert!(ui.area(RemoveAppRule(2)).is_none());

    ui.view.app_hide_rules = (0..64).map(|i| format!("test{i}.exe")).collect();
    ui.layout();
    assert!(ui.area(AppRulesPrevious).is_none());
    assert!(ui.area(AppRulesNext).is_some());
    assert!(ui.area(RemoveAppRule(6)).is_none());
    ui.app_rule_page = 10;
    ui.layout();
    assert!(ui.area(AppRulesPrevious).is_some());
    assert!(ui.area(AppRulesNext).is_none());
    assert_eq!(
        ui.at((718, app_rule_row(3).1 + 18)),
        Some(RemoveAppRule(63))
    );
    ui.view.app_hide_rules.truncate(6);
    ui.layout();
    assert_eq!(ui.app_rule_page, 0);
    assert!(ui.area(AppRulesPrevious).is_none());
    assert!(ui.area(AppRulesNext).is_none());
}

#[test]
fn rule_and_timing_controls_have_distinct_targets_and_announce_values() {
    let mut view = example("Light");
    view.app_hide_rules = (0..64).map(|i| format!("app{i}.exe")).collect();
    view.linked[0] = true;
    for (minutes, pause_ms, pause_label) in
        [(5, 700, "700 ms"), (15, 2000, "2 s"), (30, 5000, "5 s")]
    {
        view.work_timeout_minutes = minutes;
        view.summon_pause_ms = pause_ms;
        view.app_rules_enabled = minutes == 5;
        for bubbles in [false, true] {
            view.speech_bubbles = bubbles;
            for (page, control, label) in [
                (
                    Page::Harnesses,
                    WorkTimeout,
                    format!("Work timeout · {minutes} min"),
                ),
                (
                    Page::Accessibility,
                    SummonPause,
                    format!("Dodge pause · {pause_label}"),
                ),
                (
                    Page::Rules,
                    AppRules,
                    format!(
                        "Use app rules · {}",
                        if view.app_rules_enabled { "On" } else { "Off" }
                    ),
                ),
            ] {
                let ui = layout(page, &view);
                assert_eq!(ui.focus_label(control), label);
                assert!(!ui.tip(Some(control)).is_empty());
                let Rect(x, y, w, h) = ui.area(control).unwrap();
                for hit in &ui.hits {
                    if hit.0 != control {
                        let Rect(a, b, width, height) = hit.1;
                        assert!(
                            x + w <= a || a + width <= x || y + h <= b || b + height <= y,
                            "{control:?} overlaps {:?}",
                            hit.0
                        );
                    }
                }
                if page == Page::Rules {
                    assert!(ui.area(AddAppRule).is_some() && ui.area(RemoveAppRule(5)).is_some());
                    assert!(ui.area(AppRulesNext).is_some());
                }
                if page == Page::Harnesses {
                    let Rect(_, top, _, height) = ui.area(CodexDetails).unwrap();
                    assert!(top >= y + h + 50 && top + height < 495);
                }
            }
        }
    }
}

#[test]
fn sidebar_and_controls_stay_inside_the_window_at_four_dpis() {
    let (mut view, mut painter) = (example("Custom"), Painter::new(null_mut()).unwrap());
    view.speech_bubbles = true;
    view.hotkeys[0] = "Ctrl+H".into();
    view.app_hide_rules = vec!["editor.exe".into()];
    for page in Page::ALL {
        let mut ui = layout(page, &view);
        ui.recording = Some(0);
        ui.layout();
        let colors = ui.colors;
        for scale in [1., 1.25, 1.5, 2.] {
            assert!(painter.render(&ui, scale, false));
            assert_eq!(painter.width, (W as f32 * scale).ceil() as i32);
            assert_eq!(painter.height, (H as f32 * scale).ceil() as i32);
            for hit in &ui.hits {
                let r = hit.1.physical(scale);
                assert!(r.left >= 0 && r.right <= painter.width);
                assert!(r.top >= 0 && r.bottom <= painter.height);
                if let Tab(tab) = hit.0 {
                    assert!(r.right < (SIDEBAR as f32 * scale) as i32);
                    assert_eq!(ui.at(center(hit.1)), Some(Tab(tab)));
                    let Rect(x, y, _, _) = hit.1;
                    assert_eq!(
                        pixel(&painter, scale, x as f32 + 1., y as f32 + 16.),
                        if tab == page {
                            colors.green
                        } else {
                            colors.card
                        },
                        "{page:?} alongside {tab:?} at {scale}x"
                    );
                } else {
                    assert!(r.left >= (SIDEBAR as f32 * scale) as i32);
                }
            }
        }
    }
}

// Export only when the caller explicitly requests comparison renders.
fn export(name: &str, painter: &Painter) {
    export_surface(
        name,
        painter.width,
        painter.height,
        &painter.pixels,
        0x26200a,
    );
}

fn export_surface(name: &str, width: i32, height: i32, pixels: &[u8], format: i32) {
    let Some(dir) = std::env::var_os("SIDESTEP_RENDER_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file: Vec<u16> = dir
        .join(format!("{name}.png"))
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    const PNG: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
    let mut bitmap = null_mut();
    unsafe {
        assert_eq!(
            gp::GdipCreateBitmapFromScan0(
                width,
                height,
                width * 4,
                format,
                pixels.as_ptr(),
                &mut bitmap
            ),
            gp::Ok
        );
        let result = gp::GdipSaveImageToFile(bitmap.cast(), file.as_ptr(), &PNG, null());
        gp::GdipDisposeImage(bitmap.cast());
        assert_eq!(result, gp::Ok);
    }
}

#[test]
fn bubbles_render_wrapped_text_and_directional_pointers() {
    use crate::activity::{Board, Event};
    for (name, dark, below, detail) in [
        ("Light-bubble", false, false, ""),
        (
            "Dark-bubble",
            true,
            false,
            "Review the changes before continuing.",
        ),
        (
            "Light-bubble-below",
            false,
            true,
            "A longer message with several lines to check how the bubble handles a lot of detail without growing beyond the monitor edge or the available height.",
        ),
    ] {
        let mut board = Board::default();
        let mut event = Event::signal("codex", "waiting").unwrap();
        event.detail = detail.into();
        board.push(event, 0);
        let active = board.latest(1).unwrap();
        for scale in [1., 1.25, 1.5, 2.] {
            let f = super::bubble(active, scale, dark, |w, _| (w / 2, below)).unwrap();
            assert!(f.width <= (272. * scale).ceil() as i32);
            assert!(f.height <= (110. * scale).ceil() as i32);
            let tail_y = (4. * scale) as i32;
            let y = if below { tail_y } else { f.height - tail_y };
            let alpha = |x| f.pixels[((y * f.width + x) * 4 + 3) as usize];
            assert!(alpha(f.width / 2) > 180);
            assert_eq!(alpha(f.width / 4), 0);
            assert!(
                f.pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| p[..3].iter().all(|c| *c <= p[3]))
            );
            if scale == 1. || scale == 2. {
                export_surface(
                    &format!("{name}-{scale}"),
                    f.width,
                    f.height,
                    &f.pixels,
                    0xe200b,
                );
            }
        }
    }
}

#[test]
fn sprite_matched_bubbles_change_palette_and_high_contrast_falls_back() {
    use crate::accessibility::ContrastColors;
    use crate::activity::{Board, Event};
    let mut board = Board::default();
    board.push(Event::signal("codex", "working").unwrap(), 0);
    let active = board.latest(1).unwrap();
    let render = |sprite, contrast| {
        super::bubble_with_sprite_color(
            active.caption(false),
            sprite,
            1.25,
            false,
            contrast,
            |w, _| (w / 2, false),
        )
        .unwrap()
    };
    let fallback = render(None, None);
    let matched = render(Some(0xffd0_7020), None);
    let contrast = Some(ContrastColors::fallback(false));
    let theme_contrast = render(None, contrast);
    let high_contrast = render(Some(0xffd0_7020), contrast);
    assert_ne!(fallback.pixels.as_ref(), matched.pixels.as_ref());
    assert_ne!(fallback.pixels.as_ref(), high_contrast.pixels.as_ref());
    assert_eq!(
        theme_contrast.pixels.as_ref(),
        high_contrast.pixels.as_ref()
    );
    for (name, frame) in [
        ("Sprite-bubble", matched),
        ("Contrast-bubble", high_contrast),
    ] {
        export_surface(name, frame.width, frame.height, &frame.pixels, 0xe200b);
    }
}

#[test]
fn accessibility_and_app_rules_render_at_four_dpis() {
    use crate::accessibility::ContrastColors;
    let mut painter = Painter::new(null_mut()).unwrap();
    for (name, dark, contrast) in [
        ("Light", false, None),
        ("Dark", true, None),
        ("Contrast", true, Some(ContrastColors::fallback(true))),
    ] {
        let mut ui = Ui::new();
        ui.view = example(if dark { "Dark" } else { "Light" });
        ui.view.reduced_motion = "System".into();
        ui.view.high_contrast = if contrast.is_some() { "On" } else { "System" }.into();
        ui.view.pet_opacity = 73;
        ui.view.motion_reduced = true;
        ui.view.contrast = contrast;
        ui.view.app_hide_rules = vec!["editor.exe".into(), "video.exe".into()];
        ui.colors = Palette::with_contrast(dark, contrast);
        let frame = PetEntry::pip().open(120, true).unwrap().idle().clone();
        ui.sprite_color = frame.sprite_color();
        ui.current = Some(frame);
        ui.sync_preview_opacity();
        for (page, label) in [
            (Page::Accessibility, "accessibility"),
            (Page::Rules, "rules"),
            (Page::Harnesses, "harness-contrast-check"),
        ] {
            ui.page = page;
            ui.layout();
            for percent in [100, 125, 150, 200] {
                let scale = percent as f32 / 100.;
                assert!(painter.render(&ui, scale, false));
                if percent == 100 {
                    export(&format!("{name}-{label}"), &painter);
                    if contrast.is_some() && page == Page::Harnesses {
                        // In a monochrome contrast theme even brand icons and
                        // their backing tiles should use only system colors.
                        for y in [201, 253] {
                            for dy in 0..36 {
                                for x in 406..442 {
                                    let [b, g, r, _] =
                                        pixel(&painter, scale, x as f32, (y + dy) as f32)
                                            .to_le_bytes();
                                    assert_eq!((b, g), (g, r));
                                }
                            }
                        }
                    }
                }
            }
            if name == "Light" {
                let mut preview = layout(page, &ui.view);
                preview.current = ui.current.clone();
                preview.sprite_color = ui.sprite_color;
                preview.sync_preview_opacity();
                preview.view.app_rules_enabled = false;
                preview.view.work_timeout_minutes = 30;
                preview.view.summon_pause_ms = 5000;
                preview.view.speech_bubbles = true;
                preview.view.linked[0] = true;
                preview.layout();
                assert!(painter.render(&preview, 1.25, false));
                export(&format!("Preferences-{page:?}-125"), &painter);
            }
        }
    }
}

fn pixel(painter: &Painter, scale: f32, x: f32, y: f32) -> u32 {
    let physical_x = ((x + SIDEBAR as f32) * scale) as i32;
    let physical_y = (y * scale) as i32;
    let i = ((physical_y * painter.width + physical_x) * 4) as usize;
    u32::from_le_bytes(painter.pixels[i..i + 4].try_into().unwrap())
}

fn center(r: Rect) -> (i32, i32) {
    (r.0 + r.2 / 2, r.1 + r.3 / 2)
}

#[test]
fn render_all_tabs_and_clockwise_refresh_at_four_dpis() {
    let book = PetEntry::pip().open(120, true).unwrap();
    let mut painter = Painter::new(null_mut()).unwrap();
    for (mode, dark, appearance) in [
        ("Light", false, "Light"),
        ("Dark", true, "Dark"),
        ("System", false, "Logo-Light"),
        ("System", true, "Logo-Dark"),
    ] {
        let mut ui = Ui::new();
        ui.view = example(mode);
        ui.separator = '.';
        let c = Palette::resolve(mode, dark, &ui.view.custom_colors, None, None);
        ui.colors = c;
        ui.idle = Some(book.idle().clone());
        ui.sprite_color = book.idle().sprite_color();
        ui.pixel_art = true;
        ui.layout();
        let import = ui.area(Import).unwrap();
        let refresh = ui.area(Refresh).unwrap();
        assert_eq!(
            (import.0, import.2, import.3),
            (refresh.0, refresh.2, refresh.3)
        );
        for percent in [100, 125, 150, 200] {
            let scale = percent as f32 / 100.;
            assert_eq!(refresh.physical(scale).right, import.physical(scale).right);
            for (suffix, hover, pressed, bg, fg) in [
                ("", None, None, c.card, c.green),
                ("-hover", Some(Refresh), None, c.mint, c.green),
                (
                    "-pressed",
                    Some(Refresh),
                    Some(Refresh),
                    c.green,
                    c.on_green,
                ),
            ] {
                let name = format!("{appearance}-{percent}{suffix}");
                ui.hover = hover;
                ui.pressed = pressed;
                assert!(painter.render(&ui, scale, false));
                export(&name, &painter);
                let pixel = |x, y| pixel(&painter, scale, x, y);
                // Centered badge and right-aligned dock caption catch any
                // regression to a shared mutable GDI+ StringFormat.
                let ink_in = |x1: i32, y1: i32, x2: i32, y2: i32, bg: u32| {
                    (y1..y2).any(|y| {
                        (x1..x2).any(|x| {
                            pixel(x as f32, y as f32)
                                .to_le_bytes()
                                .iter()
                                .zip(bg.to_le_bytes())
                                .any(|(a, b)| a.abs_diff(b) > 38)
                        })
                    })
                };
                assert!(ink_in(688, 103, 708, 121, c.mint), "centered badge {name}");
                assert!(
                    ink_in(690, 186, 736, 203, c.paper),
                    "right dock label {name}"
                );
                assert_eq!(pixel(259., 460.), bg, "refresh background {name}");
                assert_eq!(pixel(500., 555.), c.paper, "full render {name}");
                for (x, y, color) in [
                    (6.5, -6.5, fg),
                    (3., -2.5, fg),
                    (6.5, -2.5, fg),
                    (6.5, 0., bg),
                    (-6.5, 0., fg),
                ] {
                    let p = pixel(278. + x, 460.5 + y);
                    assert!(
                        p.to_le_bytes()
                            .iter()
                            .zip(color.to_le_bytes())
                            .all(|(a, b)| a.abs_diff(b) <= 24),
                        "clockwise arrow {name} at {x},{y}: {p:08x} expected {color:08x}"
                    );
                }
            }
        }
        ui.hover = None;
        ui.pressed = None;
        ui.page = Page::Harnesses;
        ui.layout();
        for (labels, bubbles, chosen, suffix) in [
            (true, false, Labels, ""),
            (true, true, Bubbles, "-bubbles"),
            (false, true, ActivityOff, "-off"),
        ] {
            ui.view.labels = labels;
            ui.view.speech_bubbles = bubbles;
            ui.layout();
            for scale in [1., 1.25, 1.5, 2.] {
                assert!(painter.render(&ui, scale, false));
                for id in [ActivityOff, Labels, Bubbles] {
                    let r = ui.area(id).unwrap();
                    assert_eq!(
                        pixel(&painter, scale, (r.0 + 8) as f32, (r.1 + 16) as f32),
                        if chosen == id { c.mint } else { c.soft }
                    );
                }
                if scale == 1. {
                    export(&format!("{appearance}-harnesses{suffix}"), &painter);
                }
            }
        }
        // Preview the active style in the scene as well as on the desktop.
        let mut board = crate::activity::Board::default();
        board.push(
            crate::activity::Event::signal("preview", "waiting").unwrap(),
            0,
        );
        ui.view.activity = board.latest(0).cloned();
        ui.view.bubble_activity = ui.view.activity.clone();
        ui.view.labels = false;
        ui.sync_bubble();
        assert!(ui.preview_bubble.is_none());
        ui.view.labels = true;
        ui.layout();
        ui.sync_bubble();
        assert!(ui.area(BubbleDuration).is_some());
        assert!(ui.preview_bubble.is_some());
        assert!(painter.render(&ui, 1., false));
        export(&format!("{appearance}-reaction"), &painter);
        if appearance == "Logo-Light" {
            ui.preview_scale = 1.25;
            ui.sync_bubble();
            assert!(painter.render(&ui, 1.25, false));
            export("Logo-Light-reaction-125", &painter);
            ui.preview_scale = 1.;
        }
        ui.view.activity = None;
        ui.view.bubble_activity = None;
        ui.sync_bubble();
        assert!(ui.preview_bubble.is_none());
        ui.drop_over = true;
        assert!(painter.render(&ui, 1., true));
        export(&format!("{appearance}-drop"), &painter);
        ui.drop_over = false;
        ui.page = Page::Behavior;
        ui.layout();
        assert!(painter.render(&ui, 1., false));
        export(&format!("{appearance}-behavior"), &painter);
        if appearance == "Logo-Light" {
            assert!(painter.render(&ui, 1.25, false));
            export("Logo-Light-behavior-125", &painter);
        }
        ui.view.hotkeys = ["Ctrl+Alt+Shift+F11".into(), "Ctrl+H".into()];
        ui.view.hotkey_conflicts = [true, false];
        ui.recording = Some(1);
        ui.modifiers = MOD_CONTROL | MOD_ALT;
        ui.layout();
        assert!(ui.tip(Some(Shortcut(0))).contains("unavailable"));
        for percent in [100, 125, 150, 200] {
            let scale = percent as f32 / 100.;
            for on in [true, false] {
                ui.view.auto_hide = on;
                ui.view.hide_capture = !on;
                ui.view.battery_saver = on;
                assert!(painter.render(&ui, scale, false));
                for (id, enabled) in [(Fullscreen, on), (HideCapture, !on), (BatterySaver, on)] {
                    let r = ui.area(id).unwrap();
                    assert_eq!(
                        pixel(&painter, scale, (r.0 + 17) as f32, (r.1 + 18) as f32),
                        if enabled { c.green } else { 0xffffffff }
                    );
                }
            }
            export(&format!("{mode}-recording-{percent}"), &painter);
        }
    }
}

#[test]
fn preview_palette_uses_animation_sample_then_idle_sample_then_theme() {
    use crate::{activity::Activity, sprites::Frame};
    let mut view = example("Follow Sprite");
    view.speech_bubbles = true;
    view.bubble_activity = Some(Activity::idle());
    let mut ui = layout(Page::Pet, &view);
    let fallback = Palette::resolve("Follow Sprite", false, &view.custom_colors, None, None);
    ui.colors = fallback;
    ui.sync_bubble();
    let theme_pixels = ui.preview_bubble.as_ref().unwrap().pixels.clone();

    let transparent = Frame::new(1, 1, vec![0, 0, 0, 0]);
    assert!(transparent.sprite_color().is_none());
    let red = Frame::new(1, 1, vec![32, 64, 192, 255]);
    let blue = Frame::new(1, 1, vec![192, 64, 32, 255]);
    assert_eq!(red.sprite_color(), Some(0xffc0_4020));
    assert_eq!(red.sprite_color(), Some(0xffc0_4020));
    ui.view.theme_sample = red.sprite_color();
    ui.sprite_color = transparent.sprite_color();
    ui.sync_bubble();
    let idle_pixels = ui.preview_bubble.as_ref().unwrap().pixels.clone();
    assert_ne!(idle_pixels, theme_pixels);
    ui.sprite_color = blue.sprite_color();
    ui.sync_bubble();
    assert_ne!(ui.preview_bubble.as_ref().unwrap().pixels, idle_pixels);
    ui.view.steady_bubble_colors = true;
    ui.sync_bubble();
    assert_eq!(ui.bubble_sample(), red.sprite_color());
    assert_eq!(ui.preview_bubble.as_ref().unwrap().pixels, idle_pixels);
    ui.view.theme_sample = None;
    ui.sync_bubble();
    assert_eq!(ui.preview_bubble.as_ref().unwrap().pixels, theme_pixels);
    ui.view.contrast = Some(crate::accessibility::ContrastColors::fallback(false));
    ui.sync_bubble();
    let high_contrast_pixels = ui.preview_bubble.as_ref().unwrap().pixels.clone();
    ui.sprite_color = None;
    ui.view.theme_sample = None;
    ui.sync_bubble();
    assert_eq!(
        ui.preview_bubble.as_ref().unwrap().pixels,
        high_contrast_pixels
    );

    ui.view.pet_opacity = 50;
    ui.current = Some(red);
    ui.sync_preview_opacity();
    assert_eq!(
        ui.opacity_frame.as_ref().unwrap().pixels.as_ref(),
        &[16, 32, 96, 128]
    );
    ui.view.pet_opacity = 100;
    ui.sync_preview_opacity();
    assert!(ui.opacity_frame.is_none());
}

#[test]
fn steady_swatch_matches_bubble_pixels_even_with_a_transparent_idle_frame() {
    let mut view = example("Custom");
    view.custom_colors.set(2, "#ABCDEF");
    view.steady_bubble_colors = true;
    view.speech_bubbles = true;
    view.bubble_activity = Some(crate::activity::Activity::idle());
    let mut ui = layout(Page::Harnesses, &view);
    let mut painter = Painter::new(null_mut()).unwrap();
    for (sample, dark) in [
        (None, false),
        (None, true),
        (Some(0xffdc6241), false),
        (Some(0xffdc6241), true),
    ] {
        ui.view.theme_sample = sample;
        ui.view.bubble_dark = dark;
        ui.sprite_color = Some(0xff2244ff);
        for contrast in [
            None,
            Some(crate::accessibility::ContrastColors::fallback(true)),
        ] {
            ui.view.contrast = contrast;
            ui.colors = Palette::resolve("Custom", false, &view.custom_colors, sample, contrast);
            ui.sync_bubble();
            assert!(painter.render(&ui, 1., false));
            // Probe the empty top padding inside the bubble, away from its border.
            assert_eq!(
                pixel(&painter, 1., 331., 252.),
                pixel(&painter, 1., 192., 110.)
            );
        }
    }
}

#[test]
fn long_preview_bubbles_leave_the_sprite_visible_at_each_dpi() {
    use crate::activity::{Board, Event};
    use crate::sprites::Frame;
    let mut board = Board::default();
    let mut event = Event::signal("preview", "working").unwrap();
    event.detail = "Long status with several words to wrap. ".repeat(4);
    board.push(event, 0);
    let mut ui = layout(Page::Harnesses, &example("System"));
    ui.view.speech_bubbles = true;
    ui.view.bubble_activity = board.latest(0).cloned();
    ui.view.size = 280;
    ui.view.linked[0] = true;
    ui.colors = Palette::resolve("System", false, &ui.view.custom_colors, None, None);
    ui.layout();
    let mut painter = Painter::new(null_mut()).unwrap();
    for percent in [75, 100, 125, 150, 200] {
        let scale = percent as f32 / 100.;
        ui.preview_scale = scale;
        ui.sync_bubble();
        ui.current = Some(Frame::new(1, 1, vec![255, 0, 255, 255]));
        ui.pixel_art = true;
        assert!(painter.render(&ui, scale, false));
        assert_eq!(
            pixel(&painter, scale, 192., 196.),
            0xffff00ff,
            "at {percent}%"
        );
        ui.current = Some(PetEntry::pip().open(120, true).unwrap().idle().clone());
        assert!(painter.render(&ui, scale, false));
        export(&format!("Long-preview-{percent}"), &painter);
    }
}

#[test]
fn codex_while_active_preview_tracks_the_running_sprite() {
    use crate::activity::{Board, Event};
    let mut board = Board::default();
    board.push(Event::signal("codex", "running").unwrap(), 0);
    let mut ui = layout(Page::Harnesses, &example("System"));
    ui.view.linked[0] = true;
    ui.view.codex_details = true;
    ui.view.speech_bubbles = true;
    ui.view.bubble_duration = DurationMode::WhileActive;
    ui.view.activity = board.latest(6000).cloned();
    ui.view.bubble_activity = ui.view.activity.clone();
    let book = PetEntry::pip().open(120, true).unwrap();
    let frame = book.at("working", 0);
    ui.current = Some(frame.clone());
    ui.sprite_color = frame.sprite_color();
    ui.pixel_art = true;
    ui.colors = Palette::resolve(
        "System",
        false,
        &ui.view.custom_colors,
        ui.sprite_color,
        None,
    );
    ui.layout();
    let mut painter = Painter::new(null_mut()).unwrap();
    for percent in [75, 100, 125, 150, 200] {
        let scale = percent as f32 / 100.;
        ui.preview_scale = scale;
        ui.sync_bubble();
        assert!(painter.render(&ui, scale, false));
        let bottom =
            105 + (ui.preview_bubble.as_ref().unwrap().height as f32 / scale).ceil() as i32;
        assert!(bottom < 175);
        // Skip the physical boundary pixel. The bubble origin is rounded
        // when composited, while the logical pixel probe rounds down.
        for y in bottom + 1..bottom + 3 {
            for x in 165..220 {
                assert_eq!(
                    pixel(&painter, scale, x as f32, y as f32),
                    ui.colors.card,
                    "{percent}%"
                );
            }
        }
        export(&format!("Codex-running-{percent}"), &painter);
    }
}

#[test]
fn combined_caption_controls_render_and_have_distinct_focus_targets() {
    use crate::activity::{Board, Event};
    let mut board = Board::default();
    board.push(Event::signal("codex", "running").unwrap(), 0);
    let book = PetEntry::pip().open(120, true).unwrap();
    let mut painter = Painter::new(null_mut()).unwrap();
    for mode in ["Follow Sprite", "Custom", "Contrast"] {
        let mut view = example(mode);
        view.contrast =
            (mode == "Contrast").then(|| crate::accessibility::ContrastColors::fallback(true));
        view.theme_sample = book.idle().sprite_color();
        view.state_only_captions = true;
        view.steady_bubble_colors = true;
        view.speech_bubbles = true;
        view.reduced_motion = "On".into();
        view.high_contrast = if view.contrast.is_some() {
            "On"
        } else {
            "System"
        }
        .into();
        view.motion_reduced = true;
        view.clear_on_hover = true;
        view.linked[0] = true;
        view.native_received[0] = true;
        view.bubble_duration = DurationMode::WhileActive;
        view.bubble_activity = board.latest(6000).cloned();
        for (page, id) in [
            (Page::Harnesses, SteadyColors),
            (Page::Harnesses, StateOnly),
            (Page::Harnesses, Connect(0)),
            (Page::Pet, MoveHome),
            (Page::Accessibility, ClearOnHover),
        ] {
            let mut ui = layout(page, &view);
            ui.colors = Palette::resolve(
                mode,
                false,
                &view.custom_colors,
                view.theme_sample,
                view.contrast,
            );
            ui.current = Some(book.at("working", 0).clone());
            ui.focus = Some(id);
            let Rect(x, y, w, h) = ui.area(id).unwrap();
            for hit in &ui.hits {
                let Rect(a, b, width, height) = hit.1;
                assert!(
                    hit.0 == id || x + w <= a || a + width <= x || y + h <= b || b + height <= y,
                    "{id:?} overlaps {:?}",
                    hit.0
                );
            }
            for percent in [100, 200] {
                let scale = percent as f32 / 100.;
                ui.preview_scale = scale;
                ui.sync_bubble();
                assert!(ui.preview_bubble.as_ref().unwrap().height < (scale * 50.) as i32);
                assert!(painter.render(&ui, scale, false));
                export(&format!("{mode}-{id:?}-{percent}"), &painter);
            }
        }
    }
}

#[test]
fn harness_footer_tracks_native_delivery_on_focus_and_hover() {
    let mut ui = layout(Page::Harnesses, &example("Light"));
    ui.focus = Some(Connect(0));
    ui.view.linked[0] = true;
    assert_eq!(
        ui.focus_label(ui.footer_control().unwrap()),
        "Disconnect Codex · No native signal this run"
    );
    ui.view.native_received[1] = true;
    ui.hover = Some(Connect(1));
    assert_eq!(
        ui.focus_label(ui.footer_control().unwrap()),
        "Connect Claude Code · Native signal received this run"
    );
    ui.tab(false);
    assert_eq!(ui.hover, None);
    assert_eq!(ui.focus, Some(Connect(1)));
    assert_eq!(ui.footer_control(), ui.focus);
}

#[test]
fn keyboard_labels_identify_selected_options_and_shortcut_targets() {
    let mut ui = layout(Page::System, &example("Custom"));
    assert!(ui.focus_label(Theme(3)).contains("Selected"));
    assert!(!ui.focus_label(Theme(0)).contains("Selected"));
    assert!(ui.focus_label(Tab(Page::System)).contains("Selected"));
    ui.page = Page::Harnesses;
    ui.layout();
    assert!(ui.area(StateOnly).is_some());
    ui.focus = Some(StateOnly);
    assert!(ui.focus_label(Labels).contains("Selected"));
    ui.view.speech_bubbles = true;
    ui.view.labels = false;
    ui.layout();
    assert!(ui.area(StateOnly).is_none());
    assert_eq!(ui.focus, Some(ActivityOff));
    assert!(ui.focus_label(ActivityOff).contains("Selected"));
    assert!(!ui.focus_label(Bubbles).contains("Selected"));
    ui.page = Page::Behavior;
    ui.view.hotkeys = ["Ctrl+H".into(), "Alt+P".into()];
    ui.layout();
    assert_ne!(ui.focus_label(Clear(0)), ui.focus_label(Clear(1)));
    assert_ne!(
        ui.focus_label(Badge(Number::Delay)),
        ui.focus_label(Track(Number::Delay))
    );
    ui.recording = Some(1);
    ui.layout();
    assert!(ui.focus_label(Shortcut(1)).contains("Press keys"));
    assert_ne!(
        ui.focus_label(Modifier(MOD_CONTROL)),
        ui.focus_label(Modifier(MOD_ALT))
    );
}

#[test]
fn every_visible_control_has_a_keyboard_label_and_reversible_tab_order() {
    let mut view = example("Custom");
    view.speech_bubbles = true;
    view.linked[0] = true;
    view.hotkeys[1] = "Ctrl+P".into();
    view.app_hide_rules = (0..8).map(|i| format!("app{i}.exe")).collect();
    view.update_action = Some("Updates");
    for page in Page::ALL {
        let mut ui = layout(page, &view);
        ui.recording = Some(0);
        ui.layout();
        for i in 0..ui.hits.len() {
            ui.tab(false);
            let id = ui.focus.unwrap();
            assert_eq!(id, ui.hits[i].0);
            assert!(!ui.focus_label(id).trim().is_empty(), "{page:?}: {id:?}");
        }
        for i in (0..ui.hits.len()).rev() {
            assert_eq!(ui.focus, Some(ui.hits[i].0));
            ui.tab(true);
        }
    }
}

#[test]
fn overlay_caption_uses_premultiplied_pixels_and_bounded_width() {
    for scale in [1., 1.25, 1.5, 2.] {
        let simple = caption("Preview  ·  Working", "", "working", scale).unwrap();
        let full = caption(
            "Preview  ·  Working",
            &"Long status ".repeat(15),
            "needs_approval",
            scale,
        )
        .unwrap();
        assert_eq!(simple.height, (31. * scale).ceil() as i32);
        assert_eq!(full.height, (51. * scale).ceil() as i32);
        assert!(simple.width > (75. * scale) as i32 && simple.width < full.width);
        assert_eq!(full.width, (275. * scale) as i32);
        for image in [&simple, &full] {
            assert_eq!(image.pixels[3], 0);
            assert!(image
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3].iter().all(|v| *v <= p[3])));
            assert!(image
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 230 && p[1] > 230 && p[2] > 230));
        }
    }
}

struct Probe {
    dashboard: Dashboard,
    scale: f64,
}

impl Probe {
    fn new() -> Self {
        let dashboard = Dashboard::new(null_mut(), null_mut(), 0).unwrap();
        dashboard.sync(example("System"));
        let mut r = RECT::default();
        unsafe {
            assert_ne!(GetClientRect(dashboard.hwnd(), &mut r), 0);
        }
        Self {
            dashboard,
            scale: r.right as f64 / f64::from(W),
        }
    }
    fn click(&self, x: i32, y: i32) {
        let physical = |v| (v as f64 * self.scale).round() as isize;
        let at = physical(x + SIDEBAR) | (physical(y) << 16);
        unsafe {
            SendMessageW(self.dashboard.hwnd(), WM_LBUTTONDOWN, 1, at);
            SendMessageW(self.dashboard.hwnd(), WM_LBUTTONUP, 0, at);
        }
    }
    fn editor(&self) -> HWND {
        unsafe { FindWindowExW(self.dashboard.hwnd(), null_mut(), null(), null()) }
    }
    fn click_control(&self, ui: &Ui, control: Control) {
        let (x, y) = center(ui.area(control).unwrap());
        self.click(x, y);
    }
    fn page(&self, page: Page) {
        let mut ui = Ui::new();
        ui.layout();
        self.click_control(&ui, Tab(page));
    }
    fn edit(&self, edit: Edit, input: &str, key: u16) -> Vec<Action> {
        let (x, y) = center(edit.bounds());
        self.click(x, y);
        let child = self.editor();
        assert!(!child.is_null(), "{edit:?}");
        unsafe {
            let len = GetWindowTextLengthW(child);
            assert_eq!(SendMessageW(child, EM_GETSEL, 0, 0), (len as isize) << 16);
            SendMessageW(child, EM_SETSEL, 0, -1);
            for unit in input.encode_utf16() {
                SendMessageW(child, WM_CHAR, unit as usize, 1);
            }
            if key == 0 {
                self.click(387, 480);
            } else {
                SendMessageW(child, WM_KEYDOWN, key as usize, 1);
            }
        }
        assert!(self.editor().is_null());
        self.dashboard.take_actions()
    }
}

#[test]
fn links_use_the_current_windows_cursor_scheme() {
    use super::window::system_cursor;
    let mut ui = Ui::new();
    ui.view = example("System");
    let get = |id| unsafe { LoadCursorW(null_mut(), id) };
    let link = get(IDC_HAND);
    assert!(!link.is_null());
    for page in Page::ALL {
        ui.page = page;
        if page == Page::Behavior {
            ui.recording = Some(0);
            ui.view.hotkeys[0] = "Alt+P".into();
        }
        ui.layout();
        for hit in &ui.hits {
            let r = hit.1;
            let target = ui.at((r.0 + r.2 / 2, r.1 + r.3 / 2));
            assert_eq!(target, Some(hit.0));
            let expected = if matches!(target, Some(Track(_))) {
                get(IDC_SIZEWE)
            } else {
                link
            };
            assert_eq!(system_cursor(target), expected, "{target:?}");
        }
        assert_eq!(system_cursor(ui.at((1, 1))), get(IDC_ARROW));
    }
}

#[test]
fn startup_switch_tracks_the_host_on_system_page() {
    let mut painter = Painter::new(null_mut()).unwrap();
    for mode in ["Light", "Dark"] {
        let c = Palette::new(is_dark(mode));
        let mut ui = layout(Page::System, &example(mode));
        ui.colors = c;
        assert!(ui.tip(Some(Startup)).contains("sign in"));
        assert!(ui.tip(Some(Scene)).contains("Shift or Alt"));
        ui.focus = Some(Language);
        ui.tab(true);
        assert_eq!(ui.focus, Some(Startup));
        ui.focus = None;
        let bounds = ui.area(Startup).unwrap();
        let Rect(x, y, _, _) = bounds;
        for scale in [1., 1.25, 1.5, 2.] {
            for on in [false, true] {
                ui.view.run_at_startup = on;
                assert!(painter.render(&ui, scale, false));
                let pixel = |dx| pixel(&painter, scale, (x + dx) as f32, (y + 18) as f32);
                assert_eq!(pixel(17), if on { c.green } else { 0xffffffff });
                assert_eq!(pixel(35), if on { c.on_green } else { c.track });
            }
            if scale == 1. {
                export(&format!("{mode}-system"), &painter);
            }
        }
        ui.notice = "Unable to change startup.".into();
        ui.layout();
        assert_eq!(ui.at(center(bounds)), Some(Startup));
        assert_eq!(ui.at(center(ui.area(Notice).unwrap())), Some(Notice));
        for page in Page::ALL.into_iter().filter(|&page| page != Page::System) {
            ui.page = page;
            ui.layout();
            assert!(ui.area(Startup).is_none());
        }
    }
}

#[test]
fn startup_and_notice_have_independent_targets() {
    let initialized = unsafe { OleInitialize(null()) >= 0 };
    {
        let probe = Probe::new();
        let d = &probe.dashboard;
        probe.page(Page::System);
        let mut ui = layout(Page::System, &example("System"));
        let tap = |key: u16| unsafe { SendMessageW(d.hwnd(), WM_KEYDOWN, key as usize, 1) };
        let backwards = unsafe { GetKeyState(VK_SHIFT.into()) } < 0;
        for _ in 0..ui.hits.len() {
            ui.tab(backwards);
            tap(VK_TAB);
            if ui.focus == Some(Startup) {
                break;
            }
        }
        tap(VK_SPACE);
        assert_eq!(d.take_actions(), [Action::ToggleStartup]);
        d.notify("Unable to change startup.", true);
        probe.click_control(&ui, Startup);
        assert_eq!(d.take_actions(), [Action::ToggleStartup]);
        probe.click_control(&ui, CheckUpdates);
        assert!(d.take_actions().is_empty());
        ui.notice = "Unable to change startup.".into();
        ui.layout();
        probe.click_control(&ui, Notice);
        assert!(d.take_actions().is_empty());
        ui.notice.clear();
        ui.layout();
        probe.click_control(&ui, CheckUpdates);
        assert_eq!(d.take_actions(), [Action::CheckUpdates]);
    }
    if initialized {
        unsafe { OleUninitialize() };
    }
}

#[test]
fn desktop_switches_and_shortcut_controls_on_hidden_window() {
    let initialized = unsafe { OleInitialize(null()) >= 0 };
    {
        let probe = Probe::new();
        let d = &probe.dashboard;
        let tap = |key: u16| unsafe { SendMessageW(d.hwnd(), WM_KEYDOWN, key as usize, 1) };
        assert!(!d.is_open());
        probe.page(Page::Behavior);
        let mut view = example("Light");
        let mut ui = layout(Page::Behavior, &view);
        for control in [Fullscreen, HideCapture, BatterySaver] {
            probe.click_control(&ui, control);
        }
        assert_eq!(
            d.take_actions(),
            [
                Action::ToggleFullscreen,
                Action::ToggleCapture,
                Action::ToggleBatterySaver
            ]
        );
        probe.click_control(&ui, Shortcut(0));
        tap(VK_ESCAPE);
        assert!(!d.record_registered("Ctrl+S".into()));
        assert!(d.take_actions().is_empty());
        // Use the clickable modifier picker. No keyboard input is sent to Windows.
        probe.click_control(&ui, Shortcut(0));
        ui.recording = Some(0);
        ui.layout();
        for modifier in [MOD_CONTROL, MOD_ALT, MOD_SHIFT] {
            probe.click_control(&ui, Modifier(modifier));
        }
        tap(VK_F11);
        assert_eq!(
            d.take_actions(),
            [Action::SetHotkey(0, "Ctrl+Alt+Shift+F11".into())]
        );
        view.hotkeys[0] = "Ctrl+Alt+Shift+F11".into();
        d.sync(view.clone());
        ui.view = view;
        ui.layout();
        probe.click_control(&ui, Shortcut(1));
        assert!(d.record_registered("Ctrl+Alt+Shift+F11".into()));
        assert!(!d.record_registered("Ctrl+Alt+Shift+F11".into()));
        assert_eq!(
            d.take_actions(),
            [Action::SetHotkey(1, "Ctrl+Alt+Shift+F11".into())]
        );
        probe.click_control(&ui, Clear(0));
        assert_eq!(d.take_actions(), [Action::SetHotkey(0, String::new())]);
        probe.click_control(&ui, Shortcut(0));
        tap(VK_BACK);
        assert_eq!(d.take_actions(), [Action::SetHotkey(0, String::new())]);
        probe.click_control(&ui, Shortcut(1));
        tap(VK_F12);
        assert!(d.take_actions().is_empty());
        probe.click_control(&ui, CancelRecording);
        assert!(!d.record_registered("Ctrl+S".into()));
        probe.click_control(&ui, Shortcut(1));
        unsafe { SendMessageW(d.hwnd(), WM_ACTIVATE, WA_INACTIVE as usize, 0) };
        assert!(!d.record_registered("Ctrl+S".into()));
        probe.click_control(&ui, Shortcut(1));
        probe.page(Page::Pet);
        assert!(!d.record_registered("Ctrl+S".into()));
        assert!(d.take_actions().is_empty());
    }
    if initialized {
        unsafe { OleUninitialize() };
    }
}

#[test]
fn rule_and_timing_actions_work_by_mouse_and_keyboard() {
    let initialized = unsafe { OleInitialize(null()) >= 0 };
    {
        let probe = Probe::new();
        let d = &probe.dashboard;
        let tap = |key: u16| unsafe { SendMessageW(d.hwnd(), WM_KEYDOWN, key as usize, 1) };
        for (page, control, action) in [
            (Page::Rules, AppRules, Action::ToggleAppRules),
            (Page::Harnesses, WorkTimeout, Action::CycleWorkTimeout),
            (Page::Harnesses, StateOnly, Action::ToggleStateOnly),
            (
                Page::Accessibility,
                ClearOnHover,
                Action::ToggleClearOnHover,
            ),
            (Page::Accessibility, SummonPause, Action::CycleSummonPause),
        ] {
            probe.page(page);
            if page == Page::Harnesses {
                assert_eq!(d.take_actions(), [Action::ReadLinks]);
            }
            let mut ui = layout(page, &example("System"));
            probe.click_control(&ui, control);
            assert_eq!(d.take_actions().as_slice(), std::slice::from_ref(&action));
            for _ in 0..ui.hits.len() {
                ui.tab(unsafe { GetKeyState(VK_SHIFT.into()) } < 0);
                tap(VK_TAB);
                if ui.focus == Some(control) {
                    break;
                }
            }
            tap(VK_SPACE);
            assert_eq!(d.take_actions(), [action]);
        }
    }
    if initialized {
        unsafe { OleUninitialize() };
    }
}

#[test]
fn activity_style_switches_and_remembers_bubbles_when_hidden() {
    let initialized = unsafe { OleInitialize(null()) >= 0 };
    {
        let probe = Probe::new();
        let d = &probe.dashboard;
        probe.page(Page::Harnesses);
        assert_eq!(d.take_actions(), [Action::ReadLinks]);
        let mut view = example("Light");
        let ui = layout(Page::Harnesses, &view);
        for (control, labels, bubbles) in [
            (Bubbles, true, true),
            (ActivityOff, false, true),
            (Labels, true, false),
            (ActivityOff, false, false),
        ] {
            probe.click_control(&ui, control);
            assert_eq!(
                d.take_actions(),
                [Action::SetActivityStyle { labels, bubbles }]
            );
            view.labels = labels;
            view.speech_bubbles = bubbles;
            d.sync(view.clone());
            assert_eq!(
                layout(Page::Harnesses, &view).area(SteadyColors).is_some(),
                labels && bubbles
            );
        }
        view.labels = true;
        view.speech_bubbles = true;
        let ui = layout(Page::Harnesses, &view);
        d.sync(view.clone());
        probe.click_control(&ui, SteadyColors);
        assert_eq!(d.take_actions(), [Action::ToggleSteadyColors]);
        for next in [
            DurationMode::WhileActive,
            DurationMode::AlwaysVisible,
            DurationMode::Temporary,
        ] {
            d.sync(view.clone());
            probe.click_control(&ui, BubbleDuration);
            assert_eq!(d.take_actions(), [Action::SetBubbleDuration(next)]);
            view.bubble_duration = next;
        }
    }
    if initialized {
        unsafe { OleUninitialize() };
    }
}

#[test]
fn theme_and_language_controls_on_hidden_window() {
    let initialized = unsafe { OleInitialize(null()) >= 0 };
    {
        let probe = Probe::new();
        let d = &probe.dashboard;
        probe.page(Page::System);
        let mut view = example("System");
        let ui = layout(Page::System, &view);
        for (i, mode) in THEMES.into_iter().enumerate() {
            probe.click_control(&ui, Theme(i));
            assert_eq!(d.take_actions(), [Action::Theme(mode)]);
            view.theme = mode.into();
            d.sync(view.clone());
        }
        for (next, _) in i18n::languages().skip(1).chain(i18n::languages().take(1)) {
            probe.click_control(&ui, Language);
            assert_eq!(d.take_actions(), [Action::Language(next)]);
            view.language = next.into();
            d.sync(view.clone());
        }
        view.theme = "Custom".into();
        d.sync(view.clone());
        assert_eq!(
            probe.edit(Edit::Color(0), "#206a5a", VK_RETURN),
            [Action::SetCustomColor(0, "#206a5a".into())]
        );
        assert!(probe.edit(Edit::Color(4), "#xyz", VK_RETURN).is_empty());
        assert!(probe.edit(Edit::Color(1), "#fefefe", VK_ESCAPE).is_empty());
        assert_eq!(
            probe.edit(Edit::Color(2), "abcDEF", VK_TAB),
            [Action::SetCustomColor(2, "abcDEF".into())]
        );
        let mut ui = layout(Page::System, &view);
        probe.click_control(&ui, ResetColors);
        assert_eq!(d.take_actions(), [Action::ResetColors]);
        ui.view.custom_colors.set(0, "#206A5A");
        ui.view.custom_colors.set(2, "#ABCDEF");
        ui.colors = Palette::resolve("Custom", false, &ui.view.custom_colors, None, None);
        let idle = PetEntry::pip().open(120, true).unwrap().idle().clone();
        ui.view.theme_sample = idle.sprite_color();
        ui.idle = Some(idle);
        let mut painter = Painter::new(null_mut()).unwrap();
        assert!(painter.render(&ui, 1., false));
        export("Custom-system", &painter);
    }
    if initialized {
        unsafe { OleUninitialize() };
    }
}

#[test]
fn native_editor_mouse_tab_and_drop_messages() {
    use Number::*;
    let initialized = unsafe { OleInitialize(null()) >= 0 };
    {
        let probe = Probe::new();
        let d = &probe.dashboard;
        assert!(!d.is_open());
        unsafe {
            SendMessageW(d.hwnd(), WM_SIZE, SIZE_MINIMIZED as usize, 0);
            SendMessageW(d.hwnd(), WM_SIZE, SIZE_RESTORED as usize, 0);
        }
        assert_eq!(d.take_actions(), vec![Action::Resume]);
        probe.page(Page::Behavior);
        let view = example("Light");
        d.sync(view.clone());
        let behavior = layout(Page::Behavior, &view);
        assert_eq!(
            probe.edit(Edit::Number(Space), "999", VK_RETURN),
            vec![Action::SetSpace(160)]
        );
        assert_eq!(
            probe.edit(Edit::Number(Space), "73", 0),
            vec![Action::SetSpace(73)]
        );
        assert_eq!(
            probe.edit(Edit::Number(Speed), "143", VK_TAB),
            vec![Action::SetSpeed(143)]
        );
        unsafe {
            SendMessageW(d.hwnd(), WM_KEYDOWN, VK_END as usize, 1);
        }
        assert_eq!(d.take_actions(), vec![Action::SetSpeed(200)]);
        assert!(probe.edit(Edit::Number(Speed), "89", VK_ESCAPE).is_empty());
        assert!(probe.edit(Edit::Number(Speed), "bad", VK_RETURN).is_empty());
        probe.click(120, 520); // Dismiss the invalid-number notice.
        assert_eq!(
            probe.edit(Edit::Number(Delay), "2.375", VK_RETURN),
            vec![Action::SetDelay(2375)]
        );
        probe.click_control(&behavior, Track(Speed));
        assert_eq!(d.take_actions(), vec![Action::SetSpeed(125)]);
        probe.click_control(&behavior, Dodge);
        assert_eq!(d.take_actions(), vec![Action::ToggleDodge]);
        probe.page(Page::Pet);
        let pet = layout(Page::Pet, &view);
        assert_eq!(
            probe.edit(Edit::Number(Size), "116", VK_RETURN),
            vec![Action::SetSize(116), Action::FinishResize]
        );
        probe.click_control(&pet, Scene);
        assert!(d.take_actions().is_empty());
        for (control, expected) in [
            (Dock(1), Action::Dock(1)),
            (Refresh, Action::Refresh),
            (Visible, Action::Toggle),
            (Drop, Action::BrowseFile),
            (Petdex, Action::Petdex),
        ] {
            probe.click_control(&pet, control);
            assert_eq!(d.take_actions(), vec![expected], "{control:?}");
        }
        probe.click_control(&pet, Import);
        assert!(matches!(
            d.take_actions().as_slice(),
            [Action::ImportMenu(_, _)]
        ));
        probe.page(Page::Harnesses);
        assert_eq!(d.take_actions(), [Action::ReadLinks]);
        let harnesses = layout(Page::Harnesses, &view);
        for (control, expected) in [
            (Api, Action::ToggleApi),
            (Connect(0), Action::Connect(0)),
            (Endpoint, Action::CopyEndpoint),
            (Sample(0), Action::Signal("working")),
            (Other, Action::MoreTools),
        ] {
            probe.click_control(&harnesses, control);
            assert_eq!(d.take_actions(), vec![expected], "{control:?}");
        }
        assert_eq!(
            probe.edit(Edit::Number(Port), "55317", VK_RETURN),
            vec![Action::SetPort(55317)]
        );
        assert!(probe.edit(Edit::Number(Port), "9999", VK_ESCAPE).is_empty());
        let files: Vec<u16> = "C:\\Test 1\\pet.json\0C:\\Pépin.gif\0\0"
            .encode_utf16()
            .collect();
        unsafe {
            let n = size_of::<DROPFILES>();
            let memory = GlobalAlloc(GMEM_MOVEABLE, n + files.len() * 2);
            let ptr = GlobalLock(memory).cast::<u8>();
            ptr.cast::<DROPFILES>().write_unaligned(DROPFILES {
                pFiles: n as u32,
                fWide: 1,
                ..Default::default()
            });
            ptr.add(n)
                .cast::<u16>()
                .copy_from_nonoverlapping(files.as_ptr(), files.len());
            GlobalUnlock(memory);
            SendMessageW(d.hwnd(), WM_DROPFILES, memory as usize, 0);
        }
        assert_eq!(
            d.take_actions(),
            vec![
                Action::Import(r"C:\Test 1\pet.json".into()),
                Action::Import(r"C:\Pépin.gif".into())
            ]
        );
        // An open edit must commit when the host closes the panel even if
        // the panel is no longer active or its visibility flag is false.
        probe.page(Page::Behavior);
        probe.click_control(&behavior, Badge(Speed));
        let editor = probe.editor();
        assert!(!editor.is_null());
        unsafe {
            for unit in "158".encode_utf16() {
                SendMessageW(editor, WM_CHAR, unit as usize, 1);
            }
        }
        d.close();
        assert!(probe.editor().is_null());
        assert_eq!(d.take_actions(), vec![Action::SetSpeed(158)]);
        probe.click_control(&behavior, Quit);
        assert_eq!(d.take_actions(), vec![Action::Quit]);
    }
    if initialized {
        unsafe {
            OleUninitialize();
        }
    }
}
