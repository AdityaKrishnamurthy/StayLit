//! The simulation executable never changes power state, launches processes,
//! reads live timers or writes preferences.
use super::*;
use windows_sys::Win32::System::{SystemInformation::*, Time::*};

pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}
pub struct Windows;
impl Backend for Windows {
    fn now(&self) -> u64 {
        now()
    }
    fn wait(&mut self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    fn key(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros() as u64
    }
    #[cfg(debug_assertions)]
    fn send(&mut self, _: Request) -> Result<(), Failure> {
        Ok(())
    }
    #[cfg(not(debug_assertions))]
    fn send(&mut self, r: Request) -> Result<(), Failure> {
        use std::{
            ffi::OsString,
            os::windows::{ffi::OsStringExt, process::CommandExt},
            path::PathBuf,
            process::Command,
        };
        let mut dir = [0u16; 1024];
        let n = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), 1024) } as usize;
        if n == 0 || n >= dir.len() {
            return Err(Failure::Other(
                "Could not locate the Windows system folder.".into(),
            ));
        }
        let system = PathBuf::from(OsString::from_wide(&dir[..n]));
        let out = Command::new(system.join("shutdown.exe"))
            .current_dir(system)
            .args(r.args())
            .creation_flags(0x08000000)
            .output()
            .map_err(|e| Failure::Other(e.to_string()))?;
        match out.status.code() {
            Some(0) => Ok(()),
            Some(1116) if r == Request::Abort => Ok(()),
            Some(1190 | 1115) if r != Request::Abort => Err(Failure::Busy),
            Some(5 | 1314) => Err(Failure::Other(
                "Windows denied permission. Try Restart as administrator in Settings.".into(),
            )),
            _ => Err(Failure::Other(format!(
                "Windows returned {}.\n{}{}",
                out.status,
                String::from_utf8_lossy(&out.stderr),
                String::from_utf8_lossy(&out.stdout)
            ))),
        }
    }
}

pub fn supported(a: Action) -> bool {
    if cfg!(debug_assertions) {
        return true;
    }
    unsafe {
        match a {
            Action::Sleep => IsPwrSuspendAllowed(),
            Action::Hibernate => IsPwrHibernateAllowed(),
            _ => true,
        }
    }
}

#[cfg(not(debug_assertions))]
fn suspend(hibernate: bool) -> Result<(), String> {
    use windows_sys::Win32::{Security::*, System::Threading::*};
    unsafe {
        let mut token = null_mut();
        let mut privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            ..Default::default()
        };
        privileges.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        if LookupPrivilegeValueW(null(), SE_SHUTDOWN_NAME, &mut privileges.Privileges[0].Luid) == 0
            || OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                &mut token,
            ) == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut prev = TOKEN_PRIVILEGES::default();
        let mut size = 0;
        if AdjustTokenPrivileges(
            token,
            0,
            &privileges,
            size_of::<TOKEN_PRIVILEGES>() as u32,
            &mut prev,
            &mut size,
        ) == 0
            || GetLastError() == ERROR_NOT_ALL_ASSIGNED
        {
            CloseHandle(token);
            return Err(
                "Windows denied permission to suspend. Try Restart as administrator in Settings."
                    .into(),
            );
        }
        let ok = SetSuspendState(hibernate, false, false);
        let err = std::io::Error::last_os_error();
        AdjustTokenPrivileges(token, 0, &prev, 0, null_mut(), null_mut());
        CloseHandle(token);
        if ok { Ok(()) } else { Err(err.to_string()) }
    }
}
#[cfg(not(debug_assertions))]
pub fn finish(action: Action) -> Result<(), String> {
    match action {
        Action::Lock if unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation() } == 0 => {
            Err(std::io::Error::last_os_error().to_string())
        }
        Action::Sleep | Action::Hibernate => suspend(action == Action::Hibernate),
        // Windows already owns shutdown and restart. Never issue a second command.
        _ => Ok(()),
    }
}
#[cfg(debug_assertions)]
pub fn finish(_: Action) -> Result<(), String> {
    Ok(())
}

