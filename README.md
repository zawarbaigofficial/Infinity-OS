# Infinity OS

Infinity OS is a lightweight x86_64 Linux live system for laptops and USB flash
drives. It boots straight into a native Rust desktop with a modern Windows 11
style: bloom wallpaper, desktop shortcuts, centered taskbar, Start menu, Wi-Fi
panel and a built-in tabbed terminal.

| App | What it does | Source |
| --- | --- | --- |
| **Infinity Desktop** | Native Rust desktop shell (egui/eframe): wallpaper, shortcuts, taskbar, Start menu, Wi-Fi panel | `rust-os/crates/infinity-desktop` |
| **Infinity Terminal** | Integrated multi-tab terminal (egui_term + real PTY, `xterm-256color`, tabbed, copy/paste) | `rust-os/crates/infinity-desktop` + vendored `egui_term` |
| **Infinity File Manager** | Modern two-pane file manager (Rust + Slint) | [zawarbaigofficial/Infinity-File-Manager](https://github.com/zawarbaigofficial/Infinity-File-Manager) |
| **Brave Browser** | Default web browser | [brave/brave-browser](https://github.com/brave/brave-browser) |
| **Infinity Task Manager** | System monitor with processes, performance, startup apps, services and disk usage. Opens with `Ctrl+Shift+Esc` and auto-updates from its GitHub releases | [zawarbaigofficial/Infinity-Task-Manager](https://github.com/zawarbaigofficial/Infinity-Task-Manager) |
| **NetworkManager** | Wi-Fi and network connections (used by the desktop Wi-Fi panel) | Ubuntu package |
| **infinity-init** | PID 1 init (mounts, zram, coldplug, session) | Infinity OS crate |
| **udev-rs** | Plug-and-play driver probe from `sysfs` | Infinity OS crate |

The desktop is labwc (Wayland compositor) running `infinity-desktop`, built with
egui/eframe 0.29. The bootloader is Limine, hybrid UEFI and BIOS.

## Get the ISO from GitHub Actions

1. Open the **Actions** tab, pick the newest **Build Infinity OS live ISO** run
   and download the `infinity-os-live-iso` artifact.
2. Or open that run's **Summary** page and use the download button next to the
   artifact: `infinity-os-1.4-x86_64-live.iso` plus `.sha256`.
3. Push a tag such as `v1.4.1` to also attach the ISO to a GitHub Release.

The workflow `.github/workflows/build-live-iso.yml` builds the ISO, then runs a
headless QEMU boot test. The run shows the live boot lines (`live image found`,
`switching to the live root`, `userspace ready`, `starting labwc desktop`,
`native desktop ready`) as notices.

## Write the ISO to a USB stick

```bash
lsblk                                  # find your USB device, e.g. /dev/sdb
sudo dd if=infinity-os-1.4-x86_64-live.iso of=/dev/sdX bs=4M status=progress oflag=sync
```

Boot the laptop from the stick with its boot menu key (F12, F11, F9 or Esc).
The live system keeps every change in RAM; the stick is never written.

## Build the ISO yourself (Ubuntu 24.04 or newer)

```bash
sudo apt install -y build-essential pkg-config cmake ninja-build \
  libgtk-3-dev libfontconfig1-dev libxkbcommon-dev libwayland-dev libx11-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxcb-icccm4-dev libxcb-keysyms1-dev libxcb-image0-dev libxcb-randr0-dev \
  libxcb-util0-dev libxkbcommon-x11-dev libx11-xcb-dev \
  squashfs-tools xorriso mtools cpio gzip zstd busybox-static debootstrap kmod \
  cage labwc seatd dbus network-manager wpasupplicant wl-clipboard \
  libnss3 libatk-bridge2.0-0t64 libatk1.0-0t64 libcups2t64 libasound2t64 \
  libxcomposite1 libxdamage1 libxrandr2 libxfixes3 libxshmfence1 \
  libgl1-mesa-dri libegl1 libgles2 libgbm1 fonts-dejavu-core

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

bash rust-os/scripts/fetch-upstream-apps.sh   # Infinity Task Manager, Infinity File Manager, Brave
sudo ./build-live-iso.sh
```

The script does five things:

1. Builds the Rust workspace (`cargo build --workspace --release`).
2. Runs `debootstrap` minbase only — no packages are installed inside the image.
3. Copies the desktop runtime (labwc, seatd, NetworkManager), the Infinity
   binaries and every shared library they need from the build host.
4. Takes the kernel, modules and firmware, then packs `LiveOS/squashfs.img` and
   an initramfs with exactly the modules the live boot needs (storage, ISO9660,
   squashfs, overlay, loop).
5. Writes the hybrid BIOS + UEFI ISO with Limine and `xorriso`.

The fetch script clones and builds **Infinity File Manager** from GitHub,
extracts the latest **Infinity Task Manager** AppImage and unpacks the **Brave Browser**
Debian package into `build/apps`. Useful settings: `ISO_NAME`, `DISTRO_SUITE`,
`MIRROR`, `APPS_DIR`, `SKIP_RUST_BUILD=1`, `SKIP_ROOTFS=1`.

## Test the ISO in QEMU

```bash
qemu-system-x86_64 -enable-kvm -m 4G -smp 4 \
  -bios /usr/share/ovmf/OVMF.fd \
  -cdrom infinity-os-1.4-x86_64-live.iso
```

## Repository layout

```
rust-os/
  crates/infinity-desktop  Native Rust desktop shell + Infinity Terminal (egui/eframe)
  crates/egui_term         Vendored egui 0.29 terminal widget
  crates/infinity-init     PID 1 init
  crates/udev-rs           Hardware probe
  desktop/                 labwc configuration and live session script
  boot/                    Limine config and the live boot init script
  scripts/                 Upstream app fetcher, ISO build wrapper
build-live-iso.sh          ISO builder (local and CI)
.github/workflows/         GitHub Actions live ISO build
```

## Notes about the upstream projects

- **Infinity File Manager** is a Linux-only Rust + Slint application. The build
  script installs it with the Slint software renderer so it works on the
  Pixman-only live session.
- **Infinity Task Manager** is packaged from its latest release AppImage
  (WebKitGTK and GTK 3 are bundled inside the AppImage). At runtime a small
  helper checks GitHub for a newer release and updates it in the background.
  `Ctrl+Shift+Esc` opens it from the desktop and from any labwc window.
- **Brave Browser** is extracted from the official Brave Debian package and set
  as the default browser for `http`, `https` and `text/html`.
- **NetworkManager** is started by the live session; the desktop Wi-Fi panel
  uses `nmcli` to scan and connect.
