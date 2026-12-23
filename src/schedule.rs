//! One independent countdown for each of the two controls. Only shutdown
//! and restart delegate their deadlines to Windows.
use super::MAX_SECONDS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    Lock,
    #[default]
    Shutdown,
    Restart,
    Sleep,
    Hibernate,
}

impl Action {
    pub const POWER: [Self; 4] = [Self::Shutdown, Self::Restart, Self::Sleep, Self::Hibernate];
    pub fn name(self) -> &'static str {
        match self {
            Self::Lock => "Lock",
            Self::Shutdown => "Shutdown",
            Self::Restart => "Restart",
            Self::Sleep => "Sleep",
            Self::Hibernate => "Hibernate",
        }
    }
    pub fn windows(self) -> bool {
        matches!(self, Self::Shutdown | Self::Restart)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Abort,
    Schedule(Action, u32, u64),
}
impl Request {
    pub fn args(self) -> Vec<String> {
        match self {
            Self::Abort => vec!["/a".into()],
            Self::Schedule(action, seconds, key) => vec![
                if action == Action::Restart {
                    "/r"
                } else {
                    "/s"
                }
                .into(),
                "/t".into(),
                seconds.to_string(),
                "/c".into(),
                format!("StayLit timer #{key}"),
            ],
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    Busy,
    Other(String),
}
impl Failure {
    fn message(self) -> String {
        match self {
            Self::Busy => {
                "Windows still reports a shutdown in progress. Check the pending timer.".into()
            }
            Self::Other(s) => s,
        }
    }
}

pub trait Backend {
    fn now(&self) -> u64;
    fn send(&mut self, req: Request) -> Result<(), Failure>;
    fn wait(&mut self, ms: u64);
    fn key(&self) -> u64;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Idle,
    Active {
        end: u64,
        key: u64,
    },
    Paused(u32),
    External,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Countdown {
    pub action: Action,
    state: State,
}

impl Countdown {
    pub fn new(action: Action) -> Self {
        Self {
            action,
            state: State::Idle,
        }
    }
    pub fn busy(self) -> bool {
        self.state != State::Idle
    }
    pub fn external(self) -> bool {
        self.state == State::External
    }
    pub fn paused(self) -> bool {
        matches!(self.state, State::Paused(_))
    }
    pub fn active(self) -> bool {
        matches!(self.state, State::Active { .. } | State::External)
    }
    pub fn system(self) -> bool {
        self.active() && self.action.windows()
    }
    pub fn key(self) -> Option<u64> {
        match self.state {
            State::Active { key, .. } if self.action.windows() => Some(key),
            _ => None,
        }
    }
    pub fn remaining(self, now: u64) -> Option<u32> {
        match self.state {
            State::Active { end, .. } => Some(end.saturating_sub(now).div_ceil(1000) as u32),
            State::Paused(s) => Some(s),
            _ => None,
        }
    }
    pub fn remaining_ms(self, now: u64) -> Option<u64> {
        match self.state {
            State::Active { end, .. } => Some(end.saturating_sub(now)),
            _ => None,
        }
    }
    pub fn elapsed(&mut self, now: u64) -> Option<Action> {
        if matches!(self.state,State::Active{end,..} if now>=end) {
            self.clear();
            return Some(self.action);
        }
        None
    }
    pub fn clear(&mut self) {
        self.state = State::Idle;
    }
    pub fn mark_external(&mut self) {
        self.action = Action::Shutdown;
        self.state = State::External;
    }

    pub fn cancel(&mut self, backend: &mut impl Backend, abort_any: bool) -> Result<(), String> {
        if self.system() || abort_any {
            backend.send(Request::Abort).map_err(Failure::message)?;
        }
        self.clear();
        Ok(())
    }

    // Validate before disarming anything. A Windows abort may return before
    // Winlogon accepts another request. Only retry a busy response after our abort.
    fn arm(
        &mut self,
        backend: &mut impl Backend,
        action: Action,
        duration: u32,
        retry: bool,
    ) -> Result<(), String> {
        let key = backend.key();
        if action.windows() {
            let mut backoff = [80, 160, 320, 640, 900].into_iter();
            loop {
                match backend.send(Request::Schedule(action, duration, key)) {
                    Ok(()) => break,
                    Err(Failure::Busy) if retry && backoff.len() > 0 => {
                        backend.wait(backoff.next().unwrap_or_default());
                    }
                    Err(e) => return Err(e.message()),
                }
            }
        }
        self.action = action;
        self.state = State::Active {
            end: backend.now().saturating_add(duration as u64 * 1000),
            key,
        };
        Ok(())
    }

    pub fn apply(
        &mut self,
        backend: &mut impl Backend,
        action: Action,
        duration: u32,
    ) -> Result<(), String> {
        if !(1..=MAX_SECONDS).contains(&duration) {
            return Err("Enter a duration from 1 to 315360000 seconds.".into());
        }
        let old = *self;
        if old.system() {
            self.cancel(backend, false)?;
            if action.windows() {
                // Allow Winlogon to finish processing the abort before submitting
                // another request. Still handle a slow transition in arm().
                backend.wait(120);
            }
        }
        if let Err(reason) = self.arm(backend, action, duration, old.system()) {
            if !old.system() {
                return Err(reason);
            }
            if let Some(left) = old.remaining(backend.now()).filter(|s| *s > 0) {
                match self.arm(backend, old.action, left, false) {
                    Ok(()) => {
                        return Err(format!(
                            "The change failed. The previous timer was restored.\n\n{reason}"
                        ));
                    }
                    Err(e) => {
                        return Err(format!(
                            "The previous timer was cancelled. Windows rejected both the change and the attempt to restore it.\n\n{reason}\n{e}"
                        ));
                    }
                }
            }
            return Err(format!(
                "The old request was cleared, but the replacement failed.\n\n{reason}"
            ));
        }
        Ok(())
    }

    pub fn pause_or_resume(&mut self, backend: &mut impl Backend) -> Result<(), String> {
        if let State::Paused(s) = self.state {
            return self.arm(backend, self.action, s, true);
        }
        let left = self
            .remaining(backend.now())
            .filter(|s| *s != 0)
            .ok_or("No countdown to pause.")?;
        self.cancel(backend, false)?;
        self.state = State::Paused(left);
        Ok(())
    }
    pub fn snooze(&mut self, backend: &mut impl Backend) -> Result<(), String> {
        let s = self
            .remaining(backend.now())
            .filter(|s| *s > 0)
            .ok_or("The remaining time is unavailable.")?;
        let extended = s.saturating_add(300).min(MAX_SECONDS);
        if self.paused() {
            self.state = State::Paused(extended);
            Ok(())
        } else {
            self.apply(backend, self.action, extended)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    #[derive(Default)]
    struct Fake {
        now: u64,
        calls: Vec<Request>,
        responses: VecDeque<Result<(), Failure>>,
    }
    impl Backend for Fake {
        fn now(&self) -> u64 {
            self.now
        }
        fn wait(&mut self, ms: u64) {
            self.now += ms
        }
        fn send(&mut self, r: Request) -> Result<(), Failure> {
            self.calls.push(r);
            self.responses.pop_front().unwrap_or(Ok(()))
        }
        fn key(&self) -> u64 {
            self.calls.len() as u64 + 1
        }
    }
    #[test]
    fn replace_thirty_minutes_with_one_hour_after_delayed_abort() {
        let mut t = Countdown::default();
        let mut b = Fake::default();
        t.apply(&mut b, Action::Shutdown, 1800).unwrap();
        b.now = 30_000;
        b.responses
            .extend([Ok(()), Err(Failure::Busy), Err(Failure::Busy), Ok(())]);
        t.apply(&mut b, Action::Shutdown, 3600).unwrap();
        assert_eq!(t.remaining(b.now()), Some(3600));
        assert_eq!(b.calls[1], Request::Abort);
        assert_eq!(b.calls[4], Request::Schedule(Action::Shutdown, 3600, 3));
        assert_eq!(t.remaining(b.now() + 1000), Some(3599));
        assert_eq!(t.key(), Some(3));
    }
    #[test]
    fn restore_on_failure_and_preserve_on_invalid_change() {
        let mut t = Countdown::default();
        let mut b = Fake::default();
        t.apply(&mut b, Action::Shutdown, 1800).unwrap();
        b.now = 20_000;
        assert!(t.apply(&mut b, Action::Shutdown, 0).is_err());
        assert_eq!(b.calls.len(), 1);
        b.responses
            .extend([Ok(()), Err(Failure::Other("rejected".into())), Ok(())]);
        assert!(
            t.apply(&mut b, Action::Restart, 3600)
                .unwrap_err()
                .contains("restored")
        );
        assert_eq!(t.remaining(b.now), Some(1780));
        assert_eq!(t.action, Action::Shutdown);
        assert_eq!(
            b.calls.last(),
            Some(&Request::Schedule(Action::Shutdown, 1780, 4))
        );
    }
    #[test]
    fn abort_failure_preserves_deadline() {
        let mut t = Countdown::default();
        let mut b = Fake::default();
        t.apply(&mut b, Action::Shutdown, 1800).unwrap();
        b.responses.push_back(Err(Failure::Other("denied".into())));
        assert!(t.apply(&mut b, Action::Sleep, 900).is_err());
        assert_eq!(t.remaining(1000), Some(1799));
        assert!(t.system());
    }
    #[test]
    fn independent_pause_resume_snooze_and_expiry() {
        let mut t = Countdown::default();
        let mut lock = Countdown::new(Action::Lock);
        let mut b = Fake::default();
        t.apply(&mut b, Action::Restart, 7200).unwrap();
        lock.apply(&mut b, Action::Lock, 1800).unwrap();
        b.now = 1000;
        t.pause_or_resume(&mut b).unwrap();
        b.now = 1_800_000;
        assert_eq!(lock.elapsed(b.now), Some(Action::Lock));
        assert_eq!(lock.elapsed(b.now), None);
        assert_eq!(t.remaining(b.now), Some(7199));
        t.pause_or_resume(&mut b).unwrap();
        t.snooze(&mut b).unwrap();
        assert_eq!(t.remaining(b.now), Some(7499));
        assert_eq!(b.calls.last().unwrap().args()[0], "/r");
    }
    #[test]
    fn local_actions_never_issue_shutdown_commands() {
        for action in [Action::Sleep, Action::Hibernate, Action::Lock] {
            let mut t = Countdown::default();
            let mut b = Fake::default();
            t.apply(&mut b, action, 10).unwrap();
            t.pause_or_resume(&mut b).unwrap();
            t.pause_or_resume(&mut b).unwrap();
            t.snooze(&mut b).unwrap();
            assert_eq!(t.elapsed(310_000), Some(action));
            assert!(b.calls.is_empty());
        }
    }
    #[test]
    fn snooze_caps_long_active_and_paused_timers() {
        let mut timer = Countdown::new(Action::Shutdown);
        let mut backend = Fake::default();
        timer.apply(&mut backend, Action::Shutdown, MAX_SECONDS - 1).unwrap();
        timer.snooze(&mut backend).unwrap();
        assert_eq!(timer.remaining(backend.now()), Some(MAX_SECONDS));
        timer.pause_or_resume(&mut backend).unwrap();
        timer.snooze(&mut backend).unwrap();
        assert_eq!(timer.remaining(backend.now()), Some(MAX_SECONDS));
    }

    #[test]
    fn external_pending_requires_explicit_cancellation() {
        let mut t = Countdown::default();
        let mut b = Fake::default();
        t.mark_external();
        assert!(t.pause_or_resume(&mut b).is_err());
        assert!(b.calls.is_empty());
        t.cancel(&mut b, false).unwrap();
        assert!(!t.busy());
        assert_eq!(b.calls, [Request::Abort]);
    }
}
