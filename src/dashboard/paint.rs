//! Dashboard geometry in 96 DPI units. Hit targets defined in controls.rs
//! also drive dynamic row widths, themes, badges and keyboard focus rings.

use super::{
    controls::{
        app_rule_row, Control::*, Edit, Number, Page, Rect, Ui, APP_RULES_PER_PAGE, CONTENT_W,
        DODGE_SLIDERS, H, MODIFIERS, SAMPLES, SCENE, SIDEBAR, THEMES, W,
    },
    ink::{Ink, CENTER, LEFT, RIGHT, WRAP},
    theme::{accent, alpha},
};

use sidestep_core::{
    colors::{hex, parse_hex, ThemeColors, FIELDS},
    i18n::{self, tr},
};

impl Ui {
    pub fn paint(&self, ink: &Ink, scene_only: bool) {
        let c = self.colors;
        if scene_only {
            ink.fill(c.paper, SCENE.inset(-2), 0);
            self.paint_scene(ink);
            if self.focus == Some(Scene) && self.editing.is_none() {
                ink.outline(c.focus, 1.8, SCENE.inset(-2), 8);
            }
            return;
        }
        ink.fill(c.paper, Rect(-SIDEBAR, 0, W, H), 0);
        self.header(ink);
        if self.page != Page::Behavior {
            self.paint_scene(ink);
        }
        match self.page {
            Page::Pet => {
                self.library(ink);
                self.pet_controls(ink);
            }
            Page::Behavior => {
                self.dodge_controls(ink);
                self.desktop_behavior(ink);
            }
            Page::Rules => self.desktop_app_rules(ink),
            Page::Harnesses => self.agent_controls(ink),
            Page::Accessibility => self.desktop_accessibility(ink),
            Page::System => self.system_controls(ink),
        }
        self.footer(ink);
        if self.editing.is_none() {
            if let Some(r) = self.focus.and_then(|id| self.area(id)) {
                // Compact switches share a narrow gap with the rows above and below.
                let inset = match self.focus {
                    Some(StateOnly) => 1,
                    Some(SteadyColors | ClearOnHover) => 0,
                    _ => -2,
                };
                ink.outline(c.focus, 1.8, r.inset(inset), 8);
            }
        }
        ink.outline(c.border, 1., Rect(-SIDEBAR, 0, W - 1, H - 1), 0);
        if self.drop_over {
            ink.fill(
                alpha(c.paper, 242),
                Rect(12, 12, CONTENT_W - 24, H - 24),
                16,
            );
            ink.outline(c.green, 2., Rect(18, 18, CONTENT_W - 36, H - 36), 12);
            ink.icon("plus", 392., 238., c.green, 2.);
            ink.text(
                tr("Drop a pet pack here"),
                23,
                2,
                c.text,
                Rect(40, 268, CONTENT_W - 80, 36),
                CENTER,
            );
            ink.text(
                tr("Folder, ZIP, pet.json, pack.json, PNG, GIF or WebP"),
                15,
                0,
                c.muted,
                Rect(40, 314, CONTENT_W - 80, 28),
                CENTER,
            );
        }
    }

    fn header(&self, ink: &Ink) {
        let c = self.colors;
        ink.fill(c.card, Rect(-SIDEBAR, 0, SIDEBAR, H), 0);
        ink.fill(c.line, Rect(-1, 0, 1, H), 0);
        ink.mark();
        ink.text(tr("Sidestep"), 15, 2, c.text, Rect(-83, 13, 80, 35), LEFT);
        ink.text(
            tr(self.page.name()),
            24,
            2,
            c.text,
            Rect(24, 9, 505, 45),
            LEFT,
        );
        ink.fill(c.line, Rect(24, 60, 736, 1), 0);
        for page in Page::ALL {
            let Some(r) = self.area(Tab(page)) else {
                continue;
            };
            let selected = self.page == page;
            if selected || self.over(Tab(page)) {
                ink.fill(if selected { c.mint } else { c.hover }, r, 4);
            }
            if selected {
                ink.fill(c.green, Rect(r.0, r.1 + 5, 2, r.3 - 10), 0);
            }
            ink.text(
                tr(page.name()),
                13,
                1,
                if selected { c.green } else { c.text },
                Rect(r.0 + 11, r.1, r.2 - 14, r.3),
                LEFT,
            );
        }
        if self.over(Visible) {
            ink.fill(c.soft, Rect(554, 15, 104, 34), 10);
        }
        let (icon, title) = if self.view.visible {
            ("eye", "Hide pet")
        } else {
            ("hidden", "Show pet")
        };
        ink.icon(icon, 572., 32., c.muted, 0.94);
        ink.text(tr(title), 13, 1, c.muted, Rect(589, 14, 72, 36), LEFT);
        ink.fill(c.line, Rect(671, 22, 1, 20), 0);
        if self.over(Minimize) {
            ink.fill(c.soft, Rect(683, 14, 37, 36), 4);
        }
        ink.icon("min", 702., 32., c.text, 1.);
        if self.over(Close) {
            ink.fill(c.close_hover, Rect(729, 14, 37, 36), 9);
        }
        ink.icon(
            "close",
            747.,
            32.,
            if self.over(Close) { c.red } else { c.text },
            1.,
        );
    }

