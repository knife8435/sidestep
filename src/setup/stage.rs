//! Short-lived, private source directory for the Windows Installer transaction.
use crate::{
    payload::{VerifiedExe, MSI},
    Outcome,
};
use std::{
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::{
    core::{w, GUID},
    Win32::{
        Storage::FileSystem::FILE_SHARE_READ,
        System::{
            ApplicationInstallationAndServicing::{MsiLocateComponentW, INSTALLSTATE_LOCAL},
            Com::CoCreateGuid,
            SystemInformation::GetSystemDirectoryW,
        },
        UI::Shell::{
            SHGetFolderPathW, CSIDL_COMMON_DESKTOPDIRECTORY, CSIDL_DESKTOPDIRECTORY,
            SHGFP_TYPE_CURRENT,
        },
    },
};

const WRITE_ERROR: &str = "Setup could not prepare the temporary installation files. Check your free disk space and try again.";
const START_ERROR: &str =
    "Windows Installer could not start. Check that the Windows Installer service is available.";

pub struct Stage {
    root: PathBuf,
    locks: Vec<File>,
}

// The optional desktop link is named Sidestep.lnk. Don't claim a shortcut
// owned by a previous edition. The component ID matches scripts/setup-msi.ps1.
pub fn desktop_available() -> bool {
    let mut buf = [0u16; 260];
    let mut count = buf.len() as u32;
    let ours = unsafe {
        MsiLocateComponentW(
            w!("{A57DDAA8-6C8F-471E-B924-BBFF700A2FAC}"),
            buf.as_mut_ptr(),
            &mut count,
        )
    } == INSTALLSTATE_LOCAL;
    for folder in [CSIDL_DESKTOPDIRECTORY, CSIDL_COMMON_DESKTOPDIRECTORY] {
        if unsafe {
            SHGetFolderPathW(
                std::ptr::null_mut(),
                folder as i32,
                std::ptr::null_mut(),
                SHGFP_TYPE_CURRENT as u32,
                buf.as_mut_ptr(),
            )
        } != 0
        {
            return false;
        }
        let len = buf.iter().position(|c| *c == 0).unwrap_or_default();
        let path = PathBuf::from(OsString::from_wide(&buf[..len])).join("Sidestep.lnk");
        if len == 0
            || (path.try_exists().unwrap_or(true) && !(ours && folder == CSIDL_DESKTOPDIRECTORY))
        {
            return false;
        }
    }
    true
}

fn write_file(path: &Path, bytes: &[u8]) -> io::Result<File> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);

    // Keep the confirmed source open for reading throughout the transaction.
    let mut lock = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    let mut buf = [0u8; 32768];
    for chunk in bytes.chunks(buf.len()) {
        lock.read_exact(&mut buf[..chunk.len()])?;
        if &buf[..chunk.len()] != chunk {
            return Err(io::Error::other("Source file changed"));
        }
    }
    if lock.read(&mut buf)? != 0 {
        return Err(io::Error::other("Source file changed"));
    }
    Ok(lock)
}

impl Stage {
    pub fn prepare(exe: VerifiedExe) -> Outcome<Self> {
        Self::new(exe, MSI).map_err(|_| WRITE_ERROR)
    }

    fn new(exe: VerifiedExe, database: &[u8]) -> io::Result<Self> {
        let mut id = GUID::from_u128(0);
        if unsafe { CoCreateGuid(&mut id) } < 0 {
            return Err(io::Error::other("Could not allocate setup directory"));
        }
        let root = env::temp_dir().join(format!(
            "Sidestep-{:08x}{:04x}{:04x}{:016x}",
            id.data1,
            id.data2,
            id.data3,
            u64::from_be_bytes(id.data4)
        ));
        fs::create_dir(&root)?;
        let mut stage = Self {
            root,
            locks: Vec::new(),
        };
        // All names and the marker originate in Setup, never in a response.
        for (name, data) in [
            ("Sidestep.exe", exe.bytes()),
            ("Sidestep.installed", b"Sidestep installed"),
            ("Sidestep.msi", database),
        ] {
            stage.locks.push(write_file(&stage.root.join(name), data)?);
        }
        Ok(stage)
    }

    fn command(&self, desktop: bool) -> Outcome<Command> {
        // Resolve Windows Installer directly, independent of the working
        // directory, PATH, file associations or the current command shell.
        let mut system = [0u16; 32768];
        let n = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
        if n == 0 || n >= system.len() {
            return Err(START_ERROR);
        }
        let dir = PathBuf::from(OsString::from_wide(&system[..n]));
        let mut cmd = Command::new(dir.join("msiexec.exe"));
        cmd.current_dir(dir)
            .arg("/i")
            .arg(self.root.join("Sidestep.msi"))
            .args(["/passive", "/norestart"]);
        if desktop {
            cmd.arg("DESKTOPSHORTCUT=1");
        }
        Ok(cmd)
    }

    pub fn install(&self, desktop: bool) -> Outcome<i32> {
        self.command(desktop)?
            .status()
            .map_err(|_| START_ERROR)?
            .code()
            .ok_or(START_ERROR)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.locks.clear();
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_layout_source_locks_command_and_cleanup() {
        let (pin, data) = crate::payload::fixture();
        let stage = Stage::new(pin.verify(data.clone()).unwrap(), b"test database").unwrap();
        let root = stage.root.clone();
        assert_eq!(fs::read(root.join("Sidestep.exe")).unwrap(), data);
        assert_eq!(
            fs::read(root.join("Sidestep.installed")).unwrap(),
            b"Sidestep installed"
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        assert!(root.join("Sidestep.msi").exists());
        assert!(!root.join("Sidestep.portable").exists());
        assert!(fs::write(root.join("Sidestep.exe"), b"changed").is_err());
        assert!(fs::remove_file(root.join("Sidestep.installed")).is_err());
        for desktop in [false, true] {
            let cmd = stage.command(desktop).unwrap();
            let exe = Path::new(cmd.get_program());
            assert!(exe.is_absolute() && exe.ends_with("msiexec.exe") && exe.is_file());
            let args = cmd.get_args().collect::<Vec<_>>();
            assert_eq!(args[1], root.join("Sidestep.msi").as_os_str());
            assert_eq!(args.iter().any(|s| *s == "DESKTOPSHORTCUT=1"), desktop);
            assert!(!args.iter().any(|s| *s == "/quiet"));
        }
        drop(stage);
        assert!(!root.exists());
    }
}
