//! The pet library keeps display-sized frames for just the selected pet. Source
//! images and the decoder are released after import, selection or thumbnailing.
mod animation;
mod archive;
mod atlas;
mod raster;
mod source;
#[cfg(test)]
mod tests;
mod webp;

use source::Pack;
use std::collections::HashMap;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use windows_sys::{core::GUID, Win32::System::Com::CoCreateGuid};

type Result<T> = std::result::Result<T, String>;
const MAX_FRAMES: usize = 160;
const PACK_LIMIT: usize = 64 * 1024 * 1024;

fn io_err(e: std::io::Error) -> String {
    e.to_string()
}

pub(crate) fn unique() -> Result<String> {
    let mut id = GUID::default();
    // SAFETY: CoCreateGuid writes to this stack-local GUID.
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return Err("Could not create a local pet file name.".into());
    }
    Ok(format!(
        "{:08x}{:04x}{:04x}{:016x}",
        id.data1,
        id.data2,
        id.data3,
        u64::from_be_bytes(id.data4)
    ))
}

// FILE_ATTRIBUTE_REPARSE_POINT includes junctions in addition to symbolic links.
fn plain(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path).map_err(io_err)?;
    if meta.file_attributes() & 0x400 != 0 {
        return Err("Please import the original files instead of links.".into());
    }
    Ok(meta)
}

/// Top-down pixels in premultiplied BGRA order, ready for UpdateLayeredWindow.
#[derive(Clone)]
pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub pixels: Arc<[u8]>,
    sprite_color: OnceLock<Option<u32>>,
}

impl Frame {
    pub fn new(width: i32, height: i32, pixels: Vec<u8>) -> Self {
        Self {
            width,
            height,
            pixels: pixels.into(),
            sprite_color: OnceLock::new(),
        }
    }

    pub fn sprite_color(&self) -> Option<u32> {
        *self
            .sprite_color
            .get_or_init(|| crate::sprite_color::sample_bgra(self.width, self.height, &self.pixels))
    }
}

/// Share the process-lifetime GDI+ token with the settings and caption surfaces.
pub fn startup() -> Result<()> {
    raster::startup()
}

pub fn meadow() -> Result<Frame> {
    raster::background(include_bytes!("../../assets/pip/meadow.png"))
}

struct Clip {
    id: u64,
    frames: Vec<Frame>,
    ends: Vec<u64>,
}

impl Clip {
    fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(1);
        Self {
            id: ID.fetch_add(1, Ordering::Relaxed),
            frames: Vec::new(),
            ends: Vec::new(),
        }
    }

    fn add(&mut self, frame: Frame, delay: i32) {
        let end = self.ends.last().copied().unwrap_or(0) + delay.clamp(33, 2000) as u64;
        self.ends.push(end);
        self.frames.push(frame);
    }

    fn at(&self, elapsed: u64) -> &Frame {
        // Only nonempty clips can be installed in a book.
        let t = elapsed % self.ends.last().unwrap();
        &self.frames[self.ends.partition_point(|&end| end <= t)]
    }
}

pub struct Book {
    pub name: String,
    pub format: String,
    pub side: i32,
    pub pixel_art: bool,
    pub half_width: f64,
    pub half_height: f64,
    clips: HashMap<&'static str, Clip>,
}

impl Book {
    fn select(&self, key: &str) -> &Clip {
        let key = match key {
            "thinking" => "review",
            "delegating" => "working",
            "error" => "failed",
            "needs_approval" => "waiting",
            other => other,
        };
        self.clips
            .get(key)
            .or_else(|| match key {
                "flee" => self.clips.get("right"),
                "right" | "left" => self.clips.get("flee").or_else(|| self.clips.get("working")),
                "failed" => self.clips.get("waiting"),
                "done" | "waiting" => self.clips.get("wave"),
                "working" => self.clips.get("review"),
                _ => None,
            })
            .unwrap_or_else(|| &self.clips["idle"])
    }

    pub fn idle(&self) -> &Frame {
        self.at("idle", 0)
    }

    pub fn at(&self, key: &str, elapsed: u64) -> &Frame {
        self.select(key).at(elapsed)
    }
}

/// Keep one per view. Fallback aliases sharing an animation do not restart it.
#[derive(Default)]
pub struct Playback {
    clip: u64,
    start: u64,
}

impl Playback {
    pub fn at<'a>(&mut self, book: &'a Book, key: &str, now_ms: u64) -> &'a Frame {
        let clip = book.select(key);
        if self.clip != clip.id {
            self.start = now_ms;
            self.clip = clip.id;
        }
        clip.at(now_ms.saturating_sub(self.start))
    }
}

#[derive(Clone, Debug)]
pub struct PetEntry {
    pub id: String,
    pub name: String,
    pub source: String,
    pub managed: bool,
    pub path: Option<PathBuf>,
}

impl PetEntry {
    pub fn pip() -> Self {
        Self {
            id: "pip".into(),
            name: "Pip".into(),
            source: "Built-in".into(),
            managed: false,
            path: None,
        }
    }

    pub fn open(&self, side: i32, crisp: bool) -> Result<Book> {
        atlas::read(&mut Pack::open(self.path.as_deref())?, side, crisp, false)
    }

