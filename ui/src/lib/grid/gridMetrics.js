export function isGridLiveState(state) {
  const value = state?.toLowerCase();
  return value === 'running' || value === 'starting' || value === 'idle';
}

export function getGridLiveRate(state, rate) {
  return isGridLiveState(state) ? rate || 0 : 0;
}

// Counts for the grid: null when the torrent is not running, "?" while the tracker has not sent
// them (an unknown count is not 0).
export function getGridLivePeers(
  state,
  seeders,
  leechers,
  seedersKnown = true,
  leechersKnown = true
) {
  if (!isGridLiveState(state)) {
    return { seeders: null, leechers: null };
  }

  return {
    seeders: seedersKnown === false ? '?' : (seeders ?? null),
    leechers: leechersKnown === false ? '?' : (leechers ?? null),
  };
}
