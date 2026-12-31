import assert from 'node:assert/strict';
import test from 'node:test';

import { buildFakerConfig } from '../core/fakerConfig.js';
import {
  applyPresetToBulkState,
  buildBulkUpdateEntries,
  createBulkEditState,
  mergeBulkSectionsIntoInstance,
} from './gridBulkEdit.js';

function makeInstance(overrides = {}) {
  return {
    id: overrides.id || 'a',
    selectedClient: 'qbittorrent',
    selectedClientVersion: '5.2.0',
    port: 6881,
    vpnPortSync: false,
    uploadRate: 50,
    downloadRate: 100,
    completionPercent: 100,
    initialUploaded: 0,
    updateIntervalSeconds: 5,
    scrapeInterval: 60,
    randomizeRates: true,
    randomRangePercent: 20,
    progressiveRatesEnabled: false,
    targetUploadRate: 100,
    targetDownloadRate: 200,
    progressiveDurationHours: 1,
    stopAtRatioEnabled: false,
    stopAtRatio: 2,
    randomizeRatio: false,
    randomRatioRangePercent: 10,
    stopAtUploadedEnabled: false,
    stopAtUploadedGB: 10,
    stopAtDownloadedEnabled: false,
    stopAtDownloadedGB: 10,
    stopAtSeedTimeEnabled: false,
    stopAtSeedTimeHours: 24,
    idleWhenNoLeechers: false,
    idleWhenNoSeeders: false,
    postStopAction: 'idle',
    ...overrides,
  };
}

test('createBulkEditState marks mixed sections correctly', () => {
  const state = createBulkEditState([
    makeInstance({ id: 'a', uploadRate: 50 }),
    makeInstance({ id: 'b', uploadRate: 75 }),
  ]);

  assert.equal(state.selectedCount, 2);
  assert.equal(state.sections.rates.mixed, true);
  assert.equal(state.sections.client.mixed, false);
});

test('applyPresetToBulkState enables matching sections', () => {
  const state = createBulkEditState([makeInstance()]);
  const next = applyPresetToBulkState(state, {
    id: 'balanced',
    settings: {
      uploadRate: 80,
      selectedClient: 'transmission',
      stopAtRatioEnabled: true,
      stopAtRatio: 2.5,
    },
  });

  assert.equal(next.selectedPresetId, 'balanced');
  assert.equal(next.sections.rates.apply, true);
  assert.equal(next.sections.client.apply, true);
  assert.equal(next.sections.stopConditions.apply, true);
  assert.equal(next.sections.rates.value.uploadRate, 80);
  assert.equal(next.sections.client.value.selectedClient, 'transmission');
  assert.equal(next.sections.stopConditions.value.stopAtRatio, 2.5);
});

test('applyPresetToBulkState overwrites only preset fields', () => {
  const state = createBulkEditState([
    makeInstance({
      uploadRate: 50,
      downloadRate: 100,
      idleWhenNoLeechers: false,
      idleWhenNoSeeders: true,
      postStopAction: 'stop_seeding',
    }),
  ]);
  const next = applyPresetToBulkState(state, {
    id: 'stealth-like',
    settings: {
      uploadRate: 25,
      idleWhenNoLeechers: true,
    },
  });

  assert.equal(next.sections.rates.apply, true);
  assert.equal(next.sections.stopConditions.apply, true);
  assert.equal(next.sections.rates.value.uploadRate, 25);
  assert.equal(next.sections.rates.value.downloadRate, 100);
  assert.equal(next.sections.stopConditions.value.idleWhenNoLeechers, true);
  assert.equal(next.sections.stopConditions.value.idleWhenNoSeeders, true);
  assert.equal(next.sections.stopConditions.value.postStopAction, 'stop_seeding');
});

