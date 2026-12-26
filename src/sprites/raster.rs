//! GDI+ decodes PNGs and individual GIF patches and resamples the frames.
//! No GDI+ object leaves the import thread.
use super::{Frame, Result};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::core::IUnknown_Vtbl;
use windows_sys::Win32::{Graphics::GdiPlus as gp, UI::Shell::SHCreateMemStream};

const PARGB: i32 = 0x000e200b; // PixelFormat32bppPARGB
const BAD: &str = "The sprite image could not be decoded.";

#[derive(Clone, Copy, Debug)]
pub(super) struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Rect {
    pub fn size(w: usize, h: usize) -> Self {
        Self { x: 0, y: 0, w, h }
    }

    pub fn check(self) -> Result<Self> {
        if self.w == 0
            || self.h == 0
            || self.w > 8192
            || self.h > 8192
            || self.w * self.h > 24_000_000
        {
            return Err(
                "A sprite image must fit within 8,192 pixels per side and 24 million pixels."
                    .into(),
            );
        }
        Ok(self)
    }

    pub fn contains(self, rect: Rect) -> bool {
        rect.w > 0 && rect.h > 0 && rect.x + rect.w <= self.w && rect.y + rect.h <= self.h
    }
}

/// All working surfaces are premultiplied and stored top-down, just like Frame.
pub(super) struct Image {
    pub size: Rect,
    pub bgra: Vec<u8>,
}

fn check(code: gp::Status) -> Result<()> {
    if code == gp::Ok {
        Ok(())
    } else {
        Err(BAD.into())
    }
}

pub(super) fn startup() -> Result<()> {
    // One process-lifetime token also covers background thumbnail threads.
    static STARTED: OnceLock<Result<usize>> = OnceLock::new();
    STARTED
        .get_or_init(|| {
            let input = gp::GdiplusStartupInput {
                GdiplusVersion: 1,
                SuppressExternalCodecs: 1,
                ..Default::default()
            };
            let mut token = 0;
            // SAFETY: All pointers outlive the call. No startup callbacks.
            check(unsafe { gp::GdiplusStartup(&mut token, &input, null_mut()) })?;
            Ok(token)
        })
        .clone()
        .map(|_| ())
}

struct Stream(*mut c_void);
impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: SHCreateMemStream returned one owned IStream reference.
        // IStream's first three vtable slots implement IUnknown.
        unsafe {
            let vtable = *self.0.cast::<*const IUnknown_Vtbl>();
            ((*vtable).Release)(self.0);
        }
    }
}

struct Bitmap(*mut gp::GpBitmap);
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDisposeImage(self.0.cast());
        }
    }
}

struct Graphics(*mut gp::GpGraphics);
impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDeleteGraphics(self.0);
        }
    }
}

struct Attributes(*mut gp::GpImageAttributes);
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDisposeImageAttributes(self.0);
        }
    }
}

pub(super) fn png(data: &[u8]) -> Result<Image> {
    if data.len() < 33 || !data.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR") {
        return Err("The sprite sheet needs to be a PNG or still WebP image.".into());
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap()) as usize;
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap()) as usize;
    decode(data, Rect::size(width, height))
}

pub(super) fn background(data: &[u8]) -> Result<Frame> {
    let img = png(data)?;
    Ok(Frame {
        width: img.size.w as i32,
        height: img.size.h as i32,
        pixels: img.bgra.into(),
    })
}

/// The caller verifies the container and limits the dimensions before letting
/// the Windows codec see any data. The GIF path uses one isolated patch at a time.
pub(super) fn decode(data: &[u8], expected: Rect) -> Result<Image> {
    expected.check()?;
    startup()?;
    // SAFETY: Stream owns its copy of the bytes and outlives the bitmap. GDI+
    // writes exactly width*height pixels into the explicit user buffer.
    unsafe {
        let ptr = SHCreateMemStream(data.as_ptr(), data.len() as u32);
        if ptr.is_null() {
            return Err(BAD.into());
        }
        let stream = Stream(ptr);
        let mut src = null_mut();
        check(gp::GdipCreateBitmapFromStream(stream.0, &mut src))?;
        let bitmap = Bitmap(src);
        let (mut w, mut h) = (0u32, 0u32);
        check(gp::GdipGetImageWidth(bitmap.0.cast(), &mut w))?;
        check(gp::GdipGetImageHeight(bitmap.0.cast(), &mut h))?;
        if (w as usize, h as usize) != (expected.w, expected.h) {
            return Err("The image dimensions do not match its header.".into());
        }
        let mut pixels = vec![0u8; expected.w * expected.h * 4];
        let mut info = gp::BitmapData {
            Width: w,
            Height: h,
            Stride: w as i32 * 4,
            PixelFormat: PARGB,
            Scan0: pixels.as_mut_ptr().cast(),
            Reserved: 0,
        };
        let flags = (gp::ImageLockModeRead | gp::ImageLockModeUserInputBuf) as u32;
        check(gp::GdipBitmapLockBits(
            bitmap.0,
            null(),
            flags,
            PARGB,
            &mut info,
        ))?;
        check(gp::GdipBitmapUnlockBits(bitmap.0, &mut info))?;
        Ok(Image {
            size: Rect::size(w as usize, h as usize),
            bgra: pixels,
        })
    }
}

