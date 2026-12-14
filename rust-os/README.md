# Infinity OS — Rust userland

The native parts of Infinity OS. Everything here is Rust and x86_64 Linux.

| Crate | Purpose |
| --- | --- |
| `crates/infinity-init` | PID 1: mounts `/proc`, `/sys`, `/dev`, `/dev/shm`, `/run`, configures `zram0`, runs the coldplug probe, starts the desktop session, reaps children |
| `crates/udev-rs` | `sysfs`/`modalias` plug-and-play driver probe (PCIe, USB, I2C, ACPI) |
| `crates/cratefiles` | File manager (`eframe`/`egui`): tabs, two panes, preview, filter, sort, delete |
| `crates/forgeterm` | Terminal emulator (`eframe`/`egui` + `portable-pty`) |
| `crates/horizon-browser` | Web browser (`tao` + `wry`, WebKitGTK) |

Support files:

- `desktop/` — labwc window manager, waybar taskbar, wofi start menu, session script
- `boot/limine.conf` — Limine 8.x menu and kernel command lines
- `boot/initramfs-init.sh` — stage 1 live boot: finds `LiveOS/squashfs.img`, builds the RAM overlay, switches root
- `kernel/infinity_x64.config` — hardened kernel configuration reference
- `scripts/build-live-iso.sh` — wrapper for the repository root ISO builder
- `scripts/fetch-upstream-apps.sh` — collects Mission Center and the rustyfiles reference clone

## Build

```bash
cargo build --workspace --release
```

System packages for the GUI crates on Ubuntu 24.04:

```bash
sudo apt install -y build-essential pkg-config libgtk-3-dev \
  libwebkit2gtk-4.1-dev libxkbcommon-dev libwayland-dev libx11-dev
```

## Add Mission Center

Mission Center is built by its own project (GTK 4.22 + libadwaita 1.9, meson).
The live image uses the official portable AppImage:

```bash
bash rust-os/scripts/fetch-upstream-apps.sh   # writes build/apps/mission-center
sudo ./build-live-iso.sh                      # picks it up from APPS_DIR
```

## About rustyfiles

`gelenmedya/rustyfiles` is a Windows and macOS file manager. Its UI crate
(`rf-app`) is built on GPUI and its platform layer (`rf-win`) uses Win32 and COM,
so it does not compile for Linux. CrateFiles repeats the parts that matter on a
Linux desktop (tabs, dual panes, quick preview, places, filter and sort) in a
small `eframe` binary. The upstream tree is cloned by the fetch script for
reference only.
