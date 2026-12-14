import React, { useEffect, useMemo, useState } from 'react';
import {
  BatteryCharging,
  Moon,
  Power,
  RotateCcw,
  Sun,
  Volume2,
  Wifi,
  WifiOff,
} from 'lucide-react';
import {
  AppId,
  INITIAL_PNP_DEVICES,
  PnpDevice,
  WALLPAPERS,
} from '../data/infinitySystem';
import { useInfinityFS } from '../hooks/useInfinityFS';
import { AppIcon, InfinityMark } from './OsIcons';
import { WindowFrame, WindowState } from './WindowFrame';
import { HorizonBrowser } from './apps/HorizonBrowser';
import { CrateFiles } from './apps/CrateFiles';
import { ForgeTerm } from './apps/ForgeTerm';
import { KernelDriversApp } from './apps/KernelDriversApp';
import { LiveUsbStudio } from './apps/LiveUsbStudio';
import { SystemSettings } from './apps/SystemSettings';

interface AppMeta {
  id: AppId;
  title: string;
  defaultWidth: number;
  defaultHeight: number;
}

const APPS: AppMeta[] = [
  { id: 'browser', title: 'Horizon Browser', defaultWidth: 940, defaultHeight: 610 },
  { id: 'files', title: 'CrateFiles', defaultWidth: 900, defaultHeight: 580 },
  { id: 'terminal', title: 'ForgeTerm', defaultWidth: 780, defaultHeight: 500 },
  { id: 'kernel', title: 'Kernel & PnP Drivers', defaultWidth: 860, defaultHeight: 580 },
  { id: 'usb', title: 'Live USB Studio', defaultWidth: 940, defaultHeight: 620 },
  { id: 'settings', title: 'Preferences', defaultWidth: 700, defaultHeight: 540 },
];

