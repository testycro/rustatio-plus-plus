import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fetchLatestRelease, LATEST_RELEASE_API } from './latestRelease.js';

const answer = (status, body) => async url => {
  assert.equal(url, LATEST_RELEASE_API);
  return { ok: status === 200, status, json: async () => body };
};

test('fetchLatestRelease reads the tag and the release page', async () => {
  const release = await fetchLatestRelease(
    answer(200, {
      tag_name: 'v1.5.0',
      html_url: 'https://github.com/testycro/rustatio-plus-plus/releases/tag/v1.5.0',
    })
  );
  assert.deepEqual(release, {
    version: '1.5.0',
    url: 'https://github.com/testycro/rustatio-plus-plus/releases/tag/v1.5.0',
  });
});

test('fetchLatestRelease only links to the releases of the project', async () => {
  const release = await fetchLatestRelease(
    answer(200, { tag_name: 'v1.5.0', html_url: 'https://example.com/fake' })
  );
  assert.equal(release.url, 'https://github.com/testycro/rustatio-plus-plus/releases/tag/v1.5.0');
});

test('fetchLatestRelease fails on errors and odd tags', async () => {
  await assert.rejects(fetchLatestRelease(answer(403, {})), /HTTP 403/);
  await assert.rejects(fetchLatestRelease(answer(200, { tag_name: 'nightly' })), /tag/);
});
