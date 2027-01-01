import { keptBytes } from './sessionTotals.js';
import { preferredVersion } from '../clients/clientCatalog.js';

function torrentHash(torrent) {
  const hash = torrent?.info_hash;
  return hash ? Array.from(hash).join() : null;
}

export function sameTorrent(a, b) {
  const hash = torrentHash(a);
  return hash !== null && hash === torrentHash(b);
}

/**
 * What `previous`, an instance, forgets when it takes another torrent: all that belongs to the
 * former one. The limits and the rates stay, and so does the completion while nothing was
 * downloaded: it is the chosen one. Otherwise it is the one of a new instance.
 */
export function forgetProgress(newInstanceDefaults = {}, previous = {}) {
  const downloaded =
    previous.stats?.downloaded > 0 ||
    keptBytes(previous.cumulativeDownloadedBytes, previous.cumulativeDownloaded) > 0;
  const chosen = downloaded ? null : previous.completionPercent;
  return {
    stats: null,
    completionPercent: chosen ?? newInstanceDefaults.completionPercent ?? 0,
    initialUploaded: 0,
    initialDownloaded: 0,
    cumulativeUploaded: 0,
    cumulativeDownloaded: 0,
    cumulativeUploadedBytes: 0,
    cumulativeDownloadedBytes: 0,
    cumulativeSeedTime: 0,
    cumulativeSeedingTime: 0,
    effectiveStopAtRatio: null,
  };
}

const BYTES_PER_GB = 1024 * 1024 * 1024;

// The server takes whole bytes and seconds: 1.3 GB or 1.1 h is not one
function gbToBytes(gb) {
  return Math.round(parseFloat(gb) * BYTES_PER_GB);
}

function hoursToSeconds(hours) {
  return Math.round(parseFloat(hours) * 3600);
}

// Without the rounding made by gbToBytes: 1.3, not 1.2999999998
export function bytesToGb(bytes) {
  return Math.round(((bytes || 0) / BYTES_PER_GB) * 1e6) / 1e6;
}

export function sameValue(a, b) {
  if (a === b || (a == null && b == null)) return true;
  if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) < 1e-9;
  if (a == null || b == null || typeof a !== 'object' || typeof b !== 'object') return false;
  return [...new Set([...Object.keys(a), ...Object.keys(b)])].every(key =>
    sameValue(a[key], b[key])
  );
}

// Set by the running session, derived from other settings or kept by the instance itself:
// never a setting another client changed
const NOT_SETTINGS = new Set([
  'initial_downloaded',
  'initial_elapsed_secs',
  'initial_seeding_secs',
  'effective_stop_at_ratio',
  'num_want',
]);

/**
 * Whether an instance already has the settings of a server config. Comparing the config it
 * would send keeps the form as typed when our own edits come back. Only the settings the server
 * sent are compared.
 */
export function matchesConfig(instance, config) {
  const local = buildFakerConfig(instance, {}, { isServerMode: true });
  const ignored = new Set(NOT_SETTINGS);
  // Live stats are ahead of the saved completion while running
  if (instance.isRunning) ignored.add('completion_percent');
  return Object.keys(local).every(
    key => ignored.has(key) || !(key in config) || sameValue(local[key], config[key])
  );
}

const LIMIT_RATIO_KEYS = ['stop_at_ratio', 'effective_stop_at_ratio'];
// A rate sent alone takes its target along (see `FakerConfig::with_changes` in rustatio-core)
const UPLOAD_KEYS = ['upload_rate', 'target_upload_rate'];
const DOWNLOAD_KEYS = ['download_rate', 'target_download_rate'];

// Fields of the server config that hold each setting of an instance
const CONFIG_KEYS = {
  selectedClient: ['client_type', 'client_version'],
  selectedClientVersion: ['client_version'],
  uploadRate: UPLOAD_KEYS,
  downloadRate: DOWNLOAD_KEYS,
  port: ['port'],
  vpnPortSync: ['vpn_port_sync'],
  completionPercent: ['completion_percent'],
  initialUploaded: ['initial_uploaded'],
  randomizeRates: ['randomize_rates'],
  randomRangePercent: ['random_range_percent'],
  updateIntervalSeconds: ['update_interval_seconds'],
  scrapeInterval: ['scrape_interval'],
  progressiveRatesEnabled: ['progressive_rates', ...UPLOAD_KEYS, ...DOWNLOAD_KEYS],
  targetUploadRate: ['target_upload_rate'],
  targetDownloadRate: ['target_download_rate'],
  progressiveDurationHours: ['progressive_duration'],
  stopAtRatioEnabled: LIMIT_RATIO_KEYS,
  stopAtRatio: LIMIT_RATIO_KEYS,
  randomizeRatio: ['randomize_ratio', ...LIMIT_RATIO_KEYS],
  randomRatioRangePercent: ['random_ratio_range_percent', ...LIMIT_RATIO_KEYS],
  effectiveStopAtRatio: ['effective_stop_at_ratio'],
  stopAtUploadedEnabled: ['stop_at_uploaded'],
  stopAtUploadedGB: ['stop_at_uploaded'],
  stopAtDownloadedEnabled: ['stop_at_downloaded'],
  stopAtDownloadedGB: ['stop_at_downloaded'],
  stopAtSeedTimeEnabled: ['stop_at_seed_time'],
  stopAtSeedTimeHours: ['stop_at_seed_time'],
  idleWhenNoLeechers: ['idle_when_no_leechers'],
  idleWhenNoSeeders: ['idle_when_no_seeders'],
  postStopAction: ['post_stop_action'],
  archiveOnDelete: ['archive_on_delete'],
  archiveDir: ['archive_dir'],
  deleteTorrentFile: ['delete_torrent_file'],
  trackerErrorAction: ['tracker_error_action'],
};

