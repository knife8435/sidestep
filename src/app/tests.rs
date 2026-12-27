//! App-level tests use real layered windows and a process-local profile. Pointer
//! samples enter at the same boundary as a timer tick, without moving the mouse.
use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = crate::test_directory("app");
        // Ordinary tests must never contact GitHub. The update test replaces
        // this with a loopback URL from the local mock server.
        fs::write(root.join("preferences.json"), br#"{"UpdateUrl":""}"#).unwrap();
        Self(root)
    }
    fn app(&self) -> App {
        App::new(self.0.clone()).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn visible(layer: &Layer) -> bool {
    unsafe { IsWindowVisible(layer.window.0) != 0 }
}
fn hit(layer: &Layer) -> isize {
    unsafe { SendMessageW(layer.window.0, WM_NCHITTEST, 0, 0) }
}
fn dispatch_worker(app: &mut App, msg: u32) {
    // Exercise the actual worker -> PostMessage -> native queue -> app path.
    let mut m = MSG::default();
    let end = Instant::now() + Duration::from_secs(10);
    while unsafe { PeekMessageW(&mut m, app.receiver.0, msg, msg, PM_REMOVE) } == 0 {
        assert!(Instant::now() < end, "Worker failed to notify app");
        thread::sleep(Duration::from_millis(5));
    }
    unsafe {
        DispatchMessageW(&m);
    }
    while let Some(n) = native::notice() {
        app.dispatch(n).unwrap();
    }
}

#[test]
fn fullscreen_suspends_both_layers_and_preserves_manual_hide() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    assert!(a.options.auto_hide);
    a.signal("codex", "working");
    a.tick().unwrap();
    assert!(visible(&a.pet) && visible(a.label.as_ref().unwrap()));
    a.grab(a.position.point());
    a.next_fullscreen = 0;
    a.tick_with(|| true).unwrap();
    assert!(a.visible && a.fullscreen && a.drag.is_none());
    assert!(!visible(&a.pet) && !visible(a.label.as_ref().unwrap()));
    assert_eq!(a.interval, 400);
    a.show();
    a.tick_with(|| panic!("Probed early")).unwrap();
    assert!(a.interval > 60, "Settings kept animating behind fullscreen");
    a.next_fullscreen = 0;
    a.tick_with(|| false).unwrap();
    assert!(visible(&a.pet) && visible(a.label.as_ref().unwrap()));

    a.next_fullscreen = 0;
    a.tick_with(|| true).unwrap();
    a.action(Action::Toggle);
    a.tick_with(|| panic!("Probed after manual hide")).unwrap();
    assert!(!a.visible && !visible(&a.pet));
    a.action(Action::Toggle);
    a.tick_with(|| true).unwrap();
    assert!(a.visible && !visible(&a.pet));
    a.action(Action::ToggleFullscreen);
    a.tick_with(|| panic!("Disabled probe")).unwrap();
    assert!(visible(&a.pet) && !a.options.auto_hide);
    a.quit();
    drop(a);
    let mut b = fixture.app();
    assert!(!b.options.auto_hide);
    b.tick_with(|| panic!("Disabled after restart")).unwrap();
    b.quit();
}

#[test]
fn application_rule_hides_both_layers_and_clears_when_foreground_is_unavailable() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.options.auto_hide = false;
    app.options.app_hide_rules = vec!["Editor".into()];
    app.signal("codex", "working");
    app.tick().unwrap();
    let editor = |check_fullscreen, check_executable| {
        assert_eq!((check_fullscreen, check_executable), (false, true));
        fullscreen::Snapshot {
            fullscreen: false,
            executable: Some("EDITOR.EXE".into()),
        }
    };
    app.next_fullscreen = 0;
    app.tick_with_snapshot(editor).unwrap();
    assert!(app.visible && app.app_rule_hidden);
    assert!(!visible(&app.pet) && !visible(app.label.as_ref().unwrap()));
    app.grab(app.position.point());
    assert!(app.drag.is_none());

    app.next_fullscreen = 0;
    app.tick_with_snapshot(|_, _| fullscreen::Snapshot::default())
        .unwrap();
    assert!(!app.app_rule_hidden);
    assert!(visible(&app.pet) && visible(app.label.as_ref().unwrap()));

    app.next_fullscreen = 0;
    app.tick_with_snapshot(editor).unwrap();
    app.action(Action::Toggle);
    app.action(Action::RemoveAppRule("Editor".into()));
    app.tick_with_snapshot(|_, _| panic!("Manual hide should skip the foreground probe"))
        .unwrap();
    assert!(!app.visible && !visible(&app.pet));
    app.action(Action::Toggle);
    app.tick_with_snapshot(|_, _| panic!("No foreground probe is needed without rules"))
        .unwrap();
    assert!(visible(&app.pet));
}

