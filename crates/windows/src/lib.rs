// SPDX-License-Identifier: GPL-3.0-only
use openperipheral_core::inventory::{Entry, Inventory};
use std::io;

pub mod mouse;
#[cfg(windows)]
pub mod sensors;
#[cfg(windows)]
pub mod link {
    pub use crate::mouse::native::inspect_link;
    #[cfg(feature = "link-diagnostic")]
    pub use crate::mouse::native::{LinkCollection, with_link_collection};
}

pub struct WindowsInventory;

impl Inventory for WindowsInventory {
    fn enumerate(&self) -> io::Result<Vec<Entry>> {
        #[cfg(windows)]
        {
            setup::enumerate()
        }
        #[cfg(not(windows))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Windows SetupAPI required",
            ))
        }
    }
}

#[cfg(windows)]
mod setup {
    use super::*;
    use openperipheral_core::inventory::{Kind, parse};
    use std::{
        ffi::c_void,
        mem::{size_of, zeroed},
        ptr::{null, null_mut},
    };

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    static HID: Guid = Guid(
        0x4d1e55b2,
        0xf16f,
        0x11cf,
        [0x88, 0xcb, 0, 0x11, 0x11, 0, 0, 0x30],
    );
    #[repr(C)]
    struct PropertyKey {
        format: Guid,
        id: u32,
    }
    const BUS_DESCRIPTION: PropertyKey = PropertyKey {
        format: Guid(
            0x540b947e,
            0x8b40,
            0x45bc,
            [0xa8, 0xa2, 0x6a, 0x0b, 0x89, 0x4c, 0xbd, 0xa2],
        ),
        id: 4,
    };

    #[repr(C)]
    struct DeviceInfo {
        size: u32,
        class: Guid,
        dev_inst: u32,
        reserved: usize,
    }
    #[repr(C)]
    struct InterfaceInfo {
        size: u32,
        class: Guid,
        flags: u32,
        reserved: usize,
    }
    type Handle = *mut c_void;
    #[link(name = "setupapi")]
    unsafe extern "system" {
        fn SetupDiGetClassDevsW(
            class: *const Guid,
            enumerator: *const u16,
            hwnd: Handle,
            flags: u32,
        ) -> Handle;
        fn SetupDiEnumDeviceInfo(set: Handle, index: u32, data: *mut DeviceInfo) -> i32;
        fn SetupDiDestroyDeviceInfoList(set: Handle) -> i32;
        fn SetupDiEnumDeviceInterfaces(
            set: Handle,
            device: *const DeviceInfo,
            class: *const Guid,
            index: u32,
            interface: *mut InterfaceInfo,
        ) -> i32;
        fn SetupDiGetDeviceInterfaceDetailW(
            set: Handle,
            interface: *mut InterfaceInfo,
            detail: *mut c_void,
            size: u32,
            required: *mut u32,
            device: *mut DeviceInfo,
        ) -> i32;
        fn SetupDiGetDeviceRegistryPropertyW(
            set: Handle,
            data: *mut DeviceInfo,
            key: u32,
            kind: *mut u32,
            buffer: *mut u8,
            size: u32,
            required: *mut u32,
        ) -> i32;
        fn SetupDiGetDevicePropertyW(
            set: Handle,
            data: *mut DeviceInfo,
            key: *const PropertyKey,
            kind: *mut u32,
            buffer: *mut u8,
            size: u32,
            required: *mut u32,
            flags: u32,
        ) -> i32;
    }

    // Device paths are kept inside the transport boundary and never included in diagnostics.
    pub(super) fn mouse_path() -> Result<Vec<u16>, crate::mouse::Error> {
        hid_path(0x1b80, 1)
    }

