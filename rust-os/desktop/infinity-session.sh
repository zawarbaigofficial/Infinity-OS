#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Infinity OS desktop session.
# Started by infinity-init as PID 1's child. Sets up the Wayland display stack,
# services (udev, D-Bus, NetworkManager, audio, Bluetooth, seatd) and labwc
# (wlroots compositor). The native Rust desktop shell (infinity-desktop) is
# started by labwc autostart.
#
# The compositor runs as the desktop user (live on the live image, or the user
# created by the installer). Privileged services start first as root.
#
# Boot time: the services run in the background. Only udev and the D-Bus system
# bus are ready before the compositor starts; NetworkManager, the Wi-Fi rescan,
# audio and the other daemons start in parallel with the desktop.

export XDG_CURRENT_DESKTOP=infinity
export XDG_SESSION_DESKTOP=infinity
export XDG_SESSION_TYPE=wayland
export MOZ_ENABLE_WAYLAND=1
export GDK_BACKEND=wayland
export QT_QPA_PLATFORM=wayland
export TERM=xterm-256color
export SHELL=/bin/bash
export BROWSER=brave-browser
export PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
export XDG_DATA_DIRS=/usr/local/share:/usr/share
export XDG_CONFIG_DIRS=/etc/xdg
export INFINITY_SESSION_LOG=1
# No AT-SPI accessibility bus and no bwrap sandbox on this session: GTK and
# WebKitGTK (Infinity Notepad, Infinity Task Manager) apps start without
# waiting for services that are not running.
export NO_AT_BRIDGE=1
export GTK_A11Y=none
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
export WEBKIT_DISABLE_DMABUF_RENDERER=1
export WEBKIT_DISABLE_COMPOSITING_MODE=1
# Do NOT set WAYLAND_DISPLAY here: labwc must create the real DRM/Wayland
# backend itself. It exports WAYLAND_DISPLAY to every app it starts.

log() {
  echo "infinity-session: $*"
  echo "infinity-session: $*" >> /dev/ttyS0 2>/dev/null || true
}

# No init system applies these: block symlink, hardlink and file planting
# attacks in /tmp and hide kernel addresses from normal users.
for kv in fs/protected_symlinks=1 fs/protected_hardlinks=1 \
          fs/protected_fifos=2 fs/protected_regular=2 fs/suid_dumpable=0 \
          kernel/kptr_restrict=1; do
  echo "${kv#*=}" > "/proc/sys/${kv%=*}" 2>/dev/null || true
done

# Apply the configured hostname (installer choice, default Infinitylinux on
# the live image) instead of overwriting it on every boot.
HOSTNAME_VAL="$(head -n1 /etc/hostname 2>/dev/null | tr -d ' \n\r')"
case "$HOSTNAME_VAL" in
  ''|*[!A-Za-z0-9-]*|-*|*-) HOSTNAME_VAL=Infinitylinux ;;
esac
printf '%s\n' "$HOSTNAME_VAL" > /proc/sys/kernel/hostname 2>/dev/null || true

# Copy the desktop shell log to the serial port for CI and debugging. This
# runs as root before the compositor drops to the desktop user. Remove any
# pre-planted symlink first: following one with touch/chmod as root would
# let a local user redirect the log (and its 0666 mode) onto another file.
rm -f /tmp/infinity-desktop.log 2>/dev/null || true
( umask 000; : >> /tmp/infinity-desktop.log 2>/dev/null; tail -n +1 -F /tmp/infinity-desktop.log 2>/dev/null | while IFS= read -r line; do echo "$line" >> /dev/ttyS0 2>/dev/null || true; done ) &

# Desktop user: installer choice, then 'live' (live image), then the first
# regular user account (uid 1000..59999), then root as a last resort.
DESKTOP_USER=""
if [ -r /etc/infinity/desktop-user ]; then
  DESKTOP_USER="$(head -n1 /etc/infinity/desktop-user | tr -d ' \n')"
fi
if [ -z "$DESKTOP_USER" ] || ! id "$DESKTOP_USER" >/dev/null 2>&1; then
  DESKTOP_USER=""
  if id live >/dev/null 2>&1; then
    DESKTOP_USER=live
  else
    DESKTOP_USER="$(awk -F: '$3 >= 1000 && $3 < 60000 && $7 !~ /nologin|false/ {print $1; exit}' /etc/passwd 2>/dev/null)"
  fi
fi
DESKTOP_HOME="$(awk -F: -v u="$DESKTOP_USER" '$1 == u {print $6; exit}' /etc/passwd 2>/dev/null)"
DESKTOP_SHELL="$(awk -F: -v u="$DESKTOP_USER" '$1 == u {print $7; exit}' /etc/passwd 2>/dev/null)"
DESKTOP_UID="$(id -u "$DESKTOP_USER" 2>/dev/null || echo 0)"
DESKTOP_GID="$(id -g "$DESKTOP_USER" 2>/dev/null || echo 0)"
# Fail closed: never run the desktop (browser included) as root or as a
# system account because a config file named one or user setup failed.
case "$DESKTOP_HOME" in /home/*) ;; *) DESKTOP_UID=0 ;; esac
case "$DESKTOP_SHELL" in */nologin|*/false|'') DESKTOP_UID=0 ;; esac
if [ -z "$DESKTOP_USER" ] || [ "$DESKTOP_UID" -lt 1000 ] || [ "$DESKTOP_UID" -ge 60000 ]; then
  log "error: no valid desktop user (user='${DESKTOP_USER}' uid=${DESKTOP_UID}); refusing to run the desktop as root"
  echo "Infinity OS could not find a valid desktop user account." > /dev/tty0 2>/dev/null || true
  echo "Dropping to a rescue shell on this console." > /dev/tty0 2>/dev/null || true
  exec /bin/sh </dev/tty0 >/dev/tty0 2>&1
