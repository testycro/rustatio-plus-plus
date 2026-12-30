use super::events::{EventBroadcaster, InstanceEvent, LogEvent};
use super::instance::{FakerInstance, InstanceInfo};
use super::lifecycle::InstanceLifecycle;
use super::persistence::{
    now_timestamp, CustomPreset, DefaultPreset, InstanceSource, PersistedInstance,
    PersistedRuntime, PersistedState, Persistence, WatchSettings,
};
use crate::api::guard;
use rustatio_core::{
    primary_tracker_host, FakerConfig, FakerState, FakerStats, InstanceSummary,
    PeerListenerService, PeerListenerStatus, PeerSharing, PostStopAction, ProxySettings,
    RatioFaker, RatioFakerHandle, TorrentInfo, TorrentSummary,
};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, Mutex, RwLock};

mod configs;
pub use configs::check_changes;
mod instances;
mod network;
mod presets;
mod saving;
#[cfg(test)]
mod tests;

/// Longest wait for the stop announces at shutdown (`docker stop` kills after 10 s by default).
const SHUTDOWN_STOP_TIMEOUT: Duration = Duration::from_secs(7);

type PeerListenerHandle = Arc<Mutex<PeerListenerService>>;

#[derive(Clone)]
pub struct AppState {
    pub instances: Arc<RwLock<HashMap<String, FakerInstance>>>,
    pub log_sender: broadcast::Sender<LogEvent>,
    pub instance_sender: broadcast::Sender<InstanceEvent>,
    persistence: Arc<Persistence>,
    default_config: Arc<RwLock<Option<FakerConfig>>>,
    default_preset: Arc<RwLock<Option<DefaultPreset>>>,
    watch_settings: Arc<RwLock<Option<WatchSettings>>>,
    custom_presets: Arc<RwLock<Vec<CustomPreset>>>,
    http_client: Arc<RwLock<reqwest::Client>>,
    proxy_settings: Arc<RwLock<Option<ProxySettings>>>,
    peer_sharing: Arc<RwLock<PeerSharing>>,
    forwarded_port: Arc<AtomicU16>,
    server_vpn_port_sync: bool,
    peer_listener: Arc<RwLock<Option<PeerListenerHandle>>>,
    peer_listener_status: Arc<RwLock<PeerListenerStatus>>,
    /// Set by the final save of the shutdown: a task still finishing afterwards must not
    /// overwrite it with the states the shutdown produced (everything stopped).
    final_state_saved: Arc<AtomicBool>,
    /// Held from the snapshot to the end of the write: an older snapshot never replaces a
    /// newer one.
    save_lock: Arc<tokio::sync::Mutex<()>>,
    /// A save asked by [`AppState::save_soon`] is waiting for its delay.
    save_scheduled: Arc<AtomicBool>,
    /// The watch folder, told when a finished instance is deleted.
    watch: Arc<std::sync::OnceLock<Arc<RwLock<super::watch::WatchService>>>>,
}

/// How long [`AppState::save_soon`] waits for other changes to write them together.
const SAVE_DELAY: Duration = Duration::from_secs(1);

pub struct InstanceBuildContext {
    id: String,
    torrent: Arc<TorrentInfo>,
    summary: Arc<TorrentSummary>,
    config: FakerConfig,
    source: InstanceSource,
}

impl InstanceBuildContext {
    pub fn new(
        id: &str,
        torrent: TorrentInfo,
        config: FakerConfig,
        source: InstanceSource,
    ) -> Self {
        let summary = Arc::new(torrent.summary());
        Self { id: id.to_string(), torrent: Arc::new(torrent), summary, config, source }
    }
}

/// What [`AppState::edit_trackers`] did.
#[derive(Default)]
pub struct TrackerEdit {
    pub succeeded: Vec<String>,
    pub failed: Vec<(String, String)>,
    /// Torrent files that have the new trackers
    pub files: usize,
    pub file_errors: Vec<String>,
}

struct ExistingInstanceState {
    cumulative_uploaded: u64,
    cumulative_downloaded: u64,
    elapsed_secs: u64,
    seeding_secs: u64,
    created_at: u64,
    source: InstanceSource,
    tags: Vec<String>,
    completion_percent: Option<f64>,
}

fn build_summary(id: &str, instance: &FakerInstance, stats: &FakerStats) -> InstanceSummary {
    let source = match instance.source {
        InstanceSource::Manual => "manual",
        InstanceSource::WatchFolder => "watch_folder",
    };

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
        info_hash: hex::encode(instance.torrent_info_hash),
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
        source: source.to_string(),
        created_at: instance.created_at,
        is_idling: stats.is_idling,
        idling_reason: stats.idling_reason.clone(),
        stop_condition_met: stats.stop_condition_met,
        post_stop_action: stats.post_stop_action,
        effective_stop_at_ratio: stats.effective_stop_at_ratio,
    }
}

impl EventBroadcaster for AppState {
    fn subscribe_logs(&self) -> broadcast::Receiver<LogEvent> {
        self.log_sender.subscribe()
    }

    fn subscribe_instance_events(&self) -> broadcast::Receiver<InstanceEvent> {
        self.instance_sender.subscribe()
    }

    fn emit_instance_event(&self, event: InstanceEvent) {
        let _ = self.instance_sender.send(event);
    }
}
