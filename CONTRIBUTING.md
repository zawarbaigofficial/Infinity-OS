# Contributing to Infinity OS

Pull requests are welcome. You can help with code, hardware tests, drivers,
documentation, translations, icons, wallpapers or bug reports. You do not need
to be a core team member to open a pull request.

## Ground rules

- Be respectful. Keep discussions about the work, not the person.
- Small, focused pull requests are easier to review and merge. One change
  per pull request.
- Do not commit build output, ISO files, `build/`, `rust-os/target/`,
  `ci-build-log.txt` or `ci-boot-log.txt`.
- Do not add Snap support back (`snapd`, `gnome-software-plugin-snap`). Only
  Ubuntu APT packages and Flatpak are supported.
- Do not add `infinity-store` back. GNOME Software is the software center.
- The desktop must stay native Rust (egui/eframe) on Wayland/labwc. Keep the
  desktop background in the always-on-bottom window (`infinity-desktop`) and
  the taskbar/popups in the always-on-top windows (`infinity-panel`), and keep
  the icon textures pre-sized with Lanczos3.
- Follow `AGENTS.md` for the workflow rules and `WORKING.md` for the handoff
  log.

## How to open a pull request

1. Fork the repository and create a branch from `main`
   (for example `fix/touchpad-tap` or `docs/install-steps`).
2. Make your change in your branch. For code changes, run the smallest check
   that covers the change (see below).
3. Add an entry at the top of the `Work log` section in `WORKING.md` in the
   same commit as your project change. State what changed, files, checks, what
   you could not check, and the next step.
4. Commit and push to your fork.
5. Open a pull request against `main` and fill in the pull request template.
   Say what you tested and what you did not test. Screenshots or a short
   description of the hardware help a lot for UI and driver changes.
6. A maintainer reviews the pull request. The **Checks** workflow runs the
   Rust compile check, shell syntax checks and the labwc XML check on pull
   requests that touch code. The full live-ISO build, QEMU boot test and
   `release` job run on pushes to `main` (or manual dispatch), not on pull
   requests, so a green Checks run is not proof the ISO boots.

Small typo and documentation fixes can go straight to a pull request without
an issue. For larger features, open an issue first so the design can be
discussed before you write a lot of code.

## Checks

```bash
# Rust compile check for the whole workspace (about 1-2 minutes without cache)
cargo check --workspace --manifest-path rust-os/Cargo.toml

# Shell syntax checks
sh -n rust-os/desktop/infinity-session.sh
bash -n build-live-iso.sh
bash -n rust-os/desktop/infinity-install.sh

# labwc rc.xml must stay valid XML (placeholders included)
python3 -c 'import xml.etree.ElementTree as ET; ET.parse("rust-os/desktop/labwc/rc.xml")'
```

A full ISO build needs root on an Ubuntu 24.04+ host and is done by CI:

```bash
bash rust-os/scripts/fetch-upstream-apps.sh
sudo ./build-live-iso.sh
```

Do not run `npx convex` or similar services; this project has no web backend.

## What to report in a bug report

- Laptop/PC model and CPU/GPU, Wi-Fi card if the bug is about Wi-Fi or Bluetooth.
- Which ISO you booted (from `RELEASE`: the tag is `v1.0.0-beta`).
- What you clicked or typed, what you expected, and what happened.
- A photo/screenshot of the screen if possible, and the session log lines
  from the console (`infinity-session: ...`, `infinity-desktop: ...`).
- Whether it also happens from the Ventoy USB, from a written USB stick, or
  only after installing to a disk.

## Development setup

- Rust stable (`cargo`), GTK 3 and XCB development packages for egui/winit.
  On Ubuntu 24.04 or newer, the package list in the
  [README build section](README.md#build-the-iso-yourself-ubuntu-2404-or-newer)
  covers both the Rust workspace and the ISO build; for Rust-only work the
  `libgtk-3-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev` and
  `libxcb*-dev` packages from that list are the important ones.
- Iterate on the desktop without building an ISO: `cargo check --workspace
  --manifest-path rust-os/Cargo.toml` for a compile check, or run a single
  binary from `rust-os/target/debug/` (for example `infinity-settings`) on
  your own Wayland desktop. The full ISO and QEMU boot test are CI's job.
- `rust-os/scripts/fetch-upstream-apps.sh` fetches Brave, Infinity Notepad,
  Infinity Task Manager and Infinity File Manager; the image still boots
  without them and shows a clear message when they are missing.
- `AGENTS.md` lists the layout, build checks and hard-won rules in detail.

## Security reports

Do not open a public issue for a security problem. See
[`SECURITY.md`](SECURITY.md) for how to report it privately.

## Licence

By contributing you agree that your work is licensed under the same license
as the project: the GNU General Public License v3.0 or later
(GPL-3.0-or-later) for Infinity Desktop and the OS build scripts. See
[`LICENSE`](LICENSE) and [`NOTICE.md`](NOTICE.md). The vendored `egui_term`
crate keeps its MIT license, and fetched upstream apps and themes keep their
own licenses.
