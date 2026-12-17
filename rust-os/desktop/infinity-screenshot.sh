#!/bin/sh
# Infinity OS screenshot helper (Wayland / wlroots screencopy via grim).
DIR=/home/live/Pictures
mkdir -p "$DIR" 2>/dev/null || true
STAMP="$(date +%Y-%m-%d_%H-%M-%S 2>/dev/null || echo now)"
FILE="$DIR/Screenshot_${STAMP}.png"
if command -v grim >/dev/null 2>&1; then
  if grim "$FILE" 2>/tmp/infinity-screenshot.err; then
    chown live:live "$FILE" 2>/dev/null || true
    echo "infinity-screenshot: saved $FILE"
    exit 0
  fi
fi
echo "infinity-screenshot: failed: $(cat /tmp/infinity-screenshot.err 2>/dev/null || echo 'grim is not available')" >&2
exit 1
