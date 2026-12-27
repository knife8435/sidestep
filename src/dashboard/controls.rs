use super::{theme::Palette, Action, View};
use crate::sprites::Frame;
use std::{collections::HashMap, ptr::null};
use windows_sys::Win32::{
    Foundation::RECT,
    Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL},
    UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_SHIFT},
};

pub const W: i32 = 784;
pub const H: i32 = 558;
pub const SCENE: Rect = Rect(24, 76, 336, 192);
pub const THEMES: [&str; 3] = ["System", "Light", "Dark"];
pub const SAMPLES: [&str; 4] = ["working", "editing", "needs_approval", "done"];
pub const MODIFIERS: [(u32, &str); 3] = [
    (MOD_CONTROL, "Ctrl"),
    (MOD_ALT, "Alt"),
    (MOD_SHIFT, "Shift"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Pet,
    Agents,
    Desktop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);

impl Rect {
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        (self.0..self.0 + self.2).contains(&x) && (self.1..self.1 + self.3).contains(&y)
    }
    pub fn physical(self, scale: f32) -> RECT {
        RECT {
            left: (self.0 as f32 * scale) as i32,
            top: (self.1 as f32 * scale) as i32,
            right: ((self.0 + self.2) as f32 * scale).ceil() as i32,
            bottom: ((self.1 + self.3) as f32 * scale).ceil() as i32,
        }
    }
    pub fn inset(self, n: i32) -> Self {
        Rect(self.0 + n, self.1 + n, self.2 - n * 2, self.3 - n * 2)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Number {
    Space,
    Speed,
    Delay,
    Size,
    Port,
}
pub const SLIDERS: [Number; 4] = [Number::Space, Number::Speed, Number::Delay, Number::Size];

pub fn decimal_separator() -> char {
    let mut buf = [0; 5];
    unsafe {
        GetLocaleInfoEx(null(), LOCALE_SDECIMAL, buf.as_mut_ptr(), buf.len() as i32);
    }
    char::from_u32(buf[0] as u32)
        .filter(|&c| c != '\0')
        .unwrap_or('.')
}

impl Number {
    pub fn value(self, view: &View) -> i32 {
        match self {
            Self::Space => view.space,
            Self::Speed => view.speed,
            Self::Delay => view.delay,
            Self::Size => view.size,
            Self::Port => view.port.into(),
        }
    }

    pub fn action(self, n: i32) -> Action {
        match self {
            Self::Space => Action::SetSpace(n),
            Self::Speed => Action::SetSpeed(n),
            Self::Delay => Action::SetDelay(n),
            Self::Size => Action::SetSize(n),
            Self::Port => Action::SetPort(n as u16),
        }
    }

    // Logical top, title, lower and upper limits, drag step and displayed unit.
    pub fn spec(self) -> (i32, &'static str, i32, i32, i32, &'static str) {
        match self {
            Self::Space => (145, "Trigger distance", 0, 160, 4, " px"),
            Self::Speed => (202, "Dodge speed", 50, 200, 5, "%"),
            Self::Delay => (259, "Return delay", 250, 6000, 250, " s"),
            Self::Size => (329, "Pet size", 56, 280, 1, " px"),
            Self::Port => (324, "Local API port", 1, 65535, 1, ""),
        }
    }

    pub fn badge(self) -> Rect {
        if self == Self::Port {
            Rect(605, 324, 74, 25)
        } else {
            Rect(660, self.spec().0, 76, 25)
        }
    }

    pub fn track(self) -> Rect {
        Rect(414, self.spec().0 + 25, 314, 28)
    }

    pub fn enabled(self, v: &View) -> bool {
        self == Self::Size || self == Self::Port || v.dodge
    }

    pub fn progress(self, view: &View) -> f32 {
        let (_, _, lo, hi, _, _) = self.spec();
        (self.value(view).clamp(lo, hi) - lo) as f32 / (hi - lo) as f32
    }

    pub fn value_at(self, x: i32) -> i32 {
        let Rect(left, _, width, _) = self.track();
        let (_, _, lo, hi, _, _) = self.spec();
        self.snap(lo as f32 + ((x - left) as f32 / width as f32).clamp(0., 1.) * (hi - lo) as f32)
    }

    pub fn snap(self, raw: f32) -> i32 {
        let (_, _, lo, hi, step, _) = self.spec();
        lo + (((raw - lo as f32) / step as f32).round_ties_even() as i32 * step).clamp(0, hi - lo)
    }

    pub fn display(self, n: i32, separator: char) -> String {
        if self == Self::Delay {
            let mut s = format!("{}{}{:03}", n / 1000, separator, n % 1000);
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with(separator) {
                s.pop();
            }
            s
        } else {
            n.to_string()
        }
    }

    pub fn range(self, sep: char) -> String {
        let (_, _, lo, hi, _, suffix) = self.spec();
        format!(
            "{}–{}{suffix}",
            self.display(lo, sep),
            self.display(hi, sep)
        )
    }

    /// Parse directly in milliseconds, including midpoint rounding. Integer
    /// controls reject fractional/exponential values, even if pasted.
    pub fn parse(self, input: &str, separator: char) -> Option<i32> {
        let text = input.trim();
        if text.len() > 32 {
            return None;
        }
        let negative = text.starts_with('-');
        let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
        let mut value = 0i64;
        let mut decimals = None;
        let mut digits = 0;
        for ch in unsigned.chars() {
            if self == Self::Delay && (ch == '.' || ch == separator) && decimals.is_none() {
                decimals = Some(0);
                continue;
            }
            let d = ch.to_digit(10)? as i64;
            digits += 1;
            match decimals.as_mut() {
                Some(i) => {
                    if *i < 3 {
                        value = value * 10 + d;
                    }
                    if *i == 3 && d >= 5 {
                        value += 1;
                    }
                    *i += 1;
                }
                None => value = (value * 10 + d).min(100_000),
            }
        }
        if digits == 0 {
            return None;
        }
        if self == Self::Delay {
            for _ in decimals.unwrap_or(0)..3 {
                value *= 10;
            }
        }
        if negative {
            value = -value;
        }
        let (_, _, lo, hi, _, _) = self.spec();
        Some((value as i32).clamp(lo, hi))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Tab(Page),
    Visible,
    Minimize,
    Close,
    Scene,
    Previous,
    Next,
    Import,
    Entry(usize),
    Manage(usize),
    Drop,
    Petdex,
    Refresh,
    Dodge,
    Badge(Number),
    Track(Number),
    Dock(i32),
    Fullscreen,
    HideCapture,
    BatterySaver,
    Shortcut(usize),
    Clear(usize),
    Modifier(u32),
    CancelRecording,
    ActivityOff,
    Labels,
    Bubbles,
    Connect(usize),
    Endpoint,
    Api,
    Sample(usize),
    Other,
    Notice,
    Startup,
    Theme(usize),
    Quit,
    Done,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hit(pub Control, pub Rect);

/// Panel-local state independent of Win32. All hit boxes use the same logical
/// coordinates as the artwork. Overlapping targets resolve front to back.
pub struct Ui {
    pub view: View,
    pub colors: Palette,
    pub separator: char,
    pub page: Page,
    pub recording: Option<usize>,
    pub modifiers: u32,
    pub invalid_shortcut: bool,
    pub scroll: usize,
    pub notice: String,
    pub warning: bool,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    pub focus: Option<Control>,
    pub editing: Option<Number>,
    pub drop_over: bool,
    pub thumbs: HashMap<String, Option<Frame>>,
    pub current: Option<Frame>,
    pub preview_bubble: Option<Frame>,
    pub idle: Option<Frame>,
    pub pixel_art: bool,
    pub center: i32,
    pub hits: Vec<Hit>,
}

impl Ui {
    pub fn new() -> Self {
        Self {
            view: View::default(),
            colors: Palette::new(false),
            separator: decimal_separator(),
            page: Page::Pet,
            recording: None,
            modifiers: 0,
            invalid_shortcut: false,
            scroll: 0,
            notice: String::new(),
            warning: false,
            hover: None,
            pressed: None,
            focus: None,
            editing: None,
            drop_over: false,
            thumbs: HashMap::new(),
            current: None,
            preview_bubble: None,
            idle: None,
            pixel_art: false,
            center: 192,
            hits: Vec::with_capacity(40),
        }
    }

    pub fn reveal_selected(&mut self) {
        if let Some(i) = self
            .view
            .pets
            .iter()
            .position(|p| p.id == self.view.selected)
        {
            if !(self.scroll..self.scroll + 2).contains(&i) {
                self.scroll = i.saturating_sub(1);
            }
        }
    }

    // The scene shows just the agent and action, as the compact label does.
    // Render once per activity/style change, never in the animation loop.
    pub fn sync_bubble(&mut self) {
        self.preview_bubble = self
            .view
            .activity
            .as_ref()
            .filter(|_| self.view.labels && self.view.speech_bubbles)
            .and_then(|active| {
                let mut summary = active.clone();
                summary.event.detail.clear();
                super::bubble(&summary, 2., self.colors.dark, |w, _| (w / 2, false))
            });
    }

    pub fn layout(&mut self) {
        use Control::*;
        let count = self.view.pets.len();
        self.scroll = self.scroll.min(count.saturating_sub(2));
        let hits = &mut self.hits;
        hits.clear();
        let mut hit = |control, bounds| hits.push(Hit(control, bounds));
        hit(Tab(Page::Pet), Rect(245, 15, 91, 34));
        hit(Tab(Page::Agents), Rect(337, 15, 101, 34));
        hit(Tab(Page::Desktop), Rect(439, 15, 104, 34));
        hit(Visible, Rect(554, 14, 106, 36));
        hit(Minimize, Rect(683, 14, 37, 36));
        hit(Close, Rect(729, 14, 37, 36));
        hit(Scene, SCENE);
        if self.scroll > 0 {
            hit(Previous, Rect(178, 284, 26, 27));
        }
        if self.scroll + 2 < count {
            hit(Next, Rect(208, 284, 26, 27));
        }
        hit(Import, Rect(251, 281, 109, 33));
        for i in self.scroll..count.min(self.scroll + 2) {
            let top = 325 + (i - self.scroll) as i32 * 58;
            hit(Entry(i), Rect(24, top, 336, 53));
            if self.view.pets[i].managed {
                hit(Manage(i), Rect(320, top + 10, 32, 33));
            }
        }
        if count == 1 {
            hit(Drop, Rect(24, 383, 336, 53));
        }
        hit(Petdex, Rect(23, 442, 122, 35));
        hit(Refresh, Rect(251, 444, 109, 33));
        if self.page == Page::Desktop {
            for (i, control) in [Fullscreen, HideCapture, BatterySaver]
                .into_iter()
                .enumerate()
            {
                hit(control, Rect(689, 91 + 51 * i as i32, 52, 36));
            }
            for (i, shortcut) in self.view.hotkeys.iter().enumerate() {
                let y = 279 + 48 * i as i32;
                let bound = !shortcut.is_empty();
                hit(Shortcut(i), Rect(544, y, if bound { 153 } else { 192 }, 36));
                if bound {
                    hit(Clear(i), Rect(705, y, 32, 36));
                }
            }
            if self.recording.is_some() {
                for (i, (mask, _)) in MODIFIERS.iter().enumerate() {
                    hit(Modifier(*mask), Rect(406 + 78 * i as i32, 402, 70, 32));
                }
                hit(CancelRecording, Rect(658, 402, 78, 32));
            }
        } else if self.page == Page::Agents {
            hit(ActivityOff, Rect(508, 89, 59, 32));
            hit(Labels, Rect(567, 89, 78, 32));
            hit(Bubbles, Rect(645, 89, 88, 32));
            for i in 0..3 {
                hit(Connect(i), Rect(631, 150 + i as i32 * 52, 105, 34));
            }
            hit(Endpoint, Rect(404, 325, 193, 24));
            hit(Badge(Number::Port), Number::Port.badge());
            hit(Api, Rect(689, 308, 52, 36));
            let mut x = 406;
            for (i, width) in [84, 77, 77, 68].into_iter().enumerate() {
                hit(Sample(i), Rect(x, 392, width, 32));
                x += width + 8;
            }
            hit(Other, Rect(404, 432, 333, 37));
        } else {
            hit(Dodge, Rect(689, 85, 52, 36));
            for number in SLIDERS {
                hit(Badge(number), number.badge());
                if number.enabled(&self.view) {
                    hit(Track(number), number.track());
                }
            }
            for i in 0..3 {
                hit(Dock(i), Rect(409 + 108 * i, 422, 108, 35));
            }
        }
        if self.notice.is_empty() {
            hit(Startup, Rect(19, 508, 166, 36));
        } else {
            hit(Notice, Rect(24, 501, 272, 48));
        }
        let mut x = 355;
        for (i, width) in [74, 59, 59].into_iter().enumerate() {
            hit(Theme(i), Rect(x, 510, width, 32));
            x += width;
        }
        hit(Quit, Rect(567, 508, 73, 36));
        hit(Done, Rect(652, 507, 108, 38));
    }

    pub fn over(&self, item: Control) -> bool {
        self.hover == Some(item) || self.pressed == Some(item)
    }
    pub fn area(&self, item: Control) -> Option<Rect> {
        self.hits.iter().find(|h| h.0 == item).map(|h| h.1)
    }
    pub fn at(&self, point: (i32, i32)) -> Option<Control> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.1.contains(point))
            .map(|h| h.0)
    }
    pub fn tab(&mut self, backwards: bool) {
        let count = self.hits.len();
        if count == 0 {
            return;
        }
        let index = self.hits.iter().position(|hit| Some(hit.0) == self.focus);
        let next = if backwards {
            index.unwrap_or(0) + count - 1
        } else {
            index.map_or(0, |i| i + 1)
        };
        self.focus = Some(self.hits[next % count].0);
    }

    pub fn tip(&self, control: Option<Control>) -> String {
        use Control::*;
        match control {
            Some(Minimize) => "Minimize",
            Some(Close) => "Close settings and keep the pet running",
            Some(Scene) if self.view.dodge => {
                "Move near the preview to test a dodge. Hold Shift or Alt and drag your desktop pet to set its home."
            }
            Some(Scene) | Some(Dock(_)) => {
                "Hold Shift or Alt and drag your desktop pet to set its home."
            }
            Some(Import) => "Import a file, folder or Petdex link. Ctrl+O opens a file.",
            Some(Entry(i)) => {
                return self
                    .view
                    .pets
                    .get(i)
                    .map(|p| format!("{}  ·  {}", p.name, p.source))
                    .unwrap_or_default()
            }
            Some(Manage(_)) => "Manage this import",
            Some(Petdex) => "Open the Petdex gallery in your browser",
            Some(Refresh) => "Refresh installed packs",
            Some(Badge(n)) => {
                return format!(
                    "Click to enter {}. Enter to apply, Esc to cancel.",
                    n.range(self.separator)
                )
            }
            Some(Endpoint) => "Copy the POST address for local apps",
            Some(Notice) => return self.notice.clone(),
            Some(Fullscreen) => "Your pet returns after fullscreen unless you hid it yourself.",
            Some(HideCapture) => "Keep the pet out of supported screenshots and recordings",
            Some(BatterySaver) => "Check the pointer less often and draw fewer frames on battery",
            Some(ActivityOff) => "Keep agent reactions without showing text above the pet",
            Some(Labels) => "Show a compact activity label above the pet",
            Some(Bubbles) => "Show agent updates in a speech bubble",
            Some(Shortcut(i)) if self.view.hotkey_conflicts[i] => "Shortcut unavailable. Record a new shortcut or remove this one.",
            Some(Shortcut(_)) => "Press a shortcut or click modifiers first. Esc cancels. Backspace clears.",
            Some(Clear(_)) => "Remove this shortcut",
            Some(Modifier(_)) => "Choose modifiers, then press a letter, number or F1–F11",
            Some(CancelRecording) => "Cancel recording   Esc",
            Some(Startup) => "Start Sidestep when you sign in to Windows",
            Some(Theme(0)) => "Follow the Windows app theme",
            Some(Theme(1)) => "Use the light theme",
            Some(Theme(2)) => "Use the dark theme",
            Some(Done) => "Close settings. Your pet stays on the desktop.",
            _ => "",
        }
        .into()
    }
}
