/**
 * The settings of the Crazy themes: pure data, shown by CrazySettings.svelte and read live by the
 * effects. Each theme has its own file, with:
 * - groups: [title, rows], a row being [key, label, default, min, max, step, unit].
 *   The unit 'ratio' shows a number as a percentage of 1, and 'share' as a percentage of the max.
 * - presets: [name, values that differ from the defaults]
 * - actions: [method of the running effects, label]
 */
import earth from './earth.js';
import electric from './electric.js';
import fire from './fire.js';
import galaxy from './galaxy.js';
import ice from './ice.js';
import nature from './nature.js';
import plus from './plus.js';
import sakura from './sakura.js';
import water from './water.js';
import wind from './wind.js';

export const CRAZY_SCHEMAS = {
  'crazy-plus': plus,
  'crazy-galaxy': galaxy,
  'crazy-earth': earth,
  'crazy-water': water,
  'crazy-fire': fire,
  'crazy-wind': wind,
  'crazy-ice': ice,
  'crazy-electric': electric,
  'crazy-nature': nature,
  'crazy-sakura': sakura,
};

export const rowsOf = schema => schema.groups.flatMap(([, rows]) => rows);

export function defaultsOf(schema) {
  return Object.fromEntries(rowsOf(schema).map(([key, , value]) => [key, value]));
}

/** Complete and valid settings: unknown keys are dropped, numbers are kept within their limits. */
export function completeSettings(schema, values) {
  return Object.fromEntries(
    rowsOf(schema).map(([key, , value, min, max]) => {
      const given = values?.[key];
      return [key, Number.isFinite(given) ? Math.min(max, Math.max(min, given)) : value];
    })
  );
}

/** Only what differs from the defaults: a later change of a default reaches everyone else. */
export function changedSettings(schema, values) {
  return Object.fromEntries(
    rowsOf(schema)
      .filter(([key, , value]) => values[key] !== value)
      .map(([key]) => [key, values[key]])
  );
}

/** Random settings. Hues go anywhere, the rest stays around the default to remain usable. */
export function randomSettings(schema, random = Math.random) {
  const values = Object.fromEntries(
    rowsOf(schema).map(([key, , value, min, max, step, unit]) => {
      const spread = (max - min) * (unit === '°' ? 1 : 0.35);
      const from = Math.max(min, value - spread),
        to = Math.min(max, value + spread);
      const picked = Math.round((from + random() * (to - from)) / step) * step;
      return [key, +picked.toFixed(3)];
    })
  );
  // The text must stay readable
  return completeSettings(schema, { ...values, panel: defaultsOf(schema).panel });
}

export function formatSetting(value, unit, max = 1) {
  if (unit === 'share') return `${Math.round((value / max) * 100)} %`;
  if (unit === 'ratio') return `${Math.round(value * 100)} %`;
  return `${+value.toFixed(2)}${unit}`;
}
