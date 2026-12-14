import React, { useState } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  Code2,
  ExternalLink,
  Globe,
  Home,
  Lock,
  Plus,
  RotateCw,
  ShieldCheck,
  X,
} from 'lucide-react';
import { AppId, HARDWARE_LAPTOP_IMAGE } from '../../data/infinitySystem';

interface BrowserTab {
  id: string;
  title: string;
  url: string;
  history: string[];
  historyIndex: number;
}

const BOOKMARKS = [
  { label: 'Infinity Start', url: 'infinity://home' },
  { label: 'Rust Crates', url: 'infinity://crates' },
  { label: 'Kernel Security', url: 'infinity://security' },
  { label: 'Hardware HCL', url: 'infinity://hardware' },
  { label: 'Localhost:3000', url: 'infinity://localhost' },
];

function getPageTitle(url: string): string {
  if (url === 'infinity://home') return 'Horizon Start · Infinity OS';
  if (url === 'infinity://crates') return 'Rust Userland Crates';
  if (url === 'infinity://security') return 'Hardened x64 Kernel Audit';
  if (url === 'infinity://hardware') return 'x64 Laptop Plug-and-Play HCL';
  if (url === 'infinity://localhost') return 'Localhost Dev Preview';
  try {
    const parsed = new URL(url.startsWith('http') ? url : `https://${url}`);
    return parsed.hostname;
  } catch {
    return url;
  }
}