fi

# Root daemons must not read config from the desktop user's home (for
# example a planted ~/.curlrc would apply to root time-sync). The desktop
# user environment is applied only to compositor children below.
export HOME=/root
export USER=root
export LOGNAME=root
export XDG_RUNTIME_DIR="/run/user/${DESKTOP_UID}"
# Wine / Windows apps
export WINEPREFIX="$DESKTOP_HOME/.wine"

mkdir -p "$XDG_RUNTIME_DIR" /tmp/.X11-unix
chmod 0700 "$XDG_RUNTIME_DIR"
chmod 1777 /tmp/.X11-unix 2>/dev/null || true
if [ "$DESKTOP_UID" != 0 ]; then
  chown "$DESKTOP_UID:$DESKTOP_GID" "$XDG_RUNTIME_DIR" 2>/dev/null || true
fi
log "desktop user ${DESKTOP_USER} (uid ${DESKTOP_UID}), home ${DESKTOP_HOME}"

# labwc configuration: fill the screen-size placeholders in the rc.xml
# template so the taskbar and popup windows are pinned to this screen, and
# the bottom taskbar strip is reserved by <margin>.
prepare_labwc_config() {
  template=/usr/share/infinity/labwc/rc.xml
  if [ ! -r "$template" ]; then
    log "warning: labwc rc.xml template ${template} is missing"
    return 0
  fi
  SCREEN_W=1366
  SCREEN_H=768
  for status in /sys/class/drm/card*-*/status; do
    [ -r "$status" ] || continue
    [ "$(cat "$status" 2>/dev/null)" = "connected" ] || continue
    modes="${status%/status}/modes"
    [ -r "$modes" ] || continue
    mode="$(head -n1 "$modes" 2>/dev/null | tr -d ' \r')"
    case "$mode" in
      *x*)
        w="${mode%x*}"
        h="${mode#*x}"
        case "${w}${h}" in ''|*[!0-9]*) continue ;; esac
        if [ "$w" -ge 640 ] && [ "$w" -le 7680 ] && [ "$h" -ge 480 ] && [ "$h" -le 4320 ]; then
          SCREEN_W="$w"
          SCREEN_H="$h"
          break
        fi
        ;;
    esac
  done
  TASKBAR_H=56
  Y_TASKBAR=$((SCREEN_H - TASKBAR_H))
  START_W=536
  START_H=486
  X_START=$(( (SCREEN_W - START_W) / 2 ))
  Y_START=$(( Y_TASKBAR - 12 - START_H ))
  QUICK_W=344
  QUICK_H=570
  X_QUICK=$(( SCREEN_W - QUICK_W - 14 ))
  Y_QUICK=$(( Y_TASKBAR - 12 - QUICK_H ))
  NETWORK_W=356
  NETWORK_H=438
  X_NETWORK=$(( SCREEN_W - NETWORK_W - 14 ))
  Y_NETWORK=$(( Y_TASKBAR - 12 - NETWORK_H ))
  Y_WINDOWMENU=$(( Y_TASKBAR - 12 - 236 ))
  Y_WINDOWPICK=$(( Y_TASKBAR - 12 - 340 ))
  X_TOAST=$(( SCREEN_W - 360 - 14 ))
  Y_TOAST=$(( Y_TASKBAR - 10 - 54 ))
    X_DRIVES=$(( (SCREEN_W - 440) / 2 ))
  Y_DRIVES=$(( Y_TASKBAR - 12 - 460 ))
  POLKIT_W=480
  POLKIT_H=540
  X_POLKIT=$(( (SCREEN_W - POLKIT_W) / 2 ))
  Y_POLKIT=$(( (SCREEN_H - TASKBAR_H - POLKIT_H) / 2 ))
  # Keep popups on screen on small displays.
  [ "$Y_START" -lt 0 ] && Y_START=0
  [ "$Y_QUICK" -lt 0 ] && Y_QUICK=0
  [ "$Y_NETWORK" -lt 0 ] && Y_NETWORK=0
  [ "$Y_DRIVES" -lt 0 ] && Y_DRIVES=0
  [ "$Y_WINDOWMENU" -lt 0 ] && Y_WINDOWMENU=0
  [ "$Y_WINDOWPICK" -lt 0 ] && Y_WINDOWPICK=0
  [ "$Y_POLKIT" -lt 0 ] && Y_POLKIT=0
  [ "$X_POLKIT" -lt 0 ] && X_POLKIT=0
  [ "$X_QUICK" -lt 0 ] && X_QUICK=0
  [ "$X_NETWORK" -lt 0 ] && X_NETWORK=0
  [ "$X_TOAST" -lt 0 ] && X_TOAST=0
  labwc_dir="${DESKTOP_HOME}/.config/labwc"
  # Root writes this file into the user's home: refuse symlinked paths so a
  # planted link cannot redirect the write onto a system file.
  if [ -L "${DESKTOP_HOME}/.config" ] || [ -L "$labwc_dir" ]; then
    log "warning: labwc config path is a symlink; not writing rc.xml"
    return 0
  fi
  mkdir -p "$labwc_dir"
  rm -f "${labwc_dir}/rc.xml.tmp"
  sed -e "s/@SCREEN_W@/${SCREEN_W}/g" -e "s/@SCREEN_H@/${SCREEN_H}/g" \
    -e "s/@TASKBAR_H@/${TASKBAR_H}/g" -e "s/@Y_TASKBAR@/${Y_TASKBAR}/g" \
    -e "s/@X_START@/${X_START}/g" -e "s/@Y_START@/${Y_START}/g" \
    -e "s/@START_W@/${START_W}/g" -e "s/@START_H@/${START_H}/g" \
    -e "s/@X_QUICK@/${X_QUICK}/g" -e "s/@Y_QUICK@/${Y_QUICK}/g" \
    -e "s/@QUICK_W@/${QUICK_W}/g" -e "s/@QUICK_H@/${QUICK_H}/g" \
    -e "s/@X_NETWORK@/${X_NETWORK}/g" -e "s/@Y_NETWORK@/${Y_NETWORK}/g" \
    -e "s/@NETWORK_W@/${NETWORK_W}/g" -e "s/@NETWORK_H@/${NETWORK_H}/g" \
    -e "s/@Y_WINDOWMENU@/${Y_WINDOWMENU}/g" \
    -e "s/@Y_WINDOWPICK@/${Y_WINDOWPICK}/g" \
    -e "s/@X_TOAST@/${X_TOAST}/g" -e "s/@Y_TOAST@/${Y_TOAST}/g" \
    -e "s/@X_DRIVES@/${X_DRIVES}/g" -e "s/@Y_DRIVES@/${Y_DRIVES}/g" \
    -e "s/@X_POLKIT@/${X_POLKIT}/g" -e "s/@Y_POLKIT@/${Y_POLKIT}/g" \
    -e "s/@POLKIT_W@/${POLKIT_W}/g" -e "s/@POLKIT_H@/${POLKIT_H}/g" \
    "$template" > "${labwc_dir}/rc.xml.tmp" && mv "${labwc_dir}/rc.xml.tmp" "${labwc_dir}/rc.xml"
  # Reapply saved pointer settings: rc.xml is regenerated every boot, so
  # natural-scroll / tap-to-click from settings.conf must be folded back in
  # or they silently revert to template defaults after reboot.
  SETTINGS_CONF="${DESKTOP_HOME}/.config/infinity-desktop/settings.conf"
  NATURAL=no; TAP=yes
  [ "$(sed -n 's/^natural_scroll=//p' "$SETTINGS_CONF" 2>/dev/null | head -n1)" = "true" ] && NATURAL=yes
  [ "$(sed -n 's/^tap_click=//p' "$SETTINGS_CONF" 2>/dev/null | head -n1)" = "false" ] && TAP=no
  sed -i -e "s|<naturalScroll>[a-z]*</naturalScroll>|<naturalScroll>${NATURAL}</naturalScroll>|g" \
         -e "s|<tap>[a-z]*</tap>|<tap>${TAP}</tap>|g" "${labwc_dir}/rc.xml" 2>/dev/null || true
  if [ "$DESKTOP_UID" != 0 ]; then
    chown -R "$DESKTOP_UID:$DESKTOP_GID" "${DESKTOP_HOME}/.config" 2>/dev/null || true
  fi
  log "labwc config prepared for ${SCREEN_W}x${SCREEN_H} (taskbar ${TASKBAR_H}px)"
}
prepare_labwc_config

