import assert from 'node:assert/strict';
import test from 'node:test';

import { createConfigSync } from './configSync.js';

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));

function setup(send) {
  const sent = [];
  const events = [];
  const sync = createConfigSync({
    send: async (id, settings) => {
      sent.push([id, settings]);
      await send?.(id, settings);
    },
    onSaved: id => events.push(`saved ${id}`),
    onError: (id, error) => events.push(`${id}: ${error.message}`),
    delayMs: 5,
  });
  return { sync, sent, events };
}

test('sends together the settings typed in a row, by instance', async () => {
  const { sync, sent } = setup();
  sync.edited(1, { port: 700 });
  sync.edited(1, { port: 7000 });
  sync.edited(1, { upload_rate: 5 });
  sync.edited(2, { port: 8000 });
  await wait(30);
  assert.deepEqual(sent, [
    ['1', { port: 7000, upload_rate: 5 }],
    ['2', { port: 8000 }],
  ]);
  assert.deepEqual(sync.withUnsaved(1, { port: 1 }), { port: 1 });
});

test('a setting typed while the server is away wins over its old value and is sent again', async () => {
  let away = true;
  const { sync, sent, events } = setup(async () => {
    if (away) throw new Error('away');
  });
  sync.edited(1, { port: 7000 });
  await wait(20);
  assert.deepEqual(sync.withUnsaved(1, { port: 6881, upload_rate: 9 }), {
    port: 7000,
    upload_rate: 9,
  });

  away = false;
  sync.retry(() => true);
  await wait(5);
  assert.deepEqual(sent.at(-1), ['1', { port: 7000 }]);
  assert.deepEqual(events, ['1: away', 'saved 1']);
  assert.deepEqual(sync.withUnsaved(1, { port: 6881 }), { port: 6881 });
});

test('nothing is sent to an instance that is gone or was started elsewhere', async () => {
  const { sync, sent } = setup(async () => {
    throw new Error('away');
  });
  sync.edited(1, { port: 7000 });
  await wait(20);
  sync.retry(() => false);
  await wait(5);
  assert.equal(sent.length, 1);
  assert.deepEqual(sync.withUnsaved(1, { port: 6881 }), { port: 6881 });
});

test('what is typed while the previous settings are sent is kept', async () => {
  const { sync, sent } = setup(() => wait(20));
  sync.edited(1, { port: 7000, upload_rate: 5 });
  await wait(12);
  sync.edited(1, { port: 7001 });
  await wait(17);
  assert.equal(sync.withUnsaved(1, { port: 7000 }).port, 7001);
  await wait(30);
  assert.equal(sent.at(-1)[1].port, 7001);
  assert.deepEqual(sync.withUnsaved(1, {}), {});
});
