import React, { useState } from 'react';
import { Cpu, HardDrive, Plug, Shield, ShieldCheck, Usb } from 'lucide-react';
import {
  KERNEL_SECURITY_CONTROLS,
  KernelSecurityControl,
  PnpDevice,
} from '../../data/infinitySystem';

interface KernelDriversAppProps {
  devices: PnpDevice[];
  dmesgLogs: string[];
  onToggleHotplug: (deviceId: string) => void;
  bootTimeMs: number;
}

export function KernelDriversApp({
  devices,
  dmesgLogs,
  onToggleHotplug,
  bootTimeMs,
}: KernelDriversAppProps) {
  const [tab, setTab] = useState<'pnp' | 'security' | 'dmesg'>('pnp');
  const [categoryFilter, setCategoryFilter] = useState<string>('All');
  const [securityControls, setSecurityControls] = useState<KernelSecurityControl[]>(
    KERNEL_SECURITY_CONTROLS
  );

  const categories = ['All', 'Graphics', 'Storage', 'Network', 'Audio', 'Input', 'Dock'];
  const filteredDevices =
    categoryFilter === 'All'
      ? devices
      : devices.filter((d) => d.category === categoryFilter);

  const boundCount = devices.filter((d) => d.attached).length;

  return (
    <div className="flex flex-col h-full bg-white dark:bg-slate-950 text-slate-900 dark:text-slate-100">
      {/* Header Summary Strip */}
      <div className="px-5 py-4 border-b border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-900/40 flex flex-wrap items-center justify-between gap-4">
        <div>
          <h2 className="font-display text-base font-semibold text-slate-900 dark:text-white">
            Kernel 6.12.14-infinity-hardened · x86_64
          </h2>
          <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5 tabular-nums">
            Booted in {bootTimeMs} ms · {boundCount} active PnP drivers · 310 MB RAM idle
          </p>
        </div>

        <div className="flex items-center gap-1 p-1 rounded-lg bg-slate-200/70 dark:bg-slate-800">
          <button
            type="button"
            onClick={() => setTab('pnp')}
            className={`px-3 py-1.5 rounded-md text-xs font-medium whitespace-nowrap shrink-0 transition-colors ${
              tab === 'pnp'
                ? 'bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs'
                : 'text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white'
            }`}
          >
            Plug-and-Play Bus
          </button>
          <button
            type="button"
            onClick={() => setTab('security')}
            className={`px-3 py-1.5 rounded-md text-xs font-medium whitespace-nowrap shrink-0 transition-colors ${
              tab === 'security'
                ? 'bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs'
                : 'text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white'
            }`}
          >
            Kernel Security
          </button>
          <button
            type="button"
            onClick={() => setTab('dmesg')}
            className={`px-3 py-1.5 rounded-md text-xs font-medium whitespace-nowrap shrink-0 transition-colors ${
              tab === 'dmesg'
                ? 'bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs'
                : 'text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white'
            }`}
          >
            Kernel Log (dmesg)
          </button>
        </div>
      </div>

      {/* Main Content */}
      <div className="flex-1 overflow-y-auto p-5">
        {tab === 'pnp' && (
          <div className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-1 overflow-x-auto">
                {categories.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => setCategoryFilter(cat)}
                    className={`px-2.5 py-1 rounded-md text-xs whitespace-nowrap shrink-0 transition-colors ${
                      categoryFilter === cat
                        ? 'bg-sky-600 text-white font-medium'
                        : 'text-slate-600 dark:text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800'
                    }`}
                  >
                    {cat}
                  </button>
                ))}
              </div>
              <span className="text-xs text-slate-500">
                Toggle USB-C / USB4 peripherals to test live udev-rs hotplug binding
              </span>
            </div>

            <div className="border border-slate-200 dark:border-slate-800 rounded-xl overflow-hidden divide-y divide-slate-200 dark:divide-slate-800">
              {filteredDevices.map((dev) => (
                <div
                  key={dev.id}
                  className="px-4 py-3.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3 bg-white dark:bg-slate-900/40"
                >
                  <div className="min-w-0 space-y-1">
                    <div className="flex items-center gap-2">
                      {dev.bus === 'USB4' || dev.bus === 'USB-C' ? (
                        <Usb className="w-4 h-4 text-amber-500 shrink-0" />
                      ) : dev.category === 'Storage' ? (
                        <HardDrive className="w-4 h-4 text-sky-500 shrink-0" />
                      ) : (
                        <Cpu className="w-4 h-4 text-emerald-500 shrink-0" />
                      )}
                      <span className="text-sm font-medium text-slate-900 dark:text-white truncate">
                        {dev.name}
                      </span>
                    </div>
                    <div className="text-xs text-slate-500 dark:text-slate-400">
                      {dev.description}
                    </div>
                    <div className="text-[11px] font-mono text-slate-500 flex flex-wrap items-center gap-2">
                      <span>{dev.bus}</span>
                      <span aria-hidden="true">·</span>
                      <span>
                        {dev.vendorId}:{dev.deviceId}
                      </span>
                      <span aria-hidden="true">·</span>
                      <span className="text-sky-600 dark:text-sky-400">{dev.driverModule}</span>
                      <span aria-hidden="true">·</span>
                      <span className="tabular-nums">Probe {dev.latencyMs}ms</span>
                    </div>
                  </div>

                  <div className="flex items-center gap-3 shrink-0">
                    <span
                      className={`text-xs font-medium ${
                        dev.attached
                          ? 'text-emerald-600 dark:text-emerald-400'
                          : 'text-slate-400'
                      }`}
                    >
                      {dev.attached ? 'Driver Bound' : 'Detached'}
                    </span>
                    {dev.hotpluggable && (
                      <button
                        type="button"
                        onClick={() => onToggleHotplug(dev.id)}
                        className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium whitespace-nowrap shrink-0 transition-colors ${
                          dev.attached
                            ? 'bg-slate-100 dark:bg-slate-800 text-slate-700 dark:text-slate-200 hover:bg-slate-200 dark:hover:bg-slate-700'
                            : 'bg-sky-600 text-white hover:bg-sky-500'
                        }`}
                      >
                        <Plug className="w-3.5 h-3.5" />
                        {dev.attached ? 'Eject USB' : 'Hotplug Device'}
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {tab === 'security' && (
          <div className="space-y-4">
            <div className="p-4 rounded-xl border border-emerald-500/25 bg-emerald-500/5 flex items-start gap-3">
              <ShieldCheck className="w-5 h-5 text-emerald-500 shrink-0 mt-0.5" />
              <div>
                <div className="text-sm font-semibold text-slate-900 dark:text-white">
                  Zero-Trust Live Boot Chain Verified
                </div>
                <p className="text-xs text-slate-600 dark:text-slate-300 mt-0.5 leading-relaxed">
                  All kernel images, initramfs PnP drivers, and Rust userland SquashFS blocks are SHA-256 verified before execution. Host laptop drives remain read-only/unmounted by default.
                </p>
              </div>
            </div>

            <div className="border border-slate-200 dark:border-slate-800 rounded-xl overflow-hidden divide-y divide-slate-200 dark:divide-slate-800">
              {securityControls.map((ctrl) => (
                <div
                  key={ctrl.id}
                  className="px-4 py-3.5 flex items-center justify-between gap-4 bg-white dark:bg-slate-900/40"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <Shield className="w-4 h-4 text-emerald-500 shrink-0" />
                      <span className="text-sm font-medium text-slate-900 dark:text-white">
                        {ctrl.name}
                      </span>
                    </div>
                    <p className="text-xs text-slate-600 dark:text-slate-400 mt-1">
                      {ctrl.summary}
                    </p>
                    <div className="text-[11px] font-mono text-slate-500 mt-1">
                      {ctrl.subsystem} · {ctrl.level}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() =>
                      setSecurityControls((prev) =>
                        prev.map((c) =>
                          c.id === ctrl.id ? { ...c, enabled: !c.enabled } : c
                        )
                      )
                    }
                    className={`px-3 py-1.5 rounded-lg text-xs font-medium whitespace-nowrap shrink-0 border transition-colors ${
                      ctrl.enabled
                        ? 'bg-emerald-600/10 border-emerald-500/30 text-emerald-700 dark:text-emerald-300'
                        : 'bg-slate-100 dark:bg-slate-800 border-slate-300 dark:border-slate-700 text-slate-500'
                    }`}
                  >
                    {ctrl.enabled ? 'Enforced' : 'Bypassed'}
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}

        {tab === 'dmesg' && (
          <div className="rounded-xl border border-slate-800 bg-slate-950 p-4 font-mono text-xs text-slate-300 space-y-1.5">
            {dmesgLogs.map((line, i) => (
              <div key={i} className="leading-relaxed">
                {line}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
