export type AppId =
  | 'browser'
  | 'files'
  | 'terminal'
  | 'kernel'
  | 'usb'
  | 'settings';

export interface FSNode {
  path: string;
  name: string;
  parent: string;
  type: 'dir' | 'file';
  content?: string;
  size: number;
  modified: string;
  permissions: string;
  language?: 'rust' | 'toml' | 'bash' | 'markdown' | 'conf' | 'text';
}

export interface PnpDevice {
  id: string;
  name: string;
  bus: 'PCIe' | 'USB4' | 'USB-C' | 'ACPI' | 'I2C';
  vendorId: string;
  deviceId: string;
  driverModule: string;
  category: 'Graphics' | 'Storage' | 'Network' | 'Audio' | 'Input' | 'Dock';
  attached: boolean;
  hotpluggable: boolean;
  latencyMs: number;
  description: string;
}

export interface KernelSecurityControl {
  id: string;
  name: string;
  subsystem: string;
  enabled: boolean;
  level: string;
  summary: string;
}

export const WALLPAPERS = [
  {
    id: 'alpine-obsidian',
    name: 'Alpine Obsidian',
    subtitle: 'Blue-hour architectural ridge',
    url: '/src/assets/images/wallpaper_alpine_obsidian_1797000149087.jpg',
    recommendedTheme: 'dark' as const,
  },
  {
    id: 'nordic-daylight',
    name: 'Nordic Daylight',
    subtitle: 'Pale travertine & frosted glass',
    url: '/src/assets/images/wallpaper_nordic_daylight_1797000148630.jpg',
    recommendedTheme: 'light' as const,
  },
  {
    id: 'slate-minimal',
    name: 'Deep Slate Vector',
    subtitle: 'Zero-texture compositor canvas',
    url: '',
    recommendedTheme: 'dark' as const,
  },
];

export const HARDWARE_LAPTOP_IMAGE =
  '/src/assets/images/hardware_usb_laptop_1797000149834.jpg';

export const INITIAL_PNP_DEVICES: PnpDevice[] = [
  {
    id: 'gpu-0000:00:02.0',
    name: 'Intel Arc / AMD Radeon Integrated Graphics',
    bus: 'PCIe',
    vendorId: '0x8086 / 0x1002',
    deviceId: '0x7D55',
    driverModule: 'i915_xe / amdgpu (DRM-KMS)',
    category: 'Graphics',
    attached: true,
    hotpluggable: false,
    latencyMs: 14,
    description: 'Zero-copy Wayland scanout with hardware Vulkan and VA-API decode.',
  },
  {
    id: 'nvme-0000:01:00.0',
    name: 'PCIe Gen4 x4 NVMe SSD Controller',
    bus: 'PCIe',
    vendorId: '0x144D',
    deviceId: '0xA80A',
    driverModule: 'nvme_core + blk_mq',
    category: 'Storage',
    attached: true,
    hotpluggable: false,
    latencyMs: 9,
    description: 'Read-only probed in live mode unless explicitly mounted via CrateFiles.',
  },
  {
    id: 'wifi-0000:02:00.0',
    name: 'Intel BE200 / Qualcomm FastConnect Wi-Fi 7',
    bus: 'PCIe',
    vendorId: '0x8086',
    deviceId: '0x272B',
    driverModule: 'iwlwifi + cfg80211',
    category: 'Network',
    attached: true,
    hotpluggable: false,
    latencyMs: 28,
    description: 'Firmware bundled in initramfs squashfs for instant WPA3 laptop connectivity.',
  },
  {
    id: 'audio-0000:00:1f.3',
    name: 'Sound Open Firmware (SOF) HDA Audio DSP',
    bus: 'PCIe',
    vendorId: '0x8086',
    deviceId: '0x51CA',
    driverModule: 'snd_sof_pci + pipewire',
    category: 'Audio',
    attached: true,
    hotpluggable: false,
    latencyMs: 11,
    description: 'Low-latency PipeWire graph with automatic headphone & mic jack routing.',
  },
  {
    id: 'input-i2c-hid',
    name: 'Precision I2C HID Multi-Touch Trackpad',
    bus: 'I2C',
    vendorId: '0x04F3',
    deviceId: '0x3195',
    driverModule: 'i2c_hid_acpi + libinput',
    category: 'Input',
    attached: true,
    hotpluggable: false,
    latencyMs: 6,
    description: 'Palm rejection, natural inertia scrolling, and 3-finger workspace gestures.',
  },
  {
    id: 'usb-c-dock',
    name: 'Anodized USB4 10Gbps Dock & DisplayPort Alt',
    bus: 'USB4',
    vendorId: '0x0BDA',
    deviceId: '0x8153',
    driverModule: 'r8152 + typec_displayport',
    category: 'Dock',
    attached: true,
    hotpluggable: true,
    latencyMs: 18,
    description: 'Plug-and-play Gigabit Ethernet, external 4K60 DisplayPort, and PD pass-through.',
  },
  {
    id: 'usb-nvme-enclosure',
    name: 'External Titanium USB-C 3.2 Gen2 NVMe Drive',
    bus: 'USB-C',
    vendorId: '0x0951',
    deviceId: '0x1666',
    driverModule: 'uas + usb_storage',
    category: 'Storage',
    attached: false,
    hotpluggable: true,
    latencyMs: 15,
    description: 'UASP-accelerated external flash storage with optional LUKS2 encrypted persistence.',
  },
  {
    id: 'usb-dac-audio',
    name: 'Studio USB-C Hi-Res DAC & Condenser Mic',
    bus: 'USB-C',
    vendorId: '0x1235',
    deviceId: '0x8210',
    driverModule: 'snd_usb_audio',
    category: 'Audio',
    attached: false,
    hotpluggable: true,
    latencyMs: 8,
    description: 'Class-compliant 24-bit/192kHz USB Audio 2.0 interface requiring zero setup.',
  },
];

