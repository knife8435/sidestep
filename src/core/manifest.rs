//! Resolve manifests, loose folders and archives through the same bounded
//! reader. The import copy consists only of files actually used by the atlas.
mod archive;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

type Result<T> = std::result::Result<T, String>;
pub const MAX_FRAMES: usize = 160;
const PACK_LIMIT: usize = 64 * 1024 * 1024;
const MANIFEST_LIMIT: usize = 128 * 1024;

fn io_err(e: std::io::Error) -> String {
    e.to_string()
}

/// Do not traverse links during pack discovery or import. On Windows this
/// also rejects junctions and other reparse points.
pub fn plain(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path).map_err(io_err)?;
    #[cfg(windows)]
    let linked = {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let linked = meta.file_type().is_symlink();
    if linked {
        return Err("Please import the original files instead of links.".into());
    }
    Ok(meta)
}

/// Decode a bounded pet.json document before passing it to a sprite decoder.
pub fn parse(input: &[u8]) -> Result<Value> {
    if input.len() > MANIFEST_LIMIT {
        return Err("The pack manifest exceeds 128 KB.".into());
    }
    let data = input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input);
    serde_json::from_slice(data)
        .ok()
        .filter(|v: &Value| v.is_object() && valid_depth(v, 0))
        .ok_or_else(|| "The pack manifest must be a UTF-8 JSON object.".into())
}

const IMAGE_LIMIT: usize = 32 * 1024 * 1024;
const MANIFESTS: &[&str] = &[
    "pet.json",
    "pack.json",
    "buddy.json",
    "companion.json",
    "manifest.json",
    "character.json",
];
const SHEETS: &[&str] = &[
    "spritesheet.webp",
    "spritesheet.png",
    "sprites.png",
    "sprites.webp",
    "sheet.png",
    "sheet.webp",
];
const INVALID: &str = "A sprite file must be inside its pack folder.";

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn is_archive(path: &Path) -> bool {
    matches!(extension(path).as_str(), "zip" | "pet")
}

fn image(name: &str) -> bool {
    matches!(extension(Path::new(name)).as_str(), "png" | "webp" | "gif")
}

fn clean(name: &str) -> Result<String> {
    if name.trim().is_empty() || name.encode_utf16().count() > 240 {
        return Err("The pack has an invalid file name.".into());
    }
    let name = name.replace('\\', "/");
    let name = name.trim_start_matches("./");
    for part in name.split('/') {
        let base = part
            .split('.')
            .next()
            .unwrap()
            .trim_end()
            .to_ascii_uppercase();
        if part.is_empty()
            || part.ends_with([' ', '.'])
            || part
                .chars()
                .any(|ch| ch.is_control() || "<>:\"|?*".contains(ch))
            || matches!(
                base.as_str(),
                "AUX" | "NUL" | "PRN" | "CON" | "CONIN$" | "CONOUT$"
            )
            || ((base.starts_with("COM") || base.starts_with("LPT"))
                && matches!(
                    &base[3..],
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                ))
        {
            return Err(INVALID.into());
        }
    }
    Ok(name.into())
}

fn local(dir: &Path, relative: &str) -> Result<PathBuf> {
    let mut path = dir.to_owned();
    if !relative.is_empty() {
        for part in clean(relative)?.split('/') {
            path.push(part);
            plain(&path)?;
        }
    }
    Ok(path)
}

struct Bundle {
    zip: archive::Zip,
    entries: HashMap<String, usize>,
    root: String,
}

fn basename(name: &str) -> &str {
    name.rsplit('/').next().unwrap()
}

