#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Login gate wrapper for the cage fallback compositor.
# Runs `infinity-lock --login` inside the compositor session and starts the
# desktop command only after a successful unlock.
#   Live image (overlay root + /mnt/live-ro): fail safe, continue on a gate
#   error so the live user is not trapped.
#   Installed system: fail closed, never start a desktop without the gate.
# On an installed-system failure a marker file is written so
# infinity-session.sh stops the compositor and does not restart it.

write_tty() {
  echo "infinity-session-gate: $*"
  echo "infinity-session-gate: $*" >> /dev/ttyS0 2>/dev/null || true
}

# Same check as infinity-lock and infinity-session.sh: root is the initramfs
# overlay and the clean squashfs lower layer is mounted at /mnt/live-ro.
is_live_boot() {
  [ -e /mnt/live-ro/usr/bin/infinity-session ] || return 1
  awk '$2 == "/" && $3 == "overlay" { found = 1 } END { exit !found }' /proc/mounts 2>/dev/null
}

marker="${XDG_RUNTIME_DIR:-/tmp}/infinity-login-failed"
rm -f "$marker" 2>/dev/null || true

gate_failed() {
  : > "$marker" 2>/dev/null || true
  echo "Infinity OS could not show the login screen. Login is required on an installed system." > /dev/tty0 2>/dev/null || true
  exit 1
}

if ! command -v infinity-lock >/dev/null 2>&1; then
  if is_live_boot; then
    write_tty "warning: infinity-lock is missing; live session continues without the welcome gate"
    exec "$@"
  fi
  write_tty "error: infinity-lock is missing; refusing to start the desktop on an installed system without a login gate"
  gate_failed
fi

write_tty "waiting for the user"
infinity-lock --login
rc=$?
if [ "$rc" = 0 ]; then
  write_tty "unlocked"
  exec "$@"
fi
if is_live_boot; then
  write_tty "warning: login gate failed (status ${rc}) on the live image; continuing to the desktop"
  exec "$@"
fi
write_tty "error: login gate failed (status ${rc}); authentication is required on an installed system"
gate_failed
