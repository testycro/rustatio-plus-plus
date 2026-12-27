// Requests of the desktop app to a remote Rustatio++ server, and the checks done before
// saving one.
import { t } from '../i18n/index.js';
import { runtime } from './runtime.js';

// Requests to a remote server go through Rust (tauri-plugin-http): the webview would block
// plain HTTP servers as mixed content.
export async function remoteFetch(url, options = {}) {
  const { fetch } = await import('@tauri-apps/plugin-http');
  try {
    return await fetch(url, { connectTimeout: 10000, ...options });
  } catch (error) {
    // The plugin rejects with plain strings
    throw error instanceof Error ? error : new Error(String(error));
  }
}

/**
 * fetch() for the server behind the UI: the page's own server, or the remote server the
 * desktop app controls. connectTimeout does not cover a server that accepts the connection
 * and then stays silent, so reads get a timeout too; writes are left alone, as uploads and
 * imports can take minutes.
 */
export function request(url, options = {}) {
  if (!runtime.remoteServer) return fetch(url, options);
  const isRead = (options.method ?? 'GET') === 'GET';
  const signal = options.signal ?? (isRead ? AbortSignal.timeout(30000) : undefined);
  return remoteFetch(url, { ...options, signal });
}

// Base URL of the server that finally answered the status request
function redirectedBase(finalUrl) {
  const path = '/api/auth/status';
  if (!finalUrl) return null;
  const { origin, pathname } = new URL(finalUrl);
  return pathname.endsWith(path) ? origin + pathname.slice(0, -path.length) : null;
}

// The token may only follow a redirect within the same origin or to HTTPS on the same host;
// anywhere else is not the server the user entered.
function isTrustedRedirect(from, to) {
  const source = new URL(from);
  const target = new URL(to);
  if (source.origin === target.origin) return true;
  return source.hostname === target.hostname && target.protocol === 'https:';
}

/**
 * Ask the server at `url` for its version. No token is needed or sent.
 * @returns {Promise<{online: boolean, version: string|null}>} `version` is null for servers
 *   too old to report it
 */
export async function getServerVersion(url, fetcher = remoteFetch) {
  try {
    const response = await fetcher(`${url}/api/auth/status`, {
      signal: AbortSignal.timeout(10000),
    });
    const { data } = await response.json();
    if (typeof data?.auth_enabled !== 'boolean') return { online: false, version: null };
    return { online: true, version: typeof data.version === 'string' ? data.version : null };
  } catch {
    return { online: false, version: null };
  }
}

/**
 * Check that a Rustatio++ server answers at `url` and accepts `token`. Redirects are resolved
 * here, because following them on every request would drop the token and turn POST into GET.
 * @returns {Promise<{url: string}|{field: 'url'|'token', message: string}>} The address to
 *   save, or the problem
 */
export async function testServer(url, token, fetcher = remoteFetch) {
  const signal = AbortSignal.timeout(15000);
  let status;
  let target;
  try {
    const response = await fetcher(`${url}/api/auth/status`, { signal });
    status = await response.json().catch(() => null);
    target = redirectedBase(response.url) ?? url;
  } catch (error) {
    console.warn('Server connection test failed:', error);
    return {
      field: 'url',
      message: t('Could not reach {url}. Check the address and that the server is running.', {
        url,
      }),
    };
  }
  if (typeof status?.data?.auth_enabled !== 'boolean') {
    return { field: 'url', message: t('No Rustatio++ server found at {url}.', { url }) };
  }
  if (!isTrustedRedirect(url, target)) {
    return {
      field: 'url',
      message: t('This address redirects to {target}. If you trust it, enter that address.', {
        target,
      }),
    };
  }
  url = target;
  if (!status.data.auth_enabled) return { url };
  if (!token) return { field: 'token', message: t('This server requires an access token.') };

  try {
    const response = await fetcher(`${url}/api/auth/verify`, {
      headers: { Authorization: `Bearer ${token}` },
      signal,
    });
    if (response.ok) return { url };
    if (response.status === 401 || response.status === 403) {
      return { field: 'token', message: t('The server rejected this access token.') };
    }
    if (response.status === 429) {
      return { field: 'token', message: t('Too many wrong tokens: wait a minute and try again.') };
    }
    return {
      field: 'url',
      message: t('The server answered with HTTP {status}.', { status: response.status }),
    };
  } catch (error) {
    console.warn('Server token check failed:', error);
    return { field: 'url', message: t('Lost the connection to {url}. Try again.', { url }) };
  }
}
