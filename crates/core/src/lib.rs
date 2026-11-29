// SPDX-License-Identifier: GPL-3.0-only
pub mod inventory;
pub mod transport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsbId {
    pub vendor: u16,
    pub product: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HidIdentity {
    pub usb: UsbId,
    pub interface: u8,
    pub usage_page: u16,
    pub usage_id: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firmware {
    pub major: u8,
    pub minor: u8,
    pub build: u16,
}

impl std::fmt::Display for Firmware {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.build)
    }
}
