//! The local event contract and 48-slot activity board, independent of Win32.
use crate::{
    config::{BubbleDuration, Preferences},
    i18n::tr,
};
use serde_json::Value;
use std::collections::VecDeque;
const DONE_MS: u64 = 4_000;
pub const AGENTS: [&str; 10] = [
    "codex",
    "claude",
    "antigravity",
    "other",
    "gemini",
    "cursor",
    "opencode",
    "copilot",
    "windsurf",
    "aider",
];
pub const SIGNALS: [&str; 14] = [
    "working",
    "waiting",
    "done",
    "failed",
    "idle",
    "reading",
    "editing",
    "running",
    "searching",
    "delegating",
    "thinking",
    "reviewing",
    "interrupted",
    "flee",
];

/// Run-local delivery evidence only. Never persisted or inferred from a hook file.
#[derive(Clone, Copy, Default)]
pub struct NativeReceipts([bool; 3]);

impl NativeReceipts {
    pub fn record(&mut self, agent: &str, signal: &str) -> bool {
        if !SIGNALS.contains(&signal) {
            return false;
        }
        let Some(index) = AGENTS[..self.0.len()].iter().position(|&id| id == agent) else {
            return false;
        };
        !std::mem::replace(&mut self.0[index], true)
    }

    pub fn reset(&mut self, index: usize) {
        if let Some(received) = self.0.get_mut(index) {
            *received = false;
        }
    }

    pub fn flags(self) -> [bool; 3] {
        self.0
    }
}

pub fn agent(key: &str) -> String {
    match key {
        "codex" => "Codex",
        "claude" => "Claude Code",
        "antigravity" => "Antigravity",
        "gemini" => "Gemini CLI",
        "cursor" => "Cursor",
        "opencode" => "OpenCode",
        "copilot" => "Copilot",
        "windsurf" => "Windsurf",
        "aider" => "Aider",
        "preview" => tr("Preview"),
        "other" | "" => tr("Agent"),
        _ => {
            let mut s = key.to_owned();
            if let Some(c) = s.get_mut(..1) {
                c.make_ascii_uppercase();
            }
            return s;
        }
    }
    .into()
}

// Canonical state, label, animation key, priority and default lifetime in ms.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct State {
    pub id: &'static str,
    pub action: &'static str,
    pub clip: &'static str,
    priority: i32,
    duration: u64,
}
pub fn state(input: &str) -> Option<State> {
    let (id, action, clip, priority, duration) = match input.trim().to_ascii_lowercase().as_str() {
        "reading" => ("reading", "Reading files", "review", 4, 300000),
        "editing" => ("editing", "Editing files", "working", 4, 300000),
        "running" => ("running", "Running a command", "working", 4, 300000),
        "searching" => ("searching", "Searching", "review", 4, 300000),
        "delegating" => ("delegating", "Delegating", "working", 4, 300000),
        "thinking" => ("thinking", "Thinking", "review", 3, 300000),
        "reviewing" => ("reviewing", "Reviewing results", "review", 3, 300000),
        "needs_approval" | "waiting" | "approval" | "needs_input" => {
            ("needs_approval", "Needs approval", "waiting", 6, 120000)
        }
        "interrupted" => ("interrupted", "Interrupted", "interrupted", 5, 6500),
        "flee" => ("flee", "Moving aside", "flee", 4, 1500),
        "working" | "busy" => ("working", "Working", "working", 4, 300000),
        "done" | "complete" | "success" => ("done", "Done", "done", 2, DONE_MS),
        "error" | "failed" => ("error", "Error", "failed", 5, 6500),
        "idle" => ("idle", "Idle", "idle", 1, 0),
        _ => return None,
    };
    Some(State {
        id,
        action,
        clip,
        priority,
        duration,
    })
}
#[derive(Debug, Clone)]
pub struct Event {
    pub source: String,
    pub session: String,
    pub state: State,
    pub detail: String,
    pub ttl: u64,
    explicit_ttl: bool,
    pub http: bool,
}
fn key(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_.-".contains(&c))
}
fn depth_ok(v: &Value, d: usize) -> bool {
    match v {
        Value::Array(a) => d < 6 && a.iter().all(|s| depth_ok(s, d + 1)),
        Value::Object(a) => d < 6 && a.values().all(|s| depth_ok(s, d + 1)),
        _ => true,
    }
}
fn detail(s: &str) -> String {
    let mut out = String::new();
    let mut units = 0;
    for c in s.chars() {
        // Do not allow formatting controls to change the label's direction.
        if matches!(c as u32,0xad | 0x600..=0x605 | 0x61c | 0x6dd | 0x70f | 0x890..=0x891 | 0x8e2 | 0x180e |
            0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x2064 | 0x2066..=0x206f | 0xfeff | 0xfff9..=0xfffb |
            0x110bd | 0x110cd | 0x13430..=0x1343f | 0x1bca0..=0x1bca3 | 0x1d173..=0x1d17a | 0xe0001 | 0xe0020..=0xe007f)
        {
            continue;
        }
        units += c.len_utf16();
        if units > 160 {
            break;
        }
        out.push(if c.is_control() { ' ' } else { c });
    }
    out.trim().to_owned()
}
impl Event {
    fn native_codex_permission(&self) -> bool {
        !self.http && self.source == "codex" && self.state.id == "needs_approval"
    }

