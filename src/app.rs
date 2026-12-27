//! UI-thread coordinator. Workers communicate through separate typed queues.
//! Native commands are queued. A nested Windows menu or dialog pump can still
//! advance the pet while the main loop is suspended (see modal.rs).
mod modal;
pub(crate) use modal::during_modal;
#[cfg(test)]
mod tests;

use crate::{
    accessibility::{self, ContrastColors, SystemPreferences},
    activity::{self, Activity, Board, Event, AGENTS},
    battery, capture,
    config::{Preferences, Save},
    dashboard::{self, Action, Dashboard, View},
    dialogs,
    feed::{self, Feed},
    fullscreen, hooks,
    hotkeys::Hotkeys,
    layer::Layer,
    menu::{self, Command, Tray},
    native::{self, Notice, Window},
    petdex,
    position::{Monitor, Placement},
    sprites::{Book, Frame, Library, Playback},
    startup::Registration,
    update::Updater,
};
use std::{
    collections::VecDeque,
    env, io,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{HICON, MB_ICONWARNING, MB_OK},
};

struct Drag {
    dx: i32,
    dy: i32,
}
impl Drag {
    fn target(&self, p: POINT) -> POINT {
        POINT {
            x: p.x + self.dx,
            y: p.y + self.dy,
        }
    }
}

