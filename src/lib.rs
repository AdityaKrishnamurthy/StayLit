#![forbid(unsafe_code)]

pub const MAX_SECONDS: u32 = 315_360_000;
pub const PRESETS: [u32; 4] = [900, 1800, 3600, 7200];
pub const SHUTDOWN_ARGS: [&str; 4] = ["/s", "/f", "/t", "0"];

pub fn seconds(input: &str) -> Option<u32> {
    input
        .trim()
        .parse()
        .ok()
        .filter(|v| (1..=MAX_SECONDS).contains(v))
}

pub fn clock(seconds: u32) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[derive(Debug, PartialEq)]
pub enum Tick {
    Idle,
    Remaining(u32),
    Shutdown,
}

#[derive(Default)]
pub struct Timer {
    end_ms: Option<u64>,
}

impl Timer {
    pub fn start(&mut self, now_ms: u64, seconds: u32) -> bool {
        if self.running() || !(1..=MAX_SECONDS).contains(&seconds) {
            return false;
        }
        self.end_ms = now_ms.checked_add(u64::from(seconds) * 1000);
        self.running()
    }

    pub fn cancel(&mut self) {
        self.end_ms = None;
    }

    pub fn running(&self) -> bool {
        self.end_ms.is_some()
    }

    pub fn tick(&mut self, now_ms: u64) -> Tick {
        match self.end_ms {
            None => Tick::Idle,
            Some(end) if now_ms >= end => {
                self.cancel();
                Tick::Shutdown
            }
            Some(end) => Tick::Remaining((end - now_ms).div_ceil(1000) as u32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_limits() {
        for v in ["", "0", "-1", "1.5", "315360001", "4294967296", "60s"] {
            assert_eq!(seconds(v), None);
        }
        assert_eq!(seconds("1"), Some(1));
        assert_eq!(seconds(" 3600 "), Some(3600));
        assert_eq!(seconds("315360000"), Some(MAX_SECONDS));
    }

    #[test]
    fn labels() {
        assert_eq!(
            PRESETS.map(clock),
            ["00:15:00", "00:30:00", "01:00:00", "02:00:00"]
        );
        assert_eq!(clock(86401), "24:00:01");
    }

    #[test]
    fn expires_once_even_when_a_tick_is_late() {
        let mut t = Timer::default();
        assert_eq!(t.tick(0), Tick::Idle);
        assert!(t.start(80, 3600));
        assert!(!t.start(90, 1));
        assert_eq!(t.tick(1080), Tick::Remaining(3599));
        assert_eq!(t.tick(3_600_079), Tick::Remaining(1));
        assert_eq!(t.tick(3_600_250), Tick::Shutdown);
        assert_eq!(t.tick(3_600_500), Tick::Idle);
    }

    #[test]
    fn cancel_and_restart() {
        let mut t = Timer::default();
        assert!(!t.start(0, 0));
        assert!(t.start(2, 30));
        t.cancel();
        assert_eq!(t.tick(30_002), Tick::Idle);
        assert!(t.start(40_000, 1));
        assert_eq!(t.tick(41_000), Tick::Shutdown);
    }
}
