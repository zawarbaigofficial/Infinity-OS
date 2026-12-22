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

- **Version:** `1.0.0-beta` (Infinity-OS 1.0 Beta). ISO name
  `infinity-os-1.0.0-beta-x86_64-live.iso`. One rolling beta release: the tag is
  always `v1.0.0-beta`; the release job deletes every older release and tag
  (including `v1.0.0-beta.2` / `v1.0.0-beta.3`) before it publishes.
- **Base:** Ubuntu 26.04 LTS (`resolute`) root file system, APT sources for
  `resolute`, `resolute-updates`, `resolute-backports`, `resolute-security`.
- **Desktop:** labwc 0.9.3 (Wayland, from rootfs packages) with XWayland and
  XWayland persistence, `infinity-desktop` (fullscreen always-on-bottom
  background: wallpaper, shortcuts, context menu) + `infinity-panel`
  (always-on-top taskbar and popup windows `--start`, `--quick`, `--network`,
  `--windowmenu`, `--toast`, `--drives`) in egui/eframe 0.29. `rc.xml` is a
  template filled by `infinity-session.sh` for the connected display mode;
  `<margin bottom="56">` keeps apps above the taskbar. Server-side window
  decorations (`icon:iconify,max,close`), touchpad libinput category
  `touchpad` with tap-to-click, `/usr/bin/infinity-power` setuid power helper.
  Limine hybrid UEFI + BIOS boot, pinned mainline kernel `7.3.9`. The desktop
  runs as the desktop user via `setpriv` (services start as root first).
- **Last published release:** **Infinity-OS 1.0 Beta** (`v1.0.0-beta`,
  prerelease), published 2026-12-22 from `9bf4385`. Verified 2026-12-22:
  it is the only release and `v1.0.0-beta` the only tag; older numbered-beta
  releases/tags are gone. Each passing `main` build replaces it.
  URL: https://github.com/zawarbaigofficial/Infinity-OS/releases/tag/v1.0.0-beta
- **Desktop apps:** Infinity Desktop, Infinity Terminal (green palette, prompt
  `user@Infinitylinux`), Infinity Notepad, Infinity Settings, GNOME Software
  (Ubuntu APT + Flatpak only; Snap removed in Beta 3), Infinity Task Manager,
  Infinity File Manager, Brave
  Browser, Screenshot (`grim`), NetworkManager, **Install Infinity OS** disk
  installer (`infinity-install`, TUI with whiptail). Infinity Store is removed.
- **Installer:** desktop icon opens Infinity Terminal and runs
  `infinity-install`: language, keyboard, timezone, hostname (default
  `Infinitylinux`), user name, password, sudo, automatic partitioning or manual
  `cfdisk` partitioning, copy of the clean squashfs root (`/mnt/live-ro`),
  GRUB UEFI (normal + removable `EFI/BOOT/BOOTX64.EFI`) or BIOS, initramfs via
  `initramfs-tools`, `/etc/fstab`.
- **Workflow release job:** validates the ISO, checksum and notes first,
  replaces the `v1.0.0-beta` release, then deletes older releases and orphan
  tags so only the latest rolling beta remains.
- **Implementation status:**
  - Ubuntu 26.04 APT: done; works in terminal (`sudo apt update/upgrade/install`)
    and in GNOME Software.
  - Network panel: real `nmcli` scan/connect/enable radio. Ethernet connected in
    QEMU run 41/42 (`ens3`). Wi-Fi hardware not tested; Intel firmware copy now
    decompresses `.zst` firmware.
  - Battery, timezone clock, HTTPS time sync: implemented, not viewed on a real
    laptop.
  - Infinity Settings (System, Personalization, Network, Devices, Apps,
    Accounts, Time & Language, Keyboard, Mouse & Touchpad, Privacy, Firewall &
    Updates, About): implemented, not viewed on a display.
  - Wallpaper presets, custom wallpaper, accent colours, desktop icons, desktop
    right-click menu, screenshots: implemented, not viewed on a display.
  - Labwc window rules: desktop always-on-bottom, taskbar + popups
    always-on-top and pinned, own apps get server titlebars; configured in the
    rc.xml template, not visually verified on hardware yet.
  - Wayland session and XWayland for Wine: done. Xwayland runs without GLAMOR
    in software mode. Waydroid is not preinstalled (needs a binder kernel).
  - Real terminal window (`infinity-terminal`), four workspaces, quick settings
    panel, Wi-Fi report command and UI scaling: added in `e19dc6e`.
  - Taskbar window list, icon drag reorder, Infinity Notepad, GNOME Software,
    Zorin themes, live theme sync, collapsible Settings: added in `af4eb63`.
  - Disk installer and installer desktop icon: added in Beta 2; not run on
    real hardware yet.

