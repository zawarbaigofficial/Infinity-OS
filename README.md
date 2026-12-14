# Infinity OS

Infinity OS is a lightweight x86_64 Linux live system for laptops and USB flash
drives. It boots straight into a Wayland desktop with a Windows 11 style
taskbar, and it runs a small Rust userland:

| App | What it does | Source |
| --- | --- | --- |
| **CrateFiles** | File manager: tabs, two panes, quick preview, filter, sort | Infinity OS crate, built on the features of [rustyfiles](https://github.com/gelenmedya/rustyfiles) |
| **Mission Center** | Task manager and resource viewer (CPU, RAM, disk, network, GPU) | [mission-center-devs/mission-center](https://gitlab.com/mission-center-devs/mission-center) |
| **ForgeTerm** | Terminal emulator | Infinity OS crate |
| **Horizon Browser** | Web browser (WebKitGTK) | Infinity OS crate |
| **infinity-init** | PID 1 init (mounts, zram, coldplug, session) | Infinity OS crate |
| **udev-rs** | Plug-and-play driver probe from `sysfs` | Infinity OS crate |

The desktop is labwc (Wayland compositor) + waybar (taskbar) + wofi (start menu).
The bootloader is Limine, hybrid UEFI and BIOS.

## Get the ISO from GitHub Actions

1. Open the **Actions** tab, pick the newest **Build Infinity OS live ISO** run
   and download the `infinity-os-live-iso` artifact.
2. Or open that run's **Summary** page and use the download button next to the
   artifact: `infinity-os-1.4-x86_64-live.iso` (about 360 MiB) plus `.sha256`.
3. Push a tag such as `v1.4.1` to also attach the ISO to a GitHub Release.

The workflow `.github/workflows/build-live-iso.yml` builds the ISO in about five
minutes, then runs a 100 second headless QEMU boot test. The run shows the live
boot lines (`live image found`, `switching to the live root`, `userspace ready`,
`starting labwc desktop`) as notices.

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
  libgtk-3-dev libwebkit2gtk-4.1-dev libxkbcommon-dev libwayland-dev \
  squashfs-tools xorriso mtools cpio gzip zstd busybox-static debootstrap kmod \
  cage labwc waybar wofi seatd dbus libgl1-mesa-dri fonts-dejavu-core

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

bash rust-os/scripts/fetch-upstream-apps.sh   # Mission Center AppImage
sudo ./build-live-iso.sh
```

The script does five things and prints the elapsed time for each one:

1. Builds the Rust workspace (`cargo build --workspace --release`).
2. Runs `debootstrap` minbase only — no packages are installed inside the image.
3. Copies the desktop programs (labwc, waybar, wofi, cage, seatd), the Infinity
   binaries and every shared library they need from the build host.
4. Takes the kernel, modules and firmware from the host, then packs
   `LiveOS/squashfs.img` and an initramfs with exactly the modules the live boot
   needs (storage, ISO9660, squashfs, overlay, loop).
5. Writes the hybrid BIOS + UEFI ISO with Limine and `xorriso`.

Useful settings: `ISO_NAME`, `DISTRO_SUITE`, `MIRROR`, `APPS_DIR`,
`SKIP_RUST_BUILD=1`, `SKIP_ROOTFS=1`.

## Test the ISO in QEMU

```bash
qemu-system-x86_64 -enable-kvm -m 4G -smp 4 \
  -bios /usr/share/ovmf/OVMF.fd \
  -cdrom infinity-os-1.4-x86_64-live.iso
```

## Repository layout

```
src/                    Web preview of the desktop (React + Vite)
rust-os/
  crates/cratefiles     File manager (egui)
  crates/infinity-init  PID 1 init
  crates/udev-rs        Hardware probe
  crates/forgeterm      Terminal
  crates/horizon-browser Browser
  desktop/              labwc, waybar and wofi configuration
  boot/                 Limine config and the live boot init script
  scripts/              Upstream fetcher, ISO build wrapper
build-live-iso.sh       ISO builder (local and CI)
.github/workflows/      GitHub Actions live ISO build
```

## Notes about the upstream projects

- **Mission Center** is packaged from its official portable AppImage (release
  asset on GitLab). The application is GTK 4.22 + libadwaita 1.9, so a native
  build needs Ubuntu 26.04 or newer; the AppImage already carries GTK 4 and
  libadwaita in its own `lib/` directory, so the image needs no extra packages.
- **rustyfiles** is a Windows and macOS application: its interface uses GPUI and
  Win32/COM (`rf-win`), so its binary cannot run on Linux. CrateFiles therefore
  follows the same model in `rf-core` and in the UI — tabs, two panes, quick
  preview, filter, sort — and is written in Rust with `eframe`. The original is
  cloned to `rust-os/vendor/rustyfiles` for reference.

## Web desktop preview

```bash
npm install
npm run dev
```
