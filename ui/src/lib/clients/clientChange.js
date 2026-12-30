import { getClientCatalog } from './clientCatalog.js';

/**
 * Version really used by a client: without one, the backend takes its default version (see
 * `ClientConfig::get` in rustatio-core).
 */
export function effectiveVersion(client, version, definitions = getClientCatalog()) {
  if (version) return version;
  return definitions.find(definition => definition.id === client)?.default_version || '';
}

/** Whether two { client, version } are the same for the trackers. */
export function isSameClient(a, b, definitions = getClientCatalog()) {
  return (
    a.client === b.client &&
    effectiveVersion(a.client, a.version, definitions) ===
      effectiveVersion(b.client, b.version, definitions)
  );
}

/**
 * How many torrents known by their tracker would get another client: it is then told "stopped"
 * by the old one and "started" by the new one (on resume for a paused torrent).
 * `changes`: list of { state, from, to }, `from` and `to` being { client, version }.
 */
export function countClientChanges(changes, definitions = getClientCatalog()) {
  const counts = { running: 0, paused: 0 };
  for (const { state, from, to } of changes) {
    if (isSameClient(from, to, definitions)) continue;
    const value = String(state ?? '').toLowerCase();
    if (value === 'paused') counts.paused += 1;
    else if (['running', 'starting', 'idle'].includes(value)) counts.running += 1;
  }
  return counts;
}
