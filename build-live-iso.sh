#!/usr/bin/env bash
set -euo pipefail

# Infinity OS 1.4 — Linux x86_64 Live Bootable ISO Builder
# Builds the pure Rust workspace, packages SquashFS + initramfs, and creates a
# hybrid UEFI + Legacy BIOS ISO using Limine and xorriso.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUST_DIR="${ROOT_DIR}/rust-os"
BUILD_DIR="${ROOT_DIR}/build"
ROOTFS="${BUILD_DIR}/rootfs"
INITRAMFS_DIR="${BUILD_DIR}/initramfs"
ISO_ROOT="${BUILD_DIR}/iso_root"
LIMINE_DIR="${BUILD_DIR}/limine"
ISO_NAME="${ISO_NAME:-infinity-os-1.4-x86_64-live.iso}"
KERNEL_IMAGE="${KERNEL_IMAGE:-}"

log() {
  printf '\033[1;36m[infinity-build]\033[0m %s\n' "$*"
}

die() {
  printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2
  exit 1
}

check_deps() {
  local missing=()
  for bin in cargo rustc mksquashfs xorriso cpio gzip git make gcc; do
    if ! command -v "${bin}" >/dev/null 2>&1; then
      missing+=("${bin}")
    fi
  done

  if [ "${#missing[@]}" -gt 0 ]; then
    die "Missing required tools: ${missing[*]}. See README.md for Linux package install commands."
  fi
}

copy_with_deps() {
  local bin_path="$1"
  local dest_dir="$2"
  cp -L "${bin_path}" "${dest_dir}/"

  # Copy dynamic ELF dependencies so Rust GUI/WebView binaries run cleanly inside SquashFS
  if command -v ldd >/dev/null 2>&1; then
    ldd "${bin_path}" 2>/dev/null | awk '/=> \// {print $3} /^\// {print $1}' | while read -r lib; do
      if [ -f "${lib}" ]; then
        local target_lib_dir="${ROOTFS}$(dirname "${lib}")"
        mkdir -p "${target_lib_dir}"
        cp -Ln "${lib}" "${target_lib_dir}/" || true
      fi
    done
  fi
}

build_rust_workspace() {
  log "Compiling pure Rust crates in ${RUST_DIR}..."
  pushd "${RUST_DIR}" >/dev/null
  cargo build --workspace --release
  popd >/dev/null
}

assemble_rootfs() {
  log "Assembling SquashFS root filesystem..."
  rm -rf "${ROOTFS}"
  mkdir -p \
    "${ROOTFS}/bin" \
    "${ROOTFS}/sbin" \
    "${ROOTFS}/usr/bin" \
    "${ROOTFS}/usr/lib" \
    "${ROOTFS}/lib" \
    "${ROOTFS}/lib64" \
    "${ROOTFS}/etc/infinity" \
    "${ROOTFS}/proc" \
    "${ROOTFS}/sys" \
    "${ROOTFS}/dev" \
    "${ROOTFS}/run" \
    "${ROOTFS}/tmp" \
    "${ROOTFS}/home/live"

  local target_bin="${RUST_DIR}/target/release"
  copy_with_deps "${target_bin}/infinity-init" "${ROOTFS}/sbin"
  mv "${ROOTFS}/sbin/infinity-init" "${ROOTFS}/sbin/init"
  copy_with_deps "${target_bin}/udev-rs" "${ROOTFS}/sbin"
  copy_with_deps "${target_bin}/cratefiles" "${ROOTFS}/usr/bin"
  copy_with_deps "${target_bin}/horizon-browser" "${ROOTFS}/usr/bin"
  copy_with_deps "${target_bin}/forgeterm" "${ROOTFS}/usr/bin"

  if command -v busybox >/dev/null 2>&1; then
    cp -L "$(command -v busybox)" "${ROOTFS}/bin/busybox"
    for applet in sh ls cat cp mv rm mkdir mount umount modprobe ps dmesg ip ping; do
      ln -sf /bin/busybox "${ROOTFS}/bin/${applet}"
    done
  fi

  cat > "${ROOTFS}/usr/bin/infinity-session" <<'EOF'
#!/bin/sh
export HOME=/home/live
export XDG_RUNTIME_DIR=/run/user/1000
mkdir -p "${XDG_RUNTIME_DIR}"
exec /usr/bin/forgeterm
EOF
  chmod +x "${ROOTFS}/usr/bin/infinity-session"

  cp "${RUST_DIR}/boot/limine.cfg" "${ROOTFS}/etc/infinity/limine.cfg"
  cp "${RUST_DIR}/kernel/infinity_x64.config" "${ROOTFS}/etc/infinity/kernel_x64.config"

  if [ -d "/lib/firmware" ]; then
    log "Including plug-and-play laptop firmware subset (Wi-Fi/GPU/Audio)..."
    mkdir -p "${ROOTFS}/lib/firmware"
    for fw_dir in iwlwifi* amdgpu i915 intel; do
      if compgen -G "/lib/firmware/${fw_dir}" >/dev/null; then
        cp -rn /lib/firmware/${fw_dir} "${ROOTFS}/lib/firmware/" 2>/dev/null || true
      fi
    done
  fi
}

