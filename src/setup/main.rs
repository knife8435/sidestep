#![windows_subsystem = "windows"]
//! Online per-user installer for a single, immutable release.
//! Verification commands never enter the interactive installation path.
#[path = "../download.rs"]
mod download;
mod payload;
mod stage;
mod ui;

use payload::{Pin, VerifiedExe};
use std::{
    env,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
};

type Outcome<T> = Result<T, &'static str>;

struct Transfer {
    data: Vec<u8>,
    received: Arc<AtomicUsize>,
}

impl Write for Transfer {
    fn write(&mut self, chunk: &[u8]) -> io::Result<usize> {
        self.data.extend_from_slice(chunk);
        self.received.store(self.data.len(), Ordering::Relaxed);
        Ok(chunk.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn receive(
    pin: Pin,
    received: Arc<AtomicUsize>,
    fetch: impl FnOnce(usize, &mut Transfer) -> Outcome<()>,
) -> Outcome<VerifiedExe> {
    let mut transfer = Transfer {
        data: Vec::with_capacity(pin.bytes),
        received,
    };
    fetch(pin.bytes, &mut transfer).map_err(|_| "Setup could not download Sidestep from github.com/knife8435/sidestep. Check your connection and make sure the matching portable EXE is available. Nothing was installed.")?;
    pin.verify(transfer.data)
}

fn fetch(pin: Pin, received: Arc<AtomicUsize>) -> Outcome<VerifiedExe> {
    receive(pin, received, |size, dest| {
        download::fetch_release_exe(download::INSTALLED, size, dest)
    })
}

fn interactive() -> Outcome<()> {
    let pin = Pin::embedded()?;
    let size = pin.bytes;
    let Some(desktop) = ui::confirm(size, stage::desktop_available())? else {
        return Ok(());
    };
    let received = Arc::<AtomicUsize>::default();
    let counter = Arc::clone(&received);
    // The worker only reads from GitHub and checks bytes in memory. Closing
    // the dialog exits without ever staging or installing the download.
    let transfer = thread::Builder::new()
        .spawn(move || fetch(pin, counter))
        .map_err(|_| "Unable to start the download. Close other apps and try again.")?;
    if !ui::progress(&transfer, &received, size)? {
        return Ok(());
    }
    let exe = transfer
        .join()
        .map_err(|_| "The download was interrupted. Please try again.")??;
    let stage = stage::Stage::prepare(exe)?;
    match stage.install(desktop && stage::desktop_available())? {
        0 => ui::success(false),
        3010 => ui::success(true),
        1602 => (),
        1618 => return Err("Another installation is running. Wait for it to finish, then try again."),
        1638 => return Err("A different version of Sidestep is already installed. Check Installed apps in Windows Settings."),
        _ => return Err("Windows Installer could not complete the installation. Quit Sidestep, check for a newer installed version and try again."),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [] => interactive().inspect_err(|message| ui::error(message)),
        [flag, path] if flag == "--verify-package" => Pin::embedded()
            .and_then(|pin| pin.local(Path::new(path)))
            .and_then(stage::Stage::prepare)
            .map(drop),
        [flag] if flag == "--verify-download" => Pin::embedded()
            .and_then(|pin| fetch(pin, Arc::default()))
            .and_then(stage::Stage::prepare)
            .map(drop),
        _ => return ExitCode::from(2),
    };
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Read,
        net::TcpListener,
        time::{Duration, Instant},
    };

    #[test]
    fn loopback_download_verifies_progress_and_rejects_wrong_bytes() {
        for mode in ["valid", "bad-hash", "truncated", "missing", "oversize"] {
            let (pin, mut data) = payload::fixture();
            let size = pin.bytes;
            let socket = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/release.exe", socket.local_addr().unwrap());
            let server = thread::spawn(move || {
                socket.set_nonblocking(true).unwrap();
                let deadline = Instant::now() + Duration::from_secs(8);
                let (mut stream, _) = loop {
                    match socket.accept() {
                        Ok(pair) => break pair,
                        Err(e)
                            if e.kind() == io::ErrorKind::WouldBlock
                                && Instant::now() < deadline =>
                        {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(e) => panic!("Loopback connection failed: {e}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                let mut buf = [0u8; 4096];
                assert!(stream.read(&mut buf).unwrap() > 0);
                let status = if mode == "missing" {
                    "404 Not Found"
                } else {
                    "200 OK"
                };
                let count = size + usize::from(mode == "oversize");
                if mode == "bad-hash" {
                    data[9] ^= 1;
                }
                if mode == "truncated" {
                    data.pop();
                }
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {count}\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
                let _ = stream.write_all(&data);
            });
            let received = Arc::<AtomicUsize>::default();
            let result = receive(pin, received.clone(), |limit, dest| {
                download::Endpoint::parse(&url).unwrap().get(limit, dest)
            });
            server.join().unwrap();
            if mode == "valid" {
                assert_eq!(result.unwrap().bytes(), download::exe_fixture());
                assert_eq!(received.load(Ordering::Relaxed), size);
            } else {
                assert!(result.is_err(), "{mode}");
            }
        }
    }
}
