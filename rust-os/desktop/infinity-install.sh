#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Infinity OS Contributors
# Infinity OS installer.
#
# Runs inside Infinity Terminal from the desktop icon "Install Infinity OS"
# (or with `sudo infinity-install`). It installs the clean live root file
# system onto a disk partition, sets language, keyboard, timezone, hostname
# (default Infinitylinux), user name, password and sudo, installs the GRUB
# bootloader (UEFI with a BIOS fallback) and creates the initramfs.
#
# Partitioning: automatic (erase the selected disk: ESP + swap + root) or
# manual (cfdisk, then choose root / EFI / swap partitions yourself).

set -u

export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

# Green look for the whiptail screens, matching Infinity Terminal.
export NEWT_COLORS='root=green,black
window=white,black
border=green,black
title=green,black
button=black,green
actbutton=black,brightgreen
label=brightgreen,black
textbox=white,black
listbox=white,black
actlistbox=black,green
checkbox=brightgreen,black
actcheckbox=black,green
emptytree=green,black
'

TARGET=""
LOG=""
TERM="${TERM:-xterm-256color}"
export TERM
DEFAULT_HOST=Infinitylinux
DEFAULT_USER=user

# Re-run with sudo when the desktop user starts the installer.
if [ "$(id -u)" -ne 0 ]; then
  if command -v sudo >/dev/null 2>&1; then
    exec sudo TERM="$TERM" bash "$0" "$@"
  fi
  echo "The installer needs root. Run: sudo infinity-install"
  exit 1
fi

# Private log and mountpoint, and a single-instance lock: predictable root
# paths in /tmp could be pre-planted as symlinks by another local user.
LOG="$(mktemp /tmp/infinity-install.XXXXXX.log)" || { echo "Cannot create installer log"; exit 1; }
chmod 600 "$LOG"
TARGET="$(mktemp -d /run/infinity-target.XXXXXX)" || { echo "Cannot create installer mountpoint"; exit 1; }
exec 9>/run/infinity-install.lock
if ! flock -n 9; then
  echo "Another Infinity OS installer is already running."
  exit 1
fi
log() { printf '[infinity-install] %s\n' "$*" >> "$LOG"; }

if ! command -v whiptail >/dev/null 2>&1; then
  echo "whiptail is missing. The graphical installer cannot start."
  echo "Log: $LOG"
  exit 1
fi

msg() {
  whiptail --title "Infinity OS Installer" --msgbox "$1" "${2:-14}" 76
}

ask_yes() {
  whiptail --title "Infinity OS Installer" --yesno "$1" "${2:-12}" 76
}

die() {
  log "ERROR: $1"
  whiptail --title "Infinity OS Installer" --msgbox "Installation failed:\n\n$1\n\nDetails: $LOG" 16 76
  exit 1
}

menu() {
  local title="$1" text="$2"
  shift 2
  whiptail --title "$title" --menu "$text" 22 78 12 "$@" 3>&1 1>&2 2>&3
}

input_box() {
  whiptail --title "$1" --inputbox "$2" 10 78 "$3" 3>&1 1>&2 2>&3
}

pass_box() {
  whiptail --title "$1" --passwordbox "$2" 10 78 3>&1 1>&2 2>&3
}

part_name() {
  case "$1" in
    *[0-9]) printf '%sp%s\n' "$1" "$2" ;;
    *) printf '%s%s\n' "$1" "$2" ;;
  esac
}

cleanup() {
  set +e
  sync
  for d in run sys proc dev/pts dev; do
    umount -l "$TARGET/$d" 2>/dev/null
  done
  umount "$TARGET/boot/efi" 2>/dev/null
  umount "$TARGET" 2>/dev/null
  rmdir "$TARGET" 2>/dev/null
}
trap cleanup EXIT

# --- welcome ---------------------------------------------------------------

