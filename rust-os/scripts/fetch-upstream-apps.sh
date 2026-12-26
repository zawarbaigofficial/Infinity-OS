#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Fetches and builds the upstream applications that Infinity OS packages into
# the live image. All three Infinity apps are built from their latest source
# code (no GitHub release downloads):
#
#  * Infinity Task Manager — GTK4 + libadwaita + Rust system monitor:
#    https://github.com/zawarbaigofficial/Infinity-Task-Manager
#    Built with meson/ninja (needs Ubuntu 26.04 dev packages; the script uses
#    an ubuntu:26.04 container through docker when the host cannot build it).
#  * Infinity File Manager — GTK3 + cairo + Rust file manager:
#    https://github.com/zawarbaigofficial/Infinity-File-Manager
#    Built with cargo in its `rs/` crate.
#  * Infinity Notepad — Rust/iced GUI editor:
#    https://github.com/zawarbaigofficial/InfinityNotepad
#    Built with cargo (binary `InfinityNotepad`, shipped as `infinity-notepad`).
#  * Brave Browser — extracted from the official Debian package. Brave is the
#    default web browser in the live image.
#  * Zorin OS themes and icon packs from github.com/ZorinOS for the GTK look.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APPS_DIR="${APPS_DIR:-${ROOT_DIR}/build/apps}"

log() { printf '[apps] %s\n' "$*"; }

# Verify a downloaded file against an expected SHA-256 hex digest when the
# source publishes one (Brave package index). A mismatch means the download is
# corrupt or tampered with: refuse it.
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

clone_source() {
  local repo="$1" dest="$2"
  rm -rf "${dest}"
  mkdir -p "$(dirname "${dest}")"
  log "cloning ${repo}"
  git clone --depth 1 "${repo}" "${dest}"
  log "upstream HEAD for ${repo}: $(git -C "${dest}" rev-parse HEAD)"
}

short_rev() {
  git -C "$1" rev-parse --short HEAD 2>/dev/null || echo unknown
}

fetch_infinity_task_manager() {
  local dest="${APPS_DIR}/infinity-task-manager"
  if [ -x "${dest}/usr/bin/infinity-task-manager" ] && [ -f "${dest}/version" ]; then
    log "Infinity Task Manager already built ($(cat "${dest}/version"))"
    return 0
  fi

  local src="${APPS_DIR}/src/infinity-task-manager"
  local build="${APPS_DIR}/infinity-task-manager-build"
  clone_source "https://github.com/zawarbaigofficial/Infinity-Task-Manager.git" "${src}"

  rm -rf "${dest}" "${build}"
  mkdir -p "${dest}" "${build}"

  local built=0
  if command -v meson >/dev/null 2>&1 &&
     command -v blueprint-compiler >/dev/null 2>&1 &&
     command -v cargo >/dev/null 2>&1 &&
     pkg-config --exists 'libadwaita-1 >= 1.9' 2>/dev/null; then
    log "building Infinity Task Manager with meson (host toolchain)"
    if meson setup "${build}" "${src}" --prefix=/usr -Dbuildtype=release >/dev/null &&
       ninja -C "${build}" &&
       DESTDIR="${dest}" ninja -C "${build}" install; then
      built=1
    fi
  elif command -v docker >/dev/null 2>&1; then
    # The app needs GTK 4.22 + libadwaita 1.9 (Ubuntu 26.04, the ISO rootfs).
    # Build in an Ubuntu 26.04 container so the host runner needs no dev stack.
    log "building Infinity Task Manager in an ubuntu:26.04 container (meson + cargo)"
    if docker run --rm \
        -v "${src}:/src:ro" \
        -v "${build}:/build" \
        -v "${dest}:/dest" \
        ubuntu:26.04 /bin/sh -eu -c '
          export DEBIAN_FRONTEND=noninteractive
          apt-get update
          apt-get install -y --no-install-recommends \
            blueprint-compiler build-essential ca-certificates cmake curl git \
            desktop-file-utils gettext libadwaita-1-dev libdbus-1-dev libdrm-dev \
            libgbm-dev libudev-dev meson ninja-build pkg-config
          curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs |
            sh -s -- -y --profile minimal --default-toolchain stable
          . "$HOME/.cargo/env"
          meson setup /build /src --prefix=/usr -Dbuildtype=release
          ninja -C /build
          DESTDIR=/dest ninja -C /build install
        '; then
      built=1
    fi
  else
    log "cannot build Infinity Task Manager: meson + libadwaita-1 >= 1.9 dev packages or docker are required"
  fi

  if [ "${built}" = 1 ] && [ -x "${dest}/usr/bin/infinity-task-manager" ]; then
    printf '%s\n' "source-$(short_rev "${src}")" > "${dest}/version"
    log "Infinity Task Manager ready in ${dest}"
  else
    log "Infinity Task Manager build failed; skipping"
    rm -rf "${dest}"
  fi
}

