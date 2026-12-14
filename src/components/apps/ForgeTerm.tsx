import React, { useEffect, useRef, useState } from 'react';
import { Plus, X } from 'lucide-react';
import { FSNode, PnpDevice } from '../../data/infinitySystem';
import { normalizePath } from '../../hooks/useInfinityFS';

interface ForgeTermProps {
  initialCwd?: string;
  nodes: FSNode[];
  devices: PnpDevice[];
  dmesgLogs: string[];
  listDir: (path: string) => FSNode[];
  getNode: (path: string) => FSNode | undefined;
  writeFile: (path: string, content: string) => { ok: boolean; error?: string };
  mkdir: (path: string) => { ok: boolean; error?: string };
  removeNode: (path: string) => { ok: boolean; error?: string };
  resetFS: () => void;
}

interface TermLine {
  id: string;
  text: string;
  tone?: 'normal' | 'accent' | 'muted' | 'error' | 'success';
}

interface TermSession {
  id: string;
  title: string;
  cwd: string;
  lines: TermLine[];
  history: string[];
}

const QUICK_COMMANDS = ['infofetch', 'ls -la', 'cargo check', 'lspci', 'lsblk', 'dmesg', 'help'];

export function ForgeTerm({
  initialCwd = '/home/user/workspace/infinity-os',
  nodes,
  devices,
  dmesgLogs,
  listDir,
  getNode,
  writeFile,
  mkdir,
  removeNode,
  resetFS,
}: ForgeTermProps) {
  const [sessions, setSessions] = useState<TermSession[]>([
    {
      id: 'term-1',
      title: 'tty1 · rust-zsh',
      cwd: initialCwd,
      history: [],
      lines: [
        {
          id: 'w-1',
          text: 'ForgeTerm 1.4.0 (x86_64-unknown-linux-musl) · Infinity OS Live Shell',
          tone: 'accent',
        },
        {
          id: 'w-2',
          text: 'Type "help" for available commands, or run "infofetch" / "cargo check".',
          tone: 'muted',
        },
      ],
    },
  ]);
  const [activeId, setActiveId] = useState('term-1');
  const [input, setInput] = useState('');
  const [historyCursor, setHistoryCursor] = useState<number>(-1);
  const endRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const activeSession = sessions.find((s) => s.id === activeId) ?? sessions[0];

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [activeSession.lines.length]);

  const appendLines = (sessionId: string, newLines: Omit<TermLine, 'id'>[], nextCwd?: string, cmdHistory?: string) => {
    setSessions((prev) =>
      prev.map((s) => {
        if (s.id !== sessionId) return s;
        const stamped = newLines.map((l, idx) => ({
          ...l,
          id: `${Date.now()}-${idx}-${Math.random().toString(36).slice(2, 6)}`,
        }));
        return {
          ...s,
          cwd: nextCwd ?? s.cwd,
          history: cmdHistory ? [cmdHistory, ...s.history] : s.history,
          lines: [...s.lines, ...stamped],
        };
      })
    );
  };

  const executeCommand = (rawCommand: string) => {
    const trimmed = rawCommand.trim();
    const cwd = activeSession.cwd;
    const promptLine = { text: `live@infinity:${cwd}$ ${rawCommand}`, tone: 'accent' as const };

    if (!trimmed) {
      appendLines(activeSession.id, [promptLine]);
      return;
    }

    // Handle simple redirection: echo "hello" > file.txt
    const redirectMatch = trimmed.match(/^echo\s+["']?(.*?)["']?\s*>\s*(\S+)$/);
    if (redirectMatch) {
      const [, text, target] = redirectMatch;
      const targetPath = normalizePath(cwd, target);
      const res = writeFile(targetPath, text + '\n');
      appendLines(
        activeSession.id,
        [
          promptLine,
          res.ok
            ? { text: `Wrote ${text.length + 1} bytes to ${targetPath}`, tone: 'success' }
            : { text: `echo: ${res.error || 'write failed'}`, tone: 'error' },
        ],
        undefined,
        trimmed
      );
      return;
    }

    const parts = trimmed.split(/\s+/);
    const cmd = parts[0];
    const args = parts.slice(1);

    if (cmd === 'clear') {
      setSessions((prev) =>
        prev.map((s) => (s.id === activeSession.id ? { ...s, lines: [], history: [trimmed, ...s.history] } : s))
      );
      return;
    }

    const out: Omit<TermLine, 'id'>[] = [promptLine];
    let nextCwd: string | undefined;

    switch (cmd) {
      case 'help':
        out.push(
          { text: 'Filesystem:  ls [-la], cd <dir>, pwd, cat <file>, mkdir <dir>, touch <file>, rm <path>, echo "..." > <file>', tone: 'normal' },
          { text: 'Developer:   cargo check, cargo build, rustc --version, resetfs', tone: 'normal' },
          { text: 'Hardware/OS: infofetch, uname -a, lspci, lsblk, lsmod, dmesg, top, ping <host>, mkusb', tone: 'normal' }
        );
        break;

      case 'pwd':
        out.push({ text: cwd, tone: 'normal' });
        break;

      case 'whoami':
        out.push({ text: 'live (uid=1000, groups=wheel,video,render,plugdev)', tone: 'normal' });
        break;

      case 'date':
        out.push({ text: new Date().toUTCString(), tone: 'normal' });
        break;

      case 'uname':
        out.push({
          text: 'Linux infinity-live 6.12.14-infinity-hardened #1 SMP PREEMPT_DYNAMIC x86_64 GNU/Rust',
          tone: 'normal',
        });
        break;

      case 'cd': {
        const target = args[0] || '~';
        const resolved = normalizePath(cwd, target);
        const node = getNode(resolved);
        if (!node || node.type !== 'dir') {
          out.push({ text: `cd: no such directory: ${target}`, tone: 'error' });
        } else {
          nextCwd = resolved;
        }
        break;
      }

      case 'ls': {
        const long = args.includes('-la') || args.includes('-l');
        const pathArg = args.find((a) => !a.startsWith('-'));
        const targetDir = pathArg ? normalizePath(cwd, pathArg) : cwd;
        const node = getNode(targetDir);
        if (!node || node.type !== 'dir') {
          out.push({ text: `ls: cannot access '${targetDir}': Not a directory`, tone: 'error' });
          break;
        }
        const entries = listDir(targetDir);
        if (entries.length === 0) {
          out.push({ text: '(empty directory)', tone: 'muted' });
        } else if (long) {
          entries.forEach((e) => {
            out.push({
              text: `${e.permissions}  ${String(e.size).padStart(6, ' ')}  ${e.modified}  ${e.name}${e.type === 'dir' ? '/' : ''}`,
              tone: e.type === 'dir' ? 'accent' : 'normal',
            });
          });
        } else {
          out.push({
            text: entries.map((e) => `${e.name}${e.type === 'dir' ? '/' : ''}`).join('   '),
            tone: 'normal',
          });
        }
        break;
      }

      case 'cat': {
        if (!args[0]) {
          out.push({ text: 'usage: cat <file>', tone: 'error' });
          break;
        }
        const target = normalizePath(cwd, args[0]);
        const node = getNode(target);
        if (!node) {
          out.push({ text: `cat: ${args[0]}: No such file`, tone: 'error' });
        } else if (node.type === 'dir') {
          out.push({ text: `cat: ${args[0]}: Is a directory`, tone: 'error' });
        } else {
          (node.content ?? '').split('\n').forEach((line) => out.push({ text: line, tone: 'normal' }));
        }
        break;
      }

      case 'mkdir': {
        if (!args[0]) {
          out.push({ text: 'usage: mkdir <directory>', tone: 'error' });
          break;
        }
        const target = normalizePath(cwd, args[0]);
        const res = mkdir(target);
        if (!res.ok) out.push({ text: `mkdir: ${res.error}`, tone: 'error' });
        else out.push({ text: `Created directory ${target}`, tone: 'success' });
        break;
      }

      case 'touch': {
        if (!args[0]) {
          out.push({ text: 'usage: touch <filename>', tone: 'error' });
          break;
        }
        const target = normalizePath(cwd, args[0]);
        const existing = getNode(target);
        if (!existing) {
          writeFile(target, '');
          out.push({ text: `Created ${target}`, tone: 'success' });
        }
        break;
      }

      case 'rm': {
        if (!args[0]) {
          out.push({ text: 'usage: rm <path>', tone: 'error' });
          break;
        }
        const target = normalizePath(cwd, args[0]);
        const res = removeNode(target);
        if (!res.ok) out.push({ text: `rm: ${res.error}`, tone: 'error' });
        else out.push({ text: `Removed ${target}`, tone: 'muted' });
        break;
      }

      case 'echo':
        out.push({ text: args.join(' ').replace(/^["']|["']$/g, ''), tone: 'normal' });
        break;

      case 'rustc':
        out.push({ text: 'rustc 1.86.0 (infinity-musl-x86_64 2026-11-20)', tone: 'normal' });
        break;

      case 'cargo': {
        const sub = args[0] || 'check';
        if (sub === 'check' || sub === 'build') {
          out.push(
            { text: `   Compiling infinity-init v1.4.0 (/home/user/workspace/infinity-os/crates)`, tone: 'muted' },
            { text: `   Compiling cratefiles v1.4.0 (/home/user/workspace/infinity-os/crates)`, tone: 'muted' },
            { text: `   Compiling horizon-browser v1.4.0 (/home/user/workspace/infinity-os/crates)`, tone: 'muted' },
            { text: `   Compiling forgeterm v1.4.0 (/home/user/workspace/infinity-os/crates)`, tone: 'muted' },
            { text: `    Finished \`${sub === 'build' ? 'release [optimized]' : 'dev'}\` target(s) in 0.42s`, tone: 'success' }
          );
        } else {
          out.push({ text: 'Supported cargo subcommands: cargo check, cargo build', tone: 'muted' });
        }
        break;
      }

      case 'infofetch':
        out.push(
          { text: '   ∞   Infinity OS 1.4.0 (Live x86_64 UEFI)', tone: 'accent' },
          { text: '  ---  Kernel: 6.12.14-infinity-hardened (Lockdown + KASLR)', tone: 'normal' },
          { text: '       Init: infinity-init (Rust PID 1 · 565ms boot)', tone: 'normal' },
          { text: '       Browser: Horizon 1.4 (WebRender + Landlock)', tone: 'normal' },
          { text: '       Files: CrateFiles 1.4 (Rust VFS + zram)', tone: 'normal' },
          { text: '       Memory: 310 MB / 16384 MB (LZ4 zram overlay active)', tone: 'normal' }
        );
        break;

      case 'lspci':
        devices
          .filter((d) => d.attached && (d.bus === 'PCIe' || d.bus === 'I2C'))
          .forEach((d) => {
            out.push({
              text: `${d.id.replace(/^[a-z]+-/, '')}  [${d.category}] ${d.name} (${d.driverModule})`,
              tone: 'normal',
            });
          });
        break;

      case 'lsblk':
        out.push(
          { text: 'NAME        MAJ:MIN RM   SIZE RO TYPE  MOUNTPOINTS', tone: 'muted' },
          { text: 'zram0       252:0    0   1.8G  0 disk  / (overlay rw)', tone: 'normal' },
          { text: 'sda           8:0    1  29.8G  0 disk  Infinity Live USB', tone: 'accent' },
          { text: '└─sda1        8:1    1   684M  1 part  /mnt/live-usb (dm-verity)', tone: 'normal' },
          { text: 'nvme0n1     259:0    0   1.0T  0 disk  (host drive · safely unmounted)', tone: 'muted' }
        );
        break;

      case 'lsmod':
        devices
          .filter((d) => d.attached)
          .forEach((d) => {
            out.push({
              text: `${d.driverModule.padEnd(28, ' ')}  bound -> ${d.name}`,
              tone: 'normal',
            });
          });
        break;

      case 'dmesg':
        dmesgLogs.slice(-12).forEach((line) => out.push({ text: line, tone: 'muted' }));
        break;

      case 'top':
        out.push(
          { text: 'PID   USER   MEM     CPU%  COMMAND', tone: 'muted' },
          { text: '1     root   2.4MB   0.0%  /sbin/infinity-init', tone: 'normal' },
          { text: '112   root   4.1MB   0.1%  /sbin/udev-rs --hotplug', tone: 'normal' },
          { text: '340   live   42.0MB  0.8%  infinity-compositor --wayland', tone: 'normal' },
          { text: '518   live   38.4MB  1.2%  horizon-browser --sandbox', tone: 'normal' },
          { text: '604   live   14.2MB  0.2%  cratefiles', tone: 'normal' },
          { text: '629   live   11.8MB  0.3%  forgeterm', tone: 'normal' }
        );
        break;

      case 'ping': {
        const host = args[0] || 'infinityos.org';
        out.push(
          { text: `PING ${host} (104.21.48.12): 56 data bytes`, tone: 'normal' },
          { text: `64 bytes from 104.21.48.12: icmp_seq=0 ttl=57 time=11.4 ms`, tone: 'success' },
          { text: `64 bytes from 104.21.48.12: icmp_seq=1 ttl=57 time=11.1 ms`, tone: 'success' }
        );
        break;
      }

      case 'mkusb':
        out.push(
          { text: 'To build and flash Infinity OS x64 Live USB:', tone: 'accent' },
          { text: '  1. ./scripts/build-live-iso.sh', tone: 'normal' },
          { text: '  2. sudo dd if=infinity-os-1.4-x86_64-live.iso of=/dev/sdX bs=4M status=progress oflag=sync', tone: 'normal' }
        );
        break;

      case 'resetfs':
        resetFS();
        nextCwd = '/home/user/workspace/infinity-os';
        out.push({ text: 'Virtual filesystem restored to default live image state.', tone: 'success' });
        break;

      default:
        out.push({ text: `${cmd}: command not found (type "help")`, tone: 'error' });
    }

    appendLines(activeSession.id, out, nextCwd, trimmed);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (activeSession.history.length === 0) return;
      const nextCursor = Math.min(activeSession.history.length - 1, historyCursor + 1);
      setHistoryCursor(nextCursor);
      setInput(activeSession.history[nextCursor]);
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (historyCursor <= 0) {
        setHistoryCursor(-1);
        setInput('');
      } else {
        const nextCursor = historyCursor - 1;
        setHistoryCursor(nextCursor);
        setInput(activeSession.history[nextCursor]);
      }
    } else if (e.key === 'Tab') {
      e.preventDefault();
      const parts = input.split(/\s+/);
      const fragment = parts[parts.length - 1] || '';
      const dirNodes = listDir(activeSession.cwd);
      const match = dirNodes.find((n) => n.name.startsWith(fragment));
      if (match) {
        parts[parts.length - 1] = match.name;
        setInput(parts.join(' '));
      } else {
        const globalMatch = nodes.find((n) => n.name.startsWith(fragment));
        if (globalMatch) {
          parts[parts.length - 1] = globalMatch.path;
          setInput(parts.join(' '));
        }
      }
    }
  };

  const addTab = () => {
    const id = `term-${Date.now()}`;
    setSessions((prev) => [
      ...prev,
      {
        id,
        title: `tty${prev.length + 1} · rust-zsh`,
        cwd: '/home/user',
        history: [],
        lines: [
          {
            id: `init-${id}`,
            text: `Opened new PTY session on ${id}`,
            tone: 'muted',
          },
        ],
      },
    ]);
    setActiveId(id);
  };

  return (
    <div
      onClick={() => inputRef.current?.focus()}
      className="flex flex-col h-full bg-slate-950 text-slate-100 font-mono"
    >
      {/* Session Tabs & Quick Commands */}
      <div className="flex items-center justify-between gap-2 px-3 py-1.5 bg-slate-900 border-b border-slate-800">
        <div className="flex items-center gap-1 overflow-x-auto">
          {sessions.map((s) => (
            <div
              key={s.id}
              onClick={() => setActiveId(s.id)}
              className={`flex items-center gap-2 px-2.5 py-1 rounded text-[11px] cursor-pointer whitespace-nowrap shrink-0 ${
                s.id === activeId
                  ? 'bg-slate-800 text-sky-300 font-medium'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <span>{s.title}</span>
              {sessions.length > 1 && (
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    const rem = sessions.filter((x) => x.id !== s.id);
                    setSessions(rem);
                    if (activeId === s.id) setActiveId(rem[0].id);
                  }}
                  aria-label="Close terminal tab"
                  className="hover:text-white"
                >
                  <X className="w-3 h-3" />
                </button>
              )}
            </div>
          ))}
          <button
            type="button"
            onClick={addTab}
            aria-label="New terminal tab"
            className="p-1 rounded text-slate-400 hover:text-white hover:bg-slate-800"
          >
            <Plus className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="hidden md:flex items-center gap-1 overflow-x-auto">
          {QUICK_COMMANDS.map((cmd) => (
            <button
              key={cmd}
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                executeCommand(cmd);
              }}
              className="px-2 py-0.5 rounded text-[11px] text-slate-400 hover:text-white bg-slate-800/70 hover:bg-slate-800 whitespace-nowrap shrink-0 transition-colors"
            >
              {cmd}
            </button>
          ))}
        </div>
      </div>

      {/* Scrollback Output */}
      <div className="flex-1 overflow-y-auto p-4 space-y-1 text-xs leading-relaxed">
        {activeSession.lines.map((line) => (
          <div
            key={line.id}
            className={`whitespace-pre-wrap break-all ${
              line.tone === 'accent'
                ? 'text-sky-400 font-medium'
                : line.tone === 'error'
                ? 'text-red-400'
                : line.tone === 'success'
                ? 'text-emerald-400'
                : line.tone === 'muted'
                ? 'text-slate-400'
                : 'text-slate-200'
            }`}
          >
            {line.text}
          </div>
        ))}

        {/* Active Prompt */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            executeCommand(input);
            setInput('');
            setHistoryCursor(-1);
          }}
          className="flex items-center gap-2 pt-1"
        >
          <span className="text-emerald-400 font-medium shrink-0">
            live@infinity:{activeSession.cwd}$
          </span>
          <input
            ref={inputRef}
            type="text"
            autoFocus
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={handleKeyDown}
            spellCheck={false}
            autoComplete="off"
            aria-label="Terminal command input"
            className="flex-1 bg-transparent text-slate-100 focus:outline-none"
          />
        </form>
        <div ref={endRef} />
      </div>
    </div>
  );
}
