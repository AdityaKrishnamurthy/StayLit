#![windows_subsystem = "windows"]

use staylit::{Outcome, PRESETS, Request, Tick, Timer, clock, seconds};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            LibraryLoader::GetModuleHandleW, Power::*, SystemInformation::GetTickCount64,
            Threading::CreateMutexW,
        },
        UI::{
            Controls::*, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::EnableWindow,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
mod events;
mod lock;
mod paint;
mod tray;
const BUTTONS: [i32; 6] = [110, 111, 112, 113, 121, 122];
const PARTS: [i32; 3] = [131, 133, 135];
const TBM_GETPOS: u32 = WM_USER;

thread_local! {
    static EXTERNAL:Cell<bool>=const{Cell::new(false)};
    static LAST:Cell<Option<events::Event>>=const{Cell::new(None)};
    static SYNC:Cell<bool>=const{Cell::new(false)};
    static TIMER: RefCell<Timer> = RefCell::default();
    static ON: Cell<bool> = const { Cell::new(false) };
    static FONTS: RefCell<Vec<HFONT>> = const { RefCell::new(Vec::new()) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn text(h: HWND, id: i32) -> String {
    unsafe {
        let mut buf = [0; 128];
        let n = GetDlgItemTextW(h, id, buf.as_mut_ptr(), 128);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}
fn set(h: HWND, id: i32, s: &str) {
    unsafe {
        if text(h, id) != s {
            SetDlgItemTextW(h, id, wide(s).as_ptr());
        }
    }
}
fn error(h: HWND, s: &str) {
    unsafe {
        MessageBoxW(h, wide(s).as_ptr(), w!("StayLit"), MB_ICONERROR);
    }
}

#[cfg(debug_assertions)]
fn execute(_: Request) -> Result<Outcome, String> {
    Ok(Outcome::Done)
}

#[cfg(not(debug_assertions))]
fn execute(r: Request) -> Result<Outcome, String> {
    use std::{
        ffi::OsString,
        os::windows::{ffi::OsStringExt, process::CommandExt},
        path::PathBuf,
        process::Command,
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut dir = [0u16; 1024];
    let len = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), 1024) } as usize;
    if len == 0 || len >= dir.len() {
        return Err("Could not locate the Windows system directory.".into());
    }
    let system = PathBuf::from(OsString::from_wide(&dir[..len]));
    let output = Command::new(system.join("shutdown.exe"))
        .current_dir(system)
        .args(r.args())
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| e.to_string())?;
    match output.status.code() {
        Some(0) => Ok(Outcome::Done),
        Some(1116) if r == Request::Abort => Ok(Outcome::NothingPending),
        Some(1190 | 1115) => Err(
            "Windows already has a shutdown pending. Cancel it before starting another timer."
                .into(),
        ),
        _ => Err(format!(
            "Windows could not complete the request ({}).\n{}{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        )),
    }
}

fn running() -> bool {
    EXTERNAL.get() || TIMER.with_borrow(|t| t.running())
}

// Compare event identities so our own request keeps its precise local countdown.
fn refresh(h: HWND) {
    let Some(event) = events::latest() else {
        return;
    };
    observe(h, event);
}
fn observe(h: HWND, event: events::Event) {
    let previous = LAST.replace(Some(event));
    if previous == Some(event) {
        return;
    }
    if event.pending
        && TIMER.with_borrow(|timer| timer.running())
        && previous.is_none_or(|last| !last.pending)
    {
        // The local scheduling command can finish just before its event is published.
        return;
    }
    if !event.pending && !running() {
        return;
    }
    TIMER.with_borrow_mut(|t| t.cancel());
    unsafe {
        KillTimer(h, 1);
    }
    EXTERNAL.set(event.pending);
    if event.pending {
        set(h, 106, "Windows");
        set(h, 107, "Pending");
        set(h, 116, "");
        set(h, 117, "Replace timer");
        set(h, 120, "Windows did not report the remaining time.");
    } else {
        set(h, 106, "Cancelled");
        set(h, 117, "Start timer");
        set(h, 120, "Minimize or close to send StayLit to the tray.");
        edit(h);
    }
    power(h, ON.get());
}
fn power(h: HWND, on: bool) {
    let active = running() || lock::active();
    let state = ES_CONTINUOUS
        | if on {
            ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else if active {
            ES_SYSTEM_REQUIRED
        } else {
            0
        };
    if unsafe { SetThreadExecutionState(state) } == 0 {
        error(h, "Windows could not change the sleep setting.");
        return;
    }
    ON.set(on);
    set(h, 103, if on { "On" } else { "Off" });
    set(
        h,
        102,
        if on {
            "Display and PC stay awake."
        } else if active {
            "PC stays awake. Display can sleep."
        } else {
            "Windows sleep settings apply."
        },
    );
    unsafe {
        InvalidateRect(GetDlgItem(h, 103), null(), 1);
    }
}
fn tick(h: HWND) {
    match TIMER.with_borrow_mut(|t| t.tick(unsafe { GetTickCount64() })) {
        Tick::Remaining(s) => set(h, 107, &clock(s)),
        Tick::Elapsed => {
            unsafe {
                KillTimer(h, 1);
            }
            set(h, 106, "Time elapsed");
            set(h, 117, "Start timer");
            power(h, ON.get());
            edit(h);
        }
        Tick::Idle => {}
    }
}
fn sync(h: HWND, source: i32) {
    if SYNC.replace(true) {
        return;
    }
    if source == 116 {
        let total = seconds(&text(h, 116)).unwrap_or(0);
        for (id, n) in PARTS
            .into_iter()
            .zip([total / 3600, total / 60 % 60, total % 60])
        {
            set(h, id, &n.to_string());
        }
    } else {
        let total = staylit::duration(PARTS.map(|i| text(h, i)));
        set(h, 116, &total.map(|v| v.to_string()).unwrap_or_default());
    }
    SYNC.set(false);
    edit(h);
}
fn edit(h: HWND) {
    unsafe {
        let value = seconds(&text(h, 116));
        if !running() {
            set(
                h,
                107,
                &value.map(clock).unwrap_or_else(|| "--:--:--".into()),
            );
        }
        if let Some(s) = value {
            SendDlgItemMessageW(
                h,
                114,
                TBM_SETPOS,
                1,
                ((s + 30) / 60).clamp(1, staylit::SLIDER_MINUTES) as isize,
            );
        }
        EnableWindow(GetDlgItem(h, 117), value.is_some() as i32);
        for id in BUTTONS {
            InvalidateRect(GetDlgItem(h, id), null(), 0);
        }
    }
}
fn action(h: HWND, cancel: bool) {
    unsafe {
        if !cancel && EXTERNAL.get() {
            if seconds(&text(h, 116)).is_none() {
                return;
            }
            if let Err(msg) = execute(Request::Abort) {
                error(h, &msg);
                return;
            }
            EXTERNAL.set(false);
        }
        let result = if cancel {
            TIMER.with_borrow_mut(|t| t.abort(execute)).map(|o| {
                if o == Outcome::Done {
                    "Cancelled"
                } else {
                    "None pending"
                }
            })
        } else {
            let Some(s) = seconds(&text(h, 116)) else {
                return;
            };
            TIMER
                .with_borrow_mut(|t| t.apply(GetTickCount64(), s, execute))
                .map(|_| "Time left")
        };
        if result.is_ok() {
            EXTERNAL.set(false);
        } else if EXTERNAL.get() {
            if let Err(msg) = result {
                error(h, &msg);
            }
            return;
        }
        if result.is_ok()
            && !cfg!(debug_assertions)
            && let Some(event) = events::latest()
        {
            LAST.set(Some(event));
        }
        let active = running();
        if active {
            SetTimer(h, 1, 250, None);
            tick(h);
        } else {
            KillTimer(h, 1);
            edit(h);
        }
        set(
            h,
            117,
            if active {
                "Apply changes"
            } else {
                "Start timer"
            },
        );
        set(
            h,
            120,
            if active {
                "Apply changes restarts the countdown."
            } else {
                "Minimize or close to send StayLit to the tray."
            },
        );
        power(h, ON.get());
        match result {
            Ok(label) => set(h, 106, label),
            Err(msg) => {
                set(h, 106, if active { "Time left" } else { "Check timer" });
                error(h, &msg);
            }
        }
    }
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                if cfg!(debug_assertions) {
                    SetWindowTextW(h, w!("StayLit - Simulation"));
                }
                let icon = LoadIconW(GetModuleHandleW(null()), 1usize as _);
                SendMessageW(h, WM_SETICON, ICON_BIG as usize, icon as isize);
                paint::fonts(h);
                paint::center_inputs(h);
                lock::init(h);
                tray::add(h);
                SendDlgItemMessageW(
                    h,
                    114,
                    TBM_SETRANGE,
                    1,
                    1 | ((staylit::SLIDER_MINUTES as isize) << 16),
                );
                SendDlgItemMessageW(h, 116, EM_SETLIMITTEXT, 9, 0);
                for id in PARTS {
                    SendDlgItemMessageW(h, id, EM_SETLIMITTEXT, 5, 0);
                }
                SendDlgItemMessageW(h, 114, TBM_SETPAGESIZE, 0, 60);
                set(h, 116, "3600");
                power(h, true);
                if !cfg!(debug_assertions) {
                    refresh(h);
                    SetTimer(h, 2, 3000, None);
                } else if std::env::var_os("STAYLIT_SIMULATE_PENDING").is_some() {
                    observe(
                        h,
                        events::Event {
                            record: 1,
                            pending: true,
                        },
                    );
                }
            }
            WM_PAINT => paint::fields(h),
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let dc = wp as HDC;
                SetBkColor(dc, paint::WHITE);
                SetTextColor(
                    dc,
                    match GetDlgCtrlID(lp as HWND) {
                        101 | 105 | 131 | 133 | 135 | 116 => paint::INK,
                        106 | 107 => paint::TEAL,
                        _ => paint::MUTED,
                    },
                );
                return GetStockObject(WHITE_BRUSH) as isize;
            }
            WM_DRAWITEM => paint::button(h, &*(lp as *const DRAWITEMSTRUCT)),
            WM_HSCROLL if lp as HWND == GetDlgItem(h, 141) => lock::slide(h),
            WM_HSCROLL => {
                let min = SendDlgItemMessageW(h, 114, TBM_GETPOS, 0, 0);
                set(h, 116, &(min * 60).to_string());
            }
            WM_COMMAND => match ((wp & 65535) as i32, (wp >> 16) as u32) {
                (143, BN_CLICKED) => lock::toggle(h),
                (103, BN_CLICKED) => power(h, !ON.get()),
                (id, BN_CLICKED) if BUTTONS.contains(&id) => {
                    if let Some(index) = BUTTONS.iter().position(|&n| n == id) {
                        set(h, 116, &PRESETS[index].to_string());
                    }
                }
                (id @ (116 | 131 | 133 | 135), EN_CHANGE) => sync(h, id),
                (id @ (116 | 131 | 133 | 135), EN_SETFOCUS | EN_KILLFOCUS) => {
                    InvalidateRect(h, null(), 0);
                    if wp >> 16 == EN_SETFOCUS as usize {
                        PostMessageW(GetDlgItem(h, id), EM_SETSEL, 0, -1);
                    }
                }
                (117, BN_CLICKED) => action(h, false),
                (118, BN_CLICKED) => action(h, true),
                (IDCANCEL, _) => {
                    SendMessageW(h, WM_CLOSE, 0, 0);
                }
                _ => return 0,
            },
            WM_TIMER if wp == 2 => refresh(h),
            WM_TIMER if wp == 3 => lock::tick(h),
            WM_TIMER => tick(h),
            WM_CLOSE => tray::hide(h),
            WM_SYSCOMMAND if (wp as u32 & 0xfff0) == SC_MINIMIZE => tray::hide(h),
            WM_SIZE if wp == SIZE_MINIMIZED as usize => tray::hide(h),
            tray::CALLBACK => tray::callback(h, lp as u32),
            WM_DESTROY => tray::remove(h),
            _ if tray::recreated(msg) => {
                if !tray::add(h) {
                    tray::restore(h);
                }
            }
            _ => return 0,
        }
        1
    }
}
fn main() {
    unsafe {
        let Some(_graphics) = paint::Engine::start() else {
            error(null_mut(), "Cannot start Windows graphics.");
            return;
        };
        let name = if cfg!(debug_assertions) {
            w!("Local\\StayLit.Simulation")
        } else {
            w!("Local\\StayLit.Desktop")
        };
        let lock = CreateMutexW(null(), 0, name);
        if lock.is_null() {
            error(null_mut(), "Could not start StayLit.");
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(
                w!("#32770"),
                if cfg!(debug_assertions) {
                    w!("StayLit - Simulation")
                } else {
                    w!("StayLit")
                },
            );
            if !h.is_null() {
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            }
            CloseHandle(lock);
            return;
        }
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        });
        let result = DialogBoxParamW(
            GetModuleHandleW(null()),
            100usize as _,
            null_mut(),
            Some(dialog),
            0,
        );
        if result == -1 {
            error(null_mut(), &std::io::Error::last_os_error().to_string());
        }
        SetThreadExecutionState(ES_CONTINUOUS);
        FONTS.with_borrow_mut(|v| {
            for f in v.drain(..) {
                DeleteObject(f);
            }
        });
        CloseHandle(lock);
    }
}
