import { useMemo, useState } from 'react';
import { AlertTriangle, CheckCircle2 } from 'lucide-react';
import {
  calculateBootPhysics,
  HARDWARE_PRESETS,
  type BootPhysicsInput,
  type UplinkSpeedGbps,
} from '../utils/bootPhysics';

export function BootPhysicsSimulator() {
  const [activePreset, setActivePreset] = useState<string>('baseline10g');
  const [input, setInput] = useState<BootPhysicsInput>(HARDWARE_PRESETS.baseline10g.input);

  const result = useMemo(() => calculateBootPhysics(input), [input]);

  const applyPreset = (key: string) => {
    setActivePreset(key);
    setInput(HARDWARE_PRESETS[key].input);
  };

  const updateField = <K extends keyof BootPhysicsInput>(key: K, value: BootPhysicsInput[K]) => {
    setActivePreset('custom');
    setInput((prev) => ({ ...prev, [key]: value }));
  };

  const phaseRows = [
    { label: '1. PXE DHCP + TFTP iPXE (ipxe.efi)', sec: result.phases.pxeDhcpTftpSec, color: 'bg-sky-500' },
    { label: '2. Stage-2 WinPE boot.wim Transfer', sec: result.phases.winpeTransferSec, color: 'bg-indigo-500' },
    { label: '3. WinPE wpeinit + Native msiscsi / iscsicli', sec: result.phases.winpeIscsiInitSec, color: 'bg-slate-400' },
    { label: '4. Windows 11 OS Block Reads (iSCSI LUN 0)', sec: result.phases.osIscsiReadSec, color: 'bg-amber-500' },
    { label: '5. Secure Boot + TPM + HVCI + Vanguard + Desktop', sec: result.phases.windowsServicesDesktopSec, color: 'bg-emerald-500' },
  ];

  return (
    <div className="space-y-6">
      <div className="border-b border-slate-800 pb-5">
        <h1 className="text-2xl font-semibold tracking-tight text-slate-50">
          60-Client Cold-Boot Physics &amp; Bottleneck Model
        </h1>
        <p className="mt-1 text-sm text-slate-400">
          30-second cold boot is a conditional engineering target, not a software promise. Adjust physical uplink, RAM read cache, NVMe throughput, and switch topology to inspect honest lower-bound timings and bottlenecks before running{' '}
          <span className="font-mono text-slate-200">scripts/benchmark-boot-storm.ps1</span> on real hardware.
        </p>
      </div>

      {/* Hardware Presets */}
      <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4">
        {Object.entries(HARDWARE_PRESETS).map(([key, preset]) => {
          const selected = activePreset === key;
          return (
            <button
              key={key}
              type="button"
              onClick={() => applyPreset(key)}
              className={`border p-4 text-left transition-colors ${
                selected
                  ? 'border-amber-500 bg-amber-500/10'
                  : 'border-slate-800 bg-slate-900/70 hover:border-slate-600'
              }`}
            >
              <div className="text-sm font-semibold text-slate-100">{preset.label}</div>
              <div className="mt-1 text-xs text-slate-400">{preset.description}</div>
            </button>
          );
        })}
      </div>

      {/* Honest Verdict Banner */}
      <div
        className={`flex items-start gap-3 border p-4 ${
          result.meets30sConditionalGoal
            ? 'border-emerald-700/60 bg-emerald-950/30 text-emerald-100'
            : 'border-amber-700/70 bg-amber-950/30 text-amber-100'
        }`}
      >
        {result.meets30sConditionalGoal ? (
          <CheckCircle2 className="mt-0.5 h-5 w-5 shrink-0 text-emerald-400" aria-hidden="true" />
        ) : (
          <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-amber-400" aria-hidden="true" />
        )}
        <div className="space-y-1">
          <div className="text-sm font-semibold">
            Primary Bottleneck: {result.primaryBottleneck}
          </div>
          <p className="text-sm text-slate-300">{result.bottleneckDetail}</p>
        </div>
      </div>

      {/* Key Metrics */}
      <div className="grid grid-cols-2 gap-4 border border-slate-800 bg-slate-900/70 p-4 lg:grid-cols-5">
        <div>
          <div className="text-xs text-slate-400">{input.clientCount} Clients Simultaneous</div>
          <div
            className={`mt-1 font-mono text-2xl font-semibold tabular-nums ${
              result.meets30sConditionalGoal ? 'text-emerald-400' : 'text-amber-400'
            }`}
          >
            {result.concurrentClientsSec.toFixed(1)}s
          </div>
          <div className="text-xs text-slate-500">
            {result.meets30sConditionalGoal ? 'Within <= 30s goal' : 'Exceeds 30s goal'}
          </div>
        </div>
        <div>
          <div className="text-xs text-slate-400">1 Client Cached Boot</div>
          <div
            className={`mt-1 font-mono text-2xl font-semibold tabular-nums ${
              result.meetsSingleClientTarget ? 'text-emerald-400' : 'text-slate-100'
            }`}
          >
            {result.singleClientSec.toFixed(1)}s
          </div>
          <div className="text-xs text-slate-500">Target: &lt; 15.0s (1 Gbps)</div>
        </div>
        <div>
          <div className="text-xs text-slate-400">Aggregate Read Burst</div>
          <div className="mt-1 font-mono text-2xl font-semibold tabular-nums text-slate-100">
            {result.totalReadGB.toFixed(1)} GB
          </div>
          <div className="text-xs text-slate-500">
            {result.aggregateThroughputGBps.toFixed(2)} GB/s sustained
          </div>
        </div>
        <div>
          <div className="text-xs text-slate-400">Per-Client Rate</div>
          <div className="mt-1 font-mono text-2xl font-semibold tabular-nums text-slate-100">
            {result.perClientRateMBps.toFixed(1)} MB/s
          </div>
          <div className="text-xs text-slate-500">Client NIC cap: {input.clientNicGbps} Gbps</div>
        </div>
        <div>
          <div className="text-xs text-slate-400">Volatile Write-Back Total</div>
          <div className="mt-1 font-mono text-lg font-semibold tabular-nums text-slate-100">
            {result.totalWritebackRamGB.toFixed(1)} GB RAM
          </div>
          <div className="font-mono text-xs tabular-nums text-amber-400">
            + {result.totalWritebackSsdGB.toFixed(1)} GB Scratch SSD
          </div>
        </div>
      </div>

      {/* Controls & Breakdown Split */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        <div className="space-y-4 border border-slate-800 bg-slate-900/70 p-5 lg:col-span-6">
          <h2 className="text-base font-semibold text-slate-100">Hardware &amp; Network Parameters</h2>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div>
              <label htmlFor="uplink-select" className="block text-xs font-medium text-slate-300">
                Server Uplink NIC
              </label>
              <select
                id="uplink-select"
                value={input.uplinkGbps}
                onChange={(e) => updateField('uplinkGbps', Number(e.target.value) as UplinkSpeedGbps)}
                className="mt-1.5 w-full border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-amber-500 focus:outline-none"
              >
                <option value={1}>1 Gbps (Single GbE)</option>
                <option value={10}>10 Gbps (SFP+)</option>
                <option value={25}>25 Gbps (SFP28)</option>
                <option value={40}>40 Gbps (QSFP+)</option>
                <option value={100}>100 Gbps (QSFP28)</option>
              </select>
            </div>

            <div>
              <label htmlFor="switch-select" className="block text-xs font-medium text-slate-300">
                Switch Fabric
              </label>
              <select
                id="switch-select"
                value={input.switchTopology}
                onChange={(e) =>
                  updateField(
                    'switchTopology',
                    e.target.value as BootPhysicsInput['switchTopology'],
                  )
                }
                className="mt-1.5 w-full border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-amber-500 focus:outline-none"
              >
                <option value="non-blocking">Non-Blocking Line Rate</option>
                <option value="oversubscribed-2to1">Oversubscribed 2:1 Backplane</option>
              </select>
            </div>

            <div>
              <label htmlFor="transport-select" className="block text-xs font-medium text-slate-300">
                Stage-2 boot.wim Transport
              </label>
              <select
                id="transport-select"
                value={input.stage2Transport}
                onChange={(e) =>
                  updateField(
                    'stage2Transport',
                    e.target.value as BootPhysicsInput['stage2Transport'],
                  )
                }
                className="mt-1.5 w-full border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 focus:border-amber-500 focus:outline-none"
              >
                <option value="http-ram-cached">HTTP/iPXE (RAM-Cached)</option>
                <option value="tftp-legacy">Legacy TFTP (Slow / Bottlenecked)</option>
              </select>
            </div>

            <div>
              <label htmlFor="client-count-input" className="flex justify-between text-xs font-medium text-slate-300">
                <span>Concurrent Clients</span>
                <span className="font-mono tabular-nums text-amber-400">{input.clientCount}</span>
              </label>
              <input
                id="client-count-input"
                type="range"
                min={1}
                max={100}
                value={input.clientCount}
                onChange={(e) => updateField('clientCount', Number(e.target.value))}
                className="mt-2.5 w-full accent-amber-500"
              />
            </div>

            <div>
              <label htmlFor="ram-hit-input" className="flex justify-between text-xs font-medium text-slate-300">
                <span>Master RAM Cache Hit Ratio</span>
                <span className="font-mono tabular-nums text-amber-400">
                  {Math.round(input.ramCacheHitRatio * 100)}%
                </span>
              </label>
              <input
                id="ram-hit-input"
                type="range"
                min={0}
                max={98}
                value={Math.round(input.ramCacheHitRatio * 100)}
                onChange={(e) => updateField('ramCacheHitRatio', Number(e.target.value) / 100)}
                className="mt-2.5 w-full accent-amber-500"
              />
            </div>

            <div>
              <label htmlFor="nvme-read-input" className="flex justify-between text-xs font-medium text-slate-300">
                <span>Master NVMe Read (GB/s)</span>
                <span className="font-mono tabular-nums text-amber-400">
                  {input.nvmeReadGBps.toFixed(1)} GB/s
                </span>
              </label>
              <input
                id="nvme-read-input"
                type="range"
                min={1}
                max={12}
                step={0.5}
                value={input.nvmeReadGBps}
                onChange={(e) => updateField('nvmeReadGBps', Number(e.target.value))}
                className="mt-2.5 w-full accent-amber-500"
              />
            </div>
          </div>
        </div>

        {/* Phase Breakdown */}
        <div className="space-y-4 border border-slate-800 bg-slate-900/70 p-5 lg:col-span-6">
          <div className="flex items-center justify-between">
            <h2 className="text-base font-semibold text-slate-100">
              End-to-End Cold-Boot Phase Breakdown ({input.clientCount} Clients)
            </h2>
            <span className="font-mono text-sm font-semibold tabular-nums text-slate-200">
              Total {result.concurrentClientsSec.toFixed(1)}s
            </span>
          </div>

          <div className="space-y-3">
            {phaseRows.map((row) => {
              const pct = Math.min(100, (row.sec / Math.max(1, result.concurrentClientsSec)) * 100);
              return (
                <div key={row.label}>
                  <div className="flex justify-between text-xs text-slate-300">
                    <span>{row.label}</span>
                    <span className="font-mono tabular-nums text-slate-100">{row.sec.toFixed(2)}s</span>
                  </div>
                  <div className="mt-1.5 h-2 w-full bg-slate-950">
                    <div
                      className={`h-2 ${row.color}`}
                      style={{ width: `${Math.max(2, pct)}%` }}
                    />
                  </div>
                </div>
              );
            })}
          </div>

          <div className="border-t border-slate-800 pt-3 text-xs text-slate-400">
            Effective Uplink: <span className="font-mono text-slate-200">{result.effectiveUplinkGBps} GB/s</span> ·
            Effective Master Storage (RAM+NVMe):{' '}
            <span className="font-mono text-slate-200">{result.effectiveStorageGBps} GB/s</span>.
            Note: BIOS/UEFI POST hardware init (~4–9s per motherboard) is outside server network control.
          </div>
        </div>
      </div>
    </div>
  );
}
