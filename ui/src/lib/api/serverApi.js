import { getAuthToken } from './auth.js';
import { emitLog } from './events.js';
import { formatBytes } from './network.js';
import { request } from './remote.js';
import { runtime } from './runtime.js';

// Server API helper with logging and authentication
async function serverFetch(endpoint, options = {}, logMessage = null) {
  const url = `${runtime.serverBaseUrl}/api${endpoint}`;
  const token = getAuthToken();

  // Build headers with optional auth
  const headers = {
    'Content-Type': 'application/json',
    ...options.headers,
  };

  if (token) {
    headers['Authorization'] = `Bearer ${token}`;
  }

  try {
    const response = await request(url, {
      ...options,
      headers,
    });

    const data = await response.json();

    // Handle authentication errors
    if (response.status === 401 || response.status === 403) {
      const error = new Error(data.error || 'Authentication required');
      error.authRequired = true;
      error.statusCode = response.status;
      throw error;
    }

    if (!data.success) {
      emitLog('error', `API error: ${data.error || 'Unknown error'}`);
      throw new Error(data.error || 'Unknown error');
    }

    if (logMessage) {
      emitLog('info', logMessage);
    }

    return data.data;
  } catch (error) {
    if (error.message !== 'Unknown error') {
      emitLog('error', `Request failed: ${error.message}`);
    }
    throw error;
  }
}

