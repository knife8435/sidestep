//! UI-thread coordinator. Workers communicate through separate typed queues.
//! Native commands are queued. A nested Windows menu or dialog pump can still
//! advance the pet while the main loop is suspended (see modal.rs).
#[cfg(test)]
mod exit_tests;
mod modal;
pub(crate) use modal::during_modal;
#[cfg(test)]
mod tests;

use crate::{
    accessibility::{self, ContrastColors, SystemPreferences},
    activity::{self, Activity, Board, Event, AGENTS},
    battery,
    config::{Preferences, Save},
    dashboard::{self, Action, Dashboard, View},
    dialogs,
    feed::{self, Feed},
    hooks,
    layer::Layer,
    menu::{self, Command},
    native::{self, Notice, Window},
    petdex,
    platform::Win32Backend,
    position::{Monitor, Placement},
    sprites::{Book, Frame, Library, Playback},
    startup::Registration,
    update::Updater,
};
use sidestep_core::i18n::{self, tr};
use sidestep_core::placement::HoverClear;
use sidestep_core::platform::{
    resolve_visibility, Foreground, OverlayImage, OverlayRect, PlatformBackend, Visibility,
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
            x: p.x.saturating_add(self.dx),
            y: p.y.saturating_add(self.dy),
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
    hover_clear: HoverClear,
    pet: Layer,
    label: Option<Layer>,
    caption: Option<Frame>,
    caption_tip: i32,
    caption_below: bool,
    caption_color: Option<u32>,
    // The tray and Settings always report the user's choice independently of
    // whether the foreground window temporarily suppresses both layers.
    visible: bool,
    show_pending: bool,
    fullscreen: bool,
    app_rule_hidden: bool,
    reduced_motion: bool,
    contrast: Option<ContrastColors>,
    dark: bool,
    system_accessibility: SystemPreferences,
    capturing: bool,
    unplugged: bool,
    next_fullscreen: u64,
    drag: Option<Drag>,
    was_modifier: bool,
    pause_until: u64,
    welcome: u64,
    clock: Instant,
    last: u64,
    interval: u32,
    board: Board,
    current: Option<Activity>,
    tray_order: Option<u64>,
    idle_activity: Activity,
    bubble_expiry: Option<u64>,
    feed: Option<Feed>,
    links: [bool; 3],
    receipts: activity::NativeReceipts,
    codex_details: bool,
    startup: Option<Registration>,
    run_at_startup: bool,
    panel: Option<Dashboard>,
    failure: Option<String>,
    updates: Updater,
    installing: bool,
    backend: Win32Backend,
    icon: HICON,
    dialogs: VecDeque<modal::Dialog>,
    // Drop the receiver last so no other resource loses its target during teardown.
    receiver: Window,
    exiting: bool,
}
impl App {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        let receiver = Window::receiver()?;
        let (mut options, save) = Save::load(&root);
        set_language(&options.language);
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
                failure = Some(i18n::format(
                    "Your last pack could not be opened. {error}",
                    &[("error", tr(&e))],
                ));
                options.primary.pet = "pip".into();
                let style = options.primary.style("pip");
                library.pets[0].open(area.decode(style.size()), style.crisp)?
            }
        };
        options.primary.remember();
        let position = Placement::new(area, &options.primary);
        let icon = native::icon();
        if icon.is_null() {
            return Err("Could not load Pip’s tray icon.".into());
        }
        let mut backend = Win32Backend::new(receiver.0, icon);
        let pet = backend.create_overlay(tr("Sidestep companion"))?;
        let updates = Updater::new(&options.update_url, &root, receiver.0, native::UPDATE);
        for (index, binding) in [&options.toggle_hotkey, &options.summon_hotkey]
            .into_iter()
            .enumerate()
        {
            // Keep unavailable bindings in the profile so the user can see
            // and change them, or retry after the other app has closed.
            let _ = backend.set_hotkey(index, binding);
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
            save,
            library,
            pet_download: None,
            book,
            playback: Playback::default(),
            position,
            hover_clear: HoverClear::default(),
            pet,
            label: None,
            caption: None,
            caption_tip: 0,
            caption_below: false,
            caption_color: None,
            visible: true,
            show_pending: false,
            fullscreen: false,
            app_rule_hidden: false,
            reduced_motion: false,
            contrast: None,
            dark: false,
            system_accessibility: SystemPreferences::default(),
            capturing: false,
            unplugged: backend.on_battery(),
            next_fullscreen: 0,
            drag: None,
            was_modifier: false,
            pause_until: 0,
            welcome: 730,
            clock: Instant::now(),
            last: 0,
            interval: 0,
            board: Board::default(),
            current: None,
            tray_order: None,
            idle_activity: Activity::idle(),
            bubble_expiry: None,
            feed: None,
            links: [false; 3],
            receipts: activity::NativeReceipts::default(),
            codex_details: false,
            startup,
            run_at_startup: false,
            panel: None,
            failure,
            updates,
            installing: false,
            backend,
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
                    .is_some_and(|s| s == tr(Save::RETRY) || s == tr(Save::RECOVERED))
            {
                self.failure = None;
            }
            self.notify(tr(text), error);
        }
    }
    fn changed(&mut self) {
        self.save.changed(self.time());
        self.sync();
        self.wake();
    }
    fn refresh_accessibility(&mut self) {
        self.system_accessibility = self.backend.accessibility();
        self.apply_accessibility();
    }
    fn apply_accessibility(&mut self) {
        let system = self.system_accessibility;
        let resolved = system.resolved(&self.options.reduced_motion, &self.options.high_contrast);
        let reduced = resolved.reduced_motion;
        if reduced != self.reduced_motion {
            self.position.motion.settle_home();
            self.playback = Playback::default();
            self.welcome = 0;
            self.reduced_motion = reduced;
        }
        let dark = dashboard::is_dark(&self.options.theme);
        let contrast = resolved.high_contrast.then(|| {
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
    fn theme_sample(&self) -> Option<u32> {
        if self.contrast.is_some() {
            None
        } else {
            self.book.idle().sprite_color()
        }
    }
    fn bubble_color(&self, frame: &Frame) -> Option<u32> {
        crate::sprite_color::bubble_sample(
            self.options.steady_bubble_colors,
            self.contrast.is_some(),
            || self.book.idle().sprite_color(),
            || frame.sprite_color(),
        )
    }
    fn ui_palette(&self) -> dashboard::theme::Palette {
        dashboard::theme::Palette::resolve(
            &self.options.theme,
            self.dark,
            &self.options.custom_colors,
            self.theme_sample(),
            self.contrast,
        )
    }

    fn sync(&self) {
        if let Some(d) = &self.panel {
            d.sync(self.view());
        }
    }
    fn view(&self) -> View {
        let p = &self.options.primary;
        View {
            pets: self.library.pets.clone(),
            selected: p.pet.clone(),
            visible: self.visible,
            auto_hide: self.options.auto_hide,
            hide_capture: self.options.hide_during_capture,
            battery_saver: self.options.battery_saver,
            app_hide_rules: self
                .options
                .app_hide_rules
                .iter()
                .map(|rule| crate::app_rules::executable_leaf(rule).to_owned())
                .collect(),
            app_rules_enabled: self.options.app_rules_enabled,
            work_timeout_minutes: self.options.work_timeout_minutes,
            summon_pause_ms: self.options.summon_pause_ms,
            reduced_motion: self.options.reduced_motion.clone(),
            motion_reduced: self.reduced_motion,
            pet_opacity: self.options.pet_opacity,
            clear_on_hover: self.options.clear_on_hover,
            high_contrast: self.options.high_contrast.clone(),
            contrast: self.contrast,
            hotkeys: [
                self.options.toggle_hotkey.clone(),
                self.options.summon_hotkey.clone(),
            ],
            hotkey_conflicts: [
                !self.options.toggle_hotkey.is_empty() && !self.backend.hotkey_bound(0),
                !self.options.summon_hotkey.is_empty() && !self.backend.hotkey_bound(1),
            ],
            run_at_startup: self.run_at_startup,
            dodge: p.dodge,
            space: p.space,
            speed: p.dodge_speed,
            delay: p.grace_ms,
            size: p.size(),
            dock: p.dock,
            theme: self.options.theme.clone(),
            custom_colors: self.options.custom_colors.clone(),
            theme_sample: self.theme_sample(),
            bubble_dark: self.dark,
            language: self.options.language.clone(),
            bubble_duration: self.options.bubble_duration,
            steady_bubble_colors: self.options.steady_bubble_colors,
            labels: self.options.show_activity,
            speech_bubbles: self.options.speech_bubbles,
            state_only_captions: self.options.state_only_captions,
            listening: self.feed.is_some(),
            port: self.options.local_api_port,
            linked: self.links,
            native_received: self.receipts.flags(),
            codex_details: self.codex_details,
            activity: self.current.as_ref().map(|a| a.for_preview(true)),
            bubble_activity: self
                .bubble_at(self.time())
                .map(|a| a.for_preview(self.options.state_only_captions)),
            auto_update: self.options.auto_update,
            update_busy: self.updates.busy(),
            update_status: self.updates.status(),
            update_action: self.updates.action(),
        }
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
                            dialogs::message(null_mut(), "Sidestep", tr(&e), MB_OK | MB_ICONWARNING)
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
        self.hover_clear.reset();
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
        } else {
            self.clear_caption();
        }
        if greet {
            self.welcome = self.time().saturating_add(730);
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
            Err(e) => self.notify(tr(&e), true),
        }
    }
    fn select(&mut self, id: String) {
        if id == self.options.primary.pet {
            return;
        }
        match self.open(&id) {
            Ok(book) => self.replace(id, book, true),
            Err(e) => self.notify(
                &i18n::format("Cannot open this pet. {error}", &[("error", tr(&e))]),
                true,
            ),
        }
    }
    pub fn import(&mut self, path: &Path) {
        match self.library.import(path, self.position.area.decode(112)) {
            Ok((entry, book)) => {
                self.replace(entry.id, book, true);
                self.notify(
                    &i18n::format("Added {name} to your pets.", &[("name", &entry.name)]),
                    false,
                );
            }
            Err(e) => self.notify(
                &i18n::format("Import failed. {error}", &[("error", tr(&e))]),
                true,
            ),
        }
    }
    fn paste_pet(
        &mut self,
        link: Result<petdex::Link, &'static str>,
        confirm: impl FnOnce(HWND, &str, &str) -> bool + 'static,
    ) {
        if self.pet_download.is_some() {
            self.notify(tr("A Petdex download is already in progress."), true);
            return;
        }
        let link = match link {
            Ok(link) => link,
            Err(error) => return self.notify(tr(error), true),
        };
        let owner = self.owner();
        let prompt = i18n::format(
            "Download “{name}” from Petdex and switch to this pet?\r\n\r\nSidestep will request the public catalog and the pet ZIP from assets.petdex.dev, then validate and save the pack in your library.",
            &[("name", link.slug())],
        );
        self.dialog(
            move || confirm(owner, tr("Import from Petdex"), &prompt),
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
            self.notify(tr("Downloading from Petdex…"), false);
        } else {
            self.notify(tr("Could not start the Petdex download."), true);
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
            Err(error) => self.notify(tr(error), true),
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
                    self.notify(tr("The selected pet is missing. Using Pip."), true);
                } else {
                    self.notify(tr("Refreshed your pet library."), false);
                }
            }
            Err(e) => {
                if let Ok(book) = self.open("pip") {
                    self.replace("pip".into(), book, false);
                }
                self.notify(
                    &i18n::format(
                        "Could not reload this pet. Using Pip. {error}",
                        &[("error", tr(&e))],
                    ),
                    true,
                );
            }
        }
    }
    fn confirm_remove(&mut self, id: String) {
        let Some(entry) = self.library.entry(&id).filter(|p| p.managed) else {
            return;
        };
        let name = entry.name.clone();
        let owner = self.owner();
        let prompt=i18n::format("Remove {name} from your library?\r\n\r\nOnly Sidestep’s copy moves to the removed folder. The original stays in place.", &[("name", &name)]);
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
                self.notify(
                    &i18n::format("Removed {name} from the library.", &[("name", name)]),
                    false,
                );
            }
            Err(e) => self.notify(tr(&e), true),
        }
    }
    fn toggle(&mut self) {
        self.visible = !self.visible;
        self.show_pending = self.visible;
        self.next_fullscreen = 0;
        if self.visible {
            self.anchor();
            self.welcome = self.time().saturating_add(650);
        } else {
            self.fullscreen = false;
            self.app_rule_hidden = false;
            self.capturing = false;
            self.backend.capture.pause();
            self.hide_layers();
            self.update_tray_status(self.time(), false);
        }
        self.sync();
        self.wake();
    }
    fn hide_layers(&mut self) {
        self.hover_clear.reset();
        self.drag = None;
        self.backend.hide_overlay(&mut self.pet);
        self.clear_caption();
    }
    fn hotkey(&mut self, w: usize, l: isize) {
        let Some(index) = self.backend.hotkey_action(w, l) else {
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
            self.show_pending |= !self.visible;
            self.visible = true;
            self.next_fullscreen = 0;
            self.anchor();
            self.finish_resize();
            self.pause_until = self.options.summon_deadline(self.time());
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
    fn move_home(&mut self, dx: i32, dy: i32) {
        let area = &self.position.area;
        let profile = &mut self.options.primary;
        let Some((x, y)) =
            sidestep_core::placement::Home::offset(area.work_area(), area.scale, profile, dx, dy)
        else {
            return;
        };
        area.save_drop(profile, POINT { x, y });
        self.position = Placement::new(area.clone(), profile);
        self.hover_clear.reset();
        self.clear_caption();
        self.pause_until = self.options.summon_deadline(self.time());
        self.changed();
    }
    fn grab(&mut self, p: POINT) {
        if !self.visibility().draws() {
            return;
        }
        let center = self.position.point();
        self.drag = Some(Drag {
            dx: center.x.saturating_sub(p.x),
            dy: center.y.saturating_sub(p.y),
        });
        self.wake();
    }
    fn release(&mut self, p: Option<POINT>) {
        let Some(drag) = self.drag.take() else { return };
        self.backend.release_pointer(&self.pet);
        if let Some(point) = p {
            let dest = drag.target(point);
            let area = Monitor::at(dest);
            area.save_drop(&mut self.options.primary, dest);
            self.position = Placement::new(area, &self.options.primary);
            self.clear_caption();
            self.finish_resize();
            self.pause_until = self.options.summon_deadline(self.time());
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
                    "Port {port} is already in use."
                } else {
                    "Port {port} is unavailable."
                };
                let reason = i18n::format(reason, &[("port", &port.to_string())]);
                let fallback = if self.feed.is_some() {
                    i18n::format(
                        "Still listening on {port}.",
                        &[("port", &self.options.local_api_port.to_string())],
                    )
                } else {
                    tr("Choose another port under Harnesses.").into()
                };
                self.notify(&format!("{reason} {fallback}"), true);
                self.sync();
                false
            }
        }
    }
    fn receive(&mut self, ev: Event, arrived: u64) {
        self.board.push_with_preferences(ev, arrived, &self.options);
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
        self.board.advance(self.time());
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
                active.event.ttl = next.event.ttl;
            }
            if self.bubble_expiry.is_some_and(|expiry| now >= expiry) {
                self.bubble_expiry = None;
                // Always Visible switches from Done to Idle even if the
                // adapter's animation and the sprite palette stay unchanged.
                self.caption = None;
                self.sync();
            }
            return;
        }
        self.current = latest.cloned();
        self.track_bubble_expiry();
        if self.options.show_activity
            && self.options.speech_bubbles
            && self.drag.is_none()
            && self.bubble_at(now).is_some()
        {
            // Replace the pixels on the next draw without hiding the window
            // between two visible reactions.
            self.caption = None;
        } else {
            self.clear_caption();
        }
        self.sync();
    }
    fn update_tray_status(&mut self, now: u64, force: bool) {
        let status = Activity::caption_at(
            &self.options,
            self.current.as_ref(),
            &self.idle_activity,
            now,
            self.captions_allowed(),
        );
        let order = status.map(|a| a.order);
        if force || self.tray_order != order {
            self.tray_order = order;
            self.backend
                .tray_tip(status.map(|a| a.display_label(self.options.state_only_captions)));
        }
    }
    fn clear_caption(&mut self) {
        self.caption = None;
        self.caption_color = None;
        if let Some(label) = &mut self.label {
            self.backend.hide_overlay(label);
        }
    }
    fn track_bubble_expiry(&mut self) {
        // Labels keep their brief deadline even after switching away
        // from While Active or Always Visible in the middle of a task.
        self.bubble_expiry = self.current.as_ref().and_then(|active| {
            if self.options.speech_bubbles {
                active.bubble_expiry(self.options.bubble_duration)
            } else {
                Some(active.label_until)
            }
        });
    }
    // Hide pauses the desktop probes. On Show, wait for their first fresh
    // result before restoring text in Settings or on the tray.
    fn captions_allowed(&self) -> bool {
        !self.show_pending && self.visibility().draws()
    }
    fn bubble_at(&self, now: u64) -> Option<&Activity> {
        Activity::caption_at(
            &self.options,
            self.current.as_ref(),
            &self.idle_activity,
            now,
            self.captions_allowed(),
        )
    }
    fn draw_caption(&mut self, at: POINT, now: u64, sprite_color: Option<u32>) {
        let active = Activity::caption_at(
            &self.options,
            self.current.as_ref(),
            &self.idle_activity,
            now,
            self.captions_allowed() && self.drag.is_none(),
        );
        let Some(active) = active else {
            if let Some(label) = &mut self.label {
                self.backend.hide_overlay(label);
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
                    active.caption(self.options.state_only_captions),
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
            let text = active.caption(self.options.state_only_captions);
            self.caption = dashboard::caption_with_contrast(
                text.label,
                text.detail,
                text.state,
                area.scale as f32,
                self.contrast,
            );
        }
        let Some(frame) = &self.caption else {
            self.clear_caption();
            return;
        };
        if self.label.is_none() {
            self.label = self.backend.create_overlay(tr("Sidestep activity")).ok();
        }
        let Some(layer) = &mut self.label else { return };
        let w = frame.width.min(area.right - area.left);
        let h = frame.height.min(area.bottom - area.top);
        let (origin, _) = area.caption(at, side, w, h);
        let _ = self.backend.draw_overlay(
            layer,
            OverlayImage {
                width: frame.width,
                height: frame.height,
                bgra: &frame.pixels,
            },
            OverlayRect {
                x: origin.x,
                y: origin.y,
                width: w,
                height: h,
            },
            false,
            255,
        );
    }

    fn visibility(&self) -> Visibility {
        resolve_visibility(
            self.visible,
            self.capturing,
            self.fullscreen,
            self.app_rule_hidden,
        )
    }

    fn tick(&mut self) -> Result<(), String> {
        self.tick_with_backend(Win32Backend::foreground)
    }
    #[cfg(test)]
    fn tick_with(&mut self, foreground_fullscreen: impl FnOnce() -> bool) -> Result<(), String> {
        self.tick_with_snapshot(|_, _| Foreground {
            fullscreen: foreground_fullscreen(),
            executable: None,
        })
    }
    #[cfg(test)]
    fn tick_with_snapshot(
        &mut self,
        sample: impl FnOnce(bool, bool) -> Foreground,
    ) -> Result<(), String> {
        self.tick_with_backend(|_, fullscreen, executable| sample(fullscreen, executable))
    }
    fn tick_with_backend(
        &mut self,
        sample: impl FnOnce(&Win32Backend, bool, bool) -> Foreground,
    ) -> Result<(), String> {
        let now = self.time();
        let dt = now.saturating_sub(self.last).max(1) as f64 / 1000.;
        self.last = now;
        if self.save.due.is_some_and(|due| now >= due) {
            self.flush();
        }
        let was_capturing = self.capturing;
        let was_suppressed = was_capturing || self.fullscreen || self.app_rule_hidden;
        self.capturing = self.visible
            && self
                .backend
                .capture_active(now, self.options.hide_during_capture);
        // Returning from a selector can put a fullscreen game back in front.
        if was_capturing && !self.capturing {
            self.next_fullscreen = 0;
        }
        if !self.options.auto_hide {
            self.fullscreen = false;
        }
        let rules = self.options.active_rules();
        let have_rules = !rules.is_empty();
        if !have_rules {
            self.app_rule_hidden = false;
        }
        let check_foreground = self.visible
            && !self.capturing
            && now >= self.next_fullscreen
            && (self.options.auto_hide || have_rules);
        if check_foreground {
            self.next_fullscreen = now.saturating_add(400);
            let snapshot = sample(&self.backend, self.options.auto_hide, have_rules);
            self.fullscreen = self.options.auto_hide && snapshot.fullscreen;
            self.app_rule_hidden =
                crate::app_rules::hides_foreground(snapshot.executable.as_deref(), rules);
        }
        let suppressed = self.capturing || self.fullscreen || self.app_rule_hidden;
        let resumed = std::mem::take(&mut self.show_pending);
        self.activity(now);
        if suppressed != was_suppressed {
            if suppressed {
                self.hide_layers();
            } else {
                self.anchor();
                self.finish_resize();
            }
        }
        if resumed || suppressed != was_suppressed {
            self.sync();
        }
        let draw = self.visibility().draws();
        self.update_tray_status(now, false);
        // Suspend the Settings preview as well when another app takes
        // fullscreen. Saves, activity expiry and foreground checks still run.
        if !draw && (suppressed || !self.panel.as_ref().is_some_and(Dashboard::is_open)) {
            let next = self
                .current
                .as_ref()
                .map(|a| a.until.saturating_add(1))
                .into_iter()
                .chain(self.save.due)
                .chain(
                    ((self.fullscreen || self.app_rule_hidden) && !self.capturing)
                        .then_some(self.next_fullscreen),
                )
                .chain(self.capturing.then_some(now.saturating_add(100)))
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
                self.pause_until = self.pause_until.max(now.saturating_add(130));
            }
        }
        self.backend.set_interactive(
            &mut self.pet,
            pointer.is_some() && (modifier || self.drag.is_some()),
        );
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
                    f64::from(cursor.y) - f64::from(selected.y),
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
        let rect = OverlayRect {
            x: at.x,
            y: at.y,
            width: draw_side,
            height: draw_side,
        };
        let hover = pointer.filter(|_| {
            !modifier
                && self.drag.is_none()
                && HoverClear::enabled(&self.options, self.reduced_motion)
        });
        if self.hover_clear.update(
            rect,
            selected.area.work_area(),
            selected.area.scale,
            hover.map(|p| (p.x, p.y)),
        ) {
            // Keep the visible timer for pointer exit and modifier interaction.
            self.backend.hide_overlay(&mut self.pet);
            self.clear_caption();
            return Ok(false);
        }
        self.backend.draw_overlay(
            &mut self.pet,
            OverlayImage {
                width: frame.width,
                height: frame.height,
                bgra: &frame.pixels,
            },
            rect,
            self.book.pixel_art,
            accessibility::opacity_alpha(self.options.pet_opacity),
        )?;
        let sprite_color = (self.options.speech_bubbles
            && self.options.show_activity
            && self.drag.is_none()
            && self.bubble_at(now).is_some())
        .then(|| self.bubble_color(frame))
        .flatten();
        self.draw_caption(at, now, sprite_color);
        Ok(direction != 0 || self.drag.is_some())
    }
}

