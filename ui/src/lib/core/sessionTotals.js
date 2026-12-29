// Totals and times kept by the page for each instance (see saveSession).

const wholeOrZero = value => Math.max(0, Math.floor(Number(value) || 0));

/** A whole number of bytes or seconds, 0 when missing or invalid. */
export function wholeNumber(value) {
  return wholeOrZero(value);
}

/**
 * The seeding time of a saved instance. Saved by an older version, there is none: a torrent
 * that was complete then seeded all its time, one still downloading did not. A saved 0 stays 0.
 */
export function savedSeedingTime(saved) {
  if (saved?.cumulative_seeding_time !== undefined && saved?.cumulative_seeding_time !== null) {
    return wholeOrZero(saved.cumulative_seeding_time);
  }
  const complete = Number(saved?.completion_percent) >= 100;
  return complete ? wholeOrZero(saved?.cumulative_seed_time) : 0;
}

/** The byte totals of `stats` when they are above the kept ones (they never go down). */
export function growingTotals(instance, stats) {
  const updates = {};
  const uploaded = wholeOrZero(stats?.uploaded);
  const downloaded = wholeOrZero(stats?.downloaded);
  if (uploaded > wholeOrZero(instance?.cumulativeUploadedBytes)) {
    updates.cumulativeUploadedBytes = uploaded;
  }
  if (downloaded > wholeOrZero(instance?.cumulativeDownloadedBytes)) {
    updates.cumulativeDownloadedBytes = downloaded;
  }
  return updates;
}

/** The kept total in bytes: to the byte when known, else from the megabytes shown. */
export function keptBytes(bytes, megabytes) {
  const exact = wholeOrZero(bytes);
  return exact > 0 ? exact : wholeOrZero(megabytes) * 1024 * 1024;
}
