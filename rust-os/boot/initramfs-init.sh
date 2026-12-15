#!/bin/sh
# Infinity OS live boot: stage 1 (initramfs).
# Finds the LiveOS squashfs image on USB / CD-ROM / virtio media, mounts it,
# builds a writable overlay in RAM, then switches to the real root.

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

# Never let PID 1 return or exit: the kernel panics with
# "Attempted to kill init!" when PID 1 exits, even with code 0.
rescue_shell() {
  while :; do
    if [ -c /dev/tty0 ]; then
      sh -i </dev/tty0 >/dev/tty0 2>&1 || true
    fi
    if [ -c /dev/ttyS0 ]; then
      sh -i </dev/ttyS0 >/dev/ttyS0 2>&1 || true
    fi
    sleep 1
  done
}

die() {
  msg "ERROR: $*"
  msg "block devices: $(ls /dev/sd* /dev/sr* /dev/nvme* /dev/vd* /dev/mmcblk* 2>/dev/null | tr '\n' ' ')"
  msg "loaded modules: $(lsmod 2>/dev/null | head -n 20 | tr '\n' ' ')"
  msg "filesystems: $(cat /proc/filesystems 2>/dev/null | tr '\n' ' ')"
  msg "cmdline: $(cat /proc/cmdline 2>/dev/null)"
  msg "starting a rescue shell; the machine stays on"
  rescue_shell
}

mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev 2>/dev/null || true
mkdir -p /dev/pts /dev/shm /run
mount -t devpts devpts /dev/pts 2>/dev/null || true
mount -t tmpfs tmpfs /dev/shm 2>/dev/null || true
mount -t tmpfs tmpfs /run 2>/dev/null || true

# Keep the init stream and the rescue shell on the real laptop screen.
if [ -c /dev/tty0 ]; then
  exec </dev/tty0 >/dev/tty0 2>&1
fi

# Load needed filesystem modules
for module in squashfs overlay loop zstd isofs udf sr_mod cdrom \
  nls_base nls_cp437 nls_iso8859-1 usb-storage uas sd_mod xhci-hcd xhci-pci \
  ahci nvme virtio_blk virtio_pci ext4 vfat fat exfat; do
  modprobe "$module" 2>/dev/null || true
done

# Mount a boot medium: ISO9660 first, then UDF, then auto detection.
try_mount() {
  local dev="$1" err
  mount -t iso9660 -o ro "$dev" /mnt/iso 2>/dev/null && return 0
  mount -t udf -o ro "$dev" /mnt/iso 2>/dev/null && return 0
  if err="$(mount -o ro "$dev" /mnt/iso 2>&1)"; then
    return 0
  fi
  msg "mount ${dev} failed: ${err}"
  umount /mnt/iso 2>/dev/null || true
  return 1
}

# Ask the SCSI layer to look again for disks (slow USB bridges, optical drives).
rescan_disks() {
  local host
  for host in /sys/class/scsi_host/host*/scan; do
    [ -w "$host" ] && echo '- - -' > "$host" 2>/dev/null || true
  done
}

mkdir -p /mnt/iso /mnt/ro /mnt/rw /newroot

sleep 2
msg "waiting for the boot medium"
tries=0
found=""
# Wait up to 90 seconds: some USB sticks and optical drives are slow to appear.
while [ "$tries" -lt 90 ]; do
  [ $((tries % 5)) -eq 0 ] && rescan_disks
  for dev in /dev/sr0 /dev/sr1 /dev/sd* /dev/nvme*n* /dev/vd* /dev/mmcblk*p*; do
    [ -b "$dev" ] || continue
    if try_mount "$dev"; then
      if [ -f /mnt/iso/LiveOS/squashfs.img ]; then
        found="$dev"
        break
      fi
      msg "${dev}: no LiveOS/squashfs.img, contents: $(ls /mnt/iso 2>/dev/null | tr '\n' ' ')"
      umount /mnt/iso 2>/dev/null || true
    fi
  done
  [ -n "$found" ] && break
  tries=$((tries + 1))
  sleep 1
done

[ -n "$found" ] || die "live image not found on any block device"
msg "live image found on $found"

if ! mount -t squashfs -o ro,loop /mnt/iso/LiveOS/squashfs.img /mnt/ro 2>/dev/null; then
  loopdev="$(losetup -f 2>/dev/null)"
  [ -n "${loopdev}" ] || die "cannot mount squashfs image (no free loop device)"
  losetup "${loopdev}" /mnt/iso/LiveOS/squashfs.img || die "losetup failed"
  mount -t squashfs -o ro "${loopdev}" /mnt/ro || die "cannot mount squashfs image"
fi

# tmpfs overlay: all writes stay in RAM, the USB medium is never touched.
mount -t tmpfs -o size=75% tmpfs /mnt/rw || die "cannot create RAM overlay"
mkdir -p /mnt/rw/upper /mnt/rw/work
mount -t overlay overlay \
  -o lowerdir=/mnt/ro,upperdir=/mnt/rw/upper,workdir=/mnt/rw/work /newroot || \
  die "cannot mount overlay root"

mkdir -p /newroot/mnt/iso

# Ensure /sbin/init exists and is executable.
if [ ! -f /newroot/sbin/init ]; then
  mkdir -p /newroot/sbin
  if [ -f /newroot/usr/bin/infinity-init ]; then
    ln -sf /usr/bin/infinity-init /newroot/sbin/init
  elif [ -f /newroot/bin/infinity-init ]; then
    ln -sf /bin/infinity-init /newroot/sbin/init
  else
    ln -sf /bin/sh /newroot/sbin/init
  fi
fi
chmod 0755 /newroot/sbin/init 2>/dev/null || true
[ -x /newroot/sbin/init ] || die "/sbin/init is missing or not executable in the live root"
[ -x /bin/switch_root ] || die "switch_root is missing from the initramfs"

msg "switching to the live root"
exec switch_root /newroot /sbin/init

# Reached only when switch_root could not run.
die "switch_root failed"
