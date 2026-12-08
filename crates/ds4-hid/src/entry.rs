//! A HID device found during enumeration.

use std::ffi::CString;

use ds4_proto::Transport;
use hidapi::{BusType, DeviceInfo};

/// Bus the OS reports for a HID device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    /// The OS did not say (older backends, some drivers).
    Unknown,
    /// USB.
    Usb,
    /// Bluetooth.
    Bluetooth,
    /// Anything else (I2C, SPI).
    Other,
}

impl From<BusType> for Bus {
    fn from(bus: BusType) -> Self {
        match bus {
            BusType::Usb => Self::Usb,
            BusType::Bluetooth => Self::Bluetooth,
            BusType::Unknown => Self::Unknown,
            _ => Self::Other,
        }
    }
}

impl Bus {
    /// The matching protocol transport, when the bus tells us.
    #[must_use]
    pub fn transport(self) -> Option<Transport> {
        match self {
            Self::Usb => Some(Transport::Usb),
            Self::Bluetooth => Some(Transport::Bluetooth),
            Self::Unknown | Self::Other => None,
        }
    }
}

/// One HID collection reported by the OS. The serial number and device path
/// are deliberately not exposed: they identify a person's hardware and must
/// not end up in logs or test records.
#[derive(Debug, Clone)]
pub struct DeviceEntry {
    /// USB vendor ID.
    pub vid: u16,
    /// USB product ID.
    pub pid: u16,
    /// Product string, when available.
    pub product: Option<String>,
    /// `bcdDevice` release number.
    pub release: u16,
    /// Bus the OS reports.
    pub bus: Bus,
    /// HID usage page of the top-level collection.
    pub usage_page: u16,
    /// HID usage of the top-level collection.
    pub usage: u16,
    /// USB interface number, `-1` when not applicable.
    pub interface: i32,
    /// True when the VID/PID passes the [`crate::DeviceFilter`].
    pub is_ds4: bool,
    pub(crate) path: CString,
}

impl DeviceEntry {
    /// The OS device interface path (`\\?\hid#vid_054c&pid_09cc#...`), needed to
    /// look up the device instance ID for `HidHide`. It identifies the user's
    /// hardware: never log it or store it in fixtures.
    #[must_use]
    pub fn interface_path(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    pub(crate) fn from_info(info: &DeviceInfo, is_ds4: bool) -> Self {
        Self {
            vid: info.vendor_id(),
            pid: info.product_id(),
            product: info.product_string().map(str::to_owned),
            release: info.release_number(),
            bus: info.bus_type().into(),
            usage_page: info.usage_page(),
            usage: info.usage(),
            interface: info.interface_number(),
            is_ds4,
            path: info.path().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_mapping() {
        assert_eq!(Bus::from(BusType::Usb), Bus::Usb);
        assert_eq!(Bus::from(BusType::Bluetooth), Bus::Bluetooth);
        assert_eq!(Bus::from(BusType::Unknown), Bus::Unknown);
        assert_eq!(Bus::from(BusType::I2c), Bus::Other);
        assert_eq!(Bus::from(BusType::Spi), Bus::Other);
    }

    #[test]
    fn bus_to_transport() {
        assert_eq!(Bus::Usb.transport(), Some(Transport::Usb));
        assert_eq!(Bus::Bluetooth.transport(), Some(Transport::Bluetooth));
        assert_eq!(Bus::Unknown.transport(), None);
        assert_eq!(Bus::Other.transport(), None);
    }
}