## Known issues and unverified items

1. No UI screenshot or manual visual review yet for Settings, Software, new
   icons, context menu, wallpaper/accent changes, or window rules.
2. Wi-Fi scanning and connecting were not tested on a real Wi-Fi adapter.
3. Battery reading and clock/timezone display were not tested on laptop
   hardware.
4. Screenshot output and Software package installs were not tested in the live
   system.
5. The disk installer (automatic and manual partitioning, GRUB UEFI/BIOS,
   initramfs) was not run on real hardware; only shell syntax was checked
   locally.
6. Waydroid requires a binder-enabled kernel; not included.
7. Snap packages need systemd; the live session uses `infinity-init` + labwc.

## Suggested next tasks

- Boot the latest `v1.0.0-beta` ISO on the Dell laptop from Ventoy and check
  the desktop, Xwayland, Intel Wi-Fi firmware (`iwlwifi`), touchpad and
  terminal prompt.
- Run **Install Infinity OS** on a spare disk (or QEMU with a raw disk) and
  check UEFI and BIOS boot, login password, sudo and the desktop after reboot.
- Add binder-enabled kernel variant for Waydroid only with agreement.

## Work log

### 2026-12-22 — Security/bug fixes, contributor checks, release cleanup
- **Agent:** OSBuilder (Muse)
- **Commit:** `pending` (this commit; CI run recorded in a follow-up entry)
- **Changed:** Audit fixes, smallest correct set, no refactor:
  - Rust UB: `setenv`/`unsetenv` were called with non-NUL-terminated `b"TZ"`
    in the panel clock and Settings timezone apply; now `b"TZ\0"`, and a
    failed `localtime_r` no longer renders a bogus date.
  - Settings Restart/Power-off called `reboot(2)` as the desktop user and
    silently failed; they now use the setuid `/usr/bin/infinity-power`
    helper (like the panel) and report failure in the status line.
  - Setuid `infinity-power` resolves `sudo`/`env` by absolute path with a
    cleared environment and rejects extra arguments.
  - Popup pid files: a stale PID is only signalled after `/proc/<pid>/cmdline`
    proves it is that `infinity-panel` popup, so a recycled PID (browser,
    editor) is never SIGTERMed by clicking Start/quick settings.
  - Settings no longer interpolates config-file theme names into `sh -c`
    (gsettings runs with argv); timezone and language values from
    `settings.conf` are allowlist-validated before reaching root-owned
    files; cursor size is clamped; the account name for password changes is
    resolved from the real uid, not the spoofable `USER` environment;
    password minimum is 8 characters.
  - `apt_command` ran apt-get as the desktop user and always failed; it now
    uses passwordless sudo when not root, with an honest fallback message.
  - Installer: reserved/existing user names (root, live, system accounts)
    are rejected instead of corrupting `/etc/passwd`; password minimum 8;
    manual root/EFI/swap partitions must be distinct partitions on the
    selected disk and UEFI requires an ESP; the installed user no longer
    gets blanket `NOPASSWD: ALL` — terminal sudo asks for the chosen
    password and only the exact Settings commands are passwordless
    (validated with `visudo -cf` at install time); each installed system
    gets a fresh machine-id instead of the build-time one baked into the ISO.
  - Session: the configured hostname is applied at boot instead of being
    overwritten with `Infinitylinux`; the desktop log file is recreated
    without following a pre-planted symlink as root.
  - Supply chain: Brave, Infinity Task Manager and Infinity Notepad
    downloads are SHA-256-verified against the Brave index / GitHub asset
    digest when published; the Brave index filename is validated; kernel
    .debs are verified against the mainline `CHECKSUMS` file when present.
  - Workflow: least-privilege permissions, actions pinned to commit SHAs,
    checkout credentials are not persisted into the build job that runs
    upstream fetch/build scripts (failure-log pushes get the token in that
    step only), `ci-boot-log.txt` is path-ignored like the build log, and
    the release job validates assets before deleting anything and removes
    older releases/orphan tags only after the replacement exists.
  - Second audit round: release job validates tag/notes/prerelease, targets
    the built commit (`GITHUB_SHA`), only publishes on push to main, and
    main runs are never cancelled mid-release; cargo builds use `--locked`
    with lockfile-keyed caches; CI fails if an upstream app is missing
    instead of publishing an incomplete ISO; a pinned-kernel failure now
    fails the build instead of silently shipping the host kernel; bind
    mounts are always cleaned up and checked before `rm -rf`/squashfs;
    build environment paths are validated; apt mirrors default to HTTPS;
    downloads are HTTPS-only including redirects and GitHub asset URLs are
    host/path validated. Installer removes live-only polkit/NetworkManager
    relaxations from the target, uses a private log/mountpoint with a
    single-instance lock, shows human disk sizes, requires typing the disk
    name to erase, rejects mounted/too-small/non-ext4 manual root
    partitions, and discloses autologin/no-encryption up front. Session
    validates the desktop account and fails closed instead of running the
    desktop as root, keeps root `HOME=/root`, and refuses symlinked labwc
    config paths. Time sync needs two agreeing HTTPS sources within bounds;
    screenshot/Wi-Fi-report outputs are private; the initramfs rescue shell
    is serial-console-only with `infinity.debug=1`; `infinity-power`
    rejects system accounts.
  - Contributors: new `SECURITY.md` (private reporting, live-vs-installed
    scope), new **Checks** workflow for pull requests (cargo check, shell
    syntax, labwc XML; read-only permissions), CONTRIBUTING now describes
    the real CI triggers and dev setup, README layout/release wording fixed,
    PR template asks for the `WORKING.md` entry.
