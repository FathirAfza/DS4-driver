//! `ds4ctl`: developer CLI for inspecting and testing DualShock 4 hardware.

mod commands;
mod hexline;
mod rate;
mod render;
mod run;
mod watch;

use anyhow::{Result, anyhow};
use clap::{Parser, Subcommand};
use ds4_hid::{DeviceFilter, parse_vid_pid};

#[derive(Parser)]
#[command(
    name = "ds4ctl",
    version,
    about = "Developer CLI for DualShock 4 hardware tests"
)]
struct Cli {
    /// Index of the controller among the matching devices (see `list`).
    #[arg(long, short, global = true, default_value_t = 0)]
    device: usize,

    /// Extra controller to accept, as hex `VID:PID` (for clones). Repeatable.
    #[arg(long, global = true, value_name = "VID:PID")]
    allow: Vec<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List DS4 controllers (or every HID device with --all).
    List {
        /// Show all HID devices, not only DS4 matches.
        #[arg(long)]
        all: bool,
    },
    /// Print input reports. With --raw: one hex line per report on stdout, for fixtures.
    Dump {
        /// Print raw hex only (redirect to `fixtures/*.hex`); notes go to stderr.
        #[arg(long)]
        raw: bool,
        /// Stop after this many reports (0 = until Ctrl+C).
        #[arg(long, default_value_t = 200)]
        count: u64,
        /// Write the raw hex to this file instead of stdout (refuses to overwrite).
        /// Prefer this over `>`: Windows PowerShell 5.1 redirects as UTF-16.
        #[arg(long, requires = "raw", value_name = "FILE")]
        out: Option<std::path::PathBuf>,
    },
    /// Set the lightbar colour, as `RRGGBB` or `#RRGGBB`.
    Led {
        /// Colour. In shells that treat `#` as a comment, leave the `#` out.
        color: String,
    },
    /// Rumble for a while, then stop. Values are 0 to 255.
    Rumble {
        /// Small, light motor.
        weak: u8,
        /// Large, heavy motor.
        strong: u8,
        /// Duration in milliseconds (at most 10000).
        ms: u32,
    },
    /// Read the calibration feature report and print it as hex.
    Calib,
    /// Present the controller as a virtual Xbox 360 pad until Ctrl+C (needs ViGEmBus).
    /// Latency statistics are logged every 10 s at debug level.
    Run {
        /// Where the virtual controller comes from.
        #[arg(long, value_enum, default_value_t = run::BackendArg::Vigem)]
        backend: run::BackendArg,
        /// Label for the latency lines: what you are doing while it runs.
        #[arg(long, value_enum, default_value_t = run::ScenarioArg::Idle)]
        scenario: run::ScenarioArg,
        /// Log verbosity (debug shows the latency statistics).
        #[arg(long, value_enum, default_value_t = run::LogArg::Debug)]
        log: run::LogArg,
    },
    /// Bluetooth only: send `hw_control = 0xC0 | interval` and measure how fast reports
    /// arrive (PRD D7 experiment). Switch the controller off and on between runs.
    Rate {
        /// Report interval to send: 0 (none, today's default), 1, 2 or 4.
        #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=4))]
        interval: u8,
        /// Measuring time in seconds.
        #[arg(long, default_value_t = 10)]
        secs: u64,
    },
    /// Reconnect test: wait for the controller to connect N times (switch it off and on).
    Watch {
        /// Stop after this many successful connections.
        #[arg(long, default_value_t = 20)]
        cycles: u32,
        /// Give up after this many seconds.
        #[arg(long, default_value_t = 900)]
        timeout_secs: u64,
    },
}

