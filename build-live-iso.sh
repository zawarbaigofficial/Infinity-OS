#!/usr/bin/env bash
# Infinity OS 1.4 — x86_64 live ISO builder.
#
# Produces a hybrid UEFI + BIOS bootable ISO that runs from a USB stick or a
# DVD on an x64 laptop:
#   1. bootstraps an Ubuntu root filesystem (debootstrap),
#   2. installs the kernel, firmware, Wayland desktop and runtime libraries,
#   3. adds the Infinity OS Rust userland and the upstream applications,
#   4. packs it as LiveOS/squashfs.img plus a module-aware initramfs,
#   5. writes the bootable image with Limine and xorriso.
#
# Environment:
#   ISO_NAME        output file name
#   DISTRO_SUITE    Ubuntu suite for debootstrap (default: noble)
#   MIRROR          apt mirror (default: http://archive.ubuntu.com/ubuntu)
#   APPS_DIR        directory holding extra apps, e.g. <APPS_DIR>/mission-center
#   ROOTFS_TARBALL  reuse a cached rootfs tarball instead of re-bootstrapping
#   SKIP_ROOTFS=1   reuse build/rootfs as it is (fast iteration)
#   KERNEL_FLAVOR   kernel metapackage inside the image (default: linux-image-generic)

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
KERNEL_FLAVOR="${KERNEL_FLAVOR:-linux-image-generic}"
ISO_NAME="${ISO_NAME:-infinity-os-1.4-x86_64-live.iso}"

