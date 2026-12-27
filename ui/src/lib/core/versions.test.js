import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isNewerVersion, parseVersion } from './versions.js';

test('parseVersion reads releases and tags', () => {
  assert.deepEqual(parseVersion('v1.4.2'), { numbers: [1, 4, 2], pre: '' });
  assert.deepEqual(parseVersion('2.0.0-beta.1'), { numbers: [2, 0, 0], pre: 'beta.1' });
  assert.equal(parseVersion('latest'), null);
  assert.equal(parseVersion(''), null);
  assert.equal(parseVersion(null), null);
});

test('isNewerVersion compares numbers, not text', () => {
  assert.equal(isNewerVersion('1.10.0', '1.9.3'), true);
  assert.equal(isNewerVersion('v1.4.1', '1.4.0'), true);
  assert.equal(isNewerVersion('1.4.0', '1.4.0'), false);
  assert.equal(isNewerVersion('1.3.9', '1.4.0'), false);
  assert.equal(isNewerVersion('1.4', '1.4.0'), false);
});

test('isNewerVersion puts a release after its pre-releases', () => {
  assert.equal(isNewerVersion('1.4.0', '1.4.0-rc.1'), true);
  assert.equal(isNewerVersion('1.4.0-rc.2', '1.4.0-rc.1'), true);
  assert.equal(isNewerVersion('1.4.0-rc.10', '1.4.0-rc.9'), true);
  assert.equal(isNewerVersion('1.4.0-rc.1', '1.4.0'), false);
});

test('isNewerVersion offers nothing when a version cannot be read', () => {
  assert.equal(isNewerVersion('nightly', '1.0.0'), false);
  assert.equal(isNewerVersion('2.0.0', null), false);
});
