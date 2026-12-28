//! Synthetic PNG grids and tiny animations cover cropping, mirroring,
//! transparency, per-frame timing, disposal and blending.
use super::*;
use serde_json::json;
use std::io::Write;
use zip::write::SimpleFileOptions;

const ONE: &[u8] = include_bytes!("fixtures/one.png");
const TWO: &[u8] = include_bytes!("fixtures/two.png");
const GRID: &[u8] = include_bytes!("fixtures/grid.png");
const WALK: &[u8] = include_bytes!("fixtures/walk.png");
const BLANK: &[u8] = include_bytes!("fixtures/blank.png");
const GIF: &[u8] = include_bytes!("fixtures/Gif.gif");
const RESTORE: &[u8] = include_bytes!("fixtures/RestoreGif.gif");
const WEBP: &[u8] = include_bytes!("fixtures/AnimatedWebP.webp");
const BLEND: &[u8] = include_bytes!("fixtures/BlendWebP.webp");
const GRADIENT: &[u8] = include_bytes!("fixtures/Gradient.webp");

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let temp = std::env::temp_dir().join(format!("Sidestep-Packs-{}", unique().unwrap()));
        fs::create_dir(&temp).unwrap();
        Self(temp)
    }

    fn write(&self, file: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn zip(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = self.0.join(name);
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for &(name, data) in files {
            zip.start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    fn library(&self) -> Library {
        // Never enumerate real client directories during tests.
        Library {
            root: self.0.join("data"),
            pets: vec![PetEntry::pip()],
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if plain(&self.0).is_ok() {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
}

fn read(path: &Path) -> Result<Book> {
    atlas::read(&mut Pack::open(Some(path))?, 32, true, false)
}

fn reject(path: &Path) {
    match read(path) {
        Err(e) => assert!(!e.is_empty()),
        Ok(_) => panic!("Unexpectedly accepted {path:?}"),
    }
}

fn pixel(frame: &Frame, x: usize, y: usize) -> [u8; 4] {
    let at = (y * frame.width as usize + x) * 4;
    let p = &frame.pixels[at..at + 4];
    [p[2], p[1], p[0], p[3]]
}

fn color(frame: &Frame, row: u8, col: u8, seed: u8) {
    let actual = pixel(frame, frame.width as usize / 2, frame.height as usize / 2);
    let expected = [
        25 + (row * 19 + seed) % 204,
        19 + (col * 29 + seed) % 213,
        203 - seed,
        255,
    ];
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 3),
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn embedded_pip() {
    let book = PetEntry::pip().open(120, true).unwrap();
    assert_eq!(book.name, "Pip");
    assert_eq!(book.format, "Built-in");
    assert!(book.pixel_art);
    assert_eq!(book.clips.len(), 9);
    assert!((0.18..=0.5).contains(&book.half_width));
    assert!((0.18..=0.5).contains(&book.half_height));
    for (key, n, delay) in [
        ("idle", 6, 225),
        ("right", 8, 79),
        ("left", 8, 79),
        ("wave", 4, 160),
        ("done", 5, 133),
        ("error", 8, 150),
        ("needs_approval", 6, 185),
        ("working", 6, 128),
        ("thinking", 6, 190),
    ] {
        let clip = book.select(key);
        assert_eq!(clip.frames.len(), n);
        for (index, frame) in clip.frames.iter().enumerate() {
            assert_eq!((frame.width, frame.height), (120, 120));
            assert_eq!(frame.pixels.len(), 120 * 120 * 4);
            assert_eq!(frame.pixels[3], 0);
            assert!(frame
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3].iter().all(|c| *c <= p[3])));
            assert_eq!(clip.cadence.boundaries()[index], (index as u64 + 1) * delay);
            assert!(std::ptr::eq(frame, book.at(key, index as u64 * delay)));
        }
    }
    assert_eq!(book.select("flee").id, book.select("right").id);
    assert_eq!(book.select("interrupted").id, book.select("idle").id);
    assert_eq!(PetEntry::pip().thumbnail().unwrap().width, 68);
    let bg = meadow().unwrap();
    assert!(bg.width > 0 && bg.height > 0);
}

#[test]
fn pip_pixels_match_reference() {
    // SHA-256 of the raw premultiplied BGRA frames at the normal
    // 100% and 150% decode sizes. Frames are concatenated in grid row order.
    use sha2::{Digest, Sha256};
    for (size, expected) in [
        (
            120,
            "57f44c5e706f5df28dfc61e04a2da8bb317056d3379d86aad4c37c486a7a84de",
        ),
        (
            180,
            "066590f9c752bb387088c2f349672ed853c1a9288dd8987c3e4e19e8b8905680",
        ),
    ] {
        let book = PetEntry::pip().open(size, true).unwrap();
        let mut hash = Sha256::new();
        for key in [
            "idle", "right", "left", "wave", "done", "failed", "waiting", "working", "review",
        ] {
            for frame in &book.clips[key].frames {
                hash.update(&*frame.pixels);
            }
        }
        assert_eq!(format!("{:x}", hash.finalize()), expected);
    }
}

#[test]
fn animation_native_timing_and_composition() {
    let temp = Fixture::new();
    let mut library = temp.library();
    for (file, bytes) in [
        ("raw.gif", GIF),
        ("raw.webp", WEBP),
        ("restore.gif", RESTORE),
        ("blend.webp", BLEND),
    ] {
        let path = temp.write(file, bytes);
        let book = read(&path).unwrap();
        let clip = &book.clips["idle"];
        assert_eq!(clip.cadence.boundaries(), [70, 200, 430, 830]);
        assert_eq!(book.format, "Animation");
        for key in [
            "flee",
            "thinking",
            "working",
            "needs_approval",
            "interrupted",
            "error",
            "done",
        ] {
            assert_eq!(clip.id, book.select(key).id);
        }
        for (index, (start, end)) in [(0, 70), (70, 200), (200, 430), (430, 830)]
            .into_iter()
            .enumerate()
        {
            assert!(std::ptr::eq(clip.at(start), &clip.frames[index]));
            assert!(std::ptr::eq(clip.at(end - 1), &clip.frames[index]));
        }
        assert!(std::ptr::eq(clip.at(830), &clip.frames[0]));
        let check = |i: usize, x: usize, y: usize, expected: [u8; 4]| {
            let actual = pixel(&clip.frames[i], x * 4 + 2, y * 4 + 2);
            assert!(
                actual
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 3),
                "{file} frame {i} at ({x},{y}) {actual:?} != {expected:?}"
            );
        };
        let red = [255, 0, 0, 255];
        let lime = [0, 255, 0, 255];
        let blue = [0, 0, 255, 255];
        let yellow = [255, 255, 0, 255];
        check(0, 0, 0, red);
        check(0, 7, 7, [0; 4]);
        check(2, 5, 5, blue);
        match file {
            "restore.gif" => {
                check(1, 2, 2, lime);
                check(2, 2, 2, red);
                check(3, 5, 5, [0; 4]);
                check(3, 1, 5, lime);
            }
            "blend.webp" => {
                check(1, 2, 2, [127, 128, 0, 255]);
                check(1, 5, 1, [0, 128, 0, 128]);
                check(2, 2, 2, [0; 4]);
                check(2, 0, 0, red);
                check(3, 0, 0, yellow);
                check(3, 2, 2, [0; 4]);
                check(3, 5, 5, blue);
            }
            _ => {
                check(1, 5, 1, lime);
                check(2, 0, 0, [0; 4]);
                check(3, 2, 2, yellow);
                check(3, 7, 7, [0; 4]);
            }
        }
        let (entry, smooth) = library.import(&path, 120).unwrap();
        assert_eq!(
            smooth.clips["idle"].cadence.boundaries(),
            clip.cadence.boundaries()
        );
        assert_eq!(
            entry.open(32, true).unwrap().clips["idle"]
                .cadence
                .boundaries(),
            clip.cadence.boundaries()
        );
        assert_eq!(entry.thumbnail().unwrap().height, 68);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn animation_independent_view_clocks_and_aliases() {
    let temp = Fixture::new();
    temp.write("rest.gif", GIF);
    temp.write("job.gif", RESTORE);
    temp.write("think.png", ONE);
    let manifest =
        json!({"states":{"idle":"rest.gif","delegating":"job.gif","thinking":"think.png"}});
    let book = read(&temp.write("pet.json", manifest.to_string().as_bytes())).unwrap();
    let mut pet = Playback::default();
    let mut preview = Playback::default();
    let expected =
        |frame: &Frame, key: &str, i| assert!(std::ptr::eq(frame, &book.select(key).frames[i]));
    expected(pet.at(&book, "wave", 1000), "idle", 0);
    expected(pet.at(&book, "idle", 1730), "idle", 3);
    expected(preview.at(&book, "idle", 1730), "idle", 0);
    expected(pet.at(&book, "interrupted", 1800), "idle", 3);
    expected(pet.at(&book, "error", 1900), "idle", 1);
    expected(preview.at(&book, "done", 1950), "idle", 2);
    expected(pet.at(&book, "right", 2000), "working", 0);
    expected(pet.at(&book, "left", 2100), "working", 1);
    expected(pet.at(&book, "working", 2200), "working", 2);
    expected(pet.at(&book, "idle", 2300), "idle", 0);
}

#[test]
fn nested_zip_restricts_copy_and_preserves_files() {
    let temp = Fixture::new();
    let mut library = temp.library();
    let manifest =
        json!({"id":"nested","displayName":"東 Pip","spritesheetPath":"./images/spritesheet.png"});
    let original = temp.zip(
        "nested.pet",
        &[
            ("__MACOSX/Pip/pet.json", b"ignored"),
            ("Library/Pip/pet.json", manifest.to_string().as_bytes()),
            ("Library/Pip/images/spritesheet.png", GRID),
            ("Library/Pip/preview.png", ONE),
            ("Library/Pip/unused.json", b"{}"),
            ("Library/Pip/extra.cmd", b"unused"),
            ("Library/Pip/example.dll", b"unused"),
        ],
    );
    let before = fs::read(&original).unwrap();
    let (entry, book) = library.import(&original, 64).unwrap();
    assert_eq!(entry.name, "東 Pip");
    assert_eq!(book.clips.len(), 9);
    assert_eq!(library.pets[1].id, entry.id);
    let saved = entry.path.as_ref().unwrap();
    let zip = zip::ZipArchive::new(fs::File::open(saved).unwrap()).unwrap();
    assert_eq!(
        zip.file_names().collect::<Vec<_>>(),
        ["images/spritesheet.png", "pet.json"]
    );
    drop(zip);
    let mut reload = temp.library();
    reload.discover(&reload.root.join("pets"), "Imported", true);
    let pet = reload.entry(&entry.id).unwrap();
    let book = pet.open(32, false).unwrap();
    assert_eq!(book.format, "Codex / Petdex");
    for (row, key) in [
        "idle", "right", "left", "wave", "done", "failed", "waiting", "working", "review",
    ]
    .iter()
    .enumerate()
    {
        for (col, frame) in book.select(key).frames.iter().enumerate() {
            color(frame, row as u8, col as u8, 0);
        }
    }
    assert!(reload.remove("pip").is_err());
    reload.remove(&entry.id).unwrap();
    assert!(!saved.exists());
    assert!(reload
        .root
        .join("removed")
        .join(saved.file_name().unwrap())
        .is_file());
    assert!(reload.entry(&entry.id).is_none());
    assert_eq!(before, fs::read(original).unwrap());
}

#[test]
fn codepets_alias_priority_and_mirrored_run() {
    let temp = Fixture::new();
    let manifest = json!({
        "name":"   Tiny test   ","frameSize":[24,26],"animations":{
            "delegating":{"sheet":"grid.png","row":2,"frames":2,"startFrame":1},
            "working":{"sheet":"grid.png","row":0,"frames":4,"fps":12},
            "idle":{"sheet":"grid.png","row":1,"frames":3,"fps":5},
            "needs_input":{"sheet":"grid.png","row":1,"frames":3,"frameDuration":90},
            "waiting_peer":{"sheet":"grid.png","row":2,"frames":4},
            "error":{"sheet":"grid.png","row":3,"column":3,"frames":1},
            "run":{"sheet":"walk.png","frameHeight":24,"frames":2,"fps":30}
        }
    });
    temp.write("avatar/pack.json", manifest.to_string().as_bytes());
    temp.write("avatar/grid.png", GRID);
    temp.write("avatar/walk.png", WALK);
    let mut library = temp.library();
    let (entry, book) = library.import(&temp.0.join("avatar"), 64).unwrap();
    assert_eq!(entry.source, "CodePets");
    assert_eq!(book.name, "Tiny test");
    assert_eq!(book.format, "CodePets");
    assert_eq!(book.select("idle").cadence.boundaries(), [200, 400, 600]);
    assert_eq!(
        book.select("working").cadence.boundaries(),
        [83, 166, 249, 332]
    );
    assert_eq!(book.select("waiting").cadence.boundaries(), [90, 180, 270]);
    assert_eq!(book.select("idle").id, book.select("unknown").id);
    assert_eq!(book.select("delegating").id, book.select("working").id);
    color(book.at("working", 249), 0, 3, 0);
    color(book.at("idle", 400), 1, 2, 0);
    color(book.at("waiting", 0), 1, 0, 0);
    color(book.at("thinking", 0), 2, 0, 0);
    color(book.at("failed", 0), 3, 3, 0);
    assert_eq!(book.select("right").cadence.boundaries(), [33, 66]);
    for ms in [0, 33] {
        for x in 0..64 {
            assert_eq!(
                pixel(book.at("left", ms), x, 32),
                pixel(book.at("right", ms), 63 - x, 32)
            );
        }
    }
    color(&entry.thumbnail().unwrap(), 1, 0, 0);
}

#[test]
fn still_webp_and_png_blank_cell_isolation() {
    let temp = Fixture::new();
    let manifest = json!({"name":"Gradient","frameSize":[8,5],"animations":{"idle":{"sheet":"colour.webp","frames":1}}});
    let bundle = temp.zip(
        "gradient.zip",
        &[
            ("Companion/pack.json", manifest.to_string().as_bytes()),
            ("Companion/colour.webp", GRADIENT),
        ],
    );
    let mut library = temp.library();
    let (entry, book) = library.import(&bundle, 64).unwrap();
    assert_eq!(book.name, "Gradient");
    assert!(pixel(book.idle(), 32, 32)[3] > 100);
    assert_eq!(entry.open(48, false).unwrap().name, "Gradient");

    let manifest = json!({"frameSize":[24,24],"states":{"idle":{"sheet":"pair.png","frames":2}}});
    let path = temp.write("blank/pet.json", manifest.to_string().as_bytes());
    temp.write("blank/pair.png", BLANK);
    for size in [24, 64, 128, 192] {
        let mut pack = Pack::open(Some(&path)).unwrap();
        let book = atlas::read(&mut pack, size, false, false).unwrap();
        assert_eq!(book.select("idle").frames.len(), 1);
    }
    let bad = json!({"frameSize":[24,24],"states":{"idle":{"sheet":"pair.png","column":1}}});
    reject(&temp.write("blank/pet.json", bad.to_string().as_bytes()));
}

#[test]
fn natural_order_and_mixed_states() {
    let temp = Fixture::new();
    let zip = temp.zip(
        "frames.zip",
        &[
            ("sample/working/do.png", ONE),
            ("sample/idle/10.png", TWO),
            ("sample/idle/2.png", ONE),
            ("sample/unused/banner.png", GRID),
        ],
    );
    let book = read(&zip).unwrap();
    assert_eq!(book.clips.len(), 2);
    color(book.idle(), 0, 0, 2);
    color(book.at("idle", 111), 0, 0, 10);
    temp.write("auto/idle/10.png", TWO);
    temp.write("auto/idle/2.png", ONE);
    temp.write("auto/flee/2.png", ONE);
    let book = read(&temp.0.join("auto")).unwrap();
    assert_eq!(book.select("left").id, book.select("flee").id);
    color(book.idle(), 0, 0, 2);
    color(book.at("idle", 111), 0, 0, 10);

    let manifest = json!({"displayName":"Mosaic","states":{
        "idle":{"folder":"rest","fps":5},
        "flee":["b.png","a.png"], "thinking":"seek.webp",
        "working":{"files":["a.png","b.png"],"frameDuration":61},
        "needs_approval":{"frames":["b.png"]}, "interrupted":"rest/",
        "error":"a.png", "done":{"file":"jump.gif","fps":10}, "right":"jump.gif"
    }});
    let path = temp.write("mix/my custom pet.json", manifest.to_string().as_bytes());
    for (name, bytes) in [
        ("mix/rest/10.png", TWO),
        ("mix/rest/2.png", ONE),
        ("mix/a.png", ONE),
        ("mix/b.png", TWO),
        ("mix/jump.gif", GIF),
        ("mix/seek.webp", WEBP),
        ("mix/unused.gif", RESTORE),
    ] {
        temp.write(name, bytes);
    }
    let mut library = temp.library();
    let (entry, book) = library.import(&path, 48).unwrap();
    assert_eq!(book.clips.len(), 10);
    assert_eq!(book.select("working").cadence.boundaries(), [61, 122]);
    assert_eq!(book.select("idle").cadence.boundaries(), [200, 400]);
    assert_eq!(book.select("interrupted").cadence.boundaries(), [111, 222]);
    assert_eq!(
        book.select("done").cadence.boundaries(),
        [100, 200, 300, 400]
    );
    assert_eq!(
        book.select("thinking").cadence.boundaries(),
        [70, 200, 430, 830]
    );
    assert_eq!(
        book.select("left").cadence.boundaries(),
        [70, 200, 430, 830]
    );
    color(book.at("idle", 0), 0, 0, 2);
    color(book.at("idle", 200), 0, 0, 10);
    color(book.at("flee", 0), 0, 0, 10);
    color(book.at("working", 0), 0, 0, 2);
    assert_eq!(book.select("needs_approval").id, book.select("waiting").id);
    assert_eq!(book.select("error").id, book.select("failed").id);
    assert_eq!(entry.open(48, false).unwrap().clips.len(), 10);
    let copy = zip::ZipArchive::new(fs::File::open(entry.path.as_ref().unwrap()).unwrap()).unwrap();
    assert_eq!(
        copy.file_names().collect::<Vec<_>>(),
        [
            "a.png",
            "b.png",
            "jump.gif",
            "pet.json",
            "rest/10.png",
            "rest/2.png",
            "seek.webp"
        ]
    );
}

#[test]
fn discovery_ignores_bad_packs_and_never_removes_external_files() {
    let temp = Fixture::new();
    let original = temp.write("client/valid/spritesheet.png", GRID);
    temp.write("client/broken/pet.json", b"[");
    temp.write("client/empty/other.txt", b"");
    temp.write("client/unrelated.png", ONE);
    temp.zip("client/set.zip", &[("sub/sheet.png", GRID)]);
    let mut library = temp.library();
    library.discover(&temp.0.join("client"), "Codex", false);
    assert_eq!(library.pets.len(), 3);
    for i in 1..library.pets.len() {
        let entry = library.pets[i].clone();
        assert!(!entry.managed);
        assert_eq!(entry.source, "Codex");
        assert!(entry.thumbnail().is_ok());
        assert!(library.remove(&entry.id).is_err());
    }
    assert_eq!(fs::read(original).unwrap(), GRID);
}

#[test]
fn animation_and_layout_limits() {
    let temp = Fixture::new();
    for (name, data, at) in [("raw.gif", GIF, 6), ("raw.webp", WEBP, 24)] {
        for len in 0..data.len() {
            assert!(!matches!(
                animation::Animation::parse(&data[..len]),
                Ok(Some(_))
            ));
        }
        let mut input = data.to_vec();
        input[at] = 1;
        reject(&temp.write(name, &input));
        input[at + 1] = 40;
        reject(&temp.write(name, &input));
    }
    let mut wrong = WEBP.to_vec();
    wrong[58] = 4;
    reject(&temp.write("mismatch.webp", &wrong));
    let mut oversized = RESTORE[..25].to_vec();
    for _ in 0..161 {
        oversized.extend(&RESTORE[25..59]);
    }
    oversized.push(0x3b);
    reject(&temp.write("oversize.gif", &oversized));
    temp.write("bad/x.png", ONE);
    temp.write("bad/grid.png", GRID);
    for descriptor in [
        json!({"folder":"../rest"}),
        json!({"folder":"missing"}),
        json!([]),
        json!({"files":["x.gif"]}),
        json!([123]),
        json!(vec!["x.png"; 161]),
    ] {
        let data = json!({"states":{"idle":descriptor}});
        reject(&temp.write("bad/pet.json", data.to_string().as_bytes()));
    }
    let overflow = json!({"states":{"idle":"x.png","right":vec!["x.png";80]}});
    reject(&temp.write("bad/pet.json", overflow.to_string().as_bytes()));
    for (row, col, count) in [
        (-1, 0, 1),
        (11, 0, 1),
        (0, -1, 1),
        (0, 8, 1),
        (0, 0, 0),
        (0, 1, 8),
        (0, 0, 49),
        (1, 1, -1),
        (i32::MAX, i32::MAX, 1),
    ] {
        let descriptor = json!({"sheet":"grid.png","row":row,"column":col,"frames":count});
        let data = json!({"frameSize":[24,26],"animations":{"idle":descriptor}});
        reject(&temp.write("bad/pack.json", data.to_string().as_bytes()));
    }
    let data = json!({"frameSize":[24,26],"states":{"working":"grid.png"}});
    reject(&temp.write("bad/pack.json", data.to_string().as_bytes()));
    reject(&temp.write("single-strip.png", WALK));
    let mut img = ONE.to_vec();
    img[16..20].copy_from_slice(&8193u32.to_be_bytes());
    reject(&temp.write("bad/oversize.png", &img));
}

#[test]
fn invalid_manifests_archives_and_paths() {
    let temp = Fixture::new();
    let mut library = temp.library();
    for bytes in [
        b"[]".as_slice(),
        b"{",
        &[0xff, 0xff],
        &[],
        &vec![b' '; 128 * 1024 + 1],
        br#"{"spritesheetPath":"absent.png"}"#,
        br#"{"spritesheetPath":"note.txt"}"#,
        br#"{"states":{"idle":"../one.png"}}"#,
        br#"{"states":{"idle":"C:/absolute.png"}}"#,
        br#"{"states":{"idle":"nested/../one.png"}}"#,
        br#"{"states":{"idle":"file:stream.png"}}"#,
        br#"{"states":{"idle":"NUL.png"}}"#,
    ] {
        temp.write("one.png", ONE);
        let path = temp.write("bad/pet.json", bytes);
        reject(&path);
        assert!(library.import(&path, 120).is_err());
    }
    assert_eq!(library.pets.len(), 1);
    assert!(!library.root.exists());
    reject(&temp.zip(
        "duplicate.zip",
        &[
            ("pet.json", b"{}"),
            ("PET.JSON", b"{}"),
            ("spritesheet.png", GRID),
        ],
    ));
    reject(&temp.zip("empty.zip", &[]));
    reject(&temp.zip("traversal.zip", &[("../sheet.png", GRID)]));
    reject(&temp.write("malformed.zip", b"garbage"));
    reject(&temp.write("unrelated.txt", ONE));
    reject(&temp.write("bad.webp", b"RIFF....WEBP............"));
    reject(&temp.write("bad.png", b"sample"));
}
