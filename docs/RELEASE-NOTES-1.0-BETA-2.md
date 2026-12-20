# Infinity-OS 1.0 Beta 2

Second public beta of Infinity OS: a bootable x86_64 live ISO on the Ubuntu
26.04 LTS (`resolute`) base with a native Rust desktop, plus a disk installer
for real laptops.

This release replaces Infinity-OS 1.0 Beta (`v1.0.0-beta`).

## Download

| File | What it is |
| --- | --- |
| `infinity-os-1.0.0-beta.2-x86_64-live.iso` | Hybrid live ISO, boots on UEFI and BIOS (also from Ventoy) |
| `infinity-os-1.0.0-beta.2-x86_64-live.iso.sha256` | SHA-256 checksum |

```bash
sha256sum -c infinity-os-1.0.0-beta.2-x86_64-live.iso.sha256
sudo dd if=infinity-os-1.0.0-beta.2-x86_64-live.iso of=/dev/sdX bs=4M status=progress oflag=sync
```

## Fixes in this beta

- **Desktop no longer crashes to a black screen on real laptops.**
  - Fixed the invalid `Alt+Print` keybind in the labwc config (`A-Print`), which
    caused the rc.xml "expect <keybind key=>" errors.
  - Labwc now runs in its own session (`setsid`), so console signals cannot
    stop it, and restarts with a full log if it exits. If labwc keeps exiting
    quickly, the session falls back to `cage` + `infinity-desktop`.
  - Xwayland runs without GLAMOR (`XWAYLAND_NO_GLAMOR=1`) in software mode, so
    the "GBM Wayland interfaces not available" / "Failed to initialize glamor"
    Xwayland crash on older Intel laptops is avoided. Hardware cursors are off
    in software mode (`WLR_NO_HARDWARE_CURSORS=1`).
  - The "safe GPU mode" boot entry no longer uses `nomodeset` (which left no
    DRM device for the compositor). It uses `infinity.softgpu=1` instead.
- **Intel Wi-Fi firmware now loads.** Ubuntu ships firmware compressed
  (`.zst`); the builder now decompresses firmware to plain files and copies
  compressed variants matched by `modinfo -F firmware`. This fixes
  "iwlwifi ... no suitable firmware found" (for example Intel 8265).
- **Desktop runs as the desktop user**, not root. Privileged services
  (NetworkManager, udev, D-Bus, seatd) start as root first; labwc and every app
  run as the user through `setpriv`.
- **Paths follow the user's home folder** (`$HOME`) instead of a hard-coded
  `/home/live`, so the same desktop works for a user created by the installer.
- **Green "pro Linux" terminal:** green foreground palette, green prompt
  `user@Infinitylinux`, green `ls`/`grep` colours, `ll`/`la` aliases. The
  computer name is `Infinitylinux`.
- **Clean session script:** polkitd, packagekitd, Flatpak and snap setup no
  longer sit inside the NetworkManager `if` block.

## New: disk installer

Desktop icon **Install Infinity OS** (also in the Start menu) opens Infinity
Terminal and runs `infinity-install`:

- language, keyboard layout and timezone selection
- computer name (default `Infinitylinux`)
- user name, password and sudo (`NOPASSWD` for that user, standard for a live
  system without a polkit agent)
- automatic partitioning (erase disk: EFI system partition, 2 GB swap, ext4
  root; BIOS boot partition on BIOS systems) or **manual partitioning** with
  `cfdisk` and your own root / EFI / swap partitions
- copies the clean squashfs root (changes made in RAM are not copied)
- installs GRUB for UEFI (normal entry plus the removable `EFI/BOOT/BOOTX64.EFI`
  fallback) or BIOS, builds the initramfs, writes `/etc/fstab`
- the installed system boots into Infinity OS with the prompt
  `user@Infinitylinux`

## Still unverified

- The installer and the new session changes were not run on real hardware in
  this release. CI checks the ISO build and the QEMU UEFI boot to the desktop.
- Wi-Fi connect, battery, clock, Settings and Software installs still need a
  check on a real laptop.
- Snap packages need systemd; the live session uses `infinity-init` + labwc.
