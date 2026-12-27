//! Loopback-only, bounded, one-request-per-connection JSON listener.
//! Each bind has its own queue. Replacing the listener also drops any stale
//! messages queued by that instance, including results from slow clients.
use crate::activity::Event;
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    mem::{size_of, zeroed},
    net::{TcpListener, TcpStream},
    os::windows::io::{AsRawSocket, FromRawSocket},
    ptr::null,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{HANDLE, HWND},
    Networking::WinSock as ws,
    UI::WindowsAndMessaging::PostMessageW,
};

pub fn endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}/state")
}
const BAD: &str = "400 Bad Request";
const TIMEOUT: &str = "408 Request Timeout";
type Response<T> = Result<T, &'static str>;

fn read(stream: &mut TcpStream, buf: &mut [u8], start: Instant) -> Response<usize> {
    let left = Duration::from_secs(3)
        .checked_sub(start.elapsed())
        .ok_or(TIMEOUT)?;
    stream
        .set_read_timeout(Some(left.min(Duration::from_millis(1800))))
        .map_err(|_| TIMEOUT)?;
    match stream.read(buf) {
        Ok(0) => Err(BAD),
        Ok(n) => Ok(n),
        Err(_) => Err(TIMEOUT),
    }
}
fn request(stream: &mut TcpStream, port: u16) -> Response<Event> {
    let start = Instant::now();
    let mut buf = [0_u8; 8192];
    let mut total = 0;
    let end = loop {
        if total == buf.len() {
            return Err("431 Request Header Fields Too Large");
        }
        let search = total.saturating_sub(3);
        total += read(stream, &mut buf[total..], start)?;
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
        n += read(stream, &mut buf[n..size], start)?;
    }
    Event::parse(&buf[..size]).ok_or(BAD)
}