pub struct App {
    root: PathBuf,
    options: Preferences,
    save: Save,
    library: Library,
    pet_download: Option<Receiver<Result<petdex::Pack, &'static str>>>,
    book: Book,
    playback: Playback,
    position: Placement,
    pet: Layer,
    label: Option<Layer>,
    caption: Option<Frame>,
    caption_tip: i32,
    caption_below: bool,
    caption_color: Option<u32>,
    // The tray and Settings always report the user's choice independently of
    // whether the foreground window temporarily suppresses both layers.
    visible: bool,
    fullscreen: bool,
    app_rule_hidden: bool,
    reduced_motion: bool,
    contrast: Option<ContrastColors>,
    dark: bool,
    system_accessibility: SystemPreferences,
    capture: capture::Capture,
    capturing: bool,
    unplugged: bool,
    next_fullscreen: u64,
    hotkeys: Hotkeys,
    drag: Option<Drag>,
    was_modifier: bool,
    pause_until: u64,
    welcome: u64,
    clock: Instant,
    last: u64,
    interval: u32,
    board: Board,
    current: Option<Activity>,
    feed: Option<Feed>,
    links: [bool; 3],
    startup: Option<Registration>,
    run_at_startup: bool,
    panel: Option<Dashboard>,
    failure: Option<String>,
    updates: Updater,
    installing: bool,
    tray: Tray,
    icon: HICON,
    dialogs: VecDeque<modal::Dialog>,
    // Drop the receiver last so no other resource loses its target during teardown.
    receiver: Window,
    exiting: bool,
}
impl App {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        let receiver = Window::receiver()?;
        let mut options = Preferences::load(&root);
        let library = Library::new(&root);
        let area = Monitor::selected(&options.primary.screen);
        let mut failure = None;
        let entry = library
            .entry(&options.primary.pet)
            .unwrap_or(&library.pets[0]);
        let style = options.primary.style(&entry.id);
        let book = match entry.open(area.decode(style.size()), style.crisp) {
            Ok(book) => {
                options.primary.pet = entry.id.clone();
                book
            }
            Err(e) => {
                failure = Some(format!("Your last pack could not be opened. {e}"));
                options.primary.pet = "pip".into();
                let style = options.primary.style("pip");
                library.pets[0].open(area.decode(style.size()), style.crisp)?
            }
        };
        options.primary.remember();
        let position = Placement::new(area, &options.primary);
        let pet = Layer::new("Sidestep companion")?;
        capture::exclude(pet.window.0, options.hide_during_capture);
        let icon = native::icon();
        if icon.is_null() {
            return Err("Could not load Pip’s tray icon.".into());
        }
        let tray = Tray::new(receiver.0, icon);
        let updates = Updater::new(&options.update_url, &root, receiver.0, native::UPDATE);
        let mut hotkeys = Hotkeys::new(receiver.0);
        for (index, binding) in [&options.toggle_hotkey, &options.summon_hotkey]
            .into_iter()
            .enumerate()
        {
            // Keep unavailable bindings in the profile so the user can see
            // and change them, or retry after the other app has closed.
            let _ = hotkeys.set(index, binding);
        }
        #[cfg(test)]
        let startup = Some(Registration::isolated(
            root.join("Test Startup"),
            env::current_exe().unwrap(),
        ));
        #[cfg(not(test))]
        let startup = Registration::current().ok();
        let mut host = Self {
            root,
            options,
            save: Save::default(),
            library,
            pet_download: None,
            book,
            playback: Playback::default(),
            position,
            pet,
            label: None,
            caption: None,
            caption_tip: 0,
            caption_below: false,
            caption_color: None,
            visible: true,
            fullscreen: false,
            app_rule_hidden: false,
            reduced_motion: false,
            contrast: None,
            dark: false,
            system_accessibility: SystemPreferences::default(),
            capture: capture::Capture::default(),
            capturing: false,
            unplugged: battery::unplugged(),
            next_fullscreen: 0,
            hotkeys,
            drag: None,
            was_modifier: false,
            pause_until: 0,
            welcome: 730,
            clock: Instant::now(),
            last: 0,
            interval: 0,
            board: Board::default(),
            current: None,
            feed: None,
            links: [false; 3],
            startup,
            run_at_startup: false,
            panel: None,
            failure,
            updates,
            installing: false,
            tray,
            icon,
            dialogs: VecDeque::new(),
            receiver,
            exiting: false,
        };
        host.refresh_accessibility();
        if host.options.local_api {
            host.bind(host.options.local_api_port);
        }
        host.tick()?;
        if let Some(t) = host
            .updates
            .startup(host.options.auto_update, host.options.last_update_check_utc)
        {
            host.options.last_update_check_utc = t;
            host.changed();
        }
        Ok(host)
    }
    fn time(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }
    fn set_interval(&mut self, ms: u32) {
        if self.interval != ms {
            self.receiver.timer(ms);
            self.interval = ms;
        }
    }
    fn wake(&mut self) {
        if self.exiting {
            return;
        }
        if self.interval == 0 {
            self.last = self.time();
        }
        self.set_interval(15);
    }
    fn flush(&mut self) {
        if let Some((text, error)) = self.save.flush(&self.options, &self.root, self.time()) {
            if !error
                && self
                    .failure
                    .as_deref()
                    .is_some_and(|s| s.starts_with("Could not save preferences"))
            {
                self.failure = None;
            }
            self.notify(text, error);
        }
    }
    fn changed(&mut self) {
        self.save.changed(self.time());
        self.sync();
        self.wake();
    }
    fn refresh_accessibility(&mut self) {
        self.system_accessibility = accessibility::system_preferences();
        self.apply_accessibility();
    }
    fn apply_accessibility(&mut self) {
        let system = self.system_accessibility;
        let reduced = accessibility::resolve(&self.options.reduced_motion, system.reduced_motion);
        if reduced != self.reduced_motion {
            self.position.motion.settle_home();
            self.playback = Playback::default();
            self.welcome = 0;
            self.reduced_motion = reduced;
        }
        let dark = dashboard::is_dark(&self.options.theme);
        let contrast = accessibility::resolve(&self.options.high_contrast, system.high_contrast)
            .then(|| {
                if system.high_contrast && !cfg!(test) {
                    ContrastColors::system()
                } else {
                    ContrastColors::fallback(dark)
                }
            });
        if self.contrast != contrast || self.dark != dark {
            self.contrast = contrast;
            self.dark = dark;
            self.clear_caption();
        }
    }
    fn notify(&mut self, text: &str, error: bool) {
        if let Some(d) = &self.panel {
            d.notify(text, error);
        } else if error {
            self.failure = Some(text.into());
        }
    }
    fn owner(&self) -> HWND {
        self.panel.as_ref().map_or(null_mut(), Dashboard::hwnd)
    }
    fn sync(&self) {
        let Some(d) = &self.panel else { return };
        let p = &self.options.primary;
        d.sync(View {
            pets: self.library.pets.clone(),
            selected: p.pet.clone(),
            visible: self.visible,
            auto_hide: self.options.auto_hide,
            hide_capture: self.options.hide_during_capture,
            battery_saver: self.options.battery_saver,
            app_hide_rules: self.options.app_hide_rules.clone(),
            reduced_motion: self.options.reduced_motion.clone(),
            pet_opacity: self.options.pet_opacity,
            high_contrast: self.options.high_contrast.clone(),
            contrast: self.contrast,
            hotkeys: [
                self.options.toggle_hotkey.clone(),
                self.options.summon_hotkey.clone(),
            ],
            hotkey_conflicts: [
                !self.options.toggle_hotkey.is_empty() && !self.hotkeys.bound(0),
                !self.options.summon_hotkey.is_empty() && !self.hotkeys.bound(1),
            ],
            run_at_startup: self.run_at_startup,
            dodge: p.dodge,
            space: p.space,
            speed: p.dodge_speed,
            delay: p.grace_ms,
            size: p.size(),
            dock: p.dock,
            theme: self.options.theme.clone(),
            labels: self.options.show_activity,
            speech_bubbles: self.options.speech_bubbles,
            listening: self.feed.is_some(),
            port: self.options.local_api_port,
            linked: self.links,
            activity: self.current.clone(),
        });
    }
    pub fn show(&mut self) {
        if self.exiting {
            return;
        }
        if self.panel.is_none() {
            match Dashboard::new(self.icon, self.receiver.0, native::UI) {
                Ok(d) => self.panel = Some(d),
                Err(e) => {
                    self.dialog(
                        move || {
                            dialogs::message(null_mut(), "Sidestep", &e, MB_OK | MB_ICONWARNING)
                        },
                        |_, _| {},
                    );
                    return;
                }
            }
        }
        self.read_startup();
        self.sync();
        if let Some(d) = &self.panel {
            d.preview(&self.book, self.time(), 0.001, self.reduced_motion);
            d.show();
            if let Some(text) = self.failure.take() {
                d.notify(&text, true);
            }
        }
        self.wake();
    }
    fn drain_panel(&mut self) {
        let Some(panel) = &self.panel else { return };
        for action in panel.take_actions() {
            self.action(action);
        }
    }
    fn quit(&mut self) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        self.set_interval(0);
        if let Some(d) = &self.panel {
            d.close();
            self.drain_panel();
        }
        self.feed = None;
        self.flush();
    }

    fn anchor(&mut self) {
        let p = &self.options.primary;
        self.position = Placement::new(Monitor::selected(&p.screen), p);
        self.clear_caption();
    }
    fn open(&self, id: &str) -> Result<Book, String> {
        let entry = self.library.entry(id).ok_or("This pet is missing.")?;
        let style = self.options.primary.style(id);
        entry.open(self.position.area.decode(style.size()), style.crisp)
    }
    fn replace(&mut self, id: String, book: Book, greet: bool) {
        let switching = self.options.primary.pet != id;
        self.options.primary.pet = id;
        self.options.primary.remember();
        self.book = book;
        if switching {
            self.anchor();
        }
        if greet {
            self.welcome = self.time() + 730;
        }
        self.changed();
    }
    fn finish_resize(&mut self) {
        let p = &self.options.primary;
        if self.book.side == self.position.area.decode(p.size()) {
            return;
        }
        match self.open(&p.pet) {
            Ok(book) => self.replace(p.pet.clone(), book, false),
            Err(e) => self.notify(&e, true),
        }
    }
    fn select(&mut self, id: String) {
        if id == self.options.primary.pet {
            return;
        }
        match self.open(&id) {
            Ok(book) => self.replace(id, book, true),
            Err(e) => self.notify(&format!("Cannot open this pet. {e}"), true),
        }
    }
    pub fn import(&mut self, path: &Path) {
        match self.library.import(path, self.position.area.decode(112)) {
            Ok((entry, book)) => {
                self.replace(entry.id, book, true);
                self.notify(&format!("Added {} to your pets.", entry.name), false);
            }
            Err(e) => self.notify(&format!("Import failed. {e}"), true),
        }
    }
    fn paste_pet(
        &mut self,
        link: Result<petdex::Link, &'static str>,
        confirm: impl FnOnce(HWND, &str, &str) -> bool + 'static,
    ) {
        if self.pet_download.is_some() {
            self.notify("A Petdex download is already in progress.", true);
            return;
        }
        let link = match link {
            Ok(link) => link,
            Err(error) => return self.notify(error, true),
        };
        let owner = self.owner();
        let prompt = format!(
            "Download “{}” from Petdex and switch to this pet?\r\n\r\nSidestep will request the public catalog and the pet ZIP from assets.petdex.dev, then validate and save the pack in your library.",
            link.slug()
        );
        self.dialog(
            move || confirm(owner, "Import from Petdex", &prompt),
            move |app, yes| {
                if yes {
                    let root = app.root.clone();
                    app.download_pet(move || link.download(&root));
                }
            },
        );
    }

    fn download_pet(
        &mut self,
        fetch: impl FnOnce() -> Result<petdex::Pack, &'static str> + Send + 'static,
    ) {
        let hwnd = self.receiver.0 as usize;
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("Sidestep Petdex".into())
            .spawn(move || {
                if tx.send(fetch()).is_ok() {
                    unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                            hwnd as HWND,
                            native::PETDEX,
                            0,
                            0,
                        );
                    }
                }
            });
        if worker.is_ok() {
            self.pet_download = Some(rx);
            self.notify("Downloading from Petdex…", false);
        } else {
            self.notify("Could not start the Petdex download.", true);
        }
    }

    fn finish_pet_download(&mut self) {
        let Some(rx) = &self.pet_download else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Petdex download stopped. Try again."),
        };
        self.pet_download = None;
        match result {
            Ok(pack) => self.import(pack.path()),
            Err(error) => self.notify(error, true),
        }
    }

    fn refresh(&mut self) {
        self.library.refresh();
        let selected = self.options.primary.pet.clone();
        let missing = self.library.entry(&selected).is_none();
        let selected = if missing { "pip".into() } else { selected };
        match self.open(&selected) {
            Ok(book) => {
                self.replace(selected, book, false);
                if missing {
                    self.notify("The selected pet is missing. Using Pip.", true);
                } else {
                    self.notify("Refreshed your pet library.", false);
                }
            }
            Err(e) => {
                if let Ok(book) = self.open("pip") {
                    self.replace("pip".into(), book, false);
                }
                self.notify(&format!("Could not reload this pet. Using Pip. {e}"), true);
            }
        }
    }
    fn confirm_remove(&mut self, id: String) {
        let Some(entry) = self.library.entry(&id).filter(|p| p.managed) else {
            return;
        };
        let name = entry.name.clone();
        let owner = self.owner();
        let prompt=format!("Remove {name} from your library?\r\n\r\nOnly Sidestep’s copy moves to the removed folder. The original stays in place.");
        self.dialog(
            move || dialogs::confirm(owner, "Remove imported pet", &prompt),
            move |app, yes| {
                if yes {
                    app.remove(&id, &name)
                }
            },
        );
    }
    fn remove(&mut self, id: &str, name: &str) {
        if self.options.primary.pet == id {
            self.select("pip".into());
            if self.options.primary.pet == id {
                return;
            }
        }
        match self.library.remove(id) {
            Ok(()) => {
                self.sync();
                self.notify(&format!("Removed {name} from the library."), false);
            }
            Err(e) => self.notify(&e, true),
        }
    }
    fn toggle(&mut self) {
        self.visible = !self.visible;
        self.next_fullscreen = 0;
        if self.visible {
            self.anchor();
            self.welcome = self.time() + 650;
        } else {
            self.fullscreen = false;
            self.app_rule_hidden = false;
            self.capturing = false;
            self.capture = capture::Capture::default();
            self.hide_layers();
        }
        self.sync();
        self.wake();
    }
    fn hide_layers(&mut self) {
        self.drag = None;
        self.pet.hide();
        self.clear_caption();
    }
    fn hotkey(&mut self, w: usize, l: isize) {
        let Some(index) = self.hotkeys.action(w, l) else {
            return;
        };
        if let Some(panel) = &self.panel {
            let chord = if index == 0 {
                &self.options.toggle_hotkey
            } else {
                &self.options.summon_hotkey
            };
            if panel.record_registered(chord.clone()) {
                return;
            }
        }
        if index == 0 {
            self.toggle();
        } else {
            // Summon is an explicit show request. Keep the saved monitor and
            // home, and let the pet sit still briefly if the cursor is there.
            self.release(None);
            self.visible = true;
            self.next_fullscreen = 0;
            self.anchor();
            self.finish_resize();
            self.pause_until = self.time() + 700;
            self.sync();
            self.wake();
        }
    }
    fn dock(&mut self, index: i32) {
        self.options.primary.dock = index;
        self.anchor();
        self.finish_resize();
        self.changed();
    }
    fn grab(&mut self, p: POINT) {
        if !crate::app_rules::resolve_visibility(
            self.visible,
            self.fullscreen,
            self.capturing,
            self.app_rule_hidden,
        ) {
            return;
        }
        let center = self.position.point();
        self.drag = Some(Drag {
            dx: center.x - p.x,
            dy: center.y - p.y,
        });
        self.wake();
    }
    fn release(&mut self, p: Option<POINT>) {
        let Some(drag) = self.drag.take() else { return };
        self.pet.release();
        if let Some(point) = p {
            let dest = drag.target(point);
            let area = Monitor::at(dest);
            area.save_drop(&mut self.options.primary, dest);
            self.position = Placement::new(area, &self.options.primary);
            self.clear_caption();
            self.finish_resize();
            self.pause_until = self.time() + 700;
            self.changed();
        }
    }

    fn bind(&mut self, port: u16) -> bool {
        match Feed::open(port, self.receiver.0, native::FEED) {
            Ok(next) => {
                self.feed = Some(next);
                self.options.local_api = true;
                self.options.local_api_port = port;
                true
            }
            Err(error) => {
                self.options.local_api = self.feed.is_some();
                let reason = if matches!(
                    error.kind(),
                    io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
                ) {
                    "is already in use"
                } else {
                    "is unavailable"
                };
                let fallback = if self.feed.is_some() {
                    format!("Still listening on {}.", self.options.local_api_port)
                } else {
                    "Choose another port under Agents.".into()
                };
                self.notify(&format!("Port {port} {reason}. {fallback}"), true);
                self.sync();
                false
            }
        }
    }
    fn receive(&mut self, ev: Event, arrived: u64) {
        self.board.push(ev, arrived);
        self.welcome = 0;
        self.wake();
    }
    fn signal(&mut self, agent: &str, name: &str) {
        if self.options.reactions || agent == "preview" {
            if let Some(ev) = Event::signal(agent, name) {
                self.receive(ev, self.time());
            }
        }
    }
    fn drain_feed(&mut self) {
        while let Some((when, event)) = self.feed.as_ref().and_then(|f| f.rx.try_recv().ok()) {
            let ms = when.saturating_duration_since(self.clock).as_millis() as u64;
            self.receive(event, ms);
        }
    }
    fn activity(&mut self, now: u64) {
        let latest = self.board.latest(now);
        if latest.map(|a| a.order) == self.current.as_ref().map(|a| a.order) {
            if let (Some(next), Some(active)) = (latest, &mut self.current) {
                active.until = next.until;
            }
            return;
        }
        self.current = latest.cloned();
        self.clear_caption();
        self.tray
            .tip(self.current.as_ref().map(|a| a.label.as_str()));
        self.sync();
    }
    fn clear_caption(&mut self) {
        self.caption = None;
        self.caption_color = None;
        if let Some(label) = &mut self.label {
            label.hide();
        }
    }
    fn draw_caption(&mut self, at: POINT, now: u64, sprite_color: Option<u32>) {
        let Some(active) = self
            .current
            .as_ref()
            .filter(|a| self.options.show_activity && self.drag.is_none() && now < a.label_until)
        else {
            if let Some(label) = &mut self.label {
                label.hide();
            }
            return;
        };
        let area = &self.position.area;
        let side = self.position.side;
        let pointer = |w, h| {
            let (origin, below) = area.caption(at, side, w, h);
            (at.x + side / 2 - origin.x, below)
        };
        // Reuse the rendered surface while moving. Only a clamped balloon
        // needs to adjust its pointer as the pet approaches a monitor edge.
        if self.options.speech_bubbles {
            if self.caption_color != sprite_color
                || self.caption.as_ref().is_none_or(|f| {
                    let (tip, below) = pointer(f.width, f.height);
                    below != self.caption_below
                        || (tip - self.caption_tip).abs() > (9. * area.scale) as i32
                })
            {
                self.caption_color = sprite_color;
                self.caption = dashboard::bubble_with_sprite_color(
                    active,
                    sprite_color,
                    area.scale as f32,
                    self.dark,
                    self.contrast,
                    |w, h| {
                        let (tip, below) = pointer(w, h);
                        self.caption_tip = tip;
                        self.caption_below = below;
                        (tip, below)
                    },
                );
            }
        } else if self.caption.is_none() {
            self.caption = dashboard::caption_with_contrast(
                &active.label,
                &active.event.detail,
                active.event.state.id,
                area.scale as f32,
                self.contrast,
            );
        }
        let Some(frame) = &self.caption else { return };
        if self.label.is_none() {
            self.label = Layer::new("Sidestep activity").ok();
            if let Some(layer) = &self.label {
                capture::exclude(layer.window.0, self.options.hide_during_capture);
            }
        }
        let Some(layer) = &mut self.label else { return };
        let w = frame.width.min(area.right - area.left);
        let h = frame.height.min(area.bottom - area.top);
        let (origin, _) = area.caption(at, side, w, h);
        let _ = layer.draw(frame, origin, w, h, false, 255);
    }

    fn tick(&mut self) -> Result<(), String> {
        self.tick_with_snapshot(fullscreen::snapshot)
    }
    #[cfg(test)]
    fn tick_with(&mut self, foreground_fullscreen: impl FnOnce() -> bool) -> Result<(), String> {
        self.tick_with_snapshot(|_, _| fullscreen::Snapshot {
            fullscreen: foreground_fullscreen(),
            executable: None,
        })
    }
    fn tick_with_snapshot(
        &mut self,
        sample: impl FnOnce(bool, bool) -> fullscreen::Snapshot,
    ) -> Result<(), String> {
        let now = self.time();
        let dt = now.saturating_sub(self.last).max(1) as f64 / 1000.;
        self.last = now;
        if self.save.due.is_some_and(|due| now >= due) {
            self.flush();
        }
        self.activity(now);
        let was_capturing = self.capturing;
        let was_suppressed = was_capturing || self.fullscreen || self.app_rule_hidden;
        self.capturing = self
            .capture
            .active(now, self.visible && self.options.hide_during_capture);
        // Returning from a selector can put a fullscreen game back in front.
        if was_capturing && !self.capturing {
            self.next_fullscreen = 0;
        }
        if !self.options.auto_hide {
            self.fullscreen = false;
        }
        let have_rules = !self.options.app_hide_rules.is_empty();
        if !have_rules {
            self.app_rule_hidden = false;
        }
        let check_foreground = self.visible
            && !self.capturing
            && now >= self.next_fullscreen
            && (self.options.auto_hide || have_rules);
        if check_foreground {
            self.next_fullscreen = now + 400;
            let snapshot = sample(self.options.auto_hide, have_rules);
            self.fullscreen = self.options.auto_hide && snapshot.fullscreen;
            self.app_rule_hidden = crate::app_rules::hides_foreground(
                snapshot.executable.as_deref(),
                &self.options.app_hide_rules,
            );
        }
        let suppressed = self.capturing || self.fullscreen || self.app_rule_hidden;
        if suppressed != was_suppressed {
            if suppressed {
                self.hide_layers();
            } else {
                self.anchor();
                self.finish_resize();
            }
        }
        let draw = crate::app_rules::resolve_visibility(
            self.visible,
            self.fullscreen,
            self.capturing,
            self.app_rule_hidden,
        );
        // Suspend the Settings preview as well when another app takes
        // fullscreen. Saves, activity expiry and foreground checks still run.
        if !draw && (suppressed || !self.panel.as_ref().is_some_and(Dashboard::is_open)) {
            let next = self
                .current
                .as_ref()
                .map(|a| a.until + 1)
                .into_iter()
                .chain(self.save.due)
                .chain(
                    ((self.fullscreen || self.app_rule_hidden) && !self.capturing)
                        .then_some(self.next_fullscreen),
                )
                .chain(self.capturing.then_some(now + 100))
                .min();
            self.set_interval(next.map_or(0, |deadline| {
                deadline.saturating_sub(now).clamp(15, 300000) as u32
            }));
            return Ok(());
        }
        let mut fast = false;
        if draw {
            let pointer = native::pointer();
            let modifier = pointer.is_some() && native::modifier();
            if self.drag.is_some() && (pointer.is_none() || !native::primary_button()) {
                self.release(pointer);
            }
            fast = self.draw_pet(now, dt.min(0.1), pointer, modifier)?;
        }
        if let Some(d) = &self.panel {
            fast |= d.preview(&self.book, now, dt, self.reduced_motion);
        }
        self.set_interval(battery::interval(
            self.options.battery_saver && self.unplugged || self.reduced_motion,
            fast,
            draw,
            self.drag.is_some(),
        ));
        Ok(())
    }
    fn draw_pet(
        &mut self,
        now: u64,
        dt: f64,
        pointer: Option<POINT>,
        modifier: bool,
    ) -> Result<bool, String> {
        if self.was_modifier != modifier {
            self.was_modifier = modifier;
            if !modifier {
                self.pause_until = self.pause_until.max(now + 130);
            }
        }
        self.pet
            .interactive(pointer.is_some() && (modifier || self.drag.is_some()));
        let p = &self.options.primary;
        let selected = &mut self.position;
        let side = selected.side;
        if !self.reduced_motion {
            if let Some(cursor) = pointer
                .filter(|_| self.drag.is_none() && !modifier && p.dodge && now >= self.pause_until)
            {
                selected.motion.step(
                    dt,
                    cursor.x as f64,
                    (cursor.y - selected.y) as f64,
                    side as f64 * self.book.half_width,
                    side as f64 * self.book.half_height,
                    p.space as f64 * selected.area.scale,
                    p.grace_ms as f64 / 1000.,
                    p.dodge_speed,
                );
            }
        }
        let direction = if pointer.is_none() || modifier || self.drag.is_some() {
            0
        } else {
            selected.motion.direction
        };
        let key = match direction {
            1 => "right",
            -1 => "left",
            _ => self
                .current
                .as_ref()
                .map_or(if now < self.welcome { "wave" } else { "idle" }, |a| {
                    a.event.state.clip
                }),
        };
        let frame = if self.reduced_motion {
            self.book.at(key, 0)
        } else {
            self.playback.at(&self.book, key, now)
        };
        let (center, draw_side) = if let (Some(drag), Some(cursor)) = (&self.drag, pointer) {
            let at = drag.target(cursor);
            let target = Monitor::at(at);
            let width = target.side(p.size());
            (target.center(at, width), width)
        } else {
            (selected.point(), side)
        };
        let at = POINT {
            x: center.x - draw_side / 2,
            y: center.y - draw_side / 2,
        };
        self.pet.draw(
            frame,
            at,
            draw_side,
            draw_side,
            self.book.pixel_art,
            accessibility::opacity_alpha(self.options.pet_opacity),
        )?;
        let sprite_color = (self.options.speech_bubbles
            && self.options.show_activity
            && self.contrast.is_none()
            && self.drag.is_none()
            && self.current.as_ref().is_some_and(|a| now < a.label_until))
        .then(|| frame.sprite_color())
        .flatten();
        self.draw_caption(at, now, sprite_color);
        Ok(direction != 0 || self.drag.is_some())
    }
}