# Run a command as the desktop user. setpriv keeps the exported environment;
# when it is missing or the user is root, run directly.
RUN_AS_USER=0
if [ "$DESKTOP_UID" != 0 ] && command -v setpriv >/dev/null 2>&1; then
  RUN_AS_USER=1
  log "running the desktop as ${DESKTOP_USER} (setpriv)"
elif [ "$DESKTOP_UID" != 0 ]; then
  log "error: setpriv is missing; refusing to run the desktop as root"
  echo "Infinity OS cannot drop privileges to the desktop user (setpriv missing)." > /dev/tty0 2>/dev/null || true
  exec /bin/sh </dev/tty0 >/dev/tty0 2>&1
fi

start_compositor_cmd() {
  if [ "$RUN_AS_USER" = 1 ]; then
    HOME="$DESKTOP_HOME" USER="$DESKTOP_USER" LOGNAME="$DESKTOP_USER" \
      setpriv --reuid="$DESKTOP_UID" --regid="$DESKTOP_GID" --init-groups "$@"
  else
    "$@"
  fi
}

# Keep XWayland enabled: labwc starts it when /usr/bin/Xwayland exists. Wine
# and other X11 applications run through it on this Wayland session.
if command -v Xwayland >/dev/null 2>&1; then
  log "XWayland available ($(command -v Xwayland))"
else
  log "warning: Xwayland is missing; X11/Wine apps will not start"
fi

# D-Bus system bus: needed by NetworkManager, Bluetooth, PackageKit, polkit and
# every system service. Start it first.
mkdir -p /run/dbus
if [ ! -S /run/dbus/system_bus_socket ]; then
  dbus-daemon --system --fork 2>/dev/null || log "system bus start failed"
fi
# Session bus for the desktop user (avis, portals, audio clients, GTK apps).
export DBUS_SESSION_BUS_ADDRESS="unix:path=${XDG_RUNTIME_DIR}/bus"
if command -v dbus-daemon >/dev/null 2>&1 && [ ! -S "${XDG_RUNTIME_DIR}/bus" ]; then
  start_compositor_cmd dbus-daemon --session --fork --address="$DBUS_SESSION_BUS_ADDRESS" >/tmp/session-dbus.log 2>&1 || true
fi
if [ -S "${XDG_RUNTIME_DIR}/bus" ]; then
  log "session bus ready (${DBUS_SESSION_BUS_ADDRESS})"
else
  log "warning: session bus socket missing: $(cat /tmp/session-dbus.log 2>/dev/null | tr '\n' ' ')"
fi

