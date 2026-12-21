# Infinity-OS 1.0 Beta

One rolling beta release: the tag is always `v1.0.0-beta` (no numbered beta
tags). This build replaces the earlier Beta 2 / Beta 3 builds and fixes the
desktop, window, touchpad, taskbar and icon problems seen on a real Dell
laptop.

## Download

- **ISO:** `infinity-os-1.0.0-beta-x86_64-live.iso`
- **Checksum:** `infinity-os-1.0.0-beta-x86_64-live.iso.sha256`

Write the ISO to a USB stick with `dd`, or copy it to the Ventoy data
partition and pick it in the Ventoy menu.

## What is fixed

- **No more desktop restarts:** the live rootfs now installs Ubuntu 26.04's
  **labwc 0.9.3** and Xwayland (before, the session copied the build host's
  labwc 0.7.1, which exited when Xwayland closed). Xwayland persistence is on,
  so Xwayland no longer shuts down after 30 s of idle time and takes the
  compositor with it. Unknown `SnapToRegion`/theme rules are gone.
- **Apps open above the desktop, every time:** the desktop background is a
  fullscreen **always-on-bottom** window (`ToggleAlwaysOnBottom`), not a
  lowered window. Clicking the desktop or a shortcut no longer raises it over
  application windows. Each app opens as its own window.
- **Taskbar is always visible and never distorted:** the taskbar is a separate
  **always-on-top** window (`infinity-panel`) pinned to the bottom strip. The
  labwc `<margin bottom="56">` reserves that strip, so normal and maximized
  app windows stop above the taskbar instead of covering it. The bar, Start
  menu, quick settings, Wi-Fi panel, window menu, toasts and the "This PC"
  disk list are separate pinned windows now. Desktop icons use a
  multi-column grid that always fits above the taskbar.
- **Window buttons everywhere:** server-side decorations are on
  (`<decoration>server</decoration>`, `<maximizedDecoration>titlebar`), the
  titlebar layout is `icon:iconify,max,close`, and the Infinity theme is
  installed where labwc looks for it. Our own windows (desktop, panel,
  terminal, settings, Notepad, file manager, task manager) request a real
  titlebar, so minimize, maximize and close buttons are present on every
  window, also when maximized. The old forced `SnapToRegion` rules that made
  apps jump to near-fullscreen were removed; new windows cascade so several
  windows can be open at once.
- **Touchpad clicks and tap-to-click:** the rc.xml used the wrong libinput
  category (`touch` = touchscreen). It now uses `category="touchpad"` with
  `<tap>yes</tap>`, `<tapAndDrag>yes</tapAndDrag>` and
  `<disableWhileTyping>yes</disableWhileTyping>`, plus `non-touch` for mice.
  Infinity Settings → Mouse & touchpad writes the same block.
- **Drag-and-drop desktop shortcuts:** shortcuts can be dragged to any grid
  cell; the new order is saved to `~/.config/infinity-desktop/desktop_order.conf`.
- **Original app icons:** the bundled "fake" icon PNGs are no longer installed
  under the real icon names (`brave-browser`, `software-store`, ...). The shell
  loads the original icons from the system icon themes and `.desktop` entries
  (for example the real Brave lion and GNOME Software icon), with the bundled
  PNGs used only as a fallback.
- **Apps that did not start:** the session sets `NO_AT_BRIDGE=1`,
  `GTK_A11Y=none`, `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1`,
  `WEBKIT_DISABLE_DMABUF_RENDERER=1` and `WEBKIT_DISABLE_COMPOSITING_MODE=1`,
  so GTK, WebKitGTK and Tauri apps (Settings, Infinity Notepad, Infinity Task
  Manager) do not wait for an accessibility bus or sandbox that the live
  session does not run. A session D-Bus bus is started for the desktop user.
- **Power off / restart work:** new setuid helper `/usr/bin/infinity-power`
  (with passwordless-sudo fallback), because the desktop runs as a normal
  user without systemd/logind.
- **Other disks show up:** **This PC** (desktop icon, Start menu, desktop
  context menu) opens a disk list built from `lsblk`, with mount, unmount and
  open-in-file-manager buttons through `udisks2` (`udisksctl`). The rootfs
  adds `udisks2`, `ntfs-3g` and `exfatprogs` so internal partitions, USB
  sticks and NTFS/exFAT drives can be mounted.
- **Community:** new `CONTRIBUTING.md`, pull request template and issue
  templates. Pull requests from contributors are welcome.
- **Hardware support:** rootfs installs labwc, cage, seatd, Xwayland, XKB,
  libinput, udisks2, NTFS/exFAT, PipeWire audio and BlueZ; firmware covers
  Wi-Fi, GPU and Bluetooth (`modinfo -F firmware` plus a broad list), and the
  session loads network drivers by modalias. Software mode (Pixman) stays the
  default and works on every GPU; `infinity.gl=1` enables GL rendering.

## Still to verify on hardware

- The look of the new taskbar, Start menu, popups and window titlebars was not
  viewed on a real laptop in this build. The CI QEMU test checks that the
  session starts labwc and the desktop shell.
- The popup and taskbar positions are generated for the display mode that is
  connected at boot. After plugging in a different monitor, log out or reboot
  to regenerate `rc.xml` for the new mode.
- Audio, Bluetooth, suspend keys and the disk installer still need testing on
  a real device.
