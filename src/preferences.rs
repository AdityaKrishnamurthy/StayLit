use super::*;
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub theme: u8, // 0 follows Windows, 1 light, 2 dark
    pub keep: bool,
    pub battery: bool,
    pub threshold: u8,
    pub notify: bool,
    pub duration: [u32; 2],
    pub at: [Option<u32>; 2],
    pub action: Action,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: 0,
            keep: true,
            battery: true,
            threshold: 20,
            notify: true,
            duration: [1800, 3600],
            at: [None, None],
            action: Action::Shutdown,
        }
    }
}
impl Prefs {
    pub fn protected(self, charge: Option<u8>) -> bool {
        self.battery && charge.is_some_and(|n| n <= self.threshold)
    }
    fn parse(body: &str) -> Self {
        let mut p = Self::default();
        for line in body.lines() {
            let Some((key, raw)) = line.split_once('=') else {
                continue;
            };
            let Ok(n) = raw.parse::<u32>() else {
                continue;
            };
            match key {
                "theme" if n <= 2 => p.theme = n as u8,
                "keep" if n <= 1 => p.keep = n != 0,
                "battery" if n <= 1 => p.battery = n != 0,
                "percent" if (1..=100).contains(&n) => p.threshold = n as u8,
                "notify" if n <= 1 => p.notify = n != 0,
                "lock" | "power" if (1..=staylit::MAX_SECONDS).contains(&n) => {
                    p.duration[usize::from(key == "power")] = n
                }
                "lock_at" | "power_at" if n < 86400 => {
                    p.at[usize::from(key == "power_at")] = Some(n)
                }
                "action" if n < 4 => p.action = Action::POWER[n as usize],
                _ => {}
            }
        }
        p
    }
    fn encode(self) -> String {
        let action = Action::POWER
            .iter()
            .position(|a| *a == self.action)
            .unwrap_or_default();
        format!(
            "theme={}\nkeep={}\nbattery={}\npercent={}\nnotify={}\nlock={}\npower={}\nlock_at={}\npower_at={}\naction={action}\n",
            self.theme,
            self.keep as u8,
            self.battery as u8,
            self.threshold,
            self.notify as u8,
            self.duration[0],
            self.duration[1],
            self.at[0].unwrap_or(86400),
            self.at[1].unwrap_or(86400)
        )
    }
    fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("StayLit")
                .join("preferences.ini"),
        )
    }
    pub fn load() -> Self {
        if cfg!(debug_assertions) {
            return Self::default();
        }
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|s| Self::parse(&s))
            .unwrap_or_default()
    }
    pub fn save(self) -> std::io::Result<()> {
        if cfg!(debug_assertions) {
            return Ok(());
        }
        let path =
            Self::path().ok_or_else(|| std::io::Error::other("Missing LocalAppData folder"))?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, self.encode())?;
        fs::rename(tmp, path)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_are_data_only() {
        let p = Prefs {
            theme: 2,
            action: Action::Sleep,
            at: [Some(0), Some(5400)],
            ..Prefs::default()
        };
        assert_eq!(Prefs::parse(&p.encode()), p);
        assert_eq!(
            Prefs::parse("power=0\npercent=999\naction=8\nstart=1"),
            Prefs::default()
        );
    }
    #[test]
    fn configured_cutoff() {
        let p = Prefs {
            threshold: 35,
            ..Prefs::default()
        };
        assert!(p.protected(Some(35)));
        assert!(!p.protected(Some(36)));
        assert!(!p.protected(None));
        assert!(
            !Prefs {
                battery: false,
                ..p
            }
            .protected(Some(5))
        );
    }
}
