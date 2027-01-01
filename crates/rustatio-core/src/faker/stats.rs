//! State and statistics of a faker, and what it does when it stops.

use super::{Deserialize, Duration, FakerConfig, Instant, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostStopAction {
    #[default]
    Idle,
    StopSeeding,
    DeleteInstance,
}

/// Behaviour when the tracker returns an error (announce or scrape)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackerErrorAction {
    /// The faker keeps running (seed time keeps counting, rates at 0) and re-announces every
    /// 30s until the tracker answers again, whatever the error
    #[default]
    Retry,
    /// Original behaviour: the faker is stopped. "Tracker unavailable" is recovered
    /// automatically with a growing delay (30s, 60s, 120s, then every 5 min); "Torrent not found
    /// on tracker" stays stopped until restarted by hand
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FakerState {
    Idle,
    Starting,
    Running,
    Stopping,
    Paused,
    Stopped,
}

/// Number of points kept in each stats history (graphs)
pub(super) const HISTORY_LEN: usize = 60;

/// A tracker of the list announced to in addition to the first one (see `all_trackers`). Without
/// `peers` nor `error`, it was not announced to yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraTracker {
    pub url: String,
    /// Peers of its last answer
    pub peers: Option<usize>,
    /// Why the last announce failed
    pub error: Option<String>,
    pub next_announce_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FakerStats {
    // === CUMULATIVE STATS (lifetime totals for display) ===
    pub uploaded: u64,   // Total uploaded across all sessions
    pub downloaded: u64, // Total downloaded across all sessions
    pub ratio: f64,      // Cumulative ratio: uploaded / torrent_size

    // === TORRENT STATE ===
    pub left: u64,               // Bytes left to download for THIS torrent
    pub torrent_completion: f64, // 0-100% of torrent downloaded
    pub seeders: i64,            // Seeders from tracker
    pub leechers: i64,           // Leechers from tracker
    /// The tracker sent each count since the start: until then `seeders` and `leechers` say
    /// nothing about the swarm (an announce may leave them out), and nothing acts on them.
    #[serde(default)]
    pub seeders_known: bool,
    #[serde(default)]
    pub leechers_known: bool,
    pub state: FakerState,

    // === IDLE STATE ===
    pub is_idling: bool,               // True when idling due to no peers
    pub idling_reason: Option<String>, // "no_leechers" or "no_seeders"

    // === TRACKER STATE ===
    #[serde(default)]
    pub tracker_error: Option<String>,
    #[serde(default)]
    pub tracker_retry_attempt: u32,
    #[serde(default)]
    pub tracker_retry_at_ms: Option<u64>,
    /// Empty unless the option to announce to every tracker is enabled
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_trackers: Vec<ExtraTracker>,
    /// The download ended but the tracker was not told yet: kept by the saves, so that it is told
    /// after a restart
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub completion_due: bool,

    // === SESSION STATS (current session only) ===
    pub session_uploaded: u64,   // Uploaded in current session
    pub session_downloaded: u64, // Downloaded in current session
    pub session_ratio: f64,      // Session ratio: session_uploaded / what the torrent has
    #[serde(default)]
    pub session_time: Duration, // Seed time since the last start
    pub elapsed_time: Duration,  // Cumulative seed time (kept across stop/start and restarts)
    /// Time run with the whole torrent, across all sessions: the time spent downloading does not
    /// count.
    #[serde(default)]
    pub seeding_time: Duration,

    // === RATES ===
    pub current_upload_rate: f64,   // Current upload rate KB/s
    pub current_download_rate: f64, // Current download rate KB/s
    pub average_upload_rate: f64,   // Average upload rate KB/s (session)
    pub average_download_rate: f64, // Average download rate KB/s (session)

    // === PROGRESS (session-based for stop conditions) ===
    pub upload_progress: f64,    // 0-100% toward stop_at_uploaded
    pub download_progress: f64,  // 0-100% toward stop_at_downloaded
    pub ratio_progress: f64,     // 0-100% toward stop_at_ratio
    pub seed_time_progress: f64, // 0-100% toward stop_at_seed_time

    // === EFFECTIVE TARGETS (after randomization) ===
    pub effective_stop_at_ratio: Option<f64>, // Actual ratio target used by backend (after randomization)

    // === ETA ===
    pub eta_ratio: Option<Duration>,
    pub eta_uploaded: Option<Duration>,
    pub eta_seed_time: Option<Duration>,
    pub eta_download_completion: Option<Duration>,

    // === HISTORY (for graphs) ===
    pub upload_rate_history: Vec<f64>,
    pub download_rate_history: Vec<f64>,
    pub ratio_history: Vec<f64>,
    pub history_timestamps: Vec<u64>, // Unix timestamps in milliseconds

    // === STOP CONDITION STATE ===
    #[serde(default)]
    pub stop_condition_met: bool,
    #[serde(default)]
    pub post_stop_action: PostStopAction,

    // === INTERNAL ===
    #[serde(skip)]
    pub last_announce: Option<Instant>,
    #[serde(skip)]
    pub next_announce: Option<Instant>,
    pub announce_count: u32,
}

impl FakerStats {
    /// Overall progress (0-100) shown in list views.
    ///
    /// - Still downloading: download completion of the torrent.
    /// - Seeding with stop conditions: the highest progress among the *enabled*
    ///   conditions, i.e. the one that will be reached first.
    /// - Seeding with no stop condition: 100.
    ///
    /// Disabled conditions are ignored (their `*_progress` is 0.0, which would
    /// be indistinguishable from an enabled condition that has just started).
    #[must_use]
    pub fn overall_progress(&self, config: &FakerConfig) -> f64 {
        if self.torrent_completion < 100.0 {
            return self.torrent_completion.clamp(0.0, 100.0);
        }

        [
            config.stop_at_uploaded.map(|_| self.upload_progress),
            config.stop_at_downloaded.map(|_| self.download_progress),
            config.stop_at_ratio.map(|_| self.ratio_progress),
            config.stop_at_seed_time.map(|_| self.seed_time_progress),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::max)
        .unwrap_or(100.0)
        .clamp(0.0, 100.0)
    }
}

/// Format of the saves (state files and CLI sessions) whose seeding time can be trusted.
///
/// Before it, the seeding time was either missing or counted from 0 by the version that
/// introduced it, whatever the time already run.
pub const SEEDING_SAVE_VERSION: u32 = 2;

/// The seeding time of a save of format `version`.
///
/// Before [`SEEDING_SAVE_VERSION`] (decided rule): a torrent that is complete seeded all its run
/// time, one still downloading keeps what was counted. A current save is kept as it is.
pub const fn saved_seeding_secs(
    version: u32,
    saved: Option<u64>,
    elapsed_secs: u64,
    complete: bool,
) -> u64 {
    let saved = match saved {
        Some(secs) => secs,
        None => 0,
    };
    if version < SEEDING_SAVE_VERSION && complete && elapsed_secs > saved {
        elapsed_secs
    } else {
        saved
    }
}

/// Repairs the seeding time of a saved object of a save of format `version`.
///
/// The value follows [`saved_seeding_secs`]: `elapsed_key` holds its run time. Nothing changes
/// in a current save or when `fields` is not an object.
pub fn repair_seeding_secs(
    version: u32,
    fields: &mut serde_json::Value,
    seeding_key: &str,
    elapsed_key: &str,
    complete: bool,
) {
    if version >= SEEDING_SAVE_VERSION {
        return;
    }
    let Some(fields) = fields.as_object_mut() else {
        return;
    };
    let number = |key: &str| fields.get(key).and_then(serde_json::Value::as_u64);
    let secs = saved_seeding_secs(
        version,
        number(seeding_key),
        number(elapsed_key).unwrap_or(0),
        complete,
    );
    fields.insert(seeding_key.to_string(), secs.into());
}
