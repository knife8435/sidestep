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
fn isolated_receiver_cannot_take_signals_from_the_running_app() {
    let receiver = Window::receiver().unwrap();
    let mut buf = [0u16; 128];
    let n = unsafe { GetWindowTextW(receiver.0, buf.as_mut_ptr(), buf.len() as i32) };
    assert!(n > 0);
    assert_ne!(
        String::from_utf16_lossy(&buf[..n as usize]),
        "Sidestep.Rust.Desktop.v1"
    );
}

#[test]
fn only_native_dispatch_marks_a_client_even_if_reactions_are_disabled() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.options.reactions = false;
    app.dispatch(Notice::Signal("claude", "working")).unwrap();
    assert!(app.board.latest(0).is_none());
    assert_eq!(app.receipts.flags(), [false, true, false]);
    app.options.reactions = true;
    app.signal("preview", "working");
    app.receive(
        Event::parse(br#"{"source":"codex","state":"working"}"#).unwrap(),
        0,
    );
    app.dispatch(Notice::Signal("codex", "bogus")).unwrap();
    assert_eq!(app.receipts.flags(), [false, true, false]);
    app.dispatch(Notice::Signal("codex", "thinking")).unwrap();
    app.dispatch(Notice::Signal("antigravity", "idle")).unwrap();
    assert_eq!(app.receipts.flags(), [true; 3]);
    app.connection_changed(1, true);
    app.connection_changed(0, false);
    assert_eq!(app.receipts.flags(), [false, false, true]);
    app.quit();
    drop(app);
    let mut restarted = fixture.app();
    assert_eq!(restarted.receipts.flags(), [false; 3]);
    restarted.quit();
}

#[test]
fn harness_settings_use_only_the_fixture_profile() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    for agent in ["codex", "claude", "antigravity"] {
        assert!(app.hook_path(agent).unwrap().starts_with(&fixture.0));
    }
    app.action(Action::ReadLinks);
    assert_eq!(app.links, [false; 3]);
    assert!(!app.codex_details);
    app.quit();
}

#[test]
fn fullscreen_suspends_both_layers_and_preserves_manual_hide() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut a = fixture.app();
    // Opening Settings can take longer than the foreground probe interval.
    // Keep the app clock fixed while checking the probe throttle.
    a.clock = Instant::now() + Duration::from_secs(30);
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
fn settings_show_only_rule_names_and_remove_the_matching_saved_path() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    let keep = r"C:\private\Tools\Other.exe";
    app.options.app_hide_rules = vec![keep.into(), "D:/private/Editor.EXE".into()];
    let view = app.view();
    assert_eq!(view.app_hide_rules, ["Other.exe", "Editor.EXE"]);
    app.action(Action::RemoveAppRule(view.app_hide_rules[1].clone()));
    assert_eq!(app.options.app_hide_rules, [keep]);
    app.quit();
    assert_eq!(Preferences::load(&fixture.0).app_hide_rules, [keep]);
}

#[test]
fn state_only_settings_keep_no_custom_caption_or_session_in_either_copy() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.options.state_only_captions = true;
    app.receive(
        Event::parse(
            br#"{"source":"sentinel","session":"sentinel","detail":"sentinel","state":"editing"}"#,
        )
        .unwrap(),
        0,
    );
    app.activity(0);
    let view = app.view();
    for item in [view.activity.unwrap(), view.bubble_activity.unwrap()] {
        assert!(!format!("{item:?}").contains("sentinel"));
        assert_eq!(item.caption(true).body, "Editing files…");
    }
    app.action(Action::ToggleStateOnly);
    let restored = app.view().bubble_activity.unwrap();
    assert_eq!(restored.caption(false).body, "sentinel");
    assert!(restored.event.session.is_empty());
    assert_eq!(restored.label_until, 5500);
    app.quit();
}