export const KERNEL_SECURITY_CONTROLS: KernelSecurityControl[] = [
  {
    id: 'lockdown',
    name: 'Kernel Lockdown (Integrity Mode)',
    subsystem: 'security/lockdown',
    enabled: true,
    level: 'Strict',
    summary: 'Prevents unsigned kernel modules, /dev/mem writes, and kexec tampering from userspace.',
  },
  {
    id: 'dm-verity',
    name: 'dm-verity Read-Only Live Root',
    subsystem: 'drivers/md/dm-verity',
    enabled: true,
    level: 'Verified SHA-256',
    summary: 'Cryptographically verifies every 4KB SquashFS block read from the bootable USB stick.',
  },
  {
    id: 'landlock',
    name: 'Landlock + Seccomp-BPF App Sandboxing',
    subsystem: 'security/landlock',
    enabled: true,
    level: 'ABI v5',
    summary: 'Horizon Browser tabs and unprivileged Rust binaries run inside strict path & syscall jails.',
  },
  {
    id: 'kaslr',
    name: 'KASLR + SMEP / SMAP + Retpoline',
    subsystem: 'arch/x86_64/mm',
    enabled: true,
    level: 'Hardware Enforced',
    summary: 'Randomizes kernel memory offsets at boot and isolates supervisor/user page execution.',
  },
  {
    id: 'zram-overlay',
    name: 'LZ4 zram Copy-on-Write OverlayFS',
    subsystem: 'drivers/block/zram',
    enabled: true,
    level: '1.8 GB Virtual',
    summary: 'Keeps live USB filesystem writes in compressed RAM for snappy performance without wearing flash.',
  },
];

const RUST_CARGO_TOML = `[workspace]
members = [
  "crates/infinity-init",
  "crates/cratefiles",
  "crates/horizon-browser",
  "crates/forgeterm",
  "crates/udev-rs"
]
resolver = "2"

[workspace.package]
version = "1.4.0"
edition = "2024"
license = "MIT OR Apache-2.0"

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true`;

const RUST_INIT_RS = `//! infinity-init: Sub-second parallel PID 1 for x64 Live USB boots.
use std::time::Instant;
use std::process::Command;

pub fn boot_sequence() -> Result<(), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    mount_pseudo_fs(&["/proc", "/sys", "/dev", "/run"])?;

    // Mount compressed zram overlay over verified SquashFS root
    mount_zram_overlay("/mnt/ro_squash", "/mnt/rw_zram", "/")?;

    // Parallel PnP bus probe for x64 laptop hardware
    udev_rs::coldplug_pci_and_usb()?;

    // Enforce Landlock & Kernel Lockdown integrity policy
    infinity_sec::enable_lockdown_integrity()?;

    // Hand off directly to Wayland compositor (zero systemd overhead)
    Command::new("/usr/bin/infinity-compositor")
        .arg("--session=live")
        .spawn()?;

    println!("Infinity OS ready in {}ms", t0.elapsed().as_millis());
    Ok(())
}

fn mount_pseudo_fs(_targets: &[&str]) -> std::io::Result<()> { Ok(()) }
fn mount_zram_overlay(_ro: &str, _rw: &str, _merged: &str) -> std::io::Result<()> { Ok(()) }`;

