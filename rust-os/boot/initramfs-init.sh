#!/bin/sh
# Infinity OS live boot: stage 1 (initramfs).
# Finds the LiveOS squashfs image on USB / CD-ROM / virtio media, mounts it,
# builds a writable overlay in RAM, then switches to the real root.

PATH=/bin:/sbin:/usr/bin:/usr/sbin
export PATH

msg() { echo "infinity-boot: $*"; }

die() {
  msg "$*"
  msg "block devices: $(ls /dev/sd* /dev/sr* /dev/nvme* /dev/vd* 2>/dev/null | tr '\n' ' ')"
  msg "loaded modules: $(lsmod 2>/dev/null | head -n 20 | tr '\n' ' ')"
  msg "filesystems: $(cat /proc/filesystems 2>/dev/null | tr '\n' ' ')"
  exec /bin/sh
}

mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev 2>/dev/null || true
mkdir -p /dev/pts /dev/shm /run
mount -t devpts devpts /dev/pts 2>/dev/null || true
mount -t tmpfs tmpfs /dev/shm 2>/dev/null || true
mount -t tmpfs tmpfs /run 2>/dev/null || true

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

mkdir -p /mnt/iso /mnt/ro /mnt/rw /newroot

sleep 2
msg "waiting for the boot medium"
tries=0
found=""
while [ "$tries" -lt 30 ]; do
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
msg "switching to the live root"

# Ensure /sbin/init exists - create symlink to infinity-init if needed
if [ ! -f /newroot/sbin/init ]; then
  mkdir -p /newroot/sbin
  # Try to find infinity-init binary; if not present, use /bin/sh as fallback
  if [ -f /newroot/usr/bin/infinity-init ]; then
    ln -sf /usr/bin/infinity-init /newroot/sbin/init
  elif [ -f /newroot/bin/infinity-init ]; then
    ln -sf /bin/infinity-init /newroot/sbin/init
  else
    # No infinity-init found; use shell as last resort
    ln -sf /bin/sh /newroot/sbin/init
  fi
fi

exec switch_root /newroot /sbin/init