# Keep libadwaita apps (GNOME Software) in the same dark/light mode as the
# Infinity shell. Infinity Settings writes color-scheme when the mode is
# applied; this restores it at login from the saved theme_mode.
if [ -S "${XDG_RUNTIME_DIR}/bus" ] && command -v gsettings >/dev/null 2>&1; then
  THEME_MODE="$(sed -n 's/^theme_mode=//p' "${DESKTOP_HOME}/.config/infinity-desktop/settings.conf" 2>/dev/null | head -n1)"
  if [ "$THEME_MODE" = "light" ]; then
    COLOR_SCHEME="default"
  else
    COLOR_SCHEME="prefer-dark"
  fi
  if start_compositor_cmd gsettings set org.gnome.desktop.interface color-scheme "$COLOR_SCHEME" >/tmp/gsettings.log 2>&1; then
    log "GTK color scheme synced (${COLOR_SCHEME})"
  else
    log "warning: could not set the GTK color scheme (${COLOR_SCHEME}): $(cat /tmp/gsettings.log 2>/dev/null)"
  fi
  GTK_THEME_NAME="$(sed -n 's/^gtk_theme=//p' "${DESKTOP_HOME}/.config/infinity-desktop/settings.conf" 2>/dev/null | head -n1)"
  case "$GTK_THEME_NAME" in
    ''|*[!A-Za-z0-9._-]*) ;;
    *) export GTK_THEME="$GTK_THEME_NAME"
       start_compositor_cmd gsettings set org.gnome.desktop.interface gtk-theme "$GTK_THEME_NAME" >/dev/null 2>&1 || log "warning: could not set GTK theme (${GTK_THEME_NAME})" ;;
  esac
else
  log "warning: gsettings or session bus missing; GTK dark/light sync unavailable"
fi

# Notification daemon: serves org.freedesktop.Notifications on the session
# bus and forwards requests to infinity-panel (toast + quick settings
# history). Runs as the desktop user; internal panel notifications still work
# if it cannot start.
if [ -S "${XDG_RUNTIME_DIR}/bus" ] && command -v infinity-notify >/dev/null 2>&1; then
  start_compositor_cmd infinity-notify >/tmp/infinity-notify.log 2>&1 < /dev/null &
  log "notification daemon started (infinity-notify)"
else
  log "warning: notification daemon not started (session bus or binary missing)"
fi

# Power & idle daemon: battery via UPower/sysfs, lid policy and Wayland idle
# timers (ext-idle-notify-v1). Runs as the desktop user; it attaches to the
# labwc Wayland socket as soon as the compositor creates it.
if [ -S "${XDG_RUNTIME_DIR}/bus" ] && command -v infinity-powerd >/dev/null 2>&1; then
  start_compositor_cmd infinity-powerd >/tmp/infinity-powerd.log 2>&1 < /dev/null &
  log "power daemon started (infinity-powerd)"
else
  log "warning: power daemon not started (session bus or binary missing)"
fi

# udev: libinput (labwc input) and DRM only list devices when the udev
# database is populated by systemd-udevd. Trigger the coldplug now and let
# `udevadm settle` finish in the background so the desktop boots faster.
mkdir -p /run/udev
if [ -x /usr/lib/systemd/systemd-udevd ] || command -v udevd >/dev/null 2>&1; then
  if ! pgrep -x systemd-udevd >/dev/null 2>&1 && ! pgrep -x udevd >/dev/null 2>&1; then
    if [ -x /usr/lib/systemd/systemd-udevd ]; then
      /usr/lib/systemd/systemd-udevd --daemon 2>/tmp/udevd.err || log "udevd start failed"
    else
      udevd --daemon 2>/tmp/udevd.err || log "udevd start failed"
    fi
  fi
  if command -v udevadm >/dev/null 2>&1; then
    udevadm trigger --action=add --type=subsystems 2>>/tmp/udevd.err || true
    udevadm trigger --action=add --type=devices 2>>/tmp/udevd.err || true
    ( udevadm settle --timeout=8 2>>/tmp/udevd.err || true; log "udev: settled" ) &
  else
    log "warning: udevadm is missing"
  fi
  if [ -s /tmp/udevd.err ]; then
    while IFS= read -r line; do log "udevd: $line"; done < /tmp/udevd.err
  fi
else
  log "warning: systemd-udevd is missing"
fi

# Load the driver for every PCI network controller and USB interface by its
# modalias. systemd-udevd usually does this, but some live setups miss a Wi-Fi
# module (firmware is already in /lib/firmware). Loading by modalias is safe
# when no match exists (modprobe returns silently).
if command -v modprobe >/dev/null 2>&1; then
  for alias_file in /sys/bus/pci/devices/*/modalias; do
    [ -r "$alias_file" ] || continue
    dev="${alias_file%/modalias}"
    case "$(cat "$dev/class" 2>/dev/null || true)" in
      0x02*)
        alias="$(cat "$alias_file" 2>/dev/null || true)"
        [ -n "$alias" ] && modprobe -q -b "$alias" 2>/dev/null || true
        ;;
    esac
  done
  for alias_file in /sys/bus/usb/devices/*/modalias; do
    [ -r "$alias_file" ] || continue
    alias="$(cat "$alias_file" 2>/dev/null || true)"
    [ -n "$alias" ] && modprobe -q -b "$alias" 2>/dev/null || true
  done
fi

# Unblock Wi-Fi radios (some laptops boot with the radio soft-blocked) and
# load the wireless stack before NetworkManager probes devices.
if command -v rfkill >/dev/null 2>&1; then
  rfkill unblock all 2>/dev/null || true
fi
if command -v modprobe >/dev/null 2>&1; then
  for mod in cfg80211 mac80211; do modprobe "$mod" 2>/dev/null || true; done
fi

log "input devices: $(ls /dev/input 2>/dev/null | tr '\n' ' ')"
log "input names: $(cat /sys/class/input/input*/name 2>/dev/null | tr '\n' ';')"
log "udev rules: $(ls /usr/lib/udev/rules.d 2>/dev/null | wc -l) files, data: $(ls /run/udev/data 2>/dev/null | wc -l) files"
log "drm cards: $(ls /dev/dri 2>/dev/null | tr '\n' ' ')"
log "network devices: $(ls /sys/class/net 2>/dev/null | tr '\n' ' ')"
log "wireless: $(ls /sys/class/net/*/wireless 2>/dev/null | tr '\n' ' ')"
log "wireless phys: $(ls /sys/class/ieee80211 2>/dev/null | tr '\n' ' ')"
if [ ! -d /sys/class/ieee80211 ]; then
  log "no wireless phy yet; recent wifi dmesg: $(dmesg 2>/dev/null | grep -iE 'firmware|iwl|rtl|rtw|ath|mt76|wifi|wlan' | tail -n 4 | tr '\n' '|')"
