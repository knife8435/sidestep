#![windows_subsystem = "windows"]

mod accessibility;
mod activity;
mod app;
mod app_rules;
mod apply;
mod battery;
mod capture;
mod config;
mod dashboard;
mod dialogs;
mod download;
mod feed;
mod fullscreen;
mod hooks;
mod hotkeys;
mod layer;
mod menu;
mod motion;
mod native;
mod petdex;
mod position;
mod restart;
mod sprite_color;
mod sprites;
mod startup;
mod update;

// Windows can return the same timestamp to multiple test threads. Give
// each observer a separate directory, even on coarse system clocks.
#[cfg(test)]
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

use std::{env, path::Path, process::ExitCode, ptr::null_mut};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK};

fn start() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [flag, pid] = args.as_slice() {
        if flag == "--restart" {
            restart::wait_for_exit(pid)?;
        }
    }
    // Signals work with the HTTP service off and never start a desktop pet.
    if args.first().is_some_and(|s| s == "--signal") {
        if let [_, agent, state] = args.as_slice() {
            native::signal(&agent.to_string_lossy(), &state.to_string_lossy());
        }
        return Ok(());
    }
    // The per-user MSI invokes this only during an explicit uninstall.
    // Never open another window or touch another copy's shortcut.
    if matches!(args.as_slice(), [flag] if flag == "--remove-startup") {
        if let Ok(_sta) = native::Apartment::start() {
            if let Ok(entry) = startup::Registration::current() {
                let _ = entry.set(false);
            }
        }
        return Ok(());
    }
    let at_sign_in = matches!(args.as_slice(), [flag] if flag == "--startup");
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
fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            dialogs::message(
                null_mut(),
                "Sidestep",
                &format!("Sidestep could not start.\r\n\r\n{error}"),
                MB_OK | MB_ICONWARNING,
            );
            ExitCode::FAILURE
        }
    }
}
