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

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
Third-party attributions are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
