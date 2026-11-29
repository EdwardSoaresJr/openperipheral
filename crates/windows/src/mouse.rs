// SPDX-License-Identifier: GPL-3.0-only
//! One isolated firmware request. This gate provides no way to issue approval.
use openperipheral_core::inventory::{Entry, Kind};
use std::{
    fmt, io,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const LENGTH: usize = 65;
const TICK: Duration = Duration::from_millis(10);
const REQUEST_PREFIX: [u8; 4] = [0, 8, 2, 0x13];

/// Gate C.1 intentionally has no constructor, deserializer or CLI override.
pub struct PhysicalApproval {
    _private: (),
}

#[derive(Debug)]
pub enum Error {
    NoMatch,
    Ambiguous,
    DescriptorMismatch,
    Contended,
    Disconnected,
    PartialTransfer,
    UnexpectedReportId,
    Cancelled,
    Deadline,
    Os(io::Error),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Os(e) => write!(
                f,
                "Windows HID operation failed (code {:?})",
                e.raw_os_error()
            ),
            other => write!(f, "{other:?}"),
        }
    }
}
impl std::error::Error for Error {}

pub(crate) fn matches_mouse(entry: &Entry) -> bool {
    entry.kind == Kind::Hid
        && entry
            .id
            .is_some_and(|id| id.vendor == 0x1b1c && id.product == 0x1b80)
        && entry.interface == Some(1)
        && entry.collection.is_none()
        && entry.usage == Some((0xff42, 1))
}

pub(crate) fn unique<T>(candidates: impl IntoIterator<Item = (Entry, T)>) -> Result<T, Error> {
    let mut matches = candidates
        .into_iter()
        .filter(|(entry, _)| matches_mouse(entry));
    let (_, target) = matches.next().ok_or(Error::NoMatch)?;
    if matches.next().is_some() {
        return Err(Error::Ambiguous);
    }
    Ok(target)
}

fn normalize(bytes: &[u8]) -> Result<[u8; LENGTH - 1], Error> {
    if bytes.len() != LENGTH {
        return Err(Error::PartialTransfer);
    }
    if bytes[0] != 0 {
        return Err(Error::UnexpectedReportId);
    }
    let mut normalized = [0; LENGTH - 1];
    normalized.copy_from_slice(&bytes[1..]);
    Ok(normalized)
}

enum State {
    Complete(usize),
    Pending,
}

/// A pending operation owns or borrows its buffers until drain completes.
trait Completion {
    fn poll(&mut self, budget: Duration) -> Result<State, Error>;
    fn cancel_and_drain(&mut self);
}

fn finish(
    pending: &mut impl Completion,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<usize, Error> {
    let result = loop {
        if cancel.load(Ordering::Acquire) {
            break Err(Error::Cancelled);
        }
        let budget = deadline.saturating_duration_since(Instant::now());
        if budget.is_zero() {
            break Err(Error::Deadline);
        }
        match pending.poll(budget.min(TICK)) {
            Ok(State::Pending) => {}
            Ok(State::Complete(size)) => {
                break if cancel.load(Ordering::Acquire) {
                    Err(Error::Cancelled)
                } else if Instant::now() >= deadline {
                    Err(Error::Deadline)
                } else {
                    Ok(size)
                };
            }
            Err(error) => break Err(error),
        }
    };
    if result.is_err() {
        pending.cancel_and_drain();
    }
    result
}

/// One candidate exchange. The native operation remains inaccessible until approval
/// issuance is implemented in a separately reviewed change.
#[cfg(windows)]
pub fn exchange_firmware_candidate(
    _approval: PhysicalApproval,
    cancel: &AtomicBool,
) -> Result<[u8; LENGTH - 1], Error> {
    use std::sync::{Arc, mpsc};
    let timeout = Duration::from_secs(2);
    let deadline = Instant::now() + timeout;
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let (send, receive) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("openperipheral-hid-once".into())
        .spawn(move || {
            let _ = send.send(native::exchange(deadline, &worker_stop));
        })
        .map_err(Error::Os)?;
    // A delayed driver cannot make the caller hold its wait indefinitely. The worker
    // keeps the file, event and buffers alive until Windows acknowledges completion.
    loop {
        let deadline_budget = deadline.saturating_duration_since(Instant::now());
        if cancel.load(Ordering::Acquire) || deadline_budget.is_zero() {
            stop.store(true, Ordering::Release);
            return Err(if cancel.load(Ordering::Acquire) {
                Error::Cancelled
            } else {
                Error::Deadline
            });
        }
        match receive.recv_timeout(TICK.min(deadline_budget)) {
            Ok(result) if cancel.load(Ordering::Acquire) || Instant::now() >= deadline => {
                drop(result);
                stop.store(true, Ordering::Release);
                return Err(if cancel.load(Ordering::Acquire) {
                    Error::Cancelled
                } else {
                    Error::Deadline
                });
            }
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Error::Disconnected),
        }
    }
}

