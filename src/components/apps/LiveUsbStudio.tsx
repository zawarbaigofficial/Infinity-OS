import React, { useMemo, useState } from 'react';
import { Check, Copy, Download, HardDrive, ShieldCheck, Usb } from 'lucide-react';
import { FSNode, HARDWARE_LAPTOP_IMAGE } from '../../data/infinitySystem';

interface LiveUsbStudioProps {
  nodes: FSNode[];
}

const GPU_PROFILES = [
  { id: 'auto', label: 'Universal Intel Xe + AMD RDNA (Recommended)', cmd: 'infinity.gpu=auto' },
  { id: 'intel', label: 'Intel Arc / Iris Xe Low-Power', cmd: 'i915.enable_guc=3' },
  { id: 'amd', label: 'AMD Ryzen RDNA2 / RDNA3', cmd: 'amdgpu.dc=1' },
  { id: 'nvidia', label: 'NVIDIA Turing+ Open Kernel Module', cmd: 'nvidia-drm.modeset=1' },
];

const PERSISTENCE_MODES = [
  { id: 'ram', label: 'Stateless Live RAM (Zero Disk Trace)', arg: 'zram.num_devices=1' },
  { id: 'luks4', label: '4 GB Encrypted LUKS2 USB Overlay', arg: 'infinity.persist=luks2,4G' },
  { id: 'luks16', label: '16 GB Encrypted LUKS2 USB Overlay', arg: 'infinity.persist=luks2,16G' },
];