test('applyPresetToBulkState supports legacy stopWhenNo aliases', () => {
  const state = createBulkEditState([makeInstance()]);
  const next = applyPresetToBulkState(state, {
    id: 'legacy-preset',
    settings: {
      stopWhenNoLeechers: true,
      stopWhenNoSeeders: true,
    },
  });

  assert.equal(next.sections.stopConditions.apply, true);
  assert.equal(next.sections.stopConditions.value.idleWhenNoLeechers, true);
  assert.equal(next.sections.stopConditions.value.idleWhenNoSeeders, true);
});

test('applyPresetToBulkState does not mutate the original state', () => {
  const state = createBulkEditState([makeInstance({ uploadRate: 50, downloadRate: 100 })]);
  const next = applyPresetToBulkState(state, {
    id: 'fast',
    settings: {
      uploadRate: 80,
    },
  });

  assert.equal(state.sections.rates.apply, false);
  assert.equal(state.sections.rates.value.uploadRate, 50);
  assert.equal(next.sections.rates.apply, true);
  assert.equal(next.sections.rates.value.uploadRate, 80);
});

test('mergeBulkSectionsIntoInstance only applies enabled sections', () => {
  const instance = makeInstance({ uploadRate: 50, downloadRate: 100 });
  const merged = mergeBulkSectionsIntoInstance(instance, {
    client: { apply: false, value: { selectedClient: 'transmission' } },
    rates: { apply: true, value: { uploadRate: 80, downloadRate: 120 } },
    initial: { apply: false, value: {} },
    timing: { apply: false, value: {} },
    randomization: { apply: false, value: {} },
    progressive: { apply: false, value: {} },
    stopConditions: { apply: false, value: {} },
  });

  assert.equal(merged.selectedClient, 'qbittorrent');
  assert.equal(merged.uploadRate, 80);
  assert.equal(merged.downloadRate, 120);
});

test('buildBulkUpdateEntries builds one payload per instance', () => {
  const entries = buildBulkUpdateEntries(
    [makeInstance({ id: 'a' }), makeInstance({ id: 'b' })],
    {
      client: { apply: false, value: {} },
      rates: { apply: true, value: { uploadRate: 70, downloadRate: 90 } },
      initial: { apply: false, value: {} },
      timing: { apply: false, value: {} },
      randomization: { apply: false, value: {} },
      progressive: { apply: false, value: {} },
      stopConditions: { apply: false, value: {} },
    },
    instance => ({ upload_rate: instance.uploadRate, download_rate: instance.downloadRate })
  );

  assert.deepEqual(entries, [
    { id: 'a', config: { upload_rate: 70, download_rate: 90 } },
    { id: 'b', config: { upload_rate: 70, download_rate: 90 } },
  ]);
});

test('the progress is only sent when its section is applied', () => {
  const { sections } = createBulkEditState([makeInstance()]);
  const config = initial =>
    buildBulkUpdateEntries(
      [makeInstance()],
      { ...sections, initial: { ...sections.initial, apply: initial } },
      instance => ({ completion_percent: instance.completionPercent })
    )[0].config;
  assert.deepEqual(config(false), {});
  assert.deepEqual(config(true), { completion_percent: 100 });
});

test('tracker error action is part of the stop conditions section', () => {
  const state = createBulkEditState([makeInstance({ trackerErrorAction: 'stop' })]);
  assert.equal(state.sections.stopConditions.value.trackerErrorAction, 'stop');

  const legacy = createBulkEditState([makeInstance()]);
  assert.equal(legacy.sections.stopConditions.value.trackerErrorAction, 'retry');

  const next = applyPresetToBulkState(legacy, {
    id: 'stopping',
    settings: { trackerErrorAction: 'stop' },
  });
  assert.equal(next.sections.stopConditions.apply, true);
  assert.equal(next.sections.stopConditions.value.trackerErrorAction, 'stop');

  const merged = mergeBulkSectionsIntoInstance(makeInstance(), next.sections);
  assert.equal(merged.trackerErrorAction, 'stop');
});

