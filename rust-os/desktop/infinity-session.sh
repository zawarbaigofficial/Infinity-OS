#!/bin/sh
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
# Do NOT set WAYLAND_DISPLAY here: labwc must create the real DRM/Wayland
# backend itself. It exports WAYLAND_DISPLAY to every app it starts.

log() {
  echo "infinity-session: $*"
  echo "infinity-session: $*" >> /dev/ttyS0 2>/dev/null || true
}

# The terminal prompt shows user@Infinitylinux.
echo Infinitylinux > /proc/sys/kernel/hostname 2>/dev/null || true

# Copy the desktop shell log to the serial port for CI and debugging. This
# runs as root before the compositor drops to the desktop user.
( touch /tmp/infinity-desktop.log 2>/dev/null; chmod 0666 /tmp/infinity-desktop.log 2>/dev/null; tail -n +1 -F /tmp/infinity-desktop.log 2>/dev/null | while IFS= read -r line; do echo "$line" >> /dev/ttyS0 2>/dev/null || true; done ) &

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
[ -n "$DESKTOP_USER" ] || DESKTOP_USER=root
DESKTOP_HOME="$(awk -F: -v u="$DESKTOP_USER" '$1 == u {print $6; exit}' /etc/passwd 2>/dev/null)"
[ -n "$DESKTOP_HOME" ] || DESKTOP_HOME=/home/live
DESKTOP_UID="$(id -u "$DESKTOP_USER" 2>/dev/null || echo 0)"
DESKTOP_GID="$(id -g "$DESKTOP_USER" 2>/dev/null || echo 0)"

export HOME="$DESKTOP_HOME"
export USER="$DESKTOP_USER"
export LOGNAME="$DESKTOP_USER"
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

# Run a command as the desktop user. setpriv keeps the exported environment;
# when it is missing or the user is root, run directly.
RUN_AS_USER=0
if [ "$DESKTOP_UID" != 0 ] && command -v setpriv >/dev/null 2>&1; then
  RUN_AS_USER=1
  log "running the desktop as ${DESKTOP_USER} (setpriv)"
elif [ "$DESKTOP_UID" != 0 ]; then
  log "warning: setpriv is missing; desktop stays as root"
fi

start_compositor_cmd() {
  if [ "$RUN_AS_USER" = 1 ]; then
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
  NetworkManager --no-daemon >/tmp/NetworkManager.log 2>&1 &
  (
    i=0
    while [ "$i" -lt 50 ]; do
      nmcli -t general status >/dev/null 2>&1 && break
      i=$((i + 1))
      sleep 0.3
    done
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
for pk in /usr/libexec/packagekitd /usr/lib/packagekit/packagekitd /usr/lib/packagekit-daemon; do
  if [ -x "$pk" ]; then
    "$pk" >/tmp/packagekitd.log 2>&1 &
    log "packagekitd started ($pk)"
    break
  fi
done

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

# Renderer: the pixman software renderer works on every GPU, including old
# Intel laptops where EGL cannot create a context. With pixman, Xwayland
# must not try GLAMOR/GBM either; doing so crashed Xwayland on such laptops.
# infinity.gl=1 asks for the GL renderer (on the kernel command line).
CMDLINE="$(cat /proc/cmdline 2>/dev/null || true)"
export WLR_RENDERER_ALLOW_SOFTWARE=1
export LIBGL_ALWAYS_SOFTWARE=1
export WLR_NO_HARDWARE_CURSORS=1
if echo " ${CMDLINE} " | grep -qE ' infinity\.gl=1 '; then
  unset WLR_RENDERER
  unset XWAYLAND_NO_GLAMOR
  log "using GL rendering (infinity.gl=1)"
else
  export WLR_RENDERER=pixman
  export XWAYLAND_NO_GLAMOR=1
  if echo " ${CMDLINE} " | grep -qE ' infinity\.softgpu=1 '; then
    log "using software rendering (safe GPU mode)"
  else
    log "using software rendering (pixman)"
  fi
fi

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
    wait "$pid"
    rc=$?
    elapsed=$(( $(date +%s) - started ))
    while IFS= read -r line; do log "${name}: $line"; done < "$logfile"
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
    # Do not leave an old desktop shell behind for the next compositor.
    pkill -x infinity-desktop 2>/dev/null || true
    sleep 2
  done
}

if command -v labwc >/dev/null 2>&1; then
  log "labwc: $(labwc -v 2>/dev/null | head -n1)"
  run_compositor labwc labwc || true
fi

log "labwc unavailable or unstable, falling back to cage + infinity-desktop"
pkill -x infinity-desktop 2>/dev/null || true
if command -v cage >/dev/null 2>&1; then
  run_compositor cage cage -s -- infinity-desktop || true
fi

log "no compositor available; leaving a shell on the console"
exec /bin/sh
