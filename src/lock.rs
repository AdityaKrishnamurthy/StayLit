use super::*;

const TIMER_ID: usize = 3;
const SLIDER: i32 = 141;
const BUTTON: i32 = 143;
const MAX_POSITION: isize = 152; // 60 one-minute steps, then quarter hours up to 24 h.
thread_local! {static LOCK:RefCell<Timer>=RefCell::default();}

pub fn active() -> bool {
    LOCK.with_borrow(Timer::running)
}

pub fn init(h: HWND) {
    unsafe {
        SendDlgItemMessageW(h, SLIDER, TBM_SETRANGE, 1, 1 | (MAX_POSITION << 16));
        SendDlgItemMessageW(h, SLIDER, TBM_SETPAGESIZE, 0, 5);
        SendDlgItemMessageW(h, SLIDER, TBM_SETPOS, 1, 30);
    }
}

fn minutes(position: u32) -> u32 {
    position.min(60) + position.saturating_sub(60) * 15
}

fn selection(h: HWND) -> u32 {
    minutes(unsafe { SendDlgItemMessageW(h, SLIDER, TBM_GETPOS, 0, 0) } as u32)
}

pub fn preview(h: HWND) {
    let m = selection(h);
    let label = if m < 60 {
        format!("{m} min")
    } else if m.is_multiple_of(60) {
        format!("{} hr", m / 60)
    } else {
        format!("{}h {}m", m / 60, m % 60)
    };
    set(h, 142, &label);
}

fn reset(h: HWND) {
    unsafe {
        KillTimer(h, TIMER_ID);
    }
    LOCK.with_borrow_mut(Timer::cancel);
    set(h, 140, "Lock after");
    set(h, BUTTON, "Start lock");
    preview(h);
    power(h, ON.get());
}

pub fn toggle(h: HWND) {
    if active() {
        reset(h);
        return;
    }
    if unsafe { SetTimer(h, TIMER_ID, 250, None) } == 0 {
        error(h, "Could not start the lock timer.");
        return;
    }
    set(h, 140, "Lock in");
    set(h, BUTTON, "Cancel lock");
    restart(h);
    power(h, ON.get());
}

fn restart(h: HWND) {
    let duration = selection(h) * 60;
    let now = unsafe { GetTickCount64() };
    LOCK.with_borrow_mut(|timer| {
        timer.cancel();
        timer.start(now, duration);
    });
    set(h, 142, &clock(duration));
}

pub fn slide(h: HWND) {
    if active() {
        restart(h);
    } else {
        preview(h);
    }
}

pub fn tick(h: HWND) {
    let now = unsafe { GetTickCount64() };
    match LOCK.with_borrow_mut(|timer| timer.tick(now)) {
        Tick::Remaining(s) => set(h, 142, &clock(s)),
        Tick::Elapsed => {
            reset(h);
            #[cfg(not(debug_assertions))]
            if unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation() } == 0 {
                error(
                    h,
                    &format!(
                        "Windows could not lock the PC. {}",
                        std::io::Error::last_os_error()
                    ),
                );
            }
        }
        Tick::Idle => {}
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lock_and_shutdown_are_independent() {
        let mut lock = Timer::default();
        let mut shutdown = Timer::default();
        assert_eq!(minutes(MAX_POSITION as u32), 1440);
        assert!(lock.start(0, minutes(30) * 60));
        assert!(shutdown.start(0, 7200));
        assert_eq!(lock.tick(1_800_000), Tick::Elapsed);
        assert_eq!(lock.tick(1_801_000), Tick::Idle);
        assert_eq!(shutdown.tick(1_800_000), Tick::Remaining(5400));
    }
}
