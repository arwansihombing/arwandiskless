import { ShieldCheck, Cpu, Network, HardDrive } from 'lucide-react';

interface BootChainVanguardProps {
  onOpenFile: (filePath: string) => void;
}

const BOOT_STAGES = [
  {
    step: '01',
    title: 'UEFI PXE Firmware Request',
    protocol: 'UDP 67 · crates/server/src/dhcp.rs',
    file: 'crates/server/src/dhcp.rs',
    detail:
      'Client broadcasts DHCPDISCOVER (Arch 0x0007/0x0009 UEFI x64). Server handles 60+ concurrent packets via a 128-worker Tokio semaphore, immediately purges any stale volatile write-back slot for that MAC, and replies with next-server + ipxe.efi.',
  },
  {
    step: '02',
    title: 'Stage-1 iPXE Binary Delivery',
    protocol: 'UDP 69 · crates/server/src/tftp.rs',
    file: 'crates/server/src/tftp.rs',
    detail:
      'Pure-Rust TFTP negotiates RFC 2348 blksize (1468 bytes), tsize, and RFC 7440 windowsize (8) to deliver the small UEFI ipxe.efi binary rapidly. Large OS payloads never go over TFTP.',
  },
  {
    step: '03',
    title: 'Dynamic Per-MAC iPXE Script & HTTP WinPE Stream',
    protocol: 'TCP 8080 · crates/server/src/http_boot.rs',
    file: 'crates/server/src/http_boot.rs',
    detail:
      'iPXE sends Option 77 ("iPXE") and fetches /boot.ipxe?mac=<MAC>. Server streams RAM-cached wimboot, BCD, boot.sdi, and boot.wim over HTTP/1.1 at wire speed.',
  },
  {
    step: '04',
    title: 'WinPE Boot-Critical NIC & Native iSCSI Initiator',
    protocol: 'WinPE startnet.cmd · crates/image-tool/src/winpe_iscsi.rs',
    file: 'crates/image-tool/src/winpe_iscsi.rs',
    detail:
      'Injected NIC drivers initialize the 1 Gbps link inside WinPE. Native Microsoft msiscsi + iscsicli connects to TCP 3260 without any custom .sys kernel driver.',
  },
  {
    step: '05',
    title: 'Multi-LUN SAN Mount (Read-Only Master + Volatile Write-Back)',
    protocol: 'TCP 3260 · crates/server/src/iscsi.rs + writeback.rs',
    file: 'crates/server/src/iscsi.rs',
    detail:
      'LUN 0 exposes the shared Read-Only Windows 11 Master Image (served from shared Master RAM Read Cache + NVMe) overlaid with volatile writes. LUN 1 exposes the client scratch area (128 MB RAM L1 + dedicated physical write-back SSD L2).',
  },
  {
    step: '06',
    title: 'Windows 11 + Riot Vanguard Boot-Start Integrity',
    protocol: 'scripts/verify-vanguard-integrity.ps1',
    file: 'scripts/verify-vanguard-integrity.ps1',
    detail:
      'Windows 11 boots cleanly with UEFI Secure Boot = On, TPM 2.0 = Present/Ready, HVCI = Running, and vgk.sys unmodified. Profile-specific WHQL GPU driver enables Valorant GPU acceleration.',
  },
];

const VANGUARD_CHECKS = [
  {
    requirement: 'UEFI Mode + Secure Boot State = On',
    policy: 'Enforced in firmware and preserved in master GPT/EFI image; zero Secure Boot bypasses.',
  },
  {
    requirement: 'TPM 2.0 Present & Ready',
    policy: 'Physical motherboard fTPM / dTPM untouched; image contains no TPM bypass registry keys.',
  },
  {
    requirement: 'HVCI / Memory Integrity = Running',
    policy: 'Zero custom Arwan .sys kernel drivers. Storage uses Microsoft native inbox iSCSI Initiator.',
  },
  {
    requirement: 'Driver Signature Hygiene (DISM without /ForceUnsigned)',
    policy: 'arwan-image-tool.exe invokes dism.exe /Add-Driver /Recurse exclusively on vendor-signed .inf + .cat packages.',
  },
  {
    requirement: 'Riot Vanguard (vgk.sys) Boot-Start Chain',
    policy: 'Unmodified boot-start service verified post-boot via scripts/verify-vanguard-integrity.ps1.',
  },
];

