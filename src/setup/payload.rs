//! Setup accepts only the exact Windows executable from its own release.
use crate::{
    download::{windows_x64_exe, EXE_LIMIT, EXE_MIN, INSTALLED},
    Outcome,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

const BAD_BUILD: &str = "This copy of Setup has no valid release information. Download Setup again from the Sidestep release page.";
const MISMATCH: &str = "The download did not match this version of Sidestep. Nothing was installed. Download Setup again from the same GitHub release.";
pub const MSI: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/Sidestep.msi"));

/// Staging accepts only verified bytes. The download never chooses a filename.
pub struct VerifiedExe(Vec<u8>);

impl VerifiedExe {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    version: String,
    pub bytes: usize,
    sha256: String,
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl Pin {
    pub fn embedded() -> Outcome<Self> {
        if !MSI.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
            return Err(BAD_BUILD);
        }
        let text = include_bytes!(concat!(env!("OUT_DIR"), "/payload.json"));
        serde_json::from_slice::<Self>(text)
            .map_err(|_| BAD_BUILD)?
            .validate()
    }

    fn validate(self) -> Outcome<Self> {
        if self.version != INSTALLED
            || !(EXE_MIN..=EXE_LIMIT).contains(&self.bytes)
            || self.sha256.len() != 64
            || !self
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(BAD_BUILD);
        }
        Ok(self)
    }

    pub fn local(&self, path: &Path) -> Outcome<VerifiedExe> {
        let file = File::open(path).map_err(|_| "Cannot open the specified portable EXE.")?;
        self.read(&file)
    }

    pub fn read(&self, file: &File) -> Outcome<VerifiedExe> {
        let mut data = Vec::with_capacity(self.bytes);
        file.take(self.bytes as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|_| "Cannot read the specified portable EXE.")?;
        self.verify(data)
    }

    pub fn verify(&self, data: Vec<u8>) -> Outcome<VerifiedExe> {
        if data.len() != self.bytes || digest(&data) != self.sha256 || !windows_x64_exe(&data) {
            return Err(MISMATCH);
        }
        Ok(VerifiedExe(data))
    }
}

#[cfg(test)]
pub fn fixture() -> (Pin, Vec<u8>) {
    let data = crate::download::exe_fixture();
    let pin = Pin {
        version: INSTALLED.to_owned(),
        bytes: data.len(),
        sha256: digest(&data),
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
        assert_eq!(pin.verify(data.clone()).unwrap().bytes(), data);
        assert!(pin.verify(data[1..].to_vec()).is_err());
        data.push(0);
        assert!(pin.verify(data.clone()).is_err());
        data.pop();
        data[5] ^= 1;
        assert!(pin.verify(data.clone()).is_err());
        data[..4].copy_from_slice(b"PK\x03\x04");
        pin.sha256 = digest(&data);
        assert!(pin.verify(data).is_err());
    }

    #[test]
    fn rejects_mismatched_versions_invalid_lengths_and_bad_digests() {
        let (mut pin, _) = fixture();
        pin.version = "0.0.0".into();
        assert!(pin.validate().is_err());
        for bytes in [0, EXE_MIN - 1, EXE_LIMIT + 1, usize::MAX] {
            let (mut pin, _) = fixture();
            pin.bytes = bytes;
            assert!(pin.validate().is_err());
        }
        for sha in ["".to_owned(), "a".repeat(63), "z".repeat(64)] {
            let (mut pin, _) = fixture();
            pin.sha256 = sha;
            assert!(pin.validate().is_err());
        }
    }
}
