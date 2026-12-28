//! GDI+ paints the settings surface in logical pixels with Segoe UI.
//! A reusable top-down BGRA back buffer avoids flicker. Only the landscape is
//! repainted for an animation frame.

use super::controls::{Rect, Ui, H, SIDEBAR, W};
use crate::sprites::Frame;
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Graphics::{Gdi::*, GdiPlus as gp},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{DestroyIcon, LoadImageW, HICON, IMAGE_ICON, LR_DEFAULTCOLOR},
    },
};

const PARGB: i32 = 11 | (32 << 8) | 0x000e0000;
const ARGB: i32 = 10 | (32 << 8) | 0x00260000;
pub const LEFT: usize = 0;
pub const CENTER: usize = 1;
pub const RIGHT: usize = 2;
pub const WRAP: usize = 3;

macro_rules! resource {
    ($name:ident, $native:ident, $dispose:ident) => {
        struct $name(*mut gp::$native);
        impl Drop for $name {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe {
                        gp::$dispose(self.0);
                    }
                }
            }
        }
    };
}

resource!(Graphics, GpGraphics, GdipDeleteGraphics);
resource!(Brush, GpBrush, GdipDeleteBrush);
resource!(Path, GpPath, GdipDeletePath);
resource!(Pen, GpPen, GdipDeletePen);
resource!(Font, GpFont, GdipDeleteFont);
resource!(Format, GpStringFormat, GdipDeleteStringFormat);
resource!(Image, GpImage, GdipDisposeImage);

impl Brush {
    fn new(color: u32) -> Self {
        let mut brush = null_mut();
        unsafe {
            gp::GdipCreateSolidFill(color, &mut brush);
        }
        Self(brush.cast())
    }
}

impl Pen {
    fn new(color: u32, width: f32, round: bool) -> Self {
        let mut p = null_mut();
        unsafe {
            gp::GdipCreatePen1(color, width, gp::UnitWorld, &mut p);
            if round {
                gp::GdipSetPenLineCap197819(p, gp::LineCapRound, gp::LineCapRound, gp::DashCapFlat);
                gp::GdipSetPenLineJoin(p, gp::LineJoinRound);
            }
        }
        Self(p)
    }
}

impl Path {
    fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Self {
        let d = (2. * radius).min(w).min(h);
        let mut path = null_mut();
        unsafe {
            gp::GdipCreatePath(gp::FillModeAlternate, &mut path);
            for (left, top, angle) in [
                (x, y, 180.),
                (x + w - d, y, 270.),
                (x + w - d, y + h - d, 0.),
                (x, y + h - d, 90.),
            ] {
                gp::GdipAddPathArc(path, left, top, d, d, angle, 90.);
            }
            gp::GdipClosePathFigure(path);
        }
        Self(path)
    }
}

impl Format {
    fn new(alignment: i32, flags: i32) -> Self {
        let mut format = null_mut();
        unsafe {
            // Generic formats are process-wide, read-only templates. Clone
            // before changing alignment or releasing an owned instance.
            let mut generic = null_mut();
            gp::GdipStringFormatGetGenericTypographic(&mut generic);
            gp::GdipCloneStringFormat(generic, &mut format);
            gp::GdipSetStringFormatLineAlign(format, gp::StringAlignmentCenter);
            gp::GdipSetStringFormatAlign(format, alignment);
            gp::GdipSetStringFormatFlags(format, flags);
            gp::GdipSetStringFormatTrimming(format, gp::StringTrimmingEllipsisCharacter);
        }
        Self(format)
    }
}