    fn paint_scene(&self, ink: &Ink) {
        let mut size =
            ((self.view.size as f32 * 0.60).round_ties_even() as i32 + 27).clamp(50, 113);
        if let Some(frame) = &self.preview_bubble {
            let bubble_bottom = 105 + (frame.height as f32 / self.preview_scale).ceil() as i32;
            size = size.min((235 - bubble_bottom - 2).max(1));
        } else if self.view.labels && self.view.bubble_activity.is_some() {
            size = size.min(101);
        }
        let top = 235 - size;
        let bounds = Rect(self.center - size / 2, top, size, size);
        let c = self.colors;
        ink.fill(c.card, SCENE, 5);
        ink.text(
            tr("Live preview"),
            13,
            1,
            c.text,
            Rect(36, 80, 149, 27),
            LEFT,
        );
        if let Some(frame) = self
            .opacity_frame
            .as_ref()
            .or(self.current.as_ref())
            .or(self.idle.as_ref())
        {
            ink.frame(frame, bounds, self.pixel_art);
        }
        let opacity = format!("{}%", self.view.pet_opacity.clamp(35, 100));
        let motion = tr(if self.view.motion_reduced {
            "Reduced motion"
        } else {
            "Motion on"
        });
        let mode = i18n::format(
            "{opacity} opacity · {motion}",
            &[("opacity", &opacity), ("motion", motion)],
        );
        ink.fill(c.line, Rect(36, 237, 312, 1), 0);
        ink.text(&mode, 12, 0, c.muted, Rect(36, 240, 251, 24), LEFT);
        let bubble = super::ink::bubble_palette(
            self.view
                .bubble_activity
                .as_ref()
                .map_or("idle", |a| a.event.state.id),
            self.bubble_sample(),
            self.view.bubble_dark,
            self.view.contrast,
        );
        ink.dot(bubble.background, 331., 252., 6.);
        ink.dot(bubble.text, 344., 252., 5.);
        let contrast = self.view.contrast;
        ink.outline(c.border, 1., SCENE, 5);
        if let Some(frame) = &self.preview_bubble {
            let w = (frame.width as f32 / self.preview_scale).ceil() as i32;
            let x = (self.center - w / 2).clamp(32, 352 - w);
            ink.frame_pixels(frame, x, 105, self.preview_scale);
        } else if let Some(active) = self
            .view
            .bubble_activity
            .as_ref()
            .filter(|_| self.view.labels && !self.view.speech_bubbles)
        {
            let text = active.display_label(self.view.state_only_captions);
            let width = (44 + (text.encode_utf16().count() as f64 * 6.7) as i32).min(298);
            let label = Rect(192 - width / 2, 105, width, 27);
            ink.fill(contrast.map_or(c.paper, |c| c.background), label, 14);
            if let Some(c) = contrast {
                ink.outline(c.text, 1., label, 14);
            }
            ink.dot(
                contrast.map_or_else(|| accent(active.event.state.id), |c| c.text),
                (208 - width / 2) as f32,
                118.5,
                3.5,
            );
            ink.text(
                text,
                12,
                1,
                contrast.map_or(c.text, |c| c.text),
                Rect(218 - width / 2, 104, width - 30, 28),
                LEFT,
            );
        }
    }