#[cfg(windows)]
mod native;

#[cfg(test)]
mod tests {
    use super::*;
    use openperipheral_core::UsbId;

    fn mouse() -> Entry {
        Entry {
            kind: Kind::Hid,
            id: Some(UsbId {
                vendor: 0x1b1c,
                product: 0x1b80,
            }),
            interface: Some(1),
            collection: None,
            usage: Some((0xff42, 1)),
            revision: None,
            description: None,
        }
    }

    #[test]
    fn exact_selection_and_reconnect_require_fresh_discovery() {
        let mut other = mouse();
        other.usage = Some((0xff42, 2));
        assert!(matches!(unique([(other, "wrong")]), Err(Error::NoMatch)));
        assert!(matches!(
            unique([(mouse(), "a"), (mouse(), "b")]),
            Err(Error::Ambiguous)
        ));
        assert_eq!(unique([(mouse(), "new path")]).unwrap(), "new path");
    }

    #[test]
    fn normalization_rejects_wrong_lengths_and_ids() {
        let mut report = [0; LENGTH];
        assert_eq!(normalize(&report).unwrap(), [0; LENGTH - 1]);
        report[0] = 1;
        assert!(matches!(normalize(&report), Err(Error::UnexpectedReportId)));
        assert!(matches!(
            normalize(&report[1..]),
            Err(Error::PartialTransfer)
        ));
    }

    struct Fake<'a> {
        cancel: Option<&'a AtomicBool>,
        drained: usize,
        disconnected: bool,
    }
    impl Completion for Fake<'_> {
        fn poll(&mut self, budget: Duration) -> Result<State, Error> {
            assert!(budget <= TICK);
            if self.disconnected {
                return Err(Error::Disconnected);
            }
            if let Some(flag) = self.cancel {
                flag.store(true, Ordering::Release);
                return Ok(State::Pending);
            }
            Ok(State::Complete(LENGTH))
        }
        fn cancel_and_drain(&mut self) {
            self.drained += 1;
        }
    }

    #[test]
    fn injected_boundary_drains_on_cancellation_disconnect_and_timeout() {
        let cancel = AtomicBool::new(false);
        let mut pending = Fake {
            cancel: Some(&cancel),
            drained: 0,
            disconnected: false,
        };
        assert!(matches!(
            finish(
                &mut pending,
                Instant::now() + Duration::from_secs(1),
                &cancel
            ),
            Err(Error::Cancelled)
        ));
        assert_eq!(pending.drained, 1);
        cancel.store(false, Ordering::Release);
        pending.cancel = None;
        pending.disconnected = true;
        assert!(matches!(
            finish(
                &mut pending,
                Instant::now() + Duration::from_secs(1),
                &cancel
            ),
            Err(Error::Disconnected)
        ));
        assert_eq!(pending.drained, 2);
        assert!(matches!(
            finish(&mut pending, Instant::now(), &cancel),
            Err(Error::Deadline)
        ));
        assert_eq!(pending.drained, 3);
        pending.disconnected = false;
        assert_eq!(
            finish(
                &mut pending,
                Instant::now() + Duration::from_secs(1),
                &cancel
            )
            .unwrap(),
            LENGTH
        );
        assert_eq!(pending.drained, 3);
    }
}