    pub fn thumbnail(&self) -> Result<Frame> {
        let mut source = Pack::open(self.path.as_deref())?;
        Ok(atlas::read(&mut source, 68, self.path.is_none(), true)?
            .idle()
            .clone())
    }
}

pub struct Library {
    root: PathBuf,
    pub pets: Vec<PetEntry>,
}

impl Library {
    pub fn new(root: &Path) -> Self {
        let mut library = Self {
            root: root.into(),
            pets: Vec::new(),
        };
        library.refresh();
        library
    }

    pub fn entry(&self, id: &str) -> Option<&PetEntry> {
        self.pets.iter().find(|p| p.id == id)
    }

    pub fn refresh(&mut self) {
        self.pets.clear();
        self.pets.push(PetEntry::pip());
        self.discover(&self.root.join("pets"), "Imported", true);
        // Tests use their own profiles and never enumerate a contributor's
        // personal library, even when a real coding client is installed.
        if cfg!(test) {
            return;
        }
        for (name, env, folder) in [
            ("Codex", "CODEX_HOME", ".codex"),
            ("Claude Code", "CLAUDE_CONFIG_DIR", ".claude"),
        ] {
            if let Some(base) = client_dir(env, folder) {
                self.discover(&base.join("pets"), name, false);
                if folder == ".claude" {
                    self.discover(&base.join("companions"), name, false);
                }
            }
        }
    }

    fn discover(&mut self, directory: &Path, label: &str, managed: bool) {
        if plain(directory).is_err() {
            return;
        }
        let Ok(entries) = fs::read_dir(directory) else {
            return;
        };
        let mut files: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                plain(path).is_ok_and(|meta| {
                    (!managed && meta.is_dir()) || (meta.is_file() && source::is_archive(path))
                })
            })
            .take(512)
            .collect();
        files.sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
        for file in files {
            let id = if managed {
                format!("mine/{}", file.file_name().unwrap().to_string_lossy())
            } else {
                file.to_string_lossy().into_owned()
            };
            if self.entry(&id).is_some() {
                continue;
            }
            // Ignore a malformed neighboring pack without hiding the other pets.
            if let Ok(pack) = Pack::open(Some(&file)) {
                let source = if managed && pack.manifest.get("animations").is_some() {
                    "CodePets"
                } else {
                    label
                };
                self.pets.push(PetEntry {
                    id,
                    name: pack.name(),
                    source: source.into(),
                    path: Some(file),
                    managed,
                });
            }
        }
    }

    pub fn import(&mut self, path: &Path, side: i32) -> Result<(PetEntry, Book)> {
        let mut pack = Pack::open(Some(path))?;
        let book = atlas::read(&mut pack, side, false, false)?;
        let directory = self.root.join("pets");
        fs::create_dir_all(&directory).map_err(io_err)?;
        plain(&directory)?;
        let file = format!("{}.zip", unique()?);
        let dest = directory.join(&file);
        let temp = dest.with_extension("zip.pending");
        let mut stream = fs::File::create_new(&temp).map_err(io_err)?;
        let write = pack
            .save(&mut stream)
            .and_then(|()| stream.sync_all().map_err(io_err));
        drop(stream);
        if let Err(error) = write.and_then(|()| fs::rename(&temp, &dest).map_err(io_err)) {
            let _ = fs::remove_file(temp);
            return Err(error);
        }
        let entry = PetEntry {
            id: format!("mine/{file}"),
            name: book.name.clone(),
            source: if book.format == "CodePets" {
                "CodePets"
            } else {
                "Imported"
            }
            .into(),
            managed: true,
            path: Some(dest),
        };
        self.pets.insert(1, entry.clone());
        Ok((entry, book))
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        let index = self
            .pets
            .iter()
            .position(|p| p.id == id && p.managed)
            .ok_or("Only imported pets can be removed.")?;
        let imports = self.root.join("pets");
        let file = self.pets[index]
            .path
            .as_deref()
            .filter(|p| p.parent() == Some(&imports))
            .ok_or("Could not locate the imported pet.")?;
        plain(&imports)?;
        plain(file)?;
        let removed = self.root.join("removed");
        fs::create_dir_all(&removed).map_err(io_err)?;
        plain(&removed)?;
        let dest = removed.join(file.file_name().unwrap());
        if dest.try_exists().map_err(io_err)? {
            return Err("A pet with this file name is already in the removed folder.".into());
        }
        fs::rename(file, dest).map_err(io_err)?;
        self.pets.remove(index);
        Ok(())
    }
}

fn client_dir(env: &str, folder: &str) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
    let setting = std::env::var(env).unwrap_or_default();
    let path = if setting.trim().is_empty() {
        home.join(folder)
    } else if setting == "~" {
        home
    } else if setting.starts_with("~/") || setting.starts_with("~\\") {
        home.join(&setting[2..])
    } else {
        PathBuf::from(setting)
    };
    let local = matches!(path.components().next(), Some(std::path::Component::Prefix(p))
        if matches!(p.kind(), std::path::Prefix::Disk(_)));
    (path.is_absolute() && local).then_some(path)
}