pub(super) fn render(image: &Image, src: Rect, side: i32, crisp: bool) -> Result<Frame> {
    if !image.size.contains(src)
        || !(20..=512).contains(&side)
        || image.bgra.len() != image.size.w * image.size.h * 4
    {
        return Err(BAD.into());
    }
    startup()?;
    let scale = side as f64 / src.w.max(src.h) as f64;
    let w = (src.w as f64 * scale).round_ties_even().max(1.) as i32;
    let h = (src.h as f64 * scale).round_ties_even().max(1.) as i32;
    let mut pixels = vec![0u8; (side * side * 4) as usize];

    // SAFETY: Both backing buffers stay in scope until all handles have been
    // disposed. Only the target is used as a mutable graphics surface.
    unsafe {
        let mut ptr = null_mut();
        check(gp::GdipCreateBitmapFromScan0(
            image.size.w as i32,
            image.size.h as i32,
            (image.size.w * 4) as i32,
            PARGB,
            image.bgra.as_ptr(),
            &mut ptr,
        ))?;
        let source = Bitmap(ptr);
        let mut ptr = null_mut();
        check(gp::GdipCreateBitmapFromScan0(
            side,
            side,
            side * 4,
            PARGB,
            pixels.as_mut_ptr(),
            &mut ptr,
        ))?;
        let target = Bitmap(ptr);
        let mut ctx = null_mut();
        check(gp::GdipGetImageGraphicsContext(target.0.cast(), &mut ctx))?;
        let g = Graphics(ctx);
        check(gp::GdipSetCompositingMode(
            g.0,
            gp::CompositingModeSourceCopy,
        ))?;
        check(gp::GdipSetPixelOffsetMode(g.0, gp::PixelOffsetModeHalf))?;
        check(gp::GdipSetInterpolationMode(
            g.0,
            if crisp {
                gp::InterpolationModeNearestNeighbor
            } else {
                gp::InterpolationModeHighQualityBicubic
            },
        ))?;
        let (mut x, mut y) = (src.x as i32, src.y as i32);
        let (sw, sh) = (src.w as i32, src.h as i32);
        let mut cell = None;
        let mut edge = None;
        if !crisp {
            // Isolate the requested cell so interpolation cannot pull color
            // from adjacent sprites. Mirror its edges at the sampling boundary.
            if src.w != image.size.w || src.h != image.size.h {
                let mut crop = null_mut();
                check(gp::GdipCloneBitmapAreaI(
                    x, y, sw, sh, PARGB, source.0, &mut crop,
                ))?;
                cell = Some(Bitmap(crop));
                (x, y) = (0, 0);
            }
            let mut attr = null_mut();
            check(gp::GdipCreateImageAttributes(&mut attr))?;
            edge = Some(Attributes(attr));
            check(gp::GdipSetImageAttributesWrapMode(
                attr,
                gp::WrapModeTileFlipXY,
                0,
                0,
            ))?;
        }
        check(gp::GdipDrawImageRectRectI(
            g.0,
            cell.as_ref().unwrap_or(&source).0.cast(),
            (side - w) / 2,
            (side - h) / 2,
            w,
            h,
            x,
            y,
            sw,
            sh,
            gp::UnitPixel,
            edge.as_ref().map_or(null(), |a| a.0),
            0,
            null_mut(),
        ))?;
    }
    Ok(Frame {
        width: side,
        height: side,
        pixels: pixels.into(),
    })
}