if ! ask_yes "Welcome to the Infinity OS installer.\n\nThis installs Infinity OS on a real disk so it boots without the USB stick.\n\n- Partitions a disk (erase disk) or lets you use existing partitions\n- Copies the clean Infinity OS system\n- Sets language, keyboard, timezone and computer name\n- Creates your user account, password and sudo access\n- Installs GRUB for UEFI or BIOS boot\n\nNote: the installed system boots straight to your desktop (no login screen yet) and the disk is not encrypted, so anyone with the machine can open your files. Your password protects sudo/admin actions.\n\nALL DATA on the selected disk can be erased. Continue?" 18 76; then
  exit 0
fi

# --- required tools --------------------------------------------------------

for tool in sgdisk mkfs.ext4 mkfs.vfat rsync blkid mount chroot; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    die "Required tool '$tool' is missing from this live image."
  fi
done

if [ ! -d /mnt/live-ro ]; then
  die "The clean system image (/mnt/live-ro) is not available. Run the installer from the Infinity OS live USB/ISO session."
fi

# --- language, keyboard, timezone -----------------------------------------

LANG_SEL="$(menu "Language" "Choose the system language:" \
  en_US.UTF-8 "English (United States)" \
  en_GB.UTF-8 "English (United Kingdom)" \
  ur_PK.UTF-8 "Urdu (Pakistan)" \
  hi_IN.UTF-8 "Hindi (India)" \
  ar_SA.UTF-8 "Arabic (Saudi Arabia)" \
  de_DE.UTF-8 "Deutsch (Germany)" \
  fr_FR.UTF-8 "Francais (France)" \
  es_ES.UTF-8 "Espanol (Spain)" \
  zh_CN.UTF-8 "Chinese (Simplified)" \
  ru_RU.UTF-8 "Russian")"
[ -n "$LANG_SEL" ] || exit 0
log "language: $LANG_SEL"

KB_SEL="$(menu "Keyboard" "Choose the keyboard layout:" \
  us "English (US)" \
  gb "English (UK)" \
  in "India" \
  pk "Pakistan" \
  de "German" \
  fr "French" \
  es "Spanish" \
  it "Italian" \
  ar "Arabic" \
  ru "Russian")"
[ -n "$KB_SEL" ] || exit 0
log "keyboard: $KB_SEL"

TZ_SEL="$(menu "Timezone" "Choose the timezone:" \
  UTC "UTC" \
  Asia/Karachi "Asia/Karachi (Pakistan)" \
  Asia/Kolkata "Asia/Kolkata (India)" \
  Asia/Dhaka "Asia/Dhaka (Bangladesh)" \
  Asia/Dubai "Asia/Dubai (UAE)" \
  Asia/Riyadh "Asia/Riyadh (Saudi Arabia)" \
  Europe/London "Europe/London" \
  Europe/Berlin "Europe/Berlin" \
  America/New_York "America/New_York" \
  America/Los_Angeles "America/Los_Angeles" \
  Asia/Tokyo "Asia/Tokyo" \
  Australia/Sydney "Australia/Sydney")"
[ -n "$TZ_SEL" ] || exit 0
[ -f "/usr/share/zoneinfo/$TZ_SEL" ] || die "Timezone file /usr/share/zoneinfo/$TZ_SEL is missing."
log "timezone: $TZ_SEL"

# --- computer name, user name, password -----------------------------------

HOST_VAL=""
while :; do
  HOST_VAL="$(input_box "Computer name" "Enter the computer name (hostname).\nThe terminal prompt shows user@<name>." "$DEFAULT_HOST")"
  [ -n "$HOST_VAL" ] || exit 0
  if printf '%s' "$HOST_VAL" | grep -qE '^[A-Za-z0-9][A-Za-z0-9-]{0,30}$'; then
    break
  fi
  msg "Invalid computer name. Use letters, digits and '-' only." 10
done
log "hostname: $HOST_VAL"

