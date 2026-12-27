// Updates of the server behind the UI (the page's own server, or the remote server of the
// desktop app): status, mode and installation.
import { getAuthToken } from './auth.js';
import { request } from './remote.js';
import { runtime } from './runtime.js';

async function call(path, options = {}) {
  const headers = { 'Content-Type': 'application/json', ...options.headers };
  const token = getAuthToken();
  if (token) headers.Authorization = `Bearer ${token}`;
  const response = await request(`${runtime.serverBaseUrl}/api${path}`, { ...options, headers });
  let data = null;
  try {
    data = await response.json();
  } catch {
    // Servers older than this feature answer with the web page
  }
  return { status: response.status, data };
}

/**
 * Update status of the server, or null for servers that do not manage their updates.
 * @returns {Promise<object|null>}
 */
export async function getServerUpdate() {
  if (!runtime.isServerMode) return null;
  const { status, data } = await call('/server/update');
  if (status === 404 || !data || typeof data !== 'object') return null;
  if (!data.success) throw new Error(data.error || `HTTP ${status}`);
  return data.data;
}

/** Saves the update mode of the server. Returns the new status. */
export async function setServerUpdateMode(mode) {
  const { status, data } = await call('/server/update/settings', {
    method: 'PUT',
    body: JSON.stringify({ mode }),
  });
  if (!data?.success) throw new Error(data?.error || `HTTP ${status}`);
  return data.data;
}

/** Asks the server to install `version` and restart. */
export async function installServerUpdate(version) {
  const { status, data } = await call('/server/update', {
    method: 'POST',
    body: JSON.stringify({ version }),
  });
  if (!data?.success) throw new Error(data?.error || `HTTP ${status}`);
  return data.data;
}
