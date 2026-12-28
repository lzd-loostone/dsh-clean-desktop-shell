use crate::ui::Rect;
use std::{
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::Graphics::GdiPlus::*;

// GDI+ PixelFormat32bppPARGB (32-bit alpha, premultiplied).
const PARGB: i32 = 0x000e200b;

pub struct Canvas {
    pub width: i32,
    pub height: i32,
    pixels: Vec<u8>,
    bitmap: *mut GpBitmap,
    graphics: *mut GpGraphics,
    fonts: std::collections::HashMap<(i32, bool), *mut GpFont>,
    token: usize,
}

fn rectf(r: Rect) -> RectF {
    RectF {
        X: r.x as f32,
        Y: r.y as f32,
        Width: r.w as f32,
        Height: r.h as f32,
    }
}

impl Canvas {
    pub fn new(width: i32, height: i32, scale: f64) -> Result<Self, String> {
        if width <= 0 || height <= 0 || !scale.is_finite() || scale <= 0.0 {
            return Err("无效的画布尺寸或缩放比例".into());
        }
        let w = (width as f64 * scale).round();
        let h = (height as f64 * scale).round();
        if w < 1.0 || h < 1.0 || w > (i32::MAX / 4) as f64 || h > i32::MAX as f64 {
            return Err("画布尺寸超出范围".into());
        }
        let (w, h) = (w as i32, h as i32);
        let len = (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or("画布过大")?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(len)
            .map_err(|_| "画布内存分配失败")?;
        pixels.resize(len, 0);
        unsafe {
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            let mut token = 0;
            let status = GdiplusStartup(&mut token, &input, null_mut());
            if status != 0 {
                return Err(format!("GDI+ 初始化失败: {status}"));
            }
            let mut bitmap = null_mut();
            let status =
                GdipCreateBitmapFromScan0(w, h, w * 4, PARGB, pixels.as_mut_ptr(), &mut bitmap);
            if status != 0 {
                GdiplusShutdown(token);
                return Err(format!("创建位图失败: {status}"));
            }
            let mut graphics = null_mut();
            let status = GdipGetImageGraphicsContext(bitmap.cast(), &mut graphics);
            if status != 0 {
                GdipDisposeImage(bitmap.cast());
                GdiplusShutdown(token);
                return Err(format!("创建绘图上下文失败: {status}"));
            }
            GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(graphics, TextRenderingHintAntiAliasGridFit);
            GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
            GdipSetPageUnit(graphics, UnitPixel);
            GdipScaleWorldTransform(graphics, scale as f32, scale as f32, MatrixOrderAppend);
            Result::Ok(Self {
                width,
                height,
                pixels,
                bitmap,
                graphics,
                fonts: Default::default(),
                token,
            })
        }
    }
    pub fn clear(&mut self) {
        unsafe {
            GdipGraphicsClear(self.graphics, 0);
        }
    }
    pub fn pixels(&mut self) -> &[u8] {
        unsafe {
            GdipFlush(self.graphics, FlushIntentionSync);
        }
        &self.pixels
    }
    unsafe fn path(&self, r: Rect, radius: i32) -> *mut GpPath {
        let mut path = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) != 0 {
            return null_mut();
        }
        let (x, y, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
        let radius = (radius.max(0) as f32).min(w / 2.0).min(h / 2.0);
        if radius <= 0.0 {
            GdipAddPathRectangle(path, x, y, w, h);
        } else {
            let d = radius * 2.0;
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
        }
        path
    }
    pub fn round(&mut self, r: Rect, radius: i32, color: u32) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        unsafe {
            let p = self.path(r, radius);
            if p.is_null() {
                return;
            }
            let mut b = null_mut();
            if GdipCreateSolidFill(color, &mut b) == 0 {
                GdipFillPath(self.graphics, b.cast(), p);
                GdipDeleteBrush(b.cast());
            }
            GdipDeletePath(p);
        }
    }
    pub fn stroke(&mut self, r: Rect, radius: i32, width: f32, color: u32) {
        if r.w <= 0 || r.h <= 0 || width <= 0.0 {
            return;
        }
        unsafe {
            let p = self.path(r, radius);
            if p.is_null() {
                return;
            }
            let mut pen = null_mut();
            if GdipCreatePen1(color, width, UnitPixel, &mut pen) == 0 {
                GdipDrawPath(self.graphics, pen, p);
                GdipDeletePen(pen);
            }
            GdipDeletePath(p);
        }
    }
    pub fn gradient(&mut self, r: Rect, radius: i32, from: u32, to: u32) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        unsafe {
            let p = self.path(r, radius);
            if p.is_null() {
                return;
            }
            let mut b = null_mut();
            let rect = rectf(r);
            if GdipCreateLineBrushFromRect(
                &rect,
                from,
                to,
                LinearGradientModeVertical,
                WrapModeTileFlipXY,
                &mut b,
            ) == 0
            {
                GdipFillPath(self.graphics, b.cast(), p);
                GdipDeleteBrush(b.cast());
            }
            GdipDeletePath(p);
        }
    }
    pub fn arc(&mut self, r: Rect, start: f32, sweep: f32, width: f32, color: u32) {
        if r.w <= 0 || r.h <= 0 || width <= 0.0 {
            return;
        }
        unsafe {
            let mut pen = null_mut();
            if GdipCreatePen1(color, width, UnitPixel, &mut pen) == 0 {
                GdipDrawArc(
                    self.graphics,
                    pen,
                    r.x as f32,
                    r.y as f32,
                    r.w as f32,
                    r.h as f32,
                    start,
                    sweep,
                );
                GdipDeletePen(pen);
            }
        }
    }
    pub fn text(&mut self, r: Rect, text: &str, size: i32, bold: bool, color: u32, center: bool) {
        if r.w <= 0 || r.h <= 0 || size <= 0 || text.is_empty() {
            return;
        }
        unsafe {
            let font = if let Some(&font) = self.fonts.get(&(size, bold)) {
                font
            } else {
                let mut family = null_mut();
                if GdipCreateFontFamilyFromName(
                    windows_sys::core::w!("Microsoft YaHei UI"),
                    null_mut(),
                    &mut family,
                ) != 0
                    && GdipGetGenericFontFamilySansSerif(&mut family) != 0
                {
                    return;
                }
                let mut font = null_mut();
                if GdipCreateFont(
                    family,
                    size as f32,
                    if bold {
                        FontStyleBold
                    } else {
                        FontStyleRegular
                    },
                    UnitPixel,
                    &mut font,
                ) != 0
                {
                    GdipDeleteFontFamily(family);
                    return;
                }
                GdipDeleteFontFamily(family);
                self.fonts.insert((size, bold), font);
                font
            };
            let mut fmt = null_mut();
            let mut brush = null_mut();
            if GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut fmt) == 0 {
                GdipSetStringFormatAlign(
                    fmt,
                    if center {
                        StringAlignmentCenter
                    } else {
                        StringAlignmentNear
                    },
                );
                GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
                GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
                if GdipCreateSolidFill(color, &mut brush) == 0 {
                    let chars: Vec<u16> = text.encode_utf16().collect();
                    let bounds = rectf(r);
                    GdipDrawString(
                        self.graphics,
                        chars.as_ptr(),
                        chars.len() as i32,
                        font,
                        &bounds,
                        fmt,
                        brush.cast(),
                    );
                    GdipDeleteBrush(brush.cast());
                }
                GdipDeleteStringFormat(fmt);
            }
        }
    }
    pub fn clip(&mut self, r: Rect) {
        unsafe {
            GdipSetClipRect(
                self.graphics,
                r.x as f32,
                r.y as f32,
                r.w.max(0) as f32,
                r.h.max(0) as f32,
                CombineModeReplace,
            );
        }
    }
    pub fn reset_clip(&mut self) {
        unsafe {
            GdipResetClip(self.graphics);
        }
    }
    pub fn whale(&mut self, r: Rect, invert: bool) {
        self.draw_whale(r, invert, false);
    }
    pub fn whale_faded(&mut self, r: Rect, invert: bool) {
        self.draw_whale(r, invert, true);
    }
    fn draw_whale(&mut self, r: Rect, invert: bool, faded: bool) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let Some(icon) = icon() else {
            return;
        };
        // GDI+ may access scan0 until image disposal; each draw owns its storage.
        let source = match (invert, faded) {
            (false, false) => &icon.dark,
            (true, false) => &icon.light,
            (false, true) => &icon.dark_faded,
            (true, true) => &icon.light_faded,
        };
        let mut pixels = source.clone();
        unsafe {
            let mut image = null_mut();
            if GdipCreateBitmapFromScan0(
                icon.width,
                icon.height,
                icon.width * 4,
                PARGB,
                pixels.as_mut_ptr(),
                &mut image,
            ) == 0
            {
                GdipDrawImageRectRect(
                    self.graphics,
                    image.cast(),
                    r.x as f32,
                    r.y as f32,
                    r.w as f32,
                    r.h as f32,
                    0.0,
                    0.0,
                    icon.width as f32,
                    icon.height as f32,
                    UnitPixel,
                    null(),
                    0,
                    null_mut(),
                );
                GdipFlush(self.graphics, FlushIntentionSync);
                GdipDisposeImage(image.cast());
            }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for font in self.fonts.values() {
                GdipDeleteFont(*font);
            }
            GdipDeleteGraphics(self.graphics);
            GdipDisposeImage(self.bitmap.cast());
            GdiplusShutdown(self.token);
        }
    }
}

