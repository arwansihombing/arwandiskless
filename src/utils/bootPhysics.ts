export type UplinkSpeedGbps = 1 | 10 | 25 | 40 | 100;
export type SwitchTopology = 'non-blocking' | 'oversubscribed-2to1';
export type Stage2Transport = 'http-ram-cached' | 'tftp-legacy';

export interface BootPhysicsInput {
  clientCount: number;
  uplinkGbps: UplinkSpeedGbps;
  clientNicGbps: number;
  switchTopology: SwitchTopology;
  stage2Transport: Stage2Transport;
  nvmeReadGBps: number;
  ramCacheHitRatio: number; // 0.0 to 0.99
  bootWimSizeMB: number;
  osBootReadMB: number;
  writebackPerClientMB: number;
  ramWritebackLimitMB: number;
}

export interface BootPhaseBreakdown {
  pxeDhcpTftpSec: number;
  winpeTransferSec: number;
  winpeIscsiInitSec: number;
  osIscsiReadSec: number;
  windowsServicesDesktopSec: number;
}

export interface BootPhysicsResult {
  singleClientSec: number;
  concurrentClientsSec: number;
  totalReadGB: number;
  effectiveUplinkGBps: number;
  effectiveStorageGBps: number;
  aggregateThroughputGBps: number;
  perClientRateMBps: number;
  totalWritebackRamGB: number;
  totalWritebackSsdGB: number;
  meetsSingleClientTarget: boolean; // < 15s
  meets30sConditionalGoal: boolean; // <= 30s
  primaryBottleneck: string;
  bottleneckDetail: string;
  phases: BootPhaseBreakdown;
}

export const HARDWARE_PRESETS: Record<
  string,
  { label: string; description: string; input: BootPhysicsInput }
> = {
  baseline10g: {
    label: '10 Gbps Baseline (Bottlenecked)',
    description: 'Typical 10G server uplink with 60 clients — physically cannot reach 30s.',
    input: {
      clientCount: 60,
      uplinkGbps: 10,
      clientNicGbps: 1,
      switchTopology: 'non-blocking',
      stage2Transport: 'http-ram-cached',
      nvmeReadGBps: 3.5,
      ramCacheHitRatio: 0.75,
      bootWimSizeMB: 320,
      osBootReadMB: 1300,
      writebackPerClientMB: 260,
      ramWritebackLimitMB: 128,
    },
  },
  mid25g: {
    label: '25 Gbps SFP28 + 32 GB RAM Cache',
    description: 'Single 25G uplink + PCIe Gen4 NVMe + warm Master RAM cache.',
    input: {
      clientCount: 60,
      uplinkGbps: 25,
      clientNicGbps: 1,
      switchTopology: 'non-blocking',
      stage2Transport: 'http-ram-cached',
      nvmeReadGBps: 6.0,
      ramCacheHitRatio: 0.88,
      bootWimSizeMB: 280,
      osBootReadMB: 1200,
      writebackPerClientMB: 260,
      ramWritebackLimitMB: 128,
    },
  },
  ideal40g: {
    label: '40 Gbps QSFP+ + 64 GB RAM Cache',
    description: 'Physically capable of approaching <= 30s cold-boot for 60 concurrent clients.',
    input: {
      clientCount: 60,
      uplinkGbps: 40,
      clientNicGbps: 1,
      switchTopology: 'non-blocking',
      stage2Transport: 'http-ram-cached',
      nvmeReadGBps: 7.0,
      ramCacheHitRatio: 0.92,
      bootWimSizeMB: 260,
      osBootReadMB: 1100,
      writebackPerClientMB: 260,
      ramWritebackLimitMB: 128,
    },
  },
  core100g: {
    label: '100 Gbps Core + Non-Blocking Switch',
    description: 'Zero server uplink contention; bounded only by 1 Gbps client NIC & OS init.',
    input: {
      clientCount: 60,
      uplinkGbps: 100,
      clientNicGbps: 1,
      switchTopology: 'non-blocking',
      stage2Transport: 'http-ram-cached',
      nvmeReadGBps: 10.0,
      ramCacheHitRatio: 0.95,
      bootWimSizeMB: 260,
      osBootReadMB: 1100,
      writebackPerClientMB: 260,
      ramWritebackLimitMB: 128,
    },
  },
};

