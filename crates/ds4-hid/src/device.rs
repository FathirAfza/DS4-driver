//! Opening a controller and moving reports in and out.

use ds4_proto::consts::{
    BT_CALIBRATION_ID, BT_CALIBRATION_LEN, BT_INPUT_ID, BT_OUTPUT_LEN, USB_CALIBRATION_ID,
    USB_CALIBRATION_LEN, USB_INPUT_ID, USB_INPUT_LEN,
};
use std::cell::Cell;
use std::thread;
use std::time::{Duration, Instant};

use ds4_proto::{
    CalibrationReport, OutputState, Transport, build_output, parse_calibration, parse_input,
};
use hidapi::{HidApi, HidDevice};

use crate::Error;
use crate::activation::{Activation, FeatureRead, OutputMethod};
use crate::entry::DeviceEntry;
use crate::filter::DeviceFilter;
use crate::stats::LinkMode;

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
            output_method: Cell::new(OutputMethod::Write),
        })
    }
}

/// How long [`Ds4Device::activate_bluetooth`] waits for a full report.
const ACTIVATION_WAIT: Duration = Duration::from_secs(3);
/// Buffer size SDL uses for feature reads; Windows may insist on a size at
/// least as large as the biggest feature report of the collection.
const FEATURE_BUF_LEN: usize = 64;
/// Windows `ERROR_BUSY`: "The requested resource is in use". Seen on hardware
/// while a controller was reconnecting (2 of 20 sessions).
const OS_ERROR_BUSY: i32 = 170;
/// Tries per feature read when Windows says the device is busy.
const FEATURE_BUSY_TRIES: u32 = 5;
const FEATURE_BUSY_PAUSE: Duration = Duration::from_millis(100);
/// Activation rounds before giving up on full report mode.
const ACTIVATION_ROUNDS: u32 = 2;

/// A feature report as read from the device.
struct RawFeature {
    buffer_len: usize,
    bytes: usize,
    data: [u8; FEATURE_BUF_LEN],
}

/// An opened controller.
pub struct Ds4Device {
    dev: HidDevice,
    transport: Option<Transport>,
    output_method: Cell<OutputMethod>,
}

impl Ds4Device {
    /// The connection type, once known from the OS bus or from a report.
    #[must_use]
    pub fn transport(&self) -> Option<Transport> {
        self.transport
    }

    /// How output reports are being sent (changes if the Bluetooth fallback kicks in).
    #[must_use]
    pub fn output_method(&self) -> OutputMethod {
        self.output_method.get()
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

    /// Sends rumble and lightbar state. On Bluetooth, if `write` fails the
    /// report is retried through `HidD_SetOutputReport`, and that method is
    /// kept for later sends.
    ///
    /// # Errors
    ///
    /// Fails when the transport is unknown or every send method fails.
    pub fn send_output(&self, out: &OutputState) -> Result<(), Error> {
        let transport = self.transport.ok_or(Error::UnknownTransport)?;
        let mut buf = [0u8; BT_OUTPUT_LEN];
        let len = build_output(out, transport, &mut buf);
        self.write_report(&buf[..len], transport)
    }

    fn write_report(&self, data: &[u8], transport: Transport) -> Result<(), Error> {
        if self.output_method.get() == OutputMethod::SetOutputReport {
            return Ok(self.dev.send_output_report(data)?);
        }
        let first = match self.dev.write(data) {
            Ok(sent) if write_complete(sent, data.len()) => Ok(()),
            Ok(sent) => Err(Error::ShortWrite {
                sent,
                expected: data.len(),
            }),
            Err(e) => Err(Error::Hid(e)),
        };
        match (first, transport) {
            (Ok(()), _) => Ok(()),
            (Err(first_error), Transport::Bluetooth) => {
                match self.dev.send_output_report(data) {
                    Ok(()) => {
                        self.output_method.set(OutputMethod::SetOutputReport);
                        Ok(())
                    }
                    // Report the original failure: it is the one users should see first.
                    Err(_) => Err(first_error),
                }
            }
            (Err(e), Transport::Usb) => Err(e),
        }
    }

    /// Reads the calibration feature report (raw). On Bluetooth this is `0x05`.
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
        let raw = self
            .read_feature(id, &[len, FEATURE_BUF_LEN])
            .map_err(Error::Feature)?;
        Ok(parse_calibration(&raw.data[..raw.bytes], transport)?)
    }

