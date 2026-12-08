//! Subcommand implementations. These talk to real hardware, so they are
//! exercised by `docs/HARDWARE_TEST.md` rather than by unit tests.

use std::fs::OpenOptions;
use std::io::{self, LineWriter, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use ds4_hid::{DeviceEntry, DeviceFilter, Ds4Device, Ds4Hid};
use ds4_proto::{Buttons, Dpad, OutputState, Rgb, Transport, parse_input};

use crate::{hexline, render};

/// Longest rumble `ds4ctl` will run, as a safety net.
const MAX_RUMBLE_MS: u32 = 10_000;
/// Human-readable dump prints at most one unchanged line per this interval.
const PRINT_INTERVAL: Duration = Duration::from_millis(100);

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

    let mut buf = [0u8; 128];
    let (mut total, mut rejected, mut silent) = (0u64, 0u64, 0u32);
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
        if parsed.is_err() {
            rejected += 1;
        }

        if raw {
            writeln!(out, "{}", hexline::encode(report))?;
            continue;
        }
        match parsed {
            Ok(parsed) => {
                let basic = match &parsed {
                    ds4_proto::Parsed::Full(s) => s.basic,
                    ds4_proto::Parsed::Minimal(b) => *b,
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
    eprintln!("{total} reports, {rejected} rejected by the parser");
    Ok(())
}

pub fn led(filter: &DeviceFilter, index: usize, color: &str) -> Result<()> {
    let rgb = Rgb::from_hex(color)
        .ok_or_else(|| anyhow!("invalid colour {color:?}, expected RRGGBB or #RRGGBB"))?;
    let (mut dev, _) = open(filter, index)?;
    dev.resolve_transport(1000)?;
    dev.send_output(&OutputState {
        led: rgb,
        ..OutputState::default()
    })?;
    eprintln!("lightbar set to ({}, {}, {})", rgb.r, rgb.g, rgb.b);
    Ok(())
}

pub fn rumble(filter: &DeviceFilter, index: usize, weak: u8, strong: u8, ms: u32) -> Result<()> {
    let ms = ms.min(MAX_RUMBLE_MS);
    let (mut dev, _) = open(filter, index)?;
    dev.resolve_transport(1000)?;
    let on = OutputState {
        motor_small: weak,
        motor_large: strong,
        ..OutputState::default()
    };
    let started = dev.send_output(&on);
    if started.is_ok() {
        thread::sleep(Duration::from_millis(u64::from(ms)));
    }
    // Always send the stop report, even when the start failed.
    let stopped = dev.send_output(&OutputState::default());
    started?;
    stopped?;
    eprintln!("rumbled weak={weak} strong={strong} for {ms} ms");
    Ok(())
}

pub fn calib(filter: &DeviceFilter, index: usize) -> Result<()> {
    let (mut dev, _) = open(filter, index)?;
    dev.resolve_transport(1000)?;
    let report = dev.read_calibration()?;
    println!("{}", hexline::encode(report.as_bytes()));
    Ok(())
}

fn open(filter: &DeviceFilter, index: usize) -> Result<(Ds4Device, DeviceEntry)> {
    let hid = Ds4Hid::new()?;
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
        "no DS4 found; plug it in with a data cable, close Steam/DS4Windows, and try `ds4ctl list --all`"
    }
}