    fn action(&self) -> &'static str {
        tr(if self.native_codex_permission() {
            "Checking permissions"
        } else {
            self.state.action
        })
    }

    fn label(&self) -> String {
        crate::i18n::format(
            "{agent}  ·  {action}",
            &[("agent", &agent(&self.source)), ("action", self.action())],
        )
    }

    pub fn signal(source: &str, name: &str) -> Option<Self> {
        let state = state(name)?;
        Some(Self {
            source: source.into(),
            session: String::new(),
            state,
            detail: String::new(),
            ttl: state.duration,
            explicit_ttl: false,
            http: false,
        })
    }
    pub fn parse(input: &[u8]) -> Option<Self> {
        if input.is_empty() || input.len() > 8192 {
            return None;
        }
        let body: Value =
            serde_json::from_slice(input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input)).ok()?;
        if !body.is_object() || !depth_ok(&body, 0) {
            return None;
        }
        let field = |k: &str, default: &str| match &body[k] {
            Value::Null => Some(default.to_string()),
            Value::String(s) => Some(s.clone()),
            v => v.as_i64().map(|n| n.to_string()),
        };
        let mut source = field("source", "other")?
            .trim()
            .to_ascii_lowercase()
            .replace(' ', "-");
        let session = field("session", "")?.trim().to_ascii_lowercase();
        if source == "preview" || !key(&source) || (!session.is_empty() && !key(&session)) {
            return None;
        }
        // Apply the same privacy filter and receipt ordering to compact
        // client names and variations in the separator before the suffix.
        let suffix = |name| {
            source
                .strip_prefix(name)
                .map(|s| s.trim_start_matches(['-', '_', '.']))
        };
        if matches!(suffix("codex"), Some("" | "cli" | "desktop")) {
            source.truncate("codex".len());
        } else if matches!(suffix("claude"), Some("" | "code")) {
            source.truncate("claude".len());
        } else if matches!(source.as_str(), "gemini-cli" | "gemini_cli") {
            source.truncate("gemini".len());
        }
        let state = state(&field("state", "")?)?;
        let ttl = if let Some(s) = body.get("ttl_seconds") {
            let t = s.as_f64()?;
            if !(t > 0. && t <= 3600.) {
                return None;
            }
            let ms = t * 1000.;
            // Match decimal JSON milliseconds without extending an integral
            // duration by a millisecond due to a binary rounding artifact.
            if ms.round() >= 1. && (ms.round() - ms).abs() <= ms * f64::EPSILON {
                ms.round() as u64
            } else {
                (ms.ceil() as u64).max(1)
            }
        } else {
            state.duration
        };
        // Accept the legacy numeric fields but never treat them as jump targets.
        let pid = field("pid", "0")?;
        let hwnd = field("hwnd", "0")?;
        if !pid.bytes().all(|c| c.is_ascii_digit()) || pid.parse::<i32>().is_err() {
            return None;
        }
        if let Some(hex) = hwnd.strip_prefix("0x").or_else(|| hwnd.strip_prefix("0X")) {
            if !hex.bytes().all(|c| c.is_ascii_hexdigit()) || u32::from_str_radix(hex, 16).is_err()
            {
                return None;
            }
        } else if !hwnd.bytes().all(|c| c.is_ascii_digit()) || hwnd.parse::<u32>().is_err() {
            return None;
        }
        Some(Self {
            source,
            session,
            state,
            detail: detail(&field("detail", "")?),
            ttl,
            explicit_ttl: body.get("ttl_seconds").is_some(),
            http: true,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Activity {
    pub event: Event,
    pub label: String,
    pub until: u64,
    pub label_until: u64,
    pub order: u64,
    received: u64,
    priority: i32,
}
/// Display-only view of an already selected, unexpired caption.
pub struct Caption<'a> {
    pub state: &'static str,
    pub label: &'a str,
    pub detail: &'a str,
    pub heading: Option<String>,
    pub body: &'a str,
}

impl Activity {
    /// Select the same status for desktop captions and tray tooltips. The
    /// latter only render the fixed label and never include HTTP detail.
    pub fn caption_at<'a>(
        prefs: &Preferences,
        current: Option<&'a Activity>,
        idle: &'a Activity,
        now: u64,
        draw: bool,
    ) -> Option<&'a Activity> {
        if !draw || !prefs.show_activity {
            return None;
        }
        if prefs.speech_bubbles {
            current
                .filter(|a| a.bubble_visible(now, prefs.bubble_duration))
                .or_else(|| prefs.bubble_duration.shows_idle().then_some(idle))
        } else {
            current.filter(|a| now < a.until && now < a.label_until)
        }
    }

    /// An adapter can request a longer animation than the Done message.
    /// The UI also needs this deadline to invalidate a cached bubble.
    pub fn bubble_expiry(&self, mode: BubbleDuration) -> Option<u64> {
        (mode == BubbleDuration::Temporary || self.event.state.id == "done")
            .then_some(self.label_until)
    }

    /// Caption timing and event lifetime are independent. Both finite bubble
    /// modes still stop when this activity expires or is removed from the board.
    pub fn bubble_visible(&self, now: u64, mode: BubbleDuration) -> bool {
        now < self.until
            && !(mode == BubbleDuration::WhileActive && self.event.state.id == "interrupted")
            && self.bubble_expiry(mode).is_none_or(|end| now < end)
    }

    /// Localize default text without changing a harness-supplied message.
    pub fn bubble_message(&self) -> &str {
        if !self.event.detail.is_empty() {
            &self.event.detail
        } else {
            self.default_body()
        }
    }

    fn default_body(&self) -> &'static str {
        if self.event.native_codex_permission() {
            tr("Checking permissions…")
        } else {
            tr(match self.event.state.id {
                "working" => "Working…",
                "thinking" => "Thinking…",
                "reading" => "Reading files…",
                "editing" => "Editing files…",
                "running" => "Running a command…",
                "searching" => "Searching…",
                "reviewing" => "Reviewing results…",
                "delegating" => "Delegating…",
                _ => self.event.state.action,
            })
        }
    }

    pub fn display_label(&self, state_only: bool) -> &str {
        if state_only {
            self.event.action()
        } else {
            &self.label
        }
    }

    /// Only the board needs a session key. The native permission distinction
    /// is the one source-dependent action even in state-only mode.
    pub fn for_preview(&self, state_only: bool) -> Self {
        Self {
            event: Event {
                source: if state_only && !self.event.native_codex_permission() {
                    String::new()
                } else {
                    self.event.source.clone()
                },
                session: String::new(),
                detail: if state_only {
                    String::new()
                } else {
                    self.event.detail.clone()
                },
                ..self.event
            },
            label: self.display_label(state_only).into(),
            ..*self
        }
    }

    pub fn caption(&self, state_only: bool) -> Caption<'_> {
        let state = self.event.state.id;
        let label = self.display_label(state_only);
        if state_only {
            return Caption {
                state,
                label,
                detail: "",
                heading: None,
                body: self.default_body(),
            };
        }
        let detail = self.event.detail.as_str();
        Caption {
            state,
            label,
            detail,
            heading: (state != "idle").then(|| {
                if detail.is_empty() {
                    agent(&self.event.source)
                } else {
                    label.to_owned()
                }
            }),
            body: self.bubble_message(),
        }
    }

    /// Presentation-only idle state. It never enters event arbitration.
    pub fn idle() -> Self {
        let event = Event::signal("", "idle").expect("idle is a core state");
        Self {
            event,
            label: tr("Idle").into(),
            until: 0,
            label_until: 0,
            order: 0,
            received: 0,
            priority: 0,
        }
    }
}