- **Files:** `rust-os/crates/infinity-desktop/src/{system.rs,apps.rs}`,
  `rust-os/crates/infinity-control/src/{lib.rs,settings.rs,bin/infinity-power.rs}`,
  `rust-os/desktop/{infinity-install.sh,infinity-session.sh,time-sync.sh,infinity-screenshot.sh,infinity-wifi-report.sh}`,
  `rust-os/boot/initramfs-init.sh`,
  `rust-os/scripts/fetch-upstream-apps.sh`, `build-live-iso.sh`,
  `.github/workflows/{build-live-iso.yml,checks.yml}`,
  `.github/PULL_REQUEST_TEMPLATE.md`, `SECURITY.md`, `CONTRIBUTING.md`,
  `README.md`, `WORKING.md`.
- **Checked:** `cargo check --workspace --manifest-path rust-os/Cargo.toml`
  passes locally; `sh -n`/`bash -n` on every shell script; labwc `rc.xml`
  XML parse; both workflow YAML files parse; the generated sudoers sample
  passes `visudo -cf`; GitHub shows exactly one release (`v1.0.0-beta`) and
  one tag before this push, so there were no older releases left to delete.
- **Not checked:** No display or real hardware: Settings power buttons,
  installer partitioning/sudoers on a real disk, Wi-Fi, and the new
  passwordless-sudo allowlist were not run on a laptop. The ISO build and
  QEMU boot test are CI's job for this push. Wi-Fi passwords still pass
  through `nmcli` argv, upstream git clones (File Manager, Zorin themes,
  Limine) are still unpinned, and Brave still runs with `--no-sandbox`;
  those need design decisions, not drive-by fixes.
- **CI run 50:** failed in the ISO build step: the new kernel CHECKSUMS
  parser picked the SHA-1 entry (listed first) and compared it as SHA-256,
  so the pinned-kernel fail-closed check correctly refused the download.
  Fixed by only accepting 64-hex-digit digests; rerun pending.
- **Next:** Watch the CI run for this push (ISO build + QEMU boot + release
  job replacing `v1.0.0-beta`); record the run number here; then test the
  installer and Settings on the Dell laptop, especially terminal `sudo`
  prompting for the password and Settings timezone/firewall/updates still
  working through the narrow sudoers allowlist.

### 2026-12-21 — GPL-3.0-or-later licensing, NOTICE.md and SPDX headers
- **Agent:** Buffy (Freebuff)
- **Commit:** `d8d3d91`
- **Changed:** Added the full unmodified GNU GPL v3.0 text as `LICENSE`
  (copied from `/usr/share/common-licenses/GPL-3`). Added `NOTICE.md` with
  the beta/as-is disclaimer, component license breakdown (Infinity Desktop +
  build scripts GPL-3.0-or-later, Linux kernel Ubuntu Mainline GPL-2.0, Ubuntu
  26.04 LTS packages under their own licenses, vendored `egui_term` MIT) and
  the Canonical/Ubuntu trademark disclaimer. Set the license of the Infinity
  Rust crates to `GPL-3.0-or-later` (workspace `rust-os/Cargo.toml` and
  `infinity-desktop`, `infinity-control`, `infinity-init`, `udev-rs` explicit
  `license = "GPL-3.0-or-later"`). Added SPDX + copyright headers
  (`Copyright (C) 2026 Infinity OS Contributors`) to 16 original `.rs` files
  and 10 `.sh` scripts after the shebang. Updated `README.md` with a `## License`
  section and `CONTRIBUTING.md` licence paragraph. No code logic changed.
  `rust-os/crates/egui_term/` (vendored, MIT) was left untouched.
