//! Map Codex/Petdex grids, CodePets manifests, mixed states and animations
//! into a common bounded set of display-size clips.
use super::{
    animation::Animation,
    raster::{self, Image, Rect},
    webp::Decoder,
    Book, Clip, Frame, Pack, Result, MAX_FRAMES,
};
use serde_json::Value;
use std::{collections::HashMap, rc::Rc};

fn state_key(name: &str) -> Option<&'static str> {
    Some(
        match name
            .to_ascii_lowercase()
            .replace(['_', '-', ' '], "")
            .as_str()
        {
            "idle" | "default" | "rest" | "neutral" => "idle",
            "flee" | "dodge" => "flee",
            "interrupted" | "cancelled" | "canceled" => "interrupted",
            "runningright" | "walkright" | "runright" | "right" | "moveright" | "walk" | "run" => {
                "right"
            }
            "runningleft" | "walkleft" | "runleft" | "left" | "moveleft" => "left",
            "wave" | "waving" | "hello" => "wave",
            "jump" | "jumping" | "success" | "complete" | "happy" | "done" | "celebrate" => "done",
            "oops" | "failed" | "failure" | "error" | "sad" => "failed",
            "needsapproval" | "approval" | "needsinput" | "waiting" | "permission"
            | "attention" | "alert" | "ask" => "waiting",
            "busy" | "running" | "working" | "typing" | "coding" | "active" | "processing"
            | "delegating" => "working",
            "review" | "reviewing" | "thinking" | "waitingpeer" => "review",
            _ => return None,
        },
    )
}

fn field<'a>(value: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|name| value.get(name))
}

fn int(v: &Value, fallback: i32) -> i32 {
    v.as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .or_else(|| v.as_str()?.trim().parse().ok())
        .unwrap_or(fallback)
}

fn delay(manifest: &Value, state: &Value) -> Option<i32> {
    let ms = int(&state["frameDuration"], 0);
    if ms > 0 {
        Some(ms)
    } else {
        state
            .get("fps")
            .or_else(|| manifest.get("fps"))
            .filter(|v| !v.is_null())
            .map(|v| 1000 / int(v, 9).clamp(1, 30))
    }
}

pub(super) fn read(source: &mut Pack, side: i32, crisp: bool, thumbnail: bool) -> Result<Book> {
    let manifest = source.manifest.clone();
    let sheet = field(
        &manifest,
        &[
            "spritesheetPath",
            "spriteSheetPath",
            "spritesheet",
            "spriteSheet",
            "sheet",
            "image",
        ],
    )
    .and_then(Value::as_str)
    .map(str::to_owned)
    .or_else(|| source.sheet.clone());
    let book = Book {
        side: side.clamp(20, 512),
        name: source.name(),
        format: String::new(),
        pixel_art: crisp,
        half_width: 0.18,
        half_height: 0.18,
        clips: HashMap::new(),
    };
    let mut reader = Reader {
        source,
        codec: Decoder::default(),
        sheets: HashMap::new(),
        pixels: 0,
        out: Output {
            book,
            count: 0,
            thumbnail,
        },
    };
    let states = field(&manifest, &["animations", "states"]).and_then(Value::as_object);
    if let Some(states) = states.filter(|s| !s.is_empty()) {
        reader.out.book.format = if manifest.get("animations").is_some() {
            "CodePets"
        } else {
            "Sprite pack"
        }
        .into();
        // Prefer a canonical key over any alias in the same manifest.
        let mut list: Vec<_> = states
            .iter()
            .filter_map(|(name, value)| {
                let key = state_key(name)?;
                Some((!name.eq_ignore_ascii_case(key), key, value))
            })
            .collect();
        list.sort_by_key(|item| item.0);
        for (_, key, state) in list {
            if !reader.out.book.clips.contains_key(key) && (!thumbnail || key == "idle") {
                reader.state(key, state, &manifest, sheet.as_deref())?;
            }
        }
    } else {
        let path = sheet
            .as_deref()
            .ok_or("No sprite sheet is listed in the manifest.")?;
        let bytes = reader.source.image(path)?;
        if let Some(animation) = Animation::parse(&bytes)? {
            reader.out.book.format = "Animation".into();
            reader.animation("idle", &animation, delay(&manifest, &Value::Null))?;
        } else {
            let image = reader.sheet(path, &bytes)?;
            reader.default_grid(&image, &manifest)?;
        }
    }
    if !reader.out.book.clips.contains_key("idle") {
        return Err("I couldn't find any visible idle frames in this pack.".into());
    }
    if !thumbnail {
        reader.out.mirror()?;
    }
    Ok(reader.out.book)
}

