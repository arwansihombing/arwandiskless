import test from 'node:test';
import assert from 'node:assert/strict';
import { calculateBootPhysics, HARDWARE_PRESETS } from './bootPhysics';

test('10 Gbps baseline with 60 clients honestly reports > 30s and identifies server uplink bottleneck', () => {
  const res = calculateBootPhysics(HARDWARE_PRESETS.baseline10g.input);
  assert.equal(res.meets30sConditionalGoal, false);
  assert.ok(
    res.concurrentClientsSec > 80,
    `Expected > 80s on 10 Gbps for 60 clients, got ${res.concurrentClientsSec}s`,
  );
  assert.match(res.primaryBottleneck, /Server Uplink Saturation/i);
});

test('40 Gbps QSFP+ with 92% RAM cache hit approaches <= 30s conditional target for 60 clients', () => {
  const res = calculateBootPhysics(HARDWARE_PRESETS.ideal40g.input);
  assert.ok(
    res.concurrentClientsSec <= 32,
    `Expected near/under 30s on 40 Gbps + 92% cache hit, got ${res.concurrentClientsSec}s`,
  );
  assert.ok(res.singleClientSec < 25);
});

test('1 client cached boot with trimmed image meets < 15s single-client criterion', () => {
  const res = calculateBootPhysics({
    ...HARDWARE_PRESETS.core100g.input,
    clientCount: 1,
    bootWimSizeMB: 220,
    osBootReadMB: 450,
  });
  assert.equal(res.meetsSingleClientTarget, true);
  assert.ok(res.singleClientSec < 15, `Expected < 15s, got ${res.singleClientSec}s`);
});

test('dual-layer volatile write-back splits 128 MB RAM L1 and remaining SSD L2 accurately', () => {
  const res = calculateBootPhysics({
    ...HARDWARE_PRESETS.baseline10g.input,
    clientCount: 60,
    writebackPerClientMB: 256,
    ramWritebackLimitMB: 128,
  });
  // 60 * 128 MB = 7.5 GB RAM, 60 * 128 MB = 7.5 GB SSD
  assert.equal(res.totalWritebackRamGB, 7.5);
  assert.equal(res.totalWritebackSsdGB, 7.5);
});

test('legacy TFTP for boot.wim is flagged as primary bottleneck', () => {
  const res = calculateBootPhysics({
    ...HARDWARE_PRESETS.ideal40g.input,
    stage2Transport: 'tftp-legacy',
  });
  assert.equal(res.primaryBottleneck, 'TFTP Stage-2 Transfer Overhead');
});