fi

# NetworkManager provides Wi-Fi / Ethernet connections to the desktop panel
# (nmcli), Brave, APT and every other app. It starts in the background: the
# wait for its D-Bus name, the radio switch and the first Wi-Fi rescan must
# not delay the desktop.
mkdir -p /run/NetworkManager /var/lib/NetworkManager /run/wpa_supplicant /etc/NetworkManager/system-connections
: > /tmp/NetworkManager.log
if command -v NetworkManager >/dev/null 2>&1; then
  # Supervised: restart with backoff if NM dies, re-unblocking Wi-Fi each
  # time, so a crash does not leave the system offline until reboot.
  ( nm_delay=1
    while :; do
      rfkill unblock all 2>/dev/null || true
      NetworkManager --no-daemon >>/tmp/NetworkManager.log 2>&1
      log "NetworkManager exited; restarting in ${nm_delay}s"
      sleep "$nm_delay"
      nm_delay=$((nm_delay * 2)); [ "$nm_delay" -gt 30 ] && nm_delay=30
    done ) &
  (
    i=0
    while [ "$i" -lt 50 ]; do
      nmcli -t general status >/dev/null 2>&1 && break
      i=$((i + 1))
      sleep 0.3
    done
    rfkill unblock all 2>/dev/null || true
    nmcli radio wifi on 2>/dev/null || true
    sleep 1
    timeout 10 nmcli device wifi rescan >/dev/null 2>&1 || true
    log "NetworkManager started: $(nmcli -t -f STATE general 2>/dev/null | head -n1) radio=$(nmcli radio wifi 2>/dev/null) devices=$(nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device status 2>/dev/null | tr '\n' ';')"
    log "wifi drivers: $(lsmod 2>/dev/null | grep -E 'cfg80211|mac80211|iwl|rtw|rtl|ath|mt76|brcm|mwifiex|rsi|wilc' | cut -d' ' -f1 | tr '\n' ' ')"
    [ -d /sys/class/ieee80211 ] || log "warning: NetworkManager has no Wi-Fi phy; run infinity-wifi-report for details"
  ) &
else
  log "warning: NetworkManager is missing"
fi

# PolicyKit and PackageKit: GNOME Software uses them to install and remove
# .deb and Flatpak packages without systemd. Both run on the system bus.
for pk in /usr/lib/polkit-1/polkitd /usr/libexec/polkitd; do
  if [ -x "$pk" ]; then
    "$pk" --no-debug >/tmp/polkitd.log 2>&1 &
    log "polkitd started ($pk)"
    break
  fi
done
# Polkit authentication agent: shows the Infinity authentication dialog when
# polkitd asks the desktop user to authenticate (GNOME Software, udisks2,
# administrative actions). Runs as the desktop user; it serves its agent
# object on the system bus and starts the egui dialog only when needed.
if [ -S /run/dbus/system_bus_socket ] && [ -S "${XDG_RUNTIME_DIR}/bus" ] && command -v infinity-polkit-agent >/dev/null 2>&1; then
  start_compositor_cmd infinity-polkit-agent >/tmp/infinity-polkit-agent.log 2>&1 < /dev/null &
  log "polkit authentication agent started (infinity-polkit-agent)"
else
  log "warning: polkit authentication agent not started (system bus, session bus or binary missing)"
fi
for pk in /usr/libexec/packagekitd /usr/lib/packagekit/packagekitd /usr/lib/packagekit-daemon; do
  if [ -x "$pk" ]; then
    "$pk" >/tmp/packagekitd.log 2>&1 &
    log "packagekitd started ($pk)"
    break
  fi
done
# udisksd: mounts and unmounts internal disks and USB sticks for the "This
# PC" disk list (there is no systemd to activate it on demand).
UDISKSD=""
for pk in /usr/libexec/udisks2/udisksd /usr/lib/udisks2/udisksd; do
  if [ -x "$pk" ]; then UDISKSD="$pk"; break; fi
done
if [ -n "$UDISKSD" ]; then
  ( while :; do
      "$UDISKSD" >>/tmp/udisksd.log 2>&1
      log "udisksd exited; restarting in 2s"
      sleep 2
    done ) &
  log "udisksd started ($UDISKSD, supervised)"
else
  log "warning: udisksd missing; This PC mount/unmount will not work"
fi

# Software backends: Ubuntu APT (PackageKit) and Flatpak/Flathub only.
# Snap is not part of Infinity OS.
if command -v flatpak >/dev/null 2>&1; then
  (
    flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo >/tmp/flathub.log 2>&1 || true
    log "flatpak available ($(flatpak --version 2>/dev/null | head -n1))"
  ) &
fi

# Audio: PipeWire with WirePlumber and the PulseAudio compatibility daemon, as
# the desktop user on the session bus.
if command -v pipewire >/dev/null 2>&1; then
  start_compositor_cmd pipewire >>/tmp/pipewire.log 2>&1 < /dev/null &
  log "audio: pipewire started"
fi
if command -v wireplumber >/dev/null 2>&1; then
  start_compositor_cmd wireplumber >>/tmp/wireplumber.log 2>&1 < /dev/null &
  log "audio: wireplumber started"
fi
if command -v pipewire-pulse >/dev/null 2>&1; then
  start_compositor_cmd pipewire-pulse >>/tmp/pipewire-pulse.log 2>&1 < /dev/null &
  log "audio: pipewire-pulse started"
