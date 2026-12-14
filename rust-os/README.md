# Infinity OS — Pure Rust Userland & Live USB Workspace

This directory contains the **pure Rust** crates for Infinity OS (separate from the TypeScript/React browser simulator in `/src`):

- `crates/infinity-init` — PID 1 Rust init binary (mounts `/proc`, `/sys`, `/dev`, `/run`, configures `zram0`, triggers hardware coldplug, launches desktop session)
- `crates/udev-rs` — Pure Rust sysfs/modalias plug-and-play hardware driver loader for PCIe, USB, I2C, and ACPI devices
- `crates/cratefiles` — Native Rust GUI file manager (`eframe`/`egui`)
- `crates/horizon-browser` — Native Rust web browser (`tao` + `wry` WebKitGTK)
- `crates/forgeterm` — Native Rust PTY terminal emulator (`eframe`/`egui` + `portable-pty`)
- `kernel/infinity_x64.config` — Hardened x86_64 kernel configuration fragment
- `boot/limine.cfg` — Limine UEFI + BIOS hybrid boot configuration
- `scripts/build-live-iso.sh` — SquashFS + Limine ISO packaging script

## Build on Linux (x86_64)

```bash
cd rust-os
cargo build --workspace --release
```

System packages needed on Ubuntu/Debian for building the GUI & WebView crates (`wry`, `eframe`):
```bash
sudo apt install -y build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev \
  libxkbcommon-dev libwayland-dev squashfs-tools xorriso
```