const RUST_CRATEFILES_RS = `//! cratefiles: Lightweight memory-safe Rust file manager for Infinity OS.
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub bytes: u64,
    pub mode: String,
}

pub fn scan_directory(dir: &Path) -> std::io::Result<Vec<FileEntry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let meta = item.metadata()?;
        entries.push(FileEntry {
            name: item.file_name().to_string_lossy().into_owned(),
            path: item.path(),
            is_dir: meta.is_dir(),
            bytes: meta.len(),
            mode: if meta.is_dir() { "drwxr-xr-x".into() } else { "-rw-r--r--".into() },
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    Ok(entries)
}`;

const RUST_HORIZON_RS = `//! horizon-browser: Sandboxed Rust web browser using WebRender + Rustls.
use std::net::SocketAddr;

pub struct TabSandbox {
    pub tab_id: u64,
    pub origin: String,
    pub tls_verified: bool,
    pub landlock_fd: i32,
}

impl TabSandbox {
    pub fn navigate(&mut self, url: &str) -> Result<String, &'static str> {
        if !url.starts_with("https://") && !url.starts_with("infinity://") {
            return Err("Blocked insecure transport under strict TLS policy");
        }
        self.origin = url.to_string();
        self.tls_verified = true;
        Ok(format!("Rendered {} via WebRender GPU pipeline", url))
    }

    pub fn bind_dns_doh(resolver: SocketAddr) -> String {
        format!("DoH encrypted DNS active via {}", resolver)
    }
}`;

const RUST_FORGETERM_RS = `//! forgeterm: GPU-accelerated terminal emulator written in Rust.
use std::collections::VecDeque;

pub struct TerminalGrid {
    pub cols: u16,
    pub rows: u16,
    pub scrollback: VecDeque<String>,
    pub pty_fd: i32,
}

impl TerminalGrid {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols,
            rows,
            scrollback: VecDeque::with_capacity(10_000),
            pty_fd: -1,
        }
    }

    pub fn push_line(&mut self, line: impl Into<String>) {
        if self.scrollback.len() >= 10_000 {
            self.scrollback.pop_front();
        }
        self.scrollback.push_back(line.into());
    }
}`;

const BUILD_ISO_SH = `#!/usr/bin/env bash
set -euo pipefail

# Infinity OS x64 Live Bootable ISO Builder (UEFI + Legacy Hybrid)
ARCH="x86_64"
IMG_NAME="infinity-os-1.4-x86_64-live.iso"
WORK_DIR="./build/iso_root"

echo "[1/4] Compiling Rust userland crates (release, LTO, stripped)..."
cargo build --workspace --release --target x86_64-unknown-linux-musl

echo "[2/4] Building dm-verity SquashFS root image with zstd..."
mkdir -p "\${WORK_DIR}/boot/limine" "\${WORK_DIR}/LiveOS"
mksquashfs ./rootfs "\${WORK_DIR}/LiveOS/squashfs.img" -comp zstd -Xcompression-level 19 -noappend

echo "[3/4] Installing Limine UEFI x64 bootloader + signed kernel..."
cp ./kernel/vmlinuz-6.12-infinity-hardened "\${WORK_DIR}/boot/vmlinuz"
cp ./kernel/initramfs-pnp.img "\${WORK_DIR}/boot/initramfs.img"
cp ./boot/limine.cfg "\${WORK_DIR}/boot/limine/limine.cfg"

echo "[4/4] Generating hybrid bootable ISO for USB flash drives..."
xorriso -as mkisofs -b boot/limine/limine-bios-cd.bin \\
  -no-emul-boot -boot-load-size 4 -boot-info-table \\
  --efi-boot boot/limine/limine-uefi-cd.bin \\
  -efi-boot-part --efi-boot-image --protective-msdos-label \\
  "\${WORK_DIR}" -o "\${IMG_NAME}"

echo "Done! Flash to USB with: sudo dd if=\${IMG_NAME} of=/dev/sdX bs=4M status=progress oflag=sync"`;

