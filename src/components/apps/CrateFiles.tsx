import React, { useMemo, useState } from 'react';
import {
  ChevronRight,
  Code,
  FilePlus,
  FileText,
  Folder,
  FolderPlus,
  HardDrive,
  Home,
  LayoutGrid,
  List,
  Pencil,
  Save,
  Search,
  Terminal,
  Trash2,
} from 'lucide-react';
import { FSNode } from '../../data/infinitySystem';

interface CrateFilesProps {
  nodes: FSNode[];
  listDir: (path: string) => FSNode[];
  getNode: (path: string) => FSNode | undefined;
  writeFile: (path: string, content: string) => { ok: boolean; error?: string };
  mkdir: (path: string) => { ok: boolean; error?: string };
  removeNode: (path: string) => { ok: boolean; error?: string };
  renameNode: (oldPath: string, newName: string) => void;
  onOpenTerminalAt: (path: string) => void;
}

const PLACES = [
  { label: 'Home', path: '/home/user', icon: Home },
  { label: 'Desktop', path: '/home/user/Desktop', icon: LayoutGrid },
  { label: 'Documents', path: '/home/user/Documents', icon: FileText },
  { label: 'Infinity Rust', path: '/home/user/workspace/infinity-os', icon: Code },
  { label: '/etc/infinity', path: '/etc/infinity', icon: Folder },
  { label: 'Live USB Root', path: '/mnt/live-usb', icon: HardDrive },
];

