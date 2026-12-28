//! Windows accepts socket events without polling an idle listener.
use super::{Admission, Message, WakeCallback};
use std::{
    io,
    mem::{size_of, zeroed},
    net::TcpListener,
    os::windows::io::{AsRawSocket, FromRawSocket},
    ptr::null,
    sync::mpsc::SyncSender,
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{Foundation::HANDLE, Networking::WinSock as ws};

fn error() -> io::Error {
    io::Error::from_raw_os_error(unsafe { ws::WSAGetLastError() })
}
pub(super) struct Guard;
impl Guard {
    fn start() -> io::Result<Self> {
        let code = unsafe { ws::WSAStartup(0x202, &mut zeroed()) };
        if code == 0 {
            Ok(Self)
        } else {
            Err(io::Error::from_raw_os_error(code))
        }
    }
}
impl Drop for Guard {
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
fn accept(socket: TcpListener, ready: Wake, stop: ws::WSAEVENT, mut service: Admission) {
    let waits = [stop as HANDLE, ready.0 as HANDLE];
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
        if !service.has_capacity() {
            continue;
        }
        if unsafe { ws::WSAEventSelect(client.as_raw_socket() as _, 0, 0) } != 0
            || client.set_nonblocking(false).is_err()
        {
            continue;
        }
        service.dispatch(client);
    }
}

pub(super) struct Listener {
    stop: Wake,
    worker: Option<JoinHandle<()>>,
}

pub(super) fn listen(
    port: u16,
    tx: SyncSender<Message>,
    wake: WakeCallback,
) -> io::Result<(u16, Listener)> {
    let winsock = Guard::start()?;
    let ready = Wake::new()?;
    let stop = Wake::new()?;
    let end = stop.0;
    let socket = bind(port, &ready)?;
    let port = socket.local_addr()?.port();
    let service = Admission::new(port, tx, wake, winsock);
    let worker = thread::Builder::new()
        .name("state-listener".into())
        .spawn(move || accept(socket, ready, end, service))?;
    Ok((
        port,
        Listener {
            stop,
            worker: Some(worker),
        },
    ))
}

impl Drop for Listener {
    fn drop(&mut self) {
        unsafe {
            ws::WSASetEvent(self.stop.0);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
