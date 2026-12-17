# Infinity OS — Rust userland

The native parts of Infinity OS. Everything here is Rust and x86_64 Linux.

| Crate | Purpose |
| --- | --- |
| `crates/infinity-desktop` | Native desktop shell (`eframe`/`egui` 0.29): Windows 11 style theme, wallpaper, desktop shortcuts, taskbar, Start menu, Wi-Fi panel and the integrated **Infinity Terminal** (tabs, PTY, custom chrome) |
| `crates/egui_term` | Vendored `egui_term` (MIT) pinned to `egui 0.29`; provides the terminal widget, PTY backend and alacritty renderer |
| `crates/infinity-init` | PID 1: mounts `/proc`, `/sys`, `/dev`, `/dev/shm`, `/run`, configures `zram0`, runs the coldplug probe, starts the desktop session, reaps children |
| `crates/udev-rs` | `sysfs`/`modalias` plug-and-play driver probe (PCIe, USB, I2C, ACPI) |

The terminal icon lives in `crates/infinity-desktop/assets/infinity-terminal.png`.

Upstream applications are prepared by `scripts/fetch-upstream-apps.sh`:

- **Infinity File Manager** — cloned and built from
  <https://github.com/zawarbaigofficial/Infinity-File-Manager> (Rust + Slint).
- **Brave Browser** — official Debian package, extracted as the default browser.
- **Infinity Task Manager** — latest release AppImage from
  <https://github.com/zawarbaigofficial/Infinity-Task-Manager>; the image ships
  an auto-update helper and binds `Ctrl+Shift+Esc`.
- **NetworkManager** — host package copied into the image; the desktop Wi-Fi
  panel uses `nmcli` to scan, connect and disconnect.

Support files:

- `desktop/` — labwc configuration and the live session script (sets
  `TERM=xterm-256color`, starts dbus, NetworkManager, seatd and labwc)
- `boot/limine.conf` — Limine 8.x menu and kernel command lines
- `boot/initramfs-init.sh` — stage 1 live boot: finds `LiveOS/squashfs.img`,
  builds the RAM overlay, switches root
- `kernel/infinity_x64.config` — hardened kernel configuration reference
- `scripts/build-live-iso.sh` — wrapper for the repository root ISO builder
- `scripts/fetch-upstream-apps.sh` — fetches/builds Infinity Task Manager,
  Infinity File Manager and Brave Browser

## Build

```bash
cargo build --workspace --release
```

System packages for the GUI crates and upstream apps on Ubuntu 24.04:

```bash
sudo apt install -y build-essential pkg-config cmake ninja-build \
  libgtk-3-dev libfontconfig1-dev libxkbcommon-dev libwayland-dev libx11-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxcb-icccm4-dev libxcb-keysyms1-dev libxcb-image0-dev libxcb-randr0-dev \
  libxcb-util0-dev libxkbcommon-x11-dev libx11-xcb-dev \
  network-manager wpasupplicant wl-clipboard
```

## Add the upstream apps

```bash
bash rust-os/scripts/fetch-upstream-apps.sh   # writes build/apps/...
sudo ./build-live-iso.sh                      # picks them up from APPS_DIR
```