fi

# Bluetooth (bluez) on the system bus.
if [ -x /usr/lib/bluetooth/bluetoothd ] || command -v bluetoothd >/dev/null 2>&1; then
  mkdir -p /var/lib/bluetooth /run/bluetooth
  if [ -x /usr/lib/bluetooth/bluetoothd ]; then
    /usr/lib/bluetooth/bluetoothd -n >/tmp/bluetoothd.log 2>&1 &
  else
    bluetoothd -n >/tmp/bluetoothd.log 2>&1 &
  fi
  log "bluetoothd started"
fi

# Keep the clock real: wait until NetworkManager reports a connection, then
# sync from an internet time server. Runs in the background and keeps
# checking for up to 20 minutes (for example while the user joins Wi-Fi).
if [ -x /usr/lib/infinity/time-sync ]; then
  (
    i=0
    while [ "$i" -lt 240 ]; do
      i=$((i + 1))
      state="$(nmcli -t -f STATE general 2>/dev/null | head -n1)"
      if [ "$state" = "connected" ]; then
        /usr/lib/infinity/time-sync >/tmp/time-sync.log 2>&1 && break
      fi
      sleep 5
    done
  ) &
fi

# seatd gives the compositor access to input and DRM devices for a non-root
# user. The socket is group-owned by 'video'; the desktop user is in video.
SEAT_OK=0
if command -v seatd >/dev/null 2>&1; then
  rm -f /run/seatd.sock
  seatd -g video >/run/seatd.log 2>&1 &
  i=0
  while [ "$i" -lt 30 ]; do
    [ -S /run/seatd.sock ] && break
    i=$((i + 1))
    sleep 0.1
  done
  if [ -S /run/seatd.sock ]; then
    SEAT_OK=1
    export LIBSEAT_BACKEND=seatd
    export SEATD_SOCK=/run/seatd.sock
    chmod 0660 /run/seatd.sock 2>/dev/null || true
    log "seatd ready ($(cat /run/seatd.log 2>/dev/null | tr '\n' ' '))"
  else
    log "warning: seatd socket missing: $(cat /run/seatd.log 2>/dev/null | tr '\n' ' ')"
  fi
fi
if [ "$SEAT_OK" != 1 ]; then
  export LIBSEAT_BACKEND=noop
fi

# Wait until the DRM device and the input devices exist before the compositor
# starts. Starting labwc before the GPU/input nodes are ready made it exit
# right after boot (one to three black-screen restarts on real laptops).
i=0
while [ "$i" -lt 40 ]; do
  if ls /dev/dri/card[0-9]* >/dev/null 2>&1 && ls /dev/input/event* >/dev/null 2>&1; then
    break
  fi
  i=$((i + 1))
  sleep 0.25
done
if ls /dev/dri/card[0-9]* >/dev/null 2>&1; then
  log "display ready: $(ls /dev/dri 2>/dev/null | tr '\n' ' ')"
else
  log "warning: no DRM card node found; trying the compositor anyway"
fi

# Keyboard data for xkbcommon (labwc fails without /usr/share/X11/xkb).
if [ ! -d /usr/share/X11/xkb ]; then
  log "warning: /usr/share/X11/xkb is missing"
fi

# Renderer: auto-detect. When /dev/dri/renderD* exists, labwc and egui/eframe
# use hardware EGL/DRM with the kernel driver and Mesa (Intel i915/xe, AMD
# amdgpu/radeon, virtio, VMware, ...); no vendor-specific overrides. If EGL
# cannot start, WLR_RENDERER_ALLOW_SOFTWARE lets wlroots fall back to pixman.
# infinity.softgpu=1 forces the pixman software renderer and disables Xwayland
# GLAMOR; infinity.gl=1 forces the hardware path on the kernel command line.
CMDLINE="$(cat /proc/cmdline 2>/dev/null || true)"
export WLR_RENDERER_ALLOW_SOFTWARE=1
use_software_renderer() {
  export WLR_RENDERER=pixman
  export XWAYLAND_NO_GLAMOR=1
  export LIBGL_ALWAYS_SOFTWARE=1
  export WLR_NO_HARDWARE_CURSORS=1
}
use_hardware_renderer() {
  unset WLR_RENDERER XWAYLAND_NO_GLAMOR LIBGL_ALWAYS_SOFTWARE WLR_NO_HARDWARE_CURSORS
}
if echo " ${CMDLINE} " | grep -qE ' infinity\.softgpu=1 '; then
  use_software_renderer
  log "using software rendering (infinity.softgpu=1)"
elif echo " ${CMDLINE} " | grep -qE ' infinity\.gl=1 '; then
  use_hardware_renderer
  log "using hardware rendering (infinity.gl=1)"
elif ls /dev/dri/renderD[0-9]* >/dev/null 2>&1; then
  use_hardware_renderer
  log "using hardware rendering (EGL/DRM: $(ls /dev/dri/renderD[0-9]* 2>/dev/null | tr '\n' ' '))"
else
  use_software_renderer
  log "using software rendering (no /dev/dri/renderD* node)"
fi

# Find the Wayland socket labwc created. Only the watchdog child gets
# WAYLAND_DISPLAY in its environment; this session script never exports it.
wayland_socket_name() {
  for sock in "${XDG_RUNTIME_DIR}"/wayland-*; do
    [ -S "$sock" ] || continue
    echo "${sock##*/}"
    return 0
  done
  return 1
}