export function CrateFiles({
  nodes,
  listDir,
  getNode,
  writeFile,
  mkdir,
  removeNode,
  renameNode,
  onOpenTerminalAt,
}: CrateFilesProps) {
  const [currentPath, setCurrentPath] = useState('/home/user/workspace/infinity-os');
  const [selectedPath, setSelectedPath] = useState<string | null>(
    '/home/user/workspace/infinity-os/Cargo.toml'
  );
  const [viewMode, setViewMode] = useState<'list' | 'grid'>('list');
  const [searchQuery, setSearchQuery] = useState('');
  const [creatingType, setCreatingType] = useState<'file' | 'dir' | null>(null);
  const [newItemName, setNewItemName] = useState('');
  const [renamingPath, setRenamingPath] = useState<string | null>(null);
  const [renameInput, setRenameInput] = useState('');
  const [draftContent, setDraftContent] = useState<string | null>(null);
  const [savedNotice, setSavedNotice] = useState(false);

  const items = useMemo(() => {
    if (searchQuery.trim()) {
      const q = searchQuery.toLowerCase();
      return nodes.filter(
        (n) => n.path !== '/' && n.name.toLowerCase().includes(q)
      );
    }
    return listDir(currentPath);
  }, [currentPath, listDir, nodes, searchQuery]);

  const selectedNode = selectedPath ? getNode(selectedPath) : undefined;

  const breadcrumbs = useMemo(() => {
    const parts = currentPath.split('/').filter(Boolean);
    const crumbs = [{ label: '/', path: '/' }];
    let acc = '';
    for (const part of parts) {
      acc += '/' + part;
      crumbs.push({ label: part, path: acc });
    }
    return crumbs;
  }, [currentPath]);

  const handleSelectNode = (node: FSNode) => {
    setSelectedPath(node.path);
    setDraftContent(node.type === 'file' ? node.content ?? '' : null);
    setSavedNotice(false);
  };

  const handleOpenNode = (node: FSNode) => {
    if (node.type === 'dir') {
      setCurrentPath(node.path);
      setSearchQuery('');
      setSelectedPath(null);
      setDraftContent(null);
    } else {
      handleSelectNode(node);
    }
  };

  const handleCreateSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newItemName.trim().replace(/\//g, '');
    if (!trimmed) return;
    const targetPath = currentPath === '/' ? `/${trimmed}` : `${currentPath}/${trimmed}`;
    if (creatingType === 'dir') {
      mkdir(targetPath);
    } else if (creatingType === 'file') {
      writeFile(targetPath, `// Created in CrateFiles on Infinity OS\n`);
      setSelectedPath(targetPath);
      setDraftContent(`// Created in CrateFiles on Infinity OS\n`);
    }
    setCreatingType(null);
    setNewItemName('');
  };

  const handleSaveFile = () => {
    if (!selectedNode || selectedNode.type !== 'file' || draftContent === null) return;
    writeFile(selectedNode.path, draftContent);
    setSavedNotice(true);
    window.setTimeout(() => setSavedNotice(false), 1600);
  };

  return (
    <div className="flex flex-col h-full bg-white dark:bg-slate-950 text-slate-900 dark:text-slate-100">
      {/* Top Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-2.5 border-b border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-900/50">
        <div className="flex items-center gap-1 overflow-x-auto min-w-0">
          {breadcrumbs.map((crumb, idx) => (
            <React.Fragment key={crumb.path}>
              {idx > 0 && <ChevronRight className="w-3.5 h-3.5 text-slate-400 shrink-0" />}
              <button
                type="button"
                onClick={() => {
                  setCurrentPath(crumb.path);
                  setSearchQuery('');
                }}
                className={`px-2 py-1 rounded text-xs font-mono whitespace-nowrap shrink-0 transition-colors ${
                  crumb.path === currentPath && !searchQuery
                    ? 'bg-white dark:bg-slate-800 text-slate-900 dark:text-white font-semibold shadow-xs'
                    : 'text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white'
                }`}
              >
                {crumb.label}
              </button>
            </React.Fragment>
          ))}
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Filter files..."
              className="w-36 sm:w-44 pl-8 pr-2.5 py-1.5 text-xs rounded-lg bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 focus:outline-none focus:ring-2 focus:ring-sky-500"
            />
          </div>

          <button
            type="button"
            onClick={() => {
              setCreatingType('file');
              setNewItemName('');
            }}
            title="New File"
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-xs font-medium bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 hover:bg-slate-100 dark:hover:bg-slate-800 whitespace-nowrap shrink-0"
          >
            <FilePlus className="w-3.5 h-3.5 text-sky-500" />
            New File
          </button>

          <button
            type="button"
            onClick={() => {
              setCreatingType('dir');
              setNewItemName('');
            }}
            title="New Folder"
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-xs font-medium bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 hover:bg-slate-100 dark:hover:bg-slate-800 whitespace-nowrap shrink-0"
          >
            <FolderPlus className="w-3.5 h-3.5 text-amber-500" />
            New Folder
          </button>

          <div className="flex items-center p-0.5 rounded-lg bg-slate-200/70 dark:bg-slate-800">
            <button
              type="button"
              onClick={() => setViewMode('list')}
              aria-label="List view"
              className={`p-1.5 rounded-md ${
                viewMode === 'list'
                  ? 'bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs'
                  : 'text-slate-500'
              }`}
            >
              <List className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => setViewMode('grid')}
              aria-label="Grid view"
              className={`p-1.5 rounded-md ${
                viewMode === 'grid'
                  ? 'bg-white dark:bg-slate-700 text-slate-900 dark:text-white shadow-xs'
                  : 'text-slate-500'
              }`}
            >
              <LayoutGrid className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      </div>

      {/* Main Split Workspace */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Places Sidebar */}
        <aside className="w-48 border-r border-slate-200 dark:border-slate-800 bg-slate-50/60 dark:bg-slate-900/30 p-2.5 flex flex-col justify-between shrink-0">
          <div className="space-y-1">
            <div className="px-2.5 py-1 text-[11px] font-medium text-slate-400">
              Locations
            </div>
            {PLACES.map((place) => {
              const Icon = place.icon;
              const active = currentPath === place.path && !searchQuery;
              return (
                <button
                  key={place.path}
                  type="button"
                  onClick={() => {
                    setCurrentPath(place.path);
                    setSearchQuery('');
                  }}
                  className={`w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-xs transition-colors ${
                    active
                      ? 'bg-sky-600 text-white font-medium'
                      : 'text-slate-700 dark:text-slate-300 hover:bg-slate-200/60 dark:hover:bg-slate-800/60'
                  }`}
                >
                  <Icon className="w-3.5 h-3.5 shrink-0" />
                  <span className="truncate">{place.label}</span>
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={() => onOpenTerminalAt(currentPath)}
            className="w-full flex items-center gap-2 px-2.5 py-2 rounded-lg text-xs font-medium text-slate-700 dark:text-slate-300 border border-slate-200 dark:border-slate-800 hover:bg-slate-100 dark:hover:bg-slate-800 transition-colors"
          >
            <Terminal className="w-3.5 h-3.5 text-sky-500 shrink-0" />
            <span className="truncate">Open in ForgeTerm</span>
          </button>
        </aside>

        {/* Directory Listing */}
        <div className="flex-1 min-w-0 overflow-y-auto p-3">
          {creatingType && (
            <form
              onSubmit={handleCreateSubmit}
              className="mb-3 p-2.5 rounded-lg border border-sky-500/40 bg-sky-500/5 flex items-center gap-2"
            >
              <input
                type="text"
                autoFocus
                value={newItemName}
                onChange={(e) => setNewItemName(e.target.value)}
                placeholder={creatingType === 'dir' ? 'folder-name' : 'filename.rs'}
                className="flex-1 px-2.5 py-1 text-xs font-mono rounded bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 focus:outline-none"
              />
              <button
                type="submit"
                className="px-3 py-1 text-xs font-medium rounded bg-sky-600 text-white whitespace-nowrap shrink-0"
              >
                Create
              </button>
              <button
                type="button"
                onClick={() => setCreatingType(null)}
                className="px-2.5 py-1 text-xs rounded text-slate-500 hover:text-slate-800 dark:hover:text-white"
              >
                Cancel
              </button>
            </form>
          )}

          {items.length === 0 ? (
            <div className="h-48 flex flex-col items-center justify-center text-center text-xs text-slate-500">
              <p>No files match this view.</p>
            </div>
          ) : viewMode === 'grid' ? (
            <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-2.5">
              {items.map((node) => {
                const isSelected = selectedPath === node.path;
                return (
                  <button
                    key={node.path}
                    type="button"
                    onClick={() => handleSelectNode(node)}
                    onDoubleClick={() => handleOpenNode(node)}
                    className={`p-3 rounded-xl border text-left flex flex-col items-start gap-2 transition-colors ${
                      isSelected
                        ? 'border-sky-500 bg-sky-500/10'
                        : 'border-slate-200 dark:border-slate-800 hover:bg-slate-50 dark:hover:bg-slate-900'
                    }`}
                  >
                    {node.type === 'dir' ? (
                      <Folder className="w-7 h-7 text-sky-500" />
                    ) : (
                      <FileText className="w-7 h-7 text-slate-400" />
                    )}
                    <div className="w-full">
                      <div className="text-xs font-medium truncate">{node.name}</div>
                      <div className="text-[11px] font-mono text-slate-400 tabular-nums">
                        {node.type === 'dir' ? 'Directory' : `${node.size} B`}
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="border border-slate-200 dark:border-slate-800 rounded-xl overflow-hidden divide-y divide-slate-200 dark:divide-slate-800">
              {items.map((node) => {
                const isSelected = selectedPath === node.path;
                const isRenaming = renamingPath === node.path;
                return (
                  <div
                    key={node.path}
                    onClick={() => handleSelectNode(node)}
                    onDoubleClick={() => handleOpenNode(node)}
                    className={`group flex items-center justify-between gap-3 px-3.5 py-2.5 text-xs cursor-pointer transition-colors ${
                      isSelected
                        ? 'bg-sky-500/10 text-slate-900 dark:text-white'
                        : 'hover:bg-slate-50 dark:hover:bg-slate-900/60 text-slate-700 dark:text-slate-300'
                    }`}
                  >
                    <div className="flex items-center gap-2.5 min-w-0 flex-1">
                      {node.type === 'dir' ? (
                        <Folder className="w-4 h-4 text-sky-500 shrink-0" />
                      ) : (
                        <FileText className="w-4 h-4 text-slate-400 shrink-0" />
                      )}
                      {isRenaming ? (
                        <form
                          onSubmit={(e) => {
                            e.preventDefault();
                            renameNode(node.path, renameInput);
                            setRenamingPath(null);
                          }}
                          className="flex items-center gap-1.5 flex-1"
                        >
                          <input
                            type="text"
                            autoFocus
                            value={renameInput}
                            onChange={(e) => setRenameInput(e.target.value)}
                            onClick={(e) => e.stopPropagation()}
                            className="px-2 py-0.5 text-xs font-mono rounded bg-white dark:bg-slate-900 border border-sky-500 focus:outline-none"
                          />
                          <button
                            type="submit"
                            onClick={(e) => e.stopPropagation()}
                            className="px-2 py-0.5 text-[11px] rounded bg-sky-600 text-white"
                          >
                            Apply
                          </button>
                        </form>
                      ) : (
                        <span className="font-medium truncate">{node.name}</span>
                      )}
                    </div>

                    <div className="flex items-center gap-4 shrink-0">
                      <span className="hidden sm:inline font-mono text-[11px] text-slate-400">
                        {node.permissions}
                      </span>
                      <span className="font-mono text-[11px] text-slate-500 tabular-nums w-14 text-right">
                        {node.type === 'dir' ? '—' : `${node.size} B`}
                      </span>
                      <div className="flex items-center gap-1 opacity-0 group-hover:opacity-100 transition-opacity">
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            setRenamingPath(node.path);
                            setRenameInput(node.name);
                          }}
                          aria-label={`Rename ${node.name}`}
                          className="p-1 rounded hover:bg-slate-200 dark:hover:bg-slate-800 text-slate-500"
                        >
                          <Pencil className="w-3 h-3" />
                        </button>
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            removeNode(node.path);
                            if (selectedPath === node.path) {
                              setSelectedPath(null);
                              setDraftContent(null);
                            }
                          }}
                          aria-label={`Delete ${node.name}`}
                          className="p-1 rounded hover:bg-red-500/15 text-slate-500 hover:text-red-500"
                        >
                          <Trash2 className="w-3 h-3" />
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* File Inspector & Editor Pane */}
        {selectedNode && selectedNode.type === 'file' && (
          <aside className="w-80 lg:w-96 border-l border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-900/40 flex flex-col shrink-0">
            <div className="px-3.5 py-2.5 border-b border-slate-200 dark:border-slate-800 flex items-center justify-between gap-2">
              <div className="min-w-0">
                <div className="text-xs font-semibold truncate">{selectedNode.name}</div>
                <div className="text-[11px] font-mono text-slate-500 truncate">
                  {selectedNode.language || 'text'} · {selectedNode.size} B
                </div>
              </div>
              <button
                type="button"
                onClick={handleSaveFile}
                className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-md text-xs font-medium bg-sky-600 hover:bg-sky-500 text-white whitespace-nowrap shrink-0"
              >
                <Save className="w-3.5 h-3.5" />
                {savedNotice ? 'Saved' : 'Save'}
              </button>
            </div>
            <textarea
              value={draftContent ?? ''}
              onChange={(e) => setDraftContent(e.target.value)}
              spellCheck={false}
              aria-label={`Edit ${selectedNode.name}`}
              className="flex-1 w-full p-3.5 bg-transparent font-mono text-xs leading-relaxed text-slate-800 dark:text-slate-200 resize-none focus:outline-none"
            />
          </aside>
        )}
      </div>
    </div>
  );
}