impl Font {
    fn new(size: f32, weight: u8) -> Self {
        let name = if weight == 3 {
            w!("Consolas")
        } else if weight == 1 {
            w!("Segoe UI Semibold")
        } else {
            w!("Segoe UI")
        };
        let style = if weight == 2 {
            gp::FontStyleBold
        } else {
            gp::FontStyleRegular
        };
        let mut family = null_mut();
        let mut font = null_mut();
        unsafe {
            if gp::GdipCreateFontFamilyFromName(name, null_mut(), &mut family) != gp::Ok {
                let mut generic = null_mut();
                gp::GdipGetGenericFontFamilySansSerif(&mut generic);
                gp::GdipCloneFontFamily(generic, &mut family);
            }
            gp::GdipCreateFont(family, size, style, gp::UnitPixel, &mut font);
            gp::GdipDeleteFontFamily(family);
        }
        Self(font)
    }
}

pub struct Painter {
    fonts: RefCell<HashMap<(u8, u8), Font>>,
    formats: [Format; 4],
    mark: Image,
    pub pixels: Vec<u8>,
    pub width: i32,
    pub height: i32,
}

impl Painter {
    pub fn new(fallback_icon: HICON) -> Result<Self, String> {
        crate::sprites::startup()?;
        let mut mark = null_mut();
        unsafe {
            // Prefer the 64 px icon over a resized tray image.
            let icon = LoadImageW(
                GetModuleHandleW(null()),
                1usize as _,
                IMAGE_ICON,
                64,
                64,
                LR_DEFAULTCOLOR,
            );
            if !icon.is_null() {
                gp::GdipCreateBitmapFromHICON(icon, &mut mark);
                DestroyIcon(icon);
            } else if !fallback_icon.is_null() {
                gp::GdipCreateBitmapFromHICON(fallback_icon, &mut mark);
            }
        }
        Ok(Self {
            fonts: RefCell::default(),
            formats: [
                Format::new(gp::StringAlignmentNear, gp::StringFormatFlagsNoWrap),
                Format::new(gp::StringAlignmentCenter, gp::StringFormatFlagsNoWrap),
                Format::new(gp::StringAlignmentFar, gp::StringFormatFlagsNoWrap),
                Format::new(gp::StringAlignmentNear, gp::StringFormatFlagsLineLimit),
            ],
            mark: Image(mark.cast()),
            width: 0,
            height: 0,
            pixels: Vec::new(),
        })
    }

    pub fn render(&mut self, ui: &Ui, scale: f32, scene_only: bool) -> bool {
        let (width, height) = dimensions(scale);
        let resize = (self.width, self.height) != (width, height);
        if resize {
            self.width = width;
            self.height = height;
            self.pixels.resize((width * height * 4) as usize, 0);
        }
        // Reused pixels must start transparent on a full repaint. At 125%
        // a 558-unit panel ends on a half pixel, so blending over the
        // previous frame would otherwise darken the final scanline.
        if resize || !scene_only || ui.drop_over {
            self.pixels.fill(0);
        }
        // The Vec's allocation stays fixed for the lifetime of this bitmap.
        // Delete the graphics context and then the bitmap before reading pixels.
        let mut dest = null_mut();
        let mut g = null_mut();
        unsafe {
            if gp::GdipCreateBitmapFromScan0(
                width,
                height,
                width * 4,
                ARGB,
                self.pixels.as_mut_ptr(),
                &mut dest,
            ) != gp::Ok
            {
                return false;
            }
            let bitmap = Image(dest.cast());
            if gp::GdipGetImageGraphicsContext(bitmap.0, &mut g) != gp::Ok {
                return false;
            }
            let ink = Ink {
                g: Graphics(g),
                assets: self,
            };
            gp::GdipScaleWorldTransform(g, scale, scale, gp::MatrixOrderPrepend);
            gp::GdipTranslateWorldTransform(g, SIDEBAR as f32, 0., gp::MatrixOrderPrepend);
            gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
            gp::GdipSetTextRenderingHint(g, gp::TextRenderingHintClearTypeGridFit);
            gp::GdipSetInterpolationMode(g, gp::InterpolationModeHighQualityBicubic);
            gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
            ui.paint(&ink, !resize && scene_only && !ui.drop_over);
        }
        true
    }

