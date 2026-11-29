// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDP_BUTTON_CAPS, HIDP_VALUE_CAPS, HidP_GetButtonCaps, HidP_GetValueCaps, HidP_Input,
    HidP_Output,
};

type Raw = *mut c_void;

#[repr(C)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: [u32; 2],
    event: Raw,
}

#[repr(C)]
struct Attributes {
    size: u32,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct Caps {
    usage: u16,
    page: u16,
    input: u16,
    output: u16,
    feature: u16,
    reserved: [u16; 17],
    counts: [u16; 10],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(
        path: *const u16,
        access: u32,
        share: u32,
        security: Raw,
        disposition: u32,
        flags: u32,
        template: Raw,
    ) -> Raw;
    fn CloseHandle(handle: Raw) -> i32;
    fn CreateMutexW(security: Raw, initial_owner: i32, name: *const u16) -> Raw;
    fn ReleaseMutex(mutex: Raw) -> i32;
    fn CreateEventW(security: Raw, manual_reset: i32, initial: i32, name: *const u16) -> Raw;
    fn ReadFile(
        file: Raw,
        buffer: *mut u8,
        size: u32,
        count: *mut u32,
        state: *mut Overlapped,
    ) -> i32;
    fn WriteFile(
        file: Raw,
        buffer: *const u8,
        size: u32,
        count: *mut u32,
        state: *mut Overlapped,
    ) -> i32;
    fn WaitForSingleObject(object: Raw, millis: u32) -> u32;
    fn CancelIoEx(file: Raw, state: *mut Overlapped) -> i32;
    fn GetOverlappedResult(file: Raw, state: *mut Overlapped, count: *mut u32, wait: i32) -> i32;
}
#[link(name = "hid")]
unsafe extern "system" {
    fn HidD_GetAttributes(file: Raw, attrs: *mut Attributes) -> u8;
    fn HidD_GetPreparsedData(file: Raw, ptr: *mut Raw) -> u8;
    fn HidD_FreePreparsedData(ptr: Raw) -> u8;
    fn HidP_GetCaps(ptr: Raw, caps: *mut Caps) -> i32;
}

struct Handle(Raw);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: The guard owns a live Windows file or event handle.
        unsafe { CloseHandle(self.0) };
    }
}

pub(super) struct ProcessLease(Handle);
impl ProcessLease {
    pub fn acquire() -> Result<Self, Error> {
        Self::acquire_named("Global\\OpenPeripheral-DarkCore-Wired-Diagnostic-v1")
    }
    fn acquire_named(name: &str) -> Result<Self, Error> {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: The name is terminated and default security is used. Denied access fails closed.
        let raw = unsafe { CreateMutexW(null_mut(), 0, name.as_ptr()) };
        if raw.is_null() {
            return Err(Error::ReservationUnavailable(io::Error::last_os_error()));
        }
        let guard = Handle(raw);
        // SAFETY: This worker owns the handle. Zero wait rejects a competing process promptly.
        match unsafe { WaitForSingleObject(raw, 0) } {
            0 => Ok(Self(guard)),
            128 => {
                // SAFETY: WAIT_ABANDONED grants ownership, which is released without opening USB.
                unsafe { ReleaseMutex(raw) };
                Err(Error::WorkerFailed)
            }
            258 => Err(Error::Contended),
            _ => Err(classify(io::Error::last_os_error())),
        }
    }
}
impl Drop for ProcessLease {
    fn drop(&mut self) {
        // SAFETY: The same thread that obtained the mutex releases it before closing the handle.
        unsafe { ReleaseMutex(self.0.0) };
    }
}

struct Preparsed(Raw);
impl Drop for Preparsed {
    fn drop(&mut self) {
        // SAFETY: Only successfully acquired HID preparsed data is wrapped.
        unsafe { HidD_FreePreparsedData(self.0) };
    }
}

fn classify(error: io::Error) -> Error {
    match error.raw_os_error() {
        Some(5 | 32 | 33) => Error::Contended,
        Some(2 | 6 | 21 | 1167) => Error::Disconnected,
        Some(995) => Error::Cancelled,
        _ => Error::Os(error),
    }
}