- **Files:** `LICENSE`, `NOTICE.md`, `README.md`, `CONTRIBUTING.md`,
  `rust-os/Cargo.toml`, `rust-os/crates/{infinity-desktop,infinity-control,infinity-init,udev-rs}/Cargo.toml`,
  16 `.rs` files in `rust-os/crates/{infinity-desktop,infinity-control,infinity-init,udev-rs}/src`,
  10 `.sh` files (`build-live-iso.sh`, `rust-os/boot/initramfs-init.sh`,
  `rust-os/desktop/*.sh`, `rust-os/scripts/*.sh`, `scripts/inspect-live-boot.sh`).
- **Checked:** `cargo check --workspace` still passes; `sh -n`/`bash -n` on the
  edited scripts; header scan of all `.rs`/`.sh` files.
- **Not checked:** No runtime or ISO build here (comment-only source changes).
- **Next:** Watch the CI run for this push (ISO build + QEMU boot + release job).

### 2026-12-21 — Beta laptop fixes: labwc 0.9, panel split, touchpad, icons, disks, docs for contributors
- **Agent:** Buffy (Freebuff)
- **Commit:** `ed5a570`
- **Changed:** Fixed the Beta 3 failures reported from a Dell laptop. Root
  causes: (1) the session copied the CI host's labwc 0.7.1 instead of Ubuntu
  26.04's 0.9.3, so labwc died when lazy Xwayland closed after 30 s idle and
  the restart loop followed; (2) the desktop shell was a raised maximized
  window and hid apps / made shortcuts look dead; (3) `SnapToRegion` app rules
  and missing server decorations gave start-menu-sized windows with no
  window buttons; (4) rc.xml used libinput category `touch` (touchscreen)
  instead of `touchpad`; (5) bundled fallback PNGs were installed over the
  real system icons (fake Brave icon); (6) power buttons called `reboot(2)` as
  a normal user. New architecture: `infinity-desktop` is a fullscreen
  always-on-bottom background; new `infinity-panel` binary is an always-on-top
  taskbar plus popup windows (`--start`, `--quick`, `--network`,
  `--windowmenu`, `--toast`, `--drives` = This PC disks via lsblk +
  udisksctl); `rc.xml` became a template with `@...@` tokens filled by
  `infinity-session.sh` from DRM sysfs (taskbar strip, popup positions,
  `<margin bottom=56>`); window rules request server decorations for
  `infinity-*`, `*notepad*`, `*file-manager*`, `*task-manager*`; desktop icons
  use a multi-column grid with drag reorder; new setuid `infinity-power` bin;
  rootfs loop now installs `labwc cage seatd udisks2 ntfs-3g exfatprogs`;
  session exports `NO_AT_BRIDGE=1`, `GTK_A11Y=none`, WebKitGTK env vars and
  starts a session D-Bus; bundled icon install loop removed; release is one
  rolling `v1.0.0-beta` (no numbered beta tags); added `CONTRIBUTING.md`, PR
  and issue templates, updated README, AGENTS.md, DESKTOP-CUSTOMIZATION.md,
  rust-os/README.md and release notes.
- **Files:** `rust-os/crates/infinity-desktop/src/{apps.rs,main.rs,lib.rs,system.rs,bin/infinity-panel.rs}`,
  `rust-os/crates/infinity-desktop/Cargo.toml`,
  `rust-os/crates/infinity-control/src/{settings.rs,bin/infinity-power.rs}`,
  `rust-os/crates/infinity-control/Cargo.toml`,
  `rust-os/crates/infinity-init/src/main.rs`, `rust-os/desktop/labwc/rc.xml`,
  `rust-os/desktop/infinity-session.sh`, `build-live-iso.sh`, `RELEASE`,
  `.github/workflows/build-live-iso.yml`, `rust-os/Cargo.toml`,
  `docs/RELEASE-NOTES-1.0-BETA.md`, `CONTRIBUTING.md`,
  `.github/PULL_REQUEST_TEMPLATE.md`, `.github/ISSUE_TEMPLATE/*`, `README.md`,
  `AGENTS.md`, `docs/DESKTOP-CUSTOMIZATION.md`, `rust-os/README.md`.
- **Checked:** `cargo check --workspace` (exit 0, two warnings fixed),
  `sh -n`/`bash -n` on the session and build scripts, `rc.xml` XML parse,
  YAML parse of the workflow, shell calculation of the rc.xml tokens.
- **Not checked:** No display or real hardware here: the ISO was not built
  locally and the new taskbar, Start menu, popups, window titlebars, touchpad
  tap, icons, disks and power helper were not viewed running. Only the CI
  QEMU boot test and a real laptop test can confirm the Beta fixes.
- **Next:** Watch the CI run for this push (ISO build + QEMU boot + release
  job replacing `v1.0.0-beta.3` with `v1.0.0-beta`); then test on the Dell
  laptop and report anything that still fails.

