import React from 'react';
import { AppId } from '../data/infinitySystem';

export function InfinityMark({ className = 'w-5 h-5' }: { className?: string }) {
  return (
    <svg viewBox="0 0 32 32" fill="none" className={className} aria-hidden="true">
      <path
        d="M9.5 21.5C6.46243 21.5 4 19.0376 4 16C4 12.9624 6.46243 10.5 9.5 10.5C12.9 10.5 14.9 13.8 16 16C17.1 18.2 19.1 21.5 22.5 21.5C25.5376 21.5 28 19.0376 28 16C28 12.9624 25.5376 10.5 22.5 10.5C19.1 10.5 17.1 13.8 16 16C14.9 18.2 12.9 21.5 9.5 21.5Z"
        stroke="currentColor"
        strokeWidth="2.75"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function AppIcon({
  appId,
  size = 44,
  className = '',
}: {
  appId: AppId;
  size?: number;
  className?: string;
}) {
  const style = { width: size, height: size };

  switch (appId) {
    case 'browser':
      return (
        <svg viewBox="0 0 48 48" style={style} className={className} aria-hidden="true">
          <defs>
            <linearGradient id="icon-browser-bg" x1="0" y1="0" x2="48" y2="48" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#0EA5E9" />
              <stop offset="100%" stopColor="#1D4ED8" />
            </linearGradient>
          </defs>
          <rect width="48" height="48" rx="12" fill="url(#icon-browser-bg)" />
          <circle cx="24" cy="24" r="13" stroke="white" strokeOpacity="0.92" strokeWidth="2.2" fill="none" />
          <ellipse cx="24" cy="24" rx="5.5" ry="13" stroke="white" strokeOpacity="0.7" strokeWidth="1.8" fill="none" />
          <path d="M11.5 24H36.5" stroke="white" strokeOpacity="0.75" strokeWidth="1.8" strokeLinecap="round" />
          <circle cx="31.5" cy="16.5" r="2.5" fill="#FDE047" />
        </svg>
      );

    case 'files':
      return (
        <svg viewBox="0 0 48 48" style={style} className={className} aria-hidden="true">
          <defs>
            <linearGradient id="icon-files-bg" x1="0" y1="0" x2="48" y2="48" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#38BDF8" />
              <stop offset="100%" stopColor="#0284C7" />
            </linearGradient>
          </defs>
          <rect width="48" height="48" rx="12" fill="url(#icon-files-bg)" />
          <path
            d="M11 16C11 14.3431 12.3431 13 14 13H20.5L23.5 16.5H34C35.6569 16.5 37 17.8431 37 19.5V32C37 33.6569 35.6569 35 34 35H14C12.3431 35 11 33.6569 11 32V16Z"
            fill="white"
            fillOpacity="0.95"
          />
          <rect x="15" y="22" width="18" height="2.4" rx="1.2" fill="#0284C7" fillOpacity="0.45" />
          <rect x="15" y="27" width="12" height="2.4" rx="1.2" fill="#0284C7" fillOpacity="0.3" />
        </svg>
      );

    case 'terminal':
      return (
        <svg viewBox="0 0 48 48" style={style} className={className} aria-hidden="true">
          <defs>
            <linearGradient id="icon-term-bg" x1="0" y1="0" x2="48" y2="48" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#1E293B" />
              <stop offset="100%" stopColor="#0F172A" />
            </linearGradient>
          </defs>
          <rect width="48" height="48" rx="12" fill="url(#icon-term-bg)" />
          <rect x="1.5" y="1.5" width="45" height="45" rx="10.5" stroke="white" strokeOpacity="0.14" strokeWidth="1" fill="none" />
          <path
            d="M14.5 18.5L21 24L14.5 29.5"
            stroke="#38BDF8"
            strokeWidth="2.8"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <path d="M24 30H33.5" stroke="#E2E8F0" strokeWidth="2.8" strokeLinecap="round" />
        </svg>
      );

    case 'kernel':
      return (
        <svg viewBox="0 0 48 48" style={style} className={className} aria-hidden="true">
          <defs>
            <linearGradient id="icon-kernel-bg" x1="0" y1="0" x2="48" y2="48" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#10B981" />
              <stop offset="100%" stopColor="#047857" />
            </linearGradient>
          </defs>
          <rect width="48" height="48" rx="12" fill="url(#icon-kernel-bg)" />
          <rect x="15" y="15" width="18" height="18" rx="4" stroke="white" strokeWidth="2.3" fill="white" fillOpacity="0.16" />
          <rect x="20.5" y="20.5" width="7" height="7" rx="1.5" fill="white" />
          <path
            d="M20 11V15M28 11V15M20 33V37M28 33V37M11 20H15M11 28H15M33 20H37M33 28H37"
            stroke="white"
            strokeOpacity="0.88"
            strokeWidth="2.2"
            strokeLinecap="round"
          />
        </svg>
      );

    case 'usb':
      return (
        <svg viewBox="0 0 48 48" style={style} className={className} aria-hidden="true">
          <defs>
            <linearGradient id="icon-usb-bg" x1="0" y1="0" x2="48" y2="48" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#F59E0B" />
              <stop offset="100%" stopColor="#D97706" />
            </linearGradient>
          </defs>
          <rect width="48" height="48" rx="12" fill="url(#icon-usb-bg)" />
          <rect x="17" y="10" width="14" height="9" rx="2" fill="white" fillOpacity="0.72" />
          <rect x="20" y="13" width="2.5" height="3" rx="0.8" fill="#B45309" />
          <rect x="25.5" y="13" width="2.5" height="3" rx="0.8" fill="#B45309" />
          <rect x="14.5" y="18" width="19" height="20" rx="4" fill="white" />
          <path d="M24 23V32M21 26L24 23L27 26" stroke="#D97706" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      );

    case 'settings':
      return (
        <svg viewBox="0 0 48 48" style={style} className={className} aria-hidden="true">
          <defs>
            <linearGradient id="icon-settings-bg" x1="0" y1="0" x2="48" y2="48" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor="#64748B" />
              <stop offset="100%" stopColor="#334155" />
            </linearGradient>
          </defs>
          <rect width="48" height="48" rx="12" fill="url(#icon-settings-bg)" />
          <circle cx="24" cy="24" r="6" stroke="white" strokeWidth="2.4" fill="none" />
          <path
            d="M24 12V15.5M24 32.5V36M12 24H15.5M32.5 24H36M15.5 15.5L18 18M30 30L32.5 32.5M32.5 15.5L30 18M18 30L15.5 32.5"
            stroke="white"
            strokeOpacity="0.92"
            strokeWidth="2.4"
            strokeLinecap="round"
          />
        </svg>
      );
  }
}
