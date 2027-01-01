use crate::protocol::{
    AnnounceRequest, AnnounceResponse, TrackerClient, TrackerError, TrackerEvent,
};
use crate::torrent::{
    client_definition, default_client_definition, ClientConfig, ClientType, TorrentInfo,
};
use crate::{log_debug, log_info, log_trace, log_warn};
#[cfg(not(target_arch = "wasm32"))]
use crate::{peer_listener::handle_is_connectable, protocol::peer_id_to_array};
use instant::Instant;
use rand::RngExt;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;

#[cfg(not(target_arch = "wasm32"))]
use tokio::sync::{watch, Mutex};

mod access;
mod announce;
mod client_change;
mod config;
#[cfg(not(target_arch = "wasm32"))]
mod handle;
mod lifecycle;
mod stats;
#[cfg(test)]
mod tests;
mod tick;
mod tracker_errors;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
pub mod tracker_tests;

pub use config::*;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use handle::Identity;
#[cfg(not(target_arch = "wasm32"))]
pub use handle::RatioFakerHandle;
pub use stats::*;

#[derive(Debug, Error)]
pub enum FakerError {
    #[error("Tracker error: {0}")]
    TrackerError(#[from] TrackerError),
    #[error("Invalid state: {0}")]
    InvalidState(String),
    #[error("Configuration error: {0}")]
    ConfigError(String),
}

pub type Result<T> = std::result::Result<T, FakerError>;

pub struct RatioFaker {
    torrent: Arc<TorrentInfo>,
    config: FakerConfig,
    tracker_client: Arc<TrackerClient>,

    // Runtime state
    stats: FakerStats,

    // Session data
    peer_id: String,
    key: String,
    tracker_id: Option<String>,

    // Timing
    start_time: Instant,
    elapsed_offset: Duration,
    last_update: Instant,
    session_base: Duration,
    announce_interval: Duration,

    // Scrape
    last_scrape: Instant,
    /// After an error, no scrape until then.
    scrape_retry_at: Option<Instant>,
    /// The tracker refuses to be scraped: not asked again before the next start.
    scrape_refused: bool,
    /// A peer count is still unknown after an announce: scrape at the next update instead of
    /// waiting for the scrape interval.
    scrape_soon: bool,

    /// Stop ratio and random range the current target was drawn from.
    stop_ratio_base: Option<(f64, f64)>,

    /// Bumped by every start/stop/pause/resume. A tracker answer that comes back after the
    /// session changed is stale and must be ignored.
    epoch: u64,

    /// An announce was made with the current peer ID: the tracker may know it.
    announced: bool,
    /// Whether the end of the download is still to be told to the tracker.
    completion: Completion,
    /// "stopped" announces of the clients replaced while the session ran, still to be sent.
    left_clients: Vec<AnnouncePlan>,
    /// The new client still has to say "started". Holds the epoch of the change: a start, a stop
    /// or a pause asked since then takes over.
    client_hello: Option<u64>,

    /// Restored running session whose first announce is queued (see `mark_pending_start`).
    restore_pending: bool,

    /// Peers of the last tracker answer, for the peer exchange.
    known_peers: Vec<SocketAddr>,
    /// The same for the other trackers of the list, by URL (see `all_trackers`).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    extra_peers: Vec<(String, Vec<SocketAddr>)>,
}

/// The "completed" announce, sent again with the next one when the tracker did not get it: the
/// trackers count a download only then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Completion {
    /// Nothing to tell
    Told,
    /// The announce made at the end of the download is on its way
    Announcing,
    /// The announce made at the end of the download failed
    Due,
    /// It is the announce on its way
    Sending,
}

#[derive(Debug, Clone, Copy)]
struct UpdateOutcome {
    completed: bool,
    stop: bool,
    scrape_due: bool,
    announce_due: bool,
}

struct TickInputs {
    elapsed: Duration,
    elapsed_secs: u64,
    left: u64,
    /// `None` until the tracker sent the count
    seeders: Option<i64>,
    leechers: Option<i64>,
    announce_count: u32,
    torrent_size: u64,
    start_time: Instant,
    elapsed_offset: Duration,
    session_base: Duration,
    config: FakerConfig,
}