struct Reader<'a> {
    source: &'a mut Pack,
    codec: Decoder,
    sheets: HashMap<String, Rc<Image>>,
    pixels: usize,
    out: Output,
}

fn frame_size(manifest: &Value) -> (i32, i32) {
    let pair = manifest["frameSize"].as_array().filter(|a| a.len() == 2);
    (
        int(&manifest["frameWidth"], pair.map_or(0, |p| int(&p[0], 0))),
        int(&manifest["frameHeight"], pair.map_or(0, |p| int(&p[1], 0))),
    )
}

impl Reader<'_> {
    fn reserve(&mut self, pixels: usize) -> Result<()> {
        self.pixels += pixels;
        if self.pixels > 32_000_000 {
            return Err("The pack exceeds 32 million pixels in total.".into());
        }
        Ok(())
    }

    fn still(&mut self, bytes: &[u8]) -> Result<Image> {
        let image = if bytes.starts_with(b"RIFF") {
            self.codec.decode(bytes, None)?
        } else {
            raster::png(bytes)?
        };
        self.reserve(image.size.w * image.size.h)?;
        Ok(image)
    }

    fn sheet(&mut self, path: &str, bytes: &[u8]) -> Result<Rc<Image>> {
        let key = path.to_lowercase();
        if let Some(image) = self.sheets.get(&key) {
            return Ok(image.clone());
        }
        let image = Rc::new(self.still(bytes)?);
        self.sheets.insert(key, image.clone());
        Ok(image)
    }

    fn animation(
        &mut self,
        key: &'static str,
        animation: &Animation,
        delay: Option<i32>,
    ) -> Result<()> {
        self.reserve(animation.pixels())?;
        let mut clip = Clip::new();
        let mut visible = false;
        let out = &mut self.out;
        animation.visit(&mut self.codec, |image, millis| {
            // Full animations retain transparent pauses and their timing.
            visible |= out.add(
                key,
                &mut clip,
                image,
                image.size,
                delay.unwrap_or(millis),
                !out.thumbnail,
            )?;
            Ok(!out.thumbnail || !visible)
        })?;
        if visible {
            out.book.clips.insert(key, clip);
        }
        Ok(())
    }

    fn state(
        &mut self,
        key: &'static str,
        descriptor: &Value,
        manifest: &Value,
        default: Option<&str>,
    ) -> Result<()> {
        let path = descriptor
            .as_str()
            .or_else(|| field(descriptor, &["sheet", "file", "path", "image", "src"])?.as_str());
        let folder = field(descriptor, &["folder", "directory"])
            .and_then(Value::as_str)
            .or_else(|| path.filter(|p| std::path::Path::new(p).extension().is_none()));
        let delay = delay(manifest, descriptor);
        if let Some(folder) = folder {
            return self.sequence(key, self.source.png_frames(folder)?, delay);
        }
        if let Some(values) = descriptor
            .as_array()
            .or_else(|| field(descriptor, &["files", "frames"])?.as_array())
        {
            let paths = values
                .iter()
                .map(|v| v.as_str().unwrap_or_default().to_string())
                .collect();
            return self.sequence(key, paths, delay);
        }
        let path = path
            .or(default)
            .ok_or("Choose a PNG, GIF or WebP sprite.")?;
        let bytes = self.source.image(path)?;
        if let Some(animation) = Animation::parse(&bytes)? {
            return self.animation(key, &animation, delay);
        }
        let sheet = self.sheet(path, &bytes)?;
        let (w, h) = frame_size(manifest);
        let row = int(&descriptor["row"], 0);
        let first = int(&descriptor["startFrame"], int(&descriptor["column"], 0));
        let count = int(&descriptor["frames"], int(&descriptor["count"], 1));
        let columns = int(&manifest["columns"], count).max(1);
        let rows = int(&manifest["rows"], 1).max(1);
        let width = int(
            &descriptor["frameWidth"],
            if w > 0 {
                w
            } else {
                sheet.size.w as i32 / columns
            },
        );
        let height = int(
            &descriptor["frameHeight"],
            if h > 0 { h } else { sheet.size.h as i32 / rows },
        );
        let strip = Strip {
            row,
            first,
            count,
            width,
            height,
            delay: delay.unwrap_or(1000 / 9),
        };
        self.out.strip(key, &sheet, strip)
    }

    fn sequence(
        &mut self,
        key: &'static str,
        paths: Vec<String>,
        delay: Option<i32>,
    ) -> Result<()> {
        if !(1..=MAX_FRAMES).contains(&paths.len()) {
            return Err("A PNG sequence must have 1–160 frames.".into());
        }
        let mut clip = Clip::new();
        for path in paths {
            if !path.to_ascii_lowercase().ends_with(".png") {
                return Err("Specify only relative PNG paths in a frame list.".into());
            }
            let bytes = self.source.image(&path)?;
            let image = self.still(&bytes)?;
            if self.out.add(
                key,
                &mut clip,
                &image,
                image.size,
                delay.unwrap_or(1000 / 9),
                false,
            )? && self.out.thumbnail
            {
                break;
            }
        }
        if !clip.frames.is_empty() {
            self.out.book.clips.insert(key, clip);
        }
        Ok(())
    }

    fn default_grid(&mut self, sheet: &Image, manifest: &Value) -> Result<()> {
        let (w, h) = (sheet.size.w as i32, sheet.size.h as i32);
        let cols = int(&manifest["columns"], 8);
        let mut rows = int(&manifest["rows"], 0);
        if rows == 0 {
            let ratio = h as f64 / w as f64;
            let height = frame_size(manifest).1;
            if h % 11 == 0 && (ratio - 1.48958).abs() < 0.16 {
                rows = 11;
            } else if h % 9 == 0 && w % 8 == 0 && (0.9..1.49).contains(&ratio) {
                rows = 9;
            } else if height > 0 {
                rows = h / height;
            }
        }
        if !(9..=32).contains(&rows) || !(1..=32).contains(&cols) || w % cols != 0 || h % rows != 0
        {
            return Err("Use an 8 × 9 or 8 × 11 pet sheet, or include a pet.json with frameSize and states.".into());
        }
        let (width, height) = (w / cols, h / rows);
        if width < 8 || height < 8 {
            return Err("The sprite cells are too small.".into());
        }
        self.out.book.format = if self.source.built_in() {
            "Built-in"
        } else {
            "Codex / Petdex"
        }
        .into();
        let grid = [
            ("idle", 6, 225),
            ("right", 8, 79),
            ("left", 8, 79),
            ("wave", 4, 160),
            ("done", 5, 133),
            ("failed", 8, 150),
            ("waiting", 6, 185),
            ("working", 6, 128),
            ("review", 6, 190),
        ];
        for (row, (key, frames, delay)) in grid.into_iter().enumerate() {
            self.out.strip(
                key,
                sheet,
                Strip {
                    row: row as i32,
                    first: 0,
                    count: frames.min(cols),
                    width,
                    height,
                    delay,
                },
            )?;
            if self.out.thumbnail {
                break;
            }
        }
        Ok(())
    }
}

