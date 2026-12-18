#!/bin/sh
# Infinity OS live desktop session.
# Started by infinity-init as PID 1's child. Sets up the Wayland display stack,
# D-Bus, NetworkManager, seatd and labwc (wlroots compositor). The native Rust
# desktop shell (infinity-desktop) is started by labwc autostart.

export HOME=/home/live
export XDG_RUNTIME_DIR=/run/user/1000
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
# Wine / Windows apps
export WINEPREFIX=/home/live/.wine
# Do NOT set WAYLAND_DISPLAY here: labwc must create the real DRM/Wayland
# backend itself. It exports WAYLAND_DISPLAY to every app it starts.

mkdir -p "$XDG_RUNTIME_DIR" /tmp/.X11-unix
chmod 0700 "$XDG_RUNTIME_DIR"
chmod 1777 /tmp/.X11-unix 2>/dev/null || true

# Log to the console and also to ttyS0, so QEMU and CI see the desktop log.
log() {
  echo "infinity-session: $*"
  echo "infinity-session: $*" >> /dev/ttyS0 2>/dev/null || true
}

# labwc and apps started from it also get serial logs for CI.
export INFINITY_SESSION_LOG=1

# Keep XWayland enabled: labwc starts it when /usr/bin/Xwayland exists. Wine
# and other X11 applications run through it on this Wayland session.
if command -v Xwayland >/dev/null 2>&1; then
  log "XWayland available ($(command -v Xwayland))"
else
  log "warning: Xwayland is missing; X11/Wine apps will not start"
fi

# udev: libinput (labwc input) and DRM only list devices when the udev
# database is populated by systemd-udevd.
mkdir -p /run/udev
if [ -x /usr/lib/systemd/systemd-udevd ]; then
  /usr/lib/systemd/systemd-udevd --daemon 2>/tmp/udevd.err || log "udevd start failed"
  sleep 1
  if command -v udevadm >/dev/null 2>&1; then
    udevadm trigger --action=add 2>>/tmp/udevd.err || true
    udevadm settle --timeout=15 2>>/tmp/udevd.err || true
  else
    log "warning: udevadm is missing"
  fi
  if [ -s /tmp/udevd.err ]; then
    while IFS= read -r line; do log "udevd: $line"; done < /tmp/udevd.err
  fi
else
  log "warning: systemd-udevd is missing"
fi
log "input devices: $(ls /dev/input 2>/dev/null | tr '\n' ' ')"
log "input names: $(cat /sys/class/input/input*/name 2>/dev/null | tr '\n' ';')"
log "udev rules: $(ls /usr/lib/udev/rules.d 2>/dev/null | wc -l) files, data: $(ls /run/udev/data 2>/dev/null | wc -l) files"
if command -v udevadm >/dev/null 2>&1; then
  log "udev event2: $(udevadm info --query=property --name=/dev/input/event2 2>&1 | grep -E '^(ID_INPUT|DEVNAME|DEVPATH)' | tr '\n' ' ')"
fi
log "drm cards: $(ls /dev/dri 2>/dev/null | tr '\n' ' ')"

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
  for mod in cfg80211 mac80211; do modprobe "$mod" 2>/dev/null || true; done
fi
log "network devices: $(ls /sys/class/net 2>/dev/null | tr '\n' ' ')"
log "wireless: $(ls /sys/class/net/*/wireless 2>/dev/null | tr '\n' ' ')"
log "wireless phys: $(ls /sys/class/ieee80211 2>/dev/null | tr '\n' ' ')"
if [ ! -d /sys/class/ieee80211 ]; then
  log "no wireless phy yet; recent wifi dmesg: $(dmesg 2>/dev/null | grep -iE 'firmware|iwl|rtl|rtw|ath|mt76|wifi|wlan' | tail -n 4 | tr '\n' '|')"
fi

# D-Bus system bus: needed by NetworkManager, Infinity Task Manager and other apps.
mkdir -p /run/dbus
if [ ! -S /run/dbus/system_bus_socket ]; then
  dbus-daemon --system --fork 2>/dev/null || log "system bus start failed"
fi

# Unblock Wi-Fi radios (some laptops boot with the radio soft-blocked) and
# load the wireless stack before NetworkManager probes devices.
if command -v rfkill >/dev/null 2>&1; then
  rfkill unblock all 2>/dev/null || true
  log "rfkill: $(rfkill list 2>/dev/null | tr '\n' ';')"
fi
if command -v modprobe >/dev/null 2>&1; then
  for mod in cfg80211 mac80211; do modprobe "$mod" 2>/dev/null || true; done