USER_VAL=""
while :; do
  USER_VAL="$(input_box "User name" "Enter your user name (lowercase letters, digits, '-', '_').\nIt is used for sudo and the prompt user@${HOST_VAL}." "$DEFAULT_USER")"
  [ -n "$USER_VAL" ] || exit 0
  if ! printf '%s' "$USER_VAL" | grep -qE '^[a-z][a-z0-9_-]{0,30}$'; then
    msg "Invalid user name. Start with a lowercase letter; then lowercase letters, digits, '-' or '_' only." 11
    continue
  fi
  # Never reuse a system account name (root, daemon, live, ...): the account
  # setup below renames the live account, so a collision would corrupt
  # /etc/passwd and could hand the chosen password to a system account.
  if [ "$USER_VAL" = "live" ] || getent passwd "$USER_VAL" >/dev/null 2>&1; then
    msg "That user name is reserved or already exists on this system. Choose a different name." 11
    continue
  fi
  break
done
log "user: $USER_VAL"

PASS_VAL=""
while :; do
  PASS_VAL="$(pass_box "Password" "Enter the password for $USER_VAL:")"
  [ -n "$PASS_VAL" ] || exit 0
  if [ "${#PASS_VAL}" -lt 8 ]; then
    msg "Use at least 8 characters for the password." 10
    continue
  fi
  PASS2="$(pass_box "Password" "Enter the password again:")"
  if [ "$PASS_VAL" = "$PASS2" ]; then
    break
  fi
  msg "The passwords do not match. Try again." 10
done
log "password set for $USER_VAL"

# --- disk selection --------------------------------------------------------

disk_args=()
while read -r name size type rota tran model; do
  [ "$type" = "disk" ] || continue
  case "$name" in loop*|ram*|sr*|zram*) continue ;; esac
  disk_args+=("$name" "$size  ${tran:-disk}  $model")
done < <(lsblk -dno NAME,SIZE,TYPE,ROTA,TRAN,MODEL 2>/dev/null)
if [ "${#disk_args[@]}" -lt 2 ]; then
  die "No disks were found."
fi
DISK_NAME="$(menu "Select the disk" "Choose the disk to install Infinity OS on.\nEverything on this disk can be erased." "${disk_args[@]}")"
[ -n "$DISK_NAME" ] || exit 0
DISK="/dev/$DISK_NAME"
[ -b "$DISK" ] || die "Disk $DISK not found."
log "disk: $DISK"

UEFI=0
[ -d /sys/firmware/efi ] && UEFI=1
log "firmware: $([ "$UEFI" = 1 ] && echo UEFI || echo BIOS)"

MODE="$(menu "Partitioning" "How should $DISK be partitioned?" \
  auto "Erase disk - automatic (EFI/BIOS + swap + root)" \
  manual "Manual - open cfdisk, then choose partitions")"
[ -n "$MODE" ] || exit 0
log "partition mode: $MODE"

ESP=""
SWAP=""
ROOT=""

