// Totals and times kept by the page for each instance (see saveSession).

const wholeOrZero = value => Math.max(0, Math.floor(Number(value) || 0));

/** A whole number of bytes or seconds, 0 when missing or invalid. */
export function wholeNumber(value) {
  return wholeOrZero(value);
}

/** Format of the saved instances whose seeding time can be trusted. */
export const SEEDING_SAVE_VERSION = 2;

/**
 * The seeding time of a saved instance. Saved by an older version, it is missing or started from
 * 0: a torrent that is complete seeded all its time, one still downloading keeps what was
 * counted. A current save is kept as it is.
 */
export function savedSeedingTime(saved) {
  const seeding = wholeOrZero(saved?.cumulative_seeding_time);
  if (saved?.seeding_version >= SEEDING_SAVE_VERSION) return seeding;
  const complete = Number(saved?.completion_percent) >= 100;
  return complete ? Math.max(seeding, wholeOrZero(saved?.cumulative_seed_time)) : seeding;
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
