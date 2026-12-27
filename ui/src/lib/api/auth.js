import { runtime } from './runtime.js';

// Authentication token management

const AUTH_TOKEN_KEY = 'rustatio-auth-token';

/**
 * Get the stored authentication token
 * @returns {string|null} The stored token or null if not set
 */
export function getAuthToken() {
  return sessionStorage.getItem(AUTH_TOKEN_KEY) || localStorage.getItem(AUTH_TOKEN_KEY);
}

/**
 * Set the authentication token
 * @param {string} token - The token to store
 * @param {boolean} [remember=true] - Keep it after the browser is closed (localStorage);
 *   otherwise it only lives for this tab session (sessionStorage).
 */
export function setAuthToken(token, remember = true) {
  clearAuthToken();
  if (token && token.trim()) {
    (remember ? localStorage : sessionStorage).setItem(AUTH_TOKEN_KEY, token.trim());
  }
}

/**
 * Clear the stored authentication token
 */
export function clearAuthToken() {
  localStorage.removeItem(AUTH_TOKEN_KEY);
  sessionStorage.removeItem(AUTH_TOKEN_KEY);
}

/**
 * Check if authentication is enabled on the server
 * @returns {Promise<{authEnabled: boolean}>}
 */
export async function checkAuthStatus() {
  if (!runtime.isServerMode) {
    return { authEnabled: false };
  }

  try {
    const response = await fetch(`${runtime.serverBaseUrl}/api/auth/status`);
    const data = await response.json();
    return { authEnabled: data.data?.auth_enabled || false };
  } catch (error) {
    console.warn('Failed to check auth status:', error);
    return { authEnabled: false };
  }
}

/**
 * Verify the current authentication token
 * @returns {Promise<{valid: boolean, error?: string}>}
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
    const response = await fetch(`${runtime.serverBaseUrl}/api/auth/verify`, {
      headers: {
        Authorization: `Bearer ${token}`,
      },
    });

    if (response.ok) {
      return { valid: true };
    }

    const data = await response.json();
    return { valid: false, error: data.error || 'Invalid token' };
  } catch (error) {
    return { valid: false, error: error.message };
  }
}