### 2026-12-21 — Beta 3 CI run 47 passed; release v1.0.0-beta.3 published
- **Agent:** Codebuff / Buffy
- **Commit:** `f814947`
- **Changed:** No code change. CI run 47 (`f814947`) built the ISO, passed the
  QEMU UEFI boot test and the release job deleted `v1.0.0-beta.2` and published
  **Infinity-OS 1.0 Beta 3** (`v1.0.0-beta.3`, prerelease) with
  `infinity-os-1.0.0-beta.3-x86_64-live.iso` and its `.sha256`.
- **Files:** `WORKING.md`
- **Checked:** GitHub release page shows only `v1.0.0-beta.3`; the Beta 2 tag
  URL returns 404; the release lists both assets. QEMU boot test passed, so the
  new session started labwc and the desktop shell within the test window.
- **Not checked:** Real laptop boot, wallpaper/icon look, app launch above the
  desktop, audio, Bluetooth and the installer were not viewed or run.
- **Next:** Boot `v1.0.0-beta.3` from Ventoy on the Dell laptop and report what
  the screen shows (desktop start count, icons, app launch, wallpapers).

### 2026-12-21 — Beta 3: desktop/icon/launch fixes, wallpapers, no Snap, faster boot
- **Agent:** Codebuff / Buffy
- **Commit:** `9be6663`
- **Changed:**
  - **Desktop crashes / black screen:** `infinity-session.sh` waits for DRM card
    and input event nodes before labwc starts, starts NetworkManager, the Wi-Fi
    rescan, Flatpak setup and time sync in the background so the compositor
    starts sooner, stops a stale `infinity-desktop` before a compositor restart
    or cage fallback, and starts the session D-Bus bus.
  - **Apps open above the desktop:** `infinity-desktop` is now a borderless
    maximized window with app id `infinity-desktop` (not a fullscreen
    toplevel, which stays above app windows in labwc). New labwc window rule
    `infinity-desktop`: no server decoration, skipTaskbar, skipWindowSwitcher,
    action Lower. Autostart starts one shell instance only. Desktop, Start menu
    and taskbar launches show an "Opening ..." toast at once.
  - **Icons:** new `src/icons.rs` + `image` dependency. Loads the original PNG
    icon from the system icon themes / `.desktop` entries when present (Brave,
    Infinity File Manager, Infinity Task Manager, other apps), falls back to
    bundled assets, and resizes with Lanczos3 to the exact drawn pixel size
    (cached textures). Taskbar window buttons show the real app icon;
    unknown apps get a vector window glyph. New 512 px notepad-and-pencil
    `assets/notepad.png` replaces the "IN|" initials icon (upstream icon
    install removed).
  - **Windows 11 look:** glass translucent taskbar, pinned app grid Start menu
    with 44 px icons, larger desktop shortcuts (54 px icons, 96 px cells) with
    shadowed labels, wider Start menu.
  - **Wallpapers:** six new 1392x752 wallpaper pictures in
    `assets/wallpapers/` installed to `/usr/share/backgrounds/infinity/`.
    Shell paints them cover-cropped at screen pixel size; Settings shows
    thumbnail previews; `infinity-settings --personalization` opens that page
    from the desktop "Change wallpaper" menu. Custom `image:` paths still work.
  - **No Snap:** removed `snapd` and `gnome-software-plugin-snap` from the
    rootfs packages and Snap from the session, desktop text, Settings, README,
    AGENTS and docs. Only Ubuntu APT packages and Flatpak remain.
  - **Boot speed and services:** `udev-rs --coldplug` runs in parallel on 8
    threads and no longer blocks `infinity-init`; the session starts PipeWire,
    WirePlumber, pipewire-pulse (as the desktop user on the session bus) and
    bluetoothd; rootfs packages add `pipewire pipewire-pulse pipewire-alsa
    wireplumber alsa-utils bluez` (optional loop).
  - **Version/release:** `1.0.0-beta.3`, tag `v1.0.0-beta.3`, name
    "Infinity-OS 1.0 Beta 3", new `docs/RELEASE-NOTES-1.0-BETA-3.md`; the CI
    release job replaces `v1.0.0-beta.2`.