/** The part of a server config that holds the given settings of an instance. */
export function pickConfig(config, settings) {
  const wanted = new Set(settings.flatMap(key => CONFIG_KEYS[key] ?? []));
  return Object.fromEntries(Object.entries(config).filter(([key]) => wanted.has(key)));
}

const MB = 1024 * 1024;

/**
 * Totals kept by the page for an instance that already sent or received something, in bytes;
 * null when there are none. The browser-only build has no backend to keep them: after a reload
 * of the page they are given back when the instance starts again.
 */
export function keptTotals(instance) {
  const uploaded = keptBytes(instance?.cumulativeUploadedBytes, instance?.cumulativeUploaded);
  const downloaded = keptBytes(instance?.cumulativeDownloadedBytes, instance?.cumulativeDownloaded);
  if (uploaded <= 0 && downloaded <= 0) return null;
  return { uploaded, downloaded };
}

export function buildFakerConfig(instance, clientVersions = {}, opts = {}) {
  const completionPercent = parseFloat(instance.completionPercent ?? 0);
  const kept = opts.keptTotals ? keptTotals(instance) : null;
  const initialDownloaded = kept ? kept.downloaded : parseInt(instance.initialDownloaded ?? 0) * MB;

  return {
    upload_rate: parseFloat(instance.uploadRate ?? 50),
    download_rate: parseFloat(instance.downloadRate ?? 100),
    port: parseInt(instance.port ?? 6881),
    vpn_port_sync: opts.isServerMode ? (instance.vpnPortSync ?? false) : false,
    client_type: instance.selectedClient || 'qbittorrent',
    client_version:
      instance.selectedClientVersion ||
      preferredVersion(
        instance.selectedClient || 'qbittorrent',
        clientVersions[instance.selectedClient || 'qbittorrent']
      ) ||
      '',
    initial_uploaded: kept ? kept.uploaded : parseInt(instance.initialUploaded ?? 0) * MB,
    initial_downloaded: initialDownloaded,
    initial_elapsed_secs: Math.max(0, Math.floor(Number(instance.cumulativeSeedTime) || 0)),
    initial_seeding_secs: Math.max(0, Math.floor(Number(instance.cumulativeSeedingTime) || 0)),
    completion_percent: completionPercent,
    num_want: 50,
    randomize_rates: instance.randomizeRates ?? true,
    random_range_percent: parseFloat(instance.randomRangePercent ?? 20),
    randomize_ratio: instance.randomizeRatio ?? false,
    random_ratio_range_percent: parseFloat(instance.randomRatioRangePercent ?? 10),
    stop_at_ratio: instance.stopAtRatioEnabled ? parseFloat(instance.stopAtRatio ?? 2.0) : null,
    effective_stop_at_ratio: instance.stopAtRatioEnabled
      ? (instance.effectiveStopAtRatio ?? null)
      : null,
    stop_at_uploaded: instance.stopAtUploadedEnabled
      ? gbToBytes(instance.stopAtUploadedGB ?? 10)
      : null,
    stop_at_downloaded: instance.stopAtDownloadedEnabled
      ? gbToBytes(instance.stopAtDownloadedGB ?? 10)
      : null,
    stop_at_seed_time: instance.stopAtSeedTimeEnabled
      ? hoursToSeconds(instance.stopAtSeedTimeHours ?? 24)
      : null,
    idle_when_no_leechers: instance.idleWhenNoLeechers ?? false,
    idle_when_no_seeders: instance.idleWhenNoSeeders ?? false,
    post_stop_action: instance.postStopAction || 'idle',
    archive_on_delete: instance.archiveOnDelete ?? false,
    archive_dir: instance.archiveDir?.trim() || null,
    delete_torrent_file: instance.deleteTorrentFile ?? true,
    tracker_error_action: instance.trackerErrorAction || 'retry',
    progressive_rates: instance.progressiveRatesEnabled ?? false,
    target_upload_rate: instance.progressiveRatesEnabled
      ? parseFloat(instance.targetUploadRate ?? 100)
      : null,
    target_download_rate: instance.progressiveRatesEnabled
      ? parseFloat(instance.targetDownloadRate ?? 200)
      : null,
    progressive_duration: hoursToSeconds(instance.progressiveDurationHours ?? 1),
    scrape_interval: parseInt(instance.scrapeInterval ?? 60),
    update_interval_seconds: parseInt(instance.updateIntervalSeconds ?? 5),
  };
}