struct Strip {
    row: i32,
    first: i32,
    count: i32,
    width: i32,
    height: i32,
    delay: i32,
}

struct Output {
    book: Book,
    count: usize,
    thumbnail: bool,
}

impl Output {
    fn reserve(&mut self) -> Result<()> {
        self.count += 1;
        let side = self.book.side as usize;
        if self.count > MAX_FRAMES || self.count * side * side > 24_000_000 {
            return Err("This pack has too many animation frames for the chosen pet size.".into());
        }
        Ok(())
    }

    fn strip(&mut self, key: &'static str, image: &Image, s: Strip) -> Result<()> {
        if s.row < 0
            || s.first < 0
            || !(1..=48).contains(&s.count)
            || s.width <= 0
            || s.height <= 0
            || (s.row as i64 + 1) * s.height as i64 > image.size.h as i64
            || (s.first as i64 + s.count as i64) * s.width as i64 > image.size.w as i64
        {
            return Err(
                "An animation extends outside its sprite sheet. Check frameSize, row and frames."
                    .into(),
            );
        }
        let mut clip = Clip::new();
        for i in 0..s.count {
            let src = Rect {
                x: ((s.first + i) * s.width) as usize,
                y: (s.row * s.height) as usize,
                w: s.width as usize,
                h: s.height as usize,
            };
            if self.add(key, &mut clip, image, src, s.delay, false)? && self.thumbnail {
                break;
            }
        }
        if !clip.frames.is_empty() {
            self.book.clips.insert(key, clip);
        }
        Ok(())
    }