# Taskbar watchdog: keep exactly one infinity-panel running. If it crashes,
# hangs or exits, log the exit status to /tmp/infinity-desktop.log and start
# it again as the desktop user, with exponential backoff so a crash loop
# (for example a panic triggered by an open app window) cannot spin at
# 1 restart/second forever. It stops when labwc is gone, so a compositor
# restart or shutdown never leaves a stray taskbar or popup behind.
# True when the taskbar window itself runs (argv has no --popup option).
# Popup windows are also named infinity-panel, so pgrep alone is not enough.
# A zombie has an empty /proc/<pid>/cmdline, so the argv[0] check below is
# what keeps a dead panel from looking alive.
taskbar_pid() {
  for pid in $(pgrep -x -U "$DESKTOP_UID" infinity-panel 2>/dev/null); do
    argv0="$(tr '\0' '\n' < "/proc/${pid}/cmdline" 2>/dev/null | sed -n '1p')"
    first_arg="$(tr '\0' '\n' < "/proc/${pid}/cmdline" 2>/dev/null | sed -n '2p')"
    case "${argv0##*/}" in
      infinity-panel) ;;
      *) continue ;;
    esac
    [ -n "$first_arg" ] && continue
    state="$(awk '{print $3}' "/proc/${pid}/stat" 2>/dev/null)"
    [ "$state" = "Z" ] && continue
    echo "$pid"
    return 0
  done
  return 1
}

taskbar_running() {
  taskbar_pid >/dev/null 2>&1
}

# Signal a pid only after re-checking it really is the taskbar process.
kill_taskbar_pid() {
  pid="$1"
  sig="$2"
  argv0="$(tr '\0' '\n' < "/proc/${pid}/cmdline" 2>/dev/null | sed -n '1p')"
  first_arg="$(tr '\0' '\n' < "/proc/${pid}/cmdline" 2>/dev/null | sed -n '2p')"
  case "${argv0##*/}" in
    infinity-panel) ;;
    *) return 1 ;;
  esac
  [ -n "$first_arg" ] && return 1
  kill "-${sig}" "$pid" 2>/dev/null
}

panel_watchdog() {
  wl_sock="${1:-}"
  delay=1
  crashes=0
  heartbeat="${XDG_RUNTIME_DIR}/infinity-panel.heartbeat"
  while pgrep -x -U "$DESKTOP_UID" labwc >/dev/null 2>&1; do
    if taskbar_running; then
      sleep 1
      continue
    fi
    # Safe fallback: when the socket was not ready yet, find it here and
    # start the taskbar once. taskbar_running above prevents a second copy.
    if [ -z "$wl_sock" ]; then
      wl_sock="$(wayland_socket_name)" || {
        wl_sock=""
        sleep 0.5
        continue
      }
    fi
    log "panel watchdog: starting infinity-panel (${wl_sock})"
    echo "infinity-panel: panel watchdog starting (${wl_sock})" >> /tmp/infinity-desktop.log 2>/dev/null || true
    rm -f "$heartbeat" 2>/dev/null || true
    started="$(date +%s)"
    start_compositor_cmd env "WAYLAND_DISPLAY=${wl_sock}" infinity-panel \
      >>/tmp/infinity-desktop.log 2>&1 < /dev/null &
    panel_pid=$!
    # Wait for exit, but also health-check: the taskbar touches the
    # heartbeat file every second. If it goes stale for 15 s after a 20 s
    # startup grace, the panel is hung: terminate it (cmdline-checked)
    # so the loop below restarts a fresh one.
    while kill -0 "$panel_pid" 2>/dev/null; do
      if ! pgrep -x -U "$DESKTOP_UID" labwc >/dev/null 2>&1; then
        kill_taskbar_pid "$panel_pid" TERM || true
        break
      fi
      now="$(date +%s)"
      if [ $((now - started)) -gt 20 ] && [ -f "$heartbeat" ]; then
        hb_mtime="$(stat -c %Y "$heartbeat" 2>/dev/null || echo 0)"
        case "$hb_mtime" in ''|*[!0-9]*) hb_mtime=0 ;; esac
        if [ "$hb_mtime" -gt 0 ] && [ $((now - hb_mtime)) -gt 15 ]; then
          log "panel watchdog: infinity-panel heartbeat stale for $((now - hb_mtime))s; restarting hung taskbar"
          echo "infinity-panel: panel watchdog: heartbeat stale; restarting hung taskbar" >> /tmp/infinity-desktop.log 2>/dev/null || true
          kill_taskbar_pid "$panel_pid" TERM || true
          sleep 2
          kill_taskbar_pid "$panel_pid" KILL || true
          break
        fi
      fi
      sleep 1
    done
    wait "$panel_pid" 2>/dev/null
    panel_rc=$?
    # Popup pid files are NOT deleted here: still-open popups keep their
    # pid files (popup_pid() verifies /proc cmdline), so Super/toggles
    # cannot orphan or duplicate them after a taskbar restart.
    elapsed=$(( $(date +%s) - started ))
    if [ "$elapsed" -ge 60 ]; then
      delay=1
      crashes=0
    else
      crashes=$((crashes + 1))
    fi
    log "panel watchdog: infinity-panel exited with status ${panel_rc} after ${elapsed}s (crash ${crashes}); restarting in ${delay} s"
    echo "infinity-panel: panel watchdog: infinity-panel exited with status ${panel_rc} after ${elapsed}s; restarting in ${delay} s" >> /tmp/infinity-desktop.log 2>/dev/null || true
    wl_sock=""
    sleep "$delay"
    # Exponential backoff, capped: 1, 2, 4, 8, 16, 30, 30, ...
    delay=$((delay * 2))
    [ "$delay" -gt 30 ] && delay=30
  done
  log "panel watchdog: labwc is gone, stopping"
}

# Live boot detection mirrors infinity-lock's is_live_boot: root is the
# initramfs overlay and the clean squashfs lower layer is mounted at
# /mnt/live-ro. An installed system has neither.
is_live_boot() {
  [ -e /mnt/live-ro/usr/bin/infinity-session ] || return 1
  awk '$2 == "/" && $3 == "overlay" { found = 1 } END { exit !found }' /proc/mounts 2>/dev/null
}