- **Files:** `rust-os/crates/infinity-desktop/src/icons.rs` (new),
  `src/main.rs`, `src/lib.rs`, `Cargo.toml`, `assets/notepad.png`,
  `assets/wallpapers/*.png` (new), `rust-os/crates/infinity-control/src/settings.rs`,
  `rust-os/desktop/infinity-session.sh`, `rust-os/desktop/labwc/rc.xml`,
  `rust-os/crates/infinity-init/src/main.rs`, `rust-os/crates/udev-rs/src/main.rs`,
  `rust-os/Cargo.toml`, `rust-os/Cargo.lock`, `build-live-iso.sh`, `RELEASE`,
  `.github/workflows/build-live-iso.yml`, `README.md`, `rust-os/README.md`,
  `AGENTS.md`, `docs/DESKTOP-CUSTOMIZATION.md`, `docs/RELEASE-NOTES-1.0-BETA-3.md`
  (new), `WORKING.md`
- **Checked:** `cargo check --workspace` passed, `bash -n build-live-iso.sh`,
  `sh -n rust-os/desktop/infinity-session.sh` and the `rc.xml` XML parse passed.
- **Not checked:** UI look on a display, launch behavior on real hardware,
  labwc stability on the Dell laptop, audio/Bluetooth hardware, installer.
  CI build and QEMU boot result were pending at commit time.
- **Next:** Check CI run result, verify the Beta 3 release, then boot on the
  laptop: check desktop appears without restarts, icons are sharp, apps open
  above the desktop, wallpaper changes live, and Sound/Bluetooth settings.

### 2026-12-20 — Beta 2 CI run 46 passed; release v1.0.0-beta.2 published
- **Agent:** Codebuff / Buffy
- **Commit:** `bd7ac67`
- **Changed:** No code change. CI run 46 (`bd7ac67`) built the ISO, passed the
  QEMU UEFI boot test and the release job deleted `v1.0.0-beta` and published
  **Infinity-OS 1.0 Beta 2** (`v1.0.0-beta.2`, prerelease) with
  `infinity-os-1.0.0-beta.2-x86_64-live.iso` and its `.sha256`.
- **Files:** `WORKING.md`
- **Checked:** GitHub release page shows only `v1.0.0-beta.2`; the old tag URL
  returns 404; the release lists both assets. QEMU boot test passed, so labwc
  ran as the `live` user via setpriv/seatd and the desktop log reached ttyS0.
- **Not checked:** Real laptop boot, Intel Wi-Fi firmware, Xwayland apps and the
  disk installer were not run on real hardware.
- **Next:** Boot `v1.0.0-beta.2` from Ventoy on the Dell laptop and test the
  installer on a spare disk.

### 2026-12-20 — Beta 2: fix laptop crash, Intel firmware, installer, green terminal
- **Agent:** Codebuff / Buffy
- **Commit:** `ecc4f25`
- **Changed:**
  - **Session/labwc crash fixes:** `rc.xml` `Alt+Print` -> `A-Print` (fixes the
    rcxml "expect <keybind key=>" errors and "Invalid keybind"). Session
    launches labwc with `setsid -w` in its own session, logs full output,
    restarts it, and after two quick exits falls back to cage. Xwayland runs
    with `XWAYLAND_NO_GLAMOR=1` and `WLR_NO_HARDWARE_CURSORS=1` in software
    mode; `infinity.softgpu=1` and `infinity.gl=1` are handled. The "safe GPU"
    Limine entry no longer uses `nomodeset`. The session script also moved
    polkitd/packagekitd/Flatpak/snap out of the NetworkManager `if` block.
  - **Desktop user:** session detects the desktop user (`/etc/infinity/desktop-user`,
    then `live`, then the first uid 1000+ user), chowns `XDG_RUNTIME_DIR`, and
    starts labwc/cage with `setpriv --reuid --regid --init-groups`. seatd is
    started on `/run/seatd.sock` (group video). A root tail pump copies
    `/tmp/infinity-desktop.log` to ttyS0 so CI still sees desktop logs.
  - **Wi-Fi firmware:** `install_firmware` now decompresses `.zst`/`.xz`/`.gz`
    firmware to plain names and matches compressed variants (fixes
    iwlwifi-8265 "no suitable firmware found").
  - **Green terminal:** terminal palette has a green foreground/background tint;
    `/etc/profile.d/infinity-shell.sh` sets a green `\u@Infinitylinux` prompt,
    green LS_COLORS and aliases; hostname is `Infinitylinux`.
  - **Home paths:** Rust desktop/settings use `$HOME` instead of `/home/live`;
    screenshot and Wi-Fi report scripts use `$HOME`.
  - **Installer:** new `rust-os/desktop/infinity-install.sh` (whiptail TUI:
    language, keyboard, timezone, hostname, user, password, sudo, automatic or
    cfdisk partitioning, copy from `/mnt/live-ro`, fstab, GRUB UEFI/BIOS,
    initramfs). New desktop/start-menu app "Install Infinity OS" with a drawn
    green icon. Initramfs binds the squashfs lower layer to `/mnt/live-ro`.
    Rootfs packages added: whiptail, rsync, locales, gdisk, parted, dosfstools,
    fdisk, efibootmgr, initramfs-tools, grub packages, shim-signed.
  - **Release:** version `1.0.0-beta.2`, tag `v1.0.0-beta.2`, name
    "Infinity-OS 1.0 Beta 2"; workflow release job now deletes older
    releases/tags and recreates the release. New
    `docs/RELEASE-NOTES-1.0-BETA-2.md`. Corrected stale Current state lines
    (Store references, run 42/43 artifact, old README ISO name).
