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
            (10, 600, &[106, 110, 111, 112, 113, 121, 122]),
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
                ANTIALIASED_QUALITY as u32,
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
fn rounded(dc: HDC, r: RECT, color: u32, radius: i32) {
    unsafe {
        let old = SelectObject(dc, GetStockObject(DC_BRUSH));
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        SetDCBrushColor(dc, color);
        RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, radius, radius);
        SelectObject(dc, pen);
        SelectObject(dc, old);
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
        } else if selected {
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
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        let font = SendMessageW(b.hwndItem, WM_GETFONT, 0, 0);
        let old = SelectObject(dc, font as _);
        DrawTextW(
            dc,
            wide(&text(h, id)).as_ptr(),
            -1,
            &mut r,
            align | DT_SINGLELINE | DT_VCENTER,
        );
        SelectObject(dc, old);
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
            InflateRect(&mut r, 5 * dpi / 96, 7 * dpi / 96);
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
