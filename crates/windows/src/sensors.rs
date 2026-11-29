// SPDX-License-Identifier: GPL-3.0-only
//! Read-only adapter for the OpenLinkHubWindows Sensors shared-memory ABI.
//! Adapted from CodeCat04 and contributors' sensors/shared.rs and src/sensors.rs
//! at ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55.

use std::{
    io,
    mem::size_of,
    ptr::read_volatile,
    sync::atomic::{Ordering, fence},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::{
        Memory::{
            FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW,
            UnmapViewOfFile,
        },
        SystemInformation::GetTickCount64,
    },
};

#[repr(C)]
#[derive(Clone, Copy)]
struct Shared {
    magic: u32,
    version: u32,
    seq: u32,
    status: u32,
    cpu_temp: f32,
    vendor: u32,
    updated_tick_ms: u64,
    reserved: [u32; 8],
}

#[derive(Clone, Copy, Debug)]
pub struct CpuTemperature {
    pub celsius: f32,
    pub sample_tick_ms: u64,
    pub age_ms: u64,
}

fn validate(sample: Shared, tick: u64) -> io::Result<CpuTemperature> {
    if sample.magic != 0x5348_4c4f || sample.version != 1 {
        return Err(io::Error::other("Unrecognized OpenLinkHub Sensors format"));
    }
    if sample.status != 0 {
        return Err(io::Error::other(format!(
            "OpenLinkHub Sensors status {}",
            sample.status
        )));
    }
    let age = tick
        .checked_sub(sample.updated_tick_ms)
        .filter(|&age| age <= 5_000);
    if !matches!(sample.vendor, 1 | 2)
        || sample.updated_tick_ms == 0
        || !(0.0..=110.0).contains(&sample.cpu_temp)
        || age.is_none()
    {
        return Err(io::Error::other("CPU temperature unavailable or stale"));
    }
    Ok(CpuTemperature {
        celsius: sample.cpu_temp,
        sample_tick_ms: sample.updated_tick_ms,
        age_ms: age.expect("fresh sample age"),
    })
}

struct Mapping(HANDLE, MEMORY_MAPPED_VIEW_ADDRESS);

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: Both resources are owned by this wrapper.
        unsafe {
            UnmapViewOfFile(self.1);
            CloseHandle(self.0);
        }
    }
}

pub fn cpu_temperature() -> io::Result<CpuTemperature> {
    // SAFETY: The mapping name is a terminated static string. No write access is requested.
    let handle = unsafe {
        OpenFileMappingW(
            FILE_MAP_READ,
            0,
            windows_sys::w!(r"Global\OpenLinkHubSensors"),
        )
    };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle is live and the requested region covers exactly the published ABI.
    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size_of::<Shared>()) };
    if view.Value.is_null() {
        let error = io::Error::last_os_error();
        // SAFETY: Mapping failed, so only the open handle is owned.
        unsafe {
            CloseHandle(handle);
        }
        return Err(error);
    }
    let mapping = Mapping(handle, view);
    let ptr = mapping.1.Value.cast::<Shared>();
    for _ in 0..3 {
        // SAFETY: The page-aligned view covers this layout and remains mapped for the read.
        let before = unsafe { read_volatile(&raw const (*ptr).seq) };
        if before & 1 != 0 {
            continue;
        }
        fence(Ordering::SeqCst);
        // SAFETY: The ABI contains only integer and floating-point fields, with no references.
        let sample = unsafe { read_volatile(ptr) };
        fence(Ordering::SeqCst);
        // SAFETY: The mapping is still live and the tick API has no arguments.
        let after = unsafe { read_volatile(&raw const (*ptr).seq) };
        if before == after && sample.seq == before {
            return validate(sample, unsafe { GetTickCount64() });
        }
    }
    Err(io::Error::other("CPU sensor changed while reading"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_supported_fresh_package_temperatures() {
        let sample = Shared {
            magic: 0x5348_4c4f,
            version: 1,
            seq: 2,
            status: 0,
            cpu_temp: 42.5,
            vendor: 1,
            updated_tick_ms: 1000,
            reserved: [0; 8],
        };
        assert_eq!(validate(sample, 1100).unwrap().celsius, 42.5);
        assert!(validate(sample, 999).is_err());
        assert!(validate(sample, 7000).is_err());
        assert!(
            validate(
                Shared {
                    cpu_temp: f32::NAN,
                    ..sample
                },
                1100
            )
            .is_err()
        );
        assert!(
            validate(
                Shared {
                    status: 2,
                    ..sample
                },
                1100
            )
            .is_err()
        );
    }
}