impl Bundle {
    fn open(file: File) -> Result<(Self, Option<String>)> {
        let zip = archive::Zip::open(file)?;
        let mut entries = HashMap::new();
        let mut manifest = None;
        let mut sheet = None;
        let mut other = None;
        for (index, raw) in zip.names().enumerate() {
            if raw.ends_with(['/', '\\']) || raw.starts_with("__MACOSX/") {
                continue;
            }
            let name = clean(raw)?.to_lowercase();
            if !image(&name) && !name.ends_with(".json") {
                continue;
            }
            if entries.insert(name.clone(), index).is_some() {
                return Err("The ZIP contains two files with the same name.".into());
            }
            let file = basename(&name);
            let depth = name.matches('/').count();
            if let Some(rank) = MANIFESTS.iter().position(|v| *v == file) {
                let priority = (depth, rank);
                if manifest.as_ref().is_none_or(|(key, _)| priority < *key) {
                    manifest = Some((priority, name));
                }
            } else if SHEETS.contains(&file) {
                sheet.get_or_insert(name);
            } else if image(&name) {
                let priority = (depth, !format!("/{name}").contains("/idle/"));
                if other.as_ref().is_none_or(|(key, _)| priority < *key) {
                    other = Some((priority, name));
                }
            }
        }
        let chosen = manifest
            .map(|(_, name)| name)
            .or(sheet)
            .or_else(|| other.map(|(_, name)| name))
            .ok_or("No pet manifest or sprite sheet found in this ZIP.")?;
        let base = basename(&chosen);
        let mut root = chosen[..chosen.len() - base.len()].to_string();
        if chosen.ends_with(".png")
            && format!("/{root}").ends_with("/idle/")
            && !SHEETS.contains(&base)
        {
            root.truncate(root.len() - 5);
        }
        let first_image = image(base).then(|| base.to_string());
        Ok((Self { zip, entries, root }, first_image))
    }
}

enum Source {
    Pip,
    Folder(PathBuf),
    Archive(Box<Bundle>),
}

pub struct Pack {
    source: Source,
    label: String,
    pub manifest: Value,
    pub sheet: Option<String>,
    files: BTreeMap<String, (String, Rc<Vec<u8>>)>,
    bytes: usize,
}

impl Pack {
    pub fn open(path: Option<&Path>) -> Result<Self> {
        let mut manifest = None;
        let mut raw = None;
        let mut first_image = None;
        let (source, label) = if let Some(path) = path {
            let path = std::path::absolute(path).map_err(io_err)?;
            let metadata = plain(&path)?;
            if metadata.is_dir() {
                let label = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                (Source::Folder(path), label)
            } else {
                let label = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let source = if is_archive(&path) {
                    let (bundle, first) = Bundle::open(File::open(path).map_err(io_err)?)?;
                    first_image = first;
                    Source::Archive(Box::new(bundle))
                } else {
                    let name = path.file_name().and_then(|s| s.to_str()).ok_or(INVALID)?;
                    if extension(&path) == "json" {
                        manifest = Some(name.to_owned());
                    } else if image(name) {
                        raw = Some(name.to_owned());
                    } else {
                        return Err(
                            "Choose a pet folder, ZIP, JSON manifest, PNG, WebP or GIF.".into()
                        );
                    }
                    Source::Folder(path.parent().ok_or(INVALID)?.into())
                };
                (source, label)
            }
        } else {
            (Source::Pip, "Pip".into())
        };
        let mut pack = Self {
            source,
            label,
            manifest: Value::Null,
            sheet: None,
            files: BTreeMap::new(),
            bytes: 0,
        };
        if manifest.is_none() && raw.is_none() {
            manifest = pack.find(MANIFESTS);
        }
        pack.sheet = raw.or_else(|| pack.find(SHEETS));
        if let Some(file) = manifest {
            let bytes = pack.read(&file, MANIFEST_LIMIT)?;
            pack.manifest = parse(&bytes)?;
        } else {
            if pack.sheet.is_none() {
                pack.infer_sequences()?;
            }
            if pack.manifest.is_null() {
                pack.sheet = pack
                    .sheet
                    .take()
                    .or(first_image)
                    .or_else(|| pack.find(&["idle.gif", "idle.webp"]));
                let file = pack.sheet.as_ref().ok_or(
                    "Choose a folder with a pet.json, sprite sheet, idle animation or PNG frames.",
                )?;
                pack.manifest = json!({"displayName":pack.label,"spritesheetPath":file});
            }
            let data = serde_json::to_vec(&pack.manifest).map_err(|e| e.to_string())?;
            if data.len() > MANIFEST_LIMIT {
                return Err("The generated manifest exceeds 128 KB.".into());
            }
            pack.bytes = data.len();
            pack.files
                .insert("pet.json".into(), ("pet.json".into(), Rc::new(data)));
        }
        Ok(pack)
    }

