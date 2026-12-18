# WORKING.md — shared AI agent work log

This is the shared handoff log for every AI agent that works on Infinity OS.
Read `AGENTS.md` first. Add a new entry at the top of `Work log` in the same
commit as your project change. Never delete old entries.

## How to write an entry

Copy this template. Keep it short and specific.

```md
### YYYY-MM-DD — short title
- **Agent:** name or tool (for example Codebuff / Buffy)
- **Commit:** `<hash>` or `pending`
- **Changed:** what changed and why.
- **Files:** `path/a`, `path/b`
- **Checked:** commands you ran and the result.
- **Not checked:** anything you did not view or run (UI, real Wi-Fi, etc.).
- **Next:** the next step or open issue for the next agent.
```

Rules:
- Newest entry goes at the top.
- Write only facts. If you did not see it run, write "not checked".
- Mention CI run numbers and artifact names when a push triggers the ISO build.
- If two agents edit this file at once, merge the entries; do not drop either.

## Current state

- **Version:** workspace `1.5.0`. ISO name pattern `infinity-os-1.5-x86_64-live.iso`.
- **Base:** Ubuntu 26.04 LTS (`resolute`) root file system, APT sources for
  `resolute`, `resolute-updates`, `resolute-backports`, `resolute-security`.
- **Desktop:** labwc (Wayland) with XWayland, `infinity-desktop` in egui/eframe
  0.29, Limine hybrid UEFI + BIOS boot, pinned mainline kernel `7.3.9`.
- **Last passing workflow:** run 43 (`e19dc6e`), QEMU boot test passed.
  Artifacts: `infinity-os-live-iso` and `infinity-os-live-iso-main-43`
  (about 1.22 GB each).
  URL: https://github.com/zawarbaigofficial/Infinity-OS/actions/runs/50264781809
- **Desktop apps:** Infinity Desktop, Infinity Terminal, Infinity Settings,
  Infinity Store, Infinity Task Manager, Infinity File Manager, Brave Browser,
  Screenshot (`grim`), NetworkManager.
- **Implementation status:**
  - Ubuntu 26.04 APT: done; works in terminal (`sudo apt update/upgrade/install`)
    and in Infinity Store.
  - Network panel: real `nmcli` scan/connect/enable radio. Ethernet connected in
    QEMU run 41/42 (`ens3`). Wi-Fi hardware not tested.
  - Battery, timezone clock, HTTPS time sync: implemented, not viewed on a real
    laptop.
  - Infinity Settings (System, Personalization, Network, Devices, Apps,
    Accounts, Time & Language, Keyboard, Mouse & Touchpad, Privacy, Firewall &
    Updates, About): implemented, not viewed on a display.
  - Infinity Store (featured apps, APT search, install/remove, updates): own
    code compiled and runs in live image; install flow not tested in QEMU.
  - Wallpaper presets, custom wallpaper, accent colours, desktop icons, desktop
    right-click menu, screenshots: implemented, not viewed on a display.
  - Labwc window rules for Task Manager, File Manager, Settings and Store:
    configured, not visually verified.
  - Wayland session and XWayland for Wine: done. Waydroid is not preinstalled
    because it needs a binder-enabled kernel.
  - Real terminal window (`infinity-terminal`), four workspaces, quick settings
    panel, Wi-Fi report command and UI scaling: added in `e19dc6e`; compiled and
    live ISO boots in QEMU, but UI not visually reviewed yet.

## Known issues and unverified items

1. No UI screenshot or manual visual review yet for Settings, Store, new icons,
   context menu, wallpaper/accent changes, or window rules.
2. Wi-Fi scanning and connecting were not tested on a real Wi-Fi adapter.
3. Battery reading and clock/timezone display were not tested on laptop
   hardware.
4. Screenshot output and Store package installs were not tested in the live
   system.
5. `README.md` still shows an older ISO name (`1.4`) in some examples and says
   build host Ubuntu 24.04+; check before editing docs.
6. Waydroid requires a binder-enabled kernel; not included.

## Suggested next tasks

- Boot the run 42 ISO on a real laptop. Check Wi-Fi connect, battery, clock,
  Settings, Store, screenshots and taskbar windows.
- Fix any issues found, then update this log.
- Optionally add a binder-enabled kernel variant for Waydroid (large change; do
  not replace the default pinned kernel without agreement).

## Work log

