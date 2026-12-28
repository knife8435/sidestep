//! Fixed-size top-down DIB per visible layer. A changed animation frame
//! updates pixels; moving a frame between ticks only calls SetWindowPos.
use crate::native::Window;
#[cfg(test)]
use crate::sprites::Frame;
use sidestep_core::platform::{OverlayImage, OverlayRect};
use std::{
    io,
    ptr::{copy_nonoverlapping, null_mut},
    sync::Arc,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus as gp},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u8,
    size: SIZE,
    last: Option<Arc<[u8]>>,
    opacity: Option<u8>,
}
impl Surface {
    fn new(w: i32, h: i32) -> Result<Self, String> {
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return Err("Invalid layer dimensions.".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            let mut ptr = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
            if bitmap.is_null() {
                let e = io::Error::last_os_error();
                DeleteDC(dc);
                return Err(e.to_string());
            }
            let old = SelectObject(dc, bitmap);
            Ok(Self {
                dc,
                bitmap,
                old,
                pixels: ptr.cast(),
                size: SIZE { cx: w, cy: h },
                last: None,
                opacity: None,
            })
        }
    }
    fn copy(&self, frame: OverlayImage<'_>, sharp: bool) -> bool {
        const PARGB: i32 = 0xe200b;
        let (w, h) = (self.size.cx, self.size.cy);
        if !frame.valid() {
            return false;
        }
        // GDI+ stays initialized by the sprite loader. The source bitmap is
        // read-only and neither bitmap outlives its backing frame or DIB.
        unsafe {
            if (w, h) == (frame.width, frame.height) {
                copy_nonoverlapping(frame.bgra.as_ptr(), self.pixels, frame.bgra.len());
                return true;
            }
            let mut src = null_mut();
            let mut dest = null_mut();
            if gp::GdipCreateBitmapFromScan0(
                frame.width,
                frame.height,
                frame.width * 4,
                PARGB,
                frame.bgra.as_ptr().cast_mut(),
                &mut src,
            ) != gp::Ok
            {
                return false;
            }
            if gp::GdipCreateBitmapFromScan0(w, h, w * 4, PARGB, self.pixels, &mut dest) != gp::Ok {
                gp::GdipDisposeImage(src.cast());
                return false;
            }
            let mut graphics = null_mut();
            let mut ok = false;
            if gp::GdipGetImageGraphicsContext(dest.cast(), &mut graphics) == gp::Ok {
                gp::GdipSetCompositingMode(graphics, gp::CompositingModeSourceCopy);
                gp::GdipSetInterpolationMode(
                    graphics,
                    if sharp {
                        gp::InterpolationModeNearestNeighbor
                    } else {
                        gp::InterpolationModeHighQualityBicubic
                    },
                );
                gp::GdipSetPixelOffsetMode(graphics, gp::PixelOffsetModeHalf);
                ok = gp::GdipDrawImageRectRectI(
                    graphics,
                    src.cast(),
                    0,
                    0,
                    w,
                    h,
                    0,
                    0,
                    frame.width,
                    frame.height,
                    gp::UnitPixel,
                    null_mut(),
                    0,
                    null_mut(),
                ) == gp::Ok;
                gp::GdipDeleteGraphics(graphics);
            }
            gp::GdipDisposeImage(dest.cast());
            gp::GdipDisposeImage(src.cast());
            ok
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub struct Layer {
    pub window: Window,
    surface: Option<Surface>,
    at: POINT,
    visible: bool,
    interactive: bool,
}
impl Layer {
    pub fn new(title: &str) -> Result<Self, String> {
        Ok(Self {
            window: Window::overlay(title)?,
            surface: None,
            at: POINT::default(),
            visible: false,
            interactive: false,
        })
    }
    pub fn interactive(&mut self, yes: bool) {
        if self.interactive == yes {
            return;
        }
        let h = self.window.0;
        unsafe {
            let flags = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            SetWindowLongW(
                h,
                GWL_EXSTYLE,
                (if yes {
                    flags & !WS_EX_TRANSPARENT
                } else {
                    flags | WS_EX_TRANSPARENT
                }) as i32,
            );
        }
        self.interactive = yes;
    }
    pub fn release(&self) {
        unsafe {
            if GetCapture() == self.window.0 {
                ReleaseCapture();
            }
        }
    }
    pub fn hide(&mut self) {
        self.release();
        self.interactive(false);
        if self.visible {
            unsafe {
                ShowWindow(self.window.0, SW_HIDE);
            }
            self.visible = false;
        }
        if let Some(surface) = &mut self.surface {
            surface.last = None;
        }
    }
    #[cfg(test)]
    pub fn draw(
        &mut self,
        frame: &Frame,
        at: POINT,
        w: i32,
        h: i32,
        sharp: bool,
        opacity: u8,
    ) -> Result<(), String> {
        self.draw_image(
            OverlayImage {
                width: frame.width,
                height: frame.height,
                bgra: &frame.pixels,
            },
            OverlayRect {
                x: at.x,
                y: at.y,
                width: w,
                height: h,
            },
            sharp,
            opacity,
        )
    }
    pub fn draw_image(
        &mut self,
        frame: OverlayImage<'_>,
        rect: OverlayRect,
        sharp: bool,
        opacity: u8,
    ) -> Result<(), String> {
        let OverlayRect {
            x,
            y,
            width: w,
            height: h,
        } = rect;
        let at = POINT { x, y };
        if !self
            .surface
            .as_ref()
            .is_some_and(|s| s.size.cx == w && s.size.cy == h)
        {
            self.surface = Some(Surface::new(w, h)?);
        }
        let surface = self.surface.as_mut().unwrap();
        let hwnd = self.window.0;
        let frame_changed = !surface
            .last
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(p, frame.bgra));
        if frame_changed && !surface.copy(frame, sharp) {
            return Err("Could not render the selected frame.".into());
        }
        if frame_changed || surface.opacity != Some(opacity) {
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: opacity,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if unsafe {
                UpdateLayeredWindow(
                    hwnd,
                    null_mut(),
                    &at,
                    &surface.size,
                    surface.dc,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                )
            } == 0
            {
                return Err(io::Error::last_os_error().to_string());
            }
            surface.last = Some(frame.bgra.clone());
            surface.opacity = Some(opacity);
        }
        if !self.visible || self.at.x != at.x || self.at.y != at.y {
            if unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    at.x,
                    at.y,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOSIZE,
                )
            } == 0
            {
                return Err(io::Error::last_os_error().to_string());
            }
            self.at = at;
            self.visible = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_click_through_and_drag_hit_test() {
        let mut layer = Layer::new("Sidestep test overlay").unwrap();
        let hwnd = layer.window.0;
        let book = crate::sprites::PetEntry::pip().open(120, true).unwrap();
        let p = POINT { x: 25, y: 50 };
        layer.draw(book.idle(), p, 112, 112, true, 100).unwrap();
        unsafe {
            let required = WS_EX_LAYERED
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST;
            assert_eq!(
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & required,
                required
            );
            assert_ne!(IsWindowVisible(hwnd), 0);
            assert_eq!(
                SendMessageW(hwnd, WM_NCHITTEST, 0, 0),
                HTTRANSPARENT as isize
            );
            assert_eq!(
                SendMessageW(hwnd, WM_MOUSEACTIVATE, 0, 0),
                MA_NOACTIVATE as isize
            );
            layer.interactive(true);
            assert_eq!(
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT,
                0
            );
            assert_eq!(SendMessageW(hwnd, WM_NCHITTEST, 0, 0), HTCLIENT as isize);
            let moved = POINT { x: 83, y: 97 };
            layer.draw(book.idle(), moved, 112, 112, true, 100).unwrap();
            let mut rect = RECT::default();
            GetWindowRect(hwnd, &mut rect);
            assert_eq!(
                (rect.left, rect.top, rect.right, rect.bottom),
                (83, 97, 195, 209)
            );
            layer.hide();
            assert_eq!(IsWindowVisible(hwnd), 0);
            assert_ne!(
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT,
                0
            );
        }
    }
}