const LIMINE_CFG = `TIMEOUT=1
DEFAULT_ENTRY=Infinity OS Live (x64 Fast Boot + PnP)

:Infinity OS Live (x64 Fast Boot + PnP)
PROTOCOL=linux
KERNEL_PATH=boot:///boot/vmlinuz
MODULE_PATH=boot:///boot/initramfs.img
CMDLINE=quiet splash lockdown=integrity mitigations=auto zram.num_devices=1 infinity.pnp=auto

:Infinity OS Persistent USB (Encrypted Overlay)
PROTOCOL=linux
KERNEL_PATH=boot:///boot/vmlinuz
MODULE_PATH=boot:///boot/initramfs.img
CMDLINE=quiet splash lockdown=integrity infinity.persist=luks2`;

const KERNEL_CONFIG = `# Infinity OS x86_64 Hardened Live Kernel Configuration
CONFIG_64BIT=y
CONFIG_SMP=y
CONFIG_PREEMPT=y
CONFIG_ZRAM=y
CONFIG_SQUASHFS=y
CONFIG_SQUASHFS_ZSTD=y
CONFIG_DM_VERITY=y
CONFIG_SECURITY_LOCKDOWN_LSM=y
CONFIG_SECURITY_LANDLOCK=y
CONFIG_RANDOMIZE_BASE=y
CONFIG_DRM_I915=m
CONFIG_DRM_AMDGPU=m
CONFIG_NVME_CORE=y
CONFIG_USB_UAS=y
CONFIG_IWLWIFI=m`;

