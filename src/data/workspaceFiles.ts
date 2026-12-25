import releaseSignpathYaml from '../../.github/workflows/release-signpath.yml?raw';

export interface WorkspaceFile {
  path: string;
  group:
    | 'Root & Config'
    | 'crates/shared-lib'
    | 'crates/server'
    | 'crates/console'
    | 'crates/image-tool'
    | 'Packaging, CI & Scripts';
  language: string;
  content: string;
  lines: number;
  summary: string;
}

const rawModules = import.meta.glob('/arwan-diskless/**/*', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

function detectGroup(relPath: string): WorkspaceFile['group'] {
  if (relPath.startsWith('crates/shared-lib/')) return 'crates/shared-lib';
  if (relPath.startsWith('crates/server/')) return 'crates/server';
  if (relPath.startsWith('crates/console/')) return 'crates/console';
  if (relPath.startsWith('crates/image-tool/')) return 'crates/image-tool';
  if (
    relPath.startsWith('wix/') ||
    relPath.startsWith('scripts/') ||
    relPath.startsWith('.github/')
  ) {
    return 'Packaging, CI & Scripts';
  }
  return 'Root & Config';
}

function detectLanguage(relPath: string): string {
  if (relPath.endsWith('.rs')) return 'Rust';
  if (relPath.endsWith('.toml')) return 'TOML';
  if (relPath.endsWith('.wxs')) return 'WiX XML';
  if (relPath.endsWith('.ps1')) return 'PowerShell';
  if (relPath.endsWith('.yml') || relPath.endsWith('.yaml')) return 'YAML';
  if (relPath.endsWith('.md')) return 'Markdown';
  return 'Text';
}

const FILE_SUMMARIES: Record<string, string> = {
  'Cargo.toml': 'Workspace manifest (Apache-2.0, Rust 2021) uniting server, console, image-tool, and shared-lib.',
  'LICENSE': 'OSI-approved Apache-2.0 license required for free SignPath Foundation open-source code signing.',
  'README.md': 'Architecture overview, honest 30-second boot-storm physics analysis, build guide, and SignPath policy.',
  'config/config.toml': 'Default configuration installed to %ProgramData%\\ArwanDiskless\\config.toml.',
  'crates/shared-lib/src/config.rs': 'Strongly-typed TOML configuration for DHCP, TFTP, HTTP/iPXE, iSCSI, storage, and volatile write-back.',
  'crates/shared-lib/src/models.rs': 'Client registry records, hardware profiles, master image metadata, driver INF categories, and logs.',
  'crates/shared-lib/src/protocol.rs': 'Token-authenticated IPC request/response protocol between Console, Image Tool, and Windows Service.',
  'crates/server/src/main.rs': 'Entry point for arwan-diskless-service.exe supporting Windows SCM and foreground diagnostic mode.',
  'crates/server/src/service.rs': 'Always-on Windows Service supervisor managing individual DHCP/TFTP/HTTP/iSCSI subsystem lifecycles.',
  'crates/server/src/dhcp.rs': 'Pure-Rust concurrent UDP 67 DHCP/ProxyDHCP server built for 60+ client PXE boot storms.',
  'crates/server/src/tftp.rs': 'Pure-Rust concurrent UDP 69 TFTP server with RFC 2348 blksize/tsize and RFC 7440 windowsize.',
  'crates/server/src/http_boot.rs': 'Pure-Rust async HTTP/1.1 boot payload server streaming dynamic boot.ipxe and RAM-cached boot.wim.',
  'crates/server/src/iscsi.rs': 'Pure-Rust RFC 7143 multi-LUN iSCSI Target (LUN 0 Master RO + LUN 1 Volatile Write-Back) for Windows Initiator.',
  'crates/server/src/writeback.rs': 'Dual-layer volatile RAM (128 MB L1) + dedicated physical SSD scratch engine discarded on every reboot.',
  'crates/server/src/storage.rs': 'Read-only Master Image reader with shared 1 MB chunk RAM read cache and local driver repository scanner.',
  'crates/server/src/registry.rs': 'Thread-safe Client Registry tracking MAC, IP, boot stages, write-back bytes, and hardware profiles.',
  'crates/server/src/ipc.rs': 'Local 127.0.0.1 token-authenticated IPC server keeping UI companion decoupled from the 24/7 service.',
  'crates/console/src/app.rs': 'Pure-Rust egui/eframe desktop console (>= 15px font, high contrast) with subsystem controls & client management.',
  'crates/image-tool/src/dism.rs': 'Safe Rust wrapper around native dism.exe for /Capture-Image, /Mount-Image, /Add-Driver, and /Get-Drivers.',
  'crates/image-tool/src/driver_repo.rs': 'Local INF scanner separating Boot-Critical NIC drivers from Profile-Only GPU drivers (zero boot-time downloads).',
  'crates/image-tool/src/winpe_iscsi.rs': 'Generates WinPE startnet.cmd configuring native Microsoft msiscsi / iscsicli while preserving Secure Boot & TPM.',
  'crates/image-tool/src/publisher.rs': 'Publishes validated master images to server storage and registers metadata over local IPC.',
  'wix/main.wxs': 'Single-MSI WiX Toolset v3 manifest installing auto-start service with failure recovery, console, image tool, and config.',
  'build-release.ps1': 'One-command local Windows release orchestrator: auto-installs tools, self-signs EXEs/MSI with DigiCert timestamp, packages WiX v3 MSI, and verifies Authenticode.',
  'install-server.ps1': 'Standalone silent MSI installer (msiexec /qn /norestart) verifying ArwanDisklessService is Running + Automatic.',
  'README-BUILD.md': 'Operator guide for local one-command self-signed MSI builds, reboot resume, and honest manual prerequisites.',
  'scripts/ensure-tools.ps1': 'Idempotent Windows prerequisite installer for MSVC Build Tools, Rust stable, WiX v3, and Windows SDK signtool.exe with reboot detection.',
  'scripts/ensure-cert.ps1': 'Idempotent self-signed Code Signing certificate generator saving PFX/CER + external password.txt and trusting in LocalMachine\\Root.',
  'scripts/sign-artifacts.ps1': 'Signs EXE and MSI binaries via signtool.exe with SHA-256 and DigiCert RFC 3161 timestamping.',
  'scripts/verify-signature.ps1': 'Enforces Get-AuthenticodeSignature Status == Valid on all signed binaries and final MSI.',
  'scripts/build.ps1': 'PowerShell build script running cargo test, cargo build --release, and WiX v3 MSI packaging.',
  'scripts/verify-vanguard-integrity.ps1': 'Client-side Windows 11 validation checking UEFI Secure Boot = On, TPM 2.0, HVCI = Running, and vgk integrity.',
  'scripts/benchmark-boot-storm.ps1': 'Honest WoL 1-client & 60-client concurrent cold-boot benchmark harness reporting P50/P95/Max and bottlenecks.',
  '.github/workflows/release-signpath.yml': 'GitHub Actions pipeline compiling Windows x64 binaries + MSI and submitting first-party artifacts to SignPath Foundation.',
};

const GROUP_ORDER: WorkspaceFile['group'][] = [
  'Root & Config',
  'crates/shared-lib',
  'crates/server',
  'crates/console',
  'crates/image-tool',
  'Packaging, CI & Scripts',
];

export const WORKSPACE_FILES: WorkspaceFile[] = (() => {
  const entries: Record<string, string> = {};
  for (const [fullPath, content] of Object.entries(rawModules)) {
    const rel = fullPath.replace(/^\/arwan-diskless\//, '');
    entries[rel] = content;
  }
  entries['.github/workflows/release-signpath.yml'] = releaseSignpathYaml;

  return Object.entries(entries)
    .map(([path, content]) => ({
      path,
      group: detectGroup(path),
      language: detectLanguage(path),
      content,
      lines: content.split('\n').length,
      summary: FILE_SUMMARIES[path] ?? 'Part of the Arwan Diskless native Rust workspace.',
    }))
    .sort((a, b) => {
      const gDiff = GROUP_ORDER.indexOf(a.group) - GROUP_ORDER.indexOf(b.group);
      if (gDiff !== 0) return gDiff;
      return a.path.localeCompare(b.path);
    });
})();
