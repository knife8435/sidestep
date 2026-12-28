//! Rust adapter for the typed AppKit and X11 bindings.
use super::probe::Probe;
use sidestep_core::{
    activity::{Activity, Board},
    app_rules::hides_native_foreground,
    config::{Preferences, PORT},
    feed::Feed,
    hotkeys::Chord,
    i18n::{set_language, tr},
    motion::Motion,
    placement::{Home, HoverClear},
    platform::{
        resolve_visibility, Accessibility, Foreground, OverlayImage, OverlayRect, PlatformBackend,
    },
};
use std::{
    env,
    ffi::{c_char, c_void, CString},
    path::PathBuf,
    ptr::{null, null_mut, NonNull},
    rc::Rc,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
type Handle = *mut c_void;

extern "C" {
    fn sd_open() -> Handle;
    fn sd_close(desktop: Handle);
    fn sd_overlay(desktop: Handle, name: *const c_char) -> Handle;
    fn sd_destroy_overlay(desktop: Handle, overlay: Handle);
    fn sd_draw(
        desktop: Handle,
        overlay: Handle,
        pixels: *const u8,
        width: i32,
        height: i32,
        rect: Rect,
        sharp: i32,
        alpha: u8,
    ) -> i32;
    fn sd_hide(desktop: Handle, overlay: Handle);
    fn sd_interactive(desktop: Handle, overlay: Handle, interactive: i32);
    fn sd_release_pointer(desktop: Handle, overlay: Handle);
    fn sd_foreground(
        desktop: Handle,
        fullscreen: i32,
        executable: *mut c_char,
        capacity: usize,
    ) -> i32;
    fn sd_capturing(desktop: Handle) -> i32;
    fn sd_on_battery(desktop: Handle) -> i32;
    fn sd_accessibility(desktop: Handle) -> i32;
    fn sd_set_hotkey(desktop: Handle, slot: u32, key: u32, mods: u32) -> i32;
    fn sd_tray_tip(desktop: Handle, detail: *const c_char);
    fn sd_refresh_tray(desktop: Handle);
    #[cfg(target_os = "macos")]
    fn sd_set_tray_status(desktop: Handle, label: *const c_char);
    fn sd_set_tray_labels(
        desktop: Handle,
        toggle: *const c_char,
        summon: *const c_char,
        quit: *const c_char,
    );
    fn sd_desktop_rect(desktop: Handle, rect: *mut Rect) -> i32;
    fn sd_pointer(desktop: Handle, x: *mut i32, y: *mut i32) -> i32;
    fn sd_pump(desktop: Handle) -> u32;
}

struct Connection(NonNull<c_void>);
impl Drop for Connection {
    fn drop(&mut self) {
        unsafe { sd_close(self.0.as_ptr()) };
    }
}
struct NativeOverlay {
    connection: Rc<Connection>,
    handle: NonNull<c_void>,
}
impl Drop for NativeOverlay {
    fn drop(&mut self) {
        unsafe { sd_destroy_overlay(self.connection.0.as_ptr(), self.handle.as_ptr()) };
    }
}

struct Native<'a> {
    connection: Rc<Connection>,
    hotkeys: [bool; 2],
    rules: &'a [String],
}
impl<'a> Native<'a> {
    fn open(rules: &'a [String]) -> Result<Self, String> {
        let handle = NonNull::new(unsafe { sd_open() }).ok_or_else(|| {
            if cfg!(target_os = "linux") {
                tr("The preview needs a composited X11 desktop with XFixes and XRender.")
            } else {
                tr("Could not initialize the AppKit desktop.")
            }
            .to_owned()
        })?;
        Ok(Self {
            connection: Rc::new(Connection(handle)),
            hotkeys: [false; 2],
            rules,
        })
    }
    fn handle(&self) -> Handle {
        self.connection.0.as_ptr()
    }
    fn work_area(&self) -> Result<Rect, String> {
        let mut rect = Rect::default();
        if unsafe { sd_desktop_rect(self.handle(), &mut rect) } == 0
            || rect.width < 1
            || rect.height < 1
        {
            return Err(tr("Could not locate the desktop work area.").into());
        }
        Ok(rect)
    }
    fn pointer(&self) -> Option<(i32, i32)> {
        let (mut x, mut y) = (0, 0);
        (unsafe { sd_pointer(self.handle(), &mut x, &mut y) } != 0).then_some((x, y))
    }
}