export function BootChainVanguard({ onOpenFile }: BootChainVanguardProps) {
  return (
    <div className="space-y-6">
      <div className="border-b border-slate-800 pb-5">
        <h1 className="text-2xl font-semibold tracking-tight text-slate-50">
          End-to-End Boot Chain, Driver Policy &amp; Vanguard Integrity
        </h1>
        <p className="mt-1 text-sm text-slate-400">
          Zero custom kernel drivers, strict NIC vs GPU driver separation, and uncompromised Windows 11 UEFI + Secure Boot + TPM 2.0 + HVCI compliance.
        </p>
      </div>

      {/* 6-Stage Pipeline */}
      <section aria-label="End-to-end boot stages" className="space-y-3">
        <h2 className="text-base font-semibold text-slate-100">
          Six-Stage Diskless SAN-Boot Pipeline
        </h2>
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
          {BOOT_STAGES.map((stage) => (
            <div
              key={stage.step}
              className="flex flex-col justify-between border border-slate-800 bg-slate-900/70 p-4"
            >
              <div>
                <div className="flex items-center justify-between text-xs text-slate-400">
                  <span className="font-mono font-semibold text-amber-400">Stage {stage.step}</span>
                  <span className="font-mono text-slate-400">{stage.protocol.split(' · ')[0]}</span>
                </div>
                <h3 className="mt-2 text-base font-semibold text-slate-100">{stage.title}</h3>
                <p className="mt-2 text-sm text-slate-300 leading-relaxed">{stage.detail}</p>
              </div>
              <div className="mt-4 border-t border-slate-800 pt-3">
                <button
                  type="button"
                  onClick={() => onOpenFile(stage.file)}
                  className="font-mono text-xs text-amber-400 hover:text-amber-300 underline-offset-4 hover:underline"
                >
                  Inspect {stage.file}
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* NIC vs GPU Driver Separation */}
      <section aria-label="NIC versus GPU driver policy" className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        <div className="border border-slate-800 bg-slate-900/70 p-5">
          <div className="flex items-center gap-2 text-amber-400">
            <Network className="h-5 w-5" aria-hidden="true" />
            <h2 className="text-base font-semibold text-slate-100">
              NIC Drivers — Boot-Critical
            </h2>
          </div>
          <p className="mt-2 text-sm text-slate-300">
            Without the matching PCI NIC driver inside WinPE <span className="font-mono">boot.wim</span>, the client cannot bring up Ethernet or connect to iSCSI TCP 3260 and boot fails immediately.
          </p>
          <dl className="mt-4 space-y-2 border-t border-slate-800 pt-3 text-xs">
            <div className="flex justify-between gap-4">
              <dt className="text-slate-400">Injection Target</dt>
              <dd className="font-mono text-slate-200">boot.wim (WinPE) + Offline Win11 OS</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-slate-400">Detection Key</dt>
              <dd className="font-mono text-slate-200">PCI\VEN_xxxx&amp;DEV_xxxx</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-slate-400">Injection Method</dt>
              <dd className="font-mono text-slate-200">dism.exe /Add-Driver /Recurse</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-slate-400">Boot-Time Download</dt>
              <dd className="font-semibold text-red-400">Strictly Prohibited (Local Repo Only)</dd>
            </div>
          </dl>
        </div>

        <div className="border border-slate-800 bg-slate-900/70 p-5">
          <div className="flex items-center gap-2 text-sky-400">
            <Cpu className="h-5 w-5" aria-hidden="true" />
            <h2 className="text-base font-semibold text-slate-100">
              GPU Drivers — Non-Boot-Critical (Profile-Only)
            </h2>
          </div>
          <p className="mt-2 text-sm text-slate-300">
            SAN boot does not require a GPU driver in WinPE, but Valorant requires hardware GPU acceleration once Windows 11 reaches desktop. Staged offline from official NVIDIA/AMD WHQL packs per hardware profile.
          </p>
          <dl className="mt-4 space-y-2 border-t border-slate-800 pt-3 text-xs">
            <div className="flex justify-between gap-4">
              <dt className="text-slate-400">Injection Target</dt>
              <dd className="font-mono text-slate-200">Offline OS Image (Matching Hardware Profile Only)</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-slate-400">Official Sources</dt>
              <dd className="font-mono text-slate-200">Admin-initiated NVIDIA / AMD WHQL Packs</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-slate-400">Post-Inject Check</dt>
              <dd className="font-mono text-slate-200">dism.exe /Get-Drivers + .cat verification</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-slate-400">Signing Ownership</dt>
              <dd className="text-emerald-400">Retains Original Vendor WHQL Signature</dd>
            </div>
          </dl>
        </div>
      </section>

      {/* Vanguard Compliance Table */}
      <section aria-label="Windows 11 and Riot Vanguard integrity matrix" className="border border-slate-800 bg-slate-900/70">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-800 px-5 py-4">
          <div className="flex items-center gap-2">
            <ShieldCheck className="h-5 w-5 text-emerald-400" aria-hidden="true" />
            <h2 className="text-base font-semibold text-slate-100">
              Windows 11 + Riot Vanguard Boot-Integrity Checklist
            </h2>
          </div>
          <button
            type="button"
            onClick={() => onOpenFile('scripts/verify-vanguard-integrity.ps1')}
            className="font-mono text-xs text-amber-400 hover:text-amber-300 hover:underline"
          >
            Open verify-vanguard-integrity.ps1
          </button>
        </div>
        <div className="divide-y divide-slate-800/80">
          {VANGUARD_CHECKS.map((item) => (
            <div
              key={item.requirement}
              className="grid grid-cols-1 gap-2 px-5 py-3.5 md:grid-cols-12 md:items-center"
            >
              <div className="text-sm font-medium text-slate-100 md:col-span-5">
                {item.requirement}
              </div>
              <div className="text-sm text-slate-400 md:col-span-7">{item.policy}</div>
            </div>
          ))}
        </div>
      </section>

      {/* Dual-Layer Write-Back Summary */}
      <div className="flex flex-col gap-3 border border-slate-800 bg-slate-900/70 p-5 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-start gap-3">
          <HardDrive className="mt-0.5 h-5 w-5 shrink-0 text-amber-400" aria-hidden="true" />
          <div>
            <h2 className="text-sm font-semibold text-slate-100">
              Volatile Per-Client Write-Back Architecture (128 MB RAM L1 + Dedicated Physical Scratch SSD)
            </h2>
            <p className="mt-1 text-xs text-slate-400">
              Zero write persistence across client reboots. Both RAM blocks and sparse scratch files under E:\ArwanWriteback are destroyed on PXE DISCOVER and iSCSI session close.
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={() => onOpenFile('crates/server/src/writeback.rs')}
          className="shrink-0 border border-slate-700 bg-slate-950 px-3 py-2 font-mono text-xs text-slate-200 hover:border-amber-500 hover:text-amber-300 whitespace-nowrap"
        >
          Inspect writeback.rs
        </button>
      </div>
    </div>
  );
}
