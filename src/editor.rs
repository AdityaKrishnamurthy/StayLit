use super::*;
const SLIDERS: [i32; 2] = [141, 114];

pub fn init(h: HWND) {
    unsafe {
        for id in INPUTS {
            SendDlgItemMessageW(h, id, EM_SETLIMITTEXT, if id == 116 { 9 } else { 5 }, 0);
        }
        for i in [LOCK, POWER] {
            let id = SLIDERS[i];
            SendDlgItemMessageW(
                h,
                id,
                TBM_SETRANGE,
                1,
                1 | ((if i == LOCK { 152 } else { 1440 }) << 16),
            );
            SendDlgItemMessageW(h, id, TBM_SETPAGESIZE, 0, if i == LOCK { 5 } else { 60 });
            populate(h, i);
        }
    }
    SYNC.set(false);
}
fn at(i: usize) -> bool {
    PREF.get().at[i].is_some()
}

fn parsed(h: HWND, i: usize) -> Option<u32> {
    let fields = PARTS[i].map(|id| text(h, id));
    if !at(i) {
        return staylit::duration(fields);
    }
    if fields.iter().all(String::is_empty) {
        return None;
    }
    let [h, m, s] = fields.map(|v| {
        if v.is_empty() {
            Some(0)
        } else {
            v.parse::<u32>().ok()
        }
    });
    Some(h.filter(|v| *v < 24)? * 3600 + m.filter(|v| *v < 60)? * 60 + s.filter(|v| *v < 60)?)
}

pub fn duration(h: HWND, i: usize) -> Option<u32> {
    let n = parsed(h, i)?;
    if at(i) {
        platform::next_time(n).map(|v| v.0)
    } else {
        Some(n)
    }
}
fn populate(h: HWND, i: usize) {
    let p = PREF.get();
    let s = p.at[i].unwrap_or(p.duration[i]);
    let old = SYNC.replace(true);
    for (id, v) in PARTS[i].into_iter().zip([s / 3600, s / 60 % 60, s % 60]) {
        set(h, id, &format!("{v:02}"));
    }
    if i == POWER {
        set(h, 116, &s.to_string());
        unsafe {
            SendDlgItemMessageW(h, 116, EM_SETREADONLY, at(i) as usize, 0);
        }
    }
    SYNC.set(old);
    position(h, i);
}

fn position(h: HWND, i: usize) {
    let Some(s) = duration(h, i) else {
        return;
    };
    let mins = ((s + 30) / 60).clamp(1, 1440);
    let pos = if i == LOCK && mins > 60 {
        60 + (mins - 60 + 7) / 15
    } else {
        mins
    };
    unsafe {
        SendDlgItemMessageW(h, SLIDERS[i], TBM_SETPOS, 1, pos as isize);
    }
}
pub fn mode(h: HWND, i: usize, want_at: bool) {
    if at(i) == want_at {
        return;
    }
    change(|p| {
        if want_at {
            p.at[i] = platform::wall_after(p.duration[i]);
        } else {
            p.at[i] = None;
        }
    });
    populate(h, i);
    changed(h, i);
}
pub fn preset(h: HWND, i: usize, s: u32) {
    change(|p| {
        p.duration[i] = s;
        p.at[i] = None;
    });
    populate(h, i);
    changed(h, i);
}
pub fn slide(h: HWND, child: HWND) {
    let id = unsafe { GetDlgCtrlID(child) };
    let Some(i) = SLIDERS.iter().position(|&v| v == id) else {
        return;
    };
    let pos = unsafe { SendDlgItemMessageW(h, id, TBM_GETPOS, 0, 0) } as u32;
    let minutes = if i == LOCK && pos > 60 {
        60 + (pos - 60) * 15
    } else {
        pos
    };
    if at(i) {
        change(|p| p.at[i] = platform::wall_after(minutes * 60));
        populate(h, i);
        changed(h, i);
    } else {
        preset(h, i, minutes * 60);
    }
}

pub fn edited(h: HWND, id: i32) {
    let i = if PARTS[LOCK].contains(&id) {
        LOCK
    } else {
        POWER
    };
    SYNC.set(true);
    if id == 116 && !at(i) {
        let value = seconds(&text(h, 116));
        let s = value.unwrap_or_default();
        for (control, val) in PARTS[i].into_iter().zip([s / 3600, s / 60 % 60, s % 60]) {
            set(h, control, &format!("{val:02}"));
        }
    } else if i == POWER && !at(i) {
        set(
            h,
            116,
            &parsed(h, i).map(|v| v.to_string()).unwrap_or_default(),
        );
    }
    if let Some(value) = parsed(h, i) {
        change(|p| {
            if p.at[i].is_some() {
                p.at[i] = Some(value)
            } else {
                p.duration[i] = value
            }
        });
    }
    SYNC.set(false);
    position(h, i);
    changed(h, i);
}
pub fn changed(h: HWND, i: usize) {
    if i == POWER && !timer(i).busy() {
        STATUS.set("Ready");
    }
    dirty(i, timer(i).busy());
    render(h);
}
pub fn choose(h: HWND, a: Action) {
    change(|p| p.action = a);
    changed(h, POWER);
}