if [ "$MODE" = "auto" ]; then
  if ! ask_yes "WARNING: all data on $DISK will be erased.\n\nCreate the new partition table and format now?" 12 76; then
    exit 0
  fi
  CONFIRM="$(input_box "Confirm erase" "Type the disk name exactly to erase it: $DISK_NAME" "")"
  if [ "$CONFIRM" != "$DISK_NAME" ]; then
    msg "Disk name did not match. Nothing was erased." 10
    exit 0
  fi
  bytes="$(blockdev --getsize64 "$DISK" 2>/dev/null || echo 0)"
  small=0
  [ "$bytes" -gt 0 ] && [ "$bytes" -lt 13743895347 ] && small=1
  swapoff -a 2>/dev/null || true
  wipefs -a "$DISK" >>"$LOG" 2>&1 || true
  sgdisk --zap-all "$DISK" >>"$LOG" 2>&1 || true
  if [ "$UEFI" = 1 ]; then
    if [ "$small" = 1 ]; then
      sgdisk -n1:1M:+512M -t1:EF00 -c1:"EFI System" \
             -n2:0:0 -t2:8300 -c2:"Infinity OS" "$DISK" >>"$LOG" 2>&1 || die "Partitioning failed (sgdisk)."
      ESP="$(part_name "$DISK" 1)"
      ROOT="$(part_name "$DISK" 2)"
    else
      sgdisk -n1:1M:+512M -t1:EF00 -c1:"EFI System" \
             -n2:0:+2G -t2:8200 -c2:"Swap" \
             -n3:0:0 -t3:8300 -c3:"Infinity OS" "$DISK" >>"$LOG" 2>&1 || die "Partitioning failed (sgdisk)."
      ESP="$(part_name "$DISK" 1)"
      SWAP="$(part_name "$DISK" 2)"
      ROOT="$(part_name "$DISK" 3)"
    fi
  else
    if [ "$small" = 1 ]; then
      sgdisk -n1:1M:+2M -t1:EF02 -c1:"BIOS boot" \
             -n2:0:0 -t2:8300 -c2:"Infinity OS" "$DISK" >>"$LOG" 2>&1 || die "Partitioning failed (sgdisk)."
      ROOT="$(part_name "$DISK" 2)"
    else
      sgdisk -n1:1M:+2M -t1:EF02 -c1:"BIOS boot" \
             -n2:0:+2G -t2:8200 -c2:"Swap" \
             -n3:0:0 -t3:8300 -c3:"Infinity OS" "$DISK" >>"$LOG" 2>&1 || die "Partitioning failed (sgdisk)."
      SWAP="$(part_name "$DISK" 2)"
      ROOT="$(part_name "$DISK" 3)"
    fi
  fi
  partprobe "$DISK" >>"$LOG" 2>&1 || true
  udevadm settle --timeout=15 2>/dev/null || sleep 3
  [ -b "$ROOT" ] || die "Root partition $ROOT did not appear."
  mkfs.ext4 -F -q -L InfinityOS "$ROOT" >>"$LOG" 2>&1 || die "Could not format $ROOT as ext4."
  if [ -n "$SWAP" ]; then
    mkswap -L InfinitySwap "$SWAP" >>"$LOG" 2>&1 || die "Could not format swap $SWAP."
    swapon "$SWAP" >>"$LOG" 2>&1 || true
  fi
  if [ -n "$ESP" ]; then
    mkfs.vfat -F32 -n INFINITY_EFI "$ESP" >>"$LOG" 2>&1 || die "Could not format $ESP as FAT32."
  fi
