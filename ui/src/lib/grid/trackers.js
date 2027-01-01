/** Every tracker URL of a torrent, the announce URL first. */
export function trackerUrls(torrent) {
  const all = [torrent?.announce, ...(torrent?.announce_list ?? []).flat()];
  return [...new Set(all.filter(Boolean))];
}

/**
 * Where a tracker stands while the torrent is announced to its whole list (`extra_trackers` of the
 * stats). Null for the first tracker, and for all of them when the option is off.
 */
export function extraTrackerState(torrent, url, extraTrackers, nowMs = Date.now()) {
  if (!extraTrackers?.length || url === trackerUrls(torrent)[0]) return null;
  const tracker = extraTrackers.find(extra => extra.url === url);
  if (!tracker) return { state: 'unused' };
  const nextMinutes = Math.max(0, Math.ceil((tracker.next_announce_at_ms - nowMs) / 60000));
  if (tracker.error) return { state: 'error', error: tracker.error, nextMinutes };
  if (tracker.peers == null) return { state: 'waiting', nextMinutes };
  return { state: 'ok', peers: tracker.peers, nextMinutes };
}

export function parseTrackerLines(text) {
  return String(text)
    .split('\n')
    .map(line => line.trim())
    .filter(Boolean);
}
