#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Infinity OS live boot: stage 1 (initramfs).
#
# Searches partitions only (never whole disks such as /dev/sda or /dev/nvme0n1):
#   * Direct flash / CD-ROM:  <partition>/LiveOS/squashfs.img
#   * Ventoy / ISO file:      <partition>/.../infinity-os*.iso (or the ISO named
#                             by iso-scan/filename= / findiso= on the kernel
#                             command line), loop-mounted, then
#                             LiveOS/squashfs.img inside the ISO.
# Then it mounts the squashfs read-only, builds a writable overlay in RAM and
# switches to the real root. /sbin/init is infinity-init, which starts
# /usr/bin/infinity-session (Infinity DE) directly, so no systemd target or
# TTY login is needed.

PATH=/bin:/sbin:/usr/bin:/usr/sbin
export PATH

# /dev/console points at the last "console=" on the kernel command line. On a
# laptop that can be ttyS0, which has no screen. Write to every console that
# exists so messages always reach the built-in screen and the serial port.
say() {
  local wrote=0 c
  for c in /dev/tty0 /dev/ttyS0; do
    if [ -c "$c" ]; then
      echo "$*" > "$c" 2>/dev/null && wrote=1
    fi
  done
  if [ "$wrote" = 0 ]; then
    echo "$*" > /dev/console 2>/dev/null || true
  fi
}

msg() { say "infinity-boot: $*"; }

saved_printk=""
quiet_console() {
  if [ -r /proc/sys/kernel/printk ] && [ -w /proc/sys/kernel/printk ]; then
    saved_printk="$(cat /proc/sys/kernel/printk 2>/dev/null || true)"
    # Only emergencies on the console while probing filesystem types, so
    # wrong-type mount attempts do not flood the laptop screen.
    echo "1 4 1 7" > /proc/sys/kernel/printk 2>/dev/null || true
  fi
}

restore_console() {
  if [ -n "$saved_printk" ] && [ -w /proc/sys/kernel/printk ]; then
    echo "$saved_printk" > /proc/sys/kernel/printk 2>/dev/null || true
  fi
  saved_printk=""
}

# Never let PID 1 return or exit: the kernel panics with
# "Attempted to kill init!" when PID 1 exits, even with code 0.
rescue_shell() {
  msg "dropping to an interactive rescue shell (/bin/sh)"
  # The serial console gets a root shell only with infinity.debug=1 on the
  # kernel command line; the local screen keeps the rescue shell so a failed
  # live boot is still recoverable at the machine.
  debug_shell=0
  case " $(cat /proc/cmdline 2>/dev/null) " in
    *" infinity.debug=1 "*) debug_shell=1 ;;
  esac
  while :; do
    if [ -c /dev/tty0 ]; then
      sh -i </dev/tty0 >/dev/tty0 2>&1 || true
    fi
    if [ "$debug_shell" = 1 ] && [ -c /dev/ttyS0 ]; then
      sh -i </dev/ttyS0 >/dev/ttyS0 2>&1 || true
    fi
    sleep 1
  done
}

die() {
  restore_console
  msg "ERROR: $*"
  if [ -s /tmp/scan.log ]; then
    msg "scanned partitions and ISO files:"
    while IFS= read -r line; do
      msg "  $line"
    done < /tmp/scan.log
  fi
  msg "block devices: $(ls /dev/sd* /dev/sr* /dev/nvme* /dev/vd* /dev/mmcblk* 2>/dev/null | tr '\n' ' ')"
  msg "cmdline: $(cat /proc/cmdline 2>/dev/null)"
  rescue_shell
}

mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev 2>/dev/null || true
mkdir -p /dev/pts /dev/shm /run /tmp
chmod 1777 /tmp 2>/dev/null || true
mount -t devpts devpts /dev/pts 2>/dev/null || true
mount -t tmpfs tmpfs /dev/shm 2>/dev/null || true
mount -t tmpfs tmpfs /run 2>/dev/null || true

# Keep the init stream and the rescue shell on the real laptop screen.
if [ -c /dev/tty0 ]; then
  exec </dev/tty0 >/dev/tty0 2>&1
fi

# Load needed filesystem modules. isofs provides iso9660, exfat/vfat read the
# Ventoy data partition, loop allows mounting an ISO file, squashfs+overlay
# build the live root.
for module in squashfs overlay loop zstd isofs udf sr_mod cdrom \
  nls_base nls_cp437 nls_iso8859-1 nls_utf8 usb-storage uas sd_mod xhci-hcd \
  xhci-pci ahci nvme virtio_blk virtio_pci ext4 vfat fat exfat \
  serio i8042 atkbd psmouse usbhid hid_generic; do
  modprobe "$module" 2>/dev/null || true
done

# Ask the SCSI layer to look again for disks (slow USB bridges, optical drives).
rescan_disks() {
  local host
  for host in /sys/class/scsi_host/host*/scan; do
    [ -w "$host" ] && echo '- - -' > "$host" 2>/dev/null || true
  done
}