#[test]
fn accessibility_uses_mock_windows_preferences_and_explicit_overrides() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.position.motion.x += 12.;
    app.position.motion.direction = 1;
    app.system_accessibility = SystemPreferences {
        reduced_motion: true,
        high_contrast: true,
    };
    app.apply_accessibility();
    assert!(app.reduced_motion);
    assert_eq!(app.position.motion.state, crate::motion::State::Home);
    assert_eq!(app.position.motion.direction, 0);
    assert!(app.contrast.is_some());
    let home = app.position.point();
    assert!(!app.draw_pet(500, 0.016, Some(home), false).unwrap());
    assert_eq!(app.position.point().x, home.x);
    app.grab(home);
    assert!(app.draw_pet(520, 0.016, Some(home), true).unwrap());
    app.release(None);

    app.options.reduced_motion = "Off".into();
    app.options.high_contrast = "Off".into();
    app.apply_accessibility();
    assert!(!app.reduced_motion && app.contrast.is_none());
    app.action(Action::SetOpacity(-500));
    assert_eq!(app.options.pet_opacity, 35);
    app.action(Action::SetOpacity(62));
    app.quit();
    drop(app);
    let mut reloaded = fixture.app();
    assert_eq!(reloaded.options.pet_opacity, 62);
    assert!(!reloaded.reduced_motion && reloaded.contrast.is_none());
    reloaded.quit();
}

#[test]
fn capture_restores_both_layers_and_respects_fullscreen_and_manual_hide() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    a.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    a.signal("codex", "waiting");
    a.tick().unwrap();
    let home = a.position.point();
    assert!(visible(&a.pet) && visible(a.label.as_ref().unwrap()));
    a.grab(home);
    a.capture.observe(a.time(), true, false);
    a.tick_with(|| panic!("selector takes precedence")).unwrap();
    assert!(a.capturing && a.visible && a.drag.is_none());
    assert!(!visible(&a.pet) && !visible(a.label.as_ref().unwrap()));
    assert!(a.interval <= 100);
    a.capture.observe(a.time(), false, true);
    a.clock -= Duration::from_secs(2);
    a.tick().unwrap();
    assert!(!visible(&a.pet));
    a.capture.observe(a.time(), false, false);
    a.clock -= Duration::from_millis(350);
    a.tick_with(|| true).unwrap();
    assert!(!a.capturing && a.fullscreen && !visible(&a.pet));
    a.next_fullscreen = 0;
    a.tick_with(|| false).unwrap();
    assert!(visible(&a.pet) && visible(a.label.as_ref().unwrap()));
    assert_eq!(a.position.point().x, home.x);
    a.capture.observe(a.time(), false, true);
    a.tick().unwrap();
    a.action(Action::Toggle);
    a.tick().unwrap();
    assert!(!a.visible && !visible(&a.pet));
    a.action(Action::Toggle);
    a.capture.observe(a.time(), true, false);
    a.tick().unwrap();
    assert!(!visible(&a.pet));
    a.action(Action::ToggleCapture);
    a.tick().unwrap();
    assert!(visible(&a.pet) && visible(a.label.as_ref().unwrap()));
    a.quit();
    assert!(!Preferences::load(&fixture.0).hide_during_capture);
}