impl App {
    fn read_links(&mut self) {
        if let Ok(exe) = env::current_exe() {
            for (link, agent) in self.links.iter_mut().zip(AGENTS) {
                *link = hooks::default_path(agent).is_ok_and(|p| hooks::connected(agent, &p, &exe));
            }
        }
        self.sync();
    }
    fn connect(&mut self, index: usize) -> Result<(), String> {
        let Some(&linked) = self.links.get(index) else {
            return Ok(());
        };
        let agent = AGENTS[index];
        let name = activity::agent(agent);
        let path = hooks::default_path(agent)?;
        let exe = env::current_exe().map_err(|e| e.to_string())?;
        let mut prompt = if linked {
            format!(
                "Remove Sidestep’s notification hooks from {name}? Other settings will be kept."
            )
        } else {
            format!("Let {name} send activity signals to Sidestep?\r\n\r\nThis adds local command hooks. Only fixed status codes are sent to the pet. Prompts, tool arguments and files are ignored.")
        };
        prompt.push_str(&format!("\r\n\r\nSettings file\r\n{}\r\n\r\nAn existing file is backed up beside the original before changes.",path.display()));
        if !linked && agent == "codex" {
            prompt.push_str("\r\n\r\nReview the new hooks in Codex Settings › Hooks or /hooks before they can run.");
        }
        let title = format!("{} {name}", if linked { "Disconnect" } else { "Connect" });
        let owner = self.owner();
        self.dialog(
            move || dialogs::confirm(owner, &title, &prompt),
            move |app, yes| {
                if !yes {
                    return;
                }
                if let Err(error) = hooks::change(agent, &path, &exe, !linked) {
                    app.hook_error(error);
                    return;
                }
                if linked {
                    app.signal(agent, "idle");
                }
                app.read_links();
                let result = if linked {
                    format!("Removed Sidestep hooks. Restart {name} to reload settings.")
                } else if agent == "codex" {
                    "Review the new hooks in Codex Settings › Hooks or /hooks.".into()
                } else {
                    format!("Hooks added. Reopen {name} to load the changes.")
                };
                app.notify(&result, false);
            },
        );
        Ok(())
    }
    fn hook_error(&mut self, error: String) {
        let owner = self.owner();
        self.dialog(
            move || {
                dialogs::message(
                    owner,
                    "Could not update the connection",
                    &error,
                    MB_OK | MB_ICONWARNING,
                )
            },
            |app, _| app.read_links(),
        );
    }
    fn read_startup(&mut self) {
        self.run_at_startup = self
            .startup
            .as_ref()
            .is_some_and(|s| s.enabled() == Ok(true));
    }

