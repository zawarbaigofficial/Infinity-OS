# Infinity-OS 1.0 Beta 3

This release replaces **Infinity-OS 1.0 Beta 2**. It fixes the desktop issues
seen when booting Beta 2 on a real Dell laptop.

## Download

- **ISO:** `infinity-os-1.0.0-beta.3-x86_64-live.iso`
- **Checksum:** `infinity-os-1.0.0-beta.3-x86_64-live.iso.sha256`

Write the ISO to a USB stick with `dd`, or copy it to the Ventoy data
partition and pick it in the Ventoy menu.

## What is fixed

- **Desktop start crashes:** the session waits for the DRM and input devices
  before labwc starts. This removes the one to three black-screen labwc
  restarts at boot. A compositor restart no longer leaves a second desktop
  shell behind (the autostart starts one instance only, and the old shell is
  stopped before a fallback).
- **Apps open and show above the desktop:** the desktop shell is now a
  borderless maximized window instead of a fullscreen toplevel. A fullscreen
  shell stays on top of app windows in labwc. The labwc window rule hides the
  shell from the task list and keeps it at the bottom of the window stack.
  Clicking a desktop icon, a Start menu tile or a taskbar icon starts the app
  at once and shows an "Opening ..." notification.
- **Original, sharp app icons:** the shell loads the original PNG icons from
  the system (Brave, Infinity File Manager, Infinity Task Manager, and other
  installed apps through their `.desktop` entries) and resizes every icon with
  Lanczos3 to the exact pixel size it is drawn at. Icons no longer look blurred
  on the software renderer, and open-window buttons show the real app icon
  (the plain coloured tile is gone).
- **Infinity Notepad icon:** the old text icon ("IN|") is replaced by a
  high-resolution notepad-and-pencil icon.
- **Windows 11 style desktop:** a glass taskbar, a pinned app grid Start menu
  with large icons, bigger desktop shortcuts with readable labels, rounded
  panels and menus, and desktop shortcuts that launch on one click.
- **Wallpapers:** six high-resolution built-in wallpapers (`bloom`, `aurora`,
  `ocean`, `sunset`, `lilac`, `graphite`) in
  `/usr/share/backgrounds/infinity/`. Settings -> Personalization shows
  preview thumbnails and switches them live. The desktop right-click menu ->
  "Change wallpaper" opens that page. Any PNG/JPG file can be used as a custom
  wallpaper.
- **No Snap:** `snapd` and the Snap plugin are removed. Software supports
  Ubuntu `.deb` packages (APT/PackageKit) and Flatpak (Flathub) only.
- **Faster boot, more services:** NetworkManager, the first Wi-Fi scan, the
  Flatpak remote setup and time sync no longer block the desktop. The driver
  coldplug runs in the background with eight workers. The session starts
  PipeWire audio (WirePlumber and the PulseAudio bridge), Bluetooth (bluez),
  polkitd, packagekitd, udev, the D-Bus system and session buses, and seatd.

## Still to verify on hardware

- The desktop, taskbar, Start menu, icons and wallpapers are verified by the
  QEMU boot test only in the sense that the session starts. Their look was not
  viewed on a real laptop.
- Sound and Bluetooth depend on the laptop hardware and were not tested on a
  real device.
- The disk installer (automatic/manual partitioning, GRUB, initramfs) still
  has to be tested on a spare disk.

## Known limits

- Waydroid is not included (needs a binder-enabled kernel).
- XWayland runs without GLAMOR in software mode. Wine and other X11 apps run
  through it; the `infinity.gl=1` kernel option selects the GL renderer.
