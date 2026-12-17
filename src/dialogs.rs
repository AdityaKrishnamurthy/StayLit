use super::*;
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
thread_local! {
    static WARNINGS:Cell<[HWND;2]>=const{Cell::new([null_mut();2])};
    static SETTINGS:Cell<HWND>=const{Cell::new(null_mut())};
}
fn apply_theme(h: HWND, theme: u8) {
    change(|p| p.theme = theme);
    paint::theme(h);
    for other in WARNINGS.get().into_iter().chain([SETTINGS.get()]) {
        if !other.is_null() {
            paint::theme(other);
        }
    }
}
pub fn theme_menu(h: HWND) {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }
    for (i, name) in ["Use Windows theme", "Light", "Dark"].iter().enumerate() {
        tray::item(menu, i as i32 + 1, name, true, PREF.get().theme == i as u8);
    }
    if let n @ 1..=3 = tray::popup(h, menu, Some(160)) {
        apply_theme(h, (n - 1) as u8);
    }
}
pub fn action_menu(h: HWND) {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }
    for (i, a) in Action::POWER.into_iter().enumerate() {
        let ok = platform::supported(a);
        let name = if ok {
            a.name().into()
        } else {
            format!("{} (unavailable)", a.name())
        };
        tray::item(menu, i as i32 + 1, &name, ok, a == PREF.get().action);
    }
    if let n @ 1..=4 = tray::popup(h, menu, Some(105)) {
        editor::choose(h, Action::POWER[(n - 1) as usize]);
    }
}

fn options(h: HWND) {
    let p = PREF.get();
    for id in 202..=204 {
        invalidate(h, id);
    }
    set(h, 206, if p.battery { "On" } else { "Off" });
    set(h, 211, if p.notify { "On" } else { "Off" });
    enabled(h, 208, p.battery);
    set(h, 209, &format!("{}%", p.threshold));
    let admin = unsafe { IsUserAnAdmin() != 0 };
    let busy = TIMERS.get().iter().any(|t| t.busy());
    enabled(h, 214, !admin && !busy);
    set(
        h,
        215,
        if admin {
            "Running as administrator."
        } else if busy {
            "Stop both timers before restarting."
        } else {
            "Use this if Windows denies a power action."
        },
    );
}
unsafe extern "system" fn settings_proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        if let Some(result) = paint::message(h, msg, wp, lp) {
            return result;
        }
        let owner = GetParent(h);
        match msg {
            WM_INITDIALOG => {
                SETTINGS.set(h);
                paint::init(h);
                SendDlgItemMessageW(h, 208, TBM_SETRANGE, 1, 1 | (100 << 16));
                SendDlgItemMessageW(h, 208, TBM_SETPOS, 1, PREF.get().threshold as isize);
                options(h);
            }
            WM_HSCROLL => {
                let n = SendDlgItemMessageW(h, 208, TBM_GETPOS, 0, 0) as u8;
                change(|p| p.threshold = n.clamp(1, 100));
                options(h);
                power(owner);
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if wp >> 16 == 0 => {
                match wp as i32 {
                    216 | IDOK | IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    214 => {
                        EndDialog(h, 1);
                        return 1;
                    }
                    n @ 202..=204 => apply_theme(owner, (n - 202) as u8),
                    206 => change(|p| p.battery = !p.battery),
                    211 => {
                        change(|p| p.notify = !p.notify);
                        if !PREF.get().notify {
                            dismiss(LOCK);
                            dismiss(POWER);
                        }
                    }
                    _ => return 0,
                }
                options(h);
                power(owner);
            }
            _ => return 0,
        }
        1
    }
}
pub fn settings(h: HWND) {
    if !SETTINGS.get().is_null() {
        unsafe {
            SetForegroundWindow(SETTINGS.get());
        }
        return;
    }
    unsafe {
        let result = DialogBoxParamW(
            GetModuleHandleW(null()),
            200usize as _,
            h,
            Some(settings_proc),
            0,
        );
        SETTINGS.set(null_mut());
        flush(h);
        tray::update(h);
        if result == 1 {
            PostMessageW(h, RESTART, 0, 0);
        }
    }
}
pub fn restart(h: HWND) {
    if cfg!(debug_assertions) {
        return;
    }
    if TIMERS.get().iter().any(|t| t.busy()) {
        error(h, "Stop both timers before restarting as administrator.");
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        error(h, "Cannot locate StayLit.");
        return;
    };
    use std::os::windows::ffi::OsStrExt;
    let exe: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let result = ShellExecuteW(
            h,
            w!("runas"),
            exe.as_ptr(),
            w!("--restart-elevated"),
            null(),
            SW_SHOWNORMAL,
        );
        if result as isize > 32 {
            EndDialog(h, 0);
        } else {
            error(
                h,
                "Administrator restart was cancelled or unavailable. StayLit is still running.",
            );
        }
    }
}
pub fn dismiss(i: usize) {
    let mut pair = WARNINGS.get();
    let alert = pair[i];
    pair[i] = null_mut();
    WARNINGS.set(pair);
    if !alert.is_null() {
        unsafe {
            DestroyWindow(alert);
        }
    }
}
pub fn countdowns() {
    for (i, h) in WARNINGS.get().into_iter().enumerate() {
        if !h.is_null()
            && let Some(s) = timer(i).remaining(now())
        {
            set(
                h,
                301,
                &format!("{} in {}", timer(i).action.name(), clock(s)),
            );
        }
    }
}
pub fn warn(owner: HWND, i: usize) {
    dismiss(i);
    unsafe {
        let h = CreateDialogParamW(
            GetModuleHandleW(null()),
            300usize as _,
            owner,
            Some(alert_proc),
            i as isize,
        );
        if h.is_null() {
            return;
        }
        let mut pair = WARNINGS.get();
        pair[i] = h;
        WARNINGS.set(pair);
        countdowns();
        let mut area = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let mut rect = RECT::default();
        GetWindowRect(h, &mut rect);
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        SetWindowPos(
            h,
            HWND_TOPMOST,
            area.right - width - 18,
            area.bottom - (height + 15) * (i as i32 + 1),
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}
unsafe extern "system" fn alert_proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        if let Some(result) = paint::message(h, msg, wp, lp) {
            return result;
        }
        let i = GetWindowLongPtrW(h, GWLP_USERDATA) as usize;
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(h, GWLP_USERDATA, lp);
                paint::init(h);
            }
            WM_CLOSE => dismiss(i),
            WM_COMMAND if wp == 302 => {
                let owner = GetParent(h);
                operate(owner, i, Operation::Snooze);
            }
            WM_COMMAND if wp == 303 || wp == IDCANCEL as usize => dismiss(i),
            _ => return 0,
        }
        1
    }
}
