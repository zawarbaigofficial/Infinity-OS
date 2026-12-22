# Infinity OS — Notice and Component Licenses

## Beta status and warranty disclaimer

Infinity OS is **currently in beta / active testing**. It is experimental
software: features may change, break or be removed at any time, and the image
may not boot on every computer.

Infinity OS is provided **"as is", without warranty of any kind**, express or
implied, including but not limited to the warranties of merchantability,
fitness for a particular purpose and non-infringement. Use it at your own
risk. Back up your data before you boot the live image or install Infinity OS
on a disk. To the maximum extent permitted by law, the Infinity OS project and
its contributors are not liable for any damage, data loss or other harm that
results from using this software.

## Component license breakdown

Infinity OS combines original project code with third-party components. Each
component keeps its own license:

| Component | License |
| --- | --- |
| **Infinity Desktop** (Rust crates: `infinity-desktop`, `infinity-control`, `infinity-init`, `udev-rs` — desktop background, taskbar/panel, terminal, Settings, power helper, init, hardware probe) | **GNU General Public License v3.0 or later (GPL-3.0-or-later)** — see [`LICENSE`](LICENSE) |
| **Infinity OS build scripts** (`build-live-iso.sh`, `rust-os/desktop/*.sh`, `rust-os/scripts/*.sh`, `rust-os/boot/initramfs-init.sh`, `scripts/inspect-live-boot.sh`) and project configuration | **GNU General Public License v3.0 or later (GPL-3.0-or-later)** — see [`LICENSE`](LICENSE) |
| **Linux Kernel (Ubuntu Mainline)** | **GNU General Public License v2.0 (GPL-2.0)** |
| **Ubuntu 26.04 LTS ("Resolute Raccoon") base packages** | Remain under their respective upstream open-source licenses (for example GPL-2.0, GPL-3.0, LGPL-2.1, MIT, BSD, Apache-2.0, MPL-2.0). Ubuntu is a trademark of Canonical Ltd. |
| **Vendored `egui_term` crate** (`rust-os/crates/egui_term`, from Harzu/egui_term) | MIT (keeps its own license; not covered by the GPL-3.0-or-later of Infinity Desktop) |
| **Upstream apps and themes fetched at build time** (Brave Browser, GNOME Software, Infinity Notepad, Infinity Task Manager, Infinity File Manager, Zorin GTK/icon themes, and other third-party applications) | Remain under their respective upstream licenses. They are separate programs and are not relicensed by Infinity OS. |

Rust dependencies listed in `rust-os/Cargo.lock` are separate crates under
their own licenses (mostly MIT OR Apache-2.0); see each crate for details.

## Trademark disclaimer

Infinity OS is an **independent open-source project**. It is **not affiliated
with, sponsored by, or endorsed by Canonical Ltd. or Ubuntu**. "Ubuntu" and
"Canonical" are trademarks of Canonical Ltd. and are used only to describe the
base packages that Infinity OS builds on. All other trademarks are the property
of their respective owners.

## License of this repository

Unless a file says otherwise, the original source code and scripts of
Infinity OS are licensed under the GNU General Public License v3.0 or later
(GPL-3.0-or-later). The full license text is in [`LICENSE`](LICENSE).
Third-party components and vendored code are covered by their own licenses, as
listed above and in their own files.
