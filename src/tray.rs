use super::*;
use windows_sys::Win32::UI::Shell::*;

pub const CALLBACK: u32 = WM_APP + 33;
const EXIT: i32 = 401;
thread_local! {
    static TASKBAR:u32=unsafe{RegisterWindowMessageW(w!("TaskbarCreated"))};
}
pub fn recreated(msg: u32) -> bool {
    msg >= 0xc000 && TASKBAR.with(|n| *n == msg)
}
fn notify(h: HWND, op: u32) -> bool {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: h,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: CALLBACK,
            hIcon: LoadIconW(GetModuleHandleW(null()), 1usize as _),
            ..Default::default()
        };
        let title = wide(if cfg!(debug_assertions) {
            "StayLit - Simulation"
        } else {
            "StayLit"
        });
        data.szTip[..title.len()].copy_from_slice(&title);
        Shell_NotifyIconW(op, &data) != 0
    }
}
pub fn add(h: HWND) -> bool {
    notify(h, NIM_ADD) || notify(h, NIM_MODIFY)
}
pub fn remove(h: HWND) {
    notify(h, NIM_DELETE);
}

pub fn hide(h: HWND) {
    if notify(h, NIM_MODIFY) || add(h) {
        unsafe {
            ShowWindow(h, SW_HIDE);
        }
    } else {
        restore(h);
        error(
            h,
            "Windows could not show the tray icon. StayLit will remain visible.",
        );
    }
}
pub fn restore(h: HWND) {
    unsafe {
        ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
    }
}

pub fn callback(h: HWND, event: u32) {
    match event {
        WM_LBUTTONUP | WM_LBUTTONDBLCLK => restore(h),
        WM_RBUTTONUP | WM_CONTEXTMENU => unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                restore(h);
                return;
            }
            AppendMenuW(menu, MF_STRING, 400, w!("Open StayLit"));
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, EXIT as usize, w!("Exit"));
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(h);
            let choice = TrackPopupMenu(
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
            match choice {
                400 => restore(h),
                EXIT => {
                    exit(h);
                }
                _ => {}
            }
        },
        _ => {}
    }
}
// Only an explicit tray Exit performs full cleanup. Closing the
// window or ending the Windows session must never send an abort request.
fn exit(h: HWND) {
    let result = TIMER.with_borrow_mut(|timer| timer.abort(execute));
    if let Err(msg) = result {
        restore(h);
        error(
            h,
            &format!(
                "StayLit is still running. Windows could not confirm shutdown cancellation.\n\n{msg}"
            ),
        );
        return;
    }
    EXTERNAL.set(false);
    if lock::active() {
        lock::toggle(h);
    }
    unsafe {
        KillTimer(h, 1);
        KillTimer(h, 2);
        SetThreadExecutionState(ES_CONTINUOUS);
        EndDialog(h, 0);
    }
}
