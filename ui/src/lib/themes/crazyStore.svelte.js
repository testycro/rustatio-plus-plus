/**
 * Settings of the Crazy themes chosen by the user, kept in this browser. The effects read the plain
 * objects at every frame; `version` tells the settings panel that something changed.
 */
import {
  CRAZY_SCHEMAS,
  changedSettings,
  completeSettings,
  randomSettings,
} from './crazySettings/index.js';

const KEY = 'rustatio-crazy-settings';

let version = $state(0);
let running = [];
const live = {};

function readStored() {
  try {
    return JSON.parse(localStorage.getItem(KEY)) ?? {};
  } catch {
    return {};
  }
}

/** The live settings of a theme: always the same object, so the effects can keep it. */
export function crazySettings(themeId) {
  live[themeId] ??= completeSettings(CRAZY_SCHEMAS[themeId], readStored()[themeId]);
  return live[themeId];
}

/** Same, read by a component that must follow the changes. */
export function watchCrazySettings(themeId) {
  return version >= 0 ? { ...crazySettings(themeId) } : null;
}

export function changeCrazySettings(themeId, values) {
  const schema = CRAZY_SCHEMAS[themeId];
  Object.assign(crazySettings(themeId), values);
  version += 1;
  try {
    const stored = readStored();
    stored[themeId] = changedSettings(schema, live[themeId]);
    if (!Object.keys(stored[themeId]).length) delete stored[themeId];
    localStorage.setItem(KEY, JSON.stringify(stored));
  } catch {
    // localStorage unavailable: the settings last until the page is closed
  }
}

export function presetCrazySettings(themeId, values = {}) {
  changeCrazySettings(themeId, completeSettings(CRAZY_SCHEMAS[themeId], values));
}

export function shuffleCrazySettings(themeId) {
  changeCrazySettings(themeId, randomSettings(CRAZY_SCHEMAS[themeId]));
}

/** The effects started by themeStore, whose methods are the actions of the panel. */
export function setRunningEffects(effects) {
  running = effects;
}

export function runCrazyAction(name) {
  running.forEach(effect => effect[name]?.());
}
