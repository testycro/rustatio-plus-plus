import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  desktopModes,
  effectiveMode,
  needsModeChoice,
  normalizeMode,
  releaseNotesUrl,
} from './updateModes.js';

test('normalizeMode keeps the four modes only', () => {
  assert.equal(normalizeMode('auto'), 'auto');
  assert.equal(normalizeMode('off'), 'off');
  assert.equal(normalizeMode('always'), null);
  assert.equal(normalizeMode(null), null);
});

test('the portable edition can only notify or stay off', () => {
  assert.deepEqual(desktopModes(true), ['notify', 'off']);
  assert.deepEqual(desktopModes(false), ['auto', 'ask', 'notify', 'off']);
});

test('effectiveMode falls back to ask, or notify where nothing can be installed', () => {
  assert.equal(effectiveMode(null, desktopModes(false)), 'ask');
  assert.equal(effectiveMode(null, desktopModes(true)), 'notify');
  assert.equal(effectiveMode('auto', desktopModes(true)), 'notify');
  assert.equal(effectiveMode('off', desktopModes(true)), 'off');
  assert.equal(effectiveMode('auto', desktopModes(false)), 'auto');
});

test('the choice is asked only once, and only where installing is possible', () => {
  assert.equal(needsModeChoice(null, desktopModes(false)), true);
  assert.equal(needsModeChoice('notify', desktopModes(false)), false);
  assert.equal(needsModeChoice(null, desktopModes(true)), false);
});

test('releaseNotesUrl links to the tag of the release', () => {
  assert.equal(
    releaseNotesUrl('1.4.0'),
    'https://github.com/testycro/rustatio-plus-plus/releases/tag/v1.4.0'
  );
  assert.equal(
    releaseNotesUrl('v1.4.0'),
    'https://github.com/testycro/rustatio-plus-plus/releases/tag/v1.4.0'
  );
});
