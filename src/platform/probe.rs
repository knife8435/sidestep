//! Scheduling and commands shared by the AppKit and X11 preview loops.
//! Pure inputs let us exercise native visibility transitions on any host.
use sidestep_core::{cadence::interval, config::Preferences, platform::Accessibility};

#[derive(Default)]
pub(super) struct Probe {
    hidden: bool,
    sample_at: u64,
    summon_until: u64,
}

impl Probe {
    // AppKit may report a generic executable (e.g. Electron) alongside
    // an app bundle name and ID. Keep only a matching name, or the leaf.
    pub(super) fn foreground_name<'a>(bytes: &'a [u8], rules: &[String]) -> Option<&'a str> {
        let mut names = bytes
            .split_inclusive(|b| *b == 0)
            .take(3)
            .take_while(|name| name.len() > 1)
            .filter_map(|name| std::str::from_utf8(name.strip_suffix(&[0])?).ok());
        let first = names.next()?;
        Some(
            names
                .find(|name| sidestep_core::app_rules::hides_native_foreground(Some(name), rules))
                .unwrap_or(first),
        )
    }

    pub(super) fn commands(&mut self, now: u64, events: u32, prefs: &Preferences) {
        if events & 2 != 0 {
            self.hidden = false;
            self.summon_until = prefs.summon_deadline(now);
        }
        // The bridge discards toggles preceding the last Summon, retaining
        // only the parity of toggles that came after it.
        if events & 1 != 0 {
            self.hidden = !self.hidden;
        }
        if events & 3 != 0 {
            self.sample_at = 0;
        }
    }

    pub(super) fn visible(&self) -> bool {
        !self.hidden
    }

    /// A selector can replace the active window and disappear between two
    /// polls. Recheck focus before the first frame after suppression ends.
    pub(super) fn sample_due(&mut self, now: u64, capturing: bool) -> bool {
        if self.hidden || capturing {
            self.sample_at = 0;
            return false;
        }
        if now < self.sample_at {
            return false;
        }
        self.sample_at = now.saturating_add(400);
        true
    }

    pub(super) fn hold_home(&self, now: u64, flags: Accessibility) -> bool {
        flags.reduced_motion || now < self.summon_until
    }

    pub(super) fn pointer(
        &self,
        now: u64,
        flags: Accessibility,
        prefs: &Preferences,
        read: impl FnOnce() -> Option<(i32, i32)>,
    ) -> Option<(i32, i32)> {
        let moving = prefs.primary.dodge && !self.hold_home(now, flags);
        if moving || sidestep_core::placement::HoverClear::enabled(prefs, flags.reduced_motion) {
            read()
        } else {
            None
        }
    }

    pub(super) fn delay(saving: bool, moving: bool, draw: bool) -> u64 {
        u64::from(interval(saving, moving && draw, draw, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestep_core::{
        activity::{Activity, Board, Event},
        config::BubbleDuration,
    };

    #[test]
    fn stationary_ticks_read_the_pointer_only_when_clearing_is_enabled() {
        let mut probe = Probe::default();
        let mut prefs = Preferences::default();
        let reduced = Accessibility {
            reduced_motion: true,
            high_contrast: false,
        };
        let normal = Accessibility::default();
        assert_eq!(
            probe.pointer(0, reduced, &prefs, || panic!("unexpected poll")),
            None
        );
        prefs.primary.dodge = false;
        assert_eq!(
            probe.pointer(0, normal, &prefs, || panic!("unexpected poll")),
            None
        );
        prefs.clear_on_hover = true;
        assert_eq!(
            probe.pointer(0, normal, &prefs, || Some((7, 9))),
            Some((7, 9))
        );
        prefs.primary.dodge = true;
        probe.commands(0, 2, &prefs);
        assert_eq!(
            probe.pointer(1, normal, &prefs, || panic!("poll during pause")),
            None
        );
        assert_eq!(
            probe.pointer(1, reduced, &prefs, || Some((5, 6))),
            Some((5, 6))
        );
    }

    #[test]
    fn focus_is_resampled_after_screenshot_show_and_summon() {
        let mut probe = Probe::default();
        let prefs = Preferences::default();
        assert!(probe.visible());
        assert!(probe.sample_due(0, false));
        assert!(!probe.sample_due(50, false));
        assert!(!probe.sample_due(86, true));
        assert!(probe.sample_due(101, false));
        probe.commands(117, 1, &prefs);
        assert!(!probe.visible());
        assert!(!probe.sample_due(117, false));
        probe.commands(132, 1, &prefs);
        assert!(probe.visible());
        assert!(probe.sample_due(132, false));
        probe.commands(147, 2, &prefs);
        assert!(probe.sample_due(147, false));
        assert!(!probe.sample_due(546, false));
        assert!(probe.sample_due(547, false));
        let system = Accessibility::default();
        assert!(probe.hold_home(846, system));
        assert!(!probe.hold_home(847, system));
        assert!(probe.hold_home(847, system.resolved("On", "System")));
    }

    #[test]
    fn app_rules_accept_bundle_aliases_but_never_truncated_names() {
        let names = b"Electron\0Example.app\0com.example.editor\0";
        for name in ["Electron", "Example.app", "com.example.editor"] {
            assert_eq!(Probe::foreground_name(names, &[name.into()]), Some(name));
        }
        assert_eq!(Probe::foreground_name(names, &[]), Some("Electron"));
        assert_eq!(Probe::foreground_name(b"\0", &[]), None);
        assert_eq!(Probe::foreground_name(b"broken", &[]), None);
        assert_eq!(
            Probe::foreground_name(b"app\0broken", &["broken".into()]),
            Some("app")
        );
    }

    #[test]
    fn a_manual_hide_after_summon_in_the_same_poll_wins() {
        let mut prefs = Preferences::default();
        prefs.summon_pause_ms = 5000;
        for initial in [0, 1] {
            let mut probe = Probe::default();
            probe.commands(0, initial, &prefs);
            probe.commands(1, 2 | 1, &prefs);
            assert!(!probe.visible());
            assert!(!probe.sample_due(2, false));
            probe.commands(3, 2, &prefs);
            assert!(probe.visible());
            assert!(probe.sample_due(3, false));
            assert!(probe.hold_home(5002, Accessibility::default()));
            assert!(!probe.hold_home(5003, Accessibility::default()));
        }
    }

    #[test]
    fn hidden_motion_uses_the_idle_timer() {
        for (saving, active, hidden) in [(true, 33, 100), (false, 15, 60)] {
            assert_eq!(Probe::delay(saving, true, true), active);
            assert_eq!(Probe::delay(saving, true, false), hidden);
            assert_eq!(Probe::delay(saving, false, false), hidden);
        }
    }

    #[test]
    fn hidden_or_expired_activity_does_not_leak_into_status_tip() {
        let mut prefs = Preferences::default();
        let mut board = Board::default();
        let idle = Activity::idle();
        board.push(
            Event::parse(br#"{"source":"codex","state":"reading","detail":"external message"}"#)
                .unwrap(),
            0,
        );
        let active = board.latest(0);
        let tip = |prefs: &Preferences, now, draw| {
            Activity::caption_at(prefs, active, &idle, now, draw)
                .map(|a| a.display_label(prefs.state_only_captions))
        };
        assert!(!tip(&prefs, 0, true).unwrap().contains("external message"));
        assert!(tip(&prefs, 0, true).unwrap().contains("Codex"));
        prefs.state_only_captions = true;
        assert_eq!(tip(&prefs, 0, true), Some("Reading files"));
        assert_eq!(tip(&prefs, 5500, true), None);
        prefs.speech_bubbles = true;
        prefs.bubble_duration = BubbleDuration::WhileActive;
        assert!(tip(&prefs, 5500, true).is_some());
        assert_eq!(tip(&prefs, 5500, false), None);
        prefs.bubble_duration = BubbleDuration::AlwaysVisible;
        assert_eq!(tip(&prefs, 300_000, true), Some(idle.label.as_str()));
        prefs.show_activity = false;
        assert_eq!(tip(&prefs, 300_000, true), None);
    }
}
