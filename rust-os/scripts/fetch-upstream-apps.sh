#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Fetches the upstream applications that Infinity OS packages into the live image.
#
#  * Infinity Task Manager — the default system monitor (Tauri + Rust):
#    https://github.com/zawarbaigofficial/Infinity-Task-Manager
#    The latest release AppImage is extracted, so the build machine needs no
#    webkit2gtk toolchain. The image also carries an auto-update script.
#  * Infinity File Manager — built from the upstream Rust + Slint repository:
#    https://github.com/zawarbaigofficial/Infinity-File-Manager
#  * Brave Browser — extracted from the official Debian package. Brave is the
#    default web browser in the live image.
#  * Infinity Notepad — the latest x64 release archive, the default text editor.
#  * Zorin OS themes and icon packs from github.com/ZorinOS for the GTK look.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APPS_DIR="${APPS_DIR:-${ROOT_DIR}/build/apps}"

log() { printf '[apps] %s\n' "$*"; }

# GitHub API GET with optional token auth (avoids shared-runner rate limits).
github_api_get() {
  local url="$1"
  if [ -n "${GITHUB_TOKEN:-}" ]; then
    curl --proto "=https" --proto-redir "=https" -fsSL --retry 3 --retry-delay 2 \
      -H "Authorization: Bearer ${GITHUB_TOKEN}" \
      -H "Accept: application/vnd.github+json" "${url}"
  else
    curl --proto "=https" --proto-redir "=https" -fsSL --retry 3 --retry-delay 2 "${url}"
  fi
}

# The tag of the latest GitHub release of a repository (for the direct asset
# fallback when the API is rate limited). Prints an empty string on failure.
latest_release_tag() {
  local repo="$1" effective
  effective="$(curl --proto "=https" --proto-redir "=https" -fsSL --retry 3 --retry-delay 2 \
    -o /dev/null -w '%{url_effective}' \
    "https://github.com/${repo}/releases/latest" 2>/dev/null || true)"
  printf '%s\n' "${effective##*/}"
}

# Verify a downloaded file against an expected SHA-256 hex digest when the
# source publishes one (GitHub asset digest / Brave package index). A
# mismatch means the download is corrupt or tampered with: refuse it.
verify_sha256() {
  local file="$1" expected="$2" name="$3"
  expected="${expected#sha256:}"
  if [ -z "${expected}" ]; then
    log "warning: no SHA-256 published for ${name}; cannot verify download"
    return 0
  fi
  if printf '%s  %s\n' "${expected}" "${file}" | sha256sum -c - >/dev/null 2>&1; then
    log "SHA-256 verified for ${name}"
    return 0
  fi
  log "SHA-256 mismatch for ${name}; refusing the download"
  return 1
}

