# Infinity OS

Infinity OS is a lightweight, fast-booting x86_64 live-bootable operating system designed for laptops and USB flash drives, featuring custom Rust userland applications (`cratefiles`, `horizon-browser`, `forgeterm`, `infinity-init`, and `udev-rs`), a hardened Linux kernel configuration, and plug-and-play hardware support.

## Repository Layout

- `src/` — Interactive web preview of the Infinity OS desktop environment (TypeScript + React + Vite).
- `rust-os/` — Pure Rust userland workspace, kernel configuration fragment, and Limine bootloader configuration:
  - `rust-os/crates/infinity-init` — Parallel Rust PID 1 init binary (`zram` overlay + coldplug + session launch)
  - `rust-os/crates/udev-rs` — Pure Rust `sysfs` / `modalias` plug-and-play hardware driver loader
  - `rust-os/crates/cratefiles` — Native Rust GUI file manager (`eframe` / `egui`)
  - `rust-os/crates/horizon-browser` — Native Rust web browser (`tao` + `wry` WebKitGTK)
  - `rust-os/crates/forgeterm` — Native Rust PTY terminal emulator (`eframe` + `portable-pty`)
  - `rust-os/kernel/infinity_x64.config` — Hardened x86_64 Linux kernel configuration
  - `rust-os/boot/limine.cfg` — Limine UEFI + BIOS hybrid boot config
- `build-live-iso.sh` — Automated Linux build script that compiles the Rust crates, builds `initramfs` + `squashfs.img`, fetches Limine, and outputs `infinity-os-1.4-x86_64-live.iso`.

---

## Building the Real Bootable x64 Live ISO on Linux

### 1. Install Build Dependencies

**Ubuntu / Debian:**
```bash
sudo apt update
sudo apt install -y build-essential pkg-config curl git cpio gzip \
  libwebkit2gtk-4.1-dev libgtk-3-dev libxkbcommon-dev libwayland-dev \
  squashfs-tools xorriso mtools dosfstools busybox-static \
  ovmf qemu-system-x86
```

**Fedora:**
```bash
sudo dnf install -y @development-tools pkgconf-pkg-config curl git cpio gzip \
  webkit2gtk4.1-devel gtk3-devel libxkbcommon-devel wayland-devel \
  squashfs-tools xorriso mtools dosfstools busybox \
  edk2-ovmf qemu-system-x86
```

**Arch Linux:**
```bash
sudo pacman -S --needed base-devel pkgconf curl git cpio gzip \
  webkit2gtk-4.1 gtk3 libxkbcommon wayland \
  squashfs-tools xorriso mtools dosfstools busybox \
  edk2-ovmf qemu-system-x86
```

### 2. Install Rust Toolchain
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup default stable
```

### 3. Run the Live ISO Build Script
Make the script executable and run it on your Linux machine:
```bash
chmod +x build-live-iso.sh
./build-live-iso.sh
```

By default, `build-live-iso.sh`:
1. Compiles all crates in `rust-os/` in release mode (`cargo build --workspace --release`).
2. Stages `./build/rootfs` with the compiled Rust binaries, minimal `/etc` configuration, BusyBox utilities, and shared library dependencies.
3. Builds a compressed `LiveOS/squashfs.img` (`zstd`).
4. Packages a plug-and-play `initramfs.img` and uses your Linux host kernel (`--use-host-kernel`, default) or a custom kernel image (`KERNEL_IMAGE=/path/to/bzImage ./build-live-iso.sh`).
5. Clones/builds **Limine** (`v8.x-binary`) and creates a hybrid UEFI + Legacy BIOS bootable image: `infinity-os-1.4-x86_64-live.iso`.

### 4. Test in QEMU (UEFI x64)
```bash
qemu-system-x86_64 \
  -enable-kvm \
  -m 4G \
  -smp 4 \
  -bios /usr/share/ovmf/OVMF.fd \
  -cdrom infinity-os-1.4-x86_64-live.iso
```

### 5. Flash to a USB Flash Drive
Identify your USB device carefully with `lsblk` (for example `/dev/sdb`), then write the ISO:
```bash
sudo dd if=infinity-os-1.4-x86_64-live.iso of=/dev/sdX bs=4M status=progress oflag=sync
```
Boot any x64 laptop from the USB drive via its UEFI boot menu (`F12`, `F11`, `F9`, or `Esc`).

---

## Running the Web Desktop Preview Locally
```bash
npm install
npm run dev
```
