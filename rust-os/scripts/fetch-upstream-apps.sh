#!/usr/bin/env bash
# Fetches the upstream applications that Infinity OS packages into the live image.
#
#  * Mission Center (task manager + resource viewer) — GitLab, GTK4/libadwaita.
#    The official portable AppImage is extracted, so the build machine needs no
#    GTK 4.22 toolchain.
#  * Infinity File Manager — built from the upstream Rust + Slint repository:
#    https://github.com/zawarbaigofficial/Infinity-File-Manager
#  * Brave Browser — extracted from the official Debian package. Brave is the
#    default web browser in the live image.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APPS_DIR="${APPS_DIR:-${ROOT_DIR}/build/apps}"

log() { printf '[apps] %s\n' "$*"; }

appimage_url() {
  curl -fsSL 'https://gitlab.com/api/v4/projects/mission-center-devs%2Fmission-center/releases?per_page=5' |
    python3 -c '
import json, sys
try:
    releases = json.load(sys.stdin)
except Exception:
    sys.exit(0)
for release in releases:
    for link in release.get("assets", {}).get("links", []):
        url = link.get("url") or link.get("direct_asset_url") or ""
        if url.lower().endswith(".appimage") and "x86_64" in url.lower():
            print(url)
            raise SystemExit
'
}

fetch_mission_center() {
  local dest="${APPS_DIR}/mission-center"
  if [ -d "${dest}/usr" ] || [ -x "${dest}/AppRun" ]; then
    log "Mission Center already present"
    return 0
  fi

  local url
  url="$(appimage_url || true)"
  if [ -z "${url}" ]; then
    log "no x86_64 AppImage in the Mission Center releases; skipping"
    return 0
  fi

  mkdir -p "${APPS_DIR}"
  local appimage="${APPS_DIR}/mission-center.AppImage" work="${APPS_DIR}/mc-extract"
  log "downloading ${url}"
  if ! curl -fL --retry 3 --retry-delay 2 -o "${appimage}" "${url}"; then
    log "download failed; skipping Mission Center"
    return 0
  fi
  chmod +x "${appimage}"

  rm -rf "${work}" "${dest}"
  mkdir -p "${work}"
  if ! ( cd "${work}" && "${appimage}" --appimage-extract >/dev/null 2>&1 ); then
    log "AppImage extraction failed; skipping Mission Center"
    return 0
  fi

  if [ -d "${work}/squashfs-root" ]; then
    # squashfs-root can be a symlink to ./AppDir, so copy with dereference.
    mkdir -p "${dest}"
    cp -aL "${work}/squashfs-root/." "${dest}/"
    chmod 0755 "${dest}/AppRun" 2>/dev/null || true
    log "Mission Center ready in ${dest}"
  else
    log "unexpected AppImage layout; skipping Mission Center"
  fi
  rm -rf "${work}" "${appimage}"
}

fetch_infinity_file_manager() {
  local dest="${APPS_DIR}/infinity-file-manager"
  local src="${APPS_DIR}/src/infinity-file-manager"
  if [ -x "${dest}/infinity-file-manager" ]; then
    log "Infinity File Manager already built"
    return 0
  fi

  local repo="https://github.com/zawarbaigofficial/Infinity-File-Manager.git"
  rm -rf "${src}"
  mkdir -p "${APPS_DIR}/src"
  log "cloning Infinity File Manager from GitHub"
  if ! git clone --depth 1 "${repo}" "${src}"; then
    log "clone failed; skipping Infinity File Manager"
    return 0
  fi

  local target="${APPS_DIR}/infinity-file-manager-target"
  log "building Infinity File Manager (Rust + Slint)"
  if ! ( cd "${src}" && CARGO_TARGET_DIR="${target}" cargo build --release ); then
    log "Infinity File Manager build failed; skipping"
    return 0
  fi

  mkdir -p "${dest}"
  local bin="${target}/release/infinity-file-manager"
  if [ ! -x "${bin}" ]; then
    log "built binary not found; skipping Infinity File Manager"
    return 0
  fi
  cp "${bin}" "${dest}/infinity-file-manager"
  chmod 0755 "${dest}/infinity-file-manager"
  if [ -f "${src}/Icon/icon.png" ]; then
    cp "${src}/Icon/icon.png" "${dest}/icon.png"
  fi
  log "Infinity File Manager ready in ${dest}"
}

fetch_brave() {
  local dest="${APPS_DIR}/brave"
  if [ -x "${dest}/opt/brave.com/brave/brave" ]; then
    log "Brave Browser already present"
    return 0
  fi

  local base="https://brave-browser-apt-release.s3.brave.com"
  local packages="${APPS_DIR}/brave-Packages"
  mkdir -p "${APPS_DIR}"
  log "looking up the Brave Browser Debian package"
  if ! curl -fsSL --retry 3 --retry-delay 2 -o "${packages}" \
      "${base}/dists/stable/main/binary-amd64/Packages"; then
    log "cannot read the Brave package index; skipping Brave Browser"
    return 0
  fi
  local filename
  filename="$(awk '/^Package: brave-browser$/{p=1} p&&/^Filename:/{print $2; exit}' "${packages}")"
  rm -f "${packages}"
  if [ -z "${filename}" ]; then
    log "no brave-browser package in the Brave index; skipping Brave Browser"
    return 0
  fi

  local deb="${APPS_DIR}/brave-browser.deb"
  local work="${APPS_DIR}/brave-extract"
  log "downloading ${base}/${filename}"
  if ! curl -fL --retry 3 --retry-delay 2 -o "${deb}" "${base}/${filename}"; then
    log "Brave download failed; skipping Brave Browser"
    return 0
  fi

  rm -rf "${work}" "${dest}"
  mkdir -p "${work}"
  if ! dpkg-deb -x "${deb}" "${work}"; then
    log "cannot unpack the Brave package; skipping Brave Browser"
    rm -rf "${work}" "${deb}"
    return 0
  fi
  mkdir -p "${dest}"
  if [ -d "${work}/opt/brave.com" ]; then
    cp -a "${work}/opt" "${dest}/"
  fi
  if [ -d "${work}/usr/share" ]; then
    mkdir -p "${dest}/usr"
    cp -a "${work}/usr/share" "${dest}/usr/"
  fi
  rm -rf "${work}" "${deb}"
  if [ -x "${dest}/opt/brave.com/brave/brave" ]; then
    log "Brave Browser ready in ${dest}"
  else
    log "unexpected Brave package layout; skipping Brave Browser"
    rm -rf "${dest}"
  fi
}

fetch_mission_center
fetch_infinity_file_manager
fetch_brave
log "done"
