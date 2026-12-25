export type SubsystemKey = 'dhcp' | 'tftp' | 'http' | 'iscsi';

export interface SimulatedSubsystem {
  key: SubsystemKey;
  name: string;
  bind: string;
  protocol: string;
  state: 'Running' | 'Stopped';
  activeConnections: number;
  totalRequests: number;
}

export interface SimulatedClient {
  id: string;
  mac: string;
  ip: string;
  stage: 'Windows 11 Ready' | 'iSCSI LUN Active' | 'HTTP WinPE' | 'Offline';
  iscsiActive: boolean;
  wbRamMB: number;
  wbSsdMB: number;
  wbResets: number;
  nicName: string;
  nicPciId: string;
  gpuName: string;
  gpuPciId: string;
  bootSeconds: number | null;
  secureBoot: boolean;
  tpm20: boolean;
  hvci: boolean;
}

export interface SimulatedImage {
  fileName: string;
  format: 'RAW' | 'VHDX';
  sizeGB: number;
  publishedAt: string;
  profileTag: string;
  isActive: boolean;
  nicDriverCount: number;
}

export interface SimulatedDriver {
  infName: string;
  category: 'NIC (Boot-Critical)' | 'GPU (Profile-Only)';
  vendor: string;
  version: string;
  pciId: string;
  targetInjection: string;
  vendorSigned: boolean;
}

export interface SimulatedLog {
  id: string;
  time: string;
  level: 'INFO' | 'WARN' | 'ERROR';
  component: string;
  message: string;
}

export const INITIAL_SUBSYSTEMS: SimulatedSubsystem[] = [
  {
    key: 'dhcp',
    name: 'DHCP / ProxyDHCP Server',
    bind: '192.168.10.1:67 (UDP)',
    protocol: 'Pure Rust · 128 parallel workers',
    state: 'Running',
    activeConnections: 4,
    totalRequests: 1428,
  },
  {
    key: 'tftp',
    name: 'TFTP Stage-1 Boot Server',
    bind: '192.168.10.1:69 (UDP)',
    protocol: 'Pure Rust · blksize 1468 · windowsize 8',
    state: 'Running',
    activeConnections: 1,
    totalRequests: 312,
  },
  {
    key: 'http',
    name: 'HTTP/iPXE Payload Server',
    bind: '192.168.10.1:8080 (TCP)',
    protocol: 'Pure Rust · RAM-cached boot.wim',
    state: 'Running',
    activeConnections: 2,
    totalRequests: 964,
  },
  {
    key: 'iscsi',
    name: 'iSCSI Target (Multi-LUN)',
    bind: '192.168.10.1:3260 (TCP)',
    protocol: 'RFC 7143 · LUN 0 Master RO + LUN 1 Volatile WB',
    state: 'Running',
    activeConnections: 54,
    totalRequests: 482910,
  },
];

const NIC_PROFILES = [
  { name: 'Realtek Gaming 2.5GbE', pci: 'PCI\\VEN_10EC&DEV_8125' },
  { name: 'Intel I225-V Ethernet', pci: 'PCI\\VEN_8086&DEV_15F3' },
  { name: 'Realtek PCIe GbE 8111H', pci: 'PCI\\VEN_10EC&DEV_8168' },
];

const GPU_PROFILES = [
  { name: 'NVIDIA RTX 4060 (WHQL)', pci: 'PCI\\VEN_10DE&DEV_2882' },
  { name: 'NVIDIA RTX 3060 (WHQL)', pci: 'PCI\\VEN_10DE&DEV_2504' },
  { name: 'AMD RX 7600 (WHQL)', pci: 'PCI\\VEN_1002&DEV_7480' },
];

export function createInitialClients(): SimulatedClient[] {
  const list: SimulatedClient[] = [];
  for (let i = 1; i <= 60; i++) {
    const nic = NIC_PROFILES[(i - 1) % NIC_PROFILES.length];
    const gpu = GPU_PROFILES[(i - 1) % GPU_PROFILES.length];
    const isOffline = i > 54;
    const isBooting = i === 53 || i === 54;
    const hex = i.toString(16).toUpperCase().padStart(2, '0');
    const wbRam = isOffline ? 0 : isBooting ? 36 : 128;
    const wbSsd = isOffline ? 0 : isBooting ? 0 : 110 + ((i * 37) % 640);

    list.push({
      id: `PC-${String(i).padStart(2, '0')}`,
      mac: `D8:BB:C1:4A:10:${hex}`,
      ip: `192.168.10.${100 + i}`,
      stage: isOffline
        ? 'Offline'
        : isBooting
          ? 'iSCSI LUN Active'
          : 'Windows 11 Ready',
      iscsiActive: !isOffline,
      wbRamMB: wbRam,
      wbSsdMB: wbSsd,
      wbResets: 2 + (i % 5),
      nicName: nic.name,
      nicPciId: nic.pci,
      gpuName: gpu.name,
      gpuPciId: gpu.pci,
      bootSeconds: isOffline ? null : isBooting ? null : Number((12.4 + (i % 7) * 0.4).toFixed(1)),
      secureBoot: true,
      tpm20: true,
      hvci: true,
    });
  }
  return list;
}

