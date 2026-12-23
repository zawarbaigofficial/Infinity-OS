#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Infinity OS 1.0 Beta — fast x86_64 live ISO builder on Ubuntu 26.04 LTS.
#
# Builds a bootable UEFI + BIOS ISO in a few minutes instead of bootstrapping
# and apt-installing a full Ubuntu system:
#   1. debootstrap minbase only (no package downloads inside the chroot),
#   2. copy the desktop binaries, the Rust userland and every shared library
#      they need from the build host,
#   3. download the Ubuntu mainline kernel (image + modules .deb) and take
#      the firmware from the build host,
#   4. pack LiveOS/squashfs.img and a module aware initramfs,
#   5. write the ISO with Limine and xorriso.
#
# Environment:
#   ISO_NAME        output file name
#   DISTRO_SUITE    Ubuntu suite for debootstrap (default: resolute, Ubuntu 26.04 LTS)
#   MIRROR          apt mirror (default: https://archive.ubuntu.com/ubuntu)
#   MAINLINE_KERNEL pinned Ubuntu mainline kernel version such as "7.3.9",
#                   or "none" to copy the build host kernel (default: 7.3.9)
#   KERNEL_BASE_URL mainline kernel mirror (default: kernel.ubuntu.com/mainline)
#   APPS_DIR        extra apps, e.g. <APPS_DIR>/infinity-task-manager (Infinity Task Manager)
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
DISTRO_SUITE="${DISTRO_SUITE:-resolute}"
MIRROR="${MIRROR:-https://archive.ubuntu.com/ubuntu}"
ISO_NAME="${ISO_NAME:-infinity-os-1.0.0-beta-x86_64-live.iso}"
MAINLINE_KERNEL="${MAINLINE_KERNEL:-7.3.9}"
KERNEL_BASE_URL="${KERNEL_BASE_URL:-https://kernel.ubuntu.com/mainline}"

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