test('applyPresetToBulkState takes the port of the preset, else the port of its client', () => {
  const preset = {
    id: 'p',
    settings: { selectedClient: 'transmission', selectedClientVersion: '4.0.0', port: 7000 },
  };
  const state = createBulkEditState([]);

  const withPresetPort = applyPresetToBulkState(state, preset, {
    clientDefaultPorts: { transmission: 51413 },
  });
  assert.equal(withPresetPort.sections.client.value.port, 7000);

  const withoutPresetPort = applyPresetToBulkState(
    state,
    { id: 'p', settings: { selectedClient: 'transmission', selectedClientVersion: '4.0.0' } },
    { clientDefaultPorts: { transmission: 51413 } }
  );
  assert.equal(withoutPresetPort.sections.client.value.port, 51413);
});

test('buildBulkUpdateEntries sends the client only when its section is applied', () => {
  const { sections } = createBulkEditState([makeInstance()]);
  const config = client =>
    buildBulkUpdateEntries(
      [makeInstance()],
      { ...sections, client: { ...sections.client, apply: client } },
      () => ({ client_type: 'qbittorrent', client_version: '5.3.2', upload_rate: 1 })
    )[0].config;
  assert.deepEqual(config(true), {
    client_type: 'qbittorrent',
    client_version: '5.3.2',
  });
  assert.deepEqual(config(false), {});
});

test('the settings of the other sections are not sent', () => {
  const { sections } = createBulkEditState([makeInstance()]);
  const send = applied =>
    Object.keys(
      buildBulkUpdateEntries([makeInstance()], { ...sections, ...applied }, buildFakerConfig)[0]
        .config
    ).sort();
  // The target goes with the rate: sent alone, the rate would move it
  assert.deepEqual(send({ rates: { ...sections.rates, apply: true } }), [
    'download_rate',
    'target_download_rate',
    'target_upload_rate',
    'upload_rate',
  ]);
  assert.deepEqual(send({ rates: { ...sections.rates, apply: true, keys: ['uploadRate'] } }), [
    'target_upload_rate',
    'upload_rate',
  ]);

  // Every setting of the dialog has its place in the config
  const all = Object.fromEntries(
    Object.entries(sections).map(([name, section]) => [name, { ...section, apply: true }])
  );
  const config = buildFakerConfig(makeInstance());
  for (const key of ['num_want', 'initial_downloaded', 'initial_elapsed_secs']) delete config[key];
  delete config.initial_seeding_secs;
  assert.deepEqual(send(all), Object.keys(config).sort());
});

test('a preset leaves the settings it does not hold as they are on each instance', () => {
  const first = makeInstance({
    id: 'a',
    initialUploaded: 500,
    downloadRate: 10,
    postStopAction: 'delete_instance',
  });
  const second = makeInstance({
    id: 'b',
    initialUploaded: 0,
    downloadRate: 20,
    postStopAction: 'idle',
    effectiveStopAtRatio: 1.9,
  });
  const { sections } = applyPresetToBulkState(createBulkEditState([first, second]), {
    id: 'balanced',
    settings: { uploadRate: 500, completionPercent: 80, stopAtUploadedEnabled: true },
  });

  const merged = mergeBulkSectionsIntoInstance(second, sections);
  assert.equal(merged.uploadRate, 500);
  assert.equal(merged.completionPercent, 80);
  assert.equal(merged.stopAtUploadedEnabled, true);
  assert.equal(merged.downloadRate, 20);
  assert.equal(merged.initialUploaded, 0);
  assert.equal(merged.postStopAction, 'idle');
  assert.equal(merged.effectiveStopAtRatio, 1.9);
});

test('a section ticked by hand stays applied as a whole after a preset', () => {
  const state = createBulkEditState([makeInstance({ downloadRate: 10 })]);
  state.sections.rates.apply = true;
  const { sections } = applyPresetToBulkState(state, { id: 'p', settings: { uploadRate: 5 } });
  const merged = mergeBulkSectionsIntoInstance(makeInstance({ downloadRate: 20 }), sections);
  assert.equal(merged.uploadRate, 5);
  assert.equal(merged.downloadRate, 10);
});