else
  if ! command -v cfdisk >/dev/null 2>&1 && ! command -v fdisk >/dev/null 2>&1; then
    die "No partitioning tool (cfdisk) is installed."
  fi
  msg "cfdisk will open now. Create or edit partitions on $DISK, then choose Write and Quit.\n\nAfter that the installer asks which partition is root, swap and (for UEFI) the EFI system partition." 13
  if command -v cfdisk >/dev/null 2>&1; then
    cfdisk "$DISK" || die "cfdisk exited with an error."
  else
    fdisk "$DISK" || die "fdisk exited with an error."
  fi
  partprobe "$DISK" >>"$LOG" 2>&1 || true
  udevadm settle --timeout=15 2>/dev/null || sleep 2
  DEFAULT_ROOT="$(lsblk -lnpo NAME,TYPE "$DISK" 2>/dev/null | awk '$2=="part"{print $1}' | tail -n1)"
  ROOT="$(input_box "Root partition" "Enter the partition for / (root), for example ${DEFAULT_ROOT:-/dev/sda2}:" "$DEFAULT_ROOT")"
  [ -n "$ROOT" ] || exit 0
  [ -b "$ROOT" ] || die "Partition $ROOT not found."
  if [ "$UEFI" = 1 ]; then
    ESP="$(input_box "EFI partition" "Enter the EFI system partition (FAT32), or leave empty to skip:" "")"
    [ -n "$ESP" ] && [ ! -b "$ESP" ] && die "Partition $ESP not found."
  fi
  SWAP="$(input_box "Swap partition" "Enter the swap partition, or leave empty for no swap:" "")"
  [ -n "$SWAP" ] && [ ! -b "$SWAP" ] && die "Partition $SWAP not found."
  # The three roles must be different partitions on the selected disk;
  # formatting the same device twice (or the live USB itself) would destroy
  # the running system or the partition just created.
  for part in "$ROOT" "$ESP" "$SWAP"; do
    [ -n "$part" ] || continue
    [ "$part" != "$DISK" ] || die "Choose a partition, not the whole disk $DISK."
    parent="$(lsblk -lnpo PKNAME "$part" 2>/dev/null | head -n1)"
    if [ -n "$parent" ]; then
      [ "$parent" = "$DISK" ] || die "Partition $part is not on the selected disk $DISK."
    else
      case "$part" in
        "$DISK"*) ;;
        *) die "Partition $part is not on the selected disk $DISK." ;;
      esac
    fi
  done
  if [ -n "$ESP" ] && [ "$ESP" = "$ROOT" ]; then
    die "The EFI and root partitions must be different."
  fi
  if [ -n "$SWAP" ] && { [ "$SWAP" = "$ROOT" ] || [ "$SWAP" = "$ESP" ]; }; then
    die "The swap partition must be different from root and EFI."
  fi
  if [ "$UEFI" = 1 ] && [ -z "$ESP" ]; then
    die "UEFI boot needs an EFI system partition. Go back and choose one, or use automatic partitioning."
  fi
  for part in "$ROOT" "$ESP" "$SWAP"; do
    [ -n "$part" ] || continue
    if lsblk -lnpo MOUNTPOINT "$part" 2>/dev/null | grep -q .; then
      die "Partition $part is mounted. Unmount it first; the live system and its boot medium must not be install targets."
    fi
  done
  root_bytes="$(blockdev --getsize64 "$ROOT" 2>/dev/null || echo 0)"
  if [ "$root_bytes" -gt 0 ] && [ "$root_bytes" -lt 8589934592 ]; then
    die "Root partition $ROOT is smaller than 8 GB. Choose a larger partition."
  fi
  if ask_yes "Format $ROOT as ext4? All data on it will be erased.\n\nEven if you choose No, installing replaces the system on $ROOT and deletes files that are not part of Infinity OS." 13 76; then
    mkfs.ext4 -F -q -L InfinityOS "$ROOT" >>"$LOG" 2>&1 || die "Could not format $ROOT."
  else
    root_fstype="$(blkid -s TYPE -o value "$ROOT" 2>/dev/null || true)"
    [ "$root_fstype" = "ext4" ] || die "Root partition $ROOT is '${root_fstype:-unknown}', not ext4. Format it as ext4 or choose another partition."
  fi
  if [ -n "$ESP" ]; then
    if ask_yes "Format $ESP as FAT32 (EFI system partition)?" 11 76; then
      mkfs.vfat -F32 -n INFINITY_EFI "$ESP" >>"$LOG" 2>&1 || die "Could not format $ESP."
    fi
  fi
  if [ -n "$SWAP" ]; then
    if ask_yes "Format $SWAP as swap?" 11 76; then
      mkswap -L InfinitySwap "$SWAP" >>"$LOG" 2>&1 || die "Could not format swap $SWAP."
    fi
    swapon "$SWAP" >>"$LOG" 2>&1 || true
  fi
fi

# --- mount and copy --------------------------------------------------------

mount "$ROOT" "$TARGET" || die "Could not mount $ROOT on $TARGET."
if [ -n "$ESP" ]; then
  mkdir -p "$TARGET/boot/efi"
  mount "$ESP" "$TARGET/boot/efi" || die "Could not mount EFI partition $ESP."
fi

