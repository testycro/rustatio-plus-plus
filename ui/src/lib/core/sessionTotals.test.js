import assert from 'node:assert/strict';
import test from 'node:test';

import { growingTotals, keptBytes, savedSeedingTime } from './sessionTotals.js';
import { serializeSessionInstances } from './utils.js';
import { buildFakerConfig } from './fakerConfig.js';

test('the totals are kept to the byte across a reload of the page', () => {
  const uploaded = 300 * 1024 * 1024 + 123_456; // not a whole number of megabytes
  const instance = { cumulativeUploaded: 300, cumulativeUploadedBytes: uploaded };
  const [saved] = serializeSessionInstances([instance]);
  // Before the fix, 123 456 bytes were lost at each reload
  assert.equal(saved.cumulative_uploaded, uploaded);
  const config = buildFakerConfig(instance, {}, { keptTotals: true });
  assert.equal(config.initial_uploaded, uploaded);
  // Kept by an older version: megabytes only
  assert.equal(keptBytes(undefined, 3), 3 * 1024 * 1024);
});

test('the totals follow the stats while the torrent runs, and never go down', () => {
  const instance = { cumulativeUploadedBytes: 1000, cumulativeDownloadedBytes: 50 };
  assert.deepEqual(growingTotals(instance, { uploaded: 1500, downloaded: 50 }), {
    cumulativeUploadedBytes: 1500,
  });
  // A module reloaded with the page starts from 0: the kept totals stay
  assert.deepEqual(growingTotals(instance, { uploaded: 0, downloaded: 0 }), {});
});

test('a save without seeding time: the whole time of a complete torrent, 0 otherwise', () => {
  const old = { cumulative_seed_time: 7200, completion_percent: 100 };
  assert.equal(savedSeedingTime(old), 7200);
  assert.equal(savedSeedingTime({ ...old, completion_percent: 60 }), 0);
  // A saved 0 stays 0
  assert.equal(savedSeedingTime({ ...old, cumulative_seeding_time: 0 }), 0);
  assert.equal(savedSeedingTime({ ...old, cumulative_seeding_time: 30 }), 30);
});