fetch_infinity_task_manager() {
  local dest="${APPS_DIR}/infinity-task-manager"
  local repo="https://github.com/zawarbaigofficial/Infinity-Task-Manager"
  if [ -x "${dest}/AppRun" ] || [ -x "${dest}/usr/bin/infinity-task-manager" ]; then
    log "Infinity Task Manager already present"
    return 0
  fi

  local release tag url digest
  release="$(github_api_get \
    "https://api.github.com/repos/zawarbaigofficial/Infinity-Task-Manager/releases/latest" || true)"
  tag="$(printf '%s\n' "${release}" |
    python3 -c 'import json,sys
try: print(json.load(sys.stdin).get("tag_name",""))
except Exception: pass' || true)"
  url="$(printf '%s\n' "${release}" |
    python3 -c 'import json,sys
try:
  for a in json.load(sys.stdin).get("assets", []):
    n=a.get("name","")
    if n.lower().endswith(".appimage") and "x86_64" in n.lower():
      print(a.get("browser_download_url","")); break
except Exception: pass' || true)"
  digest="$(printf '%s\n' "${release}" |
    python3 -c 'import json,sys
try:
  for a in json.load(sys.stdin).get("assets", []):
    n=a.get("name","")
    if n.lower().endswith(".appimage") and "x86_64" in n.lower():
      print(a.get("digest","") or ""); break
except Exception: pass' || true)"
  if [ -z "${url}" ]; then
    # API rate limit or outage: use the rolling latest-release asset URL.
    url="https://github.com/zawarbaigofficial/Infinity-Task-Manager/releases/latest/download/Infinity-Task-Manager-x86_64.AppImage"
    [ -n "${tag}" ] || tag="$(latest_release_tag zawarbaigofficial/Infinity-Task-Manager)"
    digest=""
  fi
  case "${url}" in
    https://github.com/zawarbaigofficial/Infinity-Task-Manager/releases/download/*) ;;
    *)
      log "no trusted x86_64 AppImage URL in the Infinity Task Manager releases; skipping"
      return 0
      ;;
  esac

  mkdir -p "${APPS_DIR}"
  local appimage="${APPS_DIR}/infinity-task-manager.AppImage" work="${APPS_DIR}/itm-extract"
  log "downloading Infinity Task Manager ${tag} (${url})"
  if ! curl --proto "=https" --proto-redir "=https" -fL --retry 3 --retry-delay 2 -o "${appimage}" "${url}"; then
    log "download failed; skipping Infinity Task Manager"
    return 0
  fi
  if ! verify_sha256 "${appimage}" "${digest:-}" "Infinity Task Manager"; then
    rm -f "${appimage}"
    return 0
  fi
  chmod +x "${appimage}"

  rm -rf "${work}" "${dest}"
  mkdir -p "${work}"
  if ! ( cd "${work}" && "${appimage}" --appimage-extract >/dev/null 2>&1 ); then
    log "AppImage extraction failed; skipping Infinity Task Manager"
    return 0
  fi

  # Two layouts exist: the older one has squashfs-root/usr, the newer
  # sharun-based AppDir keeps bin/, lib/ and AppRun at the root.
  if [ -d "${work}/squashfs-root/usr" ] || [ -x "${work}/squashfs-root/AppRun" ]; then
    mkdir -p "${dest}"
    cp -aL "${work}/squashfs-root/." "${dest}/"
    chmod 0755 "${dest}/AppRun" 2>/dev/null || true
    printf '%s\n' "${tag}" > "${dest}/version"
    log "Infinity Task Manager ${tag} ready in ${dest}"
  else
    log "unexpected AppImage layout; skipping Infinity Task Manager"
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
  if ! curl --proto "=https" --proto-redir "=https" -fsSL --retry 3 --retry-delay 2 -o "${packages}" \
      "${base}/dists/stable/main/binary-amd64/Packages"; then
    log "cannot read the Brave package index; skipping Brave Browser"
    return 0
  fi
  local filename sha256
  filename="$(awk '/^Package: brave-browser$/{p=1} p&&/^Filename:/{print $2; exit}' "${packages}")"
  sha256="$(awk '/^Package: brave-browser$/{p=1} p&&/^SHA256:/{print $2; exit}' "${packages}")"
  rm -f "${packages}"
  case "${filename}" in
    pool/*.deb) ;;
    *)
      log "unexpected brave-browser filename in the Brave index; skipping Brave Browser"
      return 0
      ;;
  esac
  case "${filename}" in
    *..*)
      log "unsafe brave-browser filename in the Brave index; skipping Brave Browser"
      return 0
      ;;
  esac

  local deb="${APPS_DIR}/brave-browser.deb"
  local work="${APPS_DIR}/brave-extract"
  log "downloading ${base}/${filename}"
  if ! curl --proto "=https" --proto-redir "=https" -fL --retry 3 --retry-delay 2 -o "${deb}" "${base}/${filename}"; then
    log "Brave download failed; skipping Brave Browser"
    return 0
  fi
  if ! verify_sha256 "${deb}" "${sha256:-}" "Brave Browser"; then
    rm -f "${deb}"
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

# Infinity Notepad — the default lightweight text editor (Rust).
# Downloads the latest x64 release archive and keeps the version tag so the
# in-image auto-updater can compare it with newer GitHub releases.
fetch_infinity_notepad() {
  local dest="${APPS_DIR}/infinity-notepad"
  if [ -x "${dest}/infinity-notepad" ] && [ -f "${dest}/version" ]; then
    log "Infinity Notepad already present ($(cat "${dest}/version"))"
    return 0
  fi

  local release tag url digest
  release="$(github_api_get \
    "https://api.github.com/repos/zawarbaigofficial/InfinityNotepad/releases/latest" || true)"
  tag="$(printf '%s\n' "${release}" |
    python3 -c 'import json,sys
try: print(json.load(sys.stdin).get("tag_name",""))
except Exception: pass' || true)"
  url="$(printf '%s\n' "${release}" |
    python3 -c 'import json,sys
try:
  for a in json.load(sys.stdin).get("assets", []):
    n=a.get("name","").lower()
    if n.endswith(".tar.gz") and ("x64" in n or "amd64" in n):
      print(a.get("browser_download_url","")); break
except Exception: pass' || true)"
  digest="$(printf '%s\n' "${release}" |
    python3 -c 'import json,sys
try:
  for a in json.load(sys.stdin).get("assets", []):
    n=a.get("name","").lower()
    if n.endswith(".tar.gz") and ("x64" in n or "amd64" in n):
      print(a.get("digest","") or ""); break
except Exception: pass' || true)"
  if [ -z "${url}" ]; then
    # API rate limit or outage: use the rolling latest-release asset URL.
    url="https://github.com/zawarbaigofficial/InfinityNotepad/releases/latest/download/InfinityNotepad-linux-x64.tar.gz"
    [ -n "${tag}" ] || tag="$(latest_release_tag zawarbaigofficial/InfinityNotepad)"
    digest=""
  fi
  case "${url}" in
    https://github.com/zawarbaigofficial/InfinityNotepad/releases/download/*) ;;
    *)
      log "no trusted x86_64 archive URL in the InfinityNotepad releases; skipping"
      return 0
      ;;
  esac

  mkdir -p "${APPS_DIR}"
  local tarball="${APPS_DIR}/infinity-notepad.tar.gz" work="${APPS_DIR}/infinity-notepad-extract"
  log "downloading Infinity Notepad ${tag}"
  if ! curl --proto "=https" --proto-redir "=https" -fL --retry 3 --retry-delay 2 -o "${tarball}" "${url}"; then
    log "download failed; skipping Infinity Notepad"
    return 0
  fi
  if ! verify_sha256 "${tarball}" "${digest:-}" "Infinity Notepad"; then
    rm -f "${tarball}"
    return 0
  fi
  rm -rf "${work}" "${dest}"
  mkdir -p "${work}"
  if ! tar --no-same-owner -xzf "${tarball}" -C "${work}"; then
    log "cannot extract Infinity Notepad archive; skipping"
    rm -rf "${work}" "${tarball}"
    return 0
  fi
  local bin
  bin="$(find "${work}" -type f -name infinity-notepad -perm -u+x | head -n1)"
  if [ -z "${bin}" ]; then
    log "unexpected Infinity Notepad archive layout; skipping"
    rm -rf "${work}" "${tarball}"
    return 0
  fi
  mkdir -p "${dest}"
  cp "${bin}" "${dest}/infinity-notepad"
  chmod 0755 "${dest}/infinity-notepad"
  local dir
  dir="$(dirname "${bin}")"
  [ -f "${dir}/infinity-notepad.png" ] && cp "${dir}/infinity-notepad.png" "${dest}/infinity-notepad.png"
  [ -f "${dir}/infinity-notepad.desktop" ] && cp "${dir}/infinity-notepad.desktop" "${dest}/infinity-notepad.desktop"
  printf '%s\n' "${tag}" > "${dest}/version"
  rm -rf "${work}" "${tarball}"
  log "Infinity Notepad ${tag} ready in ${dest}"
}

# Zorin OS themes, icons and cursor data from the Zorin OS GitHub organization.
# These provide the GTK themes and icon packs used by Settings.
fetch_zorin_themes() {
  local themes="${APPS_DIR}/zorin-desktop-themes" icons="${APPS_DIR}/zorin-icon-themes"
  if [ -d "${themes}/.git" ] || [ -d "${themes}/ZorinBlue-Dark" ]; then
    log "Zorin desktop themes already present"
  else
    rm -rf "${themes}"
    log "cloning Zorin OS desktop themes (GTK, shell) from GitHub"
    git clone --depth 1 https://github.com/ZorinOS/zorin-desktop-themes.git "${themes}" \
      || log "Zorin desktop themes clone failed; skipping"
  fi
  if [ -d "${icons}/.git" ] || [ -d "${icons}/Zorin" ]; then
    log "Zorin icon themes already present"
  else
    rm -rf "${icons}"
    log "cloning Zorin OS icon themes from GitHub"
    git clone --depth 1 https://github.com/ZorinOS/zorin-icon-themes.git "${icons}" \
      || log "Zorin icon themes clone failed; skipping"
  fi
}

fetch_infinity_task_manager
fetch_infinity_file_manager
fetch_brave
fetch_infinity_notepad
fetch_zorin_themes

missing=()
[ -x "${APPS_DIR}/infinity-task-manager/AppRun" ] || \
  [ -x "${APPS_DIR}/infinity-task-manager/usr/bin/infinity-task-manager" ] || \
  missing+=(infinity-task-manager)
[ -x "${APPS_DIR}/infinity-file-manager/infinity-file-manager" ] || missing+=(infinity-file-manager)
[ -x "${APPS_DIR}/infinity-notepad/infinity-notepad" ] || missing+=(infinity-notepad)
[ -x "${APPS_DIR}/brave/opt/brave.com/brave/brave" ] || missing+=(brave)
if [ "${#missing[@]}" -gt 0 ]; then
  log "ERROR: required upstream apps are missing: ${missing[*]}"
  exit 1
fi
log "done"
