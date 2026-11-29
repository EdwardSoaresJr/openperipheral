// SPDX-License-Identifier: GPL-3.0-only
use super::Error;
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Opening,
    Active,
    Cancelling,
    Draining,
    Quarantined,
    Closed,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Opening => "opening",
            Self::Active => "active",
            Self::Cancelling => "cancelling",
            Self::Draining => "draining",
            Self::Quarantined => "quarantined",
            Self::Closed => "closed",
        }
    }
}

pub(super) struct Tracker(Mutex<Phase>);

impl Tracker {
    pub const fn new() -> Self {
        Self(Mutex::new(Phase::Idle))
    }
    fn lock(&self) -> MutexGuard<'_, Phase> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub fn phase(&self) -> Phase {
        *self.lock()
    }
    pub fn begin(&self) -> Result<(), Error> {
        let mut state = self.lock();
        if !matches!(*state, Phase::Idle | Phase::Closed) {
            return Err(Error::Contended);
        }
        *state = Phase::Opening;
        Ok(())
    }
    pub fn active(&self) -> Result<(), Error> {
        let mut state = self.lock();
        if *state != Phase::Opening {
            return Err(Error::Cancelled);
        }
        *state = Phase::Active;
        Ok(())
    }
    pub fn cancelling(&self) {
        let mut state = self.lock();
        if matches!(*state, Phase::Opening | Phase::Active) {
            *state = Phase::Cancelling;
        }
    }
    pub fn draining(&self) {
        let mut state = self.lock();
        if *state == Phase::Cancelling {
            *state = Phase::Draining;
        }
    }
    pub fn quarantine(&self) {
        let mut state = self.lock();
        if !matches!(*state, Phase::Idle | Phase::Closed) {
            *state = Phase::Quarantined;
        }
    }
    pub fn released(&self) {
        *self.lock() = Phase::Closed;
    }

    pub fn run<T>(&self, job: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)) {
            Ok(result) => {
                self.released();
                result
            }
            Err(_) => {
                self.quarantine();
                Err(Error::WorkerFailed)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_worker_prevents_reuse_until_release() {
        let tracker = Tracker::new();
        tracker.begin().unwrap();
        tracker.active().unwrap();
        tracker.cancelling();
        tracker.draining();
        assert_eq!(tracker.phase(), Phase::Draining);
        tracker.quarantine();
        tracker.cancelling();
        tracker.draining();
        assert_eq!(tracker.phase(), Phase::Quarantined);
        assert!(matches!(tracker.begin(), Err(Error::Contended)));
        tracker.run(|| Ok(())).unwrap();
        assert_eq!(tracker.phase(), Phase::Closed);
        tracker.begin().unwrap();
    }

    #[test]
    fn timeout_before_activation_and_worker_panic_fail_closed() {
        let tracker = Tracker::new();
        tracker.begin().unwrap();
        tracker.cancelling();
        tracker.quarantine();
        assert!(matches!(tracker.active(), Err(Error::Cancelled)));
        assert!(matches!(
            tracker.run::<()>(|| panic!("injected worker failure")),
            Err(Error::WorkerFailed)
        ));
        assert_eq!(tracker.phase(), Phase::Quarantined);
        assert!(matches!(tracker.begin(), Err(Error::Contended)));
    }

    #[test]
    fn terminal_release_races_timeout_without_reopening() {
        let tracker = Tracker::new();
        tracker.begin().unwrap();
        tracker.released();
        tracker.cancelling();
        tracker.quarantine();
        assert_eq!(tracker.phase(), Phase::Closed);
    }

    #[test]
    fn concurrent_caller_cannot_reuse_a_delayed_worker() {
        let tracker = Tracker::new();
        let entered = std::sync::Barrier::new(2);
        let release = std::sync::Barrier::new(2);
        tracker.begin().unwrap();
        std::thread::scope(|scope| {
            let owned = scope.spawn(|| {
                tracker.run(|| {
                    tracker.active()?;
                    entered.wait();
                    release.wait();
                    Ok(())
                })
            });
            entered.wait();
            tracker.cancelling();
            tracker.quarantine();
            let refused = matches!(tracker.begin(), Err(Error::Contended));
            release.wait();
            owned.join().unwrap().unwrap();
            assert!(refused);
            assert_eq!(tracker.phase(), Phase::Closed);
        });
    }
}