log() { printf '\033[1;36m[infinity-build]\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[warning]\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; exit 1; }

# Report failures as GitHub Actions annotations so CI logs point at the cause.
report_failure() {
  local code=$?
  printf '::error file=build-live-iso.sh,line=%s::%s failed with exit code %s\n' \
    "${BASH_LINENO[0]:-?}" "${BASH_COMMAND}" "${code}" >&2
  exit "${code}"
}
trap report_failure ERR

check_deps() {
  local missing=() bins=(mksquashfs xorriso cpio gzip git make gcc debootstrap chroot \
    depmod busybox find)
  if [ "${SKIP_RUST_BUILD:-0}" != "1" ]; then
    bins+=(cargo)
  fi
  for bin in "${bins[@]}"; do
    command -v "${bin}" >/dev/null 2>&1 || missing+=("${bin}")
  done
  if [ "${#missing[@]}" -gt 0 ]; then
    die "missing tools: ${missing[*]} (install build-essential busybox-static squashfs-tools xorriso debootstrap kmod cpio)"
  fi
  [ "$(id -u)" -eq 0 ] || die "run as root (sudo) — debootstrap and chroot need it"
}

build_rust() {
  if [ "${SKIP_RUST_BUILD:-0}" = "1" ]; then
    log "reusing already built Rust binaries in rust-os/target/release"
    return
  fi
  log "building the Rust userland (release)"
  ( cd "${RUST_DIR}" && cargo build --workspace --release )
}

install_packages() {
  local fatal="$1"
  shift
  log "installing: $*"
  if ! chroot "${ROOTFS}" /usr/bin/env DEBIAN_FRONTEND=noninteractive \
    /usr/bin/apt-get install -y --no-install-recommends "$@"; then
    if [ "${fatal}" = "fatal" ]; then
      die "package installation failed: $*"
    fi
    warn "optional packages failed, continuing: $*"
  fi
}

mount_rootfs() {
  for fs in proc sys dev dev/pts; do
    mkdir -p "${ROOTFS}/${fs}"
    if ! mountpoint -q "${ROOTFS}/${fs}" 2>/dev/null; then
      mount --bind "/${fs}" "${ROOTFS}/${fs}" 2>/dev/null || true
    fi
  done
}

bootstrap_rootfs() {
  if [ "${SKIP_ROOTFS:-0}" = "1" ] && [ -x "${ROOTFS}/bin/sh" ]; then
    log "reusing existing rootfs at ${ROOTFS}"
    return
  fi

  log "bootstrapping Ubuntu ${DISTRO_SUITE} (${MIRROR})"
  rm -rf "${ROOTFS}"
  mkdir -p "${ROOTFS}"
  debootstrap --arch=amd64 --variant=minbase \
    --components=main,universe --include=ca-certificates \
    "${DISTRO_SUITE}" "${ROOTFS}" "${MIRROR}"

  cp /etc/resolv.conf "${ROOTFS}/etc/resolv.conf"
  mount_rootfs

  install_packages fatal "${KERNEL_FLAVOR}" linux-firmware kmod udev dbus \
    initramfs-tools busybox-initramfs libgl1-mesa-dri libegl1 libgles2 \
    libxkbcommon0 libwayland-client0 fonts-dejavu-core ca-certificates zstd \
    e2fsprogs xz-utils

  # Desktop stack: best effort, the image still boots without it.
  install_packages optional seatd cage labwc waybar wofi xwayland \
    libgtk-3-0t64 libwebkit2gtk-4.1-0 network-manager wpasupplicant sudo \
    fonts-noto-color-emoji alsa-utils

  chroot "${ROOTFS}" apt-get clean
  rm -rf "${ROOTFS}/var/lib/apt/lists"/*
}

configure_rootfs() {
  log "configuring the live root filesystem"
  mkdir -p "${ROOTFS}"/{proc,sys,dev,run,tmp,media,mnt,root,etc/infinity}
  chmod 1777 "${ROOTFS}/tmp"

  if ! chroot "${ROOTFS}" id live >/dev/null 2>&1; then
    local groups="" group
    for group in video input audio render sudo; do
      if chroot "${ROOTFS}" getent group "${group}" >/dev/null 2>&1; then
        groups="${groups:+${groups},}${group}"
      fi
    done
    if ! chroot "${ROOTFS}" useradd -m -s /bin/bash ${groups:+-G "${groups}"} live; then
      warn "useradd with groups failed, retrying without them"
      chroot "${ROOTFS}" useradd -m -s /bin/bash live
    fi
    echo 'live:infinity' | chroot "${ROOTFS}" chpasswd
    echo 'live ALL=(ALL) NOPASSWD:ALL' > "${ROOTFS}/etc/sudoers.d/live"
    chmod 0440 "${ROOTFS}/etc/sudoers.d/live"
  fi

  # Auto-login on tty1 keeps the live session quick.
  mkdir -p "${ROOTFS}/etc/systemd/system/getty@tty1.service.d"
  cat > "${ROOTFS}/etc/systemd/system/getty@tty1.service.d/autologin.conf" <<'EOF'
[Service]
ExecStart=
ExecStart=-/sbin/agetty --autologin live --noclear %I $TERM
EOF

  cat > "${ROOTFS}/etc/hostname" <<'EOF'
infinity-os
EOF
  cat > "${ROOTFS}/etc/hosts" <<'EOF'
127.0.0.1 localhost infinity-os
::1 localhost
EOF

  cp "${RUST_DIR}/kernel/infinity_x64.config" "${ROOTFS}/etc/infinity/kernel_x64.config"
  cp "${RUST_DIR}/boot/limine.cfg" "${ROOTFS}/etc/infinity/limine.cfg"

  install_desktop
}

install_desktop() {
  local home="${ROOTFS}/home/live"
  mkdir -p "${home}/.config/labwc" "${home}/.config/waybar" "${home}/.config/wofi" \
    "${home}/Desktop" "${home}/Documents" "${home}/Downloads" "${home}/Pictures"

  cp "${RUST_DIR}/desktop/labwc/rc.xml" "${home}/.config/labwc/rc.xml"
  cp "${RUST_DIR}/desktop/waybar/config.jsonc" "${home}/.config/waybar/config.jsonc"
  cp "${RUST_DIR}/desktop/waybar/style.css" "${home}/.config/waybar/style.css"
  cp "${RUST_DIR}/desktop/wofi/config" "${home}/.config/wofi/config"
  cp "${RUST_DIR}/desktop/wofi/style.css" "${home}/.config/wofi/style.css"

  # labwc autostart: taskbar on top, wallpaper-free dark background.
  cat > "${home}/.config/labwc/autostart" <<'EOF'
waybar >/dev/null 2>&1 &
EOF

  # Session entry for menu launchers.
  mkdir -p "${ROOTFS}/usr/share/wayland-sessions"
  cat > "${ROOTFS}/usr/share/wayland-sessions/infinity.desktop" <<'EOF'
[Desktop Entry]
Name=Infinity OS
Comment=Infinity OS desktop session
Exec=/usr/bin/infinity-session
Type=Application
EOF

  # Menu entries for the bundled applications.
  mkdir -p "${ROOTFS}/usr/share/applications"
  write_desktop_entry "CrateFiles" "File manager" "cratefiles /home/live" "cratefiles"
  write_desktop_entry "ForgeTerm" "Terminal" "forgeterm" "forgeterm"
  write_desktop_entry "Horizon Browser" "Web browser" "horizon-browser" "horizon-browser"
  write_desktop_entry "Mission Center" "Task manager and resource viewer" "missioncenter" "missioncenter"
  write_desktop_entry "System Settings" "Display and session settings" "labwc --reconfigure" "settings"

  chown -R 1000:1000 "${home}" 2>/dev/null || true
}

write_desktop_entry() {
  local name="$1" comment="$2" exec_line="$3" icon="$4"
  cat > "${ROOTFS}/usr/share/applications/${icon}.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=${name}
Comment=${comment}
Exec=${exec_line}
Icon=${icon}
Terminal=false
Categories=System;Utility;
EOF
}

install_apps() {
  log "installing the Infinity OS userland"
  local bin="${RUST_DIR}/target/release"

  # Replace the distro init with the Infinity OS PID 1 (remove the symlink first).
  rm -f "${ROOTFS}/sbin/init"
  install -Dm0755 "${bin}/infinity-init" "${ROOTFS}/sbin/init"
  install -Dm0755 "${bin}/udev-rs" "${ROOTFS}/sbin/udev-rs"
  install -Dm0755 "${bin}/cratefiles" "${ROOTFS}/usr/bin/cratefiles"
  install -Dm0755 "${bin}/forgeterm" "${ROOTFS}/usr/bin/forgeterm"
  install -Dm0755 "${bin}/horizon-browser" "${ROOTFS}/usr/bin/horizon-browser"
  install -Dm0755 "${RUST_DIR}/desktop/infinity-session.sh" "${ROOTFS}/usr/bin/infinity-session"

  # Mission Center: portable AppImage extracted by scripts/fetch-upstream-apps.sh.
  local mc="${APPS_DIR}/mission-center"
  if [ -x "${mc}/AppRun" ] || [ -d "${mc}/usr" ]; then
    log "including Mission Center from ${mc}"
    rm -rf "${ROOTFS}/opt/mission-center"
    mkdir -p "${ROOTFS}/opt"
    cp -a "${mc}" "${ROOTFS}/opt/mission-center"
    cat > "${ROOTFS}/usr/bin/missioncenter" <<'EOF'
#!/bin/sh
APPDIR=/opt/mission-center
export PATH="${APPDIR}/usr/bin:${APPDIR}/bin:$PATH"
export LD_LIBRARY_PATH="${APPDIR}/usr/lib:${APPDIR}/usr/lib/x86_64-linux-gnu:${APPDIR}/lib:$LD_LIBRARY_PATH"
export XDG_DATA_DIRS="${APPDIR}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export GDK_BACKEND=wayland,x11
exec "${APPDIR}/AppRun" "$@"
EOF
    chmod 0755 "${ROOTFS}/usr/bin/missioncenter"
  else
    warn "Mission Center not found in ${APPS_DIR}; the image boots without it"
  fi

  # Minimal root password for the live session console.
  chroot "${ROOTFS}" usermod --password "$(openssl passwd -6 infinity 2>/dev/null || echo '*')" root 2>/dev/null || true
}

build_initramfs() {
  local modules_dir version busybox
  version="$(basename "$(ls -d "${ROOTFS}"/lib/modules/*/ 2>/dev/null | head -n1)" 2>/dev/null || true)"
  [ -n "${version}" ] || die "no kernel modules found in the rootfs (kernel package missing)"
  modules_dir="${ROOTFS}/lib/modules/${version}"

  log "building the live initramfs for kernel ${version}"
  mount_rootfs

  # Let the distribution tool resolve every module dependency (storage, CD-ROM,
  # filesystems), then swap in the Infinity OS live init.
  mkdir -p "${ROOTFS}/etc/initramfs-tools/conf.d"
  cat > "${ROOTFS}/etc/initramfs-tools/conf.d/infinity-live.conf" <<'EOF'
MODULES=most
COMPRESS=gzip
EOF
  if [ -f "${ROOTFS}/etc/initramfs-tools/initramfs.conf" ]; then
    sed -i 's/^COMPRESS=.*/COMPRESS=gzip/' "${ROOTFS}/etc/initramfs-tools/initramfs.conf"
  fi
  cat > "${ROOTFS}/etc/initramfs-tools/modules" <<'EOF'
squashfs
overlay
loop
isofs
sr_mod
cdrom
zram
fat
vfat
nls_cp437
nls_iso8859-1
EOF

  local work="${BUILD_DIR}/initramfs-unpacked"
  rm -f "${ROOTFS}/tmp/infinity-initramfs.img"
  if chroot "${ROOTFS}" mkinitramfs -o /tmp/infinity-initramfs.img "${version}" \
      >"${BUILD_DIR}/mkinitramfs.log" 2>&1 \
    && [ -s "${ROOTFS}/tmp/infinity-initramfs.img" ]; then
    log "mkinitramfs produced $(du -h "${ROOTFS}/tmp/infinity-initramfs.img" | cut -f1)"
    rm -rf "${work}"
    mkdir -p "${work}"
    ( cd "${work}" && decompress_initramfs "${ROOTFS}/tmp/infinity-initramfs.img" | cpio -id --quiet )
    rm -f "${work}/init"
    install -Dm0755 "${RUST_DIR}/boot/initramfs-init.sh" "${work}/init"
    mkdir -p "${ISO_ROOT}/boot"
    ( cd "${work}" && find . -print0 | cpio --null -o --format=newc --quiet | gzip -9 ) \
      > "${ISO_ROOT}/boot/initramfs.img"
    rm -rf "${work}" "${ROOTFS}/tmp/infinity-initramfs.img"
    log "initramfs: $(du -h "${ISO_ROOT}/boot/initramfs.img" | cut -f1)"
    return
  fi

  warn "mkinitramfs failed (see build/mkinitramfs.log); using the minimal initramfs"
  rm -rf "${INITRAMFS_DIR}"
  mkdir -p "${INITRAMFS_DIR}"/{bin,sbin,lib/modules,proc,sys,dev,run,tmp,mnt,newroot}

  busybox=""
  for candidate in "$(command -v busybox 2>/dev/null || true)" \
    "${ROOTFS}/bin/busybox" "${ROOTFS}/usr/bin/busybox"; do
    if [ -n "${candidate}" ] && [ -x "${candidate}" ]; then
      busybox="${candidate}"
      break
    fi
  done
  [ -n "${busybox}" ] || die "busybox not found (install busybox-static)"
  cp -L "${busybox}" "${INITRAMFS_DIR}/bin/busybox"
  for applet in sh mount umount mkdir modprobe insmod sleep switch_root cat \
    ls dmesg echo lsmod findmnt blkid losetup; do
    ln -sf /bin/busybox "${INITRAMFS_DIR}/bin/${applet}"
  done

  # Copy the kernel modules the live boot needs, then generate depmod data.
  local wanted=(squashfs overlay loop zram lz4 lz4_compress zstd zstd_compress \
    sd_mod sr_mod cdrom usb-storage uas xhci-hcd xhci-pci ehci-hcd ehci-pci \
    ahci nvme-core nvme virtio_blk virtio_pci virtio_scsi virtio ext4 jbd2 \
    mbcache vfat exfat fat isofs hid-generic usbhid xhci-pci-renesas)
  local patterns=()
  for name in "${wanted[@]}"; do
    patterns+=(-o -name "${name}.ko" -o -name "${name}.ko.xz" -o -name "${name}.ko.zst"
      -o -name "${name}.ko.gz")
  done
  local copied=0 rel target
  while IFS= read -r file; do
    rel="${file#"${modules_dir}"/kernel/}"
    # Unpack compressed modules: the initramfs modprobe is a static busybox.
    case "${rel}" in
      *.zst) rel="${rel%.zst}" ;;
      *.xz) rel="${rel%.xz}" ;;
      *.gz) rel="${rel%.gz}" ;;
    esac
    target="${INITRAMFS_DIR}/lib/modules/${version}/kernel/${rel}"
    mkdir -p "$(dirname "${target}")"
    case "${file}" in
      *.zst) zstd -d -q -f -o "${target}" "${file}" ;;
      *.xz) xz -dc "${file}" > "${target}" ;;
      *.gz) gzip -dc "${file}" > "${target}" ;;
      *) cp -L "${file}" "${target}" ;;
    esac
    copied=$((copied + 1))
  done < <(find "${modules_dir}/kernel" -type f \( "${patterns[@]:1}" \) 2>/dev/null || true)

  if [ "${copied}" -eq 0 ]; then
    warn "no kernel modules matched; the initramfs relies on built-in drivers"
  fi

  cp "${modules_dir}/modules.order" "${INITRAMFS_DIR}/lib/modules/${version}/" 2>/dev/null || true
  cp "${modules_dir}/modules.builtin" "${INITRAMFS_DIR}/lib/modules/${version}/" 2>/dev/null || true
  cp "${modules_dir}/modules.builtin.modinfo" "${INITRAMFS_DIR}/lib/modules/${version}/" 2>/dev/null || true
  depmod -b "${INITRAMFS_DIR}" "${version}" 2>/dev/null || warn "depmod failed; module autoload may be limited"

  install -Dm0755 "${RUST_DIR}/boot/initramfs-init.sh" "${INITRAMFS_DIR}/init"

  mkdir -p "${ISO_ROOT}/boot"
  ( cd "${INITRAMFS_DIR}" && find . -print0 | cpio --null -o --format=newc --quiet | gzip -9 ) \
    > "${ISO_ROOT}/boot/initramfs.img"
  log "initramfs: $(du -h "${ISO_ROOT}/boot/initramfs.img" | cut -f1) (${copied} modules)"
}

