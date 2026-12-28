use super::{theme::Palette, Action, View};
use crate::sprites::Frame;
use sidestep_core::i18n::{self, tr};
use std::{collections::HashMap, ptr::null};
use windows_sys::Win32::{
    Foundation::RECT,
    Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL},
    UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_SHIFT},
};

pub const SIDEBAR: i32 = 132;
pub const CONTENT_W: i32 = 784;
pub const W: i32 = SIDEBAR + CONTENT_W;
pub const H: i32 = 558;
pub const SCENE: Rect = Rect(24, 76, 336, 192);
pub const THEMES: [&str; 5] = ["System", "Dark", "Light", "Custom", "Follow Sprite"];
pub const SAMPLES: [&str; 4] = ["working", "editing", "needs_approval", "done"];
pub const MODIFIERS: [(u32, &str); 3] = [
    (MOD_CONTROL, "Ctrl"),
    (MOD_ALT, "Alt"),
    (MOD_SHIFT, "Shift"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Pet,
    Behavior,
    Rules,
    Harnesses,
    Accessibility,
    System,
}
impl Page {
    pub const ALL: [Self; 6] = [
        Self::Pet,
        Self::Behavior,
        Self::Rules,
        Self::Harnesses,
        Self::Accessibility,
        Self::System,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Pet => "Pet",
            Self::Behavior => "Behavior",
            Self::Rules => "Rules",
            Self::Harnesses => "Harnesses",
            Self::Accessibility => "Accessibility",
            Self::System => "System",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);

impl Rect {
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        (self.0..self.0 + self.2).contains(&x) && (self.1..self.1 + self.3).contains(&y)
    }
    pub fn physical(self, scale: f32) -> RECT {
        RECT {
            left: ((self.0 + SIDEBAR) as f32 * scale) as i32,
            top: (self.1 as f32 * scale) as i32,
            right: ((self.0 + SIDEBAR + self.2) as f32 * scale).ceil() as i32,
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
    Opacity,
}
pub const DODGE_SLIDERS: [Number; 3] = [Number::Space, Number::Speed, Number::Delay];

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
            Self::Opacity => view.pet_opacity,
        }
    }

    pub fn action(self, n: i32) -> Action {
        match self {
            Self::Space => Action::SetSpace(n),
            Self::Speed => Action::SetSpeed(n),
            Self::Delay => Action::SetDelay(n),
            Self::Size => Action::SetSize(n),
            Self::Port => Action::SetPort(n as u16),
            Self::Opacity => Action::SetOpacity(n),
        }
    }

    // Logical top, title, lower and upper limits, drag step and displayed unit.
    pub fn spec(self) -> (i32, &'static str, i32, i32, i32, &'static str) {
        match self {
            Self::Space => (145, "Trigger distance", 0, 160, 4, " px"),
            Self::Speed => (202, "Dodge speed", 50, 200, 5, "%"),
            Self::Delay => (259, "Return delay", 250, 6000, 250, " s"),
            Self::Size => (100, "Pet size", 56, 280, 1, " px"),
            Self::Port => (324, "Local API port", 1, 65535, 1, ""),
            Self::Opacity => (307, "Pet opacity", 35, 100, 1, "%"),
        }
    }

    pub fn badge(self) -> Rect {
        match self {
            Self::Port => Rect(605, 324, 74, 25),
            Self::Space | Self::Speed | Self::Delay => Rect(284, self.spec().0, 76, 25),
            _ => Rect(660, self.spec().0, 76, 25),
        }
    }

    pub fn track(self) -> Rect {
        Rect(
            if DODGE_SLIDERS.contains(&self) {
                32
            } else {
                414
            },
            self.spec().0 + 25,
            314,
            28,
        )
    }

    pub fn enabled(self, v: &View) -> bool {
        self == Self::Size || self == Self::Port || self == Self::Opacity || v.dodge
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
            "{}–{}{}",
            self.display(lo, sep),
            self.display(hi, sep),
            tr(suffix)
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
    MoveHome,
    Fullscreen,
    HideCapture,
    BatterySaver,
    ReducedMotion,
    ClearOnHover,
    HighContrast,
    SummonPause,
    AppRules,
    AddAppRule,
    RemoveAppRule(usize),
    AppRulesPrevious,
    AppRulesNext,
    Shortcut(usize),
    Clear(usize),
    Modifier(u32),
    CancelRecording,
    ActivityOff,
    Labels,
    Bubbles,
    StateOnly,
    Connect(usize),
    Endpoint,
    Api,
    Sample(usize),
    Other,
    Notice,
    Startup,
    Theme(usize),
    Language,
    CustomColor(usize),
    ResetColors,
    BubbleDuration,
    SteadyColors,
    WorkTimeout,
    CodexDetails,
    CheckUpdates,
    UpdateAction,
    AutoUpdate,
    Quit,
    Done,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hit(pub Control, pub Rect);

pub const APP_RULES_PER_PAGE: usize = 6;

pub fn app_rule_row(index_on_page: usize) -> Rect {
    Rect(406, 183 + index_on_page as i32 * 45, 330, 38)
}

/// Panel-local state independent of Win32. All hit boxes use the same logical
/// coordinates as the artwork. Overlapping targets resolve front to back.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edit {
    Number(Number),
    Color(usize),
}

impl Edit {
    pub fn bounds(self) -> Rect {
        match self {
            Self::Number(n) => n.badge(),
            Self::Color(i) => color_field(i),
        }
    }
}

pub fn color_field(i: usize) -> Rect {
    Rect(632, 202 + i as i32 * 34, 104, 28)
}

pub struct Ui {
    pub view: View,
    pub colors: Palette,
    pub separator: char,
    pub page: Page,
    pub recording: Option<usize>,
    pub modifiers: u32,
    pub invalid_shortcut: bool,
    pub scroll: usize,
    pub app_rule_page: usize,
    pub notice: String,
    pub warning: bool,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    pub focus: Option<Control>,
    pub editing: Option<Edit>,
    pub drop_over: bool,
    pub thumbs: HashMap<String, Option<Frame>>,
    pub current: Option<Frame>,
    pub preview_bubble: Option<Frame>,
    pub preview_scale: f32,
    pub opacity_frame: Option<Frame>,
    /// Main visible-pixel color of the current preview frame.
    pub sprite_color: Option<u32>,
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
            app_rule_page: 0,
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
            preview_scale: 1.,
            opacity_frame: None,
            sprite_color: None,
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

    pub fn sync_preview_opacity(&mut self) {
        self.opacity_frame = self
            .current
            .as_ref()
            .filter(|_| self.view.pet_opacity < 100)
            .map(|frame| {
                let opacity = self.view.pet_opacity.clamp(35, 100) as u16;
                let pixels = frame
                    .pixels
                    .iter()
                    .map(|&value| ((u16::from(value) * opacity + 50) / 100) as u8)
                    .collect();
                Frame::new(frame.width, frame.height, pixels)
            });
    }

    pub fn bubble_sample(&self) -> Option<u32> {
        crate::sprite_color::bubble_sample(
            self.view.steady_bubble_colors,
            self.view.contrast.is_some(),
            || self.view.theme_sample,
            || self.sprite_color,
        )
    }

    // Rasterize text at the actual preview DPI and reuse it until the text,
    // color or monitor changes.
    pub fn sync_bubble(&mut self) {
        self.preview_bubble = self
            .view
            .bubble_activity
            .as_ref()
            .filter(|_| self.view.labels && self.view.speech_bubbles)
            .and_then(|active| {
                super::ink::render_bubble(
                    active.caption(self.view.state_only_captions),
                    self.bubble_sample(),
                    self.preview_scale,
                    self.view.bubble_dark,
                    self.view.contrast,
                    |w, _| (w / 2, false),
                    true,
                )
            });
    }

    pub fn layout(&mut self) {
        use Control::*;
        let count = self.view.pets.len();
        self.scroll = self.scroll.min(count.saturating_sub(2));
        let rule_count = self.view.app_hide_rules.len();
        let last_rule_page = rule_count.saturating_sub(1) / APP_RULES_PER_PAGE;
        self.app_rule_page = self.app_rule_page.min(last_rule_page);
        let hits = &mut self.hits;
        hits.clear();
        let mut hit = |control, bounds| hits.push(Hit(control, bounds));
        for (i, page) in Page::ALL.into_iter().enumerate() {
            hit(Tab(page), Rect(-120, 74 + i as i32 * 41, 108, 35));
        }
        hit(Visible, Rect(554, 14, 106, 36));
        hit(Minimize, Rect(683, 14, 37, 36));
        hit(Close, Rect(729, 14, 37, 36));
        if self.page != Page::Behavior {
            hit(Scene, SCENE);
        }
        if self.page == Page::Pet {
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
        }
        match self.page {
            Page::Behavior => {
                hit(Dodge, Rect(312, 85, 52, 36));
                for n in DODGE_SLIDERS {
                    hit(Badge(n), n.badge());
                    if n.enabled(&self.view) {
                        hit(Track(n), n.track());
                    }
                }
                for (i, control) in [Fullscreen, HideCapture, BatterySaver]
                    .into_iter()
                    .enumerate()
                {
                    hit(control, Rect(689, 112 + 49 * i as i32, 52, 36));
                }
                for (i, shortcut) in self.view.hotkeys.iter().enumerate() {
                    let y = 297 + 46 * i as i32;
                    let bound = !shortcut.is_empty();
                    hit(Shortcut(i), Rect(544, y, if bound { 153 } else { 192 }, 36));
                    if bound {
                        hit(Clear(i), Rect(705, y, 32, 36));
                    }
                }
                if self.recording.is_some() {
                    for (i, (mask, _)) in MODIFIERS.iter().enumerate() {
                        hit(Modifier(*mask), Rect(406 + 78 * i as i32, 420, 70, 32));
                    }
                    hit(CancelRecording, Rect(658, 420, 78, 32));
                }
            }
            Page::Accessibility => {
                hit(ReducedMotion, Rect(558, 185, 178, 34));
                hit(HighContrast, Rect(558, 243, 178, 34));
                hit(Badge(Number::Opacity), Number::Opacity.badge());
                hit(Track(Number::Opacity), Number::Opacity.track());
                hit(ClearOnHover, Rect(688, 360, 52, 30));
                hit(SummonPause, Rect(558, 395, 178, 34));
            }
            Page::Rules => {
                hit(AppRules, Rect(313, 287, 52, 36));
                hit(AddAppRule, Rect(628, 108, 108, 34));
                let start = self.app_rule_page * APP_RULES_PER_PAGE;
                for i in start..(start + APP_RULES_PER_PAGE).min(rule_count) {
                    let Rect(_, y, _, _) = app_rule_row(i - start);
                    hit(RemoveAppRule(i), Rect(700, y + 2, 36, 34));
                }
                if self.app_rule_page > 0 {
                    hit(AppRulesPrevious, Rect(637, 453, 40, 24));
                }
                if self.app_rule_page < last_rule_page {
                    hit(AppRulesNext, Rect(696, 453, 40, 24));
                }
            }
            Page::Harnesses => {
                let bubbles = self.view.speech_bubbles && self.view.labels;
                if bubbles {
                    hit(BubbleDuration, Rect(184, 291, 176, 30));
                    hit(SteadyColors, Rect(312, 323, 52, 29));
                }
                let timeout_y = if bubbles { 355 } else { 291 };
                hit(WorkTimeout, Rect(184, timeout_y, 176, 30));
                if self.view.linked[0] && !self.view.codex_details {
                    hit(CodexDetails, Rect(24, timeout_y + 90, 216, 31));
                }
                hit(ActivityOff, Rect(508, 89, 59, 32));
                hit(Labels, Rect(567, 89, 78, 32));
                hit(Bubbles, Rect(645, 89, 88, 32));
                if self.view.labels {
                    hit(StateOnly, Rect(688, 123, 52, 26));
                }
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
            }
            Page::Pet => {
                hit(Badge(Number::Size), Number::Size.badge());
                hit(Track(Number::Size), Number::Size.track());
                for i in 0..3 {
                    hit(Dock(i), Rect(406 + 110 * i, 217, 110, 34));
                }
                hit(MoveHome, Rect(406, 268, 330, 34));
            }
            Page::System => {
                hit(Startup, Rect(688, 86, 52, 36));
                hit(Language, Rect(563, 126, 173, 32));
                let mut x = 406;
                for (i, width) in [65, 54, 54, 67, 90].into_iter().enumerate() {
                    hit(Theme(i), Rect(x, 161, width, 31));
                    x += width;
                }
                if self.view.theme == "Custom" {
                    for i in 0..5 {
                        hit(CustomColor(i), color_field(i));
                    }
                    hit(ResetColors, Rect(406, 374, 150, 31));
                }
                if self.notice.is_empty() {
                    hit(AutoUpdate, Rect(309, 317, 52, 36));
                    if !self.view.update_busy {
                        hit(CheckUpdates, Rect(24, 383, 130, 31));
                        if self.view.update_action.is_some() {
                            hit(UpdateAction, Rect(163, 383, 197, 31));
                        }
                    }
                }
            }
        }
        if !self.notice.is_empty() {
            hit(Notice, Rect(24, 501, 522, 48));
        }
        hit(Quit, Rect(567, 508, 73, 36));
        hit(Done, Rect(652, 507, 108, 38));
        if let Some(id) = self.focus.filter(|&id| self.area(id).is_none()) {
            let sibling = match id {
                Clear(i) => Shortcut(i),
                Track(n) => Badge(n),
                RemoveAppRule(_) => AddAppRule,
                AppRulesPrevious => AppRulesNext,
                AppRulesNext => AppRulesPrevious,
                Next => Previous,
                Previous => Next,
                CodexDetails => Connect(0),
                StateOnly => ActivityOff,
                SteadyColors | BubbleDuration => WorkTimeout,
                _ => Tab(self.page),
            };
            self.focus = Some(if self.area(sibling).is_some() {
                sibling
            } else {
                Tab(self.page)
            });
        }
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
        self.hover = None;
        self.focus = Some(self.hits[next % count].0);
    }

    pub fn footer_control(&self) -> Option<Control> {
        self.hover
            .filter(|&id| {
                matches!(
                    id,
                    Control::Connect(_)
                        | Control::BubbleDuration
                        | Control::SteadyColors
                        | Control::ClearOnHover
                        | Control::MoveHome
                        | Control::StateOnly
                        | Control::ActivityOff
                        | Control::Labels
                        | Control::Bubbles
                ) && self.area(id).is_some()
            })
            .or(self.focus)
    }

    pub fn tip(&self, control: Option<Control>) -> String {
        use Control::*;
        let message = match control {
            Some(Minimize) => "Minimize",
            Some(MoveHome) => "Use arrow keys to move 8 px, Shift + arrow for 1 px. Tab to leave.",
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
                    .map(|p| value_label(&p.name, tr(&p.source)))
                    .unwrap_or_default()
            }
            Some(Manage(_)) => "Manage this import",
            Some(Petdex) => "Open the Petdex gallery in your browser",
            Some(Refresh) => "Refresh installed packs",
            Some(Badge(n)) => {
                return sidestep_core::i18n::format("Click to enter {range}. Enter to apply, Esc to cancel.",
                    &[("range", &n.range(self.separator))])
            }
            Some(Endpoint) => "Copy the POST address for local apps",
            Some(Notice) => return self.notice.clone(),
            Some(Fullscreen) => "Your pet returns after fullscreen unless you hid it yourself.",
            Some(HideCapture) => "Temporarily hide during supported screenshot capture",
            Some(BatterySaver) => "Check the pointer less often and draw fewer frames on battery",
            Some(ReducedMotion) => "Cycle System, On, and Off reduced-motion behavior",
            Some(ClearOnHover) => "Hide under the pointer when motion is reduced or Dodge cursor is off.",
            Some(HighContrast) => "Cycle System, On, and Off high-contrast colors",
            Some(SummonPause) => "Keep your pet still after you summon or drop it.",
            Some(AppRules) => "Pause app rules without deleting them.",
            Some(WorkTimeout) => "Clear work status after this much inactivity.",
            Some(SteadyColors) => "Use the idle frame’s colors throughout each animation.",
            Some(BubbleDuration) => match self.view.bubble_duration {
                sidestep_core::config::BubbleDuration::Temporary => "Fade after a short time.",
                sidestep_core::config::BubbleDuration::WhileActive => "Stay visible until work ends or times out.",
                sidestep_core::config::BubbleDuration::AlwaysVisible => "Show a quiet bubble between tasks.",
            },
            Some(AddAppRule) => "Choose an executable name to add to hide rules",
            Some(RemoveAppRule(_)) => "Remove this foreground app rule",
            Some(AppRulesPrevious) => "Show the previous app rules",
            Some(AppRulesNext) => "Show the next app rules",
            Some(ActivityOff) => "Keep agent reactions without showing text above the pet",
            Some(Labels) => "Show a compact activity label above the pet",
            Some(Bubbles) => "Show agent updates in a speech bubble",
            Some(StateOnly) => "Show only the action, without names or custom messages.",
            Some(Shortcut(i)) if self.view.hotkey_conflicts[i] => "Shortcut unavailable. Record a new shortcut or remove this one.",
            Some(Shortcut(_)) => "Press a shortcut or click modifiers first. Esc cancels. Backspace clears.",
            Some(Clear(_)) => "Remove this shortcut",
            Some(Modifier(_)) => "Choose modifiers, then press a letter, number or F1–F11",
            Some(CancelRecording) => "Cancel recording   Esc",
            Some(Startup) => "Start Sidestep when you sign in to Windows",
            Some(Theme(0)) => "Use Sidestep colors and follow Windows light or dark mode",
            Some(Theme(1)) => "Use the dark theme",
            Some(Theme(2)) => "Use the light theme",
            Some(Theme(3)) => "Use your own colors",
            Some(Theme(4)) => "Tint Settings with your pet’s main color",
            Some(Language) => "Change the language used by Sidestep",
            Some(CustomColor(_)) => "Enter a six-digit hex color. Leave blank to use the default.",
            Some(ResetColors) => "Restore the default Settings colors",
            Some(Done) => "Close settings. Your pet stays on the desktop.",
            _ => "",
        };
        sidestep_core::i18n::tr(message).into()
    }

    pub fn language_name(&self) -> &'static str {
        let selected = i18n::selected_id(&self.view.language);
        i18n::languages()
            .find(|(id, _)| *id == selected)
            .map_or(tr("System"), |(_, name)| name)
    }

    pub fn work_timeout_text(&self) -> String {
        i18n::format(
            "{minutes} min",
            &[("minutes", &self.view.work_timeout_minutes.to_string())],
        )
    }

    pub fn summon_pause_text(&self) -> String {
        let ms = self.view.summon_pause_ms;
        if ms.is_multiple_of(1000) {
            i18n::format("{seconds} s", &[("seconds", &(ms / 1000).to_string())])
        } else {
            i18n::format("{milliseconds} ms", &[("milliseconds", &ms.to_string())])
        }
    }

    /// The owner-drawn settings window has a single HWND. Keep a localized
    /// name and current value available for every keyboard focus target.
    pub fn focus_label(&self, id: Control) -> String {
        use Control::*;
        let v = &self.view;
        let toggle = |name, on| value_label(tr(name), tr(if on { "On" } else { "Off" }));
        let choice = |name, selected| {
            if selected {
                value_label(tr(name), tr("Selected"))
            } else {
                tr(name).into()
            }
        };
        let shortcuts = ["Show or hide pet", "Bring pet home"];
        let label = match id {
            Tab(page) => return choice(page.name(), page == self.page),
            Visible => {
                if v.visible {
                    "Hide pet"
                } else {
                    "Show pet"
                }
            }
            Scene => "Live preview",
            Previous => "Previous pet",
            Next => "Next pet",
            Import => "Import",
            Drop => "Drop a pack here or choose a file",
            Petdex => "Browse Petdex",
            Refresh => "Refresh",
            Dodge => return toggle("Dodge cursor", v.dodge),
            Badge(n) | Track(n) => {
                let (_, title, _, _, _, suffix) = n.spec();
                let kind = if matches!(id, Badge(_)) {
                    "Edit value"
                } else {
                    "Slider"
                };
                return value_label(
                    &value_label(tr(title), tr(kind)),
                    &(n.display(n.value(v), self.separator) + tr(suffix)),
                );
            }
            Dock(i) => return choice(["Left", "Center", "Right"][i as usize], v.dock == i),
            MoveHome => return value_label(tr("Move home"), &self.tip(Some(id))),
            Fullscreen => return toggle("Hide in fullscreen", v.auto_hide),
            HideCapture => return toggle("Hide during screenshots", v.hide_capture),
            BatterySaver => return toggle("Battery saver", v.battery_saver),
            ReducedMotion => return value_label(tr("Reduced motion"), tr(&v.reduced_motion)),
            ClearOnHover => {
                return value_label(
                    &toggle("Clear on hover", v.clear_on_hover),
                    &self.tip(Some(id)),
                )
            }
            HighContrast => return value_label(tr("High contrast"), tr(&v.high_contrast)),
            SummonPause => return value_label(tr("Dodge pause"), &self.summon_pause_text()),
            AppRules => return toggle("Use app rules", v.app_rules_enabled),
            AddAppRule => "Add app",
            RemoveAppRule(i) => {
                return value_label(tr("Remove this foreground app rule"), &v.app_hide_rules[i])
            }
            Clear(i) => return value_label(tr("Remove this shortcut"), tr(shortcuts[i])),
            Modifier(mask) => {
                if let Some((_, key)) = MODIFIERS.iter().find(|(bit, _)| *bit == mask) {
                    return toggle(key, self.modifiers & mask != 0);
                }
                return self.tip(Some(id));
            }
            Shortcut(i) => {
                return value_label(
                    tr(shortcuts[i]),
                    if self.recording == Some(i) {
                        tr(if self.invalid_shortcut {
                            "Try Ctrl or Alt with A–Z, 0–9 or F1–F11."
                        } else {
                            "Press keys…"
                        })
                    } else if v.hotkey_conflicts[i] {
                        tr("Unavailable")
                    } else if v.hotkeys[i].is_empty() {
                        tr("Set shortcut")
                    } else {
                        &v.hotkeys[i]
                    },
                );
            }
            ActivityOff | Labels | Bubbles => {
                let (name, selected, hint) = match id {
                    ActivityOff => (
                        "Off",
                        !v.labels,
                        "Your pet still reacts without showing text.",
                    ),
                    Bubbles => (
                        "Bubbles",
                        v.labels && v.speech_bubbles,
                        "Show updates in speech bubbles above your pet.",
                    ),
                    _ => (
                        "Labels",
                        v.labels && !v.speech_bubbles,
                        "Show brief status updates above your pet.",
                    ),
                };
                return value_label(&choice(name, selected), tr(hint));
            }
            StateOnly => {
                return value_label(
                    &toggle("State only", v.state_only_captions),
                    &self.tip(Some(id)),
                )
            }
            Connect(i) => {
                let action = i18n::format(
                    if v.linked[i] {
                        "Disconnect {name}"
                    } else {
                        "Connect {name}"
                    },
                    &[("name", ["Codex", "Claude Code", "Antigravity"][i])],
                );
                return value_label(
                    &action,
                    tr(if v.native_received[i] {
                        "Native signal received this run"
                    } else {
                        "No native signal this run"
                    }),
                );
            }
            Api => return toggle("Local API", v.listening),
            Sample(i) => {
                return value_label(
                    tr("Try a reaction"),
                    tr(["Working", "Editing", "Waiting", "Done"][i]),
                )
            }
            Other => "Connect another tool",
            Startup => return toggle("Run at startup", v.run_at_startup),
            Theme(i) => return choice(THEMES[i], v.theme == THEMES[i]),
            Language => return value_label(tr("Language"), self.language_name()),
            CustomColor(i) => {
                let input = v.custom_colors.input(i);
                return value_label(
                    tr(sidestep_core::colors::FIELDS[i]),
                    if input.is_empty() {
                        tr("Default")
                    } else {
                        input
                    },
                );
            }
            ResetColors => "Reset to defaults",
            BubbleDuration => {
                return value_label(
                    &value_label(tr("Bubble duration"), tr(v.bubble_duration.name())),
                    &self.tip(Some(id)),
                )
            }
            SteadyColors => {
                return value_label(
                    &toggle("Steady colors", v.steady_bubble_colors),
                    &self.tip(Some(id)),
                )
            }
            WorkTimeout => return value_label(tr("Work timeout"), &self.work_timeout_text()),
            CodexDetails => "Add more activity labels",
            CheckUpdates => "Check for updates",
            UpdateAction => v.update_action.unwrap_or("Updates"),
            AutoUpdate => return toggle("Check on startup", v.auto_update),
            Quit => "Quit",
            _ => return self.tip(Some(id)),
        };
        tr(label).into()
    }
}

fn value_label(name: &str, value: &str) -> String {
    i18n::format(
        "{control} · {value}",
        &[("control", name), ("value", value)],
    )
}
