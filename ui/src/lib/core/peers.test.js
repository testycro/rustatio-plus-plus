import { test } from 'node:test';
import assert from 'node:assert/strict';
import { peerCount, peerCountText } from './peers.js';

test('an unknown count is not 0', () => {
  const stats = { seeders: 0, leechers: 4, seeders_known: false, leechers_known: true };
  assert.equal(peerCount(stats, 'seeders'), null);
  assert.equal(peerCount(stats, 'leechers'), 4);
  assert.equal(peerCountText(peerCount(stats, 'seeders')), '?');
  assert.equal(peerCountText(peerCount(stats, 'leechers')), '4');
});

test('stats without the flags are read as before', () => {
  assert.equal(peerCount({ seeders: 0, leechers: 2 }, 'seeders'), 0);
  assert.equal(peerCount(null, 'seeders'), null);
  assert.equal(peerCountText(0), '0');
});
