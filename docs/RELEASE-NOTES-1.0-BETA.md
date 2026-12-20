# Infinity-OS 1.0 Beta

The first public beta of Infinity OS: a bootable x86_64 live ISO on the Ubuntu
26.04 LTS archive that starts a native Rust desktop with a Windows 11 style. It
is not an installer; the live system keeps changes in RAM.

## Download

| File | What it is |
| --- | --- |
| `infinity-os-1.0.0-beta-x86_64-live.iso` | Hybrid live ISO, boots on UEFI and BIOS |
| `infinity-os-1.0.0-beta-x86_64-live.iso.sha256` | SHA-256 checksum |

Check the download, then write it to a USB stick:

```bash
sha256sum -c infinity-os-1.0.0-beta-x86_64-live.iso.sha256
sudo dd if=infinity-os-1.0.0-beta-x86_64-live.iso of=/dev/sdX bs=4M status=progress oflag=sync
```

Boot the machine from the stick (F12, F11, F9 or Esc at power-on). Use a
computer with UEFI or legacy BIOS and at least 4 GB of RAM.

## What is in this beta

- **Desktop:** native Rust shell (egui/eframe) on labwc, Wayland with
  XWayland. Windows 11 style taskbar, Start menu, quick settings, four
  workspaces, wallpapers and accent colours.
- **Windows:** real compositor windows. Move, resize, snap
  (`Super+Left/Right/Up/Down`), maximize (`Super+A`), minimize (`Super+H`),
  close (`Super+Q`), `Alt+Tab` and `Alt+Shift+Tab`. The taskbar lists the open
  windows from `wlr-foreign-toplevel-management`; click to focus, middle-click
  to close, right-click for Switch/Restore, Minimize, Maximize and Close.
  Desktop icons can be dragged to reorder them.
- **Settings:** system, personalization, network, devices, apps, accounts,
  time and language, keyboard, mouse and touchpad, privacy, firewall and
  updates, about. Sidebar can collapse to icons only.
- **Themes:** Zorin OS GTK themes and icon packs from GitHub. Settings applies
  theme, icon pack, cursor, accent, dark/light mode and taskbar layout to the
  whole system at once (`labwc --reconfigure`, GTK 3/4 settings, gsettings).
- **Software:** Ubuntu's GNOME Software with PackageKit/APT, Flatpak (Flathub)
  and Snap plugins. `sudo apt update/install` also works in the terminal.
- **Apps:** Infinity Terminal (real PTY, tabs), Infinity File Manager,
  Infinity Task Manager (auto-update), Infinity Notepad (default text editor,
  auto-update from GitHub releases), Brave Browser and `grim` screenshots.
- **Hardware and network:** NetworkManager Wi-Fi and Ethernet from the desktop
  panel and Settings, battery and timezone clock, `infinity-wifi-report`
  diagnostics, mainline kernel pinned to `7.3.9`.
- **Boot:** Limine, hybrid UEFI and BIOS, live root from squashfs.

## Known limits in this beta

- Snap packages probably do not work. `snapd` needs systemd, and the live
  session runs the Rust `infinity-init` and labwc, not systemd.
- Waydroid is not included: it needs a binder-enabled kernel.
- Wi-Fi connect, battery reading, theme switching, GNOME Software installs and
  Notepad auto-update are not yet tested on real laptop hardware.
- No installer and no persistence: all changes are lost at power-off.

## Full checksum

The `.sha256` file next to the ISO is the source of truth for this build.