#[test]
fn desktop_bubble_matches_preview_when_the_current_frame_is_transparent() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.contrast = None;
    let transparent = Frame::new(1, 1, vec![0; 4]);
    let idle = app.view().theme_sample;
    assert!(idle.is_some());
    assert_eq!(app.bubble_color(&transparent), idle);
    app.quit();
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
        Foreground {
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
    app.tick_with_snapshot(|_, _| Foreground::default())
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
fn rule_pause_retains_the_list_and_rechecks_focus_on_resume() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.options.auto_hide = false;
    app.options.app_hide_rules = vec!["Editor".into()];
    let editor = |_, _| Foreground {
        fullscreen: false,
        executable: Some("editor.exe".into()),
    };
    // The fixture already sampled the foreground before the rule was added.
    app.next_fullscreen = 0;
    app.tick_with_snapshot(editor).unwrap();
    assert_eq!(app.visibility(), Visibility::AppRule);
    app.action(Action::ToggleAppRules);
    app.tick_with_snapshot(|_, _| panic!("Paused rules should not inspect processes"))
        .unwrap();
    assert_eq!(app.visibility(), Visibility::Idle);
    assert!(visible(&app.pet));
    app.action(Action::ToggleAppRules);
    app.tick_with_snapshot(editor).unwrap();
    assert_eq!(app.visibility(), Visibility::AppRule);
    app.action(Action::ToggleFullscreen);
    app.action(Action::ToggleAppRules);
    app.tick_with_snapshot(|fullscreen, rules| {
        assert!(fullscreen && !rules);
        Foreground {
            fullscreen: true,
            executable: None,
        }
    })
    .unwrap();
    assert_eq!(app.visibility(), Visibility::Fullscreen);
    app.action(Action::Toggle);
    app.tick_with_snapshot(|_, _| panic!("Manual hide should skip probes"))
        .unwrap();
    assert_eq!(app.visibility(), Visibility::ManualHide);
    app.quit();
    let saved = Preferences::load(&fixture.0);
    assert!(!saved.app_rules_enabled);
    assert_eq!(saved.app_hide_rules, ["Editor"]);
}

#[test]
fn hidden_timer_caps_a_saturated_activity_deadline() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.action(Action::Toggle);
    app.flush();
    app.receive(Event::signal("codex", "running").unwrap(), u64::MAX - 1);
    app.tick().unwrap();
    assert_eq!(app.current.as_ref().unwrap().until, u64::MAX);
    assert_eq!(app.interval, 300_000);
    app.quit();
}

#[test]
fn steady_bubbles_reuse_one_render_and_invalidate_when_returning_to_frame_colors() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    app.action(Action::ToggleStateOnly);
    app.action(Action::ToggleSteadyColors);
    app.receive(Event::signal("codex", "working").unwrap(), 0);
    app.activity(1);
    let at = app.position.point();
    let red = Frame::new(1, 1, vec![0, 0, 255, 255]);
    let blue = Frame::new(1, 1, vec![255, 0, 0, 255]);
    let mut previous = None;
    let mut renders = 0;
    for (now, frame) in [&red, &blue, &red, &blue].into_iter().enumerate() {
        let color = app.bubble_color(frame);
        assert_eq!(color, app.book.idle().sprite_color());
        app.draw_caption(at, now as u64, color);
        let pixels = &app.caption.as_ref().unwrap().pixels;
        if previous
            .as_ref()
            .is_none_or(|prior| !std::sync::Arc::ptr_eq(prior, pixels))
        {
            renders += 1;
        }
        previous = Some(pixels.clone());
    }
    assert_eq!(renders, 1);
    app.action(Action::ToggleLabels);
    app.action(Action::ToggleSteadyColors);
    assert!(app.options.steady_bubble_colors);
    app.action(Action::ToggleLabels);
    app.action(Action::ToggleSteadyColors);
    assert!(app.caption.is_none());
    app.draw_caption(at, 5, app.bubble_color(&red));
    let red_pixels = app.caption.as_ref().unwrap().pixels.clone();
    app.draw_caption(at, 6, app.bubble_color(&blue));
    assert_ne!(red_pixels, app.caption.as_ref().unwrap().pixels);
    app.contrast = Some(ContrastColors::fallback(false));
    assert!(app.bubble_color(&red).is_none());
    app.quit();
}

