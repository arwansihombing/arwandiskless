import { Package, Shield, Terminal, CheckSquare } from 'lucide-react';

interface PackagingSigningViewProps {
  onOpenFile: (filePath: string) => void;
}

export function PackagingSigningView({ onOpenFile }: PackagingSigningViewProps) {
  return (
    <div className="space-y-6">
      <div className="border-b border-slate-800 pb-5">
        <h1 className="text-2xl font-semibold tracking-tight text-slate-50">
          Single-MSI Packaging, SignPath Signing &amp; Hardware Verification Plan
        </h1>
        <p className="mt-1 text-sm text-slate-400">
          WiX Toolset v3 installs both the 24/7 Windows Service and native companion binaries in one MSI, signed automatically through SignPath Foundation under Apache-2.0.
        </p>
      </div>

      {/* Single-MSI Layout */}
      <section className="border border-slate-800 bg-slate-900/70">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-800 px-5 py-4">
          <div className="flex items-center gap-2">
            <Package className="h-5 w-5 text-amber-400" aria-hidden="true" />
            <h2 className="text-base font-semibold text-slate-100">
              arwan-diskless-server.msi Payload Layout (WiX v3)
            </h2>
          </div>
          <div className="flex flex-wrap items-center gap-4">
            <button
              type="button"
              onClick={() => onOpenFile('wix/main.wxs')}
              className="font-mono text-xs text-amber-400 hover:text-amber-300 hover:underline whitespace-nowrap shrink-0"
            >
              Inspect wix/main.wxs
            </button>
            <button
              type="button"
              onClick={() => onOpenFile('scripts/build.ps1')}
              className="font-mono text-xs text-amber-400 hover:text-amber-300 hover:underline whitespace-nowrap shrink-0"
            >
              Inspect scripts/build.ps1
            </button>
          </div>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-slate-800 bg-slate-950/60 text-xs text-slate-400">
              <tr>
                <th className="px-5 py-3 font-medium">Artifact</th>
                <th className="px-5 py-3 font-medium">Install Destination</th>
                <th className="px-5 py-3 font-medium">Lifecycle &amp; Recovery</th>
                <th className="px-5 py-3 font-medium">Signing</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/80">
              <tr>
                <td className="px-5 py-3 font-mono text-xs text-slate-100">arwan-diskless-service.exe</td>
                <td className="px-5 py-3 font-mono text-xs text-slate-300">Program Files\ArwanDiskless\bin\</td>
                <td className="px-5 py-3 text-xs text-slate-300">Windows Service · LocalSystem · Auto-Start · Failure Recovery Restart (5s)</td>
                <td className="px-5 py-3 text-xs text-emerald-400">SignPath Foundation</td>
              </tr>
              <tr>
                <td className="px-5 py-3 font-mono text-xs text-slate-100">arwan-diskless-console.exe</td>
                <td className="px-5 py-3 font-mono text-xs text-slate-300">Program Files\ArwanDiskless\bin\ + Start Menu</td>
                <td className="px-5 py-3 text-xs text-slate-300">Pure-Rust egui companion · Open/close freely over local IPC</td>
                <td className="px-5 py-3 text-xs text-emerald-400">SignPath Foundation</td>
              </tr>
              <tr>
                <td className="px-5 py-3 font-mono text-xs text-slate-100">arwan-image-tool.exe</td>
                <td className="px-5 py-3 font-mono text-xs text-slate-300">Program Files\ArwanDiskless\bin\ + Start Menu</td>
                <td className="px-5 py-3 text-xs text-slate-300">Manual desktop/CLI capture, DISM driver inject, validate &amp; publish</td>
                <td className="px-5 py-3 text-xs text-emerald-400">SignPath Foundation</td>
              </tr>
              <tr>
                <td className="px-5 py-3 font-mono text-xs text-slate-100">config.toml</td>
                <td className="px-5 py-3 font-mono text-xs text-slate-300">%ProgramData%\ArwanDiskless\config.toml</td>
                <td className="px-5 py-3 text-xs text-slate-300">Permanent / NeverOverwrite across MSI upgrades</td>
                <td className="px-5 py-3 text-xs text-slate-400">Plain TOML</td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      {/* SignPath & Build Steps */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        <section className="border border-slate-800 bg-slate-900/70 p-5">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Shield className="h-5 w-5 text-emerald-400" aria-hidden="true" />
              <h2 className="text-base font-semibold text-slate-100">
                SignPath Foundation Open-Source Policy
              </h2>
            </div>
            <button
              type="button"
              onClick={() => onOpenFile('.github/workflows/release-signpath.yml')}
              className="font-mono text-xs text-amber-400 hover:underline"
            >
              release-signpath.yml
            </button>
          </div>
          <ul className="mt-3 space-y-2.5 text-sm text-slate-300">
            <li>
              <strong className="text-slate-100">OSI Apache-2.0 eligibility:</strong> Zero proprietary components; reproducible builds triggered by GitHub tag <span className="font-mono">v*</span>.
            </li>
            <li>
              <strong className="text-slate-100">Signed first-party artifacts:</strong> <span className="font-mono">arwan-diskless-service.exe</span>, <span className="font-mono">arwan-diskless-console.exe</span>, <span className="font-mono">arwan-image-tool.exe</span>, and <span className="font-mono">arwan-diskless-server.msi</span>.
            </li>
            <li>
              <strong className="text-slate-100">Third-party driver boundary:</strong> Vendor NIC and GPU drivers (Intel, Realtek, NVIDIA, AMD) are never re-signed or redistributed by Arwan; they keep their official vendor WHQL signatures in the admin&rsquo;s local repository.
            </li>
          </ul>
        </section>

        <section className="border border-slate-800 bg-slate-900/70 p-5">
          <div className="flex items-center gap-2">
            <Terminal className="h-5 w-5 text-amber-400" aria-hidden="true" />
            <h2 className="text-base font-semibold text-slate-100">
              Windows Build Commands
            </h2>
          </div>
          <pre className="mt-3 overflow-x-auto border border-slate-800 bg-[#070b14] p-3 font-mono text-xs leading-6 text-slate-200">
{`# 1. Add MSVC target & verify toolchain on Windows x64
rustup target add x86_64-pc-windows-msvc

# 2. Run unit tests, release build, and WiX v3 MSI packaging
.\\scripts\\build.ps1

# 3. Verify Windows 11 + Riot Vanguard integrity on booted client
.\\scripts\\verify-vanguard-integrity.ps1

# 4. Run honest 1-client & 60-client cold-boot benchmark
.\\scripts\\benchmark-boot-storm.ps1 -ClientCount 60 -ServerUplinkGbps 40`}
          </pre>
        </section>
      </div>

      {/* Honest Engineering Boundaries */}
      <section className="border border-slate-800 bg-slate-900/70 p-5">
        <div className="flex items-center gap-2">
          <CheckSquare className="h-5 w-5 text-amber-400" aria-hidden="true" />
          <h2 className="text-base font-semibold text-slate-100">
            Honest Verification Boundaries (Requires Physical Windows Hardware)
          </h2>
        </div>
        <p className="mt-2 text-sm text-slate-400">
          This workspace was authored in a Linux environment without <span className="font-mono">x86_64-pc-windows-msvc</span>, WiX Toolset v3, or a 60-PC physical LAN. Before production deployment in a game center, validate these four items on real Windows hardware:
        </p>
        <ol className="mt-3 list-decimal space-y-2 pl-5 text-sm text-slate-300">
          <li>
            Compile &amp; test on Windows x64 via <span className="font-mono">.\scripts\build.ps1</span> and confirm <span className="font-mono">ArwanDisklessService</span> installs and auto-restarts cleanly via SCM.
          </li>
          <li>
            Exercise <span className="font-mono">crates/server/src/iscsi.rs</span> against live Windows 11 24H2 iSCSI Initiator + WinPE <span className="font-mono">iscsicli</span> (specifically multi-PDU Data-Out writes exceeding <span className="font-mono">FirstBurstLength</span> and large VHDX/RAW LUNs).
          </li>
          <li>
            Run <span className="font-mono">scripts/verify-vanguard-integrity.ps1</span> and launch Valorant on a booted client to confirm <span className="font-mono">vgk.sys</span> accepts the UEFI + Secure Boot + TPM 2.0 + HVCI boot chain.
          </li>
          <li>
            Run <span className="font-mono">scripts/benchmark-boot-storm.ps1</span> on 1 client and 60 simultaneous clients, publishing actual P50/P95/Max seconds and write-back reset verification without inflating claims.
          </li>
        </ol>
      </section>
    </div>
  );
}
