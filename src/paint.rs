use super::*;

pub const WHITE: u32 = 0xffffff;
pub const TEAL: u32 = 0x665f04;
pub const INK: u32 = 0x372619;
pub const MUTED: u32 = 0x706051;

pub fn fonts(h: HWND) {
    unsafe {
        for (pt, weight, ids) in [
            (13, 600, &[101, 105][..]),
            (28, 600, &[107]),
            (11, 600, &[103, 117, 118, 131, 133, 135, 116]),
            (10, 600, &[140, 142, 143, 106, 110, 111, 112, 113, 121, 122]),
            (10, 400, &[102, 115, 130, 132, 134, 136]),
            (10, 400, &[119, 120, 123, 124]),
        ] {
            let font = CreateFontW(
                -((pt * GetDpiForWindow(h) as i32 + 36) / 72),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                CLEARTYPE_NATURAL_QUALITY,
                0,
                if weight == 600 {
                    w!("Segoe UI Semibold")
                } else {
                    w!("Segoe UI")
                },
            );
            FONTS.with_borrow_mut(|v| v.push(font));
            for id in ids {
                SendDlgItemMessageW(h, *id, WM_SETFONT, font as usize, 1);
            }
        }
    }
}
use windows_sys::Win32::Graphics::GdiPlus as gp;

pub struct Engine(usize);
impl Engine {
    pub fn start() -> Option<Self> {
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..Default::default()
        };
        let mut token = 0;
        let result = unsafe { gp::GdiplusStartup(&mut token, &input, null_mut()) };
        (result == 0).then(|| Self(token))
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { gp::GdiplusShutdown(self.0) }
    }
}

fn brush(color: u32) -> *mut gp::GpBrush {
    let mut fill = null_mut();
    let argb = 0xff000000 | (color & 255) << 16 | (color & 0xff00) | (color >> 16);
    unsafe {
        gp::GdipCreateSolidFill(argb, &mut fill);
    }
    fill.cast()
}

fn rounded(dc: HDC, r: RECT, color: u32, diameter: i32) {
    unsafe {
        let mut g = null_mut();
        gp::GdipCreateFromHDC(dc, &mut g);
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8);
        gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
        let fill = brush(color);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let d = diameter.min(w).min(h);
        if d == 0 {
            gp::GdipFillRectangleI(g, fill, r.left, r.top, w, h);
        } else if w == h && d == h {
            gp::GdipFillEllipseI(g, fill, r.left, r.top, w, h);
        } else {
            let mut path = null_mut();
            gp::GdipCreatePath(gp::FillModeWinding, &mut path);
            for (x, y, angle) in [
                (r.left, r.top, 180.),
                (r.right - d, r.top, 270.),
                (r.right - d, r.bottom - d, 0.),
                (r.left, r.bottom - d, 90.),
            ] {
                gp::GdipAddPathArcI(path, x, y, d, d, angle, 90.);
            }
            gp::GdipClosePathFigure(path);
            gp::GdipFillPath(g, fill, path);
            gp::GdipDeletePath(path);
        }
        gp::GdipDeleteBrush(fill);
        gp::GdipDeleteGraphics(g);
    }
}

fn label(b: &DRAWITEMSTRUCT, r: RECT, value: &str, color: u32, align: u32) {
    unsafe {
        let dc = b.hDC;
        let hf = SendMessageW(b.hwndItem, WM_GETFONT, 0, 0);
        let old = SelectObject(dc, hf as _);
        let mut font = null_mut();
        gp::GdipCreateFontFromDC(dc, &mut font);
        SelectObject(dc, old);
        let mut g = null_mut();
        gp::GdipCreateFromHDC(dc, &mut g);
        gp::GdipSetTextRenderingHint(g, gp::TextRenderingHintAntiAlias);
        let mut format = null_mut();
        gp::GdipCreateStringFormat(gp::StringFormatFlagsNoWrap, 0, &mut format);
        gp::GdipSetStringFormatAlign(
            format,
            match align {
                DT_LEFT => gp::StringAlignmentNear,
                DT_RIGHT => gp::StringAlignmentFar,
                _ => gp::StringAlignmentCenter,
            },
        );
        gp::GdipSetStringFormatLineAlign(format, gp::StringAlignmentCenter);
        let layout = gp::RectF {
            X: r.left as f32,
            Y: r.top as f32,
            Width: (r.right - r.left) as f32,
            Height: (r.bottom - r.top) as f32,
        };
        let fill = brush(color);
        gp::GdipDrawString(g, wide(value).as_ptr(), -1, font, &layout, format, fill);
        gp::GdipDeleteBrush(fill);
        gp::GdipDeleteStringFormat(format);
        gp::GdipDeleteFont(font);
        gp::GdipDeleteGraphics(g);
    }
}