#[test]
fn clear_on_hover_hides_only_desktop_layers_and_restores_without_stale_captions() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.action(Action::ToggleClearOnHover);
    app.options.primary.dodge = false;
    let home = app.position.point();
    app.receive(Event::signal("codex", "working").unwrap(), 0);
    app.activity(1);
    app.draw_pet(1, 0.01, None, false).unwrap();
    assert!(visible(&app.pet) && visible(app.label.as_ref().unwrap()));
    app.update_tray_status(1, false);
    let order = app.tray_order;
    app.draw_pet(2, 0.01, Some(home), false).unwrap();
    assert!(!visible(&app.pet) && !visible(app.label.as_ref().unwrap()));
    assert!(app.visible && app.visibility().draws());
    assert_eq!(app.tray_order, order);
    app.draw_pet(3, 0.01, Some(home), true).unwrap();
    assert!(visible(&app.pet));
    app.grab(home);
    app.draw_pet(4, 0.01, Some(home), false).unwrap();
    assert!(visible(&app.pet));
    app.release(None);
    app.reduced_motion = true;
    app.options.primary.dodge = true;
    app.draw_pet(5, 0.01, Some(home), false).unwrap();
    assert!(!visible(&app.pet));
    app.activity(5500);
    app.draw_pet(5500, 0.01, None, false).unwrap();
    assert!(visible(&app.pet) && !visible(app.label.as_ref().unwrap()));
    app.draw_pet(5501, 0.01, Some(home), false).unwrap();
    assert!(!visible(&app.pet));
    app.next_fullscreen = 0;
    app.tick_with(|| true).unwrap();
    assert_eq!(app.visibility(), Visibility::Fullscreen);
    app.toggle();
    app.tick_with(|| false).unwrap();
    assert_eq!(app.visibility(), Visibility::ManualHide);
    assert!(!visible(&app.pet));
    app.quit();
}

#[test]
fn moving_home_ignores_dodge_and_round_trips_on_the_selected_monitor_while_hidden() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.toggle();
    app.reduced_motion = true;
    let mut area = Monitor {
        name: "fixture".into(),
        left: -1600,
        top: -1000,
        right: -1599,
        bottom: -999,
        scale: 1.25,
    };
    app.position = Placement::new(area.clone(), &app.options.primary);
    let dock = app.options.primary.dock;
    app.action(Action::MoveHome(8, 0));
    assert_eq!(app.options.primary.dock, dock);
    area.right = -300;
    area.bottom = -100;
    app.position = Placement::new(area.clone(), &app.options.primary);
    let home = app.position.point();
    app.position.motion.x -= 100.;
    app.action(Action::MoveHome(-8, 0));
    app.action(Action::MoveHome(0, -1));
    assert!(!app.visible);
    assert!(app.pause_until >= 700);
    assert_eq!(app.options.primary.dock, 3);
    assert_eq!(app.options.primary.screen, "fixture");
    app.quit();
    let profile = Preferences::load(&fixture.0).primary;
    let restored = Placement::new(area, &profile).point();
    assert_eq!((restored.x, restored.y), (home.x - 10, home.y - 1));
}

#[test]
fn state_only_switch_invalidates_live_pixels_without_restarting_the_clock() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.clock = Instant::now() + Duration::from_secs(30);
    app.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    app.receive(
        Event::parse(br#"{"source":"sentinel","state":"working","detail":"sentinel"}"#).unwrap(),
        0,
    );
    app.activity(1);
    let at = app.position.point();
    app.draw_caption(at, 1, None);
    let old = app.caption.as_ref().unwrap().height;
    let order = app.current.as_ref().unwrap().order;
    app.action(Action::ToggleStateOnly);
    assert!(app.caption.is_none());
    assert_eq!(app.tray_order, Some(order));
    app.draw_caption(at, 5499, None);
    assert!(app.caption.as_ref().unwrap().height < old);
    assert!(app.bubble_at(5500).is_none());
    assert_eq!(app.current.as_ref().unwrap().order, order);
    app.action(Action::ToggleLabels);
    app.action(Action::ToggleStateOnly);
    assert!(app.options.state_only_captions);
    app.quit();
}

#[test]
fn switching_to_labels_while_working_restores_short_preview_deadline() {
    use sidestep_core::config::BubbleDuration;
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    app.action(Action::SetBubbleDuration(BubbleDuration::AlwaysVisible));
    app.receive(Event::signal("codex", "running").unwrap(), 0);
    app.activity(1);
    assert_eq!(app.bubble_expiry, None);
    app.action(Action::SetActivityStyle {
        labels: true,
        bubbles: false,
    });
    assert_eq!(app.bubble_expiry, Some(5500));
    assert!(app.bubble_at(5499).is_some());
    app.activity(5500);
    assert!(app.bubble_at(5500).is_none());
    assert_eq!(app.bubble_expiry, None);
    assert_eq!(app.current.as_ref().unwrap().event.state.id, "running");
    app.quit();
}

