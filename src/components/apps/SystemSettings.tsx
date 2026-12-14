import React from 'react';
import { Monitor, Moon, RotateCcw, Sun } from 'lucide-react';
import { WALLPAPERS } from '../../data/infinitySystem';

interface SystemSettingsProps {
  theme: 'dark' | 'light';
  onSetTheme: (theme: 'dark' | 'light') => void;
  wallpaperId: string;
  onSetWallpaper: (id: string) => void;
  dockScale: 'compact' | 'standard';
  onSetDockScale: (scale: 'compact' | 'standard') => void;
  onReboot: () => void;
}

export function SystemSettings({
  theme,
  onSetTheme,
  wallpaperId,
  onSetWallpaper,
  dockScale,
  onSetDockScale,
  onReboot,
}: SystemSettingsProps) {
  return (
    <div className="flex flex-col h-full bg-white dark:bg-slate-950 text-slate-900 dark:text-slate-100 overflow-y-auto p-6 space-y-8">
      {/* Theme Mode */}
      <section className="space-y-3">
        <h2 className="font-display text-sm font-semibold text-slate-900 dark:text-white">
          Desktop Shell Appearance
        </h2>
        <div className="grid grid-cols-2 gap-3">
          <button
            type="button"
            onClick={() => onSetTheme('dark')}
            className={`p-4 rounded-xl border text-left flex items-center gap-3 transition-colors ${
              theme === 'dark'
                ? 'border-sky-500 bg-sky-500/10'
                : 'border-slate-200 dark:border-slate-800 hover:bg-slate-50 dark:hover:bg-slate-900'
            }`}
          >
            <Moon className="w-4 h-4 text-sky-500 shrink-0" />
            <div>
              <div className="text-xs font-semibold">Obsidian Dark</div>
              <div className="text-[11px] text-slate-500">Low-glare studio shell</div>
            </div>
          </button>

          <button
            type="button"
            onClick={() => onSetTheme('light')}
            className={`p-4 rounded-xl border text-left flex items-center gap-3 transition-colors ${
              theme === 'light'
                ? 'border-sky-500 bg-sky-500/10'
                : 'border-slate-200 dark:border-slate-800 hover:bg-slate-50 dark:hover:bg-slate-900'
            }`}
          >
            <Sun className="w-4 h-4 text-amber-500 shrink-0" />
            <div>
              <div className="text-xs font-semibold">Nordic Light</div>
              <div className="text-[11px] text-slate-500">Crisp daylight glass</div>
            </div>
          </button>
        </div>
      </section>

      {/* Wallpapers */}
      <section className="space-y-3">
        <h2 className="font-display text-sm font-semibold text-slate-900 dark:text-white">
          Compositor Wallpaper
        </h2>
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
          {WALLPAPERS.map((wp) => {
            const active = wp.id === wallpaperId;
            return (
              <button
                key={wp.id}
                type="button"
                onClick={() => onSetWallpaper(wp.id)}
                className={`rounded-xl border overflow-hidden text-left transition-colors ${
                  active
                    ? 'border-sky-500 ring-2 ring-sky-500/30'
                    : 'border-slate-200 dark:border-slate-800 hover:border-slate-400'
                }`}
              >
                <div className="h-24 bg-slate-900 relative overflow-hidden">
                  {wp.url ? (
                    <img
                      src={wp.url}
                      alt={wp.name}
                      referrerPolicy="no-referrer"
                      className="w-full h-full object-cover"
                    />
                  ) : (
                    <div className="w-full h-full bg-gradient-to-br from-slate-900 via-slate-950 to-slate-800" />
                  )}
                </div>
                <div className="p-2.5 bg-white dark:bg-slate-900">
                  <div className="text-xs font-medium">{wp.name}</div>
                  <div className="text-[11px] text-slate-500 truncate">{wp.subtitle}</div>
                </div>
              </button>
            );
          })}
        </div>
      </section>

      {/* Dock & Shortcuts */}
      <section className="grid grid-cols-1 sm:grid-cols-2 gap-4">
        <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-800 space-y-3">
          <div className="flex items-center gap-2 text-xs font-semibold">
            <Monitor className="w-4 h-4 text-sky-500" />
            Dock Geometry
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => onSetDockScale('standard')}
              className={`px-3 py-1.5 rounded-lg text-xs font-medium border ${
                dockScale === 'standard'
                  ? 'bg-sky-600 text-white border-sky-600'
                  : 'border-slate-200 dark:border-slate-800 text-slate-600 dark:text-slate-300'
              }`}
            >
              Standard (44px)
            </button>
            <button
              type="button"
              onClick={() => onSetDockScale('compact')}
              className={`px-3 py-1.5 rounded-lg text-xs font-medium border ${
                dockScale === 'compact'
                  ? 'bg-sky-600 text-white border-sky-600'
                  : 'border-slate-200 dark:border-slate-800 text-slate-600 dark:text-slate-300'
              }`}
            >
              Compact (36px)
            </button>
          </div>
        </div>

        <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-800 flex flex-col justify-between gap-3">
          <div>
            <div className="text-xs font-semibold">Live Session Power</div>
            <p className="text-[11px] text-slate-500 mt-1">
              Replay the sub-second UEFI x64 boot sequence and hardware probe.
            </p>
          </div>
          <button
            type="button"
            onClick={onReboot}
            className="inline-flex items-center justify-center gap-2 px-3.5 py-2 rounded-lg text-xs font-medium bg-slate-900 dark:bg-white text-white dark:text-slate-900 hover:opacity-90 whitespace-nowrap shrink-0"
          >
            <RotateCcw className="w-3.5 h-3.5" />
            Reboot Infinity OS
          </button>
        </div>
      </section>

      <section className="p-4 rounded-xl border border-slate-200 dark:border-slate-800 space-y-2">
        <div className="text-xs font-semibold">Keyboard Shortcuts</div>
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 text-xs text-slate-600 dark:text-slate-400">
          <div className="flex items-center justify-between p-2 rounded-lg bg-slate-50 dark:bg-slate-900">
            <span>Horizon Browser</span>
            <kbd className="font-mono text-[11px] px-1.5 py-0.5 rounded border border-slate-300 dark:border-slate-700">Alt+B</kbd>
          </div>
          <div className="flex items-center justify-between p-2 rounded-lg bg-slate-50 dark:bg-slate-900">
            <span>CrateFiles</span>
            <kbd className="font-mono text-[11px] px-1.5 py-0.5 rounded border border-slate-300 dark:border-slate-700">Alt+E</kbd>
          </div>
          <div className="flex items-center justify-between p-2 rounded-lg bg-slate-50 dark:bg-slate-900">
            <span>ForgeTerm</span>
            <kbd className="font-mono text-[11px] px-1.5 py-0.5 rounded border border-slate-300 dark:border-slate-700">Alt+T</kbd>
          </div>
        </div>
      </section>
    </div>
  );
}
