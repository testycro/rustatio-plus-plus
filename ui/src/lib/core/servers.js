// Rustatio++ servers saved in the desktop app, and which one it controls.
import { t } from '../i18n/index.js';

const SERVERS_KEY = 'rustatio-servers';
const ACTIVE_KEY = 'rustatio-active-server';

function storage() {
  return typeof localStorage === 'undefined' ? null : localStorage;
}

function readJson(key, fallback) {
  try {
    const stored = storage()?.getItem(key);
    return stored ? JSON.parse(stored) : fallback;
  } catch {
    return fallback;
  }
}

function writeJson(key, value) {
  storage()?.setItem(key, JSON.stringify(value));
}

/** Turn what the user typed into a base URL without a trailing slash. */
export function normalizeServerUrl(input) {
  const text = String(input ?? '').trim();
  if (!text) throw new Error(t('Enter the server address.'));

  const invalid = t('Enter an address like http://192.168.1.10:8080.');
  let url;
  try {
    url = new URL(/^[a-z][a-z\d+.-]*:\/\//i.test(text) ? text : `http://${text}`);
  } catch {
    throw new Error(invalid);
  }
  if (!['http:', 'https:'].includes(url.protocol)) throw new Error(invalid);
  if (url.username || url.password) {
    throw new Error(t('Remove the user name and password from the address.'));
  }
  return url.origin + url.pathname.replace(/\/+$/, '');
}

export function listServers() {
  const servers = readJson(SERVERS_KEY, []);
  return Array.isArray(servers) ? servers : [];
}

/** The server the app controls, or null when it runs on this computer. */
export function getActiveServer() {
  const id = readJson(ACTIVE_KEY, null);
  return listServers().find(server => server.id === id) ?? null;
}

/** Takes effect on the next page load. Pass null for this computer. */
export function setActiveServer(id) {
  if (id === null) storage()?.removeItem(ACTIVE_KEY);
  else writeJson(ACTIVE_KEY, id);
}

/** Add a server, or update it when `id` is already saved. */
export function saveServer({ id = crypto.randomUUID(), name, url, token }) {
  const server = { id, name, url, token: token || null };
  const servers = listServers();
  const index = servers.findIndex(item => item.id === id);
  if (index === -1) servers.push(server);
  else servers[index] = server;
  writeJson(SERVERS_KEY, servers);
  return server;
}

export function removeServer(id) {
  if (getActiveServer()?.id === id) setActiveServer(null);
  writeJson(
    SERVERS_KEY,
    listServers().filter(server => server.id !== id)
  );
}
