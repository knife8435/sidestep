//! An opt-in shortcut in the current user's Windows Startup folder.
//! The shortcut itself is the setting. Opening a copied profile cannot opt in.
use std::{
    env,
    ffi::{c_void, OsString},
    fs,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::{
    core::{w, IUnknown_Vtbl, GUID, HRESULT},
    Win32::{
        Storage::FileSystem::CopyFileW,
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
        UI::Shell::{
            FOLDERID_Startup, SHGetKnownFolderPath, ShellLink, KF_FLAG_DONT_VERIFY, SLGP_RAWPATH,
        },
    },
};

type Result<T> = std::result::Result<T, &'static str>;
const ERROR: &str = "Could not change the Windows Startup shortcut.";
const OCCUPIED: &str = "A different Sidestep shortcut exists in shell:startup. Check it first.";
const ARG: &str = "--startup";

pub struct Registration {
    directory: PathBuf,
    target: PathBuf,
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn from_wide(buffer: &[u16]) -> Result<OsString> {
    let n = buffer.iter().position(|c| *c == 0).ok_or(ERROR)?;
    Ok(OsString::from_wide(&buffer[..n]))
}

impl Registration {
    pub fn current() -> Result<Self> {
        let mut raw = null_mut();
        let directory = unsafe {
            let hr = SHGetKnownFolderPath(
                &FOLDERID_Startup,
                KF_FLAG_DONT_VERIFY as u32,
                null_mut(),
                &mut raw,
            );
            if hr < 0 || raw.is_null() {
                return Err(ERROR);
            }
            let mut len = 0;
            while *raw.add(len) != 0 {
                len += 1;
            }
            let path = OsString::from_wide(std::slice::from_raw_parts(raw, len));
            CoTaskMemFree(raw.cast());
            PathBuf::from(path)
        };
        Ok(Self {
            directory,
            target: env::current_exe().map_err(|_| ERROR)?,
        })
    }

    #[cfg(test)]
    pub fn isolated(directory: PathBuf, target: PathBuf) -> Self {
        Self { directory, target }
    }

    fn path(&self) -> PathBuf {
        self.directory.join("Sidestep.lnk")
    }

    pub fn enabled(&self) -> Result<bool> {
        let path = self.path();
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Ok(meta) if meta.is_file() && meta.len() <= 1024 * 1024 => (),
            _ => return Err(OCCUPIED),
        }
        if !Link::matches(&path, &self.target).unwrap_or(false) {
            return Err(OCCUPIED);
        }
        Ok(true)
    }

    pub fn set(&self, enable: bool) -> Result<()> {
        if self.enabled()? == enable {
            return Ok(());
        }
        let dest = self.path();
        if enable {
            fs::create_dir_all(&self.directory).map_err(|_| ERROR)?;
            // Build and reopen the link outside Startup. CopyFileW's
            // fail-if-exists flag protects a shortcut created in the meantime.
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let temp = env::temp_dir().join(format!(
                "Sidestep-link-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&temp).map_err(|_| ERROR)?;
            let link = temp.join("Sidestep.lnk");
            let created = Link::write(&link, &self.target).and_then(|_| {
                if Link::matches(&link, &self.target)?
                    && unsafe { CopyFileW(wide(&link).as_ptr(), wide(&dest).as_ptr(), 1) } != 0
                {
                    Ok(())
                } else {
                    Err(ERROR)
                }
            });
            let _ = fs::remove_file(link);
            let _ = fs::remove_dir(temp);
            created?;
        } else {
            // enabled() checked both the exact target and our startup argument.
            fs::remove_file(&dest).map_err(|_| ERROR)?;
        }
        if self.enabled()? != enable {
            return Err(ERROR);
        }
        Ok(())
    }
}

// windows-sys exposes the shell-link class but represents COM objects as
// void pointers. Keep only the IShellLinkW and IPersistFile slots used here.
// The caller owns an STA for the lifetime of these two interface references.
type Raw = *mut c_void;
type TextSetter = unsafe extern "system" fn(Raw, *const u16) -> HRESULT;
#[repr(C)]
struct ShellTable {
    unknown: IUnknown_Vtbl,
    get_path: unsafe extern "system" fn(Raw, *mut u16, i32, Raw, u32) -> HRESULT,
    id_list_and_get_description: [usize; 3],
    set_description: TextSetter,
    get_working_directory: usize,
    set_working_directory: TextSetter,
    get_arguments: unsafe extern "system" fn(Raw, *mut u16, i32) -> HRESULT,
    set_arguments: TextSetter,
    hotkey_showcmd_icon_relative_and_resolve: [usize; 8],
    set_path: TextSetter,
}
#[repr(C)]
struct FileTable {
    unknown: IUnknown_Vtbl,
    class_id_and_dirty: [usize; 2],
    load: unsafe extern "system" fn(Raw, *const u16, u32) -> HRESULT,
    save: unsafe extern "system" fn(Raw, *const u16, i32) -> HRESULT,
}

struct Interface(Raw);
impl Drop for Interface {
    fn drop(&mut self) {
        unsafe {
            let table = *self.0.cast::<*const IUnknown_Vtbl>();
            ((*table).Release)(self.0);
        }
    }
}

struct Link {
    shell: Interface,
    file: Interface,
}

impl Link {
    fn new() -> Result<Self> {
        const SHELL: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
        const FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
        let mut out = null_mut();
        unsafe {
            if CoCreateInstance(
                &ShellLink,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &SHELL,
                &mut out,
            ) < 0
            {
                return Err(ERROR);
            }
            let shell = Interface(out);
            let table = *shell.0.cast::<*const IUnknown_Vtbl>();
            if ((*table).QueryInterface)(shell.0, &FILE, &mut out) < 0 {
                return Err(ERROR);
            }
            Ok(Self {
                shell,
                file: Interface(out),
            })
        }
    }

    fn tables(&self) -> (&ShellTable, &FileTable) {
        unsafe {
            (
                &**self.shell.0.cast::<*const ShellTable>(),
                &**self.file.0.cast::<*const FileTable>(),
            )
        }
    }

    fn write(path: &Path, exe: &Path) -> Result<()> {
        let link = Self::new()?;
        let (shell, file) = link.tables();
        let obj = link.shell.0;
        let parent = exe.parent().ok_or(ERROR)?;
        unsafe {
            if (shell.set_path)(obj, wide(exe).as_ptr()) < 0
                || (shell.set_arguments)(obj, w!("--startup")) < 0
                || (shell.set_working_directory)(obj, wide(parent).as_ptr()) < 0
                || (shell.set_description)(obj, w!("Sidestep")) < 0
                || (file.save)(link.file.0, wide(path).as_ptr(), 1) < 0
            {
                return Err(ERROR);
            }
        }
        Ok(())
    }

    fn matches(path: &Path, exe: &Path) -> Result<bool> {
        let link = Self::new()?;
        let (shell, file) = link.tables();
        let obj = link.shell.0;
        let mut target = [0u16; 32768];
        let mut args = [0u16; 260];
        // Do not ask the shell to resolve missing targets or open a dialog.
        unsafe {
            if (file.load)(link.file.0, wide(path).as_ptr(), 0) < 0
                || (shell.get_path)(
                    obj,
                    target.as_mut_ptr(),
                    target.len() as i32,
                    null_mut(),
                    SLGP_RAWPATH as u32,
                ) != 0
                || (shell.get_arguments)(obj, args.as_mut_ptr(), args.len() as i32) < 0
            {
                return Err(ERROR);
            }
        }
        Ok(from_wide(&target)?.eq_ignore_ascii_case(exe.as_os_str()) && from_wide(&args)? == ARG)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_shortcut_roundtrip_uses_only_an_isolated_startup_directory() {
        let _ole = crate::native::Apartment::start().unwrap();
        let root = crate::test_directory("startup");
        let folder = root.join("Pip é 測試");
        fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("Sidestep Portable.exe");
        fs::write(&exe, b"fixture").unwrap();
        let startup = root.join("Test Startup");
        let reg = Registration::isolated(startup.clone(), exe.clone());
        assert!(!reg.enabled().unwrap());
        assert!(!startup.exists());
        reg.set(true).unwrap();
        reg.set(true).unwrap();
        assert!(reg.enabled().unwrap());
        let after_restart = Registration::isolated(startup.clone(), exe);
        assert!(after_restart.enabled().unwrap());
        let other = Registration::isolated(startup, env::current_exe().unwrap());
        assert_eq!(other.set(false), Err(OCCUPIED));
        assert_eq!(other.set(true), Err(OCCUPIED));
        assert!(after_restart.enabled().unwrap());
        after_restart.set(false).unwrap();
        assert!(!reg.enabled().unwrap());
        assert!(!reg.path().exists());
        fs::write(reg.path(), b"foreign shortcut").unwrap();
        assert_eq!(reg.set(true), Err(OCCUPIED));
        assert_eq!(reg.set(false), Err(OCCUPIED));
        assert_eq!(fs::read(reg.path()).unwrap(), b"foreign shortcut");
        fs::remove_dir_all(root).unwrap();
    }
}