/// Re-announce delay while the faker keeps running ([`TrackerErrorAction::Retry`])
const TRACKER_RETRY_SCHEDULE_SECS: [u64; 1] = [30];
/// Recovery delays of a faker stopped by a tracker error ([`TrackerErrorAction::Stop`])
const TRACKER_RECOVERY_SCHEDULE_SECS: [u64; 4] = [30, 60, 120, 300];

struct AnnouncePlan {
    tracker_client: Arc<TrackerClient>,
    tracker_url: String,
    request: AnnounceRequest,
}

impl AnnouncePlan {
    async fn execute(&self) -> Result<AnnounceResponse> {
        #[cfg(not(target_arch = "wasm32"))]
        let _slot = crate::tracker_gate::acquire(&self.tracker_url).await;
        self.tracker_client
            .announce(&self.tracker_url, &self.request)
            .await
            .map_err(FakerError::from)
    }
}

struct ScrapePlan {
    tracker_client: Arc<TrackerClient>,
    tracker_url: String,
    info_hash: [u8; 20],
}

impl ScrapePlan {
    async fn execute(&self) -> Result<crate::protocol::ScrapeResponse> {
        #[cfg(not(target_arch = "wasm32"))]
        let _slot = crate::tracker_gate::acquire(&self.tracker_url).await;
        self.tracker_client
            .scrape(&self.tracker_url, &self.info_hash)
            .await
            .map_err(FakerError::from)
    }
}

/// Time without scrape after an error.
const SCRAPE_RETRY_DELAY: Duration = Duration::from_mins(30);

/// Announce interval used when the tracker does not give a usable one.
const DEFAULT_ANNOUNCE_INTERVAL: Duration = Duration::from_mins(30);
/// Intervals without any announce after which a tracker is taken to have dropped the peer.
const FORGOTTEN_AFTER_INTERVALS: f64 = 2.2;

/// Whether a peer announced `since` ago every `interval` is no longer known by its tracker: it has
/// to say "started" again.
pub fn is_forgotten(since: Duration, interval: Duration) -> bool {
    since > interval.mul_f64(FORGOTTEN_AFTER_INTERVALS)
}

/// Bounds of the interval asked by a tracker, in seconds.
const MIN_ANNOUNCE_SECS: u64 = 60;
const MAX_ANNOUNCE_SECS: u64 = 24 * 3600;

/// Ratio of what was sent over what the torrent has: the bytes complete at the start plus those
/// downloaded since, so its whole size once it is complete.
fn ratio(uploaded: u64, completed: u64) -> f64 {
    if completed > 0 {
        uploaded as f64 / completed as f64
    } else {
        0.0
    }
}

/// Seconds left before a target ratio at these rates (bytes/s). While the torrent downloads, what
/// it has grows too: the target may only be reached once the download is over, or never when it
/// does not move.
fn secs_to_ratio(target: f64, stats: &FakerStats, size: u64, up: f64, down: f64) -> Option<f64> {
    let uploaded = stats.uploaded as f64;
    let left = stats.left as f64;
    let completed = size as f64 - left;
    if up <= 0.0 || size == 0 {
        return None;
    }
    if left > 0.0 {
        let gain = target.mul_add(-down, up);
        let secs = target.mul_add(completed, -uploaded) / gain;
        if gain > 0.0 && (down <= 0.0 || secs <= left / down) {
            return Some(secs.max(0.0));
        }
    }
    Some((target.mul_add(size as f64, -uploaded) / up).max(0.0))
}

/// Delay before the next announce, from the `interval` of a tracker. The value comes from outside:
/// a negative or huge one must not overflow the clock, nor a tiny one flood the tracker.
fn announce_interval(seconds: i64) -> Duration {
    match u64::try_from(seconds) {
        Ok(secs) if secs > 0 => {
            Duration::from_secs(secs.clamp(MIN_ANNOUNCE_SECS, MAX_ANNOUNCE_SECS))
        }
        _ => DEFAULT_ANNOUNCE_INTERVAL,
    }
}