#[test]
fn work_timeout_applies_to_progress_and_preserves_short_done() {
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.action(Action::SetActivityStyle {
        labels: true,
        bubbles: true,
    });
    app.action(Action::SetBubbleDuration(
        sidestep_core::config::BubbleDuration::WhileActive,
    ));
    app.action(Action::CycleWorkTimeout);
    app.receive(Event::signal("codex", "running").unwrap(), 0);
    app.activity(300_001);
    assert_eq!(app.bubble_at(300_001).unwrap().event.state.id, "running");
    app.receive(Event::signal("codex", "thinking").unwrap(), 899_999);
    app.activity(900_000);
    assert_eq!(app.bubble_at(900_000).unwrap().until, 1_799_999);
    app.receive(Event::signal("codex", "done").unwrap(), 900_001);
    app.activity(900_002);
    assert!(app.bubble_at(904_000).is_some());
    assert!(app.bubble_at(904_001).is_none());
    app.quit();
    assert_eq!(Preferences::load(&fixture.0).work_timeout_minutes, 15);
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
    for theme in ["Custom", "Follow Sprite"] {
        app.options.theme = theme.into();
        app.apply_accessibility();
        assert!(app.contrast.is_some(), "{theme}");
    }
    app.system_accessibility.high_contrast = false;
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
    a.backend.capture.observe(a.time(), true, false);
    a.tick_with(|| panic!("selector takes precedence")).unwrap();
    assert!(a.capturing && a.visible && a.drag.is_none());
    assert!(!visible(&a.pet) && !visible(a.label.as_ref().unwrap()));
    assert!(a.interval <= 100);
    a.backend.capture.observe(a.time(), false, true);
    a.clock -= Duration::from_secs(2);
    a.tick().unwrap();
    assert!(!visible(&a.pet));
    a.backend.capture.observe(a.time(), false, false);
    a.clock -= Duration::from_millis(350);
    a.tick_with(|| true).unwrap();
    assert!(!a.capturing && a.fullscreen && !visible(&a.pet));
    a.next_fullscreen = 0;
    a.tick_with(|| false).unwrap();
    assert!(visible(&a.pet) && visible(a.label.as_ref().unwrap()));
    assert_eq!(a.position.point().x, home.x);
    a.backend.capture.observe(a.time(), false, true);
    a.tick().unwrap();
    a.action(Action::Toggle);
    a.tick().unwrap();
    assert!(!a.visible && !visible(&a.pet));
    a.action(Action::Toggle);
    a.backend.capture.observe(a.time(), true, false);
    a.tick().unwrap();
    assert!(!visible(&a.pet));
    a.action(Action::ToggleCapture);
    a.tick().unwrap();
    assert!(visible(&a.pet) && visible(a.label.as_ref().unwrap()));
    a.quit();
    assert!(!Preferences::load(&fixture.0).hide_during_capture);
}

#[test]
fn mute_and_manual_hide_clear_the_tray_before_the_next_timer() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.clock = Instant::now() + Duration::from_secs(30);
    app.signal("codex", "running");
    app.tick_with(|| false).unwrap();
    assert!(app.tray_order.is_some());
    for mute in [
        Action::ToggleLabels,
        Action::SetActivityStyle {
            labels: false,
            bubbles: false,
        },
        Action::Toggle,
    ] {
        app.action(mute);
        assert!(app.tray_order.is_none());
        assert!(app.view().bubble_activity.is_none());
        if app.visible {
            app.action(Action::ToggleLabels);
            app.tick_with(|| false).unwrap();
            assert!(app.tray_order.is_some());
        }
    }
    app.quit();
}

#[test]
fn rapid_show_waits_for_visibility_before_restoring_captions() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.clock = Instant::now() + Duration::from_secs(30);
    app.options.app_hide_rules = vec!["Editor".into()];
    app.signal("codex", "running");
    app.tick_with(|| false).unwrap();
    for n in 0..64 {
        app.toggle();
        app.tick_with(|| panic!("manual hide")).unwrap();
        assert_eq!(app.visibility(), Visibility::ManualHide);
        app.toggle();
        assert!(app.view().bubble_activity.is_none());
        let full = n & 1 != 0;
        let rule = n & 2 != 0;
        app.tick_with_snapshot(|_, _| Foreground {
            fullscreen: full,
            executable: rule.then(|| "EDITOR.exe".into()),
        })
        .unwrap();
        assert_eq!(
            app.visibility(),
            resolve_visibility(true, false, full, rule)
        );
        assert_eq!(app.view().bubble_activity.is_some(), !full && !rule);
        assert_eq!(app.tray_order.is_some(), !full && !rule);
    }
    app.quit();
}