function round2(n: number): number {
  return Math.round(n * 100) / 100;
}

/**
 * Computes honest cold-boot duration & physical bottleneck attribution for
 * 1 client and N concurrent clients based on wire speed, RAM cache hit rate,
 * NVMe throughput, switch backplane, and HTTP vs TFTP transport.
 */
export function calculateBootPhysics(input: BootPhysicsInput): BootPhysicsResult {
  const clients = Math.max(1, Math.min(200, Math.round(input.clientCount)));
  const hitRatio = Math.max(0, Math.min(0.99, input.ramCacheHitRatio));
  const missRatio = 1 - hitRatio;

  // Effective TCP/iSCSI payload efficiency (~92% after Ethernet/IP/TCP/iSCSI framing)
  const rawUplinkGBps = (input.uplinkGbps * 0.92) / 8;
  const switchFactor = input.switchTopology === 'oversubscribed-2to1' ? 0.55 : 1.0;
  const effectiveUplinkGBps = rawUplinkGBps * switchFactor;

  const clientCapGBps = (Math.max(0.1, input.clientNicGbps) * 0.92) / 8;
  const clientAggregateCapGBps = clientCapGBps * clients;

  // Master RAM read cache serves hot OS blocks at ~42 GB/s (DDR4/DDR5 server memory),
  // while cache misses hit the NVMe master drive.
  const dramGBps = 42.0;
  const nvmeGBps = Math.max(0.25, input.nvmeReadGBps);
  const effectiveStorageGBps = 1 / (hitRatio / dramGBps + missRatio / nvmeGBps);

  // Aggregate read throughput is bounded by the narrowest physical pipe.
  const aggregateThroughputGBps = Math.min(
    effectiveUplinkGBps,
    effectiveStorageGBps,
    clientAggregateCapGBps,
  );

  // Per-client transfer rates
  const perClientConcurrentGBps = Math.min(clientCapGBps, aggregateThroughputGBps / clients);
  const perClientSingleGBps = Math.min(clientCapGBps, effectiveUplinkGBps, effectiveStorageGBps);

  // TFTP penalty when serving large boot.wim over UDP TFTP instead of HTTP
  const stage2RateFactor = input.stage2Transport === 'tftp-legacy' ? 0.18 : 1.0;

  const bootWimGB = input.bootWimSizeMB / 1024;
  const osReadGB = input.osBootReadMB / 1024;
  const totalReadGB = (bootWimGB + osReadGB) * clients;

  // Phase timings for N concurrent clients
  const pxeDhcpTftpSec = 1.6 + Math.min(2.4, clients * 0.015); // Parallel DHCP + small ipxe.efi (~1 MB)
  const winpeTransferSec = bootWimGB / (perClientConcurrentGBps * stage2RateFactor);
  const winpeIscsiInitSec = 2.8; // wpeinit + msiscsi + iscsicli LUN 0/1 attach
  const osIscsiReadSec = osReadGB / perClientConcurrentGBps;
  const windowsServicesDesktopSec = 4.5; // UEFI Secure Boot + TPM + HVCI + Vanguard vgk + GPU init

  const concurrentClientsSec =
    pxeDhcpTftpSec +
    winpeTransferSec +
    winpeIscsiInitSec +
    osIscsiReadSec +
    windowsServicesDesktopSec;

  // Single-client cached boot duration (1 client on 1 Gbps with warm RAM cache)
  const singleClientSec =
    1.5 +
    bootWimGB / (perClientSingleGBps * stage2RateFactor) +
    2.6 +
    osReadGB / perClientSingleGBps +
    4.2;

  // Dual-layer volatile write-back footprint (RAM L1 up to ramWritebackLimitMB, remainder spills to dedicated SSD)
  const ramPerClientMB = Math.min(input.writebackPerClientMB, input.ramWritebackLimitMB);
  const ssdPerClientMB = Math.max(0, input.writebackPerClientMB - input.ramWritebackLimitMB);
  const totalWritebackRamGB = (ramPerClientMB * clients) / 1024;
  const totalWritebackSsdGB = (ssdPerClientMB * clients) / 1024;

  // Honest primary bottleneck identification
  let primaryBottleneck = 'Client 1 Gbps NIC & Windows Init';
  let bottleneckDetail =
    'Server uplink and RAM cache have headroom; each seat is bounded by its own 1 Gbps NIC (~115 MB/s) and Windows 11/Vanguard boot services.';

  if (input.stage2Transport === 'tftp-legacy') {
    primaryBottleneck = 'TFTP Stage-2 Transfer Overhead';
    bottleneckDetail =
      'Streaming boot.wim over UDP TFTP stalls under 60-client concurrency. Switch Stage-2 boot.wim delivery to HTTP/iPXE with RAM caching.';
  } else if (input.switchTopology === 'oversubscribed-2to1' && effectiveUplinkGBps <= effectiveStorageGBps) {
    primaryBottleneck = 'Switch Backplane Oversubscription';
    bottleneckDetail =
      'An oversubscribed switch cuts effective aggregate throughput nearly in half during simultaneous 60-client reads. Use a non-blocking L2/L3 switch.';
  } else if (effectiveUplinkGBps <= effectiveStorageGBps && effectiveUplinkGBps < clientAggregateCapGBps) {
    primaryBottleneck = `Server Uplink Saturation (${input.uplinkGbps} Gbps)`;
    bottleneckDetail =
      `60 concurrent clients demand ${round2(totalReadGB)} GB of OS reads, saturating the ${input.uplinkGbps} Gbps server uplink (${round2(effectiveUplinkGBps)} GB/s usable). Upgrade to 25/40/100 Gbps uplink to reduce wait time.`;
  } else if (effectiveStorageGBps < effectiveUplinkGBps && effectiveStorageGBps < clientAggregateCapGBps) {
    primaryBottleneck = 'Master NVMe Storage / RAM Cache Misses';
    bottleneckDetail =
      `Cache misses (${Math.round(missRatio * 100)}%) fall through to NVMe (${nvmeGBps} GB/s). Increase Master RAM Read Cache (32–64 GB) so hot Windows 11 OS blocks serve from DRAM.`;
  }

  return {
    singleClientSec: round2(singleClientSec),
    concurrentClientsSec: round2(concurrentClientsSec),
    totalReadGB: round2(totalReadGB),
    effectiveUplinkGBps: round2(effectiveUplinkGBps),
    effectiveStorageGBps: round2(effectiveStorageGBps),
    aggregateThroughputGBps: round2(aggregateThroughputGBps),
    perClientRateMBps: round2(perClientConcurrentGBps * 1024),
    totalWritebackRamGB: round2(totalWritebackRamGB),
    totalWritebackSsdGB: round2(totalWritebackSsdGB),
    meetsSingleClientTarget: singleClientSec < 15.0,
    meets30sConditionalGoal: concurrentClientsSec <= 30.0,
    primaryBottleneck,
    bottleneckDetail,
    phases: {
      pxeDhcpTftpSec: round2(pxeDhcpTftpSec),
      winpeTransferSec: round2(winpeTransferSec),
      winpeIscsiInitSec: round2(winpeIscsiInitSec),
      osIscsiReadSec: round2(osIscsiReadSec),
      windowsServicesDesktopSec: round2(windowsServicesDesktopSec),
    },
  };
}