    pub fn present(&self, dc: HDC) {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.width,
                biHeight: -self.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // BeginPaint's clip region limits the blit to the dirty rectangle.
        unsafe {
            SetDIBitsToDevice(
                dc,
                0,
                0,
                self.width as u32,
                self.height as u32,
                0,
                0,
                0,
                self.height as u32,
                self.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
        }
    }
}

pub fn dimensions(scale: f32) -> (i32, i32) {
    (
        (scale * W as f32).round_ties_even() as i32,
        (scale * H as f32).round_ties_even() as i32,
    )
}

pub struct Ink<'a> {
    g: Graphics,
    assets: &'a Painter,
}

impl Ink<'_> {
    pub fn text(&self, s: &str, size: u8, weight: u8, color: u32, r: Rect, align: usize) {
        let mut fonts = self.assets.fonts.borrow_mut();
        let font = fonts
            .entry((size, weight))
            .or_insert_with(|| Font::new(size as f32, weight));
        let brush = Brush::new(color);
        let rect = gp::RectF {
            X: r.0 as f32,
            Y: r.1 as f32,
            Width: r.2 as f32,
            Height: r.3 as f32,
        };
        let utf16: Vec<_> = s.encode_utf16().collect();
        if !utf16.is_empty() {
            unsafe {
                gp::GdipDrawString(
                    self.g.0,
                    utf16.as_ptr(),
                    utf16.len() as i32,
                    font.0,
                    &rect,
                    self.assets.formats[align].0,
                    brush.0,
                );
            }
        }
    }

    pub fn fill(&self, color: u32, rect: Rect, radius: i32) {
        let Rect(x, y, w, h) = rect;
        self.fill_f(color, x as f32, y as f32, w as f32, h as f32, radius as f32);
    }

    pub fn fill_f(&self, color: u32, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        if w <= 0. || h <= 0. {
            return;
        }
        let brush = Brush::new(color);
        unsafe {
            if radius == 0. {
                gp::GdipFillRectangle(self.g.0, brush.0, x, y, w, h);
            } else {
                let path = Path::rounded(x, y, w, h, radius);
                gp::GdipFillPath(self.g.0, brush.0, path.0);
            }
        }
    }

    pub fn outline(&self, color: u32, weight: f32, rect: Rect, radius: i32) {
        let Rect(x, y, w, h) = rect;
        let path = Path::rounded(x as f32, y as f32, w as f32, h as f32, radius as f32);
        let pen = Pen::new(color, weight, false);
        unsafe {
            gp::GdipDrawPath(self.g.0, pen.0, path.0);
        }
    }

    pub fn dot(&self, c: u32, x: f32, y: f32, r: f32) {
        let b = Brush::new(c);
        unsafe {
            gp::GdipFillEllipse(self.g.0, b.0, x - r, y - r, r * 2., r * 2.);
        }
    }

    pub fn mark(&self) {
        if !self.assets.mark.0.is_null() {
            unsafe {
                gp::GdipSetInterpolationMode(self.g.0, gp::InterpolationModeNearestNeighbor);
                gp::GdipDrawImageRectI(self.g.0, self.assets.mark.0, -116, 17, 28, 28);
            }
        }
    }

    pub fn frame(&self, frame: &Frame, r: Rect, pixel_art: bool) {
        let (w, h) = (frame.width, frame.height);
        if !(1..=16384).contains(&w)
            || !(1..=16384).contains(&h)
            || (4 * w * h) as usize != frame.pixels.len()
        {
            return;
        }
        let mut image = null_mut();
        // Read-only source. GDI+ borrows this premultiplied frame until DisposeImage.
        unsafe {
            if gp::GdipCreateBitmapFromScan0(w, h, 4 * w, PARGB, frame.pixels.as_ptr(), &mut image)
                != gp::Ok
            {
                return;
            }
            let image = Image(image.cast());
            gp::GdipSetInterpolationMode(
                self.g.0,
                if pixel_art {
                    gp::InterpolationModeNearestNeighbor
                } else {
                    gp::InterpolationModeHighQualityBicubic
                },
            );
            gp::GdipDrawImageRectRectI(
                self.g.0,
                image.0,
                r.0,
                r.1,
                r.2,
                r.3,
                0,
                0,
                w,
                h,
                gp::UnitPixel,
                null(),
                0,
                null_mut(),
            );
        }
    }

    /// Composite the bubble at the pixel size it was rasterized for.
    pub fn frame_pixels(&self, frame: &Frame, x: i32, y: i32, scale: f32) {
        let mut image = null_mut();
        unsafe {
            if gp::GdipCreateBitmapFromScan0(
                frame.width,
                frame.height,
                4 * frame.width,
                PARGB,
                frame.pixels.as_ptr(),
                &mut image,
            ) != gp::Ok
            {
                return;
            }
            let image = Image(image.cast());
            let g = self.g.0;
            let mut state = 0;
            gp::GdipSaveGraphics(g, &mut state);
            gp::GdipResetWorldTransform(g);
            gp::GdipSetInterpolationMode(g, gp::InterpolationModeNearestNeighbor);
            gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
            gp::GdipDrawImageRectRectI(
                g,
                image.0,
                ((x + SIDEBAR) as f32 * scale).round() as i32,
                (y as f32 * scale).round() as i32,
                frame.width,
                frame.height,
                0,
                0,
                frame.width,
                frame.height,
                gp::UnitPixel,
                null(),
                0,
                null_mut(),
            );
            gp::GdipRestoreGraphics(g, state);
        }
    }

    pub fn icon(&self, name: &str, x: f32, y: f32, c: u32, k: f32) {
        let g = self.g.0;
        let mut state = 0;
        unsafe {
            gp::GdipSaveGraphics(g, &mut state);
            gp::GdipTranslateWorldTransform(g, x, y, gp::MatrixOrderPrepend);
            gp::GdipScaleWorldTransform(g, k, k, gp::MatrixOrderPrepend);
        }
        let stroke = |weight, points: &[(f32, f32)]| {
            let mut p = [gp::PointF::default(); 8];
            for (target, &(x, y)) in p.iter_mut().zip(points) {
                *target = gp::PointF { X: x, Y: y };
            }
            let pen = Pen::new(c, weight, true);
            unsafe {
                gp::GdipDrawLines(g, pen.0, p.as_ptr(), points.len().min(p.len()) as i32);
            }
        };
        let curve = |[x1, y1, x2, y2, x3, y3, x4, y4]: [f32; 8]| {
            let pen = Pen::new(c, 1.7, true);
            unsafe {
                gp::GdipDrawBezier(g, pen.0, x1, y1, x2, y2, x3, y3, x4, y4);
            }
        };
        match name {
            "close" => {
                stroke(1.7, &[(-5., -5.), (5., 5.)]);
                stroke(1.7, &[(5., -5.), (-5., 5.)]);
            }
            "min" => stroke(1.7, &[(-5., 0.), (5., 0.)]),
            "plus" => {
                stroke(1.9, &[(-5.5, 0.), (5.5, 0.)]);
                stroke(1.9, &[(0., -5.5), (0., 5.5)]);
            }
            "right" => stroke(1.8, &[(-2., -4.), (2., 0.), (-2., 4.)]),
            "up" => stroke(1.6, &[(-4., 2.), (0., -2.), (4., 2.)]),
            "down" => stroke(1.6, &[(-4., -2.), (0., 2.), (4., -2.)]),
            "check" => stroke(2., &[(-5., 0.), (-1.5, 3.5), (5., -4.)]),
            "external" => {
                stroke(1.7, &[(-4.5, 4.5), (4.5, -4.5)]);
                stroke(1.7, &[(-3., -4.5), (4.5, -4.5), (4.5, 3.)]);
            }
            "eye" | "hidden" => {
                curve([-9., 0., -4.5, -8., 4.5, -8., 9., 0.]);
                curve([-9., 0., -4.5, 8., 4.5, 8., 9., 0.]);
                self.dot(c, 0., 0., 2.7);
                if name == "hidden" {
                    stroke(1.9, &[(-7., -7.), (7., 7.)]);
                }
            }
            "paw" => {
                for sign in [-1., 1.] {
                    self.dot(c, sign * 6.3, -2.1, 2.25);
                    self.dot(c, sign * 2.6, -5.9, 2.25);
                }
                self.dot(c, 0., 2.4, 3.55);
                self.dot(c, -2.5, 4.2, 3.1);
                self.dot(c, 2.5, 4.2, 3.1);
            }
            "agents" => {
                self.outline(c, 1.6, Rect(-7, -4, 14, 11), 3);
                self.dot(c, -3., 1.5, 1.25);
                self.dot(c, 3., 1.5, 1.25);
                stroke(1.6, &[(0., -5.), (0., -7.)]);
                self.dot(c, 0., -8., 1.45);
                stroke(1.6, &[(-9., 0.), (-9., 3.)]);
                stroke(1.6, &[(9., 0.), (9., 3.)]);
            }
            "desktop" => {
                self.outline(c, 1.7, Rect(-8, -7, 16, 11), 2);
                stroke(1.7, &[(0., 4.), (0., 7.)]);
                stroke(1.7, &[(-4., 7.), (4., 7.)]);
            }
            "refresh" => {
                // Clockwise arc ending at -45 degrees. The head follows the
                // tangent down and right, leaving the gap below the tip.
                let pen = Pen::new(c, 1.7, true);
                unsafe {
                    gp::GdipDrawArc(g, pen.0, -6.35, -6.35, 12.7, 12.7, 15., 300.);
                    gp::GdipDrawLine(g, pen.0, 4.49, -4.49, 6.5, -2.5);
                }
                stroke(1.7, &[(1.75, -2.5), (6.5, -2.5), (6.5, -7.25)]);
            }
            "terminal" => {
                stroke(1.9, &[(-6., -4.), (-2., 0.), (-6., 4.)]);
                stroke(1.9, &[(0., 4.), (6., 4.)]);
            }
            "sun" => {
                for i in 0..11 {
                    let (sin, cos) = (i as f64 * std::f64::consts::TAU / 11.).sin_cos();
                    let (x, y) = (cos as f32, sin as f32);
                    stroke(2.1, &[(x * 2., y * 2.), (x * 8., y * 8.)]);
                }
            }
            "mountain" => {
                curve([-8., 4., -2., 4., -3., -6., 0., -6.]);
                curve([0., -6., 3., -6., 2., 4., 8., 4.]);
            }
            "more" => {
                for i in [-5., 0., 5.] {
                    self.dot(c, i, 0., 1.6);
                }
            }
            "copy" => {
                self.outline(c, 1.6, Rect(-3, -3, 10, 11), 2);
                stroke(
                    1.6,
                    &[
                        (-6.5, 3.),
                        (-7., 2.),
                        (-7., -6.),
                        (-6., -7.),
                        (2., -7.),
                        (3., -6.),
                    ],
                );
            }
            _ => {}
        }
        unsafe {
            gp::GdipRestoreGraphics(g, state);
        }
    }
}