#[derive(Default)]
pub struct Board {
    slots: Vec<Activity>,
    clock: u64,
    // Remember receipt order even after idle or expiry. The bounded history
    // covers one full HTTP queue without retaining any messages.
    recent: VecDeque<(String, String, u64)>,
    order: u64,
    top: Option<u64>,
}
impl Board {
    /// Only new work notifications inherit the user's timeout. An explicit
    /// HTTP lifetime wins even when it equals the original five-minute default.
    pub fn push_with_preferences(&mut self, mut ev: Event, now: u64, prefs: &Preferences) {
        if !ev.explicit_ttl
            && ev.source != "preview"
            && matches!(
                ev.state.id,
                "working"
                    | "thinking"
                    | "running"
                    | "reading"
                    | "editing"
                    | "reviewing"
                    | "searching"
                    | "delegating"
            )
        {
            ev.ttl = u64::from(prefs.work_timeout_minutes) * 60_000;
        }
        self.push(ev, now);
    }

    pub fn push(&mut self, ev: Event, now: u64) {
        self.advance(now);
        let existing = self
            .slots
            .iter()
            .position(|a| a.event.source == ev.source && a.event.session == ev.session);
        // A live slot can outlast the bounded history of cleared sessions.
        if existing.is_some_and(|i| now < self.slots[i].received) {
            return;
        }
        if let Some(i) = self
            .recent
            .iter()
            .position(|(source, session, _)| *source == ev.source && *session == ev.session)
        {
            if now < self.recent[i].2 {
                return;
            }
            self.recent.remove(i);
        } else if self.recent.len() == 96 {
            self.recent.pop_front();
        }
        self.recent
            .push_back((ev.source.clone(), ev.session.clone(), now));
        let preview = ev.source == "preview";
        let until = now.saturating_add(if preview { 4400 } else { ev.ttl });
        // A delayed terminal event still replaces its own session, but
        // must not evict a different live session after its TTL has elapsed.
        if ev.state.id == "idle" || until <= self.clock {
            if let Some(i) = existing {
                self.slots.remove(i);
            }
            return;
        }
        let priority = if preview { 7 } else { ev.state.priority };
        let approval = ev.state.id == "needs_approval";
        let mut retain_top = false;
        if let Some(i) = existing {
            let old = &mut self.slots[i];
            retain_top = self.top == Some(old.order);
            // A real repeat after the deadline earns a fresh caption,
            // including for an activity waiting behind a higher priority.
            if !preview
                && !approval
                && now < old.label_until
                && old.event.state == ev.state
                && old.event.detail == ev.detail
                && old.event.http == ev.http
            {
                old.event = ev;
                old.until = until;
                old.received = now;
                return;
            }
            self.slots.remove(i);
        } else if self.slots.len() >= 48 {
            let (i, lowest) = self
                .slots
                .iter()
                .enumerate()
                .min_by_key(|(_, a)| (a.priority, a.order))
                .unwrap();
            if lowest.priority > priority {
                return;
            }
            self.slots.remove(i);
        }
        self.order += 1;
        if retain_top {
            self.top = Some(self.order);
        }
        let label = ev.label();
        let label_ms = match ev.state.id {
            "needs_approval" => 18_000,
            "done" => DONE_MS,
            _ => 5_500,
        };
        self.slots.push(Activity {
            event: ev,
            label,
            priority,
            until,
            label_until: now.saturating_add(label_ms),
            order: self.order,
            received: now,
        });
    }
    /// Sample the host clock before draining queued receipts. Their own
    /// timestamps still determine ordering and deadlines.
    pub fn advance(&mut self, now: u64) {
        if now > self.clock {
            self.clock = now;
            self.slots.retain(|a| a.until > now);
        }
    }
    pub fn latest(&mut self, now: u64) -> Option<&Activity> {
        self.advance(now);
        let top = self.top;
        let best = self
            .slots
            .iter()
            .min_by_key(|a| (-a.priority, Some(a.order) != top, a.order));
        // Promotion changes priority only. Restarting the deadline here
        // would replay a stale Done caption after an approval or preview.
        self.top = best.map(|a| a.order);
        best
    }
    /// Refresh visible text after the user changes language.
    pub fn relabel(&mut self) {
        for active in &mut self.slots {
            active.label = active.event.label();
        }
    }

