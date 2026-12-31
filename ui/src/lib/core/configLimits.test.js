import assert from 'node:assert/strict';
import test from 'node:test';

import { checkConfig, clampNumber } from './configLimits.js';

test('clampNumber keeps a value within its limits', () => {
  assert.equal(clampNumber('-5', 0, 10, 3), 0);
  assert.equal(clampNumber(80, 1024, 65535, 6881), 1024);
  assert.equal(clampNumber(0.5, 0, 10, 3), 0.5);
  assert.equal(clampNumber(0, 0, 10, 3), 0);
  assert.equal(clampNumber('', 0, 10, 3), 3);
  assert.equal(clampNumber(null, 0, 10, 3), 3);
});

test('checkConfig refuses impossible settings and ignores the ones not given', () => {
  checkConfig({ port: 6881, upload_rate: 0, completion_percent: 100 });
  checkConfig({ randomize_rates: true });
  assert.throws(() => checkConfig({ port: 80 }), /port must be between 1024 and 65535, got: 80/);
  assert.throws(() => checkConfig({ upload_rate: -1 }), /upload_rate/);
  assert.throws(() => checkConfig({ completion_percent: 101 }), /completion_percent/);
});
