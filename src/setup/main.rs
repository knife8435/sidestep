#![cfg_attr(windows, windows_subsystem = "windows")]
//! Online per-user installer for a single, immutable release.
//! Verification commands never enter the interactive installation path.
#[path = "../download.rs"]
#[cfg(windows)]
mod download;
#[cfg(windows)]
mod payload;
#[path = "../restart.rs"]
#[cfg(windows)]
mod restart;
#[cfg(windows)]
mod stage;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod upgrade;

#[cfg(windows)]
use payload::{Pin, VerifiedExe};
#[cfg(windows)]
use std::{
    env,
    ffi::OsStr,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
};

#[cfg(windows)]
type Outcome<T> = Result<T, &'static str>;

#[cfg(windows)]
struct Transfer {
    data: Vec<u8>,
    received: Arc<AtomicUsize>,
}

#[cfg(windows)]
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

#[cfg(windows)]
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

#[cfg(windows)]
fn fetch(pin: Pin, received: Arc<AtomicUsize>) -> Outcome<VerifiedExe> {
    receive(pin, received, |size, dest| {
        download::fetch_release_exe(download::INSTALLED, size, dest)
    })
}

#[cfg(windows)]
fn interactive(parent: Option<&OsStr>) -> Outcome<()> {
    let pin = Pin::embedded()?;
    let size = pin.bytes;
    let existing = if let Some(pid) = parent {
        restart::wait_for_exit(pid)?;
        stage::local_app_data().and_then(upgrade::Installation::find)
    } else {
        None
    };
    let Some(desktop) =
        upgrade::desktop_choice(existing.as_ref(), stage::desktop_shortcut(), |available| {
            ui::confirm(size, available)
        })?
    else {
        return Ok(());
    };
    let received = Arc::<AtomicUsize>::default();
    let counter = Arc::clone(&received);
    // The worker only reads from GitHub and checks bytes in memory. Closing
    // the dialog exits without ever staging or installing the download.
    let download_pin = pin.clone();
    let transfer = thread::Builder::new()
        .spawn(move || fetch(download_pin, counter))
        .map_err(|_| "Unable to start the download. Close other apps and try again.")?;
    if !ui::progress(&transfer, &received, size)? {
        return Ok(());
    }
    let exe = transfer
        .join()
        .map_err(|_| "The download was interrupted. Please try again.")??;
    let stage = stage::Stage::prepare(exe)?;
    let code = stage.install(desktop && stage::desktop_shortcut().is_some())?;
    finish(
        code,
        || match existing {
            Some(previous) => previous.restart(&pin, |cmd| cmd.spawn().map(drop)),
            None => {
                ui::success(false);
                Ok(())
            }
        },
        ui::success,
    )
}

#[cfg(windows)]
fn finish(
    code: i32,
    installed: impl FnOnce() -> Outcome<()>,
    reboot: impl FnOnce(bool),
) -> Outcome<()> {
    match code {
        0 => return installed(),
        3010 | 1641 => reboot(true),
        1602 => (),
        1618 => return Err("Another installation is running. Wait for it to finish, then try again."),
        1638 => return Err("A different version of Sidestep is already installed. Check Installed apps in Windows Settings."),
        _ => return Err("Windows Installer could not complete the installation. Quit Sidestep, check for a newer installed version and try again."),
    }
    Ok(())
}

#[cfg(windows)]
fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [] => interactive(None).inspect_err(|message| ui::error(message)),
        [flag, pid] if flag == "--upgrade" => {
            interactive(Some(pid)).inspect_err(|message| ui::error(message))
        }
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
#[cfg(windows)]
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

    #[test]
    fn launch_only_after_completed_msi_transaction() {
        let no_launch = || panic!("unexpected app restart");
        let no_reboot = |_| panic!("unexpected reboot prompt");
        assert_eq!(finish(0, || Ok(()), no_reboot), Ok(()));
        assert_eq!(
            finish(0, || Err("launch failed"), no_reboot),
            Err("launch failed")
        );
        assert_eq!(finish(1602, no_launch, no_reboot), Ok(()));
        for code in [3010, 1641] {
            let mut prompted = false;
            finish(code, no_launch, |restart| prompted = restart).unwrap();
            assert!(prompted);
        }
        for code in [1603, 1618, 1638] {
            assert!(finish(code, no_launch, no_reboot).is_err());
        }
    }
}

#[cfg(not(windows))]
fn main() {}
