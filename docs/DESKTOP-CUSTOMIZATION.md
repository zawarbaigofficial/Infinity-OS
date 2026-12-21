# Infinity OS desktop, themes and software

This page lists where the desktop pieces come from and how to change them.

## Software center (Infinity Store removed)

Infinity Store (`infinity-store`, `rust-os/crates/infinity-control/src/store.rs`,
its desktop entry, autostart, icon and menu entries) is removed completely.

The default software GUI is Ubuntu's **GNOME Software** (`gnome-software`,
desktop entry `org.gnome.Software.desktop`). The live rootfs installs:

- `gnome-software`, `packagekit`, `polkitd` for `.deb` packages from APT
  (PackageKit) with a PolicyKit rule that lets the `live` user install and
  remove packages without a password prompt.
- `flatpak` and `gnome-software-plugin-flatpak`, with the Flathub remote added
  at build time (`flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`).
- **Snap is removed.** `snapd`, `gnome-software-plugin-snap` and snap support
  are not installed. Only Ubuntu `.deb` packages (APT/PackageKit) and Flatpak
  apps (Flathub) are supported. Do not add snap packages back.

The live session starts `polkitd` and `packagekitd` on the system D-Bus.
`sudo apt update`, `sudo apt upgrade` and `sudo apt install` still work in
Infinity Terminal.

## Theme, icon and cursor sources

The image takes its GTK themes, shell themes (gnome-shell assets) and icon packs
from the Zorin OS GitHub organization:

- https://github.com/ZorinOS/zorin-desktop-themes — GTK 2/3/4 themes such as
  `ZorinBlue-Dark`, `ZorinBlue-Light`, `ZorinPurple-Dark`, `ZorinGrey-Dark`.
- https://github.com/ZorinOS/zorin-icon-themes — icon packs `Zorin`,
  `ZorinBlue-Dark`, `ZorinBlue-Light`, `ZorinPurple-Dark` and others.

`rust-os/scripts/fetch-upstream-apps.sh` clones both repositories into
`build/apps/zorin-desktop-themes` and `build/apps/zorin-icon-themes`.
`build-live-iso.sh` copies the `Zorin*` folders into `/usr/share/themes` and
`/usr/share/icons` in the live rootfs. Zorin's themes are GPL-2.0 and its icon
themes are CC-BY-SA-4.0; keep their licence files with the copies.

Defaults written into the rootfs:

- GTK theme: `ZorinBlue-Dark`
- Icon pack: `Zorin`
- Cursor: `Adwaita`, 24 px
- Window theme: `Infinity` (labwc, `rust-os/desktop/labwc/themes/Infinity/labwc/themerc`)
- Shell: Infinity Desktop (Rust, egui), dark navy with cyan accent and rounded
  corners. The taskbar has a centered Start button, search and pinned apps, plus
  a live window list from the `wlr-foreign-toplevel-management` Wayland protocol.

## Live theme synchronization

Infinity Settings → **Personalization** has the controls:

- Dark / Light mode
- GTK theme, icon pack and cursor theme (Zorin lists)
- Wallpaper pictures: `bloom` (default), `aurora`, `ocean`, `sunset`, `lilac`,
  `graphite` from `/usr/share/backgrounds/infinity/*.png` (preview thumbnails in
  Settings; the desktop repaints immediately), or any custom image file/PNG/JPG
  path. Put your own pictures in `~/Pictures` and type the full path, or copy
  them to `~/.local/share/backgrounds/infinity/<name>.png`.
- Accent colour (cyan, blue, purple, green, orange, pink)
- Taskbar layout: Centered (Windows 11) or Left aligned
- Collapsible sidebar: the `«` / `»` button switches compact (icons only) and
  expanded modes; the choice is saved in `settings.conf`.

**Apply theme system-wide** and every colour/accent selection write:

- `~/.config/gtk-3.0/settings.ini` and `~/.config/gtk-4.0/settings.ini`
  (GTK theme, icon theme, cursor theme/size, dark preference) so GTK apps pick
  up the change.
