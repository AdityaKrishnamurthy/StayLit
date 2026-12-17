use super::*;
use windows_sys::Win32::UI::Shell::*;

pub const CALLBACK: u32 = WM_APP + 33;
const EXIT: i32 = 401;
thread_local! {
    static TASKBAR:u32=unsafe{RegisterWindowMessageW(w!("TaskbarCreated"))};
    static TITLE:RefCell<String>=RefCell::default();
    static ICONS:Cell<[HICON;4]>=const{Cell::new([null_mut();4])};
}
pub fn recreated(msg: u32) -> bool {
    msg >= 0xc000 && TASKBAR.with(|n| *n == msg)
}
fn status(i: usize) -> String {
    let t = timer(i);
    let value = if t.external() {
        "pending".into()
    } else if let Some(s) = t.remaining(now()) {
        format!("{}{}", if t.paused() { "paused " } else { "" }, clock(s))
    } else {
        "off".into()
    };
    let label = if t.external() {
        "Windows"
    } else if t.busy() || i == LOCK {
        t.action.name()
    } else {
        PREF.get().action.name()
    };
    format!("{label}: {value}")
}
fn tip() -> String {
    let state = if PROTECTED.get() {
        "Battery protection"
    } else if PREF.get().keep {
        "Screen on"
    } else {
        "Screen timeout allowed"
    };
    format!("StayLit · {state}\n{}\n{}", status(LOCK), status(POWER))
}
fn icon() -> HICON {
    let l = timer(LOCK);
    let p = timer(POWER);
    let index = if l.active() && p.active() {
        3
    } else if p.active() {
        2
    } else if l.active() {
        1
    } else if p.paused() || l.paused() {
        0
    } else {
        return unsafe { LoadIconW(GetModuleHandleW(null()), 1usize as _) };
    };
    let mut icons = ICONS.get();
    if icons[index].is_null() {
        // Transparent, supersampled clock icon. Blue = lock, amber = power,
        // green = both timers. A paused pair displays two bars.
        let mut pixels = [0u32; 32 * 32];
        let rgb = [0x69798c, 0x2879d0, 0xd06a05, 0x007b6b][index];
        for (n, pixel) in pixels.iter_mut().enumerate() {
            let mut coverage = 0;
            let mut white = 0;
            for j in 0..16 {
                let x = (n % 32) as f32 + (j % 4) as f32 / 4. + 0.125 - 16.;
                let y = 16. - ((n / 32) as f32 + (j / 4) as f32 / 4. + 0.125);
                let r = x * x + y * y;
                if r > 246. {
                    continue;
                }
                coverage += 1;
                let symbol = if index == 0 {
                    (2.0..=6.0).contains(&x.abs()) && y.abs() < 7.0
                } else {
                    (119.0..=172.0).contains(&r)
                        || (x.abs() < 1.45 && (-1.0..=7.0).contains(&y))
                        || ((y + x * 0.6).abs() < 1.65 && (-1.0..=6.0).contains(&x))
                };
                if symbol {
                    white += 1;
                }
            }
            let channel =
                |shift: u32| (((rgb >> shift) & 255u32) * (coverage - white) + 255 * white) / 16;
            *pixel = ((coverage * 255 / 16) << 24)
                | (channel(16) << 16)
                | (channel(8) << 8)
                | channel(0);
        }
        icons[index] = unsafe {
            CreateIcon(
                GetModuleHandleW(null()),
                32,
                32,
                1,
                32,
                [0u8; 128].as_ptr(),
                pixels.as_ptr().cast(),
            )
        };
        ICONS.set(icons);
    }
    if icons[index].is_null() {
        unsafe { LoadIconW(GetModuleHandleW(null()), 1usize as _) }
    } else {
        icons[index]
    }
}
fn notify(h: HWND, op: u32, title: &str) -> bool {
    if cfg!(debug_assertions) {
        // Exercise creation and caching without registering anything with Explorer.
        return !icon().is_null();
    }
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: h,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: CALLBACK,
            hIcon: icon(),
            ..Default::default()
        };
        for (d, s) in data.szTip.iter_mut().take(127).zip(title.encode_utf16()) {
            *d = s;
        }
        Shell_NotifyIconW(op, &data) != 0
    }
}
pub fn add(h: HWND) -> bool {
    let title = tip();
    notify(h, NIM_ADD, &title) || notify(h, NIM_MODIFY, &title)
}
pub fn update(h: HWND) {
    let title = tip();
    if TITLE.with_borrow(|s| *s != title) && notify(h, NIM_MODIFY, &title) {
        TITLE.set(title);
    }
}
pub fn remove(h: HWND) {
    notify(h, NIM_DELETE, "");
    for i in ICONS.get() {
        if !i.is_null() {
            unsafe {
                DestroyIcon(i);
            }
        }
    }
}
pub fn hide(h: HWND) {
    if notify(h, NIM_MODIFY, &tip()) || add(h) {
        unsafe {
            ShowWindow(h, SW_HIDE);
        }
    } else {
        restore(h);
        error(h, "The tray is unavailable. StayLit will remain visible.");
    }
}
pub fn restore(h: HWND) {
    unsafe {
        ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
    }
}

