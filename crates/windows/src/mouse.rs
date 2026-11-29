// SPDX-License-Identifier: GPL-3.0-only
//! One isolated firmware request behind an opt-in experiment build.
use openperipheral_core::{
    Firmware, HidIdentity, UsbId,
    inventory::{Entry, Kind},
};
use std::{
    fmt, io,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const LENGTH: usize = 65;
const TICK: Duration = Duration::from_millis(10);
const REQUEST_PREFIX: [u8; 4] = [0, 8, 2, 0x13];
mod ledger;
mod session;
pub use session::Phase;
static TRACKER: session::Tracker = session::Tracker::new();
#[cfg(windows)]
static CALLER: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn session_phase() -> Phase {
    TRACKER.phase()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transmission {
    NotAttempted,
    Uncertain,
    Completed,
    Partial,
}

static TRANSMISSION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn transmission() -> Transmission {
    match TRANSMISSION.load(Ordering::Acquire) {
        1 => Transmission::Uncertain,
        2 => Transmission::Completed,
        3 => Transmission::Partial,
        _ => Transmission::NotAttempted,
    }
}

impl Transmission {
    pub fn label(self) -> &'static str {
        match self {
            Self::NotAttempted => "not_attempted",
            Self::Uncertain => "attempted_completion_uncertain",
            Self::Completed => "output_completed",
            Self::Partial => "output_partial",
        }
    }
}

pub struct DescriptorEvidence {
    pub input_bytes: u16,
    pub output_bytes: u16,
    pub feature_bytes: u16,
    pub input_report_ids: Option<Vec<u8>>,
    pub output_report_ids: Option<Vec<u8>>,
    isolated_collection: Option<Vec<u16>>,
}

impl DescriptorEvidence {
    pub fn supports_fixed_framing(&self) -> bool {
        usize::from(self.input_bytes) == LENGTH
            && usize::from(self.output_bytes) == LENGTH
            && self.feature_bytes == 0
            && self.input_report_ids.as_deref() == Some(&[0])
            && self.output_report_ids.as_deref() == Some(&[0])
    }
}

pub const PREPARE_CONFIRMATION: &str = "PREPARE ONE DARK CORE FIRMWARE GRANT";
pub const QUALIFIED_MOUSE_BASELINE: Firmware = Firmware {
    major: 5,
    minor: 0,
    build: 41,
};
pub const EXECUTE_CONFIRMATION: &str = "AUTHORIZE ONE DARK CORE FIRMWARE QUERY";
pub const RECOVERY_CONFIRMATION: &str = "CLEAR DARK CORE INTERRUPTED OPERATION";

/// Sealed review grant. Only the experiment build can consume it for one exchange.
pub struct PreparedGrant(PhysicalApproval);

impl PreparedGrant {
    pub fn check(&self, session: std::num::NonZeroU64) -> Result<(), Error> {
        self.0.check(session, Instant::now())
    }

    #[cfg(all(windows, feature = "mouse-firmware-experiment"))]
    pub fn execute(
        self,
        session: std::num::NonZeroU64,
        confirmation: &str,
        cancel: &AtomicBool,
        evidence: &mut ExperimentEvidence,
    ) -> Result<CandidateReply, Error> {
        if confirmation != EXECUTE_CONFIRMATION
            || self.0.qualified_firmware != QUALIFIED_MOUSE_BASELINE
            || cfg!(test)
            || std::env::var_os("GITHUB_ACTIONS").is_some()
        {
            return Err(Error::InvalidApproval);
        }
        exchange_firmware_candidate(self.0, session, cancel, evidence)
    }
}

pub fn prepare_firmware_grant(
    mut evidence: DescriptorEvidence,
    baseline: Firmware,
    session: std::num::NonZeroU64,
    confirmation: &str,
) -> Result<PreparedGrant, Error> {
    if confirmation != PREPARE_CONFIRMATION || !evidence.supports_fixed_framing() {
        return Err(Error::InvalidApproval);
    }
    let collection = evidence
        .isolated_collection
        .take()
        .ok_or(Error::InvalidApproval)?;
    Ok(PreparedGrant(PhysicalApproval {
        identity: TARGET,
        collection,
        qualified_firmware: baseline,
        report_id: 0,
        input_len: LENGTH,
        output_len: LENGTH,
        session,
        expires: Instant::now() + Duration::from_secs(30),
        maximum_transactions: 1,
    }))
}

#[cfg(windows)]
pub fn confirm_recovery(confirmation: &str) -> Result<(), Error> {
    if confirmation != RECOVERY_CONFIRMATION {
        return Err(Error::InvalidApproval);
    }
    let _caller = CALLER.try_lock().map_err(|_| Error::Contended)?;
    TRACKER.begin()?;
    run_owned(ledger::recover)
}

#[cfg(all(windows, feature = "mouse-firmware-experiment"))]
pub fn initialize_experiment_ledger() -> Result<(), Error> {
    let _caller = CALLER.try_lock().map_err(|_| Error::Contended)?;
    TRACKER.begin()?;
    run_owned(ledger::initialize_if_absent)
}

pub const DESCRIPTOR_CONFIRMATION: &str = "OPEN DARK CORE DESCRIPTOR ONLY";
pub const PRIMARY_DESCRIPTOR_CONFIRMATION: &str = "OPEN SHARED DARK CORE DESCRIPTOR ONLY";

#[cfg(windows)]
pub fn inspect_descriptor(confirmation: &str) -> Result<DescriptorEvidence, Error> {
    let shared = match confirmation {
        DESCRIPTOR_CONFIRMATION => false,
        PRIMARY_DESCRIPTOR_CONFIRMATION => true,
        _ => return Err(Error::InvalidApproval),
    };
    let _caller = CALLER.try_lock().map_err(|_| Error::Contended)?;
    TRACKER.begin()?;
    run_owned(|| native::inspect(shared))
}

#[cfg(windows)]
fn run_owned<T>(job: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    let lease = match native::ProcessLease::acquire() {
        Ok(lease) => lease,
        Err(error) => {
            TRACKER.released();
            return Err(error);
        }
    };
    let result = TRACKER.run(job);
    // Unknown worker state keeps the cross-process reservation until process exit.
    if matches!(result, Err(Error::WorkerFailed)) {
        // A Windows mutex is thread-owned. Preserve the reservation on this
        // thread instead of unwinding into an abandoned mutex.
        loop {
            std::thread::park();
        }
    }
    drop(lease);
    result
}

const TARGET: HidIdentity = HidIdentity {
    usb: UsbId {
        vendor: 0x1b1c,
        product: 0x1b80,
    },
    interface: 1,
    usage_page: 0xff42,
    usage_id: 1,
};

/// There is no issuer, deserializer or CLI override in this gate.
/// The operation is fixed by the type and consumes the grant by value.
pub struct PhysicalApproval {
    identity: HidIdentity,
    collection: Vec<u16>,
    qualified_firmware: Firmware,
    report_id: u8,
    input_len: usize,
    output_len: usize,
    session: std::num::NonZeroU64,
    expires: Instant,
    maximum_transactions: u8,
}

impl PhysicalApproval {
    fn check(&self, session: std::num::NonZeroU64, now: Instant) -> Result<(), Error> {
        if self.identity != TARGET
            || self.session != session
            || self.expires <= now
            || self.maximum_transactions != 1
            || self.report_id != 0
            || self.input_len != LENGTH
            || self.output_len != LENGTH
            || self.collection.len() < 2
            || self.collection.last() != Some(&0)
            || self.collection[..self.collection.len() - 1].contains(&0)
        {
            return Err(Error::InvalidApproval);
        }
        Ok(())
    }
}

/// A normalized wire response without a verified response-identity predicate.
pub struct CandidateReply {
    normalized: [u8; LENGTH - 1],
    pub expected_firmware: Firmware,
}

/// Sanitized Win32 observations. Missing counts mean completion was not observed.
#[derive(Default)]
pub struct ExperimentEvidence {
    pub transmitted_bytes: Option<usize>,
    pub output_buffer_bytes: usize,
    pub received_bytes: Option<usize>,
    pub report_id: Option<u8>,
    pub response_header: Vec<u8>,
    pub candidate_firmware: Option<Firmware>,
    pub elapsed: Duration,
    pub terminal_elapsed: Duration,
    pub resources_released: bool,
}

impl ExperimentEvidence {
    fn record_input(&mut self, bytes: &[u8]) {
        self.received_bytes = Some(bytes.len());
        self.report_id = bytes.first().copied();
        self.response_header
            .extend(bytes.iter().skip(1).take(3).copied());
        self.candidate_firmware = normalize(bytes).ok().map(|bytes| decode_candidate(&bytes));
    }
}

impl CandidateReply {
    /// Upstream field interpretation for evidence review only.
    pub fn candidate_version(&self) -> Firmware {
        decode_candidate(&self.normalized)
    }
    pub fn matches_baseline(&self) -> bool {
        self.candidate_version() == self.expected_firmware
    }
}

fn decode_candidate(normalized: &[u8; LENGTH - 1]) -> Firmware {
    Firmware {
        major: normalized[3],
        minor: normalized[4],
        build: u16::from_le_bytes([normalized[5], normalized[6]]),
    }
}

#[derive(Debug)]
pub enum Error {
    NoMatch,
    Ambiguous,
    DescriptorMismatch,
    Contended,
    ReservationUnavailable(io::Error),
    DescriptorOpen(io::Error),
    TransportOpen(io::Error),
    RecoveryRequired,
    UnresolvedOperation,
    Disconnected,
    PartialTransfer,
    UnexpectedReportId,
    Cancelled,
    Deadline,
    InvalidApproval,
    WorkerFailed,
    Os(io::Error),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReservationUnavailable(e) => write!(
                f,
                "diagnostic mutex unavailable (Win32 code {:?})",
                e.raw_os_error()
            ),
            Self::DescriptorOpen(e) => write!(f, "descriptor collection CreateFileW failed: {e}"),
            Self::TransportOpen(e) => {
                write!(f, "exclusive read/write collection CreateFileW failed: {e}")
            }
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

/// One candidate exchange with a consumed, operation-specific approval.
#[cfg(windows)]
pub fn exchange_firmware_candidate(
    approval: PhysicalApproval,
    session: std::num::NonZeroU64,
    cancel: &AtomicBool,
    evidence: &mut ExperimentEvidence,
) -> Result<CandidateReply, Error> {
    use std::sync::{Arc, mpsc};
    let _caller = CALLER.try_lock().map_err(|_| Error::Contended)?;
    let now = Instant::now();
    approval.check(session, now)?;
    let deadline = (now + Duration::from_secs(2)).min(approval.expires);
    *evidence = ExperimentEvidence {
        resources_released: true,
        ..ExperimentEvidence::default()
    };
    TRANSMISSION.store(0, Ordering::Release);
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let (send, receive) = mpsc::sync_channel(1);
    TRACKER.begin()?;
    if let Err(error) = std::thread::Builder::new()
        .name("openperipheral-hid-once".into())
        .spawn(move || {
            let expected_firmware = approval.qualified_firmware;
            let mut observed = ExperimentEvidence::default();
            let reply = run_owned(|| {
                native::exchange(deadline, &worker_stop, &approval.collection, &mut observed)
            })
            .map(|normalized| CandidateReply {
                normalized,
                expected_firmware,
            });
            observed.resources_released = true;
            let _ = send.send((reply, observed));
        })
    {
        TRACKER.released();
        return Err(Error::Os(error));
    }
    evidence.resources_released = false;
    let (terminal, interrupted, elapsed) =
        wait_for_terminal(&receive, &TRACKER, cancel, &stop, now, deadline);
    let (reply, mut observed) = terminal.map_err(|_| Error::Disconnected)?;
    observed.elapsed = elapsed;
    observed.terminal_elapsed = now.elapsed();
    *evidence = observed;
    match interrupted {
        Some(error) => Err(error),
        None => reply,
    }
}

#[cfg(windows)]
fn wait_for_terminal<T>(
    receive: &std::sync::mpsc::Receiver<T>,
    tracker: &session::Tracker,
    cancel: &AtomicBool,
    stop: &AtomicBool,
    start: Instant,
    deadline: Instant,
) -> (
    Result<T, std::sync::mpsc::RecvError>,
    Option<Error>,
    Duration,
) {
    use std::sync::mpsc::RecvTimeoutError;
    let mut completion = None;
    loop {
        let budget = deadline.saturating_duration_since(Instant::now());
        let cancelled = cancel.load(Ordering::Acquire);
        if cancelled || budget.is_zero() {
            let elapsed = start.elapsed();
            tracker.cancelling();
            tracker.quarantine();
            stop.store(true, Ordering::Release);
            let error = if cancelled {
                Error::Cancelled
            } else {
                Error::Deadline
            };
            // The owner stays alive until the worker drops the collection and mutex.
            return (
                completion.map_or_else(|| receive.recv(), Ok),
                Some(error),
                elapsed,
            );
        }
        if let Some(result) = completion {
            return (Ok(result), None, start.elapsed());
        }
        match receive.recv_timeout(TICK.min(budget)) {
            Ok(result) => completion = Some(result),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return (Err(std::sync::mpsc::RecvError), None, start.elapsed());
            }
        }
    }
}

#[cfg(windows)]
pub(crate) mod native;

#[cfg(test)]
mod tests {
    use super::*;
    use openperipheral_core::UsbId;

    #[cfg(all(windows, feature = "mouse-firmware-experiment"))]
    #[test]
    fn executable_grant_rejects_wrong_phrase_or_firmware_before_io() {
        let session = std::num::NonZeroU64::MIN;
        let grant = |baseline| {
            prepare_firmware_grant(
                DescriptorEvidence {
                    input_bytes: 65,
                    output_bytes: 65,
                    feature_bytes: 0,
                    input_report_ids: Some(vec![0]),
                    output_report_ids: Some(vec![0]),
                    isolated_collection: Some(vec![65, 0]),
                },
                baseline,
                session,
                PREPARE_CONFIRMATION,
            )
            .unwrap()
        };
        assert!(matches!(
            grant(QUALIFIED_MOUSE_BASELINE).execute(
                session,
                PREPARE_CONFIRMATION,
                &AtomicBool::new(false),
                &mut ExperimentEvidence::default(),
            ),
            Err(Error::InvalidApproval)
        ));
        assert!(matches!(
            grant(Firmware {
                major: 5,
                minor: 0,
                build: 42
            })
            .execute(
                session,
                EXECUTE_CONFIRMATION,
                &AtomicBool::new(false),
                &mut ExperimentEvidence::default(),
            ),
            Err(Error::InvalidApproval)
        ));
    }

    #[test]
    fn unknown_report_ids_do_not_qualify_even_with_expected_lengths() {
        let mut evidence = DescriptorEvidence {
            input_bytes: 65,
            output_bytes: 65,
            feature_bytes: 0,
            input_report_ids: None,
            output_report_ids: Some(vec![0]),
            isolated_collection: None,
        };
        assert!(!evidence.supports_fixed_framing());
        evidence.input_report_ids = Some(vec![0, 1]);
        assert!(!evidence.supports_fixed_framing());
        evidence.input_report_ids = Some(vec![0]);
        assert!(evidence.supports_fixed_framing());
        evidence.input_bytes = 64;
        assert!(!evidence.supports_fixed_framing());
    }

    #[test]
    fn candidate_version_match_has_no_qualification_effect() {
        let mut data = [0; LENGTH - 1];
        data[3..7].copy_from_slice(&[1, 2, 3, 0]);
        let reply = CandidateReply {
            normalized: data,
            expected_firmware: Firmware {
                major: 1,
                minor: 2,
                build: 3,
            },
        };
        assert!(reply.matches_baseline());
        assert_eq!(transmission(), Transmission::NotAttempted);
    }

    #[test]
    fn sanitized_input_evidence_keeps_only_id_and_observed_header() {
        let mut evidence = ExperimentEvidence::default();
        evidence.record_input(&[0, 8, 2, 0x13, 5, 0, 41, 0, 0xff]);
        assert_eq!(evidence.received_bytes, Some(9));
        assert_eq!(evidence.report_id, Some(0));
        assert_eq!(evidence.response_header, [8, 2, 0x13]);
        let mut short = ExperimentEvidence::default();
        short.record_input(&[7, 8]);
        assert_eq!(short.received_bytes, Some(2));
        assert_eq!(short.report_id, Some(7));
        assert_eq!(short.response_header, [8]);
        assert!(short.candidate_firmware.is_none());
        let mut full = [0; LENGTH];
        full[..8].copy_from_slice(&[0, 8, 2, 0x13, 5, 0, 41, 0]);
        let mut evidence = ExperimentEvidence::default();
        evidence.record_input(&full);
        assert_eq!(evidence.candidate_firmware, Some(QUALIFIED_MOUSE_BASELINE));
    }

    #[cfg(windows)]
    #[test]
    fn operator_cancel_waits_for_injected_terminal_evidence() {
        use std::sync::mpsc;
        let tracker = session::Tracker::new();
        tracker.begin().unwrap();
        tracker.active().unwrap();
        let cancel = AtomicBool::new(true);
        let stop = AtomicBool::new(false);
        let (send, receive) = mpsc::sync_channel(0);
        std::thread::scope(|scope| {
            let (tracker_ref, cancel_ref, stop_ref) = (&tracker, &cancel, &stop);
            let waiter = scope.spawn(move || {
                let now = Instant::now();
                wait_for_terminal(
                    &receive,
                    tracker_ref,
                    cancel_ref,
                    stop_ref,
                    now,
                    now + Duration::from_secs(2),
                )
            });
            while !stop.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            let phase = tracker.phase();
            let finished = waiter.is_finished();
            let second_attempt = tracker.begin();
            tracker.released();
            send.send(65).unwrap();
            let (result, interrupted, _) = waiter.join().unwrap();
            assert_eq!(phase, Phase::Quarantined);
            assert!(!finished);
            assert!(matches!(second_attempt, Err(Error::Contended)));
            assert_eq!(result.unwrap(), 65);
            assert!(matches!(interrupted, Some(Error::Cancelled)));
        });
    }

    #[cfg(windows)]
    #[test]
    fn wrong_confirmation_never_enters_descriptor_session() {
        assert!(matches!(
            inspect_descriptor("yes"),
            Err(Error::InvalidApproval)
        ));
        assert_eq!(transmission(), Transmission::NotAttempted);
    }

    #[test]
    fn grant_rejects_expired_wrong_session_and_multiple_transactions() {
        let now = Instant::now();
        let session = std::num::NonZeroU64::MIN;
        let mut grant = PhysicalApproval {
            identity: TARGET,
            collection: vec![65, 0],
            qualified_firmware: Firmware {
                major: 1,
                minor: 2,
                build: 3,
            },
            report_id: 0,
            input_len: LENGTH,
            output_len: LENGTH,
            session,
            expires: now + Duration::from_secs(60),
            maximum_transactions: 1,
        };
        assert!(grant.check(session, now).is_ok());
        assert!(matches!(
            grant.check(std::num::NonZeroU64::new(2).unwrap(), now),
            Err(Error::InvalidApproval)
        ));
        assert!(matches!(
            grant.check(session, grant.expires),
            Err(Error::InvalidApproval)
        ));
        grant.maximum_transactions = 2;
        assert!(matches!(
            grant.check(session, now),
            Err(Error::InvalidApproval)
        ));
    }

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
