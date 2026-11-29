// SPDX-License-Identifier: GPL-3.0-only
//! Machine-wide interrupted-operation ledger. Called while the global mutex is owned.
use super::Error;

trait Store {
    fn load(&self) -> Result<u32, Error>;
    fn persist(&self, marker: u32) -> Result<(), Error>;
}

fn reserve(store: &impl Store) -> Result<(), Error> {
    if store.load()? != 0 {
        return Err(Error::UnresolvedOperation);
    }
    store.persist(1)
}

#[cfg(any(test, feature = "mouse-firmware-experiment"))]
fn initialize_store_if_absent(store: &impl Store) -> Result<(), Error> {
    match store.load() {
        Err(Error::RecoveryRequired) => store.persist(0),
        Ok(0) => Ok(()),
        Ok(_) => Err(Error::UnresolvedOperation),
        Err(error) => Err(error),
    }
}

#[cfg(windows)]
mod registry {
    use super::*;
    use std::{
        io,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::System::Registry::*;

    const KEY: *const u16 = windows_sys::w!("SOFTWARE\\OpenPeripheral\\Bench");
    const VALUE: *const u16 = windows_sys::w!("DarkCoreInterruptedOperationV1");

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: This is an owned registry key handle.
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn result(status: u32) -> Result<(), Error> {
        if status == 0 {
            Ok(())
        } else {
            Err(Error::Os(io::Error::from_raw_os_error(status as i32)))
        }
    }

    impl Key {
        fn open(recovery: bool) -> Result<Self, Error> {
            let mut handle = null_mut();
            // SAFETY: The key path is terminated and the output points to writable storage.
            let status = unsafe {
                if recovery {
                    RegCreateKeyExW(
                        HKEY_LOCAL_MACHINE,
                        KEY,
                        0,
                        null(),
                        0,
                        KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY,
                        null(),
                        &mut handle,
                        null_mut(),
                    )
                } else {
                    RegOpenKeyExW(
                        HKEY_LOCAL_MACHINE,
                        KEY,
                        0,
                        KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY,
                        &mut handle,
                    )
                }
            };
            if !recovery && status == 2 {
                return Err(Error::RecoveryRequired);
            }
            result(status)?;
            Ok(Self(handle))
        }
    }

    impl Store for Key {
        fn load(&self) -> Result<u32, Error> {
            let mut marker = 0u32;
            let mut length = 4u32;
            // SAFETY: The DWORD destination and byte count match the requested registry type.
            let status = unsafe {
                RegGetValueW(
                    self.0,
                    null(),
                    VALUE,
                    RRF_RT_REG_DWORD,
                    null_mut(),
                    (&mut marker as *mut u32).cast(),
                    &mut length,
                )
            };
            if status == 2 {
                return Err(Error::RecoveryRequired);
            }
            result(status)?;
            if length != 4 {
                return Err(Error::UnresolvedOperation);
            }
            Ok(marker)
        }

        fn persist(&self, marker: u32) -> Result<(), Error> {
            // SAFETY: The DWORD bytes and the opened key live across the call.
            result(unsafe {
                RegSetValueExW(
                    self.0,
                    VALUE,
                    0,
                    REG_DWORD,
                    marker.to_le_bytes().as_ptr(),
                    4,
                )
            })?;
            // SAFETY: The key remains live until the hive flush completes.
            result(unsafe { RegFlushKey(self.0) })
        }
    }

    pub(super) fn reserve_active() -> Result<(), Error> {
        reserve(&Key::open(false)?)
    }
    pub(super) fn require_clear() -> Result<(), Error> {
        if Key::open(false)?.load()? == 0 {
            Ok(())
        } else {
            Err(Error::UnresolvedOperation)
        }
    }
    pub(super) fn recover() -> Result<(), Error> {
        Key::open(true)?.persist(0)
    }

    #[cfg(feature = "mouse-firmware-experiment")]
    pub(super) fn initialize_if_absent() -> Result<(), Error> {
        initialize_store_if_absent(&Key::open(true)?)
    }
}

#[cfg(windows)]
pub(super) fn reserve_active() -> Result<(), Error> {
    registry::reserve_active()
}

#[cfg(windows)]
pub(super) fn require_clear() -> Result<(), Error> {
    registry::require_clear()
}

#[cfg(windows)]
pub(super) fn recover() -> Result<(), Error> {
    registry::recover()
}

#[cfg(all(windows, feature = "mouse-firmware-experiment"))]
pub(super) fn initialize_if_absent() -> Result<(), Error> {
    registry::initialize_if_absent()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Injected {
        marker: Cell<u32>,
        fail_flush: bool,
    }
    impl Store for Injected {
        fn load(&self) -> Result<u32, Error> {
            Ok(self.marker.get())
        }
        fn persist(&self, value: u32) -> Result<(), Error> {
            self.marker.set(value);
            if self.fail_flush {
                Err(Error::RecoveryRequired)
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn initialization_leaves_existing_marker_untouched() {
        let drive = Injected {
            marker: Cell::new(1),
            fail_flush: true,
        };
        assert!(matches!(
            initialize_store_if_absent(&drive),
            Err(Error::UnresolvedOperation)
        ));
        assert_eq!(drive.marker.get(), 1);
        drive.marker.set(0);
        initialize_store_if_absent(&drive).unwrap();
    }

    #[test]
    fn failed_flush_and_restarted_workers_never_get_a_second_reservation() {
        let drive = Injected {
            marker: Cell::new(0),
            fail_flush: true,
        };
        assert!(matches!(reserve(&drive), Err(Error::RecoveryRequired)));
        let restarted = Injected {
            marker: Cell::new(drive.marker.get()),
            fail_flush: false,
        };
        assert!(matches!(
            reserve(&restarted),
            Err(Error::UnresolvedOperation)
        ));
        restarted.marker.set(99);
        assert!(matches!(
            reserve(&restarted),
            Err(Error::UnresolvedOperation)
        ));
        restarted.persist(0).unwrap();
        reserve(&restarted).unwrap();
        assert!(matches!(
            reserve(&restarted),
            Err(Error::UnresolvedOperation)
        ));
    }
}
