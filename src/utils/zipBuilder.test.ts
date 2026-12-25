import test from 'node:test';
import assert from 'node:assert/strict';
import { buildZipArchive, crc32 } from './zipBuilder';

test('crc32 matches IEEE 802.3 standard test vector "123456789"', () => {
  const bytes = new TextEncoder().encode('123456789');
  assert.equal(crc32(bytes), 0xcbf43926);
});

test('buildZipArchive emits valid local header, central directory, and EOCD signatures', () => {
  const archive = buildZipArchive([
    { path: 'arwan-diskless/Cargo.toml', content: '[workspace]\nmembers = []\n' },
    { path: 'arwan-diskless/README.md', content: '# Arwan Diskless\n' },
  ]);
  const view = new DataView(archive.buffer, archive.byteOffset, archive.byteLength);

  // Local File Header magic PK\x03\x04
  assert.equal(view.getUint32(0, true), 0x04034b50);

  // End of Central Directory magic PK\x05\x06 at final 22 bytes
  const eocdOffset = archive.length - 22;
  assert.equal(view.getUint32(eocdOffset, true), 0x06054b50);
  assert.equal(view.getUint16(eocdOffset + 8, true), 2);
  assert.equal(view.getUint16(eocdOffset + 10, true), 2);

  // Central Directory magic PK\x01\x02 at reported offset
  const cdOffset = view.getUint32(eocdOffset + 16, true);
  assert.equal(view.getUint32(cdOffset, true), 0x02014b50);
});
