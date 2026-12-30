import { test } from 'node:test';
import assert from 'node:assert/strict';
import { countClientChanges, effectiveVersion, isSameClient } from './clientChange.js';

const definitions = [
  { id: 'qbittorrent', default_version: '5.3.2', versions: ['5.3.2', '5.1.4'] },
  { id: 'transmission', default_version: '4.1.0', versions: ['4.1.0'] },
];
const qb = version => ({ client: 'qbittorrent', version });

test('a client without version uses its default one', () => {
  assert.equal(effectiveVersion('qbittorrent', null, definitions), '5.3.2');
  assert.equal(effectiveVersion('qbittorrent', '5.1.4', definitions), '5.1.4');
  assert.equal(effectiveVersion('unknown', null, definitions), '');
  assert.ok(isSameClient(qb(null), qb('5.3.2'), definitions));
  assert.ok(isSameClient(qb(''), qb(undefined), definitions));
  assert.ok(!isSameClient(qb(null), qb('5.1.4'), definitions));
});

test('only the torrents a tracker knows are counted', () => {
  const to = { client: 'transmission', version: null };
  const change = (state, target = to) => ({ state, from: qb('5.3.2'), to: target });
  const counts = countClientChanges(
    [
      change('Running'),
      change('idle'),
      change('Starting'),
      change('Paused'),
      change('Stopped'),
      change(undefined),
      change('running', qb(null)),
    ],
    definitions
  );
  assert.deepEqual(counts, { running: 3, paused: 1 });
});
