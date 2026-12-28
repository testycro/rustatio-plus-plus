import test from 'node:test';
import assert from 'node:assert/strict';
import { recordActionErrors } from './actionErrors.js';

test('an action records the error of each instance it failed for', () => {
  const errors = recordActionErrors(new Map(), [1, 2], {
    succeeded: [1],
    failed: [{ id: 2, error: 'Tracker refused' }],
  });
  assert.deepEqual([...errors], [['2', 'Tracker refused']]);
});

test('a request that fails fails for every instance', () => {
  const errors = recordActionErrors(new Map(), ['3', '4'], null, new Error('Network down'));
  assert.deepEqual(
    [...errors],
    [
      ['3', 'Network down'],
      ['4', 'Network down'],
    ]
  );
});

test('an action that works clears the error, the others keep theirs', () => {
  const before = new Map([
    ['1', 'old'],
    ['5', 'other'],
  ]);
  const errors = recordActionErrors(before, [1], { failed: [] });
  assert.deepEqual([...errors], [['5', 'other']]);
  assert.equal(before.size, 2, 'the given map is not changed');
});
