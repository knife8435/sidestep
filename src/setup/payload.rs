//! Only a ZIP pinned into this version of Setup may reach Windows Installer.
use crate::download::{INSTALLED, ZIP_LIMIT};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

const BAD_BUILD: &str = "This copy of Setup has no valid release information. Download Setup again from the Sidestep release page.";
const MISMATCH: &str = "The download did not match this version of Sidestep. Nothing was installed. Download Setup again from the same GitHub release.";
const UNPACK_LIMIT: u64 = 128 * 1024 * 1024;
const MARKER: &str = "Sidestep.portable";
pub const MSI: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/Sidestep.msi"));

pub type Files = Vec<(String, Vec<u8>)>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    version: String,
    pub bytes: usize,
    sha256: String,
    files: BTreeMap<String, String>,
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn safe_path(name: &str) -> bool {
    !name.eq_ignore_ascii_case("Sidestep.msi")
        && name.len() <= 128
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.ends_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                && !matches!(
                    part.split('.')
                        .next()
                        .unwrap_or_default()
                        .to_ascii_uppercase()
                        .as_str(),
                    "CON"
                        | "PRN"
                        | "AUX"
                        | "NUL"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                )
        })
}

impl Pin {
    pub fn embedded() -> Result<Self, &'static str> {
        if !MSI.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
            return Err(BAD_BUILD);
        }
        let text = include_bytes!(concat!(env!("OUT_DIR"), "/payload.json"));
        serde_json::from_slice::<Self>(text)
            .map_err(|_| BAD_BUILD)?
            .validate()
    }

    fn validate(self) -> Result<Self, &'static str> {
        let mut unique = HashSet::new();
        if self.version != INSTALLED
            || !(22..=ZIP_LIMIT).contains(&self.bytes)
            || !valid_digest(&self.sha256)
            || self.files.len() > 128
            || !self.files.contains_key("Sidestep.exe")
            || !self.files.contains_key(MARKER)
            || !self.files.iter().all(|(name, hash)| {
                safe_path(name) && unique.insert(name.to_ascii_lowercase()) && valid_digest(hash)
            })
        {
            return Err(BAD_BUILD);
        }
        Ok(self)
    }

    pub fn local(&self, path: &Path) -> Result<Files, &'static str> {
        let mut data = Vec::with_capacity(self.bytes);
        File::open(path)
            .and_then(|f| f.take(self.bytes as u64 + 1).read_to_end(&mut data))
            .map_err(|_| "Cannot read the specified ZIP.")?;
        self.verify(&data)
    }

    pub fn verify(&self, data: &[u8]) -> Result<Files, &'static str> {
        if data.len() != self.bytes || digest(data) != self.sha256 {
            return Err(MISMATCH);
        }
        let mut zip = ZipArchive::new(Cursor::new(data)).map_err(|_| MISMATCH)?;
        if zip.len() != self.files.len() {
            return Err(MISMATCH);
        }
        let mut remaining = UNPACK_LIMIT;
        let mut files = Vec::with_capacity(zip.len());
        let mut seen = HashSet::new();
        for i in 0..zip.len() {
            let entry = zip.by_index(i).map_err(|_| MISMATCH)?;
            let name = entry.name().to_owned();
            let expected = self.files.get(&name).ok_or(MISMATCH)?;
            let size = entry.size();
            if !entry.is_file()
                || entry.is_symlink()
                || size == 0
                || size > remaining
                || entry.name_raw() != name.as_bytes()
                || !seen.insert(name.clone())
            {
                return Err(MISMATCH);
            }
            let mut body = Vec::with_capacity(size as usize);
            entry
                .take(size + 1)
                .read_to_end(&mut body)
                .map_err(|_| MISMATCH)?;
            if body.len() as u64 != size || &digest(&body) != expected {
                return Err(MISMATCH);
            }
            remaining -= size;
            // The same archive is also offered as a portable download.
            // Installed copies must use the user's AppData profile.
            if name != MARKER {
                files.push((name, body));
            }
        }
        Ok(files)
    }
}

#[cfg(test)]
pub fn fixture() -> (Pin, Vec<u8>) {
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    let mut files = BTreeMap::new();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("Sidestep.exe", &b"MZ-test"[..]),
        (MARKER, b"portable"),
        ("docs/USAGE.md", b"usage"),
    ] {
        files.insert(name.to_owned(), digest(bytes));
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    let data = zip.finish().unwrap().into_inner();
    let pin = Pin {
        version: INSTALLED.to_owned(),
        bytes: data.len(),
        sha256: digest(&data),
        files,
    }
    .validate()
    .unwrap();
    (pin, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_release_is_accepted() {
        let (mut pin, mut data) = fixture();
        let entries = pin.verify(&data).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|(name, _)| name != MARKER));
        assert!(pin.verify(&data[1..]).is_err());
        data[5] ^= 1;
        assert!(pin.verify(&data).is_err());
        data[5] ^= 1;
        pin.files.insert("Sidestep.exe".into(), digest(b"bogus"));
        assert!(pin.verify(&data).is_err());
        pin.files.remove("Sidestep.exe");
        assert!(pin.verify(&data).is_err());
        assert!(pin.validate().is_err());
    }

    #[test]
    fn reject_unsafe_names_case_collisions_and_mismatched_builds() {
        for name in [
            "",
            ".",
            "..",
            "/absolute",
            "../run",
            "a//b",
            "c:/bar",
            "aux.txt",
            r"foo\bar.exe",
            "docs/name.",
            "LPT4",
            "file:ads",
            "Sidestep.msi",
            "sidestep.EXE",
        ] {
            let (mut pin, _) = fixture();
            pin.files.insert(name.into(), digest(b"unexpected"));
            assert!(pin.validate().is_err(), "accepted {name}");
        }
        let (mut pin, _) = fixture();
        pin.version = "0.0.0".to_string();
        assert!(pin.validate().is_err());
    }
}
