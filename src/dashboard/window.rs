use super::{
    controls::{
        Control, Control::*, Edit, Number, Page, Ui, H, SAMPLES, SCENE, SIDEBAR, THEMES, W,
    },
    drop_target,
    ink::{dimensions, Painter},
    native::{Editor, Tooltip, BLUR, EDIT_KEY},
    theme::{is_dark, Palette},
    Action, View,
};
use crate::{
    motion::{Motion, State},
    sprites::{Book, Frame, Playback},
};
use sidestep_core::{
    colors::parse_hex,
    config::BubbleDuration as DurationMode,
    i18n::{self, tr},
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    ptr::{null, null_mut},
    rc::Rc,
    sync::{
        mpsc::{self, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND},
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::*,
            Shell::DragFinish,
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: *const u16 = w!("Sidestep.Rust.Settings");
const NOTICE: usize = 1;
const THUMBNAIL: u32 = WM_APP + 47;

struct Preview {
    motion: Motion,
    playback: Playback,
    until: Option<Instant>,
}

impl Preview {
    fn new() -> Self {
        let mut motion = Motion::default();
        motion.reset(192., 82., 302.);
        Self {
            motion,
            playback: Playback::default(),
            until: None,
        }
    }
}

type Thumb = (String, Option<Frame>);

// Single UI thread. No mutable borrow of Ui is held across calls that can
// synchronously reenter the window procedure (focus, capture, move, etc.).
pub struct Panel {
    hwnd: HWND,
    wake: HWND,
    wake_msg: u32,
    actions: RefCell<Vec<Action>>,
    scale: Cell<f32>,
    minimized: Cell<bool>,
    ui: RefCell<Ui>,
    painter: RefCell<Painter>,
    preview: RefCell<Preview>,
    editor: RefCell<Option<Editor>>,
    tooltip: Option<Tooltip>,
    last_announcement: RefCell<Option<(Control, String)>>,
    thumb: RefCell<Option<Receiver<Thumb>>>,
    drops: Receiver<Vec<PathBuf>>,
    registered: bool,
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}

fn monitor(p: POINT, dpi: Option<u32>) -> (RECT, f32) {
    unsafe {
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info);
        let a = info.rcWork;
        let (mut x, mut y) = (96, 96);
        if let Some(d) = dpi {
            x = d;
        } else {
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        }
        let fit = ((a.right - a.left - 12) as f32 / W as f32)
            .min((a.bottom - a.top - 12) as f32 / H as f32);
        (a, (x as f32 / 96.).min(fit).clamp(0.6, 8.))
    }
}

fn point(l: LPARAM) -> POINT {
    POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    }
}

// Use Windows' shared cursor roles. IDC_HAND is Link Select in the active
// pointer scheme, including animated packs and accessibility sizes. Never
// copy, destroy or replace a system cursor. Reacquire it after a scheme change.
pub(super) fn system_cursor(target: Option<Control>) -> HCURSOR {
    let role = match target {
        Some(Track(_)) => IDC_SIZEWE,
        Some(_) => IDC_HAND,
        None => IDC_ARROW,
    };
    unsafe { LoadCursorW(null_mut(), role) }
}