struct Dispatch {
    port: u16,
    tx: SyncSender<(Instant, Event)>,
    wake: usize,
    message: u32,
    active: AtomicUsize,
    _winsock: Winsock,
}
impl Dispatch {
    fn serve(&self, mut stream: TcpStream, allowed: bool) {
        let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));
        let status = if !allowed {
            "429 Too Many Requests"
        } else {
            match request(&mut stream, self.port) {
                Err(e) => e,
                Ok(event) => {
                    if self.tx.try_send((Instant::now(), event)).is_ok() {
                        if self.wake != 0 {
                            // No heap pointers cross the window boundary.
                            unsafe {
                                PostMessageW(self.wake as HWND, self.message, 0, 0);
                            }
                        }
                        "200 OK"
                    } else {
                        "503 Service Unavailable"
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

fn error() -> io::Error {
    io::Error::from_raw_os_error(unsafe { ws::WSAGetLastError() })
}
struct Winsock;
impl Winsock {
    fn start() -> io::Result<Self> {
        let code = unsafe { ws::WSAStartup(0x202, &mut zeroed()) };
        if code == 0 {
            Ok(Self)
        } else {
            Err(io::Error::from_raw_os_error(code))
        }
    }
}
impl Drop for Winsock {
    fn drop(&mut self) {
        unsafe {
            ws::WSACleanup();
        }
    }
}
struct Wake(ws::WSAEVENT);
impl Wake {
    fn new() -> io::Result<Self> {
        let event = unsafe { ws::WSACreateEvent() };
        if event == ws::WSA_INVALID_EVENT {
            Err(error())
        } else {
            Ok(Self(event))
        }
    }
}
impl Drop for Wake {
    fn drop(&mut self) {
        unsafe {
            ws::WSACloseEvent(self.0);
        }
    }
}

fn bind(port: u16, ready: &Wake) -> io::Result<TcpListener> {
    // The TcpListener owns the socket from creation. Disable address sharing
    // before binding and wake on FD_ACCEPT instead of polling when idle.
    unsafe {
        let s = ws::WSASocketW(
            ws::AF_INET as i32,
            ws::SOCK_STREAM,
            ws::IPPROTO_TCP,
            null(),
            0,
            ws::WSA_FLAG_NO_HANDLE_INHERIT | ws::WSA_FLAG_OVERLAPPED,
        );
        if s == ws::INVALID_SOCKET {
            return Err(error());
        }
        let listener = TcpListener::from_raw_socket(s as _);
        let addr = ws::SOCKADDR_IN {
            sin_family: ws::AF_INET,
            sin_port: port.to_be(),
            sin_addr: ws::IN_ADDR {
                S_un: ws::IN_ADDR_0 {
                    S_addr: u32::from_ne_bytes([127, 0, 0, 1]),
                },
            },
            sin_zero: [0; 8],
        };
        if ws::setsockopt(
            s,
            ws::SOL_SOCKET,
            ws::SO_EXCLUSIVEADDRUSE,
            1i32.to_ne_bytes().as_ptr(),
            4,
        ) != 0
            || ws::bind(
                s,
                (&addr as *const ws::SOCKADDR_IN).cast(),
                size_of::<ws::SOCKADDR_IN>() as i32,
            ) != 0
            || ws::listen(s, 8) != 0
            || ws::WSAEventSelect(s, ready.0, ws::FD_ACCEPT as i32) != 0
        {
            return Err(error());
        }
        Ok(listener)
    }
}
fn accept(socket: TcpListener, ready: Wake, stop: ws::WSAEVENT, service: Arc<Dispatch>) {
    let waits = [stop as HANDLE, ready.0 as HANDLE];
    let (mut last, mut count) = (0, 0);
    loop {
        // This worker owns ready. Drop signals stop and joins us before closing it.
        if unsafe { ws::WSAWaitForMultipleEvents(2, waits.as_ptr(), 0, ws::WSA_INFINITE, 0) } != 1 {
            break;
        }
        let mut events = unsafe { zeroed() };
        if unsafe { ws::WSAEnumNetworkEvents(socket.as_raw_socket() as _, ready.0, &mut events) }
            != 0
        {
            break;
        }
        let Ok((client, _)) = socket.accept() else {
            continue;
        };
        if service.active.load(Ordering::Relaxed) >= 6 {
            continue;
        }
        if unsafe { ws::WSAEventSelect(client.as_raw_socket() as _, 0, 0) } != 0
            || client.set_nonblocking(false).is_err()
        {
            continue;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if now != last {
            last = now;
            count = 0;
        }
        count += 1;
        let target = service.clone();
        service.active.fetch_add(1, Ordering::Relaxed);
        if thread::Builder::new()
            .name("state-client".into())
            .spawn(move || {
                target.serve(client, count <= 40);
                target.active.fetch_sub(1, Ordering::Relaxed);
            })
            .is_err()
        {
            service.active.fetch_sub(1, Ordering::Relaxed);
        }
    }
}
pub struct Feed {
    pub rx: Receiver<(Instant, Event)>,
    stop: Wake,
    worker: Option<JoinHandle<()>>,
    #[cfg(test)]
    port: u16,
}
impl Feed {
    pub fn open(port: u16, window: HWND, message: u32) -> io::Result<Self> {
        let winsock = Winsock::start()?;
        let ready = Wake::new()?;
        let stop = Wake::new()?;
        let end = stop.0;
        let socket = bind(port, &ready)?;
        let port = socket.local_addr()?.port();
        let (tx, rx) = mpsc::sync_channel(96);
        let service = Arc::new(Dispatch {
            port,
            tx,
            wake: window as usize,
            message,
            active: AtomicUsize::new(0),
            _winsock: winsock,
        });
        let worker = thread::Builder::new()
            .name("state-listener".into())
            .spawn(move || accept(socket, ready, end, service))?;
        Ok(Self {
            rx,
            stop,
            worker: Some(worker),
            #[cfg(test)]
            port,
        })
    }
}
impl Drop for Feed {
    fn drop(&mut self) {
        unsafe {
            ws::WSASetEvent(self.stop.0);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;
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
    #[test]
    fn get_state_is_not_a_status_query() {
        let feed = Feed::open(0, null_mut(), 0).unwrap();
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
        let feed = Feed::open(0, null_mut(), 0).unwrap();
        let port = feed.port;
        assert!(Feed::open(port, null_mut(), 0).is_err());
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
        let reopened = Feed::open(port, null_mut(), 0).unwrap();
        assert_eq!(reopened.port, port);
    }
}
