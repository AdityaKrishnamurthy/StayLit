use super::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

#[derive(Clone, Copy)]
struct Colors {
    paper: u32,
    ink: u32,
    muted: u32,
    well: u32,
    edge: u32,
    accent: u32,
    tint: u32,
    on_accent: u32,
    red: u32,
    warning: u32,
}
fn rgb(n: u32) -> u32 {
    (n & 255) << 16 | (n & 0xff00) | (n >> 16)
}
fn colors() -> Colors {
    if DARK.get() {
        Colors {
            paper: rgb(0x141a21),
            ink: rgb(0xf0f5fa),
            muted: rgb(0xb2c0cf),
            well: rgb(0x232d38),
            edge: rgb(0x414e5c),
            accent: rgb(0x64dfc7),
            tint: rgb(0x173d3a),
            on_accent: rgb(0x062721),
            red: rgb(0xffaba7),
            warning: rgb(0x41292e),
        }
    } else {
        Colors {
            paper: rgb(0xffffff),
            ink: rgb(0x192637),
            muted: rgb(0x495d72),
            well: rgb(0xeff3f7),
            edge: rgb(0xc6d1db),
            accent: rgb(0x00695f),
            tint: rgb(0xdaf4ed),
            on_accent: rgb(0xffffff),
            red: rgb(0xa22e37),
            warning: rgb(0xffedef),
        }
    }
}
thread_local! {
    static DARK:Cell<bool>=const{Cell::new(false)};
    static SCALE:Cell<i32>=const{Cell::new(100)};
    static CACHE:RefCell<Vec<(i32,i32,HFONT)>>=const{RefCell::new(Vec::new())};
}
fn px(h: HWND, n: i32) -> i32 {
    (n * unsafe { GetDpiForWindow(h) } as i32 * SCALE.get() + 4800) / 9600
}
fn uses_inter(h: HWND, f: HFONT) -> bool {
    unsafe {
        let dc = GetDC(h);
        let old = SelectObject(dc, f);
        let mut family = [0u16; 64];
        GetTextFaceW(dc, family.len() as i32, family.as_mut_ptr());
        SelectObject(dc, old);
        ReleaseDC(h, dc);
        String::from_utf16_lossy(&family).starts_with("Inter")
    }
}

