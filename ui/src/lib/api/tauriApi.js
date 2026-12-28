import {
  getLocalDefaultPreset,
  setLocalDefaultPreset,
  clearLocalDefaultPreset,
  listLocalCustomPresets,
  upsertLocalCustomPreset,
  deleteLocalCustomPreset,
} from './localPresets.js';
import { publicStatusFromInfo } from './network.js';

// Tauri API implementation
export const tauriApi = {
  createInstance: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    const id = await invoke('create_instance');
    return String(id);
  },
  deleteInstance: async (id, force = false, archiveDir = null) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('delete_instance', {
      instanceId: Number(id),
      force,
      archiveDir: force ? archiveDir || null : null,
    });
  },
  listInstances: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('list_instances');
  },
  loadTorrent: async file => {
    const { invoke } = await import('@tauri-apps/api/core');
    // For Tauri, we need file path not file object
    // This will be called from TorrentSelector with file path
    return invoke('load_torrent', { path: file });
  },
  loadInstanceTorrent: async (id, file) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('load_instance_torrent', { instanceId: Number(id), path: file });
  },
  startFaker: async (id, torrent, config) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('start_faker', {
      instanceId: Number(id),
      torrent: torrent,
      config: config,
    });
  },
  updateFaker: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('update_faker', { instanceId: Number(id) });
  },
  stopFaker: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('stop_faker', { instanceId: Number(id) });
  },
  pauseFaker: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('pause_faker', { instanceId: Number(id) });
  },
  resumeFaker: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('resume_faker', { instanceId: Number(id) });
  },
  recoverTrackerFaker: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('recover_tracker_faker', { instanceId: Number(id) });
  },
  updateStatsOnly: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('update_stats_only', { instanceId: Number(id) });
  },
  getStats: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_stats', { instanceId: Number(id) });
  },
  scrapeTracker: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('scrape_tracker', { instanceId: Number(id) });
  },
  getClientTypes: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_client_types');
  },
  getClientInfos: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_client_infos');
  },
  listClientDefinitions: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_client_definitions');
  },
  upsertClientDefinition: async definition => {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('upsert_client_definition', { definition });
  },
  deleteClientDefinition: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('delete_client_definition', { id });
  },
  checkClientUpdates: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('check_client_updates');
  },
  applyClientUpdates: async updates => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('apply_client_updates', { updates });
  },
  getNetworkStatus: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    // The address is looked up by the app itself, through its proxy like the trackers: the
    // window runs in another process, which ignores the proxy and per-app VPN rules
    const [local, info] = await Promise.all([
      invoke('get_network_status'),
      invoke('get_public_ip_info').catch(error => {
        console.warn('Public IP lookup failed:', error);
        return null;
      }),
    ]);
    return info ? { ...publicStatusFromInfo(info), ...local } : local;
  },
  // Proxy settings for tracker traffic (desktop mode)
  getProxySettings: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_proxy_settings');
  },
  setProxySettings: async settings => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('set_proxy_settings', { settings });
  },
  getPeerSharing: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_peer_sharing');
  },
  setPeerSharing: async sharing => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('set_peer_sharing', { sharing });
  },
  testProxy: async settings => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('test_proxy', { settings });
  },
  getConfig: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_config');
  },
  updateConfig: async config => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('update_config', { config });
  },
  // Watch folder support in Tauri
  getWatchStatus: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_watch_status');
  },
  getWatchConfig: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_watch_config');
  },
  setWatchConfig: async config => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('set_watch_config', {
      config: {
        max_depth: Number(config?.max_depth ?? 1),
        auto_start: Boolean(config?.auto_start),
        watch_dir: config?.watch_dir,
      },
    });
  },
  listWatchFiles: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('list_watch_files');
  },
  deleteWatchFile: async (filename, archiveDir = null) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('delete_watch_file', { path: filename, archiveDir: archiveDir || null });
  },
  reloadWatchFile: async filename => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('reload_watch_file', { path: filename });
  },
  reloadAllWatchFiles: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    const reloaded = await invoke('reload_all_watch_files');
    return { reloaded };
  },
  // Default config for watch folder instances
  getDefaultConfig: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_default_config');
  },
  setDefaultConfig: async config => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('set_default_config', { config });
  },
  clearDefaultConfig: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('clear_default_config');
  },
  getDefaultPreset: getLocalDefaultPreset,
  setDefaultPreset: setLocalDefaultPreset,
  clearDefaultPreset: clearLocalDefaultPreset,
  listCustomPresets: listLocalCustomPresets,
  upsertCustomPreset: upsertLocalCustomPreset,
  deleteCustomPreset: deleteLocalCustomPreset,
  updateInstanceConfig: async (id, config) => {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('update_instance_config', { instanceId: Number(id), config });
  },
  // Grid operations
  gridImport: async (files, config = {}) => {
    // For Tauri desktop, convert File objects to paths via dialog if needed
    // Files from Tauri's file dialog come with path property
    const paths = files.map(f => f.path || f.name).filter(p => p && !p.startsWith('blob:'));
    if (paths.length === 0) {
      return {
        imported: [],
        errors: ['No valid file paths available. Use folder import or file dialog.'],
      };
    }
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_import_files', { paths, config });
  },
  gridImportFolder: async (path, config = {}) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_import_folder', { path, config });
  },
  gridStart: async ids => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_start', { ids: ids.map(Number) });
  },
  gridStop: async ids => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_stop', { ids: ids.map(Number) });
  },
  gridPause: async ids => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_pause', { ids: ids.map(Number) });
  },
  gridResume: async ids => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_resume', { ids: ids.map(Number) });
  },
  gridDelete: async (ids, archiveDir = null, deleteFiles = false) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_delete', {
      ids: ids.map(Number),
      archiveDir: archiveDir || null,
      deleteFiles: !!deleteFiles,
    });
  },
  gridUpdateConfig: async (ids, config) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_update_config', { ids: ids.map(Number), config });
  },
  setInstanceTrackers: async (id, trackers, updateFiles = false) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('set_instance_trackers', { instanceId: Number(id), trackers, updateFiles });
  },
  gridReplaceTracker: async (ids, find, replace, updateFiles = false) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_replace_tracker', { ids: ids.map(Number), find, replace, updateFiles });
  },
  bulkUpdateConfigs: async entries => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('bulk_update_configs', {
      entries: entries.map(e => ({ id: Number(e.id), config: e.config })),
    });
  },
  gridTag: async (ids, addTags, removeTags) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('grid_tag', {
      ids: ids.map(Number),
      addTags: addTags || [],
      removeTags: removeTags || [],
    });
  },
  listSummaries: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('list_summaries');
  },
  setInstanceTags: async (id, tags) => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('set_instance_tags', { instanceId: Number(id), tags });
  },
  getInstanceTorrent: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_instance_torrent', { instanceId: Number(id) });
  },
  getInstanceSummary: async id => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('get_instance_summary', { instanceId: Number(id) });
  },
  browseFolders: async () => ({ path: '/', parent: null, entries: [] }),
  setLogLevel: async level => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('set_log_level', { level });
  },
  closeToTray: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('close_to_tray');
  },
  quitApp: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('quit_app');
  },
  cancelClosePrompt: async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke('cancel_close_prompt');
  },
};