impl Panel {
    pub fn new(icon: HICON, wake: HWND, wake_msg: u32) -> Result<Rc<Self>, String> {
        let painter = Painter::new(icon)?;
        let (area, scale) = monitor(cursor(), None);
        let (width, height) = dimensions(scale);
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                style: CS_DROPSHADOW,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hIcon: icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_APPWINDOW,
                CLASS,
                w!("Sidestep"),
                WS_POPUP | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
                area.left + (area.right - area.left - width) / 2,
                area.top + (area.bottom - area.top - height) / 2,
                width,
                height,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return Err(i18n::format(
                    "Could not open settings. {error}",
                    &[("error", &std::io::Error::last_os_error().to_string())],
                ));
            }
            let corners = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as _,
                (&corners as *const i32).cast(),
                size_of_val(&corners) as u32,
            );
            let (tx, drops) = mpsc::channel();
            let registered = drop_target::register(hwnd, tx);
            let panel = Rc::new(Self {
                hwnd,
                wake,
                wake_msg,
                actions: RefCell::default(),
                scale: Cell::new(scale),
                minimized: Cell::new(false),
                ui: RefCell::new(Ui::new()),
                painter: RefCell::new(painter),
                preview: RefCell::new(Preview::new()),
                editor: RefCell::default(),
                tooltip: Some(Tooltip::new(hwnd)),
                last_announcement: RefCell::default(),
                thumb: RefCell::default(),
                drops,
                registered,
            });
            panel.ui.borrow_mut().preview_scale = scale;
            panel.ui.borrow_mut().layout();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&panel) as isize);
            Ok(panel)
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_open(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 && IsIconic(self.hwnd) == 0 }
    }

    pub fn show(&self) {
        unsafe {
            ShowWindow(
                self.hwnd,
                if IsIconic(self.hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            // A launcher may have specified SW_HIDE for the first ShowWindow.
            if !self.is_open() {
                ShowWindow(self.hwnd, SW_SHOW);
            }
            SetForegroundWindow(self.hwnd);
            if self.editor.borrow().is_none() {
                SetFocus(self.hwnd);
            }
        }
        self.request_thumb();
        self.invalidate();
    }

    pub fn close(&self) {
        self.cancel_recording();
        self.finish_edit(true);
        if unsafe { IsWindowVisible(self.hwnd) } != 0 {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.emit(Action::Closed);
        }
    }

    pub fn take_actions(&self) -> Vec<Action> {
        self.actions.take()
    }

    fn emit(&self, action: Action) {
        let mut pending = self.actions.borrow_mut();
        pending.push(action);
        if pending.len() == 1 && !self.wake.is_null() {
            unsafe {
                PostMessageW(self.wake, self.wake_msg, 0, 0);
            }
        }
    }

    fn invalidate(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn invalidate_scene(&self) {
        unsafe {
            InvalidateRect(self.hwnd, &SCENE.physical(self.scale.get()), 0);
        }
    }

    fn announce_focus(&self) {
        let label = {
            let ui = self.ui.borrow();
            ui.focus.map(|id| (id, ui.focus_label(id)))
        };
        if *self.last_announcement.borrow() == label {
            return;
        }
        self.last_announcement.replace(label.clone());
        // UIA can call back into the window. Drop all Ui borrows first.
        if let Some((_, label)) = label {
            super::native::announce_focus(self.hwnd, &label);
        }
    }

    pub fn notify(&self, text: &str, warning: bool) {
        {
            let mut ui = self.ui.borrow_mut();
            ui.warning = warning;
            ui.notice = text.replace(['\r', '\n'], " ");
            ui.layout();
        }
        unsafe {
            if text.is_empty() {
                KillTimer(self.hwnd, NOTICE);
            } else {
                SetTimer(self.hwnd, NOTICE, if warning { 8000 } else { 3400 }, None);
            }
        }
        self.invalidate();
    }

    fn theme(&self) {
        let colors = {
            let mut ui = self.ui.borrow_mut();
            let colors = Palette::resolve(
                &ui.view.theme,
                is_dark(&ui.view.theme),
                &ui.view.custom_colors,
                ui.view.theme_sample,
                ui.view.contrast,
            );
            ui.colors = colors;
            ui.sync_bubble();
            colors
        };
        if let Some(tip) = &self.tooltip {
            tip.style(colors);
        }
        if let Some(hwnd) = self.editor_hwnd() {
            unsafe {
                InvalidateRect(hwnd, null(), 1);
            }
        }
        self.invalidate();
    }

    pub fn sync(&self, view: View) {
        let restyle;
        {
            let mut ui = self.ui.borrow_mut();
            restyle = view.theme != ui.view.theme
                || view.contrast != ui.view.contrast
                || view.theme_sample != ui.view.theme_sample
                || view.custom_colors != ui.view.custom_colors;
            let opacity = view.pet_opacity != ui.view.pet_opacity;
            let selected = view.selected != ui.view.selected;
            let list = ui
                .view
                .pets
                .iter()
                .map(|p| &p.id)
                .ne(view.pets.iter().map(|p| &p.id));
            let resample = ui.view.steady_bubble_colors != view.steady_bubble_colors
                || ui.view.contrast != view.contrast;
            let refresh = selected
                || resample
                || ui.view.bubble_dark != view.bubble_dark
                || ui.view.labels != view.labels
                || ui.view.speech_bubbles != view.speech_bubbles
                || ui.view.state_only_captions != view.state_only_captions
                || ui.view.language != view.language
                || ui.view.bubble_activity.as_ref().map(|a| a.order)
                    != view.bubble_activity.as_ref().map(|a| a.order);
            ui.view = view;
            if selected {
                ui.idle = None;
                ui.current = None;
                ui.sprite_color = None;
            } else if resample {
                ui.sprite_color = if ui.view.steady_bubble_colors || ui.view.contrast.is_some() {
                    None
                } else {
                    ui.current.as_ref().and_then(Frame::sprite_color)
                };
            }
            if opacity || selected {
                ui.sync_preview_opacity();
            }
            if refresh && !restyle {
                ui.sync_bubble();
            }
            if list {
                ui.thumbs.clear();
                self.thumb.take();
            }
            if selected || list {
                ui.reveal_selected();
            }
            ui.layout();
        }
        if restyle {
            self.theme();
        }
        if self.is_open() {
            self.request_thumb();
            self.announce_focus();
        }
        self.invalidate();
    }

    fn scroll(&self, amount: i32) {
        {
            let mut ui = self.ui.borrow_mut();
            ui.scroll = ui.scroll.saturating_add_signed(amount as isize);
            ui.layout();
        }
        self.request_thumb();
        self.invalidate();
    }

    fn page_app_rules(&self, amount: i32) {
        let mut ui = self.ui.borrow_mut();
        ui.app_rule_page = ui.app_rule_page.saturating_add_signed(amount as isize);
        ui.layout();
        drop(ui);
        self.invalidate();
    }

    // Decode one visible, unselected pet at a time. Rapidly scrolling through
    // a large library never launches a thread per entry or queues stale work.
    fn request_thumb(&self) {
        if self.thumb.borrow().is_some() {
            return;
        }
        let next = {
            let ui = self.ui.borrow();
            ui.view
                .pets
                .iter()
                .skip(ui.scroll)
                .take(2)
                .find(|p| p.id != ui.view.selected && !ui.thumbs.contains_key(&p.id))
                .cloned()
        };
        let Some(pet) = next else { return };
        let (tx, rx) = mpsc::channel();
        let hwnd = self.hwnd as usize;
        let id = pet.id.clone();
        if std::thread::Builder::new()
            .name("Pet thumbnail".into())
            .spawn(move || {
                let frame = pet.thumbnail().ok();
                if tx.send((pet.id, frame)).is_ok() {
                    unsafe {
                        PostMessageW(hwnd as HWND, THUMBNAIL, 0, 0);
                    }
                }
            })
            .is_ok()
        {
            self.thumb.replace(Some(rx));
        } else {
            self.ui.borrow_mut().thumbs.insert(id, None);
        }
    }

    fn accept_thumb(&self) {
        let Some(rx) = self.thumb.take() else { return };
        match rx.try_recv() {
            Ok((id, frame)) => {
                self.ui.borrow_mut().thumbs.insert(id, frame);
                self.invalidate();
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.thumb.replace(Some(rx));
            }
            Err(mpsc::TryRecvError::Disconnected) => return,
        }
        self.request_thumb();
    }

    pub fn preview(&self, book: &Book, now: u64, dt: f64, reduced_motion: bool) -> bool {
        if !self.is_open() {
            return false;
        }
        let mut at = cursor();
        let inside = unsafe {
            ScreenToClient(self.hwnd, &mut at) != 0 && GetForegroundWindow() == self.hwnd
        };
        let mouse = self.map(at);
        let mut ui = self.ui.borrow_mut();
        if ui.page == Page::Behavior {
            return false;
        }
        let mut demo = self.preview.borrow_mut();
        if ui.view.dodge && !reduced_motion {
            let (x, y) = if demo.until.is_some_and(|end| Instant::now() < end) {
                (185., 0.)
            } else if inside && SCENE.contains(mouse) {
                (mouse.0 as f64, (mouse.1 - 178) as f64)
            } else {
                (-500., 500.)
            };
            demo.motion.step(
                dt,
                x,
                y,
                37.,
                45.,
                (ui.view.space as f64 * 0.36).min(32.),
                ui.view.delay as f64 / 1000.,
                ui.view.speed,
            );
        } else if demo.motion.state != State::Home {
            demo.motion.reset(192., 82., 302.);
        }
        let key = match demo.motion.direction {
            1 => "right",
            -1 => "left",
            _ => ui
                .view
                .activity
                .as_ref()
                .map_or("idle", |a| a.event.state.clip),
        };
        let frame = if reduced_motion {
            book.at(key, 0)
        } else {
            demo.playback.at(book, key, now)
        };
        let center = demo.motion.x.round_ties_even() as i32;
        let new_book = ui
            .idle
            .as_ref()
            .is_none_or(|f| !Arc::ptr_eq(&f.pixels, &book.idle().pixels));
        let changed = ui
            .current
            .as_ref()
            .is_none_or(|f| !Arc::ptr_eq(&f.pixels, &frame.pixels));
        if new_book {
            ui.idle = Some(book.idle().clone());
            ui.pixel_art = book.pixel_art;
            self.invalidate();
        }
        if changed {
            ui.current = Some(frame.clone());
            ui.sync_preview_opacity();
            let color = ui.bubble_sample();
            if !ui.view.steady_bubble_colors && ui.view.contrast.is_none() {
                ui.sprite_color = frame.sprite_color();
            }
            if new_book || color != ui.bubble_sample() {
                ui.sync_bubble();
            }
        }
        if changed || center != ui.center {
            ui.center = center;
            self.invalidate_scene();
        }
        demo.motion.direction != 0 || ui.pressed.is_some()
    }

    fn map(&self, p: POINT) -> (i32, i32) {
        let scale = self.scale.get();
        (
            (p.x as f32 / scale) as i32 - SIDEBAR,
            (p.y as f32 / scale) as i32,
        )
    }

    fn screen(&self, x: i32, y: i32) -> (i32, i32) {
        let scale = self.scale.get();
        let mut p = POINT {
            x: ((x + SIDEBAR) as f32 * scale) as i32,
            y: (y as f32 * scale) as i32,
        };
        unsafe {
            ClientToScreen(self.hwnd, &mut p);
        }
        (p.x, p.y)
    }

    fn relocate(&self, p: POINT, dpi: Option<u32>) {
        let (area, scale) = monitor(p, dpi);
        if self.scale.replace(scale) != scale {
            let mut ui = self.ui.borrow_mut();
            ui.preview_scale = scale;
            ui.sync_bubble();
        }
        let (w, h) = dimensions(scale);
        unsafe {
            SetWindowPos(
                self.hwnd,
                null_mut(),
                p.x.min(area.right - w).max(area.left),
                p.y.min(area.bottom - h).max(area.top),
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let editing = self.ui.borrow().editing;
        if let (Some(editor), Some(n)) = (self.editor.borrow().as_ref(), editing) {
            editor.layout(n.bounds(), scale);
        }
        self.invalidate();
    }

    fn paint(&self, dc: HDC, dirty: Option<RECT>) {
        let scale = self.scale.get();
        let scene = SCENE.physical(scale);
        let partial = dirty.is_some_and(|r| {
            r.left >= scene.left
                && r.top >= scene.top
                && r.right <= scene.right
                && r.bottom <= scene.bottom
        });
        let (Ok(mut painter), Ok(ui)) = (self.painter.try_borrow_mut(), self.ui.try_borrow())
        else {
            return;
        };
        if painter.render(&ui, scale, partial && ui.page != Page::Behavior) {
            painter.present(dc);
        }
    }

    fn editor_hwnd(&self) -> Option<HWND> {
        self.editor.borrow().as_ref().map(|e| e.hwnd)
    }

    fn begin_edit(&self, edit: Edit) {
        self.finish_edit(true);
        let value = {
            let ui = self.ui.borrow();
            match edit {
                Edit::Number(n) => n.display(n.value(&ui.view), ui.separator),
                Edit::Color(i) => ui.view.custom_colors.input(i).into(),
            }
        };
        let Some(editor) = Editor::new(self.hwnd, &value, edit.bounds(), self.scale.get()) else {
            self.notify(tr("Could not open the value editor."), true);
            return;
        };
        let hwnd = editor.hwnd;
        self.editor.replace(Some(editor));
        {
            let mut ui = self.ui.borrow_mut();
            ui.editing = Some(edit);
            ui.focus = Some(match edit {
                Edit::Number(n) => Badge(n),
                Edit::Color(i) => CustomColor(i),
            });
        }
        Editor::show(hwnd);
        self.invalidate();
    }

    fn finish_edit(&self, apply: bool) {
        let Some(editor) = self.editor.take() else {
            return;
        };
        let edit = self.ui.borrow_mut().editing.take();
        let input = editor.text();
        drop(editor);
        if apply {
            match edit {
                Some(Edit::Number(n)) => {
                    let sep = self.ui.borrow().separator;
                    if let Some(value) = n.parse(&input, sep) {
                        self.set_number(n, value, true);
                    } else {
                        self.notify(
                            &i18n::format(
                                "Enter a number from {range}. The previous value was kept.",
                                &[("range", &n.range(sep))],
                            ),
                            true,
                        );
                    }
                }
                Some(Edit::Color(i)) if input.trim().is_empty() || parse_hex(&input).is_some() => {
                    self.emit(Action::SetCustomColor(i, input));
                }
                Some(Edit::Color(_)) => {
                    self.notify(tr("Enter a six-digit hex color, such as #206A5A."), true)
                }
                None => {}
            }
        }
        self.invalidate();
    }

    fn set_number(&self, n: Number, value: i32, finish: bool) {
        let changed = {
            let mut ui = self.ui.borrow_mut();
            let changed = n.value(&ui.view) != value;
            // Keep the next input and paint in sync even if a burst of mouse
            // messages arrives before the host drains its pending actions.
            match n {
                Number::Space => ui.view.space = value,
                Number::Speed => ui.view.speed = value,
                Number::Delay => ui.view.delay = value,
                Number::Size => ui.view.size = value,
                Number::Port => {} // Host must bind successfully before showing the new port.
                Number::Opacity => {
                    ui.view.pet_opacity = value.clamp(35, 100);
                    // The next host sync sees this optimistic value as already
                    // applied. Static and reduced-motion pets may never advance.
                    if changed {
                        ui.sync_preview_opacity();
                    }
                }
            }
            changed
        };
        if changed {
            self.emit(n.action(value));
            self.invalidate();
        }
        if finish && n == Number::Size {
            self.emit(Action::FinishResize);
        }
    }

    fn cancel_recording(&self) {
        let mut ui = self.ui.borrow_mut();
        if ui.recording.take().is_some() {
            ui.modifiers = 0;
            ui.invalid_shortcut = false;
            ui.layout();
            drop(ui);
            self.invalidate();
        }
    }

    pub fn record_registered(&self, binding: String) -> bool {
        let Some(i) = self.ui.borrow().recording else {
            return false;
        };
        self.cancel_recording();
        // Only the host can confirm that Windows accepted the shortcut.
        self.emit(Action::SetHotkey(i, binding));
        true
    }

    fn record_key(&self, key: u16, repeated: bool) -> bool {
        if self.ui.borrow().recording.is_none() {
            return false;
        }
        if repeated {
            return true;
        }
        match key {
            VK_ESCAPE => self.cancel_recording(),
            VK_DELETE | VK_BACK => return self.record_registered(String::new()),
            VK_TAB => {
                self.cancel_recording();
                return false;
            }
            VK_MENU | VK_CONTROL | VK_SHIFT | VK_LWIN | VK_RWIN => {}
            _ => {
                // Clickable modifiers also allow testing a shortcut owned by
                // another app without actually invoking its command.
                let mut mods = self.ui.borrow().modifiers;
                for (vk, mask) in [
                    (VK_CONTROL, MOD_CONTROL),
                    (VK_MENU, MOD_ALT),
                    (VK_SHIFT, MOD_SHIFT),
                    (VK_LWIN, MOD_WIN),
                    (VK_RWIN, MOD_WIN),
                ] {
                    if unsafe { GetKeyState(vk.into()) } < 0 {
                        mods |= mask;
                    }
                }
                if let Some(binding) = crate::hotkeys::binding(key.into(), mods) {
                    return self.record_registered(binding);
                }
                self.ui.borrow_mut().invalid_shortcut = true;
                self.invalidate();
            }
        }
        true
    }

    fn activate(&self, item: Control) {
        match item {
            Tab(page) => {
                {
                    let mut ui = self.ui.borrow_mut();
                    ui.page = page;
                    ui.recording = None;
                    ui.layout();
                }
                self.notify("", false);
                if page == Page::Harnesses {
                    self.emit(Action::ReadLinks);
                }
            }
            Minimize => unsafe {
                ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            Close | Done => self.close(),
            Scene => {
                if self.ui.borrow().view.dodge {
                    let mut demo = self.preview.borrow_mut();
                    demo.motion.reset(192., 82., 302.);
                    demo.until = Some(Instant::now() + Duration::from_millis(450));
                }
            }
            Previous => self.scroll(-1),
            Next => self.scroll(1),
            Visible => self.emit(Action::Toggle),
            Import => {
                let (x, y) = self.screen(225, 317);
                self.emit(Action::ImportMenu(x, y));
            }
            Entry(i) | Manage(i) => {
                let ui = self.ui.borrow();
                if let Some(pet) = ui.view.pets.get(i) {
                    if item == Entry(i) {
                        self.emit(Action::Select(pet.id.clone()));
                    } else if let Some(row) = ui.area(Entry(i)) {
                        let (x, y) = self.screen(280, row.1 + 42);
                        self.emit(Action::PetMenu(pet.id.clone(), x, y));
                    }
                }
            }
            Drop => self.emit(Action::BrowseFile),
            Petdex => self.emit(Action::Petdex),
            Refresh => {
                self.thumb.take();
                self.ui.borrow_mut().thumbs.clear();
                self.emit(Action::Refresh);
            }
            Dodge => self.emit(Action::ToggleDodge),
            Badge(n) => self.begin_edit(Edit::Number(n)),
            Track(_) => {}
            Dock(d) => self.emit(Action::Dock(d)),
            MoveHome => {
                self.ui.borrow_mut().focus = Some(MoveHome);
                self.invalidate();
                self.announce_focus();
            }
            Fullscreen => self.emit(Action::ToggleFullscreen),
            HideCapture => self.emit(Action::ToggleCapture),
            BatterySaver => self.emit(Action::ToggleBatterySaver),
            ReducedMotion => self.emit(Action::ToggleReducedMotion),
            ClearOnHover => self.emit(Action::ToggleClearOnHover),
            HighContrast => self.emit(Action::ToggleHighContrast),
            SummonPause => self.emit(Action::CycleSummonPause),
            AppRules => self.emit(Action::ToggleAppRules),
            AddAppRule => self.emit(Action::AddAppRule),
            AppRulesPrevious => self.page_app_rules(-1),
            AppRulesNext => self.page_app_rules(1),
            RemoveAppRule(i) => {
                if let Some(rule) = self.ui.borrow().view.app_hide_rules.get(i).cloned() {
                    self.emit(Action::RemoveAppRule(rule));
                }
            }
            Shortcut(i) => {
                self.notify("", false);
                let mut ui = self.ui.borrow_mut();
                ui.recording = Some(i);
                ui.focus = Some(item);
                ui.layout();
            }
            Clear(i) => self.emit(Action::SetHotkey(i, String::new())),
            Modifier(mask) => {
                let mut ui = self.ui.borrow_mut();
                ui.modifiers ^= mask;
                ui.invalid_shortcut = false;
                drop(ui);
                self.invalidate();
            }
            CancelRecording => self.cancel_recording(),
            ActivityOff | Labels | Bubbles => self.emit(Action::SetActivityStyle {
                labels: item != ActivityOff,
                bubbles: item == Bubbles
                    || (item == ActivityOff && self.ui.borrow().view.speech_bubbles),
            }),
            StateOnly => self.emit(Action::ToggleStateOnly),
            Connect(i) => self.emit(Action::Connect(i)),
            Endpoint => self.emit(Action::CopyEndpoint),
            Api => self.emit(Action::ToggleApi),
            Sample(i) => self.emit(Action::Signal(SAMPLES[i])),
            Other => self.emit(Action::MoreTools),
            Notice => self.notify("", false),
            Startup => self.emit(Action::ToggleStartup),
            Theme(i) => self.emit(Action::Theme(THEMES[i])),
            Language => {
                let ui = self.ui.borrow();
                let codes: Vec<_> = i18n::languages().map(|(id, _)| id).collect();
                let index = codes
                    .iter()
                    .position(|&code| code == i18n::selected_id(&ui.view.language))
                    .unwrap_or(0);
                self.emit(Action::Language(codes[(index + 1) % codes.len()]));
            }
            CustomColor(i) => self.begin_edit(Edit::Color(i)),
            ResetColors => self.emit(Action::ResetColors),
            SteadyColors => self.emit(Action::ToggleSteadyColors),
            BubbleDuration => {
                let current = self.ui.borrow().view.bubble_duration;
                let all = DurationMode::ALL;
                let index = all.iter().position(|&mode| mode == current).unwrap_or(0);
                self.emit(Action::SetBubbleDuration(all[(index + 1) % all.len()]));
            }
            CodexDetails => self.emit(Action::AddCodexDetails),
            WorkTimeout => self.emit(Action::CycleWorkTimeout),
            CheckUpdates => self.emit(Action::CheckUpdates),
            UpdateAction => self.emit(Action::DownloadUpdate),
            AutoUpdate => self.emit(Action::ToggleAutoUpdate),
            Quit => self.emit(Action::Quit),
        }
    }

    fn keyboard(&self, key: u16) -> bool {
        if key == VK_ESCAPE {
            self.close();
            return true;
        }
        if key == VK_O && unsafe { GetKeyState(VK_CONTROL.into()) } < 0 {
            self.emit(Action::BrowseFile);
            return true;
        }
        if key == VK_TAB {
            let backwards = unsafe { GetKeyState(VK_SHIFT.into()) } < 0;
            self.ui.borrow_mut().tab(backwards);
            self.invalidate();
            return true;
        }
        let focus = self.ui.borrow().focus;
        let Some(id) = focus else { return false };
        if self.ui.borrow().area(id).is_none() {
            return false;
        }
        if id == MoveHome {
            let ui = self.ui.borrow();
            if ui.recording.is_some() || ui.editing.is_some() {
                return false;
            }
            drop(ui);
            let step = if unsafe { GetKeyState(VK_SHIFT.into()) } < 0 {
                1
            } else {
                8
            };
            let direction = match key {
                VK_LEFT => Some((-step, 0)),
                VK_RIGHT => Some((step, 0)),
                VK_UP => Some((0, -step)),
                VK_DOWN => Some((0, step)),
                _ => None,
            };
            if let Some((dx, dy)) = direction {
                self.emit(Action::MoveHome(dx, dy));
                return true;
            }
        }
        if let Tab(page) = id {
            let pages = Page::ALL;
            let index = pages.iter().position(|p| *p == page).unwrap_or(0);
            let next = match key {
                VK_UP => (index + pages.len() - 1) % pages.len(),
                VK_DOWN => (index + 1) % pages.len(),
                VK_HOME => 0,
                VK_END => pages.len() - 1,
                _ => index,
            };
            if next != index {
                let tab = Tab(pages[next]);
                self.ui.borrow_mut().focus = Some(tab);
                self.activate(tab);
                return true;
            }
        }
        if let Track(n) = id {
            let (_, _, lo, hi, step, _) = n.spec();
            let value = n.value(&self.ui.borrow().view);
            let target = match key {
                VK_LEFT => n.snap((value - step) as f32),
                VK_RIGHT => n.snap((value + step) as f32),
                VK_HOME => lo,
                VK_END => hi,
                _ => return false,
            };
            self.set_number(n, target, true);
            return true;
        }
        if matches!(key, VK_RETURN | VK_SPACE) {
            self.activate(id);
            return true;
        }
        false
    }

    fn wheel(&self, w: WPARAM, l: LPARAM) {
        self.finish_edit(true);
        let mut physical = point(l);
        unsafe {
            ScreenToClient(self.hwnd, &mut physical);
        }
        let p = self.map(physical);
        let direction = ((w >> 16) as i16).signum() as i32;
        let over_app_rules = {
            let ui = self.ui.borrow();
            ui.page == Page::Rules && (406..737).contains(&p.0) && (183..477).contains(&p.1)
        };
        if self.ui.borrow().page == Page::Pet && p.0 < 365 && (272..490).contains(&p.1) {
            self.scroll(-direction);
        } else if over_app_rules {
            self.page_app_rules(-direction);
        } else {
            let target = self.ui.borrow().at(p);
            if let Some(Track(n)) = target {
                let v = n.value(&self.ui.borrow().view) + direction * n.spec().4;
                self.set_number(n, n.snap(v as f32), true);
            }
        }
    }

    fn mouse_down(&self, p: (i32, i32)) {
        self.finish_edit(true);
        self.last_announcement.take();
        unsafe {
            SetFocus(self.hwnd);
        }
        let target = {
            let mut ui = self.ui.borrow_mut();
            ui.focus = None;
            ui.pressed = ui.at(p);
            ui.pressed
        };
        if !matches!(target, Some(Modifier(_) | CancelRecording)) {
            self.cancel_recording();
        }
        self.invalidate();
        if target.is_none() {
            if p.1 < 62 {
                unsafe {
                    ReleaseCapture();
                    SendMessageW(self.hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
            }
            return;
        }
        unsafe {
            SetCapture(self.hwnd);
        }
        if let Some(Track(n)) = target {
            self.set_number(n, n.value_at(p.0), false);
        }
    }

    fn mouse_up(&self, p: (i32, i32)) {
        let Some(id) = self.ui.borrow_mut().pressed.take() else {
            return;
        };
        unsafe {
            ReleaseCapture();
        }
        self.invalidate();
        if let Track(n) = id {
            self.set_number(n, n.value_at(p.0), true);
        } else if self.ui.borrow().area(id).is_some_and(|r| r.contains(p)) {
            self.activate(id);
        }
    }

    fn hover(&self, at: Option<(i32, i32)>) {
        let pressed = self.ui.borrow().pressed;
        if let Some(Track(n)) = pressed {
            if let Some((x, _)) = at {
                self.set_number(n, n.value_at(x), false);
            }
            return;
        }
        let target = at.and_then(|p| self.ui.borrow().at(p));
        let text = {
            let mut ui = self.ui.borrow_mut();
            if ui.hover == target {
                return;
            }
            ui.hover = target;
            ui.tip(target)
        };
        if let Some(tip) = &self.tooltip {
            tip.set(&text);
        }
        // WM_MOUSELEAVE may already belong to the inline EDIT control or a
        // different window. Leave its cursor alone.
        if at.is_some() {
            self.set_cursor(target);
        }
        self.invalidate();
    }

    fn set_cursor(&self, target: Option<Control>) {
        let pressed = self.ui.borrow().pressed;
        let role = if matches!(pressed, Some(Track(_))) {
            pressed
        } else {
            target
        };
        let handle = system_cursor(role);
        if !handle.is_null() {
            unsafe {
                SetCursor(handle);
            }
        }
    }

    // WM_SETCURSOR can arrive before WM_MOUSEMOVE or with a stationary
    // pointer after a layout change. Hit-test the current client position.
    fn pointer_target(&self) -> Option<Option<Control>> {
        let mut p = POINT::default();
        unsafe {
            if GetCursorPos(&mut p) == 0
                || WindowFromPoint(p) != self.hwnd
                || ScreenToClient(self.hwnd, &mut p) == 0
            {
                return None;
            }
        }
        Some(self.ui.borrow().at(self.map(p)))
    }

    fn drop_files(&self, paths: Vec<PathBuf>) {
        self.cancel_recording();
        self.finish_edit(true);
        for path in paths {
            self.emit(Action::Import(path));
        }
    }

    unsafe fn message(&self, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            WM_CLOSE => self.close(),
            WM_SIZE => {
                let minimized = w == SIZE_MINIMIZED as usize;
                if minimized {
                    self.cancel_recording();
                }
                if self.minimized.replace(minimized) && !minimized {
                    self.request_thumb();
                    self.invalidate();
                    self.emit(Action::Resume);
                }
                return DefWindowProcW(self.hwnd, msg, w, l);
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(self.hwnd, &mut ps);
                self.paint(dc, Some(ps.rcPaint));
                EndPaint(self.hwnd, &ps);
            }
            WM_PRINTCLIENT if w != 0 => self.paint(w as HDC, None),
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                self.theme();
                if let Some(target) = self.pointer_target() {
                    self.set_cursor(target);
                }
            }
            WM_DPICHANGED if l != 0 => {
                let rect = &*(l as *const RECT);
                self.relocate(
                    POINT {
                        x: rect.left,
                        y: rect.top,
                    },
                    Some((w & 0xffff) as u32),
                );
            }
            WM_DISPLAYCHANGE if IsIconic(self.hwnd) == 0 => {
                let mut r = RECT::default();
                GetWindowRect(self.hwnd, &mut r);
                self.relocate(
                    POINT {
                        x: r.left,
                        y: r.top,
                    },
                    None,
                );
            }
            WM_TIMER if w == NOTICE => self.notify("", false),
            WM_KEYDOWN | WM_SYSKEYDOWN if self.record_key(w as u16, l & (1 << 30) != 0) => {
                self.announce_focus()
            }
            WM_KEYDOWN if self.keyboard(w as u16) => self.announce_focus(),
            WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => {
                self.cancel_recording();
                self.finish_edit(true);
                return DefWindowProcW(self.hwnd, msg, w, l);
            }
            WM_CTLCOLOREDIT => return Editor::style(w as HDC, self.ui.borrow().colors),
            EDIT_KEY if self.editor_hwnd() == Some(l as HWND) => {
                self.finish_edit(w as u16 != VK_ESCAPE);
                SetFocus(self.hwnd);
                if w as u16 == VK_TAB {
                    self.keyboard(VK_TAB);
                }
                self.announce_focus();
            }
            BLUR if self.editor_hwnd() == Some(l as HWND) && GetFocus() != l as HWND => {
                self.finish_edit(true)
            }
            WM_SETCURSOR if l as u16 as u32 == HTCLIENT && w == self.hwnd as usize => {
                let target = self
                    .pointer_target()
                    .unwrap_or_else(|| self.ui.borrow().hover);
                self.set_cursor(target);
                return 1;
            }
            WM_MOUSEMOVE => {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                });
                self.hover(Some(self.map(point(l))));
            }
            WM_MOUSELEAVE => self.hover(None),
            WM_MOUSEWHEEL => self.wheel(w, l),
            WM_LBUTTONDOWN => self.mouse_down(self.map(point(l))),
            WM_LBUTTONUP => self.mouse_up(self.map(point(l))),
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                let active = self.ui.borrow_mut().pressed.take();
                if active == Some(Track(Number::Size)) {
                    self.emit(Action::FinishResize);
                }
                if active.is_some() {
                    self.invalidate();
                }
                return DefWindowProcW(self.hwnd, msg, w, l);
            }
            WM_DROPFILES => {
                let paths = drop_target::names(w as _);
                DragFinish(w as _);
                self.drop_files(paths);
            }
            drop_target::FEEDBACK => {
                self.ui.borrow_mut().drop_over = w != 0;
                self.invalidate();
            }
            drop_target::RECEIVED => {
                while let Ok(paths) = self.drops.try_recv() {
                    self.drop_files(paths);
                }
            }
            THUMBNAIL => self.accept_thumb(),
            _ => return DefWindowProcW(self.hwnd, msg, w, l),
        }
        0
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // The pointer is installed only after creation and cleared before
    // destruction. Hold a temporary strong reference across nested modal loops.
    let panel = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Panel;
    if panel.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    Rc::increment_strong_count(panel);
    let this = Rc::from_raw(panel);
    this.message(msg, w, l)
}

impl std::ops::Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            drop_target::unregister(self.hwnd, self.registered);
            self.editor.take();
            self.tooltip.take();
            DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_preview_repaints_on_opacity_drag_without_a_new_frame() {
        let panel = Panel::new(null_mut(), null_mut(), 0).unwrap();
        let mut view = View {
            motion_reduced: true,
            theme: "Light".into(),
            pet_opacity: 100,
            ..View::default()
        };
        panel.sync(view.clone());
        panel.ui.borrow_mut().current = Some(Frame::new(1, 1, vec![16, 64, 192, 255]));
        panel.set_number(Number::Opacity, 50, false);
        view.pet_opacity = 50;
        panel.sync(view);
        let ui = panel.ui.borrow();
        assert_eq!(
            ui.opacity_frame.as_ref().unwrap().pixels.as_ref(),
            &[8, 32, 96, 128]
        );
    }

    #[test]
    fn static_preview_updates_caption_and_palette_without_a_new_event() {
        use crate::activity::{Board, Event};
        let mut board = Board::default();
        board.push(Event::signal("codex", "thinking").unwrap(), 0);
        let panel = Panel::new(null_mut(), null_mut(), 0).unwrap();
        let frame = Frame::new(1, 1, vec![255, 0, 0, 255]);
        let blue = frame.sprite_color();
        let mut view = View {
            theme: "Follow Sprite".into(),
            theme_sample: Some(0xffff0000),
            labels: true,
            speech_bubbles: true,
            motion_reduced: true,
            bubble_activity: board.latest(1).cloned(),
            ..View::default()
        };
        panel.ui.borrow_mut().current = Some(frame);
        view.steady_bubble_colors = true;
        panel.sync(view.clone());
        let bubble = || panel.ui.borrow().preview_bubble.clone().unwrap();
        let named = bubble();
        assert_eq!(panel.ui.borrow().bubble_sample(), view.theme_sample);
        view.state_only_captions = true;
        panel.sync(view.clone());
        let compact = bubble();
        assert!(compact.height < named.height);
        view.steady_bubble_colors = false;
        panel.sync(view.clone());
        assert_eq!(panel.ui.borrow().bubble_sample(), blue);
        assert_ne!(bubble().pixels, compact.pixels);
        view.contrast = Some(crate::accessibility::ContrastColors::fallback(true));
        panel.sync(view.clone());
        assert_eq!(panel.ui.borrow().bubble_sample(), None);
        view.contrast = None;
        view.steady_bubble_colors = true;
        panel.sync(view.clone());
        assert_eq!(bubble().pixels, compact.pixels);
        view.bubble_activity = None;
        panel.sync(view);
        assert!(panel.ui.borrow().preview_bubble.is_none());
    }

    #[test]
    fn home_keys_only_move_the_home_control_outside_edits_and_recording() {
        let panel = Panel::new(null_mut(), null_mut(), 0).unwrap();
        panel.sync(View {
            size: 112,
            ..View::default()
        });
        panel.activate(MoveHome);
        for key in [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN] {
            assert!(panel.keyboard(key));
        }
        let actions = panel.take_actions();
        assert!(
            matches!(actions.as_slice(), [Action::MoveHome(a,0),Action::MoveHome(b,0),Action::MoveHome(0,c),Action::MoveHome(0,d)] if *a < 0 && *b > 0 && *c < 0 && *d > 0)
        );
        panel.ui.borrow_mut().editing = Some(Edit::Number(Number::Size));
        assert!(!panel.keyboard(VK_DOWN));
        panel.ui.borrow_mut().editing = None;
        panel.ui.borrow_mut().recording = Some(0);
        assert!(!panel.keyboard(VK_UP));
        panel.ui.borrow_mut().recording = None;
        assert!(panel.keyboard(VK_TAB));
        assert_ne!(panel.ui.borrow().focus, Some(MoveHome));
        panel.ui.borrow_mut().focus = Some(Track(Number::Size));
        assert!(panel.keyboard(VK_RIGHT));
        assert!(matches!(
            panel.take_actions().first(),
            Some(Action::SetSize(_))
        ));
    }

    #[test]
    fn sidebar_arrows_select_pages_and_dynamic_controls_keep_focus() {
        let panel = Panel::new(null_mut(), null_mut(), 0).unwrap();
        panel.ui.borrow_mut().focus = Some(Tab(Page::Pet));
        assert!(panel.keyboard(VK_UP));
        assert_eq!(panel.ui.borrow().page, Page::System);
        assert_eq!(panel.ui.borrow().focus, Some(Tab(Page::System)));
        assert!(panel.keyboard(VK_DOWN));
        assert_eq!(panel.ui.borrow().focus, Some(Tab(Page::Pet)));
        assert!(panel.keyboard(VK_END));
        assert_eq!(panel.ui.borrow().page, Page::System);
        assert!(panel.keyboard(VK_HOME));
        assert_eq!(panel.ui.borrow().page, Page::Pet);
        let mut ui = panel.ui.borrow_mut();
        ui.page = Page::Behavior;
        ui.view.hotkeys[0] = "Ctrl+H".into();
        ui.layout();
        ui.focus = Some(Clear(0));
        ui.view.hotkeys[0].clear();
        ui.layout();
        assert_eq!(ui.focus, Some(Shortcut(0)));
    }

    #[test]
    fn active_pet_switch_invalidates_old_frames_swatches_and_theme() {
        let panel = Panel::new(null_mut(), null_mut(), 0).unwrap();
        let mut view = View {
            theme: "Follow Sprite".into(),
            theme_sample: Some(0xffbb0022),
            selected: "first".into(),
            pet_opacity: 65,
            labels: true,
            speech_bubbles: true,
            bubble_activity: Some(crate::activity::Activity::idle()),
            ..View::default()
        };
        panel.sync(view.clone());
        let (first, bubble) = {
            let mut ui = panel.ui.borrow_mut();
            ui.current = Some(Frame::new(1, 1, vec![34, 0, 187, 255]));
            ui.idle = ui.current.clone();
            ui.sprite_color = view.theme_sample;
            ui.sync_preview_opacity();
            (
                ui.colors.green,
                ui.preview_bubble.as_ref().unwrap().pixels.clone(),
            )
        };
        view.selected = "second".into();
        view.theme_sample = Some(0xff0066aa);
        panel.sync(view);
        let ui = panel.ui.borrow();
        assert!(ui.current.is_none() && ui.idle.is_none() && ui.opacity_frame.is_none());
        assert!(ui.sprite_color.is_none());
        assert_ne!(ui.colors.green, first);
        assert_ne!(ui.preview_bubble.as_ref().unwrap().pixels, bubble);
    }
}
