//! Embedded x64 libwebp decoder. A batch keeps one
//! lease for all ANMF patches. There is no WIC or PATH dependency.
use super::{
    io_err,
    raster::{Image, Rect},
    unique, Result,
};
use std::fs;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, Weak};
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

const BAD: &str = "This WebP file is incomplete or invalid. Try a fresh copy of the sprite sheet.";
const WEBP: &str = "libwebp-7.dll";
const YUV: &str = "libsharpyuv-0.dll";

pub(super) fn u24(data: &[u8], at: usize) -> usize {
    data[at] as usize | (data[at + 1] as usize) << 8 | (data[at + 2] as usize) << 16
}

pub(super) fn size(data: &[u8]) -> Result<usize> {
    if data.len() < 20 || !data.starts_with(b"RIFF") || &data[8..12] != b"WEBP" {
        return Err(BAD.into());
    }
    let n = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize + 8;
    if n < 20 || n > data.len() {
        return Err(BAD.into());
    }
    Ok(n)
}

/// RIFF lengths exclude the alignment byte. The returned payload excludes it too.
pub(super) fn chunk(data: &[u8], position: usize) -> Result<(&[u8], usize)> {
    let head = data.get(position..position + 8).ok_or(BAD)?;
    let len = u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize;
    let end = position + 8 + len;
    let next = end + (len & 1);
    if next > data.len() {
        return Err(BAD.into());
    }
    Ok((&data[position + 8..end], next))
}

fn dimensions(data: &[u8]) -> Result<Rect> {
    let bytes = &data[..size(data)?];
    let mut pos = 12;
    let mut canvas = None;
    let mut frame = None;
    while pos < bytes.len() {
        let (payload, next) = chunk(bytes, pos)?;
        match &bytes[pos..pos + 4] {
            b"VP8X" => {
                if pos != 12 || payload.len() != 10 || payload[0] & 2 != 0 {
                    return Err(BAD.into());
                }
                canvas = Some(Rect::size(u24(payload, 4) + 1, u24(payload, 7) + 1).check()?);
            }
            b"ANMF" | b"ANIM" => return Err(BAD.into()),
            b"VP8L" => {
                if frame.is_some() || payload.len() < 5 || payload[0] != 0x2f {
                    return Err(BAD.into());
                }
                let bits = u32::from_le_bytes(payload[1..5].try_into().unwrap()) as usize;
                if bits >> 29 != 0 {
                    return Err(BAD.into());
                }
                frame = Some(Rect::size((bits & 16383) + 1, ((bits >> 14) & 16383) + 1).check()?);
            }
            b"VP8 " => {
                if frame.is_some() || payload.len() < 10 || u24(payload, 3) != 0x2a019d {
                    return Err(BAD.into());
                }
                let dim = |i| u16::from_le_bytes([payload[i], payload[i + 1]]) as usize & 16383;
                frame = Some(Rect::size(dim(6), dim(8)).check()?);
            }
            _ if pos == 12 => return Err(BAD.into()),
            _ => (),
        }
        pos = next;
    }
    let frame = frame.ok_or(BAD)?;
    if canvas.is_some_and(|c| (c.w, c.h) != (frame.w, frame.h)) {
        return Err(BAD.into());
    }
    Ok(frame)
}

type Info = unsafe extern "C" fn(*const u8, usize, *mut i32, *mut i32) -> i32;
type Decode = unsafe extern "C" fn(*const u8, usize, *mut u8, usize, i32) -> *mut u8;

struct Bundle {
    path: PathBuf,
    handle: usize,
}

impl Drop for Bundle {
    fn drop(&mut self) {
        if self.handle != 0 {
            // SAFETY: No function pointers are used after the final lease drops.
            unsafe {
                FreeLibrary(self.handle as _);
            }
        }
        for name in [WEBP, YUV] {
            let _ = fs::remove_file(self.path.join(name));
        }
        let _ = fs::remove_dir(&self.path);
    }
}

struct NativeCodec {
    _bundle: Bundle,
    info: Info,
    decode: Decode,
}

impl NativeCodec {
    fn acquire() -> Result<Arc<Self>> {
        static CODEC: Mutex<Weak<NativeCodec>> = Mutex::new(Weak::new());
        let mut shared = CODEC
            .lock()
            .map_err(|_| "The WebP decoder is unavailable.")?;
        if let Some(codec) = shared.upgrade() {
            return Ok(codec);
        }
        let path = std::env::temp_dir().join(format!("Sidestep-WebP-{}", unique()?));
        fs::create_dir(&path).map_err(io_err)?;
        let mut bundle = Bundle { path, handle: 0 };
        for (name, data) in [
            (
                YUV,
                include_bytes!("../../third_party/libwebp/libsharpyuv-0.dll").as_slice(),
            ),
            (
                WEBP,
                include_bytes!("../../third_party/libwebp/libwebp-7.dll").as_slice(),
            ),
        ] {
            let mut dest = fs::File::create_new(bundle.path.join(name)).map_err(io_err)?;
            dest.write_all(data).map_err(io_err)?;
        }
        let name: Vec<u16> = bundle
            .path
            .join(WEBP)
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        // SAFETY: Only the known x64 DLLs embedded at build time are loaded.
        // Both exports use the documented libwebp C ABI and are thread safe.
        let codec = unsafe {
            let h = LoadLibraryExW(
                name.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if h.is_null() {
                return Err("Windows could not load the bundled WebP decoder.".into());
            }
            bundle.handle = h as usize;
            let info = GetProcAddress(h, c"WebPGetInfo".as_ptr().cast()).ok_or(BAD)?;
            let decode = GetProcAddress(h, c"WebPDecodeBGRAInto".as_ptr().cast()).ok_or(BAD)?;
            Arc::new(Self {
                _bundle: bundle,
                info: std::mem::transmute::<unsafe extern "system" fn() -> isize, Info>(info),
                decode: std::mem::transmute::<unsafe extern "system" fn() -> isize, Decode>(decode),
            })
        };
        *shared = Arc::downgrade(&codec);
        Ok(codec)
    }
}

#[derive(Default)]
pub(super) struct Decoder(Option<Arc<NativeCodec>>);

impl Decoder {
    pub(super) fn decode(&mut self, data: &[u8], expected: Option<Rect>) -> Result<Image> {
        let size = dimensions(data)?;
        if expected.is_some_and(|r| (r.w, r.h) != (size.w, size.h)) {
            return Err(BAD.into());
        }
        if self.0.is_none() {
            self.0 = Some(NativeCodec::acquire()?);
        }
        let codec = self.0.as_ref().unwrap();
        let mut w = 0;
        let mut h = 0;
        // SAFETY: Local width and height slots are writable. The output length
        // and stride are calculated from validated, bounded dimensions.
        let mut bgra = unsafe {
            if (codec.info)(data.as_ptr(), data.len(), &mut w, &mut h) == 0
                || (w as usize, h as usize) != (size.w, size.h)
            {
                return Err(BAD.into());
            }
            let mut dst = vec![0u8; size.w * size.h * 4];
            if (codec.decode)(
                data.as_ptr(),
                data.len(),
                dst.as_mut_ptr(),
                dst.len(),
                4 * w,
            )
            .is_null()
            {
                return Err(BAD.into());
            }
            dst
        };
        for p in bgra.as_chunks_mut::<4>().0 {
            let a = p[3] as u16;
            for c in &mut p[..3] {
                *c = ((*c as u16 * a + 127) / 255) as u8;
            }
        }
        Ok(Image { size, bgra })
    }
}
