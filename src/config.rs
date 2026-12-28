//! Windows data-directory policy for the installed and portable binaries.
pub use sidestep_core::config::{Preferences, Profile, Save};
use std::{
    env,
    path::{Path, PathBuf},
};

pub fn portable(exe_dir: &Path) -> bool {
    // Setup installs the same bytes as the portable download. Its marker
    // takes priority, even if a portable marker survived a manual upgrade.
    !exe_dir.join("Sidestep.installed").is_file()
        && (cfg!(feature = "standalone") || exe_dir.join("Sidestep.portable").is_file())
}
pub fn data_root(exe_dir: &Path) -> Result<PathBuf, String> {
    if portable(exe_dir) {
        Ok(exe_dir.join("data"))
    } else {
        env::var_os("LOCALAPPDATA")
            .filter(|d| !d.is_empty())
            .map(|d| PathBuf::from(d).join("Sidestep-Rust"))
            .ok_or_else(|| "Could not locate Local AppData.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn standalone_uses_local_data_without_marker() {
        let dir = crate::test_directory("portable");
        let local = dir.join("data");
        if cfg!(feature = "standalone") {
            assert_eq!(data_root(&dir).unwrap(), local);
        } else if let Some(base) = env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty()) {
            assert_eq!(
                data_root(&dir).unwrap(),
                PathBuf::from(base).join("Sidestep-Rust")
            );
        } else {
            assert!(data_root(&dir).is_err());
        }
        fs::write(dir.join("Sidestep.portable"), "").unwrap();
        assert_eq!(data_root(&dir).unwrap(), local);
        assert!(!local.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn setup_marker_selects_appdata_for_the_same_executable() {
        let dir = crate::test_directory("installed");
        let installed = dir.join("Sidestep.installed");
        fs::write(&installed, b"Sidestep installed").unwrap();
        let expected = env::var_os("LOCALAPPDATA")
            .filter(|d| !d.is_empty())
            .map(|base| PathBuf::from(base).join("Sidestep-Rust"));
        assert_eq!(data_root(&dir).ok(), expected);
        fs::write(dir.join("Sidestep.portable"), "").unwrap();
        assert_eq!(data_root(&dir).ok(), expected);
        fs::remove_file(installed).unwrap();
        assert_eq!(data_root(&dir).unwrap(), dir.join("data"));
        fs::remove_dir_all(dir).unwrap();
    }
}
