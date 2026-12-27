import { saveServer } from '../core/servers.js';
import { request } from './remote.js';
import { runtime } from './runtime.js';

// Authentication token management

const AUTH_TOKEN_KEY = 'rustatio-auth-token';

// Token of the remote server the desktop app controls, given for this session only
let remoteSessionToken = null;

/**
 * Get the stored authentication token
 * @returns {string|null} The stored token or null if not set
 */
export function getAuthToken() {
  if (runtime.remoteServer) return remoteSessionToken ?? (runtime.remoteServer.token || null);
  return sessionStorage.getItem(AUTH_TOKEN_KEY) || localStorage.getItem(AUTH_TOKEN_KEY);
}

/**
 * Set the authentication token
 * @param {string} token - The token to store
 * @param {boolean} [remember=true] - Keep it after the browser is closed (localStorage);
 *   otherwise it only lives for this tab session (sessionStorage). For a remote server of the
 *   desktop app: saved with the server, or kept in memory until the app closes.
 */
export function setAuthToken(token, remember = true) {
  clearAuthToken();
  const value = token && token.trim() ? token.trim() : null;
  if (runtime.remoteServer) {
    if (remember) {
      runtime.remoteServer = saveServer({ ...runtime.remoteServer, token: value });
    } else {
      remoteSessionToken = value;
    }
    return;
  }
  if (value) {
    (remember ? localStorage : sessionStorage).setItem(AUTH_TOKEN_KEY, value);
  }
}

/**
 * Clear the stored authentication token
 */
export function clearAuthToken() {
  if (runtime.remoteServer) {
    remoteSessionToken = null;
    if (runtime.remoteServer.token) {
      runtime.remoteServer = saveServer({ ...runtime.remoteServer, token: null });
    }
    return;
  }
  localStorage.removeItem(AUTH_TOKEN_KEY);
  sessionStorage.removeItem(AUTH_TOKEN_KEY);
}

/**
 * Check if authentication is enabled on the server
 * @returns {Promise<{authEnabled: boolean}>} Rejects when the remote server of the desktop
 *   app does not answer: the app must never carry on without it.
 */
export async function checkAuthStatus() {
  if (!runtime.isServerMode) {
    return { authEnabled: false };
  }

  try {
    const response = await request(`${runtime.serverBaseUrl}/api/auth/status`);
    const data = await response.json();
    if (runtime.remoteServer && typeof data?.data?.auth_enabled !== 'boolean') {
      throw new Error(`Unexpected answer from the server (HTTP ${response.status})`);
    }
    return { authEnabled: data.data?.auth_enabled || false };
  } catch (error) {
    if (runtime.remoteServer) throw error;
    console.warn('Failed to check auth status:', error);
    return { authEnabled: false };
  }
}

/**
 * Version of the server behind the UI, or null when it is unknown (older servers do not say it).
 * @returns {Promise<string|null>}
 */
export async function getCurrentServerVersion() {
  if (!runtime.isServerMode) return null;
  const response = await request(`${runtime.serverBaseUrl}/api/auth/status`);
  const data = await response.json();
  return typeof data?.data?.version === 'string' ? data.data.version : null;
}

/**
 * Verify the current authentication token
 * @returns {Promise<{valid: boolean, rejected?: boolean, error?: string}>} `rejected` is true
 *   only when the server refused the token, not when it could not be checked
 */
export async function verifyAuthToken() {
  if (!runtime.isServerMode) {
    return { valid: true };
  }

  const token = getAuthToken();
  if (!token) {
    return { valid: false, error: 'No token set' };
  }

  try {
    const response = await request(`${runtime.serverBaseUrl}/api/auth/verify`, {
      headers: {
        Authorization: `Bearer ${token}`,
      },
    });

    if (response.ok) {
      return { valid: true };
    }

    const rejected = response.status === 401 || response.status === 403;
    const data = await response.json().catch(() => null);
    const fallback = rejected
      ? 'Invalid token'
      : `The server answered with HTTP ${response.status}`;
    return { valid: false, rejected, error: data?.error || fallback };
  } catch (error) {
    return { valid: false, error: error.message };
  }
}
