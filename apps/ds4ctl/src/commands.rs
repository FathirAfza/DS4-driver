//! Subcommand implementations. These talk to real hardware, so they are
//! exercised by `docs/HARDWARE_TEST.md` rather than by unit tests.

use std::fs::OpenOptions;
use std::io::{self, LineWriter, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use ds4_hid::{Activation, DeviceEntry, DeviceFilter, Ds4Device, Ds4Hid, LinkMode, ReportCounters};
use ds4_proto::{Buttons, Dpad, OutputState, Parsed, Rgb, Transport, parse_input};

use crate::{hexline, render};

/// Longest rumble `ds4ctl` will run, as a safety net.
const MAX_RUMBLE_MS: u32 = 10_000;
/// Human-readable dump prints at most one unchanged line per this interval.
const PRINT_INTERVAL: Duration = Duration::from_millis(100);
/// Dim blue, close to the controller's own idle colour. Sent while activating
/// Bluetooth so that commands other than `led` do not blank the lightbar.
const IDLE_LED: Rgb = Rgb { r: 0, g: 0, b: 64 };

pub fn list(filter: &DeviceFilter, all: bool) -> Result<()> {
    let hid = Ds4Hid::new()?;
    let entries = hid.list(filter, all);
    if entries.is_empty() {
        eprintln!("{}", no_device_hint(all));
        return Ok(());
    }
    print!("{}", render::device_table(&entries));
    Ok(())
}

pub fn dump(
    filter: &DeviceFilter,
    index: usize,
    raw: bool,
    count: u64,
    out_path: Option<&Path>,
) -> Result<()> {
    let (mut dev, entry) = open(filter, index)?;
    eprintln!(
        "opened {}",
        entry.product.as_deref().unwrap_or("controller")
    );
    prepare(&mut dev, idle_output())?;

    let mut buf = [0u8; 128];
    let mut counters = ReportCounters::default();
    let (mut total, mut silent) = (0u64, 0u32);
    let mut warned_minimal = false;
    let mut last_buttons: Option<(Buttons, Dpad)> = None;
    let mut last_print: Option<Instant> = None;
    let mut out: Box<dyn Write> = match out_path {
        // `create_new` refuses to overwrite an existing capture.
        Some(path) => Box::new(LineWriter::new(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .with_context(|| {
                    format!("cannot create {} (it must not exist yet)", path.display())
                })?,
        )),
        None => Box::new(io::stdout()),
    };

    while count == 0 || total < count {
        let n = dev.read_input(&mut buf, 1000)?;
        if n == 0 {
            silent += 1;
            if silent >= 5 {
                bail!("no report for 5 seconds; is the controller still connected and awake?");
            }
            continue;
        }
        silent = 0;
        total += 1;
        let report = &buf[..n];
        let transport = dev.transport().unwrap_or(Transport::Usb);
        let parsed = parse_input(report, transport);
        counters.record(&parsed);
        if !warned_minimal && matches!(parsed, Ok(Parsed::Minimal(_))) {
            warned_minimal = true;
            eprintln!("{}", render::DEGRADED_WARNING);
        }

        if raw {
            writeln!(out, "{}", hexline::encode(report))?;
            continue;
        }
        match parsed {
            Ok(parsed) => {
                let basic = match &parsed {
                    Parsed::Full(s) => s.basic,
                    Parsed::Minimal(b) => *b,
                };
                let now = (basic.buttons, basic.dpad);
                let changed = last_buttons != Some(now);
                let due = last_print.is_none_or(|t| t.elapsed() >= PRINT_INTERVAL);
                if changed || due {
                    writeln!(out, "{}", render::describe(&parsed))?;
                    last_buttons = Some(now);
                    last_print = Some(Instant::now());
                }
            }
            Err(err) => writeln!(out, "rejected ({n} bytes, id {:#04x}): {err}", report[0])?,
        }
    }
    out.flush()?;
    eprintln!("{}", counters.summary());
    if counters.degraded() {
        eprintln!("{}", render::DEGRADED_WARNING);
    }
    Ok(())
}

pub fn led(filter: &DeviceFilter, index: usize, color: &str) -> Result<()> {
    let rgb = Rgb::from_hex(color)
        .ok_or_else(|| anyhow!("invalid colour {color:?}, expected RRGGBB or #RRGGBB"))?;
    let (mut dev, _) = open(filter, index)?;
    let state = OutputState {
        led: rgb,
        ..OutputState::default()
    };
    prepare(&mut dev, state)?;
    dev.send_output(&state)?;
    eprintln!("lightbar set to ({}, {}, {})", rgb.r, rgb.g, rgb.b);
    Ok(())
}

pub fn rumble(filter: &DeviceFilter, index: usize, weak: u8, strong: u8, ms: u32) -> Result<()> {
    let ms = ms.min(MAX_RUMBLE_MS);
    let (mut dev, _) = open(filter, index)?;
    prepare(&mut dev, idle_output())?;
    let on = OutputState {
        motor_small: weak,
        motor_large: strong,
        led: IDLE_LED,
        ..OutputState::default()
    };
    let started = dev.send_output(&on);
    if started.is_ok() {
        thread::sleep(Duration::from_millis(u64::from(ms)));
    }
    // Always send the stop report, even when the start failed.
    let stopped = dev.send_output(&idle_output());
    started?;
    stopped?;
    eprintln!("rumbled weak={weak} strong={strong} for {ms} ms");
    Ok(())
}

pub fn calib(filter: &DeviceFilter, index: usize) -> Result<()> {
    let (mut dev, _) = open(filter, index)?;
    prepare(&mut dev, idle_output())?;
    let report = dev.read_calibration()?;
    println!("{}", hexline::encode(report.as_bytes()));
    Ok(())
}

/// Output state used when a command has no lightbar colour of its own.
pub fn idle_output() -> OutputState {
    OutputState {
        led: IDLE_LED,
        ..OutputState::default()
    }
}

/// Resolves the connection type and, on Bluetooth, switches the controller
/// into full report mode, printing every step to stderr. Returns the activation
/// record for Bluetooth, `None` for USB.
pub fn prepare(dev: &mut Ds4Device, initial: OutputState) -> Result<Option<Activation>> {
    let transport = dev.resolve_transport(1000)?;
    if transport != Transport::Bluetooth {
        return Ok(None);
    }
    eprintln!("bluetooth: activating full report mode");
    let activation = dev.activate_bluetooth(&initial)?;
    for line in activation.summary() {
        eprintln!("  {line}");
    }
    if activation.mode != Some(LinkMode::Full) {
        eprintln!("warning: the controller did not enter full report mode");
    }
    Ok(Some(activation))
}

pub fn open(filter: &DeviceFilter, index: usize) -> Result<(Ds4Device, DeviceEntry)> {
    let hid = Ds4Hid::new()?;
    open_from(&hid, filter, index)
}

/// Opens the `index`-th matching device from an existing enumeration.
pub fn open_from(
    hid: &Ds4Hid,
    filter: &DeviceFilter,
    index: usize,
) -> Result<(Ds4Device, DeviceEntry)> {
    let mut entries = hid.list(filter, false);
    if index >= entries.len() {
        bail!(
            "{} (asked for device {index}, found {})",
            no_device_hint(false),
            entries.len()
        );
    }
    let entry = entries.swap_remove(index);
    let dev = hid.open(&entry).with_context(|| {
        "could not open the controller; close Steam and DS4Windows, and check HidHide is not hiding it"
    })?;
    Ok((dev, entry))
}

fn no_device_hint(all: bool) -> &'static str {
    if all {
        "no HID devices found"
    } else {
        "no DS4 found; plug it in with a data cable (or turn it on for Bluetooth), close Steam/DS4Windows, and try `ds4ctl list --all`"
    }
}