fetch_limine() {
  if [ ! -d "${LIMINE_DIR}" ]; then
    log "fetching the Limine bootloader"
    git clone --depth=1 --branch=v8.x-binary \
      https://github.com/limine-bootloader/limine.git "${LIMINE_DIR}"
  fi
  if [ ! -x "${LIMINE_DIR}/limine" ]; then
    make -C "${LIMINE_DIR}" >/dev/null
  fi
}

# mkinitramfs may use gzip, zstd or xz whatever the distro default is.
decompress_initramfs() {
  local img="$1"
  if zstd -t -q "${img}" >/dev/null 2>&1; then
    zstd -dc "${img}"
  elif xz -t "${img}" >/dev/null 2>&1; then
    xz -dc "${img}"
  elif gzip -t "${img}" >/dev/null 2>&1; then
    gzip -dc "${img}"
  else
    cat "${img}"
  fi
}

unmount_rootfs() {
  # Never let bind mounts leak into the squashfs image.
  for fs in dev/pts dev sys proc; do
    if mountpoint -q "${ROOTFS}/${fs}" 2>/dev/null; then
      umount -l "${ROOTFS}/${fs}" 2>/dev/null || true
    fi
  done
}

build_iso() {
  unmount_rootfs
  rm -rf "${ISO_ROOT}"
  mkdir -p "${ISO_ROOT}/boot/limine" "${ISO_ROOT}/EFI/BOOT" "${ISO_ROOT}/LiveOS"

  local kernel
  kernel="$(ls -1 "${ROOTFS}"/boot/vmlinuz-* 2>/dev/null | head -n1 || true)"
  [ -n "${kernel}" ] || die "no vmlinuz found in ${ROOTFS}/boot"
  log "kernel: $(basename "${kernel}")"
  cp "${kernel}" "${ISO_ROOT}/boot/vmlinuz"

  build_initramfs

  log "packing the squashfs root image (this takes a few minutes)"
  mksquashfs "${ROOTFS}" "${ISO_ROOT}/LiveOS/squashfs.img" \
    -comp zstd -Xcompression-level 15 -noappend -quiet

  fetch_limine
  cp "${RUST_DIR}/boot/limine.cfg" "${ISO_ROOT}/boot/limine/limine.cfg"
  cp "${LIMINE_DIR}/limine-bios.sys" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/limine-bios-cd.bin" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/limine-uefi-cd.bin" "${ISO_ROOT}/boot/limine/"
  cp "${LIMINE_DIR}/BOOTX64.EFI" "${ISO_ROOT}/EFI/BOOT/"

  log "writing the hybrid UEFI + BIOS ISO"
  xorriso -as mkisofs -b boot/limine/limine-bios-cd.bin \
    -no-emul-boot -boot-load-size 4 -boot-info-table \
    --efi-boot boot/limine/limine-uefi-cd.bin \
    -efi-boot-part --efi-boot-image --protective-msdos-label \
    "${ISO_ROOT}" -o "${ROOT_DIR}/${ISO_NAME}"
  "${LIMINE_DIR}/limine" bios-install "${ROOT_DIR}/${ISO_NAME}"

  log "done: ${ROOT_DIR}/${ISO_NAME} ($(du -h "${ROOT_DIR}/${ISO_NAME}" | cut -f1))"
}

main() {
  check_deps
  build_rust
  bootstrap_rootfs
  configure_rootfs
  install_apps
  build_iso
  log "test: qemu-system-x86_64 -enable-kvm -m 4G -bios /usr/share/ovmf/OVMF.fd -cdrom ${ISO_NAME}"
  log "usb:  sudo dd if=${ISO_NAME} of=/dev/sdX bs=4M status=progress oflag=sync"
}

main "$@"
