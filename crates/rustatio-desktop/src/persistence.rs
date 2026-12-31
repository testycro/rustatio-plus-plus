use crate::data_dir;
use rustatio_core::{
    AppConfig, ClientDefinition, FakerConfig, FakerState, PeerSharing, PostStopAction,
    ProxySettings, RatioFakerHandle, TorrentInfo, TorrentSummary,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
#[cfg(test)]
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedInstance {
    pub id: u32,
    pub torrent: TorrentSummary,
    pub config: FakerConfig,
    pub cumulative_uploaded: u64,
    pub cumulative_downloaded: u64,
    pub state: FakerState,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub from_watch_folder: bool,
    /// Kept for a torrent stopped by an error of its tracker: it goes on trying after a restart
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracker_error: Option<String>,
    /// The tracker was not told yet that the download ended
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub completion_due: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop_condition_met: bool,
}

impl PersistedInstance {
    /// Whether it is started again with the app: it was running, or the app ended while the last
    /// announce of an instance that its limit deletes was on its way (its limit then deletes it).
    pub fn starts_again(&self) -> bool {
        match self.state {
            FakerState::Starting | FakerState::Running => true,
            FakerState::Stopping => {
                self.stop_condition_met
                    && self.config.post_stop_action == PostStopAction::DeleteInstance
            }
            _ => false,
        }
    }

    /// The faker as it was, except that a running one is still to be started.
    pub async fn restore(
        &self,
        torrent: Arc<TorrentInfo>,
        http_client: rustatio_core::reqwest::Client,
    ) -> Result<RatioFakerHandle, String> {
        let mut config = self.config.clone();
        config.initial_uploaded = self.cumulative_uploaded;
        config.initial_downloaded = self.cumulative_downloaded;
        let faker = RatioFakerHandle::new(
            rustatio_core::RatioFaker::new(torrent, config, Some(http_client))
                .map_err(|e| e.to_string())?,
        );

        let mut stats = faker.stats_snapshot();
        match self.state {
            // Paused before closing: put back in pause (the resume announces "started")
            FakerState::Paused => stats.state = FakerState::Paused,
            FakerState::Stopped => stats.tracker_error.clone_from(&self.tracker_error),
            _ => {}
        }
        stats.completion_due = self.completion_due;
        faker.restore_snapshot(stats).await;
        Ok(faker)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedState {
    pub instances: HashMap<u32, PersistedInstance>,
    pub next_instance_id: u32,
    #[serde(default)]
    pub default_config: Option<FakerConfig>,
    /// Settings of the default preset as chosen, resolved again each time they are used (the
    /// default client, its version and its port may change in the meantime).
    #[serde(default)]
    pub default_preset_settings: Option<rustatio_core::PresetSettings>,
    /// Emulated `BitTorrent` client definitions, stored next to `default_config`.
    /// Add an entry to add a client, remove one to delete it; the built-in list is only
    /// used when this is absent or has no valid entry.
    #[serde(default)]
    pub clients: Option<Vec<ClientDefinition>>,
    #[serde(default)]
    pub watch_settings: Option<WatchSettings>,
    #[serde(default)]
    pub proxy_settings: Option<ProxySettings>,
    #[serde(default, skip_serializing_if = "PeerSharing::is_off")]
    pub peer_sharing: PeerSharing,
    /// Options of the embedded admin daemon (see [`DaemonSettings`]).
    #[serde(default)]
    pub daemon_settings: Option<DaemonSettings>,
    pub version: u32,
}

/// Options of the admin daemon embedded in the desktop app, kept with the other desktop options
/// (like `watch_settings`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonSettings {
    /// Start the daemon together with the app (off by default).
    #[serde(default)]
    pub autostart: bool,
    /// Daemon variables saved from the Daemon view ("environment configuration"), applied at
    /// every start over the daemon defaults. Empty: the defaults.
    #[serde(default)]
    pub env: BTreeMap<String, serde_json::Value>,
}

impl PersistedState {
    pub fn new() -> Self {
        Self {
            instances: HashMap::new(),
            next_instance_id: 1,
            default_config: None,
            default_preset_settings: None,
            clients: None,
            watch_settings: None,
            proxy_settings: None,
            peer_sharing: PeerSharing::default(),
            daemon_settings: None,
            version: rustatio_core::SEEDING_SAVE_VERSION,
        }
    }
}

const fn default_watch_max_depth() -> u32 {
    1
}

fn default_watch_auto_start() -> bool {
    std::env::var("WATCH_AUTO_START").is_ok_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchSettings {
    #[serde(default = "default_watch_max_depth")]
    pub max_depth: u32,
    #[serde(default = "default_watch_auto_start")]
    pub auto_start: bool,
    #[serde(default)]
    pub watch_dir: Option<String>,
}

impl Default for WatchSettings {
    fn default() -> Self {
        Self {
            max_depth: default_watch_max_depth(),
            auto_start: default_watch_auto_start(),
            watch_dir: None,
        }
    }
}

pub fn state_file_path() -> PathBuf {
    if let Some(override_path) = test_state_file_path() {
        return override_path;
    }

    data_dir::data_dir().join(data_dir::STATE_FILE)
}

/// File of the app configuration. On Windows it lives with the other app files, so that the
/// uninstaller removes it too.
pub fn config_file_path() -> PathBuf {
    if cfg!(windows) {
        data_dir::data_dir().join(data_dir::CONFIG_FILE)
    } else {
        AppConfig::default_path()
    }
}

/// Moves the files written by earlier versions to the current data folder. Call once at startup,
/// before anything is loaded.
pub fn migrate_legacy_data() {
    // The portable edition never takes the files of an installed app (configuration included)
    if crate::portable::data_dir().is_some() {
        return;
    }

    let data = data_dir::data_dir();

    for legacy in data_dir::legacy_dirs() {
        for moved in data_dir::migrate_from(&legacy, &data) {
            log::info!("Moved {} from the previous location", moved.display());
        }
    }

    let config = config_file_path();
    if config != AppConfig::default_path() {
        match data_dir::move_entry(&AppConfig::default_path(), &config) {
            Ok(true) => log::info!("Moved the configuration to {}", config.display()),
            Ok(false) => {}
            Err(e) => log::warn!("Could not move the configuration to {}: {e}", config.display()),
        }
    }
}

/// The app configuration, created with the defaults when there is none yet.
pub fn load_config() -> AppConfig {
    let path = config_file_path();
    if path == AppConfig::default_path() {
        return AppConfig::load_or_default();
    }

    if path.exists() {
        return AppConfig::load(&path).unwrap_or_else(|e| {
            log::warn!("Failed to load config from {}: {e}. Using defaults.", path.display());
            AppConfig::default()
        });
    }

    let config = AppConfig::default();
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = config.save(&path) {
        log::warn!("Failed to save default config: {e}");
    }
    config
}

#[allow(clippy::missing_const_for_fn)]
fn test_state_file_path() -> Option<PathBuf> {
    #[cfg(test)]
    {
        let guard = test_state_path_store().lock().ok()?;
        guard.clone()
    }

    #[cfg(not(test))]
    {
        None
    }
}

#[cfg(test)]
fn test_state_path_store() -> &'static Mutex<Option<PathBuf>> {
    static TEST_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    TEST_PATH.get_or_init(|| Mutex::new(None))
}

#[cfg(test)]
pub fn set_test_state_file_path(path: Option<PathBuf>) {
    if let Ok(mut guard) = test_state_path_store().lock() {
        *guard = path;
    }
}

/// Reads a state file. The seeding time of older saves is missing or started from 0: it is
/// repaired by [`rustatio_core::saved_seeding_secs`] before the instances are read.
///
/// The instances that cannot be read are left out; the second value says which ones, and why.
pub fn parse_state(contents: &str) -> serde_json::Result<(PersistedState, Vec<String>)> {
    let mut value: serde_json::Value = serde_json::from_str(contents)?;
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .and_then(|version| u32::try_from(version).ok())
        .unwrap_or(0);
    if let Some(instances) = value.get_mut("instances").and_then(serde_json::Value::as_object_mut) {
        for config in instances.values_mut().filter_map(|instance| instance.get_mut("config")) {
            let completion =
                config.get("completion_percent").and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            rustatio_core::repair_seeding_secs(
                version,
                config,
                "initial_seeding_secs",
                "initial_elapsed_secs",
                completion >= 100.0,
            );
        }
    }
    // One unreadable instance must not hide all the others
    let mut lost = Vec::new();
    let state = match PersistedState::deserialize(&value) {
        Ok(state) => state,
        Err(error) => {
            let Some(instances) = value.get_mut("instances").and_then(|i| i.as_object_mut()) else {
                return Err(error);
            };
            instances.retain(|id, instance| {
                let readable = PersistedInstance::deserialize(&*instance);
                if let Err(e) = &readable {
                    lost.push(format!("{id}: {e}"));
                }
                readable.is_ok()
            });
            if lost.is_empty() {
                return Err(error);
            }
            PersistedState::deserialize(&value)?
        }
    };
    Ok((state, lost))
}

pub fn load_state() -> PersistedState {
    let path = state_file_path();

    if !path.exists() {
        log::info!("No saved state found at {}, starting fresh", path.display());
        return PersistedState::new();
    }

    let parsed = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read state file: {e}"))
        .and_then(|contents| {
            parse_state(&contents).map_err(|e| format!("Failed to parse state file: {e}"))
        });
    match parsed {
        Ok((state, lost)) => {
            if !lost.is_empty() {
                let backup = backup_path(&path);
                let kept = std::fs::copy(&path, &backup);
                log::error!(
                    "{} instance(s) of the state file cannot be read and are left out ({}). {}",
                    lost.len(),
                    lost.join("; "),
                    kept.map_or_else(
                        |e| format!("The file could not be copied to {}: {e}", backup.display()),
                        |_| format!("The file as it was is kept in {}", backup.display()),
                    )
                );
            }
            log::info!(
                "Loaded saved state from {} ({} instances)",
                path.display(),
                state.instances.len()
            );
            state
        }
        Err(e) => {
            log::error!("{e}");
            let backup = backup_path(&path);
            match std::fs::rename(&path, &backup) {
                Ok(()) => log::warn!("Backed up corrupted state to {}", backup.display()),
                Err(e) => {
                    READ_ONLY.store(true, Ordering::Relaxed);
                    log::error!(
                        "Failed to back up corrupted state to {}: {e}. Nothing will be saved \
                         until the state file is repaired or removed and the app restarted.",
                        backup.display()
                    );
                }
            }
            PersistedState::new()
        }
    }
}

/// Set when the state file could neither be read nor set aside: a save would replace the only
/// copy of the instances.
static READ_ONLY: AtomicBool = AtomicBool::new(false);

/// Where an unusable state file is kept, one name each time: a second one never replaces the first.
fn backup_path(path: &Path) -> PathBuf {
    path.with_extension(format!("json.corrupted.{}", crate::state::now_secs()))
}

pub fn save_state(state: &PersistedState) -> Result<(), String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    if READ_ONLY.load(Ordering::Relaxed) {
        return Err("the state file could not be read nor set aside".to_string());
    }

    let path = state_file_path();

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create data directory: {e}"))?;
    }

    let unique_id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_name = format!("desktop-state.json.{}.{}.tmp", std::process::id(), unique_id);
    let temp_path = path.with_file_name(temp_name);

    let json = serde_json::to_vec(state).map_err(|e| format!("Failed to serialize state: {e}"))?;

    std::fs::write(&temp_path, &json).map_err(|e| format!("Failed to write temp file: {e}"))?;

    // sync via opening the file and syncing
    if let Ok(file) = std::fs::File::open(&temp_path) {
        let _ = file.sync_all();
    }

    std::fs::rename(&temp_path, &path).map_err(|e| {
        // Clean up temp file on rename failure
        let _ = std::fs::remove_file(&temp_path);
        format!("Failed to rename state file: {e}")
    })?;

    log::debug!("State saved to {}", path.display());
    Ok(())
}

pub fn now_timestamp() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}
