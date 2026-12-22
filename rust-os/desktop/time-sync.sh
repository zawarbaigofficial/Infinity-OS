#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Sync the live clock from an HTTPS time server (HTTP Date header).
# Works when only HTTPS/DNS is available; no systemd or NTP daemon needed.
i=0
while [ "$i" -lt 6 ]; do
  i=$((i + 1))
  for url in https://www.cloudflare.com https://www.google.com https://archive.ubuntu.com; do
    hdr="$(curl -fsSI --max-time 8 "$url" 2>/dev/null | sed -n 's/^[Dd]ate: //p' | head -n1 | tr -d '\r')"
    if [ -n "$hdr" ]; then
      if date -u -s "$hdr" >/dev/null 2>&1; then
        echo "infinity time-sync: clock set to $hdr (UTC)"
        exit 0
      fi
    fi
  done
  sleep 4
done
echo "infinity time-sync: could not reach a time server" >&2
exit 1