impl PlatformBackend for Native<'_> {
    type Overlay = NativeOverlay;
    fn create_overlay(&self, title: &str) -> Result<NativeOverlay, String> {
        let title = CString::new(title).map_err(|e| e.to_string())?;
        let handle = NonNull::new(unsafe { sd_overlay(self.handle(), title.as_ptr()) })
            .ok_or_else(|| tr("Could not create the desktop overlay.").to_owned())?;
        Ok(NativeOverlay {
            connection: self.connection.clone(),
            handle,
        })
    }
    fn draw_overlay(
        &self,
        overlay: &mut NativeOverlay,
        image: OverlayImage<'_>,
        rect: OverlayRect,
        sharp: bool,
        alpha: u8,
    ) -> Result<(), String> {
        if !image.valid() || !(1..=8192).contains(&rect.width) || !(1..=8192).contains(&rect.height)
        {
            return Err(tr("Invalid layer dimensions.").into());
        }
        let rect = Rect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        };
        let rendered = unsafe {
            sd_draw(
                overlay.connection.0.as_ptr(),
                overlay.handle.as_ptr(),
                image.bgra.as_ptr(),
                image.width,
                image.height,
                rect,
                sharp.into(),
                alpha,
            )
        };
        if rendered == 0 {
            return Err(tr("Could not render the selected frame.").into());
        }
        Ok(())
    }
    fn hide_overlay(&self, overlay: &mut NativeOverlay) {
        unsafe { sd_hide(overlay.connection.0.as_ptr(), overlay.handle.as_ptr()) };
    }
    fn set_interactive(&self, overlay: &mut NativeOverlay, interactive: bool) {
        unsafe {
            sd_interactive(
                overlay.connection.0.as_ptr(),
                overlay.handle.as_ptr(),
                interactive.into(),
            )
        };
    }
    fn release_pointer(&self, overlay: &NativeOverlay) {
        unsafe { sd_release_pointer(overlay.connection.0.as_ptr(), overlay.handle.as_ptr()) };
    }
    fn foreground(&self, fullscreen: bool, executable: bool) -> Foreground {
        let mut leaf = [0u8; 4096];
        let ptr = if executable {
            leaf.as_mut_ptr().cast()
        } else {
            null_mut()
        };
        let fullscreen =
            unsafe { sd_foreground(self.handle(), fullscreen.into(), ptr, leaf.len()) != 0 };
        Foreground {
            fullscreen,
            executable: Probe::foreground_name(&leaf, self.rules).map(str::to_owned),
        }
    }
    fn capture_active(&mut self, _: u64, enabled: bool) -> bool {
        enabled && unsafe { sd_capturing(self.handle()) != 0 }
    }
    fn on_battery(&self) -> bool {
        unsafe { sd_on_battery(self.handle()) != 0 }
    }
    fn accessibility(&self) -> Accessibility {
        let flags = unsafe { sd_accessibility(self.handle()) };
        Accessibility {
            reduced_motion: flags & 1 != 0,
            high_contrast: flags & 2 != 0,
        }
    }
    fn set_hotkey(&mut self, slot: usize, binding: &str) -> Result<(), &'static str> {
        let invalid = "Use Ctrl or Alt with A–Z, 0–9 or F1–F11.";
        let state = self.hotkeys.get_mut(slot).ok_or(invalid)?;
        let (key, mods) = if binding.is_empty() {
            (0, 0)
        } else {
            let chord = Chord::parse(binding).ok_or(invalid)?;
            (chord.vk, chord.mods)
        };
        if unsafe { sd_set_hotkey(self.connection.0.as_ptr(), slot as u32, key, mods) } == 0 {
            return Err("Shortcut unavailable. Choose another combination.");
        }
        *state = key != 0;
        Ok(())
    }
    fn hotkey_bound(&self, slot: usize) -> bool {
        self.hotkeys.get(slot).copied().unwrap_or(false)
    }
    fn refresh_tray(&self) {
        let string = |key| CString::new(tr(key)).unwrap_or_default();
        let (toggle, summon, quit) = (
            string("Show or hide pet"),
            string("Summon Pip"),
            string("Quit"),
        );
        unsafe {
            sd_refresh_tray(self.handle());
            sd_set_tray_labels(
                self.handle(),
                toggle.as_ptr(),
                summon.as_ptr(),
                quit.as_ptr(),
            );
        }
    }
    fn tray_tip(&mut self, detail: Option<&str>) {
        let tip = detail.and_then(|s| CString::new(s).ok());
        unsafe { sd_tray_tip(self.handle(), tip.as_ref().map_or(null(), |s| s.as_ptr())) };
    }
}

