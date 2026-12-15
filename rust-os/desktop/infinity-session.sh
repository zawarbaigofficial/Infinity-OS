#!/bin/sh
# Infinity OS live desktop session.
# Started by infinity-init as PID 1's child. Sets up the display stack and
# starts labwc (wlroots compositor) with waybar + CrateFiles, with cage as a
# fallback. The compositor is restarted if it exits.

export HOME=/home/live
export XDG_RUNTIME_DIR=/run/user/1000
export XDG_CURRENT_DESKTOP=infinity
export XDG_SESSION_DESKTOP=infinity
export XDG_SESSION_TYPE=wayland
export MOZ_ENABLE_WAYLAND=1
export GDK_BACKEND=wayland
export QT_QPA_PLATFORM=wayland
export PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
export XDG_DATA_DIRS=/usr/local/share:/usr/share
export XDG_CONFIG_DIRS=/etc/xdg

mkdir -p "$XDG_RUNTIME_DIR"
chmod 0700 "$XDG_RUNTIME_DIR"

# Log to the console and also to ttyS0, so QEMU and CI see the desktop log.
log() {
  echo "infinity-session: $*"
  echo "infinity-session: $*" >> /dev/ttyS0 2>/dev/null || true
}

# labwc and apps started from it also get serial logs for CI.
export INFINITY_SESSION_LOG=1

# The ISO has no Xwayland binary. labwc exits with status 1 when it cannot
# create the Xwayland server, so turn Xwayland off.
export WLR_XWAYLAND=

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

# D-Bus system bus: needed by Mission Center and other GTK applications.
mkdir -p /run/dbus
if [ ! -S /run/dbus/system_bus_socket ]; then
  dbus-daemon --system --fork 2>/dev/null || log "system bus start failed"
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

# Software rendering failsafe for machines without a usable GPU driver.
# Use pixman only when asked (infinity.softgpu=1 or nomodeset) or when no DRM
# render node exists; otherwise let wlroots try EGL and fall back itself.
CMDLINE="$(cat /proc/cmdline 2>/dev/null || true)"
SOFT_RENDER=0
echo " ${CMDLINE} " | grep -qE ' (infinity\.softgpu=1|nomodeset) ' && SOFT_RENDER=1
[ "${INFINITY_SOFTWARE_RENDER:-0}" = "1" ] && SOFT_RENDER=1
if [ "${SOFT_RENDER}" = "1" ] || ! ls /dev/dri/renderD* >/dev/null 2>&1; then
  export WLR_RENDERER=pixman
  export LIBGL_ALWAYS_SOFTWARE=1
  log "using software rendering (pixman)"
fi
export WLR_RENDERER_ALLOW_SOFTWARE=1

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


log "labwc not found, falling back to cage + CrateFiles"
if command -v cage >/dev/null 2>&1; then
  run_compositor cage cage -s -- cratefiles /home/live
fi

log "no compositor available; leaving a shell on the console"
exec /bin/sh
