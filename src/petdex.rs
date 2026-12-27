//! Pet page links select entries from Petdex's public catalog. Neither the
//! clipboard nor the catalog can supply arbitrary network or local paths.
use crate::download::Endpoint;
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_READ};

// The fixed destination of https://petdex.dev/api/manifest. Endpoint::get
// rejects redirects, even if a server tries to redirect to another CDN.
const CATALOG: &str = "https://assets.petdex.dev/manifests/petdex-v1.json";
const CATALOG_LIMIT: usize = 8 * 1024 * 1024;
const ZIP_LIMIT: usize = 64 * 1024 * 1024;
const INVALID: &str = "This Petdex pack is unavailable. Try importing a ZIP instead.";
const NETWORK: &str = "Could not download from Petdex. Check your connection and try again.";
const STORAGE: &str = "Could not save a temporary ZIP. Check your Sidestep data folder.";
type Outcome<T> = Result<T, &'static str>;

pub struct Link(String);

impl Link {
    pub fn parse(text: &str) -> Option<Self> {
        let page = Endpoint::parse(text.trim().split(['?', '#']).next()?)?;
        if !page.secure || page.host != "petdex.dev" || page.port != 443 {
            return None;
        }
        let slug = page
            .path
            .strip_prefix("/pets/")
            .or_else(|| page.path.strip_prefix("/zh/pets/"))?;
        let slug = slug.strip_suffix('/').unwrap_or(slug);
        (slug.len() <= 128
            && !slug.starts_with('-')
            && !slug.ends_with('-')
            && !slug.is_empty()
            && slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
        .then(|| Self(slug.into()))
    }

    pub fn slug(&self) -> &str {
        &self.0
    }

    fn archive(&self, bytes: &[u8]) -> Outcome<Endpoint> {
        #[derive(Deserialize)]
        struct Catalog {
            pets: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            slug: String,
            #[serde(rename = "zipUrl")]
            zip: Option<String>,
        }
        let catalog: Catalog = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        let mut matches = catalog.pets.iter().filter(|pet| pet.slug == self.slug());
        let url = matches
            .next()
            .ok_or("Pet not found in the public Petdex catalog.")?
            .zip
            .as_deref()
            .ok_or(INVALID)?;
        let path = url
            .strip_prefix("https://assets.petdex.dev/")
            .ok_or(INVALID)?;
        let (category, file) = path.split_once('/').ok_or(INVALID)?;
        if matches.next().is_some()
            || !matches!(category, "pets" | "community" | "curated")
            || !file.ends_with(".zip")
            || !file.split('/').all(|part| {
                !part.is_empty()
                    && !part.starts_with('.')
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            })
        {
            return Err(INVALID);
        }
        Endpoint::parse(url).ok_or(INVALID)
    }

    pub fn download(&self, root: &Path) -> Outcome<Pack> {
        self.fetch(root, |endpoint, limit, mut out| {
            endpoint.get(limit, &mut out).map_err(|error| {
                if error == crate::download::SAVE_FAILED {
                    STORAGE
                } else {
                    NETWORK
                }
            })
        })
    }

    fn fetch(
        &self,
        root: &Path,
        mut get: impl FnMut(&Endpoint, usize, &mut dyn Write) -> Outcome<()>,
    ) -> Outcome<Pack> {
        let archive = {
            let mut bytes = Vec::new();
            get(
                &Endpoint::parse(CATALOG).unwrap(),
                CATALOG_LIMIT,
                &mut bytes,
            )?;
            self.archive(&bytes)?
        };
        let mut pack = Pack::create(root)?;
        get(&archive, ZIP_LIMIT, &mut pack.file)?;
        let mut signature = [0; 4];
        pack.file.rewind().map_err(|_| STORAGE)?;
        pack.file.read_exact(&mut signature).map_err(|_| INVALID)?;
        if signature != *b"PK\x03\x04" {
            return Err(INVALID);
        }
        Ok(pack)
    }
}

/// Keep the original open through Library::import. Windows denies competing
/// writes and removes the temporary download on close, including on errors.
pub struct Pack {
    file: File,
    path: PathBuf,
}

impl Pack {
    fn create(root: &Path) -> Outcome<Self> {
        fs::create_dir_all(root).map_err(|_| STORAGE)?;
        let id = crate::sprites::unique().map_err(|_| STORAGE)?;
        let path = root.join(format!("petdex-{id}.zip"));
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(&path)
            .map_err(|_| STORAGE)?;
        Ok(Self { file, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;
    use zip::{write::SimpleFileOptions, ZipWriter};

    const PAGE: &str = "https://petdex.dev/pets/cloud-cat";
    const ZIP: &str = "https://assets.petdex.dev/pets/cloud-cat-0123456789ab/zip.zip";

    fn fixture(url: &str) -> Vec<u8> {
        json!({"pets":[{"slug":"other"},{"slug":"cloud-cat","zipUrl":url}]})
            .to_string()
            .into_bytes()
    }

    #[test]
    fn accepts_only_pet_pages_and_discards_query_parameters() {
        for page in [
            PAGE,
            "https://petdex.dev/zh/pets/cloud-cat/?share=yes",
            "https://petdex.dev/pets/cloud-cat#install",
        ] {
            assert_eq!(Link::parse(page).unwrap().slug(), "cloud-cat");
        }
        for page in [
            "https://petdex.dev/pets/",
            "https://petdex.dev/install/cloud-cat",
            "https://petdex.dev/pets/../cloud-cat",
            "https://petdex.dev/pets/cloud-cat%2Fother",
            "https://petdex.dev:8443/pets/cloud-cat",
            "https://petdex.dev.example/pets/cloud-cat",
            "http://petdex.dev/pets/cloud-cat",
            ZIP,
        ] {
            assert!(Link::parse(page).is_none(), "{page}");
        }
    }

    #[test]
    fn catalog_pins_zip_origin_and_rejects_missing_or_ambiguous_pets() {
        let link = Link::parse(PAGE).unwrap();
        for url in [
            ZIP,
            "https://assets.petdex.dev/curated/cloud-cat/v2/cloud-cat.zip",
            "https://assets.petdex.dev/community/cloud-cat/pack.zip",
        ] {
            assert!(link.archive(&fixture(url)).is_ok());
        }
        for url in [
            "http://127.0.0.1/pack.zip",
            "https://assets.petdex.dev.example/pets/cat.zip",
            "https://assets.petdex.dev/pets/../pack.zip",
            "https://assets.petdex.dev/pets/cloud-cat.exe",
            "https://assets.petdex.dev/pets/cloud-cat?anything=.zip",
            "https://assets.petdex.dev/pets/%2f/pack.zip",
        ] {
            assert!(link.archive(&fixture(url)).is_err(), "{url}");
        }
        let pet = json!({"slug":"cloud-cat","zipUrl":ZIP});
        let duplicate = json!({"pets":[pet, pet]});
        for bytes in [
            b"{}".as_slice(),
            br#"{"pets":[]}"#,
            duplicate.to_string().as_bytes(),
        ] {
            assert!(link.archive(bytes).is_err());
        }
    }

    #[test]
    fn staged_zip_import_uses_normal_library_validation_and_cleans_up() {
        let root = crate::test_directory("Petdex");
        let link = Link::parse(PAGE).unwrap();
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        zip.start_file("pet.json", options).unwrap();
        zip.write_all(br#"{"displayName":"Cloud Cat","spritesheetPath":"spritesheet.png"}"#)
            .unwrap();
        zip.start_file("spritesheet.png", options).unwrap();
        zip.write_all(include_bytes!("sprites/fixtures/grid.png"))
            .unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let pack = link
            .fetch(&root, |endpoint, limit, out| {
                assert!(
                    endpoint.secure && endpoint.host == "assets.petdex.dev" && endpoint.port == 443
                );
                if endpoint.path == "/manifests/petdex-v1.json" {
                    assert_eq!(limit, CATALOG_LIMIT);
                    out.write_all(&fixture(ZIP)).unwrap();
                } else {
                    assert_eq!(limit, ZIP_LIMIT);
                    assert_eq!(endpoint.path, "/pets/cloud-cat-0123456789ab/zip.zip");
                    out.write_all(&bytes).unwrap();
                }
                Ok(())
            })
            .unwrap();
        let temp = pack.path().to_owned();
        assert!(File::options().write(true).open(&temp).is_err());
        let mut library = crate::sprites::Library::new(&root);
        let (entry, _) = library.import(pack.path(), 64).unwrap();
        drop(pack);
        assert!(!temp.try_exists().unwrap());
        assert_eq!(entry.open(64, false).unwrap().name, "Cloud Cat");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_downloads_leave_no_temporary_files() {
        let root = crate::test_directory("PetdexError");
        let link = Link::parse(PAGE).unwrap();
        for completion in [Ok(()), Err(NETWORK)] {
            let result = link.fetch(&root, |_, limit, out| {
                if limit == CATALOG_LIMIT {
                    out.write_all(&fixture(ZIP)).unwrap();
                    Ok(())
                } else {
                    out.write_all(b"Not a ZIP").unwrap();
                    completion
                }
            });
            assert!(result.is_err());
            assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        }
        fs::remove_dir(root).unwrap();
    }
}
