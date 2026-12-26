//! Validate the complete animation before decoding pixels. Playback requires
//! only a canvas, the current patch and (GIF disposal 3) one rectangle snapshot.
use super::raster::{self, Image, Rect};
use super::webp::{self, chunk, u24, Decoder};
use super::{Result, MAX_FRAMES};

const BAD: &str = "The GIF or animated WebP is incomplete or has invalid frames.";

struct Patch {
    rect: Rect,
    start: usize,
    end: usize,
    delay: i32,
    disposal: u8,
    replace: bool,
    alpha: bool,
    control: Option<usize>,
}

pub(super) struct Animation<'a> {
    data: &'a [u8],
    size: Rect,
    background: [u8; 4],
    gif_header: usize,
    frames: Vec<Patch>,
}

fn word(data: &[u8], i: usize) -> usize {
    u16::from_le_bytes([data[i], data[i + 1]]) as usize
}

fn palette(flags: u8) -> usize {
    if flags & 128 == 0 {
        0
    } else {
        6 << (flags & 7)
    }
}

fn blocks(data: &[u8], mut pos: usize) -> Result<usize> {
    while let Some(&length) = data.get(pos) {
        pos += 1 + length as usize;
        if length == 0 {
            return Ok(pos);
        }
    }
    Err("A GIF data block is incomplete.".into())
}

impl<'a> Animation<'a> {
    pub(super) fn parse(data: &'a [u8]) -> Result<Option<Self>> {
        let mut animation = Self {
            data,
            size: Rect::size(0, 0),
            background: [0; 4],
            gif_header: 0,
            frames: Vec::new(),
        };
        if data.starts_with(b"GIF") {
            animation.read_gif()?;
        } else if data.len() >= 30
            && data.starts_with(b"RIFF")
            && &data[8..16] == b"WEBPVP8X"
            && data[20] & 2 != 0
        {
            animation.read_webp()?;
        } else {
            return Ok(None);
        }
        if animation.frames.is_empty() {
            return Err(BAD.into());
        }
        Ok(Some(animation))
    }

    pub(super) fn pixels(&self) -> usize {
        self.size.w * self.size.h * self.frames.len()
    }

    fn add(&mut self, patch: Patch) -> Result<()> {
        if !self.size.contains(patch.rect) || patch.disposal > 3 {
            return Err(BAD.into());
        }
        if self.frames.len() >= MAX_FRAMES {
            return Err("An animation has more than 160 frames.".into());
        }
        self.frames.push(patch);
        Ok(())
    }

    fn read_gif(&mut self) -> Result<()> {
        let data = self.data;
        if data.len() < 14 || !matches!(&data[..6], b"GIF87a" | b"GIF89a") {
            return Err(BAD.into());
        }
        self.size = Rect::size(word(data, 6), word(data, 8)).check()?;
        self.gif_header = 13 + palette(data[10]);
        let mut pos = self.gif_header;
        let mut control = None;
        let mut transparent = false;
        while pos < data.len() && data[pos] != 0x3b {
            if data[pos] == 0x21 {
                match data.get(pos + 1).ok_or(BAD)? {
                    0xf9 => {
                        if pos + 8 > data.len() || data[pos + 2] != 4 || data[pos + 7] != 0 {
                            return Err(BAD.into());
                        }
                        control = Some(pos);
                    }
                    1 => control = None, // Plain Text consumes a pending GCE.
                    _ => (),
                }
                pos = blocks(data, pos + 2)?;
                continue;
            }
            if data[pos] != 0x2c || pos + 10 > data.len() {
                return Err(BAD.into());
            }
            let start = pos;
            let rect = Rect {
                x: word(data, pos + 1),
                y: word(data, pos + 3),
                w: word(data, pos + 5),
                h: word(data, pos + 7),
            };
            let (delay, disposal) = if let Some(c) = control {
                transparent |= data[c + 3] & 1 != 0;
                (word(data, c + 4) as i32 * 10, (data[c + 3] >> 2) & 7)
            } else {
                (0, 0)
            };
            let table = palette(data[pos + 9]);
            pos += 10 + table;
            if (table == 0 && self.gif_header == 13) || pos + 1 >= data.len() || data[pos + 1] == 0
            {
                return Err(BAD.into());
            }
            pos = blocks(data, pos + 1)?;
            self.add(Patch {
                rect,
                start,
                end: pos,
                delay,
                disposal,
                replace: false,
                alpha: false,
                control: control.take(),
            })?;
        }
        if data.get(pos) != Some(&0x3b) {
            return Err(BAD.into());
        }
        let bg = 13 + 3 * data[11] as usize;
        if !transparent && bg + 3 <= self.gif_header {
            self.background = [data[bg + 2], data[bg + 1], data[bg], 255];
        }
        Ok(())
    }

