import { useState } from 'react';
import {
  Code2,
  Monitor,
  Gauge,
  ShieldCheck,
  Package,
  Download,
  Menu,
  X,
} from 'lucide-react';
import { WORKSPACE_FILES } from './data/workspaceFiles';
import { buildZipArchive } from './utils/zipBuilder';
import { WorkspaceExplorer } from './components/WorkspaceExplorer';
import { ConsolePreview } from './components/ConsolePreview';
import { BootPhysicsSimulator } from './components/BootPhysicsSimulator';
import { BootChainVanguard } from './components/BootChainVanguard';
import { PackagingSigningView } from './components/PackagingSigningView';

type SectionId = 'workspace' | 'console' | 'physics' | 'bootchain' | 'packaging';

const NAV_ITEMS: { id: SectionId; label: string; subtitle: string; icon: typeof Code2 }[] = [
  {
    id: 'workspace',
    label: 'Workspace Source',
    subtitle: '4 crates · WiX · CI',
    icon: Code2,
  },
  {
    id: 'console',
    label: 'Console UI Preview',
    subtitle: 'egui · 60-client IPC',
    icon: Monitor,
  },
  {
    id: 'physics',
    label: 'Boot Storm Physics',
    subtitle: 'Honest 30s model',
    icon: Gauge,
  },
  {
    id: 'bootchain',
    label: 'Boot Chain & Vanguard',
    subtitle: 'NIC/GPU · TPM · HVCI',
    icon: ShieldCheck,
  },
  {
    id: 'packaging',
    label: 'Packaging & CI',
    subtitle: 'Single MSI · SignPath',
    icon: Package,
  },
];