#[test]
fn screenshot_grace_survives_a_quick_manual_hide_and_show() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    // Keep elapsed at zero through the toggles even on slow CI desktops.
    app.clock = Instant::now() + Duration::from_secs(30);
    app.signal("codex", "working");
    app.tick().unwrap();
    app.backend.capture.observe(app.time(), true, false);
    app.tick().unwrap();
    app.toggle();
    app.tick().unwrap();
    assert_eq!(app.visibility(), Visibility::ManualHide);
    app.toggle();
    assert!(app.view().bubble_activity.is_none());
    app.tick().unwrap();
    assert_eq!(app.visibility(), Visibility::Screenshot);
    assert!(!visible(&app.pet) && !visible(app.label.as_ref().unwrap()));
    app.clock = Instant::now() - Duration::from_millis(1100);
    app.tick_with(|| true).unwrap();
    assert_eq!(app.visibility(), Visibility::Fullscreen);
    app.next_fullscreen = 0;
    app.tick_with(|| false).unwrap();
    assert!(visible(&app.pet) && visible(app.label.as_ref().unwrap()));
}

#[test]
fn cancelling_drag_after_display_change_resolves_home_again() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    app.anchor();
    let original = app.position.area.clone();
    let home = app.position.point();
    app.grab(home);
    // Simulate a stale work area and DPI from a disconnected monitor.
    app.position.area.left -= 100;
    app.position.area.scale += 0.25;
    app.dispatch(Notice::Display).unwrap();
    assert!(app.drag.is_some());
    app.dispatch(Notice::Drop(None)).unwrap();
    assert_eq!(app.position.area.left, original.left);
    assert_eq!(app.position.area.scale, original.scale);
    let restored = app.position.point();
    assert_eq!((restored.x, restored.y), (home.x, home.y));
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
    a.backend.capture.observe(a.time(), false, true);
    a.tick().unwrap();
    assert!(!visible(&a.pet));
    a.clock -= Duration::from_secs(2);
    a.backend.capture.observe(a.time(), false, false);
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
fn bubble_duration_modes_follow_codex_lifecycle_on_the_app_clock() {
    use sidestep_core::config::BubbleDuration::{self, *};

    let _ole = native::Apartment::start().unwrap();
    for mode in BubbleDuration::ALL {
        let fixture = Fixture::new();
        let mut a = fixture.app();
        a.action(Action::SetActivityStyle {
            labels: true,
            bubbles: true,
        });
        a.action(Action::SetBubbleDuration(mode));
        let draw_at = |app: &mut App, now| {
            app.activity(now);
            app.draw_pet(now, 0.001, None, false).unwrap();
        };
        let send_at = |app: &mut App, signal, now| {
            app.receive(Event::signal("codex", signal).unwrap(), now);
        };
        let bubble_visible = |app: &App| app.label.as_ref().is_some_and(visible);
        let idle_visible = mode == AlwaysVisible;

        draw_at(&mut a, 0);
        assert_eq!(bubble_visible(&a), idle_visible);
        send_at(&mut a, "working", 100);
        draw_at(&mut a, 100);
        let hwnd = a.label.as_ref().unwrap().window.0;
        let first = a.caption.as_ref().unwrap().pixels.clone();
        let expiry = a.current.as_ref().unwrap().until;
        draw_at(&mut a, 5600);
        assert_eq!(bubble_visible(&a), mode != Temporary);

        let refresh_at = expiry - 100;
        send_at(&mut a, "running", refresh_at);
        a.activity(refresh_at);
        assert_eq!(bubble_visible(&a), mode != Temporary);
        a.draw_pet(refresh_at, 0.001, None, false).unwrap();
        assert!(bubble_visible(&a));
        assert_eq!(a.label.as_ref().unwrap().window.0, hwnd);
        assert_ne!(a.caption.as_ref().unwrap().pixels, first);
        assert_eq!(
            a.bubble_at(refresh_at).unwrap().bubble_message(),
            "Running a command…"
        );
        let renewed = a.current.as_ref().unwrap().until;
        assert!(renewed > expiry);
        draw_at(&mut a, expiry);
        assert!(a.current.is_some() && bubble_visible(&a));
        draw_at(&mut a, renewed - 1);
        assert_eq!(bubble_visible(&a), mode != Temporary);
        draw_at(&mut a, renewed);
        assert!(a.current.is_none());
        assert_eq!(bubble_visible(&a), idle_visible);

        let end = renewed + 500;
        send_at(&mut a, "working", end - 100);
        draw_at(&mut a, end - 100);
        send_at(&mut a, "done", end);
        draw_at(&mut a, end + 3999);
        assert!(bubble_visible(&a));
        assert_eq!(a.bubble_at(end + 3999).unwrap().event.state.id, "done");
        draw_at(&mut a, end + 4000);
        assert!(a.current.is_none());
        assert_eq!(bubble_visible(&a), idle_visible);

        let interrupt = end + 6000;
        send_at(&mut a, "working", interrupt - 100);
        draw_at(&mut a, interrupt - 100);
        send_at(&mut a, "interrupted", interrupt);
        draw_at(&mut a, interrupt);
        assert_eq!(bubble_visible(&a), mode != WhileActive);
        send_at(&mut a, "idle", interrupt + 100);
        draw_at(&mut a, interrupt + 100);
        assert_eq!(bubble_visible(&a), idle_visible);
        a.action(Action::Toggle);
        assert!(!bubble_visible(&a));
        a.quit();
        assert_eq!(Preferences::load(&fixture.0).bubble_duration, mode);
    }
}