// Both overlay styles use premultiplied surfaces independent of Settings.
fn surface<T>(w: i32, h: i32, draw: impl FnOnce(*mut gp::GpGraphics) -> T) -> Option<(T, Vec<u8>)> {
    let mut pixels = vec![0; (w * h * 4) as usize];
    let mut bitmap = null_mut();
    let mut ptr = null_mut();
    let result = unsafe {
        if gp::GdipCreateBitmapFromScan0(w, h, w * 4, PARGB, pixels.as_mut_ptr(), &mut bitmap)
            != gp::Ok
        {
            return None;
        }
        let bitmap = Image(bitmap.cast());
        if gp::GdipGetImageGraphicsContext(bitmap.0, &mut ptr) != gp::Ok {
            return None;
        }
        let graphics = Graphics(ptr);
        draw(graphics.0)
    };
    Some((result, pixels))
}

#[cfg(test)]
pub fn caption(label: &str, detail: &str, state: &str, scale: f32) -> Option<Frame> {
    caption_with_contrast(label, detail, state, scale, None)
}

pub fn caption_with_contrast(
    label: &str,
    detail: &str,
    state: &str,
    scale: f32,
    contrast: Option<crate::accessibility::ContrastColors>,
) -> Option<Frame> {
    if !scale.is_finite() || !(0.5..=8.).contains(&scale) {
        return None;
    }
    crate::sprites::startup().ok()?;
    let label: Vec<_> = label.encode_utf16().collect();
    let detail: Vec<_> = detail.encode_utf16().collect();
    let detailed = !detail.is_empty();
    let font = Font::new(12.5 * scale, 1);
    let small = Font::new(12. * scale, 0);
    let inset = (13. * scale).ceil() as i32;
    let height = ((if detailed { 51. } else { 31. }) * scale).ceil() as i32;
    let (length, _) = surface(2, 2, |g| {
        let measure = |text: &[u16], font: &Font| {
            if text.is_empty() {
                return 0.;
            }
            let mut bounds = gp::RectF::default();
            unsafe {
                gp::GdipMeasureString(
                    g,
                    text.as_ptr(),
                    text.len() as i32,
                    font.0,
                    &gp::RectF::default(),
                    null(),
                    &mut bounds,
                    null_mut(),
                    null_mut(),
                );
            }
            bounds.Width
        };
        measure(&label, &font).max(measure(&detail, &small))
    })?;
    let width = (length.ceil() as i32 + 4 * inset).min((275. * scale) as i32);
    let (_, pixels) = surface(width, height, |g| unsafe {
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
        gp::GdipSetTextRenderingHint(g, gp::TextRenderingHintAntiAliasGridFit);
        let path = Path::rounded(1., 1., (width - 2) as f32, (height - 2) as f32, 14. * scale);
        let bg = Brush::new(contrast.map_or(0xf41e2d2d, |c| c.background));
        let border = Pen::new(
            contrast.map_or(0x66ffffff, |c| c.text),
            scale.max(1.),
            false,
        );
        gp::GdipFillPath(g, bg.0, path.0);
        gp::GdipDrawPath(g, border.0, path.0);
        let cy = (if detailed { 16.5 } else { 15.5 }) * scale;
        let dot = Brush::new(contrast.map_or_else(|| super::theme::accent(state), |c| c.text));
        gp::GdipFillEllipse(
            g,
            dot.0,
            inset as f32,
            cy - 3.5 * scale,
            7. * scale,
            7. * scale,
        );
        let mut sf = null_mut();
        let mut generic = null_mut();
        gp::GdipStringFormatGetGenericDefault(&mut generic);
        gp::GdipCloneStringFormat(generic, &mut sf);
        let format = Format(sf);
        gp::GdipSetStringFormatLineAlign(format.0, gp::StringAlignmentCenter);
        gp::GdipSetStringFormatFlags(format.0, gp::StringFormatFlagsNoWrap);
        gp::GdipSetStringFormatTrimming(format.0, gp::StringTrimmingEllipsisCharacter);
        let line = |text: &[u16], font: &Font, color: u32, y: f32, h: f32| {
            if text.is_empty() {
                return;
            }
            let rect = gp::RectF {
                X: (inset * 2) as f32,
                Y: y,
                Width: (width - inset * 3) as f32,
                Height: h,
            };
            let brush = Brush::new(color);
            gp::GdipDrawString(
                g,
                text.as_ptr(),
                text.len() as i32,
                font.0,
                &rect,
                format.0,
                brush.0,
            );
        };
        line(
            &label,
            &font,
            contrast.map_or(0xffffffff, |c| c.text),
            cy - 11. * scale,
            22. * scale,
        );
        line(
            &detail,
            &small,
            contrast.map_or(0xffdaebe6, |c| c.text),
            25. * scale,
            18. * scale,
        );
    })?;
    Some(Frame::new(width, height, pixels))
}