    fn action(&mut self, action: Action) {
        use Action::*;
        match action {
            Closed => {
                self.panel = None;
                self.flush();
            }
            Resume => self.wake(),
            Quit => self.quit(),
            Toggle => self.toggle(),
            ToggleFullscreen => {
                self.options.auto_hide = !self.options.auto_hide;
                self.next_fullscreen = 0;
                self.changed();
            }
            ToggleCapture => {
                self.options.hide_during_capture = !self.options.hide_during_capture;
                for layer in std::iter::once(&self.pet).chain(self.label.iter()) {
                    capture::exclude(layer.window.0, self.options.hide_during_capture);
                }
                self.changed();
            }
            ToggleBatterySaver => {
                self.options.battery_saver = !self.options.battery_saver;
                self.changed();
            }
            ToggleReducedMotion => {
                self.options.reduced_motion =
                    next_accessibility_mode(&self.options.reduced_motion).into();
                self.refresh_accessibility();
                self.changed();
            }
            ToggleHighContrast => {
                self.options.high_contrast =
                    next_accessibility_mode(&self.options.high_contrast).into();
                self.refresh_accessibility();
                self.changed();
            }
            SetOpacity(value) => {
                self.options.pet_opacity = i32::from(crate::accessibility::clamp_opacity(value));
                self.changed();
            }
            AddAppRule => {
                if self.options.app_hide_rules.len() >= crate::app_rules::MAX_RULES {
                    self.notify("Sidestep can store up to 64 app rules.", true);
                    return;
                }
                let owner = self.owner();
                self.dialog(
                    move || dialogs::executable(owner),
                    |app, selected| {
                        let Some(name) = selected else { return };
                        if crate::app_rules::normalize_executable(&name).is_none() {
                            app.notify("Choose a Windows executable to add an app rule.", true);
                            return;
                        }
                        if app.options.app_hide_rules.len() < crate::app_rules::MAX_RULES
                            && !crate::app_rules::hides_foreground(
                                Some(&name),
                                &app.options.app_hide_rules,
                            )
                        {
                            app.options.app_hide_rules.push(name);
                            app.next_fullscreen = 0;
                            app.changed();
                        }
                    },
                );
            }
            RemoveAppRule(rule) => {
                self.options.app_hide_rules.retain(|saved| saved != &rule);
                self.next_fullscreen = 0;
                self.changed();
            }
            SetHotkey(index, binding) => match self.hotkeys.set(index, &binding) {
                Ok(()) => {
                    if index == 0 {
                        self.options.toggle_hotkey = binding;
                    } else {
                        self.options.summon_hotkey = binding;
                    }
                    self.changed();
                }
                Err(message) => {
                    self.sync();
                    self.notify(message, true);
                }
            },
            ToggleStartup => {
                let result = self
                    .startup
                    .as_ref()
                    .ok_or("Cannot locate the Windows Startup folder.")
                    .and_then(|s| s.set(!self.run_at_startup));
                self.read_startup();
                self.sync();
                if let Err(message) = result {
                    self.notify(message, true);
                }
            }
            ToggleDodge => {
                self.options.primary.dodge = !self.options.primary.dodge;
                self.anchor();
                self.changed();
            }
            ToggleLabels => {
                self.options.show_activity = !self.options.show_activity;
                self.clear_caption();
                self.changed();
            }
            SetActivityStyle { labels, bubbles } => {
                self.options.show_activity = labels;
                self.options.speech_bubbles = bubbles;
                self.clear_caption();
                self.changed();
            }
            ToggleApi => {
                if self.feed.take().is_some() {
                    self.options.local_api = false;
                    self.board.clear_http();
                    self.activity(self.time());
                } else {
                    self.bind(self.options.local_api_port);
                }
                self.changed();
            }
            SetPort(port) if port > 0 && port != self.options.local_api_port => {
                if self.feed.is_some() && !self.bind(port) {
                    return;
                }
                self.options.local_api_port = port;
                self.changed();
            }
            SetPort(_) => {}
            SetSpace(v) => {
                self.options.primary.space = v.clamp(0, 160);
                self.changed();
            }
            SetSpeed(v) => {
                self.options.primary.dodge_speed = v.clamp(50, 200);
                self.changed();
            }
            SetDelay(v) => {
                self.options.primary.grace_ms = v.clamp(250, 6000);
                self.changed();
            }
            SetSize(v) => {
                self.options.primary.set_size(v);
                self.anchor();
                self.changed();
            }
            FinishResize => self.finish_resize(),
            Dock(i) => self.dock(i),
            Theme(name) => {
                self.options.theme = name.into();
                self.apply_accessibility();
                self.changed();
            }
            Select(id) => self.select(id),
            Refresh => self.refresh(),
            BrowseFile => {
                let owner = self.owner();
                self.dialog(
                    move || dialogs::files(owner),
                    |app, paths| {
                        for path in paths {
                            app.import(&path);
                        }
                    },
                );
            }
            ImportMenu(x, y) => {
                let theme = self.options.theme.clone();
                let owner = self.owner();
                self.dialog(
                    move || menu::import(x, y, &theme),
                    move |app, choice| match choice {
                        Command::File => app.action(BrowseFile),
                        Command::Folder => app.dialog(
                            move || dialogs::folder(owner),
                            |app, path| {
                                if let Some(path) = path {
                                    app.import(&path);
                                }
                            },
                        ),
                        Command::Browse => app.action(Petdex),
                        Command::PastePetdex => {
                            app.paste_pet(dialogs::pasted_pet(owner), dialogs::confirm)
                        }
                        Command::Help => app.dialog(move || dialogs::help(owner), |_, _| {}),
                        _ => {}
                    },
                );
            }
            PetMenu(id, x, y) => {
                let theme = self.options.theme.clone();
                self.dialog(
                    move || menu::remove(x, y, &theme),
                    move |app, selected| {
                        if selected {
                            app.confirm_remove(id);
                        }
                    },
                );
            }
            Import(path) => self.import(&path),
            Petdex => {
                if !dialogs::petdex(self.owner()) {
                    self.notify("Open petdex.dev in your browser to browse pets.", true);
                }
            }
            ReadLinks => self.read_links(),
            Connect(i) => {
                if let Err(e) = self.connect(i) {
                    self.hook_error(e);
                }
            }
            CopyEndpoint => {
                if dialogs::copy(self.owner(), &feed::endpoint(self.options.local_api_port)) {
                    self.notify("Copied the local API address.", false);
                } else {
                    self.notify("Clipboard unavailable. Please try again.", true);
                }
            }
            Signal(state) => self.signal("preview", state),
            MoreTools => {
                let owner = self.owner();
                let url = feed::endpoint(self.options.local_api_port);
                self.dialog(
                    move || dialogs::show_other(owner, &url),
                    |app, copied| match copied {
                        Some(true) => app.notify("Copied the local status command.", false),
                        Some(false) => app.notify("Clipboard unavailable. Please try again.", true),
                        None => {}
                    },
                );
            }
        }
    }
    fn command(&mut self, cmd: Command, at: POINT) {
        match cmd {
            // A worker can finish in a nested menu pump. Only the outer
            // loop may consume that result or start another update.
            Command::Check | Command::Download if self.installing => {}
            Command::Open => self.show(),
            Command::Import => {
                self.show();
                self.action(Action::BrowseFile);
            }
            Command::Visibility => self.toggle(),
            Command::Dodge => self.action(Action::ToggleDodge),
            Command::Labels => self.action(Action::ToggleLabels),
            Command::Bring => {
                self.options.primary.screen = Monitor::at(at).name;
                self.dock(2);
                if !self.visible {
                    self.toggle();
                }
            }
            Command::Quit => self.quit(),
            Command::Check => {
                if let Some(t) = self.updates.check() {
                    self.options.last_update_check_utc = t;
                    self.changed();
                }
            }
            Command::Download => self.offer_update(dialogs::confirm, Updater::confirm_install),
            Command::Auto => {
                self.options.auto_update = !self.options.auto_update;
                self.updates.set_enabled(self.options.auto_update);
                self.changed();
            }
            _ => {}
        }
    }
    fn offer_update(
        &mut self,
        confirm: impl FnOnce(HWND, &str, &str) -> bool + 'static,
        begin: impl FnOnce(&mut Updater, &str) + 'static,
    ) {
        let Some((number, portable)) = self.updates.install_offer() else {
            // Custom feeds and unmarked development builds are download-only.
            self.updates.download_or_show();
            return;
        };
        let version = number.to_owned();
        let owner = self.owner();
        let action = if portable {
            "Sidestep will verify the download from GitHub, replace this portable EXE and restart. Your pets and settings stay in the data folder."
        } else {
            "Sidestep will verify Setup from GitHub and close. Setup will download and verify the app, install it and restart Sidestep. If you cancel Setup, reopen Sidestep from Start."
        };
        let message = format!("Update to Sidestep {version} and restart?\r\n\r\n{action}");
        self.dialog(
            move || confirm(owner, "Update Sidestep", &message),
            move |app, yes| {
                if yes {
                    app.installing = true;
                    begin(&mut app.updates, &version);
                }
            },
        );
    }
    // Run only from the outer loop. A worker notification can arrive while a
    // nested file picker, native menu or confirmation still owns a window.
    fn finish_update(&mut self) {
        if !self.installing || self.exiting {
            return;
        }
        let error = if let Some(package) = self.updates.take_verified() {
            if let Some(panel) = &self.panel {
                panel.close();
                self.drain_panel();
            }
            self.flush();
            if self.save.due.is_some() {
                "Could not save settings. Update postponed."
            } else if let Err(error) = crate::apply::start(&package) {
                error
            } else {
                self.quit();
                return;
            }
        } else if self.updates.busy() {
            return;
        } else {
            self.updates.status()
        }
        .to_owned();
        self.installing = false;
        self.updates.install_failed(&error);
        let owner = self.owner();
        self.dialog(
            move || {
                dialogs::message(
                    owner,
                    "Sidestep update stopped",
                    &error,
                    MB_OK | MB_ICONWARNING,
                )
            },
            |_, _| {},
        );
    }
    fn dispatch(&mut self, notice: Notice) -> Result<(), String> {
        let from_pet = matches!(&notice, Notice::PetMenu(_));
        match notice {
            Notice::Tick => self.tick()?,
            Notice::Show => self.show(),
            Notice::Hotkey(w, l) => self.hotkey(w, l),
            Notice::Signal(agent, state) => self.signal(agent, state),
            Notice::Grab(p) => self.grab(p),
            Notice::Drop(p) => self.release(p),
            Notice::Power => {
                let unplugged = battery::unplugged();
                if self.unplugged != unplugged {
                    self.unplugged = unplugged;
                    self.wake();
                }
            }
            Notice::Display => {
                self.next_fullscreen = 0;
                self.refresh_accessibility();
                if self.drag.is_none() {
                    self.anchor();
                    self.finish_resize();
                    self.sync();
                    self.wake();
                }
            }
            Notice::Feed => self.drain_feed(),
            Notice::Petdex => self.finish_pet_download(),
            Notice::Update => {
                if self.updates.poll() && !self.installing {
                    menu::update_completed(
                        &self.updates.title(),
                        self.updates.status(),
                        self.updates.action(),
                    );
                }
            }
            Notice::Dashboard => self.drain_panel(),
            Notice::Tray(at) | Notice::PetMenu(at) => {
                self.updates.poll();
                if self.installing && !self.updates.busy() {
                    return Ok(());
                }
                let popup = menu::tray(at, &self.options, self.visible, &self.updates, from_pet);
                self.dialog(popup, move |app, cmd| app.command(cmd, at));
            }
            Notice::Taskbar => self.tray.add(),
            Notice::Quit => self.quit(),
            Notice::Flush => self.flush(),
        }
        Ok(())
    }
    pub fn run(mut self) -> Result<(), String> {
        self = self.run_dialogs();
        while !self.exiting && native::pump() {
            while let Some(next) = native::notice() {
                if self.exiting {
                    break;
                }
                self.dispatch(next)?;
                if !self.dialogs.is_empty() {
                    self = self.run_dialogs();
                }
                self.finish_update();
                if !self.dialogs.is_empty() {
                    self = self.run_dialogs();
                }
            }
        }
        self.quit();
        Ok(())
    }
}

fn next_accessibility_mode(current: &str) -> &'static str {
    match current.to_ascii_lowercase().as_str() {
        "system" => "On",
        "on" => "Off",
        _ => "System",
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.receiver.timer(0);
        if self.save.due.is_some() {
            let _ = self.options.save(&self.root);
        }
    }
}
