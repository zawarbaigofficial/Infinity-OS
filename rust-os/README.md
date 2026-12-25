# Infinity OS — Rust userland

The native parts of Infinity OS. Everything here is Rust and x86_64 Linux.

| Crate | Purpose |
| --- | --- |
| `crates/infinity-desktop` | Native desktop (`eframe`/`egui` 0.29): **`infinity-desktop`** always-on-bottom background (wallpaper, shortcuts, context menu), **`infinity-panel`** always-on-top taskbar + popup windows (Start menu, quick settings, network, window menu, toast, This PC disks), and **`infinity-terminal`** (tabs, PTY, custom chrome). Shared app list/launchers in `src/apps.rs` |
| `crates/infinity-control` | Native control app: **Infinity Settings** (`infinity-settings`): themes, network, devices, accounts, updates; and **`infinity-power`**, the setuid power off/restart helper |
| `crates/egui_term` | Vendored `egui_term` (MIT) pinned to `egui 0.29`; provides the terminal widget, PTY backend and alacritty renderer |
| `crates/infinity-init` | PID 1: mounts `/proc`, `/sys`, `/dev`, `/dev/shm`, `/run`, configures `zram0`, runs the coldplug probe, starts the desktop session, reaps children |
| `crates/udev-rs` | `sysfs`/`modalias` plug-and-play driver probe (PCIe, USB, I2C, ACPI) |

App icons live in `crates/infinity-desktop/assets/` (terminal, files, Brave, Task
Manager, Notepad, Software, Settings, Network, Screenshot, This PC, Recycle Bin).
`src/icons.rs` prefers the original PNG icons installed on the system (Brave,
Infinity File Manager, Infinity Task Manager, GNOME Software, ...), falls back
to the bundled icons and resizes every icon with Lanczos3 to the exact pixel
size it is drawn at, so icons stay sharp on the software renderer. The bundled
PNGs are compiled into the binary and are **not** installed under system icon
names, so real icons such as the Brave lion stay visible. Wallpaper pictures
are in `assets/wallpapers/` and install to `/usr/share/backgrounds/infinity/`.
The taskbar window list uses `wlr-foreign-toplevel-management` (`src/windows.rs`).

## Window layout (labwc 0.9, installed from the Ubuntu 26.04 rootfs)

- `infinity-desktop` — fullscreen, borderless; labwc rule puts it in the
  **always-on-bottom** layer (apps always open above it).
- `infinity-taskbar` — always-on-top window pinned to the bottom strip
  (`MoveTo`/`ResizeTo`); `<margin bottom="56">` keeps app windows above it.
- `infinity-start`, `-quick`, `-network`, `-windowmenu`, `-toast`, `-drives` —
  always-on-top popup windows, positioned by the same rules.
- `desktop/labwc/rc.xml` is a template with `@SCREEN_W@`/`@Y_TASKBAR@`... 
  placeholders. `infinity-session.sh` detects the connected display mode from
  DRM sysfs and writes `~/.config/labwc/rc.xml` at boot.

Upstream applications are prepared by `scripts/fetch-upstream-apps.sh`:

- **Infinity File Manager** — cloned and built from source (Rust + GTK3) at
  <https://github.com/zawarbaigofficial/Infinity-File-Manager>.
- **Brave Browser** — official Debian package, extracted as the default browser.
- **Infinity Task Manager** — cloned and built from source (Rust + GTK4/
  libadwaita, meson + cargo) at
  <https://github.com/zawarbaigofficial/Infinity-Task-Manager>; the image binds
  `Ctrl+Shift+Esc`. The script builds it in an `ubuntu:26.04` container when
  the host lacks the GTK4/libadwaita dev stack.
- **Infinity Notepad** — cloned and built from source (Helix fork, Rust) at
  <https://github.com/zawarbaigofficial/InfinityNotepad>; default text editor,
  opened inside an Infinity Terminal window.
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

- `desktop/` — labwc configuration template and the live session script (sets
  `TERM=xterm-256color`, `NO_AT_BRIDGE=1`, `GTK_A11Y=none`, the WebKitGTK env
  vars; starts udev, D-Bus system and session buses, NetworkManager, PipeWire
  audio, Bluetooth, polkitd, packagekitd, seatd; generates `rc.xml` for the
  screen; starts labwc 0.9 with XWayland persistence. Services run in the
  background)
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