    pub fn clear_http(&mut self) {
        self.slots.retain(|a| !a.event.http);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_delivery_does_not_evict_live_work_from_a_full_board() {
        let mut board = Board::default();
        for i in 0..48 {
            let mut work = Event::signal("codex", "running").unwrap();
            work.session = i.to_string();
            board.push(work, 1000 + i);
        }
        let first = board.latest(1200).unwrap().order;
        let late =
            Event::parse(br#"{"source":"claude","state":"waiting","ttl_seconds":0.1}"#).unwrap();
        board.push(late, 1100);
        assert_eq!(board.latest(1200).unwrap().order, first);
        assert_eq!(board.slots.len(), 48);
    }

    #[test]
    fn active_work_rejects_old_receipts_after_unrelated_queue_churn() {
        for source in ["codex", "claude"] {
            let mut board = Board::default();
            board.push(Event::signal(source, "thinking").unwrap(), 100);
            board.push(Event::signal(source, "thinking").unwrap(), 500);
            for i in 0..100 {
                board.push(Event::signal(&i.to_string(), "idle").unwrap(), 501 + i);
            }
            board.push(Event::signal(source, "done").unwrap(), 499);
            let active = board.latest(600).unwrap();
            assert_eq!(active.event.state.id, "thinking");
            assert!(active.bubble_visible(300_499, BubbleDuration::WhileActive));
            assert!(board.latest(300_500).is_none());
        }
    }

    #[test]
    fn state_only_never_projects_custom_text_or_changes_the_deadline() {
        let mut board = Board::default();
        let event = Event::parse(br#"{"source":"sentinel","detail":"SENTINEL","state":"running"}"#)
            .unwrap();
        board.push(event, 10);
        let mut prefs = Preferences::default();
        prefs.state_only_captions = true;
        let idle = Activity::idle();
        let a = board.latest(10).unwrap();
        let select =
            |p: &Preferences, now, draw| Activity::caption_at(p, Some(a), &idle, now, draw);
        let projected = select(&prefs, 5509, true)
            .unwrap()
            .caption(prefs.state_only_captions);
        assert_eq!(
            (
                projected.label,
                projected.detail,
                projected.heading,
                projected.body
            ),
            ("Running a command", "", None, "Running a command…")
        );
        assert_eq!(a.caption(false).body, "SENTINEL");
        assert!(select(&prefs, 5510, true).is_none());
        assert!(select(&prefs, 11, false).is_none());
        prefs.show_activity = false;
        assert!(select(&prefs, 11, true).is_none());
        assert_eq!(idle.caption(true).label, "Idle");
        board.push(Event::signal("codex", "waiting").unwrap(), 12);
        let permission = board.latest(12).unwrap().caption(true);
        assert_eq!(permission.label, "Checking permissions");
        assert_eq!(permission.body, "Checking permissions…");
        assert!(permission.heading.is_none());
    }

    #[test]
    fn native_delivery_is_per_connection_and_per_run() {
        let mut receipts = NativeReceipts::default();
        for agent in ["preview", "other", "unknown"] {
            assert!(!receipts.record(agent, "working"));
        }
        assert!(!receipts.record("codex", "unknown"));
        assert_eq!(receipts.flags(), [false; 3]);
        for (i, agent) in ["codex", "claude", "antigravity"].iter().enumerate() {
            assert!(receipts.record(agent, "working"));
            assert!(!receipts.record(agent, "idle"));
            assert_eq!(receipts.flags(), std::array::from_fn(|j| j <= i));
        }
        receipts.reset(1);
        assert_eq!(receipts.flags(), [true, false, true]);
        assert_eq!(NativeReceipts::default().flags(), [false; 3]);
    }

    #[test]
    fn labels_follow_the_short_deadline_even_when_a_long_bubble_mode_is_saved() {
        let mut prefs = Preferences::default();
        prefs.cycle_work_timeout();
        let mut board = Board::default();
        board.push_with_preferences(Event::signal("codex", "running").unwrap(), 0, &prefs);
        let active = board.latest(0);
        let idle = Activity::idle();
        for mode in BubbleDuration::ALL {
            prefs.bubble_duration = mode;
            prefs.speech_bubbles = false;
            assert!(Activity::caption_at(&prefs, active, &idle, 5499, true).is_some());
            assert!(Activity::caption_at(&prefs, active, &idle, 5500, true).is_none());
            prefs.speech_bubbles = true;
            assert!(Activity::caption_at(&prefs, active, &idle, 0, false).is_none());
            assert_eq!(
                Activity::caption_at(&prefs, active, &idle, 900_000, true)
                    .map(|a| a.event.state.id),
                mode.shows_idle().then_some("idle"),
            );
        }
    }

    #[test]
    fn work_timeout_renews_progress_without_changing_captions_or_terminal_states() {
        let mut prefs = Preferences::default();
        prefs.cycle_work_timeout();
        for name in SIGNALS {
            let mut board = Board::default();
            let event = Event::signal("codex", name).unwrap();
            let expected = match name {
                "idle" => continue,
                "waiting" => 120_000,
                "interrupted" | "failed" => 6500,
                "done" => 4000,
                "flee" => 1500,
                _ => 900_000,
            };
            board.push_with_preferences(event.clone(), 100, &prefs);
            assert_eq!(board.latest(100).unwrap().until, 100 + expected);
            if expected == 900_000 {
                board.push_with_preferences(event, 200, &prefs);
                let current = board.latest(200).unwrap();
                assert_eq!(current.label_until, 5600);
                assert!(current.bubble_visible(900_199, BubbleDuration::WhileActive));
                assert!(board.latest(900_200).is_none());
            }
        }
        let mut board = Board::default();
        board.push_with_preferences(Event::signal("preview", "working").unwrap(), 0, &prefs);
        assert_eq!(board.latest(0).unwrap().until, 4400);
    }

    #[test]
    fn codex_desktop_aliases_share_one_deadline_and_cannot_reopen_older_activity() {
        let prefs = Preferences::default();
        let mut board = Board::default();
        for (now, name, seconds) in [
            (1, "codex", 300),
            (2, "Codex Desktop", 5),
            (3, "codex_desktop", 30),
            (2, "codex-desktop", 60),
        ] {
            let input =
                format!(r#"{{"source":"{name}","state":"running","ttl_seconds":{seconds}}}"#);
            board.push_with_preferences(Event::parse(input.as_bytes()).unwrap(), now, &prefs);
            assert_eq!(board.slots.len(), 1);
        }
        let active = board.latest(3).unwrap();
        assert_eq!(active.event.source, "codex");
        assert_eq!(active.event.ttl, 30_000);
        assert_eq!(active.until, 30_003);
        assert_eq!(active.label_until, 5501);
        assert!(board.latest(30_003).is_none());
    }

    #[test]
    fn explicit_http_work_ttl_wins_even_on_identical_repeats() {
        let mut prefs = Preferences::default();
        prefs.cycle_work_timeout();
        prefs.cycle_work_timeout();
        let mut board = Board::default();
        let implicit = br#"{"source":"claude","state":"working","prompt":"sentinel"}"#;
        let explicit = br#"{"source":"claude","state":"working","ttl_seconds":300}"#;
        for (now, payload, ttl) in [
            (0, implicit.as_slice(), 1_800_000),
            (100, explicit.as_slice(), 300_000),
            (200, implicit.as_slice(), 1_800_000),
        ] {
            board.push_with_preferences(Event::parse(payload).unwrap(), now, &prefs);
            let active = board.latest(now).unwrap();
            assert_eq!(active.until, now + ttl);
            assert_eq!(active.event.ttl, ttl);
            assert_eq!(active.order, 1);
            assert_eq!(active.bubble_message(), "Working…");
            assert!(!format!("{active:?}").contains("sentinel"));
        }
        board.push_with_preferences(Event::signal("claude", "done").unwrap(), 201, &prefs);
        assert!(board.latest(4201).is_none());
    }

    #[test]
    fn seeded_bursts_preserve_the_latest_receipt_across_tick_boundaries() {
        // Cross the 32-bit tick boundary and then approach the 64-bit limit.
        // Only the monotonic receipt time is authoritative, even on a tie.
        for start in [u64::from(u32::MAX) - 2000, u64::MAX - 40_000] {
            let mut board = Board::default();
            let mut seed = 0xced4_8001_u32;
            for tick in 0..10_000 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let now = start + tick;
                let source = if seed & 1 == 0 { "codex" } else { "claude" };
                let name = ["working", "thinking", "reading", "running", "reviewing"]
                    [(seed as usize >> 8) % 5];
                let progress = Event::signal(source, name).unwrap();
                board.push(progress.clone(), now);
                board.push(progress.clone(), now);
                board.push(Event::signal(source, "done").unwrap(), now - 1);
                let current = board
                    .slots
                    .iter()
                    .find(|a| a.event.source == source)
                    .unwrap();
                assert_eq!(current.event.state, progress.state);
                assert_eq!(current.until, now.saturating_add(300_000));
                assert!(current.bubble_visible(current.until - 1, BubbleDuration::WhileActive));
                assert!(!current.bubble_visible(current.until, BubbleDuration::WhileActive));
                assert!(board.slots.len() <= 2);
                if seed.is_multiple_of(17) {
                    board.push(Event::signal(source, "idle").unwrap(), now);
                    board.push(progress, now - 1);
                    assert!(!board.slots.iter().any(|a| a.event.source == source));
                }
                board.latest(now);
            }
            assert!(board.latest(start.saturating_add(310_000)).is_none());
        }
    }

    #[test]
    fn queued_captions_keep_their_receipt_deadline() {
        for (state, deadline) in [("done", 4000), ("running", 5500), ("waiting", 18000)] {
            for promoted_at in [deadline - 1, deadline + 1] {
                let mut board = Board::default();
                board.push(Event::signal("preview", "working").unwrap(), 0);
                assert_eq!(board.latest(0).unwrap().event.source, "preview");
                let mut queued = Event::signal("codex", state).unwrap();
                queued.ttl = 60_000;
                board.push(queued, 0);
                board.push(Event::signal("preview", "idle").unwrap(), promoted_at);
                let active = board.latest(promoted_at).unwrap();
                assert_eq!(active.label_until, deadline);
                assert_eq!(
                    active.bubble_visible(promoted_at, BubbleDuration::Temporary),
                    promoted_at < deadline
                );
                for mode in [BubbleDuration::WhileActive, BubbleDuration::AlwaysVisible] {
                    assert_eq!(
                        active.bubble_visible(promoted_at, mode),
                        state != "done" || promoted_at < deadline
                    );
                }
            }
        }
    }

    #[test]
    fn a_fresh_repeat_can_renew_a_queued_expired_caption() {
        let mut board = Board::default();
        board.push(Event::signal("claude", "waiting").unwrap(), 0);
        board.push(Event::signal("codex", "working").unwrap(), 0);
        assert_eq!(board.latest(0).unwrap().event.source, "claude");
        board.push(Event::signal("codex", "working").unwrap(), 6000);
        board.push(Event::signal("claude", "idle").unwrap(), 6001);
        let active = board.latest(6001).unwrap();
        assert_eq!(active.label_until, 11500);
        assert_eq!(active.until, 306000);
    }
    #[test]
    fn stale_events_cannot_reopen_a_finished_or_cleared_session() {
        let mut b = Board::default();
        let push = |b: &mut Board, state, at| b.push(Event::signal("codex", state).unwrap(), at);
        push(&mut b, "running", 100);
        push(&mut b, "done", 200);
        push(&mut b, "waiting", 150);
        assert_eq!(b.latest(200).unwrap().event.state.id, "done");
        assert!(b.latest(4200).is_none());
        push(&mut b, "reading", 170);
        assert!(b.latest(4200).is_none());
        push(&mut b, "working", 4300);
        push(&mut b, "idle", 4400);
        push(&mut b, "reviewing", 4350);
        assert!(b.latest(4400).is_none());
        // Millisecond ties preserve queue order. Other sessions are independent.
        push(&mut b, "working", 4400);
        push(&mut b, "thinking", 4400);
        assert_eq!(b.latest(4400).unwrap().event.state.id, "thinking");
        b.push(
            Event::parse(br#"{"source":"codex","session":"b","state":"waiting"}"#).unwrap(),
            4000,
        );
        assert_eq!(b.latest(4400).unwrap().event.session, "b");
    }

    #[test]
    fn repeated_progress_cannot_shorten_the_renewed_safety_timeout() {
        let mut b = Board::default();
        for at in 0..500 {
            b.push(Event::signal("codex", "thinking").unwrap(), at);
            assert_eq!(b.latest(at).unwrap().order, 1);
        }
        b.push(Event::signal("codex", "thinking").unwrap(), 5);
        let active = b.latest(500).unwrap();
        assert_eq!(active.until, 300_499);
        assert_eq!(active.label_until, 5500);
        assert!(active.bubble_visible(300_498, BubbleDuration::WhileActive));
        assert!(b.latest(300_499).is_none());
    }

    #[test]
    fn temporary_deadlines_are_exact_even_after_preemption() {
        for (state, duration) in [
            ("working", 5500),
            ("thinking", 5500),
            ("running", 5500),
            ("waiting", 18000),
            ("done", 4000),
        ] {
            let mut b = Board::default();
            b.push(Event::signal("codex", state).unwrap(), 10);
            let active = b.latest(10).unwrap();
            let end = 10 + duration;
            assert!(active.bubble_visible(end - 1, BubbleDuration::Temporary));
            assert!(!active.bubble_visible(end, BubbleDuration::Temporary));
            b.push(Event::signal("preview", "working").unwrap(), end);
            assert_eq!(b.latest(end).unwrap().event.source, "preview");
            assert!(!b
                .latest(end + 4400)
                .is_some_and(|a| a.bubble_visible(end + 4400, BubbleDuration::Temporary)));
        }
    }

    #[test]
    fn fields_and_limits() {
        let ev=Event::parse(br#"{"state":"Waiting","source":" Codex CLI ","session":"Task-1","detail":"a\nb\u202ec","ttl_seconds":0.0004}"#).unwrap();
        assert_eq!(
            (&*ev.source, &*ev.session, ev.state.id, &*ev.detail, ev.ttl),
            ("codex", "task-1", "needs_approval", "a bc", 1)
        );
        for bad in [
            "0", "3600.01", "-0.001", "null", "true", "\"60\"", "[]", "{}",
        ] {
            assert!(Event::parse(
                format!(r#"{{"state":"working","ttl_seconds":{bad}}}"#).as_bytes()
            )
            .is_none());
        }
        for s in [
            "idle",
            "flee",
            "thinking",
            "working",
            "needs_approval",
            "interrupted",
            "error",
            "done",
        ] {
            assert_eq!(
                Event::parse(format!(r#"{{"state":"{s}","ttl_seconds":2.375}}"#).as_bytes())
                    .unwrap()
                    .ttl,
                2375
            );
        }
        for bad in [
            r#"{"source":"preview","state":"working"}"#,
            r#"{"state":"unknown"}"#,
            r#"{"state":"working","hwnd":"0x100000000"}"#,
            r#"{"state":"working","pid":-1}"#,
            r#"{"state":"working","session":"bad / id"}"#,
        ] {
            assert!(Event::parse(bad.as_bytes()).is_none());
        }
        assert_eq!(detail(&"🐱".repeat(90)).chars().count(), 80);
    }
    #[test]
    fn codex_caption_and_activity_have_separate_lifetimes() {
        let mut board = Board::default();
        board.push(Event::signal("codex", "working").unwrap(), 0);
        let active = board.latest(0).unwrap();
        assert_eq!(active.label_until, 5_500);
        assert_eq!(active.until, 300_000);
        let working = board.latest(5_501).unwrap();
        assert_eq!(working.event.state.clip, "working");
        assert!(working.label_until < 5_501);
        assert!(board.latest(300_000).is_none());

        // A stop notification can arrive well after the working event expires.
        let elapsed = 47 * 60_000;
        board.push(Event::signal("codex", "done").unwrap(), elapsed);
        let done = board.latest(elapsed).unwrap();
        assert_eq!(done.event.state.id, "done");
        assert!(done.label_until > elapsed);
        assert!(board.latest(elapsed + 4_000).is_none());
    }

    #[test]
    fn priority_expiry_and_clear() {
        let mut b = Board::default();
        b.push(Event::signal("claude", "working").unwrap(), 0);
        b.push(
            Event::parse(
                br#"{"source":"claude","state":"needs_approval","session":"2","ttl_seconds":1}"#,
            )
            .unwrap(),
            1,
        );
        assert_eq!(b.latest(1000).unwrap().event.state.id, "needs_approval");
        assert_eq!(b.latest(1001).unwrap().event.state.id, "working");
        b.push(Event::signal("preview", "done").unwrap(), 1010);
        assert_eq!(b.latest(1010).unwrap().event.source, "preview");
        assert_eq!(b.latest(5410).unwrap().event.state.id, "working");
        b.push(
            Event::parse(br#"{"source":"other","state":"error"}"#).unwrap(),
            5500,
        );
        assert_eq!(b.latest(5500).unwrap().event.state.id, "error");
        b.clear_http();
        assert_eq!(b.latest(5501).unwrap().event.source, "claude");
        b.push(Event::signal("claude", "idle").unwrap(), 5600);
        assert!(b.latest(5600).is_none());
    }
    #[test]
    fn bounded_and_stable() {
        let mut b = Board::default();
        for i in 0..50 {
            b.push(Event::signal(&i.to_string(), "working").unwrap(), i);
        }
        assert_eq!(b.slots.len(), 48);
        assert_eq!(b.latest(100).unwrap().event.source, "2");
        b.push(Event::signal("2", "editing").unwrap(), 101);
        assert_eq!(b.latest(101).unwrap().event.source, "2");
        b.push(Event::signal("low", "done").unwrap(), 102);
        assert!(!b.slots.iter().any(|a| a.event.source == "low"));
        assert!(b.latest(300102).is_none());
    }

    #[test]
    fn bubble_modes_respect_caption_expiry_and_activity_lifetime() {
        let mut board = Board::default();
        board.push(Event::signal("codex", "working").unwrap(), 0);
        let active = board.latest(0).unwrap();
        let caption_expiry = active.label_until;
        let expiry = active.until;
        assert!(active.bubble_visible(0, BubbleDuration::Temporary));
        assert!(!active.bubble_visible(caption_expiry, BubbleDuration::Temporary));
        assert!(active.bubble_visible(caption_expiry, BubbleDuration::WhileActive));
        assert!(active.bubble_visible(caption_expiry, BubbleDuration::AlwaysVisible));
        for mode in BubbleDuration::ALL {
            assert!(!active.bubble_visible(expiry, mode));
        }
        assert!(board.latest(expiry).is_none());
        assert!(BubbleDuration::AlwaysVisible.shows_idle());
        assert!(!BubbleDuration::Temporary.shows_idle());
        assert!(!BubbleDuration::WhileActive.shows_idle());
        assert_eq!(Activity::idle().event.state.id, "idle");
    }

    #[test]
    fn done_caption_is_bounded_independently_of_adapter_ttl() {
        for ttl in [5, 60] {
            let mut board = Board::default();
            let event = Event::parse(
                format!(r#"{{"state":"done","source":"codex","ttl_seconds":{ttl}}}"#).as_bytes(),
            )
            .unwrap();
            board.push(event.clone(), 0);
            assert_eq!(board.latest(0).unwrap().event.state.id, "done");
            board.push(event, 50);
            let done = board.latest(50).unwrap();
            assert_eq!(done.until, 50 + ttl * 1000);
            for mode in BubbleDuration::ALL {
                assert!(done.bubble_visible(3999, mode));
                assert!(!done.bubble_visible(4000, mode), "{mode:?}");
            }
        }
    }

    #[test]
    fn done_keeps_its_short_terminal_reaction_then_yields_to_idle() {
        let mut board = Board::default();
        board.push(Event::signal("codex", "working").unwrap(), 0);
        board.push(Event::signal("codex", "done").unwrap(), 1);
        let done = board.latest(1).unwrap();
        assert_eq!(done.event.state.id, "done");
        assert!(done.bubble_visible(4000, BubbleDuration::WhileActive));
        assert!(!done.bubble_visible(4001, BubbleDuration::WhileActive));
        assert!(board.latest(4001).is_none());
    }

    #[test]
    fn default_text_and_harness_details_remain_separate() {
        let mut board = Board::default();
        board.push(Event::signal("codex", "reviewing").unwrap(), 0);
        assert_eq!(
            board.latest(0).unwrap().bubble_message(),
            "Reviewing results…"
        );
        board.push(
            Event::parse(
                r#"{"source":"codex","state":"needs_approval","detail":"Confirm this step"}"#
                    .as_bytes(),
            )
            .unwrap(),
            1,
        );
        assert_eq!(
            board.latest(1).unwrap().bubble_message(),
            "Confirm this step"
        );
    }

    #[test]
    fn native_codex_permission_uses_neutral_text_with_existing_reaction_and_timing() {
        let mut board = Board::default();
        let wait = Event::signal("codex", "waiting").unwrap();
        assert_eq!(wait.state, state("needs_approval").unwrap());
        assert_eq!(wait.state.clip, "waiting");
        assert_eq!(wait.ttl, 120_000);
        board.push(wait, 100);
        let active = board.latest(100).unwrap();
        assert_eq!(active.label, "Codex  ·  Checking permissions");
        assert_eq!(active.bubble_message(), "Checking permissions…");
        assert_eq!(active.label_until, 18_100);
        assert_eq!(active.until, 120_100);

        board.push(Event::signal("codex", "running").unwrap(), 160);
        let progress = board.latest(160).unwrap();
        assert_eq!(progress.event.state.id, "running");
        assert_eq!(progress.bubble_message(), "Running a command…");
    }

    #[test]
    fn http_codex_and_native_claude_keep_approval_text() {
        for (event, agent) in [
            (
                Event::parse(br#"{"source":"codex","state":"needs_approval"}"#).unwrap(),
                "Codex",
            ),
            (Event::signal("claude", "waiting").unwrap(), "Claude Code"),
        ] {
            let mut board = Board::default();
            board.push(event, 0);
            let active = board.latest(0).unwrap();
            assert_eq!(active.label, format!("{agent}  ·  Needs approval"));
            assert_eq!(active.bubble_message(), "Needs approval");
        }
    }

    #[test]
    fn while_active_hides_on_interruption_and_idle_without_dropping_reactions() {
        let mut board = Board::default();
        board.push(Event::signal("codex", "working").unwrap(), 0);
        assert!(board
            .latest(1)
            .unwrap()
            .bubble_visible(1, BubbleDuration::WhileActive));
        board.push(Event::signal("codex", "interrupted").unwrap(), 2);
        let interrupted = board.latest(2).unwrap();
        assert!(!interrupted.bubble_visible(2, BubbleDuration::WhileActive));
        assert!(interrupted.bubble_visible(2, BubbleDuration::Temporary));
        assert_eq!(interrupted.event.state.clip, "interrupted");
        board.push(Event::signal("codex", "idle").unwrap(), 3);
        assert!(board.latest(3).is_none());
    }
}
