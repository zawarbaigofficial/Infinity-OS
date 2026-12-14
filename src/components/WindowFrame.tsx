import React, { useRef, useState } from 'react';
import { Maximize2, Minimize2, Minus, X } from 'lucide-react';

export interface WindowState {
  id: string;
  appId: string;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  minimized: boolean;
  maximized: boolean;
  zIndex: number;
}

interface WindowFrameProps {
  win: WindowState;
  isActive: boolean;
  onFocus: () => void;
  onClose: () => void;
  onMinimize: () => void;
  onToggleMaximize: () => void;
  onMove: (x: number, y: number) => void;
  children: React.ReactNode;
}

export function WindowFrame({
  win,
  isActive,
  onFocus,
  onClose,
  onMinimize,
  onToggleMaximize,
  onMove,
  children,
}: WindowFrameProps) {
  const dragRef = useRef<{
    startX: number;
    startY: number;
    origX: number;
    origY: number;
  } | null>(null);
  const [dragging, setDragging] = useState(false);

  if (win.minimized) return null;

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (win.maximized) return;
    if ((e.target as HTMLElement).closest('button')) return;
    onFocus();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = {
      startX: e.clientX,
      startY: e.clientY,
      origX: win.x,
      origY: win.y,
    };
    setDragging(true);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current) return;
    const dx = e.clientX - dragRef.current.startX;
    const dy = e.clientY - dragRef.current.startY;
    const nextX = Math.max(8, Math.min(window.innerWidth - 260, dragRef.current.origX + dx));
    const nextY = Math.max(40, Math.min(window.innerHeight - 120, dragRef.current.origY + dy));
    onMove(nextX, nextY);
  };

  const handlePointerUp = () => {
    dragRef.current = null;
    setDragging(false);
  };

  const frameStyle: React.CSSProperties = win.maximized
    ? {
        top: 36,
        left: 0,
        right: 0,
        bottom: 76,
        zIndex: win.zIndex,
      }
    : {
        top: win.y,
        left: win.x,
        width: win.width,
        height: win.height,
        maxWidth: 'calc(100vw - 16px)',
        maxHeight: 'calc(100vh - 120px)',
        zIndex: win.zIndex,
      };

  return (
    <section
      aria-label={win.title}
      onMouseDown={onFocus}
      style={frameStyle}
      className={`fixed flex flex-col overflow-hidden transition-shadow duration-150 ${
        win.maximized ? 'rounded-none' : 'rounded-xl'
      } bg-white/95 dark:bg-slate-900/95 backdrop-blur-xl border ${
        isActive
          ? 'border-slate-300 dark:border-slate-700 shadow-2xl shadow-black/25 dark:shadow-black/60'
          : 'border-slate-200/80 dark:border-slate-800/80 shadow-lg shadow-black/10'
      } ${dragging ? 'select-none' : ''}`}
    >
      {/* Window Titlebar */}
      <div
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onDoubleClick={onToggleMaximize}
        className={`h-10 px-3.5 flex items-center justify-between border-b shrink-0 ${
          isActive
            ? 'bg-slate-50/90 dark:bg-slate-900 border-slate-200 dark:border-slate-800 text-slate-900 dark:text-slate-100'
            : 'bg-slate-100/70 dark:bg-slate-950/70 border-slate-200/70 dark:border-slate-800/70 text-slate-500 dark:text-slate-400'
        } ${win.maximized ? 'cursor-default' : 'cursor-grab active:cursor-grabbing'}`}
      >
        <div className="flex items-center gap-2 min-w-0">
          <span className="text-xs font-semibold tracking-tight truncate">{win.title}</span>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={onMinimize}
            aria-label={`Minimize ${win.title}`}
            className="w-7 h-7 rounded-md flex items-center justify-center text-slate-500 hover:text-slate-900 dark:text-slate-400 dark:hover:text-white hover:bg-slate-200/70 dark:hover:bg-slate-800 transition-colors"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={onToggleMaximize}
            aria-label={win.maximized ? `Restore ${win.title}` : `Maximize ${win.title}`}
            className="w-7 h-7 rounded-md flex items-center justify-center text-slate-500 hover:text-slate-900 dark:text-slate-400 dark:hover:text-white hover:bg-slate-200/70 dark:hover:bg-slate-800 transition-colors"
          >
            {win.maximized ? (
              <Minimize2 className="w-3.5 h-3.5" />
            ) : (
              <Maximize2 className="w-3.5 h-3.5" />
            )}
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label={`Close ${win.title}`}
            className="w-7 h-7 rounded-md flex items-center justify-center text-slate-500 hover:text-red-600 dark:text-slate-400 dark:hover:text-red-400 hover:bg-red-500/10 transition-colors"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Window Content */}
      <div className="flex-1 min-h-0 flex flex-col overflow-hidden">{children}</div>
    </section>
  );
}