# Validate environment values that end up in paths and generated config.
case "${ISO_NAME}" in
  */*|*..*|'') die "ISO_NAME must be a plain file name (got '${ISO_NAME}')" ;;
esac
printf '%s' "${DISTRO_SUITE}" | grep -qE '^[a-z][a-z0-9-]*$' ||
  die "DISTRO_SUITE must be a suite name such as resolute (got '${DISTRO_SUITE}')"
case "${BUILD_DIR}" in
  /|/usr|/etc|/home|"${HOME:-/nonexistent}")
    die "BUILD_DIR '${BUILD_DIR}' is too broad; refusing to build there"
    ;;
esac

check_deps() {
  local missing=() bins=(mksquashfs xorriso cpio gzip git make gcc debootstrap \
    chroot depmod ldd busybox find ldconfig curl dpkg-deb)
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

# Always drop the bind mounts, even on failure: a stale bind of the host
# /dev or /sys under the rootfs would make the next run's rm -rf traverse
# into the host, or pack host content into the squashfs.
cleanup_mounts() {
  unmount_rootfs
}
trap cleanup_mounts EXIT

assert_no_rootfs_mounts() {
  local fs
  for fs in proc sys dev dev/pts; do
    if mountpoint -q "${ROOTFS}/${fs}" 2>/dev/null; then
      die "${ROOTFS}/${fs} is still a mountpoint; refusing to delete or pack the rootfs"
    fi
  done
}

bootstrap_rootfs() {
  if [ "${SKIP_ROOTFS:-0}" = "1" ] && [ -x "${ROOTFS}/bin/sh" ]; then
    log "reusing existing rootfs"
    return
  fi
  log "debootstrap ${DISTRO_SUITE} (minbase only)"
  assert_no_rootfs_mounts
  rm -rf "${ROOTFS}"
  mkdir -p "${ROOTFS}"
  debootstrap --arch=amd64 --variant=minbase --components=main,restricted,universe,multiverse \
    "${DISTRO_SUITE}" "${ROOTFS}" "${MIRROR}" >/dev/null

  mkdir -p "${ROOTFS}"/{proc,sys,dev,run,tmp,media,mnt,root,etc/infinity,opt}
  chmod 1777 "${ROOTFS}/tmp"
  # Real DNS file: a systemd-resolved stub copied from the build host would
  # break DNS inside the live system. NetworkManager rewrites this file.
  rm -f "${ROOTFS}/etc/resolv.conf"
  printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n' > "${ROOTFS}/etc/resolv.conf"
  printf 'Infinitylinux\n' > "${ROOTFS}/etc/hostname"
  printf '127.0.0.1 localhost\n127.0.1.1 Infinitylinux\n::1 localhost ip6-localhost ip6-loopback\n' > "${ROOTFS}/etc/hosts"

  write_apt_sources
}

# Link the live system to the Ubuntu 26.04 LTS archive so `sudo apt update`,
# `sudo apt upgrade`, `sudo apt install ...` and GNOME Software all work.
write_apt_sources() {
  local suite="${DISTRO_SUITE}"
  local security="https://security.ubuntu.com/ubuntu/"
  mkdir -p "${ROOTFS}/etc/apt/sources.list.d"
  rm -f "${ROOTFS}/etc/apt/sources.list"
  cat > "${ROOTFS}/etc/apt/sources.list.d/ubuntu.sources" <<EOF
Types: deb
URIs: https://archive.ubuntu.com/ubuntu/
Suites: ${suite} ${suite}-updates ${suite}-backports
Components: main restricted universe multiverse
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg

Types: deb
URIs: ${security}
Suites: ${suite}-security
Components: main restricted universe multiverse
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg
EOF
  if [ -f /usr/share/keyrings/ubuntu-archive-keyring.gpg ] &&
     [ ! -f "${ROOTFS}/usr/share/keyrings/ubuntu-archive-keyring.gpg" ]; then
    mkdir -p "${ROOTFS}/usr/share/keyrings"
    cp /usr/share/keyrings/ubuntu-archive-keyring.gpg \
      "${ROOTFS}/usr/share/keyrings/ubuntu-archive-keyring.gpg"
  fi
  log "APT sources linked to Ubuntu ${suite} (${suite}-updates, ${suite}-security)"
}

# Install the real Ubuntu runtime packages inside the rootfs. These provide
# NetworkManager + wpa_supplicant, D-Bus policies, sudo, ufw firewall, grim
# screenshots, XWayland (Wine), timezone data and apt package lists.
install_rootfs_packages() {
  if [ "${SKIP_ROOTFS:-0}" = "1" ] && [ -f "${ROOTFS}/etc/infinity/packages-ready" ]; then
    log "reusing installed rootfs packages"
    return
  fi
  log "installing Ubuntu runtime packages inside the ${DISTRO_SUITE} rootfs"
  mkdir -p "${ROOTFS}/usr/sbin" "${ROOTFS}/etc/infinity"
  printf '#!/bin/sh\nexit 101\n' > "${ROOTFS}/usr/sbin/policy-rc.d"
  chmod 0755 "${ROOTFS}/usr/sbin/policy-rc.d"
  write_apt_sources
  chroot "${ROOTFS}" env DEBIAN_FRONTEND=noninteractive apt-get update -qq ||
    die "apt-get update failed inside the rootfs"
  chroot "${ROOTFS}" env DEBIAN_FRONTEND=noninteractive \
    apt-get install -y --no-install-recommends \
    sudo ufw grim xwayland network-manager wpasupplicant dbus wl-clipboard \
    curl ca-certificates rfkill iw pciutils usbutils tzdata \
    fonts-dejavu-core \
    libpam0g libpam-runtime libpam-modules \
    whiptail rsync ||
    die "installing the Ubuntu runtime packages failed"
  # Software center and package backends. Install one by one so an optional
  # package that is missing from the archive cannot stop the ISO build.
  local pkg
  # Snap is not part of Infinity OS: only Ubuntu APT packages and Flatpak
  # (Flathub) are supported. Audio (PipeWire) and Bluetooth (bluez) are
  # installed so sound and Bluetooth work like on Ubuntu.
  for pkg in gnome-software packagekit flatpak gnome-software-plugin-flatpak \
    polkitd locales gdisk parted dosfstools \
    fdisk efibootmgr initramfs-tools grub-common grub2-common \
    grub-efi-amd64-bin grub-pc-bin \
    labwc cage seatd udisks2 ntfs-3g exfatprogs wlopm \
    pipewire pipewire-pulse pipewire-alsa wireplumber alsa-utils bluez; do
    if ! chroot "${ROOTFS}" env DEBIAN_FRONTEND=noninteractive \
        apt-get install -y --no-install-recommends "${pkg}" >/dev/null 2>&1; then
      warn "optional package ${pkg} is not available in ${DISTRO_SUITE}; continuing"
    fi
  done
  # Flathub remote for Flatpak apps in GNOME Software. This needs network; the
  # build host normally has it, and failure is not fatal.
  if chroot "${ROOTFS}" sh -c 'command -v flatpak >/dev/null 2>&1'; then
    chroot "${ROOTFS}" flatpak remote-add --if-not-exists flathub \
      https://dl.flathub.org/repo/flathub.flatpakrepo >/dev/null 2>&1 ||
      warn "could not add the Flathub remote at build time"
  fi
  # Refresh the lists so Software has package names before Wi-Fi connects.
  chroot "${ROOTFS}" env DEBIAN_FRONTEND=noninteractive apt-get update -qq || true
  chroot "${ROOTFS}" apt-get clean || true
  rm -f "${ROOTFS}/usr/sbin/policy-rc.d" || true
  touch "${ROOTFS}/etc/infinity/packages-ready"
  log "Ubuntu runtime packages installed (apt, NetworkManager, ufw, grim, XWayland)"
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

  # The dynamic loader MUST match the rootfs glibc. Ubuntu 26.04 binaries
  # segfault if the older build-host loader is copied over them.
  for loader in /lib64/ld-linux-x86-64.so.2 /lib/x86_64-linux-gnu/ld-linux-x86-64.so.2; do
    if [ -f "${loader}" ] && [ ! -e "${ROOTFS}${loader}" ]; then
      install -Dm0755 "${loader}" "${ROOTFS}${loader}"
    fi
  done

  local bin path
  for bin in cage labwc seatd dbus-daemon dbus-launch \
    dbus-update-activation-environment NetworkManager nmcli wpa_supplicant wl-paste curl \
    grim Xwayland ufw sudo rfkill; do
    # Packages installed inside the rootfs come from Ubuntu 26.04 LTS and are
    # kept; the build host copy is only a fallback.
    if [ -x "${ROOTFS}/usr/bin/${bin}" ] || [ -x "${ROOTFS}/usr/sbin/${bin}" ]; then
      continue
    fi
    path="$(command -v "${bin}" 2>/dev/null || true)"
    [ -n "${path}" ] || { warn "host is missing ${bin}"; continue; }
    if [ -x "${ROOTFS}/usr/sbin/${bin}" ]; then
      install_binary "${path}" "/usr/sbin/${bin}"
    else
      install_binary "${path}" "/usr/bin/${bin}"
    fi
  done

  # kmod tools: udev-rs /sbin/modprobe loads GPU, input and WiFi drivers
  # from the rootfs after switch_root. Without modprobe no driver loads.
  for bin in modprobe insmod rmmod lsmod; do
    path="$(command -v "${bin}" 2>/dev/null || true)"
    [ -n "${path}" ] || { warn "host is missing ${bin}"; continue; }
    install_binary "${path}" "/usr/bin/${bin}"
  done
  if [ -x "${ROOTFS}/usr/bin/modprobe" ]; then
    mkdir -p "${ROOTFS}/usr/sbin" "${ROOTFS}/sbin"
    ln -sf /usr/bin/modprobe "${ROOTFS}/usr/sbin/modprobe"
    ln -sf /usr/bin/modprobe "${ROOTFS}/sbin/modprobe"
  fi
  # NetworkManager looks for wpa_supplicant in /usr/sbin.
  if [ -x "${ROOTFS}/usr/bin/wpa_supplicant" ]; then
    mkdir -p "${ROOTFS}/usr/sbin"
    ln -sf /usr/bin/wpa_supplicant "${ROOTFS}/usr/sbin/wpa_supplicant"
  fi

  # udev: libinput (labwc input) and DRM need the udev database, so the ISO
  # must run systemd-udevd. Keep the rootfs udev when APT installed it.
  for bin in /usr/lib/systemd/systemd-udevd /usr/bin/udevadm; do
    [ -x "${bin}" ] || { warn "host is missing ${bin}"; continue; }
    [ -e "${ROOTFS}${bin}" ] && continue
    install_binary "${bin}" "${bin}"
  done
  [ -d "${ROOTFS}/usr/lib/udev/rules.d" ] || copy_dir /usr/lib/udev/rules.d /usr/lib/udev/rules.d
  [ -d "${ROOTFS}/etc/udev" ] || copy_dir /etc/udev /etc/udev

  # NetworkManager Wi-Fi support: device plugins and the wpa_supplicant helper
  # come from the Ubuntu rootfs packages; only copy host files as fallback.
  [ -d "${ROOTFS}/usr/lib/NetworkManager" ] || copy_dir /usr/lib/NetworkManager /usr/lib/NetworkManager
  [ -d "${ROOTFS}/usr/lib/x86_64-linux-gnu/NetworkManager" ] || copy_dir /usr/lib/x86_64-linux-gnu/NetworkManager /usr/lib/x86_64-linux-gnu/NetworkManager
  [ -d "${ROOTFS}/usr/libexec/NetworkManager" ] || copy_dir /usr/libexec/NetworkManager /usr/libexec/NetworkManager

  # Data files the desktop needs: icon themes, GTK settings, pixbuf loaders,
  # GL drivers, fonts and terminal data.
  # xkbcommon needs the XKB keymap data or labwc aborts at startup.
  [ -d "${ROOTFS}/usr/share/X11/xkb" ] || copy_dir /usr/share/X11/xkb /usr/share/X11/xkb
  [ -d "${ROOTFS}/usr/share/X11/locale" ] || copy_dir /usr/share/X11/locale /usr/share/X11/locale
  copy_dir /usr/share/glvnd /usr/share/glvnd
  # glvnd loads the EGL driver from /usr/share/egl/egl_vendor.d. Without it
  # EGL reports "EGL_EXT_platform_base not supported".
  copy_dir /usr/share/egl /usr/share/egl
  copy_dir /usr/share/libinput /usr/share/libinput
  copy_dir /usr/share/labwc /usr/share/labwc
  copy_dir /usr/share/themes /usr/share/themes
  [ -d "${ROOTFS}/usr/share/dbus-1" ] || copy_dir /usr/share/dbus-1 /usr/share/dbus-1
  [ -d "${ROOTFS}/etc/dbus-1" ] || copy_dir /etc/dbus-1 /etc/dbus-1
  # curl + CA certificates let Infinity Task Manager and APT use HTTPS.
  [ -f "${ROOTFS}/etc/ssl/certs/ca-certificates.crt" ] || copy_dir /etc/ssl/certs /etc/ssl/certs
  [ -d "${ROOTFS}/usr/share/ca-certificates" ] || copy_dir /usr/share/ca-certificates /usr/share/ca-certificates
  copy_dir /usr/share/glib-2.0/schemas /usr/share/glib-2.0/schemas
  [ -d "${ROOTFS}/usr/share/fonts/truetype" ] || copy_dir /usr/share/fonts/truetype /usr/share/fonts/truetype
  # GTK applications and font handling need the fontconfig setup.
  copy_dir /etc/fonts /etc/fonts
  copy_dir /usr/share/mime /usr/share/mime
  copy_dir /usr/share/icons/hicolor /usr/share/icons/hicolor
  copy_dir /usr/share/wayland-protocols /usr/share/wayland-protocols
  copy_dir /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0 /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0
  copy_dir /usr/lib/x86_64-linux-gnu/gio /usr/lib/x86_64-linux-gnu/gio
  copy_dir /usr/lib/x86_64-linux-gnu/gtk-3.0 /usr/lib/x86_64-linux-gnu/gtk-3.0
  copy_dir /usr/share/gtk-3.0 /usr/share/gtk-3.0
  # EGL / GLES / GBM userspace: wlroots loads these at runtime, not via ldd.
  local gl lib
  for gl in /usr/lib/x86_64-linux-gnu/libEGL.so.1 \
    /usr/lib/x86_64-linux-gnu/libEGL_mesa.so.0 \
    /usr/lib/x86_64-linux-gnu/libwayland-egl.so.1 \
    /usr/lib/x86_64-linux-gnu/libGLESv2.so.2 \
    /usr/lib/x86_64-linux-gnu/libGL.so.1 \
    /usr/lib/x86_64-linux-gnu/libgbm.so.1 \
    /usr/lib/x86_64-linux-gnu/libglapi.so.0 \
    /usr/lib/x86_64-linux-gnu/libvulkan.so.1; do
    [ -f "${gl}" ] || continue
    target="${ROOTFS}${gl}"
    if [ ! -f "${target}" ]; then
      mkdir -p "$(dirname "${target}")"
      cp -L "${gl}" "${target}"
    fi
    copy_lib_tree "${gl}"
  done

  local dri
  for dri in /usr/lib/x86_64-linux-gnu/dri/swrast_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/kms_swrast_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/i915_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/radeonsi_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/amdgpu_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/virtio_gpu_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/vmwgfx_dri.so \
    /usr/lib/x86_64-linux-gnu/dri/bochs_dri.so; do
    [ -f "${dri}" ] || continue
    install -Dm0644 "${dri}" "${ROOTFS}${dri}"
    copy_lib_tree "${dri}"
  done
  copy_dir /usr/share/terminfo /usr/share/terminfo
}

# --- kernel -----------------------------------------------------------------

# Directory that holds the kernel modules inside the rootfs. Ubuntu debs use
# usr/lib/modules (merged /usr); a host kernel copy uses lib/modules.
rootfs_module_root() {
  local d
  for d in "${ROOTFS}/lib/modules" "${ROOTFS}/usr/lib/modules"; do
    if [ -d "${d}" ] && [ -n "$(ls -A "${d}" 2>/dev/null)" ]; then
      printf '%s\n' "${d}"
      return 0
    fi
  done
  return 1
}

# Turn a pinned version such as "7.3.9" (or "v7.3.9") into the mainline
# directory name. Prints it, or fails when the value is not a full version.
mainline_dir_for() {
  local want="${1#v}"
  printf '%s' "${want}" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$' || return 1
  printf 'v%s\n' "${want}"
}

# Unpack the Ubuntu mainline linux-image and linux-modules .deb into the rootfs.
# Returns 1 when the download or the layout is not usable, so the caller can
# fall back to the kernel of the build host.
install_mainline_kernel() {
  local want="${MAINLINE_KERNEL:-7.3.9}"
  [ "${want}" = "none" ] && return 1
  command -v dpkg-deb >/dev/null 2>&1 || {
    warn "dpkg-deb is missing; cannot unpack a mainline kernel"
    return 1
  }

  local dir listing base image_deb modules_deb
  dir="$(mainline_dir_for "${want}")" || {
    warn "MAINLINE_KERNEL must be a full version such as 7.3.9 (got '${want}')"
    return 1
  }

  base="${KERNEL_BASE_URL}/${dir}/amd64"
  listing="$(curl --proto "=https" --proto-redir "=https" -fsSL "${base}/" 2>/dev/null || true)"
  case "${listing}" in
    *linux-image*) ;;
    *)
      base="${KERNEL_BASE_URL}/${dir}"
      listing="$(curl --proto "=https" --proto-redir "=https" -fsSL "${base}/" 2>/dev/null || true)"
      ;;
  esac

  image_deb="$(printf '%s\n' "${listing}" |
    grep -oE 'linux-image-unsigned-[0-9][A-Za-z0-9._~+-]*_amd64\.deb' | head -n1)"
  modules_deb="$(printf '%s\n' "${listing}" |
    grep -oE 'linux-modules-[0-9][A-Za-z0-9._~+-]*_amd64\.deb' | head -n1)"
  if [ -z "${image_deb}" ] || [ -z "${modules_deb}" ]; then
    warn "no kernel .deb in ${base}"
    return 1
  fi

  local debs="${BUILD_DIR}/kernel-debs" name
  mkdir -p "${debs}"
  log "downloading the Ubuntu mainline kernel ${dir}"
  for name in "${image_deb}" "${modules_deb}"; do
    if [ ! -f "${debs}/${name}" ]; then
      curl --proto "=https" --proto-redir "=https" -fL --retry 3 --retry-delay 2 -o "${debs}/${name}" \
        "${base}/${name}" || { warn "download failed: ${name}"; return 1; }
    fi
  done

  # Verify the kernel .debs against the CHECKSUMS file published next to
  # them when it is available; a mismatch means a corrupt or tampered
  # download and must not end up in the ISO.
  local checksums
  checksums="$(curl --proto "=https" --proto-redir "=https" -fsSL "${base}/CHECKSUMS" 2>/dev/null || true)"
  if [ -n "${checksums}" ]; then
    for name in "${image_deb}" "${modules_deb}"; do
      local want
      # CHECKSUMS lists a SHA-1 section before SHA-256; only accept a
      # 64-hex-digit digest so the SHA-1 entry is never picked by mistake.
      want="$(printf '%s\n' "${checksums}" | awk -v n="${name}" 'length($1) == 64 && ($2 == n || $2 == "*" n) {print $1; exit}')"
      if [ -n "${want}" ]; then
        if ! printf '%s  %s\n' "${want}" "${debs}/${name}" | sha256sum -c - >/dev/null 2>&1; then
          warn "SHA-256 mismatch for ${name}; refusing the mainline kernel"
          return 1
        fi
        log "SHA-256 verified for ${name}"
      else
        warn "no CHECKSUMS entry for ${name}"
      fi
    done
  else
    warn "no CHECKSUMS file next to the mainline kernel; cannot verify downloads"
  fi

  for name in "${image_deb}" "${modules_deb}"; do
    dpkg-deb -x "${debs}/${name}" "${ROOTFS}" || {
      warn "cannot unpack ${name}"
      return 1
    }
  done

  # The .deb puts the modules in usr/lib/modules. Make /lib/modules reach them
  # even when the rootfs has a plain /lib directory.
  if [ -d "${ROOTFS}/usr/lib/modules" ] && [ ! -L "${ROOTFS}/lib" ]; then
    rmdir "${ROOTFS}/lib/modules" 2>/dev/null || true
    if [ ! -e "${ROOTFS}/lib/modules" ]; then
      mkdir -p "${ROOTFS}/lib"
      ln -s ../usr/lib/modules "${ROOTFS}/lib/modules"
    fi
  fi

  local modroot version
  modroot="$(rootfs_module_root)" || {
    warn "the mainline kernel has no modules; not usable"
    return 1
  }
  version="$(ls -1 "${modroot}" | head -n1)"
  depmod -b "${ROOTFS}" "${version}" 2>/dev/null || warn "depmod failed for ${version}"
  log "mainline kernel ${version} is in the rootfs (${modroot#${ROOTFS}})"
  return 0
}

# Fallback: use the running kernel of the build host.
install_host_kernel() {
  local version kernel
  version="$(uname -r)"
  [ -d "/lib/modules/${version}" ] || die "no /lib/modules/${version} on this host"

  kernel="$(ls -1 "/boot/vmlinuz-${version}" 2>/dev/null | head -n1 || true)"
  if [ -z "${kernel}" ]; then
    kernel="$(ls -1 /boot/vmlinuz-* 2>/dev/null | head -n1 || true)"
  fi
  [ -n "${kernel}" ] || die "no kernel image in /boot; use MAINLINE_KERNEL or install linux-image-generic"

  cp -L "${kernel}" "${ROOTFS}/boot/vmlinuz-${version}"
  cp -a "/lib/modules/${version}" "${ROOTFS}/lib/modules/" 2>/dev/null || true
}

# Laptop WiFi, GPU and Bluetooth firmware from the build host.
#
# Linux Wi-Fi cards need both the kernel driver module and the matching
# firmware blob at /lib/firmware. The copy below has two passes:
#   1. a broad set of common Wi-Fi/GPU/Bluetooth firmware directories and files;
#   2. every firmware file referenced by wireless, USB-network and Bluetooth
#      kernel modules (read with `modinfo -F firmware`). Pass 2 catches newer
#      cards whose firmware path is not in the fixed list (rt2870.bin, mt7925,
#      rsi, mwifiex, wl12xx, intel/Bluetooth, ...).
# Put one firmware file into the rootfs under its plain name. Ubuntu ships
# firmware compressed (.zst, .xz, .gz); the kernel driver asks for the plain
# name (for example iwlwifi-8265-36.ucode), so compressed copies must be
# decompressed or the driver reports "no suitable firmware found".
copy_firmware_file() {
  local src="$1" rel="$2" dest
  dest="${ROOTFS}/lib/firmware/${rel}"
  [ -e "${dest}" ] && return 0
  [ -e "${src}" ] || return 0
  mkdir -p "$(dirname "${dest}")"
  case "${src}" in
    *.zst)
      if command -v zstd >/dev/null 2>&1 &&
         zstd -d -q -f -o "${dest}" "${src}" 2>/dev/null; then
        return 0
      fi
      ;;
    *.xz)
      if command -v xz >/dev/null 2>&1 && xz -dc "${src}" > "${dest}" 2>/dev/null; then
        return 0
      fi
      ;;
    *.gz)
      if command -v gzip >/dev/null 2>&1 && gzip -dc "${src}" > "${dest}" 2>/dev/null; then
        return 0
      fi
      ;;
  esac
  rm -f "${dest}"
  cp -L "${src}" "${dest}" 2>/dev/null || true
}

install_firmware() {
  local fwroot="/lib/firmware"
  [ -d "${fwroot}" ] || fwroot="/usr/lib/firmware"
  mkdir -p "${ROOTFS}/lib/firmware"
  local fw fwdir base
  for fwdir in iwlwifi-*.ucode iwlwifi*.ucode amdgpu i915 xe intel rtw88 rtw89 \
    ath10k ath11k ath12k ath6k ath9k_htc brcm mrvl qca qcom mediatek mt76 \
    rtlwifi rtl_nic rtl8188efw.bin rtl8192e* rtl8712u.bin rtl8762* rtl8821* \
    rt2870.bin rt3070.bin rt73.bin ar9170.fw zd1211* carl9170* rsi mwifiex* \
    wilc* wl1271-nvs.bin wl18xx-conf.bin wl1251* wl12xx* libertas ti-connectivity \
    regulatory.db regulatory.db.p7s; do
    for fw in "${fwroot}"/${fwdir} \
      "${fwroot}"/${fwdir}.zst "${fwroot}"/${fwdir}.xz "${fwroot}"/${fwdir}.gz; do
      [ -e "${fw}" ] || continue
      if [ -d "${fw}" ]; then
        cp -a "${fw}" "${ROOTFS}/lib/firmware/" 2>/dev/null || true
      else
        base="$(basename "${fw}")"
        base="${base%.zst}"; base="${base%.xz}"; base="${base%.gz}"
        copy_firmware_file "${fw}" "${base}"
      fi
    done
  done

  # Pass 2: firmware requested by the installed kernel's network modules.
  local modroot version modfw
  if modroot="$(rootfs_module_root)" && command -v modinfo >/dev/null 2>&1; then
    version="$(ls -1 "${modroot}" | head -n1)"
    while IFS= read -r modfw; do
      [ -n "${modfw}" ] || continue
      case "${modfw}" in
        /*|*' '*) continue ;;
      esac
      [ -e "${ROOTFS}/lib/firmware/${modfw}" ] && continue
      for fw in "${fwroot}/${modfw}" "${fwroot}/${modfw}.zst" \
        "${fwroot}/${modfw}.xz" "${fwroot}/${modfw}.gz"; do
        [ -e "${fw}" ] || continue
        copy_firmware_file "${fw}" "${modfw}"
        break
      done
    done < <(find "${modroot}/${version}" \
        \( -path '*/drivers/net/wireless/*' -o -path '*/drivers/net/usb/*' \
           -o -path '*/drivers/bluetooth/*' \) -name '*.ko*' -print0 2>/dev/null |
      xargs -0 -r -n1 modinfo -F firmware 2>/dev/null | sort -u)
  fi

  # Decompress firmware files inside copied directories (intel/, mediatek/,
  # rtw88/, ...). Plain files stay as they are.
  local f
  while IFS= read -r f; do
    case "${f}" in *.tar.zst) continue ;; esac
    if zstd -d -q -f -o "${f%.zst}" "${f}" 2>/dev/null; then
      rm -f "${f}"
    fi
  done < <(find "${ROOTFS}/lib/firmware" -type f -name '*.zst' 2>/dev/null)
  while IFS= read -r f; do
    if xz -dc "${f}" > "${f%.xz}" 2>/dev/null; then
      rm -f "${f}"
    else
      rm -f "${f%.xz}"
    fi
  done < <(find "${ROOTFS}/lib/firmware" -type f -name '*.xz' 2>/dev/null)
  while IFS= read -r f; do
    if gzip -dc "${f}" > "${f%.gz}" 2>/dev/null; then
      rm -f "${f}"
    else
      rm -f "${f%.gz}"
    fi
  done < <(find "${ROOTFS}/lib/firmware" -type f -name '*.gz' 2>/dev/null)

  local fw_count iwl_count
  fw_count="$(find "${ROOTFS}/lib/firmware" \( -type f -o -type l \) 2>/dev/null | wc -l)"
  iwl_count="$(find "${ROOTFS}/lib/firmware" -maxdepth 1 -name 'iwlwifi-*' 2>/dev/null | wc -l)"
  [ "${fw_count}" -gt 0 ] || warn "no firmware files copied; Wi-Fi and GPU may not work"
  log "firmware ready (${fw_count} files from ${fwroot}, ${iwl_count} Intel Wi-Fi files)"
}

install_kernel() {
  mkdir -p "${ROOTFS}/boot" "${ROOTFS}/lib/modules"
  # Exactly one kernel: the initramfs builder takes the first modules directory.
  rm -rf "${ROOTFS}"/lib/modules/* "${ROOTFS}"/usr/lib/modules/*
  rm -f "${ROOTFS}"/boot/vmlinuz-*

  if install_mainline_kernel; then
    log "kernel source: Ubuntu mainline (${MAINLINE_KERNEL#v})"
  elif [ "${MAINLINE_KERNEL}" = "none" ]; then
    log "kernel source: build host ($(uname -r))"
    install_host_kernel
  else
    # Fail closed: silently shipping the build host's kernel would break
    # the pinned-kernel promise and can publish an untested ISO as success.
    die "pinned mainline kernel ${MAINLINE_KERNEL} could not be installed; set MAINLINE_KERNEL=none to use the host kernel explicitly"
  fi
  install_firmware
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
  cp "${RUST_DIR}/boot/limine.conf" "${ROOTFS}/etc/infinity/limine.conf"

  # The ISO has no distribution udev rule set. Ship the input_id rule so
  # libinput (labwc) can find keyboards, mice and touchpads.
  mkdir -p "${ROOTFS}/etc/udev/rules.d"
  install -Dm0644 "${RUST_DIR}/boot/60-input-id.rules" \
    "${ROOTFS}/etc/udev/rules.d/60-input-id.rules"

  local home="${ROOTFS}/home/live"
  mkdir -p "${home}/.config/labwc" "${home}/.config/infinity-desktop" \
    "${home}/.local/share/Trash/files" "${home}/.local/share/Trash/info" \
    "${home}/Desktop" "${home}/Documents" "${home}/Downloads" "${home}/Pictures"

  # Green "pro Linux" terminal: prompt user@Infinitylinux, green colours.
  mkdir -p "${ROOTFS}/etc/profile.d"
  cat > "${ROOTFS}/etc/profile.d/infinity-shell.sh" <<'SHELLEOF'
# Infinity OS shell look: green prompt and green file colours.
if [ -n "${BASH_VERSION:-}" ]; then
  _inf_g='\[\e[1;32m\]'
  _inf_r='\[\e[0m\]'
  PS1="${_inf_g}\\u@Infinitylinux${_inf_r}:${_inf_g}\\w${_inf_r}\\$ "
  unset _inf_g _inf_r
fi
export LS_COLORS='di=01;32:ln=01;32:ex=01;32:so=01;32:pi=32:*.txt=32:*.md=32:*.conf=32:*.sh=32:*.rs=32:*.py=32:*.json=32:*.toml=32:*.tar=32:*.gz=32:*.zip=32'
alias ls='ls --color=auto'
alias grep='grep --color=auto'
alias ll='ls -lah --color=auto'
alias la='ls -A --color=auto'
alias ip='ip -color=auto'
SHELLEOF
  chmod 0644 "${ROOTFS}/etc/profile.d/infinity-shell.sh"
  cat > "${home}/.bashrc" <<'BASHEOF'
if [ -f /etc/profile.d/infinity-shell.sh ]; then
  . /etc/profile.d/infinity-shell.sh
fi
BASHEOF
  printf '\nif [ -f /etc/profile.d/infinity-shell.sh ]; then . /etc/profile.d/infinity-shell.sh; fi\n' >> "${ROOTFS}/root/.bashrc"

  # labwc configuration template: infinity-session fills in the screen-size
  # placeholders at boot (taskbar strip, popup positions, margin) and writes
  # ~/.config/labwc/rc.xml for the desktop user.
  install -Dm0644 "${RUST_DIR}/desktop/labwc/rc.xml" \
    "${ROOTFS}/usr/share/infinity/labwc/rc.xml"
  # Infinity theme for labwc window decorations, menus and workspace switcher.
  mkdir -p "${ROOTFS}/usr/share/themes/Infinity/labwc"
  install -Dm0644 "${RUST_DIR}/desktop/labwc/themes/Infinity/labwc/themerc" \
    "${ROOTFS}/usr/share/themes/Infinity/labwc/themerc"
  cat > "${home}/.config/labwc/environment" <<'ENVEOF'
XKB_DEFAULT_LAYOUT=us
XCURSOR_SIZE=24
XCURSOR_THEME=Adwaita
ENVEOF
  cat > "${home}/.config/infinity-desktop/settings.conf" <<'SETEOF'
# Infinity OS desktop settings (edited by Infinity Settings)
wallpaper=bloom
accent=cyan
gtk_theme=ZorinBlue-Dark
icon_theme=Zorin
cursor_theme=Adwaita
theme_mode=dark
taskbar_align=center
settings_sidebar_compact=false
timezone=Etc/UTC
language=en_US.UTF-8
keyboard_layout=us
cursor_size=24
natural_scroll=false
tap_click=true
ui_scale=100
camera=true
microphone=true
location=false
SETEOF

  # Default GTK look: Zorin OS Blue Dark theme, Zorin icons, Adwaita cursor.
  local gtk_ini
  gtk_ini='[Settings]
gtk-theme-name=ZorinBlue-Dark
gtk-icon-theme-name=Zorin
gtk-cursor-theme-name=Adwaita
gtk-cursor-theme-size=24
gtk-application-prefer-dark-theme=1
gtk-font-name=DejaVu Sans 10
'
  for ver in 3.0 4.0; do
    mkdir -p "${ROOTFS}/etc/gtk-${ver}" "${home}/.config/gtk-${ver}"
    printf '%s' "${gtk_ini}" > "${ROOTFS}/etc/gtk-${ver}/settings.ini"
    printf '%s' "${gtk_ini}" > "${home}/.config/gtk-${ver}/settings.ini"
  done

  # PolicyKit rule: the live user may install and remove packages and Flatpak
  # apps from Software without a password prompt (live system has no polkit agent).
  mkdir -p "${ROOTFS}/etc/polkit-1/rules.d"
  cat > "${ROOTFS}/etc/polkit-1/rules.d/49-infinity-live.rules" <<'POLKITEOF'
polkit.addRule(function(action, subject) {
    if ((subject.user == "live" || subject.isInGroup("sudo")) &&
        (action.id.indexOf("org.freedesktop.packagekit.") == 0 ||
         action.id.indexOf("org.freedesktop.flatpak.") == 0 ||
         action.id.indexOf("org.freedesktop.NetworkManager.") == 0 ||
         action.id.indexOf("org.freedesktop.UDisks2.") == 0)) {
        return polkit.Result.YES;
    }
});
POLKITEOF

  # Default timezone files; Infinity Settings updates both.
  ln -sf /usr/share/zoneinfo/Etc/UTC "${ROOTFS}/etc/localtime"
  printf 'Etc/UTC\n' > "${ROOTFS}/etc/timezone"
  mkdir -p "${ROOTFS}/etc/infinity"
  printf 'camera=true\nmicrophone=true\nlocation=false\n' > "${ROOTFS}/etc/infinity/privacy.conf"
  # Passwordless sudo for the live user so `sudo apt update|upgrade|install`
  # works from Infinity Terminal and GNOME Software.
  mkdir -p "${ROOTFS}/etc/sudoers.d"
  printf 'live ALL=(ALL) NOPASSWD: ALL\n' > "${ROOTFS}/etc/sudoers.d/live"
  chmod 0440 "${ROOTFS}/etc/sudoers.d/live"

  # NetworkManager keyfile backend for Wi-Fi. The desktop runs as a local live
  # user with no polkit daemon, so polkit auth is disabled.
  mkdir -p "${ROOTFS}/etc/NetworkManager/conf.d" \
    "${ROOTFS}/etc/NetworkManager/system-connections" \
    "${ROOTFS}/var/lib/NetworkManager" "${ROOTFS}/run/NetworkManager"
  chmod 0700 "${ROOTFS}/etc/NetworkManager/system-connections"
  cat > "${ROOTFS}/etc/NetworkManager/NetworkManager.conf" <<'NMEOF'
[main]
plugins=keyfile
auth-polkit=false
dhcp=internal
dns=default

[device]
wifi.scan-rand-mac-address=no
wifi.backend=wpa_supplicant

[keyfile]
unmanaged-devices=none
NMEOF
  # No netplan or systemd-networkd on the live image; keep NM in charge.
  mkdir -p "${ROOTFS}/etc/NetworkManager/conf.d"
  printf '[keyfile]\nunmanaged-devices=none\n' > "${ROOTFS}/etc/NetworkManager/conf.d/90-infinity.conf"

  # Default browser (Brave) and default file manager (Infinity File Manager).
  mkdir -p "${home}/.config" "${ROOTFS}/etc/xdg"
  for mimeapps in "${home}/.config/mimeapps.list" "${ROOTFS}/etc/xdg/mimeapps.list"; do
    cat > "${mimeapps}" <<'MIMEEOF'
[Default Applications]
x-scheme-handler/http=brave-browser.desktop
x-scheme-handler/https=brave-browser.desktop
inode/directory=infinity-file-manager.desktop
x-scheme-handler/file=infinity-file-manager.desktop
text/plain=infinity-notepad.desktop
text/markdown=infinity-notepad.desktop
text/css=infinity-notepad.desktop
text/javascript=infinity-notepad.desktop
text/xml=infinity-notepad.desktop
text/x-python=infinity-notepad.desktop
text/x-shellscript=infinity-notepad.desktop
text/x-rust=infinity-notepad.desktop
text/x-csrc=infinity-notepad.desktop
application/json=infinity-notepad.desktop
application/xml=infinity-notepad.desktop
application/toml=infinity-notepad.desktop
MIMEEOF
  done
  # labwc runs autostart with WAYLAND_DISPLAY set, so GUI apps start only
  # once the compositor is really up.
  cat > "${home}/.config/labwc/autostart" <<'EOF'
# Native Rust desktop: the background (wallpaper, shortcuts) is an
# always-on-bottom window. The taskbar (`infinity-panel`) is started and
# supervised by `/usr/bin/infinity-session` (panel watchdog) once the
# compositor Wayland socket exists. One instance each: a compositor restart
# must not stack two.
if ! pgrep -x infinity-desktop >/dev/null 2>&1; then
  infinity-desktop >>/tmp/infinity-desktop.log 2>&1 < /dev/null &
fi
EOF
  chmod 0755 "${home}/.config/labwc/autostart"

  # The desktop cannot start without the XKB keymap data.
  [ -d "${ROOTFS}/usr/share/X11/xkb/rules" ] ||
    die "xkb keymap data missing from the rootfs (/usr/share/X11/xkb); install xkb-data"
  chown -R 1000:1000 "${home}" 2>/dev/null || true

  mkdir -p "${ROOTFS}/usr/share/wayland-sessions" "${ROOTFS}/usr/share/applications"
  cat > "${ROOTFS}/usr/share/wayland-sessions/infinity.desktop" <<'EOF'
[Desktop Entry]
Name=Infinity OS
Comment=Infinity OS desktop session
Exec=/usr/bin/infinity-session
Type=Application
EOF
  write_desktop_entry "Infinity Terminal" "Integrated multi-tab terminal" "infinity-terminal" "infinity-terminal"
  write_desktop_entry "Infinity File Manager" "File manager" "infinity-file-manager %U" "infinity-file-manager"
  write_desktop_entry "Brave Browser" "Web browser" "brave-browser %U" "brave-browser"
  write_desktop_entry "Infinity Task Manager" "Task manager and performance monitor" "infinity-task-manager" "infinity-task-manager"
  write_desktop_entry "Settings" "System, display, network and privacy settings" "infinity-settings" "infinity-settings"
  write_desktop_entry "Install Infinity OS" "Install Infinity OS to a disk (partitions, user, password, sudo)" "env INFINITY_TERMINAL_SHELL=/usr/bin/infinity-install infinity-terminal" "infinity-installer"
  mkdir -p "${ROOTFS}/usr/share/icons/hicolor/scalable/apps"
  cat > "${ROOTFS}/usr/share/icons/hicolor/scalable/apps/infinity-installer.svg" <<'SVGEOF'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
  <rect x="12" y="12" width="232" height="232" rx="52" fill="#08331b" stroke="#4dff7c" stroke-width="8"/>
  <g stroke="#4dff7c" stroke-width="16" stroke-linecap="round" fill="none">
    <path d="M128 52 v96"/>
    <path d="M90 116 l38 38 38-38"/>
    <path d="M64 176 h128"/>
    <path d="M64 176 v24 h128 v-24"/>
  </g>
</svg>
SVGEOF
  sed -i 's/^Categories=.*/Categories=System;Settings;/' \
    "${ROOTFS}/usr/share/applications/infinity-installer.desktop"
  # GNOME Software (Ubuntu's Software center) is installed by APT and ships its
  # own desktop entry (org.gnome.Software.desktop). No Infinity Store entry.
  write_desktop_entry "Screenshot" "Capture the screen" "infinity-screenshot" "infinity-screenshot"
  sed -i 's/^Categories=.*/Categories=System;Monitor;/' \
    "${ROOTFS}/usr/share/applications/infinity-task-manager.desktop"
  sed -i 's/^Categories=.*/Categories=Settings;System;/' \
    "${ROOTFS}/usr/share/applications/infinity-settings.desktop"
  sed -i 's/^Categories=.*/Categories=Utility;Graphics;/' \
    "${ROOTFS}/usr/share/applications/infinity-screenshot.desktop"
  cat >> "${ROOTFS}/usr/share/applications/infinity-file-manager.desktop" <<'EOF'