    pub fn built_in(&self) -> bool {
        matches!(self.source, Source::Pip)
    }

    pub fn name(&self) -> String {
        let label = ["displayName", "name", "title", "id"]
            .iter()
            .find_map(|field| self.manifest.get(field))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.label);
        let name: String = label
            .trim()
            .chars()
            .filter(|&c| {
                !c.is_control()
                    && !matches!(c, '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' |
                '\u{6dd}' | '\u{70f}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}' |
                '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' |
                '\u{fff9}'..='\u{fffb}' | '\u{e0001}'..='\u{e007f}')
            })
            .take(80)
            .collect();
        if name.is_empty() {
            "Companion".into()
        } else {
            name
        }
    }

    fn find(&self, candidates: &[&str]) -> Option<String> {
        candidates
            .iter()
            .copied()
            .find(|&name| match &self.source {
                Source::Pip => matches!(name, "pet.json" | "spritesheet.png"),
                Source::Folder(dir) => dir.join(name).is_file(),
                Source::Archive(bundle) => bundle
                    .entries
                    .contains_key(&format!("{}{name}", bundle.root)),
            })
            .map(str::to_string)
    }

    fn read(&mut self, file: &str, limit: usize) -> Result<Rc<Vec<u8>>> {
        let name = clean(file)?;
        let key = name.to_lowercase();
        if let Some((_, data)) = self.files.get(&key) {
            return Ok(data.clone());
        }
        if self.files.len() > MAX_FRAMES {
            return Err("This pack uses too many sprite files.".into());
        }
        let limit = limit.min(PACK_LIMIT - self.bytes);
        let bytes = match &mut self.source {
            Source::Pip => match key.as_str() {
                "pet.json" => include_bytes!("../../assets/pip/pet.json").to_vec(),
                "spritesheet.png" => include_bytes!("../../assets/pip/spritesheet.png").to_vec(),
                _ => return Err("Missing built-in pet artwork.".into()),
            },
            Source::Archive(bundle) => {
                let index = bundle
                    .entries
                    .get(&format!("{}{key}", bundle.root))
                    .ok_or_else(|| format!("Missing sprite file {name}."))?;
                bundle.zip.read(*index, limit)?
            }
            Source::Folder(dir) => {
                let input = File::open(local(dir, &name)?).map_err(io_err)?;
                let size = input.metadata().map_err(io_err)?.len();
                if size == 0 || size > limit as u64 {
                    return Err("A pack file is empty or too large.".into());
                }
                let mut data = Vec::with_capacity(size as usize);
                input
                    .take(size + 1)
                    .read_to_end(&mut data)
                    .map_err(io_err)?;
                if data.len() != size as usize {
                    return Err("A pack file changed during import.".into());
                }
                data
            }
        };
        self.bytes += bytes.len();
        let bytes = Rc::new(bytes);
        let dest = if key.ends_with(".json") && !MANIFESTS.contains(&key.as_str()) {
            "pet.json".into()
        } else {
            name
        };
        self.files.insert(key, (dest, bytes.clone()));
        Ok(bytes)
    }

    pub fn image(&mut self, name: &str) -> Result<Rc<Vec<u8>>> {
        if !image(name) {
            return Err("Choose a PNG, GIF or WebP sprite.".into());
        }
        self.read(name, IMAGE_LIMIT)
    }

    pub fn save(&self, stream: &mut (impl Write + std::io::Seek)) -> Result<()> {
        archive::write(
            stream,
            self.files
                .values()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice())),
        )
    }

    pub fn png_frames(&self, folder: &str) -> Result<Vec<String>> {
        let name = if matches!(folder, "" | ".") {
            String::new()
        } else {
            clean(folder.trim_end_matches(['/', '\\']))?
        };
        let prefix = if name.is_empty() {
            String::new()
        } else {
            format!("{name}/")
        };
        let mut files: Vec<_> = match &self.source {
            Source::Pip => return Ok(Vec::new()),
            Source::Folder(dir) => {
                if !dir.join(&name).is_dir() {
                    return Ok(Vec::new());
                }
                fs::read_dir(local(dir, &name)?)
                    .map_err(io_err)?
                    .flatten()
                    .filter(|e| e.path().is_file() && extension(&e.path()) == "png")
                    .map(|e| format!("{prefix}{}", e.file_name().to_string_lossy()))
                    .take(MAX_FRAMES + 1)
                    .collect()
            }
            Source::Archive(bundle) => {
                let start = format!("{}{}", bundle.root, prefix.to_lowercase());
                bundle
                    .entries
                    .keys()
                    .filter_map(|s| s.strip_prefix(&start))
                    .filter(|s| !s.contains('/') && s.ends_with(".png"))
                    .map(|s| format!("{prefix}{s}"))
                    .collect()
            }
        };
        if files.len() > MAX_FRAMES {
            return Err("A frame folder contains more than 160 PNG files.".into());
        }
        files.sort_by_cached_key(|s| (natural_order(s), s.clone()));
        Ok(files)
    }

    fn infer_sequences(&mut self) -> Result<()> {
        let idle = self.png_frames("idle")?;
        let mut states = json!({});
        if idle.is_empty() {
            let frames = self.png_frames("")?;
            if frames.is_empty() || (matches!(self.source, Source::Archive(_)) && frames.len() == 1)
            {
                return Ok(());
            }
            states["idle"] = json!(frames);
        } else {
            states["idle"] = json!(idle);
            for key in [
                "flee",
                "thinking",
                "working",
                "needs_approval",
                "interrupted",
                "error",
                "done",
                "left",
                "right",
                "wave",
            ] {
                let files = self.png_frames(key)?;
                if !files.is_empty() {
                    states[key] = json!(files);
                }
            }
        }
        self.manifest = json!({"displayName":self.label,"states":states});
        Ok(())
    }
}