// A single-line EDIT paints from the top. Center its actual line box inside the field.
pub fn center_inputs(h: HWND) {
    unsafe {
        for id in [131, 133, 135, 116] {
            let child = GetDlgItem(h, id);
            let dc = GetDC(child);
            let old = SelectObject(dc, SendMessageW(child, WM_GETFONT, 0, 0) as _);
            let mut tm = TEXTMETRICW::default();
            GetTextMetricsW(dc, &mut tm);
            SelectObject(dc, old);
            ReleaseDC(child, dc);
            let mut r = RECT::default();
            GetWindowRect(child, &mut r);
            MapWindowPoints(null_mut(), h, (&mut r as *mut RECT).cast(), 2);
            let y = (r.top + r.bottom - tm.tmHeight) / 2;
            SetWindowPos(
                child,
                null_mut(),
                r.left,
                y,
                r.right - r.left,
                tm.tmHeight,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}
pub fn button(h: HWND, b: &DRAWITEMSTRUCT) {
    unsafe {
        let dc = b.hDC;
        let mut r = b.rcItem;
        let id = b.CtlID as i32;
        let scale = GetDpiForWindow(h) as i32;
        let px = |n: i32| (n * scale + 48) / 96;
        FillRect(dc, &r, GetStockObject(WHITE_BRUSH));
        if id == 104 {
            rounded(dc, r, 0xF0EAE4, 0);
            return;
        }
        if b.CtlType == ODT_STATIC {
            let color = match id {
                101 | 105 | 140 => INK,
                106 | 107 | 142 => TEAL,
                _ => MUTED,
            };
            let align = match id {
                101 | 102 | 105 | 123 | 140 => DT_LEFT,
                106 | 124 => DT_RIGHT,
                _ => DT_CENTER,
            };
            label(b, r, &text(h, id), color, align);
            return;
        }
        let selected = BUTTONS
            .iter()
            .position(|&n| n == id)
            .is_some_and(|i| seconds(&text(h, 116)) == Some(PRESETS[i]));
        let (bg, fg) = if b.itemState & ODS_DISABLED != 0 {
            (0xf4f2ee, MUTED)
        } else if b.itemState & ODS_SELECTED != 0 {
            (0x4c4604, WHITE)
        } else if id == 117 {
            (TEAL, WHITE)
        } else if id == 143 && lock::active() {
            (0xeeeeff, 0x3834a5)
        } else if selected || id == 143 {
            (0xeeeacf, TEAL)
        } else if id == 118 {
            (0xeeeeff, 0x3834a5)
        } else {
            (0xf7f3ef, INK)
        };
        let mut align = DT_CENTER;
        let mut color = fg;
        if id == 103 {
            let height = px(22);
            let top = (r.bottom - height) / 2;
            let mut track = RECT {
                left: r.right - px(40),
                right: r.right,
                top,
                bottom: top + height,
            };
            rounded(dc, track, if ON.get() { TEAL } else { MUTED }, height);
            r.right = track.left - px(6);
            if ON.get() {
                track.left = track.right - height;
            } else {
                track.right = track.left + height;
            }
            InflateRect(&mut track, -px(3), -px(3));
            rounded(dc, track, WHITE, height);
            align = DT_RIGHT;
            color = if ON.get() { TEAL } else { MUTED };
        } else {
            rounded(dc, r, bg, px(14));
        }
        label(b, r, &text(h, id), color, align);
        if b.itemState & ODS_FOCUS != 0 && b.itemState & ODS_NOFOCUSRECT == 0 {
            let mut rect = b.rcItem;
            InflateRect(&mut rect, -px(3), -px(3));
            DrawFocusRect(dc, &rect);
        }
    }
}

pub fn fields(h: HWND) {
    unsafe {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        FillRect(dc, &ps.rcPaint, GetStockObject(WHITE_BRUSH));
        let dpi = GetDpiForWindow(h) as i32;
        for id in [131, 133, 135, 116] {
            let edit = GetDlgItem(h, id);
            let mut r = RECT::default();
            GetWindowRect(edit, &mut r);
            MapWindowPoints(null_mut(), h, (&mut r as *mut RECT).cast(), 2);
            let padding = (44 * dpi / 96 - (r.bottom - r.top)) / 2;
            InflateRect(&mut r, 5 * dpi / 96, padding);
            let focus = GetFocus() == edit;
            let radius = 14 * dpi / 96;
            rounded(dc, r, if focus { TEAL } else { 0xd8cfc3 }, radius);
            let border = if focus { 2 } else { 1 };
            InflateRect(&mut r, -border, -border);
            rounded(dc, r, WHITE, radius - 2 * border);
        }
        EndPaint(h, &ps);
    }
}