MimeType=inode/directory;x-scheme-handler/file;
Categories=System;FileTools;FileManager;
EOF
  sed -i 's/^Categories=.*/Categories=Network;WebBrowser;/' \
    "${ROOTFS}/usr/share/applications/brave-browser.desktop"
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

# Zorin OS GTK themes and icon packs fetched by fetch-upstream-apps.sh.
install_zorin_themes() {
  local themes="${APPS_DIR}/zorin-desktop-themes" icons="${APPS_DIR}/zorin-icon-themes"
  if [ -d "${themes}" ]; then
    log "installing Zorin OS themes into /usr/share/themes"
    mkdir -p "${ROOTFS}/usr/share/themes"
    for d in "${themes}"/Zorin*; do
      [ -d "${d}" ] || continue
      cp -a "${d}" "${ROOTFS}/usr/share/themes/" 2>/dev/null || true
    done
  else
    warn "Zorin desktop themes not found in ${APPS_DIR}"
  fi
  if [ -d "${icons}" ]; then
    log "installing Zorin OS icon packs into /usr/share/icons"
    mkdir -p "${ROOTFS}/usr/share/icons"
    for d in "${icons}"/Zorin*; do
      [ -d "${d}" ] || continue
      cp -a "${d}" "${ROOTFS}/usr/share/icons/" 2>/dev/null || true
    done
  else
    warn "Zorin icon themes not found in ${APPS_DIR}"
  fi
}