export function HorizonBrowser({
  onOpenApp,
}: {
  onOpenApp: (appId: AppId) => void;
}) {
  const [tabs, setTabs] = useState<BrowserTab[]>([
    {
      id: 'tab-1',
      title: 'Horizon Start · Infinity OS',
      url: 'infinity://home',
      history: ['infinity://home'],
      historyIndex: 0,
    },
  ]);
  const [activeTabId, setActiveTabId] = useState('tab-1');
  const [addressInput, setAddressInput] = useState('infinity://home');
  const [showDevTools, setShowDevTools] = useState(false);

  const activeTab = tabs.find((t) => t.id === activeTabId) ?? tabs[0];

  const navigate = (rawUrl: string) => {
    let target = rawUrl.trim();
    if (!target) return;
    if (!target.startsWith('infinity://') && !target.startsWith('http://') && !target.startsWith('https://')) {
      if (target.includes('.') && !target.includes(' ')) {
        target = `https://${target}`;
      } else {
        target = `infinity://search?q=${encodeURIComponent(target)}`;
      }
    }

    setTabs((prev) =>
      prev.map((tab) => {
        if (tab.id !== activeTab.id) return tab;
        const nextHistory = [...tab.history.slice(0, tab.historyIndex + 1), target];
        return {
          ...tab,
          url: target,
          title: getPageTitle(target),
          history: nextHistory,
          historyIndex: nextHistory.length - 1,
        };
      })
    );
    setAddressInput(target);
  };

  const goBack = () => {
    if (activeTab.historyIndex <= 0) return;
    const nextIdx = activeTab.historyIndex - 1;
    const nextUrl = activeTab.history[nextIdx];
    setTabs((prev) =>
      prev.map((t) =>
        t.id === activeTab.id
          ? { ...t, historyIndex: nextIdx, url: nextUrl, title: getPageTitle(nextUrl) }
          : t
      )
    );
    setAddressInput(nextUrl);
  };

  const goForward = () => {
    if (activeTab.historyIndex >= activeTab.history.length - 1) return;
    const nextIdx = activeTab.historyIndex + 1;
    const nextUrl = activeTab.history[nextIdx];
    setTabs((prev) =>
      prev.map((t) =>
        t.id === activeTab.id
          ? { ...t, historyIndex: nextIdx, url: nextUrl, title: getPageTitle(nextUrl) }
          : t
      )
    );
    setAddressInput(nextUrl);
  };

  const addTab = () => {
    const id = `tab-${Date.now()}`;
    setTabs((prev) => [
      ...prev,
      {
        id,
        title: 'Horizon Start · Infinity OS',
        url: 'infinity://home',
        history: ['infinity://home'],
        historyIndex: 0,
      },
    ]);
    setActiveTabId(id);
    setAddressInput('infinity://home');
  };

  const closeTab = (id: string) => {
    if (tabs.length === 1) return;
    const filtered = tabs.filter((t) => t.id !== id);
    setTabs(filtered);
    if (activeTabId === id) {
      const next = filtered[filtered.length - 1];
      setActiveTabId(next.id);
      setAddressInput(next.url);
    }
  };

  const selectTab = (tab: BrowserTab) => {
    setActiveTabId(tab.id);
    setAddressInput(tab.url);
  };

  const renderPage = (url: string) => {
    if (url === 'infinity://home') {
      return (
        <div className="max-w-4xl mx-auto px-6 py-10 space-y-10">
          <div className="space-y-3">
            <p className="text-xs font-medium text-sky-600 dark:text-sky-400">
              Horizon Browser · Rust WebRender Engine · Landlock Tab Sandbox
            </p>
            <h1 className="font-display text-3xl font-semibold tracking-tight text-slate-900 dark:text-white">
              Fast, memory-safe browsing built for live x64 sessions.
            </h1>
            <p className="text-sm text-slate-600 dark:text-slate-300 max-w-2xl leading-relaxed">
              Horizon isolates every tab inside an unprivileged Linux Landlock + Seccomp-BPF process with Rustls TLS 1.3 and encrypted DNS-over-HTTPS enabled by default.
            </p>
          </div>

          <form
            onSubmit={(e) => {
              e.preventDefault();
              const input = new FormData(e.currentTarget).get('query')?.toString() || '';
              navigate(input);
            }}
            className="flex gap-2"
          >
            <input
              name="query"
              type="text"
              placeholder="Search Infinity docs or enter a URL (e.g. infinity://crates or https://rust-lang.org)"
              className="flex-1 px-4 py-2.5 text-sm rounded-lg bg-slate-100 dark:bg-slate-800/80 border border-slate-200 dark:border-slate-700 text-slate-900 dark:text-slate-100 focus:outline-none focus:ring-2 focus:ring-sky-500"
            />
            <button
              type="submit"
              className="px-4 py-2.5 text-sm font-medium rounded-lg bg-sky-600 hover:bg-sky-500 text-white transition-colors whitespace-nowrap shrink-0"
            >
              Navigate
            </button>
          </form>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <button
              type="button"
              onClick={() => navigate('infinity://crates')}
              className="text-left p-5 rounded-xl border border-slate-200 dark:border-slate-800 hover:border-sky-500/50 bg-slate-50/70 dark:bg-slate-900/60 transition-colors"
            >
              <div className="text-sm font-semibold text-slate-900 dark:text-white mb-1">
                01. Rust Userland Crates
              </div>
              <p className="text-xs text-slate-600 dark:text-slate-400 leading-relaxed">
                Inspect how CrateFiles, Horizon, and infinity-init compile with LTO to under 14 MB total binary footprint.
              </p>
            </button>

            <button
              type="button"
              onClick={() => navigate('infinity://security')}
              className="text-left p-5 rounded-xl border border-slate-200 dark:border-slate-800 hover:border-sky-500/50 bg-slate-50/70 dark:bg-slate-900/60 transition-colors"
            >
              <div className="text-sm font-semibold text-slate-900 dark:text-white mb-1">
                02. Hardened Live Kernel
              </div>
              <p className="text-xs text-slate-600 dark:text-slate-400 leading-relaxed">
                dm-verity read-only SquashFS root paired with LZ4 zram overlay and integrity Lockdown LSM.
              </p>
            </button>

            <button
              type="button"
              onClick={() => navigate('infinity://hardware')}
              className="text-left p-5 rounded-xl border border-slate-200 dark:border-slate-800 hover:border-sky-500/50 bg-slate-50/70 dark:bg-slate-900/60 transition-colors"
            >
              <div className="text-sm font-semibold text-slate-900 dark:text-white mb-1">
                03. x64 Laptop Hardware Matrix
              </div>
              <p className="text-xs text-slate-600 dark:text-slate-400 leading-relaxed">
                Automatic plug-and-play probing for Intel/AMD graphics, Wi-Fi 7, NVMe SSDs, and USB4 docks.
              </p>
            </button>

            <button
              type="button"
              onClick={() => onOpenApp('usb')}
              className="text-left p-5 rounded-xl border border-slate-200 dark:border-slate-800 hover:border-sky-500/50 bg-slate-50/70 dark:bg-slate-900/60 transition-colors"
            >
              <div className="text-sm font-semibold text-slate-900 dark:text-white mb-1">
                04. Create Bootable USB Drive
              </div>
              <p className="text-xs text-slate-600 dark:text-slate-400 leading-relaxed">
                Configure an x64 UEFI Live USB image and export the Rust workspace and ISO build script.
              </p>
            </button>
          </div>
        </div>
      );
    }

    if (url === 'infinity://crates') {
      const crates = [
        { name: 'infinity-init', version: '1.4.0', size: '420 KB', role: 'Parallel Rust PID 1 init replacing systemd for <600ms boot' },
        { name: 'horizon-browser', version: '1.4.0', size: '6.8 MB', role: 'Sandboxed WebRender + Rustls browser with per-tab Landlock jails' },
        { name: 'cratefiles', version: '1.4.0', size: '1.9 MB', role: 'Zero-copy directory scanner, live code previewer, and USB mount manager' },
        { name: 'forgeterm', version: '1.4.0', size: '1.4 MB', role: 'GPU-accelerated PTY terminal emulator with 10k scrollback ring buffer' },
        { name: 'udev-rs', version: '1.4.0', size: '510 KB', role: 'Netlink hotplug daemon binding PCIe, USB4, Wi-Fi, and Audio modules' },
      ];
      return (
        <div className="max-w-4xl mx-auto px-6 py-8 space-y-6">
          <div className="flex items-center justify-between gap-4">
            <div>
              <h2 className="font-display text-2xl font-semibold text-slate-900 dark:text-white">
                Infinity OS Rust Workspace
              </h2>
              <p className="text-sm text-slate-600 dark:text-slate-400 mt-1">
                Static musl-linked binaries built with LTO and zero garbage-collector pauses.
              </p>
            </div>
            <button
              type="button"
              onClick={() => onOpenApp('files')}
              className="px-3.5 py-2 text-xs font-medium rounded-lg bg-sky-600 hover:bg-sky-500 text-white whitespace-nowrap shrink-0"
            >
              Browse Source in CrateFiles
            </button>
          </div>

          <div className="border border-slate-200 dark:border-slate-800 rounded-xl overflow-hidden divide-y divide-slate-200 dark:divide-slate-800">
            {crates.map((c) => (
              <div key={c.name} className="px-5 py-4 flex items-center justify-between gap-4 bg-white dark:bg-slate-900/50">
                <div>
                  <div className="font-mono text-sm font-semibold text-slate-900 dark:text-white">
                    {c.name} <span className="text-xs font-normal text-slate-500 ml-1">v{c.version}</span>
                  </div>
                  <p className="text-xs text-slate-600 dark:text-slate-400 mt-0.5">{c.role}</p>
                </div>
                <div className="font-mono text-xs tabular-nums text-slate-700 dark:text-slate-300 shrink-0">
                  {c.size}
                </div>
              </div>
            ))}
          </div>
        </div>
      );
    }

    if (url === 'infinity://security') {
      return (
        <div className="max-w-4xl mx-auto px-6 py-8 space-y-6">
          <div className="flex items-center justify-between gap-4">
            <div>
              <h2 className="font-display text-2xl font-semibold text-slate-900 dark:text-white">
                Kernel Security & Live USB Integrity
              </h2>
              <p className="text-sm text-slate-600 dark:text-slate-400 mt-1">
                Every live boot verifies block hashes from UEFI shim through SquashFS userland.
              </p>
            </div>
            <button
              type="button"
              onClick={() => onOpenApp('kernel')}
              className="px-3.5 py-2 text-xs font-medium rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white whitespace-nowrap shrink-0"
            >
              Open Kernel Monitor
            </button>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-800">
              <div className="text-xs text-slate-500">Root Filesystem</div>
              <div className="font-display text-lg font-semibold text-slate-900 dark:text-white mt-1">
                dm-verity + SquashFS
              </div>
              <p className="text-xs text-slate-600 dark:text-slate-400 mt-1.5">
                Immutable OS root verified per 4KB block; live changes stay inside volatile compressed zram.
              </p>
            </div>
            <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-800">
              <div className="text-xs text-slate-500">Memory Safety</div>
              <div className="font-display text-lg font-semibold text-slate-900 dark:text-white mt-1">
                Rust Userland + KASLR
              </div>
              <p className="text-xs text-slate-600 dark:text-slate-400 mt-1.5">
                Core shell, browser, file manager, and init daemon eliminate buffer overflows by design.
              </p>
            </div>
            <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-800">
              <div className="text-xs text-slate-500">Host Isolation</div>
              <div className="font-display text-lg font-semibold text-slate-900 dark:text-white mt-1">
                Non-Destructive Probe
              </div>
              <p className="text-xs text-slate-600 dark:text-slate-400 mt-1.5">
                Internal laptop NVMe drives remain unmounted unless the user explicitly unlocks them.
              </p>
            </div>
          </div>
        </div>
      );
    }

    if (url === 'infinity://hardware') {
      return (
        <div className="max-w-4xl mx-auto px-6 py-8 space-y-6">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-6 items-stretch">
            <div className="rounded-xl overflow-hidden border border-slate-200 dark:border-slate-800 bg-slate-900">
              <img
                src={HARDWARE_LAPTOP_IMAGE}
                alt="x64 ultrabook running Infinity OS from titanium USB-C flash drive"
                referrerPolicy="no-referrer"
                className="w-full h-56 md:h-full object-cover"
              />
            </div>
            <div className="flex flex-col justify-center space-y-4">
              <h2 className="font-display text-2xl font-semibold text-slate-900 dark:text-white">
                Plug-and-Play x64 Laptop Support
              </h2>
              <p className="text-sm text-slate-600 dark:text-slate-300 leading-relaxed">
                Boot directly from any USB-A or USB-C flash drive on Intel Core (8th Gen+) and AMD Ryzen laptops. Graphics, Wi-Fi 6E/7, Precision trackpads, and USB4 docks configure automatically in under 250ms.
              </p>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => onOpenApp('kernel')}
                  className="px-4 py-2 text-xs font-medium rounded-lg bg-sky-600 hover:bg-sky-500 text-white whitespace-nowrap shrink-0"
                >
                  Test Hotplug Drivers
                </button>
                <button
                  type="button"
                  onClick={() => onOpenApp('usb')}
                  className="px-4 py-2 text-xs font-medium rounded-lg border border-slate-300 dark:border-slate-700 text-slate-700 dark:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800 whitespace-nowrap shrink-0"
                >
                  USB Flash Guide
                </button>
              </div>
            </div>
          </div>
        </div>
      );
    }

    if (url === 'infinity://localhost') {
      return (
        <div className="max-w-3xl mx-auto px-6 py-10 space-y-4">
          <div className="p-6 rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/60 space-y-3">
            <div className="text-xs font-mono text-emerald-600 dark:text-emerald-400">
              127.0.0.1:3000 · Bound to loopback interface
            </div>
            <h2 className="font-display text-xl font-semibold text-slate-900 dark:text-white">
              Local Developer Server Preview
            </h2>
            <p className="text-sm text-slate-600 dark:text-slate-300">
              Your Infinity OS live environment includes Rust <code className="font-mono text-xs">cargo</code>, Node.js, and isolated loopback networking so you can develop web apps and Rust services straight from a bootable USB drive.
            </p>
            <button
              type="button"
              onClick={() => onOpenApp('terminal')}
              className="px-3.5 py-2 text-xs font-medium rounded-lg bg-slate-900 dark:bg-white text-white dark:text-slate-900 whitespace-nowrap shrink-0"
            >
              Launch ForgeTerm
            </button>
          </div>
        </div>
      );
    }

    if (url.startsWith('infinity://search?q=')) {
      const q = decodeURIComponent(url.split('q=')[1] || '');
      return (
        <div className="max-w-3xl mx-auto px-6 py-8 space-y-5">
          <h2 className="font-display text-xl font-semibold text-slate-900 dark:text-white">
            Local Index Results for “{q}”
          </h2>
          <div className="space-y-3">
            {BOOKMARKS.map((b) => (
              <button
                key={b.url}
                type="button"
                onClick={() => navigate(b.url)}
                className="w-full text-left p-4 rounded-xl border border-slate-200 dark:border-slate-800 hover:border-sky-500/50 transition-colors"
              >
                <div className="text-sm font-medium text-sky-600 dark:text-sky-400">{b.label}</div>
                <div className="text-xs font-mono text-slate-500 mt-0.5">{b.url}</div>
              </button>
            ))}
          </div>
        </div>
      );
    }

    // External HTTPS URL rendering inside sandboxed iframe + fallback notice
    return (
      <div className="flex-1 flex flex-col h-full">
        <div className="px-4 py-2 bg-amber-500/10 border-b border-amber-500/20 flex items-center justify-between gap-4 text-xs text-amber-800 dark:text-amber-300">
          <span>
            Rendering external site inside Horizon sandbox. Sites with strict X-Frame-Options headers can be opened in a host tab.
          </span>
          <a
            href={url}
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1 font-medium underline whitespace-nowrap shrink-0"
          >
            Open Externally <ExternalLink className="w-3 h-3" />
          </a>
        </div>
        <iframe
          src={url}
          title={activeTab.title}
          sandbox="allow-scripts allow-same-origin allow-forms"
          className="w-full flex-1 bg-white border-0"
        />
      </div>
    );
  };

  return (
    <div className="flex flex-col h-full bg-white dark:bg-slate-950 text-slate-900 dark:text-slate-100">
      {/* Tab Strip */}
      <div className="flex items-center gap-1 px-2 pt-2 bg-slate-100 dark:bg-slate-900 border-b border-slate-200 dark:border-slate-800 overflow-x-auto">
        {tabs.map((tab) => {
          const isCurrent = tab.id === activeTab.id;
          return (
            <div
              key={tab.id}
              onClick={() => selectTab(tab)}
              className={`group flex items-center gap-2 px-3 py-1.5 rounded-t-lg text-xs cursor-pointer max-w-[200px] min-w-[120px] border-t border-x transition-colors ${
                isCurrent
                  ? 'bg-white dark:bg-slate-950 border-slate-200 dark:border-slate-800 text-slate-900 dark:text-white font-medium'
                  : 'bg-transparent border-transparent text-slate-500 dark:text-slate-400 hover:bg-slate-200/60 dark:hover:bg-slate-800/60'
              }`}
            >
              <Globe className="w-3.5 h-3.5 shrink-0 text-sky-500" />
              <span className="truncate flex-1">{tab.title}</span>
              {tabs.length > 1 && (
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    closeTab(tab.id);
                  }}
                  aria-label={`Close ${tab.title}`}
                  className="p-0.5 rounded hover:bg-slate-200 dark:hover:bg-slate-700 text-slate-400 hover:text-slate-700 dark:hover:text-white"
                >
                  <X className="w-3 h-3" />
                </button>
              )}
            </div>
          );
        })}
        <button
          type="button"
          onClick={addTab}
          aria-label="New Tab"
          className="p-1.5 rounded-md text-slate-500 hover:text-slate-900 dark:hover:text-white hover:bg-slate-200 dark:hover:bg-slate-800 shrink-0"
        >
          <Plus className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* Toolbar */}
      <div className="flex items-center gap-2 px-3 py-2 border-b border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950">
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={goBack}
            disabled={activeTab.historyIndex <= 0}
            aria-label="Back"
            className="p-1.5 rounded-md text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800 disabled:opacity-35"
          >
            <ArrowLeft className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={goForward}
            disabled={activeTab.historyIndex >= activeTab.history.length - 1}
            aria-label="Forward"
            className="p-1.5 rounded-md text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800 disabled:opacity-35"
          >
            <ArrowRight className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={() => navigate(activeTab.url)}
            aria-label="Reload"
            className="p-1.5 rounded-md text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <RotateCw className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => navigate('infinity://home')}
            aria-label="Home"
            className="p-1.5 rounded-md text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <Home className="w-4 h-4" />
          </button>
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            navigate(addressInput);
          }}
          className="flex-1 flex items-center gap-2 px-3 py-1.5 rounded-lg bg-slate-100 dark:bg-slate-900 border border-slate-200 dark:border-slate-800 focus-within:ring-2 focus-within:ring-sky-500"
        >
          <Lock className="w-3.5 h-3.5 text-emerald-500 shrink-0" />
          <input
            type="text"
            value={addressInput}
            onChange={(e) => setAddressInput(e.target.value)}
            aria-label="Address bar"
            className="w-full bg-transparent text-xs font-mono text-slate-800 dark:text-slate-200 focus:outline-none"
          />
        </form>

        <button
          type="button"
          onClick={() => setShowDevTools((v) => !v)}
          className={`flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs font-medium whitespace-nowrap shrink-0 transition-colors ${
            showDevTools
              ? 'bg-sky-600 text-white'
              : 'text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800'
          }`}
        >
          <Code2 className="w-3.5 h-3.5" />
          Inspector
        </button>
      </div>

      {/* Bookmarks Bar */}
      <div className="flex items-center gap-1 px-3 py-1.5 border-b border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-900/40 overflow-x-auto">
        {BOOKMARKS.map((bm) => (
          <button
            key={bm.url}
            type="button"
            onClick={() => navigate(bm.url)}
            className={`px-2.5 py-1 rounded-md text-xs whitespace-nowrap shrink-0 transition-colors ${
              activeTab.url === bm.url
                ? 'bg-white dark:bg-slate-800 text-slate-900 dark:text-white font-medium shadow-xs'
                : 'text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white'
            }`}
          >
            {bm.label}
          </button>
        ))}
      </div>

      {/* Viewport + Optional DevTools */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        <div className="flex-1 overflow-y-auto flex flex-col">
          {renderPage(activeTab.url)}
        </div>

        {showDevTools && (
          <aside className="w-72 border-l border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/90 p-4 flex flex-col gap-4 overflow-y-auto shrink-0">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-slate-900 dark:text-white">
                Horizon Sandbox Telemetry
              </span>
              <ShieldCheck className="w-4 h-4 text-emerald-500" />
            </div>
            <div className="space-y-2.5 text-xs font-mono">
              <div className="p-2.5 rounded-lg border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950">
                <div className="text-slate-500 text-[11px]">Tab Process</div>
                <div className="text-slate-900 dark:text-slate-100 mt-0.5">horizon-tab · PID 1482</div>
              </div>
              <div className="p-2.5 rounded-lg border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950">
                <div className="text-slate-500 text-[11px]">Security Jail</div>
                <div className="text-emerald-600 dark:text-emerald-400 mt-0.5">Landlock ABI v5 + Seccomp</div>
              </div>
              <div className="p-2.5 rounded-lg border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950">
                <div className="text-slate-500 text-[11px]">TLS Stack</div>
                <div className="text-slate-900 dark:text-slate-100 mt-0.5">Rustls 0.23 · TLS 1.3</div>
              </div>
              <div className="p-2.5 rounded-lg border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950">
                <div className="text-slate-500 text-[11px]">Tab RSS Memory</div>
                <div className="text-slate-900 dark:text-slate-100 mt-0.5 tabular-nums">38.4 MB</div>
              </div>
            </div>
          </aside>
        )}
      </div>
    </div>
  );
}