pub fn request(keep: bool, awake: bool) -> bool {
    let flags = ES_CONTINUOUS
        | if keep {
            ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else if awake {
            ES_SYSTEM_REQUIRED
        } else {
            0
        };
    cfg!(debug_assertions) || unsafe { SetThreadExecutionState(flags) != 0 }
}
pub fn battery() -> Option<u8> {
    if cfg!(debug_assertions) {
        return std::env::var("STAYLIT_TEST_BATTERY").ok()?.parse().ok();
    }
    let mut info = SYSTEM_POWER_STATUS::default();
    (unsafe { GetSystemPowerStatus(&mut info) != 0 }
        && info.ACLineStatus == 0
        && info.BatteryLifePercent <= 100
        && info.BatteryFlag & 128 == 0)
        .then_some(info.BatteryLifePercent)
}

pub fn dark() -> bool {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let mut result = 1u32;
        let mut len = 4;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut result as *mut u32).cast(),
            &mut len,
        );
        result == 0
    }
}

const DAY: u64 = 86_400 * 10_000_000;
fn ticks(s: &SYSTEMTIME) -> Option<u64> {
    let mut f = FILETIME::default();
    (unsafe { SystemTimeToFileTime(s, &mut f) } != 0)
        .then_some(((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64)
}
fn date(n: u64) -> Option<SYSTEMTIME> {
    let f = FILETIME {
        dwHighDateTime: (n >> 32) as u32,
        dwLowDateTime: n as u32,
    };
    let mut s = SYSTEMTIME::default();
    (unsafe { FileTimeToSystemTime(&f, &mut s) } != 0).then_some(s)
}
fn local(utc: &SYSTEMTIME) -> Option<SYSTEMTIME> {
    let mut result = SYSTEMTIME::default();
    (unsafe { SystemTimeToTzSpecificLocalTime(null(), utc, &mut result) } != 0).then_some(result)
}
fn time(s: &SYSTEMTIME) -> u32 {
    s.wHour as u32 * 3600 + s.wMinute as u32 * 60 + s.wSecond as u32
}
fn utc_now() -> SYSTEMTIME {
    let mut s = SYSTEMTIME::default();
    unsafe {
        GetSystemTime(&mut s);
    }
    s
}
pub fn deadline(t: Countdown, n: u64) -> Option<u32> {
    Some(time(&local(&date(
        ticks(&utc_now())? + t.remaining_ms(n)? * 10_000,
    )?)?))
}
pub fn wall_after(seconds: u32) -> Option<u32> {
    Some(time(&local(&date(
        ticks(&utc_now())? + seconds as u64 * 10_000_000,
    )?)?))
}
// Convert local wall time through Windows so midnight and daylight-saving
// transitions are handled on the calendar, not as a fixed 24-hour duration.
pub fn next_time(at: u32) -> Option<(u32, bool)> {
    if at >= 86400 {
        return None;
    }
    let now = utc_now();
    let here = local(&now)?;
    let tomorrow = at <= time(&here);
    let mut target = date(ticks(&here)? + if tomorrow { DAY } else { 0 })?;
    target.wHour = (at / 3600) as u16;
    target.wMinute = (at / 60 % 60) as u16;
    target.wSecond = (at % 60) as u16;
    target.wMilliseconds = 0;
    let mut utc = SYSTEMTIME::default();
    if unsafe { TzSpecificLocalTimeToSystemTime(null(), &target, &mut utc) } == 0
        || time(&local(&utc)?) != at
    {
        return None;
    }
    let seconds = ticks(&utc)?.checked_sub(ticks(&now)?)?.div_ceil(10_000_000) as u32;
    (seconds > 0).then_some((seconds, tomorrow))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_clock_roundtrip() {
        let (s, _) = next_time(wall_after(90).unwrap()).unwrap();
        assert!((88..=91).contains(&s));
        assert_eq!(next_time(86400), None);
    }
}