- **Files:** `rust-os/desktop/infinity-session.sh`,
  `rust-os/desktop/infinity-install.sh` (new),
  `rust-os/desktop/infinity-screenshot.sh`,
  `rust-os/desktop/infinity-wifi-report.sh`,
  `rust-os/desktop/labwc/rc.xml`, `rust-os/boot/initramfs-init.sh`,
  `rust-os/boot/limine.conf`, `build-live-iso.sh`,
  `.github/workflows/build-live-iso.yml`, `RELEASE`,
  `rust-os/Cargo.toml`, `rust-os/Cargo.lock`,
  `rust-os/crates/infinity-init/src/main.rs`,
  `rust-os/crates/infinity-desktop/src/main.rs`,
  `rust-os/crates/infinity-desktop/src/system.rs`,
  `rust-os/crates/infinity-desktop/src/terminal.rs`,
  `rust-os/crates/infinity-control/src/lib.rs`,
  `rust-os/crates/infinity-control/src/settings.rs`, `README.md`, `AGENTS.md`,
  `docs/RELEASE-NOTES-1.0-BETA-2.md` (new), `WORKING.md`
- **Checked:** `sh -n`/`bash -n` on the changed scripts, `rc.xml` XML parse,
  `cargo check --workspace` passed locally.
- **Not checked:** No real-hardware boot; installer, GRUB, partitioning,
  auto-login desktop user, Xwayland without GLAMOR, Wi-Fi firmware and the
  green terminal were not viewed at runtime. CI build/QEMU result pending.
- **Next:** Read the new CI run logs (`ci-boot-log.txt` if it fails), fix any
  build/boot error, then test the Beta 2 ISO on the laptop and run the
  installer on a spare disk.

### 2026-12-20 — Infinity-OS 1.0 Beta GitHub release
- **Agent:** Codebuff / Buffy
- **Commit:** `5430541`
- **Changed:**
  - Version is now `1.0.0-beta` in the workspace, the init banner and the
    default `ISO_NAME`, so the ISO is
    `infinity-os-1.0.0-beta-x86_64-live.iso`.
  - New root `RELEASE` file (`tag=v1.0.0-beta`, name, notes file,
    `prerelease=true`) tells CI what to publish.
  - `.github/workflows/build-live-iso.yml`: dropped the `v*` tag trigger (the
    job creates the tag itself, so a tag push can no longer start a second
    1.2 GB build) and replaced the tag-only `softprops/action-gh-release` step
    with a new `release` job. After a passing build on `main` it reads
    `RELEASE`, downloads the tested `infinity-os-live-iso` artifact from the
    same run and creates the release once with `gh release create`
    (`contents: write`, prerelease, `--target main`). If the release already
    exists it logs a notice and leaves it unchanged.
  - New `docs/RELEASE-NOTES-1.0-BETA.md`: download, checksum, USB write,
    features and known limits. README now points at the release first.
- **Files:** `RELEASE` (new), `docs/RELEASE-NOTES-1.0-BETA.md` (new),
  `.github/workflows/build-live-iso.yml`, `rust-os/Cargo.toml`,
  `rust-os/Cargo.lock`, `rust-os/crates/infinity-init/src/main.rs`,
  `build-live-iso.sh`, `README.md`, `AGENTS.md`, `WORKING.md`
- **Checked:** YAML parse of the workflow, version strings, `cargo check` and
  shell/XML syntax of the touched files.
- **Result:** workflow run 45 (`7b2c770`) passed the QEMU boot test, then the
  `release` job created **Infinity-OS 1.0 Beta** (`v1.0.0-beta`, prerelease)
  with `infinity-os-1.0.0-beta-x86_64-live.iso` (1364 MB) and its `.sha256`.
  URL: https://github.com/zawarbaigofficial/Infinity-OS/releases/tag/v1.0.0-beta
- **Not checked:** The release page and the downloaded ISO were not viewed on
  a display. GUI still not viewed.
- **Next:** Download the release ISO and boot it on hardware. For a later
  version, change `tag`/`name` in `RELEASE`; the job creates each release once.

