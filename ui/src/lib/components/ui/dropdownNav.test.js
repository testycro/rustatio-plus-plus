import test from 'node:test';
import assert from 'node:assert/strict';
import { firstEnabled, lastEnabled, nextEnabled, typeaheadMatch } from './dropdownNav.js';

const options = [
  { label: 'Idle', disabled: false },
  { label: 'Pause', disabled: true },
  { label: 'Stop seeding', disabled: false },
  { label: 'Delete instance', disabled: false },
  { label: 'Delete files', disabled: false },
];

test('arrows skip the disabled options and stay at the ends', () => {
  assert.equal(nextEnabled(options, 0, 1), 2);
  assert.equal(nextEnabled(options, 2, -1), 0);
  assert.equal(nextEnabled(options, 0, -1), 0);
  assert.equal(nextEnabled(options, 4, 1), 4);
  assert.equal(nextEnabled(options, 0, 10), 4, 'page down stops at the last');
});

test('home and end take the first and last enabled options', () => {
  const ends = [{ label: 'a', disabled: true }, ...options, { label: 'z', disabled: true }];
  assert.equal(firstEnabled(ends), 1);
  assert.equal(lastEnabled(ends), 5);
  assert.equal(firstEnabled([{ label: 'x', disabled: true }]), -1);
});

test('typing goes to the next option starting with the letters', () => {
  assert.equal(typeaheadMatch(options, 0, 'd'), 3);
  assert.equal(typeaheadMatch(options, 3, 'd'), 4, 'the same letter again: the next one');
  assert.equal(typeaheadMatch(options, 4, 'd'), 3, 'and around');
  assert.equal(typeaheadMatch(options, 3, 'delete f'), 4);
  assert.equal(typeaheadMatch(options, 0, 'p'), -1, 'disabled options are not reached');
  assert.equal(typeaheadMatch(options, 0, 'S'), 2);
});
