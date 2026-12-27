import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startUpdateSchedule, UPDATE_CHECK_INTERVAL_MS } from './updateSchedule.js';

function fakeClock() {
  const clock = { time: 0, tick: null, cleared: false };
  clock.options = {
    now: () => clock.time,
    setTimer: fn => {
      clock.tick = fn;
      return 1;
    },
    clearTimer: () => {
      clock.cleared = true;
    },
  };
  clock.advance = ms => {
    clock.time += ms;
    clock.tick();
  };
  return clock;
}

test('the check runs at launch, then every 12 hours', () => {
  const clock = fakeClock();
  let runs = 0;
  startUpdateSchedule(() => runs++, clock.options);
  assert.equal(runs, 1);

  clock.advance(UPDATE_CHECK_INTERVAL_MS - 1);
  assert.equal(runs, 1);
  clock.advance(1);
  assert.equal(runs, 2);
  clock.advance(60 * 1000);
  assert.equal(runs, 2);
  clock.advance(UPDATE_CHECK_INTERVAL_MS);
  assert.equal(runs, 3);
});

test('a long sleep gives a single check on wake', () => {
  const clock = fakeClock();
  let runs = 0;
  startUpdateSchedule(() => runs++, clock.options);
  clock.advance(3 * UPDATE_CHECK_INTERVAL_MS);
  assert.equal(runs, 2);
});

test('a failed check does not stop the schedule', async () => {
  const clock = fakeClock();
  const original = console.error;
  console.error = () => {};
  try {
    let runs = 0;
    startUpdateSchedule(() => {
      runs++;
      if (runs === 1) throw new Error('offline');
      return Promise.reject(new Error('offline'));
    }, clock.options);
    clock.advance(UPDATE_CHECK_INTERVAL_MS);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(runs, 2);
  } finally {
    console.error = original;
  }
});

test('stopping clears the timer', () => {
  const clock = fakeClock();
  const stop = startUpdateSchedule(() => {}, clock.options);
  stop();
  assert.equal(clock.cleared, true);
});