    fn add(
        &mut self,
        key: &str,
        clip: &mut Clip,
        image: &Image,
        src: Rect,
        delay: i32,
        keep_blank: bool,
    ) -> Result<bool> {
        self.reserve()?;
        let frame = raster::render(image, src, self.book.side, self.book.pixel_art)?;
        let bounds = alpha_bounds(&frame);
        if let Some((w, h)) = bounds {
            if key == "idle" {
                self.book.half_width = self.book.half_width.max(w);
                self.book.half_height = self.book.half_height.max(h);
            }
        }
        if keep_blank || bounds.is_some() {
            clip.add(frame, delay);
        }
        Ok(bounds.is_some())
    }

    fn mirror(&mut self) -> Result<()> {
        let (existing, missing) = match (
            self.book.clips.contains_key("left"),
            self.book.clips.contains_key("right"),
        ) {
            (true, false) => ("left", "right"),
            (false, true) => ("right", "left"),
            _ => return Ok(()),
        };
        let original = self.book.clips.remove(existing).unwrap();
        let mut mirrored = Clip::new();
        mirrored.ends.clone_from(&original.ends);
        for frame in &original.frames {
            self.reserve()?;
            let mut pixels = Vec::with_capacity(frame.pixels.len());
            for row in frame.pixels.chunks_exact(frame.width as usize * 4) {
                for pixel in row.rchunks_exact(4) {
                    pixels.extend_from_slice(pixel);
                }
            }
            mirrored.frames.push(Frame {
                width: frame.width,
                height: frame.height,
                pixels: pixels.into(),
            });
        }
        self.book.clips.insert(existing, original);
        self.book.clips.insert(missing, mirrored);
        Ok(())
    }
}

fn alpha_bounds(frame: &Frame) -> Option<(f64, f64)> {
    let side = frame.width as usize;
    let (mut left, mut top, mut right, mut bottom, mut count) = (side, side, 0, 0, 0);
    for (y, row) in frame.pixels.chunks_exact(side * 4).enumerate() {
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] >= 48 {
                count += 1;
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if count < 4.max(side * side / 2000) || right < left + 2 || bottom < top + 2 {
        return None;
    }
    let side = side as f64;
    let half = |lo, hi| (side * 0.5 - lo as f64).max(hi as f64 - side * 0.5) / side;
    Some((half(left, right), half(top, bottom)))
}