# Login gate: infinity-lock --login shows the welcome gate on the live image
# (Enter or "Enter Desktop" enters the desktop without a password) and
# requires PAM authentication on an installed system. Returns 0 to continue
# to the desktop and non-zero to keep it off.
run_login_gate() {
  wl_sock="$1"
  if ! command -v infinity-lock >/dev/null 2>&1; then
    if is_live_boot; then
      log "warning: infinity-lock is missing; live session continues without the welcome gate"
      return 0
    fi
    log "error: infinity-lock is missing; refusing to start the desktop on an installed system without a login gate"
    return 1
  fi
  log "login gate: waiting for the user (${wl_sock})"
  start_compositor_cmd env "WAYLAND_DISPLAY=${wl_sock}" infinity-lock --login
  gate_rc=$?
  if [ "$gate_rc" = 0 ]; then
    log "login gate: unlocked"
    return 0
  fi
  if is_live_boot; then
    # Fail safe only for the unmistakable live session (RAM overlay root and
    # the squashfs lower layer): a PAM/compositor failure must not trap the
    # live user, so continuing to the desktop is always allowed there.
    log "warning: login gate failed (status ${gate_rc}) on the live image; continuing to the desktop"
    return 0
  fi
  log "error: login gate failed (status ${gate_rc}); authentication is required on an installed system"
  return 1
}

# Stop every Infinity desktop process (background, taskbar, popup windows).
stop_desktop() {
  pkill -x infinity-panel 2>/dev/null || true
  pkill -x infinity-desktop 2>/dev/null || true
  pkill -x infinity-lock 2>/dev/null || true
  rm -f "${XDG_RUNTIME_DIR}"/infinity-panel-*.pid 2>/dev/null || true
}

# Launch the compositor in its own session (setsid keeps it away from the
# console terminal signals), log its full output, and restart it if it exits.
# Two quick exits in a row return 1 so the caller can fall back to cage.
run_compositor() {
  name="$1"
  shift
  fails=0
  while :; do
    log "starting ${name} desktop"
    logfile="/tmp/infinity-${name}.log"
    : > "$logfile"
    started="$(date +%s)"
    if command -v setsid >/dev/null 2>&1; then
      start_compositor_cmd setsid -w "$@" >> "$logfile" 2>&1 < /dev/null &
    else
      start_compositor_cmd "$@" >> "$logfile" 2>&1 < /dev/null &
    fi
    pid=$!
    sleep 3
    if kill -0 "$pid" 2>/dev/null; then
      log "${name} desktop is running (pid ${pid})"
    fi
    watchdog_pid=""
    if [ "$name" = "labwc" ]; then
      wl_sock=""
      i=0
      while [ "$i" -lt 40 ]; do
        wl_sock="$(wayland_socket_name)" && break
        wl_sock=""
        i=$((i + 1))
        sleep 0.1
      done
      gate_rc=0
      if [ -n "$wl_sock" ]; then
        run_login_gate "$wl_sock" || gate_rc=$?
      elif is_live_boot; then
        log "warning: Wayland socket not found yet; live session continues without the welcome gate"
      else
        log "error: Wayland socket not found; not starting the desktop on an installed system without a login gate"
        gate_rc=1
      fi
      if [ "$gate_rc" = 0 ]; then
        # Always start the watchdog: with an empty socket name it waits for
        # the socket and then starts the taskbar exactly once.
        panel_watchdog "$wl_sock" &
        watchdog_pid=$!
      else
        # Fail closed on an installed system: hide the autostarted desktop
        # and keep the taskbar off until a login can happen.
        pkill -x infinity-desktop 2>/dev/null || true
        echo "Infinity OS could not show the login screen. Login is required on an installed system." > /dev/tty0 2>/dev/null || true
      fi
    fi
    wait "$pid"
    rc=$?
    if [ -n "$watchdog_pid" ]; then
      kill "$watchdog_pid" 2>/dev/null || true
    fi
    elapsed=$(( $(date +%s) - started ))
    while IFS= read -r line; do log "${name}: $line"; done < "$logfile"
    # The cage login gate wrapper leaves this marker when the gate cannot run
    # or fails on an installed system. Do not restart the compositor without
    # a desktop: leave the console shell instead.
    if [ -f "${XDG_RUNTIME_DIR}/infinity-login-failed" ]; then
      rm -f "${XDG_RUNTIME_DIR}/infinity-login-failed" 2>/dev/null || true
      log "login gate failed on an installed system; not starting the desktop"
      return 1
    fi
    if [ "$elapsed" -lt 15 ]; then
      fails=$((fails + 1))
    else
      fails=0
    fi
    if [ "$fails" -ge 2 ]; then
      log "${name} exited with status ${rc} after ${elapsed}s (quick exit ${fails}/2)"
      return 1
    fi
    log "${name} exited with status ${rc} after ${elapsed}s; restarting in 2 s"
    # Do not leave an old desktop shell, taskbar or popup behind for the
    # next compositor.
    stop_desktop
    sleep 2
  done
}

if command -v labwc >/dev/null 2>&1; then
  log "labwc: $(labwc -v 2>/dev/null | head -n1)"
  run_compositor labwc labwc || true
fi

log "labwc unavailable or unstable, falling back to cage + infinity-desktop"
stop_desktop
if command -v cage >/dev/null 2>&1; then
  if command -v infinity-session-gate >/dev/null 2>&1; then
    # Same login gate as labwc: infinity-session-gate runs infinity-lock
    # --login inside cage and starts infinity-desktop only after unlock
    # (live) or a successful PAM login (installed system).
    run_compositor cage cage -s -- infinity-session-gate infinity-desktop || true
  else
    log "error: infinity-session-gate is missing; not starting the cage fallback without a login gate"
  fi
fi

log "no compositor available; leaving a shell on the console"
exec /bin/sh
