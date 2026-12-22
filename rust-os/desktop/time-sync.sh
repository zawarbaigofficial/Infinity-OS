#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Sync the live clock from HTTPS time servers (HTTP Date headers).
# Works when only HTTPS/DNS is available; no systemd or NTP daemon needed.
# Two independent sources must agree before the clock is set, so one
# compromised or misconfigured server cannot roll the system clock to an
# arbitrary date and break TLS/APT validation.
fetch_epoch() {
  hdr="$(curl -q --proto '=https' --proto-redir '=https' -fsSI --max-time 8 "$1" 2>/dev/null | sed -n 's/^[Dd]ate: //p' | head -n1 | tr -d '\r')"
  [ -n "$hdr" ] || return 1
  epoch="$(date -u -d "$hdr" +%s 2>/dev/null)" || return 1
  case "$epoch" in ''|*[!0-9]*) return 1 ;; esac
  printf '%s\n' "$epoch"
}
i=0
while [ "$i" -lt 6 ]; do
  i=$((i + 1))
  first=""
  for url in https://www.cloudflare.com https://www.google.com https://archive.ubuntu.com; do
    epoch="$(fetch_epoch "$url")" || continue
    # Plausible window only: not before 2025, not absurdly far ahead.
    [ "$epoch" -ge 1735689600 ] && [ "$epoch" -le 4102444800 ] || continue
    if [ -z "$first" ]; then
      first="$epoch"
      continue
    fi
    diff=$((epoch - first))
    [ "$diff" -lt 0 ] && diff=$((-diff))
    if [ "$diff" -le 600 ]; then
      if date -u -s "@$first" >/dev/null 2>&1; then
        hwclock --systohc >/dev/null 2>&1 || true
        echo "infinity time-sync: clock set from agreeing HTTPS sources"
        exit 0
      fi
    fi
  done
  sleep 4
done
echo "infinity time-sync: could not reach agreeing time servers" >&2
exit 1