fn font(h: HWND, pt: i32, weight: i32) -> HFONT {
    let size = (pt * unsafe { GetDpiForWindow(h) } as i32 * SCALE.get() + 3600) / 7200;
    if let Some((_, _, f)) =
        CACHE.with_borrow(|c| c.iter().find(|v| v.0 == size && v.1 == weight).copied())
    {
        return f;
    }
    let face = match weight {
        600 => w!("Inter SemiBold"),
        500 => w!("Inter Medium"),
        0 => w!("Segoe MDL2 Assets"),
        _ => w!("Inter"),
    };
    let make = |face| unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight.max(400),
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_NATURAL_QUALITY,
            0,
            face,
        )
    };
    let mut f = make(face);
    if weight != 0 && !uses_inter(h, f) {
        unsafe {
            DeleteObject(f);
        }
        f = make(if weight >= 600 {
            w!("Segoe UI Semibold")
        } else {
            w!("Segoe UI")
        });
    }
    CACHE.with_borrow_mut(|c| c.push((size, weight, f)));
    FONTS.with_borrow_mut(|v| v.push(f));
    f
}
fn typeface(h: HWND, id: i32) -> HFONT {
    let (pt, weight) = match id {
        107 => (28, 600),
        101 | 140 | 201 | 205 | 210 => (12, 600),
        160 | 161 => (13, 0),
        143
        | 148
        | 149
        | 125
        | 118
        | 120
        | 110..=113
        | 121
        | 122
        | 144..=147
        | 150
        | 151
        | 162
        | 163 => (10, 500),
        105 | 142 | 117 | 301 | 131 | 133 | 135 | 116 => (11, 600),
        102 | 108 | 115 | 119 | 123 | 124 | 130 | 132 | 134 | 155..=157 | 207 | 212 | 215 => {
            (10, 400)
        }
        _ => (10, 600),
    };
    font(h, pt, weight)
}
pub fn theme(h: HWND) {
    let dark = match PREF.get().theme {
        1 => false,
        2 => true,
        _ => platform::dark(),
    };
    DARK.set(dark);
    unsafe {
        let on = i32::from(dark);
        DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&on as *const i32).cast(),
            4,
        );
        RedrawWindow(
            h,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }
}
pub fn init(h: HWND) {
    unsafe {
        let main = !GetDlgItem(h, 101).is_null();
        let mut bounds = RECT::default();
        GetWindowRect(h, &mut bounds);
        let mut area = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let height = bounds.bottom - bounds.top;
        let available = area.bottom - area.top - 16;
        if main && available > 0 && height > available {
            let ratio = ((available - 60) * 100 / (height - 60)).clamp(55, 100);
            SCALE.set(ratio);
            for id in 101..=163 {
                let c = GetDlgItem(h, id);
                if c.is_null() {
                    continue;
                }
                let mut r = RECT::default();
                GetWindowRect(c, &mut r);
                MapWindowPoints(null_mut(), h, (&mut r as *mut RECT).cast(), 2);
                let scale = |n: i32| (n * ratio + 50) / 100;
                SetWindowPos(
                    c,
                    null_mut(),
                    scale(r.left),
                    scale(r.top),
                    scale(r.right - r.left),
                    scale(r.bottom - r.top),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let mut client = RECT::default();
            GetClientRect(h, &mut client);
            let w = bounds.right - bounds.left - client.right + client.right * ratio / 100;
            let ht = height - client.bottom + client.bottom * ratio / 100;
            SetWindowPos(
                h,
                null_mut(),
                (area.left + area.right - w) / 2,
                (area.top + area.bottom - ht) / 2,
                w,
                ht,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        for id in 101..=303 {
            let c = GetDlgItem(h, id);
            if !c.is_null() {
                SendMessageW(c, WM_SETFONT, typeface(h, id) as usize, 0);
                if matches!(id, 114 | 141 | 208) {
                    SetWindowSubclass(c, Some(slider_proc), 1, 0);
                }
            }
        }
        if main {
            center_inputs(h);
        }
        theme(h);
    }
}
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
        for id in INPUTS {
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

fn fill(dc: HDC, r: &RECT, color: u32) {
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, r, GetStockObject(DC_BRUSH));
    }
}
fn button(h: HWND, b: &DRAWITEMSTRUCT) {
    unsafe {
        let dc = b.hDC;
        let mut r = b.rcItem;
        let id = b.CtlID as i32;
        let c = colors();
        let unit = |n| px(h, n);
        fill(dc, &r, c.paper);
        if matches!(id, 104 | 109 | 213) {
            r.bottom = r.top + unit(1).max(1);
            fill(dc, &r, c.edge);
            return;
        }
        if b.CtlType == ODT_STATIC {
            let color = match id {
                101 | 140 | 201 | 205 | 210 | 301 => c.ink,
                106 | 107 | 142 | 209 => c.accent,
                102 if PROTECTED.get() => c.red,
                _ => c.muted,
            };
            let align = match id {
                101 | 102 | 119 | 123 | 140 | 201 | 205 | 207 | 210 | 212 => DT_LEFT,
                124 => DT_RIGHT,
                _ => DT_CENTER,
            };
            label(b, r, &text(h, id), color, align);
            return;
        }
        let p = PREF.get();
        let selected = match id {
            150 => p.at[LOCK].is_none(),
            151 => p.at[LOCK].is_some(),
            162 => p.at[POWER].is_none(),
            163 => p.at[POWER].is_some(),
            202..=204 => p.theme == (id - 202) as u8,
            144..=147 => {
                p.at[LOCK].is_none() && p.duration[LOCK] == LOCK_PRESETS[(id - 144) as usize]
            }
            _ => BUTTONS
                .iter()
                .position(|&n| n == id)
                .is_some_and(|j| p.at[POWER].is_none() && p.duration[POWER] == PRESETS[j]),
        };
        let disabled = b.itemState & ODS_DISABLED != 0 || IsWindowEnabled(b.hwndItem) == 0;
        let (bg, mut fg) = if disabled {
            (c.well, c.muted)
        } else if b.itemState & ODS_SELECTED != 0 {
            (c.ink, c.paper)
        } else if matches!(id, 117 | 216 | 302) {
            (c.accent, c.on_accent)
        } else if id == 120 {
            (c.paper, c.red)
        } else if matches!(id, 118 | 149) {
            (c.warning, c.red)
        } else if selected || id == 143 {
            (c.tint, c.accent)
        } else {
            (c.well, c.ink)
        };
        let mut align = DT_CENTER;
        let mut value = text(h, id);
        if matches!(id, 103 | 206 | 211) {
            let on = value == "On";
            let diameter = unit(21);
            let top = (r.bottom - diameter) / 2;
            let mut track = RECT {
                left: r.right - unit(38),
                right: r.right,
                top,
                bottom: top + diameter,
            };
            fg = if on { c.accent } else { c.muted };
            rounded(dc, track, fg, diameter);
            r.right = track.left - unit(5);
            if on {
                track.left = track.right - diameter;
            } else {
                track.right = track.left + diameter;
            }
            InflateRect(&mut track, -unit(3), -unit(3));
            rounded(dc, track, c.paper, diameter);
            align = DT_RIGHT;
        } else {
            rounded(dc, r, bg, unit(13));
            if selected {
                let mut inner = r;
                InflateRect(&mut inner, -1, -1);
                rounded(dc, r, c.accent, unit(13));
                rounded(dc, inner, bg, unit(12));
            }
            if id == 160 {
                value = if DARK.get() { "\u{e706}" } else { "\u{e708}" }.into();
            }
            if id == 161 {
                value = "\u{e713}".into();
            }
            if id == 105 {
                let mut arrow = r;
                arrow.left = r.right - unit(24);
                let old = SendMessageW(b.hwndItem, WM_GETFONT, 0, 0);
                SendMessageW(b.hwndItem, WM_SETFONT, font(h, 8, 0) as usize, 0);
                label(b, arrow, "\u{e70d}", fg, DT_CENTER);
                SendMessageW(b.hwndItem, WM_SETFONT, old as usize, 0);
                r.right -= unit(16);
            }
        }
        label(b, r, &value, fg, align);
        if b.itemState & ODS_FOCUS != 0 && b.itemState & ODS_NOFOCUSRECT == 0 {
            let mut focus = b.rcItem;
            InflateRect(&mut focus, -unit(3), -unit(3));
            DrawFocusRect(dc, &focus);
        }
    }
}
fn fields(h: HWND) {
    unsafe {
        let c = colors();
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        fill(dc, &ps.rcPaint, c.paper);
        for id in INPUTS {
            let edit = GetDlgItem(h, id);
            if edit.is_null() {
                continue;
            }
            let mut r = RECT::default();
            GetWindowRect(edit, &mut r);
            MapWindowPoints(null_mut(), h, (&mut r as *mut RECT).cast(), 2);
            let padding = (px(h, if id >= 152 { 32 } else { 37 }) - (r.bottom - r.top)) / 2;
            InflateRect(&mut r, px(h, 5), padding);
            let focused = GetFocus() == edit;
            let radius = px(h, 12);
            rounded(dc, r, if focused { c.accent } else { c.edge }, radius);
            let border = if focused { 2 } else { 1 };
            InflateRect(&mut r, -border, -border);
            rounded(dc, r, c.paper, radius - 2 * border);
        }
        EndPaint(h, &ps);
    }
}
// Windows invalidates the native thumb bounds during dragging. Our round
// thumb extends outside that rectangle, so repaint the entire small control.
unsafe extern "system" fn slider_proc(
    child: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _: usize,
) -> isize {
    unsafe {
        match msg {
            WM_PAINT if wp == 0 => {
                InvalidateRect(child, null(), 0);
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(child, &mut ps);
                track(child, dc);
                EndPaint(child, &ps);
                return 0;
            }
            WM_PRINTCLIENT | WM_PAINT if wp != 0 => {
                track(child, wp as HDC);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_NCDESTROY => {
                RemoveWindowSubclass(child, Some(slider_proc), id);
            }
            _ => {}
        }
        let result = DefSubclassProc(child, msg, wp, lp);
        if matches!(
            msg,
            TBM_SETPOS
                | WM_MOUSEMOVE
                | WM_LBUTTONUP
                | WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_KEYDOWN
                | WM_ENABLE
        ) && (msg != WM_MOUSEMOVE || wp & 1 != 0)
        {
            InvalidateRect(child, null(), 0);
        }
        result
    }
}

fn track(child: HWND, target: HDC) {
    unsafe {
        let h = GetParent(child);
        let mut thumb = RECT::default();
        SendMessageW(
            child,
            TBM_GETTHUMBRECT,
            0,
            (&mut thumb as *mut RECT) as isize,
        );
        let mut rect = RECT::default();
        GetClientRect(child, &mut rect);
        let c = colors();
        if rect.right <= 0 || rect.bottom <= 0 {
            return;
        }
        let buffer = CreateCompatibleDC(target);
        let image = CreateCompatibleBitmap(target, rect.right, rect.bottom);
        let buffered = !buffer.is_null() && !image.is_null();
        let dc = if buffered { buffer } else { target };
        let previous = if buffered {
            SelectObject(dc, image)
        } else {
            null_mut()
        };
        fill(dc, &rect, c.paper);
        let mid = rect.bottom / 2;
        let rad = px(h, 7).min(mid - 1).max(2);
        let x = ((thumb.left + thumb.right) / 2).clamp(rad, rect.right.max(2 * rad) - rad);
        let mut rail = RECT {
            left: rad,
            top: mid - px(h, 2),
            right: rect.right - rad,
            bottom: mid + px(h, 2),
        };
        rounded(dc, rail, c.edge, px(h, 4));
        let accent = if IsWindowEnabled(child) != 0 {
            c.accent
        } else {
            c.muted
        };
        rail.right = x;
        if x > rad {
            rounded(dc, rail, accent, px(h, 4));
        }
        let mut dot = RECT {
            left: x - rad,
            right: x + rad,
            top: mid - rad,
            bottom: mid + rad,
        };
        rounded(dc, dot, accent, 2 * rad);
        InflateRect(&mut dot, -px(h, 4), -px(h, 4));
        rounded(dc, dot, c.paper, 2 * rad);
        // Mouse input has no dotted focus frame. Keyboard focus gets a ring.
        if GetFocus() == child
            && SendMessageW(child, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as isize == 0
        {
            let extra = px(h, 2).max(1);
            let radius = (rad + extra).min(mid);
            let mut focus = RECT {
                left: x - radius,
                right: x + radius,
                top: mid - radius,
                bottom: mid + radius,
            };
            rounded(dc, focus, c.ink, 2 * radius);
            InflateRect(&mut focus, -extra, -extra);
            rounded(dc, focus, c.paper, 2 * radius);
            InflateRect(&mut focus, -extra, -extra);
            rounded(dc, focus, accent, 2 * radius);
        }
        if buffered {
            BitBlt(target, 0, 0, rect.right, rect.bottom, dc, 0, 0, SRCCOPY);
            SelectObject(dc, previous);
        }
        if !image.is_null() {
            DeleteObject(image);
        }
        if !buffer.is_null() {
            DeleteDC(buffer);
        }
    }
}
pub fn message(h: HWND, msg: u32, wp: usize, lp: isize) -> Option<isize> {
    unsafe {
        match msg {
            WM_PAINT => fields(h),
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let dc = wp as HDC;
                let c = colors();
                SetBkColor(dc, c.paper);
                SetTextColor(dc, c.ink);
                SetDCBrushColor(dc, c.paper);
                return Some(GetStockObject(DC_BRUSH) as isize);
            }
            WM_DRAWITEM if wp != 0 => button(h, &*(lp as *const DRAWITEMSTRUCT)),
            _ => return None,
        }
        Some(1)
    }
}