// Server API implementation
export const serverApi = {
  createInstance: async () => {
    const result = await serverFetch('/instances', { method: 'POST' }, 'Created new instance');
    return result.id; // Return string ID (nanoid)
  },
  deleteInstance: async (id, force = false, archiveDir = null) => {
    const params = new URLSearchParams();
    if (force) params.set('force', 'true');
    if (force && archiveDir) params.set('archive_dir', archiveDir);
    const queryString = params.toString();
    const query = queryString ? `?${queryString}` : '';
    await serverFetch(
      `/instances/${id}${query}`,
      { method: 'DELETE' },
      `[Instance ${id}] Instance deleted`
    );
  },
  listInstances: async () => {
    return serverFetch('/instances', { method: 'GET' });
  },
  loadTorrent: async file => {
    const formData = new FormData();
    formData.append('file', file);

    emitLog('info', `Loading torrent: ${file.name}`);

    const token = getAuthToken();
    const headers = {};
    if (token) {
      headers['Authorization'] = `Bearer ${token}`;
    }

    const response = await request(`${runtime.serverBaseUrl}/api/torrent/load`, {
      method: 'POST',
      body: formData,
      headers,
    });

    const data = await response.json();

    // Handle authentication errors
    if (response.status === 401 || response.status === 403) {
      const error = new Error(data.error || 'Authentication required');
      error.authRequired = true;
      error.statusCode = response.status;
      throw error;
    }

    if (!data.success) {
      emitLog('error', `Failed to load torrent: ${data.error}`);
      throw new Error(data.error || 'Failed to load torrent');
    }

    emitLog(
      'info',
      `Torrent loaded: ${data.data.torrent.name} (${formatBytes(data.data.torrent.total_size)})`
    );
    return data.data.torrent;
  },
  // Load torrent for a specific instance (creates idle instance on server)
  // This allows the instance to persist across page refreshes
  loadInstanceTorrent: async (id, file) => {
    const formData = new FormData();
    formData.append('file', file);

    emitLog('info', `[Instance ${id}] Loading torrent: ${file.name}`);

    const token = getAuthToken();
    const headers = {};
    if (token) {
      headers['Authorization'] = `Bearer ${token}`;
    }

    const response = await request(`${runtime.serverBaseUrl}/api/instances/${id}/torrent`, {
      method: 'POST',
      body: formData,
      headers,
    });

    const data = await response.json();

    // Handle authentication errors
    if (response.status === 401 || response.status === 403) {
      const error = new Error(data.error || 'Authentication required');
      error.authRequired = true;
      error.statusCode = response.status;
      throw error;
    }

    if (!data.success) {
      emitLog('error', `[Instance ${id}] Failed to load torrent: ${data.error}`);
      throw new Error(data.error || 'Failed to load torrent');
    }

    emitLog(
      'info',
      `[Instance ${id}] Torrent loaded: ${data.data.torrent.name} (${formatBytes(data.data.torrent.total_size)})`
    );
    return data.data.torrent;
  },
  startFaker: async (id, torrent, config) => {
    emitLog('info', `[Instance ${id}] Starting faker for ${torrent.name}`);
    await serverFetch(`/faker/${id}/start`, {
      method: 'POST',
      body: JSON.stringify({ torrent, config }),
    });
    emitLog(
      'info',
      `[Instance ${id}] Faker started - emulating ${config.client_type} v${config.client_version}`
    );
  },
  updateFaker: async id => {
    emitLog('debug', `[Instance ${id}] Sending tracker announce...`);
    const result = await serverFetch(`/faker/${id}/update`, { method: 'POST' });
    emitLog(
      'info',
      `[Instance ${id}] Tracker announce complete - Seeders: ${result.seeders}, Leechers: ${result.leechers}`
    );
    return result;
  },
  stopFaker: async id => {
    emitLog('info', `[Instance ${id}] Stopping faker...`);
    const result = await serverFetch(`/faker/${id}/stop`, { method: 'POST' });
    emitLog('info', `[Instance ${id}] Faker stopped`);
    return result;
  },
  pauseFaker: async id => {
    await serverFetch(`/faker/${id}/pause`, { method: 'POST' }, `[Instance ${id}] Faker paused`);
  },
  resumeFaker: async id => {
    await serverFetch(`/faker/${id}/resume`, { method: 'POST' }, `[Instance ${id}] Faker resumed`);
  },
  recoverTrackerFaker: async id => {
    return serverFetch(`/faker/${id}/recover-tracker`, { method: 'POST' });
  },
  updateStatsOnly: async id => {
    return serverFetch(`/faker/${id}/stats-only`, { method: 'POST' });
  },
  getStats: async id => {
    return serverFetch(`/faker/${id}/stats`, { method: 'GET' });
  },
  scrapeTracker: async _id => {
    emitLog('warn', 'scrapeTracker not implemented in server mode');
    return null;
  },
  getClientTypes: async () => {
    return serverFetch('/clients', { method: 'GET' });
  },
  getClientInfos: async () => {
    return serverFetch('/clients/info', { method: 'GET' });
  },
  // Full client definitions (add / edit / delete emulated clients)
  listClientDefinitions: async () => {
    return serverFetch('/clients/definitions', { method: 'GET' });
  },
  upsertClientDefinition: async definition => {
    await serverFetch(`/clients/definitions/${encodeURIComponent(definition.id)}`, {
      method: 'PUT',
      body: JSON.stringify(definition),
    });
  },
  deleteClientDefinition: async id => {
    await serverFetch(`/clients/definitions/${encodeURIComponent(id)}`, { method: 'DELETE' });
  },
  checkClientUpdates: async () => {
    // Servers older than this feature answer with the web page: nothing to offer, no error
    const token = getAuthToken();
    const response = await request(`${runtime.serverBaseUrl}/api/clients/updates`, {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    });
    const data = await response.json().catch(() => null);
    if (response.status === 404 || !data || typeof data !== 'object') {
      return { updates: [], catalog_error: null };
    }
    if (!data.success) throw new Error(data.error || `HTTP ${response.status}`);
    return data.data;
  },
  applyClientUpdates: async updates => {
    const result = await serverFetch('/clients/updates', {
      method: 'POST',
      body: JSON.stringify({ updates }),
    });
    return result?.added ?? 0;
  },
  getNetworkStatus: async () => {
    return serverFetch('/network/status', { method: 'GET' });
  },
  // Proxy settings for tracker traffic (server mode only)
  getProxySettings: async () => {
    return serverFetch('/network/proxy', { method: 'GET' });
  },
  setProxySettings: async settings => {
    await serverFetch('/network/proxy', {
      method: 'PUT',
      body: JSON.stringify(settings),
    });
  },
  getPeerSharing: async () => serverFetch('/network/peer-sharing', { method: 'GET' }),
  setPeerSharing: async sharing => {
    await serverFetch('/network/peer-sharing', {
      method: 'PUT',
      body: JSON.stringify(sharing),
    });
  },
  testProxy: async settings => {
    return serverFetch('/network/proxy/test', {
      method: 'POST',
      body: JSON.stringify(settings),
    });
  },
  getConfig: () => {
    const stored = localStorage.getItem('rustatio-config');
    return stored ? JSON.parse(stored) : null;
  },
  updateConfig: config => {
    localStorage.setItem('rustatio-config', JSON.stringify(config));
  },
  // Watch folder endpoints (server mode only)
  getWatchStatus: async () => {
    return serverFetch('/watch/status', { method: 'GET' });
  },
  getWatchConfig: async () => {
    return serverFetch('/watch/config', { method: 'GET' });
  },
  setWatchConfig: async config => {
    await serverFetch('/watch/config', {
      method: 'PUT',
      body: JSON.stringify({
        max_depth: Number(config?.max_depth ?? 1),
        auto_start: Boolean(config?.auto_start),
      }),
    });
  },
  listWatchFiles: async () => {
    return serverFetch('/watch/files', { method: 'GET' });
  },
  deleteWatchFile: async (filename, archiveDir = null) => {
    const path = encodeURIComponent(filename);
    const archive = archiveDir ? `&archive_dir=${encodeURIComponent(archiveDir)}` : '';
    await serverFetch(`/watch/files?path=${path}${archive}`, { method: 'DELETE' });
  },
  reloadWatchFile: async filename => {
    const path = encodeURIComponent(filename);
    await serverFetch(`/watch/files/reload?path=${path}`, { method: 'POST' });
  },
  reloadAllWatchFiles: async () => {
    return serverFetch('/watch/reload', { method: 'POST' });
  },
  // Default config for new instances (watch folder, etc.)
  getDefaultConfig: async () => {
    return serverFetch('/config/default', { method: 'GET' });
  },
  setDefaultConfig: async config => {
    await serverFetch('/config/default', {
      method: 'PUT',
      body: JSON.stringify(config),
    });
  },
  clearDefaultConfig: async () => {
    await serverFetch('/config/default', { method: 'DELETE' });
  },
  getDefaultPreset: async () => {
    return serverFetch('/config/default-preset', { method: 'GET' });
  },
  setDefaultPreset: async preset => {
    await serverFetch('/config/default-preset', {
      method: 'PUT',
      body: JSON.stringify(preset),
    });
  },
  clearDefaultPreset: async () => {
    await serverFetch('/config/default-preset', { method: 'DELETE' });
  },
  listCustomPresets: async () => {
    return serverFetch('/presets/custom', { method: 'GET' });
  },
  upsertCustomPreset: async preset => {
    await serverFetch(`/presets/custom/${encodeURIComponent(preset.id)}`, {
      method: 'PUT',
      body: JSON.stringify(preset),
    });
  },
  deleteCustomPreset: async id => {
    await serverFetch(`/presets/custom/${encodeURIComponent(id)}`, { method: 'DELETE' });
  },
  // Update instance config (without starting the faker)
  // Used to persist form changes before the user clicks Start
  updateInstanceConfig: async (id, config) => {
    await serverFetch(`/instances/${id}/config`, {
      method: 'PATCH',
      body: JSON.stringify(config),
    });
  },
  // Grid operations (server mode only)
  gridImport: async (files, config = {}) => {
    const formData = new FormData();
    for (const file of files) {
      formData.append('files', file);
    }
    formData.append('config', JSON.stringify(config));

    const token = getAuthToken();
    const headers = {};
    if (token) {
      headers['Authorization'] = `Bearer ${token}`;
    }

    const response = await request(`${runtime.serverBaseUrl}/api/grid/import`, {
      method: 'POST',
      body: formData,
      headers,
    });

    const data = await response.json();
    if (!data.success) {
      throw new Error(data.error || 'Grid import failed');
    }
    return data.data;
  },
  gridImportFolder: async (path, config = {}) => {
    return serverFetch('/grid/import-folder', {
      method: 'POST',
      body: JSON.stringify({ path, config }),
    });
  },
  gridStart: async ids => {
    return serverFetch('/grid/start', {
      method: 'POST',
      body: JSON.stringify({ ids }),
    });
  },
  gridStop: async ids => {
    return serverFetch('/grid/stop', {
      method: 'POST',
      body: JSON.stringify({ ids }),
    });
  },
  gridPause: async ids => {
    return serverFetch('/grid/pause', {
      method: 'POST',
      body: JSON.stringify({ ids }),
    });
  },
  gridResume: async ids => {
    return serverFetch('/grid/resume', {
      method: 'POST',
      body: JSON.stringify({ ids }),
    });
  },
  gridDelete: async (ids, archiveDir = null, deleteFiles = false) => {
    return serverFetch('/grid/delete', {
      method: 'POST',
      body: JSON.stringify({ ids, archive_dir: archiveDir || null, delete_files: !!deleteFiles }),
    });
  },
  gridUpdateConfig: async (ids, config) => {
    return serverFetch('/grid/update-config', {
      method: 'POST',
      body: JSON.stringify({ ids, config }),
    });
  },
  setInstanceTrackers: async (id, trackers, updateFiles = false) => {
    return serverFetch(`/instances/${id}/trackers`, {
      method: 'PUT',
      body: JSON.stringify({ trackers, update_files: updateFiles }),
    });
  },
  gridReplaceTracker: async (ids, find, replace, updateFiles = false) => {
    return serverFetch('/grid/replace-tracker', {
      method: 'POST',
      body: JSON.stringify({ ids, find, replace, update_files: updateFiles }),
    });
  },
  bulkUpdateConfigs: async entries => {
    return serverFetch('/grid/bulk-update-configs', {
      method: 'POST',
      body: JSON.stringify(entries),
    });
  },
  gridTag: async (ids, addTags = [], removeTags = []) => {
    return serverFetch('/grid/tag', {
      method: 'POST',
      body: JSON.stringify({ ids, add_tags: addTags, remove_tags: removeTags }),
    });
  },
  listSummaries: async () => {
    return serverFetch('/instances/summary', { method: 'GET' });
  },
  setInstanceTags: async (id, tags) => {
    return serverFetch(`/instances/${id}/tags`, {
      method: 'PUT',
      body: JSON.stringify({ tags }),
    });
  },
  getInstanceTorrent: async id => {
    return serverFetch(`/instances/${id}/torrent`, { method: 'GET' });
  },
  getInstanceSummary: async id => {
    return serverFetch(`/instances/${id}/torrent-summary`, { method: 'GET' });
  },
  browseFolders: async (path = '/') => {
    return serverFetch(`/browse?path=${encodeURIComponent(path)}`, { method: 'GET' });
  },
  setLogLevel: async () => {
    // No-op for server mode — log filtering happens via SSE or frontend
  },
  closeToTray: async () => {},
  quitApp: async () => {},
  cancelClosePrompt: async () => {},
};