#[test]
fn done_bubble_expires_in_place_before_the_adapter_animation() {
    use sidestep_core::config::BubbleDuration::{self, AlwaysVisible};
    let _ole = native::Apartment::start().unwrap();
    for mode in BubbleDuration::ALL {
        let fixture = Fixture::new();
        let mut app = fixture.app();
        app.action(Action::SetActivityStyle {
            labels: true,
            bubbles: true,
        });
        app.action(Action::SetBubbleDuration(mode));
        let at = app.position.point();
        app.receive(
            Event::parse(br#"{"source":"codex","state":"done","ttl_seconds":5}"#).unwrap(),
            0,
        );
        app.activity(3999);
        app.draw_caption(at, 3999, None);
        let done = app.caption.as_ref().unwrap().pixels.clone();
        assert!(visible(app.label.as_ref().unwrap()));
        app.activity(4000);
        app.draw_caption(at, 4000, None);
        assert_eq!(app.current.as_ref().unwrap().event.state.id, "done");
        assert_eq!(visible(app.label.as_ref().unwrap()), mode == AlwaysVisible);
        if mode == AlwaysVisible {
            assert_eq!(app.bubble_at(4000).unwrap().event.state.id, "idle");
            assert_ne!(app.caption.as_ref().unwrap().pixels, done);
        }
        app.quit();
    }
}

#[test]
fn every_bubble_mode_obeys_visibility_rules_and_tray_mute() {
    use sidestep_core::config::BubbleDuration;
    let _ole = native::Apartment::start().unwrap();
    for mode in BubbleDuration::ALL {
        let fixture = Fixture::new();
        let mut app = fixture.app();
        app.action(Action::SetActivityStyle {
            labels: true,
            bubbles: true,
        });
        app.action(Action::SetBubbleDuration(mode));
        app.signal("codex", "thinking");
        app.tick().unwrap();
        let layers = |app: &App, expected| {
            assert_eq!(visible(&app.pet), expected, "{mode:?}");
            assert_eq!(visible(app.label.as_ref().unwrap()), expected, "{mode:?}");
            assert_eq!(app.tray_order.is_some(), expected, "{mode:?}");
        };
        layers(&app, true);
        let at = app.position.point();
        app.command(Command::Open, at);
        assert!(app.panel.as_ref().is_some_and(Dashboard::is_open));
        app.command(Command::Labels, at);
        app.tick().unwrap();
        assert!(visible(&app.pet) && !visible(app.label.as_ref().unwrap()));
        assert!(app.tray_order.is_none());
        app.command(Command::Labels, at);
        app.tick().unwrap();
        layers(&app, true);

        app.options.app_hide_rules = vec!["game".into()];
        app.next_fullscreen = 0;
        app.tick_with_snapshot(|_, _| Foreground {
            fullscreen: true,
            executable: Some("Game.EXE".into()),
        })
        .unwrap();
        assert_eq!(app.visibility(), Visibility::Fullscreen);
        layers(&app, false);
        app.backend.capture.observe(app.time(), false, true);
        app.tick_with(|| panic!("must skip foreground during capture"))
            .unwrap();
        assert_eq!(app.visibility(), Visibility::Screenshot);
        layers(&app, false);
        app.signal("codex", "running");
        app.command(Command::Visibility, at);
        app.tick_with(|| panic!("manual hide")).unwrap();
        assert_eq!(app.visibility(), Visibility::ManualHide);
        layers(&app, false);
        app.command(Command::Visibility, at);
        app.tick_with_snapshot(|_, _| Foreground {
            fullscreen: false,
            executable: Some("Game.EXE".into()),
        })
        .unwrap();
        assert_eq!(app.visibility(), Visibility::AppRule);
        layers(&app, false);
        app.action(Action::RemoveAppRule("game".into()));
        app.tick_with_snapshot(|fullscreen, rules| {
            assert!(fullscreen && !rules);
            Foreground::default()
        })
        .unwrap();
        layers(&app, true);
        assert_eq!(
            app.current.as_ref().unwrap().bubble_message(),
            "Running a command…"
        );
        app.command(Command::Quit, at);
        assert!(app.exiting && app.feed.is_none() && app.interval == 0);
    }
}

#[test]
fn codex_hooks_use_only_generic_labels_without_the_listener() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    assert!(app.feed.is_none());
    for (name, tool, status, message) in [
        ("PreModelRequest", "", "", "Thinking…"),
        ("PreToolUse", "exec_command", "", "Running a command…"),
        ("PreToolUse", "read_file", "", "Reading files…"),
        ("PreToolUse", "apply_patch", "", "Editing files…"),
        ("PreToolUse", "web_search", "", "Searching…"),
        ("PostToolUse", "", "", "Reviewing results…"),
        ("PostModelRequest", "", "failed", "Error"),
        ("PreToolUse", "private-tool", "", "Working…"),
    ] {
        let payload = serde_json::json!({
            "hook_event_name": name, "tool_name": tool, "status": status,
            "prompt": "private", "cwd": "private", "reasoning": "private",
            "tool_input": {"command":"private", "path":"private"},
            "tool_response": "private", "detail": "private", "session_id": "private",
        });
        let state = sidestep_core::codex::signal(payload.to_string().as_bytes()).unwrap();
        let index = activity::SIGNALS.iter().position(|s| *s == state).unwrap();
        unsafe {
            SendMessageW(app.receiver.0, native::SIGNAL, 1, (index + 1) as isize);
        }
        while let Some(n) = native::notice() {
            app.dispatch(n).unwrap();
        }
        app.activity(app.time());
        let a = app.current.as_ref().unwrap();
        assert!(a.event.session.is_empty() && a.event.detail.is_empty() && !a.event.http);
        assert!(!a.label.contains("private"));
        assert_eq!(a.bubble_message(), message);
    }
    app.quit();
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
    assert!(!a.backend.hotkeys.bound(0) && !a.backend.hotkeys.bound(1));
    a.action(Action::SetHotkey(0, "Ctrl+Alt+H".into()));
    a.action(Action::SetHotkey(1, "Ctrl+Shift+F8".into()));
    a.action(Action::SetHotkey(1, "Ctrl+Alt+H".into()));
    assert!(a.failure.as_deref().unwrap().contains("other action"));
    assert_eq!(a.options.summon_hotkey, "Ctrl+Shift+F8");
    a.quit();
    drop(a);
    let mut a = fixture.app();
    let toggle = a.backend.hotkeys.message(0);
    let summon = a.backend.hotkeys.message(1);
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
    a.action(Action::CycleSummonPause);
    let before = a.time();
    send(&mut a, summon);
    assert!((before + 2000..=a.time() + 2000).contains(&a.pause_until));
    a.tick_with(|| true).unwrap();
    assert!(a.visible && !visible(&a.pet));
    assert_eq!(a.position.point().x, home.x);
    a.action(Action::SetHotkey(0, String::new()));
    send(&mut a, toggle);
    assert!(a.visible && !a.backend.hotkeys.bound(0));
    a.quit();
    let saved = Preferences::load(&fixture.0);
    assert_eq!(saved.summon_hotkey, "Ctrl+Shift+F8");
    assert_eq!(saved.summon_pause_ms, 2000);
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
fn drag_offset_never_wraps_to_the_opposite_monitor_edge() {
    let drag = Drag { dx: 20, dy: -30 };
    let at = drag.target(POINT {
        x: i32::MAX - 10,
        y: i32::MIN + 10,
    });
    assert_eq!((at.x, at.y), (i32::MAX, i32::MIN));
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
fn http_queue_delay_cannot_evict_work_between_timer_ticks() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    assert!(app.bind(0));
    let port = app.feed.as_ref().unwrap().port;
    let now = app.time();
    for i in 0..48 {
        let mut ev = Event::signal("codex", "working").unwrap();
        ev.session = i.to_string();
        app.receive(ev, now);
    }
    app.activity(now);
    let first = app.current.as_ref().unwrap().order;
    let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let body = r#"{"source":"claude","state":"waiting","ttl_seconds":0.001}"#;
    write!(client,"POST /state HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
    let mut response = String::new();
    client.read_to_string(&mut response).unwrap();
    assert!(response.ends_with(r#"{"ok":true}"#));
    // No timer ticks between enqueue and delivery, as during a busy UI loop.
    thread::sleep(Duration::from_millis(10));
    dispatch_worker(&mut app, native::FEED);
    app.activity(app.time());
    assert_eq!(app.current.as_ref().unwrap().order, first);
    app.quit();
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
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_MENU, VK_RETURN};
    let _ole = native::Apartment::start().unwrap();
    let fixture = Fixture::new();
    let mut app = fixture.app();
    let h = app.receiver.0;
    // Leave room below the popup and keep its rows away from the cursor
    // without injecting mouse input or changing the user's cursor position.
    let area = &app.position.area;
    let left = native::pointer().is_some_and(|p| p.x < area.left.midpoint(area.right));
    let at = POINT {
        x: if left { area.right - 1 } else { area.left + 1 },
        y: area.top + 1,
    };
    app.dispatch(Notice::PetMenu(at)).unwrap();
    // Post only to this thread's test window. No physical input or global
    // keyboard state changes. Bound the native menu loop if selection fails.
    unsafe extern "system" fn end(hwnd: HWND, _: u32, id: usize, _: u32) {
        KillTimer(hwnd, id);
        EndMenu();
    }
    // Inject only once TrackPopupMenuEx is pumping. A pending key sent
    // before activation can be consumed while the menu owner is created.
    thread_local! { static POSTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
    unsafe extern "system" fn select(hwnd: HWND, _: u32, id: usize, _: u32) {
        // The receiver is a message-only window. Deliver the sequence to
        // the active popup owner on this test thread, as Windows would.
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let thread = GetCurrentThreadId();
        if GetGUIThreadInfo(thread, &mut gui) == 0
            || gui.hwndMenuOwner.is_null()
            || GetWindowThreadProcessId(gui.hwndMenuOwner, std::ptr::null_mut()) != thread
        {
            return;
        }
        KillTimer(hwnd, id);
        let repeat = (WM_SYSKEYDOWN, VK_MENU, 0x60380001);
        let keys = [
            repeat,
            repeat,
            (WM_SYSKEYUP, VK_MENU, 0xc0380001),
            (WM_KEYDOWN, VK_DOWN, 1),
            (WM_KEYDOWN, VK_RETURN, 1),
        ];
        POSTED.set(keys.into_iter().all(|(msg, key, flags)| {
            PostMessageW(gui.hwndMenuOwner, msg, key as usize, flags) != 0
        }));
    }
    unsafe {
        assert_ne!(SetTimer(h, 43, 4000, Some(end)), 0);
        assert_ne!(SetTimer(h, 44, 20, Some(select)), 0);
    }
    app = app.run_dialogs();
    unsafe {
        KillTimer(h, 43);
        KillTimer(h, 44);
    }
    assert!(POSTED.take(), "Menu input was not delivered");
    assert_eq!(
        menu::FILTERED_REPEATS.take(),
        2,
        "Alt repeats missed the popup filter"
    );
    assert!(
        app.panel.as_ref().is_some_and(Dashboard::is_open),
        "Open settings was not activated after the held Alt sequence"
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
    // Start the observation interval in the menu loop, so that cold
    // creation of native fonts and popup windows cannot use it up.
    unsafe extern "system" fn trigger(hwnd: HWND, _: u32, id: usize, _: u32) {
        KillTimer(hwnd, id);
        PostMessageW(hwnd, native::SIGNAL, 1, 1);
        SetTimer(hwnd, 42, 1100, Some(end));
    }
    unsafe {
        assert_ne!(SetTimer(h, 42, 4000, Some(end)), 0);
        assert_ne!(SetTimer(h, 44, 20, Some(trigger)), 0);
    }
    app = app.run_dialogs();
    unsafe {
        KillTimer(h, 42);
        KillTimer(h, 44);
    }
    assert!(
        app.last >= previous + 350,
        "Nested Win32 menu pump did not run ({} ms elapsed, last tick {} ms, previous {} ms)",
        app.time(),
        app.last,
        previous
    );
    assert_eq!(app.current.as_ref().unwrap().event.state.id, "working");
    assert!(visible(app.label.as_ref().unwrap()));
    app.quit();
}
