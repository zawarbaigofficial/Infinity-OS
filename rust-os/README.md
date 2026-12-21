# Infinity OS — Rust userland

The native parts of Infinity OS. Everything here is Rust and x86_64 Linux.

| Crate | Purpose |
| --- | --- |
| `crates/infinity-desktop` | Native desktop shell (`eframe`/`egui` 0.29): Windows 11 style theme, wallpapers, accent colour, desktop shortcuts, taskbar, Start menu, context menu, Wi-Fi/Ethernet panel, screenshot and the integrated **Infinity Terminal** (tabs, PTY, custom chrome) |
| `crates/infinity-control` | Native control app: **Infinity Settings** (`infinity-settings`): themes, network, devices, accounts, updates |
| `crates/egui_term` | Vendored `egui_term` (MIT) pinned to `egui 0.29`; provides the terminal widget, PTY backend and alacritty renderer |
| `crates/infinity-init` | PID 1: mounts `/proc`, `/sys`, `/dev`, `/dev/shm`, `/run`, configures `zram0`, runs the coldplug probe, starts the desktop session, reaps children |
| `crates/udev-rs` | `sysfs`/`modalias` plug-and-play driver probe (PCIe, USB, I2C, ACPI) |

App icons live in `crates/infinity-desktop/assets/` (terminal, files, Brave, Task
Manager, Notepad, Software, Settings, Network, Screenshot, This PC, Recycle Bin).
`src/icons.rs` prefers the original PNG icons installed on the system (Brave,
Infinity File Manager, Infinity Task Manager, GNOME Software, ...), falls back
to the bundled icons and resizes every icon with Lanczos3 to the exact pixel
size it is drawn at, so icons stay sharp on the software renderer. Wallpaper
pictures are in `assets/wallpapers/` and install to
`/usr/share/backgrounds/infinity/`. The taskbar window list uses
`wlr-foreign-toplevel-management` (`src/windows.rs`).

Upstream applications are prepared by `scripts/fetch-upstream-apps.sh`:

- **Infinity File Manager** — cloned and built from
  <https://github.com/zawarbaigofficial/Infinity-File-Manager> (Rust + Slint).
- **Brave Browser** — official Debian package, extracted as the default browser.
- **Infinity Task Manager** — latest release AppImage from
  <https://github.com/zawarbaigofficial/Infinity-Task-Manager>; the image ships
  an auto-update helper and binds `Ctrl+Shift+Esc`.
- **Infinity Notepad** — latest x64 release archive from
  <https://github.com/zawarbaigofficial/InfinityNotepad>; default text editor
  with a GitHub auto-update helper.
- **Zorin OS themes** — cloned from
  <https://github.com/ZorinOS/zorin-desktop-themes> and
  <https://github.com/ZorinOS/zorin-icon-themes> and copied into
  `/usr/share/themes` and `/usr/share/icons`.
- **Software** — Ubuntu's GNOME Software center (APT/PackageKit and
  Flatpak/Flathub only; Snap is not supported); the old Infinity Store is
  removed.
- **NetworkManager** — Ubuntu 26.04 LTS package installed inside the rootfs; the
  desktop panel and Settings use `nmcli` to scan, connect and control Wi-Fi.
- **Screenshot / time sync** — `desktop/infinity-screenshot.sh` (grim) and
  `desktop/time-sync.sh` (HTTPS clock sync).
- **Ubuntu 26.04 LTS APT** — `/etc/apt/sources.list.d/ubuntu.sources` points to
  `resolute`, updates, backports and security; `sudo apt` works in the terminal.

Support files:

- `desktop/` — labwc configuration and the live session script (sets
  `TERM=xterm-256color`, starts udev, D-Bus system and session buses,
  NetworkManager, PipeWire audio, Bluetooth, polkitd, packagekitd, seatd and
  labwc with XWayland enabled; the services run in the background)
- `boot/limine.conf` — Limine 8.x menu and kernel command lines
- `boot/initramfs-init.sh` — stage 1 live boot: finds `LiveOS/squashfs.img`,
  builds the RAM overlay, switches root
- `kernel/infinity_x64.config` — hardened kernel configuration reference
- `scripts/build-live-iso.sh` — wrapper for the repository root ISO builder
- `scripts/fetch-upstream-apps.sh` — fetches/builds Infinity Task Manager,
  Infinity Notepad, Infinity File Manager, Brave Browser and Zorin themes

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