fn report_ids(data: &Preparsed, kind: i32, mut buttons: u16, mut values: u16) -> Option<Vec<u8>> {
    if buttons > 4096 || values > 4096 || buttons == 0 && values == 0 {
        return None;
    }
    let mut ids = Vec::new();
    if buttons > 0 {
        let mut caps = vec![HIDP_BUTTON_CAPS::default(); usize::from(buttons)];
        // SAFETY: Buffer length is the queried cap count and preparsed data is live.
        let status =
            unsafe { HidP_GetButtonCaps(kind, caps.as_mut_ptr(), &mut buttons, data.0 as isize) };
        if status != 0x0011_0000 || usize::from(buttons) > caps.len() {
            return None;
        }
        ids.extend(caps[..usize::from(buttons)].iter().map(|cap| cap.ReportID));
    }
    if values > 0 {
        let mut caps = vec![HIDP_VALUE_CAPS::default(); usize::from(values)];
        // SAFETY: Buffer length is the queried cap count and preparsed data is live.
        let status =
            unsafe { HidP_GetValueCaps(kind, caps.as_mut_ptr(), &mut values, data.0 as isize) };
        if status != 0x0011_0000 || usize::from(values) > caps.len() {
            return None;
        }
        ids.extend(caps[..usize::from(values)].iter().map(|cap| cap.ReportID));
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() { None } else { Some(ids) }
}

fn descriptor(file: &Handle, product: u16) -> Result<DescriptorEvidence, Error> {
    let mut attrs = Attributes {
        size: size_of::<Attributes>() as u32,
        vendor: 0,
        product: 0,
        version: 0,
    };
    // SAFETY: The file handle and sized attributes record are valid.
    if unsafe { HidD_GetAttributes(file.0, &mut attrs) } == 0
        || (attrs.vendor, attrs.product) != (0x1b1c, product)
    {
        return Err(Error::DescriptorMismatch);
    }
    let mut raw = null_mut();
    // SAFETY: The open collection handle and preparsed output pointer are valid.
    if unsafe { HidD_GetPreparsedData(file.0, &mut raw) } == 0 || raw.is_null() {
        return Err(Error::DescriptorMismatch);
    }
    let data = Preparsed(raw);
    // SAFETY: The C struct contains only integers and may be zeroed.
    let mut caps: Caps = unsafe { zeroed() };
    // SAFETY: The preparsed record and correctly sized HIDP_CAPS are valid.
    let status = unsafe { HidP_GetCaps(data.0, &mut caps) };
    if status != 0x0011_0000 || (caps.page, caps.usage) != (0xff42, 1) {
        return Err(Error::DescriptorMismatch);
    }
    Ok(DescriptorEvidence {
        input_bytes: caps.input,
        output_bytes: caps.output,
        feature_bytes: caps.feature,
        input_report_ids: report_ids(&data, HidP_Input, caps.counts[1], caps.counts[2]),
        output_report_ids: report_ids(&data, HidP_Output, caps.counts[4], caps.counts[5]),
        isolated_collection: None,
    })
}

pub(super) fn inspect(shared: bool) -> Result<DescriptorEvidence, Error> {
    let path = crate::setup::mouse_path()?;
    // SAFETY: The path is terminated and desired access is zero. The scope contains no report I/O.
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            0,
            if shared { 7 } else { 0 },
            null_mut(),
            3,
            0,
            null_mut(),
        )
    };
    if raw as isize == -1 {
        return Err(Error::DescriptorOpen(io::Error::last_os_error()));
    }
    let file = Handle(raw);
    let mut evidence = descriptor(&file, 0x1b80)?;
    if crate::setup::mouse_path()? != path {
        return Err(Error::Disconnected);
    }
    TRACKER.active()?;
    if !shared {
        evidence.isolated_collection = Some(path);
    }
    Ok(evidence)
}

fn open_link(path: &[u16], active: bool) -> Result<Handle, Error> {
    // SAFETY: The private caller supplies an exact, NUL-terminated SetupAPI path.
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            if active { 0xc000_0000 } else { 0 },
            if active { 0 } else { 7 },
            null_mut(),
            3,
            if active { 0x4000_0000 } else { 0 },
            null_mut(),
        )
    };
    if raw as isize == -1 {
        let error = io::Error::last_os_error();
        return Err(if active {
            Error::TransportOpen(error)
        } else {
            Error::DescriptorOpen(error)
        });
    }
    Ok(Handle(raw))
}