    pub(super) fn hid_path(product: u16, number: u8) -> Result<Vec<u16>, crate::mouse::Error> {
        const DETAIL_SIZE: u32 = if size_of::<usize>() == 8 { 8 } else { 6 };
        let os = || crate::mouse::Error::Os(io::Error::last_os_error());
        // SAFETY: The HID interface GUID is valid; remaining optional pointers are null.
        let handle = unsafe { SetupDiGetClassDevsW(&HID, null(), null_mut(), 2 | 16) };
        if handle as isize == -1 {
            return Err(os());
        }
        let set = Set(handle);
        let mut candidates = Vec::new();
        for index in 0..u32::MAX {
            // SAFETY: FFI records contain integer fields and allow zero initialization.
            let mut interface: InterfaceInfo = unsafe { zeroed() };
            interface.size = size_of::<InterfaceInfo>() as u32;
            // SAFETY: The information set and interface record are live.
            if unsafe { SetupDiEnumDeviceInterfaces(set.0, null(), &HID, index, &mut interface) }
                == 0
            {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(259) {
                    break;
                }
                return Err(crate::mouse::Error::Os(error));
            }
            let mut required = 0;
            // SAFETY: This documented sizing call supplies no output buffer.
            let ok = unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    set.0,
                    &mut interface,
                    null_mut(),
                    0,
                    &mut required,
                    null_mut(),
                )
            };
            if ok != 0
                || io::Error::last_os_error().raw_os_error() != Some(122)
                || !(DETAIL_SIZE..=65536).contains(&required)
                || required % 2 != 0
            {
                return Err(crate::mouse::Error::DescriptorMismatch);
            }
            let mut detail = vec![0u32; (required as usize).div_ceil(4)];
            detail[0] = DETAIL_SIZE;
            // SAFETY: DeviceInfo may be zeroed and receives its required structure size.
            let mut device: DeviceInfo = unsafe { zeroed() };
            device.size = size_of::<DeviceInfo>() as u32;
            // SAFETY: The aligned allocation covers the requested byte count.
            if unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    set.0,
                    &mut interface,
                    detail.as_mut_ptr().cast(),
                    required,
                    null_mut(),
                    &mut device,
                )
            } == 0
            {
                return Err(os());
            }
            let mut read = |key| {
                strings(7, |ty, buffer, size, needed| {
                    // SAFETY: The installed device record and property buffers are live.
                    unsafe {
                        SetupDiGetDeviceRegistryPropertyW(
                            set.0,
                            &mut device,
                            key,
                            ty,
                            buffer,
                            size,
                            needed,
                        )
                    }
                })
                .map_err(crate::mouse::Error::Os)
            };
            let mut ids = read(1)?;
            ids.extend(read(2)?);
            let entry = parse(Kind::Hid, &ids, None);
            let matched = if product == 0x1b80 && number == 1 {
                crate::mouse::matches_mouse(&entry)
            } else {
                entry.kind == Kind::Hid
                    && entry
                        .id
                        .is_some_and(|id| id.vendor == 0x1b1c && id.product == product)
                    && entry.interface == Some(number)
                    && entry.collection.is_none()
                    && entry.usage == Some((0xff42, 1))
            };
            if matched {
                // SAFETY: DevicePath starts at byte offset 4 within this Windows record.
                let path = unsafe {
                    std::slice::from_raw_parts(
                        detail.as_ptr().add(1).cast::<u16>(),
                        (required as usize - 4) / 2,
                    )
                };
                let end = path
                    .iter()
                    .position(|c| *c == 0)
                    .filter(|end| *end != 0)
                    .ok_or(crate::mouse::Error::DescriptorMismatch)?;
                candidates.push((entry, path[..=end].to_vec()));
            }
        }
        if product == 0x1b80 && number == 1 {
            return crate::mouse::unique(candidates);
        }
        let mut paths = candidates.into_iter().map(|(_, path)| path);
        let path = paths.next().ok_or(crate::mouse::Error::NoMatch)?;
        if paths.next().is_some() {
            return Err(crate::mouse::Error::Ambiguous);
        }
        Ok(path)
    }
    struct Set(Handle);
    impl Drop for Set {
        fn drop(&mut self) {
            // SAFETY: This guard owns a valid SetupAPI info set.
            unsafe { SetupDiDestroyDeviceInfoList(self.0) };
        }
    }

    fn strings(
        expected: u32,
        mut read: impl FnMut(*mut u32, *mut u8, u32, *mut u32) -> i32,
    ) -> io::Result<Vec<String>> {
        let mut kind = 0;
        let mut size = 0;
        if read(&mut kind, null_mut(), 0, &mut size) == 0 {
            let error = io::Error::last_os_error();
            match error.raw_os_error() {
                Some(13 | 1168) => return Ok(Vec::new()),
                Some(122) => {}
                _ => return Err(error),
            }
        }
        if size == 0 {
            return Ok(Vec::new());
        }
        if size > 65536 || size % 2 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid SetupAPI property size",
            ));
        }
        let mut buffer = vec![0u16; size as usize / 2];
        let mut consumed = 0;
        if read(&mut kind, buffer.as_mut_ptr().cast(), size, &mut consumed) == 0 {
            let error = io::Error::last_os_error();
            return if matches!(error.raw_os_error(), Some(13 | 1168)) {
                Ok(Vec::new())
            } else {
                Err(error)
            };
        }
        if kind != expected || consumed > size || consumed % 2 != 0 {
            return Ok(Vec::new());
        }
        Ok(buffer[..consumed as usize / 2]
            .split(|c| *c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect())
    }

    pub fn enumerate() -> io::Result<Vec<Entry>> {
        let mut entries = Vec::new();
        let usb = [b'U' as u16, b'S' as u16, b'B' as u16, 0];
        for kind in [Kind::Usb, Kind::Hid] {
            let (class, enumerator, flags) = match kind {
                Kind::Usb => (null(), usb.as_ptr(), 2 | 4),
                Kind::Hid => (&raw const HID, null(), 2 | 16),
            };
            // SAFETY: GUID and UTF-16 enumerator pointers are valid, or null as documented.
            let handle = unsafe { SetupDiGetClassDevsW(class, enumerator, null_mut(), flags) };
            if handle as isize == -1 {
                return Err(io::Error::last_os_error());
            }
            let set = Set(handle);
            for index in 0..u32::MAX {
                // SAFETY: DeviceInfo is an integer/pointer-width C structure with a valid zero state.
                let mut info: DeviceInfo = unsafe { zeroed() };
                info.size = size_of::<DeviceInfo>() as u32;
                // SAFETY: Set is alive and the struct size field is initialized.
                if unsafe { SetupDiEnumDeviceInfo(set.0, index, &mut info) } == 0 {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() == Some(259) {
                        break;
                    }
                    return Err(error);
                }
                let mut registry = |key, expected| {
                    strings(expected, |ty, buffer, size, needed| {
                        // SAFETY: strings supplies either null/zero or an aligned buffer of at least size bytes.
                        unsafe {
                            SetupDiGetDeviceRegistryPropertyW(
                                set.0, &mut info, key, ty, buffer, size, needed,
                            )
                        }
                    })
                };
                let mut ids = registry(1, 7)?;
                ids.extend(registry(2, 7)?);
                let fallback = registry(0, 1)?.into_iter().next();
                let description = strings(18, |ty, buffer, size, needed| {
                    // SAFETY: The set, device descriptor, key and property buffer are valid.
                    unsafe {
                        SetupDiGetDevicePropertyW(
                            set.0,
                            &mut info,
                            &BUS_DESCRIPTION,
                            ty,
                            buffer,
                            size,
                            needed,
                            0,
                        )
                    }
                })?
                .into_iter()
                .next()
                .or(fallback);
                entries.push(parse(kind, &ids, description));
            }
        }
        Ok(entries)
    }
}