#[test]
fn capture_cancellation_restores_visible_pet_without_replaying_expired_event() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    a.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    a.action(Action::ToggleFullscreen);
    let event =
        Event::parse(br#"{"source":"build","state":"done","detail":"Passed","ttl_seconds":1}"#)
            .unwrap();
    a.receive(event, a.time());
    a.tick().unwrap();
    assert!(visible(a.label.as_ref().unwrap()));
    a.capture.observe(a.time(), false, true);
    a.tick().unwrap();
    assert!(!visible(&a.pet));
    a.clock -= Duration::from_secs(2);
    a.capture.observe(a.time(), false, false);
    a.clock -= Duration::from_millis(350);
    a.tick().unwrap();
    assert!(visible(&a.pet) && a.current.is_none());
    assert!(!visible(a.label.as_ref().unwrap()));
    a.quit();
}

#[test]
fn battery_power_message_and_toggle_restore_the_normal_timer() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    a.options.primary.dodge = false;
    a.unplugged = true;
    a.tick().unwrap();
    assert_eq!(a.interval, 60);
    a.action(Action::ToggleBatterySaver);
    a.tick().unwrap();
    assert_eq!(a.interval, 25);
    a.action(Action::ToggleBatterySaver);
    a.tick().unwrap();
    assert_eq!(a.interval, 60);
    // The test power source always reports AC. Send only to our test overlay.
    unsafe {
        SendMessageW(
            a.pet.window.0,
            WM_POWERBROADCAST,
            PBT_APMPOWERSTATUSCHANGE as usize,
            0,
        );
    }
    while let Some(n) = native::notice() {
        a.dispatch(n).unwrap();
    }
    a.tick().unwrap();
    assert!(!a.unplugged);
    assert_eq!(a.interval, 25);
    a.action(Action::ToggleBatterySaver);
    a.quit();
    assert!(!Preferences::load(&fixture.0).battery_saver);
}

#[test]
fn bubble_style_persists_and_obeys_drag_timer_and_expiry() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    a.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    a.action(Action::Theme("Light"));
    a.command(Command::Labels, POINT::default());
    a.quit();
    drop(a);
    let mut a = fixture.app();
    assert!(!a.options.show_activity && a.options.speech_bubbles);
    a.signal("codex", "working");
    a.tick().unwrap();
    assert!(a.caption.is_none());
    a.action(Action::ToggleLabels);
    a.tick().unwrap();
    let light = a.caption.as_ref().unwrap().pixels.clone();
    assert_eq!(hit(a.label.as_ref().unwrap()), HTTRANSPARENT as isize);
    let at = a.position.point();
    a.grab(at);
    a.draw_pet(a.time(), 0.01, Some(at), true).unwrap();
    assert!(!visible(a.label.as_ref().unwrap()));
    a.release(None);
    a.action(Action::Theme("Dark"));
    a.tick().unwrap();
    assert_ne!(light.as_ref(), a.caption.as_ref().unwrap().pixels.as_ref());
    a.clock -= Duration::from_secs(6);
    a.tick().unwrap();
    assert!(a.current.is_some() && !visible(a.label.as_ref().unwrap()));
    a.signal("codex", "waiting");
    a.tick().unwrap();
    a.clock -= Duration::from_secs(7);
    a.tick().unwrap();
    assert!(visible(a.label.as_ref().unwrap()));
    a.signal("codex", "idle");
    a.tick().unwrap();
    assert!(a.current.is_none() && !visible(a.label.as_ref().unwrap()));
    a.quit();
}

#[test]
fn repeat_prompt_native_bubble() {
    check_repeat_prompt(true, |a| a.signal("codex", "working"));
}

#[test]
fn repeat_prompt_http_label() {
    check_repeat_prompt(false, |a| {
        let event = Event::parse(
            br#"{"source":"codex","session":"test","state":"working","detail":"New prompt","ttl_seconds":30}"#,
        )
        .unwrap();
        a.receive(event, a.time());
    });
}

