import { useCallback, useEffect, useState } from 'react';
import { FSNode, INITIAL_FS_NODES } from '../data/infinitySystem';

const STORAGE_KEY = 'infinity_os_vfs_v1';

function detectLanguage(name: string): FSNode['language'] {
  if (name.endsWith('.rs')) return 'rust';
  if (name.endsWith('.toml')) return 'toml';
  if (name.endsWith('.sh')) return 'bash';
  if (name.endsWith('.md')) return 'markdown';
  if (name.endsWith('.cfg') || name.endsWith('.config') || name.endsWith('.conf')) return 'conf';
  return 'text';
}

export function normalizePath(base: string, target: string): string {
  if (!target || target === '~') return '/home/user';
  let raw = target;
  if (raw.startsWith('~/')) {
    raw = '/home/user/' + raw.slice(2);
  }
  const combined = raw.startsWith('/') ? raw : `${base === '/' ? '' : base}/${raw}`;
  const parts = combined.split('/').filter(Boolean);
  const stack: string[] = [];
  for (const part of parts) {
    if (part === '.') continue;
    if (part === '..') {
      stack.pop();
    } else {
      stack.push(part);
    }
  }
  return '/' + stack.join('/');
}

export function useInfinityFS() {
  const [nodes, setNodes] = useState<FSNode[]>(() => {
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved) {
        const parsed = JSON.parse(saved);
        if (Array.isArray(parsed) && parsed.length > 0) return parsed;
      }
    } catch {
      // Fallback to default seed
    }
    return INITIAL_FS_NODES;
  });

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(nodes));
    } catch {
      // Ignore storage quota issues
    }
  }, [nodes]);

  const getNode = useCallback(
    (path: string) => nodes.find((n) => n.path === path),
    [nodes]
  );

  const listDir = useCallback(
    (dirPath: string) => {
      return nodes
        .filter((n) => n.parent === dirPath && n.path !== '/')
        .sort((a, b) => {
          if (a.type !== b.type) return a.type === 'dir' ? -1 : 1;
          return a.name.localeCompare(b.name);
        });
    },
    [nodes]
  );

  const writeFile = useCallback((path: string, content: string): { ok: boolean; error?: string } => {
    const cleanPath = normalizePath('/', path);
    if (cleanPath === '/') return { ok: false, error: 'Cannot write to root' };
    const idx = cleanPath.lastIndexOf('/');
    const parent = idx === 0 ? '/' : cleanPath.slice(0, idx);
    const name = cleanPath.slice(idx + 1);
    const now = new Date().toISOString().slice(0, 16).replace('T', ' ');

    setNodes((prev) => {
      const parentExists = prev.some((n) => n.path === parent && n.type === 'dir');
      if (!parentExists) return prev;
      const existing = prev.find((n) => n.path === cleanPath);
      if (existing && existing.type === 'dir') return prev;
      if (existing) {
        return prev.map((n) =>
          n.path === cleanPath
            ? { ...n, content, size: content.length, modified: now }
            : n
        );
      }
      return [
        ...prev,
        {
          path: cleanPath,
          name,
          parent,
          type: 'file',
          content,
          size: content.length,
          modified: now,
          permissions: '-rw-r--r--',
          language: detectLanguage(name),
        },
      ];
    });
    return { ok: true };
  }, []);

  const mkdir = useCallback((path: string): { ok: boolean; error?: string } => {
    const cleanPath = normalizePath('/', path);
    const idx = cleanPath.lastIndexOf('/');
    const parent = idx === 0 ? '/' : cleanPath.slice(0, idx);
    const name = cleanPath.slice(idx + 1);
    if (!name) return { ok: false, error: 'Invalid directory name' };
    const now = new Date().toISOString().slice(0, 16).replace('T', ' ');

    let status: { ok: boolean; error?: string } = { ok: true };
    setNodes((prev) => {
      if (prev.some((n) => n.path === cleanPath)) {
        status = { ok: false, error: 'Path already exists' };
        return prev;
      }
      if (!prev.some((n) => n.path === parent && n.type === 'dir')) {
        status = { ok: false, error: 'Parent directory does not exist' };
        return prev;
      }
      return [
        ...prev,
        {
          path: cleanPath,
          name,
          parent,
          type: 'dir',
          size: 0,
          modified: now,
          permissions: 'drwxr-xr-x',
        },
      ];
    });
    return status;
  }, []);

  const removeNode = useCallback((path: string): { ok: boolean; error?: string } => {
    const cleanPath = normalizePath('/', path);
    if (cleanPath === '/' || cleanPath === '/home' || cleanPath === '/home/user') {
      return { ok: false, error: 'Protected system path' };
    }
    setNodes((prev) =>
      prev.filter((n) => n.path !== cleanPath && !n.path.startsWith(cleanPath + '/'))
    );
    return { ok: true };
  }, []);

  const renameNode = useCallback((oldPath: string, newName: string) => {
    const trimmed = newName.trim().replace(/\//g, '');
    if (!trimmed) return;
    setNodes((prev) => {
      const target = prev.find((n) => n.path === oldPath);
      if (!target || target.path === '/') return prev;
      const newPath = target.parent === '/' ? `/${trimmed}` : `${target.parent}/${trimmed}`;
      if (prev.some((n) => n.path === newPath)) return prev;
      return prev.map((n) => {
        if (n.path === oldPath) {
          return {
            ...n,
            path: newPath,
            name: trimmed,
            language: n.type === 'file' ? detectLanguage(trimmed) : undefined,
          };
        }
        if (n.path.startsWith(oldPath + '/')) {
          const suffix = n.path.slice(oldPath.length);
          const updatedParent =
            n.parent === oldPath ? newPath : newPath + n.parent.slice(oldPath.length);
          return {
            ...n,
            path: newPath + suffix,
            parent: updatedParent,
          };
        }
        return n;
      });
    });
  }, []);

  const resetFS = useCallback(() => {
    setNodes(INITIAL_FS_NODES);
  }, []);

  return {
    nodes,
    getNode,
    listDir,
    writeFile,
    mkdir,
    removeNode,
    renameNode,
    resetFS,
  };
}
