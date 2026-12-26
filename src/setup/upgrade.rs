//! In-app upgrades always use the per-user MSI target. The parent passes
//! only its process ID, never an executable path or restart command.
use crate::{download::windows_x64_exe, payload::Pin, stage::MARKER, Outcome};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ};

const NOT_VERIFIED: &str = "Setup could not verify the installed app. Sidestep was not restarted. Run the latest Setup from GitHub to repair it.";
const START_FAILED: &str =
    "Sidestep was updated but could not restart. Open it from the Start menu.";

pub struct Installation(PathBuf);

fn regular(path: &Path, directory: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && if directory { m.is_dir() } else { m.is_file() }
    })
}

fn lock(path: &Path) -> Option<File> {
    if !regular(path, false) {
        return None;
    }
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .ok()
}

impl Installation {
    pub fn find(local: PathBuf) -> Option<Self> {
        let existing = Self(local.join("Programs").join("Sidestep-Rust"));
        let (_marker, exe) = existing.files()?;
        let mut header = Vec::new();
        exe.take(32768).read_to_end(&mut header).ok()?;
        windows_x64_exe(&header).then_some(existing)
    }

    fn files(&self) -> Option<(File, File)> {
        if !self.0.is_absolute() || !regular(self.0.parent()?, true) || !regular(&self.0, true) {
            return None;
        }
        let mut marker = lock(&self.0.join("Sidestep.installed"))?;
        let mut bytes = [0; MARKER.len()];
        if marker.metadata().ok()?.len() != MARKER.len() as u64 {
            return None;
        }
        marker.read_exact(&mut bytes).ok()?;
        if bytes != MARKER {
            return None;
        }
        Some((marker, lock(&self.0.join("Sidestep.exe"))?))
    }

    pub fn restart(
        &self,
        pin: &Pin,
        launch: impl FnOnce(&mut Command) -> io::Result<()>,
    ) -> Outcome<()> {
        // Windows Installer has committed. Re-open the installed bytes and
        // hold both handles through CreateProcess, including after a repair.
        let (_marker, exe) = self.files().ok_or(NOT_VERIFIED)?;
        pin.read(&exe).map_err(|_| NOT_VERIFIED)?;
        let mut command = Command::new(self.0.join("Sidestep.exe"));
        launch(command.current_dir(&self.0)).map_err(|_| START_FAILED)
    }
}

pub fn desktop_choice(
    existing: Option<&Installation>,
    shortcut: Option<bool>,
    confirm: impl FnOnce(bool) -> Outcome<Option<bool>>,
) -> Outcome<Option<bool>> {
    if existing.is_some() {
        Ok(Some(shortcut.unwrap_or(false)))
    } else {
        confirm(shortcut.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_requires_installed_marker_and_preserves_desktop_choice() {
        let fixture = crate::stage::Stage::fixture();
        let local = fixture.directory();
        let target = local.join("Programs").join("Sidestep-Rust");
        let marker = target.join("Sidestep.installed");
        let exe = target.join("Sidestep.exe");
        fs::create_dir_all(&target).unwrap();
        assert!(Installation::find(local.to_owned()).is_none());
        fs::write(&exe, crate::download::exe_fixture()).unwrap();
        for bad in [
            b"".as_slice(),
            b"Sidestep installed\n",
            b"Other app marker!!",
        ] {
            fs::write(&marker, bad).unwrap();
            assert!(Installation::find(local.to_owned()).is_none());
        }
        fs::write(&marker, MARKER).unwrap();
        let existing = Installation::find(local.to_owned()).unwrap();
        for choice in [None, Some(false), Some(true)] {
            let saved = desktop_choice(Some(&existing), choice, |_| {
                panic!("duplicate confirmation")
            })
            .unwrap();
            assert_eq!(saved, Some(choice.unwrap_or(false)));
            let manual = desktop_choice(None, choice, |available| {
                assert_eq!(available, choice.is_some());
                Ok(None)
            })
            .unwrap();
            assert_eq!(manual, None);
        }
        fs::write(&exe, b"not an app").unwrap();
        assert!(Installation::find(local.to_owned()).is_none());
    }

    #[test]
    fn restart_checks_installed_bytes_and_locks_them_through_launch() {
        let fixture = crate::stage::Stage::fixture();
        let local = fixture.directory();
        let (pin, mut bytes) = crate::payload::fixture();
        let target = local.join("Programs").join("Sidestep-Rust");
        let marker = target.join("Sidestep.installed");
        let exe = target.join("Sidestep.exe");
        fs::create_dir_all(&target).unwrap();
        fs::write(&marker, MARKER).unwrap();
        fs::write(&exe, &bytes).unwrap();
        let existing = Installation::find(local.to_owned()).unwrap();
        existing
            .restart(&pin, |cmd| {
                assert_eq!(cmd.get_program(), exe);
                assert_eq!(cmd.get_args().count(), 0);
                assert_eq!(cmd.get_current_dir(), Some(target.as_path()));
                assert!(fs::write(&exe, b"changed").is_err());
                assert!(fs::remove_file(&marker).is_err());
                Ok(())
            })
            .unwrap();
        assert_eq!(
            existing.restart(&pin, |_| Err(io::Error::other("mock"))),
            Err(START_FAILED)
        );
        bytes[95] ^= 1;
        fs::write(&exe, bytes).unwrap();
        let never = |_: &mut Command| panic!("unexpected restart");
        assert_eq!(existing.restart(&pin, never), Err(NOT_VERIFIED));
        fs::remove_file(&marker).unwrap();
        assert_eq!(existing.restart(&pin, never), Err(NOT_VERIFIED));
    }
}
