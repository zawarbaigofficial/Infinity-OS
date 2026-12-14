#!/usr/bin/env bash
# Infinity OS 1.4 — fast x86_64 live ISO builder.
#
# Builds a bootable UEFI + BIOS ISO in a few minutes instead of bootstrapping
# and apt-installing a full Ubuntu system:
#   1. debootstrap minbase only (no package downloads inside the chroot),
#   2. copy the desktop binaries, the Rust userland and every shared library
#      they need from the build host,
#   3. take the kernel, modules and firmware from the build host,
#   4. pack LiveOS/squashfs.img and a module aware initramfs,
#   5. write the ISO with Limine and xorriso.
#
# Environment:
#   ISO_NAME        output file name
#   DISTRO_SUITE    Ubuntu suite for debootstrap (default: noble)
#   MIRROR          apt mirror (default: http://archive.ubuntu.com/ubuntu)
#   APPS_DIR        extra apps, e.g. <APPS_DIR>/mission-center (Mission Center)
#   SKIP_ROOTFS=1   reuse build/rootfs
#   SKIP_RUST_BUILD=1  reuse rust-os/target/release

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUST_DIR="${ROOT_DIR}/rust-os"
BUILD_DIR="${BUILD_DIR:-${ROOT_DIR}/build}"
ROOTFS="${BUILD_DIR}/rootfs"
INITRAMFS_DIR="${BUILD_DIR}/initramfs"
ISO_ROOT="${BUILD_DIR}/iso_root"
LIMINE_DIR="${BUILD_DIR}/limine"
APPS_DIR="${APPS_DIR:-${BUILD_DIR}/apps}"
DISTRO_SUITE="${DISTRO_SUITE:-noble}"
MIRROR="${MIRROR:-http://archive.ubuntu.com/ubuntu}"
ISO_NAME="${ISO_NAME:-infinity-os-1.4-x86_64-live.iso}"

