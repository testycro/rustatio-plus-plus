import assert from 'node:assert/strict';
import test from 'node:test';

import { createSessionSaver } from './sessionSaver.js';

test('the first change is saved', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  let saves = 0;
  const saver = createSessionSaver(() => (saves += 1), 500);

  saver.schedule();
  t.mock.timers.tick(499);
  assert.equal(saves, 0);
  t.mock.timers.tick(1);
  assert.equal(saves, 1);

  // Nothing more without another change
  t.mock.timers.tick(60_000);
  assert.equal(saves, 1);
});

test('changes in a burst are saved once, with the last state', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  let state = 0;
  const saved = [];
  const saver = createSessionSaver(() => saved.push(state), 500);

  for (state = 1; state < 3; state += 1) {
    saver.schedule();
    t.mock.timers.tick(300);
  }
  t.mock.timers.tick(500);
  assert.deepEqual(saved, [3]);
});

test('a pending save is dropped once stopped', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  let saves = 0;
  const saver = createSessionSaver(() => (saves += 1), 500);

  saver.schedule();
  saver.stop();
  t.mock.timers.tick(1000);
  assert.equal(saves, 0);
});