install_apps() {
  log "installing the Infinity OS userland"
  local bin="${RUST_DIR}/target/release"
  install_zorin_themes
  rm -f "${ROOTFS}/sbin/init"
  install_binary "${bin}/infinity-init" "/sbin/init"
  install_binary "${bin}/udev-rs" "/sbin/udev-rs"
  # Native Rust desktop shell (egui/eframe): wallpaper, taskbar, Start menu,
  # Wi-Fi panel and the integrated Infinity Terminal.
  install_binary "${bin}/infinity-desktop" "/usr/bin/infinity-desktop"
  # Always-on-top taskbar and popup windows (Start menu, quick settings,
  # network panel, window menu, toast, This PC disk list).
  install_binary "${bin}/infinity-panel" "/usr/bin/infinity-panel"
  # D-Bus notification daemon (org.freedesktop.Notifications) that forwards
  # notifications to the panel toast and quick settings history.
  install_binary "${bin}/infinity-notify" "/usr/bin/infinity-notify"
  # Wayland session lock screen (ext-session-lock-v1 + PAM via libpam0g).
  install_binary "${bin}/infinity-lock" "/usr/bin/infinity-lock"
  # Real compositor-managed terminal window (snap, maximize, Alt+Tab).
  install_binary "${bin}/infinity-terminal" "/usr/bin/infinity-terminal"
  install_binary "${bin}/infinity-settings" "/usr/bin/infinity-settings"
  # Power and idle daemon: battery warnings, lid policy, idle timers.
  install_binary "${bin}/infinity-powerd" "/usr/bin/infinity-powerd"
  # PolicyKit authentication agent: Infinity auth dialog for polkitd.
  install_binary "${bin}/infinity-polkit-agent" "/usr/bin/infinity-polkit-agent"
  # polkitd 127+ can use a systemd socket for its PAM helper; this session has
  # no systemd, so the helper must be setuid root for the agent to authenticate
  # users. The path differs between polkitd builds; fix every one present.
  for helper in /usr/lib/polkit-1/polkit-agent-helper-1 \
                /usr/lib/policykit-1/polkit-agent-helper-1 \
                /usr/libexec/polkit-agent-helper-1; do
    if [ -f "${ROOTFS}${helper}" ]; then
      chroot "${ROOTFS}" chown root:root "$helper" 2>/dev/null || true
      chmod 4755 "${ROOTFS}${helper}"
    fi
  done
  # Setuid power helper: the desktop user has no systemd/logind to power off.
  install_binary "${bin}/infinity-power" "/usr/bin/infinity-power"
  # Only the sudo group may run it. chown clears setuid, so chmod comes last.
  chroot "${ROOTFS}" chown root:sudo /usr/bin/infinity-power
  chmod 4750 "${ROOTFS}/usr/bin/infinity-power"

  # The shell loads the original system icons at runtime (Brave, GNOME
  # Software, Infinity File Manager, Infinity Task Manager). The PNG files
  # compiled into the binary are only a fallback: do not install them under
  # the real icon names, or they hide the original artwork (for example the
  # Brave lion). Only the Notepad icon is installed for other apps/themes.
  install -Dm0644 "${RUST_DIR}/crates/infinity-desktop/assets/notepad.png" \
    "${ROOTFS}/usr/share/icons/hicolor/512x512/apps/infinity-notepad.png"

  # Built-in desktop wallpapers (Settings -> Personalization and the desktop
  # right-click menu switch between them live).
  if [ -d "${RUST_DIR}/crates/infinity-desktop/assets/wallpapers" ]; then
    mkdir -p "${ROOTFS}/usr/share/backgrounds/infinity"
    cp -a "${RUST_DIR}/crates/infinity-desktop/assets/wallpapers/." \
      "${ROOTFS}/usr/share/backgrounds/infinity/"
    chmod 0644 "${ROOTFS}/usr/share/backgrounds/infinity/"*.png 2>/dev/null || true
  fi
  if [ -x /usr/bin/gtk-update-icon-cache ]; then
    gtk-update-icon-cache -f -t "${ROOTFS}/usr/share/icons/hicolor" >/dev/null 2>&1 || true
  fi

  # Screenshot (grim on Wayland), internet time sync and Wi-Fi diagnostics.
  install -Dm0755 "${RUST_DIR}/desktop/infinity-screenshot.sh" \
    "${ROOTFS}/usr/bin/infinity-screenshot"
  install -Dm0755 "${RUST_DIR}/desktop/time-sync.sh" \
    "${ROOTFS}/usr/lib/infinity/time-sync"
  install -Dm0755 "${RUST_DIR}/desktop/infinity-wifi-report.sh" \
    "${ROOTFS}/usr/bin/infinity-wifi-report"
  install -Dm0755 "${RUST_DIR}/desktop/infinity-session.sh" "${ROOTFS}/usr/bin/infinity-session"
  # Disk installer (TUI, started from the desktop icon inside Infinity Terminal).
  install -Dm0755 "${RUST_DIR}/desktop/infinity-install.sh" "${ROOTFS}/usr/bin/infinity-install"

  # Infinity Notepad — lightweight default text editor with GitHub auto-update.
  local np="${APPS_DIR}/infinity-notepad"
  if [ -x "${np}/infinity-notepad" ]; then
    log "including Infinity Notepad ($(cat "${np}/version" 2>/dev/null || echo unknown))"
    rm -rf "${ROOTFS}/opt/infinity-notepad"
    mkdir -p "${ROOTFS}/opt/infinity-notepad" "${ROOTFS}/var/lib/infinity-notepad"
    install_binary "${np}/infinity-notepad" "/opt/infinity-notepad/infinity-notepad"
    printf '%s\n' "$(cat "${np}/version" 2>/dev/null || echo '')" > "${ROOTFS}/opt/infinity-notepad/version"
    # Icon: the new notepad-and-pencil icon installed in install_apps above is
    # used instead of the upstream initials icon ("IN|").
    cat > "${ROOTFS}/usr/lib/infinity/infinity-notepad-update" <<'EOF'
#!/bin/sh
# Update Infinity Notepad to the latest GitHub release when available.
DIR=/opt/infinity-notepad
STATE=/var/lib/infinity-notepad
API=https://api.github.com/repos/zawarbaigofficial/InfinityNotepad/releases/latest
mkdir -p "$STATE" 2>/dev/null || exit 0
now="$(date +%s 2>/dev/null || echo 0)"
last="$(cat "$STATE/last-check" 2>/dev/null || echo 0)"
# Check at most once every 6 hours.
[ "$last" -gt 0 ] 2>/dev/null && [ $((now - last)) -lt 21600 ] && exit 0
mkdir "$STATE/lock" 2>/dev/null || exit 0
trap 'rmdir "$STATE/lock" 2>/dev/null' EXIT
printf '%s\n' "$now" > "$STATE/last-check" 2>/dev/null || true
json="$(curl --proto "=https" --proto-redir "=https" -fsSL --max-time 20 "$API" 2>/dev/null)" || exit 0
[ -n "$json" ] || exit 0
tag="$(printf '%s\n' "$json" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)"
url="$(printf '%s\n' "$json" | grep -o '"browser_download_url"[^,]*[xX]64\.tar\.gz"' | head -n1 | sed 's/.*"\(https[^"]*\)"/\1/')"
[ -n "$tag" ] && [ -n "$url" ] || exit 0
current="$(cat "$DIR/version" 2>/dev/null || echo '')"
[ "$tag" = "$current" ] && exit 0
tmp="$(mktemp -d /tmp/inp-update.XXXXXX)" || exit 0
if ! curl --proto "=https" --proto-redir "=https" -fL --max-time 180 -o "$tmp/app.tar.gz" "$url" 2>/dev/null; then
  rm -rf "$tmp"; exit 0