START_TIME=${SECONDS}
log() { printf '\033[1;36m[infinity-build %4ds]\033[0m %s\n' "$((SECONDS - START_TIME))" "$*"; }
warn() { printf '\033[1;33m[warning]\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; exit 1; }

report_failure() {
  local code=$?
  printf '::error file=build-live-iso.sh,line=%s::%s failed with exit code %s\n' \
    "${BASH_LINENO[0]:-?}" "${BASH_COMMAND}" "${code}" >&2
  exit "${code}"
}
trap report_failure ERR

check_deps() {
  local missing=() bins=(mksquashfs xorriso cpio gzip git make gcc debootstrap \
    chroot depmod ldd busybox find ldconfig)
  if [ "${SKIP_RUST_BUILD:-0}" != "1" ]; then
    bins+=(cargo)
  fi
  for bin in "${bins[@]}"; do
    command -v "${bin}" >/dev/null 2>&1 || missing+=("${bin}")
  done
  [ "${#missing[@]}" -eq 0 ] || die "missing tools: ${missing[*]}"
  [ "$(id -u)" -eq 0 ] || die "run as root (sudo)"
}

build_rust() {
  if [ "${SKIP_RUST_BUILD:-0}" = "1" ]; then
    log "reusing rust-os/target/release"
    return
  fi
  log "building the Rust userland"
  ( cd "${RUST_DIR}" && cargo build --workspace --release )
}

mount_rootfs() {
  for fs in proc sys dev dev/pts; do
    mkdir -p "${ROOTFS}/${fs}"
    mountpoint -q "${ROOTFS}/${fs}" 2>/dev/null ||
      mount --bind "/${fs}" "${ROOTFS}/${fs}" 2>/dev/null || true
  done
}

unmount_rootfs() {
  for fs in dev/pts dev sys proc; do
    mountpoint -q "${ROOTFS}/${fs}" 2>/dev/null && umount -l "${ROOTFS}/${fs}" 2>/dev/null || true
  done
}

bootstrap_rootfs() {
  if [ "${SKIP_ROOTFS:-0}" = "1" ] && [ -x "${ROOTFS}/bin/sh" ]; then
    log "reusing existing rootfs"
    return
  fi
  log "debootstrap ${DISTRO_SUITE} (minbase only)"
  rm -rf "${ROOTFS}"
  mkdir -p "${ROOTFS}"
  debootstrap --arch=amd64 --variant=minbase --components=main,universe \
    "${DISTRO_SUITE}" "${ROOTFS}" "${MIRROR}" >/dev/null

  mkdir -p "${ROOTFS}"/{proc,sys,dev,run,tmp,media,mnt,root,etc/infinity,opt}
  chmod 1777 "${ROOTFS}/tmp"
  cp /etc/resolv.conf "${ROOTFS}/etc/resolv.conf"
  printf 'infinity-os\n' > "${ROOTFS}/etc/hostname"
  printf '127.0.0.1 localhost infinity-os\n::1 localhost\n' > "${ROOTFS}/etc/hosts"
}

# --- shared library closure -------------------------------------------------

copy_lib_tree() {
  local file="$1"
  local libs
  libs="$(ldd "${file}" 2>/dev/null | awk '/=> \//{print $3} /^\t\//{print $1}')" || return 0
  local lib target
  while IFS= read -r lib; do
    [ -n "${lib}" ] && [ -f "${lib}" ] || continue
    target="${ROOTFS}${lib}"
    if [ ! -f "${target}" ]; then
      mkdir -p "$(dirname "${target}")"
      cp -L "${lib}" "${target}"
      copy_lib_tree "${lib}"
    fi
  done <<< "${libs}"
}

install_binary() {
  local bin="$1" dest="$2"
  if [ ! -x "${bin}" ]; then
    warn "skipping missing binary ${bin}"
    return 0
  fi
  install -Dm0755 "${bin}" "${ROOTFS}${dest}"
  copy_lib_tree "${bin}"
}

copy_dir() {
  local src="$1" dest="$2"
  [ -d "${src}" ] || return 0
  mkdir -p "$(dirname "${ROOTFS}${dest}")"
  cp -a "${src}" "${ROOTFS}${dest}" 2>/dev/null || true
}

install_runtime() {
  log "copying desktop binaries and libraries from the build host"

  for loader in /lib64/ld-linux-x86-64.so.2 /lib/x86_64-linux-gnu/ld-linux-x86-64.so.2; do
    [ -f "${loader}" ] && install -Dm0755 "${loader}" "${ROOTFS}${loader}"
  done

  local bin
  for bin in cage labwc waybar wofi seatd dbus-daemon dbus-launch \
    dbus-update-activation-environment; do
    local path
    path="$(command -v "${bin}" 2>/dev/null || true)"
    [ -n "${path}" ] || { warn "host is missing ${bin}"; continue; }
    install_binary "${path}" "/usr/bin/${bin}"
  done

  # Data files the desktop needs: icon themes, GTK settings, pixbuf loaders,
  # GL drivers, fonts and terminal data.
  copy_dir /usr/share/labwc /usr/share/labwc
  copy_dir /usr/share/themes /usr/share/themes
  copy_dir /usr/share/dbus-1 /usr/share/dbus-1
  copy_dir /etc/dbus-1 /etc/dbus-1
  copy_dir /usr/share/glib-2.0/schemas /usr/share/glib-2.0/schemas
  copy_dir /usr/share/fonts/truetype /usr/share/fonts/truetype
  copy_dir /usr/share/mime /usr/share/mime
  copy_dir /usr/share/icons/hicolor /usr/share/icons/hicolor
  copy_dir /usr/share/wayland-protocols /usr/share/wayland-protocols
  copy_dir /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0 /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0
  copy_dir /usr/lib/x86_64-linux-gnu/gio /usr/lib/x86_64-linux-gnu/gio
  copy_dir /usr/lib/x86_64-linux-gnu/gtk-3.0 /usr/lib/x86_64-linux-gnu/gtk-3.0
  local dri
  for dri in /usr/lib/x86_64-linux-gnu/dri/swrast_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/kms_swrast_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/i915_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/radeonsi_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/virtio_gpu_dri.so; do
    [ -f "${dri}" ] || continue
    install -Dm0644 "${dri}" "${ROOTFS}${dri}"
    copy_lib_tree "${dri}"
  done
  copy_dir /usr/share/terminfo /usr/share/terminfo
}

install_kernel() {
  log "copying kernel, modules and firmware from the build host"
  local version kernel
  version="$(uname -r)"
  [ -d "/lib/modules/${version}" ] || die "no /lib/modules/${version} on this host"

  kernel="$(ls -1 "/boot/vmlinuz-${version}" 2>/dev/null | head -n1 || true)"
  if [ -z "${kernel}" ]; then
    kernel="$(ls -1 /boot/vmlinuz-* 2>/dev/null | head -n1 || true)"
  fi
  [ -n "${kernel}" ] || die "no kernel image in /boot; install linux-image-generic on the host"

  mkdir -p "${ROOTFS}/boot" "${ROOTFS}/lib/modules"
  cp -L "${kernel}" "${ROOTFS}/boot/vmlinuz-${version}"
  cp -a "/lib/modules/${version}" "${ROOTFS}/lib/modules/" 2>/dev/null || true

  local fw fwdir
  for fwdir in iwlwifi-*.ucode iwlwifi*.ucode amdgpu i915 rtw88 rtw89 ath10k \
    ath11k ath12k regulatory.db regulatory.db.p7s; do
    for fw in /lib/firmware/${fwdir}; do
      [ -e "${fw}" ] || continue
      mkdir -p "${ROOTFS}/lib/firmware"
      cp -a "${fw}" "${ROOTFS}/lib/firmware/" 2>/dev/null || true
    done
  done
}

configure_rootfs() {
  log "configuring the live system"
  # dbus and seatd need a machine id and their own user.
  mkdir -p "${ROOTFS}/run/dbus" "${ROOTFS}/var/lib/dbus"
  head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n' > "${ROOTFS}/etc/machine-id"
  cp "${ROOTFS}/etc/machine-id" "${ROOTFS}/var/lib/dbus/machine-id"
  for svc_user in messagebus seatd; do
    chroot "${ROOTFS}" getent passwd "${svc_user}" >/dev/null 2>&1 ||
      chroot "${ROOTFS}" useradd -r -s /usr/sbin/nologin -d /nonexistent \
        "${svc_user}" 2>/dev/null || true
  done
  chown messagebus:messagebus "${ROOTFS}/var/lib/dbus" 2>/dev/null || true

  if ! chroot "${ROOTFS}" id live >/dev/null 2>&1; then
    local groups="" group
    for group in video input audio render sudo; do
      chroot "${ROOTFS}" getent group "${group}" >/dev/null 2>&1 &&
        groups="${groups:+${groups},}${group}"
    done
    chroot "${ROOTFS}" useradd -m -s /bin/bash ${groups:+-G "${groups}"} live ||
      chroot "${ROOTFS}" useradd -m -s /bin/bash live
    echo 'live:infinity' | chroot "${ROOTFS}" chpasswd
  fi

  cp "${RUST_DIR}/kernel/infinity_x64.config" "${ROOTFS}/etc/infinity/kernel_x64.config"
  cp "${RUST_DIR}/boot/limine.conf" "${ROOTFS}/etc/infinity/limine.cfg"

  local home="${ROOTFS}/home/live"
  mkdir -p "${home}/.config/labwc" "${home}/.config/waybar" "${home}/.config/wofi" \
    "${home}/Desktop" "${home}/Documents" "${home}/Downloads" "${home}/Pictures"
  cp "${RUST_DIR}/desktop/labwc/rc.xml" "${home}/.config/labwc/rc.xml"
  cp "${RUST_DIR}/desktop/waybar/config.jsonc" "${home}/.config/waybar/config.jsonc"
  cp "${RUST_DIR}/desktop/waybar/style.css" "${home}/.config/waybar/style.css"
  cp "${RUST_DIR}/desktop/wofi/config" "${home}/.config/wofi/config"
  cp "${RUST_DIR}/desktop/wofi/style.css" "${home}/.config/wofi/style.css"
  printf 'waybar >/dev/null 2>&1 &\n' > "${home}/.config/labwc/autostart"
  chown -R 1000:1000 "${home}" 2>/dev/null || true

  mkdir -p "${ROOTFS}/usr/share/wayland-sessions" "${ROOTFS}/usr/share/applications"
  cat > "${ROOTFS}/usr/share/wayland-sessions/infinity.desktop" <<'EOF'
[Desktop Entry]
Name=Infinity OS
Comment=Infinity OS desktop session
Exec=/usr/bin/infinity-session
Type=Application
EOF
  write_desktop_entry "CrateFiles" "File manager" "cratefiles /home/live" "cratefiles"
  write_desktop_entry "ForgeTerm" "Terminal" "forgeterm" "forgeterm"
  write_desktop_entry "Horizon Browser" "Web browser" "horizon-browser" "horizon-browser"
  write_desktop_entry "Mission Center" "Task manager and resource viewer" "missioncenter" "missioncenter"
  write_desktop_entry "System Settings" "Session settings" "labwc --reconfigure" "settings"
}

write_desktop_entry() {
  cat > "${ROOTFS}/usr/share/applications/$4.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$1
Comment=$2
Exec=$3
Icon=$4
Terminal=false
Categories=System;Utility;
EOF
}

install_apps() {
  log "installing the Infinity OS userland"
  local bin="${RUST_DIR}/target/release"
  rm -f "${ROOTFS}/sbin/init"
  install_binary "${bin}/infinity-init" "/sbin/init"
  install_binary "${bin}/udev-rs" "/sbin/udev-rs"
  install_binary "${bin}/cratefiles" "/usr/bin/cratefiles"
  install_binary "${bin}/forgeterm" "/usr/bin/forgeterm"
  install_binary "${bin}/horizon-browser" "/usr/bin/horizon-browser"
  install -Dm0755 "${RUST_DIR}/desktop/infinity-session.sh" "${ROOTFS}/usr/bin/infinity-session"

  local mc="${APPS_DIR}/mission-center"
  if [ -x "${mc}/AppRun" ] || [ -x "${mc}/bin/missioncenter" ]; then
    log "including Mission Center"
    rm -rf "${ROOTFS}/opt/mission-center"
    cp -a "${mc}" "${ROOTFS}/opt/mission-center"
    cat > "${ROOTFS}/usr/bin/missioncenter" <<'EOF'
#!/bin/sh
# Mission Center is shipped as an AppDir: bin/ holds the programs and lib/
# holds GTK 4 and libadwaita.
APPDIR=/opt/mission-center
export APPDIR
export PATH="${APPDIR}/bin:$PATH"
export LD_LIBRARY_PATH="${APPDIR}/lib:${APPDIR}/lib/x86_64-linux-gnu:${APPDIR}/usr/lib:$LD_LIBRARY_PATH"
export XDG_DATA_DIRS="${APPDIR}/share:${APPDIR}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export GSETTINGS_SCHEMA_DIR="${APPDIR}/share/glib-2.0/schemas${GSETTINGS_SCHEMA_DIR:+:$GSETTINGS_SCHEMA_DIR}"
export GDK_BACKEND=wayland,x11
exec "${APPDIR}/bin/missioncenter" "$@"
EOF
    chmod 0755 "${ROOTFS}/usr/bin/missioncenter"
  else
    warn "Mission Center not found in ${APPS_DIR}"
  fi
}

build_initramfs() {
  local version busybox
  version="$(ls -1 "${ROOTFS}"/lib/modules | head -n1)"
  [ -n "${version}" ] || die "no kernel modules in the rootfs"
  log "building the initramfs for kernel ${version}"

  rm -rf "${INITRAMFS_DIR}"
  mkdir -p "${INITRAMFS_DIR}"/{bin,lib/modules,proc,sys,dev,run,tmp,mnt,newroot}

  busybox="$(command -v busybox 2>/dev/null || true)"
  [ -n "${busybox}" ] || die "busybox not found (install busybox-static)"
  cp -L "${busybox}" "${INITRAMFS_DIR}/bin/busybox"
  local applet
  for applet in sh mount umount mkdir modprobe insmod sleep switch_root cat ls \
    dmesg echo lsmod blkid losetup; do
    ln -sf /bin/busybox "${INITRAMFS_DIR}/bin/${applet}"
  done

  local wanted=(squashfs overlay loop zram lz4 zstd sd_mod sr_mod cdrom isofs \
    udf nls_base nls_cp437 nls_iso8859-1 nls_cp850 usb-storage uas xhci-hcd \
    xhci-pci ehci-hcd ehci-pci ahci nvme nvme-core virtio_blk virtio_pci \
    virtio_scsi virtio ext4 jbd2 mbcache vfat fat exfat usbhid hid hid-generic)
  local list="${BUILD_DIR}/initramfs-modules.txt"
  : > "${list}"
  local name
  for name in "${wanted[@]}"; do
    modprobe --show-depends -S "${version}" "${name}" 2>/dev/null |
      awk '/^insmod / {print $2}' >> "${list}" || true
  done
  sort -u -o "${list}" "${list}"

  local copied=0 modpath rel target
  while IFS= read -r modpath; do
    [ -n "${modpath}" ] && [ -f "${modpath}" ] || continue
    rel="${modpath#/lib/modules/${version}/}"
    case "${rel}" in
      *.zst) rel="${rel%.zst}" ;;
      *.xz) rel="${rel%.xz}" ;;
      *.gz) rel="${rel%.gz}" ;;
    esac
    target="${INITRAMFS_DIR}/lib/modules/${version}/${rel}"
    mkdir -p "$(dirname "${target}")"
    case "${modpath}" in
      *.zst) zstd -d -q -f -o "${target}" "${modpath}" ;;
      *.xz) xz -dc "${modpath}" > "${target}" ;;
      *.gz) gzip -dc "${modpath}" > "${target}" ;;
      *) cp -L "${modpath}" "${target}" ;;
    esac
    copied=$((copied + 1))
  done < "${list}"

  cp "/lib/modules/${version}/modules.builtin" "${INITRAMFS_DIR}/lib/modules/${version}/" 2>/dev/null || true
  cp "/lib/modules/${version}/modules.order" "${INITRAMFS_DIR}/lib/modules/${version}/" 2>/dev/null || true
  depmod -b "${INITRAMFS_DIR}" "${version}" 2>/dev/null || warn "depmod failed"
  install -Dm0755 "${RUST_DIR}/boot/initramfs-init.sh" "${INITRAMFS_DIR}/init"

  mkdir -p "${ISO_ROOT}/boot"
  ( cd "${INITRAMFS_DIR}" && find . -print0 | cpio --null -o --format=newc --quiet | gzip -1 ) \
    > "${ISO_ROOT}/boot/initramfs.img"
  log "initramfs ready (${copied} modules)"
}

