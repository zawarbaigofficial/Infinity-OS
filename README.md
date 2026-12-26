# Infinity OS

Infinity OS is a lightweight x86_64 Linux live system for laptops and USB flash
drives, built on the **Ubuntu 26.04 LTS (resolute)** archive. It boots straight
into a native Rust desktop with a modern Windows 11 style: wallpapers,
personalization, desktop shortcuts, centered taskbar, Start menu, real Wi-Fi and
Ethernet, battery/time status, right-click desktop menu, screenshots, a full
Settings app, GNOME Software (Ubuntu APT packages and Flatpak), Infinity Notepad
and a real compositor-managed Infinity Terminal window.

Inside the terminal `sudo apt update`, `sudo apt upgrade` and
`sudo apt install <package>` work against the Ubuntu 26.04 LTS repositories.

| App | What it does | Source |
| --- | --- | --- |
| **Infinity Desktop** | Native Rust desktop background (egui/eframe): wallpapers, accent colours, shortcuts with drag-and-drop, desktop context menu. Runs as an always-on-bottom window so apps always open above it | `rust-os/crates/infinity-desktop` (`infinity-desktop`) |
| **Infinity Panel** | Always-on-top taskbar and its popup windows: Start menu, quick settings, Wi-Fi/Ethernet panel, per-window menu, toasts and **This PC** (disks and partitions with mount/unmount/open) | `rust-os/crates/infinity-desktop` (`infinity-panel`) |
| **Infinity Terminal** | Real compositor-managed Wayland window with tabs, a real PTY (`xterm-256color`), copy/paste, snap/maximize/Alt+Tab, green "pro Linux" palette and prompt `user@Infinitylinux` | `rust-os/crates/infinity-desktop` + vendored `egui_term` |
| **Infinity File Manager** | Modern tabbed file manager with split view, previews and embedded terminal (Rust + GTK3) | [zawarbaigofficial/Infinity-File-Manager](https://github.com/zawarbaigofficial/Infinity-File-Manager) |
| **Brave Browser** | Default web browser | [brave/brave-browser](https://github.com/brave/brave-browser) |
| **Infinity Task Manager** | System monitor with processes, performance, startup apps, services and disk usage (Rust + GTK4/libadwaita). Opens in a window with `Ctrl+Shift+Esc` | [zawarbaigofficial/Infinity-Task-Manager](https://github.com/zawarbaigofficial/Infinity-Task-Manager) |
| **Infinity Settings** | Real settings app: system, themes/icons/cursors/accent with live system-wide sync, collapsible sidebar, network, devices, apps, accounts, time/language, keyboard, mouse/touchpad, privacy, firewall and Ubuntu updates | `rust-os/crates/infinity-control` |
| **Software** | Ubuntu's GNOME Software center for `.deb` (APT/PackageKit) and Flatpak (Flathub) packages. Snap is not supported. | `gnome-software` (Ubuntu package) |
| **Infinity Notepad** | Default text editor (Helix fork, Rust), opened in an Infinity Terminal window | [zawarbaigofficial/InfinityNotepad](https://github.com/zawarbaigofficial/InfinityNotepad) |
| **Screenshot** | Wayland screen capture with `grim` to `Pictures` in your home folder (Print key or desktop menu) | `grim` + `desktop/infinity-screenshot.sh` |
| **NetworkManager** | Real Wi-Fi/Ethernet connections from Ubuntu 26.04 LTS, used by the desktop panel and Settings | Ubuntu package |
| **Install Infinity OS** | Disk installer (language, keyboard, timezone, hostname, user, password, sudo, partitioning with automatic mode or cfdisk, GRUB UEFI/BIOS) | `rust-os/desktop/infinity-install.sh` |
| **infinity-init** | PID 1 init (mounts, zram, coldplug, session) | Infinity OS crate |
| **udev-rs** | Plug-and-play driver probe from `sysfs` | Infinity OS crate |

The desktop is labwc 0.9 (Wayland compositor, installed from the Ubuntu 26.04
LTS rootfs packages with Xwayland and XWayland persistence) running the native
Rust `infinity-desktop` background and `infinity-panel` taskbar, built with
egui/eframe 0.29. labwc handles real window management: move, resize, snap
(`Super+Left/Right/Up/Down`), maximize (`Super+A`), minimize (`Super+H`), close
(`Super+Q`), Alt+Tab / Alt+Shift+Tab, and four workspaces (`Super+1..4`,
`Super+Shift+1..4` moves the active window).

Window stacking works like Windows: the desktop background is a fullscreen
**always-on-bottom** window, the taskbar is an **always-on-top** window pinned to
the bottom strip, and labwc reserves that strip (`<margin bottom="56">`) so
normal and maximized apps never cover the taskbar. The taskbar lists real open
windows from `wlr-foreign-toplevel-management`: click to focus (or minimize the
active one), middle-click to close, right-click for Switch/Restore, Minimize,
Maximize and Close. Every app window gets a real labwc titlebar with minimize,
maximize and close buttons (also when maximized). New windows cascade, so
several windows can be open at the same time. Desktop icons sit in a
multi-column grid above the taskbar and can be dragged to reorder them. GTK themes and icon packs come from the Zorin OS
GitHub organization and Settings applies theme, icon, cursor, accent, dark/light
mode and taskbar layout to the whole system live (`labwc --reconfigure`,
GTK 3/4 settings, gsettings). See `docs/DESKTOP-CUSTOMIZATION.md`. The taskbar quick settings panel
(clock or battery button on the right) shows Wi-Fi, battery, display and recent
notifications, with fast controls for network, Settings, Task Manager,
screenshots and power. Power off and restart go through the setuid
`/usr/bin/infinity-power` helper. Display scaling (`ui_scale`, 75-200%) is in
Settings → Mouse & touchpad. The touchpad uses libinput category `touchpad`
with tap-to-click, tap-and-drag and disable-while-typing. **This PC** lists all
internal partitions, USB sticks and NTFS/exFAT drives and mounts them with
`udisks2`. XWayland is enabled so Wine and other X11 apps run on the
Wayland session. The bootloader is Limine, hybrid UEFI and BIOS.

## Download Infinity-OS 1.0 Beta

There is one rolling beta release. Its tag is always `v1.0.0-beta` (no numbered
beta tags); each passing `main` build replaces the old release and its tag.

1. Open the **Releases** page and download **Infinity-OS 1.0 Beta**:
   `infinity-os-1.0.0-beta-x86_64-live.iso` plus its `.sha256` checksum.
2. Every passing build also keeps the ISO as a workflow artifact. Open the
   **Actions** tab, pick the newest **Build Infinity OS live ISO** run and
   download `infinity-os-live-iso` (30 days) or
   `infinity-os-live-iso-main-<run>` (14 days).
3. The `release` job reads the `RELEASE` file, replaces the rolling beta
   release with the tested ISO, and deletes older releases and tags so only
   the latest beta remains. Change the tag and name in `RELEASE` for the
   next version.

The workflow `.github/workflows/build-live-iso.yml` builds the ISO, then runs a
headless QEMU boot test. The run shows the live boot lines (`live image found`,
`switching to the live root`, `userspace ready`, `starting labwc desktop`,
`native desktop ready`) as notices.

## Write the ISO to a USB stick

```bash
lsblk                                  # find your USB device, e.g. /dev/sdb
sudo dd if=infinity-os-1.0.0-beta-x86_64-live.iso of=/dev/sdX bs=4M status=progress oflag=sync
```

Boot the laptop from the stick with its boot menu key (F12, F11, F9 or Esc).
The live system keeps every change in RAM; the stick is never written.
Ventoy works too: copy the ISO file to the Ventoy data partition and pick it
in the Ventoy menu.

## Install Infinity OS on a disk

The desktop has an **Install Infinity OS** icon (also in the Start menu). It
opens Infinity Terminal and starts the installer. You can also run
`sudo infinity-install` in any terminal.

The installer sets the language, keyboard, timezone, computer name (default
`Infinitylinux`), user name, password and sudo access. It partitions the disk
automatically (EFI system partition + 2 GB swap + ext4 root, or a BIOS boot
partition on BIOS systems) or lets you partition manually with `cfdisk`. It
copies the clean live system, installs GRUB for UEFI (with the removable
`EFI/BOOT/BOOTX64.EFI` fallback) or BIOS, and creates the initramfs.

After installation the computer boots from the disk, and the terminal prompt is
`<user>@Infinitylinux`. The live ISO lets you press Enter at the welcome gate
to enter the desktop with no password; an installed system instead requires
your real password (PAM) at the login gate and fails closed if authentication
cannot run. Note the disk is not encrypted, so physical access means file
access. Your password also protects `sudo`/admin actions; Infinity Settings
uses a narrow passwordless allowlist for its own system changes.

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
2. Runs `debootstrap` for Ubuntu 26.04 LTS (resolute) and links the APT sources
   to `resolute`, `resolute-updates`, `resolute-backports` and `resolute-security`.
3. Installs the Ubuntu runtime packages inside the rootfs (NetworkManager,
   wpa_supplicant, D-Bus, sudo, ufw, grim, XWayland, tzdata, curl) and copies the
   desktop runtime, the Infinity binaries and their shared libraries.
4. Takes the kernel, modules and firmware, then packs `LiveOS/squashfs.img` and
   an initramfs with exactly the modules the live boot needs (storage, ISO9660,
   squashfs, overlay, loop).
5. Writes the hybrid BIOS + UEFI ISO with Limine and `xorriso`.

The fetch script clones and builds **Infinity Task Manager**, **Infinity File
Manager** and **Infinity Notepad** from their latest source code on GitHub, and
unpacks the **Brave Browser** Debian package into `build/apps`. Infinity Task
Manager needs the Ubuntu 26.04 GTK4/libadwaita dev stack; the script builds it
in an `ubuntu:26.04` container through docker when the host lacks it. Useful settings: `ISO_NAME`, `DISTRO_SUITE`,
`MIRROR`, `APPS_DIR`, `SKIP_RUST_BUILD=1`, `SKIP_ROOTFS=1`.

## Test the ISO in QEMU

```bash
qemu-system-x86_64 -enable-kvm -m 4G -smp 4 \
  -bios /usr/share/ovmf/OVMF.fd \
  -cdrom infinity-os-1.0.0-beta-x86_64-live.iso
```

## Repository layout

```
rust-os/
  crates/infinity-desktop  Native Rust desktop shell + Infinity Terminal (egui/eframe)
  crates/infinity-control  Infinity Settings + setuid infinity-power helper
  crates/egui_term         Vendored egui 0.29 terminal widget
  crates/infinity-init     PID 1 init
  crates/udev-rs           Hardware probe
  desktop/                 labwc configuration and live session script
  boot/                    Limine config and the live boot init script
  scripts/                 Upstream app fetcher, ISO build wrapper
build-live-iso.sh          ISO builder (local and CI)
.github/workflows/         GitHub Actions live ISO build
```

## License

Infinity OS is **in beta / active testing** and comes with no warranty. See
[`NOTICE.md`](NOTICE.md) for the beta disclaimer, the component license list
and the trademark notice.

Infinity OS is free software: you can redistribute it and/or modify it under
the terms of the **GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version (GPL-3.0-or-later)**.

- **Infinity Desktop** (the Rust desktop background, taskbar/panel, terminal,
  Settings and the other Infinity Rust crates) and the **Infinity OS build
  scripts** are licensed under **GPL-3.0-or-later**. The full license text is in
  [`LICENSE`](./LICENSE).
- **Linux kernel (Ubuntu Mainline):** GPL-2.0.
- **Ubuntu 26.04 LTS base packages** and the upstream apps and themes fetched
  at build time remain under their own upstream licenses. The vendored
  `egui_term` crate stays under MIT.
- Infinity OS is an independent project. It is not affiliated with, sponsored
  by, or endorsed by Canonical Ltd. or Ubuntu.

This program is distributed in the hope that it will be useful, but WITHOUT
ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
FOR A PARTICULAR PURPOSE. See the GNU General Public License for more details.

## Notes about the upstream projects

- **Infinity File Manager** is a Linux-only Rust + GTK3 application, built
  from the upstream source code at ISO build time.
- **Infinity Task Manager** is a Rust + GTK4/libadwaita application, built
  from the upstream source code at ISO build time (meson + cargo).
  `Ctrl+Shift+Esc` opens it from the desktop and from any labwc window.
- **Infinity Notepad** is a Rust/iced GUI editor, built from source at ISO
  build time (binary `InfinityNotepad`, shipped as `infinity-notepad`).
- **Brave Browser** is extracted from the official Brave Debian package and set
  as the default browser for `http`, `https` and `text/html`.
- **NetworkManager** is started by the live session; the desktop panel and
  Settings use `nmcli` to scan, connect and control the Wi-Fi radio. The session
  unblocks the radio with `rfkill`, loads network drivers by modalias, logs
  Wi-Fi state to the serial console, and builds the ISO with wireless firmware
  from both a broad list and `modinfo -F firmware` references. Run
  `infinity-wifi-report` (or Settings → Network & internet → Save Wi-Fi report)
  to collect driver, firmware, rfkill, NetworkManager and kernel logs.
- **Battery and clock** read `/sys/class/power_supply` and the system timezone.
  The clock syncs from an HTTPS time server once the network connects.
- **APT / Ubuntu 26.04 LTS**: `sudo apt update`, `sudo apt upgrade` and
  `sudo apt install` work in Infinity Terminal; GNOME Software uses the same
  APT archive through PackageKit.
- **XWayland** is available for Wine (`sudo apt install wine` or install Wine
  from Software). Waydroid needs a binder-enabled kernel and is not
  preinstalled on the default mainline kernel.
- **Software:** the old Infinity Store is removed. GNOME Software is the
  software center; PackageKit, polkitd and Flatpak/Flathub are installed and
  Snap is not part of the image. Only Ubuntu `.deb` packages and Flatpak apps
  are supported.
- **Boot and services:** the session starts udev, D-Bus, NetworkManager,
  PipeWire audio (WirePlumber + PulseAudio bridge), Bluetooth, polkitd,
  packagekitd and seatd in parallel with the desktop. The driver coldplug runs
  in the background with several workers, so the boot does not wait for it.
- **Desktop look:** Windows 11 style desktop with a dark taskbar, pinned app
  grid Start menu, rounded popups, built-in wallpaper pictures in
  `/usr/share/backgrounds/infinity` (switch them in Settings → Personalization
  or the desktop right-click menu) and original, sharply rendered app icons
  loaded from the system icon themes. The desktop background is an
  always-on-bottom window and the taskbar is an always-on-top window, so app
  windows open above the desktop and never cover the taskbar.
- **Contributing:** pull requests are welcome. See
  [`CONTRIBUTING.md`](CONTRIBUTING.md) for the workflow, checks and rules, and
  the pull request and issue templates in `.github/`. Security problems go
  through [`SECURITY.md`](SECURITY.md), not public issues.
- **Infinity Notepad** is the default text-file handler; it is updated by
  rebuilding the ISO from the latest source, not by a self-updater.
- **Desktop extras:** themes/icons/cursors come from
  https://github.com/ZorinOS (zorin-desktop-themes, zorin-icon-themes). Full
  sources, removed packages and customization keys are in
  `docs/DESKTOP-CUSTOMIZATION.md`.
