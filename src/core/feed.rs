//! Loopback-only, bounded, one-request-per-connection JSON listener.
//! Each bind owns its queue and uses a callback to wake the platform UI.
use crate::activity::Event;
use std::{
    collections::{HashMap, VecDeque},
    io::{self, Read, Write},
    net::TcpStream,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(not(windows))]
#[path = "feed/portable.rs"]
mod transport;
#[cfg(windows)]
#[path = "feed/windows.rs"]
mod transport;

type Message = (Instant, Event);
type WakeCallback = Box<dyn Fn() + Send + Sync>;

pub fn endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}/state")
}
const BAD: &str = "400 Bad Request";
const TIMEOUT: &str = "408 Request Timeout";
const UNAVAILABLE: &str = "503 Service Unavailable";
const PER_SECOND: u32 = 40;
const REQUEST_BUDGET: Duration = Duration::from_secs(3);
type Response<T> = Result<T, &'static str>;

fn read(
    stream: &mut TcpStream,
    buf: &mut [u8],
    start: Instant,
    stopping: &AtomicBool,
) -> Response<usize> {
    // WinSock shutdown does not reliably wake a blocking recv. Poll only
    // during in-flight reads, preserving the idle and total request limits.
    let deadline = (start + REQUEST_BUDGET).min(Instant::now() + Duration::from_millis(1800));
    while !stopping.load(Ordering::Relaxed) {
        let left = deadline
            .checked_duration_since(Instant::now())
            .ok_or(TIMEOUT)?;
        stream
            .set_read_timeout(Some(left.min(Duration::from_millis(100))))
            .map_err(|_| TIMEOUT)?;
        match stream.read(buf) {
            Ok(0) => return Err(BAD),
            Ok(n) => return Ok(n),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue
            }
            Err(_) => return Err(TIMEOUT),
        }
    }
    Err(TIMEOUT)
}
fn request(
    stream: &mut TcpStream,
    port: u16,
    stopping: &AtomicBool,
    start: Instant,
) -> Response<Event> {
    let mut buf = [0_u8; 8192];
    let mut total = 0;
    let end = loop {
        if total == buf.len() {
            return Err("431 Request Header Fields Too Large");
        }
        let search = total.saturating_sub(3);
        total += read(stream, &mut buf[total..], start, stopping)?;
        if let Some(i) = buf[search..total].windows(4).position(|s| s == b"\r\n\r\n") {
            break search + i + 4;
        }
    };
    let mut lines = std::str::from_utf8(&buf[..end - 4])
        .map_err(|_| BAD)?
        .split("\r\n");
    if !matches!(
        lines.next(),
        Some("POST /state HTTP/1.1" | "POST /state HTTP/1.0")
    ) {
        return Err("404 Not Found");
    }
    let mut headers = HashMap::new();
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(BAD)?;
        let k = name.trim().to_ascii_lowercase();
        if k.is_empty() || headers.insert(k, value.trim()).is_some() {
            return Err(BAD);
        }
    }
    let host = headers.get("host").copied().unwrap_or_default();
    if !(host == format!("127.0.0.1:{port}")
        || host == format!("localhost:{port}")
        || (port == 80 && matches!(host, "127.0.0.1" | "localhost")))
        || headers.contains_key("origin")
        || headers.contains_key("sec-fetch-site")
    {
        return Err("403 Forbidden");
    }
    if !headers.get("content-type").is_some_and(|v| {
        v.split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case("application/json")
    }) {
        return Err("415 Unsupported Media Type");
    }
    let length = headers
        .get("content-length")
        .filter(|s| s.bytes().all(|c| c.is_ascii_digit()))
        .and_then(|s| s.parse::<usize>().ok());
    if headers.contains_key("transfer-encoding") || !matches!(length, Some(1..=8192)) {
        return Err("413 Payload Too Large");
    }
    let size = length.unwrap();
    let mut n = total - end;
    if n > size {
        return Err(BAD);
    }
    if n == 0 && headers.contains_key("expect") {
        stream
            .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
            .map_err(|_| BAD)?;
    }
    buf.copy_within(end..total, 0);
    while n < size {
        n += read(stream, &mut buf[n..size], start, stopping)?;
    }
    let mut event = Event::parse(&buf[..size]).ok_or(BAD)?;
    // Event::parse canonicalizes client aliases. Before handing anything to
    // the UI, retain only the fixed state/message pairs from adapters/hook.cjs
    // for these harnesses. Other local clients can supply public captions.
    if matches!(event.source.as_str(), "codex" | "claude")
        && !matches!(
            (event.source.as_str(), event.state.id, event.detail.as_str()),
            (_, "working", "Starting a turn" | "Using a tool")
                | (_, "thinking", "Reviewing the result")
                | ("codex", "thinking", "Planning the next step")
                | (_, "needs_approval", "Waiting for permission")
                | (_, "interrupted", "Turn cancelled")
                | (_, "error", "Request failed")
                | ("claude", "error", "Tool failed")
                | (_, "done", "Turn finished")
        )
    {
        event.detail = String::new();
    }
    Ok(event)
}

