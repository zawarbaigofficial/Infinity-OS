# AGENTS.md — Infinity OS

Read this file, `README.md` and `WORKING.md` before you change anything.
Multiple AI agents work on this repository. `WORKING.md` is the shared handoff
log. Keep it current.

## Mandatory workflow

1. **Read first**
   - `WORKING.md` (latest entries are at the top).
   - `README.md` and `rust-os/README.md` for the system overview.
   - `build-live-iso.sh` and `.github/workflows/build-live-iso.yml` before you
     touch the build or the live session.
   - `git log --oneline -10` to see recent commits.
2. **Make the smallest correct change.** Follow the existing structure. Do not
   refactor unrelated code.
3. **Update `WORKING.md`.** Every commit that changes the project must also
   update `WORKING.md` in the same commit:
   - Add a new entry at the top of `Work log`.
   - Use the template in `WORKING.md`.
   - State what changed, which files changed, what you checked, what you could
     not check, and the next step.
   - Never delete or rewrite old entries. If you correct an old entry, add a new
     entry that explains the correction.
4. **Fetch before you push.** The live ISO workflow can commit
   `ci-build-log.txt` or `ci-boot-log.txt` to `main` when a run fails. Fetch and
   rebase onto `main` before pushing. Do not discard another agent's changes.
5. **Push only when asked.** For normal feature work in this project, commit to
   `main` and push after checks pass. Do not force-push.

## What this project is

Infinity OS is a bootable x86_64 live ISO for laptops and USB sticks. It boots
straight into a native Rust desktop on Wayland (labwc), on top of an Ubuntu
26.04 LTS (`resolute`) root file system. It is not a web page and not a mock.

### Layout

| Path | Purpose |
| --- | --- |
| `rust-os/crates/infinity-desktop/` | Native Rust desktop shell (egui/eframe): icons, taskbar, Start menu, network panel, context menu, wallpaper, clock, battery, terminal |
| `rust-os/crates/infinity-control/` | `infinity-settings` binary (Infinity Store was removed; Software is GNOME Software) |
| `rust-os/crates/infinity-init/` | PID 1 init for the live system |
| `rust-os/crates/udev-rs/` | Hardware/udev probe |
| `rust-os/desktop/` | Live session script (`infinity-session.sh`), disk installer (`infinity-install.sh`), labwc config (`labwc/rc.xml`), `infinity-screenshot.sh`, `time-sync.sh` |
| `rust-os/boot/` | Limine config and live boot init |
| `rust-os/crates/infinity-desktop/assets/` | App icon PNG files |
| `rust-os/scripts/fetch-upstream-apps.sh` | Fetches Infinity Task Manager, Infinity File Manager and Brave |
| `build-live-iso.sh` | Builds the rootfs, kernel/initramfs, squashfs and hybrid ISO |
| `.github/workflows/build-live-iso.yml` | CI build, QEMU smoke test and artifact upload |

## Build and checks

Run the smallest check that covers your change.

```bash
# Rust compile check for the whole workspace (about 1 minute without cache)
cargo check --workspace --manifest-path rust-os/Cargo.toml

# Release build used by CI
cargo build --workspace --release --manifest-path rust-os/Cargo.toml

# Shell syntax check
sh -n rust-os/desktop/infinity-session.sh

# XML check for labwc config
python3 -c 'import xml.etree.ElementTree as ET; ET.parse("rust-os/desktop/labwc/rc.xml")'
```

- A full ISO build (`sudo ./build-live-iso.sh`) needs root and an Ubuntu 24.04+
  build host. Do not run it in the shared chat VM unless you have root.
- Push to `main` triggers the live ISO workflow. For speed, CI uses
  `SKIP_RUST_BUILD=1` after its own Rust build step.
- CI passes only when the QEMU boot log contains
  `infinity-session: labwc desktop is running` and
  `infinity-desktop: native desktop ready`, with no labwc exit or xkb/EGL error.
- CI publishes `infinity-os-live-iso` and
  `infinity-os-live-iso-main-<run>` artifacts.
