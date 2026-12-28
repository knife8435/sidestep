//! Read only the directory and referenced entries. Member names never become
//! extraction paths. Copies use stored entries, matching the Windows release.
use super::{io_err, Result, PACK_LIMIT};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub(super) struct Zip(ZipArchive<BufReader<File>>);

impl Zip {
    pub(super) fn open(mut file: File) -> Result<Self> {
        let len = file.metadata().map_err(io_err)?.len();
        if len > PACK_LIMIT as u64 {
            return Err("Please choose a pet ZIP smaller than 64 MB.".into());
        }
        // Bound the central directory entry count before allocating its index.
        // Also reject identical keys that an indexed ZIP reader might collapse.
        let n = (len as usize).min(22 + 65535);
        file.seek(SeekFrom::End(-(n as i64))).map_err(io_err)?;
        let mut tail = vec![0; n];
        file.read_exact(&mut tail).map_err(io_err)?;
        let word = |at| u16::from_le_bytes([tail[at], tail[at + 1]]) as usize;
        let end = tail
            .windows(22)
            .enumerate()
            .rev()
            .find(|(i, b)| b.starts_with(b"PK\x05\x06") && *i + 22 + word(*i + 20) == n)
            .map(|(i, _)| i)
            .ok_or("The pet ZIP is incomplete or invalid.")?;
        let count = word(end + 10);
        if count > 1024 || count != word(end + 8) {
            return Err("Too many files. Choose a ZIP containing one pet.".into());
        }
        let zip = ZipArchive::new(BufReader::new(file)).map_err(|e| e.to_string())?;
        if zip.len() != count {
            return Err("The ZIP contains duplicate or missing files.".into());
        }
        Ok(Self(zip))
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.0.file_names()
    }

    pub(super) fn read(&mut self, index: usize, limit: usize) -> Result<Vec<u8>> {
        let entry = self.0.by_index(index).map_err(|e| e.to_string())?;
        let size = entry.size();
        if !entry.is_file() || entry.is_symlink() || size == 0 || size > limit as u64 {
            return Err("A pack file is missing, linked, empty or too large.".into());
        }
        // Verify both the ZIP reader's CRC result at EOF and the advertised size.
        let mut data = Vec::with_capacity(size as usize);
        entry
            .take(size + 1)
            .read_to_end(&mut data)
            .map_err(io_err)?;
        if data.len() != size as usize {
            return Err("A pack file does not match its listed size.".into());
        }
        Ok(data)
    }
}

pub(super) fn write<'a>(
    out: &mut (impl Write + Seek),
    entries: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<()> {
    let mut zip = ZipWriter::new(out);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in entries {
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(io_err)?;
    }
    let written = zip
        .finish()
        .map_err(|e| e.to_string())?
        .stream_position()
        .map_err(io_err)?;
    if written > PACK_LIMIT as u64 {
        return Err("The saved pet ZIP would exceed 64 MB.".into());
    }
    Ok(())
}
