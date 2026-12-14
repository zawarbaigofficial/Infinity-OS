#!/bin/sh
# Infinity OS live desktop session.
# Started by infinity-init as PID 1's child. Sets up the display stack and
# hands the seat to labwc (wlroots compositor), with cage as a fallback.

export HOME=/home/live
export XDG_RUNTIME_DIR=/run/user/1000
export XDG_CURRENT_DESKTOP=infinity
export XDG_SESSION_TYPE=wayland
export MOZ_ENABLE_WAYLAND=1
export GDK_BACKEND=wayland
export QT_QPA_PLATFORM=wayland
export PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin

mkdir -p "$XDG_RUNTIME_DIR"
chmod 0700 "$XDG_RUNTIME_DIR"

log() { echo "infinity-session: $*"; }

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

# Software rendering failsafe for machines without a usable GPU driver.
if [ "${INFINITY_SOFTWARE_RENDER:-0}" = "1" ]; then
  export WLR_RENDERER=pixman
  export LIBGL_ALWAYS_SOFTWARE=1
fi

if ! id live >/dev/null 2>&1; then
  log "user live is missing, staying as root"
fi

# Launch helper applications in the background once the compositor is up.
(
  sleep 4
  su -s /bin/sh live -c "cratefiles /home/live" 2>/dev/null || cratefiles /home/live &
) &

if command -v labwc >/dev/null 2>&1; then
  log "starting labwc desktop"
  exec labwc
fi

log "labwc not found, falling back to cage + CrateFiles"
if command -v cage >/dev/null 2>&1; then
  exec cage -s -- cratefiles /home/live
fi

log "no compositor available; leaving a shell on the console"
exec /bin/sh
