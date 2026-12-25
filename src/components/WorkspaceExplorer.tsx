import { useMemo, useState } from 'react';
import { Check, Copy, Download, FileCode2, FolderOpen, Search } from 'lucide-react';
import { WORKSPACE_FILES, type WorkspaceFile } from '../data/workspaceFiles';

interface WorkspaceExplorerProps {
  initialPath?: string | null;
  onDownloadZip: () => void;
}

export function WorkspaceExplorer({ initialPath, onDownloadZip }: WorkspaceExplorerProps) {
  const [selectedPath, setSelectedPath] = useState<string>(
    (initialPath && WORKSPACE_FILES.find((f) => f.path === initialPath)?.path) ??
      WORKSPACE_FILES.find((f) => f.path === 'crates/server/src/iscsi.rs')?.path ??
      WORKSPACE_FILES[0]?.path ??
      '',
  );
  const [search, setSearch] = useState('');
  const [copiedPath, setCopiedPath] = useState<string | null>(null);

  const filteredFiles = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return WORKSPACE_FILES;
    return WORKSPACE_FILES.filter(
      (f) =>
        f.path.toLowerCase().includes(q) ||
        f.group.toLowerCase().includes(q) ||
        f.summary.toLowerCase().includes(q),
    );
  }, [search]);

  const grouped = useMemo(() => {
    const map = new Map<WorkspaceFile['group'], WorkspaceFile[]>();
    for (const file of filteredFiles) {
      const arr = map.get(file.group) ?? [];
      arr.push(file);
      map.set(file.group, arr);
    }
    return Array.from(map.entries());
  }, [filteredFiles]);

  const activeFile = useMemo(
    () => WORKSPACE_FILES.find((f) => f.path === selectedPath) ?? filteredFiles[0] ?? null,
    [selectedPath, filteredFiles],
  );

  const totalLines = useMemo(
    () => WORKSPACE_FILES.reduce((sum, f) => sum + f.lines, 0),
    [],
  );

  const handleCopy = async () => {
    if (!activeFile) return;
    try {
      await navigator.clipboard.writeText(activeFile.content);
      setCopiedPath(activeFile.path);
      window.setTimeout(() => setCopiedPath(null), 1800);
    } catch {
      setCopiedPath(null);
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-col gap-3 border-b border-slate-800 pb-5 lg:flex-row lg:items-end lg:justify-between">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-slate-50">
            Rust Cargo Workspace Source
          </h1>
          <p className="mt-1 text-sm text-slate-400">
            {WORKSPACE_FILES.length} production files ·{' '}
            <span className="font-mono tabular-nums">{totalLines.toLocaleString()}</span> lines ·
            Apache-2.0 · Target <span className="font-mono text-slate-300">x86_64-pc-windows-msvc</span>
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-3">
          <div className="text-xs text-slate-400">
            Browser workbench only — Arwan Diskless Server itself ships with zero web UI or Tauri.
          </div>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* File Tree Pane */}
        <section
          aria-label="Rust workspace files"
          className="flex flex-col border border-slate-800 bg-slate-900/70 lg:col-span-4 xl:col-span-3"
        >
          <div className="border-b border-slate-800 p-3">
            <label htmlFor="workspace-file-search" className="sr-only">
              Filter workspace files
            </label>
            <div className="relative">
              <Search
                className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-500"
                aria-hidden="true"
              />
              <input
                id="workspace-file-search"
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Filter crate, module, or script..."
                className="w-full border border-slate-700 bg-slate-950 py-2 pl-9 pr-3 text-sm text-slate-100 placeholder:text-slate-500 focus:border-amber-500 focus:outline-none"
              />
            </div>
          </div>

          <div className="h-[440px] lg:h-[620px] overflow-y-auto divide-y divide-slate-800/80">
            {grouped.length === 0 ? (
              <div className="p-4 text-sm text-slate-400">
                No workspace files match &ldquo;{search}&rdquo;.
              </div>
            ) : (
              grouped.map(([groupName, files]) => (
                <div key={groupName} className="py-2">
                  <div className="flex items-center gap-2 px-3 py-1.5 text-xs font-semibold text-slate-400">
                    <FolderOpen className="h-3.5 w-3.5 text-amber-500" aria-hidden="true" />
                    <span>{groupName}</span>
                    <span className="ml-auto font-mono tabular-nums text-slate-500">
                      {files.length}
                    </span>
                  </div>
                  <ul>
                    {files.map((file) => {
                      const isSelected = activeFile?.path === file.path;
                      const shortName = file.path.startsWith(`${groupName}/`)
                        ? file.path.slice(groupName.length + 1)
                        : file.path;
                      return (
                        <li key={file.path}>
                          <button
                            type="button"
                            onClick={() => setSelectedPath(file.path)}
                            className={`flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-sm transition-colors ${
                              isSelected
                                ? 'bg-amber-500/15 text-amber-300 font-medium'
                                : 'text-slate-300 hover:bg-slate-800/70 hover:text-slate-100'
                            }`}
                          >
                            <span className="flex min-w-0 items-center gap-2">
                              <FileCode2
                                className={`h-3.5 w-3.5 shrink-0 ${
                                  isSelected ? 'text-amber-400' : 'text-slate-500'
                                }`}
                                aria-hidden="true"
                              />
                              <span className="truncate font-mono text-xs">{shortName}</span>
                            </span>
                            <span className="shrink-0 font-mono text-xs tabular-nums text-slate-500">
                              {file.lines}L
                            </span>
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              ))
            )}
          </div>
        </section>

        {/* Source Viewer Pane */}
        <section
          aria-label="Source code viewer"
          className="flex flex-col border border-slate-800 bg-slate-900/70 lg:col-span-8 xl:col-span-9"
        >
          {activeFile ? (
            <>
              <div className="flex flex-col gap-3 border-b border-slate-800 px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <h2 className="truncate font-mono text-sm font-semibold text-slate-100">
                      arwan-diskless/{activeFile.path}
                    </h2>
                    <span className="text-xs text-slate-500" aria-hidden="true">
                      ·
                    </span>
                    <span className="text-xs text-slate-400">{activeFile.language}</span>
                    <span className="text-xs text-slate-500" aria-hidden="true">
                      ·
                    </span>
                    <span className="font-mono text-xs tabular-nums text-slate-400">
                      {activeFile.lines} lines
                    </span>
                  </div>
                  <p className="mt-1 text-xs text-slate-400">{activeFile.summary}</p>
                </div>
                <div className="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    onClick={handleCopy}
                    className="inline-flex items-center gap-1.5 border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-medium text-slate-200 transition-colors hover:border-slate-500 hover:text-white whitespace-nowrap shrink-0"
                  >
                    {copiedPath === activeFile.path ? (
                      <>
                        <Check className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                        <span>Copied</span>
                      </>
                    ) : (
                      <>
                        <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                        <span>Copy File</span>
                      </>
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={onDownloadZip}
                    className="inline-flex items-center gap-1.5 bg-amber-500 px-3 py-2 text-xs font-semibold text-slate-950 transition-colors hover:bg-amber-400 whitespace-nowrap shrink-0"
                  >
                    <Download className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>Export .zip</span>
                  </button>
                </div>
              </div>

              <div className="h-[520px] lg:h-[612px] overflow-auto bg-[#070b14] p-4">
                <pre className="font-mono text-[13px] leading-relaxed text-slate-200">
                  {activeFile.content.split('\n').map((line, idx) => (
                    <div key={idx} className="table-row hover:bg-slate-800/40">
                      <span className="table-cell select-none pr-4 text-right text-xs tabular-nums text-slate-600">
                        {idx + 1}
                      </span>
                      <span className="table-cell whitespace-pre">{line}</span>
                    </div>
                  ))}
                </pre>
              </div>
            </>
          ) : (
            <div className="p-8 text-sm text-slate-400">Select a file from the tree to inspect its source.</div>
          )}
        </section>
      </div>
    </div>
  );
}