fn check_repeat_prompt(bubbles: bool, send: impl Fn(&mut App)) {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    a.action(Action::SetActivityStyle {
        labels: true,
        bubbles,
    });
    send(&mut a);
    a.tick().unwrap();
    assert!(visible(a.label.as_ref().unwrap()));
    let first = a.current.clone().unwrap();
    a.clock -= Duration::from_millis(100);
    send(&mut a);
    a.tick().unwrap();
    let duplicate = a.current.as_ref().unwrap();
    assert_eq!(duplicate.order, first.order);
    assert_eq!(duplicate.label_until, first.label_until);
    assert!(duplicate.until > first.until);

    a.clock -= Duration::from_secs(6);
    a.tick().unwrap();
    assert!(a.current.is_some() && !visible(a.label.as_ref().unwrap()));
    send(&mut a);
    a.tick().unwrap();
    assert!(visible(a.label.as_ref().unwrap()), "repeat remained hidden");
    assert!(a.current.as_ref().unwrap().until >= first.until + 6000);
    a.quit();
}

#[test]
fn bubbles_use_all_native_agent_ids_and_custom_http_sources() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    a.action(Action::Theme("Dark"));
    a.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    for (index, source) in AGENTS.iter().enumerate() {
        // Match --signal without contacting another Sidestep instance.
        for state in ["working", "waiting", "failed", "done", "idle"] {
            let id = activity::SIGNALS.iter().position(|&s| s == state).unwrap();
            unsafe {
                SendMessageW(a.receiver.0, native::SIGNAL, index + 1, (id + 1) as isize);
            }
            while let Some(n) = native::notice() {
                a.dispatch(n).unwrap();
            }
            a.tick().unwrap();
            if state == "idle" {
                assert!(!visible(a.label.as_ref().unwrap()));
            } else {
                let current = a.current.as_ref().unwrap();
                assert_eq!(current.event.source, *source);
                assert_eq!(current.event.state, activity::state(state).unwrap());
                assert!(a.caption.is_some() && visible(a.label.as_ref().unwrap()));
            }
        }
    }
    let custom =
        Event::parse(br#"{"source":"my-tool","state":"thinking","detail":"Reading the project"}"#)
            .unwrap();
    a.receive(custom, a.time());
    a.tick().unwrap();
    assert_eq!(a.current.as_ref().unwrap().label, "My-tool  ·  Thinking");
    assert!(visible(a.label.as_ref().unwrap()));
    a.quit();
}

#[test]
fn petdex_confirmation_cancel_and_worker_failure_keep_the_previous_pet() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    let link = petdex::Link::parse("https://petdex.dev/pets/cloud-cat?share=ignored").unwrap();
    a.paste_pet(Ok(link), |_, _, prompt| {
        assert!(prompt.contains("cloud-cat") && !prompt.contains("ignored"));
        false
    });
    a = a.run_dialogs();
    assert!(a.pet_download.is_none());
    a.download_pet(|| Err("Petdex offline"));
    a.paste_pet(Err("no text"), |_, _, _| panic!("already downloading"));
    assert!(a.failure.as_deref().unwrap().contains("in progress"));
    dispatch_worker(&mut a, native::PETDEX);
    assert_eq!(a.failure.as_deref(), Some("Petdex offline"));
    assert!(a.pet_download.is_none());
    assert_eq!(a.options.primary.pet, "pip");
    assert_eq!(a.library.pets.len(), 1);
    a.quit();
}

#[test]
fn update_requires_confirmation_and_saved_preferences() {
    use std::os::windows::fs::OpenOptionsExt;
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    let (updater, begin) = Updater::simulated_offer(&fixture.0);
    app.updates = updater;
    app.offer_update(
        |_, _, message| {
            assert!(message.contains(&crate::update::next_version()));
            assert!(message.contains("portable EXE"));
            false
        },
        |_, _| panic!("download after cancellation"),
    );
    app = app.run_dialogs();
    assert!(!app.installing && !app.updates.busy());
    app.offer_update(|_, _, _| true, begin);
    app = app.run_dialogs();
    assert!(app.installing && app.updates.busy());
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(fixture.0.join("preferences.json"))
        .unwrap();
    app.action(Action::ToggleFullscreen);
    app.finish_update();
    assert_eq!(
        app.updates.status(),
        "Could not save settings. Update postponed."
    );
    assert!(!app.exiting && !app.installing && app.save.due.is_some());
    drop(lock);
    app.quit();
    assert!(!Preferences::load(&fixture.0).auto_hide);
}