    /// Switches a Bluetooth controller into full report mode and reports what
    /// happened step by step: read feature `0x02` and `0x05`, send `initial`
    /// as output report `0x11`, then wait up to three seconds for a full input
    /// report. Step failures are recorded, not fatal, so a hardware run shows
    /// which step Windows or the controller refused.
    ///
    /// # Errors
    ///
    /// [`Error::NotBluetooth`] when the controller is not known to be on Bluetooth.
    pub fn activate_bluetooth(&mut self, initial: &OutputState) -> Result<Activation, Error> {
        if self.transport != Some(Transport::Bluetooth) {
            return Err(Error::NotBluetooth);
        }
        let mut act = Activation::empty();
        for round in 1..=ACTIVATION_ROUNDS {
            act = self.activation_round(*initial);
            act.rounds = round;
            if act.mode == Some(LinkMode::Full) {
                break;
            }
        }
        Ok(act)
    }

    /// One pass of the activation recipe.
    fn activation_round(&mut self, initial: OutputState) -> Activation {
        let mut act = Activation::empty();
        act.feature_0x02 = self
            .read_feature(USB_CALIBRATION_ID, &[FEATURE_BUF_LEN, USB_CALIBRATION_LEN])
            .map(|r| r.summary());
        act.feature_0x05 = self
            .read_feature(BT_CALIBRATION_ID, &[FEATURE_BUF_LEN, BT_CALIBRATION_LEN])
            .map(|r| r.summary());
        act.output = self
            .send_output(&initial)
            .map(|()| self.output_method.get())
            .map_err(|e| e.to_string());

        let deadline = Instant::now() + ACTIVATION_WAIT;
        let mut buf = [0u8; 128];
        while Instant::now() < deadline && act.mode != Some(LinkMode::Full) {
            match self.read_input(&mut buf, 250) {
                Ok(0) => {}
                Ok(n) => {
                    let report = &buf[..n];
                    act.first_report.get_or_insert((report[0], n));
                    match parse_input(report, Transport::Bluetooth) {
                        Ok(parsed) => act.mode = Some(LinkMode::of(&parsed)),
                        Err(_) => act.rejected += 1,
                    }
                }
                Err(e) => {
                    act.read_error = Some(e.to_string());
                    break;
                }
            }
        }
        act
    }

    /// Reads a feature report, trying each buffer length in turn until one works.
    /// A "device busy" error is retried a few times before moving on.
    fn read_feature(&self, id: u8, lens: &[usize]) -> Result<RawFeature, String> {
        let mut errors = Vec::new();
        for &len in lens {
            for attempt in 1..=FEATURE_BUSY_TRIES {
                let mut data = [0u8; FEATURE_BUF_LEN];
                data[0] = id;
                match self.dev.get_feature_report(&mut data[..len]) {
                    Ok(bytes) => {
                        return Ok(RawFeature {
                            buffer_len: len,
                            bytes,
                            data,
                        });
                    }
                    Err(e) if is_busy(&e) && attempt < FEATURE_BUSY_TRIES => {
                        thread::sleep(FEATURE_BUSY_PAUSE);
                    }
                    Err(e) => {
                        errors.push(format!("buffer {len}: {e}"));
                        break;
                    }
                }
            }
        }
        Err(errors.join("; "))
    }
}

impl RawFeature {
    fn summary(&self) -> FeatureRead {
        FeatureRead {
            buffer_len: self.buffer_len,
            bytes: self.bytes,
        }
    }
}

/// True for the Windows "resource in use" error, which usually passes in moments.
fn is_busy(err: &hidapi::HidError) -> bool {
    matches!(err, hidapi::HidError::IoError { error } if error.raw_os_error() == Some(OS_ERROR_BUSY))
}

/// Whether a `write` of `expected` bytes went through. hidapi on Windows pads
/// a short report up to the collection's output report length and returns that
/// padded count (547 for a 78-byte Bluetooth report, seen on hardware), so
/// only fewer bytes than we sent is a short write.
fn write_complete(sent: usize, expected: usize) -> bool {
    sent >= expected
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

    #[test]
    fn only_the_busy_error_is_retried() {
        let busy = hidapi::HidError::IoError {
            error: std::io::Error::from_raw_os_error(170),
        };
        let invalid = hidapi::HidError::IoError {
            error: std::io::Error::from_raw_os_error(87),
        };
        assert!(is_busy(&busy));
        assert!(!is_busy(&invalid));
    }

    #[test]
    fn padded_writes_count_as_complete() {
        assert!(write_complete(78, 78));
        assert!(write_complete(547, 78), "Windows pads to the report length");
        assert!(!write_complete(77, 78));
        assert!(!write_complete(0, 78));
    }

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
}
