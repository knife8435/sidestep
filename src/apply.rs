//! Last step of a confirmed GitHub update. The process chooses its own
//! destination and restart arguments. No command shell or downloaded script.
use crate::{config, update::Verified};
use std::{
    env,
    fs::{self, OpenOptions},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
    process::Command,
};
use windows_sys::Win32::Storage::FileSystem::{
    MoveFileExW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ, MOVEFILE_WRITE_THROUGH,
};

type Outcome = Result<(), &'static str>;
const LAYOUT: &str = "Sidestep’s location or installation mode changed. Restart and try again.";
const LOCKED: &str =
    "Cannot replace the portable app. Check folder permissions and close other copies.";
const RECOVER: &str =
    "Could not restore the app. Recover previous.bak from this release’s updates folder.";

pub fn start(package: &Verified) -> Outcome {
    let exe = env::current_exe().map_err(|_| LAYOUT)?;
    apply_to(&exe, package, |path, flag| {
        Command::new(path)
            .current_dir(path.parent().ok_or(LAYOUT)?)
            .arg(flag)
            .arg(std::process::id().to_string())
            .spawn()
            .map(|_| ())
            .map_err(|_| "Could not launch the update. The previous version is still installed.")
    })
}

fn plain(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}

// Never overwrite a previous backup or fall back to copy-and-delete across
// volumes. Both renames stay on the portable drive.
fn move_new(from: &Path, to: &Path) -> bool {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    unsafe {
        MoveFileExW(
            wide(from).as_ptr(),
            wide(to).as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        ) != 0
    }
}