/// Place the pointer after measuring the text, including when the monitor
/// clamps the balloon horizontally or forces it below the pet.
#[cfg(test)]
pub fn bubble(
    active: &crate::activity::Activity,
    scale: f32,
    dark: bool,
    pointer: impl FnOnce(i32, i32) -> (i32, bool),
) -> Option<Frame> {
    bubble_with_sprite_color(active.caption(false), None, scale, dark, None, pointer)
}

pub fn bubble_with_sprite_color(
    active: crate::activity::Caption<'_>,
    sprite_color: Option<u32>,
    scale: f32,
    dark: bool,
    contrast: Option<crate::accessibility::ContrastColors>,
    pointer: impl FnOnce(i32, i32) -> (i32, bool),
) -> Option<Frame> {
    render_bubble(active, sprite_color, scale, dark, contrast, pointer, false)
}

pub(super) fn bubble_palette(
    state: &str,
    sprite_color: Option<u32>,
    dark: bool,
    contrast: Option<crate::accessibility::ContrastColors>,
) -> crate::sprite_color::BubblePalette {
    use super::theme::{accent, Palette};
    let colors = Palette::new(dark);
    let state_accent = if dark {
        accent(state)
    } else {
        match state {
            "needs_approval" | "interrupted" => 0xffb56a10,
            "error" => colors.red,
            "done" => colors.green,
            "editing" | "running" => 0xff7555bb,
            _ => 0xff237993,
        }
    };
    let fallback = contrast.map_or_else(
        || crate::sprite_color::BubblePalette {
            background: colors.card,
            border: crate::sprite_color::ensure_contrast(colors.border, colors.card, 3.),
            accent: crate::sprite_color::ensure_contrast(state_accent, colors.card, 3.),
            text: colors.text,
            muted: colors.muted,
        },
        |c| crate::sprite_color::contrast_palette(c.background, c.text, c.selection),
    );
    crate::sprite_color::derive_palette(sprite_color, dark, contrast.is_some(), fallback)
}

