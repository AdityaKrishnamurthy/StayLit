#![windows_subsystem = "windows"]
use staylit::{Action, Backend, Countdown, Failure, PRESETS, Request, clock, seconds};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Power::*, Threading::CreateMutexW},
        UI::{
            Controls::*,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{EnableWindow, GetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
mod dialogs;
mod editor;
mod events;
mod paint;
mod platform;
mod preferences;
mod tray;
use platform::{Windows, now};
use preferences::Prefs;
const LOCK: usize = 0;
const POWER: usize = 1;
const BUTTONS: [i32; 6] = [110, 111, 112, 113, 121, 122];
const LOCK_PRESETS: [u32; 4] = [300, 900, 1800, 3600];
const PARTS: [[i32; 3]; 2] = [[152, 153, 154], [131, 133, 135]];
const INPUTS: [i32; 7] = [152, 153, 154, 131, 133, 135, 116];
const TBM_GETPOS: u32 = WM_USER;
const RESTART: u32 = WM_APP + 43;

thread_local! {
    static PREF:Cell<Prefs>=Cell::new(Prefs::default());
    static TIMERS:Cell<[Countdown;2]>=Cell::new([Countdown::new(Action::Lock),Countdown::new(Action::Shutdown)]);
    static WARN:Cell<[u32;2]>=const{Cell::new([0,0])};
    static LAST:Cell<events::Watch>=Cell::default();
    static SYNC:Cell<bool>=const{Cell::new(true)};
    static DIRTY:Cell<[bool;2]>=const{Cell::new([false;2])};
    static SAVE_AT:Cell<u64>=const{Cell::new(0)};
    static PROTECTED:Cell<bool>=const{Cell::new(false)};
    static POWER_FLAGS:Cell<Option<(bool,bool)>>=const{Cell::new(None)};
    static STATUS:Cell<&'static str>=const{Cell::new("Ready")};
    static FONTS:RefCell<Vec<HFONT>>=const{RefCell::new(Vec::new())};
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn text(h: HWND, id: i32) -> String {
    unsafe {
        let mut buf = [0; 256];
        let n = GetDlgItemTextW(h, id, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..n as usize])
    }
}
fn invalidate(h: HWND, id: i32) {
    unsafe {
        let control = GetDlgItem(h, id);
        if !control.is_null() {
            InvalidateRect(control, null(), 0);
        }
    }
}
fn set(h: HWND, id: i32, s: &str) {
    if text(h, id) != s {
        unsafe {
            SetDlgItemTextW(h, id, wide(s).as_ptr());
        }
        invalidate(h, id);
    }
}
fn enabled(h: HWND, id: i32, on: bool) {
    unsafe {
        let child = GetDlgItem(h, id);
        if !child.is_null() {
            EnableWindow(child, on as i32);
        }
    }
}
fn error(h: HWND, s: &str) {
    unsafe {
        MessageBoxW(h, wide(s).as_ptr(), w!("StayLit"), MB_ICONERROR);
    }
}
fn change(f: impl FnOnce(&mut Prefs)) {
    let mut p = PREF.get();
    f(&mut p);
    if p != PREF.get() {
        PREF.set(p);
        SAVE_AT.set(now() + 450);
    }
}
fn flush(h: HWND) {
    if SAVE_AT.replace(0) > 0
        && let Err(e) = PREF.get().save()
    {
        error(h, &format!("Could not save preferences. {}", e));
    }
}
fn timer(index: usize) -> Countdown {
    TIMERS.get()[index]
}
fn save_timer(index: usize, t: Countdown) {
    let mut pair = TIMERS.get();
    pair[index] = t;
    TIMERS.set(pair);
}
fn dirty(i: usize, value: bool) {
    let mut d = DIRTY.get();
    d[i] = value;
    DIRTY.set(d);
}
fn power(h: HWND) {
    let p = PREF.get();
    let charge = platform::battery();
    let guarded = p.protected(charge);
    PROTECTED.set(guarded);
    let keep = p.keep && !guarded;
    let awake = !guarded && TIMERS.get().iter().any(|t| t.active());
    let flags = (keep, awake);
    if POWER_FLAGS.get() != Some(flags) {
        if !platform::request(keep, awake) {
            set(h, 102, "Windows declined the wake request.");
            return;
        }
        POWER_FLAGS.set(Some(flags));
    }
    set(h, 103, if keep { "On" } else { "Off" });
    set(
        h,
        102,
        if guarded {
            "Low battery. Wake requests suspended."
        } else if keep {
            "Display and PC stay awake."
        } else if awake {
            "PC stays awake. Display can sleep."
        } else {
            "Windows sleep settings apply."
        },
    );
    invalidate(h, 103);
}
fn toggle_keep(h: HWND) {
    if PROTECTED.get() {
        dialogs::settings(h);
        return;
    }
    change(|p| p.keep = !p.keep);
    power(h);
    tray::update(h);
}

fn refresh(h: HWND) {
    if cfg!(debug_assertions) {
        return;
    }
    let Some(e) = events::latest() else {
        return;
    };
    let mut watch = LAST.get();
    let mut t = timer(POWER);
    let changed = watch.observe(e, t.key(), now());
    LAST.set(watch);
    if !changed {
        return;
    }
    if e.pending {
        t.mark_external();
        STATUS.set("Pending");
    } else if t.system() {
        t.clear();
        STATUS.set("Cancelled");
    } else {
        return;
    }
    save_timer(POWER, t);
    reset_warning(POWER);
    update(h);
}
fn reset_warning(i: usize) {
    dialogs::dismiss(i);
    let mut thresholds = WARN.get();
    let t = timer(i);
    let s = t.remaining(now()).unwrap_or(0);
    thresholds[i] = if t.active() && s >= 5 {
        (s / 2).min(60)
    } else {
        0
    };
    WARN.set(thresholds);
}
#[derive(Clone, Copy)]
enum Operation {
    Start,
    Pause,
    Cancel,
    Snooze,
}
fn operate(h: HWND, i: usize, op: Operation) {
    let old = timer(i);
    let mut t = old;
    let action = if i == LOCK {
        Action::Lock
    } else {
        PREF.get().action
    };
    let result = match op {
        Operation::Start => {
            let Some(s) = editor::duration(h, i) else {
                error(h, "Enter a valid time first.");
                return;
            };
            if !platform::supported(action) {
                error(
                    h,
                    "That power action is unavailable on this PC. Choose another action.",
                );
                return;
            }
            t.apply(&mut Windows, action, s)
        }
        Operation::Pause => t.pause_or_resume(&mut Windows),
        Operation::Cancel => t.cancel(&mut Windows, i == POWER && (!t.busy() || t.external())),
        Operation::Snooze => t.snooze(&mut Windows),
    };
    if old != t || result.is_ok() {
        save_timer(i, t);
        if i == POWER {
            STATUS.set(if result.is_err() {
                "Check timer"
            } else if t.busy() {
                "Running"
            } else {
                "Cancelled"
            });
            let mut watch = LAST.get();
            watch.expect(t.key(), now());
            if !cfg!(debug_assertions)
                && let Some(e) = events::latest()
                && ((!t.system() && !e.pending) || (e.pending && e.key == t.key()))
            {
                watch.last = Some(e);
                watch.awaiting = None;
            }
            LAST.set(watch);
        }
        if result.is_ok() && matches!(op, Operation::Start | Operation::Cancel) {
            dirty(i, false);
        }
        reset_warning(i);
        update(h);
    }
    if let Err(reason) = result {
        error(h, &reason);
    }
}
fn cancel_all(h: HWND, exit: bool) {
    let mut t = timer(POWER);
    if let Err(reason) = t.cancel(&mut Windows, true) {
        tray::restore(h);
        error(
            h,
            &format!(
                "StayLit is still running. Windows could not confirm cancellation.\n\n{reason}"
            ),
        );
        return;
    }
    save_timer(POWER, t);
    save_timer(LOCK, Countdown::new(Action::Lock));
    for i in [LOCK, POWER] {
        reset_warning(i);
        dirty(i, false);
    }
    STATUS.set("Cancelled");
    if !cfg!(debug_assertions) {
        LAST.set(events::Watch {
            last: events::latest().filter(|e| !e.pending),
            ..Default::default()
        });
    }
    if exit {
        unsafe {
            EndDialog(h, 0);
        }
    } else {
        change(|p| p.keep = false);
        update(h);
    }
}
fn update(h: HWND) {
    power(h);
    editor::render(h);
    tray::update(h);
}
fn tick(h: HWND) {
    let n = now();
    if SAVE_AT.get() != 0 && SAVE_AT.get() <= n {
        flush(h);
    }
    for i in [LOCK, POWER] {
        let mut t = timer(i);
        if let Some(action) = t.elapsed(n) {
            save_timer(i, t);
            reset_warning(i);
            if i == POWER {
                STATUS.set("Time elapsed");
            }
            update(h);
            if let Err(reason) = platform::finish(action) {
                error(h, &format!("{} could not run.\n{reason}", action.name()));
            }
        } else if let Some(left) = t.remaining(n) {
            let mut warn = WARN.get();
            if warn[i] > 0 && left <= warn[i] {
                warn[i] = 0;
                WARN.set(warn);
                if PREF.get().notify {
                    dialogs::warn(h, i);
                }
            }
        }
    }
    editor::countdowns(h);
    dialogs::countdowns();
}
fn clicked(h: HWND, id: i32) {
    match id {
        103 => toggle_keep(h),
        160 => dialogs::theme_menu(h),
        161 => dialogs::settings(h),
        105 => dialogs::action_menu(h),
        120 => cancel_all(h, false),
        143 => operate(h, LOCK, Operation::Start),
        148 => operate(h, LOCK, Operation::Pause),
        149 => operate(h, LOCK, Operation::Cancel),
        117 => operate(h, POWER, Operation::Start),
        125 => operate(h, POWER, Operation::Pause),
        118 => operate(h, POWER, Operation::Cancel),
        150 | 151 => editor::mode(h, LOCK, id == 151),
        162 | 163 => editor::mode(h, POWER, id == 163),
        144..=147 => editor::preset(h, LOCK, LOCK_PRESETS[(id - 144) as usize]),
        _ => {
            if let Some(j) = BUTTONS.iter().position(|&b| b == id) {
                editor::preset(h, POWER, PRESETS[j]);
            }
        }
    }
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        if let Some(result) = paint::message(h, msg, wp, lp) {
            return result;
        }
        match msg {
            WM_INITDIALOG => {
                if cfg!(debug_assertions) {
                    SetWindowTextW(h, w!("StayLit - Simulation"));
                }
                let icon = LoadIconW(GetModuleHandleW(null()), 1usize as _);
                SendMessageW(h, WM_SETICON, ICON_BIG as usize, icon as isize);
                PREF.set(Prefs::load());
                paint::init(h);
                editor::init(h);
                tray::add(h);
                refresh(h);
                update(h);
                SetTimer(h, 1, 250, None);
                SetTimer(h, 2, 3000, None);
                SetTimer(h, 3, 1000, None);
            }
            WM_TIMER if wp == 1 => tick(h),
            WM_TIMER if wp == 2 => {
                refresh(h);
                power(h);
            }
            WM_TIMER if wp == 3 => tray::update(h),
            WM_POWERBROADCAST => power(h),
            WM_SETTINGCHANGE | WM_THEMECHANGED => {
                if PREF.get().theme == 0 {
                    paint::theme(h);
                }
            }
            WM_HSCROLL if !SYNC.get() => editor::slide(h, lp as HWND),
            WM_COMMAND => match ((wp & 65535) as i32, (wp >> 16) as u32) {
                (IDCANCEL, _) => tray::hide(h),
                (id, BN_CLICKED) => clicked(h, id),
                (id, EN_CHANGE) if INPUTS.contains(&id) && !SYNC.get() => editor::edited(h, id),
                (id, EN_SETFOCUS | EN_KILLFOCUS) if INPUTS.contains(&id) => {
                    InvalidateRect(h, null(), 0);
                    if wp >> 16 == EN_SETFOCUS as usize {
                        PostMessageW(GetDlgItem(h, id), EM_SETSEL, 0, -1);
                    }
                }
                _ => return 0,
            },
            WM_CLOSE => tray::hide(h),
            WM_SYSCOMMAND if (wp as u32 & 0xfff0) == SC_MINIMIZE => tray::hide(h),
            WM_SIZE if wp == SIZE_MINIMIZED as usize => tray::hide(h),
            #[cfg(debug_assertions)]
            x if x == WM_APP + 55 => tray::simulate(h, wp as i32),
            tray::CALLBACK => tray::callback(h, lp as u32),
            RESTART => dialogs::restart(h),
            WM_DESTROY => {
                for i in [LOCK, POWER] {
                    dialogs::dismiss(i);
                }
                tray::remove(h);
                flush(h);
            }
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
            w!("Local\\StayLit.Simulation2")
        } else {
            w!("Local\\StayLit.Desktop")
        };
        let restarting = std::env::args().nth(1).as_deref() == Some("--restart-elevated");
        let mut retries = if restarting { 120 } else { 0 };
        let lock = loop {
            let handle = CreateMutexW(null(), 0, name);
            if handle.is_null() {
                error(null_mut(), "Could not start StayLit.");
                return;
            }
            if GetLastError() != ERROR_ALREADY_EXISTS {
                break handle;
            }
            CloseHandle(handle);
            if retries > 0 {
                retries -= 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
                continue;
            }
            let h = FindWindowW(
                w!("#32770"),
                if cfg!(debug_assertions) {
                    w!("StayLit - Simulation")
                } else {
                    w!("StayLit")
                },
            );
            if !h.is_null() {
                tray::restore(h);
            }
            return;
        };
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
        platform::request(false, false);
        FONTS.with_borrow_mut(|v| {
            for f in v.drain(..) {
                DeleteObject(f);
            }
        });
        CloseHandle(lock);
    }
}
