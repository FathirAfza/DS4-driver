//! Opening a controller and moving reports in and out.

use ds4_proto::consts::{
    BT_CALIBRATION_ID, BT_CALIBRATION_LEN, BT_INPUT_ID, BT_OUTPUT_LEN, USB_CALIBRATION_ID,
    USB_CALIBRATION_LEN, USB_INPUT_ID, USB_INPUT_LEN,
};
use ds4_proto::{CalibrationReport, OutputState, Transport, build_output, parse_calibration};
use hidapi::{HidApi, HidDevice};

use crate::Error;
use crate::entry::DeviceEntry;
use crate::filter::DeviceFilter;

/// Entry point: owns the `hidapi` context and the device list.
pub struct Ds4Hid {
    api: HidApi,
}

impl Ds4Hid {
    /// Initialises `hidapi` and enumerates devices.
    ///
    /// # Errors
    ///
    /// Fails when `hidapi` cannot be initialised.
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            api: HidApi::new()?,
        })
    }

    /// Re-enumerates devices.
    ///
    /// # Errors
    ///
    /// Fails when enumeration fails.
    pub fn refresh(&mut self) -> Result<(), Error> {
        Ok(self.api.refresh_devices()?)
    }

    /// Lists HID collections. With `all` false only DS4 matches (per `filter`)
    /// are returned; with `all` true every HID device is, flagged by `is_ds4`.
    #[must_use]
    pub fn list(&self, filter: &DeviceFilter, all: bool) -> Vec<DeviceEntry> {
        self.api
            .device_list()
            .filter_map(|info| {
                let is_ds4 = filter.matches(info.vendor_id(), info.product_id());
                (all || is_ds4).then(|| DeviceEntry::from_info(info, is_ds4))
            })
            .collect()
    }

    /// Opens a listed device.
    ///
    /// # Errors
    ///
    /// Fails when the device cannot be opened (unplugged, hidden, in use).
    pub fn open(&self, entry: &DeviceEntry) -> Result<Ds4Device, Error> {
        let dev = self.api.open_path(&entry.path)?;
        Ok(Ds4Device {
            dev,
            transport: entry.bus.transport(),
        })
    }
}

/// An opened controller.
pub struct Ds4Device {
    dev: HidDevice,
    transport: Option<Transport>,
}

impl Ds4Device {
    /// The connection type, once known from the OS bus or from a report.
    #[must_use]
    pub fn transport(&self) -> Option<Transport> {
        self.transport
    }

    /// Reads one input report into `buf` (report ID included).
    /// Returns the byte count, `0` on timeout. If the bus was unknown, the
    /// first report is used to decide between USB and Bluetooth.
    ///
    /// # Errors
    ///
    /// Fails when the read fails, for example after unplugging.
    pub fn read_input(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, Error> {
        let n = self.dev.read_timeout(buf, timeout_ms)?;
        if n > 0 && self.transport.is_none() {
            self.transport = transport_from_report(&buf[..n]);
        }
        Ok(n)
    }

    /// Reads reports until the connection type is known, or `timeout_ms` passes.
    ///
    /// # Errors
    ///
    /// Fails on read errors, or with [`Error::UnknownTransport`] on timeout.
    pub fn resolve_transport(&mut self, timeout_ms: i32) -> Result<Transport, Error> {
        let mut buf = [0u8; 128];
        for _ in 0..3 {
            if let Some(t) = self.transport {
                return Ok(t);
            }
            self.read_input(&mut buf, timeout_ms)?;
        }
        self.transport.ok_or(Error::UnknownTransport)
    }

    /// Sends rumble and lightbar state.
    ///
    /// # Errors
    ///
    /// Fails when the transport is unknown, is Bluetooth (M3), or the write fails.
    pub fn send_output(&self, out: &OutputState) -> Result<(), Error> {
        let transport = self.transport.ok_or(Error::UnknownTransport)?;
        let mut buf = [0u8; BT_OUTPUT_LEN];
        let len = prepare_output(out, transport, &mut buf)?;
        let sent = self.dev.write(&buf[..len])?;
        if sent == len {
            Ok(())
        } else {
            Err(Error::ShortWrite {
                sent,
                expected: len,
            })
        }
    }

    /// Reads the calibration feature report (raw).
    ///
    /// # Errors
    ///
    /// Fails when the transport is unknown, the read fails or the report is invalid.
    pub fn read_calibration(&self) -> Result<CalibrationReport, Error> {
        let transport = self.transport.ok_or(Error::UnknownTransport)?;
        let (id, len) = match transport {
            Transport::Usb => (USB_CALIBRATION_ID, USB_CALIBRATION_LEN),
            Transport::Bluetooth => (BT_CALIBRATION_ID, BT_CALIBRATION_LEN),
        };
        let mut buf = [0u8; BT_CALIBRATION_LEN];
        buf[0] = id;
        let n = self.dev.get_feature_report(&mut buf[..len])?;
        Ok(parse_calibration(&buf[..n], transport)?)
    }
}

/// Builds the bytes for an output report, refusing transports we cannot drive yet.
///
/// # Errors
///
/// [`Error::BluetoothUnsupported`] for Bluetooth until M3.
pub fn prepare_output(
    out: &OutputState,
    transport: Transport,
    buf: &mut [u8; BT_OUTPUT_LEN],
) -> Result<usize, Error> {
    match transport {
        Transport::Usb => Ok(build_output(out, transport, buf)),
        Transport::Bluetooth => Err(Error::BluetoothUnsupported),
    }
}

/// Guesses the connection type from an input report, for when the OS does not
/// report the bus: `0x11` is Bluetooth, a full `0x01` is USB, a short `0x01`
/// is the Bluetooth minimal report (PLAN M2).
#[must_use]
pub fn transport_from_report(report: &[u8]) -> Option<Transport> {
    match report.first() {
        Some(&USB_INPUT_ID) if report.len() >= USB_INPUT_LEN => Some(Transport::Usb),
        // Both `0x11` and a short `0x01` are Bluetooth reports.
        Some(&(BT_INPUT_ID | USB_INPUT_ID)) => Some(Transport::Bluetooth),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ds4_proto::Rgb;

    #[test]
    fn transport_guess_from_reports() {
        assert_eq!(transport_from_report(&[0x01; 64]), Some(Transport::Usb));
        assert_eq!(transport_from_report(&[0x01; 128]), Some(Transport::Usb));
        assert_eq!(
            transport_from_report(&[0x01; 10]),
            Some(Transport::Bluetooth)
        );
        assert_eq!(
            transport_from_report(&[0x11; 78]),
            Some(Transport::Bluetooth)
        );
        assert_eq!(transport_from_report(&[0x05; 32]), None);
        assert_eq!(transport_from_report(&[]), None);
    }

    #[test]
    fn usb_output_is_prepared() {
        let out = OutputState {
            led: Rgb { r: 9, g: 8, b: 7 },
            ..OutputState::default()
        };
        let mut buf = [0u8; BT_OUTPUT_LEN];
        assert_eq!(prepare_output(&out, Transport::Usb, &mut buf).unwrap(), 32);
        assert_eq!(buf[0], 0x05);
        assert_eq!(&buf[6..9], &[9, 8, 7]);
    }

    #[test]
    fn bluetooth_output_is_refused_until_m3() {
        let mut buf = [0u8; BT_OUTPUT_LEN];
        let err = prepare_output(&OutputState::default(), Transport::Bluetooth, &mut buf);
        assert!(matches!(err, Err(Error::BluetoothUnsupported)));
        assert!(
            buf.iter().all(|&b| b == 0),
            "nothing is written when refused"
        );
    }
}
