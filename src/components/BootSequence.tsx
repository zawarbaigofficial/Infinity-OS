import React, { useEffect, useState } from 'react';
import { InfinityMark } from './OsIcons';

interface BootStage {
  label: string;
  detail: string;
  durationMs: number;
}

const BOOT_STAGES: BootStage[] = [
  {
    label: 'UEFI x64 Firmware Handoff',
    detail: 'Limine EFI stub verified · MOK Secure Boot chain active',
    durationMs: 140,
  },
  {
    label: 'Kernel 6.12-infinity-hardened',
    detail: 'KASLR + Lockdown integrity · dm-verity SquashFS + LZ4 zram mounted',
    durationMs: 260,
  },
  {
    label: 'Parallel PnP Bus Probe (udev-rs)',
    detail: 'Bound NVMe, DRM-KMS iGPU, Wi-Fi 7, SOF Audio, I2C Precision Trackpad',
    durationMs: 320,
  },
  {
    label: 'Rust Compositor & Desktop Shell',
    detail: 'Horizon Browser, CrateFiles, and ForgeTerm runtime primed',
    durationMs: 220,
  },
];

export function BootSequence({
  onComplete,
}: {
  onComplete: (totalMs: number) => void;
}) {
  const [stageIndex, setStageIndex] = useState(0);
  const [elapsedMs, setElapsedMs] = useState(0);

  useEffect(() => {
    const start = performance.now();
    const timer = window.setInterval(() => {
      const now = performance.now() - start;
      setElapsedMs(Math.min(565, Math.round(now * 0.6)));
    }, 35);

    const t1 = window.setTimeout(() => setStageIndex(1), 160);
    const t2 = window.setTimeout(() => setStageIndex(2), 410);
    const t3 = window.setTimeout(() => setStageIndex(3), 720);
    const tDone = window.setTimeout(() => {
      window.clearInterval(timer);
      onComplete(565);
    }, 1020);

    return () => {
      window.clearInterval(timer);
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      window.clearTimeout(t3);
      window.clearTimeout(tDone);
    };
  }, [onComplete]);

  const progress = Math.min(100, Math.round(((stageIndex + 1) / BOOT_STAGES.length) * 100));

  return (
    <div className="fixed inset-0 z-50 bg-slate-950 text-slate-100 flex flex-col items-center justify-center px-6 select-none">
      <div className="w-full max-w-md flex flex-col items-center">
        <div className="w-14 h-14 rounded-2xl bg-slate-900 border border-slate-800 flex items-center justify-center text-sky-400 mb-6">
          <InfinityMark className="w-8 h-8" />
        </div>

        <h1 className="font-display text-2xl font-semibold tracking-tight text-white mb-1.5">
          Infinity OS
        </h1>
        <p className="text-xs text-slate-400 font-mono tabular-nums mb-8">
          x86_64 Live USB · Rust Init · {elapsedMs} ms
        </p>

        <div className="w-full h-1.5 bg-slate-900 rounded-full overflow-hidden mb-6 border border-slate-800/80">
          <div
            className="h-full bg-sky-500 transition-all duration-200 ease-out"
            style={{ width: `${progress}%` }}
          />
        </div>

        <div className="w-full space-y-2.5 mb-8">
          {BOOT_STAGES.map((stage, idx) => {
            const done = idx < stageIndex;
            const active = idx === stageIndex;
            return (
              <div
                key={stage.label}
                className={`flex items-start justify-between gap-4 px-3.5 py-2.5 rounded-lg border transition-colors ${
                  active
                    ? 'bg-slate-900/90 border-slate-700 text-slate-100'
                    : done
                    ? 'bg-slate-900/40 border-slate-800/70 text-slate-300'
                    : 'bg-transparent border-slate-900 text-slate-600'
                }`}
              >
                <div className="min-w-0">
                  <div className="text-xs font-medium truncate">{stage.label}</div>
                  <div className="text-[11px] text-slate-400 truncate mt-0.5">{stage.detail}</div>
                </div>
                <span className="text-[11px] font-mono tabular-nums shrink-0 text-slate-400 pt-0.5">
                  {done ? 'OK' : active ? `${stage.durationMs}ms` : 'Wait'}
                </span>
              </div>
            );
          })}
        </div>

        <button
          onClick={() => onComplete(565)}
          className="px-4 py-2 text-xs font-medium text-slate-300 hover:text-white bg-slate-900 hover:bg-slate-800 border border-slate-800 rounded-lg transition-colors whitespace-nowrap shrink-0"
        >
          Enter Desktop Immediately
        </button>
      </div>
    </div>
  );
}