// The preview embeds the existing 64px Pip icon DIB. An ICO built from the
// same asset already ships with Win32. A complete sprite decoder and native
// settings panel can be added independently of the desktop adapter.
fn pip() -> Option<Arc<[u8]>> {
    let ico = include_bytes!("../../assets/pip/Pip.ico");
    let word = |at| Some(u16::from_le_bytes(ico.get(at..at + 2)?.try_into().ok()?));
    let integer = |at| Some(u32::from_le_bytes(ico.get(at..at + 4)?.try_into().ok()?));
    for i in 0..usize::from(word(4)?) {
        let at = 6 + i * 16;
        if ico.get(at..at + 2)? != [64, 64] || word(at + 6)? != 32 {
            continue;
        }
        let dib = integer(at + 12)? as usize;
        if integer(dib)? != 40
            || integer(dib + 4)? != 64
            || integer(dib + 8)? != 128
            || integer(dib + 16)? != 0
        {
            return None;
        }
        let start = dib + 40;
        let mut pixels = Vec::with_capacity(64 * 64 * 4);
        let (rows, _) = ico.get(start..start + 64 * 64 * 4)?.as_chunks::<256>();
        for row in rows.iter().rev() {
            for p in row.as_chunks::<4>().0 {
                for channel in p.iter().take(3) {
                    pixels.push(((u16::from(*channel) * u16::from(p[3]) + 127) / 255) as u8);
                }
                pixels.push(p[3]);
            }
        }
        return Some(pixels.into());
    }
    None
}