- `~/.config/labwc/environment` (cursor theme and size, keyboard layout).
- `~/.config/labwc/themerc-override` and
  `~/.local/share/themes/Infinity/labwc/themerc` (window titlebars, borders,
  menus, window switcher and snap overlay colours derived from the accent and
  dark/light mode).
- `gsettings` interface keys (`gtk-theme`, `icon-theme`, `cursor-theme`,
  `cursor-size`, `color-scheme`) when `gsettings` is present.
- `/home/live/.config/infinity-desktop/settings.conf` for the Infinity shell.
- Then it runs `labwc --reconfigure`; no manual reload is needed.

The Infinity Desktop shell reads `settings.conf` every second, so accent,
wallpaper, taskbar layout and display scale apply live. The shell itself keeps
its dark navy surfaces; Light mode changes GTK apps, icons and labwc window
decorations/menus.

## Window management and shortcuts

labwc (Wayland, XWayland enabled) handles windows. `rust-os/desktop/labwc/rc.xml`:

| Shortcut | Action |
| --- | --- |
| `Super` | Open Start menu (handled by the desktop shell) |
| `Super+Return` | Infinity Terminal |
| `Super+N` | Infinity Notepad |
| `Super+F` | Infinity Files |
| `Super+B` | Brave Browser |
| `Super+S` | Software (GNOME Software) |
| `Super+E` | Settings |
| `Super+M` / `Ctrl+Shift+Esc` | Infinity Task Manager |
| `Alt+Tab` / `Alt+Shift+Tab` | Window switcher / previous window |
| `Alt+Space` | Window menu (titlebar actions: maximize, minimize, close) |
| `Alt+F4` / `Super+Q` | Close window |
| `Super+H` | Minimize window |
| `Super+A` | Maximize / restore |
| `Super+Left/Right/Up/Down` | Snap window to edge |
| `Super+1..4` / `Super+Shift+1..4` | Switch workspace / move window to workspace |
| `Print`, `Alt+Print`, `Super+Shift+S` | Screenshot with `grim` |

The taskbar's left side lists real open windows. Click a window to focus it,
middle-click to close it, or right-click for Switch/Restore, Minimize,
Maximize and Close. Drag desktop icons to reorder them; the order is saved in
`~/.config/infinity-desktop/desktop_order.conf`.

## Infinity Notepad

- Source and releases: https://github.com/zawarbaigofficial/InfinityNotepad
- `fetch-upstream-apps.sh` downloads the latest `InfinityNotepad-linux-x64.tar.gz`
  release into `build/apps/infinity-notepad` and saves its version tag.
- The image installs the binary in `/opt/infinity-notepad`, a wrapper
  `/usr/bin/infinity-notepad`, the icon `infinity-notepad`, the desktop entry
  `/usr/share/applications/infinity-notepad.desktop`, and an auto-update helper
  `/usr/lib/infinity/infinity-notepad-update`.
- The updater checks the latest GitHub release at most once every 6 hours and
  replaces `/opt/infinity-notepad` when a newer tag exists.
- Default handler for text files: `~/.config/mimeapps.list` and
  `/etc/xdg/mimeapps.list` map `text/plain`, Markdown, source-code and config
  MIME types to `infinity-notepad.desktop`. `text/html` stays with Brave.

## Customization files

| File | Purpose |
| --- | --- |
| `/home/live/.config/infinity-desktop/settings.conf` | Wallpaper, accent, GTK/icon/cursor theme, theme mode, taskbar layout, sidebar mode, UI scale, timezone, keyboard, privacy |
| `/home/live/.config/infinity-desktop/desktop_order.conf` | Desktop icon order |
| `/home/live/.config/labwc/rc.xml` | Workspaces, shortcuts, window rules, libinput |
| `/home/live/.config/labwc/environment` | Keyboard layout, cursor theme and size |
| `/home/live/.config/labwc/themerc-override` | labwc colours written by Settings |
| `/home/live/.local/share/themes/Infinity/labwc/themerc` | User copy of the Infinity window theme |
| `/home/live/.config/gtk-3.0/settings.ini`, `gtk-4.0/settings.ini` | GTK theming |
| `/etc/infinity/privacy.conf` | Camera, microphone and location policy |