fn clock_label(h: HWND, i: usize) -> String {
    let Some(s) = parsed(h, i) else {
        return "Invalid time".into();
    };
    match platform::next_time(s) {
        Some((_, tomorrow)) => format!(
            "{} {}",
            if tomorrow { "Tomorrow" } else { "Today" },
            &clock(s)[..5]
        ),
        None => "Invalid time".into(),
    }
}
pub fn countdowns(h: HWND) {
    let n = now();
    let t = timer(LOCK);
    let p = timer(POWER);
    let lock_label = if let Some(s) = t.remaining(n) {
        clock(s)
    } else if at(LOCK) {
        clock_label(h, LOCK)
    } else {
        parsed(h, LOCK)
            .map(clock)
            .unwrap_or_else(|| "--:--:--".into())
    };
    set(h, 142, &lock_label);
    let value = if p.external() {
        "Pending".into()
    } else if let Some(s) = p.remaining(n) {
        clock(s)
    } else {
        parsed(h, POWER)
            .map(clock)
            .unwrap_or_else(|| "--:--:--".into())
    };
    set(h, 107, &value);
    if at(POWER) {
        SYNC.set(true);
        set(
            h,
            116,
            &duration(h, POWER)
                .map(|v| v.to_string())
                .unwrap_or_default(),
        );
        SYNC.set(false);
    }
    let caption = if p.busy() && DIRTY.get()[POWER] {
        let draft = if at(POWER) {
            clock_label(h, POWER)
        } else {
            parsed(h, POWER)
                .map(clock)
                .unwrap_or_else(|| "invalid time".into())
        };
        format!(
            "New {} timer · {} · Apply to restart",
            PREF.get().action.name().to_lowercase(),
            draft
        )
    } else if p.external() {
        "Windows did not report a remaining time.".into()
    } else if p.paused() {
        format!("{} paused · Resume to continue", p.action.name())
    } else if p.active() {
        let target = platform::deadline(p, n).map(clock).unwrap_or_default();
        format!("{} at {target} · Local time", p.action.name())
    } else if at(POWER) {
        format!("{} · 24-hour clock", clock_label(h, POWER))
    } else if parsed(h, POWER).is_none() {
        "Enter a duration greater than zero.".into()
    } else {
        "Hours  ·  Minutes  ·  Seconds".into()
    };
    set(h, 108, &caption);
}
pub fn render(h: HWND) {
    let p = PREF.get();
    set(h, 105, p.action.name());
    let t = timer(POWER);
    set(
        h,
        106,
        if t.external() {
            "Windows"
        } else if t.paused() {
            "Paused"
        } else if t.active() {
            "Time left"
        } else {
            STATUS.get()
        },
    );
    let l = timer(LOCK);
    set(
        h,
        140,
        if l.paused() {
            "Lock paused"
        } else if l.active() {
            "Lock in"
        } else {
            "Screen lock"
        },
    );
    for i in [LOCK, POWER] {
        let t = timer(i);
        let [start, pause, cancel] = if i == LOCK {
            [143, 148, 149]
        } else {
            [117, 125, 118]
        };
        let caption = if t.busy() {
            if t.external() {
                "Replace timer"
            } else if DIRTY.get()[i] {
                if i == LOCK { "Apply" } else { "Apply changes" }
            } else {
                "Restart timer"
            }
        } else if i == LOCK {
            "Start lock"
        } else {
            match p.action {
                Action::Shutdown => "Start shutdown",
                Action::Restart => "Start restart timer",
                Action::Sleep => "Start sleep timer",
                Action::Hibernate => "Start hibernation",
                _ => "Start timer",
            }
        };
        set(h, start, caption);
        set(h, pause, if t.paused() { "Resume" } else { "Pause" });
        enabled(h, start, duration(h, i).is_some());
        enabled(h, pause, t.busy() && !t.external());
        enabled(h, cancel, t.busy() || i == POWER);
    }
    set(
        h,
        115,
        if at(POWER) {
            "Delay (sec)"
        } else {
            "Total seconds"
        },
    );
    set(
        h,
        119,
        if p.action.windows() || t.system() {
            "Save work. Windows will close open apps."
        } else {
            "StayLit must remain open or in the tray."
        },
    );
    for id in BUTTONS
        .into_iter()
        .chain(144..=147)
        .chain([150, 151, 162, 163, 105, 143, 117, 148, 149, 125, 118])
    {
        invalidate(h, id);
    }
    countdowns(h);
}