fi
if ! tar -xzf "$tmp/app.tar.gz" -C "$tmp" >/dev/null 2>&1; then
  rm -rf "$tmp"; exit 0
fi
bin="$(find "$tmp" -type f -name infinity-notepad | head -n1)"
if [ -n "$bin" ]; then
  rm -rf "$DIR.new" "$DIR.old"
  mkdir -p "$DIR.new"
  cp "$bin" "$DIR.new/infinity-notepad"
  chmod 0755 "$DIR.new/infinity-notepad"
  printf '%s\n' "$tag" > "$DIR.new/version"
  if mv "$DIR" "$DIR.old" && mv "$DIR.new" "$DIR"; then
    rm -rf "$DIR.old"
  else
    mv "$DIR.old" "$DIR" 2>/dev/null || true
  fi
fi
rm -rf "$tmp"
EOF
    chmod 0755 "${ROOTFS}/usr/lib/infinity/infinity-notepad-update"
    cat > "${ROOTFS}/usr/bin/infinity-notepad" <<'EOF'
#!/bin/sh
# Infinity Notepad: update in the background, then start the text editor.
if [ -x /usr/lib/infinity/infinity-notepad-update ]; then
  /usr/lib/infinity/infinity-notepad-update >/tmp/infinity-notepad-update.log 2>&1 < /dev/null &