pub fn inspect_link() -> Result<DescriptorEvidence, Error> {
    let path = crate::setup::hid_path(0x0c3f, 0)?;
    let file = open_link(&path, false)?;
    let evidence = descriptor(&file, 0x0c3f)?;
    if crate::setup::hid_path(0x0c3f, 0)? != path {
        return Err(Error::Disconnected);
    }
    Ok(evidence)
}

#[cfg(feature = "link-diagnostic")]
pub struct LinkCollection(Handle);

#[cfg(feature = "link-diagnostic")]
pub fn with_link_collection<T>(
    job: impl FnOnce(&LinkCollection) -> io::Result<T>,
) -> Result<T, Box<dyn std::error::Error>> {
    if cfg!(test) || std::env::var_os("GITHUB_ACTIONS").is_some() {
        return Err(Error::InvalidApproval.into());
    }
    let _lease = ProcessLease::acquire_named(r"Global\OpenPeripheral-LinkHub-Diagnostic-v1")?;
    let path = crate::setup::hid_path(0x0c3f, 0)?;
    let file = open_link(&path, true)?;
    let evidence = descriptor(&file, 0x0c3f)?;
    if evidence.input_bytes != 513
        || evidence.output_bytes != 513
        || evidence.input_report_ids.as_deref() != Some(&[0])
        || evidence.output_report_ids.as_deref() != Some(&[0])
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "LINK descriptor mismatch: in={} out={} input IDs={:?} output IDs={:?}",
                evidence.input_bytes,
                evidence.output_bytes,
                evidence.input_report_ids,
                evidence.output_report_ids
            ),
        )
        .into());
    }
    if crate::setup::hid_path(0x0c3f, 0)? != path {
        return Err(Error::Disconnected.into());
    }
    Ok(job(&LinkCollection(file))?)
}

#[cfg(feature = "link-diagnostic")]
impl LinkCollection {
    /// Upstream orderly hand-back submits the fixed hardware-mode packet without waiting for a reply.
    pub fn request_hardware_mode(&self) -> io::Result<()> {
        let mut packet = [0; 513];
        packet[..7].copy_from_slice(&[0, 0, 1, 1, 3, 0, 1]);
        transfer(
            &self.0,
            &mut packet,
            true,
            Instant::now() + Duration::from_secs(1),
            &AtomicBool::new(false),
            None,
        )
        .map_err(io::Error::other)
    }

    pub fn exchange(
        &self,
        request: &[u8; 513],
        budget: Duration,
        cancel: &AtomicBool,
    ) -> io::Result<[u8; 512]> {
        let deadline = Instant::now() + budget.min(Duration::from_secs(1));
        let mut output = *request;
        let mut input = [0; 513];
        transfer(&self.0, &mut output, true, deadline, cancel, None).map_err(io::Error::other)?;
        transfer(&self.0, &mut input, false, deadline, cancel, None).map_err(io::Error::other)?;
        if input[0] != 0 {
            return Err(io::Error::other("LINK returned an unexpected report ID"));
        }
        let mut normalized = [0; 512];
        normalized.copy_from_slice(&input[1..]);
        Ok(normalized)
    }
}

struct Pending<'a> {
    file: &'a Handle,
    event: Handle,
    state: Box<Overlapped>,
    inflight: bool,
    tracked: bool,
    completed_bytes: Option<usize>,
}