pub fn potential_conflicts() -> io::Result<Vec<&'static str>> {
    #[cfg(windows)]
    {
        processes::potential_conflicts()
    }
    #[cfg(not(windows))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows process snapshot required",
        ))
    }
}

#[cfg(windows)]
mod processes {
    use std::{
        ffi::c_void,
        io,
        mem::{size_of, zeroed},
    };

    const KNOWN: &[&str] = &[
        "icue.exe",
        "corsair.service.exe",
        "corsairdevicecontrolservice.exe",
        "icuedevicepluginhost.exe",
        "corsairicueservice.exe",
        "openrgb.exe",
        "linkmystic.exe",
        "openlinkhub.exe",
        "fancontrol.exe",
    ];

    #[repr(C)]
    struct ProcessEntry {
        size: u32,
        usage: u32,
        process_id: u32,
        heap_id: usize,
        module_id: u32,
        threads: u32,
        parent_id: u32,
        base_priority: i32,
        flags: u32,
        image: [u16; 260],
    }
    type Handle = *mut c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
        fn CloseHandle(snapshot: Handle) -> i32;
    }
    struct Snapshot(Handle);
    impl Drop for Snapshot {
        fn drop(&mut self) {
            // SAFETY: The snapshot owns this valid kernel handle.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn potential_conflicts() -> io::Result<Vec<&'static str>> {
        // SAFETY: TH32CS_SNAPPROCESS builds a system process snapshot and ignores PID.
        let handle = unsafe { CreateToolhelp32Snapshot(2, 0) };
        if handle as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        let snapshot = Snapshot(handle);
        // SAFETY: ProcessEntry has only integer fields and is valid when zero-initialized.
        let mut entry: ProcessEntry = unsafe { zeroed() };
        entry.size = size_of::<ProcessEntry>() as u32;
        // SAFETY: Snapshot is live and entry has the required size.
        let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) };
        let mut found = Vec::new();
        while more != 0 {
            let image = entry.image.split(|c| *c == 0).next().unwrap_or_default();
            let image = String::from_utf16_lossy(image);
            if let Some(&name) = KNOWN.iter().find(|name| image.eq_ignore_ascii_case(name))
                && !found.contains(&name)
            {
                found.push(name);
            }
            // SAFETY: The live snapshot and initialized entry may be reused for the next item.
            more = unsafe { Process32NextW(snapshot.0, &mut entry) };
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(18) {
            return Err(error);
        }
        found.sort_unstable();
        Ok(found)
    }
}