#[test]
fn tray_recheck_cannot_replace_a_pending_install_result() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.installing = true;
    app.updates.install_failed("checksum mismatch");
    app.command(Command::Check, POINT::default());
    assert_eq!(app.updates.status(), "checksum mismatch");
    app.finish_update();
    assert!(!app.installing && !app.exiting);
    assert_eq!(app.dialogs.len(), 1);
    app.quit();
}

#[test]
fn hotkey_messages_persist_and_summon_without_changing_home() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    assert!(!a.hotkeys.bound(0) && !a.hotkeys.bound(1));
    a.action(Action::SetHotkey(0, "Ctrl+Alt+H".into()));
    a.action(Action::SetHotkey(1, "Ctrl+Shift+F8".into()));
    a.action(Action::SetHotkey(1, "Ctrl+Alt+H".into()));
    assert!(a.failure.as_deref().unwrap().contains("other action"));
    assert_eq!(a.options.summon_hotkey, "Ctrl+Shift+F8");
    a.quit();
    drop(a);
    let mut a = fixture.app();
    let toggle = a.hotkeys.message(0);
    let summon = a.hotkeys.message(1);
    let send = |a: &mut App, (w, l)| {
        unsafe {
            SendMessageW(a.receiver.0, WM_HOTKEY, w, l);
        }
        while let Some(n) = native::notice() {
            a.dispatch(n).unwrap();
        }
    };
    let home = a.position.point();
    send(&mut a, toggle);
    a.tick().unwrap();
    assert!(!a.visible && !visible(&a.pet));
    send(&mut a, summon);
    a.tick().unwrap();
    assert!(a.visible && visible(&a.pet));
    assert_eq!(a.position.point().x, home.x);
    a.draw_pet(a.pause_until + 100, 0.05, Some(home), false)
        .unwrap();
    assert_ne!(a.position.point().x, home.x);
    send(&mut a, summon);
    a.tick_with(|| true).unwrap();
    assert!(a.visible && !visible(&a.pet));
    assert_eq!(a.position.point().x, home.x);
    a.action(Action::SetHotkey(0, String::new()));
    send(&mut a, toggle);
    assert!(a.visible && !a.hotkeys.bound(0));
    a.quit();
    let saved = Preferences::load(&fixture.0);
    assert_eq!(saved.summon_hotkey, "Ctrl+Shift+F8");
    assert!(saved.toggle_hotkey.is_empty());
}

#[test]
fn startup_choice_follows_this_copy_across_restart() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let link = fixture.0.join("Test Startup/Sidestep.lnk");
    {
        let mut app = fixture.app();
        app.read_startup();
        assert!(!app.run_at_startup && !link.exists());
        app.action(Action::ToggleStartup);
        assert!(app.run_at_startup && link.exists());
        app.quit();
    }
    let mut restarted = fixture.app();
    restarted.read_startup();
    assert!(restarted.run_at_startup);
    restarted.action(Action::ToggleStartup);
    assert!(!restarted.run_at_startup && !link.exists());
    fs::write(&link, b"another app").unwrap();
    restarted.action(Action::ToggleStartup);
    assert!(!restarted.run_at_startup);
    assert!(restarted
        .failure
        .as_ref()
        .unwrap()
        .contains("shell:startup"));
    assert_eq!(fs::read(&link).unwrap(), b"another app");
    restarted.quit();
}