impl Completion for Pending<'_> {
    fn poll(&mut self, budget: Duration) -> Result<State, Error> {
        let millis = budget.as_millis() as u32;
        // SAFETY: The manual-reset event is live until the operation drains.
        match unsafe { WaitForSingleObject(self.event.0, millis) } {
            258 => Ok(State::Pending),
            0 => {
                let mut count = 0;
                // SAFETY: The pinned state belongs to this handle and remains valid.
                if unsafe { GetOverlappedResult(self.file.0, &mut *self.state, &mut count, 0) } != 0
                {
                    self.inflight = false;
                    self.completed_bytes = Some(count as usize);
                    return Ok(State::Complete(count as usize));
                }
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(996) {
                    return Ok(State::Pending);
                }
                Err(classify(error))
            }
            _ => Err(classify(io::Error::last_os_error())),
        }
    }

    fn cancel_and_drain(&mut self) {
        if self.inflight {
            if self.tracked {
                TRACKER.cancelling();
            }
            let mut count = 0;
            // SAFETY: CancelIoEx is scoped to this exact OVERLAPPED. Even if completion
            // races cancellation, GetOverlappedResult waits for terminal completion
            // before the worker releases the buffer, event or collection handle.
            unsafe {
                CancelIoEx(self.file.0, &mut *self.state);
                if self.tracked {
                    TRACKER.draining();
                }
                if GetOverlappedResult(self.file.0, &mut *self.state, &mut count, 1) != 0 {
                    self.completed_bytes = Some(count as usize);
                }
            }
            self.inflight = false;
        }
    }
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        self.cancel_and_drain();
    }
}

fn check(deadline: Instant, cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(Error::Deadline);
    }
    Ok(())
}

fn transfer(
    file: &Handle,
    buffer: &mut [u8],
    write: bool,
    deadline: Instant,
    cancel: &AtomicBool,
    mut evidence: Option<&mut ExperimentEvidence>,
) -> Result<(), Error> {
    check(deadline, cancel)?;
    // SAFETY: Null security and an unnamed manual-reset event are supported.
    let event = unsafe { CreateEventW(null_mut(), 1, 0, null()) };
    if event.is_null() {
        return Err(classify(io::Error::last_os_error()));
    }
    let mut operation = Pending {
        file,
        event: Handle(event),
        inflight: false,
        tracked: evidence.is_some(),
        completed_bytes: None,
        state: Box::new(Overlapped {
            internal: 0,
            internal_high: 0,
            offset: [0; 2],
            event,
        }),
    };
    check(deadline, cancel)?;
    // SAFETY: The stack buffer is borrowed for the complete transfer and the
    // stable OVERLAPPED allocation is drained before the borrow ends.
    if write && let Some(evidence) = evidence.as_deref_mut() {
        evidence.output_buffer_bytes = buffer.len();
        TRANSMISSION.store(1, Ordering::Release);
    }
    let ok = unsafe {
        if write {
            WriteFile(
                file.0,
                buffer.as_ptr(),
                buffer.len() as u32,
                null_mut(),
                &mut *operation.state,
            )
        } else {
            ReadFile(
                file.0,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                null_mut(),
                &mut *operation.state,
            )
        }
    };
    if ok == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(997) {
            return Err(classify(error));
        }
    }
    operation.inflight = true;
    let result = finish(&mut operation, deadline, cancel);
    let completed_bytes = operation.completed_bytes;
    drop(operation);
    if let Some(evidence) = evidence {
        if write {
            evidence.transmitted_bytes = completed_bytes;
            if let Some(count) = completed_bytes {
                TRANSMISSION.store(if count == buffer.len() { 2 } else { 3 }, Ordering::Release);
            }
        } else if let Some(count) = completed_bytes {
            evidence.record_input(&buffer[..count.min(buffer.len())]);
            evidence.received_bytes = Some(count);
        }
    }
    if result? != buffer.len() {
        return Err(Error::PartialTransfer);
    }
    Ok(())
}

