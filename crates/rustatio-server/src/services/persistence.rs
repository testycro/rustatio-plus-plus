use rustatio_core::{
    ClientDefinition, FakerConfig, FakerState, PeerSharing, ProxySettings, TorrentSummary,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tokio::fs;
use tokio::io::AsyncWriteExt;
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InstanceSource {
    #[default]
    Manual,
    WatchFolder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedInstance {
    // Not written by the original Rustatio since v2.18.0: optional so its state file still loads
    #[serde(default)]
    pub id: String,
    pub torrent: TorrentSummary,
    pub config: FakerConfig,
    pub cumulative_uploaded: u64,
    pub cumulative_downloaded: u64,
    pub state: FakerState,
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub source: InstanceSource,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub runtime: Option<PersistedRuntime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedRuntime {
    pub uploaded: u64,
    pub downloaded: u64,
    pub ratio: f64,
    pub left: u64,
    pub torrent_completion: f64,
    pub seeders: i64,
    pub leechers: i64,
    /// Whether the tracker had sent each count (saved by older versions: unknown)
    #[serde(default)]
    pub seeders_known: bool,
    #[serde(default)]
    pub leechers_known: bool,
    pub session_uploaded: u64,
    pub session_downloaded: u64,
    pub session_ratio: f64,
    #[serde(default)]
    pub session_secs: u64,
    pub elapsed_secs: u64,
    /// Time run with the whole torrent (saved by older versions: 0)
    #[serde(default)]
    pub seeding_secs: u64,
    pub current_upload_rate: f64,
    pub current_download_rate: f64,
    pub average_upload_rate: f64,
    pub average_download_rate: f64,
    pub upload_progress: f64,
    pub download_progress: f64,
    pub ratio_progress: f64,
    pub seed_time_progress: f64,
    pub effective_stop_at_ratio: Option<f64>,
    pub eta_ratio_secs: Option<u64>,
    pub eta_uploaded_secs: Option<u64>,
    pub eta_seed_time_secs: Option<u64>,
    pub eta_download_completion_secs: Option<u64>,
    pub stop_condition_met: bool,
    pub is_idling: bool,
    pub idling_reason: Option<String>,
    #[serde(default)]
    pub tracker_error: Option<String>,
    /// The tracker was not told yet that the download ended
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub completion_due: bool,
    pub announce_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CustomPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    #[serde(default)]
    pub custom: bool,
    #[serde(alias = "createdAt")]
    pub created_at: String,
    #[schema(value_type = Object)]
    pub settings: rustatio_core::PresetSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DefaultPreset {
    pub id: String,
    pub name: String,
    #[schema(value_type = Object)]
    pub settings: rustatio_core::PresetSettings,
}

const fn default_watch_max_depth() -> u32 {
    1
}

fn default_watch_auto_start() -> bool {
    std::env::var("WATCH_AUTO_START").is_ok_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct WatchSettings {
    #[serde(default = "default_watch_max_depth")]
    pub max_depth: u32,
    #[serde(default = "default_watch_auto_start")]
    pub auto_start: bool,
}

impl Default for WatchSettings {
    fn default() -> Self {
        Self { max_depth: default_watch_max_depth(), auto_start: default_watch_auto_start() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedState {
    pub instances: HashMap<String, PersistedInstance>,
    #[serde(default)]
    pub default_config: Option<FakerConfig>,
    /// Emulated `BitTorrent` client definitions (versions, ports, peer ID, user agent...).
    /// Stored next to `default_config`. Add an entry to add a client, remove one to
    /// delete it; the built-in list is only used when this is absent or has no valid entry.
    #[serde(default)]
    pub clients: Option<Vec<ClientDefinition>>,
    #[serde(default)]
    pub default_preset: Option<DefaultPreset>,
    #[serde(default)]
    pub watch_settings: Option<WatchSettings>,
    #[serde(default)]
    pub proxy_settings: Option<ProxySettings>,
    #[serde(default, skip_serializing_if = "PeerSharing::is_off")]
    pub peer_sharing: PeerSharing,
    #[serde(default)]
    pub custom_presets: Vec<CustomPreset>,
    pub version: u32,
}

impl PersistedState {
    pub fn new() -> Self {
        Self {
            instances: HashMap::new(),
            default_config: None,
            clients: None,
            default_preset: None,
            watch_settings: None,
            proxy_settings: None,
            peer_sharing: PeerSharing::default(),
            custom_presets: Vec::new(),
            version: rustatio_core::SEEDING_SAVE_VERSION,
        }
    }
}

pub struct Persistence {
    state_file: String,
    /// Serializes writes so concurrent callers can never share or clobber a
    /// temp file. Before this lock, a bulk delete persisted once per instance
    /// and the interleaved writes could corrupt `state.json`, wiping every
    /// instance on the next load (#166).
    write_lock: tokio::sync::Mutex<()>,
    /// Set when the state file could neither be read nor set aside
    read_only: AtomicBool,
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
        for instance in instances.values_mut() {
            let completion = |fields: &serde_json::Value, key: &str| {
                fields.get(key).and_then(serde_json::Value::as_f64).unwrap_or(0.0)
            };
            if let Some(runtime) = instance.get_mut("runtime") {
                let complete = runtime.get("left").and_then(serde_json::Value::as_u64) == Some(0);
                rustatio_core::repair_seeding_secs(
                    version,
                    runtime,
                    "seeding_secs",
                    "elapsed_secs",
                    complete,
                );
            }
            if let Some(config) = instance.get_mut("config") {
                let complete = completion(config, "completion_percent") >= 100.0;
                rustatio_core::repair_seeding_secs(
                    version,
                    config,
                    "initial_seeding_secs",
                    "initial_elapsed_secs",
                    complete,
                );
            }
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

impl Persistence {
    pub fn new(data_dir: &str) -> Self {
        Self {
            state_file: format!("{data_dir}/state.json"),
            write_lock: tokio::sync::Mutex::new(()),
            read_only: AtomicBool::new(false),
        }
    }

    pub async fn load(&self) -> PersistedState {
        let path = Path::new(&self.state_file);

        if !path.exists() {
            tracing::info!("No saved state found at {}, starting fresh", self.state_file);
            return PersistedState::new();
        }

        let contents = match fs::read_to_string(path).await {
            Ok(contents) => contents,
            Err(e) => {
                tracing::error!("Failed to read state file: {}", e);
                self.set_aside(path).await;
                return PersistedState::new();
            }
        };

        match parse_state(&contents) {
            Ok((state, lost)) => {
                if !lost.is_empty() {
                    let backup = self.backup_path();
                    let kept = fs::copy(path, &backup).await;
                    tracing::error!(
                        "{} instance(s) of the state file cannot be read and are left out ({}). {}",
                        lost.len(),
                        lost.join("; "),
                        kept.map_or_else(
                            |e| format!("The file could not be copied to {backup}: {e}"),
                            |_| format!("The file as it was is kept in {backup}"),
                        )
                    );
                }
                tracing::info!("Loaded saved state from {}", self.state_file);
                state
            }
            Err(e) => {
                tracing::error!(
                    "Failed to parse state file {}: {}. Starting with an empty state; \
                     instances will look deleted until the file is repaired.",
                    self.state_file,
                    e
                );
                self.set_aside(path).await;
                PersistedState::new()
            }
        }
    }

    fn backup_path(&self) -> String {
        format!("{}.corrupted.{}", self.state_file, now_timestamp())
    }

    /// Keeps a state file that cannot be used under another name. When that is not possible
    /// either, nothing is saved in this run: it would replace the only copy of the instances.
    async fn set_aside(&self, path: &Path) {
        let backup = self.backup_path();
        match fs::rename(path, &backup).await {
            Ok(()) => tracing::error!(
                "Corrupted state backed up to {}. Move it back after repairing it to restore instances.",
                backup
            ),
            Err(e) => {
                self.read_only.store(true, Ordering::Relaxed);
                tracing::error!(
                    "Failed to back up corrupted state to {}: {}. Nothing will be saved until \
                     the state file is repaired or removed and the server restarted.",
                    backup,
                    e
                );
            }
        }
    }

    pub async fn save(&self, state: &PersistedState) -> Result<(), String> {
        if self.read_only.load(Ordering::Relaxed) {
            return Err("the state file could not be read nor set aside".to_string());
        }

        // Hold the lock for the whole write+rename so two callers can never
        // share the temp file or rename each other's partial output (#166).
        let _guard = self.write_lock.lock().await;

        if let Some(parent) = Path::new(&self.state_file).parent() {
            if let Err(e) = fs::create_dir_all(parent).await {
                return Err(format!("Failed to create data directory: {e}"));
            }
        }

        // A unique temp name is defense in depth on top of the lock: even if a
        // future caller bypasses the lock, writers never touch the same path.
        let temp_file = Self::temp_path(&self.state_file);

        if let Err(e) = Self::write_state(&temp_file, state).await {
            if let Err(cleanup_err) = fs::remove_file(&temp_file).await {
                tracing::debug!("Failed to remove temp state file {}: {}", temp_file, cleanup_err);
            }
            return Err(e);
        }

        if let Err(e) = fs::rename(&temp_file, &self.state_file).await {
            let _ = fs::remove_file(&temp_file).await;
            return Err(format!("Failed to rename state file: {e}"));
        }

        tracing::debug!("State saved to {}", self.state_file);
        Ok(())
    }

    async fn write_state(temp_file: &str, state: &PersistedState) -> Result<(), String> {
        let mut file = fs::File::create(temp_file)
            .await
            .map_err(|e| format!("Failed to create temp file: {e}"))?;

        let json =
            serde_json::to_vec(state).map_err(|e| format!("Failed to serialize state: {e}"))?;

        file.write_all(&json).await.map_err(|e| format!("Failed to write state: {e}"))?;

        file.sync_all().await.map_err(|e| format!("Failed to sync state file: {e}"))?;

        Ok(())
    }

    fn temp_path(state_file: &str) -> String {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("{state_file}.{}.{}.tmp", std::process::id(), seq)
    }
}

pub fn now_timestamp() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::{InstanceSource, PersistedInstance, PersistedState, Persistence, WatchSettings};
    use rustatio_core::{FakerConfig, FakerState, TorrentInfo};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};

    fn env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    #[test]
    fn loads_state_written_without_id_and_updated_at() -> Result<(), serde_json::Error> {
        let mut value = serde_json::to_value(sample_state(1))?;
        if let Some(instance) = value["instances"]["inst-0"].as_object_mut() {
            assert!(instance.remove("id").is_some());
            assert!(instance.remove("updated_at").is_some());
        }

        let loaded: PersistedState = serde_json::from_value(value)?;
        assert!(loaded.instances.contains_key("inst-0"));
        Ok(())
    }

    #[test]
    fn watch_settings_default_uses_env_auto_start() {
        let guard = env_lock().lock();
        assert!(guard.is_ok(), "failed to acquire env mutex");

        std::env::set_var("WATCH_AUTO_START", "1");
        let settings = WatchSettings::default();
        assert!(settings.auto_start);

        std::env::set_var("WATCH_AUTO_START", "false");
        let settings = WatchSettings::default();
        assert!(!settings.auto_start);

        std::env::remove_var("WATCH_AUTO_START");
    }

    fn sample_state(count: usize) -> PersistedState {
        let mut instances = HashMap::new();
        for i in 0..count {
            let id = format!("inst-{i}");
            let torrent = TorrentInfo {
                info_hash: [u8::try_from(i % 256).unwrap_or(0); 20],
                announce: "https://tracker.test/announce".to_string(),
                announce_list: None,
                name: format!("sample-{i}"),
                total_size: 1024,
                piece_length: 256,
                num_pieces: 4,
                creation_date: None,
                comment: None,
                created_by: None,
                is_single_file: true,
                private: None,
                file_count: 1,
                files: Vec::new(),
            };
            instances.insert(
                id.clone(),
                PersistedInstance {
                    id,
                    torrent: torrent.summary(),
                    config: FakerConfig::default(),
                    cumulative_uploaded: 0,
                    cumulative_downloaded: 0,
                    state: FakerState::Stopped,
                    created_at: 0,
                    updated_at: 0,
                    source: InstanceSource::Manual,
                    tags: Vec::new(),
                    runtime: None,
                },
            );
        }

        PersistedState {
            instances,
            default_config: None,
            clients: None,
            default_preset: None,
            watch_settings: None,
            proxy_settings: None,
            peer_sharing: rustatio_core::PeerSharing::default(),
            custom_presets: Vec::new(),
            version: rustatio_core::SEEDING_SAVE_VERSION,
        }
    }

    #[tokio::test]
    async fn concurrent_saves_never_corrupt_state_file() {
        let temp = tempfile::tempdir();
        assert!(temp.is_ok(), "failed to create tempdir");
        let Ok(temp) = temp else {
            return;
        };
        let persistence = Arc::new(Persistence::new(&temp.path().to_string_lossy()));
        let state = sample_state(200);

        let mut handles = Vec::new();
        for _ in 0..50 {
            let persistence = Arc::clone(&persistence);
            let state = state.clone();
            handles.push(tokio::spawn(async move { persistence.save(&state).await }));
        }

        for handle in handles {
            let joined = handle.await;
            assert!(joined.is_ok(), "save task should not panic");
            if let Ok(saved) = joined {
                assert!(saved.is_ok(), "every save should succeed");
            }
        }

        let loaded = persistence.load().await;
        assert_eq!(loaded.instances.len(), 200, "state file must never parse as empty/partial");
    }

    #[test]
    fn peer_sharing_is_only_saved_while_enabled() -> Result<(), serde_json::Error> {
        let mut state = PersistedState::new();
        assert!(!serde_json::to_string(&state)?.contains("peer_sharing"));
        state.peer_sharing.pex = true;
        let saved = serde_json::to_string(&state)?;
        let read: PersistedState = serde_json::from_str(&saved)?;
        assert_eq!(read.peer_sharing, state.peer_sharing);
        Ok(())
    }

    #[tokio::test]
    async fn an_unreadable_state_file_is_kept_aside() -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let persistence = Persistence::new(&temp.path().to_string_lossy());
        // Not even text
        let damaged = [0xffu8, 0xfe, 0x00, 0x7b];
        std::fs::write(&persistence.state_file, damaged)?;

        assert!(persistence.load().await.instances.is_empty());
        persistence.save(&sample_state(1)).await?;

        let kept: Vec<_> = std::fs::read_dir(temp.path())?
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(".corrupted."))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(kept[0].path())?, damaged);
        Ok(())
    }

    #[tokio::test]
    async fn one_unreadable_instance_does_not_hide_the_others(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let persistence = Persistence::new(&temp.path().to_string_lossy());
        let mut file = serde_json::to_value(sample_state(3))?;
        let instances = file["instances"].as_object_mut().ok_or("no instances")?;
        let id = instances.keys().next().ok_or("empty")?.clone();
        instances[&id]["config"]["port"] = serde_json::json!("not a port");
        std::fs::write(&persistence.state_file, file.to_string())?;

        let loaded = persistence.load().await;
        assert_eq!(loaded.instances.len(), 2);
        assert!(!loaded.instances.contains_key(&id));
        let kept = std::fs::read_dir(temp.path())?
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains(".corrupted."));
        assert!(kept, "the file as it was is kept");
        Ok(())
    }
}