resolve_kernel() {
  if [ -n "${KERNEL_IMAGE}" ] && [ -f "${KERNEL_IMAGE}" ]; then
    echo "${KERNEL_IMAGE}"
    return
  fi

  if [ -f "${RUST_DIR}/kernel/vmlinuz" ]; then
    echo "${RUST_DIR}/kernel/vmlinuz"
    return
  fi

  # Fallback to newest readable host x86_64 kernel
  local host_kernel
  host_kernel="$(ls -1t /boot/vmlinuz-* 2>/dev/null | head -n 1 || true)"
  if [ -n "${host_kernel}" ] && [ -r "${host_kernel}" ]; then
    echo "${host_kernel}"
    return
  fi

  die "No readable kernel found. Pass KERNEL_IMAGE=/path/to/bzImage or make /boot/vmlinuz-* readable."
}

build_initramfs() {
  log "Creating early boot initramfs..."
  rm -rf "${INITRAMFS_DIR}"
  mkdir -p "${INITRAMFS_DIR}/bin" "${INITRAMFS_DIR}/sbin" "${INITRAMFS_DIR}/proc" \
    "${INITRAMFS_DIR}/sys" "${INITRAMFS_DIR}/dev" "${INITRAMFS_DIR}/mnt/iso" \
    "${INITRAMFS_DIR}/mnt/ro" "${INITRAMFS_DIR}/mnt/rw" "${INITRAMFS_DIR}/newroot"

  if command -v busybox >/dev/null 2>&1; then
    cp -L "$(command -v busybox)" "${INITRAMFS_DIR}/bin/busybox"
    ln -sf /bin/busybox "${INITRAMFS_DIR}/bin/sh"
    for applet in mount umount mkdir switch_root modprobe blkid sleep; do
      ln -sf /bin/busybox "${INITRAMFS_DIR}/bin/${applet}"
    done
  else
    die "busybox is required to generate the early live boot initramfs."
  fi

  cat > "${INITRAMFS_DIR}/init" <<'EOF'
#!/bin/sh
export PATH=/bin:/sbin
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev

# Locate LiveOS squashfs image across USB / CDROM block devices
sleep 1
for dev in /dev/sr* /dev/sd* /dev/nvme*p*; do
  [ -b "$dev" ] || continue
  if mount -o ro "$dev" /mnt/iso 2>/dev/null; then
    if [ -f /mnt/iso/LiveOS/squashfs.img ]; then
      break
    fi
    umount /mnt/iso
  fi
done

mount -t squashfs -o ro,loop /mnt/iso/LiveOS/squashfs.img /mnt/ro
mount -t tmpfs -o size=50% tmpfs /mnt/rw
mkdir -p /mnt/rw/upper /mnt/rw/work
mount -t overlay overlay -o lowerdir=/mnt/ro,upperdir=/mnt/rw/upper,workdir=/mnt/rw/work /newroot

exec switch_root /newroot /sbin/init
EOF
  chmod +x "${INITRAMFS_DIR}/init"

  mkdir -p "${ISO_ROOT}/boot"
  pushd "${INITRAMFS_DIR}" >/dev/null
  find . -print0 | cpio --null -ov --format=newc 2>/dev/null | gzip -9 > "${ISO_ROOT}/boot/initramfs.img"
  popd >/dev/null
}

fetch_limine() {
  if [ ! -d "${LIMINE_DIR}" ]; then
    log "Fetching Limine v8.x-binary bootloader..."
    git clone --depth=1 --branch=v8.x-binary https://github.com/limine-bootloader/limine.git "${LIMINE_DIR}"
  fi
  make -C "${LIMINE_DIR}" >/dev/null
}

build_iso() {
  local kernel_src
  kernel_src="$(resolve_kernel)"
  log "Using kernel image: ${kernel_src}"

  rm -rf "${ISO_ROOT}"
  mkdir -p "${ISO_ROOT}/boot/limine" "${ISO_ROOT}/EFI/BOOT" "${ISO_ROOT}/LiveOS"

  cp "${kernel_src}" "${ISO_ROOT}/boot/vmlinuz"
  build_initramfs

  log "Compressing SquashFS live root image (zstd)..."
  mksquashfs "${ROOTFS}" "${ISO_ROOT}/LiveOS/squashfs.img" -comp zstd -Xcompression-level 19 -noappend

  fetch_limine
  cp "${RUST_DIR}/boot/limine.cfg" "${ISO_ROOT}/boot/limine/limine.cfg"
  cp "${LIMINE_DIR}/limine-bios.sys" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/limine-bios-cd.bin" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/limine-uefi-cd.bin" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/BOOTX64.EFI" "${ISO_ROOT}/EFI/BOOT/"

  log "Generating hybrid UEFI + BIOS bootable ISO: ${ISO_NAME}"
  xorriso -as mkisofs -b boot/limine/limine-bios-cd.bin \
    -no-emul-boot -boot-load-size 4 -boot-info-table \
    --efi-boot boot/limine/limine-uefi-cd.bin \
    -efi-boot-part --efi-boot-image --protective-msdos-label \
    "${ISO_ROOT}" -o "${ROOT_DIR}/${ISO_NAME}"

  "${LIMINE_DIR}/limine" bios-install "${ROOT_DIR}/${ISO_NAME}"

  log "Done! Built ${ROOT_DIR}/${ISO_NAME}"
  log "Test in QEMU: qemu-system-x86_64 -enable-kvm -m 4G -bios /usr/share/ovmf/OVMF.fd -cdrom ${ISO_NAME}"
  log "Flash to USB: sudo dd if=${ISO_NAME} of=/dev/sdX bs=4M status=progress oflag=sync"
}

check_deps
build_rust_workspace
assemble_rootfs
build_iso
