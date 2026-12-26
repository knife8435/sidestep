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
    assert_eq!(a.updates.action(), Some("Download portable ZIP"));
    a.command(Command::Download, POINT::default());
    dispatch_worker(&mut a, native::UPDATE);
    assert_eq!(a.updates.action(), Some("Show downloaded ZIP"));
    a.quit();
    drop(a);
    let mut a = fixture.app();
    dispatch_worker(&mut a, native::UPDATE);
    assert_eq!(a.updates.action(), Some("Show downloaded ZIP"));
    a.command(Command::Auto, POINT::default());
    a.quit();
    drop(a);
    let mut a = fixture.app();
    assert!(!a.options.auto_update && !a.updates.busy());
    assert!(a.updates.action().is_none());
    a.command(Command::Check, POINT::default());
    dispatch_worker(&mut a, native::UPDATE);
    assert_eq!(a.updates.action(), Some("Show downloaded ZIP"));
    a.quit();
    println!("Rust host startup, download, cached restart, opt-out and manual recheck passed.");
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
        assert_ne!(PostMessageW(h, WM_APP + 721, 1, 1), 0);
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