# ISO path from the kernel command line, e.g. iso-scan/filename=/infinity.iso
# or findiso=/infinity.iso. Ventoy usually passes neither; the scan below
# finds the ISO file on the Ventoy data partition by name.
CMDLINE_ISO=""
parse_cmdline() {
  local arg
  for arg in $(cat /proc/cmdline 2>/dev/null); do
    case "$arg" in
      iso-scan/filename=*|findiso=*)
        CMDLINE_ISO="${arg#*=}"
        ;;
    esac
  done
  while [ "${CMDLINE_ISO#/}" != "$CMDLINE_ISO" ]; do
    CMDLINE_ISO="${CMDLINE_ISO#/}"
  done
}

# Mount a partition read-only. Wrong filesystem types fail silently.
mount_partition_ro() {
  local dev="$1"
  mount -t iso9660 -o ro "$dev" /mnt/dev 2>/dev/null && return 0
  mount -t udf -o ro "$dev" /mnt/dev 2>/dev/null && return 0
  mount -o ro "$dev" /mnt/dev 2>/dev/null && return 0
  umount /mnt/dev 2>/dev/null || true
  return 1
}

# Loop-mount an ISO file read-only on /mnt/iso. The partition that holds the
# ISO stays mounted read-only, so the ISO file stays available for the whole
# live session (also after switch_root).
ISO_LOOPDEV=""
mount_iso_ro() {
  local iso_file="$1" ld
  ISO_LOOPDEV=""
  if mount -t iso9660 -o ro,loop "$iso_file" /mnt/iso 2>/dev/null; then
    return 0
  fi
  umount /mnt/iso 2>/dev/null || true
  ld="$(losetup -f 2>/dev/null || true)"
  [ -n "$ld" ] || return 1
  losetup -r "$ld" "$iso_file" 2>/dev/null || return 1
  if mount -t iso9660 -o ro "$ld" /mnt/iso 2>/dev/null ||
     mount -t udf -o ro "$ld" /mnt/iso 2>/dev/null; then
    ISO_LOOPDEV="$ld"
    return 0
  fi
  losetup -d "$ld" 2>/dev/null || true
  return 1
}

release_iso() {
  umount /mnt/iso 2>/dev/null || true
  if [ -n "$ISO_LOOPDEV" ]; then
    losetup -d "$ISO_LOOPDEV" 2>/dev/null || true
    ISO_LOOPDEV=""
  fi
}

# Mount one ISO file and look for LiveOS/squashfs.img inside it. On success the
# ISO stays mounted on /mnt/iso and IMAGE_FILE points at the squashfs image.
try_iso() {
  local iso_file="$1"
  mount_iso_ro "$iso_file" || return 1
  if [ -f /mnt/iso/LiveOS/squashfs.img ]; then
    IMAGE_FILE="/mnt/iso/LiveOS/squashfs.img"
    return 0
  fi
  release_iso
  return 1
}

# Scan partitions only. Whole disks (/dev/sda, /dev/nvme0n1, /dev/vda,
# /dev/mmcblk0) are never mounted: they have no filesystem and their mount
# errors only spam the screen.
scan_partitions() {
  : > /tmp/scan.log
  echo "partitions only; whole disks skipped" >> /tmp/scan.log
  [ -n "$CMDLINE_ISO" ] && echo "kernel cmdline ISO: /${CMDLINE_ISO}" >> /tmp/scan.log

  local dev contents iso iso_list
  for dev in /dev/sr* /dev/sd*[0-9] /dev/hd*[0-9] /dev/vd*[0-9] \
             /dev/xvd*[0-9] /dev/nvme*p*[0-9]* /dev/mmcblk*p*[0-9]*; do
    [ -b "$dev" ] || continue

    if ! mount_partition_ro "$dev"; then
      echo "$dev: cannot mount read-only" >> /tmp/scan.log
      continue
    fi

    # Standard direct-written USB / DVD / disk boot: squashfs at partition root.
    if [ -f /mnt/dev/LiveOS/squashfs.img ]; then
      echo "$dev: LiveOS/squashfs.img found directly" >> /tmp/scan.log
      BOOT_DEV="$dev"
      IMAGE_FILE="/mnt/dev/LiveOS/squashfs.img"
      IMAGE_SOURCE="direct"
      return 0
    fi

    contents="$(ls /mnt/dev 2>/dev/null | tr '\n' ' ')"
    echo "$dev: no LiveOS/squashfs.img at root; contents: ${contents}" >> /tmp/scan.log

    # ISO named on the kernel command line (iso-scan/filename= / findiso=).
    if [ -n "$CMDLINE_ISO" ] && [ -f "/mnt/dev/${CMDLINE_ISO}" ]; then
      if try_iso "/mnt/dev/${CMDLINE_ISO}"; then
        BOOT_DEV="$dev"
        IMAGE_SOURCE="ISO /${CMDLINE_ISO} from kernel cmdline"
        return 0
      fi
      echo "$dev: kernel cmdline ISO /${CMDLINE_ISO} has no usable LiveOS/squashfs.img" >> /tmp/scan.log
    fi

    # Ventoy data partition: ISO files sit on the partition (often at root).
    iso_list=""
    find /mnt/dev -type f -iname 'infinity-os*.iso' 2>/dev/null > /tmp/iso.list
    while IFS= read -r iso; do
      [ -f "$iso" ] || continue
      iso_list="${iso_list}${iso#/mnt/dev/} "
      if try_iso "$iso"; then
        BOOT_DEV="$dev"
        IMAGE_SOURCE="ISO ${iso#/mnt/dev/} (loop-mounted)"
        return 0
      fi
      echo "$dev: ISO ${iso#/mnt/dev/} has no usable LiveOS/squashfs.img" >> /tmp/scan.log
    done < /tmp/iso.list
    if [ -n "$iso_list" ]; then
      echo "$dev: ISOs on partition: ${iso_list}" >> /tmp/scan.log
    else
      echo "$dev: no infinity-os*.iso files" >> /tmp/scan.log
    fi

    umount /mnt/dev 2>/dev/null || true
  done
  return 1
}

