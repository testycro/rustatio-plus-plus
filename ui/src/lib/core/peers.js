// Peer counts of the tracker. Some trackers leave them out of their announces and only send
// them in scrapes: until a count is received, it is unknown, not 0.

/**
 * The seeders or leechers of `stats`, or null when the tracker has not sent the count.
 * Stats without the `_known` flag (older backends) are read as before.
 * @param {object|null|undefined} stats
 * @param {'seeders'|'leechers'} key
 */
export function peerCount(stats, key) {
  if (!stats || stats[`${key}_known`] === false) return null;
  return typeof stats[key] === 'number' ? stats[key] : null;
}

/** A count for display: "?" when unknown. */
export function peerCountText(count) {
  return count === null || count === undefined ? '?' : String(count);
}
