#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Infinity OS screenshot helper (Wayland / wlroots screencopy via grim).
umask 077
USER_HOME="${HOME:-/home/$(id -un 2>/dev/null || echo live)}"
DIR="$USER_HOME/Pictures"
mkdir -p "$DIR" 2>/dev/null || true
STAMP="$(date +%Y-%m-%d_%H-%M-%S 2>/dev/null || echo now)"
FILE="$DIR/Screenshot_${STAMP}.png"
ERR="$(mktemp "${XDG_RUNTIME_DIR:-/tmp}/infinity-screenshot.XXXXXX" 2>/dev/null || echo /dev/null)"
if command -v grim >/dev/null 2>&1; then
  if grim "$FILE" 2>"$ERR"; then
    chown "$(id -u):$(id -g)" "$FILE" 2>/dev/null || true
    chmod 600 "$FILE" 2>/dev/null || true
    [ "$ERR" != /dev/null ] && rm -f "$ERR"
    echo "infinity-screenshot: saved $FILE"
    exit 0
  fi
fi
echo "infinity-screenshot: failed: $(cat "$ERR" 2>/dev/null || echo 'grim is not available')" >&2
[ "$ERR" != /dev/null ] && rm -f "$ERR"
exit 1