fi
exec /opt/infinity-notepad/infinity-notepad "$@"
EOF
    chmod 0755 "${ROOTFS}/usr/bin/infinity-notepad"
    chown -R 1000:1000 "${ROOTFS}/opt/infinity-notepad" "${ROOTFS}/var/lib/infinity-notepad" 2>/dev/null || true

    # Register Infinity Notepad as the default handler for text files.
    cat > "${ROOTFS}/usr/share/applications/infinity-notepad.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Infinity Notepad
GenericName=Text Editor
Comment=Lightweight text and code editor for Infinity OS
Exec=infinity-notepad %F
Icon=infinity-notepad
Terminal=false
Categories=Utility;TextEditor;Development;
Keywords=editor;text;code;notepad;infinity;
MimeType=text/plain;text/markdown;text/html;text/css;text/xml;text/javascript;text/x-csrc;text/x-chdr;text/x-c++src;text/x-c++hdr;text/x-java;text/x-python;text/x-rust;text/x-go;text/x-shellscript;text/x-makefile;text/x-ruby;text/x-perl;text/x-php;text/x-lua;text/x-yaml;application/json;application/xml;application/javascript;application/x-yaml;application/toml;application/x-shellscript;
StartupWMClass=infinity-notepad
StartupNotify=true
EOF
    update-desktop-database "${ROOTFS}/usr/share/applications" >/dev/null 2>&1 || true
  else
    warn "Infinity Notepad not found in ${APPS_DIR} (run rust-os/scripts/fetch-upstream-apps.sh)"
  fi

  # Infinity File Manager (upstream Rust + Slint app, built by fetch script).
  local fm="${APPS_DIR}/infinity-file-manager"
  if [ -x "${fm}/infinity-file-manager" ]; then
    log "including Infinity File Manager"
    install_binary "${fm}/infinity-file-manager" "/usr/lib/infinity/infinity-file-manager"
    cat > "${ROOTFS}/usr/bin/infinity-file-manager" <<'EOF'