whiptail --title "Infinity OS Installer" --infobox "Copying Infinity OS to $ROOT ...\nThis takes a few minutes." 8 76
rsync -aHAX --delete \
  --exclude=/proc/* --exclude=/sys/* --exclude=/dev/* --exclude=/run/* \
  --exclude=/tmp/* --exclude=/mnt/* --exclude=/media/* --exclude=/lost+found \
  /mnt/live-ro/ "$TARGET/" >>"$LOG" 2>&1 || die "Copying the system failed. See $LOG."
log "system copied"

# --- chroot bind mounts ----------------------------------------------------

mkdir -p "$TARGET/dev" "$TARGET/proc" "$TARGET/sys" "$TARGET/run"
mount --rbind /dev "$TARGET/dev" >>"$LOG" 2>&1 || die "Could not bind /dev."
mount --rbind /proc "$TARGET/proc" >>"$LOG" 2>&1 || die "Could not bind /proc."
mount --rbind /sys "$TARGET/sys" >>"$LOG" 2>&1 || die "Could not bind /sys."
mount --rbind /run "$TARGET/run" >>"$LOG" 2>&1 || true

# --- fstab -----------------------------------------------------------------

UUID_ROOT="$(blkid -s UUID -o value "$ROOT")"
[ -n "$UUID_ROOT" ] || die "Could not read the UUID of $ROOT."
{
  printf 'UUID=%s / ext4 defaults,noatime 0 1\n' "$UUID_ROOT"
  if [ -n "$ESP" ]; then
    UUID_ESP="$(blkid -s UUID -o value "$ESP")"
    [ -n "$UUID_ESP" ] && printf 'UUID=%s /boot/efi vfat umask=0077 0 1\n' "$UUID_ESP"
  fi
  if [ -n "$SWAP" ]; then
    UUID_SWAP="$(blkid -s UUID -o value "$SWAP")"
    [ -n "$UUID_SWAP" ] && printf 'UUID=%s none swap sw 0 0\n' "$UUID_SWAP"
  fi
} > "$TARGET/etc/fstab"
log "fstab written"
cat "$TARGET/etc/fstab" >> "$LOG"

# --- hostname, locale, timezone, keyboard ---------------------------------

printf '%s\n' "$HOST_VAL" > "$TARGET/etc/hostname"
printf '127.0.0.1 localhost\n127.0.1.1 %s\n::1 localhost ip6-localhost ip6-loopback\n' "$HOST_VAL" > "$TARGET/etc/hosts"

mkdir -p "$TARGET/etc/default"
printf 'LANG=%s\n' "$LANG_SEL" > "$TARGET/etc/default/locale"
if [ -f "$TARGET/etc/locale.gen" ]; then
  sed -i "s/^# *\(${LANG_SEL}[[:space:]]\)/\1/" "$TARGET/etc/locale.gen"
else
  printf '%s UTF-8\n' "$LANG_SEL" > "$TARGET/etc/locale.gen"
fi
if chroot "$TARGET" sh -c 'command -v locale-gen >/dev/null 2>&1' 2>/dev/null; then
  chroot "$TARGET" locale-gen >>"$LOG" 2>&1 || log "locale-gen failed (continuing)"
fi

ln -sf "/usr/share/zoneinfo/$TZ_SEL" "$TARGET/etc/localtime"
printf '%s\n' "$TZ_SEL" > "$TARGET/etc/timezone"
printf 'XKBMODEL="pc105"\nXKBLAYOUT="%s"\nXKBVARIANT=""\nXKBOPTIONS=""\n' "$KB_SEL" > "$TARGET/etc/default/keyboard"

# --- user account, password, sudo -----------------------------------------

if [ "$USER_VAL" != "live" ]; then
  if grep -q '^live:' "$TARGET/etc/passwd"; then
    sed -i "s/^live:/${USER_VAL}:/" "$TARGET/etc/passwd"
    sed -i "s/^live:/${USER_VAL}:/" "$TARGET/etc/shadow"
    [ -f "$TARGET/etc/gshadow" ] && sed -i "s/^live:/${USER_VAL}:/" "$TARGET/etc/gshadow"
    sed -i "s/^live:/${USER_VAL}:/" "$TARGET/etc/group"
    if [ -d "$TARGET/home/live" ] && [ ! -d "$TARGET/home/$USER_VAL" ]; then
      mv "$TARGET/home/live" "$TARGET/home/$USER_VAL"
    fi
  elif ! chroot "$TARGET" id "$USER_VAL" >/dev/null 2>&1; then
    chroot "$TARGET" useradd -m -s /bin/bash "$USER_VAL" >>"$LOG" 2>&1 || die "Could not create user $USER_VAL."
  fi
fi
# Groups: desktop session (DRM/input via seatd group video), audio, sudo.
group_list=""
for grp in video input audio render netdev plugdev sudo; do
  if grep -q "^${grp}:" "$TARGET/etc/group"; then
    group_list="${group_list:+${group_list},}${grp}"
  fi
done
if [ -n "$group_list" ]; then
  chroot "$TARGET" usermod -aG "$group_list" "$USER_VAL" >>"$LOG" 2>&1 || log "usermod -aG failed for groups: $group_list"
fi
USER_UID="$(awk -F: -v u="$USER_VAL" '$1 == u {print $3; exit}' "$TARGET/etc/passwd")"
USER_GID="$(awk -F: -v u="$USER_VAL" '$1 == u {print $4; exit}' "$TARGET/etc/passwd")"
[ -n "$USER_UID" ] || die "Could not read the user id of $USER_VAL."
[ "$USER_UID" -ge 1000 ] || die "User $USER_VAL resolved to system uid $USER_UID; refusing to continue."
USER_HOME="$TARGET/home/$USER_VAL"
mkdir -p "$USER_HOME/Desktop" "$USER_HOME/Documents" "$USER_HOME/Downloads" "$USER_HOME/Pictures"
chown -R "$USER_UID:$USER_GID" "$USER_HOME" 2>/dev/null || true

printf '%s:%s\n' "$USER_VAL" "$PASS_VAL" | chroot "$TARGET" chpasswd >>"$LOG" 2>&1 || die "Could not set the password."
unset PASS_VAL PASS2

mkdir -p "$TARGET/etc/sudoers.d"
rm -f "$TARGET/etc/sudoers.d/live"
# The installed user is in the sudo group, so terminal sudo asks for the
# password chosen above. Only the exact commands Infinity Settings runs
# without a password prompt are passwordless; a blanket NOPASSWD: ALL would
# make any process running as this user root and the password pointless.
cat > "$TARGET/etc/sudoers.d/$USER_VAL" <<EOF
$USER_VAL ALL=(root) NOPASSWD: /usr/bin/tee /etc/hostname, /usr/bin/tee /etc/hosts, /usr/bin/tee /etc/timezone, /usr/bin/tee /etc/default/locale, /usr/bin/tee /etc/default/keyboard, /usr/bin/tee /etc/infinity/privacy.conf, /usr/bin/tee /proc/sys/kernel/hostname
$USER_VAL ALL=(root) NOPASSWD: /usr/bin/ln -sf /usr/share/zoneinfo/Etc/UTC /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Asia/Dhaka /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Asia/Kolkata /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Asia/Karachi /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Asia/Dubai /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Asia/Singapore /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Asia/Tokyo /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Europe/London /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Europe/Berlin /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Europe/Paris /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/America/New_York /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/America/Chicago /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/America/Los_Angeles /etc/localtime, /usr/bin/ln -sf /usr/share/zoneinfo/Australia/Sydney /etc/localtime
$USER_VAL ALL=(root) NOPASSWD: /usr/sbin/ufw --force enable, /usr/sbin/ufw disable
$USER_VAL ALL=(root) NOPASSWD: /usr/bin/apt-get update, /usr/bin/apt-get -y upgrade
$USER_VAL ALL=(root) NOPASSWD: /usr/bin/infinity-power poweroff, /usr/bin/infinity-power reboot
EOF
chmod 0440 "$TARGET/etc/sudoers.d/$USER_VAL"
chown root:root "$TARGET/etc/sudoers.d/$USER_VAL" 2>/dev/null || true
if command -v visudo >/dev/null 2>&1; then
  visudo -cf "$TARGET/etc/sudoers.d/$USER_VAL" >>"$LOG" 2>&1 || die "The generated sudoers file is invalid; refusing to install it."
fi

# Every installed system gets its own machine-id. The live image carries a
# build-time id; copying it would make every installation share one identity.
if [ -r /proc/sys/kernel/random/uuid ]; then
  tr -d '-' < /proc/sys/kernel/random/uuid > "$TARGET/etc/machine-id"
  mkdir -p "$TARGET/var/lib/dbus"
  cp "$TARGET/etc/machine-id" "$TARGET/var/lib/dbus/machine-id"
  chmod 0444 "$TARGET/etc/machine-id" "$TARGET/var/lib/dbus/machine-id"
fi

# Live-only relaxations must not persist on the installed system: the
# passwordless polkit rule and NetworkManager auth-polkit=false were for
# the single-user live session with no polkit agent.
rm -f "$TARGET/etc/polkit-1/rules.d/49-infinity-live.rules"
for nm_conf in "$TARGET/etc/NetworkManager/NetworkManager.conf" \
               "$TARGET/etc/NetworkManager/conf.d/90-infinity.conf"; do
  if [ -f "$nm_conf" ]; then
    sed -i '/^auth-polkit=false$/d' "$nm_conf"
  fi
done

mkdir -p "$TARGET/etc/infinity"
printf '%s\n' "$USER_VAL" > "$TARGET/etc/infinity/desktop-user"

# Desktop settings for the chosen user.
SETTINGS="$USER_HOME/.config/infinity-desktop/settings.conf"
if [ -f "$SETTINGS" ]; then
  sed -i "s|^timezone=.*|timezone=$TZ_SEL|; s|^language=.*|language=$LANG_SEL|; s|^keyboard_layout=.*|keyboard_layout=$KB_SEL|" "$SETTINGS"
  chown "$USER_UID:$USER_GID" "$SETTINGS" 2>/dev/null || true
fi
mkdir -p "$USER_HOME/.config/labwc"
printf 'XKB_DEFAULT_LAYOUT=%s\nXCURSOR_SIZE=24\nXCURSOR_THEME=Adwaita\n' "$KB_SEL" > "$USER_HOME/.config/labwc/environment"
chown -R "$USER_UID:$USER_GID" "$USER_HOME/.config" 2>/dev/null || true
log "user $USER_VAL (uid $USER_UID) configured"

# --- initramfs and GRUB ----------------------------------------------------

whiptail --title "Infinity OS Installer" --infobox "Creating the initramfs and installing GRUB ..." 8 76

if ! chroot "$TARGET" sh -c 'command -v update-initramfs >/dev/null 2>&1'; then
  die "initramfs-tools is missing from the image; cannot create the boot initramfs."
fi
chroot "$TARGET" update-initramfs -u -k all >>"$LOG" 2>&1 || die "update-initramfs failed. See $LOG."
log "initramfs created"

if [ "$UEFI" = 1 ] && [ -n "$ESP" ]; then
  rm -rf "$TARGET/boot/efi/EFI/InfinityLinux"
  if ! chroot "$TARGET" grub-install --target=x86_64-efi --efi-directory=/boot/efi \
      --bootloader-id=InfinityLinux --recheck >>"$LOG" 2>&1; then
    log "GRUB normal UEFI install failed; trying the removable path"
    chroot "$TARGET" grub-install --target=x86_64-efi --efi-directory=/boot/efi \
      --removable --recheck >>"$LOG" 2>&1 || die "GRUB UEFI install failed. See $LOG."
  fi
  # Removable fallback path (EFI/BOOT/BOOTX64.EFI): boots even when the
  # firmware does not keep the NVRAM boot entry, and works on every UEFI laptop.
  chroot "$TARGET" grub-install --target=x86_64-efi --efi-directory=/boot/efi \
    --removable --recheck >>"$LOG" 2>&1 || log "removable UEFI fallback failed (continuing)"
else
  chroot "$TARGET" grub-install --target=i386-pc --recheck "$DISK" >>"$LOG" 2>&1 || die "GRUB BIOS install failed. See $LOG."
fi
chroot "$TARGET" grub-mkconfig -o /boot/grub/grub.cfg >>"$LOG" 2>&1 || die "grub-mkconfig failed. See $LOG."
log "GRUB installed"

sync
msg "Infinity OS is installed.\n\nUser: $USER_VAL\nComputer name: $HOST_VAL\nRoot partition: $ROOT\nBootloader: GRUB ($([ "$UEFI" = 1 ] && echo UEFI || echo BIOS))\n\nRemove the USB stick and restart the computer. Log in as $USER_VAL@$HOST_VAL.\n\nFull log: $LOG" 18
exit 0
