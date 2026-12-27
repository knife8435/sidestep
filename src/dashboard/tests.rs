//! These tests use a hidden settings HWND, no global input, client settings
//! or user profiles. Set SIDESTEP_RENDER_DIR to export the comparison PNGs.

use super::{
    caption,
    controls::{app_rule_row, Control::*, DesktopSection, Number, Page, Ui, SLIDERS},
    ink::Painter,
    theme::{is_dark, Palette},
    Action, Dashboard, View,
};
use crate::sprites::PetEntry;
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
        dodge: true,
        space: 56,
        speed: 100,
        delay: 1500,
        size: 112,
        dock: 2,
        theme: theme.into(),
        labels: true,
        port: 47321,
        ..Default::default()
    }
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
    for n in SLIDERS {
        let (_, _, low, high, _, _) = n.spec();
        assert_eq!(n.value_at(414), low);
        assert_eq!(n.value_at(728), high);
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
    ui.layout();
    assert!(ui.area(Track(Speed)).is_none());
    assert!(ui.area(Badge(Speed)).is_some());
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
fn desktop_accessibility_and_app_rule_targets() {
    let mut ui = Ui::new();
    ui.view = example("Light");
    ui.view.dodge = false;
    ui.page = Page::Desktop;
    ui.desktop_section = DesktopSection::Accessibility;
    ui.layout();

    assert_eq!(
        ui.at((560, 85)),
        Some(Section(DesktopSection::Accessibility))
    );
    assert_eq!(ui.at((650, 202)), Some(ReducedMotion));
    assert_eq!(ui.at((650, 260)), Some(HighContrast));
    assert_eq!(ui.at((700, 319)), Some(Badge(Number::Opacity)));
    assert_eq!(ui.at((550, 340)), Some(Track(Number::Opacity)));
    assert_eq!(Number::Opacity.value_at(414), 35);
    assert_eq!(Number::Opacity.value_at(728), 100);

    ui.view.app_hide_rules = vec!["editor.exe".into(), "video.exe".into()];
    ui.desktop_section = DesktopSection::AppRules;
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
        super::bubble_with_sprite_color(active, sprite, 1.25, false, contrast, |w, _| {
            (w / 2, false)
        })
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
fn desktop_accessibility_and_app_rules_render_at_four_dpis() {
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
        ui.view.contrast = contrast;
        ui.view.app_hide_rules = vec!["editor.exe".into(), "video.exe".into()];
        ui.colors = Palette::with_contrast(dark, contrast);
        ui.page = Page::Desktop;
        for (section, label) in [
            (DesktopSection::Accessibility, "accessibility"),
            (DesktopSection::AppRules, "app-rules"),
        ] {
            ui.desktop_section = section;
            ui.layout();
            for percent in [100, 125, 150, 200] {
                let scale = percent as f32 / 100.;
                assert!(painter.render(&ui, scale, false));
                if percent == 100 {
                    export(&format!("{name}-{label}"), &painter);
                }
            }
        }
    }
}

#[test]
fn render_all_tabs_and_clockwise_refresh_at_four_dpis() {
    let book = PetEntry::pip().open(120, true).unwrap();
    let mut painter = Painter::new(null_mut()).unwrap();
    for mode in ["Light", "Dark"] {
        let mut ui = Ui::new();
        ui.view = example(mode);
        ui.separator = '.';
        let c = Palette::new(is_dark(mode));
        ui.colors = c;
        ui.idle = Some(book.idle().clone());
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
                let name = format!("{mode}-{percent}{suffix}");
                ui.hover = hover;
                ui.pressed = pressed;
                assert!(painter.render(&ui, scale, false));
                export(&name, &painter);
                let pixel = |x: f32, y: f32| {
                    let i =
                        (((y * scale) as i32 * painter.width + (x * scale) as i32) * 4) as usize;
                    u32::from_le_bytes(painter.pixels[i..i + 4].try_into().unwrap())
                };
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
                assert!(ink_in(691, 151, 712, 164, c.mint), "centered badge {name}");
                assert!(
                    ink_in(695, 396, 737, 411, c.card),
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
        ui.page = Page::Agents;
        ui.layout();
        for (labels, bubbles, chosen, suffix) in [
            (true, false, Labels, ""),
            (true, true, Bubbles, "-bubbles"),
            (false, true, ActivityOff, "-off"),
        ] {
            ui.view.labels = labels;
            ui.view.speech_bubbles = bubbles;
            for scale in [1., 1.25, 1.5, 2.] {
                assert!(painter.render(&ui, scale, false));
                for id in [ActivityOff, Labels, Bubbles] {
                    let r = ui.area(id).unwrap();
                    let x = (r.0 + 8) as f32 * scale;
                    let y = (r.1 + 16) as f32 * scale;
                    let i = ((y as i32 * painter.width + x as i32) * 4) as usize;
                    assert_eq!(
                        u32::from_le_bytes(painter.pixels[i..i + 4].try_into().unwrap()),
                        if chosen == id { c.card } else { c.soft }
                    );
                }
                if scale == 1. {
                    export(&format!("{mode}-agents{suffix}"), &painter);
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
        ui.view.labels = false;
        ui.sync_bubble();
        assert!(ui.preview_bubble.is_none());
        ui.view.labels = true;
        ui.sync_bubble();
        assert!(ui.preview_bubble.is_some());
        assert!(painter.render(&ui, 1., false));
        export(&format!("{mode}-reaction"), &painter);
        ui.view.activity = None;
        ui.sync_bubble();
        assert!(ui.preview_bubble.is_none());
        ui.drop_over = true;
        assert!(painter.render(&ui, 1., true));
        export(&format!("{mode}-drop"), &painter);
        ui.drop_over = false;
        ui.page = Page::Desktop;
        ui.layout();
        assert!(painter.render(&ui, 1., false));
        export(&format!("{mode}-desktop"), &painter);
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
                    let y = (ui.area(id).unwrap().1 + 18) as f32 * scale;
                    let i = ((y as i32 * painter.width + (706. * scale) as i32) * 4) as usize;
                    assert_eq!(
                        u32::from_le_bytes(painter.pixels[i..i + 4].try_into().unwrap()),
                        if enabled { c.green } else { 0xffffffff }
                    );
                }
            }
            export(&format!("{mode}-recording-{percent}"), &painter);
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
            scale: r.right as f64 / 784.,
        }
    }
    fn click(&self, x: i32, y: i32) {
        let physical = |v| (v as f64 * self.scale).round() as isize;
        let at = physical(x) | (physical(y) << 16);
        unsafe {
            SendMessageW(self.dashboard.hwnd(), WM_LBUTTONDOWN, 1, at);
            SendMessageW(self.dashboard.hwnd(), WM_LBUTTONUP, 0, at);
        }
    }
    fn editor(&self) -> HWND {
        unsafe { FindWindowExW(self.dashboard.hwnd(), null_mut(), null(), null()) }
    }
    fn edit(&self, n: Number, input: &str, key: u16) -> Vec<Action> {
        let r = n.badge();
        self.click(r.0 + r.2 / 2, r.1 + r.3 / 2);
        let child = self.editor();
        assert!(!child.is_null(), "{n:?}");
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
    for page in [Page::Pet, Page::Agents, Page::Desktop] {
        ui.page = page;
        if page == Page::Desktop {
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
fn startup_switch_tracks_the_host_on_all_tabs() {
    let mut ui = Ui::new();
    let mut painter = Painter::new(null_mut()).unwrap();
    for mode in ["Light", "Dark"] {
        let c = Palette::new(is_dark(mode));
        ui.colors = c;
        ui.view = example(mode);
        for page in [Page::Pet, Page::Agents, Page::Desktop] {
            ui.page = page;
            ui.layout();
            assert_eq!(ui.at((45, 526)), Some(Startup));
            assert_eq!(ui.at((120, 526)), Some(Startup));
            assert!(ui.tip(Some(Startup)).contains("sign in"));
            assert!(ui.tip(Some(Scene)).contains("Shift or Alt"));
            ui.focus = Some(Theme(0));
            ui.tab(true);
            assert_eq!(ui.focus, Some(Startup));
            let bounds = ui.area(Startup).unwrap();
            for scale in [1., 1.25, 1.5, 2.] {
                assert!(bounds.physical(scale).right < (304. * scale) as i32);
                for on in [false, true] {
                    ui.view.run_at_startup = on;
                    assert!(painter.render(&ui, scale, false));
                    let pixel = |x: f32| {
                        let i = (((526. * scale) as i32 * painter.width + (x * scale) as i32) * 4)
                            as usize;
                        u32::from_le_bytes(painter.pixels[i..i + 4].try_into().unwrap())
                    };
                    assert_eq!(pixel(36.), if on { c.green } else { 0xffffffff });
                    assert_eq!(pixel(54.), if on { c.on_green } else { c.track });
                }
            }
            ui.notice = "Unable to change startup.".into();
            ui.layout();
            assert!(ui.area(Startup).is_none());
            assert_eq!(ui.at((45, 526)), Some(Notice));
            ui.notice.clear();
            ui.layout();
            assert!(ui.area(Notice).is_none());
            assert_eq!(ui.area(Startup), Some(bounds));
        }
    }
}

#[test]
fn startup_clicks_and_keyboard_never_activate_through_a_notice() {
    let initialized = unsafe { OleInitialize(null()) >= 0 };
    {
        let probe = Probe::new();
        let d = &probe.dashboard;
        let mut ui = Ui::new();
        ui.view = example("System");
        ui.layout();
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
        tap(VK_RETURN);
        probe.click(120, 526);
        assert!(d.take_actions().is_empty());
        probe.click(120, 526);
        assert_eq!(d.take_actions(), [Action::ToggleStartup]);
        probe.click(425, 32);
        assert_eq!(d.take_actions(), [Action::ReadLinks]);
        probe.click(45, 526);
        assert_eq!(d.take_actions(), [Action::ToggleStartup]);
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
        probe.click(490, 32);
        probe.click(716, 130);
        probe.click(716, 179);
        probe.click(716, 228);
        assert_eq!(
            d.take_actions(),
            [
                Action::ToggleFullscreen,
                Action::ToggleCapture,
                Action::ToggleBatterySaver
            ]
        );
        probe.click(625, 297);
        tap(VK_ESCAPE);
        assert!(!d.record_registered("Ctrl+S".into()));
        assert!(d.take_actions().is_empty());
        // Use the clickable modifier picker. No keyboard input is sent to Windows.
        probe.click(625, 297);
        for x in [440, 518, 596] {
            probe.click(x, 418);
        }
        tap(VK_F11);
        assert_eq!(
            d.take_actions(),
            [Action::SetHotkey(0, "Ctrl+Alt+Shift+F11".into())]
        );
        let mut view = example("Light");
        view.hotkeys[0] = "Ctrl+Alt+Shift+F11".into();
        d.sync(view);
        probe.click(625, 345);
        assert!(d.record_registered("Ctrl+Alt+Shift+F11".into()));
        assert!(!d.record_registered("Ctrl+Alt+Shift+F11".into()));
        assert_eq!(
            d.take_actions(),
            [Action::SetHotkey(1, "Ctrl+Alt+Shift+F11".into())]
        );
        probe.click(721, 297);
        assert_eq!(d.take_actions(), [Action::SetHotkey(0, String::new())]);
        probe.click(625, 297);
        tap(VK_BACK);
        assert_eq!(d.take_actions(), [Action::SetHotkey(0, String::new())]);
        probe.click(625, 345);
        tap(VK_F12);
        assert!(d.take_actions().is_empty());
        probe.click(698, 418);
        assert!(!d.record_registered("Ctrl+S".into()));
        probe.click(625, 345);
        unsafe { SendMessageW(d.hwnd(), WM_ACTIVATE, WA_INACTIVE as usize, 0) };
        assert!(!d.record_registered("Ctrl+S".into()));
        probe.click(625, 345);
        probe.click(287, 32);
        assert!(!d.record_registered("Ctrl+S".into()));
        assert!(d.take_actions().is_empty());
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
        probe.click(425, 32);
        assert_eq!(d.take_actions(), [Action::ReadLinks]);
        let mut view = example("Light");
        for (x, labels, bubbles) in [
            (687, true, true),
            (535, false, true),
            (609, true, false),
            (535, false, false),
        ] {
            probe.click(x, 105);
            assert_eq!(
                d.take_actions(),
                [Action::SetActivityStyle { labels, bubbles }]
            );
            view.labels = labels;
            view.speech_bubbles = bubbles;
            d.sync(view.clone());
        }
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
        let book = PetEntry::pip().open(120, true).unwrap();
        d.preview(&book, 0, 0., false);
        for (x, mode) in [(390, "System"), (460, "Light"), (518, "Dark")] {
            probe.click(x, 526);
            assert_eq!(d.take_actions(), vec![Action::Theme(mode)]);
            d.sync(example(mode));
        }
        assert_eq!(
            probe.edit(Space, "999", VK_RETURN),
            vec![Action::SetSpace(160)]
        );
        assert_eq!(probe.edit(Space, "73", 0), vec![Action::SetSpace(73)]);
        assert_eq!(
            probe.edit(Speed, "143", VK_TAB),
            vec![Action::SetSpeed(143)]
        );
        unsafe {
            SendMessageW(d.hwnd(), WM_KEYDOWN, VK_END as usize, 1);
        }
        assert_eq!(d.take_actions(), vec![Action::SetSpeed(200)]);
        assert!(probe.edit(Speed, "89", VK_ESCAPE).is_empty());
        assert!(probe.edit(Speed, "bad", VK_RETURN).is_empty());
        probe.click(120, 520);
        assert_eq!(
            probe.edit(Delay, "2.375", VK_RETURN),
            vec![Action::SetDelay(2375)]
        );
        assert_eq!(
            probe.edit(Size, "116", VK_RETURN),
            vec![Action::SetSize(116), Action::FinishResize]
        );
        probe.click(571, 241);
        assert_eq!(d.take_actions(), vec![Action::SetSpeed(125)]);
        probe.click(192, 178);
        assert!(d.preview(&book, 16, 0.016, false));
        for (x, y, expected) in [
            (713, 104, Action::ToggleDodge),
            (566, 439, Action::Dock(1)),
            (305, 460, Action::Refresh),
            (575, 32, Action::Toggle),
            (70, 408, Action::BrowseFile),
            (425, 32, Action::ReadLinks),
            (715, 326, Action::ToggleApi),
            (660, 156, Action::Connect(0)),
            (450, 337, Action::CopyEndpoint),
            (455, 408, Action::Signal("working")),
            (500, 452, Action::MoreTools),
        ] {
            probe.click(x, y);
            assert_eq!(d.take_actions(), vec![expected], "button at {x},{y}");
        }
        assert_eq!(
            probe.edit(Port, "55317", VK_RETURN),
            vec![Action::SetPort(55317)]
        );
        assert!(probe.edit(Port, "9999", VK_ESCAPE).is_empty());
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
        probe.click(313, 28);
        probe.click(698, 214);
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
        probe.click(600, 525);
        assert_eq!(d.take_actions(), vec![Action::Quit]);
    }
    if initialized {
        unsafe {
            OleUninitialize();
        }
    }
}