#!/bin/sh
# Slint software renderer works on the Pixman-only live session.
export SLINT_BACKEND="${SLINT_BACKEND:-winit-software}"
exec /usr/lib/infinity/infinity-file-manager "$@"
EOF
    chmod 0755 "${ROOTFS}/usr/bin/infinity-file-manager"
    if [ -f "${fm}/icon.png" ]; then
      install -Dm0644 "${fm}/icon.png" \
        "${ROOTFS}/usr/share/icons/hicolor/256x256/apps/infinity-file-manager.png"
    fi
  else
    warn "Infinity File Manager not found in ${APPS_DIR} (run rust-os/scripts/fetch-upstream-apps.sh)"
  fi

  # Brave Browser (official Debian package extracted by the fetch script).
  local brave="${APPS_DIR}/brave"
  if [ -x "${brave}/opt/brave.com/brave/brave" ]; then
    log "including Brave Browser"
    rm -rf "${ROOTFS}/opt/brave.com"
    mkdir -p "${ROOTFS}/opt/brave.com"
    cp -a "${brave}/opt/brave.com/." "${ROOTFS}/opt/brave.com/"
    chmod 0755 "${ROOTFS}/opt/brave.com/brave/brave" 2>/dev/null || true
    if [ -d "${brave}/usr/share/icons" ]; then
      mkdir -p "${ROOTFS}/usr/share/icons"
      cp -a "${brave}/usr/share/icons/." "${ROOTFS}/usr/share/icons/" 2>/dev/null || true
    fi
    # Copy host shared libraries that Brave needs, ignoring the libraries that
    # are already bundled inside /opt/brave.com/brave.
    local blib
    while IFS= read -r blib; do
      [ -n "${blib}" ] && [ -f "${blib}" ] || continue
      case "${blib}" in
        "${brave}"*|/opt/*) continue ;;
        /usr/lib/*|/lib/*) ;;
        *) continue ;;
      esac
      if [ ! -f "${ROOTFS}${blib}" ]; then
        mkdir -p "$(dirname "${ROOTFS}${blib}")"
        cp -L "${blib}" "${ROOTFS}${blib}"
        copy_lib_tree "${blib}"
      fi
    done < <(ldd "${brave}/opt/brave.com/brave/brave" 2>/dev/null | awk '/=> \//{print $3} /^\t\//{print $1}')
    # Chromium's setuid sandbox helper keeps web content isolated.
    [ -f "${ROOTFS}/opt/brave.com/brave/chrome-sandbox" ] ||
      die "Brave chrome-sandbox helper is missing; refusing to ship an unsandboxed browser"
    chown -R root:root "${ROOTFS}/opt/brave.com"
    chmod 4755 "${ROOTFS}/opt/brave.com/brave/chrome-sandbox"
    cat > "${ROOTFS}/usr/bin/brave-browser" <<'EOF'
#!/bin/sh
# The sandbox stays on (setuid chrome-sandbox helper).
exec /opt/brave.com/brave/brave --no-first-run --password-store=basic "$@"
EOF
    chmod 0755 "${ROOTFS}/usr/bin/brave-browser"
  else
    warn "Brave Browser not found in ${APPS_DIR} (run rust-os/scripts/fetch-upstream-apps.sh)"
  fi

  # Infinity Task Manager (upstream Tauri + Rust app, extracted AppImage).
  local itm="${APPS_DIR}/infinity-task-manager"
  if [ -x "${itm}/AppRun" ] || [ -x "${itm}/usr/bin/infinity-task-manager" ]; then
    log "including Infinity Task Manager"
    rm -rf "${ROOTFS}/opt/infinity-task-manager"
    mkdir -p "${ROOTFS}/opt/infinity-task-manager"
    cp -aL "${itm}/." "${ROOTFS}/opt/infinity-task-manager/"
    chmod 0755 "${ROOTFS}/opt/infinity-task-manager/AppRun" 2>/dev/null || true
    if [ -d "${ROOTFS}/opt/infinity-task-manager/usr/share/icons" ]; then
      mkdir -p "${ROOTFS}/usr/share/icons"
      cp -a "${ROOTFS}/opt/infinity-task-manager/usr/share/icons/." "${ROOTFS}/usr/share/icons/" 2>/dev/null || true
    fi
    if [ -d "${ROOTFS}/opt/infinity-task-manager/share/icons" ]; then
      mkdir -p "${ROOTFS}/usr/share/icons"
      cp -a "${ROOTFS}/opt/infinity-task-manager/share/icons/." "${ROOTFS}/usr/share/icons/" 2>/dev/null || true
    fi
    # The AppDir icon name differs from the desktop entry icon name; install
    # an alias so the taskbar and desktop shortcut show the real app icon.
    for itm_icon in "${itm}/io.github.zawarbaigofficial.InfinityTaskManager.svg" \
                    "${itm}/.DirIcon"; do
      if [ -f "${itm_icon}" ]; then
        install -Dm0644 "${itm_icon}" \
          "${ROOTFS}/usr/share/icons/hicolor/scalable/apps/infinity-task-manager.svg"
        break
      fi
    done
    [ -f "${itm}/version" ] && cp "${itm}/version" "${ROOTFS}/opt/infinity-task-manager/version"

    # Auto-update helper: checks the latest GitHub release and replaces the
    # extracted AppDir when a newer version exists. Runs in the background.
    cat > "${ROOTFS}/usr/lib/infinity/infinity-task-manager-update" <<'EOF'
#!/bin/sh
# Update Infinity Task Manager to the latest GitHub release when available.
DIR=/opt/infinity-task-manager
STATE=/var/lib/infinity-task-manager
API=https://api.github.com/repos/zawarbaigofficial/Infinity-Task-Manager/releases/latest
mkdir -p "$STATE" 2>/dev/null || exit 0
now="$(date +%s 2>/dev/null || echo 0)"
last="$(cat "$STATE/last-check" 2>/dev/null || echo 0)"
# Check at most once every 6 hours.
[ "$last" -gt 0 ] 2>/dev/null && [ $((now - last)) -lt 21600 ] && exit 0
mkdir "$STATE/lock" 2>/dev/null || exit 0
trap 'rmdir "$STATE/lock" 2>/dev/null' EXIT
printf '%s\n' "$now" > "$STATE/last-check" 2>/dev/null || true
json="$(curl --proto "=https" --proto-redir "=https" -fsSL --max-time 20 "$API" 2>/dev/null)" || exit 0
[ -n "$json" ] || exit 0
tag="$(printf '%s\n' "$json" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)"
url="$(printf '%s\n' "$json" | grep -o '"browser_download_url"[^,]*x86_64\.AppImage"' | head -n1 | sed 's/.*"\(https[^"]*\)"/\1/')"
[ -n "$tag" ] && [ -n "$url" ] || exit 0
current="$(cat "$DIR/version" 2>/dev/null || echo '')"
[ "$tag" = "$current" ] && exit 0
tmp="$(mktemp -d /tmp/itm-update.XXXXXX)" || exit 0
if ! curl --proto "=https" --proto-redir "=https" -fL --max-time 240 -o "$tmp/app.AppImage" "$url" 2>/dev/null; then
  rm -rf "$tmp"; exit 0
fi
chmod +x "$tmp/app.AppImage"
if ! ( cd "$tmp" && ./app.AppImage --appimage-extract >/dev/null 2>&1 ); then
  rm -rf "$tmp"; exit 0
fi
if [ -d "$tmp/squashfs-root/usr" ] || [ -x "$tmp/squashfs-root/AppRun" ]; then
  printf '%s\n' "$tag" > "$tmp/squashfs-root/version"
  rm -rf "$DIR.new" "$DIR.old"
  if cp -aL "$tmp/squashfs-root" "$DIR.new"; then
    if mv "$DIR" "$DIR.old" && mv "$DIR.new" "$DIR"; then
      rm -rf "$DIR.old"
    else
      mv "$DIR.old" "$DIR" 2>/dev/null || true
    fi
  fi
fi
rm -rf "$tmp"
EOF
    chmod 0755 "${ROOTFS}/usr/lib/infinity/infinity-task-manager-update"

    cat > "${ROOTFS}/usr/bin/infinity-task-manager" <<'EOF'
#!/bin/sh
# Infinity Task Manager (AppDir). WebKitGTK needs the DMA-BUF renderer off on
# the Pixman-only live session. Update in the background, then start.
export APPDIR=/opt/infinity-task-manager
export WEBKIT_DISABLE_DMABUF_RENDERER=1
export WEBKIT_DISABLE_COMPOSITING_MODE=1
if [ -x /usr/lib/infinity/infinity-task-manager-update ]; then
  /usr/lib/infinity/infinity-task-manager-update >/tmp/infinity-task-manager-update.log 2>&1 < /dev/null &
fi
if [ -x "${APPDIR}/AppRun" ]; then
  exec "${APPDIR}/AppRun" "$@"
fi
exec "${APPDIR}/usr/bin/infinity-task-manager" "$@"
EOF
    chmod 0755 "${ROOTFS}/usr/bin/infinity-task-manager"
    chown -R 1000:1000 "${ROOTFS}/opt/infinity-task-manager" "${ROOTFS}/var/lib/infinity-task-manager" 2>/dev/null || true
  else
    warn "Infinity Task Manager not found in ${APPS_DIR} (run rust-os/scripts/fetch-upstream-apps.sh)"
  fi
}

build_initramfs() {
  local version busybox modroot
  modroot="$(rootfs_module_root)" || die "no kernel modules in the rootfs"
  version="$(ls -1 "${modroot}" | head -n1)"
  log "building the initramfs for kernel ${version}"

  rm -rf "${INITRAMFS_DIR}"
  mkdir -p "${INITRAMFS_DIR}"/{bin,lib/modules,proc,sys,dev,run,tmp,mnt,newroot}

  busybox="$(command -v busybox 2>/dev/null || true)"
  [ -n "${busybox}" ] || die "busybox not found (install busybox-static)"
  cp -L "${busybox}" "${INITRAMFS_DIR}/bin/busybox"
  local applet
  for applet in sh mount umount mkdir modprobe insmod sleep switch_root cat ls \
    dmesg echo lsmod blkid losetup tr head find; do
    ln -sf /bin/busybox "${INITRAMFS_DIR}/bin/${applet}"
  done

  local wanted=(squashfs overlay loop zram lz4 zstd sd_mod sr_mod cdrom isofs \
    udf nls_base nls_cp437 nls_iso8859-1 nls_utf8 nls_cp850 usb-storage uas xhci-hcd \
    xhci-pci ehci-hcd ehci-pci ahci nvme nvme-core virtio_blk virtio_pci \
    virtio_scsi virtio ext4 jbd2 mbcache vfat fat exfat usbhid hid hid-generic \
    drm drm_kms_helper serio i8042 atkbd psmouse evdev hid_multitouch \
    i2c-hid i2c-hid-acpi i915 simpledrm virtio-gpu bochs)
  local list="${BUILD_DIR}/initramfs-modules.txt"
  : > "${list}"
  local name
  for name in "${wanted[@]}"; do
    # The modules come from the rootfs, so the module set matches the kernel.
    modprobe -d "${ROOTFS}" -S "${version}" --show-depends "${name}" 2>/dev/null |
      awk '/^insmod / {print $2}' >> "${list}" || true
  done
  sort -u -o "${list}" "${list}"

  local copied=0 modpath src rel target
  while IFS= read -r modpath; do
    [ -n "${modpath}" ] || continue
    src="${modpath}"
    [ -f "${src}" ] || src="${ROOTFS}${modpath}"
    [ -f "${src}" ] || continue
    rel="${src#${ROOTFS}}"
    rel="${rel#/usr/lib/modules/${version}/}"
    rel="${rel#/lib/modules/${version}/}"
    case "${rel}" in
      *.zst) rel="${rel%.zst}" ;;
      *.xz) rel="${rel%.xz}" ;;
      *.gz) rel="${rel%.gz}" ;;
    esac
    target="${INITRAMFS_DIR}/lib/modules/${version}/${rel}"
    mkdir -p "$(dirname "${target}")"
    case "${src}" in
      *.zst) zstd -d -q -f -o "${target}" "${src}" ;;
      *.xz) xz -dc "${src}" > "${target}" ;;
      *.gz) gzip -dc "${src}" > "${target}" ;;
      *) cp -L "${src}" "${target}" ;;
    esac
    copied=$((copied + 1))
  done < "${list}"

  cp "${modroot}/${version}/modules.builtin" "${INITRAMFS_DIR}/lib/modules/${version}/" 2>/dev/null || true
  cp "${modroot}/${version}/modules.order" "${INITRAMFS_DIR}/lib/modules/${version}/" 2>/dev/null || true
  [ "${copied}" -gt 0 ] || warn "no kernel modules in the initramfs; the ISO may not find its live medium"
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
  assert_no_rootfs_mounts
  rm -rf "${ISO_ROOT}"
  mkdir -p "${ISO_ROOT}/boot/limine" "${ISO_ROOT}/EFI/BOOT" "${ISO_ROOT}/LiveOS"

  local kernel
  kernel="$(ls -1 "${ROOTFS}"/boot/vmlinuz-* | head -n1)"
  cp "${kernel}" "${ISO_ROOT}/boot/vmlinuz"
  build_initramfs

  # The live user needs real setuid root for sudo and the power helper.
  # Some copy/unpack steps can drop the setuid bit or the owner, so enforce
  # both right before packing. mksquashfs keeps file ownership and setuid bits
  # when it runs as root and is not given -all-root or -no-xattrs; this build
  # uses neither.
  for setuid_bin in /usr/bin/sudo /usr/bin/infinity-power; do
    if [ -f "${ROOTFS}${setuid_bin}" ]; then
      chroot "${ROOTFS}" chown root:root "${setuid_bin}" 2>/dev/null ||
        chown 0:0 "${ROOTFS}${setuid_bin}"
      chmod 4755 "${ROOTFS}${setuid_bin}"
    fi
  done

  log "packing the squashfs root image"
  mksquashfs "${ROOTFS}" "${ISO_ROOT}/LiveOS/squashfs.img" \
    -comp zstd -Xcompression-level 7 -processors "$(nproc)" -noappend -quiet

  fetch_limine
  # Limine 8.x reads limine.conf (new format). limine.cfg would be parsed as the
  # old format and fail with "config file contains no valid entries".
  cp "${RUST_DIR}/boot/limine.conf" "${ISO_ROOT}/boot/limine/limine.conf"
  cp "${RUST_DIR}/boot/limine.conf" "${ISO_ROOT}/EFI/BOOT/limine.conf"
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
  install_rootfs_packages
  install_runtime
  install_kernel
  install_apps
  configure_rootfs
  build_iso
  log "qemu: qemu-system-x86_64 -enable-kvm -m 4G -bios /usr/share/ovmf/OVMF.fd -cdrom ${ISO_NAME}"
  log "usb:  sudo dd if=${ISO_NAME} of=/dev/sdX bs=4M status=progress oflag=sync"
}

main "$@"
