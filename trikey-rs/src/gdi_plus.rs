//! Minimal zero-dependency GDI+ flat C API wrapper for anti-aliased rendering.

use std::ffi::c_void;
use windows_sys::Win32::Graphics::Gdi::HDC;

#[repr(C)]
struct GdiplusStartupInput {
    gdiplus_version: u32,
    debug_event_callback: *const c_void,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
struct RectF {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    fn GdipCreateFromHDC(hdc: HDC, graphics: *mut *mut c_void) -> i32;
    fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
    fn GdipSetSmoothingMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipSetTextRenderingHint(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut *mut c_void) -> i32;
    fn GdipDeleteBrush(brush: *mut c_void) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut *mut c_void) -> i32;
    fn GdipDeletePen(pen: *mut c_void) -> i32;
    fn GdipCreatePath(fill_mode: i32, path: *mut *mut c_void) -> i32;
    fn GdipDeletePath(path: *mut c_void) -> i32;
    fn GdipAddPathArc(
        path: *mut c_void,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        start_angle: f32,
        sweep_angle: f32,
    ) -> i32;
    fn GdipClosePathFigure(path: *mut c_void) -> i32;
    fn GdipFillPath(graphics: *mut c_void, brush: *mut c_void, path: *mut c_void) -> i32;
    fn GdipDrawPath(graphics: *mut c_void, pen: *mut c_void, path: *mut c_void) -> i32;
    fn GdipFillEllipse(graphics: *mut c_void, brush: *mut c_void, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawLine(graphics: *mut c_void, pen: *mut c_void, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipCreateFontFamilyFromName(name: *const u16, collection: *const c_void, family: *mut *mut c_void) -> i32;
    fn GdipDeleteFontFamily(family: *mut c_void) -> i32;
    fn GdipCreateFont(family: *const c_void, em_size: f32, style: i32, unit: i32, font: *mut *mut c_void) -> i32;
    fn GdipDeleteFont(font: *mut c_void) -> i32;
    fn GdipCreateStringFormat(attrs: i32, lang: u16, format: *mut *mut c_void) -> i32;
    fn GdipDeleteStringFormat(format: *mut c_void) -> i32;
    fn GdipSetStringFormatAlign(format: *mut c_void, align: i32) -> i32;
    fn GdipSetStringFormatLineAlign(format: *mut c_void, align: i32) -> i32;
    fn GdipDrawString(
        graphics: *mut c_void,
        string: *const u16,
        length: i32,
        font: *const c_void,
        layout_rect: *const RectF,
        string_format: *const c_void,
        brush: *const c_void,
    ) -> i32;
}

pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

pub fn init_gdiplus() -> usize {
    let mut token = 0usize;
    let input = GdiplusStartupInput {
        gdiplus_version: 1,
        debug_event_callback: std::ptr::null(),
        suppress_background_thread: 0,
        suppress_external_codecs: 0,
    };
    unsafe {
        GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    }
    token
}

pub struct GpCanvas {
    g: *mut c_void,
}

impl GpCanvas {
    pub fn from_hdc(hdc: HDC) -> Option<Self> {
        let mut g = std::ptr::null_mut();
        unsafe {
            if GdipCreateFromHDC(hdc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, 4); // SmoothingModeAntiAlias
                Some(Self { g })
            } else {
                None
            }
        }
    }

    pub fn fill_round_rect(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: u32) {
        unsafe {
            let path = Self::make_round_path(x, y, w, h, radius);
            let mut brush = std::ptr::null_mut();
            if GdipCreateSolidFill(color, &mut brush) == 0 {
                GdipFillPath(self.g, brush, path);
                GdipDeleteBrush(brush);
            }
            GdipDeletePath(path);
        }
    }

    pub fn stroke_round_rect(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: u32, width: f32) {
        unsafe {
            let path = Self::make_round_path(x, y, w, h, radius);
            let mut pen = std::ptr::null_mut();
            if GdipCreatePen1(color, width, 2, &mut pen) == 0 {
                GdipDrawPath(self.g, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
    }

    pub fn fill_circle(&self, x: f32, y: f32, d: f32, color: u32) {
        unsafe {
            let mut brush = std::ptr::null_mut();
            if GdipCreateSolidFill(color, &mut brush) == 0 {
                GdipFillEllipse(self.g, brush, x, y, d, d);
                GdipDeleteBrush(brush);
            }
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, color: u32, width: f32) {
        unsafe {
            let mut pen = std::ptr::null_mut();
            if GdipCreatePen1(color, width, 2, &mut pen) == 0 {
                GdipDrawLine(self.g, pen, x1, y1, x2, y2);
                GdipDeletePen(pen);
            }
        }
    }

    pub fn draw_centered_text(&self, text: &str, font_name: &str, size_px: f32, w: f32, h: f32, color: u32) {
        unsafe {
            GdipSetTextRenderingHint(self.g, 4); // TextRenderingHintAntiAlias
            let fname_w: Vec<u16> = font_name.encode_utf16().chain(std::iter::once(0)).collect();
            let text_w: Vec<u16> = text.encode_utf16().collect();
            let mut family = std::ptr::null_mut();
            if GdipCreateFontFamilyFromName(fname_w.as_ptr(), std::ptr::null(), &mut family) != 0 || family.is_null() {
                return;
            }
            let mut font = std::ptr::null_mut();
            let mut fmt = std::ptr::null_mut();
            let mut brush = std::ptr::null_mut();
            if GdipCreateFont(family, size_px, 1, 2, &mut font) == 0 // style=1 (Bold), unit=2 (Pixel)
                && GdipCreateStringFormat(0, 0, &mut fmt) == 0
                && GdipCreateSolidFill(color, &mut brush) == 0
            {
                GdipSetStringFormatAlign(fmt, 1); // Center
                GdipSetStringFormatLineAlign(fmt, 1); // Middle
                let rect = RectF { x: 0.0, y: 1.0, width: w, height: h };
                GdipDrawString(self.g, text_w.as_ptr(), text_w.len() as i32, font, &rect, fmt, brush);
            }
            if !brush.is_null() { GdipDeleteBrush(brush); }
            if !fmt.is_null() { GdipDeleteStringFormat(fmt); }
            if !font.is_null() { GdipDeleteFont(font); }
            GdipDeleteFontFamily(family);
        }
    }

    unsafe fn make_round_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut c_void {
        let mut path = std::ptr::null_mut();
        GdipCreatePath(0, &mut path);
        let d = (r * 2.0).min(w).min(h);
        if d <= 0.5 {
            GdipAddPathArc(path, x, y, 1.0, 1.0, 180.0, 90.0);
        } else {
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        }
        GdipClosePathFigure(path);
        path
    }
}

impl Drop for GpCanvas {
    fn drop(&mut self) {
        unsafe {
            if !self.g.is_null() {
                GdipDeleteGraphics(self.g);
            }
        }
    }
}
