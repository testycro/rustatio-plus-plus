import { checkConfig } from '../core/configLimits.js';
import { persistClientDefinitions } from './init.js';
import {
  getLocalDefaultPreset,
  setLocalDefaultPreset,
  clearLocalDefaultPreset,
  listLocalCustomPresets,
  upsertLocalCustomPreset,
  deleteLocalCustomPreset,
} from './localPresets.js';
import { fetchNetworkStatusWithFallbacks } from './network.js';
import { runtime } from './runtime.js';

// WASM API implementation
export const wasmApi = {
  createInstance: () => String(runtime.wasm.create_instance()),
  deleteInstance: (id, force = false) => runtime.wasm.delete_instance(Number(id), force),
  listInstances: async () => {
    // WASM doesn't persist state
    return [];
  },
  loadTorrent: async file => {
    const bytes = new Uint8Array(await file.arrayBuffer());
    return runtime.wasm.load_torrent(bytes);
  },
  loadInstanceTorrent: async (id, file) => {
    const bytes = new Uint8Array(await file.arrayBuffer());
    return runtime.wasm.load_instance_torrent(Number(id), bytes);
  },
  // An instance kept by the page, unknown to the module after a reload
  restoreInstance: async (id, torrent, config) => {
    return runtime.wasm.restore_instance(Number(id), torrent, config);
  },
  startFaker: async (id, torrent, config) => {
    return runtime.wasm.start_faker(Number(id), torrent, config);
  },
  updateFaker: async id => {
    return runtime.wasm.update_faker(Number(id));
  },
  stopFaker: async id => {
    return runtime.wasm.stop_faker(Number(id));
  },
  pauseFaker: async id => {
    return runtime.wasm.pause_faker(Number(id));
  },
  resumeFaker: async id => {
    return runtime.wasm.resume_faker(Number(id));
  },
  recoverTrackerFaker: async id => {
    return runtime.wasm.recover_tracker_faker(Number(id));
  },
  updateStatsOnly: async id => {
    return runtime.wasm.update_stats_only(Number(id));
  },
  getStats: async id => {
    return runtime.wasm.get_stats(Number(id));
  },
  scrapeTracker: async id => {
    return runtime.wasm.scrape_tracker(Number(id));
  },
  getClientTypes: async () => {
    return runtime.wasm.get_client_types();
  },
  getClientInfos: async () => {
    return runtime.wasm.get_client_infos();
  },
  // Client management: the registry lives in the WASM module, saved in localStorage
  listClientDefinitions: async () => {
    return runtime.wasm.get_client_definitions();
  },
  upsertClientDefinition: async definition => {
    runtime.wasm.upsert_client_definition(definition);
    persistClientDefinitions();
  },
  deleteClientDefinition: async id => {
    runtime.wasm.delete_client_definition(id);
    persistClientDefinitions();
  },
  // The web version always ships the clients of its build: nothing to download.
  checkClientUpdates: async () => ({ updates: [], catalog_error: null }),
  applyClientUpdates: async () => 0,
  getNetworkStatus: async () => {
    // Use fallback function for WASM
    // Note: Some services may have CORS issues on GitHub Pages
    try {
      return await fetchNetworkStatusWithFallbacks();
    } catch (error) {
      // CORS may block this on GitHub Pages - return null to indicate unavailable
      console.warn('Network status unavailable:', error.message);
      return null;
    }
  },
  // Proxy settings are not available in WASM/browser mode
  getProxySettings: async () => null,
  setProxySettings: async () => {},
  // A browser cannot accept connections from peers
  getPeerSharing: async () => null,
  setPeerSharing: async () => {},
  testProxy: async () => null,
  getConfig: () => {
    const stored = localStorage.getItem('rustatio-config');
    return stored ? JSON.parse(stored) : null;
  },
  updateConfig: config => {
    localStorage.setItem('rustatio-config', JSON.stringify(config));
  },
  // Watch folder not available in WASM
  getWatchStatus: async () => null,
  getWatchConfig: async () => null,
  setWatchConfig: async () => {},
  listWatchFiles: async () => [],
  deleteWatchFile: async () => {},
  reloadWatchFile: async () => {},
  reloadAllWatchFiles: async () => ({ reloaded: 0 }),
  // Default config (use localStorage for WASM since there's no server)
  getDefaultConfig: async () => {
    try {
      const stored = localStorage.getItem('rustatio-default-preset');
      if (!stored) return null;
      const preset = JSON.parse(stored);
      return preset?.settings || null;
    } catch {
      return null;
    }
  },
  setDefaultConfig: async () => {
    // No-op for WASM - localStorage is managed by defaultPreset.js
  },
  clearDefaultConfig: async () => {
    // No-op for WASM - localStorage is managed by defaultPreset.js
  },
  getDefaultPreset: getLocalDefaultPreset,
  setDefaultPreset: setLocalDefaultPreset,
  clearDefaultPreset: clearLocalDefaultPreset,
  listCustomPresets: listLocalCustomPresets,
  upsertCustomPreset: upsertLocalCustomPreset,
  deleteCustomPreset: deleteLocalCustomPreset,
  updateInstanceConfig: async (id, config) => {
    await runtime.wasm.update_instance_config(Number(id), config);
  },
  // Grid operations
  gridImport: async (files, config = {}) => {
    const fileBytes = [];
    for (const file of files) {
      const bytes = new Uint8Array(await file.arrayBuffer());
      fileBytes.push(Array.from(bytes));
    }
    return runtime.wasm.grid_import(fileBytes, config);
  },
  gridImportFolder: async () => ({
    imported: [],
    errors: ['Folder import not available in WASM mode'],
  }),
  gridStart: async ids => runtime.wasm.grid_start(ids.map(Number)),
  gridStop: async ids => runtime.wasm.grid_stop(ids.map(Number)),
  gridPause: async ids => runtime.wasm.grid_pause(ids.map(Number)),
  gridResume: async ids => runtime.wasm.grid_resume(ids.map(Number)),
  gridDelete: async ids => runtime.wasm.grid_delete(ids.map(Number)),
  gridUpdateConfig: async (ids, config) => runtime.wasm.grid_update_config(ids.map(Number), config),
  setInstanceTrackers: async (id, trackers) => {
    try {
      await runtime.wasm.set_instance_trackers(Number(id), trackers);
    } catch (e) {
      // Restored but not started yet: the torrent is only in the store
      if (!String(e).includes('not found')) throw e;
    }
  },
  gridReplaceTracker: async (ids, find, replace) =>
    runtime.wasm.grid_replace_tracker(ids.map(Number), find, replace),
  bulkUpdateConfigs: async entries => {
    const succeeded = [];
    const failed = [];
    for (const { id, config } of entries) {
      try {
        checkConfig(config);
        await runtime.wasm.update_instance_config(Number(id), config);
        succeeded.push(id);
      } catch (e) {
        failed.push({ id, error: e?.toString() });
      }
    }
    return { succeeded, failed };
  },
  gridTag: async (ids, addTags, removeTags) =>
    runtime.wasm.grid_tag(ids.map(Number), addTags || [], removeTags || []),
  listSummaries: async () => runtime.wasm.list_summaries(),
  setInstanceTags: async (id, tags) => runtime.wasm.set_instance_tags(Number(id), tags),
  getInstanceTorrent: async id => runtime.wasm.get_instance_torrent(Number(id)),
  getInstanceSummary: async id => runtime.wasm.get_instance_summary(Number(id)),
  browseFolders: async () => ({ path: '/', parent: null, entries: [] }),
  setLogLevel: async () => {
    // No-op for WASM — no IPC overhead concern
  },
  closeToTray: async () => {},
  quitApp: async () => {},
  cancelClosePrompt: async () => {},
};