impl App {
    fn hook_path(&self, agent: &str) -> Result<PathBuf, String> {
        if cfg!(test) {
            return hooks::client_path(agent, &self.root.join("Test Clients"), "");
        }
        hooks::default_path(agent)
    }
    fn read_links(&mut self) {
        if let Ok(exe) = env::current_exe() {
            for (i, agent) in AGENTS.iter().take(self.links.len()).enumerate() {
                self.links[i] = self
                    .hook_path(agent)
                    .is_ok_and(|p| hooks::connected(agent, &p, &exe));
            }
            self.codex_details = self
                .hook_path("codex")
                .is_ok_and(|path| hooks::codex_details(&path, &exe));
        }
        self.sync();
    }
    fn connection_changed(&mut self, index: usize, disconnected: bool) {
        let Some(&agent) = AGENTS.get(index).filter(|_| index < self.links.len()) else {
            return;
        };
        self.receipts.reset(index);
        if disconnected {
            self.signal(agent, "idle");
        }
        self.read_links();
    }
    fn connect(&mut self, index: usize) -> Result<(), String> {
        let Some(&linked) = self.links.get(index) else {
            return Ok(());
        };
        let agent = AGENTS[index];
        let name = activity::agent(agent);
        let path = self.hook_path(agent)?;
        let exe = env::current_exe().map_err(|e| e.to_string())?;
        let mut prompt = if linked {
            i18n::format(
                "Remove Sidestep’s notification hooks from {name}? Other settings will be kept.",
                &[("name", &name)],
            )
        } else {
            i18n::format("Let {name} send activity signals to Sidestep?\r\n\r\nThis adds local command hooks. Only fixed status codes are sent to the pet. Prompts, tool arguments and files are ignored.", &[("name", &name)])
        };
        prompt.push_str("\r\n\r\n");
        prompt.push_str(&i18n::format("Settings file\r\n{path}\r\n\r\nAn existing file is backed up beside the original before changes.", &[("path", &path.to_string_lossy())]));
        if !linked && agent == "codex" {
            prompt.push_str("\r\n\r\n");
            prompt.push_str(tr(
                "Review the new hooks in Codex Settings › Hooks or /hooks before they can run.",
            ));
        }
        let title = i18n::format(
            if linked {
                "Disconnect {name}"
            } else {
                "Connect {name}"
            },
            &[("name", &name)],
        );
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
                app.connection_changed(index, linked);
                let result = if linked {
                    i18n::format(
                        "Removed Sidestep hooks. Restart {name} to reload settings.",
                        &[("name", &name)],
                    )
                } else if agent == "codex" {
                    tr("Review the new hooks in Codex Settings › Hooks or /hooks.").into()
                } else {
                    i18n::format(
                        "Hooks added. Reopen {name} to load the changes.",
                        &[("name", &name)],
                    )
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
                    tr(&error),
                    MB_OK | MB_ICONWARNING,
                )
            },
            |app, _| app.read_links(),
        );
    }
    fn add_codex_details(&mut self) -> Result<(), String> {
        let path = self.hook_path("codex")?;
        let exe = env::current_exe().map_err(|e| e.to_string())?;
        let owner = self.owner();
        self.dialog(
            move || dialogs::confirm(
                owner,
                "Add detailed Codex reactions",
                tr("Add activity hooks for model requests and tools? Existing hooks stay in place. Sidestep sends only fixed activity labels."),
            ),
            move |app, yes| {
                if yes {
                    match hooks::change_codex_details(&path, &exe, true) {
                        Ok(()) => {
                            app.connection_changed(0, false);
                            app.notify(tr("Review the new hooks in Codex Settings › Hooks or /hooks."), false);
                        }
                        Err(error) => app.hook_error(error),
                    }
                }
            },
        );
        Ok(())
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
                if !self.options.hide_during_capture {
                    self.backend.capture_active(0, false);
                }
                self.changed();
            }
            ToggleBatterySaver => {
                self.options.battery_saver = !self.options.battery_saver;
                self.changed();
            }
            ToggleAppRules => {
                self.options.app_rules_enabled = !self.options.app_rules_enabled;
                self.next_fullscreen = 0;
                self.changed();
            }
            CycleWorkTimeout => {
                self.options.cycle_work_timeout();
                self.changed();
            }
            CycleSummonPause => {
                self.options.cycle_summon_pause();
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
            ToggleClearOnHover => {
                self.options.clear_on_hover = !self.options.clear_on_hover;
                self.hover_clear.reset();
                self.changed();
            }
            AddAppRule => {
                if self.options.app_hide_rules.len() >= crate::app_rules::MAX_RULES {
                    self.notify(tr("Sidestep can store up to 64 app rules."), true);
                    return;
                }
                let owner = self.owner();
                self.dialog(
                    move || dialogs::executable(owner),
                    |app, selected| {
                        let Some(name) = selected else { return };
                        if crate::app_rules::normalize_executable(&name).is_none() {
                            app.notify(tr("Choose a Windows executable to add an app rule."), true);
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
                self.options
                    .app_hide_rules
                    .retain(|saved| crate::app_rules::executable_leaf(saved) != rule);
                self.next_fullscreen = 0;
                self.changed();
            }
            SetHotkey(index, binding) => match self.backend.set_hotkey(index, &binding) {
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
                    self.notify(tr(message), true);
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
                    self.notify(tr(message), true);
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
                self.update_tray_status(self.time(), false);
                self.changed();
            }
            ToggleStateOnly => {
                if self.options.show_activity {
                    self.options.state_only_captions = !self.options.state_only_captions;
                    self.clear_caption();
                    self.update_tray_status(self.time(), true);
                    self.changed();
                }
            }
            SetActivityStyle { labels, bubbles } => {
                self.options.show_activity = labels;
                self.options.speech_bubbles = bubbles;
                self.track_bubble_expiry();
                self.clear_caption();
                self.update_tray_status(self.time(), false);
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
            MoveHome(dx, dy) => self.move_home(dx, dy),
            Theme(name) => {
                self.options.theme = name.into();
                self.apply_accessibility();
                self.clear_caption();
                self.changed();
            }
            Language(name) => {
                self.options.language = name.into();
                set_language(name);
                self.board.relabel();
                self.idle_activity = Activity::idle();
                self.current = self.board.latest(self.time()).cloned();
                self.track_bubble_expiry();
                self.clear_caption();
                self.update_tray_status(self.time(), true);
                self.changed();
            }
            SetCustomColor(field, input) => {
                if self.options.custom_colors.set(field, &input) {
                    self.clear_caption();
                    self.changed();
                }
            }
            ResetColors => {
                self.options.custom_colors = Default::default();
                self.clear_caption();
                self.changed();
            }
            ToggleSteadyColors => {
                if self.options.show_activity && self.options.speech_bubbles {
                    self.options.steady_bubble_colors = !self.options.steady_bubble_colors;
                    self.clear_caption();
                    self.changed();
                }
            }
            SetBubbleDuration(mode) => {
                self.options.bubble_duration = mode;
                self.track_bubble_expiry();
                self.clear_caption();
                self.changed();
            }
            AddCodexDetails => {
                if let Err(e) = self.add_codex_details() {
                    self.hook_error(e);
                }
            }
            CheckUpdates => self.command(Command::Check, POINT::default()),
            DownloadUpdate => self.command(Command::Download, POINT::default()),
            ToggleAutoUpdate => self.command(Command::Auto, POINT::default()),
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
                let colors = self.ui_palette();
                let owner = self.owner();
                self.dialog(
                    move || menu::import(x, y, colors),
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
                let colors = self.ui_palette();
                self.dialog(
                    move || menu::remove(x, y, colors),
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
                    self.notify(tr("Open petdex.dev in your browser to browse pets."), true);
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
                    self.notify(tr("Copied the local API address."), false);
                } else {
                    self.notify(tr("Clipboard unavailable. Please try again."), true);
                }
            }
            Signal(state) => self.signal("preview", state),
            MoreTools => {
                let owner = self.owner();
                let url = feed::endpoint(self.options.local_api_port);
                self.dialog(
                    move || dialogs::show_other(owner, &url),
                    |app, copied| match copied {
                        Some(true) => app.notify(tr("Copied the local status command."), false),
                        Some(false) => {
                            app.notify(tr("Clipboard unavailable. Please try again."), true)
                        }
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
        let message = i18n::format(
            "Update to Sidestep {version} and restart?\r\n\r\n{action}",
            &[("version", &version), ("action", tr(action))],
        );
        self.dialog(
            move || confirm(owner, tr("Update Sidestep"), &message),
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
                tr("Could not save settings. Update postponed.").to_owned()
            } else if let Err(error) = crate::apply::start(&package) {
                tr(error).to_owned()
            } else {
                self.quit();
                return;
            }
        } else if self.updates.busy() {
            return;
        } else {
            self.updates.status()
        };
        self.installing = false;
        self.updates.install_failed(&error);
        let owner = self.owner();
        self.dialog(
            move || {
                dialogs::message(
                    owner,
                    "Sidestep update stopped",
                    tr(&error),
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
            Notice::Signal(agent, state) => {
                if self.receipts.record(agent, state) {
                    self.sync();
                }
                self.signal(agent, state);
            }
            Notice::Grab(p) => self.grab(p),
            Notice::Drop(p) => self.release(p),
            Notice::Power => {
                let unplugged = self.backend.on_battery();
                if self.unplugged != unplugged {
                    self.unplugged = unplugged;
                    self.wake();
                }
            }
            Notice::Display => {
                self.next_fullscreen = 0;
                self.refresh_accessibility();
                // A drag renders at the pointer, independent of the saved
                // home. Recompute home too in case the drag is cancelled.
                self.anchor();
                self.finish_resize();
                self.sync();
                self.wake();
            }
            Notice::Feed => self.drain_feed(),
            Notice::Petdex => self.finish_pet_download(),
            Notice::Update => {
                if self.updates.poll() && !self.installing {
                    self.sync();
                }
            }
            Notice::Dashboard => self.drain_panel(),
            Notice::Tray(at) | Notice::PetMenu(at) => {
                self.updates.poll();
                if self.installing && !self.updates.busy() {
                    return Ok(());
                }
                let pet = self
                    .library
                    .entry(&self.options.primary.pet)
                    .map_or("Pip", |entry| entry.name.as_str());
                let popup = menu::tray(
                    at,
                    &self.options,
                    self.visible,
                    self.visibility(),
                    pet,
                    self.ui_palette(),
                    from_pet,
                );
                self.dialog(popup, move |app, cmd| app.command(cmd, at));
            }
            Notice::Taskbar => self.backend.refresh_tray(),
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

fn set_language(preference: &str) {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut locale = [0; 85];
    let len = unsafe { GetUserDefaultLocaleName(locale.as_mut_ptr(), locale.len() as i32) };
    let system = String::from_utf16_lossy(&locale[..len.saturating_sub(1).max(0) as usize]);
    sidestep_core::i18n::set_language(preference, &system);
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
            let _ = self.save.flush(&self.options, &self.root, self.time());
        }
    }
}