mkdir -p /mnt/dev /mnt/iso /mnt/ro /mnt/rw /newroot /tmp

parse_cmdline
rescan_disks
sleep 1

quiet_console
tries=0
found=""
# Bounded wait: 15 attempts, about 15 seconds in total.
while [ "$tries" -lt 15 ]; do
  tries=$((tries + 1))
  [ $((tries % 3)) -eq 1 ] && rescan_disks
  msg "searching partitions for the live image (attempt ${tries}/15)"
  if scan_partitions; then
    found=1
    break
  fi
  sleep 1
done
restore_console

if [ -z "$found" ]; then
  die "live image not found on any partition after ${tries} attempts"
fi

if [ "$IMAGE_SOURCE" = "direct" ]; then
  msg "live image found on ${BOOT_DEV}: ${IMAGE_FILE}"
else
  msg "live image found on ${BOOT_DEV} (${IMAGE_SOURCE}): ${IMAGE_FILE}"
fi

# The partition, the loop-mounted ISO (when used) and the squashfs mount stay
# active from here on. They are never unmounted, so the overlay lower layer
# stays valid after switch_root.
if ! mount -t squashfs -o ro,loop "$IMAGE_FILE" /mnt/ro 2>/dev/null; then
  loopdev="$(losetup -f 2>/dev/null || true)"
  [ -n "$loopdev" ] || die "cannot mount squashfs image (no free loop device)"
  losetup -r "$loopdev" "$IMAGE_FILE" || die "losetup failed for ${IMAGE_FILE}"
  mount -t squashfs -o ro "$loopdev" /mnt/ro || die "cannot mount squashfs image ${IMAGE_FILE}"
fi

# tmpfs overlay: all writes stay in RAM, the boot medium is never touched.
mount -t tmpfs -o size=75% tmpfs /mnt/rw || die "cannot create RAM overlay"
mkdir -p /mnt/rw/upper /mnt/rw/work
mount -t overlay overlay \
  -o lowerdir=/mnt/ro,upperdir=/mnt/rw/upper,workdir=/mnt/rw/work /newroot || \
  die "cannot mount overlay root"

# /sbin/init is infinity-init (PID 1). It starts /usr/bin/infinity-session,
# which starts labwc + infinity-desktop (Infinity OS desktop) directly. Do not fall
# back to a TTY login when either piece is missing: stop with a rescue shell.
if [ ! -f /newroot/sbin/init ]; then
  mkdir -p /newroot/sbin
  if [ -f /newroot/usr/bin/infinity-init ]; then
    ln -sf /usr/bin/infinity-init /newroot/sbin/init
  else
    die "/sbin/init (infinity-init) is missing from the live root"
  fi
fi
[ -x /newroot/sbin/init ] || die "/sbin/init is not executable in the live root"
[ -x /newroot/usr/bin/infinity-session ] || \
  die "/usr/bin/infinity-session (Infinity DE) is missing from the live root"
[ -x /bin/switch_root ] || die "switch_root is missing from the initramfs"

# Expose the read-only squashfs lower layer at /mnt/live-ro in the live
# system. The installer uses it as a clean source for the disk copy, so
# changes made in RAM never end up on the installed system.
mkdir -p /newroot/mnt/live-ro
mount --bind /mnt/ro /newroot/mnt/live-ro 2>/dev/null || true

msg "switching to the live root (Infinity DE starts from /sbin/init)"
exec switch_root /newroot /sbin/init

# Reached only when switch_root could not run.
die "switch_root failed"
