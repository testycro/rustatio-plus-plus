import assert from 'node:assert/strict';
import { test } from 'node:test';
import { extraTrackerState, parseTrackerLines, trackerUrls } from './trackers.js';

test('trackerUrls lists the announce URL first, each URL once', () => {
  const torrent = { announce: 'http://a', announce_list: [['http://b'], ['http://a']] };
  assert.deepEqual(trackerUrls(torrent), ['http://a', 'http://b']);
  assert.deepEqual(trackerUrls(null), []);
});

test('extraTrackerState tells where each other tracker stands', () => {
  const torrent = { announce: 'http://a', announce_list: [['http://b', 'http://c', 'http://d']] };
  const extras = [
    { url: 'http://b', peers: 0, error: null, next_announce_at_ms: 90_000 },
    { url: 'http://c', peers: null, error: 'timeout', next_announce_at_ms: 0 },
  ];
  const state = url => extraTrackerState(torrent, url, extras, 1000);
  assert.equal(state('http://a'), null);
  assert.deepEqual(state('http://b'), { state: 'ok', peers: 0, nextMinutes: 2 });
  assert.deepEqual(state('http://c'), { state: 'error', error: 'timeout', nextMinutes: 0 });
  assert.deepEqual(state('http://d'), { state: 'unused' });
  assert.equal(extraTrackerState(torrent, 'http://b', undefined), null);
  const waiting = [{ url: 'http://b', peers: null, error: null, next_announce_at_ms: 0 }];
  assert.equal(extraTrackerState(torrent, 'http://b', waiting).state, 'waiting');
});

test('parseTrackerLines ignores blank lines and spaces', () => {
  assert.deepEqual(parseTrackerLines(' http://a \r\n\nudp://b\n'), ['http://a', 'udp://b']);
});