fn apply_to(
    exe: &Path,
    package: &Verified,
    launch: impl FnOnce(&Path, &str) -> Outcome,
) -> Outcome {
    let dir = exe.parent().ok_or(LAYOUT)?;
    if package.portable != config::portable(dir) {
        return Err(LAYOUT);
    }
    let source = package.open()?;
    if !package.portable {
        // Hold the verified installer open without write/delete sharing
        // through CreateProcess. Setup owns its own MSI, payload and restart.
        return launch(&package.path, "--upgrade");
    }

    let data = dir.join("data");
    let release = data.join("updates").join(&package.version);
    if package.path.parent() != Some(&release) || !plain(&data) || !plain(exe) || !exe.is_file() {
        return Err(LAYOUT);
    }
    // Windows allows a running image to be renamed, but not overwritten.
    // Keep the old bytes for recovery and keep the existing name for hooks,
    // the Startup shortcut and the portable profile. Never move data itself.
    let backup = release.join("previous.bak");
    if !move_new(exe, &backup) {
        return Err(LOCKED);
    }
    drop(source);
    if !move_new(&package.path, exe) {
        return Err(if move_new(&backup, exe) {
            LOCKED
        } else {
            RECOVER
        });
    }
    let result = (|| {
        if !plain(exe) {
            return Err(LAYOUT);
        }
        let mut lock = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(exe)
            .map_err(|_| LOCKED)?;
        package.verify_file(&mut lock)?;
        launch(exe, "--restart")
    })();
    if result.is_err() && fs::rename(&backup, exe).is_err() {
        return Err(RECOVER);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::{exe_fixture, FILENAME, SETUP_FILENAME};
    use sha2::{Digest, Sha256};
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };

    fn fixture(dir: &Path, portable: bool, bytes: &[u8]) -> (PathBuf, Verified) {
        let name = if portable { FILENAME } else { SETUP_FILENAME };
        let version = crate::update::next_version();
        let folder = dir.join("data/updates").join(&version);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        fs::write(&path, bytes).unwrap();
        let exe = dir.join("Pip portable 測試.exe");
        fs::write(&exe, b"original").unwrap();
        fs::write(dir.join("data/preferences.json"), b"keep").unwrap();
        fs::write(dir.join("Sidestep.portable"), []).unwrap();
        if !portable {
            fs::write(dir.join("Sidestep.installed"), b"Sidestep installed").unwrap();
        }
        (
            exe,
            Verified {
                path,
                version,
                portable,
                size: bytes.len(),
                sha256: format!("{:x}", Sha256::digest(bytes)),
            },
        )
    }

    #[test]
    fn verified_setup_launches_only_the_installer() {
        let dir = crate::test_directory("setup-update");
        let (exe, package) = fixture(&dir, false, &exe_fixture());
        apply_to(&exe, &package, |path, flag| {
            assert_eq!(path, package.path);
            assert_eq!(flag, "--upgrade");
            assert!(fs::write(path, b"tampered").is_err());
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"original");
        fs::write(&package.path, b"changed").unwrap();
        assert!(apply_to(&exe, &package, |_, _| panic!("ran changed installer")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn portable_checksum_and_failed_launch_leave_old_exe_and_profile() {
        let dir = crate::test_directory("portable-rollback");
        let bytes = exe_fixture();
        let (exe, package) = fixture(&dir, true, &bytes);
        let mut altered = bytes.clone();
        altered[53] ^= 1;
        fs::write(&package.path, altered).unwrap();
        assert!(apply_to(&exe, &package, |_, _| panic!("ran corrupt update")).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"original");
        fs::write(&package.path, &bytes).unwrap();
        let backup = package.path.with_file_name("previous.bak");
        fs::write(&backup, b"prior recovery").unwrap();
        assert_eq!(apply_to(&exe, &package, |_, _| unreachable!()), Err(LOCKED));
        assert_eq!(fs::read(&backup).unwrap(), b"prior recovery");
        fs::remove_file(&backup).unwrap();
        let result = apply_to(&exe, &package, |target, flag| {
            assert_eq!(flag, "--restart");
            assert_eq!(target, exe);
            assert_eq!(fs::read(target).unwrap(), bytes);
            assert!(fs::write(target, b"tampered").is_err());
            Err("launch failed")
        });
        assert_eq!(result, Err("launch failed"));
        assert_eq!(fs::read(&exe).unwrap(), b"original");
        assert_eq!(
            fs::read(dir.join("data/preferences.json")).unwrap(),
            b"keep"
        );
        assert!(dir.join("Sidestep.portable").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    // Use local copies of this test harness, never downloaded code. Exercise
    // the actual Windows image lock and parent exit wait without starting an
    // overlay, claiming global keys or opening a real profile.
    #[test]
    fn running_portable_can_replace_and_restart_in_place() {
        const CHILD: &str = "SIDESTEP_TEST_RESTART_PID";
        let me = env::current_exe().unwrap();
        let name = "apply::tests::running_portable_can_replace_and_restart_in_place";
        let run = |path: &Path, pid: u32| {
            Command::new(path)
                .args(["--exact", name])
                .env(CHILD, pid.to_string())
                .spawn()
                .unwrap()
        };
        if let Some(pid) = env::var_os(CHILD) {
            let dir = me.parent().unwrap();
            assert!(dir.starts_with(env::temp_dir()));
            assert!(dir.join("Sidestep.portable").is_file());
            if pid != "0" {
                crate::restart::wait_for_exit(&pid).unwrap();
                fs::write(dir.join("restarted"), []).unwrap();
                return;
            }
            let version = crate::update::next_version();
            let path = dir.join("data/updates").join(&version).join(FILENAME);
            let bytes = fs::read(&path).unwrap();
            let package = Verified {
                path,
                version,
                portable: true,
                size: bytes.len(),
                sha256: format!("{:x}", Sha256::digest(&bytes)),
            };
            apply_to(&me, &package, |path, flag| {
                assert_eq!(flag, "--restart");
                drop(run(path, std::process::id()));
                Ok(())
            })
            .unwrap();
            return;
        }
        let dir = crate::test_directory("running-update");
        let bytes = fs::read(&me).unwrap();
        let (exe, package) = fixture(&dir, true, &bytes);
        // Distinct, harmless overlay bytes distinguish the old test binary.
        let mut old = bytes.clone();
        old.extend_from_slice(b"old");
        fs::write(&exe, &old).unwrap();
        let output = run(&exe, 0).wait().unwrap();
        assert!(output.success());
        let until = Instant::now() + Duration::from_secs(8);
        while !dir.join("restarted").is_file() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(dir.join("restarted").is_file());
        assert_eq!(fs::read(&exe).unwrap().len(), bytes.len());
        assert_eq!(
            fs::read(package.path.with_file_name("previous.bak"))
                .unwrap()
                .len(),
            old.len()
        );
        assert_eq!(
            fs::read(dir.join("data/preferences.json")).unwrap(),
            b"keep"
        );
        assert!(dir.join("Sidestep.portable").is_file());
        while fs::remove_dir_all(&dir).is_err() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