    fn library(&self, ink: &Ink) {
        let c = self.colors;
        ink.text(tr("My pets"), 18, 2, c.text, Rect(24, 281, 84, 33), LEFT);
        let count = self.view.pets.len().to_string();
        let w = 22 + (count.len() as i32 - 1) * 7;
        ink.fill(c.soft, Rect(100, 287, w, 21), 7);
        ink.text(&count, 12, 1, c.muted, Rect(100, 286, w, 22), CENTER);
        if self.view.pets.len() > 2 {
            for (id, icon, x) in [(Previous, "up", 178), (Next, "down", 208)] {
                let enabled = self.area(id).is_some();
                if self.over(id) && enabled {
                    ink.fill(c.soft, Rect(x, 284, 26, 27), 8);
                }
                ink.icon(
                    icon,
                    (x + 13) as f32,
                    298.,
                    if enabled { c.text } else { c.pale },
                    1.,
                );
            }
        }
        for (i, entry) in self.view.pets.iter().enumerate().skip(self.scroll).take(2) {
            let Some(row) = self.area(Entry(i)) else {
                continue;
            };
            let y = row.1;
            let selected = entry.id == self.view.selected;
            let bg = if selected {
                c.mint
            } else if self.over(Entry(i)) {
                c.soft
            } else {
                c.card
            };
            ink.fill(bg, row, 4);
            ink.outline(if selected { c.edge } else { c.line }, 1., row, 4);
            let cached = self.thumbs.get(&entry.id);
            let image = if selected {
                self.idle.as_ref()
            } else {
                cached.and_then(|v| v.as_ref())
            };
            if let Some(frame) = image {
                ink.frame(frame, Rect(35, y + 4, 43, 43), entry.id == "pip");
            } else {
                ink.icon("paw", 55., (y + 26) as f32, c.pale, 1.);
            }
            ink.text(&entry.name, 14, 1, c.text, Rect(88, y + 5, 208, 22), LEFT);
            let (source, fg) = if !selected && matches!(cached, Some(None)) {
                ("Could not load", c.red)
            } else {
                (entry.source.as_str(), c.muted)
            };
            ink.text(tr(source), 12, 0, fg, Rect(88, y + 25, 208, 19), LEFT);
            if selected {
                let cx = if entry.managed { 305. } else { 333. };
                ink.dot(c.green, cx, (y + 26) as f32, 10.);
                ink.icon("check", cx, (y + 26) as f32, c.on_green, 0.85);
            }
            if entry.managed {
                if self.over(Manage(i)) {
                    ink.fill(c.card, Rect(322, y + 12, 28, 28), 7);
                }
                ink.icon("more", 336., (y + 26) as f32, c.muted, 1.);
            }
        }
        if let Some(r) = self.area(Drop) {
            ink.fill(c.line, Rect(r.0, r.1, r.2, 1), 0);
            ink.icon("plus", 55., 410., c.muted, 1.);
            ink.text(
                tr("Drop a pack here or choose a file"),
                13,
                0,
                c.muted,
                Rect(88, 382, 263, 53),
                LEFT,
            );
        }
        ink.text(
            tr("Browse Petdex"),
            13,
            1,
            if self.over(Petdex) { c.press } else { c.green },
            Rect(24, 445, 103, 30),
            LEFT,
        );
        ink.icon("external", 129., 460., c.green, 0.89);

        for (id, icon, title, cx, x, width) in [
            (Import, "plus", "Import", 268., 281, 55),
            (Refresh, "refresh", "Refresh", 278., 293, 62),
        ] {
            let Some(r) = self.area(id) else { continue };
            let down = self.pressed == Some(id);
            let fg = if down { c.on_green } else { c.green };
            let (fill, border) = if down {
                (c.green, c.green)
            } else if self.over(id) {
                (c.mint, c.edge)
            } else {
                (c.card, c.line)
            };
            ink.fill(fill, r, 10);
            ink.outline(border, 1., r, 10);
            let middle = r.1 as f32 + r.3 as f32 * 0.5;
            ink.icon(icon, cx, middle, fg, 1.);
            ink.text(tr(title), 14, 1, fg, Rect(x, r.1 - 1, width, r.3), LEFT);
            if id == Import {
                ink.icon("down", 344., middle, fg, 0.86);
            }
        }
    }

    fn toggle(&self, ink: &Ink, id: super::controls::Control, on: bool) {
        let Some(Rect(x, y, _, h)) = self.area(id) else {
            return;
        };
        let c = self.colors;
        let radius = if h <= 30 { 10 } else { 12 };
        let cy = y + h / 2;
        let bounds = Rect(x + 5, cy - radius, 42, 2 * radius);
        let cx = (bounds.0 + if on { 42 - radius } else { radius }) as f32;
        let knob_radius = (radius - 3) as f32;
        if let Some(contrast) = self.view.contrast {
            ink.fill(
                if on {
                    contrast.text
                } else {
                    contrast.background
                },
                bounds,
                radius,
            );
            ink.outline(contrast.text, 1., bounds, radius);
            ink.dot(
                if on {
                    contrast.background
                } else {
                    contrast.text
                },
                cx,
                cy as f32,
                knob_radius,
            );
            return;
        }
        let bg = match (on, self.over(id)) {
            (true, true) => c.press,
            (true, false) => c.green,
            (false, true) => c.pale,
            (false, false) => c.track,
        };
        ink.fill(bg, bounds, radius);
        ink.dot(0x28000000, cx, (cy + 1) as f32, knob_radius + 0.5);
        let knob = if on {
            c.on_green
        } else if sidestep_core::colors::contrast(0xffffffff, bg) < 3.
            && sidestep_core::colors::contrast(c.paper, bg) >= 3.
        {
            c.paper
        } else {
            0xffffffff
        };
        ink.dot(knob, cx, cy as f32, knob_radius);
    }

    fn badge(&self, ink: &Ink, number: Number) {
        let c = self.colors;
        let r = number.badge();
        let editing = self.editing == Some(Edit::Number(number));
        let down = self.pressed == Some(Badge(number));
        let bg = if editing {
            c.card
        } else if down {
            c.green
        } else {
            c.mint
        };
        ink.fill(bg, r, 8);
        if editing {
            ink.outline(c.focus, 1.8, r, 8);
        } else if self.over(Badge(number)) || self.view.contrast.is_some() {
            ink.outline(c.edge, 1., r, 8);
        }
        if !editing {
            let formatted =
                number.display(number.value(&self.view), self.separator) + tr(number.spec().5);
            ink.text(
                &formatted,
                13,
                3,
                if down { c.on_green } else { c.green },
                Rect(r.0, r.1 - 1, r.2, r.3 + 1),
                CENTER,
            );
        }
    }