export function DesktopShell({
  bootTimeMs,
  onReboot,
}: {
  bootTimeMs: number;
  onReboot: () => void;
}) {
  const fs = useInfinityFS();

  const [theme, setTheme] = useState<'dark' | 'light'>(() => {
    try {
      return localStorage.getItem('infinity_theme') === 'light' ? 'light' : 'dark';
    } catch {
      return 'dark';
    }
  });
  const [wallpaperId, setWallpaperId] = useState<string>(() => {
    try {
      return localStorage.getItem('infinity_wallpaper') || 'alpine-obsidian';
    } catch {
      return 'alpine-obsidian';
    }
  });
  const [dockScale, setDockScale] = useState<'compact' | 'standard'>('standard');
  const [wifiEnabled, setWifiEnabled] = useState(true);
  const [launcherOpen, setLauncherOpen] = useState(false);
  const [clock, setClock] = useState(() => new Date());
  const [terminalCwd, setTerminalCwd] = useState('/home/user/workspace/infinity-os');

  const [devices, setDevices] = useState<PnpDevice[]>(INITIAL_PNP_DEVICES);
  const [dmesgLogs, setDmesgLogs] = useState<string[]>([
    '[    0.000000] Linux version 6.12.14-infinity-hardened (rustc 1.86.0) #1 SMP PREEMPT_DYNAMIC x86_64',
    '[    0.042110] efi: Limine x64 EFI stub handoff verified · MOK Secure Boot active',
    '[    0.168400] dm-verity: sha256 root verification enabled on /dev/sda1',
    '[    0.214900] zram0: detected capacity change from 0 to 3774873 (1.8G LZ4 overlay)',
    '[    0.342000] udev-rs: parallel coldplug bound i915_xe, nvme_core, iwlwifi, snd_sof_pci',
    '[    0.565000] infinity-init: compositor active · system ready in 565ms',
  ]);

  const [windows, setWindows] = useState<WindowState[]>(() => {
    const w = typeof window !== 'undefined' ? window.innerWidth : 1280;
    const h = typeof window !== 'undefined' ? window.innerHeight : 800;
    const winW = Math.min(940, Math.max(640, w - 180));
    const winH = Math.min(600, Math.max(440, h - 150));
    return [
      {
        id: 'win-browser',
        appId: 'browser',
        title: 'Horizon Browser',
        x: Math.max(110, Math.round((w - winW) / 2)),
        y: Math.max(48, Math.round((h - winH - 48) / 2)),
        width: winW,
        height: winH,
        minimized: false,
        maximized: false,
        zIndex: 10,
      },
    ];
  });
  const [topZ, setTopZ] = useState(11);

  useEffect(() => {
    const root = document.documentElement;
    if (theme === 'dark') {
      root.classList.add('dark');
    } else {
      root.classList.remove('dark');
    }
    try {
      localStorage.setItem('infinity_theme', theme);
    } catch {
      // ignore
    }
  }, [theme]);

  useEffect(() => {
    try {
      localStorage.setItem('infinity_wallpaper', wallpaperId);
    } catch {
      // ignore
    }
  }, [wallpaperId]);

  useEffect(() => {
    const timer = window.setInterval(() => setClock(new Date()), 15000);
    return () => window.clearInterval(timer);
  }, []);

  const openOrFocusApp = (appId: AppId) => {
    setLauncherOpen(false);
    setWindows((prev) => {
      const existing = prev.find((w) => w.appId === appId);
      const nextZ = topZ + 1;
      setTopZ(nextZ);
      if (existing) {
        return prev.map((w) =>
          w.id === existing.id ? { ...w, minimized: false, zIndex: nextZ } : w
        );
      }
      const meta = APPS.find((a) => a.id === appId)!;
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const offset = (prev.length % 5) * 26;
      const width = Math.min(meta.defaultWidth, vw - 40);
      const height = Math.min(meta.defaultHeight, vh - 132);
      return [
        ...prev,
        {
          id: `win-${appId}-${Date.now()}`,
          appId,
          title: meta.title,
          x: Math.max(24, Math.round((vw - width) / 2) + offset),
          y: Math.max(48, Math.round((vh - height - 56) / 2) + offset),
          width,
          height,
          minimized: false,
          maximized: false,
          zIndex: nextZ,
        },
      ];
    });
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey) return;
      const k = e.key.toLowerCase();
      if (k === 'b') {
        e.preventDefault();
        openOrFocusApp('browser');
      } else if (k === 'e') {
        e.preventDefault();
        openOrFocusApp('files');
      } else if (k === 't') {
        e.preventDefault();
        openOrFocusApp('terminal');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const handleToggleHotplug = (deviceId: string) => {
    setDevices((prev) =>
      prev.map((d) => {
        if (d.id !== deviceId) return d;
        const nextAttached = !d.attached;
        const ts = ((performance.now() / 1000) + 12.4).toFixed(6).padStart(10, ' ');
        setDmesgLogs((logs) => [
          ...logs,
          nextAttached
            ? `[${ts}] udev-rs: attached ${d.bus} ${d.vendorId}:${d.deviceId} (${d.name}) -> bound ${d.driverModule} in ${d.latencyMs}ms`
            : `[${ts}] udev-rs: detached ${d.bus} ${d.vendorId}:${d.deviceId} (${d.name}) -> released ${d.driverModule}`,
        ]);
        return { ...d, attached: nextAttached };
      })
    );
  };

  const activeWindow = useMemo(() => {
    const visible = windows.filter((w) => !w.minimized);
    if (visible.length === 0) return null;
    return visible.reduce((a, b) => (a.zIndex > b.zIndex ? a : b));
  }, [windows]);

  const currentWallpaper =
    WALLPAPERS.find((w) => w.id === wallpaperId) ?? WALLPAPERS[0];

  const handleThemeSwitch = (nextTheme: 'dark' | 'light') => {
    setTheme(nextTheme);
    if (nextTheme === 'light' && wallpaperId === 'alpine-obsidian') {
      setWallpaperId('nordic-daylight');
    } else if (nextTheme === 'dark' && wallpaperId === 'nordic-daylight') {
      setWallpaperId('alpine-obsidian');
    }
  };

  const iconSize = dockScale === 'compact' ? 36 : 44;

  const formattedClock = clock.toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
  });

  return (
    <div
      onClick={() => launcherOpen && setLauncherOpen(false)}
      className="relative w-screen h-screen overflow-hidden select-none bg-slate-950"
    >
      {/* Wallpaper Canvas */}
      {currentWallpaper.url ? (
        <img
          src={currentWallpaper.url}
          alt={currentWallpaper.name}
          referrerPolicy="no-referrer"
          className="absolute inset-0 w-full h-full object-cover"
        />
      ) : (
        <div className="absolute inset-0 bg-gradient-to-br from-slate-900 via-slate-950 to-slate-900" />
      )}
      <div
        className={`absolute inset-0 ${
          theme === 'dark' ? 'bg-slate-950/25' : 'bg-white/10'
        }`}
      />

      {/* Top OS Bar */}
      <header className="relative z-40 h-9 px-3 flex items-center justify-between bg-white/80 dark:bg-slate-950/80 backdrop-blur-xl border-b border-slate-200/70 dark:border-white/10 text-slate-900 dark:text-slate-100">
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              setLauncherOpen((v) => !v);
            }}
            className="flex items-center gap-2 px-2 py-1 rounded-md text-xs font-semibold hover:bg-slate-200/70 dark:hover:bg-slate-800/80 transition-colors whitespace-nowrap shrink-0"
          >
            <InfinityMark className="w-4 h-4 text-sky-500" />
            <span className="font-display">Infinity OS</span>
          </button>

          <span className="text-xs text-slate-500 dark:text-slate-400 truncate max-w-[200px]">
            {activeWindow ? activeWindow.title : 'Desktop'}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setWifiEnabled((v) => !v)}
            aria-label={wifiEnabled ? 'Wi-Fi connected' : 'Wi-Fi disconnected'}
            title={wifiEnabled ? 'Wi-Fi 7 Connected (iwlwifi)' : 'Wi-Fi Disabled'}
            className="p-1.5 rounded-md hover:bg-slate-200/70 dark:hover:bg-slate-800/80 text-slate-700 dark:text-slate-300"
          >
            {wifiEnabled ? <Wifi className="w-3.5 h-3.5" /> : <WifiOff className="w-3.5 h-3.5 text-slate-400" />}
          </button>

          <button
            type="button"
            onClick={() => openOrFocusApp('kernel')}
            aria-label="Hardware & Battery Monitor"
            title="Audio & Power Profile (PipeWire + x64 ACPI)"
            className="hidden sm:flex items-center gap-1.5 px-2 py-1 rounded-md hover:bg-slate-200/70 dark:hover:bg-slate-800/80 text-xs text-slate-700 dark:text-slate-300 tabular-nums"
          >
            <Volume2 className="w-3.5 h-3.5" />
            <BatteryCharging className="w-3.5 h-3.5 text-emerald-500" />
            <span>98%</span>
          </button>

          <button
            type="button"
            onClick={() => handleThemeSwitch(theme === 'dark' ? 'light' : 'dark')}
            aria-label="Toggle Light/Dark Desktop Theme"
            className="p-1.5 rounded-md hover:bg-slate-200/70 dark:hover:bg-slate-800/80 text-slate-700 dark:text-slate-300"
          >
            {theme === 'dark' ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
          </button>

          <span className="px-2 text-xs font-medium tabular-nums whitespace-nowrap shrink-0">
            {formattedClock}
          </span>
        </div>
      </header>

      {/* Application Launcher Popover */}
      {launcherOpen && (
        <div
          onClick={(e) => e.stopPropagation()}
          className="fixed top-11 left-3 z-50 w-72 rounded-xl bg-white/95 dark:bg-slate-900/95 backdrop-blur-xl border border-slate-200 dark:border-slate-800 shadow-2xl p-3 space-y-2 text-slate-900 dark:text-slate-100"
        >
          <div className="px-2 py-1 text-[11px] font-medium text-slate-500">
            Applications · x86_64 Live Session
          </div>
          <div className="space-y-1">
            {APPS.map((app) => (
              <button
                key={app.id}
                type="button"
                onClick={() => openOrFocusApp(app.id)}
                className="w-full flex items-center gap-3 px-2.5 py-2 rounded-lg text-xs font-medium hover:bg-slate-100 dark:hover:bg-slate-800 transition-colors"
              >
                <AppIcon appId={app.id} size={26} />
                <span>{app.title}</span>
              </button>
            ))}
          </div>
          <div className="pt-2 border-t border-slate-200 dark:border-slate-800 flex items-center justify-between gap-2">
            <button
              type="button"
              onClick={onReboot}
              className="flex-1 flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg text-xs font-medium bg-slate-100 dark:bg-slate-800 hover:bg-slate-200 dark:hover:bg-slate-700 transition-colors"
            >
              <RotateCcw className="w-3.5 h-3.5" />
              Reboot USB
            </button>
            <button
              type="button"
              onClick={() => {
                setLauncherOpen(false);
                openOrFocusApp('usb');
              }}
              className="flex-1 flex items-center justify-center gap-1.5 px-3 py-2 rounded-lg text-xs font-medium bg-sky-600 hover:bg-sky-500 text-white transition-colors"
            >
              <Power className="w-3.5 h-3.5" />
              USB Builder
            </button>
          </div>
        </div>
      )}

      {/* Desktop Shortcut Grid (Left Edge) */}
      <div className="relative z-10 p-4 flex flex-col gap-3 w-28">
        {APPS.slice(0, 5).map((app) => (
          <button
            key={app.id}
            type="button"
            onClick={() => openOrFocusApp(app.id)}
            className="group flex flex-col items-center gap-1.5 p-2 rounded-xl hover:bg-white/15 dark:hover:bg-slate-900/45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-400 transition-colors"
          >
            <AppIcon appId={app.id} size={42} className="drop-shadow-md" />
            <span className="text-[11px] font-medium text-white drop-shadow-[0_1px_2px_rgba(0,0,0,0.85)] text-center leading-tight">
              {app.title}
            </span>
          </button>
        ))}
      </div>

      {/* Active Windows */}
      {windows.map((win) => {
        const isActive = activeWindow?.id === win.id;
        return (
          <WindowFrame
            key={win.id}
            win={win}
            isActive={isActive}
            onFocus={() => {
              const nextZ = topZ + 1;
              setTopZ(nextZ);
              setWindows((prev) =>
                prev.map((w) => (w.id === win.id ? { ...w, zIndex: nextZ } : w))
              );
            }}
            onClose={() =>
              setWindows((prev) => prev.filter((w) => w.id !== win.id))
            }
            onMinimize={() =>
              setWindows((prev) =>
                prev.map((w) => (w.id === win.id ? { ...w, minimized: true } : w))
              )
            }
            onToggleMaximize={() =>
              setWindows((prev) =>
                prev.map((w) =>
                  w.id === win.id ? { ...w, maximized: !w.maximized } : w
                )
              )
            }
            onMove={(x, y) =>
              setWindows((prev) =>
                prev.map((w) => (w.id === win.id ? { ...w, x, y } : w))
              )
            }
          >
            {win.appId === 'browser' && (
              <HorizonBrowser onOpenApp={(id) => openOrFocusApp(id)} />
            )}
            {win.appId === 'files' && (
              <CrateFiles
                nodes={fs.nodes}
                listDir={fs.listDir}
                getNode={fs.getNode}
                writeFile={fs.writeFile}
                mkdir={fs.mkdir}
                removeNode={fs.removeNode}
                renameNode={fs.renameNode}
                onOpenTerminalAt={(path) => {
                  setTerminalCwd(path);
                  openOrFocusApp('terminal');
                }}
              />
            )}
            {win.appId === 'terminal' && (
              <ForgeTerm
                initialCwd={terminalCwd}
                nodes={fs.nodes}
                devices={devices}
                dmesgLogs={dmesgLogs}
                listDir={fs.listDir}
                getNode={fs.getNode}
                writeFile={fs.writeFile}
                mkdir={fs.mkdir}
                removeNode={fs.removeNode}
                resetFS={fs.resetFS}
              />
            )}
            {win.appId === 'kernel' && (
              <KernelDriversApp
                devices={devices}
                dmesgLogs={dmesgLogs}
                onToggleHotplug={handleToggleHotplug}
                bootTimeMs={bootTimeMs}
              />
            )}
            {win.appId === 'usb' && <LiveUsbStudio nodes={fs.nodes} />}
            {win.appId === 'settings' && (
              <SystemSettings
                theme={theme}
                onSetTheme={handleThemeSwitch}
                wallpaperId={wallpaperId}
                onSetWallpaper={setWallpaperId}
                dockScale={dockScale}
                onSetDockScale={setDockScale}
                onReboot={onReboot}
              />
            )}
          </WindowFrame>
        );
      })}

      {/* Floating Glass Dock */}
      <nav
        aria-label="Infinity OS Dock"
        className="fixed bottom-3 left-1/2 -translate-x-1/2 z-40 px-2.5 py-2 rounded-2xl bg-white/80 dark:bg-slate-900/80 backdrop-blur-2xl border border-slate-200/80 dark:border-white/12 shadow-2xl flex items-center gap-2"
      >
        {APPS.map((app) => {
          const isOpen = windows.some((w) => w.appId === app.id);
          const isCurrent = activeWindow?.appId === app.id;
          return (
            <button
              key={app.id}
              type="button"
              onClick={() => openOrFocusApp(app.id)}
              title={app.title}
              aria-label={`Launch ${app.title}`}
              className="group relative flex flex-col items-center p-1 rounded-xl transition-transform duration-150 hover:-translate-y-1 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500"
            >
              <AppIcon appId={app.id} size={iconSize} />
              <span className="pointer-events-none opacity-0 group-hover:opacity-100 transition-opacity absolute -top-9 px-2.5 py-1 rounded-md text-[11px] font-medium bg-slate-900 text-white whitespace-nowrap shadow-md">
                {app.title}
              </span>
              <span
                className={`mt-1 h-1 rounded-full transition-all ${
                  isCurrent
                    ? 'w-4 bg-sky-500'
                    : isOpen
                    ? 'w-1.5 bg-slate-400 dark:bg-slate-500'
                    : 'w-0 bg-transparent'
                }`}
              />
            </button>
          );
        })}
      </nav>
    </div>
  );
}
