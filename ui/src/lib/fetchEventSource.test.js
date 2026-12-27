import assert from 'node:assert/strict';
import test from 'node:test';
import { createEventParser, createFetchEventSource } from './fetchEventSource.js';
import { createEventStream } from './serverStream.js';

const until = async check => {
  for (let i = 0; i < 200 && !check(); i++) await new Promise(r => setTimeout(r, 5));
  assert.ok(check(), 'condition was not met in time');
};

test('parses events split across chunks and skips keep-alives', () => {
  const events = [];
  const parse = createEventParser((name, data) => events.push([name, data]));
  for (const chunk of [
    ':\n\n',
    'event: lo',
    'g\r\ndata: {"a"',
    ':1}\r',
    '\n\r\ndata: x\ndata: y\n\n',
  ]) {
    parse(chunk);
  }
  assert.deepEqual(events, [
    ['log', '{"a":1}'],
    ['message', 'x\ny'],
  ]);
});

test('authenticates by header, then reconnects after the stream drops', async () => {
  const calls = [];
  const status = [];
  const logs = [];
  const body = new TextEncoder().encode('event: log\ndata: {"message":"é"}\n\n');
  const fetcher = async (url, options) => {
    calls.push({ url, options });
    return new Response(
      new ReadableStream({
        start(controller) {
          // Split inside the two-byte character
          const cut = body.indexOf(0xc3) + 1;
          controller.enqueue(body.slice(0, cut));
          controller.enqueue(body.slice(cut));
          if (calls.length === 1) controller.close();
        },
      })
    );
  };
  const Source = createFetchEventSource(fetcher, {
    headers: { Authorization: 'Bearer t' },
    onStatus: connected => status.push(connected),
    retryMs: 1,
  });
  const off = createEventStream('http://nas/api/stream', Source).subscribeLogs(e => logs.push(e));

  await until(() => logs.length === 2);
  assert.equal(calls[0].url, 'http://nas/api/stream');
  assert.equal(calls[0].options.headers.Authorization, 'Bearer t');
  assert.deepEqual(logs, [{ message: 'é' }, { message: 'é' }]);
  assert.deepEqual(status, [true, false, true]);

  off();
  assert.equal(calls[1].options.signal.aborted, true);
  await new Promise(r => setTimeout(r, 20));
  assert.equal(calls.length, 2);
});

test('gives up on a silent connection', async () => {
  let calls = 0;
  const Source = createFetchEventSource(
    (url, { signal }) => {
      calls++;
      return new Promise((_, reject) =>
        signal.addEventListener('abort', () => reject(new Error('aborted')))
      );
    },
    { retryMs: 1, silenceMs: 10 }
  );
  const source = new Source('http://nas');
  await until(() => calls >= 2);
  source.close();
});

test('a refused token stops the retries when asked to', async () => {
  for (const stop of [true, false]) {
    let calls = 0;
    const rejected = [];
    const status = [];
    const Source = createFetchEventSource(
      async () => {
        calls += 1;
        return new Response('{}', { status: 401 });
      },
      {
        onStatus: connected => status.push(connected),
        onRejected: code => {
          rejected.push(code);
          return stop;
        },
        retryMs: 1,
      }
    );
    const source = new Source('http://nas/api/stream');
    source.onerror = () => {};
    await new Promise(r => setTimeout(r, 30));
    source.close();
    if (stop) {
      assert.equal(calls, 1);
      assert.deepEqual(rejected, [401]);
    } else {
      assert.ok(calls > 1, 'keeps retrying when not stopped');
    }
    assert.equal(status[0], false);
  }
});