#[test]
fn drag_dodge_and_tray_commands() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    let center = a.position.point();
    a.draw_pet(50, 0.02, None, false).unwrap();
    assert!(visible(&a.pet));
    assert_eq!(hit(&a.pet), HTTRANSPARENT as isize);
    let grab = POINT {
        x: center.x + 9,
        y: center.y - 3,
    };
    a.draw_pet(70, 0.02, Some(grab), true).unwrap();
    assert_eq!(hit(&a.pet), HTCLIENT as isize);
    a.dispatch(Notice::Grab(grab)).unwrap();
    let area = &a.position.area;
    let target = POINT {
        x: area.left + (area.right - area.left) / 2,
        y: area.top + (area.bottom - area.top) / 3,
    };
    let mouse = POINT {
        x: target.x + 9,
        y: target.y - 3,
    };
    a.draw_pet(90, 0.02, Some(mouse), true).unwrap();
    let mut rect = windows_sys::Win32::Foundation::RECT::default();
    assert_ne!(unsafe { GetWindowRect(a.pet.window.0, &mut rect) }, 0);
    let side = a.position.side;
    assert_eq!(
        (rect.left + side / 2, rect.top + side / 2),
        (target.x, target.y)
    );
    a.dispatch(Notice::Drop(Some(mouse))).unwrap();
    a.draw_pet(110, 0.02, Some(mouse), false).unwrap();
    assert_eq!(hit(&a.pet), HTTRANSPARENT as isize);
    assert_eq!(a.options.primary.dock, 3);
    assert!(a.drag.is_none());
    let home = a.position.point();
    assert_eq!((home.x, home.y), (target.x, target.y));
    let now = a.pause_until + 10;
    a.draw_pet(now, 0.05, Some(home), false).unwrap();
    assert_ne!(a.position.point().x, home.x);
    a.command(Command::Dodge, home);
    assert!(!a.options.primary.dodge);
    a.draw_pet(now + 50, 0.05, Some(home), false).unwrap();
    assert_eq!(a.position.point().x, home.x);
    a.command(Command::Visibility, home);
    assert!(!a.visible && !visible(&a.pet));
    a.command(Command::Labels, home);
    a.command(Command::Auto, home);
    assert!(!a.options.show_activity && !a.options.auto_update);
    a.command(Command::Check, home);
    assert_eq!(a.updates.status(), "Set UpdateUrl in preferences.json.");
    a.command(Command::Quit, home);
    assert!(a.exiting);
    drop(a);
    let mut a = fixture.app();
    assert!(!a.options.show_activity && !a.options.auto_update && !a.options.primary.dodge);
    assert_eq!(a.options.primary.dock, 3);
    assert_eq!(
        (a.position.point().x, a.position.point().y),
        (target.x, target.y)
    );
    a.command(Command::Visibility, home);
    a.tick().unwrap();
    assert_eq!(a.interval, 0);
    a.command(Command::Bring, home);
    a.tick().unwrap();
    assert_eq!(a.options.primary.dock, 2);
    assert!(a.visible && visible(&a.pet));
    a.command(Command::Quit, home);
}

