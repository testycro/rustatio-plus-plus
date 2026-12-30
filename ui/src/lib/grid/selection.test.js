import assert from 'node:assert/strict';
import test from 'node:test';

import { keepExisting } from './selection.js';

test('an instance deleted elsewhere leaves the selection', () => {
  const selected = new Set(['a', 'b']);
  assert.deepEqual([...keepExisting(selected, [{ id: 'b' }, { id: 'c' }])], ['b']);
  assert.deepEqual([...keepExisting(selected, [])], []);
});

test('the selection stays the same object when nothing goes', () => {
  const selected = new Set(['a']);
  assert.equal(keepExisting(selected, [{ id: 'a' }, { id: 'b' }]), selected);
  const empty = new Set();
  assert.equal(keepExisting(empty, []), empty);
});