struct Delivery {
    tx: SyncSender<Message>,
    recent: VecDeque<(String, String, u64)>,
}
impl Delivery {
    // The UI truncates receipt times to milliseconds. Compare admission order
    // before enqueueing so even tied clocks cannot undo a newer update.
    fn enqueue(&mut self, order: u64, message: Message) -> Response<bool> {
        let event = &message.1;
        let previous = self
            .recent
            .iter()
            .position(|(source, session, _)| *source == event.source && *session == event.session);
        if previous.is_some_and(|i| self.recent[i].2 > order) {
            // Acknowledge a superseded status without waking the UI.
            return Ok(false);
        }
        let receipt = (event.source.clone(), event.session.clone(), order);
        self.tx.try_send(message).map_err(|_| UNAVAILABLE)?;
        // Keep only successfully queued receipts for the maximum number of
        // admissions during one read budget, including a crossed second.
        const LIMIT: usize = PER_SECOND as usize * (REQUEST_BUDGET.as_secs() as usize + 1);
        if let Some(i) = previous {
            self.recent.remove(i);
        } else if self.recent.len() == LIMIT {
            self.recent.pop_front();
        }
        self.recent.push_back(receipt);
        Ok(true)
    }
}

struct Dispatch {
    port: u16,
    delivery: Mutex<Delivery>,
    wake: WakeCallback,
    stopping: AtomicBool,
    _guard: transport::Guard,
}
impl Dispatch {
    fn serve(&self, mut stream: TcpStream, allowed: bool, accepted: Instant, order: u64) {
        let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));
        let status = if !allowed {
            "429 Too Many Requests"
        } else {
            match request(&mut stream, self.port, &self.stopping, accepted) {
                _ if self.stopping.load(Ordering::Relaxed) => return,
                Err(e) => e,
                Ok(event) => {
                    let queued = self
                        .delivery
                        .lock()
                        .map_err(|_| UNAVAILABLE)
                        .and_then(|mut delivery| delivery.enqueue(order, (accepted, event)));
                    match queued {
                        Ok(sent) => {
                            if sent {
                                (self.wake)();
                            }
                            "200 OK"
                        }
                        Err(status) => status,
                    }
                }
            }
        };
        let body = if status == "200 OK" {
            r#"{"ok":true}"#
        } else {
            r#"{"ok":false}"#
        };
        let _=write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len());
    }
}

struct Admission {
    service: Arc<Dispatch>,
    clients: Vec<thread::JoinHandle<()>>,
    second: u64,
    count: u32,
    order: u64,
}

impl Admission {
    fn new(
        port: u16,
        tx: SyncSender<Message>,
        wake: WakeCallback,
        guard: transport::Guard,
    ) -> Self {
        Self {
            service: Arc::new(Dispatch {
                port,
                delivery: Mutex::new(Delivery {
                    tx,
                    recent: VecDeque::new(),
                }),
                wake,
                stopping: AtomicBool::new(false),
                _guard: guard,
            }),
            clients: Vec::new(),
            second: 0,
            count: 0,
            order: 0,
        }
    }

    fn has_capacity(&mut self) -> bool {
        self.clients.retain(|worker| !worker.is_finished());
        self.clients.len() < 6
    }

    fn dispatch(&mut self, client: TcpStream) {
        // Record receipt on the single listener thread. A slow request body
        // must not make an older request look like a fresh activity.
        let accepted = Instant::now();
        self.order += 1;
        let order = self.order;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if now != self.second {
            self.second = now;
            self.count = 0;
        }
        self.count = self.count.saturating_add(1);
        let allowed = self.count <= PER_SECOND;
        let target = self.service.clone();
        if let Ok(worker) = thread::Builder::new()
            .name("state-client".into())
            .spawn(move || target.serve(client, allowed, accepted, order))
        {
            self.clients.push(worker);
        }
    }
}

impl Drop for Admission {
    fn drop(&mut self) {
        self.service.stopping.store(true, Ordering::Relaxed);
        for worker in self.clients.drain(..) {
            let _ = worker.join();
        }
    }
}

pub struct Feed {
    pub rx: Receiver<Message>,
    pub port: u16,
    _listener: transport::Listener,
}

