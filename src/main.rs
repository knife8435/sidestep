#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod accessibility;
#[cfg(windows)]
mod activity;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod app_rules;
#[cfg(windows)]
mod apply;
#[cfg(windows)]
mod battery;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod dashboard;
#[cfg(windows)]
mod dialogs;
#[cfg(windows)]
mod download;
#[cfg(windows)]
mod feed;
#[cfg(windows)]
mod fullscreen;
#[cfg(windows)]
mod hooks;
#[cfg(windows)]
mod hotkeys;
#[cfg(windows)]
mod layer;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod motion;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod petdex;
mod platform;
#[cfg(windows)]
mod position;
#[cfg(windows)]
mod restart;
#[cfg(windows)]
mod sprite_color;
#[cfg(windows)]
mod sprites;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod update;

// Windows can return the same timestamp to multiple test threads. Give
// each observer a separate directory, even on coarse system clocks.
#[cfg(all(test, windows))]
fn test_directory(label: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("Sidestep-{label}-{}-{id}", std::process::id()));
        match std::fs::create_dir(&path) {
            Ok(()) => return path,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("Cannot create test directory {path:?}: {e}"),
        }
    }
}

#[cfg(windows)]
use std::{env, path::Path, process::ExitCode, ptr::null_mut};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK};

#[cfg(windows)]
fn start() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [flag, pid] = args.as_slice() {
        if flag.to_string_lossy().eq_ignore_ascii_case("--restart") {
            restart::wait_for_exit(pid)?;
        }
    }
    // Signals work with the HTTP service off and never start a desktop pet.
    if args
        .first()
        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("--signal"))
    {
        if let [_, agent, state] = args.as_slice() {
            native::signal(
                &agent.to_string_lossy().to_ascii_lowercase(),
                &state.to_string_lossy().to_ascii_lowercase(),
            );
        }
        return Ok(());
    }
    if args
        .first()
        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("--codex-event"))
    {
        if args.len() == 1 {
            if let Some(signal) = sidestep_core::codex::signal(std::io::stdin().lock()) {
                native::signal("codex", signal);
            }
        }
        return Ok(());
    }
    // The per-user MSI invokes this only during an explicit uninstall.
    // Never open another window or touch another copy's shortcut.
    if matches!(args.as_slice(), [flag] if flag.to_string_lossy().eq_ignore_ascii_case("--remove-startup"))
    {
        if let Ok(_sta) = native::Apartment::start() {
            if let Ok(entry) = startup::Registration::current() {
                let _ = entry.set(false);
            }
        }
        return Ok(());
    }
    let at_sign_in = matches!(args.as_slice(), [flag] if flag.to_string_lossy().eq_ignore_ascii_case("--startup"));
    let Some(_single) = native::Instance::acquire(at_sign_in)? else {
        return Ok(());
    };
    let _sta = native::Apartment::start()?;
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let root = config::data_root(
        exe.parent()
            .ok_or("Cannot locate the Sidestep directory.")?,
    )?;
    let mut app = app::App::new(root)?;
    if let Some(first) = args.first().filter(|_| !at_sign_in) {
        if first == "--settings" {
            app.show();
        } else if Path::new(first).exists() {
            app.show();
            app.import(Path::new(first));
        }
    }
    app.run()
}
#[cfg(windows)]
fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            dialogs::message(
                null_mut(),
                "Sidestep",
                &sidestep_core::i18n::format(
                    "Sidestep could not start.\r\n\r\n{error}",
                    &[("error", sidestep_core::i18n::tr(&error))],
                ),
                MB_OK | MB_ICONWARNING,
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    match platform::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Sidestep: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
