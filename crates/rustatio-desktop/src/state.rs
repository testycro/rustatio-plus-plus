use rustatio_core::{
    primary_tracker_host, FakerConfig, FakerState, FakerStats, InstanceSummary,
    PeerListenerService, PeerListenerStatus, PeerSharing, ProxySettings, RatioFakerHandle,
    TorrentInfo, TorrentSummary,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, RwLock};

use crate::persistence;
use crate::persistence::{DaemonSettings, PersistedInstance, PersistedState, WatchSettings};

mod configs;
mod removal;
pub use configs::nothing_sent;
mod network;
mod saving;
#[cfg(test)]
mod tests;

type PeerListenerHandle = Arc<Mutex<PeerListenerService>>;

#[derive(serde::Serialize)]
pub struct TrackerEditError {
    pub id: u32,
    pub error: String,
}

/// What [`AppState::edit_trackers`] did.
#[derive(Default, serde::Serialize)]
pub struct TrackerEditResponse {
    pub succeeded: Vec<u32>,
    pub failed: Vec<TrackerEditError>,
    /// Torrent files that have the new trackers
    pub files: usize,
    pub file_errors: Vec<String>,
}

pub struct FakerInstance {
    pub faker: Arc<RatioFakerHandle>,
    pub torrent: Arc<TorrentInfo>,
    pub summary: Arc<TorrentSummary>,
    pub config: FakerConfig,
    pub cumulative_uploaded: u64,
    pub cumulative_downloaded: u64,
    pub tags: Vec<String>,
    pub created_at: u64,
    pub source: rustatio_watch::InstanceSource,
}

impl FakerInstance {
    /// Runs `action` on this instance with its name and its id in the log lines, which the
    /// watcher of the daemon needs to know the torrent.
    pub fn logged<F: std::future::Future>(
        &self,
        id: u32,
        action: impl FnOnce(Arc<RatioFakerHandle>) -> F,
    ) -> rustatio_core::logger::WithInstanceContext<F> {
        let id = id.to_string();
        let name = &self.summary.name;
        let label = if name.is_empty() { id.clone() } else { name.clone() };
        rustatio_core::logger::with_instance(&id, label, action(Arc::clone(&self.faker)))
    }
}

pub fn build_summary(id: u32, instance: &FakerInstance, stats: &FakerStats) -> InstanceSummary {
    let state = match stats.state {
        FakerState::Paused => "paused",
        _ if stats.is_idling => "idle",
        FakerState::Idle => "idle",
        FakerState::Starting => "starting",
        FakerState::Running => "running",
        FakerState::Stopping => "stopping",
        FakerState::Stopped => "stopped",
    };

    InstanceSummary {
        id: id.to_string(),
        name: instance.summary.name.clone(),
        info_hash: hex_info_hash(&instance.summary.info_hash),
        primary_tracker_host: primary_tracker_host(&instance.summary.announce),
        state: state.to_string(),
        is_tracker_invalid: stats.tracker_error.is_some(),
        tracker_error: stats.tracker_error.clone(),
        tracker_retry_attempt: stats.tracker_retry_attempt,
        tracker_retry_at_ms: stats.tracker_retry_at_ms,
        tags: instance.tags.clone(),
        total_size: instance.summary.total_size,
        uploaded: stats.uploaded,
        downloaded: stats.downloaded,
        ratio: stats.ratio,
        current_upload_rate: stats.current_upload_rate,
        current_download_rate: stats.current_download_rate,
        seeders: stats.seeders,
        seeders_known: stats.seeders_known,
        leechers_known: stats.leechers_known,
        leechers: stats.leechers,
        left: stats.left,
        torrent_completion: stats.torrent_completion,
        seeding_secs: stats.seeding_time.as_secs(),
        overall_progress: stats.overall_progress(&instance.config),
        source: match instance.source {
            rustatio_watch::InstanceSource::Manual => "manual",
            rustatio_watch::InstanceSource::WatchFolder => "watch_folder",
        }
        .to_string(),
        created_at: instance.created_at,
        is_idling: stats.is_idling,
        idling_reason: stats.idling_reason.clone(),
        stop_condition_met: stats.stop_condition_met,
        post_stop_action: stats.post_stop_action,
        effective_stop_at_ratio: stats.effective_stop_at_ratio,
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct InstanceInfo {
    pub id: String,
    pub torrent: TorrentSummary,
    pub config: FakerConfig,
    pub stats: FakerStats,
    pub created_at: u64,
    pub source: String,
    pub tags: Vec<String>,
}

#[derive(Clone)]
pub struct AppState {
    pub fakers: Arc<RwLock<HashMap<u32, FakerInstance>>>,
    pub next_instance_id: Arc<RwLock<u32>>,
    pub config: Arc<RwLock<rustatio_core::AppConfig>>,
    pub http_client: Arc<RwLock<rustatio_core::reqwest::Client>>,
    pub proxy_settings: Arc<RwLock<Option<ProxySettings>>>,
    pub peer_sharing: Arc<RwLock<PeerSharing>>,
    pub watch: Arc<RwLock<Option<crate::watch::DesktopWatchService>>>,
    pub default_config: Arc<RwLock<Option<FakerConfig>>>,
    pub default_preset_settings: Arc<RwLock<Option<rustatio_core::PresetSettings>>>,
    pub watch_settings: Arc<RwLock<Option<WatchSettings>>>,
    pub daemon_settings: Arc<RwLock<Option<DaemonSettings>>>,
    pub should_exit: Arc<AtomicBool>,
    pub close_prompt_open: Arc<AtomicBool>,
    pub peer_listener: Arc<RwLock<Option<PeerListenerHandle>>>,
    pub peer_listener_status: Arc<RwLock<PeerListenerStatus>>,
    /// Set by the save of the exit: nothing may overwrite it afterwards with the states the
    /// exit produced (everything stopped).
    pub final_state_saved: Arc<AtomicBool>,
    /// Number of times the settings of an instance were changed, to save them soon after.
    pub config_changes: Arc<AtomicU64>,
    /// Those instances, until the window is told: the daemon and the grid change settings too.
    pub changed_configs: Arc<std::sync::Mutex<std::collections::HashSet<u32>>>,
    /// Held from the snapshot to the end of the write: an older snapshot never replaces a
    /// newer one.
    pub save_lock: Arc<Mutex<()>>,
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_else(|_| std::time::Duration::from_secs(0))
        .as_secs()
}

pub fn hex_info_hash(hash: &[u8; 20]) -> String {
    hash.iter().fold(String::new(), |mut acc, b| {
        let _ = write!(acc, "{b:02x}");
        acc
    })
}