### 2026-12-18 — Wi-Fi reliability, real terminal window, quick settings, workspaces
- **Agent:** Codebuff / Buffy
- **Commit:** `e19dc6e`
- **Changed:**
  - **Wi-Fi build/rootfs:** rootfs installs `iw`, `pciutils` and `usbutils` for
    diagnostics. `install_firmware` now copies a broader wireless firmware list
    and adds every firmware file referenced by wireless, USB-network and
    Bluetooth modules via `modinfo -F firmware` (covers rt2870, mt7925, rsi,
    mwifiex, Intel and others). It logs the firmware file count and warns when
    no firmware was copied.
  - **Session:** loads Wi-Fi/USB drivers by PCI/USB modalias after udev, logs
    wireless PHY, loaded drivers and recent Wi-Fi dmesg when no PHY exists,
    waits longer for NetworkManager, and bounds `nmcli device wifi rescan` with a
    timeout.
  - **Wi-Fi UI:** periodic scans read NetworkManager's cached list
    (`--rescan no`) instead of forcing a radio scan every 10 s; explicit Refresh
    forces a scan with a 25 s timeout. Connected SSID uses the active scan
    result. Enable-Wi-Fi waits for the radio and reports success even if the
    first scan is still running.
  - **Diagnostics:** new `infinity-wifi-report` command writes
    `/home/live/wifi-report.txt` with `lspci -nnk`, `lsusb`, `ip -d link`,
    `rfkill`, `iw dev`, `nmcli`, logs, modules and dmesg. Settings → Network has
    a **Save Wi-Fi report** button.
  - **Real window management:** new `infinity-terminal` binary is a normal
    labwc-managed Wayland window (move, resize, snap, maximize, minimize,
    Alt+Tab) instead of an in-app floating window. Desktop, taskbar, Start menu
    and right-click menu launch it externally. Crate is now a lib with two bins.
  - **labwc:** added four workspaces (`Super+1..4`, `Super+Shift+1..4`),
    `Alt+Shift+Tab` previous window, `Super+H` minimize, `Super+Return` terminal,
    window switcher, focus settings and a custom `Infinity` theme.
  - **Shell UI:** new taskbar Quick settings panel (click clock/battery/volume)
    with Wi-Fi/Ethernet state, Turn Wi-Fi on, battery detail, display size,
    date/time, recent notifications, Settings/Task Manager/Screenshot/power
    actions. UI scale 75-200% (`ui_scale`) is saved in settings and applied to
    desktop, terminal, Settings and Store.
- **Files:** `build-live-iso.sh`, `rust-os/desktop/infinity-session.sh`,
  `rust-os/desktop/infinity-wifi-report.sh` (new),
  `rust-os/desktop/labwc/rc.xml`,
  `rust-os/desktop/labwc/themes/Infinity/labwc/themerc` (new),
  `rust-os/crates/infinity-desktop/Cargo.toml`, `src/lib.rs` (new),
  `src/main.rs`, `src/network.rs`, `src/system.rs`, `src/terminal.rs`,
  `src/bin/infinity-terminal.rs` (new), `rust-os/crates/infinity-control/src/lib.rs`,
  `rust-os/crates/infinity-control/src/settings.rs`, `README.md`
- **Checked:** `cargo check --workspace --manifest-path rust-os/Cargo.toml`
  passed; `sh -n` on session and Wi-Fi report scripts passed; `bash -n
  build-live-iso.sh` passed; `rc.xml` XML parse passed. Workflow run 43 built
  the ISO (including new firmware copy and terminal binary) and passed the
  QEMU boot test. Artifacts `infinity-os-live-iso` and
  `infinity-os-live-iso-main-43` (about 1.22 GB each).
- **Not checked:** GUI not viewed; no real Wi-Fi hardware test; quick settings,
  workspaces, terminal snapping/Alt+Tab and Wi-Fi report not run on hardware.
- **Next:** Boot run 43 on a laptop, run `infinity-wifi-report` if Wi-Fi fails,
  and verify terminal snapping, Alt+Tab, workspaces and quick settings visually.

### 2026-12-18 — Add AGENTS.md and WORKING.md for multi-agent work
- **Agent:** Codebuff / Buffy
- **Commit:** pending
- **Changed:** Added root instructions for AI agents and a shared work log so
  multiple agents can see what is done, what was checked and what is next.
- **Files:** `AGENTS.md`, `WORKING.md`
- **Checked:** Read repo layout, `README.md` and
  `.github/workflows/build-live-iso.yml`. Markdown-only change; no build needed.
  `**.md` files are ignored by the ISO workflow trigger.
- **Not checked:** No runtime or GUI behavior changed.
- **Next:** Boot the latest ISO and work through the unverified items above.