impl Feed {
    /// Bind only to IPv4 loopback. A zero port asks the OS for an unused port.
    /// The optional UI wake-up work must be nonblocking and safe off-thread.
    pub fn open(port: u16, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(96);
        let (port, listener) = transport::listen(port, tx, Box::new(wake))?;
        Ok(Self {
            rx,
            port,
            _listener: listener,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_body_still_has_the_original_read_budget() {
        let feed = Feed::open(0, || {}).unwrap();
        let port = feed.port;
        let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let body = r#"{"state":"done"}"#;
        write!(socket, "POST /state HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",body.len()).unwrap();
        thread::sleep(Duration::from_millis(265));
        socket.write_all(body.as_bytes()).unwrap();
        let (_, ev) = feed.rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(ev.state.id, "done");
    }

    #[test]
    fn drop_closes_stalled_request_and_releases_callback_before_rebind() {
        let owner = Arc::new(());
        let guard = owner.clone();
        let feed = Feed::open(0, move || {
            let _ = &guard;
        })
        .unwrap();
        let port = feed.port;
        let socket = stall_body(port, r#"{"state":"working"}"#);
        let start = Instant::now();
        drop(feed);
        assert_eq!(Arc::strong_count(&owner), 1);
        assert!(start.elapsed() < Duration::from_secs(1));
        drop(socket);
        assert_eq!(Feed::open(port, || {}).unwrap().port, port);
    }

    fn exchange(port: u16, request: &str) -> String {
        let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // Send the small fixture together. A header-only rejection can close
        // the connection before a separate body write reaches the server.
        socket.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).unwrap();
        reply
    }
    fn send(port: u16, extra: &str, body: &str) -> String {
        exchange(port, &format!(
            "POST /state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json; charset=UTF-8\r\nContent-Length: {}\r\n{extra}\r\n{body}",
            body.len()
        ))
    }

    fn stall_body(port: u16, body: &str) -> TcpStream {
        let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(socket, "POST /state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nExpect: 100-continue\r\n\r\n", body.len()).unwrap();
        // The intermediate reply proves the worker accepted this request.
        let mut reply = [0; 25];
        socket.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"HTTP/1.1 100 Continue\r\n\r\n");
        socket
    }

    #[test]
    fn tied_timestamps_follow_admission_order_and_queue_failures_do_not_supersede() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut delivery = Delivery {
            tx,
            recent: VecDeque::new(),
        };
        let accepted = Instant::now();
        let message = |state| (accepted, Event::signal("codex", state).unwrap());
        assert_eq!(delivery.enqueue(1, message("working")), Ok(true));
        assert_eq!(delivery.enqueue(3, message("done")), Err(UNAVAILABLE));
        assert_eq!(rx.try_recv().unwrap().1.state.id, "working");
        assert_eq!(delivery.enqueue(2, message("thinking")), Ok(true));
        assert_eq!(rx.try_recv().unwrap().1.state.id, "thinking");
        assert_eq!(delivery.enqueue(4, message("idle")), Ok(true));
        assert_eq!(rx.try_recv().unwrap().1.state.id, "idle");
        assert_eq!(delivery.enqueue(3, message("done")), Ok(false));
        assert!(rx.try_recv().is_err());
    }

    fn finish_body(mut socket: TcpStream, body: &str) {
        socket.write_all(body.as_bytes()).unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
    }

    #[test]
    fn delayed_body_cannot_reopen_a_finished_or_cleared_session() {
        use crate::activity::Board;
        let feed = Feed::open(0, || {}).unwrap();
        for state in ["done", "idle"] {
            let start = Instant::now();
            let old = r#"{"source":"Codex CLI","session":"A","state":"working"}"#;
            let pending = stall_body(feed.port, old);
            let terminal = format!(r#"{{"source":"codex","session":"a","state":"{state}"}}"#);
            assert!(send(feed.port, "", &terminal).starts_with("HTTP/1.1 200 "));
            finish_body(pending, old);

            let mut board = Board::default();
            for (when, event) in feed.rx.try_iter() {
                board.push(
                    event,
                    when.saturating_duration_since(start).as_millis() as u64,
                );
            }
            let now = start.elapsed().as_millis() as u64;
            assert_eq!(
                board.latest(now).map(|a| a.event.state.id),
                (state == "done").then_some("done")
            );
            assert!(board.latest(now + 4000).is_none());
        }
    }

    #[test]
    fn other_sessions_and_bad_requests_do_not_cancel_an_earlier_body() {
        let feed = Feed::open(0, || {}).unwrap();
        let old = r#"{"session":"a","state":"working"}"#;
        let pending = stall_body(feed.port, old);
        let accepted_by = Instant::now();
        assert!(
            send(feed.port, "", r#"{"session":"b","state":"idle"}"#).starts_with("HTTP/1.1 200 ")
        );
        assert!(
            send(feed.port, "", r#"{"session":"a","state":"bad"}"#).starts_with("HTTP/1.1 400 ")
        );
        finish_body(pending, old);
        let (later, terminal) = feed.rx.try_recv().unwrap();
        let (earlier, active) = feed.rx.try_recv().unwrap();
        assert_eq!(terminal.session, "b");
        assert_eq!(active.session, "a");
        assert!(earlier <= accepted_by && accepted_by <= later);
        assert!(feed.rx.try_recv().is_err());
    }

    #[test]
    fn harness_spacing_variants_cannot_forward_private_detail() {
        let feed = Feed::open(0, || {}).unwrap();
        for (name, expected) in [
            ("Codex  Desktop", "codex"),
            ("CLAUDE  CODE", "claude"),
            ("Codex   CLI", "codex"),
            ("CodexDesktop", "codex"),
            ("CodexCLI", "codex"),
            ("ClaudeCode", "claude"),
            ("claude.code", "claude"),
            ("codex__desktop", "codex"),
        ] {
            let body = serde_json::json!({
                "source": name, "state": "running", "detail": "sentinel command"
            });
            assert!(send(feed.port, "", &body.to_string()).ends_with(r#"{"ok":true}"#));
            let (_, event) = feed.rx.recv_timeout(Duration::from_secs(1)).unwrap();
            assert!(event.detail.is_empty());
            assert_eq!(event.source, expected);
        }
    }

    #[test]
    fn harness_ingress_keeps_only_fixed_status_messages() {
        let feed = Feed::open(0, || {}).unwrap();
        let receive = |source, state, detail| {
            let body = format!(
                r#"{{
                "source": "{source}", "state": "{state}", "detail": "{detail}",
                "prompt": "sentinel", "command": "sentinel", "file_path": "sentinel",
                "reasoning": "sentinel"
            }}"#
            );
            assert!(send(feed.port, "", &body).ends_with(r#"{"ok":true}"#));
            let (_, event) = feed.rx.recv_timeout(Duration::from_secs(1)).unwrap();
            assert!(!format!("{event:?}").contains("sentinel"));
            event.detail
        };
        for source in [
            "codex",
            "Codex CLI",
            "codex_cli",
            "Codex Desktop",
            "codex_desktop",
            " CODEX-DESKTOP ",
            "claude",
            "Claude Code",
            "claude_code",
        ] {
            assert!(receive(source, "working", "sentinel").is_empty());
            assert!(receive(source, "working", "Starting a turn sentinel").is_empty());
            assert!(receive(source, "working", "Turn finished").is_empty());
        }
        for (source, state, detail) in [
            ("codex", "working", "Starting a turn"),
            ("Claude Code", "working", "Using a tool"),
            ("codex_cli", "thinking", "Reviewing the result"),
            ("Codex Desktop", "thinking", "Planning the next step"),
            ("claude", "needs_approval", "Waiting for permission"),
            ("codex", "interrupted", "Turn cancelled"),
            ("claude", "error", "Request failed"),
            ("claude", "error", "Tool failed"),
            ("codex", "done", "Turn finished"),
            ("build", "done", "Custom message 🐾"),
        ] {
            assert_eq!(receive(source, state, detail), detail);
        }
    }

    #[test]
    fn get_state_is_not_a_status_query() {
        let feed = Feed::open(0, || {}).unwrap();
        let port = feed.port;
        let reply = exchange(
            port,
            &format!("GET /state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        );
        assert!(reply.starts_with("HTTP/1.1 404 "));
        assert!(reply.ends_with(r#"{"ok":false}"#));
        assert!(feed.rx.try_recv().is_err());
    }
    #[test]
    fn http_cycle_and_conflict() {
        let feed = Feed::open(0, || {}).unwrap();
        let port = feed.port;
        assert!(Feed::open(port, || {}).is_err());
        for name in [
            "thinking",
            "working",
            "flee",
            "needs_approval",
            "interrupted",
            "done",
            "error",
            "idle",
        ] {
            let reply = send(
                port,
                "",
                &format!(r#"{{"source":"example","state":"{name}","ttl_seconds":0.03}}"#),
            );
            assert!(reply.ends_with(r#"{"ok":true}"#), "{reply}");
            let (_, ev) = feed.rx.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(ev.state.id, name);
            assert_eq!(ev.ttl, 30);
        }
        for (header, code) in [
            ("Origin: null\r\n", "403"),
            ("Sec-Fetch-Site: none\r\n", "403"),
            ("Host: localhost\r\n", "400"),
            ("Transfer-Encoding: chunked\r\n", "413"),
        ] {
            assert!(send(port, header, r#"{"state":"working"}"#)
                .starts_with(&format!("HTTP/1.1 {code}")));
        }
        assert!(send(port, "", "[]").starts_with("HTTP/1.1 400"));
        assert!(feed.rx.try_recv().is_err());
        drop(feed);
        let reopened = Feed::open(port, || {}).unwrap();
        assert_eq!(reopened.port, port);
    }
}