fi

# NetworkManager provides Wi-Fi / Ethernet connections to the desktop panel
# (nmcli), Brave, APT and every other app.
mkdir -p /run/NetworkManager /var/lib/NetworkManager /run/wpa_supplicant /etc/NetworkManager/system-connections
: > /tmp/NetworkManager.log
if command -v NetworkManager >/dev/null 2>&1; then
  NetworkManager --no-daemon >/tmp/NetworkManager.log 2>&1 &
  i=0
  while [ "$i" -lt 50 ]; do
    nmcli -t general status >/dev/null 2>&1 && break
    i=$((i + 1))
    sleep 0.4
  done
  nmcli radio wifi on 2>/dev/null || true
  sleep 2
  timeout 12 nmcli device wifi rescan >/dev/null 2>&1 || true
  log "NetworkManager started: $(nmcli -t -f STATE general 2>/dev/null | head -n1) radio=$(nmcli radio wifi 2>/dev/null) devices=$(nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device status 2>/dev/null | tr '\n' ';')"

# PolicyKit and PackageKit: GNOME Software uses them to install and remove
# .deb packages from APT without systemd. Both run on the system bus.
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
# Flatpak (Flathub) and snap backends for Software; harmless when missing.
if command -v flatpak >/dev/null 2>&1; then
  flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo >/tmp/flathub.log 2>&1 &
  log "flatpak available ($(flatpak --version 2>/dev/null | head -n1))"
fi
if command -v snap >/dev/null 2>&1; then
  log "snap client available ($(snap version 2>/dev/null | head -n1)); snapd needs systemd"
fi
  log "wifi drivers: $(lsmod 2>/dev/null | grep -E 'cfg80211|mac80211|iwl|rtw|rtl|ath|mt76|brcm|mwifiex|rsi|wilc' | cut -d' ' -f1 | tr '\n' ' ')"
  [ -d /sys/class/ieee80211 ] || log "warning: NetworkManager has no Wi-Fi phy; run infinity-wifi-report for details"
else
  log "warning: NetworkManager is missing"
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

# seatd gives the compositor access to input and DRM devices.
if command -v seatd >/dev/null 2>&1; then
  seatd -g video >/run/seatd.log 2>&1 &
  export LIBSEAT_BACKEND=seatd
  export SEATD_SOCK=/run/seatd.sock
else
  export LIBSEAT_BACKEND=noop
fi

# Keyboard data for xkbcommon (labwc fails without /usr/share/X11/xkb).
if [ ! -d /usr/share/X11/xkb ]; then
  log "warning: /usr/share/X11/xkb is missing"
fi

# Renderer: the pixman software renderer works on every GPU, including
# machines where EGL cannot create a context. Only use the GL renderer when
# the kernel command line asks for it with infinity.gl=1.
CMDLINE="$(cat /proc/cmdline 2>/dev/null || true)"
if echo " ${CMDLINE} " | grep -qE ' infinity\.gl=1 '; then
  export WLR_RENDERER_ALLOW_SOFTWARE=1
  log "using GL rendering (infinity.gl=1)"
else
  export WLR_RENDERER=pixman
  export LIBGL_ALWAYS_SOFTWARE=1
  export WLR_RENDERER_ALLOW_SOFTWARE=1
  log "using software rendering (pixman)"
fi

if ! id live >/dev/null 2>&1; then
  log "user live is missing, staying as root"
fi

# Launch one compositor command and restart it if it exits. The status is
# logged so the serial console (and CI) can see whether the desktop is up.
run_compositor() {
  local name="$1"
  shift
  local pid rc
  while :; do
    log "starting ${name} desktop"
    # Capture the compositor output and exit status; on exit send its log to
    # the console and the serial port (CI).
    logfile="/tmp/infinity-${name}.log"
    : > "$logfile"
    "$@" >> "$logfile" 2>&1 &
    pid=$!
    sleep 5
    if kill -0 "$pid" 2>/dev/null; then
      log "${name} desktop is running (pid ${pid})"
    fi
    wait "$pid"
    rc=$?
    while IFS= read -r line; do log "${name}: $line"; done < "$logfile"
    log "${name} exited with status ${rc}; restarting in 1 s"
    sleep 1
  done
}

if command -v labwc >/dev/null 2>&1; then
  run_compositor labwc labwc
fi


log "labwc not found, falling back to cage + infinity-desktop"
if command -v cage >/dev/null 2>&1; then
  run_compositor cage cage -s -- infinity-desktop
fi

log "no compositor available; leaving a shell on the console"
exec /bin/sh
