# DS4Tray

A small open source Windows app that reads a DualShock 4 over HID and exposes it as a virtual Xbox 360 controller (ViGEmBus backend first), living in the system tray.

This is **not** a kernel driver. All of our code runs in user mode.

**Status:** early development (milestone M0, repository foundation). Nothing is usable yet.

## Documentation

- [`docs/PRD.md`](docs/PRD.md): what is being built, scope and requirements
- [`docs/PLAN.md`](docs/PLAN.md): architecture, milestones and progress
- [`docs/RESEARCH.md`](docs/RESEARCH.md): libraries, licenses and DS4 protocol cheat sheet
- [`docs/adr/`](docs/adr/): architecture decision records

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p ds4-proto -p ds4-map   # portable core, must also pass on Linux
cargo deny check licenses advisories
```

Target: `x86_64-pc-windows-msvc`, Rust stable, edition 2024.

## If the DS4 seems to have disappeared

With [HidHide](https://github.com/nefarius/HidHide) installed, DS4Tray hides the physical
controller from other programs while it runs, so games see only the virtual Xbox 360 controller.
It makes the controller visible again when you exit. If DS4Tray was killed, crashed or Windows
shut down while it ran, the controller can stay hidden. To get it back:

1. Start DS4Tray again: at start it releases anything an earlier run left hidden. Or pick
   **Restore DS4** in its tray menu.
2. If DS4Tray cannot run: open **HidHide Configuration Client**, untick the controller
   (usually "Wireless Controller") on the Devices tab, and close the client.
3. Unplug and replug the controller (or switch Bluetooth off and on).

DS4Tray never changes HidHide's global "Enable device hiding" switch.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
Third-party attributions are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