fn preferences() -> Preferences {
    let root = env::var_os("SIDESTEP_DATA_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from);
    root.as_deref().map(Preferences::load).unwrap_or_default()
}

/// Run the limited desktop port explicitly through --overlay-probe.
pub(super) fn run() -> Result<(), String> {
    let cli = "Sidestep --overlay-probe [--seconds 1..=3600] [--listen]";
    let args = env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| cli))
        .collect::<Result<Vec<_>, _>>()?;
    if args.first().is_some_and(|arg| arg == "--help") {
        println!("{cli}");
        return Ok(());
    }
    if args.first().is_none_or(|arg| arg != "--overlay-probe") {
        return Err(format!(
            "{}\n{cli}",
            tr("The native desktop port is available as an overlay preview.")
        ));
    }
    let mut seconds = 15;
    let mut listen = false;
    let mut options = args.iter().skip(1);
    while let Some(flag) = options.next() {
        match flag.as_str() {
            "--listen" => listen = true,
            "--seconds" => {
                seconds = options
                    .next()
                    .and_then(|value| value.parse().ok())
                    .filter(|n| (1..=3600).contains(n))
                    .ok_or(cli)?;
            }
            _ => return Err(cli.into()),
        }
    }
    let prefs = preferences();
    set_language(&prefs.language, &system_locale());
    let feed = if listen {
        let port = if prefs.local_api_port == 0 {
            PORT
        } else {
            prefs.local_api_port
        };
        Some(Feed::open(port, || {}).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let rules = prefs.active_rules();
    let mut host = Native::open(rules)?;
    host.refresh_tray();
    for (index, binding) in [&prefs.toggle_hotkey, &prefs.summon_hotkey]
        .into_iter()
        .enumerate()
    {
        if let Err(e) = host.set_hotkey(index, binding) {
            eprintln!("{}", tr(e));
        }
    }
    let mut overlay = host.create_overlay(tr("Sidestep companion"))?;
    host.set_interactive(&mut overlay, false);
    let pixels = pip().ok_or_else(|| tr("Could not load Pip’s tray icon.").to_owned())?;
    let image = OverlayImage {
        width: 64,
        height: 64,
        bgra: &pixels,
    };
    let mut board = Board::default();
    let idle = Activity::idle();
    let mut activity = None;
    #[cfg(target_os = "macos")]
    let mut last_status = None;
    let mut probe = Probe::default();
    let mut movement = Motion::default();
    let mut hover_clear = HoverClear::default();
    let clock = Instant::now();
    let mut last = 0;
    let mut drawn = None;
    let (mut power, mut system) = (false, Accessibility::default());
    let (mut fullscreen, mut rule_hidden) = (false, false);
    let mut area = host.work_area()?;
    let mut home = None;
    while clock.elapsed() < Duration::from_secs(seconds) {
        let events = unsafe { sd_pump(host.handle()) };
        if events & 4 != 0 {
            break;
        }
        let now = clock.elapsed().as_millis() as u64;
        probe.commands(now, events, &prefs);
        let dt = now.saturating_sub(last) as f64 / 1000.;
        last = now;
        let capturing = host.capture_active(now, probe.visible() && prefs.hide_during_capture);
        if probe.sample_due(now, capturing) {
            power = prefs.battery_saver && host.on_battery();
            system = host
                .accessibility()
                .resolved(&prefs.reduced_motion, &prefs.high_contrast);
            if prefs.auto_hide || !rules.is_empty() {
                let focus = host.foreground(prefs.auto_hide, !rules.is_empty());
                fullscreen = prefs.auto_hide && focus.fullscreen;
                rule_hidden = hides_native_foreground(focus.executable.as_deref(), rules);
            }
            let next_area = host.work_area()?;
            if area != next_area {
                hover_clear.reset();
            }
            area = next_area;
        }
        let visibility = resolve_visibility(probe.visible(), capturing, fullscreen, rule_hidden);
        #[cfg(target_os = "macos")]
        if last_status != Some(visibility) {
            let label = visibility.reason_key().map_or_else(
                || sidestep_core::i18n::format("Current pet · {name}", &[("name", "Pip")]),
                |key| tr(key).to_owned(),
            );
            if let Ok(text) = CString::new(label) {
                unsafe { sd_set_tray_status(host.handle(), text.as_ptr()) };
            }
            last_status = Some(visibility);
        }
        let draw = visibility.draws();
        if let Some(feed) = &feed {
            board.advance(now);
            for (when, event) in feed.rx.try_iter() {
                board.push_with_preferences(
                    event,
                    when.saturating_duration_since(clock).as_millis() as u64,
                    &prefs,
                );
            }
        }
        let current = Activity::caption_at(&prefs, board.latest(now), &idle, now, draw);
        if activity != current.map(|a| a.order) {
            activity = current.map(|a| a.order);
            host.tray_tip(current.map(|a| a.display_label(prefs.state_only_captions)));
        }
        if draw {
            let work = OverlayRect {
                x: area.x,
                y: area.y,
                width: area.width,
                height: area.height,
            };
            let placement = Home::new(work, 1., &prefs.primary);
            let Home { side, y, .. } = placement;
            if home != Some(placement) || drawn.is_none() {
                movement.reset(
                    f64::from(placement.x),
                    f64::from(placement.min_x),
                    f64::from(placement.max_x),
                );
                home = Some(placement);
            }
            let pointer = probe.pointer(now, system, &prefs, || host.pointer());
            if probe.hold_home(now, system) || !prefs.primary.dodge {
                movement.settle_home();
            } else if let Some((px, py)) = pointer {
                movement.step(
                    dt,
                    f64::from(px),
                    f64::from(py) - f64::from(y),
                    0.36 * f64::from(side),
                    0.36 * f64::from(side),
                    f64::from(prefs.primary.space),
                    f64::from(prefs.primary.grace_ms) / 1000.,
                    prefs.primary.dodge_speed,
                );
            }
            let rect = OverlayRect {
                x: movement.x.round_ties_even() as i32 - side / 2,
                y: y - side / 2,
                width: side,
                height: side,
            };
            let hover = pointer.filter(|_| HoverClear::enabled(&prefs, system.reduced_motion));
            if hover_clear.update(rect, work, 1., hover) {
                if drawn.take().is_some() {
                    host.hide_overlay(&mut overlay);
                }
            } else if drawn != Some(rect) {
                let alpha = ((prefs.pet_opacity.clamp(35, 100) * 255 + 50) / 100) as u8;
                host.draw_overlay(&mut overlay, image, rect, true, alpha)?;
                drawn = Some(rect);
            }
        } else {
            hover_clear.reset();
            if drawn.take().is_some() {
                host.hide_overlay(&mut overlay);
            }
        }
        thread::sleep(Duration::from_millis(Probe::delay(
            power || system.reduced_motion,
            movement.direction != 0,
            draw,
        )));
    }
    host.release_pointer(&overlay);
    Ok(())
}

fn system_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| env::var(key).ok().filter(|s| !s.is_empty()))
        .map(|mut locale| {
            if let Some(end) = locale.find(['.', '@']) {
                locale.truncate(end);
            }
            locale.replace('_', "-")
        })
        .unwrap_or_else(|| "en".into())
}
