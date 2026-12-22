#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Infinity OS Wi-Fi diagnostics.
# Usage: infinity-wifi-report [output-file]
# Default output: <home>/wifi-report.txt
# Collects the hardware, driver, firmware, rfkill, NetworkManager and kernel
# log facts needed to diagnose a Wi-Fi failure. Run it on the live system.

umask 077
USER_HOME="${HOME:-/home/$(id -un 2>/dev/null || echo live)}"
out="${1:-${USER_HOME}/wifi-report.txt}"
mkdir -p "$(dirname "$out")" 2>/dev/null || true
# The report contains MAC addresses, SSIDs and connection names: keep it
# private by default and never follow a pre-planted symlink.
[ -L "$out" ] && rm -f "$out"
: > "$out" 2>/dev/null && chmod 600 "$out" 2>/dev/null || true

{
  echo "=== Infinity OS Wi-Fi report ==="
  echo "Date: $(date 2>/dev/null)"
  echo "Kernel: $(uname -a 2>/dev/null)"
  echo "Command line: $(cat /proc/cmdline 2>/dev/null)"
  echo

  echo "=== lspci -nnk (network / wireless) ==="
  if command -v lspci >/dev/null 2>&1; then
    lspci -nnk 2>/dev/null
  else
    echo "lspci is not installed"
  fi
  echo

  echo "=== lsusb ==="
  if command -v lsusb >/dev/null 2>&1; then
    lsusb 2>/dev/null
  else
    echo "lsusb is not installed"
  fi
  echo

  echo "=== ip -d link ==="
  ip -d link 2>/dev/null || echo "ip is not installed"
  echo

  echo "=== network sysfs ==="
  ls -l /sys/class/net 2>/dev/null
  for d in /sys/class/net/*; do
    [ -e "$d" ] || continue
    echo "--- $d ---"
    [ -L "$d/device/driver" ] && echo "driver: $(basename "$(readlink -f "$d/device/driver")")"
    [ -r "$d/address" ] && echo "address: $(cat "$d/address" 2>/dev/null)"
    [ -r "$d/operstate" ] && echo "operstate: $(cat "$d/operstate" 2>/dev/null)"
  done
  echo "wireless phy: $(ls /sys/class/ieee80211 2>/dev/null || echo none)"
  echo

  echo "=== rfkill list ==="
  rfkill list 2>/dev/null || echo "rfkill not available or no radios"
  echo

  echo "=== iw dev ==="
  if command -v iw >/dev/null 2>&1; then
    iw dev 2>/dev/null || true
  else
    echo "iw is not installed"
  fi
  echo

  echo "=== NetworkManager ==="
  if command -v nmcli >/dev/null 2>&1; then
    echo "general: $(nmcli -t -f STATE general 2>&1 | head -n1)"
    echo "radio wifi: $(nmcli radio wifi 2>&1 | head -n1)"
    echo "--- device status ---"
    nmcli -f DEVICE,TYPE,STATE,CONNECTION device status 2>&1
    echo "--- device details ---"
    nmcli -f GENERAL.DEVICE,GENERAL.TYPE,GENERAL.STATE,GENERAL.CONNECTION,GENERAL.DRIVER,GENERAL.HWADDR device show 2>&1 | head -n 80
    echo "--- Wi-Fi networks ---"
    timeout 30 nmcli -f IN-USE,SSID,SIGNAL,SECURITY device wifi list --rescan yes 2>&1
    echo "--- connections ---"
    nmcli -f NAME,TYPE,DEVICE connection show 2>&1
    echo "--- active connections ---"
    nmcli connection show --active 2>&1
  else
    echo "nmcli is not installed"
  fi
  echo

  echo "=== Network processes ==="
  ps w 2>/dev/null | grep -E 'NetworkManager|wpa_supplicant|dbus-daemon|iwd|dhcpcd|dhclient' | grep -v grep || true
  echo

  echo "=== NetworkManager log ==="
  tail -n 80 /tmp/NetworkManager.log 2>/dev/null || echo "no /tmp/NetworkManager.log"
  echo

  echo "=== wireless modules ==="
  lsmod 2>/dev/null | grep -E 'cfg80211|mac80211|iwl|rtw|rtl|ath|mt76|brcm|mwifiex|rsi|wilc|wl12|libertas|mt7921|mt7925' || echo "none loaded"
  echo

  echo "=== firmware files ==="
  ls /lib/firmware 2>/dev/null | head -n 80
  echo "firmware file count: $(find /lib/firmware -type f 2>/dev/null | wc -l)"
  echo

  echo "=== dmesg (wifi / firmware / driver) ==="
  dmesg 2>/dev/null | grep -iE 'wifi|wlan|wireless|firmware|iwl|rtl|rtw|ath|mt76|mt79|brcm|mwifiex|rsi|wilc|cfg80211|mac80211' | tail -n 120 || echo "dmesg not readable"
  echo

  echo "=== NetworkManager config ==="
  sed -n '1,160p' /etc/NetworkManager/NetworkManager.conf 2>/dev/null || true
  echo "--- conf.d ---"
  for f in /etc/NetworkManager/conf.d/*; do
    [ -r "$f" ] || continue
    echo "--- $f ---"
    sed -n '1,120p' "$f" 2>/dev/null || true
  done
} > "$out" 2>&1

echo "Wi-Fi report saved to $out"
