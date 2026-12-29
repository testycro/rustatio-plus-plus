import assert from 'node:assert/strict';
import test from 'node:test';

import { installFailure, packageTypeOf, packageUrl, updateWayOf } from './appUpdateWay.js';

test('the bundle of the app decides how it updates itself', () => {
  assert.equal(updateWayOf({ platform: 'linux', bundle: 'deb' }), 'package');
  assert.equal(updateWayOf({ platform: 'linux', bundle: 'rpm' }), 'package');
  // Before, a broken path check sent AppImages to the .deb download
  assert.equal(updateWayOf({ platform: 'linux', bundle: 'appimage' }), 'updater');
  assert.equal(updateWayOf({ platform: 'linux', bundle: null }), 'manual');
  assert.equal(updateWayOf({ platform: 'linux', bundle: 'pacman' }), 'manual');
  // Unchanged elsewhere
  assert.equal(updateWayOf({ platform: 'windows', bundle: 'nsis' }), 'updater');
  assert.equal(updateWayOf({ platform: 'macos', bundle: 'app' }), 'updater');
  assert.equal(updateWayOf({ portable: true, platform: 'windows', bundle: null }), 'portable');
});

test('the package offered is the one installed, else the one of the distribution', () => {
  assert.equal(packageTypeOf('rpm', 'deb'), 'rpm');
  assert.equal(packageTypeOf(null, 'rpm'), 'rpm');
  assert.equal(packageTypeOf(null, 'unknown'), 'deb');
  assert.equal(
    packageUrl('deb', '2.29.0', 'x86_64'),
    'https://github.com/testycro/rustatio-plus-plus/releases/download/v2.29.0/Rustatio_2.29.0_amd64.deb'
  );
  assert.equal(
    packageUrl('rpm', '2.29.0', 'x86_64'),
    'https://github.com/testycro/rustatio-plus-plus/releases/download/v2.29.0/Rustatio-2.29.0-1.x86_64.rpm'
  );
});

test('each failed install is told apart', () => {
  for (const code of ['cancelled', 'no_admin_prompt', 'not_authorized']) {
    assert.deepEqual(installFailure({ code }), { code, detail: '' });
  }
  assert.deepEqual(installFailure({ code: 'package_manager', detail: 'exit code 2: x' }), {
    code: 'package_manager',
    detail: 'exit code 2: x',
  });
  assert.deepEqual(installFailure('network down'), { code: 'other', detail: 'network down' });
  assert.deepEqual(installFailure({ code: 'not_downloaded' }), {
    code: 'other',
    detail: 'not_downloaded',
  });
});