export function LiveUsbStudio({ nodes }: LiveUsbStudioProps) {
  const [gpuProfile, setGpuProfile] = useState(GPU_PROFILES[0]);
  const [persistMode, setPersistMode] = useState(PERSISTENCE_MODES[0]);
  const [bootTarget, setBootTarget] = useState<'uefi' | 'hybrid'>('uefi');
  const [usbDevice, setUsbDevice] = useState('/dev/sda');
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const sourceFiles = useMemo(
    () =>
      nodes.filter(
        (n) =>
          n.type === 'file' &&
          (n.path.startsWith('/home/user/workspace/infinity-os') ||
            n.path.startsWith('/etc/infinity'))
      ),
    [nodes]
  );

  const [selectedFilePath, setSelectedFilePath] = useState(
    '/home/user/workspace/infinity-os/scripts/build-live-iso.sh'
  );

  const selectedFile =
    sourceFiles.find((f) => f.path === selectedFilePath) ?? sourceFiles[0];

  const generatedBootCmdline = `quiet splash lockdown=integrity mitigations=auto ${gpuProfile.cmd} ${persistMode.arg} infinity.pnp=auto`;

  const flashCommand = `sudo dd if=infinity-os-1.4-x86_64-${bootTarget}.iso of=${usbDevice} bs=4M status=progress oflag=sync`;

  const copyText = (key: string, text: string) => {
    navigator.clipboard?.writeText(text);
    setCopiedKey(key);
    window.setTimeout(() => setCopiedKey(null), 1500);
  };

  const downloadFile = (filename: string, content: string) => {
    const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  };

  const downloadWorkspaceBundle = () => {
    const script = [
      '#!/usr/bin/env bash',
      'set -euo pipefail',
      '# Infinity OS 1.4 x86_64 Rust Workspace & Live ISO Scaffold',
      'mkdir -p infinity-os/crates infinity-os/scripts infinity-os/boot infinity-os/kernel',
      ...sourceFiles.flatMap((file) => {
        const rel = file.path
          .replace('/home/user/workspace/infinity-os/', 'infinity-os/')
          .replace('/etc/infinity/', 'infinity-os/boot/');
        return [
          `cat <<'EOF_INFINITY' > "${rel}"`,
          file.content ?? '',
          'EOF_INFINITY',
        ];
      }),
      'chmod +x infinity-os/scripts/build-live-iso.sh',
      'echo "Scaffolded Infinity OS workspace in ./infinity-os"',
    ].join('\n');
    downloadFile('setup-infinity-os-workspace.sh', script);
  };

  return (
    <div className="flex flex-col h-full bg-white dark:bg-slate-950 text-slate-900 dark:text-slate-100 overflow-y-auto">
      <div className="p-5 space-y-6">
        {/* Hero Card */}
        <div className="grid grid-cols-1 lg:grid-cols-5 gap-5 items-stretch">
          <div className="lg:col-span-2 rounded-xl overflow-hidden border border-slate-200 dark:border-slate-800 bg-slate-900">
            <img
              src={HARDWARE_LAPTOP_IMAGE}
              alt="Infinity OS running from titanium USB-C flash drive on x64 laptop"
              referrerPolicy="no-referrer"
              className="w-full h-48 lg:h-full object-cover"
            />
          </div>

          <div className="lg:col-span-3 flex flex-col justify-between p-5 rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-900/50 space-y-4">
            <div>
              <div className="text-xs font-medium text-amber-600 dark:text-amber-400">
                x86_64 Live USB Studio · 684 MB SquashFS Image
              </div>
              <h2 className="font-display text-xl font-semibold text-slate-900 dark:text-white mt-1">
                Boot Infinity OS from USB on any x64 laptop
              </h2>
              <p className="text-xs text-slate-600 dark:text-slate-300 mt-1.5 leading-relaxed">
                Configure your hardware profile, persistence mode, and download the complete Rust userland workspace and Limine UEFI Live ISO builder script.
              </p>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className="block text-[11px] font-medium text-slate-500 mb-1">
                  Laptop GPU & PnP Profile
                </label>
                <select
                  value={gpuProfile.id}
                  onChange={(e) =>
                    setGpuProfile(GPU_PROFILES.find((p) => p.id === e.target.value) ?? GPU_PROFILES[0])
                  }
                  className="w-full px-3 py-2 text-xs rounded-lg bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 focus:outline-none focus:ring-2 focus:ring-sky-500"
                >
                  {GPU_PROFILES.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.label}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label className="block text-[11px] font-medium text-slate-500 mb-1">
                  USB Persistence Mode
                </label>
                <select
                  value={persistMode.id}
                  onChange={(e) =>
                    setPersistMode(
                      PERSISTENCE_MODES.find((p) => p.id === e.target.value) ?? PERSISTENCE_MODES[0]
                    )
                  }
                  className="w-full px-3 py-2 text-xs rounded-lg bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 focus:outline-none focus:ring-2 focus:ring-sky-500"
                >
                  {PERSISTENCE_MODES.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
              <div className="flex items-center gap-1 p-1 rounded-lg bg-slate-200/70 dark:bg-slate-800">
                <button
                  type="button"
                  onClick={() => setBootTarget('uefi')}
                  className={`px-3 py-1.5 rounded-md text-xs font-medium whitespace-nowrap shrink-0 ${
                    bootTarget === 'uefi'
                      ? 'bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs'
                      : 'text-slate-600 dark:text-slate-400'
                  }`}
                >
                  UEFI x64 Secure Boot
                </button>
                <button
                  type="button"
                  onClick={() => setBootTarget('hybrid')}
                  className={`px-3 py-1.5 rounded-md text-xs font-medium whitespace-nowrap shrink-0 ${
                    bootTarget === 'hybrid'
                      ? 'bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs'
                      : 'text-slate-600 dark:text-slate-400'
                  }`}
                >
                  UEFI + Legacy BIOS
                </button>
              </div>

              <button
                type="button"
                onClick={downloadWorkspaceBundle}
                className="inline-flex items-center gap-2 px-4 py-2 rounded-lg text-xs font-medium bg-sky-600 hover:bg-sky-500 text-white whitespace-nowrap shrink-0 transition-colors"
              >
                <Download className="w-3.5 h-3.5" />
                Export Rust & ISO Setup Script
              </button>
            </div>
          </div>
        </div>

        {/* Kernel Cmdline & Flashing Steps */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-800 space-y-2.5">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 text-xs font-semibold">
                <ShieldCheck className="w-4 h-4 text-emerald-500" />
                Generated Kernel Boot Parameters
              </div>
              <button
                type="button"
                onClick={() => copyText('cmdline', generatedBootCmdline)}
                className="inline-flex items-center gap-1 text-xs text-sky-600 dark:text-sky-400 hover:underline"
              >
                {copiedKey === 'cmdline' ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                {copiedKey === 'cmdline' ? 'Copied' : 'Copy'}
              </button>
            </div>
            <pre className="p-3 rounded-lg bg-slate-950 text-slate-200 font-mono text-[11px] overflow-x-auto leading-relaxed">
              {generatedBootCmdline}
            </pre>
          </div>

          <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-800 space-y-2.5">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-semibold">
                <Usb className="w-4 h-4 text-amber-500" />
                Flash to USB Drive ({usbDevice})
              </div>
              <div className="flex items-center gap-2">
                <select
                  value={usbDevice}
                  onChange={(e) => setUsbDevice(e.target.value)}
                  aria-label="Target USB device node"
                  className="px-2 py-1 text-[11px] font-mono rounded bg-slate-100 dark:bg-slate-900 border border-slate-200 dark:border-slate-800"
                >
                  <option value="/dev/sda">/dev/sda (32 GB USB-C)</option>
                  <option value="/dev/sdb">/dev/sdb (64 GB USB 3.2)</option>
                  <option value="/dev/disk2">/dev/disk2 (macOS)</option>
                </select>
                <button
                  type="button"
                  onClick={() => copyText('flash', flashCommand)}
                  className="inline-flex items-center gap-1 text-xs text-sky-600 dark:text-sky-400 hover:underline"
                >
                  {copiedKey === 'flash' ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                  {copiedKey === 'flash' ? 'Copied' : 'Copy'}
                </button>
              </div>
            </div>
            <pre className="p-3 rounded-lg bg-slate-950 text-slate-200 font-mono text-[11px] overflow-x-auto leading-relaxed">
              {flashCommand}
            </pre>
          </div>
        </div>

        {/* Rust Workspace & ISO Script Explorer */}
        <div className="border border-slate-200 dark:border-slate-800 rounded-xl overflow-hidden">
          <div className="px-4 py-3 border-b border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/60 flex items-center justify-between gap-3">
            <div className="flex items-center gap-2 text-xs font-semibold">
              <HardDrive className="w-4 h-4 text-sky-500" />
              Rust Userland & Live ISO Build Sources
            </div>
            {selectedFile && (
              <button
                type="button"
                onClick={() => downloadFile(selectedFile.name, selectedFile.content ?? '')}
                className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-medium bg-white dark:bg-slate-800 border border-slate-200 dark:border-slate-700 hover:bg-slate-100 dark:hover:bg-slate-700"
              >
                <Download className="w-3.5 h-3.5" />
                Download {selectedFile.name}
              </button>
            )}
          </div>

          <div className="grid grid-cols-1 md:grid-cols-3 min-h-[260px]">
            <div className="border-b md:border-b-0 md:border-r border-slate-200 dark:border-slate-800 p-2 space-y-1 bg-slate-50/40 dark:bg-slate-900/20">
              {sourceFiles.map((file) => (
                <button
                  key={file.path}
                  type="button"
                  onClick={() => setSelectedFilePath(file.path)}
                  className={`w-full text-left px-3 py-2 rounded-lg text-xs font-mono transition-colors ${
                    selectedFile?.path === file.path
                      ? 'bg-sky-600 text-white font-medium'
                      : 'text-slate-700 dark:text-slate-300 hover:bg-slate-200/60 dark:hover:bg-slate-800/60'
                  }`}
                >
                  <div className="truncate">{file.name}</div>
                  <div
                    className={`text-[10px] truncate ${
                      selectedFile?.path === file.path ? 'text-sky-100' : 'text-slate-400'
                    }`}
                  >
                    {file.path}
                  </div>
                </button>
              ))}
            </div>

            <div className="md:col-span-2 bg-slate-950 text-slate-200 p-4 overflow-auto max-h-80">
              <pre className="font-mono text-[11px] leading-relaxed whitespace-pre">
                {selectedFile?.content}
              </pre>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
