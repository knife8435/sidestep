//! Dashboard geometry in 96 DPI units. Hit targets defined in controls.rs
//! also drive dynamic row widths, themes, badges and keyboard focus rings.

use super::{
    controls::{
        Control::*, Number, Page, Rect, Ui, H, MODIFIERS, SAMPLES, SCENE, SLIDERS, THEMES, W,
    },
    ink::{Ink, CENTER, LEFT, RIGHT, WRAP},
    theme::{accent, alpha},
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
        ink.fill(c.paper, Rect(0, 0, W, H), 0);
        self.header(ink);
        self.paint_scene(ink);
        self.library(ink);
        ink.fill(0x0c1e3527, Rect(382, 78, 378, 404), 18);
        let card = Rect(382, 76, 378, 404);
        ink.fill(c.card, card, 18);
        ink.outline(c.line, 1., card, 18);
        match self.page {
            Page::Pet => self.pet_controls(ink),
            Page::Agents => self.agent_controls(ink),
            Page::Desktop => self.desktop_controls(ink),
        }
        self.footer(ink);
        if self.editing.is_none() {
            if let Some(r) = self.focus.and_then(|id| self.area(id)) {
                ink.outline(c.focus, 1.8, r.inset(-2), 8);
            }
        }
        ink.outline(c.border, 1., Rect(0, 0, W - 1, H - 1), 10);
        if self.drop_over {
            ink.fill(alpha(c.paper, 242), Rect(12, 12, W - 24, H - 24), 16);
            ink.outline(c.green, 2., Rect(18, 18, W - 36, H - 36), 12);
            ink.icon("plus", 392., 238., c.green, 2.);
            ink.text(
                "Drop a pet pack here",
                23,
                2,
                c.text,
                Rect(40, 268, W - 80, 36),
                CENTER,
            );
            ink.text(
                "Folder, ZIP, pet.json, pack.json, PNG, GIF or WebP",
                15,
                0,
                c.muted,
                Rect(40, 314, W - 80, 28),
                CENTER,
            );
        }
    }

    fn header(&self, ink: &Ink) {
        let c = self.colors;
        ink.mark();
        ink.text("Sidestep", 22, 2, c.text, Rect(68, 12, 164, 39), LEFT);
        ink.fill(c.soft, Rect(242, 13, 304, 38), 12);
        for (page, name, icon, icon_dx, label_dx) in [
            (Page::Pet, "Pet", "paw", 29, 45),
            (Page::Agents, "Agents", "agents", 22, 38),
            (Page::Desktop, "Desktop", "desktop", 21, 37),
        ] {
            let Some(Rect(x, _, w, _)) = self.area(Tab(page)) else {
                continue;
            };
            let selected = self.page == page;
            if selected {
                ink.fill(0x1821402d, Rect(x, 17, w, 32), 9);
                ink.fill(c.card, Rect(x, 16, w, 32), 9);
            } else if self.over(Tab(page)) {
                ink.fill(c.hover, Rect(x, 16, w, 32), 9);
            }
            let fg = if selected { c.green } else { c.muted };
            ink.icon(icon, (x + icon_dx) as f32, 32., fg, 0.92);
            ink.text(name, 14, 1, fg, Rect(x + label_dx, 15, w - 38, 33), LEFT);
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
        ink.text(title, 13, 1, c.muted, Rect(589, 14, 72, 36), LEFT);
        ink.fill(c.line, Rect(671, 22, 1, 20), 0);
        if self.over(Minimize) {
            ink.fill(c.soft, Rect(683, 14, 37, 36), 9);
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
        let size = ((self.view.size as f32 * 0.75).round_ties_even() as i32 + 30).clamp(64, 145);
        let top = 234 - (size as f64 * 0.865).round_ties_even() as i32;
        let bounds = Rect(self.center - size / 2, top, size, size);
        ink.landscape(
            SCENE,
            self.current.as_ref().or(self.idle.as_ref()),
            bounds,
            self.pixel_art,
        );
        ink.outline(0x3231684f, 1., SCENE, 16);
        if let Some(frame) = &self.preview_bubble {
            let h = (top + size / 6 - 84).clamp(40, 57);
            let w = frame.width * h / frame.height;
            let x = (self.center - w / 2).clamp(32, 352 - w);
            ink.frame(frame, Rect(x, 84, w, h), false);
        } else if let Some(active) = self.view.activity.as_ref().filter(|_| self.view.labels) {
            let width = (44 + (active.label.encode_utf16().count() as f64 * 6.7) as i32).min(298);
            ink.fill(0xeb1b2e2b, Rect(192 - width / 2, 87, width, 27), 14);
            ink.dot(
                accent(active.event.state.id),
                (208 - width / 2) as f32,
                100.5,
                3.5,
            );
            ink.text(
                &active.label,
                12,
                1,
                0xffffffff,
                Rect(218 - width / 2, 86, width - 30, 28),
                LEFT,
            );
        }
    }

    fn library(&self, ink: &Ink) {
        let c = self.colors;
        ink.text("My pets", 18, 2, c.text, Rect(24, 281, 84, 33), LEFT);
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
            ink.fill(bg, row, 12);
            ink.outline(if selected { c.edge } else { c.line }, 1., row, 12);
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
            ink.text(source, 12, 0, fg, Rect(88, y + 25, 208, 19), LEFT);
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
            ink.outline(if self.over(Drop) { c.edge } else { c.line }, 1., r, 12);
            ink.icon("plus", 55., 410., c.muted, 1.);
            ink.text(
                "Drop a pack here or choose a file",
                13,
                0,
                c.muted,
                Rect(88, 382, 263, 53),
                LEFT,
            );
        }
        ink.text(
            "Browse Petdex",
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
            ink.text(title, 14, 1, fg, Rect(x, r.1 - 1, width, r.3), LEFT);
            if id == Import {
                ink.icon("down", 344., middle, fg, 0.86);
            }
        }
    }

    fn toggle(&self, ink: &Ink, id: super::controls::Control, on: bool) {
        let Some(Rect(x, y, ..)) = self.area(id) else {
            return;
        };
        let c = self.colors;
        let (x, y) = (x + 5, y + 6);
        let bg = match (on, self.over(id)) {
            (true, true) => c.press,
            (true, false) => c.green,
            (false, true) => c.pale,
            (false, false) => c.track,
        };
        ink.fill(bg, Rect(x, y, 42, 24), 12);
        let cx = (x + if on { 30 } else { 12 }) as f32;
        ink.dot(0x28000000, cx, (y + 13) as f32, 9.5);
        ink.dot(
            if on { c.on_green } else { 0xffffffff },
            cx,
            (y + 12) as f32,
            9.,
        );
    }

    fn badge(&self, ink: &Ink, number: Number) {
        let c = self.colors;
        let r = number.badge();
        let editing = self.editing == Some(number);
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
        } else if self.over(Badge(number)) {
            ink.outline(c.edge, 1., r, 8);
        }
        if !editing {
            let formatted =
                number.display(number.value(&self.view), self.separator) + number.spec().5;
            ink.text(
                &formatted,
                13,
                1,
                if down { c.on_green } else { c.green },
                Rect(r.0, r.1 - 1, r.2, r.3 + 1),
                CENTER,
            );
        }
    }

    fn pet_controls(&self, ink: &Ink) {
        let c = self.colors;
        ink.text("Dodge cursor", 19, 2, c.text, Rect(406, 88, 260, 29), LEFT);
        self.toggle(ink, Dodge, self.view.dodge);
        ink.text(
            "Move aside when the pointer gets close.",
            13,
            0,
            c.muted,
            Rect(406, 115, 330, 23),
            LEFT,
        );
        for number in SLIDERS {
            let (top, title, ..) = number.spec();
            let enabled = number.enabled(&self.view);
            ink.text(
                title,
                14,
                1,
                if enabled { c.text } else { c.pale },
                Rect(406, top, 215, 25),
                LEFT,
            );
            self.badge(ink, number);
            let Rect(x, y, w, _) = number.track();
            let y = y + 14;
            let distance = number.progress(&self.view) * w as f32;
            let knob = x as f32 + distance;
            ink.fill(c.soft, Rect(x - 3, y - 3, w + 6, 6), 3);
            if enabled {
                ink.fill_f(
                    c.green,
                    (x - 3) as f32,
                    (y - 3) as f32,
                    distance + 3.,
                    6.,
                    3.,
                );
                if self.over(Track(number)) {
                    ink.dot(alpha(c.green, 40), knob, y as f32, 15.);
                }
            }
            ink.dot(0x19000000, knob, (y + 1) as f32, 10.);
            ink.dot(if enabled { c.green } else { c.pale }, knob, y as f32, 9.);
            ink.dot(c.on_green, knob, y as f32, 6.25);
        }
        ink.fill(c.line, Rect(406, 318, 330, 1), 0);
        ink.text(
            "Home position",
            14,
            1,
            c.text,
            Rect(406, 390, 166, 23),
            LEFT,
        );
        ink.text(
            if self.view.dock == 3 {
                "Custom"
            } else {
                "Bottom edge"
            },
            12,
            0,
            c.muted,
            Rect(587, 390, 149, 23),
            RIGHT,
        );
        ink.fill(c.soft, Rect(406, 421, 330, 37), 10);
        for (i, label) in ["Left", "Center", "Right"].iter().enumerate() {
            let i = i as i32;
            let x = 409 + i * 108;
            let selected = i == self.view.dock;
            if selected {
                ink.fill(0x1821402d, Rect(x, 425, 108, 31), 8);
                ink.fill(c.card, Rect(x, 424, 108, 31), 8);
            } else if self.over(Dock(i)) {
                ink.fill(c.hover, Rect(x, 424, 108, 31), 8);
            }
            ink.text(
                label,
                13,
                1,
                if selected { c.green } else { c.muted },
                Rect(x, 423, 108, 32),
                CENTER,
            );
        }
    }

    fn desktop_controls(&self, ink: &Ink) {
        let c = self.colors;
        for (id, title, detail, enabled) in [
            (
                Fullscreen,
                "Hide in fullscreen",
                "Show your pet again when you leave fullscreen.",
                self.view.auto_hide,
            ),
            (
                HideCapture,
                "Hide during screenshots",
                "Keep your pet out of Snipping Tool captures.",
                self.view.hide_capture,
            ),
            (
                BatterySaver,
                "Battery saver",
                "Use fewer frames and cursor checks on battery.",
                self.view.battery_saver,
            ),
        ] {
            let Some(Rect(_, y, ..)) = self.area(id) else {
                continue;
            };
            ink.text(title, 15, 1, c.text, Rect(406, y - 4, 276, 24), LEFT);
            ink.text(detail, 13, 0, c.muted, Rect(406, y + 18, 276, 20), LEFT);
            self.toggle(ink, id, enabled);
        }
        ink.fill(c.line, Rect(406, 239, 330, 1), 0);
        ink.text(
            "Global shortcuts",
            19,
            2,
            c.text,
            Rect(406, 244, 330, 29),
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
                "Press keys…"
            } else if value.is_empty() {
                "Set shortcut"
            } else {
                value
            };
            ink.text(
                title,
                14,
                1,
                c.text,
                Rect(406, r.1 - if conflict { 10 } else { 0 }, 135, 36),
                LEFT,
            );
            if conflict {
                ink.text(
                    "Unavailable",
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
        ink.fill(c.line, Rect(406, 376, 330, 1), 0);
        if self.recording.is_some() {
            ink.text(
                "Press a shortcut or choose modifiers first.",
                13,
                1,
                c.text,
                Rect(406, 377, 330, 25),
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
                    label,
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
                ink.text("Cancel", 13, 1, c.muted, r, CENTER);
            }
            ink.text(
                if self.invalid_shortcut {
                    "Try Ctrl or Alt with A–Z, 0–9 or F1–F11."
                } else {
                    "Use Ctrl or Alt with A–Z, 0–9 or F1–F11."
                },
                13,
                0,
                if self.invalid_shortcut {
                    c.red
                } else {
                    c.muted
                },
                Rect(406, 438, 330, 26),
                LEFT,
            );
        } else {
            ink.text(
                "Click a shortcut to set or change it.",
                14,
                1,
                c.text,
                Rect(406, 387, 330, 26),
                LEFT,
            );
            ink.text(
                "Use Ctrl or Alt with a letter, number or F1–F11.\nYou can also add Shift.",
                13,
                0,
                c.muted,
                Rect(406, 411, 330, 50),
                WRAP,
            );
        }
    }

    fn agent_controls(&self, ink: &Ink) {
        let c = self.colors;
        ink.text("Activity", 19, 2, c.text, Rect(406, 90, 95, 29), LEFT);
        let (style, hint) = if !self.view.labels {
            (ActivityOff, "Your pet still reacts without showing text.")
        } else if self.view.speech_bubbles {
            (Bubbles, "Show updates in speech bubbles above your pet.")
        } else {
            (Labels, "Show brief status updates above your pet.")
        };
        ink.fill(c.soft, Rect(505, 87, 231, 36), 10);
        for (id, title) in [
            (ActivityOff, "Off"),
            (Labels, "Labels"),
            (Bubbles, "Bubbles"),
        ] {
            self.segment(ink, id, title, id == style);
        }
        ink.text(hint, 13, 0, c.muted, Rect(406, 121, 334, 23), LEFT);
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
            ink.fill(alpha(color, 23), Rect(406, top + 7, 36, 36), 10);
            ink.icon(icon, 424., (top + 25) as f32, color, 1.12);
            ink.text(name, 14, 1, c.text, Rect(454, top + 1, 163, 25), LEFT);
            ink.text(status, 12, 0, fg, Rect(454, top + 24, 165, 19), LEFT);
            let r = Rect(631, top + 9, 105, 32);
            ink.fill(if over { c.mint } else { c.paper }, r, 9);
            ink.outline(if over { c.edge } else { c.line }, 1., r, 9);
            ink.text(
                button,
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
        ink.text("Local API", 14, 1, c.text, Rect(406, 303, 74, 23), LEFT);
        ink.dot(dot, 485., 315., 3.);
        ink.text(status, 12, 1, fg, Rect(495, 303, 98, 23), LEFT);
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
        ink.text("Port", 12, 1, c.muted, Rect(605, 301, 74, 23), CENTER);
        self.badge(ink, Number::Port);
        self.toggle(ink, Api, self.view.listening);
        ink.fill(c.line, Rect(406, 355, 330, 1), 0);
        ink.text(
            "Try a reaction",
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
                title,
                13,
                1,
                if active { c.green } else { c.text },
                Rect(r.0, r.1 - 1, r.2, r.3 + 1),
                CENTER,
            );
        }
        ink.icon("terminal", 416., 451., c.green, 0.94);
        ink.text(
            "Connect another tool",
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
            ink.fill(
                if selected { c.card } else { c.hover },
                Rect(x, y + 1, w, h - 2),
                8,
            );
        }
        ink.text(
            title,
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
                Rect(24, 502, 272, 46),
                WRAP,
            );
        } else if let Some(Rect(x, y, w, h)) = self.area(Startup) {
            self.toggle(ink, Startup, self.view.run_at_startup);
            ink.text(
                "Run at startup",
                14,
                1,
                if self.over(Startup) { c.green } else { c.text },
                Rect(x + 58, y, w - 58, h),
                LEFT,
            );
        }
        ink.text("Theme", 13, 1, c.muted, Rect(304, 508, 48, 36), LEFT);
        ink.fill(c.soft, Rect(352, 508, 198, 36), 10);
        for (i, mode) in THEMES.into_iter().enumerate() {
            self.segment(ink, Theme(i), mode, mode == self.view.theme);
        }
        if self.over(Quit) {
            ink.fill(c.soft, Rect(567, 508, 73, 36), 9);
        }
        ink.text(
            "Quit",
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
        ink.text("Done", 14, 1, c.on_green, Rect(652, 505, 108, 40), CENTER);
    }
}