fn filter_from(allow: &[String]) -> Result<DeviceFilter> {
    let extra = allow
        .iter()
        .map(|text| {
            parse_vid_pid(text)
                .ok_or_else(|| anyhow!("invalid --allow {text:?}, expected VID:PID in hex"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(DeviceFilter::new(extra))
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let filter = filter_from(&cli.allow)?;
    match cli.command {
        Command::List { all } => commands::list(&filter, all),
        Command::Dump { raw, count, out } => {
            commands::dump(&filter, cli.device, raw, count, out.as_deref())
        }
        Command::Led { color } => commands::led(&filter, cli.device, &color),
        Command::Rumble { weak, strong, ms } => {
            commands::rumble(&filter, cli.device, weak, strong, ms)
        }
        Command::Calib => commands::calib(&filter, cli.device),
        Command::Rate { interval, secs } => rate::rate(&filter, cli.device, interval, secs),
        Command::Run {
            backend,
            scenario,
            log,
        } => run::run(&filter, cli.device, backend, scenario, log),
        Command::Watch {
            cycles,
            timeout_secs,
        } => watch::watch(&filter, cli.device, cycles, timeout_secs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_dump_options() {
        let cli =
            Cli::try_parse_from(["ds4ctl", "dump", "--raw", "--count", "5", "-d", "1"]).unwrap();
        assert_eq!(cli.device, 1);
        assert!(matches!(
            cli.command,
            Command::Dump {
                raw: true,
                count: 5,
                out: None
            }
        ));
        let cli = Cli::try_parse_from(["ds4ctl", "dump"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Dump {
                raw: false,
                count: 200,
                out: None
            }
        ));
    }

    #[test]
    fn parses_watch_with_defaults_and_overrides() {
        let cli = Cli::try_parse_from(["ds4ctl", "watch"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Watch {
                cycles: 20,
                timeout_secs: 900
            }
        ));
        let cli = Cli::try_parse_from(["ds4ctl", "watch", "--cycles", "3", "--timeout-secs", "60"])
            .unwrap();
        assert!(matches!(
            cli.command,
            Command::Watch {
                cycles: 3,
                timeout_secs: 60
            }
        ));
        assert!(Cli::try_parse_from(["ds4ctl", "watch", "--cycles", "x"]).is_err());
    }

    #[test]
    fn parses_run_options() {
        let cli = Cli::try_parse_from(["ds4ctl", "run"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Run {
                backend: run::BackendArg::Vigem,
                scenario: run::ScenarioArg::Idle,
                log: run::LogArg::Debug
            }
        ));
        let cli = Cli::try_parse_from([
            "ds4ctl",
            "run",
            "--backend",
            "null",
            "--scenario",
            "lightbar",
            "--log",
            "info",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::Run {
                backend: run::BackendArg::Null,
                scenario: run::ScenarioArg::Lightbar,
                log: run::LogArg::Info
            }
        ));
        assert!(Cli::try_parse_from(["ds4ctl", "run", "--backend", "nope"]).is_err());
    }

    #[test]
    fn parses_rate_options() {
        let cli = Cli::try_parse_from(["ds4ctl", "rate"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Rate {
                interval: 0,
                secs: 10
            }
        ));
        let cli =
            Cli::try_parse_from(["ds4ctl", "rate", "--interval", "4", "--secs", "30"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Rate {
                interval: 4,
                secs: 30
            }
        ));
        assert!(Cli::try_parse_from(["ds4ctl", "rate", "--interval", "5"]).is_err());
        // 3 is within the clap range but is rejected by the command itself.
        assert!(Cli::try_parse_from(["ds4ctl", "rate", "--interval", "3"]).is_ok());
    }

    #[test]
    fn parses_the_stress_scenario() {
        let cli = Cli::try_parse_from(["ds4ctl", "run", "--scenario", "stress"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Run {
                scenario: run::ScenarioArg::Stress,
                ..
            }
        ));
    }

    #[test]
    fn out_requires_raw() {
        assert!(Cli::try_parse_from(["ds4ctl", "dump", "--out", "x.hex"]).is_err());
        let cli = Cli::try_parse_from(["ds4ctl", "dump", "--raw", "--out", "x.hex"]).unwrap();
        assert!(matches!(cli.command, Command::Dump { out: Some(_), .. }));
    }

    #[test]
    fn parses_rumble_and_rejects_out_of_range() {
        let cli = Cli::try_parse_from(["ds4ctl", "rumble", "255", "0", "500"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Rumble {
                weak: 255,
                strong: 0,
                ms: 500
            }
        ));
        assert!(Cli::try_parse_from(["ds4ctl", "rumble", "256", "0", "500"]).is_err());
        assert!(Cli::try_parse_from(["ds4ctl", "rumble", "1", "2"]).is_err());
    }

    #[test]
    fn allow_option_is_global_and_validated() {
        let cli = Cli::try_parse_from(["ds4ctl", "list", "--allow", "1234:5678"]).unwrap();
        let filter = filter_from(&cli.allow).unwrap();
        assert!(filter.matches(0x1234, 0x5678));
        assert!(filter_from(&["nonsense".to_owned()]).is_err());
    }
}