### 2026-12-17 — Fix labwc startup; run 42 passes QEMU boot test
- **Agent:** Codebuff / Buffy
- **Commit:** `faf37b1`
- **Changed:** Removed `export WAYLAND_DISPLAY=wayland-0` from
  `infinity-session.sh`. labwc must create its own DRM backend; the exported
  variable made it try a missing nested Wayland display. Removed the unsupported
  `ToggleShowDesktop` keybind (`W-d`) from `labwc/rc.xml`. Deleted the captured
  `ci-boot-log.txt` from the previous failed run.
- **Files:** `rust-os/desktop/infinity-session.sh`,
  `rust-os/desktop/labwc/rc.xml`, removed `ci-boot-log.txt`
- **Checked:** `sh -n rust-os/desktop/infinity-session.sh`, XML parse of
  `rc.xml`. Workflow run 42 built the ISO and passed the QEMU smoke test;
  artifacts uploaded. Boot log from run 41 showed NetworkManager connected on
  `ens3`, XWayland found, udev and resolute data working.
- **Not checked:** UI appearance and hardware Wi-Fi/battery.
- **Next:** Manual boot test on hardware.

### 2026-12-17 — Capture live boot log from run 41 failure
- **Agent:** GitHub Actions CI (`infinity-ci`)
- **Commit:** `67e226b`
- **Changed:** CI committed `ci-boot-log.txt` because run 41 timed out in QEMU.
  The log showed labwc `unable to create backend` repeated every second.
- **Files:** `ci-boot-log.txt` (removed later in `faf37b1`)
- **Checked:** Read log lines for session, NetworkManager, udev, XWayland.
- **Not checked:** Not applicable.
- **Next:** Fixed in `faf37b1`.

### 2026-12-17 — Preserve Ubuntu 26.04 loader and udev/XKB data
- **Agent:** Codebuff / Buffy
- **Commit:** `833ef77`
- **Changed:** Fixed run 40 build failure where the build-host dynamic loader
  overwrote the Ubuntu 26.04 loader and chroot commands segfaulted. The loader is
  now copied only if missing; rootfs udev/XKB/font data is kept.
- **Files:** `build-live-iso.sh`
- **Checked:** Workflow run 41 build step succeeded.
- **Not checked:** QEMU failed in run 41 due to the separate session issue.
- **Next:** Fixed in `faf37b1`.

### 2026-12-17 — Major feature update: Ubuntu 26.04, Settings, Store, network, desktop
- **Agent:** Codebuff / Buffy
- **Commit:** `4ad9c12`
- **Changed:** Switched rootfs to Ubuntu 26.04 LTS (`resolute`) and linked APT to
  its repositories. Installed rootfs runtime packages (NetworkManager,
  wpa_supplicant, D-Bus, sudo, ufw, grim, XWayland, curl, tzdata, fonts, etc.).
  Added native Rust `infinity-control` crate with Settings and Store binaries.
  Added real network parsing and Wi-Fi control, battery and timezone clock,
  time-sync helper, screenshot helper, right-click desktop menu, wallpaper and
  accent personalization, PNG app icons, labwc window rules, XWayland and Wine
  prefix setup, and Time & Language settings. Updated session, `rc.xml`,
  workflow QEMU timeout (600 s), READMEs and workspace version `1.5.0`.
- **Files:** `build-live-iso.sh`, `.github/workflows/build-live-iso.yml`,
  `rust-os/crates/infinity-desktop/src/main.rs`,
  `rust-os/crates/infinity-desktop/src/network.rs`,
  `rust-os/crates/infinity-desktop/src/system.rs`,
  `rust-os/crates/infinity-control/*`, `rust-os/desktop/*`,
  `rust-os/crates/infinity-desktop/assets/*.png`, `README.md`,
  `rust-os/README.md`, `rust-os/Cargo.toml`
- **Checked:** `cargo check --workspace` passed. QEMU run 41 reached the live
  session but labwc failed to start (fixed in `faf37b1`).
- **Not checked:** UI on a display, real Wi-Fi, battery, Store installs.
- **Next:** Run 42 verification.

### Before 2026-12-17 — Earlier milestone
- **Agent:** Earlier agent sessions
- **Changed:** Replaced Mission Center with Infinity Task Manager v0.6.0 (with
  auto-update and `Ctrl+Shift+Esc` window shortcut), fixed
  `libwayland-egl.so.1`, added Limine hybrid BIOS/UEFI boot, labwc Wayland
  desktop, Rust init, `udev-rs`, tabbed terminal, and ran workflow run 39 with
  ISO artifacts.
- **Checked:** Run 39 succeeded.
- **Not checked:** Full details are in the git history before `4ad9c12`.