fetch_limine() {
  if [ ! -d "${LIMINE_DIR}" ]; then
    log "fetching Limine"
    git clone --depth=1 --branch=v8.x-binary \
      https://github.com/limine-bootloader/limine.git "${LIMINE_DIR}" >/dev/null 2>&1
  fi
  [ -x "${LIMINE_DIR}/limine" ] || make -C "${LIMINE_DIR}" >/dev/null
}

build_iso() {
  unmount_rootfs
  rm -rf "${ISO_ROOT}"
  mkdir -p "${ISO_ROOT}/boot/limine" "${ISO_ROOT}/EFI/BOOT" "${ISO_ROOT}/LiveOS"

  local kernel
  kernel="$(ls -1 "${ROOTFS}"/boot/vmlinuz-* | head -n1)"
  cp "${kernel}" "${ISO_ROOT}/boot/vmlinuz"
  build_initramfs

  log "packing the squashfs root image"
  mksquashfs "${ROOTFS}" "${ISO_ROOT}/LiveOS/squashfs.img" \
    -comp zstd -Xcompression-level 3 -processors "$(nproc)" -noappend -quiet

  fetch_limine
  cp "${RUST_DIR}/boot/limine.conf" "${ISO_ROOT}/boot/limine/limine.cfg"
  cp "${LIMINE_DIR}/limine-bios.sys" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/limine-bios-cd.bin" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/limine-uefi-cd.bin" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/BOOTX64.EFI" "${ISO_ROOT}/EFI/BOOT/"

  log "writing the ISO"
  xorriso -as mkisofs -b boot/limine/limine-bios-cd.bin \
    -no-emul-boot -boot-load-size 4 -boot-info-table \
    --efi-boot boot/limine/limine-uefi-cd.bin \
    -efi-boot-part --efi-boot-image --protective-msdos-label \
    "${ISO_ROOT}" -o "${ROOT_DIR}/${ISO_NAME}" 2>/dev/null
  "${LIMINE_DIR}/limine" bios-install "${ROOT_DIR}/${ISO_NAME}" >/dev/null

  log "done: ${ISO_NAME} ($(du -h "${ROOT_DIR}/${ISO_NAME}" | cut -f1))"
}

main() {
  check_deps
  build_rust
  bootstrap_rootfs
  mount_rootfs
  install_runtime
  install_kernel
  install_apps
  configure_rootfs
  build_iso
  log "qemu: qemu-system-x86_64 -enable-kvm -m 4G -bios /usr/share/ovmf/OVMF.fd -cdrom ${ISO_NAME}"
  log "usb:  sudo dd if=${ISO_NAME} of=/dev/sdX bs=4M status=progress oflag=sync"
}

main "$@"