    fn slider(&self, ink: &Ink, number: Number) {
        let c = self.colors;
        let Rect(x, y, w, _) = number.track();
        let y = y + 14;
        let distance = number.progress(&self.view) * w as f32;
        let knob = x as f32 + distance;
        let track = Rect(x - 3, y - 3, w + 6, 6);
        ink.fill(c.soft, track, 3);
        ink.fill_f(
            c.green,
            (x - 3) as f32,
            (y - 3) as f32,
            distance + 3.,
            6.,
            3.,
        );
        if self.view.contrast.is_some() {
            ink.outline(c.text, 1., track, 3);
        }
        if self.over(Track(number)) {
            ink.dot(alpha(c.green, 40), knob, y as f32, 15.);
        }
        ink.dot(0x19000000, knob, (y + 1) as f32, 10.);
        ink.dot(c.green, knob, y as f32, 9.);
        ink.dot(c.on_green, knob, y as f32, 6.25);
    }

    fn pet_controls(&self, ink: &Ink) {
        let c = self.colors;
        ink.text(tr("Pet size"), 15, 1, c.text, Rect(406, 100, 211, 25), LEFT);
        self.badge(ink, Number::Size);
        self.slider(ink, Number::Size);
        ink.fill(c.line, Rect(406, 172, 330, 1), 0);
        ink.text(
            tr("Home position"),
            15,
            1,
            c.text,
            Rect(406, 183, 174, 24),
            LEFT,
        );
        ink.text(
            tr(if self.view.dock == 3 {
                "Custom"
            } else {
                "Bottom edge"
            }),
            12,
            0,
            c.muted,
            Rect(587, 183, 149, 24),
            RIGHT,
        );
        for (i, title) in ["Left", "Center", "Right"].into_iter().enumerate() {
            self.segment(ink, Dock(i as i32), title, i as i32 == self.view.dock);
        }
        self.button(ink, MoveHome, tr("Move home"));
        ink.text(
            tr("Hold Shift or Alt while dragging to set a custom home."),
            12,
            0,
            c.muted,
            Rect(406, 308, 330, 42),
            WRAP,
        );
    }

    fn dodge_controls(&self, ink: &Ink) {
        let c = self.colors;
        ink.text(
            tr("Dodge cursor"),
            17,
            2,
            c.text,
            Rect(24, 87, 260, 28),
            LEFT,
        );
        self.toggle(ink, Dodge, self.view.dodge);
        ink.text(
            tr("Move aside when the pointer gets close."),
            13,
            0,
            c.muted,
            Rect(24, 115, 330, 23),
            LEFT,
        );
        for number in DODGE_SLIDERS {
            let (top, title, ..) = number.spec();
            ink.text(
                tr(title),
                14,
                1,
                if number.enabled(&self.view) {
                    c.text
                } else {
                    c.pale
                },
                Rect(24, top, 215, 25),
                LEFT,
            );
            self.badge(ink, number);
            self.slider(ink, number);
        }
    }

    fn button(&self, ink: &Ink, id: super::controls::Control, title: &str) {
        if let Some(r) = self.area(id) {
            let c = self.colors;
            ink.fill(if self.over(id) { c.mint } else { c.card }, r, 4);
            ink.outline(if self.over(id) { c.edge } else { c.line }, 1., r, 4);
            ink.text(title, 13, 1, c.text, r, CENTER);
        }
    }

    fn system_controls(&self, ink: &Ink) {
        let c = self.colors;
        ink.text(
            tr("Run at startup"),
            15,
            1,
            c.text,
            Rect(406, 88, 253, 24),
            LEFT,
        );
        self.toggle(ink, Startup, self.view.run_at_startup);
        ink.text(tr("Language"), 15, 1, c.text, Rect(406, 128, 151, 26), LEFT);
        self.button(ink, Language, self.language_name());
        for (i, mode) in THEMES.into_iter().enumerate() {
            self.segment(ink, Theme(i), mode, mode == self.view.theme);
        }
        if self.view.theme == "Custom" {
            let defaults = ThemeColors::defaults(super::theme::is_dark("System"));
            for (i, (label, color)) in FIELDS
                .into_iter()
                .zip([
                    defaults.accent,
                    defaults.background,
                    defaults.panel,
                    defaults.border,
                    defaults.text,
                ])
                .enumerate()
            {
                let Some(r) = self.area(CustomColor(i)) else {
                    continue;
                };
                let value = self.view.custom_colors.input(i);
                let color = parse_hex(value).unwrap_or(color);
                ink.text(tr(label), 13, 1, c.text, Rect(406, r.1, 192, r.3), LEFT);
                let swatch = Rect(605, r.1 + 5, 18, 18);
                ink.fill(color, swatch, 3);
                ink.outline(c.border, 1., swatch, 3);
                if self.editing == Some(Edit::Color(i)) {
                    ink.outline(c.focus, 1., r, 4);
                } else {
                    self.button(ink, CustomColor(i), &hex(color));
                }
            }
            self.button(ink, ResetColors, tr("Reset to defaults"));
            ink.text(
                tr("Select a hex value to edit. Blank uses the default."),
                12,
                0,
                c.muted,
                Rect(406, 413, 330, 25),
                LEFT,
            );
        }
        ink.text(tr("Updates"), 17, 2, c.text, Rect(24, 286, 330, 26), LEFT);
        ink.text(
            tr("Check on startup"),
            14,
            1,
            c.text,
            Rect(24, 322, 255, 25),
            LEFT,
        );
        self.toggle(ink, AutoUpdate, self.view.auto_update);
        let status = if self.view.update_status.is_empty() {
            tr("No update check yet.")
        } else {
            &self.view.update_status
        };
        ink.text(status, 12, 0, c.muted, Rect(24, 353, 336, 28), WRAP);
        self.button(ink, CheckUpdates, tr("Check for updates"));
        if let Some(action) = self.view.update_action {
            self.button(ink, UpdateAction, tr(action));
        }
    }