fn valid_depth(value: &Value, depth: u8) -> bool {
    depth <= 16
        && match value {
            Value::Array(items) => items.iter().all(|v| valid_depth(v, depth + 1)),
            Value::Object(map) => map.values().all(|v| valid_depth(v, depth + 1)),
            _ => true,
        }
}

// Key each digit run by significant length first. Frame2 sorts before frame10.
fn natural_order(name: &str) -> String {
    let mut out = String::new();
    let mut chars = name.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii_digit() {
            let mut digits = String::from(ch);
            while let Some(c) = chars.next_if(char::is_ascii_digit) {
                digits.push(c);
            }
            let value = digits.trim_start_matches('0');
            out.push_str(&format!("{:03}{value}", value.len()));
        } else {
            out.extend(ch.to_lowercase());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_and_bounded_external_json_use_the_same_parser() {
        let p = Pack::open(None).unwrap();
        assert!(p.built_in());
        assert_eq!(p.name(), "Pip");
        assert_eq!(
            p.manifest,
            parse(include_bytes!("../../assets/pip/pet.json")).unwrap()
        );
        assert_eq!(
            parse(b"\xef\xbb\xbf{\"id\":\"moon\"}").unwrap()["id"],
            "moon"
        );
        assert!(parse(br#"[]"#).is_err());
        assert!(parse(&vec![b' '; MANIFEST_LIMIT + 1]).is_err());
        let nested = format!(r#"{{"states":{}0{}}}"#, "[".repeat(17), "]".repeat(17));
        assert!(parse(nested.as_bytes()).is_err());
    }
}
