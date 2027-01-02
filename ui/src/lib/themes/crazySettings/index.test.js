import assert from 'node:assert/strict';
import test from 'node:test';
import {
  CRAZY_SCHEMAS,
  changedSettings,
  completeSettings,
  defaultsOf,
  formatSetting,
  randomSettings,
  rowsOf,
} from './index.js';
import { THEMES } from '../themeRegistry.js';

test('every Crazy theme can be adjusted', () => {
  const themes = Object.keys(THEMES).filter(id => id.startsWith('crazy-'));
  assert.deepEqual(Object.keys(CRAZY_SCHEMAS).sort(), themes.sort());
});

for (const [id, schema] of Object.entries(CRAZY_SCHEMAS)) {
  test(`${id}: settings, presets and actions are consistent`, () => {
    const keys = rowsOf(schema).map(([key]) => key);
    assert.equal(new Set(keys).size, keys.length, 'a key is used twice');
    assert.ok(keys.includes('panel'), 'the panel opacity can always be adjusted');

    for (const [key, label, value, min, max, step] of rowsOf(schema)) {
      assert.ok(label, `${key} needs a label`);
      assert.ok(min < max && step > 0, `${key} needs a range`);
      assert.ok(value >= min && value <= max, `the default of ${key} is out of its range`);
    }
    for (const [name, values] of schema.presets) {
      assert.deepEqual(
        completeSettings(schema, values),
        { ...defaultsOf(schema), ...values },
        `the preset ${name} has an unknown key or a value out of range`
      );
    }
    assert.ok(schema.actions.every(([method, label]) => method && label));
  });

  test(`${id}: random settings stay valid and readable`, () => {
    for (const random of [() => 0, () => 0.5, () => 0.999, Math.random]) {
      const values = randomSettings(schema, random);
      assert.deepEqual(completeSettings(schema, values), values);
      assert.equal(values.panel, defaultsOf(schema).panel);
    }
  });
}

test('stored settings are cleaned, and only the changes are stored', () => {
  const schema = CRAZY_SCHEMAS['crazy-galaxy'];
  const defaults = defaultsOf(schema);
  assert.deepEqual(completeSettings(schema, null), defaults);
  const values = completeSettings(schema, { hue: 999, arms: 'x', nope: 1, panel: 50 });
  assert.deepEqual(values, { ...defaults, hue: 360, panel: 50 });
  assert.deepEqual(changedSettings(schema, values), { hue: 360, panel: 50 });
  assert.deepEqual(changedSettings(schema, defaults), {});
});

test('settings are shown with their unit', () => {
  assert.equal(formatSetting(0.555, 'ratio'), '56 %');
  assert.equal(formatSetting(0.75, 'share', 1.5), '50 %');
  assert.equal(formatSetting(2.4000001, ' s'), '2.4 s');
  assert.equal(formatSetting(3, ''), '3');
});
