import { migratePresetSettings } from '../presets/customPreset.js';
import { isTauri } from './runtime.js';

// Presets kept in the browser (desktop and WASM builds)

const DEFAULT_PRESET_KEY = 'rustatio-default-preset';
const CUSTOM_PRESETS_KEY = 'rustatio-custom-presets';

function readJsonStorage(key, fallback) {
  try {
    const stored = localStorage.getItem(key);
    return stored ? JSON.parse(stored) : fallback;
  } catch {
    return fallback;
  }
}

function writeJsonStorage(key, value) {
  localStorage.setItem(key, JSON.stringify(value));
}

// In desktop (Tauri) mode the default preset lives in localStorage, but the watch
// folder reads the backend default config. Keep both in sync, otherwise torrents
// added via the watch folder ignore the preset (e.g. initial completion percent).
let defaultPresetSyncedToBackend = false;

async function syncDefaultConfigToBackend(preset) {
  if (!isTauri) return;

  try {
    const { invoke } = await import('@tauri-apps/api/core');
    if (preset?.settings) {
      // Sent as chosen: the backend resolves the client, its version and its port each time it
      // uses them (the default client may change in the meantime)
      await invoke('set_default_config', { config: migratePresetSettings(preset.settings) });
    } else {
      await invoke('clear_default_config');
    }
  } catch (error) {
    console.warn('Failed to sync default preset to backend config:', error);
  }
}

export async function getLocalDefaultPreset() {
  const stored = readJsonStorage(DEFAULT_PRESET_KEY, null);

  // One-time sync per session so a preset saved before this fix reaches the backend.
  if (isTauri && stored?.settings && !defaultPresetSyncedToBackend) {
    defaultPresetSyncedToBackend = true;
    await syncDefaultConfigToBackend(stored);
  }

  return stored;
}

export async function setLocalDefaultPreset(preset) {
  writeJsonStorage(DEFAULT_PRESET_KEY, preset);
  defaultPresetSyncedToBackend = true;
  await syncDefaultConfigToBackend(preset);
}

export async function clearLocalDefaultPreset() {
  localStorage.removeItem(DEFAULT_PRESET_KEY);
  await syncDefaultConfigToBackend(null);
}

export async function listLocalCustomPresets() {
  return readJsonStorage(CUSTOM_PRESETS_KEY, []);
}

export async function upsertLocalCustomPreset(preset) {
  const presets = readJsonStorage(CUSTOM_PRESETS_KEY, []);
  // An edited preset keeps its place in the list
  const next = presets.some(item => item.id === preset.id)
    ? presets.map(item => (item.id === preset.id ? preset : item))
    : [...presets, preset];
  writeJsonStorage(CUSTOM_PRESETS_KEY, next);
}

export async function deleteLocalCustomPreset(id) {
  const presets = readJsonStorage(CUSTOM_PRESETS_KEY, []);
  writeJsonStorage(
    CUSTOM_PRESETS_KEY,
    presets.filter(item => item.id !== id)
  );
}