export const INITIAL_FS_NODES: FSNode[] = [
  { path: '/', name: '/', parent: '', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home', name: 'home', parent: '/', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home/user', name: 'user', parent: '/home', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home/user/Desktop', name: 'Desktop', parent: '/home/user', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home/user/Documents', name: 'Documents', parent: '/home/user', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home/user/Downloads', name: 'Downloads', parent: '/home/user', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home/user/workspace', name: 'workspace', parent: '/home/user', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home/user/workspace/infinity-os', name: 'infinity-os', parent: '/home/user/workspace', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home/user/workspace/infinity-os/crates', name: 'crates', parent: '/home/user/workspace/infinity-os', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/home/user/workspace/infinity-os/scripts', name: 'scripts', parent: '/home/user/workspace/infinity-os', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/etc', name: 'etc', parent: '/', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/etc/infinity', name: 'infinity', parent: '/etc', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/mnt', name: 'mnt', parent: '/', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'drwxr-xr-x' },
  { path: '/mnt/live-usb', name: 'live-usb', parent: '/mnt', type: 'dir', size: 0, modified: '2026-12-11 06:40', permissions: 'dr-xr-xr-x' },

  // Files
  {
    path: '/home/user/Documents/Quickstart.md',
    name: 'Quickstart.md',
    parent: '/home/user/Documents',
    type: 'file',
    size: 742,
    modified: '2026-12-11 06:41',
    permissions: '-rw-r--r--',
    language: 'markdown',
    content: `# Welcome to Infinity OS 1.4 (x64 Live Edition)

Infinity OS is engineered for speed, safety, and instant laptop portability:
- **Boot Time**: ~565 ms from UEFI stub to Wayland desktop via \`infinity-init\` in Rust.
- **Live USB Native**: Runs completely in compressed LZ4 \`zram\` + verified \`dm-verity\` SquashFS.
- **Rust Userland**: Horizon Browser, CrateFiles File Manager, and ForgeTerm share zero-copy memory safety.
- **Plug-and-Play Hardware**: Hot-plug USB4 docks, NVMe enclosures, Wi-Fi 7, and USB-C audio automatically bind via \`udev-rs\`.

Try opening **ForgeTerm** and running \`ls\`, \`cargo check\`, or \`infofetch\`, or create files here and watch CrateFiles update in real time.`,
  },
  {
    path: '/home/user/Desktop/boot-notes.txt',
    name: 'boot-notes.txt',
    parent: '/home/user/Desktop',
    type: 'file',
    size: 318,
    modified: '2026-12-11 06:41',
    permissions: '-rw-r--r--',
    language: 'text',
    content: `Infinity OS Live Session Notes
-----------------------------
Kernel: 6.12.14-infinity-hardened x86_64
Init: infinity-init (Rust PID 1)
Root: /dev/mapper/live-verity (SquashFS + zram overlay)
Memory Footprint at Idle: 310 MB`,
  },
  {
    path: '/home/user/workspace/infinity-os/Cargo.toml',
    name: 'Cargo.toml',
    parent: '/home/user/workspace/infinity-os',
    type: 'file',
    size: RUST_CARGO_TOML.length,
    modified: '2026-12-11 06:40',
    permissions: '-rw-r--r--',
    language: 'toml',
    content: RUST_CARGO_TOML,
  },
  {
    path: '/home/user/workspace/infinity-os/crates/infinity_init.rs',
    name: 'infinity_init.rs',
    parent: '/home/user/workspace/infinity-os/crates',
    type: 'file',
    size: RUST_INIT_RS.length,
    modified: '2026-12-11 06:40',
    permissions: '-rw-r--r--',
    language: 'rust',
    content: RUST_INIT_RS,
  },
  {
    path: '/home/user/workspace/infinity-os/crates/cratefiles.rs',
    name: 'cratefiles.rs',
    parent: '/home/user/workspace/infinity-os/crates',
    type: 'file',
    size: RUST_CRATEFILES_RS.length,
    modified: '2026-12-11 06:40',
    permissions: '-rw-r--r--',
    language: 'rust',
    content: RUST_CRATEFILES_RS,
  },
  {
    path: '/home/user/workspace/infinity-os/crates/horizon_browser.rs',
    name: 'horizon_browser.rs',
    parent: '/home/user/workspace/infinity-os/crates',
    type: 'file',
    size: RUST_HORIZON_RS.length,
    modified: '2026-12-11 06:40',
    permissions: '-rw-r--r--',
    language: 'rust',
    content: RUST_HORIZON_RS,
  },
  {
    path: '/home/user/workspace/infinity-os/crates/forgeterm.rs',
    name: 'forgeterm.rs',
    parent: '/home/user/workspace/infinity-os/crates',
    type: 'file',
    size: RUST_FORGETERM_RS.length,
    modified: '2026-12-11 06:40',
    permissions: '-rw-r--r--',
    language: 'rust',
    content: RUST_FORGETERM_RS,
  },
  {
    path: '/home/user/workspace/infinity-os/scripts/build-live-iso.sh',
    name: 'build-live-iso.sh',
    parent: '/home/user/workspace/infinity-os/scripts',
    type: 'file',
    size: BUILD_ISO_SH.length,
    modified: '2026-12-11 06:40',
    permissions: '-rwxr-xr-x',
    language: 'bash',
    content: BUILD_ISO_SH,
  },
  {
    path: '/etc/infinity/limine.cfg',
    name: 'limine.cfg',
    parent: '/etc/infinity',
    type: 'file',
    size: LIMINE_CFG.length,
    modified: '2026-12-11 06:40',
    permissions: '-rw-r--r--',
    language: 'conf',
    content: LIMINE_CFG,
  },
  {
    path: '/etc/infinity/kernel_x64.config',
    name: 'kernel_x64.config',
    parent: '/etc/infinity',
    type: 'file',
    size: KERNEL_CONFIG.length,
    modified: '2026-12-11 06:40',
    permissions: '-rw-r--r--',
    language: 'conf',
    content: KERNEL_CONFIG,
  },
  {
    path: '/mnt/live-usb/README_BOOT.txt',
    name: 'README_BOOT.txt',
    parent: '/mnt/live-usb',
    type: 'file',
    size: 420,
    modified: '2026-12-11 06:40',
    permissions: '-r--r--r--',
    language: 'text',
    content: `EFI System Partition (FAT32) + Verified SquashFS LiveOS
-------------------------------------------------------
Image Size: 684 MB (zstd compressed)
Compatible Targets: x86_64 UEFI 2.x Laptops (Intel 8th-15th Gen, AMD Ryzen 3000-9000)
Secure Boot: Signed via Infinity OS MOK / Shim EFI`,
  },
];
