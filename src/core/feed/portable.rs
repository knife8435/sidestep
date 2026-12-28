//! Loopback listener for hosts without the WinSock event transport.
use super::{Admission, Message, WakeCallback};
use std::{
    io,
    net::TcpListener,
    sync::mpsc::{self, Sender, SyncSender},
    thread::{self, JoinHandle},
    time::Duration,
};

pub(super) type Guard = ();

pub(super) struct Listener {
    stop: Sender<()>,
    worker: Option<JoinHandle<()>>,
}

// A client can disappear while queued for accept. This cancels only that
// connection. Keep the listening socket available for the next local event.
fn retry_accept(kind: io::ErrorKind) -> bool {
    matches!(
        kind,
        io::ErrorKind::Interrupted
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
    )
}

pub(super) fn listen(
    port: u16,
    tx: SyncSender<Message>,
    wake: WakeCallback,
) -> io::Result<(u16, Listener)> {
    let socket = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))?;
    let port = socket.local_addr()?.port();
    socket.set_nonblocking(true)?;
    let (stop, stopped) = mpsc::channel();
    let mut service = Admission::new(port, tx, wake, ());
    let worker = thread::Builder::new()
        .name("state-listener".into())
        .spawn(move || {
            while stopped.try_recv().is_err() {
                match socket.accept() {
                    Ok((stream, _)) => {
                        if service.has_capacity() && stream.set_nonblocking(false).is_ok() {
                            service.dispatch(stream);
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        if stopped.recv_timeout(Duration::from_millis(50)).is_ok() {
                            break;
                        }
                    }
                    Err(e) if retry_accept(e.kind()) => continue,
                    Err(_) => break,
                }
            }
        })?;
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
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::retry_accept;
    use std::io::ErrorKind;

    #[test]
    fn transient_accept_failures_retry_without_spinning_on_idle_or_fatal_errors() {
        for error in [
            ErrorKind::Interrupted,
            ErrorKind::ConnectionAborted,
            ErrorKind::ConnectionReset,
        ] {
            assert!(retry_accept(error), "{error:?}");
        }
        for error in [
            ErrorKind::WouldBlock,
            ErrorKind::PermissionDenied,
            ErrorKind::InvalidInput,
        ] {
            assert!(!retry_accept(error), "{error:?}");
        }
    }
}
