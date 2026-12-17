#![forbid(unsafe_code)]

pub const MAX_SECONDS: u32 = 315_360_000;
pub const PRESETS: [u32; 6] = [900, 1800, 3600, 7200, 14400, 28800];
pub const SLIDER_MINUTES: u32 = 24 * 60;

pub fn duration(parts: [String; 3]) -> Option<u32> {
    let [h, m, s] = parts.map(|v| {
        if v.is_empty() {
            Some(0)
        } else {
            v.parse::<u32>().ok()
        }
    });
    let total = h?
        .checked_mul(3600)?
        .checked_add(m?.checked_mul(60)?)?
        .checked_add(s?)?;
    (1..=MAX_SECONDS).contains(&total).then_some(total)
}
mod schedule;
pub use schedule::{Action, Backend, Countdown, Failure, Request};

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
    fn custom_hours() {
        for (parts, expected) in [
            (["7", "15", "30"], Some(26130)),
            (["24", "0", "0"], Some(86400)),
            (["36", "", ""], Some(129600)),
            (["87601", "0", "0"], None),
            (["", "", ""], None),
        ] {
            assert_eq!(duration(parts.map(String::from)), expected);
        }
        assert_eq!(SLIDER_MINUTES * 60, 86400);
    }
    #[test]
    fn labels() {
        assert_eq!(
            PRESETS.map(clock),
            [
                "00:15:00", "00:30:00", "01:00:00", "02:00:00", "04:00:00", "08:00:00"
            ]
        );
        assert_eq!(clock(86401), "24:00:01");
    }
}
