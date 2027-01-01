import assert from 'node:assert/strict';
import test from 'node:test';

import { mapServerInstance } from '../grid/serverInstanceMapper.js';
import {
  buildFakerConfig,
  bytesToGb,
  forgetProgress,
  matchesConfig,
  sameTorrent,
} from './fakerConfig.js';

test('decimal limits are sent as whole bytes and seconds', () => {
  for (let tenth = 1; tenth < 1000; tenth += 1) {
    const value = tenth / 10;
    const config = buildFakerConfig({
      stopAtUploadedEnabled: true,
      stopAtUploadedGB: value,
      stopAtDownloadedEnabled: true,
      stopAtDownloadedGB: String(value),
      stopAtSeedTimeEnabled: true,
      stopAtSeedTimeHours: value,
      progressiveDurationHours: value,
    });
    assert.ok(Number.isInteger(config.stop_at_uploaded), `${value} GB`);
    assert.ok(Number.isInteger(config.stop_at_downloaded), `${value} GB`);
    assert.ok(Number.isInteger(config.stop_at_seed_time), `${value} h`);
    assert.ok(Number.isInteger(config.progressive_duration), `${value} h`);
    // The field shows what was typed when the config comes back
    assert.equal(bytesToGb(config.stop_at_uploaded), value);
  }
});

test('a limit that is off is not sent', () => {
  const config = buildFakerConfig({ stopAtUploadedGB: 1.3, stopAtSeedTimeHours: 1.1 });
  assert.equal(config.stop_at_uploaded, null);
  assert.equal(config.stop_at_downloaded, null);
  assert.equal(config.stop_at_seed_time, null);
  assert.equal(bytesToGb(null), 0);
});

test('the archive choice is sent and read back', () => {
  const config = buildFakerConfig({ archiveOnDelete: true, archiveDir: ' /data/archive ' });
  assert.equal(config.archive_on_delete, true);
  assert.equal(config.archive_dir, '/data/archive');
  const instance = mapServerInstance({ id: '1', config, stats: {}, torrent: {} });
  assert.equal(instance.archiveOnDelete, true);
  assert.equal(instance.archiveDir, '/data/archive');

  const off = buildFakerConfig({});
  assert.equal(off.archive_on_delete, false);
  assert.equal(off.archive_dir, null);
});

test('the torrent file is deleted unless the choice says otherwise', () => {
  const read = config => mapServerInstance({ id: '1', config, stats: {}, torrent: {} });
  assert.equal(buildFakerConfig({}).delete_torrent_file, true);
  // A server that does not know this choice deletes it
  assert.equal(read({}).deleteTorrentFile, true);
  const kept = buildFakerConfig({ deleteTorrentFile: false });
  assert.equal(kept.delete_torrent_file, false);
  assert.equal(read(kept).deleteTorrentFile, false);
});

test('a limit that is off does not propose 0, which would be reached at once', () => {
  const instance = mapServerInstance({
    id: '1',
    config: buildFakerConfig({}),
    stats: {},
    torrent: {},
  });
  assert.equal(instance.stopAtSeedTimeEnabled, false);
  assert.equal(instance.stopAtSeedTimeHours, 24);
  assert.equal(instance.stopAtUploadedGB, 10);
  assert.equal(instance.stopAtDownloadedGB, 10);
});

test('matchesConfig: an edit of ours coming back is not a change', () => {
  const instance = {
    uploadRate: 120,
    downloadRate: 0,
    port: 6881,
    selectedClient: 'qbittorrent',
    selectedClientVersion: '5.3.2',
    completionPercent: 100,
    stopAtRatioEnabled: true,
    stopAtRatio: 2,
    isRunning: false,
  };
  const sent = buildFakerConfig(instance, {}, { isServerMode: true });
  // The server also returns what it computes or keeps on its side
  const back = { ...sent, initial_downloaded: 123, effective_stop_at_ratio: 2.1, extra: true };
  assert.equal(matchesConfig(instance, back), true);
  assert.equal(matchesConfig(instance, { ...back, upload_rate: 80 }), false);
  assert.equal(matchesConfig(instance, { ...back, stop_at_ratio: null }), false);
});

test('matchesConfig: the completion of a running instance is its own', () => {
  const instance = { uploadRate: 50, completionPercent: 40, isRunning: true };
  const back = { ...buildFakerConfig(instance, {}, { isServerMode: true }), completion_percent: 0 };
  assert.equal(matchesConfig(instance, back), true);
  assert.equal(matchesConfig({ ...instance, isRunning: false }, back), false);
});

test('the browser-only build gives back the totals kept by the page', () => {
  const MB = 1024 * 1024;
  const instance = {
    initialUploaded: 10,
    cumulativeUploaded: 300,
    cumulativeDownloaded: 40,
    completionPercent: 100,
    torrent: { total_size: 50 * MB },
  };

  // After a reload of the page the module has nothing: the totals come from the page
  const kept = buildFakerConfig(instance, {}, { keptTotals: true });
  assert.equal(kept.initial_uploaded, 300 * MB);
  assert.equal(kept.initial_downloaded, 40 * MB);

  // Nothing sent yet: the initial upload of the form
  const fresh = { ...instance, cumulativeUploaded: 0, cumulativeDownloaded: 0 };
  const first = buildFakerConfig(fresh, {}, { keptTotals: true });
  assert.equal(first.initial_uploaded, 10 * MB);
  // Complete at the start is not downloaded: the tracker is told 0, as by the other builds
  assert.equal(first.initial_downloaded, 0);

  // The other builds keep their totals themselves
  const other = buildFakerConfig(instance);
  assert.equal(other.initial_uploaded, 10 * MB);
  assert.equal(other.initial_downloaded, 0);
});

test('another torrent keeps nothing of the progress of the previous one', () => {
  const MB = 1024 * 1024;
  const instance = {
    initialUploaded: 10,
    cumulativeUploaded: 300,
    cumulativeUploadedBytes: 300 * MB,
    cumulativeDownloaded: 40,
    cumulativeSeedTime: 3600,
    cumulativeSeedingTime: 1800,
    completionPercent: 100,
    uploadRate: 77,
  };
  const config = buildFakerConfig(
    { ...instance, ...forgetProgress({ completionPercent: 25 }) },
    {},
    { keptTotals: true }
  );
  assert.equal(config.initial_uploaded, 0);
  assert.equal(config.initial_downloaded, 0);
  assert.equal(config.initial_elapsed_secs, 0);
  assert.equal(config.initial_seeding_secs, 0);
  assert.equal(config.completion_percent, 25);
  assert.equal(config.upload_rate, 77);

  // Chosen, not reached by a download: a torrent to seed stays one
  const next = (previous, defaults) => forgetProgress(defaults, previous).completionPercent;
  assert.equal(next({ completionPercent: 100 }, {}), 100);
  assert.equal(next({ completionPercent: 100, stats: { downloaded: 0 } }, {}), 100);
  assert.equal(next({ completionPercent: 60, stats: { downloaded: 5 } }, {}), 0);
  assert.equal(next({ completionPercent: 60, cumulativeDownloadedBytes: 5 }, {}), 0);
  const reached = { completionPercent: 60, cumulativeDownloaded: 5 };
  assert.equal(next(reached, { completionPercent: 25 }), 25);

  assert.equal(sameTorrent({ info_hash: [1, 2] }, { info_hash: new Uint8Array([1, 2]) }), true);
  assert.equal(sameTorrent({ info_hash: [1, 2] }, { info_hash: [1, 3] }), false);
  assert.equal(sameTorrent({}, {}), false);
});