fetch_infinity_file_manager() {
  local dest="${APPS_DIR}/infinity-file-manager"
  if [ -x "${dest}/infinity-file-manager" ] && [ -f "${dest}/version" ] && \
     [ -f "${APPS_DIR}/src/infinity-file-manager/install.sh" ]; then
    log "Infinity File Manager already built ($(cat "${dest}/version"))"
    return 0
  fi

  local src="${APPS_DIR}/src/infinity-file-manager"
  clone_source "https://github.com/zawarbaigofficial/Infinity-File-Manager.git" "${src}"

  local target="${APPS_DIR}/infinity-file-manager-target"
  log "building Infinity File Manager (Rust + GTK3)"
  if ! ( cd "${src}/rs" && CARGO_TARGET_DIR="${target}" cargo build --release ); then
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
  # install.sh --system (run by the ISO build with DESTDIR=<rootfs>) expects
  # the release binary inside the full checkout and decodes the icon font
  # from rs/assets/fonts/ with coreutils base64.
  mkdir -p "${src}/rs/target/release"
  cp "${bin}" "${src}/rs/target/release/infinity-file-manager"
  chmod 0755 "${src}/rs/target/release/infinity-file-manager"
  if [ -f "${src}/rs/assets/fonts/InfinityFileIcons.ttf.b64" ]; then
    cp "${src}/rs/assets/fonts/InfinityFileIcons.ttf.b64" "${dest}/InfinityFileIcons.ttf.b64"
  fi
  if [ -f "${src}/infinity-file-manager.svg" ]; then
    cp "${src}/infinity-file-manager.svg" "${dest}/infinity-file-manager.svg"
  fi
  if [ -f "${src}/Icon/icon.png" ]; then
    cp "${src}/Icon/icon.png" "${dest}/icon.png"
  fi
  printf '%s\n' "source-$(short_rev "${src}")" > "${dest}/version"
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

# Infinity Notepad — Rust/iced GUI editor, built from source. The binary
# `InfinityNotepad` is shipped as `infinity-notepad`; there is no runtime/
# directory and no Helix environment.
fetch_infinity_notepad() {
  local dest="${APPS_DIR}/infinity-notepad"
  if [ -x "${dest}/infinity-notepad" ] && [ -f "${dest}/version" ] && [ ! -d "${dest}/runtime" ]; then
    log "Infinity Notepad already built ($(cat "${dest}/version"))"
    return 0
  fi

  local src="${APPS_DIR}/src/infinity-notepad"
  clone_source "https://github.com/zawarbaigofficial/InfinityNotepad.git" "${src}"

  local target="${APPS_DIR}/infinity-notepad-target"
  log "building Infinity Notepad (Rust/iced)"
  if ! CARGO_TARGET_DIR="${target}" cargo build --release --manifest-path "${src}/Cargo.toml"; then
    log "Infinity Notepad build failed; skipping"
    return 0
  fi

  local bin=""
  for candidate in "${target}/release/InfinityNotepad" "${target}/release/infinity-notepad" "${target}/release/hx"; do
    if [ -x "${candidate}" ]; then
      bin="${candidate}"
      break
    fi
  done
  if [ -z "${bin}" ]; then
    log "built Infinity Notepad binary not found; skipping"
    return 0
  fi
  # runtime/ is optional (older Helix-based builds only).
  rm -rf "${dest}"
  mkdir -p "${dest}"
  cp "${bin}" "${dest}/infinity-notepad"
  chmod 0755 "${dest}/infinity-notepad"
  [ -d "${src}/runtime" ] && cp -a "${src}/runtime" "${dest}/runtime" || true
  printf '%s\n' "source-$(short_rev "${src}")" > "${dest}/version"
  log "Infinity Notepad ready in ${dest}"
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

# Run each fetch with its output captured to a per-app log (still streamed to
# the console) so a failure can be reported precisely. CI action logs need
# auth to read, so on failure the missing apps and the tail of each failing
# app's log are also emitted as GitHub workflow ::error:: annotations, which
# are readable through the public check-runs annotations API.
LOG_DIR="${APPS_DIR}/fetch-logs"
mkdir -p "${LOG_DIR}"

run_fetch() {
  local name="$1" fn="$2"
  set +e
  "${fn}" 2>&1 | tee "${LOG_DIR}/${name}.log"
  local status="${PIPESTATUS[0]}"
  set -e
  if [ "${status}" -ne 0 ]; then
    log "ERROR: ${name} fetch exited with status ${status}"
    printf '::error::fetch-upstream-apps: %s fetch exited with status %s\n' "${name}" "${status}"
    tail -n 40 "${LOG_DIR}/${name}.log" | \
      sed -e 's/%/%25/g' -e 's/\r/%0D/g' | \
      awk -v app="${name}" 'BEGIN { printf "::error::%s fetch log tail: ", app }
                           { printf "%s%%0A", $0 } END { printf "\n" }'
    return "${status}"
  fi
}

run_fetch infinity-task-manager fetch_infinity_task_manager
run_fetch infinity-file-manager fetch_infinity_file_manager
run_fetch brave fetch_brave
run_fetch infinity-notepad fetch_infinity_notepad
run_fetch zorin-themes fetch_zorin_themes

missing=()
[ -x "${APPS_DIR}/infinity-task-manager/usr/bin/infinity-task-manager" ] || \
  missing+=(infinity-task-manager)
[ -x "${APPS_DIR}/infinity-file-manager/infinity-file-manager" ] || missing+=(infinity-file-manager)
[ -x "${APPS_DIR}/infinity-notepad/infinity-notepad" ] || missing+=(infinity-notepad)
[ -x "${APPS_DIR}/brave/opt/brave.com/brave/brave" ] || missing+=(brave)
if [ "${#missing[@]}" -gt 0 ]; then
  log "ERROR: required upstream apps are missing: ${missing[*]}"
  printf '::error::fetch-upstream-apps: required upstream apps are missing: %s\n' "${missing[*]}"
  for app in "${missing[@]}"; do
    if [ -f "${LOG_DIR}/${app}.log" ]; then
      # Workflow-command escaping: % -> %25, CR -> %0D, LF -> %0A.
      tail -n 40 "${LOG_DIR}/${app}.log" | \
        sed -e 's/%/%25/g' -e 's/\r/%0D/g' | \
        awk -v app="${app}" 'BEGIN { printf "::error::%s fetch log tail: ", app }
                             { printf "%s%%0A", $0 } END { printf "\n" }'
    fi
  done
  exit 1
fi
log "done"
