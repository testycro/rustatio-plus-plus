import test from 'node:test';
import assert from 'node:assert/strict';
import { wrapTarget } from './dialogFocus.js';

test('Tab from the last element goes back to the first', () => {
  assert.equal(wrapTarget(3, 2, false), 0);
});

test('Shift+Tab from the first element goes to the last', () => {
  assert.equal(wrapTarget(3, 0, true), 2);
});

test('Tab between the ends moves on as usual', () => {
  assert.equal(wrapTarget(3, 1, false), null);
  assert.equal(wrapTarget(3, 1, true), null);
});

test('focus outside the elements comes back to an end', () => {
  assert.equal(wrapTarget(3, -1, false), 0);
  assert.equal(wrapTarget(3, -1, true), 2);
});

test('a dialog with nothing to focus keeps the focus on itself', () => {
  assert.equal(wrapTarget(0, -1, false), null);
});