export default function App() {
  const [section, setSection] = useState<SectionId>('workspace');
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const [downloadStatus, setDownloadStatus] = useState<string | null>(null);
  const [explorerFocusFile, setExplorerFocusFile] = useState<string | null>(null);

  const handleDownloadWorkspace = () => {
    const zipBytes = buildZipArchive(
      WORKSPACE_FILES.map((f) => ({
        path: f.path.startsWith('.github/') ? f.path : `arwan-diskless/${f.path}`,
        content: f.content,
      })),
    );
    const copy = new Uint8Array(zipBytes.byteLength);
    copy.set(zipBytes);
    const blob = new Blob([copy.buffer], { type: 'application/zip' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = 'arwan-diskless-rust-workspace.zip';
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
    setDownloadStatus(`Exported ${WORKSPACE_FILES.length} files`);
    window.setTimeout(() => setDownloadStatus(null), 3000);
  };

  const handleOpenFileInWorkspace = (filePath: string) => {
    setExplorerFocusFile(filePath);
    setSection('workspace');
  };

  const activeNav = NAV_ITEMS.find((n) => n.id === section) ?? NAV_ITEMS[0];

  return (
    <div className="flex min-h-screen bg-[#090e1a] text-slate-100">
      {/* Desktop Sidebar */}
      <aside className="hidden w-64 shrink-0 flex-col border-r border-slate-800 bg-[#0c1222] lg:flex">
        <div className="border-b border-slate-800 px-5 py-4">
          <div className="text-base font-bold tracking-tight text-slate-50">
            Arwan Diskless
          </div>
          <div className="mt-0.5 text-xs text-slate-400">
            Rust Native Windows Suite
          </div>
        </div>

        <nav aria-label="Workbench navigation" className="flex-1 space-y-1 p-3">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = section === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setSection(item.id)}
                className={`flex w-full items-center gap-3 px-3 py-2.5 text-left transition-colors ${
                  active
                    ? 'bg-amber-500/15 text-amber-300'
                    : 'text-slate-300 hover:bg-slate-800/70 hover:text-white'
                }`}
              >
                <Icon
                  className={`h-4 w-4 shrink-0 ${active ? 'text-amber-400' : 'text-slate-500'}`}
                  aria-hidden="true"
                />
                <div className="min-w-0">
                  <div className="truncate text-sm font-medium">{item.label}</div>
                  <div className="truncate text-xs text-slate-500">{item.subtitle}</div>
                </div>
              </button>
            );
          })}
        </nav>

        <div className="border-t border-slate-800 p-4 text-xs text-slate-400 space-y-1.5">
          <div className="font-medium text-slate-300">Architecture Guarantees</div>
          <div>Pure Rust · Zero Web Runtime</div>
          <div>Zero Custom .sys Driver</div>
          <div>Apache-2.0 · SignPath Ready</div>
        </div>
      </aside>

      {/* Mobile Drawer */}
      {mobileMenuOpen && (
        <div className="fixed inset-0 z-40 flex lg:hidden">
          <div
            className="fixed inset-0 bg-black/70"
            onClick={() => setMobileMenuOpen(false)}
            aria-hidden="true"
          />
          <aside className="relative z-50 flex w-64 flex-col border-r border-slate-800 bg-[#0c1222]">
            <div className="flex items-center justify-between border-b border-slate-800 px-4 py-4">
              <span className="text-base font-bold text-slate-50">Arwan Diskless</span>
              <button
                type="button"
                onClick={() => setMobileMenuOpen(false)}
                aria-label="Close navigation menu"
                className="p-1.5 text-slate-400 hover:text-white"
              >
                <X className="h-5 w-5" aria-hidden="true" />
              </button>
            </div>
            <nav aria-label="Mobile workbench navigation" className="space-y-1 p-3">
              {NAV_ITEMS.map((item) => {
                const Icon = item.icon;
                const active = section === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => {
                      setSection(item.id);
                      setMobileMenuOpen(false);
                    }}
                    className={`flex w-full items-center gap-3 px-3 py-2.5 text-left ${
                      active
                        ? 'bg-amber-500/15 text-amber-300'
                        : 'text-slate-300 hover:bg-slate-800/70'
                    }`}
                  >
                    <Icon className="h-4 w-4 shrink-0" aria-hidden="true" />
                    <span className="text-sm font-medium">{item.label}</span>
                  </button>
                );
              })}
            </nav>
          </aside>
        </div>
      )}

      {/* Main Column */}
      <div className="flex min-w-0 flex-1 flex-col">
        {/* Top Bar Contract: Breadcrumb on left, 1 primary CTA on right */}
        <header className="flex items-center justify-between gap-4 border-b border-slate-800 bg-[#0c1222] px-4 py-3 sm:px-6">
          <div className="flex min-w-0 items-center gap-3">
            <button
              type="button"
              onClick={() => setMobileMenuOpen(true)}
              aria-label="Open navigation menu"
              className="p-1.5 text-slate-300 hover:text-white lg:hidden"
            >
              <Menu className="h-5 w-5" aria-hidden="true" />
            </button>
            <div className="flex min-w-0 items-center gap-2 text-sm">
              <span className="hidden text-slate-400 sm:inline whitespace-nowrap">
                Arwan Diskless
              </span>
              <span className="hidden text-slate-600 sm:inline" aria-hidden="true">
                /
              </span>
              <span className="truncate font-semibold text-slate-100">{activeNav.label}</span>
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-3">
            {downloadStatus && (
              <span className="hidden text-xs font-medium text-emerald-400 sm:inline whitespace-nowrap">
                {downloadStatus}
              </span>
            )}
            <button
              type="button"
              onClick={handleDownloadWorkspace}
              aria-label="Download Rust Workspace (.zip)"
              className="inline-flex items-center gap-2 bg-amber-500 px-3.5 py-2 text-xs font-semibold text-slate-950 transition-colors hover:bg-amber-400 whitespace-nowrap shrink-0 sm:px-4"
            >
              <Download className="h-3.5 w-3.5" aria-hidden="true" />
              <span className="sm:hidden">Export .zip</span>
              <span className="hidden sm:inline">Download Rust Workspace (.zip)</span>
            </button>
          </div>
        </header>

        <main className="mx-auto w-full max-w-[1280px] flex-1 px-4 py-6 sm:px-6">
          {section === 'workspace' && (
            <WorkspaceExplorer
              key={explorerFocusFile ?? 'default'}
              initialPath={explorerFocusFile}
              onDownloadZip={handleDownloadWorkspace}
            />
          )}
          {section === 'console' && <ConsolePreview />}
          {section === 'physics' && <BootPhysicsSimulator />}
          {section === 'bootchain' && (
            <BootChainVanguard onOpenFile={handleOpenFileInWorkspace} />
          )}
          {section === 'packaging' && (
            <PackagingSigningView onOpenFile={handleOpenFileInWorkspace} />
          )}
        </main>
      </div>
    </div>
  );
}