- The `release` job publishes the ISO as a GitHub release once per version.
  It reads the root `RELEASE` file (`tag=`, `name=`, `notes=`, `prerelease=`);
  change that file for the next version. The workflow has no `v*` tag trigger,
  because the job creates the tag itself.
- Version `1.0.0-beta.3` is the public name **Infinity-OS 1.0 Beta 3**
  (replaces `v1.0.0-beta.2`). Keep the workspace version, `infinity-init` banner
  and default `ISO_NAME` in step.
- Files matching `**.md` do not trigger the ISO workflow.

## Hard-won rules

- **Do not export `WAYLAND_DISPLAY` in `infinity-session.sh` before labwc starts.**
  labwc then tries to use a nested Wayland backend and fails with
  `Could not connect to remote display`. labwc creates its own DRM backend and
  exports `WAYLAND_DISPLAY` to its children.
- **Do not use `ToggleShowDesktop` in `labwc/rc.xml`.** The installed labwc
  rejects it as an invalid action.
- **Keep the Ubuntu 26.04 rootfs loader, udev rules and XKB/font data.** Never
  overwrite them with older build-host copies. The loader is copied only when
  missing; host binaries in a chroot cause segfaults.
- **Keep the mainline kernel pinned** (default `7.3.9`). The same commit must
  build the same ISO.
- **Use the native Rust stack** (egui/eframe, Slint upstream apps) instead of
  importing Cinnamon/Muffin. The session must stay Wayland/labwc with XWayland.
- **Waydroid is not preinstalled.** It needs a binder-enabled kernel. XWayland
  is enabled for Wine; install Wine from Software (GNOME Software).
- **Infinity Store is removed.** Do not add `infinity-store` back. Software is
  Ubuntu's `gnome-software` with PackageKit/APT and Flatpak only. Snap is not
  supported: do not install `snapd` or `gnome-software-plugin-snap`.
- **The desktop shell is a borderless maximized window, not a fullscreen
  toplevel.** A fullscreen shell stays above app windows in labwc. Keep
  `with_maximized(true)` and the `infinity-desktop` labwc rule.
- **Icons are pre-sized textures.** The shell resizes original PNG icons to
  the exact pixel size with Lanczos3 (`src/icons.rs`); do not go back to
  painting large images directly with bilinear scaling.
- **Theme sources are remote.** Zorin GTK/icon themes are cloned at build time;
  the default GTK theme is `ZorinBlue-Dark` with `Zorin` icons. See
  `docs/DESKTOP-CUSTOMIZATION.md`.
- **Check network/Battery/time behavior from real system data** (`nmcli`,
  `/sys/class/power_supply`, system timezone). Do not add dummy values.
- **CI failure logs:** action logs need auth (403 unauthenticated). On failure,
  CI commits `ci-build-log.txt` or `ci-boot-log.txt` to `main`. Fetch and read
  it, then delete the captured log file in your fix commit.
- **Network in tests:** the live session starts NetworkManager and logs state as
  `infinity-session: NetworkManager started: ...`.
- **UI not viewed?** Say so. Only state that behavior works if you saw it on a
  display, in QEMU or on real hardware. Build passing is not runtime proof.

## Commands and environment notes

- Poll workflow runs with:
  `https://api.github.com/repos/zawarbaigofficial/Infinity-OS/actions/runs?branch=main&per_page=1`
- Fetch the committed boot log with `git show FETCH_HEAD:ci-boot-log.txt`.
- Commit identity used by agents:
  `git -c user.name="zawarbaigofficial" -c user.email="zawarbaigofficial@users.noreply.github.com" commit ...`
- Rust tools are at `$HOME/.cargo/bin` if `cargo` is not in `PATH`.

## Handoff checklist

- [ ] Code or config change is complete and minimal.
- [ ] Relevant check ran and passed (or the failure is explained).
- [ ] `WORKING.md` has a new top entry with files, checks and next step.
- [ ] Fetched/rebase before push; captured CI logs removed if present.
- [ ] Final reply states what changed, what was checked and what remains
      unverified.
