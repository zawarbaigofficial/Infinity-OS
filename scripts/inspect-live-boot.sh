#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Inspect Infinity OS live boot configuration.
# Run from a live USB, other live system, or chroot environment.
# Usage:
#   # From a live environment with the Infinity OS USB mounted:
#   sudo sh scripts/inspect-live-boot.sh /mnt/iso
#
#   # From a chroot with the root filesystem mounted:
#   sudo sh scripts/inspect-live-boot.sh /mnt/system

set -e

TARGET="${1:-/}"
echo "=== Infinity OS Boot Inspector ==="
echo "Target: $TARGET"
echo ""

# 1. Check Limine configuration
echo "--- 1. Limine Configuration ---"
if [ -f "$TARGET/boot/limine/limine.conf" ]; then
  echo "Found: $TARGET/boot/limine/limine.conf (new format - GOOD)"
  cat "$TARGET/boot/limine/limine.conf"
  echo ""
elif [ -f "$TARGET/boot/limine/limine.cfg" ]; then
  echo "Found: $TARGET/boot/limine/limine.cfg (OLD format - causes 20s warning)"
  echo "Fix: Rename to limine.conf and convert to new format"
  cat "$TARGET/boot/limine/limine.cfg"
  echo ""
elif [ -f "$TARGET/EFI/BOOT/limine.conf" ]; then
  echo "Found: $TARGET/EFI/BOOT/limine.conf (new format - GOOD)"
  cat "$TARGET/EFI/BOOT/limine.conf"
  echo ""
else
  echo "WARNING: No Limine config found"
  find "$TARGET" -name "limine.*" -type f 2>/dev/null | head -20
  echo ""
fi

# 2. Check kernel and initramfs
echo "--- 2. Kernel and Initramfs ---"
if [ -f "$TARGET/boot/vmlinuz" ]; then
  echo "Kernel: $TARGET/boot/vmlinuz"
  ls -lh "$TARGET/boot/vmlinuz"
  if command -v file >/dev/null 2>&1; then
    file "$TARGET/boot/vmlinuz" 2>/dev/null || true
  fi
  echo ""
else
  echo "WARNING: Kernel not found at $TARGET/boot/vmlinuz"
  find "$TARGET/boot" -name "vmlinuz*" 2>/dev/null | head -5
  echo ""
fi

if [ -f "$TARGET/boot/initramfs.img" ]; then
  echo "Initramfs: $TARGET/boot/initramfs.img"
  ls -lh "$TARGET/boot/initramfs.img"
  echo "Initramfs contents (first 30 lines):"
  zcat "$TARGET/boot/initramfs.img" 2>/dev/null | cpio -t 2>/dev/null | head -30 || \
    echo "  (cannot list - need cpio tool)"
  echo ""
else
  echo "WARNING: Initramfs not found at $TARGET/boot/initramfs.img"
  find "$TARGET/boot" -name "*initramfs*" -o -name "*initrd*" 2>/dev/null | head -5
  echo ""
fi

# 3. Check root filesystem and init
echo "--- 3. Root Filesystem and Init ---"
# Check if this is an ISO or a chroot
if [ -f "$TARGET/LiveOS/squashfs.img" ]; then
  echo "This is an ISO image"
  echo "LiveOS/squashfs.img found"
  ls -lh "$TARGET/LiveOS/squashfs.img"
  
  # Try to inspect squashfs if tools available
  if command -v unsquashfs >/dev/null 2>&1; then
    echo ""
    echo "Squashfs contents (first 30 lines):"
    unsquashfs -l "$TARGET/LiveOS/squashfs.img" 2>/dev/null | head -30 || \
      echo "  (cannot list squashfs)"
  fi
  echo ""
fi

# Direct rootfs checks (for chroot or extracted images)
if [ -e "$TARGET/sbin/init" ] || [ -e "$TARGET/usr/sbin/init" ] || [ -e "$TARGET/bin/init" ]; then
  echo "Init found:"
  ls -l "$TARGET/sbin/init" 2>/dev/null || \
    ls -l "$TARGET/usr/sbin/init" 2>/dev/null || \
    ls -l "$TARGET/bin/init" 2>/dev/null
  if [ -f "$TARGET/sbin/init" ]; then
    file "$TARGET/sbin/init" 2>/dev/null || true
  fi
  echo ""
else
  echo "WARNING: No /sbin/init found in root filesystem"
  echo "  Kernel will panic with 'Attempted to kill init!'"
  echo "  Expected: $TARGET/sbin/init should exist"
  echo ""
  if [ -d "$TARGET" ]; then
    echo "Contents of $TARGET:"
    ls "$TARGET" 2>/dev/null | tr '\n' ' '
    echo ""
    if [ -d "$TARGET/sbin" ]; then
      echo "Contents of $TARGET/sbin:"
      ls "$TARGET/sbin" 2>/dev/null | head -20
    fi
    if [ -d "$TARGET/usr/bin" ]; then
      echo "Contents of $TARGET/usr/bin (looking for infinity-init):"
      ls "$TARGET/usr/bin" 2>/dev/null | grep -i init || echo "  (none found)"
    fi
    echo ""
  fi
fi

# 4. Check kernel command line (if available)
echo "--- 4. Kernel Command Line Parameters ---"
if [ -f "$TARGET/proc/cmdline" ]; then
  echo "Current cmdline:"
  cat "$TARGET/proc/cmdline"
  echo ""
elif [ -n "$CMDLINE" ]; then
  echo "Current cmdline (env):"
  echo "$CMDLINE"
  echo ""
else
  echo "No /proc/cmdline available (not a live chroot)"
  echo "Check Limine config for cmdline parameters"
  echo ""
fi

echo "=== Inspection Complete ==="
echo ""
echo "Common fixes:"
echo "1. Limine warning: Rename limine.cfg -> limine.conf, use new format"
echo "2. Kernel panic 'init': Ensure /sbin/init exists and is executable"
echo "3. 'no such device': Check LiveOS/squashfs.img exists on boot media"
echo "4. Black screen: Try 'nomodeset' in kernel cmdline or second boot entry"
