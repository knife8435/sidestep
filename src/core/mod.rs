pub mod activity;
pub mod app_rules;
pub mod cadence;
pub mod codex;
pub mod colors;
pub mod config;
pub mod feed;
pub mod hotkeys;
pub mod i18n;
pub mod manifest;
pub mod motion;
pub mod placement;
pub mod platform;
pub mod sprite_color;

// Isolate filesystem fixtures from the user's settings and other test runs.
#[cfg(test)]
fn test_directory(label: &str) -> std::path::PathBuf {
    use std::{
        fs, io,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "Sidestep-core-{label}-{}-{serial}",
            std::process::id()
        ));
        match fs::create_dir(&path) {
            Ok(()) => return path,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("Cannot create test directory {path:?}: {e}"),
        }
    }
}