export const INITIAL_IMAGES: SimulatedImage[] = [
  {
    fileName: 'win11-24h2-valorant-clean.raw',
    format: 'RAW',
    sizeGB: 118.4,
    publishedAt: '2026-12-22 04:15 UTC',
    profileTag: 'UEFI + Secure Boot + TPM 2.0 + HVCI',
    isActive: true,
    nicDriverCount: 3,
  },
  {
    fileName: 'win11-24h2-rtx3060-profile.vhdx',
    format: 'VHDX',
    sizeGB: 116.8,
    publishedAt: '2026-12-18 19:40 UTC',
    profileTag: 'UEFI + RTX 3060 WHQL Profile',
    isActive: false,
    nicDriverCount: 3,
  },
  {
    fileName: 'win11-24h2-amd-rx7600-profile.raw',
    format: 'RAW',
    sizeGB: 119.1,
    publishedAt: '2026-12-15 11:05 UTC',
    profileTag: 'UEFI + RX 7600 WHQL Profile',
    isActive: false,
    nicDriverCount: 3,
  },
];

export const INITIAL_DRIVERS: SimulatedDriver[] = [
  {
    infName: 'rt25cx21x64.inf',
    category: 'NIC (Boot-Critical)',
    vendor: 'Realtek Semiconductor',
    version: '1125.19.704.2025',
    pciId: 'PCI\\VEN_10EC&DEV_8125',
    targetInjection: 'boot.wim (WinPE) + Offline Win11 OS',
    vendorSigned: true,
  },
  {
    infName: 'e2fn.inf',
    category: 'NIC (Boot-Critical)',
    vendor: 'Intel Corporation',
    version: '2.1.4.3',
    pciId: 'PCI\\VEN_8086&DEV_15F3',
    targetInjection: 'boot.wim (WinPE) + Offline Win11 OS',
    vendorSigned: true,
  },
  {
    infName: 'rt640x64.inf',
    category: 'NIC (Boot-Critical)',
    vendor: 'Realtek Semiconductor',
    version: '10.71.312.2025',
    pciId: 'PCI\\VEN_10EC&DEV_8168',
    targetInjection: 'boot.wim (WinPE) + Offline Win11 OS',
    vendorSigned: true,
  },
  {
    infName: 'nv_dispi.inf',
    category: 'GPU (Profile-Only)',
    vendor: 'NVIDIA Corporation',
    version: '566.36 WHQL',
    pciId: 'PCI\\VEN_10DE&DEV_2882',
    targetInjection: 'Offline Win11 OS (RTX 4060 / 3060 profiles only)',
    vendorSigned: true,
  },
  {
    infName: 'u0407320.inf',
    category: 'GPU (Profile-Only)',
    vendor: 'Advanced Micro Devices',
    version: '24.12.1 WHQL',
    pciId: 'PCI\\VEN_1002&DEV_7480',
    targetInjection: 'Offline Win11 OS (RX 7600 profile only)',
    vendorSigned: true,
  },
];

export const INITIAL_LOGS: SimulatedLog[] = [
  {
    id: 'log-1',
    time: '09:42:11',
    level: 'INFO',
    component: 'master-service',
    message: 'ArwanDisklessService started via Windows SCM (LocalSystem, Auto-Start, Failure Recovery=Restart 5s).',
  },
  {
    id: 'log-2',
    time: '09:42:12',
    level: 'INFO',
    component: 'storage',
    message: 'Mounted active read-only master image win11-24h2-valorant-clean.raw (Master RAM Cache 16.0 GB).',
  },
  {
    id: 'log-3',
    time: '09:42:12',
    level: 'INFO',
    component: 'writeback',
    message: 'Purged leftover volatile scratch files in E:\\ArwanWriteback (dual-layer 128 MB RAM L1 + dedicated SSD L2).',
  },
  {
    id: 'log-4',
    time: '09:45:03',
    level: 'INFO',
    component: 'iscsi-target',
    message: '54 concurrent Windows native iSCSI Initiator sessions active (LUN 0 Master RO + LUN 1 Volatile Write-Back).',
  },
];