pub fn item(menu: HMENU, id: i32, title: &str, allowed: bool, checked: bool) {
    let mut flags = MF_STRING;
    if !allowed {
        flags |= MF_GRAYED;
    }
    if checked {
        flags |= MF_CHECKED;
    }
    unsafe {
        AppendMenuW(menu, flags, id as usize, wide(title).as_ptr());
    }
}
pub fn popup(h: HWND, menu: HMENU, control: Option<i32>) -> i32 {
    unsafe {
        let mut pt = POINT::default();
        if let Some(id) = control {
            let mut r = RECT::default();
            GetWindowRect(GetDlgItem(h, id), &mut r);
            pt.x = r.left;
            pt.y = r.bottom;
        } else {
            GetCursorPos(&mut pt);
        }
        SetForegroundWindow(h);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            h,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
        id
    }
}
fn timer_menu(h: HWND, root: HMENU, i: usize) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let base = 500 + i as i32 * 100;
        let t = timer(i);
        let draft = editor::duration(h, i);
        let name = if i == LOCK {
            "Lock"
        } else {
            PREF.get().action.name()
        };
        let label = if t.busy() { "Replace with" } else { "Start" };
        item(
            menu,
            base,
            &format!("{label} {name} · {}", draft.map(clock).unwrap_or_default()),
            draft.is_some(),
            false,
        );
        item(
            menu,
            base + 1,
            if t.paused() { "Resume" } else { "Pause" },
            t.busy() && !t.external(),
            false,
        );
        item(
            menu,
            base + 2,
            "Snooze 5 minutes",
            t.busy() && !t.external(),
            false,
        );
        item(
            menu,
            base + 3,
            "Cancel timer",
            t.busy() || i == POWER,
            false,
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        for (j, m) in [5, 15, 30, 60, 120].into_iter().enumerate() {
            item(
                menu,
                base + 10 + j as i32,
                &format!("{name} in {m} min"),
                true,
                false,
            );
        }
        item(menu, base + 4, "Edit time…", true, false);
        AppendMenuW(root, MF_POPUP, menu as usize, wide(&status(i)).as_ptr());
    }
}
fn menu(h: HWND) {
    let root = unsafe { CreatePopupMenu() };
    if root.is_null() {
        restore(h);
        return;
    }
    item(root, 400, "Open StayLit", true, false);
    item(
        root,
        402,
        "Keep screen on",
        !PROTECTED.get(),
        PREF.get().keep && !PROTECTED.get(),
    );
    unsafe {
        AppendMenuW(root, MF_SEPARATOR, 0, null());
    }
    timer_menu(h, root, LOCK);
    timer_menu(h, root, POWER);
    item(root, 403, "Cancel all", true, false);
    unsafe {
        AppendMenuW(root, MF_SEPARATOR, 0, null());
    }
    item(root, 404, "Settings…", true, false);
    item(root, EXIT, "Exit", true, false);
    dispatch(h, popup(h, root, None));
}
fn dispatch(h: HWND, command: i32) {
    match command {
        400 => restore(h),
        EXIT => cancel_all(h, true),
        402 => toggle_keep(h),
        403 => cancel_all(h, false),
        404 => {
            restore(h);
            dialogs::settings(h);
        }
        500..=614 => {
            let i = if command < 600 { LOCK } else { POWER };
            match command % 100 {
                0 => operate(h, i, Operation::Start),
                1 => operate(h, i, Operation::Pause),
                2 => operate(h, i, Operation::Snooze),
                3 => operate(h, i, Operation::Cancel),
                4 => {
                    restore(h);
                    unsafe {
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(GetDlgItem(
                            h,
                            PARTS[i][0],
                        ));
                    }
                }
                n @ 10..=14 => {
                    editor::preset(h, i, [300, 900, 1800, 3600, 7200][(n - 10) as usize]);
                    operate(h, i, Operation::Start);
                }
                _ => {}
            }
        }
        _ => {}
    }
}
pub fn callback(h: HWND, event: u32) {
    match event {
        WM_LBUTTONUP | WM_LBUTTONDBLCLK => restore(h),
        WM_RBUTTONUP | WM_CONTEXTMENU => menu(h),
        _ => {}
    }
}
#[cfg(debug_assertions)]
pub fn simulate(h: HWND, command: i32) {
    dispatch(h, command);
}
