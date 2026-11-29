// SPDX-License-Identifier: GPL-3.0-only
//! Offline transaction boundary. The workspace supplies only a simulated backend.
use std::{
    collections::VecDeque,
    fmt,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Timeout,
    Cancelled,
    Disconnected,
    Contended,
    UnexpectedResponse,
    DuplicateResponse,
    StaleTelemetry,
    InvalidBounds,
    MultipartLimit,
    UnusableSession,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}

#[derive(Debug)]
pub struct Reply {
    /// Simulator metadata only. Neither Corsair protocol currently supplies this on the wire.
    pub simulation_transaction: u64,
    pub part: usize,
    pub final_part: bool,
    pub age: Duration,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy)]
pub struct Limits {
    pub timeout: Duration,
    pub max_age: Duration,
    pub max_parts: usize,
    pub max_bytes: usize,
}

/// Backends must honor the remaining budget, observe cancellation and never reuse an earlier reply.
pub trait Transport {
    fn next(
        &mut self,
        transaction: u64,
        budget: Duration,
        cancel: &AtomicBool,
    ) -> Result<(Reply, Duration), Error>;
}

pub struct Session<T> {
    transport: T,
    generation: u64,
    usable: bool,
}

impl<T: Transport> Session<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            generation: 0,
            usable: true,
        }
    }

    // A mutable borrow ensures one transaction at a time. Faults invalidate the session.
    pub fn transact(&mut self, limits: Limits, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        if !self.usable {
            return Err(Error::UnusableSession);
        }
        if limits.timeout.is_zero() || limits.max_parts == 0 || limits.max_bytes == 0 {
            return Err(Error::InvalidBounds);
        }
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or(Error::UnusableSession)?;
        let result = self.receive(limits, cancel);
        self.usable = result.is_ok();
        result
    }

    fn receive(&mut self, limits: Limits, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        let start = Instant::now();
        let mut scripted_elapsed = Duration::ZERO;
        let mut bytes = Vec::new();
        for part in 0..limits.max_parts {
            if cancel.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            let elapsed = start.elapsed().max(scripted_elapsed);
            let remaining = limits.timeout.saturating_sub(elapsed);
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            let (reply, delay) = self.transport.next(self.generation, remaining, cancel)?;
            if cancel.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            scripted_elapsed = scripted_elapsed.saturating_add(delay);
            if start.elapsed().max(scripted_elapsed) >= limits.timeout {
                return Err(Error::Timeout);
            }
            if reply.simulation_transaction != self.generation || reply.part > part {
                return Err(Error::UnexpectedResponse);
            }
            if reply.part < part {
                return Err(Error::DuplicateResponse);
            }
            if reply.age > limits.max_age {
                return Err(Error::StaleTelemetry);
            }
            if reply.bytes.len() > limits.max_bytes - bytes.len() {
                return Err(Error::MultipartLimit);
            }
            bytes.extend(reply.bytes);
            if reply.final_part {
                return Ok(bytes);
            }
        }
        Err(Error::MultipartLimit)
    }
}

pub struct Simulated {
    events: VecDeque<Result<(Reply, Duration), Error>>,
}
impl Simulated {
    pub fn new(events: impl IntoIterator<Item = Result<(Reply, Duration), Error>>) -> Self {
        Self {
            events: events.into_iter().collect(),
        }
    }
}
impl Transport for Simulated {
    fn next(
        &mut self,
        _: u64,
        budget: Duration,
        cancel: &AtomicBool,
    ) -> Result<(Reply, Duration), Error> {
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let (reply, delay) = self.events.pop_front().ok_or(Error::Timeout)??;
        if delay > budget {
            return Err(Error::Timeout);
        }
        Ok((reply, delay))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reply(part: usize, last: bool) -> Reply {
        Reply {
            simulation_transaction: 1,
            part,
            final_part: last,
            age: Duration::ZERO,
            bytes: vec![part as u8],
        }
    }
    fn limits() -> Limits {
        Limits {
            timeout: Duration::from_millis(20),
            max_age: Duration::from_millis(5),
            max_parts: 2,
            max_bytes: 2,
        }
    }
    #[test]
    fn assembles_bounded_parts_and_rejects_duplicate() {
        let cancel = AtomicBool::new(false);
        for (part, expected) in [(1, Ok(vec![0, 1])), (0, Err(Error::DuplicateResponse))] {
            let mut s = Session::new(Simulated::new([
                Ok((reply(0, false), Duration::ZERO)),
                Ok((reply(part, true), Duration::ZERO)),
            ]));
            assert_eq!(s.transact(limits(), &cancel), expected);
        }
        let mut s = Session::new(Simulated::new([
            Ok((reply(0, false), Duration::ZERO)),
            Ok((reply(1, false), Duration::ZERO)),
        ]));
        assert_eq!(s.transact(limits(), &cancel), Err(Error::MultipartLimit));
    }
    #[test]
    fn invalidates_session_on_faults() {
        for error in [Error::Disconnected, Error::Contended, Error::Timeout] {
            let mut s = Session::new(Simulated::new([Err(error)]));
            let cancel = AtomicBool::new(false);
            assert_eq!(s.transact(limits(), &cancel), Err(error));
            assert_eq!(s.transact(limits(), &cancel), Err(Error::UnusableSession));
        }
        let mut s = Session::new(Simulated::new([]));
        assert_eq!(
            s.transact(limits(), &AtomicBool::new(true)),
            Err(Error::Cancelled)
        );
    }
    #[test]
    fn rejects_late_stale_and_unmatched_responses() {
        let cancel = AtomicBool::new(false);
        let mut stale = reply(0, true);
        stale.age = Duration::from_millis(6);
        let mut unmatched = reply(0, true);
        unmatched.simulation_transaction = 2;
        for (event, error) in [
            ((reply(0, true), Duration::from_millis(21)), Error::Timeout),
            ((stale, Duration::ZERO), Error::StaleTelemetry),
            ((unmatched, Duration::ZERO), Error::UnexpectedResponse),
        ] {
            assert_eq!(
                Session::new(Simulated::new([Ok(event)])).transact(limits(), &cancel),
                Err(error)
            );
        }
    }

    #[test]
    fn wall_time_rejects_backend_that_reports_zero_delay() {
        struct Late;
        impl Transport for Late {
            fn next(
                &mut self,
                _: u64,
                _: Duration,
                _: &AtomicBool,
            ) -> Result<(Reply, Duration), Error> {
                std::thread::sleep(Duration::from_millis(25));
                Ok((reply(0, true), Duration::ZERO))
            }
        }
        assert_eq!(
            Session::new(Late).transact(limits(), &AtomicBool::new(false)),
            Err(Error::Timeout)
        );
    }
}
