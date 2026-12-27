//! Dashboard geometry in 96 DPI units. Hit targets defined in controls.rs
//! also drive dynamic row widths, themes, badges and keyboard focus rings.

use super::{
    controls::{
        app_rule_row, Control::*, DesktopSection, Number, Page, Rect, Ui, APP_RULES_PER_PAGE, H,
        MODIFIERS, SAMPLES, SCENE, SLIDERS, THEMES, W,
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
                if self.view.contrast.is_some() {
                    ink.outline(c.text, 1., Rect(x, 16, w, 32), 9);
                }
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
        let contrast = self.view.contrast;
        ink.outline(contrast.map_or(0x3231684f, |c| c.text), 1., SCENE, 16);
        if let Some(frame) = &self.preview_bubble {
            let h = (top + size / 6 - 84).clamp(40, 57);
            let w = frame.width * h / frame.height;
            let x = (self.center - w / 2).clamp(32, 352 - w);
            ink.frame(frame, Rect(x, 84, w, h), false);
        } else if let Some(active) = self.view.activity.as_ref().filter(|_| self.view.labels) {
            let width = (44 + (active.label.encode_utf16().count() as f64 * 6.7) as i32).min(298);
            let label = Rect(192 - width / 2, 87, width, 27);
            ink.fill(contrast.map_or(0xeb1b2e2b, |c| c.background), label, 14);
            if let Some(c) = contrast {
                ink.outline(c.text, 1., label, 14);
            }
            ink.dot(
                contrast.map_or_else(|| accent(active.event.state.id), |c| c.text),
                (208 - width / 2) as f32,
                100.5,
                3.5,
            );
            ink.text(
                &active.label,
                12,
                1,
                contrast.map_or(0xffffffff, |c| c.text),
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
        let bounds = Rect(x, y, 42, 24);
        let cx = (x + if on { 30 } else { 12 }) as f32;
        if let Some(contrast) = self.view.contrast {
            ink.fill(
                if on {
                    contrast.text
                } else {
                    contrast.background
                },
                bounds,
                12,
            );
            ink.outline(contrast.text, 1., bounds, 12);
            ink.dot(
                if on {
                    contrast.background
                } else {
                    contrast.text
                },
                cx,
                (y + 12) as f32,
                9.,
            );
            return;
        }
        let bg = match (on, self.over(id)) {
            (true, true) => c.press,
            (true, false) => c.green,
            (false, true) => c.pale,
            (false, false) => c.track,
        };
        ink.fill(bg, bounds, 12);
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
        } else if self.over(Badge(number)) || self.view.contrast.is_some() {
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
            self.slider(ink, number);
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
        for (section, title) in [
            (DesktopSection::Behavior, "Behavior"),
            (DesktopSection::Accessibility, "Accessibility"),
            (DesktopSection::AppRules, "App rules"),
        ] {
            let id = Section(section);
            let Some(r) = self.area(id) else { continue };
            let selected = self.desktop_section == section;
            ink.fill(
                if selected {
                    c.mint
                } else if self.over(id) {
                    c.hover
                } else {
                    c.soft
                },
                r,
                9,
            );
            if selected {
                ink.outline(c.edge, 1., r, 9);
            }
            ink.text(
                title,
                13,
                1,
                if selected { c.green } else { c.muted },
                r,
                CENTER,
            );
        }
        match self.desktop_section {
            DesktopSection::Behavior => self.desktop_behavior(ink),
            DesktopSection::Accessibility => self.desktop_accessibility(ink),
            DesktopSection::AppRules => self.desktop_app_rules(ink),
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
                "Keep the pet out of Snipping Tool captures.",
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
            ink.text(title, 15, 1, c.text, Rect(406, y, 276, 24), LEFT);
            ink.text(detail, 13, 0, c.muted, Rect(406, y + 21, 276, 19), LEFT);
            self.toggle(ink, id, enabled);
        }
        ink.fill(c.line, Rect(406, 269, 330, 1), 0);
        ink.text(
            "Global shortcuts",
            19,
            2,
            c.text,
            Rect(406, 276, 330, 29),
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
        if self.recording.is_some() {
            ink.text(
                "Press a shortcut or choose modifiers first.",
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
                Rect(406, 441, 330, 26),
                LEFT,
            );
        } else {
            ink.text(
                "Click a shortcut to set or change it.",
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
            "Accessibility",
            20,
            2,
            c.text,
            Rect(406, 117, 330, 30),
            LEFT,
        );
        ink.text(
            "Use system preferences or choose a setting.",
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
            ink.text(title, 15, 1, c.text, Rect(406, y, 136, 23), LEFT);
            ink.text(detail, 12, 0, c.muted, Rect(406, y + 22, 145, 37), WRAP);
            ink.fill(if self.over(id) { c.mint } else { c.soft }, r, 9);
            ink.outline(if self.over(id) { c.edge } else { c.line }, 1., r, 9);
            ink.text(value, 13, 1, c.green, r, CENTER);
        }
        ink.text("Pet opacity", 15, 1, c.text, Rect(406, 307, 215, 25), LEFT);
        self.badge(ink, Number::Opacity);
        let n = Number::Opacity;
        self.slider(ink, n);
        ink.text("35% to 100%", 12, 0, c.muted, Rect(406, 358, 330, 21), LEFT);
    }

    fn desktop_app_rules(&self, ink: &Ink) {
        let c = self.colors;
        ink.text(
            "Hide for selected apps",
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
                "Add app",
                13,
                1,
                c.green,
                Rect(r.0 + 27, r.1, r.2 - 30, r.3),
                LEFT,
            );
        }
        ink.text(
            "Match the foreground executable name. Manual Hide always wins.",
            12,
            0,
            c.muted,
            Rect(406, 148, 330, 31),
            WRAP,
        );
        if self.view.app_hide_rules.is_empty() {
            ink.text(
                "No app rules yet.",
                14,
                1,
                c.muted,
                Rect(406, 204, 330, 26),
                LEFT,
            );
            ink.text(
                "Add a rule to hide Sidestep over a game or app.",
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
            ink.fill(c.soft, row, 9);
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
                &format!(
                    "{}–{} of {count}",
                    start + 1,
                    (start + APP_RULES_PER_PAGE).min(count)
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
            let area = Rect(x, y + 1, w, h - 2);
            ink.fill(if selected { c.card } else { c.hover }, area, 8);
            if selected && self.view.contrast.is_some() {
                ink.outline(c.text, 1., area, 8);
            }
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