    // GDI+ decodes an isolated patch, preserving palette and interlacing. We
    // handle offsets, transparency and disposal on our own canvas afterward.
    fn gif_patch(&self, patch: &Patch) -> Result<Image> {
        let mut file = self.data[..self.gif_header].to_vec();
        file[6..8].copy_from_slice(&(patch.rect.w as u16).to_le_bytes());
        file[8..10].copy_from_slice(&(patch.rect.h as u16).to_le_bytes());
        if let Some(at) = patch.control {
            file.extend(&self.data[at..at + 8]);
            file[self.gif_header + 3] &= 1;
        }
        let pos = file.len();
        file.extend(&self.data[patch.start..patch.end]);
        file[pos + 1..pos + 5].fill(0);
        file.push(0x3b);
        raster::decode(&file, patch.rect)
    }

    fn read_webp(&mut self) -> Result<()> {
        let data = &self.data[..webp::size(self.data)?];
        if data.len() < 30 || data[16..20] != 10u32.to_le_bytes() {
            return Err(BAD.into());
        }
        self.size = Rect::size(u24(data, 24) + 1, u24(data, 27) + 1).check()?;
        // The WebP animation background is a hint. Like libwebp we keep the
        // canvas transparent, including after a dispose-to-background patch.
        let mut settings = false;
        let mut pos = 30;
        while pos < data.len() {
            let (body, next) = chunk(data, pos)?;
            match &data[pos..pos + 4] {
                b"ANIM" => {
                    if settings || body.len() != 6 {
                        return Err(BAD.into());
                    }
                    settings = true;
                }
                b"ANMF" => {
                    if !settings || body.len() < 24 {
                        return Err(BAD.into());
                    }
                    let rect = Rect {
                        x: 2 * u24(body, 0),
                        y: 2 * u24(body, 3),
                        w: u24(body, 6) + 1,
                        h: u24(body, 9) + 1,
                    };
                    let alpha = &body[16..20] == b"ALPH";
                    let image = if alpha { chunk(body, 16)?.1 } else { 16 };
                    let image_end = chunk(body, image)?.1;
                    let format = &body[image..image + 4];
                    if format != b"VP8 " && (alpha || format != b"VP8L") {
                        return Err(BAD.into());
                    }
                    let mut tail = image_end;
                    while tail < body.len() {
                        tail = chunk(body, tail)?.1;
                    }
                    self.add(Patch {
                        rect,
                        start: pos + 24,
                        end: pos + 8 + image_end,
                        delay: u24(body, 12) as i32,
                        disposal: if body[15] & 1 != 0 { 2 } else { 0 },
                        replace: body[15] & 2 != 0,
                        alpha,
                        control: None,
                    })?;
                }
                _ => (),
            }
            pos = next;
        }
        Ok(())
    }

    fn webp_patch(&self, patch: &Patch, codec: &mut Decoder) -> Result<Image> {
        // Rewrap VP8L or ALPH + VP8 as a still image. The latter needs VP8X.
        let mut file = self.data[..if patch.alpha { 30 } else { 12 }].to_vec();
        if patch.alpha {
            file[20] = 16;
            file[24..27].copy_from_slice(&(patch.rect.w - 1).to_le_bytes()[..3]);
            file[27..30].copy_from_slice(&(patch.rect.h - 1).to_le_bytes()[..3]);
        }
        file.extend(&self.data[patch.start..patch.end]);
        let length = (file.len() - 8) as u32;
        file[4..8].copy_from_slice(&length.to_le_bytes());
        codec.decode(&file, Some(patch.rect))
    }

    pub(super) fn visit(
        &self,
        codec: &mut Decoder,
        mut next: impl FnMut(&Image, i32) -> Result<bool>,
    ) -> Result<()> {
        let mut canvas = Image {
            size: self.size,
            bgra: self.background.repeat(self.size.w * self.size.h),
        };
        for patch in &self.frames {
            let image = if self.gif_header != 0 {
                self.gif_patch(patch)?
            } else {
                self.webp_patch(patch, codec)?
            };
            let r = patch.rect;
            let row = |y| {
                let at = ((r.y + y) * self.size.w + r.x) * 4;
                at..at + r.w * 4
            };
            let mut previous = Vec::new();
            for (y, src) in image.bgra.chunks_exact(r.w * 4).enumerate() {
                let dst = &mut canvas.bgra[row(y)];
                if patch.disposal == 3 {
                    previous.extend_from_slice(dst);
                }
                if patch.replace {
                    dst.copy_from_slice(src);
                } else {
                    for (to, from) in dst
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(src.as_chunks::<4>().0)
                    {
                        let inv = 255 - from[3] as u16;
                        for i in 0..4 {
                            to[i] =
                                from[i].saturating_add(((to[i] as u16 * inv + 127) / 255) as u8);
                        }
                    }
                }
            }
            if !next(&canvas, if patch.delay == 0 { 100 } else { patch.delay })? {
                break;
            }
            match patch.disposal {
                2 => {
                    let fill = self.background.repeat(r.w);
                    for y in 0..r.h {
                        canvas.bgra[row(y)].copy_from_slice(&fill);
                    }
                }
                3 => {
                    for (y, src) in previous.chunks_exact(r.w * 4).enumerate() {
                        canvas.bgra[row(y)].copy_from_slice(src);
                    }
                }
                _ => (),
            }
        }
        Ok(())
    }
}
