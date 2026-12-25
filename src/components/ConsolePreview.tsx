import { useMemo, useState } from 'react';
import { RotateCcw, Play, Square, RefreshCw, Search } from 'lucide-react';
import {
  createInitialClients,
  INITIAL_DRIVERS,
  INITIAL_IMAGES,
  INITIAL_LOGS,
  INITIAL_SUBSYSTEMS,
  type SimulatedClient,
  type SimulatedImage,
  type SimulatedLog,
  type SimulatedSubsystem,
  type SubsystemKey,
} from '../data/consoleSeed';

type ConsoleTab = 'dashboard' | 'clients' | 'images' | 'drivers' | 'logs';

export function ConsolePreview() {
  const [tab, setTab] = useState<ConsoleTab>('dashboard');
  const [subsystems, setSubsystems] = useState<SimulatedSubsystem[]>(INITIAL_SUBSYSTEMS);
  const [clients, setClients] = useState<SimulatedClient[]>(() => createInitialClients());
  const [images, setImages] = useState<SimulatedImage[]>(INITIAL_IMAGES);
  const [logs, setLogs] = useState<SimulatedLog[]>(INITIAL_LOGS);
  const [search, setSearch] = useState('');
  const [stageFilter, setStageFilter] = useState<'all' | 'online' | 'offline'>('all');

  const pushLog = (level: SimulatedLog['level'], component: string, message: string) => {
    const now = new Date();
    const time = now.toTimeString().slice(0, 8);
    setLogs((prev) => [
      { id: `log-${Date.now()}-${Math.random()}`, time, level, component, message },
      ...prev.slice(0, 79),
    ]);
  };

  const handleSubsystemAction = (key: SubsystemKey, action: 'start' | 'stop' | 'restart') => {
    setSubsystems((prev) =>
      prev.map((s) => {
        if (s.key !== key) return s;
        if (action === 'stop') {
          pushLog(
            'WARN',
            s.name,
            `Stopped ${s.name} via local IPC. Master Windows Service (ArwanDisklessService) remains active 24/7.`,
          );
          return { ...s, state: 'Stopped', activeConnections: 0 };
        }
        if (action === 'restart') {
          pushLog('INFO', s.name, `Restarted ${s.name} cleanly with zero master service interruption.`);
          return { ...s, state: 'Running', totalRequests: s.totalRequests + 1 };
        }
        pushLog('INFO', s.name, `Started ${s.name} on ${s.bind}.`);
        return { ...s, state: 'Running' };
      }),
    );
  };

  const handleSimulateReboot = (clientId: string) => {
    setClients((prev) =>
      prev.map((c) => {
        if (c.id !== clientId) return c;
        pushLog(
          'INFO',
          'writeback',
          `${c.id} (${c.mac}) rebooted via PXE DISCOVER — discarded ${c.wbRamMB} MB RAM + ${c.wbSsdMB} MB SSD volatile write-back delta.`,
        );
        return {
          ...c,
          stage: 'Windows 11 Ready',
          iscsiActive: true,
          wbRamMB: 0,
          wbSsdMB: 0,
          wbResets: c.wbResets + 1,
        };
      }),
    );
  };

  const handleSetActiveImage = (fileName: string) => {
    setImages((prev) =>
      prev.map((img) => ({
        ...img,
        isActive: img.fileName === fileName,
      })),
    );
    pushLog(
      'INFO',
      'storage',
      `Active read-only master image switched to ${fileName}. Master RAM read cache invalidated for next boot.`,
    );
  };

  const totals = useMemo(() => {
    const online = clients.filter((c) => c.stage !== 'Offline').length;
    const iscsi = clients.filter((c) => c.iscsiActive).length;
    const ramMB = clients.reduce((acc, c) => acc + c.wbRamMB, 0);
    const ssdMB = clients.reduce((acc, c) => acc + c.wbSsdMB, 0);
    const activeImage = images.find((i) => i.isActive)?.fileName ?? 'None';
    return { online, iscsi, ramMB, ssdMB, activeImage };
  }, [clients, images]);

  const visibleClients = useMemo(() => {
    const q = search.trim().toLowerCase();
    return clients.filter((c) => {
      if (stageFilter === 'online' && c.stage === 'Offline') return false;
      if (stageFilter === 'offline' && c.stage !== 'Offline') return false;
      if (!q) return true;
      return (
        c.id.toLowerCase().includes(q) ||
        c.mac.toLowerCase().includes(q) ||
        c.ip.includes(q) ||
        c.nicName.toLowerCase().includes(q) ||
        c.gpuName.toLowerCase().includes(q)
      );
    });
  }, [clients, search, stageFilter]);

  return (
    <div className="space-y-6">
      <div className="flex flex-col gap-3 border-b border-slate-800 pb-5 lg:flex-row lg:items-end lg:justify-between">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-slate-50">
            Native egui Console Companion Preview
          </h1>
          <p className="mt-1 text-sm text-slate-400">
            Interactive simulation of <span className="font-mono text-slate-200">arwan-diskless-console.exe</span>{' '}
            connected over local token-authenticated IPC (127.0.0.1:47890) to{' '}
            <span className="font-mono text-slate-200">ArwanDisklessService</span>.
          </p>
        </div>
        <div className="text-xs text-emerald-400 font-medium">
          Master Windows Service: Always-On (Closing Console Never Stops Service)
        </div>
      </div>

      {/* Sub-navigation bar */}
      <div
        role="tablist"
        aria-label="Console sections"
        className="flex flex-wrap items-center gap-1 border border-slate-800 bg-slate-900/80 p-1"
      >
        {(
          [
            ['dashboard', 'Dashboard & Subsystems'],
            ['clients', `Clients (${totals.online}/60)`],
            ['images', `Master Images (${images.length})`],
            ['drivers', `Driver Repo (${INITIAL_DRIVERS.length})`],
            ['logs', `Service Logs (${logs.length})`],
          ] as [ConsoleTab, string][]
        ).map(([id, label]) => (
          <button
            key={id}
            role="tab"
            type="button"
            aria-selected={tab === id}
            onClick={() => setTab(id)}
            className={`px-4 py-2 text-sm font-medium transition-colors whitespace-nowrap shrink-0 ${
              tab === id
                ? 'bg-amber-500 text-slate-950 font-semibold'
                : 'text-slate-300 hover:bg-slate-800 hover:text-white'
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {/* KPI Strip */}
      <div className="grid grid-cols-2 gap-4 border border-slate-800 bg-slate-900/70 p-4 md:grid-cols-4">
        <div>
          <div className="text-xs text-slate-400">Clients Online</div>
          <div className="mt-1 font-mono text-2xl font-semibold tabular-nums text-slate-50">
            {totals.online} <span className="text-sm font-normal text-slate-500">/ 60</span>
          </div>
        </div>
        <div>
          <div className="text-xs text-slate-400">Active iSCSI Sessions</div>
          <div className="mt-1 font-mono text-2xl font-semibold tabular-nums text-emerald-400">
            {totals.iscsi}
          </div>
        </div>
        <div>
          <div className="text-xs text-slate-400">Volatile Write-Back RAM (L1)</div>
          <div className="mt-1 font-mono text-2xl font-semibold tabular-nums text-slate-50">
            {(totals.ramMB / 1024).toFixed(2)} <span className="text-sm font-normal text-slate-400">GB</span>
          </div>
        </div>
        <div>
          <div className="text-xs text-slate-400">Volatile Write-Back SSD (L2)</div>
          <div className="mt-1 font-mono text-2xl font-semibold tabular-nums text-amber-400">
            {(totals.ssdMB / 1024).toFixed(2)} <span className="text-sm font-normal text-slate-400">GB</span>
          </div>
        </div>
      </div>

      {/* Active Tab Content */}
      {tab === 'dashboard' && (
        <div className="space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2 text-sm text-slate-300">
            <span>
              Active Read-Only Master Image:{' '}
              <strong className="font-mono text-slate-100">{totals.activeImage}</strong>
            </span>
            <span className="text-xs text-slate-400">
              Dedicated Write-Back Volume: E:\ArwanWriteback · Volatile (Discard on Reboot)
            </span>
          </div>

          <div className="overflow-x-auto border border-slate-800 bg-slate-900/70">
            <table className="w-full text-left text-sm">
              <thead className="border-b border-slate-800 bg-slate-950/60 text-xs text-slate-400">
                <tr>
                  <th className="px-4 py-3 font-medium">Subsystem</th>
                  <th className="px-4 py-3 font-medium">Bind Endpoint</th>
                  <th className="px-4 py-3 font-medium">State</th>
                  <th className="px-4 py-3 text-right font-medium">Active / Requests</th>
                  <th className="px-4 py-3 text-right font-medium">Component Controls</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/80">
                {subsystems.map((s) => (
                  <tr key={s.key} className="hover:bg-slate-800/40">
                    <td className="px-4 py-3">
                      <div className="font-medium text-slate-100">{s.name}</div>
                      <div className="text-xs text-slate-400">{s.protocol}</div>
                    </td>
                    <td className="px-4 py-3 font-mono text-xs text-slate-300">{s.bind}</td>
                    <td className="px-4 py-3">
                      <span
                        className={`text-sm font-medium ${
                          s.state === 'Running' ? 'text-emerald-400' : 'text-amber-400'
                        }`}
                      >
                        {s.state}
                      </span>
                    </td>
                    <td className="px-4 py-3 text-right font-mono text-xs tabular-nums text-slate-300">
                      {s.activeConnections} / {s.totalRequests.toLocaleString()}
                    </td>
                    <td className="px-4 py-3">
                      <div className="flex items-center justify-end gap-2">
                        <button
                          type="button"
                          onClick={() => handleSubsystemAction(s.key, 'start')}
                          disabled={s.state === 'Running'}
                          aria-label={`Start ${s.name}`}
                          className="inline-flex items-center gap-1 border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs font-medium text-slate-200 hover:border-emerald-500 hover:text-emerald-300 disabled:opacity-40 whitespace-nowrap"
                        >
                          <Play className="h-3 w-3" aria-hidden="true" />
                          <span>Start</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => handleSubsystemAction(s.key, 'stop')}
                          disabled={s.state === 'Stopped'}
                          aria-label={`Stop ${s.name}`}
                          className="inline-flex items-center gap-1 border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs font-medium text-slate-200 hover:border-red-500 hover:text-red-300 disabled:opacity-40 whitespace-nowrap"
                        >
                          <Square className="h-3 w-3" aria-hidden="true" />
                          <span>Stop</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => handleSubsystemAction(s.key, 'restart')}
                          aria-label={`Restart ${s.name}`}
                          className="inline-flex items-center gap-1 border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs font-medium text-slate-200 hover:border-amber-500 hover:text-amber-300 whitespace-nowrap"
                        >
                          <RefreshCw className="h-3 w-3" aria-hidden="true" />
                          <span>Restart</span>
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {tab === 'clients' && (
        <div className="space-y-4">
          <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div className="relative flex-1 max-w-md">
              <Search
                className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-500"
                aria-hidden="true"
              />
              <label htmlFor="client-search-input" className="sr-only">
                Search clients by PC ID, MAC, IP, NIC, or GPU
              </label>
              <input
                id="client-search-input"
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search PC-01, MAC, IP, Realtek, RTX 4060..."
                className="w-full border border-slate-700 bg-slate-950 py-2 pl-9 pr-3 text-sm text-slate-100 placeholder:text-slate-500 focus:border-amber-500 focus:outline-none"
              />
            </div>

            <div className="flex items-center gap-1 border border-slate-800 bg-slate-900 p-1">
              {(
                [
                  ['all', 'All 60'],
                  ['online', 'Online'],
                  ['offline', 'Offline'],
                ] as const
              ).map(([val, label]) => (
                <button
                  key={val}
                  type="button"
                  onClick={() => setStageFilter(val)}
                  className={`px-3 py-1.5 text-xs font-medium transition-colors whitespace-nowrap ${
                    stageFilter === val
                      ? 'bg-slate-800 text-amber-300'
                      : 'text-slate-400 hover:text-slate-100'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          <div className="max-h-[460px] overflow-auto border border-slate-800 bg-slate-900/70">
            <table className="w-full text-left text-sm">
              <thead className="sticky top-0 border-b border-slate-800 bg-slate-950 text-xs text-slate-400">
                <tr>
                  <th className="px-4 py-3 font-medium">Client</th>
                  <th className="px-4 py-3 font-medium">MAC / IP</th>
                  <th className="px-4 py-3 font-medium">Boot Stage</th>
                  <th className="px-4 py-3 font-medium">Hardware Profile (NIC / GPU)</th>
                  <th className="px-4 py-3 text-right font-medium">Volatile WB (RAM / SSD)</th>
                  <th className="px-4 py-3 text-right font-medium">Reboot Test</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/80">
                {visibleClients.map((c) => (
                  <tr key={c.id} className="hover:bg-slate-800/40">
                    <td className="px-4 py-2.5 font-mono font-medium text-slate-100">{c.id}</td>
                    <td className="px-4 py-2.5 font-mono text-xs text-slate-300">
                      <div>{c.mac}</div>
                      <div className="text-slate-500">{c.ip}</div>
                    </td>
                    <td className="px-4 py-2.5">
                      <span
                        className={`text-xs font-medium ${
                          c.stage === 'Windows 11 Ready'
                            ? 'text-emerald-400'
                            : c.stage === 'Offline'
                              ? 'text-slate-500'
                              : 'text-amber-400'
                        }`}
                      >
                        {c.stage}
                      </span>
                      <div className="font-mono text-xs text-slate-500 tabular-nums">
                        Resets: {c.wbResets}
                      </div>
                    </td>
                    <td className="px-4 py-2.5 text-xs text-slate-300">
                      <div>{c.nicName}</div>
                      <div className="text-slate-400">{c.gpuName}</div>
                    </td>
                    <td className="px-4 py-2.5 text-right font-mono text-xs tabular-nums text-slate-200">
                      {c.wbRamMB} MB / {c.wbSsdMB} MB
                    </td>
                    <td className="px-4 py-2.5 text-right">
                      <button
                        type="button"
                        onClick={() => handleSimulateReboot(c.id)}
                        aria-label={`Simulate reboot and discard write-back for ${c.id}`}
                        className="inline-flex items-center gap-1.5 border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs font-medium text-slate-200 hover:border-amber-500 hover:text-amber-300 whitespace-nowrap"
                      >
                        <RotateCcw className="h-3 w-3" aria-hidden="true" />
                        <span>Simulate Reboot</span>
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {tab === 'images' && (
        <div className="overflow-x-auto border border-slate-800 bg-slate-900/70">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-800 bg-slate-950/60 text-xs text-slate-400">
              <tr>
                <th className="px-4 py-3 font-medium">Master Image File</th>
                <th className="px-4 py-3 font-medium">Format</th>
                <th className="px-4 py-3 text-right font-medium">Size</th>
                <th className="px-4 py-3 font-medium">Published</th>
                <th className="px-4 py-3 text-right font-medium">Status / Action</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/80">
              {images.map((img) => (
                <tr key={img.fileName} className="hover:bg-slate-800/40">
                  <td className="px-4 py-3">
                    <div className="font-mono text-sm font-medium text-slate-100">{img.fileName}</div>
                    <div className="text-xs text-slate-400">
                      {img.profileTag} · {img.nicDriverCount} boot-critical NIC INFs verified
                    </div>
                  </td>
                  <td className="px-4 py-3 font-mono text-xs text-slate-300">{img.format}</td>
                  <td className="px-4 py-3 text-right font-mono text-xs tabular-nums text-slate-200">
                    {img.sizeGB.toFixed(1)} GB
                  </td>
                  <td className="px-4 py-3 font-mono text-xs text-slate-400">{img.publishedAt}</td>
                  <td className="px-4 py-3 text-right">
                    {img.isActive ? (
                      <span className="text-xs font-semibold text-emerald-400">Active Master (RO)</span>
                    ) : (
                      <button
                        type="button"
                        onClick={() => handleSetActiveImage(img.fileName)}
                        className="border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-medium text-slate-200 hover:border-amber-500 hover:text-amber-300 whitespace-nowrap"
                      >
                        Set Active
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {tab === 'drivers' && (
        <div className="overflow-x-auto border border-slate-800 bg-slate-900/70">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-800 bg-slate-950/60 text-xs text-slate-400">
              <tr>
                <th className="px-4 py-3 font-medium">INF Package</th>
                <th className="px-4 py-3 font-medium">Class</th>
                <th className="px-4 py-3 font-medium">PCI Hardware ID</th>
                <th className="px-4 py-3 font-medium">DISM Target</th>
                <th className="px-4 py-3 font-medium">Signing</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/80">
              {INITIAL_DRIVERS.map((drv) => (
                <tr key={drv.infName} className="hover:bg-slate-800/40">
                  <td className="px-4 py-3">
                    <div className="font-mono text-sm text-slate-100">{drv.infName}</div>
                    <div className="text-xs text-slate-400">
                      {drv.vendor} · v{drv.version}
                    </div>
                  </td>
                  <td className="px-4 py-3 text-xs font-medium">
                    <span
                      className={
                        drv.category.startsWith('NIC') ? 'text-amber-400' : 'text-sky-400'
                      }
                    >
                      {drv.category}
                    </span>
                  </td>
                  <td className="px-4 py-3 font-mono text-xs text-slate-300">{drv.pciId}</td>
                  <td className="px-4 py-3 text-xs text-slate-300">{drv.targetInjection}</td>
                  <td className="px-4 py-3 text-xs text-emerald-400">
                    {drv.vendorSigned ? 'Vendor WHQL Signed' : 'Unverified'}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {tab === 'logs' && (
        <div className="max-h-[420px] overflow-auto border border-slate-800 bg-[#070b14] p-4 font-mono text-xs leading-6">
          {logs.map((entry) => (
            <div key={entry.id} className="flex gap-3 border-b border-slate-900 py-1">
              <span className="shrink-0 tabular-nums text-slate-500">{entry.time}</span>
              <span
                className={`w-12 shrink-0 font-semibold ${
                  entry.level === 'ERROR'
                    ? 'text-red-400'
                    : entry.level === 'WARN'
                      ? 'text-amber-400'
                      : 'text-emerald-400'
                }`}
              >
                {entry.level}
              </span>
              <span className="w-32 shrink-0 truncate text-slate-400">{entry.component}</span>
              <span className="text-slate-200">{entry.message}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