struct Icon {
    width: i32,
    height: i32,
    dark: Vec<u8>,
    light: Vec<u8>,
    dark_faded: Vec<u8>,
    light_faded: Vec<u8>,
}
fn icon() -> Option<&'static Icon> {
    static ICON: OnceLock<Option<Icon>> = OnceLock::new();
    ICON.get_or_init(|| {
        let image = image::load_from_memory(include_bytes!("../../build/icon.png"))
            .ok()?
            .thumbnail(144, 144)
            .to_rgba8();
        let (width, height) = image.dimensions();
        let mut dark = Vec::with_capacity(width as usize * height as usize * 4);
        let mut light = Vec::with_capacity(dark.capacity());
        for p in image.pixels() {
            let a = p[3] as u16;
            for (dst, inverse) in [(&mut dark, false), (&mut light, true)] {
                for channel in [p[2], p[1], p[0]] {
                    let v = if inverse { 255 - channel } else { channel };
                    dst.push(((v as u16 * a + 127) / 255) as u8);
                }
                dst.push(p[3]);
            }
        }
        // CSS opacity .45 scales all premultiplied channels, not just alpha.
        let fade = |pixels: &[u8]| {
            pixels
                .iter()
                .map(|&v| ((v as u16 * 45 + 50) / 100) as u8)
                .collect()
        };
        let dark_faded = fade(&dark);
        let light_faded = fade(&light);
        Some(Icon {
            width: width as i32,
            height: height as i32,
            dark,
            light,
            dark_faded,
            light_faded,
        })
    })
    .as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_whale_has_45_percent_opacity() {
        let mut normal = Canvas::new(64, 64, 1.0).unwrap();
        let mut faded = Canvas::new(64, 64, 1.0).unwrap();
        let r = crate::ui::Rect::new(0, 0, 64, 64);
        normal.whale(r, false);
        faded.whale_faded(r, false);
        let a = normal
            .pixels()
            .chunks_exact(4)
            .map(|p| p[3] as u64)
            .sum::<u64>();
        let b = faded
            .pixels()
            .chunks_exact(4)
            .map(|p| p[3] as u64)
            .sum::<u64>();
        assert!(a > 0);
        assert!((b as f64 / a as f64 - 0.45).abs() < 0.02);
    }
    #[test]
    fn canvas_dimensions_scale_and_start_transparent() {
        let mut c = Canvas::new(10, 8, 1.5).unwrap();
        assert_eq!(c.pixels().len(), 15 * 12 * 4);
        assert!(c.pixels().iter().all(|&b| b == 0));
    }
    #[test]
    fn fill_is_premultiplied_bgra() {
        let mut c = Canvas::new(8, 8, 1.0).unwrap();
        c.round(crate::ui::Rect::new(0, 0, 8, 8), 0, 0x80804020);
        let p = &c.pixels()[(4 * 8 + 4) * 4..][..4];
        assert_eq!(p[3], 128);
        assert!(p[0] <= 17 && p[1] <= 33 && p[2] <= 65);
    }
    #[test]
    fn invalid_canvas_dimensions_fail() {
        assert!(Canvas::new(0, 5, 1.0).is_err());
        assert!(Canvas::new(5, 5, f64::NAN).is_err());
    }
}
