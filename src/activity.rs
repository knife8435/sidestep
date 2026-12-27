//! The local event contract and 48-slot activity board, independent of Win32.
use serde_json::Value;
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
        "preview" => "Preview",
        "other" | "" => "Agent",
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
        "reviewing" => ("reviewing", "Reviewing", "review", 3, 300000),
        "needs_approval" | "waiting" | "approval" | "needs_input" => {
            ("needs_approval", "Needs approval", "waiting", 6, 120000)
        }
        "interrupted" => ("interrupted", "Interrupted", "interrupted", 5, 6500),
        "flee" => ("flee", "Moving aside", "flee", 4, 1500),
        "working" | "busy" => ("working", "Working", "working", 4, 300000),
        "done" | "complete" | "success" => ("done", "Done", "done", 2, 4000),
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
    pub fn signal(source: &str, name: &str) -> Option<Self> {
        let state = state(name)?;
        Some(Self {
            source: source.into(),
            session: String::new(),
            state,
            detail: String::new(),
            ttl: state.duration,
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
        source = match source.as_str() {
            "claude-code" | "claude_code" => "claude".into(),
            "codex-cli" | "codex_cli" => "codex".into(),
            "gemini-cli" | "gemini_cli" => "gemini".into(),
            _ => source,
        };
        let session = field("session", "")?.trim().to_ascii_lowercase();
        if source == "preview" || !key(&source) || (!session.is_empty() && !key(&session)) {
            return None;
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
    priority: i32,
}
#[derive(Default)]
pub struct Board {
    slots: Vec<Activity>,
    order: u64,
    top: Option<u64>,
}
impl Board {
    pub fn push(&mut self, ev: Event, now: u64) {
        self.slots.retain(|a| a.until > now);
        let existing = self
            .slots
            .iter()
            .position(|a| a.event.source == ev.source && a.event.session == ev.session);
        if ev.state.id == "idle" {
            if let Some(i) = existing {
                self.slots.remove(i);
            }
            return;
        }
        let preview = ev.source == "preview";
        let priority = if preview { 7 } else { ev.state.priority };
        let until = now + if preview { 4400 } else { ev.ttl };
        let approval = ev.state.id == "needs_approval";
        let mut retain_top = false;
        if let Some(i) = existing {
            let old = &mut self.slots[i];
            retain_top = self.top == Some(old.order);
            // Coalesce rapid repeats and keep queued sources in place. Once
            // the active caption fades, a new prompt needs a fresh display.
            if !preview
                && !approval
                && (!retain_top || now < old.label_until)
                && old.event.state == ev.state
                && old.event.detail == ev.detail
                && old.event.http == ev.http
            {
                old.until = until;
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
        let label = format!("{}  ·  {}", agent(&ev.source), ev.state.action);
        self.slots.push(Activity {
            event: ev,
            label,
            priority,
            until,
            label_until: now + if approval { 18000 } else { 5500 },
            order: self.order,
        });
    }
    pub fn latest(&mut self, now: u64) -> Option<&Activity> {
        self.slots.retain(|a| a.until > now);
        let top = self.top;
        let best = self
            .slots
            .iter_mut()
            .min_by_key(|a| (-a.priority, Some(a.order) != top, a.order));
        self.top = best.as_ref().map(|a| a.order);
        if let Some(a) = best {
            if self.top != top {
                a.label_until = a.label_until.max(now + 4000);
            }
            Some(a)
        } else {
            None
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
}
