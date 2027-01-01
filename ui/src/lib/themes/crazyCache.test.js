import assert from 'node:assert/strict';
import test from 'node:test';
import { outdated } from './crazyCache.js';

const entry = (key, used, version = 'v2', theme = 'nature') => ({ key, used, version, theme });

test('only the latest used sizes of a theme are kept', () => {
  const kept = [entry('a', 1), entry('b', 3), entry('c', 2)];
  assert.deepEqual(outdated(kept, entry('d', 4)), ['c', 'a']);
});

test('the pictures of another version are forgotten, those of other themes are not', () => {
  const kept = [entry('a', 5, 'v1'), entry('b', 1, 'v1', 'sakura'), entry('c', 2)];
  assert.deepEqual(outdated(kept, entry('d', 6)), ['a']);
});

test('keeping the same size again forgets nothing else', () => {
  assert.deepEqual(outdated([entry('a', 1), entry('b', 2)], entry('a', 3)), []);
});