#[test]
fn listener_channel_and_rebind() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    a.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    a.action(Action::SetPort(port));
    a.action(Action::ToggleApi);
    assert!(a.options.local_api && a.feed.is_some());
    let busy = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    a.action(Action::SetPort(busy.local_addr().unwrap().port()));
    assert_eq!(a.options.local_api_port, port);
    assert!(a.failure.as_ref().unwrap().contains("Still listening"));
    a.dispatch(Notice::Signal("codex", "working")).unwrap();
    let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let body = r#"{"source":"local","state":"needs_approval","detail":"Confirm","ttl_seconds":9}"#;
    write!(client,"POST /state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
    let mut response = String::new();
    client.read_to_string(&mut response).unwrap();
    assert!(response.ends_with(r#"{"ok":true}"#));
    dispatch_worker(&mut a, native::FEED);
    a.tick().unwrap();
    assert_eq!(a.current.as_ref().unwrap().event.state.id, "needs_approval");
    assert_eq!(a.current.as_ref().unwrap().event.detail, "Confirm");
    assert!(a.caption.as_ref().unwrap().height as f64 > 60. * a.position.area.scale);
    assert!(visible(a.label.as_ref().unwrap()));
    a.action(Action::ToggleApi);
    assert!(!a.options.local_api && a.feed.is_none());
    assert_eq!(a.current.as_ref().unwrap().event.source, "codex");
    a.dispatch(Notice::Signal("codex", "idle")).unwrap();
    a.tick().unwrap();
    assert!(a.current.is_none() && !visible(a.label.as_ref().unwrap()));
    a.quit();
}

#[test]
fn live_update() {
    // scripts/verify.ps1 starts the mock release server on a free port.
    let Ok(url) = env::var("SIDESTEP_TEST_UPDATE_URL") else {
        return;
    };
    assert!(url.starts_with("http://127.0.0.1:") && url.ends_with("/manifest.json"));
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut prefs = Preferences::default();
    prefs.update_url = url;
    prefs.save(&fixture.0).unwrap();
    let mut a = fixture.app();
    assert!(a.updates.busy() && a.options.last_update_check_utc > 0);
    dispatch_worker(&mut a, native::UPDATE);
    assert_eq!(
        a.updates.title(),
        format!("Update to {}", crate::update::next_version())
    );
    assert_eq!(a.updates.action(), Some("Download portable EXE"));
    a.command(Command::Download, POINT::default());
    dispatch_worker(&mut a, native::UPDATE);
    assert_eq!(a.updates.action(), Some("Show downloaded EXE"));
    a.quit();
    drop(a);
    let mut a = fixture.app();
    dispatch_worker(&mut a, native::UPDATE);
    assert_eq!(a.updates.action(), Some("Show downloaded EXE"));
    a.command(Command::Auto, POINT::default());
    a.quit();
    drop(a);
    let mut a = fixture.app();
    assert!(!a.options.auto_update && !a.updates.busy());
    assert!(a.updates.action().is_none());
    a.command(Command::Check, POINT::default());
    dispatch_worker(&mut a, native::UPDATE);
    assert_eq!(a.updates.action(), Some("Show downloaded EXE"));
    a.quit();
    println!("Rust host startup, download, cached restart, opt-out and manual recheck passed.");
}

#[test]
fn pet_menu_survives_held_alt_and_accepts_selection() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_MENU, VK_RETURN};
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    let h = app.receiver.0;
    let at = app.position.point();
    app.dispatch(Notice::PetMenu(at)).unwrap();
    // Post only to this thread's test window. No physical input or global
    // keyboard state changes. Bound the native menu loop if selection fails.
    unsafe extern "system" fn end(hwnd: HWND, _: u32, id: usize, _: u32) {
        KillTimer(hwnd, id);
        EndMenu();
    }
    unsafe {
        assert_ne!(SetTimer(h, 43, 1200, Some(end)), 0);
        for _ in 0..2 {
            assert_ne!(
                PostMessageW(h, WM_SYSKEYDOWN, VK_MENU as usize, 0x60380001),
                0
            );
        }
        assert_ne!(
            PostMessageW(h, WM_SYSKEYUP, VK_MENU as usize, 0xc0380001),
            0
        );
        assert_ne!(PostMessageW(h, WM_KEYDOWN, VK_DOWN as usize, 1), 0);
        assert_ne!(PostMessageW(h, WM_KEYDOWN, VK_RETURN as usize, 1), 0);
    }
    app = app.run_dialogs();
    unsafe {
        KillTimer(h, 43);
    }
    assert!(
        app.panel.as_ref().is_some_and(Dashboard::is_open),
        "Alt repeat dismissed the pet menu before Open Sidestep could be selected"
    );
    app.quit();
}

#[test]
fn tray_menu_keeps_activity_and_animation_live() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    let h = app.receiver.0;
    // No global input. EndMenu can only dismiss a menu on this test's thread.
    unsafe extern "system" fn end(hwnd: HWND, _: u32, id: usize, _: u32) {
        KillTimer(hwnd, id);
        EndMenu();
    }
    let at = app.position.point();
    let previous = app.last;
    app.dispatch(Notice::Tray(at)).unwrap();
    unsafe {
        assert_ne!(PostMessageW(h, native::SIGNAL, 1, 1), 0);
        assert_ne!(SetTimer(h, 42, 1100, Some(end)), 0);
    }
    app = app.run_dialogs();
    unsafe {
        KillTimer(h, 42);
    }
    assert!(
        app.last >= previous + 350,
        "Nested Win32 menu pump did not run"
    );
    assert_eq!(app.current.as_ref().unwrap().event.state.id, "working");
    assert!(visible(app.label.as_ref().unwrap()));
    app.quit();
}