    fn desktop_behavior(&self, ink: &Ink) {
        let c = self.colors;
        for (i, (id, title, detail, enabled)) in [
            (
                Fullscreen,
                "Hide in fullscreen",
                "Show your pet again when you leave fullscreen.",
                self.view.auto_hide,
            ),
            (
                HideCapture,
                "Hide during screenshots",
                "Hide while a screenshot tool is active.",
                self.view.hide_capture,
            ),
            (
                BatterySaver,
                "Battery saver",
                "Use fewer frames and cursor checks on battery.",
                self.view.battery_saver,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 108 + i as i32 * 49;
            ink.text(tr(title), 15, 1, c.text, Rect(406, y, 276, 24), LEFT);
            ink.text(tr(detail), 13, 0, c.muted, Rect(406, y + 21, 276, 19), LEFT);
            self.toggle(ink, id, enabled);
        }
        ink.fill(c.line, Rect(406, 269, 330, 1), 0);
        ink.text(
            tr("Global shortcuts"),
            19,
            2,
            c.text,
            Rect(406, 268, 330, 29),
            LEFT,
        );
        for (i, title) in ["Show or hide pet", "Bring pet home"]
            .into_iter()
            .enumerate()
        {
            let id = Shortcut(i);
            let Some(r) = self.area(id) else { continue };
            let recording = self.recording == Some(i);
            let conflict = !recording && self.view.hotkey_conflicts[i];
            let value = &self.view.hotkeys[i];
            let text = if recording {
                tr("Press keys…")
            } else if value.is_empty() {
                tr("Set shortcut")
            } else {
                value
            };
            ink.text(
                tr(title),
                14,
                1,
                c.text,
                Rect(406, r.1 - if conflict { 10 } else { 0 }, 135, 36),
                LEFT,
            );
            if conflict {
                ink.text(
                    tr("Unavailable"),
                    12,
                    1,
                    c.red,
                    Rect(406, r.1 + 17, 135, 22),
                    LEFT,
                );
            }
            let highlight = recording || self.over(id);
            ink.fill(if highlight { c.mint } else { c.paper }, r, 9);
            ink.outline(
                if conflict {
                    c.red
                } else if highlight {
                    c.edge
                } else {
                    c.line
                },
                1.,
                r,
                9,
            );
            ink.text(
                text,
                13,
                1,
                if conflict { c.red } else { c.green },
                r,
                CENTER,
            );
            if let Some(clear) = self.area(Clear(i)) {
                let over = self.over(Clear(i));
                if over {
                    ink.fill(c.close_hover, clear, 9);
                }
                ink.icon(
                    "close",
                    721.,
                    (clear.1 + 18) as f32,
                    if over { c.red } else { c.muted },
                    0.9,
                );
            }
        }
        if self.recording.is_some() {
            ink.text(
                tr("Press a shortcut or choose modifiers first."),
                13,
                1,
                c.text,
                Rect(406, 396, 330, 23),
                LEFT,
            );
            for (mask, label) in MODIFIERS {
                let id = Modifier(mask);
                let Some(r) = self.area(id) else { continue };
                let active = self.modifiers & mask != 0;
                ink.fill(
                    if active || self.over(id) {
                        c.mint
                    } else {
                        c.soft
                    },
                    r,
                    9,
                );
                if active {
                    ink.outline(c.edge, 1., r, 9);
                }
                ink.text(
                    tr(label),
                    13,
                    1,
                    if active { c.green } else { c.text },
                    r,
                    CENTER,
                );
            }
            if let Some(r) = self.area(CancelRecording) {
                if self.over(CancelRecording) {
                    ink.fill(c.soft, r, 9);
                }
                ink.text(tr("Cancel"), 13, 1, c.muted, r, CENTER);
            }
            ink.text(
                tr(if self.invalid_shortcut {
                    "Try Ctrl or Alt with A–Z, 0–9 or F1–F11."
                } else {
                    "Use Ctrl or Alt with A–Z, 0–9 or F1–F11."
                }),
                13,
                0,
                if self.invalid_shortcut {
                    c.red
                } else {
                    c.muted
                },
                Rect(406, 454, 330, 26),
                LEFT,
            );
        } else {
            ink.text(
                tr("Click a shortcut to set or change it."),
                13,
                1,
                c.muted,
                Rect(406, 397, 330, 24),
                LEFT,
            );
        }
    }

    fn desktop_accessibility(&self, ink: &Ink) {
        let c = self.colors;
        ink.text(
            tr("Accessibility"),
            20,
            2,
            c.text,
            Rect(406, 117, 330, 30),
            LEFT,
        );
        ink.text(
            tr("Use system preferences or choose a setting."),
            13,
            0,
            c.muted,
            Rect(406, 147, 330, 24),
            LEFT,
        );
        for (id, title, detail, value) in [
            (
                ReducedMotion,
                "Reduced motion",
                "Pause dodge and sprite animation",
                self.view.reduced_motion.as_str(),
            ),
            (
                HighContrast,
                "High contrast",
                "Use higher-contrast colors",
                self.view.high_contrast.as_str(),
            ),
        ] {
            let Some(r) = self.area(id) else { continue };
            let y = r.1 - 1;
            ink.text(tr(title), 15, 1, c.text, Rect(406, y, 136, 23), LEFT);
            ink.text(tr(detail), 12, 0, c.muted, Rect(406, y + 22, 145, 37), WRAP);
            ink.fill(if self.over(id) { c.mint } else { c.soft }, r, 9);
            ink.outline(if self.over(id) { c.edge } else { c.line }, 1., r, 9);
            ink.text(tr(value), 13, 1, c.green, r, CENTER);
        }
        ink.text(
            tr("Pet opacity"),
            15,
            1,
            c.text,
            Rect(406, 307, 146, 25),
            LEFT,
        );
        ink.text(
            tr("35% to 100%"),
            12,
            0,
            c.muted,
            Rect(554, 307, 94, 25),
            RIGHT,
        );
        self.badge(ink, Number::Opacity);
        let n = Number::Opacity;
        self.slider(ink, n);
        ink.text(
            tr("Clear on hover"),
            13,
            1,
            c.text,
            Rect(406, 360, 276, 30),
            LEFT,
        );
        self.toggle(ink, ClearOnHover, self.view.clear_on_hover);
        ink.text(
            tr("Dodge pause"),
            15,
            1,
            c.text,
            Rect(406, 395, 144, 34),
            LEFT,
        );
        self.button(ink, SummonPause, &self.summon_pause_text());
        ink.text(
            &self.tip(Some(SummonPause)),
            12,
            0,
            c.muted,
            Rect(406, 431, 330, 36),
            WRAP,
        );
    }

    fn desktop_app_rules(&self, ink: &Ink) {
        let c = self.colors;
        ink.text(
            tr("Use app rules"),
            15,
            1,
            c.text,
            Rect(24, 287, 275, 36),
            LEFT,
        );
        self.toggle(ink, AppRules, self.view.app_rules_enabled);
        ink.text(
            &self.tip(Some(AppRules)),
            12,
            0,
            c.muted,
            Rect(24, 322, 336, 36),
            WRAP,
        );
        ink.text(
            tr("Hide for selected apps"),
            19,
            2,
            c.text,
            Rect(406, 111, 208, 29),
            LEFT,
        );
        if let Some(r) = self.area(AddAppRule) {
            let over = self.over(AddAppRule);
            ink.fill(if over { c.mint } else { c.soft }, r, 9);
            ink.outline(if over { c.edge } else { c.line }, 1., r, 9);
            ink.icon("plus", (r.0 + 16) as f32, (r.1 + 17) as f32, c.green, 0.82);
            ink.text(
                tr("Add app"),
                13,
                1,
                c.green,
                Rect(r.0 + 27, r.1, r.2 - 30, r.3),
                LEFT,
            );
        }
        ink.text(
            tr(if self.view.app_rules_enabled {
                "Match the active app’s executable name."
            } else {
                "Rules paused. You can still edit this list."
            }),
            12,
            0,
            c.muted,
            Rect(406, 148, 330, 31),
            WRAP,
        );
        if self.view.app_hide_rules.is_empty() {
            ink.text(
                tr("No app rules yet."),
                14,
                1,
                c.muted,
                Rect(406, 204, 330, 26),
                LEFT,
            );
            ink.text(
                tr("Add a rule to hide Sidestep over a game or app."),
                12,
                0,
                c.muted,
                Rect(406, 230, 330, 42),
                WRAP,
            );
        }
        let start = self.app_rule_page * APP_RULES_PER_PAGE;
        let count = self.view.app_hide_rules.len();
        for (i, rule) in self
            .view
            .app_hide_rules
            .iter()
            .skip(start)
            .take(APP_RULES_PER_PAGE)
            .enumerate()
        {
            let row = app_rule_row(i);
            let y = row.1;
            ink.fill(c.line, Rect(row.0, row.1 + row.3, row.2, 1), 0);
            ink.text(rule, 13, 1, c.text, Rect(418, y, 270, 38), LEFT);
            let remove_id = RemoveAppRule(start + i);
            if let Some(remove) = self.area(remove_id) {
                if self.over(remove_id) {
                    ink.fill(c.close_hover, remove, 8);
                }
                ink.icon(
                    "close",
                    (remove.0 + remove.2 / 2) as f32,
                    (remove.1 + remove.3 / 2) as f32,
                    if self.over(remove_id) { c.red } else { c.muted },
                    0.82,
                );
            }
        }
        if count > APP_RULES_PER_PAGE {
            ink.text(
                &i18n::format(
                    "{first}–{last} of {count}",
                    &[
                        ("first", &(start + 1).to_string()),
                        ("last", &(start + APP_RULES_PER_PAGE).min(count).to_string()),
                        ("count", &count.to_string()),
                    ],
                ),
                12,
                0,
                c.muted,
                Rect(406, 453, 178, 24),
                LEFT,
            );
            for (id, icon) in [(AppRulesPrevious, "up"), (AppRulesNext, "down")] {
                if let Some(r) = self.area(id) {
                    ink.fill(if self.over(id) { c.mint } else { c.soft }, r, 7);
                    ink.outline(c.line, 1., r, 7);
                    ink.icon(
                        icon,
                        (r.0 + r.2 / 2) as f32,
                        (r.1 + r.3 / 2) as f32,
                        c.text,
                        0.88,
                    );
                }
            }
        }
    }

    fn agent_controls(&self, ink: &Ink) {
        let c = self.colors;
        if self.area(BubbleDuration).is_some() {
            ink.text(
                tr("Bubble duration"),
                14,
                1,
                c.text,
                Rect(24, 291, 154, 30),
                LEFT,
            );
            self.button(ink, BubbleDuration, tr(self.view.bubble_duration.name()));
            ink.text(
                tr("Steady colors"),
                13,
                1,
                c.text,
                Rect(24, 323, 280, 29),
                LEFT,
            );
            self.toggle(ink, SteadyColors, self.view.steady_bubble_colors);
        }
        if let Some(Rect(_, y, ..)) = self.area(WorkTimeout) {
            ink.text(
                tr("Work timeout"),
                14,
                1,
                c.text,
                Rect(24, y, 154, 30),
                LEFT,
            );
            self.button(ink, WorkTimeout, &self.work_timeout_text());
            ink.text(
                &self.tip(Some(WorkTimeout)),
                12,
                0,
                c.muted,
                Rect(24, y + 29, 336, 24),
                LEFT,
            );
            if self.view.linked[0] {
                ink.text(
                    tr("Codex activity"),
                    14,
                    1,
                    c.text,
                    Rect(24, y + 63, 336, 25),
                    LEFT,
                );
                if self.view.codex_details {
                    ink.text(
                        tr("Additional activity labels enabled"),
                        12,
                        0,
                        c.muted,
                        Rect(24, y + 90, 336, 26),
                        LEFT,
                    );
                } else {
                    self.button(ink, CodexDetails, tr("Add more activity labels"));
                }
            }
        }
        ink.text(tr("Activity"), 19, 2, c.text, Rect(406, 90, 95, 29), LEFT);
        let style = if !self.view.labels {
            ActivityOff
        } else if self.view.speech_bubbles {
            Bubbles
        } else {
            Labels
        };
        ink.fill(c.soft, Rect(505, 87, 231, 36), 10);
        for (id, title) in [
            (ActivityOff, "Off"),
            (Labels, "Labels"),
            (Bubbles, "Bubbles"),
        ] {
            self.segment(ink, id, title, id == style);
        }
        ink.text(
            tr("State only"),
            13,
            1,
            if self.view.labels { c.text } else { c.muted },
            Rect(406, 123, 276, 26),
            LEFT,
        );
        if self.view.labels {
            self.toggle(ink, StateOnly, self.view.state_only_captions);
        } else {
            ink.text(tr("Off"), 13, 1, c.muted, Rect(688, 123, 52, 26), CENTER);
        }
        let rows = [
            ("Codex", "terminal", c.text),
            (
                "Claude Code",
                "sun",
                if c.dark { 0xfffea17c } else { 0xffc95b34 },
            ),
            (
                "Antigravity",
                "mountain",
                if c.dark { 0xff94b5ff } else { 0xff3a60c6 },
            ),
        ];
        for (i, (name, icon, color)) in rows.into_iter().enumerate() {
            let top = 142 + i as i32 * 52;
            let over = self.over(Connect(i));
            let (status, button, fg, button_fg) = if self.view.linked[i] {
                ("Hooks added", "Disconnect", c.green, c.muted)
            } else {
                ("Not connected", "Connect", c.muted, c.green)
            };
            let color = if self.view.contrast.is_some() {
                c.text
            } else {
                ink.fill(alpha(color, 23), Rect(406, top + 7, 36, 36), 10);
                color
            };
            ink.icon(icon, 424., (top + 25) as f32, color, 1.12);
            ink.text(name, 14, 1, c.text, Rect(454, top + 1, 163, 25), LEFT);
            ink.text(tr(status), 12, 0, fg, Rect(454, top + 24, 165, 19), LEFT);
            let r = Rect(631, top + 9, 105, 32);
            ink.fill(if over { c.mint } else { c.paper }, r, 9);
            ink.outline(if over { c.edge } else { c.line }, 1., r, 9);
            ink.text(
                tr(button),
                13,
                1,
                button_fg,
                Rect(631, top + 8, 105, 33),
                CENTER,
            );
            ink.fill(c.line, Rect(406, top + 50, 330, 1), 0);
        }
        let (status, dot, fg) = if self.view.listening {
            ("Listening", c.green, c.green)
        } else {
            ("Off", c.pale, c.muted)
        };
        ink.text(tr("Local API"), 14, 1, c.text, Rect(406, 303, 74, 23), LEFT);
        ink.dot(dot, 485., 315., 3.);
        ink.text(tr(status), 12, 1, fg, Rect(495, 303, 98, 23), LEFT);
        let endpoint = format!("http://127.0.0.1:{}/state", self.view.port);
        ink.text(
            &endpoint,
            13,
            1,
            if self.over(Endpoint) {
                c.press
            } else {
                c.green
            },
            Rect(406, 325, 174, 23),
            LEFT,
        );
        ink.icon("copy", 587., 337., c.green, 0.85);
        ink.text(tr("Port"), 12, 1, c.muted, Rect(605, 301, 74, 23), CENTER);
        self.badge(ink, Number::Port);
        self.toggle(ink, Api, self.view.listening);
        ink.fill(c.line, Rect(406, 355, 330, 1), 0);
        ink.text(
            tr("Try a reaction"),
            14,
            1,
            c.text,
            Rect(406, 362, 328, 25),
            LEFT,
        );
        for (i, title) in ["Working", "Editing", "Waiting", "Done"].iter().enumerate() {
            let Some(r) = self.area(Sample(i)) else {
                continue;
            };
            let active = self
                .view
                .activity
                .as_ref()
                .is_some_and(|a| a.event.state.id == SAMPLES[i])
                || self.over(Sample(i));
            ink.fill(if active { c.mint } else { c.soft }, r, 9);
            ink.text(
                tr(title),
                13,
                1,
                if active { c.green } else { c.text },
                Rect(r.0, r.1 - 1, r.2, r.3 + 1),
                CENTER,
            );
        }
        ink.icon("terminal", 416., 451., c.green, 0.94);
        ink.text(
            tr("Connect another tool"),
            13,
            1,
            c.green,
            Rect(435, 433, 215, 35),
            LEFT,
        );
        ink.icon("right", 724., 451., c.green, 0.95);
    }

    fn segment(&self, ink: &Ink, id: super::controls::Control, title: &str, selected: bool) {
        let Some(Rect(x, y, w, h)) = self.area(id) else {
            return;
        };
        let c = self.colors;
        if selected || self.over(id) {
            let area = Rect(x, y + 1, w, h - 2);
            ink.fill(if selected { c.mint } else { c.hover }, area, 8);
            if selected && self.view.contrast.is_some() {
                ink.outline(c.text, 1., area, 8);
            }
        }
        ink.text(
            tr(title),
            13,
            1,
            if selected { c.green } else { c.muted },
            Rect(x, y, w, h - 1),
            CENTER,
        );
    }

    fn footer(&self, ink: &Ink) {
        let c = self.colors;
        ink.fill(c.line, Rect(24, 495, 736, 1), 0);
        if !self.notice.is_empty() {
            ink.text(
                &self.notice,
                13,
                1,
                if self.warning { c.red } else { c.green },
                Rect(24, 502, 522, 46),
                WRAP,
            );
        } else if let Some(focus) = self.footer_control() {
            ink.text(
                &self.focus_label(focus),
                13,
                1,
                c.muted,
                Rect(24, 502, 522, 46),
                WRAP,
            );
        }
        if self.over(Quit) {
            ink.fill(c.soft, Rect(567, 508, 73, 36), 9);
        }
        ink.text(
            tr("Quit"),
            14,
            1,
            if self.over(Quit) { c.red } else { c.muted },
            Rect(567, 506, 73, 40),
            CENTER,
        );
        ink.fill(
            if self.over(Done) { c.press } else { c.green },
            Rect(652, 507, 108, 38),
            11,
        );
        ink.text(
            tr("Done"),
            14,
            1,
            c.on_green,
            Rect(652, 505, 108, 40),
            CENTER,
        );
    }
}
