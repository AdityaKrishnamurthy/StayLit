use crate::{MAX_SECONDS, Timer};

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Request {
    Schedule(u32),
    Abort,
}

impl Request {
    pub fn args(self) -> Vec<String> {
        match self {
            Self::Schedule(s) => vec!["/s".into(), "/t".into(), s.to_string()],
            Self::Abort => vec!["/a".into()],
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done,
    NothingPending,
}

impl Timer {
    pub fn apply(
        &mut self,
        now: u64,
        duration: u32,
        mut execute: impl FnMut(Request) -> Result<Outcome, String>,
    ) -> Result<(), String> {
        if !(1..=MAX_SECONDS).contains(&duration) {
            return Err("Enter 1 to 315360000 seconds.".into());
        }
        let replacing = self.running();
        if replacing {
            execute(Request::Abort)?;
            self.cancel();
        }
        execute(Request::Schedule(duration)).map_err(|reason| {
            if replacing {
                format!("The previous timer is cleared. The new shutdown could not be scheduled.\n\n{reason}")
            } else { reason }
        })?;
        self.start(now, duration);
        Ok(())
    }

    pub fn abort(
        &mut self,
        execute: impl FnOnce(Request) -> Result<Outcome, String>,
    ) -> Result<Outcome, String> {
        let outcome = execute(Request::Abort)?;
        self.cancel();
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tick;

    #[test]
    fn exact_commands_and_replacement() {
        let mut timer = Timer::default();
        let mut calls = vec![];
        let mut send = |request: Request| {
            calls.push(request.args());
            Ok(Outcome::Done)
        };
        timer.apply(0, 60, &mut send).unwrap();
        timer.apply(30000, 3600, &mut send).unwrap();
        assert_eq!(timer.tick(31000), Tick::Remaining(3599));
        timer.abort(&mut send).unwrap();
        assert_eq!(timer.tick(4000000), Tick::Idle);
        assert_eq!(
            calls,
            [
                vec!["/s", "/t", "60"],
                vec!["/a"],
                vec!["/s", "/t", "3600"],
                vec!["/a"]
            ]
        );
    }

    #[test]
    fn invalid_change_and_failed_abort_preserve_timer() {
        let mut timer = Timer::default();
        timer.start(0, 60);
        assert!(timer.apply(1, 0, |_| panic!("must not cancel")).is_err());
        assert!(
            timer
                .apply(1, 5, |r| {
                    assert_eq!(r, Request::Abort);
                    Err("denied".into())
                })
                .is_err()
        );
        assert_eq!(timer.tick(1000), Tick::Remaining(59));
    }

    #[test]
    fn replacement_error_does_not_claim_a_running_timer() {
        let mut timer = Timer::default();
        timer.start(0, 60);
        assert!(
            timer
                .apply(20, 10, |r| match r {
                    Request::Abort => Ok(Outcome::Done),
                    _ => Err("error".into()),
                })
                .is_err()
        );
        assert!(!timer.running());
    }

    #[test]
    fn abort_works_even_without_local_countdown() {
        let mut timer = Timer::default();
        assert_eq!(
            timer.abort(|r| {
                assert_eq!(r, Request::Abort);
                Ok(Outcome::NothingPending)
            }),
            Ok(Outcome::NothingPending)
        );
    }
}