pub(super) fn render_bubble(
    active: crate::activity::Caption<'_>,
    sprite_color: Option<u32>,
    scale: f32,
    dark: bool,
    contrast: Option<crate::accessibility::ContrastColors>,
    pointer: impl FnOnce(i32, i32) -> (i32, bool),
    preview: bool,
) -> Option<Frame> {
    if !scale.is_finite() || !(0.5..=8.).contains(&scale) {
        return None;
    }
    crate::sprites::startup().ok()?;
    let idle = active.state == "idle";
    let heading = active.heading.as_deref().unwrap_or_default();
    let single_row = heading.is_empty();
    let title: Vec<_> = heading.encode_utf16().collect();
    let body: Vec<_> = active.body.encode_utf16().collect();
    let px = |logical: f32| (logical * scale).round();
    let small = Font::new(px(12.), 1);
    let font = Font::new(px(if idle { 13. } else { 14. }), 0);
    let single = Format::new(gp::StringAlignmentNear, gp::StringFormatFlagsNoWrap);
    let wrap = Format::new(gp::StringAlignmentNear, gp::StringFormatFlagsLineLimit);
    let body_format = if active.detail.is_empty() {
        &single
    } else {
        &wrap
    };
    let pad = (14. * scale).floor();
    let title_h = if single_row { 0. } else { px(16.) };
    let gap = if single_row { 0. } else { px(2.) };
    let top_pad = px(if preview {
        6.
    } else if idle {
        7.
    } else {
        9.
    });
    let bottom_pad = top_pad;
    let tail = px(9.);
    let ((content, text_h), _) = surface(2, 2, |g| {
        let measure = |text: &[u16], font: &Font, format: &Format, width: f32| {
            let mut rect = gp::RectF::default();
            let layout = gp::RectF {
                Width: width,
                Height: 500. * scale,
                ..Default::default()
            };
            if !text.is_empty() {
                unsafe {
                    gp::GdipMeasureString(
                        g,
                        text.as_ptr(),
                        text.len() as i32,
                        font.0,
                        &layout,
                        format.0,
                        &mut rect,
                        null_mut(),
                        null_mut(),
                    );
                }
            }
            rect
        };
        let title_w = measure(&title, &small, &single, 0.).Width + px(13.);
        let body_w =
            measure(&body, &font, &single, 0.).Width + if single_row { px(13.) } else { 0. };
        let content = (title_w.max(body_w) + px(3.))
            .ceil()
            .clamp(px(if idle { 58. } else { 90. }), (244. * scale).floor());
        let lines = measure(&body, &font, body_format, content);
        // The compact Settings scene leaves room for two lines alongside
        // the agent name. Desktop bubbles can use the full three lines.
        let max_height = px(if preview { 40. } else { 61. });
        (content, lines.Height.ceil().clamp(px(19.), max_height))
    })?;
    let width = (content + 2. * pad).ceil() as i32;
    let height = (top_pad + title_h + gap + text_h + bottom_pad + tail + 2. * px(1.)) as i32;
    let (tip, below) = pointer(width, height);
    let tip = (tip as f32).clamp(22. * scale, width as f32 - 22. * scale);
    let colors = bubble_palette(active.state, sprite_color, dark, contrast);
    let (_, pixels) = surface(width, height, |g| unsafe {
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
        gp::GdipSetTextRenderingHint(g, gp::TextRenderingHintAntiAliasGridFit);
        let radius = 13. * scale;
        let left = px(1.);
        let right = width as f32 - left;
        let top = left + if below { tail } else { 0. };
        let bottom = height as f32 - left - if below { 0. } else { tail };
        let mut path = null_mut();
        gp::GdipCreatePath(gp::FillModeAlternate, &mut path);
        let path = Path(path);
        let corner = |x, y, angle| {
            gp::GdipAddPathArc(path.0, x, y, 2. * radius, 2. * radius, angle, 90.);
        };
        let pointer = |y: f32, delta: f32| {
            gp::GdipAddPathLine(path.0, tip + delta, y, tip, y + delta);
            gp::GdipAddPathLine(path.0, tip, y + delta, tip - delta, y);
        };
        corner(left, top, 180.);
        if below {
            pointer(top, -tail);
        }
        corner(right - 2. * radius, top, 270.);
        corner(right - 2. * radius, bottom - 2. * radius, 0.);
        if !below {
            pointer(bottom, tail);
        }
        corner(left, bottom - 2. * radius, 90.);
        gp::GdipClosePathFigure(path.0);
        gp::GdipFillPath(g, Brush::new(colors.background).0, path.0);
        gp::GdipDrawPath(g, Pen::new(colors.border, scale, true).0, path.0);
        let dot = px(if idle { 5. } else { 6. });
        let line_top = top + top_pad;
        gp::GdipFillEllipse(
            g,
            Brush::new(if idle { colors.muted } else { colors.accent }).0,
            pad,
            (line_top + (if single_row { text_h } else { title_h }) * 0.5 - dot * 0.5).round(),
            dot,
            dot,
        );
        let indent = px(13.);
        let header = gp::RectF {
            X: pad + indent,
            Y: line_top,
            Width: content - indent,
            Height: title_h,
        };
        let body_indent = if single_row { indent } else { 0. };
        let text = gp::RectF {
            X: pad + body_indent,
            Y: line_top + title_h + gap,
            Width: content - body_indent,
            Height: text_h,
        };
        if !single_row {
            gp::GdipDrawString(
                g,
                title.as_ptr(),
                title.len() as i32,
                small.0,
                &header,
                single.0,
                Brush::new(colors.muted).0,
            );
        }
        gp::GdipDrawString(
            g,
            body.as_ptr(),
            body.len() as i32,
            font.0,
            &text,
            body_format.0,
            Brush::new(if idle { colors.muted } else { colors.text }).0,
        );
    })?;
    Some(Frame::new(width, height, pixels))
}
