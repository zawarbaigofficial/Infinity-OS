#!/usr/bin/env bash
# Fetches the upstream applications that Infinity OS packages into the live image.
#
#  * Mission Center (task manager + resource viewer) — GitLab, GTK4/libadwaita.
#    The official portable AppImage is extracted, so no GTK 4.22 toolchain is
#    needed on the build machine.
#  * rustyfiles (file manager) — GitHub. Upstream targets Windows and macOS
#    (Win32/COM + GPUI), so it is cloned for reference only; the Ubuntu build
#    uses the Infinity OS CrateFiles crate, which follows the same model.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APPS_DIR="${APPS_DIR:-${ROOT_DIR}/build/apps}"
VENDOR_DIR="${ROOT_DIR}/rust-os/vendor"

log() { printf '[apps] %s\n' "$*"; }

fetch_mission_center() {
  local dest="${APPS_DIR}/mission-center"
  if [ -d "${dest}" ]; then
    log "Mission Center already present in ${dest}"
    return 0
  fi

  log "asking GitLab for the latest Mission Center release"
  local url=""
  if command -v jq >/dev/null 2>&1; then
    url="$(curl -fsSL 'https://gitlab.com/api/v4/projects/mission-center-devs%2Fmission-center/releases?per_page=5' \
      | jq -r '[.[].assets.links[]? | .direct_asset_url] | map(select(test("x86_64.*\\.AppImage$"; "i"))) | .[0] // empty' \
      | head -n 1)"
  fi

  if [ -z "${url}" ] || [ "${url}" = "null" ]; then
    log "no AppImage asset found in the releases API; skipping Mission Center"
    return 0
  fi

  log "downloading ${url}"
  local tmp="${APPS_DIR}/mission-center.AppImage"
  mkdir -p "${APPS_DIR}"
  if ! curl -fL --retry 3 -o "${tmp}" "${url}"; then
    log "download failed; skipping Mission Center"
    return 0
  fi
  chmod +x "${tmp}"

  local work="${APPS_DIR}/mc-extract"
  rm -rf "${work}" "${dest}"
  mkdir -p "${work}"
  (
    cd "${work}"
    "${APPS_DIR}/mission-center.AppImage" --appimage-extract >/dev/null 2>&1
  ) || {
    log "AppImage extraction failed; skipping Mission Center"
    return 0
  }

  if [ -d "${work}/squashfs-root" ]; then
    mv "${work}/squashfs-root" "${dest}"
    log "Mission Center extracted to ${dest}"
  else
    log "unexpected AppImage layout; skipping Mission Center"
  fi
  rm -rf "${work}" "${tmp}"
}

fetch_rustyfiles_reference() {
  # Reference clone only: this tree never enters the ISO build.
  local dest="${VENDOR_DIR}/rustyfiles"
  mkdir -p "${VENDOR_DIR}"
  if [ -d "${dest}/.git" ]; then
    log "rustyfiles reference clone already present"
    return 0
  fi
  log "cloning rustyfiles for reference (not built: Windows/macOS only)"
  rm -rf "${dest}"
  git clone --depth 1 --filter=blob:none --sparse \
    https://github.com/gelenmedya/rustyfiles.git "${dest}" >/dev/null 2>&1 || {
    log "rustyfiles clone failed; continuing"
    return 0
  }
  (cd "${dest}" && git sparse-checkout set crates/rf-core README.md >/dev/null 2>&1) || true
}

fetch_mission_center
fetch_rustyfiles_reference
log "done"
