#!/usr/bin/env bash
# Fetches the upstream applications that Infinity OS packages into the live image.
#
#  * Mission Center (task manager + resource viewer) — GitLab, GTK4/libadwaita.
#    The official portable AppImage is extracted, so the build machine needs no
#    GTK 4.22 toolchain.
#  * rustyfiles (file manager) — GitHub. Upstream targets Windows and macOS
#    (Win32/COM + GPUI), so it is cloned for reference only; the image uses the
#    Infinity OS CrateFiles crate, which follows the same model.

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

fetch_rustyfiles_reference() {
  local dest="${ROOT_DIR}/rust-os/vendor/rustyfiles"
  if [ -d "${dest}/.git" ]; then
    log "rustyfiles reference clone already present"
    return 0
  fi
  mkdir -p "$(dirname "${dest}")"
  log "cloning rustyfiles for reference (not built: Windows/macOS only)"
  git clone --depth 1 --filter=blob:none --sparse \
    https://github.com/gelenmedya/rustyfiles.git "${dest}" >/dev/null 2>&1 || {
    log "rustyfiles clone failed; continuing"
    return 0
  }
  ( cd "${dest}" && git sparse-checkout set crates/rf-core README.md >/dev/null 2>&1 ) || true
}

fetch_mission_center
fetch_rustyfiles_reference
log "done"