pub(super) fn exchange(
    deadline: Instant,
    cancel: &AtomicBool,
    approved_path: &[u16],
    evidence: &mut ExperimentEvidence,
) -> Result<[u8; LENGTH - 1], Error> {
    ledger::require_clear()?;
    let path = crate::setup::mouse_path()?;
    if path != approved_path {
        return Err(Error::InvalidApproval);
    }
    check(deadline, cancel)?;
    // SAFETY: The discovered path is NUL-terminated. Open one collection with no
    // sharing and overlapped I/O. Sharing failures are terminal for this attempt.
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            0xc000_0000,
            0,
            null_mut(),
            3,
            0x4000_0000,
            null_mut(),
        )
    };
    if raw as isize == -1 {
        return Err(Error::TransportOpen(io::Error::last_os_error()));
    }
    let file = Handle(raw);
    let descriptor = descriptor(&file, 0x1b80)?;
    if !descriptor.supports_fixed_framing() {
        return Err(Error::DescriptorMismatch);
    }
    if crate::setup::mouse_path()? != path {
        return Err(Error::Disconnected);
    }
    TRACKER.active()?;
    let mut output = [0; LENGTH];
    output[..REQUEST_PREFIX.len()].copy_from_slice(&REQUEST_PREFIX);
    check(deadline, cancel)?;
    ledger::reserve_active()?;
    transfer(&file, &mut output, true, deadline, cancel, Some(evidence))?;
    let mut input = [0; LENGTH];
    transfer(&file, &mut input, false, deadline, cancel, Some(evidence))?;
    normalize(&input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn named_kernel_lease_rejects_a_second_owner() {
        let name = format!("Local\\OpenPeripheral-Lease-Test-{}", std::process::id());
        let guard = ProcessLease::acquire_named(&name).unwrap();
        std::thread::scope(|scope| {
            assert!(
                scope
                    .spawn(|| matches!(ProcessLease::acquire_named(&name), Err(Error::Contended)))
                    .join()
                    .unwrap()
            );
        });
        drop(guard);
        assert!(ProcessLease::acquire_named(&name).is_ok());
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_size: u32,
            in_size: u32,
            timeout: u32,
            security: Raw,
        ) -> Raw;
        fn ConnectNamedPipe(pipe: Raw, state: *mut Overlapped) -> i32;
    }

    #[test]
    fn kernel_cancellation_drains_pending_read_on_injected_pipe() {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name: Vec<u16> = format!(
            r"\\.\pipe\openperipheral-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )
        .encode_utf16()
        .chain([0])
        .collect();
        // SAFETY: The test supplies a valid local pipe name and requests an overlapped inbound server.
        let server =
            unsafe { CreateNamedPipeW(name.as_ptr(), 0x4000_0001, 0, 1, 0, 4096, 0, null_mut()) };
        assert_ne!(server as isize, -1, "{}", io::Error::last_os_error());
        let server = Handle(server);
        // SAFETY: This opens the injected test pipe, never a HID path.
        let peer =
            unsafe { CreateFileW(name.as_ptr(), 0x4000_0000, 0, null_mut(), 3, 0, null_mut()) };
        assert_ne!(peer as isize, -1, "{}", io::Error::last_os_error());
        let _peer = Handle(peer);
        // SAFETY: A private manual-reset event backs the overlapped record.
        let event = unsafe { CreateEventW(null_mut(), 1, 0, null()) };
        assert!(!event.is_null());
        let mut buffer = [0; LENGTH];
        let mut pending = Pending {
            file: &server,
            event: Handle(event),
            state: Box::new(Overlapped {
                internal: 0,
                internal_high: 0,
                offset: [0; 2],
                event,
            }),
            inflight: false,
            tracked: false,
            completed_bytes: None,
        };
        // SAFETY: The peer connected before this call; the records and test buffer remain live.
        assert_eq!(
            unsafe { ConnectNamedPipe(server.0, &mut *pending.state) },
            0
        );
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(535));
        // SAFETY: The pending operation is drained before the buffer is released.
        let rc = unsafe {
            ReadFile(
                server.0,
                buffer.as_mut_ptr(),
                LENGTH as u32,
                null_mut(),
                &mut *pending.state,
            )
        };
        let error = io::Error::last_os_error();
        pending.inflight = rc != 0 || error.raw_os_error() == Some(997);
        assert_eq!(rc, 0);
        assert_eq!(error.raw_os_error(), Some(997));
        assert!(matches!(
            finish(
                &mut pending,
                Instant::now() + Duration::from_secs(1),
                &AtomicBool::new(true)
            ),
            Err(Error::Cancelled)
        ));
        assert!(!pending.inflight);
        let mut count = 0;
        // SAFETY: The drained result is still readable through the live test pipe and record.
        assert_eq!(
            unsafe { GetOverlappedResult(server.0, &mut *pending.state, &mut count, 0) },
            0
        );
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(995));
    }
}