### 2026-12-18 — Remove Store, add GNOME Software + Zorin themes + Notepad + taskbar windows
- **Agent:** Codebuff / Buffy
- **Commit:** pending
- **Changed:**
  - **Infinity Store removed:** deleted `src/store.rs`, the `infinity-store`
    binary and asset, its desktop entry, icon install and all desktop/menu
    references. Replaced by Ubuntu's **GNOME Software** (`gnome-software`) in
    the desktop app list, taskbar, Start menu and Settings → Apps.
  - **Software backends:** rootfs installs `gnome-software`, `packagekit`,
    `polkitd`, `flatpak`, `gnome-software-plugin-flatpak`, `snapd`,
    `gnome-software-plugin-snap` (each optional, so a missing package does not
    fail the build). Flathub remote is added at build time. A polkit rule lets
    the `live` user install/remove packages without a prompt. The session
    starts `polkitd` and `packagekitd`, adds Flathub and logs flatpak/snap.
    Snapd still needs systemd; this is documented as a live-session limit.
  - **Zorin themes:** fetch script clones `ZorinOS/zorin-desktop-themes` and
    `ZorinOS/zorin-icon-themes`; build copies the `Zorin*` themes/icons into
    the rootfs `/usr/share/themes` and `/usr/share/icons`. Defaults are
    `ZorinBlue-Dark` GTK theme, `Zorin` icons, Adwaita cursor 24 px, dark mode.
  - **Settings:** new GTK theme / icon pack / cursor / dark-light mode / taskbar
    layout controls, accent, "Apply theme system-wide" and "Reset Infinity
    defaults". Apply writes GTK 3/4 `settings.ini`, labwc environment, user
    `themerc-override` and `Infinity` theme, gsettings keys and settings.conf,
    then runs `labwc --reconfigure`. Sidebar is collapsible (compact/expanded,
    saved as `settings_sidebar_compact`). Apps card opens GNOME Software.
  - **Desktop shell:** taskbar layout pref (`center` / `left`); real open-window
    list from `wlr-foreign-toplevel-management` (`src/windows.rs`, new
    `wayland-client` + `wayland-protocols-wlr` deps): click focuses, middle-click
    closes, right-click menu has Switch/Restore, Minimize, Maximize, Close.
    Pinned apps show running indicators. Desktop icons can be dragged to
    reorder (saved in `desktop_order.conf`). Infinity Notepad icon/app added.
  - **Infinity Notepad:** fetch script gets the latest x64 `.tar.gz` release;
    build installs `/opt/infinity-notepad`, wrapper, icon, desktop entry, MIME
    associations (default for text/plain, Markdown, source and config files;
    HTML stays with Brave) and a GitHub auto-update helper. Directories are
    owned by `live` so both Notepad and Task Manager updaters can write.
  - **labwc:** added `Super+N` Notepad, `Super+S` Software, `Alt+Space` window
    client menu, `Super+Shift+S` screenshot, and window rules for Notepad and
    Software; removed the Store rule.
  - **Docs:** new `docs/DESKTOP-CUSTOMIZATION.md` (theme sources, removed
    packages, shortcuts, customization files); README/rust-os README/AGENTS
    updated.
- **Files:** `build-live-iso.sh`, `.github/workflows/build-live-iso.yml`
  (unchanged in this round), `rust-os/scripts/fetch-upstream-apps.sh`,
  `rust-os/desktop/infinity-session.sh`, `rust-os/desktop/labwc/rc.xml`,
  `rust-os/crates/infinity-desktop/Cargo.toml`, `src/lib.rs`, `src/main.rs`,
  `src/system.rs`, `src/windows.rs` (new), `assets/notepad.png` (new),
  `assets/software.png` (renamed from `store.png`),
  `rust-os/crates/infinity-control/Cargo.toml`, `src/lib.rs`, `src/settings.rs`,
  deleted `src/store.rs` and `assets/store.png`, `README.md`, `rust-os/README.md`,
  `AGENTS.md`, `docs/DESKTOP-CUSTOMIZATION.md` (new)
- **Checked:** `cargo check --workspace --manifest-path rust-os/Cargo.toml`
  passed; `bash -n build-live-iso.sh`, `bash -n
  rust-os/scripts/fetch-upstream-apps.sh`, `sh -n
  rust-os/desktop/infinity-session.sh` passed; `rc.xml` XML parse passed.
- **Not checked:** No ISO was built locally (needs root/Ubuntu host). GUI not
  viewed; Zorin theme sync, window list, drag reorder, GNOME Software installs
  (APT/Flatpak/Snap), Notepad auto-update and `Alt+Space` menu are untested at
  run time. CI run result not yet known.
- **Next:** Let the live ISO workflow build; boot the ISO and test Software
  installs, theme switching, window list buttons, Notepad default open and
  auto-update. Snap packages remain limited by the non-systemd init.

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
